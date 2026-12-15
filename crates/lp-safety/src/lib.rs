//! Safety boundary, safety-function register and deterministic mapping suggestions.
//!
//! Identifies F-blocks, F-I/O, F-runtime groups and standard tags read by safety programs.
//! Mapping suggestions are rule-based and are never used until a person confirms them (FR-022).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ANALYSIS_SPEC`.
#![forbid(unsafe_code)]
