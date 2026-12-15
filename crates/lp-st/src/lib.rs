//! SCL/ST lexer and recursive-descent parser producing a lossless CST.
//!
//! logos lexer + hand-written recursive-descent parser building a rowan lossless CST with typed
//! AST views. Dialect profiles (Siemens SCL first, Rockwell ST at M3). Error-tolerant with hard
//! limits on tokens, nesting and recovery attempts.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ADR-0003`, `IR_SPEC §4.12`.
#![forbid(unsafe_code)]
