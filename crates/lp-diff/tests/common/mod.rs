//! Shared helpers for the diff tests: self-authored in-memory SCL projects through
//! `lp-intake` (SYNTHETIC fixtures, not vendor exports).
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "test helpers: each test file uses a subset and fails on unexpected input"
)]

use std::fmt::Write as _;

use lp_diff::{ChangeRecord, ChangeSet, DiffOptions, diff};
use lp_intake::{IngestOptions, Ingested, MemSource, ingest};

/// A tag-table file (SimaticML) with `(name, address)` Bool tags.
pub fn tags_xml(tags: &[(&str, &str)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-diff). Not a TIA Portal export. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
    );
    for (i, (n, a)) in tags.iter().enumerate() {
        let _ = writeln!(
            s,
            "      <SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
            i + 1
        );
    }
    s.push_str("    </ObjectList>\n  </SW.Tags.PlcTagTable>\n</Document>\n");
    s
}

/// Ingests files.
pub fn ingest_files(files: &[(&str, &str)]) -> Ingested {
    let mut m = MemSource::new();
    for (p, t) in files {
        m.file(p, t.as_bytes().to_vec());
    }
    ingest(&m, &IngestOptions::default())
}

/// Ingests one SCL file plus a tag table.
pub fn ingest_scl(src: &str, tags: &[(&str, &str)]) -> Ingested {
    let x = tags_xml(tags);
    let mut files = vec![("main.scl", src)];
    if !tags.is_empty() {
        files.push(("PLC tags/IO.xml", x.as_str()));
    }
    ingest_files(&files)
}

/// Diffs two ingested projects with default options.
pub fn diff_of(old: &Ingested, new: &Ingested) -> ChangeSet {
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    diff(&old.model, &new.model, cat, &DiffOptions::default()).expect("diff")
}

/// Diffs two SCL sources over the same tag table.
pub fn diff_scl(old: &str, new: &str, tags: &[(&str, &str)]) -> ChangeSet {
    diff_of(&ingest_scl(old, tags), &ingest_scl(new, tags))
}

/// Category names of a record.
pub fn cats(r: &ChangeRecord) -> Vec<&'static str> {
    r.categories.iter().map(|c| c.as_str()).collect()
}

/// Semantic records.
pub fn sem(cs: &ChangeSet) -> Vec<&ChangeRecord> {
    cs.semantic().collect()
}
