//! Impact verdicts: affected / not affected / unknown, revalidation scope.
//!
//! Unknown never collapses to not affected. Includes unchanged-but-affected detection and
//! vendor-compare reconciliation.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ANALYSIS_SPEC`.
#![forbid(unsafe_code)]
