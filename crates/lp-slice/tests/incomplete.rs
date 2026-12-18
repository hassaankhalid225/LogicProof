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

// SYNTHETIC: a variable-index write in a block and in a called function, a plain element
// write, a plain element write from a variable-index read, and a reader of elements 2, 3 and
// 10 that also reads with a variable index (S-15).
const ELEMENTS: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "ARR".a["D".idx] := "i0"; // VARW
  "ARR".a[2] := "i1"; // PLAIN
  "Fill"(); // CALL
  "ARR".a[5] := "ARR".a["D".k] AND "i0"; // BOTH
  "Q_SF1" := "ARR".a[2] AND "ARR".a[3] AND "ARR".a[10] AND "ARR".a["D".j];
END_ORGANIZATION_BLOCK
FUNCTION "Fill" : Void
BEGIN
  "ARR".a["D".k] := "i1"; // FILL
END_FUNCTION
DATA_BLOCK "D"
VAR idx : Int; j : Int; k : Int; END_VAR
BEGIN
END_DATA_BLOCK
DATA_BLOCK "ARR"
VAR a : Array[0..15] of Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

fn elements_at(src: &str, marker: &str) -> String {
    format!("main.scl:{}:", line_of(src, marker))
}

/// S-15 (ADR-0061): the elements an op reaches through its own variable-index access are one
/// contributor for `W` with the elements in location order; a plain element access stays its
/// own contributor; ci, is and ci+refine list the same contributors; counts are per op.
#[test]
fn elements_of_a_variable_index_access_are_one_contributor() {
    let ing = ingest_scl(ELEMENTS, &TAGS);
    let mut texts = Vec::new();
    for mode in [SliceMode::Ci, SliceMode::Is, SliceMode::CiRefine] {
        let r = slice(
            &ing,
            &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]),
            mode,
        );
        let inc = &r.incompleteness;
        let text = inc.render_text("");
        let at = |m: &str| {
            let p = elements_at(ELEMENTS, m);
            inc.of_kind(ContributorKind::VariableIndex)
                .filter(|c| c.source.iter().any(|s| s.starts_with(&p)))
                .collect::<Vec<_>>()
        };
        let w = at("// VARW");
        assert_eq!(w.len(), 1, "{text}");
        assert_eq!(w[0].location, "\"ARR\".a[*]", "{text}");
        assert_eq!(
            w[0].elements,
            ["\"ARR\".a[3]", "\"ARR\".a[5]", "\"ARR\".a[10]"],
            "{text}"
        );
        let fill = at("// FILL");
        assert_eq!(fill.len(), 1, "{text}");
        assert_eq!(fill[0].location, "\"ARR\".a[*]", "{text}");
        assert_eq!(
            fill[0].elements,
            [
                "\"ARR\".a[2]",
                "\"ARR\".a[3]",
                "\"ARR\".a[5]",
                "\"ARR\".a[10]"
            ],
            "{text}"
        );
        // The call links the callee's pieces: one contributor at the call too.
        let call = at("// CALL");
        assert_eq!(call.len(), 1, "{text}");
        assert_eq!(call[0].location, "\"ARR\".a[*]", "{text}");
        assert!(!call[0].elements.is_empty(), "{text}");
        // Its own variable-index read is one group; its plain write of `a[5]`, which reaches
        // the variable-index read of `Q_SF1`, keeps its own location.
        let both = at("// BOTH");
        assert_eq!(both.len(), 2, "{text}");
        assert_eq!(both[0].location, "\"ARR\".a[*]", "{text}");
        assert!(!both[0].elements.is_empty(), "{text}");
        assert_eq!(both[1].location, "\"ARR\".a[5]", "{text}");
        assert!(both[1].elements.is_empty(), "{text}");
        // A plain element write is not part of a group.
        let plain = at("// PLAIN");
        assert_eq!(plain.len(), 1, "{text}");
        assert_eq!(plain[0].location, "\"ARR\".a[2]", "{text}");
        assert!(plain[0].elements.is_empty(), "{text}");
        // Counts are distinct ops (six), not contributors (seven: `// BOTH` has two).
        let vi = inc
            .of_kind(ContributorKind::VariableIndex)
            .map(|c| &c.op)
            .collect::<std::collections::BTreeSet<_>>()
            .len();
        assert_eq!(
            (vi, inc.of_kind(ContributorKind::VariableIndex).count()),
            (6, 7),
            "{text}"
        );
        assert!(
            inc.headline().contains(&format!("variable-index {vi}")),
            "{text}"
        );
        assert!(
            text.contains("\"ARR\".a[*] (2 elements: \"ARR\".a[3], \"ARR\".a[10])"),
            "{text}"
        );
        let json = lp_canon::to_canonical_string(&inc.to_value());
        assert_eq!(json.matches("\"elements\"").count(), 5, "{json}");
        texts.push(text);
    }
    assert!(texts.windows(2).all(|w| w[0] == w[1]), "{texts:?}");
}
