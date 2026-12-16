//! Oracles of `ANALYSIS_SPEC.md` §m.2 for diff and impact verdicts, on self-authored SCL
//! old/new pairs (SYNTHETIC fixtures, not vendor exports). Each test changes the old source
//! by one textual edit and checks the verdict, its qualifiers and the evidence.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{expect, ingest_files, ingest_scl, register, run, run_scl, sf1};
use lp_impact::{Qualifier, Verdict};
use lp_intake::IngestOptions;
use lp_model::ModelHints;
use lp_model::tasks::RuntimeGroupHint;
use lp_slice::SliceMode;

const REFINE: SliceMode = SliceMode::CiRefine;

/// `src` with `from` replaced by `to` (exactly one occurrence).
fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

fn cats(r: &lp_impact::ImpactReport) -> Vec<String> {
    r.changes
        .semantic()
        .flat_map(|c| c.categories.iter().map(|x| x.as_str().to_owned()))
        .collect()
}

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("dd", "%I0.3"),
    ("start", "%I0.4"),
    ("stop", "%I0.5"),
    ("stop2", "%I0.6"),
    ("start2", "%I0.7"),
    ("Maint", "%I1.0"),
    ("x", "%I1.1"),
    ("x2", "%I1.2"),
    ("Q_SF1", "%Q0.0"),
    ("lamp", "%Q0.1"),
    ("Lamp", "%Q0.2"),
];

const O01: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "a" AND "b"; // NW1
  "lamp" := "c"; // NW2
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o01_series_logic_change_is_affected() {
    let new = edit(O01, "\"a\" AND \"b\"", "\"a\" AND NOT \"b\"");
    let r = run_scl(O01, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    assert_eq!(cats(&r), ["logic"]);
    let f = sf1(&r);
    assert_eq!(f.changes.len(), 1);
    assert!(f.path.is_some());
}

#[test]
fn o02_unrelated_change_is_not_affected() {
    let new = edit(O01, "\"lamp\" := \"c\"", "\"lamp\" := \"dd\"");
    let r = run_scl(O01, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
    assert_eq!(cats(&r), ["wiring"]);
    assert_eq!(sf1(&r).rule, "V5");
}

const O03: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".run := ("start" OR "D".run) AND NOT "stop";
  "Q_SF1" := "D".run;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR run : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o03_seal_in_latch_wiring_change() {
    let new = edit(O03, "NOT \"stop\"", "NOT \"stop2\"");
    let r = run_scl(O03, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    assert_eq!(cats(&r), ["wiring"]);
    let (_, path) = sf1(&r).path.clone().unwrap();
    assert!(
        !path.iter().any(|l| l.contains("--NS")),
        "same scan: {path:?}"
    );
}

const O04: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "D".run; // NW1
  IF "start" THEN "D".run := TRUE; END_IF; // NW2
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR run : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o04_latch_observed_in_the_next_scan() {
    let new = edit(O04, "IF \"start\"", "IF \"start2\"");
    let r = run_scl(O04, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    let (_, path) = sf1(&r).path.clone().unwrap();
    assert_eq!(
        path.iter().filter(|l| l.contains("--NS")).count(),
        1,
        "{path:?}"
    );
}

const O08: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Door_DB"(x := "a");
  "Q_SF1" := "Door_DB".q;
  "Lamp_DB"(x := "b");
  "lamp" := "Lamp_DB".q;
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "FB_Door"
VAR_INPUT x : Bool; END_VAR
VAR_OUTPUT q : Bool; END_VAR
VAR t1 : TON; END_VAR
BEGIN
  #t1(IN := #x, PT := T#500ms);
  #q := #t1.Q;
END_FUNCTION_BLOCK
FUNCTION_BLOCK "FB_Lamp"
VAR_INPUT x : Bool; END_VAR
VAR_OUTPUT q : Bool; END_VAR
VAR t2 : TON; END_VAR
BEGIN
  #t2(IN := #x, PT := T#2s);
  #q := #t2.Q;
END_FUNCTION_BLOCK
DATA_BLOCK "Door_DB"
"FB_Door"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "Lamp_DB"
"FB_Lamp"
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o08_timer_preset_is_affected_timing() {
    let new = edit(O08, "T#500ms", "T#300ms");
    let r = run_scl(O08, &new, IO, REFINE);
    assert_eq!(cats(&r), ["timer-preset"]);
    assert!(
        r.changes
            .semantic()
            .all(|c| c.tags.contains(&lp_diff::Tag::Timing))
    );
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::Timing]);
}

#[test]
fn o08b_timer_preset_on_a_lamp_is_not_affected() {
    let new = edit(O08, "T#2s", "T#3s");
    let r = run_scl(O08, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

const O12: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "DataToSafety".run := "Start_PB" AND NOT "Fault";
END_ORGANIZATION_BLOCK
ORGANIZATION_BLOCK "Cyc"
BEGIN
  "Safe_DB"();
END_ORGANIZATION_BLOCK
DATA_BLOCK "DataToSafety"
VAR run : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

const O12_SAFE: &str = r#"{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION_BLOCK "FB_Safe"
    VAR
        x : Bool;
    END_VAR

    { S7_Language := "SCL" }
    NETWORK
        "Q_SF1" := "DataToSafety".run AND "Estop_OK";
    END_NETWORK
END_FUNCTION_BLOCK
"#;

const O12_DB: &str = r#"DATA_BLOCK "Safe_DB"
VERSION : 0.1
"FB_Safe"
BEGIN
END_DATA_BLOCK
"#;

fn o12_project(main: &str) -> lp_intake::Ingested {
    let tags = common::tags_xml(&[
        ("Start_PB", "%I0.0"),
        ("Fault", "%I0.1"),
        ("Fault2", "%I0.3"),
        ("Estop_OK", "%I0.2"),
        ("Q_SF1", "%Q0.0"),
    ]);
    let opts = IngestOptions {
        hints: ModelHints {
            runtime_groups: vec![RuntimeGroupHint {
                id: "RTG1".to_owned(),
                main_block: "FB_Safe".to_owned(),
                calling_task: Some("Cyc".to_owned()),
            }],
            ..ModelHints::default()
        },
        ..IngestOptions::default()
    };
    ingest_files(
        &[
            ("main.scl", main),
            ("safety/FB_Safe.s7dcl", O12_SAFE),
            ("safety/Safe_DB.db", O12_DB),
            ("PLC tags/IO.xml", &tags),
        ],
        &opts,
    )
}

#[test]
fn o12_standard_to_safety_transfer_lists_the_unchanged_f_unit() {
    let new = edit(O12, "NOT \"Fault\"", "NOT \"Fault2\"");
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let r = run(&o12_project(O12), &o12_project(&new), &reg, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    let (_, path) = sf1(&r).path.clone().unwrap();
    assert!(path.iter().any(|l| l.contains("--X")), "{path:?}");
    let u = r
        .unchanged_affected
        .iter()
        .find(|u| u.name == "FB_Safe")
        .unwrap_or_else(|| panic!("{}", r.render_text()));
    assert!(u.f_unit);
    assert!(u.functions.contains("SF-1"));
    assert_eq!(r.unchanged_affected[0].name, "FB_Safe", "F-units first");
}

const O14: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  CASE "D".mode OF
    2: "D".sls := 250;
    3: "Lamp" := TRUE;
  END_CASE;
  "Q_SF1" := "D".sls > 100;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR mode : Int; sls : Int; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o14a_branch_body_change_is_not_affected() {
    let new = edit(O14, "\"Lamp\" := TRUE", "\"Lamp\" := FALSE");
    let r = run_scl(O14, &new, IO, REFINE);
    assert_eq!(cats(&r), ["parameter"]);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

#[test]
fn o14b_parameter_change_is_affected() {
    let new = edit(O14, "250", "300");
    let r = run_scl(O14, &new, IO, REFINE);
    assert_eq!(cats(&r), ["parameter"]);
    expect(&r, "SF-1", Verdict::Affected, &[]);
}

const O18: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  IF "Maint" THEN
    GOTO L1;
  END_IF;
  "Q_SF1" := "a";
  "lamp" := "b";
L1:
  "Lamp" := "c";
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o18_jump_condition_change_is_affected() {
    let new = edit(O18, "IF \"Maint\"", "IF \"x\"");
    let r = run_scl(O18, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
}

#[test]
fn o19_label_moved_is_a_control_flow_change() {
    // The label moves above `"Q_SF1" := "a"`, which is unchanged but no longer skipped.
    let new = O18
        .replace("L1:\n", "")
        .replace("  \"Q_SF1\" := \"a\";", "L1:\n  \"Q_SF1\" := \"a\";");
    let r = run_scl(O18, &new, IO, REFINE);
    assert!(
        cats(&r).contains(&"control-flow".to_owned()),
        "{}",
        r.render_text()
    );
    expect(&r, "SF-1", Verdict::Affected, &[]);
}

#[test]
fn o20_jump_unrelated_change_is_not_affected() {
    let new = edit(O18, "\"Lamp\" := \"c\"", "\"Lamp\" := \"dd\"");
    let r = run_scl(O18, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

const O21: &str = r#"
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
fn o21_multi_instance_ci_is_context_merged_refine_is_not_affected() {
    let new = edit(O21, "closed := \"c\"", "closed := \"x\"");
    let ci = run_scl(O21, &new, IO, SliceMode::Ci);
    expect(&ci, "SF-1", Verdict::Affected, &[Qualifier::ContextMerged]);
    let is = run_scl(O21, &new, IO, SliceMode::Is);
    expect(&is, "SF-1", Verdict::NotAffected, &[]);
    let rf = run_scl(O21, &new, IO, REFINE);
    expect(&rf, "SF-1", Verdict::NotAffected, &[]);
    assert!(sf1(&rf).modes.values().all(|m| *m == "is"));
}

const O22: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "FC_And"(x := "a", y := "b", r => "D".r1);
  "FC_And"(x := "c", y := "dd", r => "D".r2);
  "Q_SF1" := "D".r1;
  "lamp" := "D".r2;
END_ORGANIZATION_BLOCK
FUNCTION "FC_And" : Void
VAR_INPUT x : Bool; y : Bool; END_VAR
VAR_OUTPUT r : Bool; END_VAR
BEGIN
  #r := #x AND #y;
END_FUNCTION
DATA_BLOCK "D"
VAR r1 : Bool; r2 : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o22_shared_fc_call_sites() {
    let new = edit(O22, "y := \"dd\"", "y := \"x\"");
    let ci = run_scl(O22, &new, IO, SliceMode::Ci);
    expect(&ci, "SF-1", Verdict::Affected, &[Qualifier::ContextMerged]);
    let rf = run_scl(O22, &new, IO, REFINE);
    expect(&rf, "SF-1", Verdict::NotAffected, &[]);
}

const O24: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "FC_B"();
  "FC_A"();
END_ORGANIZATION_BLOCK
FUNCTION "FC_A" : Void
VAR_TEMP tmp : Bool; END_VAR
BEGIN
  "Q_SF1" := #tmp;
END_FUNCTION
FUNCTION "FC_B" : Void
VAR_TEMP t2 : Bool; END_VAR
BEGIN
  #t2 := "x";
  "lamp" := #t2;
END_FUNCTION
"#;

#[test]
fn o24_undefined_temp_is_unknown() {
    let new = edit(O24, "#t2 := \"x\"", "#t2 := \"x2\"");
    let r = run_scl(O24, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Unknown, &[]);
    assert_eq!(sf1(&r).rule, "V3 widened");
}

const O25: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".arr["D".i] := "x";
  "Q_SF1" := "D".arr[3];
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR arr : Array[0..9] of Bool; i : Int; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o25_variable_index_is_unknown_constant_index_is_not_affected() {
    let new = edit(O25, ":= \"x\"", ":= \"x2\"");
    let r = run_scl(O25, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Unknown, &[]);
    let o25b = edit(O25, "\"D\".arr[\"D\".i]", "\"D\".arr[2]");
    let new = edit(&o25b, ":= \"x\"", ":= \"x2\"");
    let r = run_scl(&o25b, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

const KHP_FB: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- SYNTHETIC LogicProof test fixture (lp-impact): know-how-protected FB, hand-written to the
     structure documented in docs/research/08-format-samples.md. Not a TIA Portal export. -->
<Document>
  <Engineering version="V19" />
  <SW.Blocks.FB ID="0">
    <AttributeList>
      <Interface>
        <Sections xmlns="http://www.siemens.com/automation/Openness/SW/Interface/v5">
          <Section Name="Input"><Member Name="a" Datatype="Bool" /></Section>
          <Section Name="Output"><Member Name="q" Datatype="Bool" /></Section>
        </Sections>
      </Interface>
      <IsKnowHowProtected>true</IsKnowHowProtected>
      <MemoryLayout>Optimized</MemoryLayout>
      <Name>FB_Lib</Name>
      <Number>105</Number>
      <ProgrammingLanguage>LAD</ProgrammingLanguage>
    </AttributeList>
  </SW.Blocks.FB>
</Document>
"#;

const O27: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Lib_DB"(a := "a");
  "Q_SF1" := "Lib_DB".q;
  "lamp" := "c";
END_ORGANIZATION_BLOCK
DATA_BLOCK "Lib_DB"
"FB_Lib"
BEGIN
END_DATA_BLOCK
"#;

fn o27_project(main: &str) -> lp_intake::Ingested {
    let tags = common::tags_xml(IO);
    ingest_files(
        &[
            ("main.scl", main),
            ("lib/FB_Lib.xml", KHP_FB),
            ("PLC tags/IO.xml", &tags),
        ],
        &IngestOptions::default(),
    )
}

#[test]
fn o27_know_how_protected_unit_in_the_slice_is_unknown() {
    // The protected body may read any location (operand set unknown, `Top`), so the lamp
    // change reaches it on a widened path: V3, named after the invisible unit (IM-08).
    let new = edit(O27, "\"lamp\" := \"c\"", "\"lamp\" := \"dd\"");
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let r = run(&o27_project(O27), &o27_project(&new), &reg, REFINE);
    expect(&r, "SF-1", Verdict::Unknown, &[]);
    assert_eq!(
        sf1(&r).rule,
        "V3 content-not-visible",
        "{}",
        r.render_text()
    );
    assert!(sf1(&r).reason.contains("FB_Lib"));
    assert_eq!(r.unresolved_calls(), 1, "the protected body is listed once");
}

#[test]
fn o27_v4_no_visible_change_but_the_slice_has_invisible_content() {
    // Only comments change: no seeds. The slice of SF-1 contains the protected body, whose
    // unchanged status is not established: V4 unknown. A recorded attestation (the V4 hook)
    // establishes it: not affected.
    let new = edit(
        O27,
        "\"lamp\" := \"c\";",
        "\"lamp\" := \"c\"; // comment only",
    );
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let (old, new) = (o27_project(O27), o27_project(&new));
    let r = run(&old, &new, &reg, REFINE);
    assert!(r.changes.records.is_empty());
    expect(&r, "SF-1", Verdict::Unknown, &[]);
    assert_eq!(
        sf1(&r).rule,
        "V4 content-not-visible",
        "{}",
        r.render_text()
    );
    let cat = lp_catalog::Catalogue::builtin().unwrap();
    let cs = common::changes(&old, &new);
    let opts = lp_impact::ImpactOptions {
        attested_unchanged: ["FB_Lib".to_owned()].into(),
        ..lp_impact::ImpactOptions::default()
    };
    let r = lp_impact::impact(&old.model, &new.model, &cs, &reg, cat, &opts).unwrap();
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

const O29: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "FC_Check_v1"(In1 := "a", r => "Q_SF1");
END_ORGANIZATION_BLOCK
FUNCTION "FC_Check_v1" : Void
VAR_INPUT In1 : Bool; END_VAR
VAR_OUTPUT r : Bool; END_VAR
BEGIN
  #r := #In1;
END_FUNCTION
FUNCTION "FC_Check_v2" : Void
VAR_INPUT In1 : Bool; END_VAR
VAR_OUTPUT r : Bool; END_VAR
BEGIN
  #r := NOT #In1;
END_FUNCTION
"#;

#[test]
fn o29_call_target_and_actual_parameter() {
    let new = edit(O29, "\"FC_Check_v1\"(", "\"FC_Check_v2\"(");
    let r = run_scl(O29, &new, IO, REFINE);
    assert!(
        cats(&r).contains(&"call-target".to_owned()),
        "{}",
        r.render_text()
    );
    expect(&r, "SF-1", Verdict::Affected, &[]);
    let new = edit(O29, "In1 := \"a\"", "In1 := \"b\"");
    let r = run_scl(O29, &new, IO, REFINE);
    assert_eq!(cats(&r), ["wiring"]);
    expect(&r, "SF-1", Verdict::Affected, &[]);
}

const O30: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "D".count > 3;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR RETAIN count : Int := 0; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o30_start_value_of_a_retentive_member_is_restart_only() {
    let new = edit(O30, ":= 0;", ":= 5;");
    let r = run_scl(O30, &new, IO, REFINE);
    assert!(
        r.changes
            .semantic()
            .all(|c| c.tags.contains(&lp_diff::Tag::RestartOnly))
    );
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::RestartOnly]);
    let (_, path) = sf1(&r).path.clone().unwrap();
    assert!(path[0].starts_with("Init"), "{path:?}");
}

const O31: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  // Main logic
  "Q_SF1" := "a" AND "b"; (* interlock *)
  "lamp" := "c" OR "dd";
END_ORGANIZATION_BLOCK
"#;

const O31_NOISE: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  (* reformatted, comments changed, operands swapped *)
  "Q_SF1"   :=   "b" AND "a";


  "lamp" := "dd" OR "c";   // lamp
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o31_noise_only_gives_zero_changes_and_not_affected() {
    let r = run_scl(O31, O31_NOISE, IO, REFINE);
    assert!(r.changes.is_empty(), "{}", r.changes.render_text());
    assert!(r.changes.records.is_empty());
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

#[test]
fn removed_output_is_unknown_mapping() {
    let new = O01.replace("\"Q_SF1\" := \"a\" AND \"b\"; // NW1\n", "");
    let tags_new: Vec<(&str, &str)> = IO.iter().copied().filter(|t| t.0 != "Q_SF1").collect();
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let r = run(
        &ingest_scl(O01, IO),
        &ingest_scl(&new, &tags_new),
        &reg,
        REFINE,
    );
    expect(&r, "SF-1", Verdict::Unknown, &[]);
    assert_eq!(sf1(&r).rule, "V1 mapping");
}

#[test]
fn unresolved_call_is_reported_once() {
    let src = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Missing_FC"(x := "a");
  "Q_SF1" := "b";
  "lamp" := "c";
END_ORGANIZATION_BLOCK
"#;
    let new = edit(src, "\"lamp\" := \"c\"", "\"lamp\" := \"dd\"");
    let reg = register(&[("SF-1", &["\"Q_SF1\""]), ("SF-2", &["\"lamp\""])]);
    let r = run(&ingest_scl(src, IO), &ingest_scl(&new, IO), &reg, REFINE);
    assert_eq!(r.unresolved_calls(), 1, "{}", r.render_text());
    let text = r.render_text();
    assert_eq!(
        text.matches("Incomplete project: 1 unresolved calls")
            .count(),
        1
    );
    assert_eq!(text.matches("Missing_FC").count(), 1, "{text}");
}

const O16: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".muting := "Bypass_Req" AND "KeySwitch";
  "Q_SF1" := "LC_OK" OR "D".muting;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR muting : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o16_dependency_set_change_reports_the_removed_input() {
    let tags = [
        ("Bypass_Req", "%I0.0"),
        ("KeySwitch", "%I0.1"),
        ("LC_OK", "%I0.2"),
        ("Q_SF1", "%Q0.0"),
    ];
    let new = edit(O16, " AND \"KeySwitch\"", "");
    let r = run_scl(O16, &new, &tags, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    assert_eq!(cats(&r), ["logic"]);
    let f = sf1(&r);
    assert!(
        f.inputs_removed
            .iter()
            .any(|i| i.starts_with("\"KeySwitch\"")),
        "{}",
        r.render_text()
    );
    assert!(f.inputs_added.is_empty(), "{:?}", f.inputs_added);
}

/// A tag table whose tags carry `ExternalWritable` (`HMI writability`, synthetic).
fn tags_writable(tags: &[(&str, &str, bool)]) -> String {
    use std::fmt::Write as _;
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-impact). Not a TIA Portal export. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
    );
    for (i, (n, a, w)) in tags.iter().enumerate() {
        let _ = writeln!(
            s,
            "      <SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Int</DataTypeName><ExternalWritable>{w}</ExternalWritable><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
            i + 1
        );
    }
    s.push_str("    </ObjectList>\n  </SW.Tags.PlcTagTable>\n</Document>\n");
    s
}

const O17: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "SpeedLimit" > 100;
  "Lamp" := "Other" > 3;
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o17_hmi_writability_change() {
    let p = |speed: bool, other: bool| {
        let t = tags_writable(&[
            ("SpeedLimit", "%MW10", speed),
            ("Other", "%MW12", other),
            ("Q_SF1", "%QW0", false),
            ("Lamp", "%QW2", false),
        ]);
        ingest_files(
            &[("main.scl", O17), ("PLC tags/IO.xml", &t)],
            &IngestOptions::default(),
        )
    };
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let r = run(&p(false, false), &p(true, false), &reg, REFINE);
    assert_eq!(cats(&r), ["hmi-access"], "{}", r.changes.render_text());
    expect(&r, "SF-1", Verdict::Affected, &[]);
    // O-17b: the same change on a tag outside the slice.
    let r = run(&p(false, false), &p(false, true), &reg, REFINE);
    assert_eq!(cats(&r), ["hmi-access"]);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

const O23: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".cmd := FALSE;
  "Q_SF1" := "D".cmd AND "a";
END_ORGANIZATION_BLOCK
ORGANIZATION_BLOCK "Cyc"
BEGIN
  "D".cmd := "b";
  "D".diag := "c";
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR cmd : Bool; diag : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o23_task_preemption() {
    let new = edit(O23, "\"D\".cmd := \"b\"", "\"D\".cmd := \"x\"");
    let r = run_scl(O23, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    let (_, path) = sf1(&r).path.clone().unwrap();
    assert!(path.iter().any(|l| l.contains("--X")), "{path:?}");
    let new = edit(O23, "\"D\".diag := \"c\"", "\"D\".diag := \"x\"");
    let r = run_scl(O23, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

#[test]
fn o33_reached_no_mapped_output() {
    // SF-1 maps an output that FB_Safe does not write: the F-unit is reached by the change
    // but reaches no mapped output (possible mapping gap).
    let new = edit(O12, "NOT \"Fault\"", "NOT \"Fault2\"");
    let reg = register(&[("SF-1", &["\"Estop_OK\""])]);
    let r = run(&o12_project(O12), &o12_project(&new), &reg, REFINE);
    assert!(
        r.reached_no_output.iter().any(|u| u == "FB_Safe"),
        "{}",
        r.render_text()
    );
}

const O36: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "D".s3;
  "D".s3 := "D".s2;
  "D".s2 := "D".s1;
  "D".s1 := "x";
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR s1 : Bool; s2 : Bool; s3 : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o36_multi_scan_chain() {
    let new = edit(O36, ":= \"x\"", ":= \"x2\"");
    let r = run_scl(O36, &new, IO, REFINE);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    let (_, path) = sf1(&r).path.clone().unwrap();
    assert_eq!(
        path.iter().filter(|l| l.contains("--NS")).count(),
        3,
        "{path:?}"
    );
}

const O09: &str = r#"
FUNCTION_BLOCK "FB_T"
VAR_OUTPUT q : Bool; END_VAR
VAR t1 : TON; END_VAR
BEGIN
  #t1(IN := "x", PT := T#2s); // NW1, Q not wired
  "Q_SF1" := #t1.Q; // NW2
END_FUNCTION_BLOCK
DATA_BLOCK "T_DB"
"FB_T"
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
  "T_DB"();
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o09_timer_output_read_later_via_the_instance() {
    let new = edit(O09, "IN := \"x\"", "IN := \"x2\"");
    let r = run_scl(O09, &new, IO, REFINE);
    assert_eq!(cats(&r), ["wiring"]);
    expect(&r, "SF-1", Verdict::Affected, &[]);
}

const O11: &str = r#"
FUNCTION_BLOCK "FB_E"
VAR e1 : R_TRIG; e2 : R_TRIG; END_VAR
BEGIN
  #e1(CLK := "a");
  #e2(CLK := "c");
  "Q_SF1" := #e1.Q;
END_FUNCTION_BLOCK
DATA_BLOCK "E_DB"
"FB_E"
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
  "E_DB"();
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o11_system_instruction_instances_are_never_merged() {
    let new = edit(O11, "CLK := \"c\"", "CLK := \"x\"");
    for mode in [SliceMode::Ci, SliceMode::Is, REFINE] {
        let r = run_scl(O11, &new, IO, mode);
        expect(&r, "SF-1", Verdict::NotAffected, &[]);
    }
    let new = edit(O11, "CLK := \"a\"", "CLK := \"x\"");
    let r = run_scl(O11, &new, IO, SliceMode::Ci);
    expect(&r, "SF-1", Verdict::Affected, &[]);
}
