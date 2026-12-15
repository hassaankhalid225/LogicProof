//! Backward/forward slicing, feeder traces and shortest witness paths.
//!
//! Pure reachability with a bitset per safety function; ties broken deterministically by node
//! ID order.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ANALYSIS_SPEC`.
#![forbid(unsafe_code)]
