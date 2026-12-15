//! SIMATIC SD (`.s7dcl`, `.s7res`) frontend.
//!
//! Parses pragmas, interfaces, rungs and SCL. Tolerates out-of-order `wire#` definitions and
//! the XML-instead-of-YAML `.s7res` variant. SD graphical networks stay provisional/opaque
//! until differential tests pass (IR-39).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `IR_SPEC §13`, `research/08 §2`.
#![forbid(unsafe_code)]
