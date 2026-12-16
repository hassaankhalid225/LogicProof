//! `lp-analyzer`: the analysis worker process (ADR-0006, NFR-022).
//!
//! `lp-server` starts one process per job: `lp-analyzer run <job folder>`. The process reads
//! only its job folder, writes only `<job folder>/out.tmp` and `out/`, opens no network
//! socket, reads no key, no environment variable and no clock. See `DESIGN_NOTES.md`.
#![forbid(unsafe_code)]

use std::path::PathBuf;
use std::process::ExitCode;

use lp_analyzer::sandbox::Mode;
use lp_analyzer::{CacheOptions, RunOptions};

/// Default size limit of a project's result cache (MiB).
const DEFAULT_CACHE_MIB: u64 = 2048;

const USAGE: &str = "\
USAGE:
    lp-analyzer run <job-folder> [--sandbox required|best-effort]
                    [--max-memory-mib <n>] [--max-output-mib <n>] [--max-cpu-secs <n>]
                    [--cache <dir> [--cache-max-mib <n>]]
    lp-analyzer render <job-folder> [--sandbox required|best-effort]
                    [--max-memory-mib <n>] [--max-output-mib <n>] [--max-cpu-secs <n>]
    lp-analyzer sandbox-status [--sandbox required|best-effort]
    lp-analyzer --version

run             Analyses one job written by lp-server (job.json and blobs/ in the job folder)
                and writes out/result.json, out/binding.json and out/summary.json, or
                out/error.json if the job is refused. Started by lp-server; not meant to be
                run by hand. Before reading the job it applies the operating-system sandbox
                (Linux: Landlock, seccomp, resource limits; Windows: Job Object, privileges,
                low integrity, never reported as enforced). --sandbox required (the default)
                refuses the job with sandbox.unavailable if a core layer cannot be enforced;
                best-effort runs it and reports the gaps in out/summary.json.
                --cache <dir> uses the project's result cache in <dir> (lp-incr): a job
                with the same inputs, options and analyzer build as an earlier one gets that
                job's result (summary.json says cache hit); --cache-max-mib (after --cache,
                default 2048) bounds the folder, oldest entries first.
render          Draws the LAD/FBD networks of one program version for a release pack built by
                lp-server (a drawing job: job.json and blobs/) and writes out/drawings.json,
                or out/error.json if the job is refused. Same sandbox and limits as run, no
                cache. Started by lp-server; not meant to be run by hand.
sandbox-status  Applies the sandbox to this process alone and prints what the system enforces
                (JSON). Exit 0, or 3 when --sandbox required (the default) cannot be met.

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
    Run(PathBuf, RunOptions),
    Render(PathBuf, RunOptions),
    Status(Mode),
    Unknown(String),
}

fn mib(v: &str) -> Option<u64> {
    v.parse::<u64>()
        .ok()
        .filter(|n| (1..=1024 * 1024).contains(n))
}

fn secs(v: &str) -> Option<u64> {
    v.parse::<u64>()
        .ok()
        .filter(|n| (1..=1_000_000).contains(n))
}

fn parse(args: &[String]) -> Command {
    let unknown = || Command::Unknown(args.join(" "));
    match args {
        [v] if v == "--version" || v == "-V" => Command::Version,
        [] => Command::Help,
        [h] if h == "--help" || h == "-h" => Command::Help,
        [cmd, dir, rest @ ..] if (cmd == "run" || cmd == "render") && !dir.starts_with("--") => {
            let render = cmd == "render";
            let mut o = RunOptions::default();
            let mut it = rest.iter();
            while let Some(flag) = it.next() {
                let Some(v) = it.next() else {
                    return unknown();
                };
                match flag.as_str() {
                    "--sandbox" => match Mode::parse(v) {
                        Some(m) => o.sandbox = m,
                        None => return unknown(),
                    },
                    "--max-memory-mib" => match mib(v) {
                        Some(n) => o.max_memory_mib = Some(n),
                        None => return unknown(),
                    },
                    "--max-output-mib" => match mib(v) {
                        Some(n) => o.max_output_mib = Some(n),
                        None => return unknown(),
                    },
                    "--max-cpu-secs" => match secs(v) {
                        Some(n) => o.max_cpu_secs = Some(n),
                        None => return unknown(),
                    },
                    "--cache" if !render && !v.is_empty() && !v.starts_with("--") => {
                        let max_mib = o.cache.as_ref().map_or(DEFAULT_CACHE_MIB, |c| c.max_mib);
                        o.cache = Some(CacheOptions {
                            dir: PathBuf::from(v),
                            max_mib,
                        });
                    }
                    "--cache-max-mib" => match (mib(v), o.cache.as_mut()) {
                        (Some(n), Some(c)) => c.max_mib = n,
                        _ => return unknown(),
                    },
                    _ => return unknown(),
                }
            }
            if render {
                Command::Render(PathBuf::from(dir), o)
            } else {
                Command::Run(PathBuf::from(dir), o)
            }
        }
        [s] if s == "sandbox-status" => Command::Status(Mode::Required),
        [s, f, m] if s == "sandbox-status" && f == "--sandbox" => {
            Mode::parse(m).map_or_else(unknown, Command::Status)
        }
        _ => unknown(),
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
        Command::Run(dir, opts) => match lp_analyzer::run_job(&dir, &opts) {
            Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
            Err(e) => {
                eprintln!("lp-analyzer: cannot write the output: {}", e.kind());
                ExitCode::from(1)
            }
        },
        Command::Render(dir, opts) => match lp_analyzer::render::render_job(&dir, &opts) {
            Ok(code) => ExitCode::from(u8::try_from(code).unwrap_or(1)),
            Err(e) => {
                eprintln!("lp-analyzer: cannot write the output: {}", e.kind());
                ExitCode::from(1)
            }
        },
        Command::Status(mode) => {
            let report = lp_analyzer::sandbox_status(mode);
            match lp_spool::output::canonical(&report) {
                Ok(b) => println!("{}", String::from_utf8_lossy(&b)),
                Err(e) => {
                    eprintln!("lp-analyzer: {e}");
                    return ExitCode::from(1);
                }
            }
            if mode == Mode::Required && !report.enforced {
                eprintln!("lp-analyzer: sandbox required but {}", report.one_line());
                ExitCode::from(3)
            } else {
                ExitCode::SUCCESS
            }
        }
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
            Command::Run(PathBuf::from("j"), RunOptions::default())
        );
        let a: Vec<String> = [
            "run",
            "j",
            "--sandbox",
            "best-effort",
            "--max-memory-mib",
            "64",
            "--max-output-mib",
            "8",
            "--max-cpu-secs",
            "1800",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            parse(&a),
            Command::Run(
                PathBuf::from("j"),
                RunOptions {
                    sandbox: Mode::BestEffort,
                    max_memory_mib: Some(64),
                    max_output_mib: Some(8),
                    max_cpu_secs: Some(1800),
                    cache: None,
                }
            )
        );
        for bad in [
            &["run", "j", "--sandbox", "off"][..],
            &["run", "j", "--sandbox"],
            &["run", "j", "--max-memory-mib", "0"],
            &["run", "j", "--max-cpu-secs", "0"],
            &["run", "--sandbox", "required"],
            &["sandbox-status", "--sandbox", "none"],
            &["run", "j", "--cache-max-mib", "64"],
            &["run", "j", "--cache", "--sandbox"],
            &["run", "j", "--cache"],
        ] {
            let a: Vec<String> = bad.iter().map(|s| (*s).to_owned()).collect();
            assert!(matches!(parse(&a), Command::Unknown(_)), "{bad:?}");
        }
        assert_eq!(
            parse(&["sandbox-status".into()]),
            Command::Status(Mode::Required)
        );
        let c: Vec<String> = [
            "run",
            "j",
            "--cache",
            "/data/cache/p1",
            "--cache-max-mib",
            "64",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(
            parse(&c),
            Command::Run(
                PathBuf::from("j"),
                RunOptions {
                    cache: Some(CacheOptions {
                        dir: PathBuf::from("/data/cache/p1"),
                        max_mib: 64
                    }),
                    ..RunOptions::default()
                }
            )
        );
        let c: Vec<String> = ["run", "j", "--cache", "d"].map(String::from).to_vec();
        assert!(matches!(
            parse(&c),
            Command::Run(
                _,
                RunOptions {
                    cache: Some(CacheOptions {
                        max_mib: DEFAULT_CACHE_MIB,
                        ..
                    }),
                    ..
                }
            )
        ));
        assert_eq!(parse(&["x".into()]), Command::Unknown("x".into()));
        assert_eq!(parse(&["run".into()]), Command::Unknown("run".into()));
    }

    #[test]
    fn parses_render_jobs_without_a_cache() {
        let r: Vec<String> = ["render", "j", "--sandbox", "best-effort"]
            .map(String::from)
            .to_vec();
        assert_eq!(
            parse(&r),
            Command::Render(
                PathBuf::from("j"),
                RunOptions {
                    sandbox: Mode::BestEffort,
                    ..RunOptions::default()
                }
            )
        );
        let r: Vec<String> = ["render", "j", "--cache", "d"].map(String::from).to_vec();
        assert!(matches!(parse(&r), Command::Unknown(_)));
    }
}
