//! `logicproof rules list|check`: the catalogue of the safety rule set and the rule checks of
//! one version, or of two versions with their changes (`lp-rules`, ADR-0036). Rules flag
//! patterns for review; they never change a verdict. Deterministic: no clock, no environment,
//! no network.

use std::fmt::Write as _;

use lp_canon::{Object, Value, to_canonical_string};
use lp_rules::{RuleReport, RuleSet};
use lp_safety::{Hints, Register};

use crate::{Io, Outcome, i18n};

fn usage(msg: &str) -> Outcome {
    i18n::usage_error("rules", msg)
}

fn internal(e: impl std::fmt::Display) -> Outcome {
    i18n::internal("rules", &e)
}

/// `logicproof rules …`.
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    match args.first().map(String::as_str) {
        None | Some("--help" | "-h") => Outcome::Stdout(tr!("cli-help-rules")),
        Some("list") => list(args.get(1..).unwrap_or_default()),
        Some("check") => check(args.get(1..).unwrap_or_default(), io),
        Some(other) => usage(&tr!(
            "cli-unknown-subcommand",
            name = other,
            expected = "list, check"
        )),
    }
}

fn list(args: &[String]) -> Outcome {
    let mut json = false;
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "--help" | "-h" => return Outcome::Stdout(tr!("cli-help-rules")),
            s => return usage(&tr!("cli-unknown-argument", argument = s)),
        }
    }
    let set = match RuleSet::builtin() {
        Ok(s) => s,
        Err(e) => return internal(e),
    };
    if json {
        match set.catalogue_value() {
            Ok(v) => Outcome::Stdout(to_canonical_string(&v)),
            Err(e) => internal(e),
        }
    } else {
        Outcome::Stdout(set.catalogue_text())
    }
}

#[derive(Debug, Default)]
struct Args {
    register: Option<String>,
    hints: Option<String>,
    json: bool,
    /// `--max-graph-nodes`, `--is-clone-budget` (ADR-0060).
    limits: crate::limits::Flags,
    folders: Vec<String>,
}

fn parse(args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut flag_value = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| tr!("cli-needs-value", option = name))
        };
        match a.limits.take(arg, &mut flag_value) {
            Ok(true) => continue,
            Ok(false) => {}
            Err(m) => return Err(usage(&m)),
        }
        match arg.as_str() {
            "--register" | "--hints" => {
                let Some(v) = it.next() else {
                    return Err(usage(&tr!("cli-needs-file", option = arg.as_str())));
                };
                let slot = if arg == "--register" {
                    &mut a.register
                } else {
                    &mut a.hints
                };
                if slot.replace(v.clone()).is_some() {
                    return Err(usage(&tr!("cli-given-twice", option = arg.as_str())));
                }
            }
            "--json" => a.json = true,
            "--help" | "-h" => return Err(Outcome::Stdout(tr!("cli-help-rules"))),
            s if s.starts_with('-') => return Err(usage(&tr!("cli-unknown-option", option = s))),
            s => a.folders.push(s.to_owned()),
        }
    }
    if a.register.is_none() {
        return Err(usage(&tr!("cli-required", option = "--register <file>")));
    }
    if !(1..=2).contains(&a.folders.len()) {
        return Err(usage(&tr!("cli-one-or-two-folders")));
    }
    Ok(a)
}

fn read_text(io: &Io<'_>, path: &str) -> Result<String, Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(&i18n::io_error(path, &e)))?;
    String::from_utf8(bytes).map_err(|_| usage(&tr!("cli-not-utf8", path = path)))
}

fn ingest(io: &Io<'_>, path: &str, hints: &Hints) -> Result<lp_intake::Ingested, Outcome> {
    let source = match (io.folder)(path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => return Err(usage(&tr!("cli-folder-error", path = path, error = e))),
        None => return Err(usage(&tr!("cli-not-folder", path = path))),
    };
    Ok(lp_pipeline::ingest(source.as_ref(), hints))
}

fn check(args: &[String], io: &Io<'_>) -> Outcome {
    let opts = match parse(args) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let loaded = (|| {
        let reg_path = opts.register.as_deref().unwrap_or_default();
        let register = Register::parse(&read_text(io, reg_path)?).map_err(|e| {
            usage(&tr!(
                "cli-invalid-file",
                path = reg_path,
                errors = e.join("; ")
            ))
        })?;
        let hints = match &opts.hints {
            Some(p) => Hints::parse(&read_text(io, p)?).map_err(|e| {
                usage(&tr!(
                    "cli-invalid-file",
                    path = p.as_str(),
                    errors = e.join("; ")
                ))
            })?,
            None => Hints::none(),
        };
        Ok::<_, Outcome>((register, hints))
    })();
    let (register, hints) = match loaded {
        Ok(x) => x,
        Err(o) => return o,
    };
    let (report, blocking, sems) = if let [old, new] = opts.folders.as_slice() {
        let (vold, vnew) = match (ingest(io, old, &hints), ingest(io, new, &hints)) {
            (Ok(x), Ok(y)) => (x, y),
            (Err(e), _) | (_, Err(e)) => return e,
        };
        let pair = match lp_pipeline::Pair::new(vold, vnew) {
            Ok(p) => p,
            Err(e) => return internal(e),
        };
        let sems = match pair.project_sems() {
            Ok((so, sn)) => vec![
                ("old_project_sem", so.to_hex()),
                ("new_project_sem", sn.to_hex()),
            ],
            Err(e) => return internal(e),
        };
        let blocking = pair.has_blocking();
        let run = match lp_pipeline::analyse_with_rules(
            pair,
            register,
            None,
            lp_pipeline::Options {
                limits: opts.limits.limits(),
                ..lp_pipeline::Options::default()
            },
            Some(&hints),
        ) {
            Ok(r) => r,
            Err(e) => return i18n::pipeline_error("rules", &e),
        };
        let Some(report) = run.report.rules else {
            return internal(tr!("cli-rules-did-not-run"));
        };
        (report, blocking, sems)
    } else {
        let Some(path) = opts.folders.first() else {
            return usage(&tr!("cli-no-folder"));
        };
        let ing = match ingest(io, path, &hints) {
            Ok(i) => i,
            Err(o) => return o,
        };
        let sem = match ing.project_sem() {
            Ok(s) => s.to_hex(),
            Err(e) => return internal(e),
        };
        let (set, catalog) = match (RuleSet::builtin(), lp_pipeline::catalogue()) {
            (Ok(s), Ok(c)) => (s, c),
            (Err(e), _) => return internal(e),
            (_, Err(e)) => return internal(e),
        };
        let report = match lp_rules::check_version(
            set,
            &ing.model,
            catalog,
            &register,
            &hints,
            &lp_pipeline::graph_options(true, opts.limits.limits()),
        ) {
            Ok(r) => r,
            Err(e) => return i18n::graph_error("rules", &e),
        };
        (report, ing.has_blocking(), vec![("project_sem", sem)])
    };
    let limits = lp_pipeline::graph_options(true, opts.limits.limits()).non_default_limits();
    let text = render(&report, &sems, limits.as_ref(), opts.json);
    if blocking || report.needs_review() {
        Outcome::Findings(text)
    } else {
        Outcome::Stdout(text)
    }
}

fn render(
    report: &RuleReport,
    sems: &[(&str, String)],
    limits: Option<&lp_graph::GraphLimits>,
    json: bool,
) -> String {
    if json {
        let mut o = Object::new();
        for (k, v) in sems {
            o.insert(*k, v.as_str());
        }
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        // Only when a graph size setting is not the default (ADR-0060).
        if let Some(l) = limits {
            o.insert("limits", l.to_value());
        }
        o.insert("rules", report.to_value());
        o.insert("rules_hash", report.hash());
        return to_canonical_string(&Value::Object(o));
    }
    let mut t = String::new();
    for (k, v) in sems {
        let _ = writeln!(
            t,
            "{} {v}",
            k.replace('_', " ").replace("project sem", "project.sem")
        );
    }
    let limits = limits
        .map(|l| format!("graph limits {}\n", l.text()))
        .unwrap_or_default();
    let _ = write!(
        t,
        "analysis {}\n{limits}rules hash {}\n\n{}",
        lp_ir::ANALYSIS_VERSION,
        report.hash(),
        report.render_text()
    );
    t
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]
    use super::*;
    use crate::FolderResult;

    const OLD: &str = "ORGANIZATION_BLOCK \"Main\"\nBEGIN\n  \"Bypass_Door\" := \"hmi_btn\";\n  \"Q_SF1\" := (\"a\" AND \"b\") OR \"Bypass_Door\";\n  \"lamp\" := \"c\";\nEND_ORGANIZATION_BLOCK\n";

    fn tags() -> String {
        let mut s = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-cli rules). Not a TIA Portal export. -->\n<Document><Engineering version=\"V19\" /><SW.Tags.PlcTagTable ID=\"0\"><AttributeList><Name>IO</Name></AttributeList><ObjectList>",
        );
        for (i, (n, a)) in [
            ("a", "%I0.0"),
            ("b", "%I0.1"),
            ("c", "%I0.2"),
            ("hmi_btn", "%M0.0"),
            ("Bypass_Door", "%M0.1"),
            ("Q_SF1", "%Q0.0"),
            ("lamp", "%Q0.1"),
        ]
        .iter()
        .enumerate()
        {
            let _ = write!(
                s,
                "<SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
                i + 1
            );
        }
        s.push_str("</ObjectList></SW.Tags.PlcTagTable></Document>\n");
        s
    }

    const REGISTER: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
        {"id":"SF-1","name":"Interlock","outputs":[{"ref":"\"Q_SF1\""}],"status":"confirmed",
         "confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

    const HINTS: &str = r#"{"schema":"logicproof.model-hints/1",
        "external_access":{"writable":["\"hmi_btn\""],"complete":true}}"#;

    fn file(p: &str) -> std::io::Result<Vec<u8>> {
        match p {
            "reg.json" => Ok(REGISTER.as_bytes().to_vec()),
            "hints.json" => Ok(HINTS.as_bytes().to_vec()),
            _ => Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file")),
        }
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
            let mut m = lp_intake::MemSource::new();
            m.file("main.scl", src.into_bytes());
            m.file("PLC tags/IO.xml", tags().into_bytes());
            Some(Ok(Box::new(m) as Box<dyn lp_intake::Source>))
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
            Outcome::Stdout(s) | Outcome::Findings(s) | Outcome::Usage(s) => s,
            Outcome::Written { .. } => "",
        }
    }

    #[test]
    fn list_prints_the_catalogue() {
        let o = run_args(&["rules", "list"], OLD);
        assert!(matches!(o, Outcome::Stdout(_)), "{o:?}");
        for id in [
            "RC-01",
            "RC-02",
            "RC-03",
            "RC-04",
            "logicproof.safety-rules",
            "2026.1",
        ] {
            assert!(text(&o).contains(id), "{id}: {}", text(&o));
        }
        let j = run_args(&["rules", "list", "--json"], OLD);
        assert!(lp_canon::is_canonical(text(&j).as_bytes()).unwrap());
        assert_eq!(j, run_args(&["rules", "list", "--json"], OLD));
    }

    #[test]
    fn check_one_folder_flags_and_says_what_was_not_checked() {
        let o = run_args(&["rules", "check", "--register", "reg.json", "new"], OLD);
        assert!(matches!(o, Outcome::Findings(_)), "{o:?}");
        let t = text(&o);
        assert!(t.contains("RC-02 high blocking [SF-1]"), "{t}");
        assert!(
            t.contains("RC-01 v1 external-write-on-safety-path: not-checked"),
            "{t}"
        );
        assert!(
            t.contains("RC-04 v1 timer-preset-change-on-safety-path: not-checked"),
            "{t}"
        );
        let h = run_args(
            &[
                "rules",
                "check",
                "--hints",
                "hints.json",
                "--register",
                "reg.json",
                "new",
            ],
            OLD,
        );
        assert!(
            text(&h).contains("RC-01 high blocking [SF-1]: \"hmi_btn\""),
            "{}",
            text(&h)
        );
    }

    #[test]
    fn check_two_folders_runs_rc04_and_is_deterministic() {
        let new = OLD.replace("\"lamp\" := \"c\"", "\"lamp\" := \"a\"");
        let args = [
            "rules",
            "check",
            "--json",
            "--register",
            "reg.json",
            "old",
            "new",
        ];
        let a = run_args(&args, &new);
        let b = run_args(&args, &new);
        assert_eq!(a, b);
        assert!(lp_canon::is_canonical(text(&a).as_bytes()).unwrap());
        assert!(text(&a).contains("\"old_project_sem\""));
        assert!(
            text(&a).contains("\"id\":\"RC-04\",\"name\":\"timer-preset-change-on-safety-path\",\"not_checked\":[],\"reason\":\"\",\"status\":\"checked\""),
            "{}",
            text(&a)
        );
    }

    #[test]
    fn usage_errors() {
        for args in [
            &["rules", "check", "new"][..],
            &["rules", "check", "--register", "reg.json"],
            &["rules", "check", "--register", "reg.json", "a", "b", "c"],
            &["rules", "frobnicate"],
            &["rules", "list", "--nope"],
            &["rules", "check", "--register", "missing.json", "new"],
        ] {
            assert!(matches!(run_args(args, OLD), Outcome::Usage(_)), "{args:?}");
        }
    }

    #[test]
    fn usage_text_uses_decision_support_wording() {
        assert!(crate::evidence::tests::banned_words(&tr!("cli-help-rules")).is_empty());
        let o = run_args(&["rules", "check", "--register", "reg.json", "new"], OLD);
        assert!(
            crate::evidence::tests::banned_words(text(&o)).is_empty(),
            "{}",
            text(&o)
        );
    }
}
