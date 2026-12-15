//! Scan Dependence Graph (ScanDG) construction.
//!
//! Edge kinds: intra-scan, control, next-scan, cross-task, I/O. Compact adjacency arrays with
//! `u32` indices.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ANALYSIS_SPEC`.
#![forbid(unsafe_code)]
