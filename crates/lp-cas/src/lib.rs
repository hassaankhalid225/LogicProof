//! Content-addressed store keyed by plain SHA-256 of the stored bytes.
//!
//! Compression at rest never changes the key, so anyone can recompute it with `sha256sum`
//! (ADR-0005).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ARCHITECTURE §12.1`.
#![forbid(unsafe_code)]
