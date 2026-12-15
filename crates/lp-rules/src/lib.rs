//! Versioned safety rule checks (Should, v1).
//!
//! Every rule has an ID, a version, a written specification and positive/negative tests (master
//! prompt §9). Rules flag; they never decide.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ANALYSIS_SPEC`.
#![forbid(unsafe_code)]
