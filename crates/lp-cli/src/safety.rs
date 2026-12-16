//! `logicproof safety boundary|suggest|check <folder>`: the safety boundary of a linked
//! project, draft safety-function suggestions, and a register checked against the project
//! (`lp-safety`). Deterministic: no clock, no environment, no network.

use lp_canon::{Value, sha256, to_canonical_string};
use lp_intake::IngestOptions;
use lp_safety::{Boundary, Hints, Register, Resolver};

use crate::{Io, Outcome, i18n};

#[derive(Debug, Default)]
struct Args {
    hints: Option<String>,
    register: Option<String>,
    json: bool,
    folder: Option<String>,
}

fn usage(cmd: &str, msg: &str) -> Outcome {
    i18n::usage_error(&format!("safety {cmd}"), msg)
}

fn parse_args(cmd: &str, args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--hints" | "--register" => {
                let Some(v) = it.next() else {
                    return Err(usage(cmd, &tr!("cli-needs-file", option = arg.as_str())));
                };
                let slot = if arg == "--hints" {
                    &mut a.hints
                } else {
                    &mut a.register
                };
                if slot.replace(v.clone()).is_some() {
                    return Err(usage(cmd, &tr!("cli-given-twice", option = arg.as_str())));
                }
            }
            "--json" => a.json = true,
            "--help" | "-h" => return Err(Outcome::Stdout(tr!("cli-help-safety"))),
            s if s.starts_with('-') => {
                return Err(usage(cmd, &tr!("cli-unknown-option", option = s)));
            }
            s => {
                if a.folder.replace(s.to_owned()).is_some() {
                    return Err(usage(cmd, &tr!("cli-one-folder")));
                }
            }
        }
    }
    Ok(a)
}

fn read_text(io: &Io<'_>, cmd: &str, path: &str) -> Result<(String, String), Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(cmd, &i18n::io_error(path, &e)))?;
    let hash = sha256(&bytes).to_hex();
    String::from_utf8(bytes)
        .map(|t| (t, hash))
        .map_err(|_| usage(cmd, &tr!("cli-not-utf8", path = path)))
}

fn invalid(cmd: &str, path: &str, errors: &[String]) -> Outcome {
    i18n::error(
        &format!("safety {cmd}"),
        &format!(
            "{}\n  {}",
            tr!("cli-invalid-nothing-loaded", path = path),
            errors.join("\n  ")
        ),
    )
}

fn conflicting(cmd: &str, args: &Args) -> Option<Outcome> {
    match cmd {
        "suggest" if args.json => Some(usage(
            cmd,
            &tr!(
                "cli-option-not-for",
                option = "--json",
                command = "safety suggest"
            ),
        )),
        "boundary" if args.register.is_some() => Some(usage(
            cmd,
            &tr!(
                "cli-option-not-for",
                option = "--register",
                command = "safety boundary"
            ),
        )),
        "check" if args.register.is_none() => Some(usage(
            cmd,
            &tr!("cli-required", option = "--register <file>"),
        )),
        _ => None,
    }
}

type Loaded = (Hints, Option<String>, Option<Register>);

/// Reads and validates the hints and register files (all-or-nothing).
fn load(cmd: &str, args: &Args, io: &Io<'_>) -> Result<Loaded, Outcome> {
    let (hints, hints_sha) = match &args.hints {
        Some(path) => {
            let (text, sha) = read_text(io, cmd, path)?;
            let hints = Hints::parse(&text).map_err(|e| invalid(cmd, path, &e))?;
            (hints, Some(sha))
        }
        None => (Hints::none(), None),
    };
    let register = match &args.register {
        Some(path) => {
            let (text, _) = read_text(io, cmd, path)?;
            Some(Register::parse(&text).map_err(|e| invalid(cmd, path, &e))?)
        }
        None => None,
    };
    Ok((hints, hints_sha, register))
}

/// `logicproof safety …`.
#[allow(
    clippy::too_many_lines,
    reason = "one step after the other; the messages made the steps longer (ADR-0048)"
)]
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    let Some(cmd) = args.first().map(String::as_str) else {
        return i18n::usage_error(
            "safety",
            &tr!("cli-no-subcommand", expected = "boundary, suggest, check"),
        );
    };
    if matches!(cmd, "--help" | "-h") {
        return Outcome::Stdout(tr!("cli-help-safety"));
    }
    if !matches!(cmd, "boundary" | "suggest" | "check") {
        return i18n::usage_error(
            "safety",
            &tr!(
                "cli-unknown-subcommand",
                name = cmd,
                expected = "boundary, suggest, check"
            ),
        );
    }
    let args = match parse_args(cmd, args.get(1..).unwrap_or_default()) {
        Ok(parsed) => parsed,
        Err(o) => return o,
    };
    if let Some(o) = conflicting(cmd, &args) {
        return o;
    }
    let (hints, hints_sha, register) = match load(cmd, &args, io) {
        Ok(x) => x,
        Err(o) => return o,
    };
    let Some(path) = args.folder.clone() else {
        return usage(cmd, &tr!("cli-no-folder"));
    };
    let source = match (io.folder)(&path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => {
            return usage(
                cmd,
                &tr!("cli-folder-error", path = path.as_str(), error = e),
            );
        }
        None => return usage(cmd, &tr!("cli-not-folder", path = path.as_str())),
    };
    let options = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    let p = lp_intake::ingest(source.as_ref(), &options);
    let project_sem = match p.project_sem() {
        Ok(h) => h.to_hex(),
        Err(e) => return i18n::internal("safety", &e),
    };
    let blocking = p.has_blocking();
    let boundary = Boundary::compute(&p.model, &hints);
    let resolver = Resolver::new(&p.model);
    let stamp = |v: Value| -> Value {
        let Value::Object(mut o) = v else { return v };
        o.insert("project_sem", project_sem.as_str());
        if let Some(h) = &hints_sha {
            o.insert("hints_sha256", h.as_str());
        }
        Value::Object(o)
    };
    let header = format!(
        "project.sem {project_sem}\n{}",
        hints_sha
            .as_ref()
            .map_or(String::new(), |h| format!("hints sha256 {h}\n"))
    );
    let outcome = |findings: bool, text: String| {
        if findings {
            Outcome::Findings(text)
        } else {
            Outcome::Stdout(text)
        }
    };
    match cmd {
        "boundary" => {
            let blocking = blocking
                || boundary
                    .diagnostics
                    .iter()
                    .any(|d| d.severity == lp_ir::Severity::Blocking);
            if args.json {
                outcome(
                    blocking,
                    to_canonical_string(&stamp(boundary.to_value(&resolver))),
                )
            } else {
                outcome(blocking, format!("{header}{}", boundary.text(&resolver)))
            }
        }
        "suggest" => {
            let reg = lp_safety::suggest(&boundary, &resolver, register.as_ref());
            match reg.to_pretty_json() {
                Ok(t) => outcome(blocking, t),
                Err(e) => i18n::internal("safety", &e),
            }
        }
        _ => {
            let Some(reg) = register else {
                return usage(cmd, &tr!("cli-required", option = "--register <file>"));
            };
            let report = lp_safety::check(&reg, &boundary, &resolver);
            let findings = blocking || report.needs_review();
            if args.json {
                outcome(findings, to_canonical_string(&stamp(report.to_value())))
            } else {
                outcome(findings, format!("{header}{}", report.text()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(rel: &str) -> String {
        format!("{}/../lp-safety/tests/{rel}", env!("CARGO_MANIFEST_DIR"))
    }

    fn run_args(args: &[&str]) -> Outcome {
        let mut v = vec!["safety".to_owned()];
        v.extend(args.iter().map(|s| (*s).to_owned()));
        crate::run(
            &v,
            &Io {
                read: &|p| std::fs::read(p),
                folder: &crate::fs_folder,
            },
        )
    }

    fn text(o: Outcome) -> String {
        match o {
            Outcome::Stdout(t) | Outcome::Findings(t) | Outcome::Usage(t) => t,
            Outcome::Written { .. } => String::new(),
        }
    }

    #[test]
    fn boundary_text_and_json_are_deterministic() {
        let press = fixture("projects/press");
        let hints = fixture("data/press-hints.json");
        let a = run_args(&["boundary", "--hints", &hints, &press]);
        assert!(matches!(a, Outcome::Stdout(_)), "{a:?}");
        assert_eq!(a, run_args(&["boundary", "--hints", &hints, &press]));
        let t = text(a);
        assert!(t.starts_with("project.sem "), "{t}");
        assert!(
            t.lines().nth(1).unwrap().starts_with("hints sha256 "),
            "{t}"
        );
        assert!(t.contains("id=RTG1"), "{t}");
        let j = text(run_args(&["boundary", "--json", "--hints", &hints, &press]));
        assert!(lp_canon::is_canonical(j.as_bytes()).unwrap());
        assert!(j.contains("\"hints_sha256\""), "{j}");
        let without = text(run_args(&["boundary", "--json", &press]));
        assert!(!without.contains("\"hints_sha256\""));
        assert!(without.contains("NOT CONFIRMED") || without.contains("\"confirmed\":false"));
    }

    #[test]
    fn suggest_output_is_a_valid_draft_register() {
        let press = fixture("projects/press");
        let o = run_args(&["suggest", &press]);
        let Outcome::Stdout(json) = o else {
            panic!("{o:?}")
        };
        let reg = Register::parse(&json).unwrap();
        assert!(!reg.safety_functions.is_empty());
        assert!(
            reg.safety_functions
                .iter()
                .all(|s| s.status == lp_safety::register::Status::Draft)
        );
    }

    #[test]
    fn check_reports_findings_with_exit_1() {
        let press = fixture("projects/press");
        let hints = fixture("data/press-hints.json");
        let reg = fixture("data/press-register.json");
        let o = run_args(&["check", "--hints", &hints, "--register", &reg, &press]);
        let Outcome::Findings(t) = o else {
            panic!("{o:?}")
        };
        assert!(t.contains("register sf.register "), "{t}");
        assert!(t.contains("criteria.unresolved-ref"), "{t}");
        let j = run_args(&[
            "check",
            "--json",
            "--hints",
            &hints,
            "--register",
            &reg,
            &press,
        ]);
        let Outcome::Findings(j) = j else {
            panic!("{j:?}")
        };
        assert!(lp_canon::is_canonical(j.as_bytes()).unwrap());
    }

    #[test]
    fn usage_errors_exit_2() {
        let press = fixture("projects/press");
        let reg = fixture("data/press-register.json");
        let bad: &[&[&str]] = &[
            &[],
            &["frobnicate", "x"],
            &["boundary"],
            &["boundary", "--frob", "x"],
            &["boundary", "a", "b"],
            &["boundary", "--register", &reg, &press],
            &["suggest", "--json", &press],
            &["check", &press],
            &["check", "--register", "/nonexistent/reg.json", &press],
            &["boundary", "--hints", &reg, &press],
            &["check", "--register", &press, &press],
            &["boundary", "/nonexistent/folder"],
        ];
        for args in bad {
            let o = run_args(args);
            assert!(matches!(o, Outcome::Usage(_)), "{args:?}: {o:?}");
        }
        assert!(matches!(run_args(&["--help"]), Outcome::Stdout(_)));
        assert!(matches!(run_args(&["check", "--help"]), Outcome::Stdout(_)));
    }

    #[test]
    fn invalid_register_is_not_loaded() {
        // Strict parsing is covered in lp-safety; here only the all-or-nothing message.
        let o = run_args(&[
            "check",
            "--register",
            &fixture("data/press-hints.json"),
            &fixture("projects/press"),
        ]);
        let Outcome::Usage(t) = o else {
            panic!("{o:?}")
        };
        assert!(t.contains("nothing was loaded"), "{t}");
        assert!(t.lines().count() >= 2, "{t}");
    }

    #[test]
    fn usage_uses_decision_support_wording() {
        let lower = tr!("cli-help-safety").to_lowercase();
        for banned in ["certif", "guarantee", "ensures", "proves"] {
            assert!(!lower.contains(banned), "banned word {banned}");
        }
    }
}
