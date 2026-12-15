//! Siemens SimaticML (TIA Portal Openness XML export) frontend.
//!
//! One handler per namespace URI (`Interface/vN`, `FlgNet/vN`, `StructuredText/vN`); an unknown
//! version is an "unsupported version" error for that file (FR-002). Consumes `lp-xml` events;
//! never builds a DOM.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `IR_SPEC §13.1–§13.4`.
#![forbid(unsafe_code)]
