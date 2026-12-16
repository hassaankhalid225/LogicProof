//! Shared helpers for the graph tests: in-memory SCL projects through `lp-intake`.
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "test helpers: each test file uses a subset and fails on unexpected input"
)]

use lp_graph::{GraphOptions, Mode, ScanDg};
use lp_intake::{IngestOptions, Ingested, MemSource, ingest};

/// Ingests one SCL source file.
pub fn ingest_scl(src: &str) -> Ingested {
    ingest_files(&[("main.scl", src)], &IngestOptions::default())
}

/// Ingests several files.
pub fn ingest_files(files: &[(&str, &str)], opts: &IngestOptions) -> Ingested {
    let mut m = MemSource::new();
    for (p, t) in files {
        m.file(p, t.as_bytes().to_vec());
    }
    ingest(&m, opts)
}

/// Builds the graph in a mode.
pub fn graph(ing: &Ingested, mode: Mode) -> ScanDg {
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let opts = GraphOptions {
        mode,
        ..GraphOptions::default()
    };
    match ScanDg::build(&ing.model, cat, &opts, &[]) {
        Ok(g) => g,
        Err(e) => panic!("graph: {e}"),
    }
}
