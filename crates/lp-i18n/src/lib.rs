//! Fluent message bundles for reports, CLI and API errors (EN/DE).
//!
//! Reads the same `locales/{en,de}/*.ftl` files as the web app (ADR-0017). Results carry codes
//! and parameters, never sentences.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ADR-0017`.
#![forbid(unsafe_code)]
