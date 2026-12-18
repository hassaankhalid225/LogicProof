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

use crate::{Io, Outcome, i18n};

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
    /// `--max-graph-nodes`, `--is-clone-budget` (`impact` only; ADR-0060).
    limits: crate::limits::Flags,
    folders: Vec<String>,
}

fn usage(cmd: &str, msg: &str) -> Outcome {
    i18n::usage_error(cmd, msg)
}

fn parse_args(cmd: &str, args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut flag_value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| tr!("cli-needs-value", option = name))
        };
        match a.cache.take(arg, &mut flag_value) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(m) => return Err(usage(cmd, &m)),
        }
        if cmd == "impact" {
            match a.limits.take(arg, &mut flag_value) {
                Ok(true) => continue,
                Ok(false) => {}
                Err(m) => return Err(usage(cmd, &m)),
            }
        }
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| usage(cmd, &tr!("cli-needs-value", option = name)))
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
                return Err(usage(
                    cmd,
                    &tr!("cli-option-not-for", option = s, command = cmd),
                ));
            }
            s => a.folders.push(s.to_owned()),
        }
    }
    if a.folders.len() != 2 {
        return Err(usage(cmd, &tr!("cli-expected-old-new")));
    }
    if let Some(m) = a.cache.conflict() {
        return Err(usage(cmd, &m));
    }
    Ok(a)
}

fn read_text(io: &Io<'_>, cmd: &str, path: &str) -> Result<String, Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(cmd, &i18n::io_error(path, &e)))?;
    String::from_utf8(bytes).map_err(|_| usage(cmd, &tr!("cli-not-utf8", path = path)))
}

fn internal(cmd: &str, e: impl std::fmt::Display) -> Outcome {
    i18n::internal(cmd, &e)
}

/// Reads the hints of `--hints` (or none), with the file's bytes.
fn read_hints(cmd: &str, a: &Args, io: &Io<'_>) -> Result<(Hints, Option<Vec<u8>>), Outcome> {
    match &a.hints {
        Some(p) => {
            let t = read_text(io, cmd, p)?;
            let h = Hints::parse(&t).map_err(|e| {
                usage(
                    cmd,
                    &tr!("cli-invalid-file", path = p.as_str(), errors = e.join("; ")),
                )
            })?;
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

fn walk(cmd: &str, a: &Args, io: &Io<'_>) -> Result<Walked, Outcome> {
    let (hints, hints_bytes) = read_hints(cmd, a, io)?;
    let mut out = Vec::new();
    for path in &a.folders {
        let source = match (io.folder)(path) {
            Some(Ok(s)) => s,
            Some(Err(e)) => {
                return Err(usage(
                    cmd,
                    &tr!("cli-folder-error", path = path.as_str(), error = e),
                ));
            }
            None => return Err(usage(cmd, &tr!("cli-not-folder", path = path.as_str()))),
        };
        out.push(lp_pipeline::walk(source.as_ref()));
    }
    let (Some(new), Some(old)) = (out.pop(), out.pop()) else {
        return Err(usage(cmd, &tr!("cli-expected-old-new")));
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
        return Outcome::Stdout(tr!("cli-help-diff"));
    }
    let a = match parse_args("diff", args) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let w = match walk("diff", &a, io) {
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
    let cmd = "impact";
    let Some(reg_path) = &a.register else {
        return Err(usage(
            cmd,
            &tr!("cli-required", option = "--register <file>"),
        ));
    };
    let mut register_bytes = Vec::new();
    let mut vendor_bytes = None;
    let register = match read_text(io, cmd, reg_path).map(|t| {
        let r = Register::parse(&t);
        register_bytes = t.into_bytes();
        r
    }) {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            return Err(usage(
                cmd,
                &tr!(
                    "cli-invalid-file",
                    path = reg_path.as_str(),
                    errors = e.join("; ")
                ),
            ));
        }
        Err(o) => return Err(o),
    };
    let vendor = match &a.vendor_compare {
        None => None,
        Some(path) => match read_text(io, cmd, path).map(|t| {
            let v = VendorCompare::parse(&t);
            vendor_bytes = Some(t.into_bytes());
            v
        }) {
            Ok(Ok(v)) => Some(v),
            Ok(Err(e)) => {
                return Err(usage(
                    cmd,
                    &tr!(
                        "cli-invalid-file",
                        path = path.as_str(),
                        errors = e.join("; ")
                    ),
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
    // The graph size settings, when they are not the defaults (ADR-0060).
    let limits = report
        .limits
        .map(|l| format!("graph limits {}\n", l.text()))
        .unwrap_or_default();
    let mut t = format!(
        "old project.sem {sem_old}\nnew project.sem {sem_new}\nanalysis {}\n{limits}register {}\nimpact hash {}\n\n{}",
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
    let cmd = "impact";
    if matches!(args.first().map(String::as_str), Some("--help" | "-h")) {
        return Outcome::Stdout(tr!("cli-help-impact"));
    }
    let a = match parse_args(cmd, args) {
        Ok(a) => a,
        Err(o) => return o,
    };
    let mode = match a.mode.as_deref() {
        None => SliceMode::CiRefine,
        Some(m) => match SliceMode::parse(m) {
            Some(m) => m,
            None => return usage(cmd, &tr!("cli-unknown-mode", mode = m)),
        },
    };
    let inputs = match read_inputs(&a, io) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let w = match walk(cmd, &a, io) {
        Ok(w) => w,
        Err(o) => return o,
    };
    let cache = crate::cache::open(&a.cache);
    let mut key_inputs = vec![
        ("hints", file_input(w.hints_bytes.as_deref())),
        ("register", file_input(Some(&inputs.register_bytes))),
        ("vendor_compare", file_input(inputs.vendor_bytes.as_deref())),
        ("mode", Value::from(mode.as_str())),
        ("kills", Value::from(!a.no_kills)),
        ("rules", Value::from(a.rules)),
        ("revalidation", Value::from(a.revalidation)),
        ("json", Value::from(a.json)),
    ];
    // Only when not the defaults, so the keys of earlier runs stay valid (ADR-0060).
    if let Some(l) = a.limits.limits().non_default() {
        key_inputs.push(("limits", l.to_value()));
    }
    let key = crate::cache::pair_key(cache.as_ref(), "cli.impact/1", &w.old, &w.new, key_inputs);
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
        limits: a.limits.limits(),
    };
    let run = match lp_pipeline::analyse_with_rules(
        p,
        inputs.register,
        inputs.vendor,
        options,
        a.rules.then_some(hints),
    ) {
        Ok(r) => r,
        Err(e) => return i18n::pipeline_error(cmd, &e),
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
        let (diff_usage, impact_usage) = (tr!("cli-help-diff"), tr!("cli-help-impact"));
        for usage in [&diff_usage, &impact_usage] {
            let lower = usage.to_lowercase();
            for banned in ["certif", "guarantee", "ensure", "prove"] {
                assert!(!lower.contains(banned), "banned word {banned}");
            }
        }
        assert!(impact_usage.contains("flags"));
        assert!(diff_usage.contains("evidence"));
        assert!(impact_usage.contains("suggests"));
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
