//! Lowering: LAD/FBD graphs to guarded equations, ST/SCL ASTs to CFGs.
//!
//! Implemented today: ST/SCL source files and bare statement lists ([`st`]) → LPIR units with
//! interfaces, one text network per code unit and L3 ops in a CFG (`IR_SPEC.md` §6–§7), with
//! line/column provenance on every op (FR-012). Graph bodies (LAD/FBD) are later milestones.
//! Decisions and spec gaps: `crates/lp-lower/DESIGN_NOTES.md`.
#![forbid(unsafe_code)]

pub mod address;
pub mod builtins;
pub mod defuse;
pub mod dump;
pub mod graph;
pub mod lines;
pub mod literal;
pub mod namespace;
pub mod st;

pub use st::{
    LoweredFile, StOptions, TextOrigin, UnparsedRegion, lower_st_body, lower_st_source,
    lower_st_source_with,
};
