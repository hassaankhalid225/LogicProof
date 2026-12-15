//! Input intake: folder walk, ZIP unpacking with limits, per-file SHA-256, format detection.
//!
//! Enforces archive limits (entry count, total size, compression ratio), rejects absolute
//! paths, `..`, symlinks and device files, and never follows symlinks. Runs only inside the
//! analyzer job directory.
//!
//! Status: skeleton (Phase 3). Implementation is planned in the milestones; see
//! `docs/architecture/ARCHITECTURE.md` §5 and `ARCHITECTURE §8`, `§9.3`.
#![forbid(unsafe_code)]
