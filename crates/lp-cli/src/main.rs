//! `logicproof`: the LogicProof command-line interface.
//!
//! Two modes (ARCHITECTURE §13.3):
//! - **Local (laptop) mode:** full analysis in-process with the same crates as the analyzer,
//!   so laptop and server results have the same output hash.
//! - **Client mode:** `logicproof --server https://… push|fetch|status` with a scoped token.
//!
//! Outputs: canonical JSON, SARIF 2.1.0 and an HTML report. Exit codes per FR-080.
//!
//! Status: `--version`, `--help` and `ir` (lower one ST/SCL file to IR, M1; SIMATIC SD
//! `.s7dcl`/`.s7res`, M2) exist.
#![forbid(unsafe_code)]

mod ir;

use std::process::ExitCode;

const HELP: &str = "\
logicproof: flags which safety functions a PLC code change may affect and produces
evidence for review by a qualified person.

USAGE:
    logicproof [--version | --help]
    logicproof ir [OPTIONS] <file>     lower an ST/SCL or SIMATIC SD file to IR
                                       (see `logicproof ir --help`)

Status: early. Analysis commands arrive with milestones M1-M6.";

/// Outcome of running the CLI with the given arguments: exit code and text for stdout or stderr.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    /// Success: text on stdout, exit 0.
    Stdout(String),
    /// Result with findings (blocking diagnostics): text on stdout, exit 1.
    Findings(String),
    /// Usage or I/O error: text on stderr, exit 2.
    Usage(String),
}

fn run(args: &[String], read: &dyn Fn(&str) -> std::io::Result<Vec<u8>>) -> Outcome {
    match args.first().map(String::as_str) {
        Some("ir") => match args.get(1).map(String::as_str) {
            Some("--help" | "-h") => Outcome::Stdout(ir::USAGE.to_owned()),
            _ => ir::run(args.get(1..).unwrap_or_default(), read),
        },
        Some("--version" | "-V") => {
            Outcome::Stdout(format!("logicproof {}", env!("CARGO_PKG_VERSION")))
        }
        None | Some("--help" | "-h") => Outcome::Stdout(HELP.to_owned()),
        Some(other) => Outcome::Usage(format!("logicproof: unknown argument: {other}\n\n{HELP}")),
    }
}

#[allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "binary entry point"
)]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args, &|p| std::fs::read(p)) {
        Outcome::Stdout(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Outcome::Findings(text) => {
            println!("{text}");
            ExitCode::from(1)
        }
        Outcome::Usage(text) => {
            eprintln!("{text}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn no_files(_: &str) -> std::io::Result<Vec<u8>> {
        Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file"))
    }

    fn run(args: &[String]) -> Outcome {
        super::run(args, &no_files)
    }

    fn run_with(args: &[&str], name: &str, text: &str) -> Outcome {
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let name = name.to_owned();
        let bytes = text.as_bytes().to_vec();
        super::run(&args, &move |p: &str| {
            if p == name {
                Ok(bytes.clone())
            } else {
                Err(std::io::Error::new(std::io::ErrorKind::NotFound, "no file"))
            }
        })
    }

    const FB: &str = "FUNCTION_BLOCK \"Fb\"\nVAR_INPUT a : BOOL; END_VAR\nVAR_OUTPUT q : BOOL; END_VAR\nBEGIN\n  #q := #a AND NOT #q;\nEND_FUNCTION_BLOCK\n";

    #[test]
    fn ir_prints_canonical_json_deterministically() {
        let a = run_with(&["ir", "fb.scl"], "fb.scl", FB);
        let b = run_with(&["ir", "fb.scl"], "fb.scl", FB);
        assert_eq!(a, b);
        let Outcome::Stdout(text) = a else {
            panic!("expected success, got {a:?}")
        };
        assert!(lp_canon::is_canonical(text.as_bytes()).unwrap());
        assert!(text.contains("\"unit.sem\""));
    }

    #[test]
    fn ir_hashes_ignore_comments_and_layout() {
        let other = FB
            .replace("BEGIN\n", "BEGIN // start\n")
            .replace("  #q", "#q");
        let a = run_with(&["ir", "--hashes", "fb.scl"], "fb.scl", FB);
        let b = run_with(&["ir", "--hashes", "fb.scl"], "fb.scl", &other);
        assert_eq!(a, b);
        let c = run_with(
            &["ir", "--hashes", "fb.scl"],
            "fb.scl",
            &FB.replace("AND NOT", "OR NOT"),
        );
        assert_ne!(a, c);
    }

    #[test]
    fn ir_reports_blocking_diagnostics_with_exit_1() {
        let broken = FB.replace("#q := #a AND NOT #q;", "#q := #a AND ;");
        assert!(matches!(
            run_with(&["ir", "fb.scl"], "fb.scl", &broken),
            Outcome::Findings(_)
        ));
    }

    #[test]
    fn ir_dump_and_errors() {
        let Outcome::Stdout(d) = run_with(&["ir", "--dump", "fb.scl"], "fb.scl", FB) else {
            panic!("dump")
        };
        assert!(d.contains("#q := and(#a, not(#q))"), "{d}");
        assert!(matches!(run(&["ir".into()]), Outcome::Usage(_)));
        assert!(matches!(
            run(&["ir".into(), "missing.scl".into()]),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run(&["ir".into(), "--dump".into(), "--hashes".into(), "x".into()]),
            Outcome::Usage(_)
        ));
        assert!(matches!(
            run(&["ir".into(), "--help".into()]),
            Outcome::Stdout(_)
        ));
    }

    #[test]
    fn version_prints_package_version() {
        assert_eq!(
            run(&["--version".into()]),
            Outcome::Stdout(format!("logicproof {}", env!("CARGO_PKG_VERSION")))
        );
    }

    #[test]
    fn unknown_argument_is_a_usage_error() {
        assert!(matches!(run(&["--frobnicate".into()]), Outcome::Usage(_)));
    }

    #[test]
    fn help_uses_decision_support_wording() {
        let Outcome::Stdout(text) = run(&[]) else {
            panic!("help must go to stdout")
        };
        assert!(text.contains("flags"));
        for banned in ["certif", "guarantee", "ensures", "proves"] {
            assert!(
                !text.to_lowercase().contains(banned),
                "banned word {banned}"
            );
        }
    }
}
