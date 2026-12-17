//! Safety boundary, safety-function register and deterministic mapping suggestions
//! (ARCHITECTURE §21 `lp-safety`; `ANALYSIS_SPEC.md` §c; PRD F-020..F-023, FR-020..FR-025).
//!
//! - [`boundary`]: F-units, F-DBs, F-I/O, F-runtime groups (with confirmation state) and the
//!   standard data read by the safety program (Siemens §11.9 list, `ANALYSIS_SPEC.md` §c.3),
//!   each with the ops that give the evidence;
//! - [`register`]: the safety-function register file (strict JSON, canonical hash
//!   `sf.register`);
//! - [`hints`]: the model-hints file (OB facts, F-runtime groups, F-I/O channels);
//! - [`suggest`]: rule-based mapping suggestions, written as **draft** functions;
//! - [`check`]: the register checked against the project (orphans, unknown references ...);
//! - [`class`]: class isolation (GuardLogix-style safety/standard tag classes, aliases
//!   classified by their base; flags only, rules `CL-01`..`CL-09`);
//! - [`criteria`]: slicing criteria, from **confirmed** functions only (FR-022).
//!
//! LogicProof flags and suggests; it never decides that a function is safe. Everything is
//! deterministic: no clock, no network, no environment. Decisions:
//! `crates/lp-safety/DESIGN_NOTES.md`; user documentation: `REGISTER_FORMAT.md`.
#![forbid(unsafe_code)]

pub mod boundary;
pub mod check;
pub mod class;
pub mod cone;
pub mod criteria;
pub mod hints;
pub mod refs;
pub mod register;
pub mod suggest;
mod text;

pub use boundary::Boundary;
pub use check::{CheckReport, check};
pub use criteria::{Criterion, CriterionKind};
pub use hints::{AccessChannel, ExternalWriter, Hints};
pub use refs::Resolver;
pub use register::Register;
pub use suggest::suggest;
