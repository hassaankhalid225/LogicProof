//! The incompleteness summary (`DESIGN_NOTES.md` S-10): missing blocks, variable-index
//! writes and other widening sources are listed once, with their locations; a slice without
//! them says "complete"; the summary is deterministic and the same in `ci` and `is`.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{crit, graph, ingest_files, ingest_scl, line_of, slice, tags_xml};
use lp_graph::Mode;
use lp_intake::IngestOptions;
use lp_slice::{ContributorKind, CriterionKind, Incompleteness, SliceMode, Tier};

const SRC: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".a := "i0";
  "Vendor_DB"(inp := "D".a, outp => "D".m); // MISSING
  "ARR".a["D".idx] := "D".a; // VARIDX
  "Q_SF1" := "D".m AND "ARR".a[3];
  "D".c := "i1"; // CLEAN
  "Q_SF2" := "D".c;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR a : Bool; c : Bool; m : Bool; idx : Int; END_VAR
BEGIN
END_DATA_BLOCK
DATA_BLOCK "ARR"
VAR a : Array[0..7] of Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

const TAGS: [(&str, &str); 4] = [
    ("i0", "%I0.0"),
    ("i1", "%I0.1"),
    ("Q_SF1", "%Q0.0"),
    ("Q_SF2", "%Q0.1"),
];

fn at(line_marker: &str) -> String {
    format!("main.scl:{}:", line_of(SRC, line_marker))
}

#[test]
fn missing_block_and_variable_index_are_listed_once_with_locations() {
    let ing = ingest_scl(SRC, &TAGS);
    for mode in [SliceMode::Ci, SliceMode::Is, SliceMode::CiRefine] {
        let r = slice(
            &ing,
            &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]),
            mode,
        );
        let inc = &r.incompleteness;
        assert!(inc.top, "{}", inc.render_text(""));
        let calls: Vec<_> = inc.of_kind(ContributorKind::UnresolvedCall).collect();
        assert_eq!(calls.len(), 1, "{}", inc.render_text(""));
        assert!(calls[0].reason.contains("Vendor_DB"), "{}", calls[0].reason);
        assert!(calls[0].writes_top);
        assert!(
            calls[0]
                .source
                .iter()
                .any(|s| s.starts_with(&at("// MISSING"))),
            "{:?}",
            calls[0].source
        );
        let vi: Vec<_> = inc.of_kind(ContributorKind::VariableIndex).collect();
        assert!(!vi.is_empty(), "{}", inc.render_text(""));
        assert!(
            vi.iter()
                .any(|c| c.source.iter().any(|s| s.starts_with(&at("// VARIDX")))),
            "{}",
            inc.render_text("")
        );
        assert!(vi.iter().all(|c| c.location.contains("\"ARR\"")));
        let head = inc.headline();
        assert!(head.starts_with("incomplete: reaches Top"), "{head}");
        assert!(head.contains("unresolved-call 1"), "{head}");
        // Said once in the text, not per element.
        let text = r.render_text(false);
        assert_eq!(text.matches("incomplete:").count(), 1, "{text}");
        // The summary only explains: elements stay in the slice.
        assert!(r.ops_at(Tier::All).len() >= r.ops_at(Tier::Unwidened).len());
        let json = lp_canon::to_canonical_string(&r.to_value());
        assert!(json.contains("\"incompleteness\""), "{json}");
    }
}

#[test]
fn a_slice_without_missing_information_is_complete() {
    let ing = ingest_scl(SRC, &TAGS);
    let r = slice(
        &ing,
        &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF2\""]),
        SliceMode::CiRefine,
    );
    // The missing block writes Top, and Top reaches every read: also `"D".c`. The clean
    // chain is therefore still listed with the Top flood (sound), but not as a contributor
    // itself.
    let inc = &r.incompleteness;
    assert!(
        !inc.contributors
            .iter()
            .any(|c| c.source.iter().any(|s| s.starts_with(&at("// CLEAN")))),
        "{}",
        inc.render_text("")
    );
    let clean = SRC.replace(
        "  \"Vendor_DB\"(inp := \"D\".a, outp => \"D\".m); // MISSING\n",
        "",
    );
    let ing = ingest_scl(&clean, &TAGS);
    let r = slice(
        &ing,
        &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF2\""]),
        SliceMode::CiRefine,
    );
    assert!(
        r.incompleteness.is_complete(),
        "{}",
        r.incompleteness.render_text("")
    );
    assert_eq!(r.incompleteness.headline(), "complete");
    assert!(!r.render_text(false).contains("incomplete"));
}

#[test]
fn project_summary_is_deterministic_and_mode_independent() {
    let tags = tags_xml(&TAGS);
    let a = ingest_files(
        &[("main.scl", SRC), ("PLC tags/IO.xml", tags.as_str())],
        &IngestOptions::default(),
    );
    let b = ingest_files(
        &[("PLC tags/IO.xml", tags.as_str()), ("main.scl", SRC)],
        &IngestOptions::default(),
    );
    let ga = Incompleteness::of_graph(&graph(&a, Mode::Ci, &[]));
    let gb = Incompleteness::of_graph(&graph(&b, Mode::Ci, &[]));
    assert_eq!(ga, gb);
    assert_eq!(
        lp_canon::to_canonical_string(&ga.to_value()),
        lp_canon::to_canonical_string(&gb.to_value())
    );
    let gi = Incompleteness::of_graph(&graph(&a, Mode::Is, &[]));
    let key = |i: &Incompleteness| -> Vec<(ContributorKind, String, lp_graph::OpRef)> {
        i.contributors
            .iter()
            .map(|c| (c.kind, c.reason.clone(), c.op.clone()))
            .collect()
    };
    assert_eq!(key(&ga), key(&gi));
    assert!(ga.top);
    assert_eq!(ga.of_kind(ContributorKind::UnresolvedCall).count(), 1);
}
