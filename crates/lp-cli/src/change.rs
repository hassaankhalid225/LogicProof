//! `logicproof diff <old> <new>` and `logicproof impact <old> <new> --register <file>`:
//! semantic diff of two folders of exports (`lp-diff`) and impact verdicts per confirmed
//! safety function (`lp-impact`). Deterministic: no clock, no environment, no network.

use lp_canon::{Object, Value, to_canonical_string};
use lp_impact::reconcile::VendorCompare;
use lp_impact::scope::RevalidationScope;
use lp_intake::Inventory;
use lp_pipeline::incr::file_input;
use lp_pipeline::{Analysis, Pair};
use lp_safety::{Hints, Register};
use lp_slice::SliceMode;

use crate::{Io, Outcome};

/// Usage text of `diff`.
pub(crate) const DIFF_USAGE: &str = "\
USAGE:
    logicproof diff [OPTIONS] <old-folder> <new-folder>

Links each folder of exports into one project and lists the semantic changes between them:
units, networks and ops are matched by identity, then signature, then similarity; comments,
layout, UId renumbering and wire order are not changes. Each change names its categories
(logic, parameter, timer-preset, wiring, io-address, interface, call-target, control-flow,
order, attribute, hmi-access, added, removed, renamed, moved), restart-only and timing tags,
and the old and new source references. The result is evidence for review by a qualified
person.

OPTIONS:
    --hints <file>      Model hints (OB kinds, F-runtime groups, F-I/O channels), both versions
    --json              Canonical JSON instead of text
    --cache <dir>       Result cache folder (default: the user's cache folder; see
                        `logicproof cache --help`)
    --no-cache          Neither read nor write the result cache
    --cache-max-mib <n> Size limit of the result cache (default 1024)

EXIT CODES:
    0  done (with or without changes)
    1  done, with findings to review: blocking project diagnostics in either version
    2  usage or I/O error, invalid hints, or an internal error";

/// Usage text of `impact`.
pub(crate) const IMPACT_USAGE: &str = "\
USAGE:
    logicproof impact [OPTIONS] --register <file> <old-folder> <new-folder>

Diffs the two folders (see `logicproof diff --help`) and flags, for each confirmed safety
function of the register, whether the changes may affect it: affected, not affected or
unknown. Unknown is never reported as not affected. Each verdict comes with the rule that
decided it, the changes on the path and a shortest explanation path; qualifiers say when
the effect is restart-only, timing-only, context-merged or coarse. The report also lists
unchanged units on a path from a change to a function, F-units reached by a change but by
no mapped output, inputs that start or stop reaching a function, and, once, the calls of
unknown code that limit verdicts to unknown. The result suggests where to look; a qualified
person decides.

With --revalidation, LogicProof also suggests which validation tests of the register to
re-run, with the rule and reason for every test (also for tests it does not suggest), plus
wiring, response-time and restart checks, and flags functions that need revalidation but
have no test. A qualified person decides the final scope.

With --vendor-compare, LogicProof reconciles its changes with a list of changed blocks that a
person typed from the vendor compare (format logicproof.vendor-compare/1; a LogicProof file,
not a vendor format). Every difference is a blocking finding that needs a disposition. A
know-how-protected block within the compare scope that the list does not name counts as
unchanged for rule V4, and the report names this source. This output is not bound as
evidence: to bind the list (its SHA-256, its content hash and who typed it) into a signed
record, use `logicproof record --vendor-compare <file> --vendor-compare-typed-by <id>`.

With --rules, LogicProof also runs the safety rule checks of rule set
logicproof.safety-rules on the new version (see `logicproof rules list`): RC-01 HMI- or
communication-writable location on a safety path (writability from the export or from
external_access in the hints file), RC-02 bypass, muting or override signal written in
standard code on a safety path, RC-03 safety data written by standard code, RC-04 timer
preset change on a safety path. Rules flag patterns for review; they never change a verdict.
A rule that lacks a fact it needs says \"not checked\" and why.

OPTIONS:
    --register <file>         Safety-function register (JSON); only confirmed functions are used
    --hints <file>            Model hints (OB kinds, F-runtime groups, F-I/O channels), both versions
    --mode <mode>             ci, is or ci+refine (default ci+refine)
    --no-kills                Analysis option analysis.kills = off (A-08)
    --revalidation            Also suggest the revalidation scope (tests of the register)
    --vendor-compare <file>   Also reconcile with a typed vendor-compare list (JSON)
    --rules                   Also run the safety rule checks (rule set logicproof.safety-rules)
    --json                    Canonical JSON instead of text
    --cache <dir>             Result cache folder (default: the user's cache folder; see
                              `logicproof cache --help`). A cached result is the same output
                              for the same input files, options and LogicProof build
    --no-cache                Neither read nor write the result cache
    --cache-max-mib <n>       Size limit of the result cache (default 1024)

EXIT CODES:
    0  done: every confirmed function is not affected (and, with the options above, nothing
       is suggested or flagged, the reconciliation has no finding and every rule was
       checked without a finding)
    1  done, with findings to review: a function is affected or unknown, the project is
       incomplete (calls of unknown code), a version has blocking diagnostics, a test or
       check is suggested or a function flagged, the reconciliation has a finding, or a
       rule has a finding or was not fully checked
    2  usage or I/O error, invalid hints, register or vendor-compare list, or an internal
       graph error";

/// Said after the reconciliation in the text output (ADR-0026 RC-07 condition).
const VENDOR_NOT_BOUND: &str = "\nThis reconciliation is not bound as evidence. To bind the vendor-compare list (its SHA-256, its content hash and who typed it) into a signed change record, use `logicproof record --vendor-compare <file> --vendor-compare-typed-by <id>`.\n";

#[derive(Debug, Default)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "one field per command-line flag"
)]
struct Args {
    register: Option<String>,
    hints: Option<String>,
    mode: Option<String>,
    no_kills: bool,
    revalidation: bool,
    vendor_compare: Option<String>,
    rules: bool,
    json: bool,
    cache: crate::cache::Flags,
    folders: Vec<String>,
}

fn usage(cmd: &str, text: &str, msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof {cmd}: {msg}\n\n{text}"))
}

fn parse_args(cmd: &str, text: &str, args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut flag_value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a.cache.take(arg, &mut flag_value) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(m) => return Err(usage(cmd, text, &m)),
        }
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| usage(cmd, text, &format!("{name} needs a value")))
        };
        match arg.as_str() {
            "--register" if cmd == "impact" => a.register = Some(value("--register")?),
            "--mode" if cmd == "impact" => a.mode = Some(value("--mode")?),
            "--no-kills" if cmd == "impact" => a.no_kills = true,
            "--revalidation" if cmd == "impact" => a.revalidation = true,
            "--rules" if cmd == "impact" => a.rules = true,
            "--vendor-compare" if cmd == "impact" => {
                a.vendor_compare = Some(value("--vendor-compare")?);
            }
            "--hints" => a.hints = Some(value("--hints")?),
            "--json" => a.json = true,
            s if s.starts_with('-') => {
                return Err(usage(cmd, text, &format!("unknown option: {s}")));
            }
            s => a.folders.push(s.to_owned()),
        }
    }
    if a.folders.len() != 2 {
        return Err(usage(cmd, text, "expected an old and a new folder"));
    }
    if let Some(m) = a.cache.conflict() {
        return Err(usage(cmd, text, m));
    }
    Ok(a)
}

fn read_text(io: &Io<'_>, cmd: &str, text: &str, path: &str) -> Result<String, Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(cmd, text, &format!("{path}: {e}")))?;
    String::from_utf8(bytes).map_err(|_| usage(cmd, text, &format!("{path}: not UTF-8")))
}

fn internal(cmd: &str, e: impl std::fmt::Display) -> Outcome {
    Outcome::Usage(format!("logicproof {cmd}: internal error: {e}"))
}

/// Reads the hints of `--hints` (or none), with the file's bytes.
fn read_hints(
    cmd: &str,
    text: &str,
    a: &Args,
    io: &Io<'_>,
) -> Result<(Hints, Option<Vec<u8>>), Outcome> {
    match &a.hints {
        Some(p) => {
            let t = read_text(io, cmd, text, p)?;
            let h = Hints::parse(&t)
                .map_err(|e| usage(cmd, text, &format!("{p} is not valid: {}", e.join("; "))))?;
            Ok((h, Some(t.into_bytes())))
        }
        None => Ok((Hints::none(), None)),
    }
}

/// Both folders, walked (every file read and hashed), and the hints.
struct Walked {
    hints: Hints,
    hints_bytes: Option<Vec<u8>>,
    old: Inventory,
    new: Inventory,
}

fn walk(cmd: &str, text: &str, a: &Args, io: &Io<'_>) -> Result<Walked, Outcome> {
    let (hints, hints_bytes) = read_hints(cmd, text, a, io)?;
    let mut out = Vec::new();
    for path in &a.folders {
        let source = match (io.folder)(path) {
            Some(Ok(s)) => s,
            Some(Err(e)) => return Err(usage(cmd, text, &format!("{path}: {e}"))),
            None => return Err(usage(cmd, text, &format!("{path}: not a folder"))),
        };
        out.push(lp_pipeline::walk(source.as_ref()));
    }
    let (Some(new), Some(old)) = (out.pop(), out.pop()) else {
        return Err(usage(cmd, text, "expected an old and a new folder"));
    };
    Ok(Walked {
        hints,
        hints_bytes,
        old,
        new,
    })
}

/// Both versions, linked with the same tool and hints, and the change set (`lp-pipeline`).
fn link(cmd: &str, old: Inventory, new: Inventory, hints: &Hints) -> Result<Pair, Outcome> {
    let old = lp_pipeline::ingest_inventory(old, hints);
    let new = lp_pipeline::ingest_inventory(new, hints);
    Pair::new(old, new).map_err(|e| internal(cmd, e))
}

fn project_sems(p: &Pair, cmd: &str) -> Result<(String, String), Outcome> {
    p.project_sems()
        .map(|(a, b)| (a.to_hex(), b.to_hex()))
        .map_err(|e| internal(cmd, e))
}

/// `logicproof diff …`.
pub(crate) fn diff(args: &[String], io: &Io<'_>) -> Outcome {
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(DIFF_USAGE.to_owned());
    }
    let a = match parse_args("diff", DIFF_USAGE, args) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let w = match walk("diff", DIFF_USAGE, &a, io) {
        Ok(w) => w,
        Err(o) => return o,
    };
    let cache = crate::cache::open(&a.cache);
    let key = crate::cache::pair_key(
        cache.as_ref(),
        "cli.diff/1",
        &w.old,
        &w.new,
        vec![
            ("hints", file_input(w.hints_bytes.as_deref())),
            ("json", Value::from(a.json)),
        ],
    );
    let Walked {
        hints, old, new, ..
    } = w;
    crate::cache::outcome(cache.as_ref(), key.as_ref(), || {
        diff_outcome(&a, old, new, &hints)
    })
}

fn diff_outcome(a: &Args, old: Inventory, new: Inventory, hints: &Hints) -> Outcome {
    let p = match link("diff", old, new, hints) {
        Ok(p) => p,
        Err(o) => return o,
    };
    let (sem_old, sem_new) = match project_sems(&p, "diff") {
        Ok(x) => x,
        Err(o) => return o,
    };
    let findings = p.has_blocking();
    let text = if a.json {
        let mut o = Object::new();
        o.insert("old_project_sem", sem_old.as_str());
        o.insert("new_project_sem", sem_new.as_str());
        o.insert("diff", p.changes.to_value());
        o.insert("diff_hash", p.changes.hash());
        to_canonical_string(&Value::Object(o))
    } else {
        format!(
            "old project.sem {sem_old}\nnew project.sem {sem_new}\nanalysis {}\nchange-set hash {}\n\n{}",
            lp_ir::ANALYSIS_VERSION,
            p.changes.hash(),
            p.changes.render_text()
        )
    };
    if findings {
        Outcome::Findings(text)
    } else {
        Outcome::Stdout(text)
    }
}

/// The register and the optional vendor-compare list of `impact`, with their bytes.
struct Inputs {
    register: Register,
    register_bytes: Vec<u8>,
    vendor: Option<VendorCompare>,
    vendor_bytes: Option<Vec<u8>>,
}

/// The register and the optional vendor-compare list of `impact`.
fn read_inputs(a: &Args, io: &Io<'_>) -> Result<Inputs, Outcome> {
    let (cmd, text) = ("impact", IMPACT_USAGE);
    let Some(reg_path) = &a.register else {
        return Err(usage(cmd, text, "no register given (--register)"));
    };
    let mut register_bytes = Vec::new();
    let mut vendor_bytes = None;
    let register = match read_text(io, cmd, text, reg_path).map(|t| {
        let r = Register::parse(&t);
        register_bytes = t.into_bytes();
        r
    }) {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            return Err(usage(
                cmd,
                text,
                &format!("{reg_path} is not valid: {}", e.join("; ")),
            ));
        }
        Err(o) => return Err(o),
    };
    let vendor = match &a.vendor_compare {
        None => None,
        Some(path) => match read_text(io, cmd, text, path).map(|t| {
            let v = VendorCompare::parse(&t);
            vendor_bytes = Some(t.into_bytes());
            v
        }) {
            Ok(Ok(v)) => Some(v),
            Ok(Err(e)) => {
                return Err(usage(
                    cmd,
                    text,
                    &format!("{path} is not valid: {}", e.join("; ")),
                ));
            }
            Err(o) => return Err(o),
        },
    };
    Ok(Inputs {
        register,
        register_bytes,
        vendor,
        vendor_bytes,
    })
}

/// The `impact` output: the report, then the reconciliation and the revalidation scope when
/// asked for. Without them the output is the same as before the options existed. The JSON is
/// the pipeline's result document (the same bytes the server stores).
fn render_impact(
    json: bool,
    (sem_old, sem_new): (&str, &str),
    run: &Analysis,
    scope: Option<&RevalidationScope>,
) -> Result<String, lp_pipeline::PipelineError> {
    if json {
        return Ok(to_canonical_string(&run.result_value(scope)?));
    }
    let report = &run.report;
    let mut t = format!(
        "old project.sem {sem_old}\nnew project.sem {sem_new}\nanalysis {}\nregister {}\nimpact hash {}\n\n{}",
        lp_ir::ANALYSIS_VERSION,
        run.register.hash().to_hex(),
        report.hash(),
        report.render_text()
    );
    if let Some(r) = &run.reconciliation {
        t.push('\n');
        t.push_str(&r.render_text());
        t.push_str(VENDOR_NOT_BOUND);
    }
    if let Some(sc) = scope {
        t.push('\n');
        t.push_str(&sc.render_text());
    }
    Ok(t)
}

/// `logicproof impact …`.
pub(crate) fn impact(args: &[String], io: &Io<'_>) -> Outcome {
    let (cmd, text) = ("impact", IMPACT_USAGE);
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(IMPACT_USAGE.to_owned());
    }
    let a = match parse_args(cmd, text, args) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let mode = match a.mode.as_deref() {
        None => SliceMode::CiRefine,
        Some(m) => match SliceMode::parse(m) {
            Some(m) => m,
            None => return usage(cmd, text, &format!("unknown mode: {m}")),
        },
    };
    let inputs = match read_inputs(&a, io) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let w = match walk(cmd, text, &a, io) {
        Ok(w) => w,
        Err(o) => return o,
    };
    let cache = crate::cache::open(&a.cache);
    let key = crate::cache::pair_key(
        cache.as_ref(),
        "cli.impact/1",
        &w.old,
        &w.new,
        vec![
            ("hints", file_input(w.hints_bytes.as_deref())),
            ("register", file_input(Some(&inputs.register_bytes))),
            ("vendor_compare", file_input(inputs.vendor_bytes.as_deref())),
            ("mode", Value::from(mode.as_str())),
            ("kills", Value::from(!a.no_kills)),
            ("rules", Value::from(a.rules)),
            ("revalidation", Value::from(a.revalidation)),
            ("json", Value::from(a.json)),
        ],
    );
    let Walked {
        hints, old, new, ..
    } = w;
    crate::cache::outcome(cache.as_ref(), key.as_ref(), || {
        impact_outcome(&a, mode, inputs, old, new, &hints)
    })
}

fn impact_outcome(
    a: &Args,
    mode: SliceMode,
    inputs: Inputs,
    old: Inventory,
    new: Inventory,
    hints: &Hints,
) -> Outcome {
    let cmd = "impact";
    let p = match link(cmd, old, new, hints) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let (sem_old, sem_new) = match project_sems(&p, cmd) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let options = lp_pipeline::Options {
        mode,
        kills: !a.no_kills,
    };
    let run = match lp_pipeline::analyse_with_rules(
        p,
        inputs.register,
        inputs.vendor,
        options,
        a.rules.then_some(hints),
    ) {
        Ok(r) => r,
        Err(e) => return internal(cmd, e),
    };
    let scope: Option<RevalidationScope> = a.revalidation.then(|| run.revalidation());
    let findings = run.has_findings(scope.as_ref());
    let out = match render_impact(a.json, (&sem_old, &sem_new), &run, scope.as_ref()) {
        Ok(o) => o,
        Err(e) => return internal(cmd, e),
    };
    if findings {
        Outcome::Findings(out)
    } else {
        Outcome::Stdout(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::FolderResult;

    const OLD: &str = "ORGANIZATION_BLOCK \"Main\"\nBEGIN\n  \"Q_SF1\" := \"a\" AND \"b\"; // interlock\n  \"lamp\" := \"c\";\nEND_ORGANIZATION_BLOCK\n";

    const TAGS: &str = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-cli). Not a TIA Portal export. -->\n<Document><Engineering version=\"V19\" /><SW.Tags.PlcTagTable ID=\"0\"><AttributeList><Name>IO</Name></AttributeList><ObjectList>\
<SW.Tags.PlcTag ID=\"1\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.0</LogicalAddress><Name>a</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"2\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.1</LogicalAddress><Name>b</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"3\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.2</LogicalAddress><Name>c</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"4\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%I0.3</LogicalAddress><Name>e</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"5\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%Q0.0</LogicalAddress><Name>Q_SF1</Name></AttributeList></SW.Tags.PlcTag>\
<SW.Tags.PlcTag ID=\"6\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>%Q0.1</LogicalAddress><Name>lamp</Name></AttributeList></SW.Tags.PlcTag>\
</ObjectList></SW.Tags.PlcTagTable></Document>\n";

    const REGISTER: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
        {"id":"SF-1","name":"Interlock","outputs":[{"ref":"\"Q_SF1\""}],"status":"confirmed",
         "confirmed_by":"Test","confirmed_at":"2026-12-16"},
        {"id":"SF-2","name":"Draft","outputs":[{"ref":"\"lamp\""}],"status":"draft"}]}"#;

    const REGISTER_TESTS: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
        {"id":"SF-1","name":"Interlock","outputs":[{"ref":"\"Q_SF1\""}],
         "tests":[{"id":"VT-01","text":"Open the guard; Q_SF1 drops."}],"status":"confirmed",
         "confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

    const VENDOR: &str = r#"{"schema":"logicproof.vendor-compare/1","filter":"all",
        "source":"typed from the compare editor (test)","changed":[{"name":"Main"}]}"#;

    fn file(p: &str) -> std::io::Result<Vec<u8>> {
        let t = match p {
            "reg.json" => REGISTER,
            "reg-tests.json" => REGISTER_TESTS,
            "vc.json" => VENDOR,
            "vc-empty.json" => {
                r#"{"schema":"logicproof.vendor-compare/1","filter":"all","changed":[]}"#
            }
            "vc-bad.json" => {
                r#"{"schema":"logicproof.vendor-compare/1","filter":"some","changed":[]}"#
            }
            _ => return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file")),
        };
        Ok(t.as_bytes().to_vec())
    }

    fn folder(main: &str) -> lp_intake::MemSource {
        let mut m = lp_intake::MemSource::new();
        m.file("main.scl", main.as_bytes().to_vec());
        m.file("PLC tags/IO.xml", TAGS.as_bytes().to_vec());
        m
    }

    fn run_args(args: &[&str], new_main: &str) -> Outcome {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let new_main = new_main.to_owned();
        let folders = move |p: &str| -> Option<FolderResult> {
            let src = match p {
                "old" => OLD.to_owned(),
                "new" => new_main.clone(),
                _ => return None,
            };
            Some(Ok(Box::new(folder(&src)) as Box<dyn lp_intake::Source>))
        };
        crate::run(
            &args,
            &Io {
                read: &file,
                folder: &folders,
            },
        )
    }

    fn text(o: &Outcome) -> &str {
        match o {
            Outcome::Stdout(t) | Outcome::Findings(t) | Outcome::Usage(t) => t,
            Outcome::Written { .. } => "",
        }
    }

    #[test]
    fn diff_text_and_json_are_deterministic() {
        let new = OLD.replace("\"a\" AND \"b\"", "\"a\" AND NOT \"b\"");
        let a = run_args(&["diff", "old", "new"], &new);
        assert_eq!(a, run_args(&["diff", "old", "new"], &new));
        assert!(matches!(a, Outcome::Stdout(_)), "{a:?}");
        assert!(
            text(&a).contains("1 semantic change(s) found."),
            "{}",
            text(&a)
        );
        assert!(text(&a).contains("[logic]"));
        let j = run_args(&["diff", "--json", "old", "new"], &new);
        assert_eq!(j, run_args(&["diff", "--json", "old", "new"], &new));
        assert!(lp_canon::is_canonical(text(&j).as_bytes()).unwrap());
        let noise = OLD.replace("// interlock", "// comment changed");
        let n = run_args(&["diff", "old", "new"], &noise);
        assert!(
            text(&n).contains("No semantic changes found."),
            "{}",
            text(&n)
        );
    }

    #[test]
    fn impact_verdicts_and_exit_codes() {
        let unrelated = OLD.replace("\"lamp\" := \"c\"", "\"lamp\" := \"e\"");
        let o = run_args(
            &["impact", "--register", "reg.json", "old", "new"],
            &unrelated,
        );
        assert!(matches!(o, Outcome::Stdout(_)), "{o:?}");
        assert!(
            text(&o).contains("SF-1 Interlock: not affected"),
            "{}",
            text(&o)
        );
        assert!(text(&o).contains("Not analysed (not confirmed): SF-2 (draft)"));
        let related = OLD.replace("\"a\" AND \"b\"", "\"a\" OR \"b\"");
        let o = run_args(
            &["impact", "--register", "reg.json", "old", "new"],
            &related,
        );
        assert!(matches!(o, Outcome::Findings(_)), "{o:?}");
        assert!(
            text(&o).contains("SF-1 Interlock: affected"),
            "{}",
            text(&o)
        );
        let j1 = run_args(
            &["impact", "--json", "--register", "reg.json", "old", "new"],
            &related,
        );
        let j2 = run_args(
            &["impact", "--json", "--register", "reg.json", "old", "new"],
            &related,
        );
        assert_eq!(j1, j2);
        assert!(lp_canon::is_canonical(text(&j1).as_bytes()).unwrap());
        assert!(text(&j1).contains("\"verdict\":\"affected\""));
    }

    #[test]
    fn revalidation_and_vendor_compare_extend_the_output_only_when_asked() {
        let related = OLD.replace("\"a\" AND \"b\"", "\"a\" OR \"b\"");
        let base = ["impact", "--register", "reg-tests.json", "old", "new"];
        let plain = run_args(&base, &related);
        let with = |extra: &[&str], json: bool| {
            let mut v: Vec<&str> = vec!["impact"];
            if json {
                v.push("--json");
            }
            v.extend_from_slice(extra);
            v.extend_from_slice(&base[1..]);
            run_args(&v, &related)
        };
        // Text: the impact part is byte-identical; the sections follow it.
        let r = with(&["--revalidation"], false);
        assert!(matches!(r, Outcome::Findings(_)), "{r:?}");
        assert!(text(&r).starts_with(text(&plain)), "{}", text(&r));
        assert!(
            text(&r).contains("Suggested for re-run (1):"),
            "{}",
            text(&r)
        );
        assert!(text(&r).contains("VT-01 Open the guard; Q_SF1 drops. [S1]"));
        let v = with(&["--vendor-compare", "vc.json"], false);
        assert!(text(&v).starts_with(text(&plain)), "{}", text(&v));
        assert!(text(&v).contains("No differences found."), "{}", text(&v));
        assert!(text(&v).contains("not a vendor file"));
        assert!(text(&v).contains("not bound as evidence"), "{}", text(&v));
        assert!(!text(&plain).contains("not bound as evidence"));
        let v = with(&["--vendor-compare", "vc-empty.json"], false);
        assert!(text(&v).contains("[R2] Main:"), "{}", text(&v));
        // JSON: without the options no new member; with them, the impact is the same.
        let pj = {
            let mut v = vec!["impact", "--json"];
            v.extend_from_slice(&base[1..]);
            run_args(&v, &related)
        };
        for k in ["revalidation", "vendor_compare", "unchanged_status"] {
            assert!(!text(&pj).contains(&format!("\"{k}")), "{k}");
        }
        let j = with(&["--revalidation", "--vendor-compare", "vc.json"], true);
        assert_eq!(
            j,
            with(&["--revalidation", "--vendor-compare", "vc.json"], true)
        );
        assert!(lp_canon::is_canonical(text(&j).as_bytes()).unwrap());
        let impact_hash = |t: &str| {
            let at = t.find("\"impact_hash\":\"").unwrap() + 15;
            t[at..at + 64].to_owned()
        };
        assert_eq!(impact_hash(text(&j)), impact_hash(text(&pj)));
        assert!(text(&j).contains("\"revalidation_hash\""));
        assert!(text(&j).contains("\"vendor_compare_hash\""));
        // Wording.
        let lower = format!("{}{}", text(&r), text(&j)).to_lowercase();
        for banned in ["certif", "guarantee", "ensure", "prove", "skip", "safely"] {
            assert!(!lower.contains(banned), "banned word {banned}");
        }
        // Not affected and nothing suggested: exit 0 with the options.
        let unrelated = OLD.replace("\"lamp\" := \"c\"", "\"lamp\" := \"e\"");
        let mut v = vec!["impact", "--revalidation"];
        v.extend_from_slice(&base[1..]);
        let o = run_args(&v, &unrelated);
        assert!(matches!(o, Outcome::Stdout(_)), "{o:?}");
        assert!(text(&o).contains("Not suggested (1)"), "{}", text(&o));
    }

    #[test]
    fn usage_errors_exit_2() {
        for args in [
            vec!["diff"],
            vec!["diff", "old"],
            vec!["diff", "--register", "reg.json", "old", "new"],
            vec!["impact", "old", "new"],
            vec!["impact", "--register", "missing.json", "old", "new"],
            vec![
                "impact",
                "--register",
                "reg.json",
                "--mode",
                "fast",
                "old",
                "new",
            ],
            vec!["impact", "--register", "reg.json", "old", "nowhere"],
            vec![
                "impact",
                "--register",
                "reg.json",
                "--vendor-compare",
                "vc-bad.json",
                "old",
                "new",
            ],
            vec![
                "impact",
                "--register",
                "reg.json",
                "--vendor-compare",
                "missing.json",
                "old",
                "new",
            ],
            vec![
                "impact",
                "--register",
                "reg.json",
                "old",
                "new",
                "--vendor-compare",
            ],
            vec!["diff", "--revalidation", "old", "new"],
        ] {
            assert!(
                matches!(run_args(&args, OLD), Outcome::Usage(_)),
                "{args:?}"
            );
        }
        assert!(matches!(
            run_args(&["diff", "--help"], OLD),
            Outcome::Stdout(_)
        ));
        assert!(matches!(
            run_args(&["impact", "-h"], OLD),
            Outcome::Stdout(_)
        ));
    }

    #[test]
    fn usage_uses_decision_support_wording() {
        for usage in [DIFF_USAGE, IMPACT_USAGE] {
            let lower = usage.to_lowercase();
            for banned in ["certif", "guarantee", "ensure", "prove"] {
                assert!(!lower.contains(banned), "banned word {banned}");
            }
        }
        assert!(IMPACT_USAGE.contains("flags"));
        assert!(DIFF_USAGE.contains("evidence"));
        assert!(IMPACT_USAGE.contains("suggests"));
        let new = OLD.replace("\"a\" AND \"b\"", "\"a\" OR \"b\"");
        let o = run_args(&["impact", "--register", "reg.json", "old", "new"], &new);
        let lower = text(&o).to_lowercase();
        for banned in ["certif", "guarantee", "ensure", "prove"] {
            assert!(
                !lower.contains(banned),
                "banned word {banned} in the report"
            );
        }
    }

    #[test]
    fn impact_rules_add_a_section_and_change_nothing_else() {
        let related = OLD.replace("\"a\" AND \"b\"", "\"a\" OR \"b\"");
        let plain = run_args(
            &["impact", "--register", "reg.json", "old", "new"],
            &related,
        );
        let with = run_args(
            &["impact", "--rules", "--register", "reg.json", "old", "new"],
            &related,
        );
        let (p, w) = (text(&plain), text(&with));
        assert!(w.contains("# safety rule checks (rule set logicproof.safety-rules 2026.1"));
        assert!(!p.contains("safety rule checks"));
        // Same verdict lines; only the impact hash line and the rule section differ.
        let body = |t: &str| {
            t.lines()
                .filter(|l| !l.starts_with("impact hash"))
                .take_while(|l| !l.starts_with("# safety rule checks"))
                .collect::<Vec<_>>()
                .join("\n")
        };
        assert_eq!(body(p).trim_end(), body(w).trim_end());
        let j = run_args(
            &[
                "impact",
                "--json",
                "--rules",
                "--register",
                "reg.json",
                "old",
                "new",
            ],
            &related,
        );
        assert!(
            text(&j).contains("\"rules\":{\"findings\":"),
            "{}",
            text(&j)
        );
        let pj = run_args(
            &["impact", "--json", "--register", "reg.json", "old", "new"],
            &related,
        );
        assert!(!text(&pj).contains("\"rules\":"));
    }
}
