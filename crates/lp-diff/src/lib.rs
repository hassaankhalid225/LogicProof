//! Semantic diff: normalise, match, change set.
//!
//! Matching by identity, then signature, then similarity. Layout, `UId` and wire-order noise
//! yields zero changes (FR-032).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ANALYSIS_SPEC`.
#![forbid(unsafe_code)]
