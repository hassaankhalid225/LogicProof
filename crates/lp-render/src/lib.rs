//! Deterministic SVG rendering of LAD/FBD networks and diffs.
//!
//! The same SVG is used in the web UI and in PDF/HTML reports. Changed elements are marked by
//! shape and text, not colour alone (FR-051).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ARCHITECTURE §12.6`, `ADR-0008`.
#![forbid(unsafe_code)]
