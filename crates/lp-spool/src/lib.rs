//! The job spool between `lp-server` and the `lp-analyzer` worker process (ADR-0006,
//! ARCHITECTURE §4.2; `crates/lp-analyzer/DESIGN_NOTES.md` AZ-xx).
//!
//! One job is one folder:
//!
//! ```text
//! <job>/job.json          canonical JSON (`Job`): the two input trees as listed, blob ids of
//!                         the register, hints and vendor-compare list, tool version, and
//!                         graph size settings other than the defaults (schema /2,
//!                         ADR-0060)
//! <job>/blobs/<sha256>    every input file, content-addressed (written by lp-server)
//! <job>/out/              written by lp-analyzer through `out.tmp/` and one rename:
//!     result.json         canonical result document (`logicproof impact --json --revalidation`)
//!     binding.json        the record binding as a transfer document (lp-evidence EV-21)
//!     summary.json        counts and flagged functions, naming the job by SHA-256
//!   or error.json         a structured refusal (input error or internal error)
//! ```
//!
//! - [`capture`] runs in the server: it lists an input folder and copies its files into the
//!   blob folder **without parsing them** (no format detection, no XML), recording exactly
//!   what `lp_intake::FsSource` would report (entry kinds, names, read errors) so that the
//!   analyzer's walk over the copy gives the same inventory as a walk over the folder.
//! - [`Job`] / [`Tree`]: the job description; [`Job::to_bytes`] is canonical and
//!   [`Job::parse`] strict.
//! - [`output`]: the files the analyzer writes and the server's checked reading of them (size
//!   caps, canonical form, the job hash, the binding re-parsed and cross-checked against the
//!   inputs the server captured).
//! - [`remove_tree`]: the server's removal of a job folder, iterative and descriptor-based
//!   (deep trees, long paths, links; M8 re-check N-03).
//!
//! No clock, no environment, no network. File I/O only inside the job folder and the input
//! folders the caller names.
#![forbid(unsafe_code)]

pub mod beneath;
pub mod capture;
pub mod job;
pub mod output;
pub mod remove;
pub mod render;

pub use beneath::{BeneathError, InputDir, InputRoot};
pub use capture::{CaptureError, Limits, capture, capture_dir, write_blob};
pub use job::{
    FileContent, Job, JobLimits, Listing, Node, NodeKind, ReadFailure, Tree, VendorCompareInput,
};
pub use remove::remove_tree;

/// The job description file in a job folder.
pub const JOB_FILE: &str = "job.json";
/// The content-addressed input folder in a job folder.
pub const BLOBS_DIR: &str = "blobs";
/// The output folder (complete when present).
pub const OUT_DIR: &str = "out";
/// The output folder while it is written.
pub const OUT_TMP_DIR: &str = "out.tmp";
/// Result document.
pub const RESULT_FILE: &str = "result.json";
/// Binding transfer document.
pub const BINDING_FILE: &str = "binding.json";
/// Summary.
pub const SUMMARY_FILE: &str = "summary.json";
/// Structured refusal.
pub const ERROR_FILE: &str = "error.json";

/// Exit code of `lp-analyzer run`: the job was analysed (`out/` has the result).
pub const EXIT_DONE: i32 = 0;
/// Exit code of `lp-analyzer run`: usage error (no output).
pub const EXIT_USAGE: i32 = 2;
/// Exit code of `lp-analyzer run`: the job was refused (`out/error.json`).
pub const EXIT_REFUSED: i32 = 3;

/// Whether `s` is a lower-case hex SHA-256 (a blob id). Blob ids are the only names the
/// analyzer turns into file paths.
pub fn is_blob_id(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
