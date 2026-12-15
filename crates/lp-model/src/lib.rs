//! Project model: symbols, types, instance tree, tasks/OBs, F-runtime groups, call graph.
//!
//! Links LPIR units into a project, including cross-task assignment per POU (FR-018).
//!
//! Status: only [`scope`] exists (M1 part C): the per-file and per-unit symbol scopes that
//! `lp-lower` needs to resolve names while lowering ST/SCL. The project-wide symbol table,
//! instance tree, task model and call graph are planned in later milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `IR_SPEC §4`.
#![forbid(unsafe_code)]

pub mod scope;
