//! LogicProof IR (LPIR) types: arena-indexed units, ops and source provenance.
//!
//! Typed structs in arenas with `u32` indices, hash-consed expression DAGs and a `SourceLoc` on
//! every node. Canonical serialisation and hashing go through `lp-canon`.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `IR_SPEC`, `ADR-0005`.
#![forbid(unsafe_code)]
