//! SB-16: reads and writes of safety-class tags by the safety program, also as actuals of a
//! safety AOI call, count for `register.input-not-read-by-safety` and
//! `register.output-outside-safety-domain`. SYNTHETIC fixture
//! `crates/lp-l5x/tests/fixtures/aoi-actuals/AoiActuals.L5X`.
//!
//! Before SB-16 every safety-class tag was dropped before the read was recorded, so a safety
//! input read only as an AOI-call actual (and in fact every safety-class tag) was flagged as
//! "no op of the safety program reads it".
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeSet;
use std::path::PathBuf;

use lp_intake::{FsSource, IngestOptions, ingest};
use lp_safety::{Boundary, Hints, Register, Resolver, check};

const REGISTER: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
 {"id":"SF-1","name":"Run enable",
  "inputs":[{"ref":"\"Estop_Ok\""},{"ref":"\"SafeIO:SI\".Pt00Data"},{"ref":"\"Spare_In\""},
            {"ref":"\"Std_Only\""}],
  "outputs":[{"ref":"\"Run_Ok\""},{"ref":"\"SafeIO:SO\".Pt00Data"},{"ref":"\"Std_Only\""}],
  "tests":[{"id":"T1"}],"owner":"Safety engineer",
  "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

/// `(code, reference)` of every `register.*` warning.
fn warnings() -> BTreeSet<(String, String)> {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../lp-l5x/tests/fixtures/aoi-actuals");
    let ing = ingest(&FsSource::new(&dir).unwrap(), &IngestOptions::default());
    assert!(!ing.has_blocking());
    let b = Boundary::compute(&ing.model, &Hints::none());
    let r = Resolver::new(&ing.model);
    let report = check(&Register::parse(REGISTER).unwrap(), &b, &r);
    report
        .findings
        .iter()
        .filter(|f| f.code.starts_with("register.") && f.code != "register.ref-member-unchecked")
        .map(|f| (f.code.clone(), f.reference.clone().unwrap_or_default()))
        .collect()
}

#[test]
fn a_safety_input_read_as_an_aoi_actual_is_read_by_safety() {
    let w = warnings();
    for r in ["\"Estop_Ok\"", "\"SafeIO:SI\".Pt00Data"] {
        assert!(
            !w.contains(&("register.input-not-read-by-safety".to_owned(), r.to_owned())),
            "{r} is read as an actual of the safety AOI call: {w:#?}"
        );
    }
}

#[test]
fn a_safety_output_written_as_an_aoi_actual_is_in_the_safety_domain() {
    let w = warnings();
    for r in ["\"Run_Ok\"", "\"SafeIO:SO\".Pt00Data"] {
        assert!(
            !w.contains(&(
                "register.output-outside-safety-domain".to_owned(),
                r.to_owned()
            )),
            "{r} is written by safety code: {w:#?}"
        );
    }
}

/// Negative cases: a safety-class tag that safety code never reads, or that only standard
/// code reads, is still flagged; one that safety code never writes is still flagged as an
/// output outside the safety domain.
#[test]
fn unread_safety_tags_are_still_flagged() {
    let expected: BTreeSet<(String, String)> = [
        ("register.input-not-read-by-safety", "\"Spare_In\""),
        ("register.input-not-read-by-safety", "\"Std_Only\""),
        ("register.output-outside-safety-domain", "\"Std_Only\""),
    ]
    .into_iter()
    .map(|(a, b)| (a.to_owned(), b.to_owned()))
    .collect();
    assert_eq!(warnings(), expected);
}

#[test]
fn the_boundary_lists_safety_class_reads_and_writes() {
    let dir =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../lp-l5x/tests/fixtures/aoi-actuals");
    let ing = ingest(&FsSource::new(&dir).unwrap(), &IngestOptions::default());
    let b = Boundary::compute(&ing.model, &Hints::none());
    let r = Resolver::new(&ing.model);
    let text = b.text(&r);
    let reads = text
        .split("# safety-class tags read by the safety program\n")
        .nth(1)
        .expect("reads section");
    assert!(
        reads.contains(
            "read \"Estop_Ok\"\n  at dev:cpu0/prog:safetyprogram/routine:main/n1/o0 (call)"
        ),
        "{text}"
    );
    let writes = text
        .split("# safety-class tags written by the safety program\n")
        .nth(1)
        .expect("writes section");
    assert!(
        writes.contains(
            "write \"Run_Ok\"\n  at dev:cpu0/prog:safetyprogram/routine:main/n1/o0 (call)"
        ),
        "{text}"
    );
    assert!(!text.contains("read \"Spare_In\""), "{text}");
    // The F-I/O channel lists its reader (the AOI call) instead of nothing.
    assert!(text.contains("f-io \"SafeIO:SI\""), "{text}");
    let json = lp_canon::to_canonical_string(&b.to_value(&r));
    assert!(json.contains("\"safety_class_reads\""));
    assert!(json.contains("\"safety_class_writes\""));
}
