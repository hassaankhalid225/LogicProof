//! Scenarios the M4 brief names beyond the §m.2 oracles: `IN_OUT` aliasing, an opaque block on
//! the path, forward slices, the standard-tag criterion and the CLI-facing fixture.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{crit, ingest_scl, slice, tier_at, witness};
use lp_slice::{CriterionKind, SliceMode, Tier};

const INOUT: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Upd"(v := "x", io := "D".a); // CALL_A
  "Upd"(v := "y", io := "D".b); // CALL_B
  "Q_SF1" := "D".a;
END_ORGANIZATION_BLOCK
FUNCTION "Upd" : Void
VAR_INPUT v : Bool; END_VAR
VAR_IN_OUT io : Bool; END_VAR
BEGIN
  #io := #io OR #v; // BODY
END_FUNCTION
DATA_BLOCK "D"
VAR a : Bool; b : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn in_out_aliasing_reaches_the_actual() {
    let ing = ingest_scl(INOUT, &[("x", "%I0.0"), ("y", "%I0.1"), ("Q_SF1", "%Q0.0")]);
    let c = crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]);
    let ci = slice(&ing, &c, SliceMode::Ci);
    assert!(
        tier_at(&ci, "main.scl", INOUT, "// BODY").is_some(),
        "{}",
        ci.render_text(false)
    );
    assert!(tier_at(&ci, "main.scl", INOUT, "// CALL_A").is_some());
    assert!(ci.sources.inputs.iter().any(|i| i.contains("\"x\"")));
    // Two call sites share the formal: the second site is only merged-reachable in ci.
    let b = tier_at(&ci, "main.scl", INOUT, "// CALL_B");
    assert!(b.is_none_or(|t| t <= Tier::Unwidened), "{b:?}");
    let is = slice(&ing, &c, SliceMode::Is);
    assert!(is.sources.inputs.iter().any(|i| i.contains("\"x\"")));
    assert!(
        !is.sources.inputs.iter().any(|i| i.contains("\"y\"")),
        "{}",
        is.render_text(false)
    );
    assert!(is.ops_at(Tier::All).is_subset(&ci.ops_at(Tier::All)));
}

const OPAQUE: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Vendor_DB"(inp := "a", outp => "D".v); // OPAQUE
  "Q_SF1" := "D".v;
  "lamp" := "c"; // OTHER
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR v : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn opaque_block_on_the_path_is_widened() {
    let ing = ingest_scl(
        OPAQUE,
        &[
            ("a", "%I0.0"),
            ("c", "%I0.1"),
            ("Q_SF1", "%Q0.0"),
            ("lamp", "%Q0.1"),
        ],
    );
    let r = slice(
        &ing,
        &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]),
        SliceMode::Ci,
    );
    assert_eq!(
        tier_at(&r, "main.scl", OPAQUE, "// OPAQUE"),
        Some(Tier::All),
        "{}",
        r.render_text(false)
    );
    assert!(!r.widened.is_empty());
    assert!(r.flags.keys().any(|k| k.starts_with("W(")));
    // Never dropped: the input of the opaque call is a source.
    assert!(r.sources.inputs.iter().any(|i| i.contains("\"a\"")) || !r.sources.top.is_empty());
}

const FWD: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".m := "estop" AND "D".m; // A
  "Q_SF1" := "D".m; // B
  "lamp" := "c"; // C
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR m : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn forward_slice_from_a_safety_input() {
    let ing = ingest_scl(
        FWD,
        &[
            ("estop", "%I0.0"),
            ("c", "%I0.1"),
            ("Q_SF1", "%Q0.0"),
            ("lamp", "%Q0.1"),
        ],
    );
    let r = slice(
        &ing,
        &crit(&ing, CriterionKind::SafetyInput, &["\"estop\""]),
        SliceMode::Ci,
    );
    assert_eq!(
        tier_at(&r, "main.scl", FWD, "// A"),
        Some(Tier::Fine),
        "{}",
        r.render_text(false)
    );
    assert_eq!(tier_at(&r, "main.scl", FWD, "// B"), Some(Tier::Fine));
    assert_eq!(tier_at(&r, "main.scl", FWD, "// C"), None);
    assert!(
        witness(&r, "Out [\"Q_SF1\"]").is_some(),
        "{:?}",
        r.witnesses
    );
}

#[test]
fn cell_fixture_standard_tag_criterion_and_feeders() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/cell");
    let ing = lp_intake::ingest(
        &lp_intake::FsSource::new(&dir).unwrap(),
        &lp_intake::IngestOptions::default(),
    );
    let c = crit(
        &ing,
        CriterionKind::StandardTagReadBySafety,
        &["\"mode_tag\""],
    );
    let r = slice(&ing, &c, SliceMode::Ci);
    // The standard writer of mode_tag in OB Main is in the slice.
    assert!(
        r.ops.iter().any(|o| o.unit_name == "Main"),
        "{}",
        r.render_text(false)
    );
    let g = common::graph(&ing, lp_graph::Mode::Ci, &[]);
    let t = lp_slice::feeder::trace(&g);
    let e = t
        .entries
        .iter()
        .find(|e| e.boundary == "\"mode_tag\"")
        .expect("mode_tag feeds safety");
    assert!(e.writers.iter().any(|w| w.unit == "Main"), "{e:?}");
}
