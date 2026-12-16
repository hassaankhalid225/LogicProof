//! `lp-analyzer`: the analysis worker process (ADR-0006, NFR-022).
//!
//! `lp-server` starts one process per job: `lp-analyzer run <job folder>`. The process reads
//! only its job folder, writes only `<job folder>/out.tmp` and `out/`, opens no network
//! socket, reads no key, no environment variable and no clock. See `DESIGN_NOTES.md`.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

const USAGE: &str = "\
USAGE:
    lp-analyzer run <job-folder>
    lp-analyzer --version

Analyses one job written by lp-server (job.json and blobs/ in the job folder) and writes
out/result.json, out/binding.json and out/summary.json, or out/error.json if the job is
refused. Started by lp-server; not meant to be run by hand.

EXIT CODES:
    0  analysed (out/ has the result)
    2  usage error
    3  refused (out/error.json says why)
    other, or a signal: crashed (the server reports analysis.crashed)";

/// What the worker should do for a given command line.
#[derive(Debug, PartialEq, Eq)]
enum Command {
    Version,
    Help,
    Run(PathBuf),
    Unknown(String),
}

fn parse(args: &[String]) -> Command {
    match args {
        [v] if v == "--version" || v == "-V" => Command::Version,
        [] => Command::Help,
        [h] if h == "--help" || h == "-h" => Command::Help,
        [run, dir] if run == "run" => Command::Run(PathBuf::from(dir)),
        _ => Command::Unknown(args.join(" ")),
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
            println!("lp-analyzer {}\n\n{USAGE}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Command::Run(dir) => match lp_analyzer::run_job(&dir) {
            Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
            Err(e) => {
                eprintln!("lp-analyzer: cannot write the output: {}", e.kind());
                ExitCode::from(1)
            }
        },
        Command::Unknown(arg) => {
            eprintln!("lp-analyzer: unknown arguments: {arg}\n\n{USAGE}");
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
        assert_eq!(
            parse(&["run".into(), "j".into()]),
            Command::Run(PathBuf::from("j"))
        );
        assert_eq!(parse(&["x".into()]), Command::Unknown("x".into()));
        assert_eq!(parse(&["run".into()]), Command::Unknown("run".into()));
    }
}
