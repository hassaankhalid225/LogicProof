//! Shared helpers for the impact tests: self-authored in-memory SCL projects through
//! `lp-intake` (SYNTHETIC fixtures, not vendor exports), diffed and assessed.
#![allow(
    dead_code,
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::missing_panics_doc,
    reason = "test helpers: each test file uses a subset and fails on unexpected input"
)]

use std::fmt::Write as _;

use lp_diff::{ChangeSet, DiffOptions, diff};
use lp_impact::{FunctionImpact, ImpactOptions, ImpactReport, Qualifier, Verdict, impact};
use lp_intake::{IngestOptions, Ingested, MemSource, ingest};
use lp_safety::register::Register;
use lp_slice::SliceMode;

/// A tag-table file (SimaticML) with `(name, address)` Bool tags.
pub fn tags_xml(tags: &[(&str, &str)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-impact). Not a TIA Portal export. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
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

/// Ingests one SCL file plus a tag table.
pub fn ingest_scl(src: &str, tags: &[(&str, &str)]) -> Ingested {
    let x = tags_xml(tags);
    let mut files = vec![("main.scl", src)];
    if !tags.is_empty() {
        files.push(("PLC tags/IO.xml", x.as_str()));
    }
    ingest_files(&files, &IngestOptions::default())
}

/// A register with confirmed functions `(id, outputs)`.
pub fn register(sfs: &[(&str, &[&str])]) -> Register {
    let mut list = Vec::new();
    for (id, outs) in sfs {
        let outs: Vec<String> = outs
            .iter()
            .map(|o| {
                format!(
                    "{{\"ref\":{}}}",
                    lp_canon::to_canonical_string(&lp_canon::Value::from(*o))
                )
            })
            .collect();
        list.push(format!(
            "{{\"id\":\"{id}\",\"name\":\"Function {id}\",\"outputs\":[{}],\"status\":\"confirmed\",\"confirmed_by\":\"Test\",\"confirmed_at\":\"2026-12-16\"}}",
            outs.join(",")
        ));
    }
    let text = format!(
        "{{\"schema\":\"logicproof.sf-register/1\",\"safety_functions\":[{}]}}",
        list.join(",")
    );
    Register::parse(&text).expect("register")
}

/// Diffs two ingested projects.
pub fn changes(old: &Ingested, new: &Ingested) -> ChangeSet {
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    diff(&old.model, &new.model, cat, &DiffOptions::default()).expect("diff")
}

/// Diff and impact of two ingested projects.
pub fn run(old: &Ingested, new: &Ingested, reg: &Register, mode: SliceMode) -> ImpactReport {
    let cat = lp_catalog::Catalogue::builtin().expect("catalogue");
    let cs = changes(old, new);
    let opts = ImpactOptions {
        mode,
        ..ImpactOptions::default()
    };
    impact(&old.model, &new.model, &cs, reg, cat, &opts).expect("impact")
}

/// Diff and impact of two SCL sources over the same tag table, with SF-1 = `"Q_SF1"`.
pub fn run_scl(old: &str, new: &str, tags: &[(&str, &str)], mode: SliceMode) -> ImpactReport {
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    run(&ingest_scl(old, tags), &ingest_scl(new, tags), &reg, mode)
}

/// The verdict of SF-1.
pub fn sf1(r: &ImpactReport) -> &FunctionImpact {
    r.function("SF-1").expect("SF-1")
}

/// Asserts a verdict with qualifiers, printing the report on failure.
pub fn expect(r: &ImpactReport, id: &str, v: Verdict, q: &[Qualifier]) {
    let f = r.function(id).expect("function");
    let want: std::collections::BTreeSet<Qualifier> = q.iter().copied().collect();
    assert!(
        f.verdict == v && f.qualifiers == want,
        "{id}: expected {} {:?}, got {} {:?}\n{}",
        v.as_str(),
        want,
        f.verdict.as_str(),
        f.qualifiers,
        r.render_text()
    );
}
