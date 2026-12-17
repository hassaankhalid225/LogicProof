//! The `context-merged` and `coarse` qualifiers come from two different per-side facts,
//! `unmerged` and `not_coarse` (`DESIGN_NOTES.md` IM-05, IM-25). These fixtures make the two
//! facts differ, so the analysis oracle (`analyse_oracle.rs`, active in every `analyse_both`
//! call of a test build) catches a swap of them in the new analysis, and the qualifier
//! assertions catch a swap where the verdict reads them (ADR-0046 lead decision 4, ADR-0050).
//!
//! Inputs are SYNTHETIC SCL (self-authored, not vendor exports).
#![allow(
    clippy::expect_used,
    reason = "tests: helpers fail the test on bad input"
)]

use lp_slice::SliceMode;

use crate::common::{expect, run_scl};
use crate::{Qualifier, Verdict};

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("dd", "%I0.3"),
    ("x", "%I0.4"),
    ("Q_SF1", "%Q0.0"),
];

/// `src` with `from` replaced by `to` (exactly one occurrence).
fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

/// The change reaches the output only through a coarse catalogue entry (the `K` edges that
/// leave the F-system instruction `ESTOP1`) and no context is merged: `unmerged` is true and
/// `not_coarse` false, so the verdict is `coarse` and not `context-merged`.
const COARSE: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Safe_DB"();
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "FB_Safe"
VAR es : ESTOP1; t : Bool; q : Bool; END_VAR
BEGIN
  #t := "a" AND "b";
  #es(E_STOP := #t, ACK := "b", Q => #q);
  "Q_SF1" := #q;
END_FUNCTION_BLOCK
DATA_BLOCK "Safe_DB"
"FB_Safe"
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn a_coarse_only_path_is_unmerged_and_coarse() {
    let new = edit(COARSE, "\"a\" AND \"b\"", "\"a\" OR \"b\"");
    for mode in [SliceMode::Ci, SliceMode::CiRefine, SliceMode::Is] {
        let r = run_scl(COARSE, &new, IO, mode);
        expect(&r, "SF-1", Verdict::Affected, &[Qualifier::Coarse]);
    }
}

/// Two instances of one FB merged in the `ci` graph: the change reaches the output only
/// through the merged context (`M` edges) and no coarse entry: `unmerged` is false and
/// `not_coarse` true, so the `ci` verdict is `context-merged` and not `coarse`.
const MERGED: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Door1"(closed := "a", locked := "b");
  "Door2"(closed := "c", locked := "dd");
  "Q_SF1" := "Door1".ok;
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "FB_Door"
VAR_INPUT closed : Bool; locked : Bool; END_VAR
VAR_OUTPUT ok : Bool; END_VAR
BEGIN
  #ok := #closed AND #locked;
END_FUNCTION_BLOCK
DATA_BLOCK "Door1"
"FB_Door"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "Door2"
"FB_Door"
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn a_merged_only_path_is_merged_and_not_coarse() {
    let new = edit(MERGED, "closed := \"c\"", "closed := \"x\"");
    let ci = run_scl(MERGED, &new, IO, SliceMode::Ci);
    expect(&ci, "SF-1", Verdict::Affected, &[Qualifier::ContextMerged]);
}
