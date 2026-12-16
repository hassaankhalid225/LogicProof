//! Input intake: walk a folder of exports, hash and classify every file, and build one linked
//! LPIR project from the supported ones (ARCHITECTURE §8.1-§8.2, §9.3; PRD FR-001..FR-008).
//!
//! - [`walk`] lists a [`Source`] (a folder on disk, [`FsSource`], or an in-memory tree,
//!   [`MemSource`]) without following symbolic links, rejects unsafe or colliding names, applies
//!   [`IntakeLimits`] (tighten-only), reads files in sorted path order, computes the SHA-256 of
//!   each and detects its format by content ([`detect`]). Every file not read has a reason in the
//!   [`Inventory`].
//! - [`ingest`] dispatches the supported files to `lp-simaticml`, `lp-sd` and `lp-lower`, links
//!   them with [`lp_model::link`] (two or more passes with the merged global scope) and builds
//!   the [`lp_model::ProjectModel`].
//!
//! ZIP archives are recognised and reported, not unpacked (`lp-model/DESIGN_NOTES.md` LM-15).
//! No network, no clock, no environment: the same folder gives the same bytes.
#![forbid(unsafe_code)]

pub mod detect;
pub mod ingest;
pub mod limits;
pub mod source;
pub mod walk;

pub use detect::{Detection, Status, detect};
pub use ingest::{IngestOptions, Ingested, ingest, ingest_inventory, link_entries};
pub use limits::IntakeLimits;
pub use source::{FsSource, MemNode, MemSource, Source};
pub use walk::{Entry, Inventory, walk};
