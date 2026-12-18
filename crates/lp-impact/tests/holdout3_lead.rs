//! Lead adversarial checks on the ADR-0057 fixes (C-1 counter width, C-2 data-block type),
//! written by the lead without the fix agent's fixtures: the changed declaration reaches the
//! safety output only indirectly (through a global tag, a called FC, a UDT member). Each
//! must end "affected" or "unknown", never "not affected". Fixtures are SYNTHETIC; vendor
//! facts (TIA Portal accepting these sources) are UNVERIFIED.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{ingest_files, register, run, tags_xml};
use lp_impact::{ImpactReport, Verdict};
use lp_intake::IngestOptions;
use lp_slice::SliceMode;

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("q", "%Q0.0"),
    ("q5", "%Q0.1"),
    ("m_cv", "%MW10"),
];

fn impact(old: &str, new: &str, udt: Option<(&str, &str)>) -> ImpactReport {
    let tags = tags_xml(IO);
    let opts = IngestOptions::default();
    let version = |src: &str, u: Option<&str>| {
        let mut f = vec![("blocks/main.scl", src), ("PLC tags/IO.xml", tags.as_str())];
        if let Some(u) = u {
            f.push(("types/types.udt", u));
        }
        ingest_files(&f, &opts)
    };
    let o = version(old, udt.map(|u| u.0));
    let n = version(new, udt.map(|u| u.1));
    assert!(!o.has_blocking() && !n.has_blocking());
    run(
        &o,
        &n,
        &register(&[("SF-01", &["\"q\""]), ("SF-05", &["\"q5\""])]),
        SliceMode::CiRefine,
    )
}

fn never_not_affected(r: &ImpactReport, what: &str) {
    let f = r.function("SF-01").unwrap();
    assert_ne!(
        f.verdict,
        Verdict::NotAffected,
        "{what}: SF-01 must not be 'not affected'\n{}",
        r.render_text()
    );
    assert!(
        r.changes.semantic().count() >= 1,
        "{what}: the change must be visible\n{}",
        r.render_text()
    );
}

/// The counter value leaves the FB through a global memory tag; another block compares it.
#[test]
fn counter_width_reaches_the_output_through_a_global_tag() {
    let src = |ty: &str| {
        format!(
            r#"FUNCTION_BLOCK "Cnt"
   VAR
      c : {ty};
   END_VAR
BEGIN
   #c(CU := "a", R := "b", PV := 10);
   "m_cv" := #c.CV;
END_FUNCTION_BLOCK
DATA_BLOCK "Cnt_DB"
"Cnt"
BEGIN
END_DATA_BLOCK
FUNCTION "Cmp" : VOID
BEGIN
   "q" := "m_cv" > 150;
   "q5" := "b";
END_FUNCTION
ORGANIZATION_BLOCK "Main"
BEGIN
   "Cnt_DB"();
   "Cmp"();
END_ORGANIZATION_BLOCK
"#
        )
    };
    let r = impact(&src("CTU_INT"), &src("CTU_SINT"), None);
    never_not_affected(&r, "CTU_INT -> CTU_SINT via m_cv");
}

/// The counter DB is read in an FC that Main calls, not in Main itself.
#[test]
fn counter_db_type_reaches_a_reader_in_a_called_fc() {
    let src = |ty: &str| {
        format!(
            r#"DATA_BLOCK "Wip"
{ty}
BEGIN
END_DATA_BLOCK
FUNCTION "Rd" : VOID
BEGIN
   "q" := "Wip".CV > 150;
END_FUNCTION
ORGANIZATION_BLOCK "Main"
BEGIN
   "Wip".CTU(CU := "a", R := "b", PV := 10);
   "Rd"();
   "q5" := "b";
END_ORGANIZATION_BLOCK
"#
        )
    };
    let r = impact(&src("IEC_COUNTER"), &src("IEC_SCOUNTER"), None);
    never_not_affected(&r, "IEC_COUNTER -> IEC_SCOUNTER read in FC");
}

/// A timer family switch (on-delay to off-delay) of a multi-instance: same pins, other
/// behaviour.
#[test]
fn timer_family_switch_is_seen() {
    let src = |ty: &str| {
        format!(
            r#"FUNCTION_BLOCK "Tm"
   VAR
      t : {ty};
   END_VAR
BEGIN
   #t(IN := "a", PT := T#1S);
   "q" := #t.Q;
   "q5" := "b";
END_FUNCTION_BLOCK
DATA_BLOCK "Tm_DB"
"Tm"
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
   "Tm_DB"();
END_ORGANIZATION_BLOCK
"#
        )
    };
    let r = impact(&src("TON_TIME"), &src("TOF_TIME"), None);
    never_not_affected(&r, "TON_TIME -> TOF_TIME");
}

/// A global DB switched from one UDT to another whose member of the same name has another
/// type; the safety output reads that member.
#[test]
fn db_switched_between_udts_reaches_the_reader() {
    let udts = r#"TYPE "UdtA"
   STRUCT
      x : Int;
   END_STRUCT;
END_TYPE
TYPE "UdtB"
   STRUCT
      x : SInt;
   END_STRUCT;
END_TYPE
"#;
    let src = |ty: &str| {
        format!(
            r#"DATA_BLOCK "D"
"{ty}"
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
   "D".x := "D".x + 1;
   "q" := "D".x > 150;
   "q5" := "b";
END_ORGANIZATION_BLOCK
"#
        )
    };
    let r = impact(&src("UdtA"), &src("UdtB"), Some((udts, udts)));
    never_not_affected(&r, "DB UdtA -> UdtB");
}
