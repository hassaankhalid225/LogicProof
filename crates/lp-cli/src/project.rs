//! `logicproof ir <folder>` and `logicproof inventory <folder>`: a folder of exports as one
//! linked project (`lp-intake`, `lp-model`). Deterministic: no clock, no environment, no
//! network; the same folder gives the same bytes.

use lp_intake::{IngestOptions, Source};

use crate::{Io, Outcome};

/// Usage text of `inventory`.
pub(crate) const INVENTORY_USAGE: &str = "\
USAGE:
    logicproof inventory [--json] <folder>

Lists every entry of a folder without following symbolic links: each file with its status
(read, not-supported, unrecognised, skipped), detected format and SHA-256, and a reason for
every file that is not read. Ends with the counts and the snapshot id over all files read.

OPTIONS:
    --json   Canonical JSON instead of text

EXIT CODES:
    0  every entry was listed and no file was skipped for a blocking reason
    1  some entry is blocking (symbolic link, unsafe or colliding name, limit, read error)
    2  usage or I/O error";

/// Output mode for a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Json,
    JsonWithPres,
    Dump,
    Hashes,
}

fn outcome(blocking: bool, text: String) -> Outcome {
    if blocking {
        Outcome::Findings(text)
    } else {
        Outcome::Stdout(text)
    }
}

/// `logicproof ir <folder>`.
pub(crate) fn ir(source: &dyn Source, mode: Mode, nearest: bool) -> Outcome {
    let options = IngestOptions {
        nearest,
        ..IngestOptions::default()
    };
    let p = lp_intake::ingest(source, &options);
    let text = match mode {
        Mode::Json => p.to_json(false),
        Mode::JsonWithPres => p.to_json(true),
        Mode::Dump => p.dump(),
        Mode::Hashes => p.hashes(),
    };
    match text {
        Ok(t) => outcome(p.has_blocking(), t),
        Err(e) => Outcome::Usage(format!("logicproof ir: internal error: {e}")),
    }
}

/// `logicproof inventory …`.
pub(crate) fn inventory(args: &[String], io: &Io<'_>) -> Outcome {
    let mut json = false;
    let mut folder = None;
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "--help" | "-h" => return Outcome::Stdout(INVENTORY_USAGE.to_owned()),
            s if s.starts_with('-') => {
                return Outcome::Usage(format!(
                    "logicproof inventory: unknown option: {s}\n\n{INVENTORY_USAGE}"
                ));
            }
            s => {
                if folder.replace(s.to_owned()).is_some() {
                    return Outcome::Usage(format!(
                        "logicproof inventory: only one folder can be given\n\n{INVENTORY_USAGE}"
                    ));
                }
            }
        }
    }
    let Some(path) = folder else {
        return Outcome::Usage(format!(
            "logicproof inventory: no folder given\n\n{INVENTORY_USAGE}"
        ));
    };
    let source = match (io.folder)(&path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => return Outcome::Usage(format!("logicproof inventory: {path}: {e}")),
        None => return Outcome::Usage(format!("logicproof inventory: {path}: not a folder")),
    };
    let inv = lp_intake::walk(source.as_ref(), lp_intake::IntakeLimits::DEFAULT);
    let text = if json {
        lp_canon::to_canonical_string(&inv.to_value())
    } else {
        inv.text()
    };
    outcome(inv.has_blocking(), text)
}
