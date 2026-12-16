//! `logicproof ir <folder>` and `logicproof inventory <folder>`: a folder of exports as one
//! linked project (`lp-intake`, `lp-model`). Deterministic: no clock, no environment, no
//! network; the same folder gives the same bytes.

use lp_intake::{IngestOptions, Source};

use crate::{Io, Outcome, i18n};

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
        Err(e) => i18n::internal("ir", &e),
    }
}

/// `logicproof inventory …`.
pub(crate) fn inventory(args: &[String], io: &Io<'_>) -> Outcome {
    let mut json = false;
    let mut folder = None;
    for a in args {
        match a.as_str() {
            "--json" => json = true,
            "--help" | "-h" => return Outcome::Stdout(tr!("cli-help-inventory")),
            s if s.starts_with('-') => {
                return i18n::usage_error("inventory", &tr!("cli-unknown-option", option = s));
            }
            s => {
                if folder.replace(s.to_owned()).is_some() {
                    return i18n::usage_error("inventory", &tr!("cli-one-folder"));
                }
            }
        }
    }
    let Some(path) = folder else {
        return i18n::usage_error("inventory", &tr!("cli-no-folder"));
    };
    let source = match (io.folder)(&path) {
        Some(Ok(s)) => s,
        Some(Err(e)) => {
            return i18n::error(
                "inventory",
                &tr!("cli-folder-error", path = path.as_str(), error = e),
            );
        }
        None => return i18n::error("inventory", &tr!("cli-not-folder", path = path.as_str())),
    };
    let inv = lp_intake::walk(source.as_ref(), lp_intake::IntakeLimits::DEFAULT);
    let text = if json {
        lp_canon::to_canonical_string(&inv.to_value())
    } else {
        inv.text()
    };
    outcome(inv.has_blocking(), text)
}
