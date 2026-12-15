//! Hash-chained, append-only audit log.
//!
//! Each entry chains the previous entry's hash; tampering is detectable by the offline verifier
//! (ADR-0010).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ADR-0010`, `ARCHITECTURE §12.4`.
#![forbid(unsafe_code)]
