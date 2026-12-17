//! Determinism of the change set (D-01..D-12, O-35): the canonical JSON and its hash are
//! identical across runs and file orders, and pinned for one scenario so that a change on
//! another platform or in another build is caught. Update the pinned hash only together with
//! an intended change of the change-set form (`DESIGN_NOTES.md` DF-12).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{diff_of, ingest_files, tags_xml};

const OLD: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "a" AND "b";
  "Door_DB"(x := "a");
  "lamp" := "Door_DB".q;
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "FB_Door"
VAR_INPUT x : Bool; END_VAR
VAR_OUTPUT q : Bool; END_VAR
VAR t1 : TON; END_VAR
BEGIN
  #t1(IN := #x, PT := T#500ms);
  #q := #t1.Q;
END_FUNCTION_BLOCK
DATA_BLOCK "Door_DB"
"FB_Door"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "D"
VAR RETAIN count : Int := 0; END_VAR
BEGIN
END_DATA_BLOCK
"#;

fn new_src() -> String {
    OLD.replace("\"a\" AND \"b\"", "\"a\" AND NOT \"b\"")
        .replace("T#500ms", "T#300ms")
        .replace(":= 0;", ":= 5;")
}

fn ingest(src: &str, reverse: bool) -> lp_intake::Ingested {
    let t = tags_xml(&[
        ("a", "%I0.0"),
        ("b", "%I0.1"),
        ("Q_SF1", "%Q0.0"),
        ("lamp", "%Q0.1"),
    ]);
    let mut files = vec![("main.scl", src), ("PLC tags/IO.xml", t.as_str())];
    if reverse {
        files.reverse();
    }
    ingest_files(&files)
}

#[test]
fn change_set_json_and_hash_are_stable() {
    let new = new_src();
    let a = diff_of(&ingest(OLD, false), &ingest(&new, false));
    let b = diff_of(&ingest(OLD, true), &ingest(&new, true));
    assert_eq!(a.to_json(), b.to_json());
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.semantic().count(), 3, "{}", a.render_text());
    assert_eq!(a.hash(), PINNED, "{}", a.to_json());
}

/// Hash of the change set of this scenario (`analysis` kind over the canonical JSON).
/// Re-pinned for `lp-analysis/2` (holdout2 fixes), `lp-analysis/3` (SD documented subset
/// folded, SD-19), `lp-analysis/4` (L5X aliases) and `lp-analysis/5` (analysis coverage,
/// ADR-0054); each time only the `analysis_version` field differs.
const PINNED: &str = "6813c750377ae5aaa97be3c00b4337b306c06d961d8e7ad0e26df9c5948dde68";
