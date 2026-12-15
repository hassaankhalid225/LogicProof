//! `lp-analyzer`: the analysis worker process.
//!
//! Runs as a separate container with **no network**, a read-only root filesystem, no
//! capabilities, non-root, and **no keys or database credentials** (ADR-0006, NFR-022). It
//! takes jobs from a file spool, runs the analysis-core crates and writes canonical results
//! back with atomic renames; `lp-server` re-hashes and schema-validates every result.
//!
//! Status: skeleton (Phase 3). The spool protocol is specified in ARCHITECTURE §4.2.
#![forbid(unsafe_code)]

use std::process::ExitCode;

/// What the worker should do for a given command line.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Version,
    Help,
    Unknown(String),
}

fn parse(args: &[String]) -> Command {
    match args.first().map(String::as_str) {
        Some("--version" | "-V") => Command::Version,
        None | Some("--help" | "-h") => Command::Help,
        Some(other) => Command::Unknown(other.to_owned()),
    }
}

#[allow(
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "binary entry point"
)]
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args) {
        Command::Version => {
            println!("lp-analyzer {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Command::Help => {
            println!(
                "lp-analyzer {}\n\nAnalysis worker (skeleton). The spool-based job loop is not implemented yet.",
                env!("CARGO_PKG_VERSION")
            );
            ExitCode::SUCCESS
        }
        Command::Unknown(arg) => {
            eprintln!("lp-analyzer: unknown argument: {arg}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_known_flags() {
        assert_eq!(parse(&["--version".into()]), Command::Version);
        assert_eq!(parse(&[]), Command::Help);
        assert_eq!(parse(&["x".into()]), Command::Unknown("x".into()));
    }
}
