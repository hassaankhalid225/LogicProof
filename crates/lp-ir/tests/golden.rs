//! Golden test: canonical semantic forms and hashes of hand-built synthetic units.
//!
//! `tests/golden/expected.txt` is produced by `tests/golden/compute_golden.py`, which rebuilds
//! the same IR as plain JSON and hashes it with Python's `hashlib` and its own RFC 8785
//! serialiser, independently of this crate. Each line is
//! `kind<TAB>name<TAB>canonical JSON<TAB>sha256 hex`.
//!
//! A mismatch means the canonical form or hash composition changed. That requires a review,
//! an update of the Python reference, and a new `CANON_VERSION` (IR-35).
#![allow(clippy::unwrap_used, reason = "test code")]

mod common;

use std::fmt::Write as _;

use lp_canon::{HashKind, Value, hash_value, to_canonical_string};
use lp_ir::{Body, Unit};

fn line(out: &mut String, kind: &str, name: &str, value: &Value, hash: lp_ir::Sha256Digest) {
    let _ = writeln!(
        out,
        "{kind}\t{name}\t{}\t{hash}",
        to_canonical_string(value)
    );
}

fn render_unit(out: &mut String, unit: &Unit) {
    if let Some(Body::Networks(nets)) = &unit.body {
        for net in nets {
            let hashes = net.ops.op_hashes().unwrap();
            for (i, h) in hashes.iter().enumerate() {
                let v = net.ops.op_value(i, lp_ir::Form::Semantic).unwrap();
                assert_eq!(hash_value(HashKind::Op, &v), *h);
                line(
                    out,
                    "op",
                    &format!("{}/n{}/o{i}", unit.name, net.ordinal),
                    &v,
                    *h,
                );
            }
            line(
                out,
                "network.sem",
                &format!("{}/n{}", unit.name, net.ordinal),
                &net.sem_value().unwrap(),
                net.sem_hash().unwrap(),
            );
        }
    }
    line(
        out,
        "unit.sem",
        &unit.name,
        &unit.sem_value().unwrap(),
        unit.sem_hash().unwrap(),
    );
}

fn render() -> String {
    let mut out = String::new();
    for unit in [
        common::unit_main_safety(),
        common::unit_scale(),
        common::unit_khp(),
        common::unit_db(),
        common::unit_main_ob(),
    ] {
        render_unit(&mut out, &unit);
    }
    let project = common::project();
    line(
        &mut out,
        "project.sem",
        "project",
        &project.sem_value().unwrap(),
        project.sem_hash().unwrap(),
    );
    let snap = common::snapshot();
    let mut entries: Vec<_> = snap.artefacts.iter().collect();
    entries.sort_by(|a, b| a.path.as_str().as_bytes().cmp(b.path.as_str().as_bytes()));
    let list = Value::Array(
        entries
            .iter()
            .map(|a| Value::Array(vec![a.path.as_str().into(), a.sha256.to_hex().into()]))
            .collect(),
    );
    line(&mut out, "snapshot", "snapshot", &list, snap.id().unwrap());
    out
}

#[test]
fn golden_hashes_match_independent_python_reference() {
    let expected = include_str!("golden/expected.txt");
    let actual = render();
    for (i, (a, e)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(a, e, "line {} differs", i + 1);
    }
    assert_eq!(actual.lines().count(), expected.lines().count());
}

#[test]
fn rendering_is_deterministic() {
    assert_eq!(render(), render());
}

#[test]
fn snapshot_document_is_canonical_and_contains_versions() {
    let snap = common::snapshot();
    let doc = snap.document().unwrap();
    let text = to_canonical_string(&doc);
    assert!(lp_canon::is_canonical(text.as_bytes()).unwrap());
    assert!(text.contains(r#""schema":"lpir/1.0""#));
    assert!(text.contains(r#""canon":"lpir-canon/1""#));
    assert!(text.contains(&snap.id().unwrap().to_hex()));
    // Presentation data is in the document, not in the semantic forms.
    assert!(text.contains("HeaderVersion"));
    assert!(text.contains("T#500ms"));
    let sem = to_canonical_string(&snap.project.sem_value().unwrap());
    assert!(!sem.contains("HeaderVersion"));
    assert!(!sem.contains("T#500ms"));
    assert!(!sem.contains("V19"));
}
