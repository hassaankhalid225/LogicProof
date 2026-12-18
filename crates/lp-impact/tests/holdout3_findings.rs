//! Regression tests for the findings of the third hold-out evaluation (holdout3, C-1, C-2,
//! F-4, CNT-100; `crates/lp-eval/RESULTS_HOLDOUT3.md`, ADR-0057). Every fixture here is
//! SYNTHETIC: self-authored from the finding's minimal reproduction, not a vendor export and
//! not taken from the frozen hold-out corpus. Vendor facts the fixtures rely on are
//! UNVERIFIED (in particular that TIA Portal compiles `#c.CV > 150` with a `SINT` `CV`).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{changes, expect, ingest_files, register, run, tags_xml};
use lp_diff::{Category, ChangeRecord, ElementRef, SeedRef};
use lp_impact::{ImpactOptions, ImpactReport, Verdict, impact};
use lp_intake::{IngestOptions, Ingested};
use lp_model::ModelHints;
use lp_model::tasks::RuntimeGroupHint;
use lp_slice::SliceMode;

const REFINE: SliceMode = SliceMode::CiRefine;

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("q", "%Q0.0"),
    ("q5", "%Q0.1"),
];

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

fn ingest(files: &[(&str, &str)], hints: Option<&ModelHints>) -> Ingested {
    let opts = IngestOptions {
        hints: hints.cloned().unwrap_or_default(),
        ..IngestOptions::default()
    };
    ingest_files(files, &opts)
}

/// Impact of two versions of `blocks/main.scl` (plus the tag table), SF-01 = `"q"`,
/// SF-05 = `"q5"`.
fn scl_impact(old: &str, new: &str) -> ImpactReport {
    let tags = tags_xml(IO);
    let o = ingest(
        &[("blocks/main.scl", old), ("PLC tags/IO.xml", &tags)],
        None,
    );
    let n = ingest(
        &[("blocks/main.scl", new), ("PLC tags/IO.xml", &tags)],
        None,
    );
    assert!(!o.has_blocking() && !n.has_blocking());
    run(
        &o,
        &n,
        &register(&[("SF-01", &["\"q\""]), ("SF-05", &["\"q5\""])]),
        REFINE,
    )
}

fn interface_changes(r: &ImpactReport) -> usize {
    r.changes
        .semantic()
        .filter(|c| c.categories.contains(&Category::Interface))
        .count()
}

// ---------------------------------------------------------------------------------------
// C-1: the declared width of an IEC counter (and any sized system instance type) is part of
// the unit's semantics.

/// The C-1 reproduction: a multi-instance counter in an FB called from `Main`.
fn counter_fb(ty: &str, reader: &str) -> String {
    format!(
        r#"FUNCTION_BLOCK "Cnt"
   VAR
      c : {ty};
   END_VAR
BEGIN
   #c(CU := "a", R := "b", PV := 10);
   {reader}
   "q5" := "c";
END_FUNCTION_BLOCK
DATA_BLOCK "Cnt_DB"
"Cnt"
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
   "Cnt_DB"();
END_ORGANIZATION_BLOCK
"#
    )
}

#[test]
fn c1_counter_instance_width_is_a_change_and_reaches_the_reader() {
    let reader = r#""q" := #c.CV > 150;"#;
    let r = scl_impact(
        &counter_fb("CTU_INT", reader),
        &counter_fb("CTU_SINT", reader),
    );
    assert_eq!(interface_changes(&r), 1, "{}", r.render_text());
    let f = r.function("SF-01").unwrap();
    assert_eq!(f.verdict, Verdict::Affected, "{}", r.render_text());
    assert_eq!(f.rule, "V2");
    assert!(f.path.is_some(), "an affected verdict has a path");
    expect(&r, "SF-05", Verdict::NotAffected, &[]);
    assert!(r.unmapped_seeds.is_empty(), "{:?}", r.unmapped_seeds);
}

#[test]
fn c1_every_sized_family_member_change_is_seen() {
    // One catalogue entry per family; the declared name must stay apart (ADR-0057).
    let cases = [
        ("CTU_INT", "CTU_DINT", r#""q" := #c.Q;"#),
        ("CTU_USINT", "CTU_UINT", r#""q" := #c.Q;"#),
        ("CTD_INT", "CTD_SINT", r#""q" := #c.Q;"#),
        ("CTUD_INT", "CTUD_LINT", r#""q" := #c.QU;"#),
        ("TOF_TIME", "TOF_LTIME", r#""q" := #c.Q;"#),
        ("TP_TIME", "TP_LTIME", r#""q" := #c.Q;"#),
        ("TONR_TIME", "TONR_LTIME", r#""q" := #c.Q;"#),
        ("TON_TIME", "TON_LTIME", r#""q" := #c.Q;"#),
    ];
    for (from, to, reader) in cases {
        let call = if from.starts_with("CT") {
            r#"#c(CU := "a", R := "b", PV := 10);"#
        } else {
            r#"#c(IN := "a", PT := T#1S);"#
        };
        let src = |ty: &str| {
            let s = counter_fb(ty, reader);
            let s = s.replace(r#"#c(CU := "a", R := "b", PV := 10);"#, call);
            if from.starts_with("CTD") {
                s.replace("CU := \"a\", R := \"b\"", "CD := \"a\", LD := \"b\"")
            } else if from.starts_with("CTUD") {
                s.replace("CU := \"a\"", "CU := \"a\", CD := \"c\"")
            } else {
                s
            }
        };
        let r = scl_impact(&src(from), &src(to));
        assert_eq!(
            interface_changes(&r),
            1,
            "{from} -> {to}\n{}",
            r.render_text()
        );
        let f = r.function("SF-01").unwrap();
        assert_ne!(
            f.verdict,
            Verdict::NotAffected,
            "{from} -> {to}\n{}",
            r.render_text()
        );
        expect(&r, "SF-05", Verdict::NotAffected, &[]);
    }
}

#[test]
fn c1_same_type_in_another_letter_case_is_not_a_change() {
    let reader = r#""q" := #c.CV > 150;"#;
    let r = scl_impact(
        &counter_fb("CTU_INT", reader),
        &counter_fb("ctu_int", reader),
    );
    assert_eq!(r.changes.semantic().count(), 0, "{}", r.render_text());
    expect(&r, "SF-01", Verdict::NotAffected, &[]);
}

#[test]
fn cnt100_widening_a_counter_that_only_feeds_q_is_affected() {
    // CNT-100 (frozen holdout3 mutation, reproduced here): CTU_INT -> CTU_DINT, PV 12, only
    // Q used. The behaviour is equal for the counts that occur, but LogicProof does not
    // compute value ranges for counters (§f.8 does not cover them), so the structural rule
    // applies: the declaration changed, the call op that updates the instance and the read
    // of Q are seeded, and the path to the output is not widened: affected (V2). The frozen
    // label accepts affected, unknown or not affected for this pair.
    let reader = r#""q" := #c.Q;"#;
    let old = counter_fb("CTU_INT", reader).replace("PV := 10", "PV := 12");
    let new = counter_fb("CTU_DINT", reader).replace("PV := 10", "PV := 12");
    let r = scl_impact(&old, &new);
    assert_eq!(interface_changes(&r), 1, "{}", r.render_text());
    expect(&r, "SF-01", Verdict::Affected, &[]);
    expect(&r, "SF-05", Verdict::NotAffected, &[]);
}

// ---------------------------------------------------------------------------------------
// C-2: a unit-level change of a data block (its system type) seeds the block's accesses.

fn counter_db(ty: &str, reader: &str) -> String {
    format!(
        r#"DATA_BLOCK "Wip"
{ty}
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
   "Wip".CTU(CU := "a", R := "b", PV := 10);
   {reader}
   "q5" := "c";
END_ORGANIZATION_BLOCK
"#
    )
}

#[test]
fn c2_counter_db_type_change_reaches_the_reader() {
    let reader = r#""q" := "Wip".CV > 150;"#;
    let r = scl_impact(
        &counter_db("IEC_COUNTER", reader),
        &counter_db("IEC_SCOUNTER", reader),
    );
    assert_eq!(r.changes.semantic().count(), 1, "{}", r.render_text());
    let f = r.function("SF-01").unwrap();
    assert_eq!(f.verdict, Verdict::Affected, "{}", r.render_text());
    assert_eq!(f.rule, "V2");
    expect(&r, "SF-05", Verdict::NotAffected, &[]);
    assert!(r.unmapped_seeds.is_empty(), "{:?}", r.unmapped_seeds);
}

#[test]
fn c2_db_type_change_of_an_unused_db_affects_nothing() {
    // Negative: nothing reads or writes "Spare"; its storage seeds map to no node, which is
    // not a mapping gap (no analysed code can depend on it).
    let src = |ty: &str| {
        format!(
            "DATA_BLOCK \"Spare\"\n{ty}\nBEGIN\nEND_DATA_BLOCK\n{}",
            counter_db("IEC_COUNTER", r#""q" := "Wip".Q;"#)
        )
    };
    let r = scl_impact(&src("IEC_COUNTER"), &src("IEC_DCOUNTER"));
    assert_eq!(r.changes.semantic().count(), 1, "{}", r.render_text());
    expect(&r, "SF-01", Verdict::NotAffected, &[]);
    expect(&r, "SF-05", Verdict::NotAffected, &[]);
}

#[test]
fn c2_a_semantic_change_that_cannot_be_placed_is_never_not_affected() {
    // IM-27: a unit seed with no graph node in a version where the unit is not known to be
    // uncalled. Built by hand (the diff no longer produces one for data blocks), on a data
    // block, which has no code frame.
    let reader = r#""q" := "Wip".CV > 150;"#;
    let tags = tags_xml(IO);
    let src = counter_db("IEC_COUNTER", reader);
    let o = ingest(
        &[("blocks/main.scl", &src), ("PLC tags/IO.xml", &tags)],
        None,
    );
    let n = ingest(
        &[("blocks/main.scl", &src), ("PLC tags/IO.xml", &tags)],
        None,
    );
    let mut cs = changes(&o, &n);
    assert_eq!(cs.semantic().count(), 0);
    let unit = o
        .model
        .project
        .devices
        .values()
        .flat_map(|d| d.units.iter())
        .find(|(_, u)| u.name == "Wip")
        .map(|(s, _)| s.clone())
        .unwrap();
    let el = ElementRef::Unit {
        unit: unit.clone(),
        name: "Wip".to_owned(),
    };
    let mut rec = ChangeRecord::new(Some(el.clone()), Some(el));
    rec.categories.insert(Category::Attribute);
    rec.seeds_old.insert(SeedRef::Unit { unit: unit.clone() });
    rec.seeds_new.insert(SeedRef::Unit { unit });
    cs.records.push(rec.seal());
    let cat = lp_catalog::Catalogue::builtin().unwrap();
    let reg = register(&[("SF-01", &["\"q\""]), ("SF-05", &["\"q5\""])]);
    let opts = ImpactOptions {
        mode: REFINE,
        ..ImpactOptions::default()
    };
    let r = impact(&o.model, &n.model, &cs, &reg, cat, &opts).unwrap();
    for id in ["SF-01", "SF-05"] {
        let f = r.function(id).unwrap();
        assert_eq!(f.verdict, Verdict::Unknown, "{id}\n{}", r.render_text());
        assert_eq!(f.rule, "unmapped", "{id}");
        assert_eq!(f.changes.len(), 1);
    }
    assert!(!r.unmapped_seeds.is_empty());
}

// ---------------------------------------------------------------------------------------
// F-4: an unresolved call in standard code, next to an F-block.

const SD_F: &str = r#"{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION_BLOCK "F_Hoist"
    { S7_Language := "SCL" }
    NETWORK
        "q" := "a" AND "b";
    END_NETWORK
END_FUNCTION_BLOCK
"#;

const STD: &str = r#"DATA_BLOCK "Disp"
   VAR
      show : Real;
      x : Real;
   END_VAR
BEGIN
END_DATA_BLOCK
FUNCTION_BLOCK "HoistCalc"
BEGIN
   "Disp".show := SQRT("Disp".x * "Disp".x);
END_FUNCTION_BLOCK
DATA_BLOCK "HoistCalc_DB"
"HoistCalc"
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
   "HoistCalc_DB"();
   "q5" := "c";
END_ORGANIZATION_BLOCK
"#;

fn f4_impact(std_new: &str) -> ImpactReport {
    let tags = tags_xml(IO);
    let h = ModelHints {
        runtime_groups: vec![RuntimeGroupHint {
            id: "RTG1".to_owned(),
            main_block: "F_Hoist".to_owned(),
            calling_task: None,
        }],
        ..ModelHints::default()
    };
    let files = |s: &str| {
        ingest(
            &[
                ("safety/F.s7dcl", SD_F),
                ("blocks/std.scl", s),
                ("PLC tags/IO.xml", &tags),
            ],
            Some(&h),
        )
    };
    run(
        &files(STD),
        &files(std_new),
        &register(&[("SF-01", &["\"q\""]), ("SF-05", &["\"q5\""])]),
        REFINE,
    )
}

#[test]
fn f4_an_unresolved_call_in_standard_code_is_never_affected_through_the_f_block() {
    let new = edit(STD, "SQRT(\"Disp\".x * \"Disp\".x)", "SQR(\"Disp\".x)");
    let r = f4_impact(&new);
    assert!(r.unresolved_calls() > 0, "{}", r.render_text());
    for id in ["SF-01", "SF-05"] {
        let f = r.function(id).unwrap();
        // Paths through the unknown call are widened: unknown, never affected on a one-hop
        // path through the F-block, never not affected.
        assert_eq!(f.verdict, Verdict::Unknown, "{id}\n{}", r.render_text());
        assert!(f.rule.starts_with("V3"), "{id}: {}", f.rule);
    }
    // The F-block's possible run in `Main` (only through the unknown call) is reported, but
    // as information, not as a seed.
    let exec: Vec<&ChangeRecord> = r
        .changes
        .records
        .iter()
        .filter(|c| c.edits.iter().any(|e| e.at == "execution"))
        .collect();
    assert!(exec.iter().all(|c| !c.semantic), "{exec:?}");
    // `Main` is not called a safety task because of a possibility.
    let text = r.render_text();
    assert!(!text.contains("Safety (inferred)"), "{text}");
}

#[test]
fn f4_a_known_call_of_safety_code_still_moves_the_unit() {
    // Negative of the above: a direct call of the F-block from `Main` is a real context
    // change (seeded, so the F-block's function is affected).
    let new = edit(
        STD,
        "   \"HoistCalc_DB\"();\n",
        "   \"HoistCalc_DB\"();\n   \"F_Hoist_DB\"();\n",
    );
    let new = format!("{new}DATA_BLOCK \"F_Hoist_DB\"\n\"F_Hoist\"\nBEGIN\nEND_DATA_BLOCK\n");
    let r = f4_impact(&new);
    let f = r.function("SF-01").unwrap();
    assert_ne!(f.verdict, Verdict::NotAffected, "{}", r.render_text());
}
