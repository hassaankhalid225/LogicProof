//! Evidence manifests, DSSE envelopes, in-toto statements and verification logic.
//!
//! Shared by the server, the CLI and the offline verifier so that "what is hashed" has exactly
//! one implementation.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ADR-0009`, `ADR-0010`.
#![forbid(unsafe_code)]
