//! Lowering: LAD/FBD graphs to guarded equations, ST/SCL ASTs to CFGs.
//!
//! Folds graph bodies in network order into guarded assignments and keeps `UId`/line provenance
//! on every node (FR-012).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `IR_SPEC §6–§7`.
#![forbid(unsafe_code)]
