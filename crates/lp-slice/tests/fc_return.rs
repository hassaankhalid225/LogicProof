//! SCL function return values (lp-lower L-06, lp-graph open question 4): every spelling of the
//! return value (`#Fc`, `Fc`, `"Fc"`, `#Ret_Val`) is the `Return` declaration, so a slice
//! through a function result is precise and does not reach `Top`. A function without a return
//! value keeps `#Fc` unresolved (widened), never dropped.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{crit, ingest_scl, slice, witness};
use lp_slice::{CriterionKind, SliceMode, Tier};

fn src(ret: &str, assign: &str) -> String {
    format!(
        r#"
FUNCTION "Scale" : {ret}
VAR_INPUT a : Bool; b : Bool; END_VAR
BEGIN
  {assign} := #a AND #b;
END_FUNCTION
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "Scale"(a := "i0", b := "i1") OR "i2";
  "Q_SF2" := "i3";
END_ORGANIZATION_BLOCK
"#
    )
}

const TAGS: [(&str, &str); 6] = [
    ("i0", "%I0.0"),
    ("i1", "%I0.1"),
    ("i2", "%I0.2"),
    ("i3", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
    ("Q_SF2", "%Q0.1"),
];

#[test]
fn every_spelling_of_the_return_value_slices_precisely() {
    let mut reference = None;
    for spelling in [
        "#Scale",
        "Scale",
        "\"Scale\"",
        "#Ret_Val",
        "#RET_VAL",
        "#scale",
    ] {
        let s = src("Bool", spelling);
        let ing = ingest_scl(&s, &TAGS);
        for mode in [SliceMode::Ci, SliceMode::Is, SliceMode::CiRefine] {
            let r = slice(
                &ing,
                &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF1\""]),
                mode,
            );
            let text = r.render_text(true);
            assert!(r.incompleteness.is_complete(), "{spelling}: {text}");
            assert!(r.sources.top.is_empty(), "{spelling}: {text}");
            assert_eq!(r.tiers.fine, r.tiers.all, "{spelling}: {text}");
            assert!(r.ops.iter().all(|o| o.tier == Tier::Fine), "{text}");
            for i in ["i0", "i1", "i2"] {
                let target = format!("In [\"{i}\"]");
                assert!(r.sources.inputs.contains(&target), "{spelling}: {text}");
                assert!(witness(&r, &target).is_some(), "{spelling}: {text}");
            }
            assert!(
                !r.sources.inputs.iter().any(|s| s.contains("i3")),
                "{spelling}: {text}"
            );
            let path = witness(&r, "In [\"i0\"]").unwrap().join("\n");
            assert!(
                path.lines()
                    .any(|l| l.contains("--> Fo Scale") && l.ends_with("#Ret_Val]")),
                "{path}"
            );
            let ops = r.ops_at(Tier::Fine);
            match &reference {
                None => reference = Some(ops),
                Some(o) => assert_eq!(o, &ops, "{spelling}"),
            }
        }
    }
}

#[test]
fn a_function_without_return_value_keeps_its_own_name_unresolved() {
    let s = src("Void", "#Scale");
    let ing = ingest_scl(&s, &TAGS);
    let r = slice(
        &ing,
        &crit(&ing, CriterionKind::SafetyOutput, &["\"Q_SF2\""]),
        SliceMode::Ci,
    );
    let text = r.render_text(false);
    // The unresolved write may reach every read: widened, never dropped.
    assert!(!r.incompleteness.is_complete(), "{text}");
    assert!(!r.sources.top.is_empty(), "{text}");
}
