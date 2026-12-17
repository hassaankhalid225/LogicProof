//! Project model: symbols, types, instance tree, tasks/OBs, F-runtime groups, call graph.
//!
//! Links LPIR units from many artefacts into one project (`IR_SPEC.md` §4.2–§4.9), including
//! the tasks that can execute each POU (FR-018):
//!
//! - [`scope`]: name tables with the ST/SCL matching rule, used by the frontends while
//!   lowering (M1 part C);
//! - [`link`]: the multi-pass build (lower every artefact, merge the global scopes, lower again
//!   until the scope is stable) and duplicate/conflict detection (fail closed);
//! - [`types`]: UDT and FB member types across files;
//! - [`calls`]: the call graph, with unknown callees as `Top` (CR-3);
//! - [`instances`]: the instance tree (instance DBs, multi-instances, transitively);
//! - [`tasks`]: OB tasks, F-runtime groups and per-POU execution contexts;
//! - [`alias`]: parameter passing and instance storage (IR-19, conservative);
//! - [`model`]: the [`ProjectModel`](model::ProjectModel) tying them together.
//!
//! The crate lowers nothing itself (the frontends depend on it); `lp-intake` supplies the
//! lowering. Decisions: `crates/lp-model/DESIGN_NOTES.md`.
#![forbid(unsafe_code)]

pub mod access;
pub mod alias;
pub mod calls;
pub mod instances;
pub mod link;
pub mod model;
pub mod scope;
pub mod tasks;
pub mod types;

pub use link::{
    LinkInfo, LinkOptions, Linked, LinkedArtefact, LoweredArtefact, SourceFile, link,
};
pub use model::ProjectModel;
pub use tasks::ModelHints;
