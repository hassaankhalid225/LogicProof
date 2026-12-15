//! Versioned instruction catalogue (data, not code) and its loader.
//!
//! The catalogue maps vendor instruction names (SimaticML `Part Name`, SIMATIC SD names, SCL
//! built-ins and system types, L5X mnemonics, ST operators) to entries with pins and
//! directions, dependence, Boolean/arithmetic formulas or a named semantics kind, state,
//! timing, side effects, a safety-op flag, the evidence status levels of
//! `docs/architecture/INSTRUCTION_SEMANTICS.md` §1.2 and per-entry sources.
//!
//! - Data: `crates/lp-catalog/data/*.json` (ARCHITECTURE §21), embedded at build time and
//!   loaded with [`Catalogue::builtin`]; [`Catalogue::from_json`] loads other data (tests).
//! - Loading is strict: unknown fields or values, rule violations (CR-1, CR-4, CR-6, ...),
//!   duplicate ids or names and malformed versions are errors (fail closed).
//! - Unknown instructions resolve to the `unknown` entry (IR-36, FR-014).
//! - [`Catalogue::version`] (e.g. `2026.12.0`) and [`Catalogue::content_hash`]
//!   ([`lp_canon::HashKind::Catalogue`]) name the catalogue in every output (FR-015, IR-35).
//! - [`InstructionSemantics`] is the interface for `lp-lower` and analysis.
//!
//! No entry is verified against a vendor instruction manual (`INSTRUCTION_SEMANTICS.md` §1).
//! See `crates/lp-catalog/README.md`.
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic, clippy::float_cmp)]

mod catalogue;
mod error;
mod model;
mod semantics;

pub use catalogue::{
    Catalogue, CatalogueStamp, FILE_SCHEMA, KNOWN_NAME_UNVERIFIED_ID, Lookup, MANIFEST_SCHEMA,
    MAX_FILE_BYTES, MAX_FILES, Query, Resolution, UNKNOWN_ID,
};
pub use error::CatalogueError;
pub use model::{
    ApplyExpr, CLOCK, CmpExpr, CmpOp, DepRow, DepSet, Dependence, Dialect, Dominance, EdgeFlag,
    EdgeKind, EncodingStatus, Entry, EntryClass, Expr, Formula, LowersTo, Name, NamePattern,
    NameStatus, NamedSemantics, Pin, PinDir, PinStatus, PureFn, RefKind, Semantics, SemanticsKind,
    SemanticsStatus, SideEffect, Source, StateKind, StateMember, Treatment, Vendor, Versions,
    WideningReason,
};
pub use semantics::InstructionSemantics;
