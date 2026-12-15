//! Versioned instruction catalogue (data, not code) and its loader.
//!
//! Maps vendor instruction names to normalised ops with pin directions, Boolean semantics,
//! state pins and a safety-op flag. Unknown instructions map to the opaque `unknown` entry
//! (IR-36, FR-014). The catalogue version is part of every output (FR-015).
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ANALYSIS_SPEC`, `INSTRUCTION_SEMANTICS`.
#![forbid(unsafe_code)]
