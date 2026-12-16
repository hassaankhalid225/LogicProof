//! Shared helpers for the slicing tests: self-authored in-memory projects through `lp-intake`.
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "test helpers: each test file uses a subset and fails on unexpected input"
)]

use std::fmt::Write as _;

use lp_graph::{GraphOptions, Mode, ScanDg};
use lp_intake::{IngestOptions, Ingested, MemSource, ingest};
use lp_ir::{Location, Sel};
use lp_slice::{Criterion, CriterionKind, SliceMode, SliceReport, Slicer, Tier};

/// A tag-table file (SimaticML) with `(name, address)` tags, e.g. `("Q_SF1", "%Q0.0")`.
pub fn tags_xml(tags: &[(&str, &str)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-slice). Not a TIA Portal export. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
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
pub fn ingest_files(files: &[(&str, &str)], opts: &IngestOptions) -> Ingested {
    let mut m = MemSource::new();
    for (p, t) in files {
        m.file(p, t.as_bytes().to_vec());
    }
    ingest(&m, opts)
}

/// Ingests one SCL file, plus an optional tag table.
pub fn ingest_scl(src: &str, tags: &[(&str, &str)]) -> Ingested {
    let x = tags_xml(tags);
    let mut files = vec![("main.scl", src)];
    if !tags.is_empty() {
        files.push(("PLC tags/IO.xml", x.as_str()));
    }
    ingest_files(&files, &IngestOptions::default())
}

/// Resolves `"Name".a.b[3]` (a tag or a data block) to a location.
pub fn loc(ing: &Ingested, text: &str) -> Location {
    let rest = text.strip_prefix('"').expect("quoted name");
    let end = rest.find('"').expect("closing quote");
    let name = &rest[..end];
    let mut tail = &rest[end + 1..];
    let dev = &ing.model.project.devices[&ing.model.device];
    let mut l = if let Some((sik, _)) = dev.tags.iter().find(|(_, d)| d.name == name) {
        Location::decl(sik.clone(), &[])
    } else if let Some((sik, _)) = dev.units.iter().find(|(_, u)| u.name == name) {
        Location::db(sik.clone(), &[])
    } else {
        panic!("no tag or DB named {name}");
    };
    while !tail.is_empty() {
        if let Some(t) = tail.strip_prefix('.') {
            let n = t.find(['.', '[']).unwrap_or(t.len());
            l = l.with(Sel::Field(t[..n].to_owned()));
            tail = &t[n..];
        } else if let Some(t) = tail.strip_prefix('[') {
            let n = t.find(']').expect("]");
            let ix: Vec<i64> = t[..n]
                .split(',')
                .map(|x| x.trim().parse().unwrap())
                .collect();
            l = l.with(Sel::Elem(ix));
            tail = &t[n + 1..];
        } else {
            panic!("bad reference {text}");
        }
    }
    l
}

/// A criterion over references.
pub fn crit(ing: &Ingested, kind: CriterionKind, refs: &[&str]) -> Criterion {
    let mut locations: Vec<Location> = refs.iter().map(|r| loc(ing, r)).collect();
    locations.sort();
    locations.dedup();
    Criterion {
        id: "SF-1".to_owned(),
        locations,
        kind,
    }
}

/// Slices one criterion.
pub fn slice_with(
    ing: &Ingested,
    c: &Criterion,
    mode: SliceMode,
    opts: &GraphOptions,
) -> SliceReport {
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let mut s = Slicer::new(&ing.model, cat, mode, opts, std::slice::from_ref(c));
    match s.slice(c) {
        Ok(r) => r,
        Err(e) => panic!("slice: {e}"),
    }
}

/// Slices one criterion with default options.
pub fn slice(ing: &Ingested, c: &Criterion, mode: SliceMode) -> SliceReport {
    slice_with(ing, c, mode, &GraphOptions::default())
}

/// The graph of a project.
pub fn graph(ing: &Ingested, mode: Mode, extra: &[Location]) -> ScanDg {
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let opts = GraphOptions {
        mode,
        ..GraphOptions::default()
    };
    ScanDg::build(&ing.model, cat, &opts, extra).expect("graph")
}

/// 1-based line of the first line of `src` containing `marker`.
pub fn line_of(src: &str, marker: &str) -> usize {
    src.lines()
        .position(|l| l.contains(marker))
        .map_or_else(|| panic!("marker {marker} not found"), |i| i + 1)
}

/// Best tier of the ops on the line of `marker` in `file` (`None` = not in the slice).
pub fn tier_at(r: &SliceReport, file: &str, src: &str, marker: &str) -> Option<Tier> {
    let prefix = format!("{file}:{}:", line_of(src, marker));
    r.ops
        .iter()
        .filter(|o| o.source.iter().any(|s| s.starts_with(&prefix)))
        .map(|o| o.tier)
        .max()
}

/// Witness for a target label substring, if any.
pub fn witness<'a>(r: &'a SliceReport, target: &str) -> Option<&'a [String]> {
    r.witnesses
        .iter()
        .find(|w| w.target.contains(target))
        .map(|w| w.path.as_slice())
}
