//! `logicproof safety boundary|suggest|check <folder>`: the safety boundary of a linked
//! project, draft safety-function suggestions, and a register checked against the project
//! (`lp-safety`). Deterministic: no clock, no environment, no network.

use lp_canon::{Value, sha256, to_canonical_string};
use lp_intake::IngestOptions;
use lp_safety::{Boundary, Hints, Register, Resolver};

use crate::{Io, Outcome};

/// Usage text of `safety`.
pub(crate) const USAGE: &str = "\
USAGE:
    logicproof safety boundary [--hints <file>] [--json] <folder>
    logicproof safety suggest [--hints <file>] [--register <file>] <folder>
    logicproof safety check [--hints <file>] [--json] --register <file> <folder>

boundary  Lists the safety boundary of a folder of exports linked into one project: F-blocks,
          F-DBs, F-I/O (confirmed or candidate), F-runtime groups (confirmed or inferred), the
          standard data read by the safety program (compare with the safety summary list of
          standard tags) and standard data written by safety code, each with the ops that
          give the evidence.
suggest   Prints a register (JSON) with draft safety functions suggested by fixed rules, each
          with rule id, confidence and rationale. Drafts are never used for analysis until a
          person sets status to confirmed. With --register, the existing functions are kept
          and only safety outputs that no function lists get suggestions.
check     Checks a register against the project: unknown references, safety outputs in no
          confirmed function, functions without outputs or tests, unconfirmed F-runtime
          groups. Prints the register hash and the slicing criteria of confirmed functions.

OPTIONS:
    --hints <file>      Model hints (OB kinds, F-runtime groups, F-I/O channels); see
                        crates/lp-safety/REGISTER_FORMAT.md
    --register <file>   Safety-function register (JSON)
    --json              Canonical JSON instead of text

EXIT CODES:
    0  done; nothing needs review (check: no warning or blocking finding)
    1  done, with findings to review (check: any warning or blocking finding; all: blocking
       project diagnostics)
    2  usage or I/O error, or an invalid hints or register file";

#[derive(Debug, Default)]
struct Args {
    hints: Option<String>,
    register: Option<String>,
    json: bool,
    folder: Option<String>,
}

fn usage(cmd: &str, msg: &str) -> Outcome {
    Outcome::Usage(format!("logicproof safety {cmd}: {msg}\n\n{USAGE}"))
}

fn parse_args(cmd: &str, args: &[String]) -> Result<Args, Outcome> {
    let mut a = Args::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--hints" | "--register" => {
                let Some(v) = it.next() else {
                    return Err(usage(cmd, &format!("{arg} needs a file")));
                };
                let slot = if arg == "--hints" {
                    &mut a.hints
                } else {
                    &mut a.register
                };
                if slot.replace(v.clone()).is_some() {
                    return Err(usage(cmd, &format!("{arg} given twice")));
                }
            }
            "--json" => a.json = true,
            "--help" | "-h" => return Err(Outcome::Stdout(USAGE.to_owned())),
            s if s.starts_with('-') => return Err(usage(cmd, &format!("unknown option: {s}"))),
            s => {
                if a.folder.replace(s.to_owned()).is_some() {
                    return Err(usage(cmd, "only one folder can be given"));
                }
            }
        }
    }
    Ok(a)
}

fn read_text(io: &Io<'_>, cmd: &str, path: &str) -> Result<(String, String), Outcome> {
    let bytes = (io.read)(path).map_err(|e| usage(cmd, &format!("{path}: {e}")))?;
    let hash = sha256(&bytes).to_hex();
    String::from_utf8(bytes)
        .map(|t| (t, hash))
        .map_err(|_| usage(cmd, &format!("{path}: not UTF-8")))
}

fn invalid(cmd: &str, path: &str, errors: &[String]) -> Outcome {
    Outcome::Usage(format!(
        "logicproof safety {cmd}: {path} is not valid; nothing was loaded:\n  {}",
        errors.join("\n  ")
    ))
}

fn conflicting(cmd: &str, args: &Args) -> Option<Outcome> {
    match cmd {
        "suggest" if args.json => Some(usage(cmd, "--json is not an option of suggest")),
        "boundary" if args.register.is_some() => {
            Some(usage(cmd, "--register is not an option of boundary"))
        }
        "check" if args.register.is_none() => Some(usage(cmd, "--register <file> is required")),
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
pub(crate) fn run(args: &[String], io: &Io<'_>) -> Outcome {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Outcome::Usage(format!("logicproof safety: no subcommand given\n\n{USAGE}"));
    };
    if matches!(cmd, "--help" | "-h") {
        return Outcome::Stdout(USAGE.to_owned());
    }
    if !matches!(cmd, "boundary" | "suggest" | "check") {
        return Outcome::Usage(format!(
            "logicproof safety: unknown subcommand: {cmd}\n\n{USAGE}"
        ));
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
        return usage(cmd, "no folder given");
    };
    let source = match (io.folder)(&path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => return usage(cmd, &format!("{path}: {e}")),
        None => return usage(cmd, &format!("{path}: not a folder")),
    };
    let options = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    let p = lp_intake::ingest(source.as_ref(), &options);
    let project_sem = match p.project_sem() {
        Ok(h) => h.to_hex(),
        Err(e) => return Outcome::Usage(format!("logicproof safety: internal error: {e}")),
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
                Err(e) => Outcome::Usage(format!("logicproof safety: internal error: {e}")),
            }
        }
        _ => {
            let Some(reg) = register else {
                return usage(cmd, "--register <file> is required");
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
