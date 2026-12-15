//! `logicproof`: the LogicProof command-line interface.
//!
//! Two modes (ARCHITECTURE §13.3):
//! - **Local (laptop) mode:** full analysis in-process with the same crates as the analyzer,
//!   so laptop and server results have the same output hash.
//! - **Client mode:** `logicproof --server https://… push|fetch|status` with a scoped token.
//!
//! Outputs: canonical JSON, SARIF 2.1.0 and an HTML report. Exit codes per FR-080.
//!
//! Status: skeleton (Phase 3). Only `--version` and `--help` exist.
#![forbid(unsafe_code)]

use std::process::ExitCode;

const HELP: &str = "\
logicproof: flags which safety functions a PLC code change may affect and produces
evidence for review by a qualified person.

USAGE:
    logicproof [--version | --help]

Status: skeleton. Analysis commands arrive with milestones M1-M6.";

/// Outcome of running the CLI with the given arguments: exit code and text for stdout or stderr.
#[derive(Debug, PartialEq, Eq)]
enum Outcome {
    Stdout(String),
    Usage(String),
}

fn run(args: &[String]) -> Outcome {
    match args.first().map(String::as_str) {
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
    match run(&args) {
        Outcome::Stdout(text) => {
            println!("{text}");
            ExitCode::SUCCESS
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
