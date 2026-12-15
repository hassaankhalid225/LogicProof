//! Report generation: single-file HTML, PDF (Typst), JSON and SARIF.
//!
//! Language chosen per report (EN/DE); rendering happens after hashing, so translations never
//! change an analysis output hash.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ADR-0020`.
#![forbid(unsafe_code)]
