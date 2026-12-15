//! Incremental computation: memoised pure queries keyed by input hashes.
//!
//! Salsa-style query database (ADR-0019). Only pure queries; cache entries are never hashed for
//! evidence.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ADR-0019`.
#![forbid(unsafe_code)]
