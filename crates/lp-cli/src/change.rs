//! `logicproof diff <old> <new>` and `logicproof impact <old> <new> --register <file>`:
//! semantic diff of two folders of exports (`lp-diff`) and impact verdicts per confirmed
//! safety function (`lp-impact`). Deterministic: no clock, no environment, no network.

use lp_canon::{Object, Value, to_canonical_string};
use lp_diff::{ChangeSet, DiffOptions};
use lp_impact::ImpactOptions;
use lp_intake::{IngestOptions, Ingested};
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

OPTIONS:
    --register <file>   Safety-function register (JSON); only confirmed functions are used
    --hints <file>      Model hints (OB kinds, F-runtime groups, F-I/O channels), both versions
    --mode <mode>       ci, is or ci+refine (default ci+refine)
    --no-kills          Analysis option analysis.kills = off (A-08)
    --json              Canonical JSON instead of text

EXIT CODES:
    0  done: every confirmed function is not affected
    1  done, with findings to review: a function is affected or unknown, the project is
       incomplete (calls of unknown code), or a version has blocking diagnostics
    2  usage or I/O error, invalid hints or register, or an internal graph error";

#[derive(Debug, Default)]
struct Args {
    register: Option<String>,
    hints: Option<String>,
    mode: Option<String>,
    no_kills: bool,
    json: bool,
    folders: Vec<String>,
}

fn usage(cmd: &str, text: &str, msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof {cmd}: {msg}\n\n{text}"))
}

fn parse_args(cmd: &str, text: &str, args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| usage(cmd, text, &format!("{name} needs a value")))
        };
        match arg.as_str() {
            "--register" if cmd == "impact" => a.register = Some(value("--register")?),
            "--mode" if cmd == "impact" => a.mode = Some(value("--mode")?),
            "--no-kills" if cmd == "impact" => a.no_kills = true,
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
    Ok(a)
}

fn read_text(io: &Io<'_>, cmd: &str, text: &str, path: &str) -> Result<String, Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(cmd, text, &format!("{path}: {e}")))?;
    String::from_utf8(bytes).map_err(|_| usage(cmd, text, &format!("{path}: not UTF-8")))
}

/// Both versions, ingested with the same tool (so `ANALYSIS_SPEC.md` §f.1 holds by
/// construction), and the change set.
struct Pair {
    old: Ingested,
    new: Ingested,
    changes: ChangeSet,
}

fn load(cmd: &str, text: &str, a: &Args, io: &Io<'_>) -> Result<Pair, Outcome> {
    let hints = match &a.hints {
        Some(p) => match Hints::parse(&read_text(io, cmd, text, p)?) {
            Ok(h) => h,
            Err(e) => {
                return Err(usage(
                    cmd,
                    text,
                    &format!("{p} is not valid: {}", e.join("; ")),
                ));
            }
        },
        None => Hints::none(),
    };
    let options = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    let mut out = Vec::new();
    for path in &a.folders {
        let source = match (io.folder)(path) {
            Some(Ok(s)) => s,
            Some(Err(e)) => return Err(usage(cmd, text, &format!("{path}: {e}"))),
            None => return Err(usage(cmd, text, &format!("{path}: not a folder"))),
        };
        out.push(lp_intake::ingest(source.as_ref(), &options));
    }
    let (Some(new), Some(old)) = (out.pop(), out.pop()) else {
        return Err(usage(cmd, text, "expected an old and a new folder"));
    };
    let catalog = lp_catalog::Catalogue::builtin()
        .map_err(|e| Outcome::Usage(format!("logicproof {cmd}: internal error: {e}")))?;
    let changes = lp_diff::diff(&old.model, &new.model, catalog, &DiffOptions::default())
        .map_err(|e| Outcome::Usage(format!("logicproof {cmd}: internal error: {e}")))?;
    Ok(Pair { old, new, changes })
}

fn project_sems(p: &Pair, cmd: &str) -> Result<(String, String), Outcome> {
    let sem = |i: &Ingested| {
        i.project_sem()
            .map(|h| h.to_hex())
            .map_err(|e| Outcome::Usage(format!("logicproof {cmd}: internal error: {e}")))
    };
    Ok((sem(&p.old)?, sem(&p.new)?))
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
    let p = match load("diff", DIFF_USAGE, &a, io) {
        Ok(p) => p,
        Err(o) => return o,
    };
    let (sem_old, sem_new) = match project_sems(&p, "diff") {
        Ok(x) => x,
        Err(o) => return o,
    };
    let findings = p.old.has_blocking() || p.new.has_blocking();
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
    let Some(reg_path) = &a.register else {
        return usage(cmd, text, "no register given (--register)");
    };
    let register = match read_text(io, cmd, text, reg_path).map(|t| Register::parse(&t)) {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => {
            return usage(
                cmd,
                text,
                &format!("{reg_path} is not valid: {}", e.join("; ")),
            );
        }
        Err(o) => return o,
    };
    let p = match load(cmd, text, &a, io) {
        Ok(p) => p,
        Err(o) => return o,
    };
    let (sem_old, sem_new) = match project_sems(&p, cmd) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let catalog = match lp_catalog::Catalogue::builtin() {
        Ok(c) => c,
        Err(e) => return Outcome::Usage(format!("logicproof {cmd}: internal error: {e}")),
    };
    let opts = ImpactOptions {
        mode,
        graph: lp_graph::GraphOptions {
            kills: !a.no_kills,
            ..lp_graph::GraphOptions::default()
        },
        ..ImpactOptions::default()
    };
    let report = match lp_impact::impact(
        &p.old.model,
        &p.new.model,
        &p.changes,
        &register,
        catalog,
        &opts,
    ) {
        Ok(r) => r,
        Err(e) => return Outcome::Usage(format!("logicproof {cmd}: internal error: {e}")),
    };
    let findings = p.old.has_blocking()
        || p.new.has_blocking()
        || report.unresolved_calls() > 0
        || report
            .functions
            .iter()
            .any(|f| f.verdict != lp_impact::Verdict::NotAffected);
    let out = if a.json {
        let mut o = Object::new();
        o.insert("old_project_sem", sem_old.as_str());
        o.insert("new_project_sem", sem_new.as_str());
        o.insert("register_hash", register.hash().to_hex());
        o.insert("impact", report.to_value());
        o.insert("impact_hash", report.hash());
        to_canonical_string(&Value::Object(o))
    } else {
        format!(
            "old project.sem {sem_old}\nnew project.sem {sem_new}\nanalysis {}\nregister {}\nimpact hash {}\n\n{}",
            lp_ir::ANALYSIS_VERSION,
            register.hash().to_hex(),
            report.hash(),
            report.render_text()
        )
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
                read: &|p| {
                    if p == "reg.json" {
                        Ok(REGISTER.as_bytes().to_vec())
                    } else {
                        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file"))
                    }
                },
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
}
