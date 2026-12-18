//! Determinism of the impact report (D-01..D-12, O-35) and properties over random synthetic
//! SCL programs: an unchanged project yields no *affected* verdict, a change of the output
//! statement is always *affected*, and the report is byte-identical across runs and file
//! orders. The pinned hash catches a change across platforms or builds; update it only
//! together with an intended change of the report form (`DESIGN_NOTES.md` IM-12).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::fmt::Write as _;

use common::{ingest_files, register, run, tags_xml};
use lp_impact::Verdict;
use lp_slice::SliceMode;
use proptest::prelude::*;

const TAGS: [(&str, &str); 6] = [
    ("i0", "%I0.0"),
    ("i1", "%I0.1"),
    ("i2", "%I0.2"),
    ("i3", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
    ("lamp", "%Q0.1"),
];

fn ingest(src: &str, reverse: bool) -> lp_intake::Ingested {
    let t = tags_xml(&TAGS);
    let mut files = vec![("main.scl", src), ("PLC tags/IO.xml", t.as_str())];
    if reverse {
        files.reverse();
    }
    ingest_files(&files, &lp_intake::IngestOptions::default())
}

const OLD: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Door1"(closed := "i0", locked := "i1");
  "Door2"(closed := "i2", locked := "i3");
  "Q_SF1" := "Door1".ok AND "D".run;
  "lamp" := "Door2".ok;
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
DATA_BLOCK "D"
VAR RETAIN run : Bool := FALSE; END_VAR
BEGIN
END_DATA_BLOCK
"#;

fn new_src() -> String {
    OLD.replace("closed := \"i2\"", "closed := \"i1\"")
        .replace("run : Bool := FALSE", "run : Bool := TRUE")
}

#[test]
fn impact_json_and_hash_are_stable() {
    let reg = register(&[("SF-1", &["\"Q_SF1\""]), ("SF-2", &["\"lamp\""])]);
    let new = new_src();
    let a = run(
        &ingest(OLD, false),
        &ingest(&new, false),
        &reg,
        SliceMode::CiRefine,
    );
    let b = run(
        &ingest(OLD, true),
        &ingest(&new, true),
        &reg,
        SliceMode::CiRefine,
    );
    assert_eq!(a.to_json(), b.to_json());
    assert_eq!(a.render_text(), b.render_text());
    assert_eq!(a.function("SF-1").unwrap().verdict, Verdict::Affected);
    assert_eq!(a.function("SF-2").unwrap().verdict, Verdict::Affected);
    assert_eq!(a.hash(), PINNED, "{}", a.render_text());
}

/// Hash of the impact report of this scenario (`analysis` kind over the canonical JSON).
/// Re-pinned for ADR-0025 condition 8 (`analysis_version`) and IM-16 (`not_called`), and for
/// `lp-analysis/2` (holdout2 fixes), `lp-analysis/3` (SD documented subset folded, SD-19) and
/// `lp-analysis/4` (L5X aliases), `lp-analysis/5` (analysis coverage, ADR-0054) and
/// `lp-analysis/6` (holdout3 fixes, ADR-0057), `lp-analysis/7` (ADR-0058) and `lp-analysis/8`
/// (ADR-0061); each time only the `analysis_version` fields (and with them the embedded
/// `diff_hash`) differ (checked for `/6` by recomputing the `/5` pin from the new JSON; for `/7`
/// and `/8` the previous pin still held with the version constant set back).
const PINNED: &str = "9cfcec11b6d88b3086b14ac325471ee54917af282371b600cbeb7a45664dada7";

#[derive(Debug, Clone)]
enum Stmt {
    Assign { dst: usize, a: usize, b: usize },
    Guarded { cond: usize, dst: usize, a: usize },
}

fn operand(i: usize) -> String {
    if i < 4 {
        format!("\"D\".v{i}")
    } else {
        format!("\"i{}\"", i - 4)
    }
}

fn stmt() -> impl Strategy<Value = Stmt> {
    prop_oneof![
        (0..4_usize, 0..8_usize, 0..8_usize).prop_map(|(dst, a, b)| Stmt::Assign { dst, a, b }),
        (0..8_usize, 0..4_usize, 0..8_usize).prop_map(|(cond, dst, a)| Stmt::Guarded {
            cond,
            dst,
            a
        }),
    ]
}

fn program(main: &[Stmt], negate: bool) -> String {
    let mut s = String::from("ORGANIZATION_BLOCK \"Main\"\nBEGIN\n");
    for st in main {
        match st {
            Stmt::Assign { dst, a, b } => {
                let _ = writeln!(s, "  \"D\".v{dst} := {} AND {};", operand(*a), operand(*b));
            }
            Stmt::Guarded { cond, dst, a } => {
                let _ = writeln!(
                    s,
                    "  IF {} THEN \"D\".v{dst} := {}; END_IF;",
                    operand(*cond),
                    operand(*a)
                );
            }
        }
    }
    let _ = writeln!(
        s,
        "  \"Q_SF1\" := {}\"D\".v0;",
        if negate { "NOT " } else { "" }
    );
    s.push_str("  \"lamp\" := \"D\".v3;\nEND_ORGANIZATION_BLOCK\n");
    s.push_str("DATA_BLOCK \"D\"\nVAR v0 : Bool; v1 : Bool; v2 : Bool; v3 : Bool; END_VAR\nBEGIN\nEND_DATA_BLOCK\n");
    s
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(32))]

    #[test]
    fn unchanged_project_has_no_affected_function(main in prop::collection::vec(stmt(), 0..8)) {
        let reg = register(&[("SF-1", &["\"Q_SF1\""]), ("SF-2", &["\"lamp\""])]);
        let p = ingest(&program(&main, false), false);
        let r = run(&p, &p, &reg, SliceMode::CiRefine);
        prop_assert!(r.functions.iter().all(|f| f.verdict == Verdict::NotAffected));
    }

    #[test]
    fn output_change_is_affected_and_deterministic(main in prop::collection::vec(stmt(), 0..8)) {
        let reg = register(&[("SF-1", &["\"Q_SF1\""]), ("SF-2", &["\"lamp\""])]);
        let (a, b) = (program(&main, false), program(&main, true));
        let r1 = run(&ingest(&a, false), &ingest(&b, false), &reg, SliceMode::CiRefine);
        let r2 = run(&ingest(&a, true), &ingest(&b, true), &reg, SliceMode::CiRefine);
        prop_assert_eq!(r1.function("SF-1").unwrap().verdict, Verdict::Affected);
        prop_assert_eq!(r1.to_json(), r2.to_json());
        prop_assert_eq!(r1.hash(), r2.hash());
    }
}
