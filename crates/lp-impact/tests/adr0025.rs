//! Regression tests for the ADR-0025 conditions (findings F-1, F-2, F-4, F-5, condition 8 and
//! the V3 explanation), on self-authored SYNTHETIC fixtures (not vendor exports).
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::collections::BTreeMap;

use common::{expect, ingest_files, register, run, sf1, tags_xml};
use lp_impact::{ImpactReport, Qualifier, Side, Verdict};
use lp_intake::{IngestOptions, Ingested};
use lp_model::ModelHints;
use lp_model::tasks::{RuntimeGroupHint, TaskHint};
use lp_slice::SliceMode;

const REFINE: SliceMode = SliceMode::CiRefine;

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("dd", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
    ("Q_SF2", "%Q0.1"),
];

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

/// Task hints for the named OBs (a confirmed task model, LM-18), plus optional groups.
fn hints(obs: &[&str], groups: &[(&str, &str, &str)]) -> ModelHints {
    ModelHints {
        tasks: obs
            .iter()
            .map(|o| ((*o).to_owned(), TaskHint::default()))
            .collect::<BTreeMap<_, _>>(),
        runtime_groups: groups
            .iter()
            .map(|(id, main, ob)| RuntimeGroupHint {
                id: (*id).to_owned(),
                main_block: (*main).to_owned(),
                calling_task: Some((*ob).to_owned()),
            })
            .collect(),
        ..ModelHints::default()
    }
}

fn project(files: &[(&str, &str)], h: Option<ModelHints>) -> Ingested {
    let tags = tags_xml(IO);
    let mut all: Vec<(&str, &str)> = files.to_vec();
    all.push(("PLC tags/IO.xml", &tags));
    let opts = IngestOptions {
        hints: h.unwrap_or_default(),
        ..IngestOptions::default()
    };
    ingest_files(&all, &opts)
}

fn impact(old: &[(&str, &str)], new: &[(&str, &str)], h: Option<&ModelHints>) -> ImpactReport {
    let reg = register(&[("SF-1", &["\"Q_SF1\""]), ("SF-2", &["\"Q_SF2\""])]);
    run(
        &project(old, h.cloned()),
        &project(new, h.cloned()),
        &reg,
        REFINE,
    )
}

fn verdict(r: &ImpactReport, id: &str) -> Verdict {
    r.function(id).unwrap().verdict
}

// ---------------------------------------------------------------------------------------
// F-2: code no task reaches is "changed but not called", not analysed as executing.

const F2: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "a";
END_ORGANIZATION_BLOCK
FUNCTION "FC_Old" : Void
BEGIN
  "Q_SF1" := "b";
END_FUNCTION
"#;

#[test]
fn f2_uncalled_change_with_confirmed_tasks_is_not_called() {
    let new = edit(F2, "\"Q_SF1\" := \"b\"", "\"Q_SF1\" := \"c\"");
    let h = hints(&["Main"], &[]);
    let r = impact(&[("main.scl", F2)], &[("main.scl", &new)], Some(&h));
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
    assert_eq!(r.not_called.len(), 1, "{}", r.render_text());
    let nc = &r.not_called[0];
    for side in [Side::Old, Side::New] {
        assert!(nc.units[&side].contains("FC_Old"), "{nc:?}");
    }
    let text = r.render_text();
    assert!(text.contains("Changed but not called"), "{text}");
    assert!(r.to_json().contains("\"not_called\""));
}

#[test]
fn f2_uncalled_change_without_task_hints_stays_analysed() {
    // The task model is not confirmed: the unit may run in a task LogicProof does not know.
    let new = edit(F2, "\"Q_SF1\" := \"b\"", "\"Q_SF1\" := \"c\"");
    let r = impact(&[("main.scl", F2)], &[("main.scl", &new)], None);
    assert_ne!(
        verdict(&r, "SF-1"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
    assert!(r.not_called.is_empty());
}

#[test]
fn f2_unknown_caller_keeps_the_unit_analysed() {
    // An unresolved call may call FC_Old: never "not called".
    let old = F2.replace(
        "  \"Q_SF1\" := \"a\";\n",
        "  \"Q_SF1\" := \"a\";\n  \"Missing\"();\n",
    );
    let new = edit(&old, "\"Q_SF1\" := \"b\"", "\"Q_SF1\" := \"c\"");
    let h = hints(&["Main"], &[]);
    let r = impact(&[("main.scl", &old)], &[("main.scl", &new)], Some(&h));
    assert_ne!(
        verdict(&r, "SF-1"),
        Verdict::NotAffected,
        "{}",
        r.render_text()
    );
    assert!(r.not_called.is_empty(), "{}", r.render_text());
}

#[test]
fn f2_added_call_makes_the_body_count() {
    let new = edit(F2, "\"Q_SF1\" := \"b\"", "\"Q_SF1\" := \"c\"").replace(
        "  \"Q_SF1\" := \"a\";\n",
        "  \"Q_SF1\" := \"a\";\n  \"FC_Old\"();\n",
    );
    let h = hints(&["Main"], &[]);
    let r = impact(&[("main.scl", F2)], &[("main.scl", &new)], Some(&h));
    expect(&r, "SF-1", Verdict::Affected, &[]);
    assert!(
        r.not_called
            .iter()
            .all(|n| !n.units.contains_key(&Side::New))
    );
}

// ---------------------------------------------------------------------------------------
// F-1 and F-4: an F-runtime group (main block called from an OB).

const CYC: &str = r#"
ORGANIZATION_BLOCK "Cyc"
BEGIN
  "F_Main_DB"();
END_ORGANIZATION_BLOCK
"#;

const F_MAIN_DB: &str =
    "DATA_BLOCK \"F_Main_DB\"\nVERSION : 0.1\n\"F_Main\"\nBEGIN\nEND_DATA_BLOCK\n";

const SAFE: &str = r#"{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION_BLOCK "F_Main"
    VAR
        ok : Bool;
        pass : Bool;
    END_VAR

    { S7_Language := "SCL" }
    NETWORK
        "FC_A"();
        #pass := "a";
        "Q_SF1" := #pass;
    END_NETWORK
END_FUNCTION_BLOCK

{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION "FC_A" : Void
    { S7_Language := "SCL" }
    NETWORK
        "Q_SF2" := "b";
    END_NETWORK
END_FUNCTION

{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION "FC_B" : Void
    { S7_Language := "SCL" }
    NETWORK
        "Q_SF2" := "c";
    END_NETWORK
END_FUNCTION
"#;

fn group(safe: &str) -> Vec<(&'static str, String)> {
    vec![
        ("main.scl", CYC.to_owned()),
        ("safety/F_Main.s7dcl", safe.to_owned()),
        ("safety/F_Main_DB.db", F_MAIN_DB.to_owned()),
    ]
}

fn group_impact(old: &str, new: &str) -> ImpactReport {
    let h = hints(&["Cyc"], &[("RTG1", "F_Main", "Cyc")]);
    let o = group(old);
    let n = group(new);
    let o: Vec<(&str, &str)> = o.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let n: Vec<(&str, &str)> = n.iter().map(|(p, t)| (*p, t.as_str())).collect();
    impact(&o, &n, Some(&h))
}

#[test]
fn f1_call_target_change_in_a_group_does_not_flag_every_function() {
    let new = edit(SAFE, "\"FC_A\"();", "\"FC_B\"();");
    let r = group_impact(SAFE, &new);
    expect(&r, "SF-2", Verdict::Affected, &[]);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

#[test]
fn f4_group_main_runs_in_one_context() {
    let p = project(
        &group(SAFE)
            .iter()
            .map(|(p, t)| (*p, t.as_str()))
            .collect::<Vec<_>>(),
        Some(hints(&["Cyc"], &[("RTG1", "F_Main", "Cyc")])),
    );
    let main = p
        .model
        .tasks
        .pou_contexts
        .iter()
        .find(|(s, _)| s.as_str().ends_with("::F_Main"))
        .map(|(_, c)| c.iter().map(|c| c.as_str().to_owned()).collect::<Vec<_>>())
        .unwrap();
    assert_eq!(main, ["dev:cpu0/rtg:RTG1"]);
}

#[test]
fn f4_killed_write_in_a_group_is_not_affected() {
    // A new write of #pass that a later write in the same block always overwrites: no
    // cross-task edge may carry it to the function (the block runs in one context).
    let new = edit(
        SAFE,
        "        #pass := \"a\";\n",
        "        #pass := \"dd\";\n        #pass := \"a\";\n",
    );
    let r = group_impact(SAFE, &new);
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

// ---------------------------------------------------------------------------------------
// F-5: a timer preset change in a graphical network is one timing change.

const TON_FB: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- SYNTHETIC LogicProof test fixture (lp-impact). Not a TIA Portal export. -->
<Document>
  <Engineering version="V19" />
  <SW.Blocks.FB ID="0">
    <AttributeList>
      <Interface>
        <Sections xmlns="http://www.siemens.com/automation/Openness/SW/Interface/v5">
          <Section Name="Input" />
          <Section Name="Output" />
          <Section Name="InOut" />
          <Section Name="Static">
            <Member Name="tmr" Datatype="TON_TIME" Version="1.0" />
          </Section>
          <Section Name="Temp" />
          <Section Name="Constant" />
        </Sections>
      </Interface>
      <IsKnowHowProtected>false</IsKnowHowProtected>
      <MemoryLayout>Optimized</MemoryLayout>
      <Name>FB_T</Name>
      <Number>1</Number>
      <ProgrammingLanguage>LAD</ProgrammingLanguage>
    </AttributeList>
    <ObjectList>
      <SW.Blocks.CompileUnit ID="1" CompositionName="CompileUnits">
        <AttributeList>
          <NetworkSource><FlgNet xmlns="http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v5"><Parts><Access Scope="GlobalVariable" UId="21"><Symbol><Component Name="a" /></Symbol></Access><Access Scope="TypedConstant" UId="23"><Constant><ConstantType>Time</ConstantType><ConstantValue>PRESET</ConstantValue></Constant></Access><Access Scope="GlobalVariable" UId="26"><Symbol><Component Name="Q_SF1" /></Symbol></Access><Part Name="Contact" UId="22"></Part><Part Name="TON" UId="24" Version="1.0"><TemplateValue Name="time_type" Type="Type">Time</TemplateValue><Instance Scope="LocalVariable" UId="25"><Component Name="tmr" /></Instance></Part><Part Name="Coil" UId="27"></Part></Parts><Wires><Wire UId="28"><Powerrail /><NameCon UId="22" Name="in" /></Wire><Wire UId="29"><IdentCon UId="21" /><NameCon UId="22" Name="operand" /></Wire><Wire UId="30"><NameCon UId="22" Name="out" /><NameCon UId="24" Name="IN" /></Wire><Wire UId="31"><IdentCon UId="23" /><NameCon UId="24" Name="PT" /></Wire><Wire UId="32"><NameCon UId="24" Name="Q" /><NameCon UId="27" Name="in" /></Wire><Wire UId="33"><IdentCon UId="26" /><NameCon UId="27" Name="operand" /></Wire></Wires></FlgNet></NetworkSource>
          <ProgrammingLanguage>LAD</ProgrammingLanguage>
        </AttributeList>
      </SW.Blocks.CompileUnit>
    </ObjectList>
  </SW.Blocks.FB>
</Document>
"#;

const TON_OB: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "T_DB"();
END_ORGANIZATION_BLOCK
"#;

const TON_DB: &str = "DATA_BLOCK \"T_DB\"\nVERSION : 0.1\n\"FB_T\"\nBEGIN\nEND_DATA_BLOCK\n";

#[test]
fn f5_timer_preset_change_is_one_timing_change() {
    let old = TON_FB.replace("PRESET", "T#4s");
    let new = TON_FB.replace("PRESET", "T#10s");
    let files = |fb: &str| -> Vec<(String, String)> {
        vec![
            ("main.scl".to_owned(), TON_OB.to_owned()),
            ("blocks/FB_T.xml".to_owned(), fb.to_owned()),
            ("blocks/T_DB.db".to_owned(), TON_DB.to_owned()),
        ]
    };
    let (o, n) = (files(&old), files(&new));
    let o: Vec<(&str, &str)> = o.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let n: Vec<(&str, &str)> = n.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
    let r = impact(&o, &n, Some(&hints(&["Main"], &[])));
    let sem: Vec<_> = r.changes.semantic().collect();
    assert_eq!(sem.len(), 1, "{}", r.changes.render_text());
    let cats: Vec<&str> = sem[0].categories.iter().map(|c| c.as_str()).collect();
    assert!(!cats.contains(&"wiring"), "{cats:?}");
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::Timing]);
}

// ---------------------------------------------------------------------------------------
// Condition 8 and IM-17.

#[test]
fn analysis_version_is_in_the_json() {
    let new = edit(F2, "\"Q_SF1\" := \"a\"", "\"Q_SF1\" := \"c\"");
    let r = impact(&[("main.scl", F2)], &[("main.scl", &new)], None);
    let v = format!("\"analysis_version\":\"{}\"", lp_ir::ANALYSIS_VERSION);
    assert!(r.to_json().contains(&v));
    assert!(r.changes.to_json().contains(&v));
    assert_eq!(r.function("SF-1").unwrap().verdict, Verdict::Affected);
}

#[test]
fn v3_names_the_missing_information() {
    let src = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Missing_FC"(x := "a");
  "Q_SF1" := "b";
END_ORGANIZATION_BLOCK
"#;
    let new = edit(src, "(x := \"a\")", "(x := \"c\")");
    let r = impact(&[("main.scl", src)], &[("main.scl", &new)], None);
    let f = sf1(&r);
    assert_eq!(f.verdict, Verdict::Unknown, "{}", r.render_text());
    assert!(f.rule.starts_with("V3"), "{}", f.rule);
    assert!(!f.incompleteness.is_empty());
    assert!(f.incompleteness.values().all(|i| !i.is_complete()));
    let text = r.render_text();
    assert!(text.contains("why widened ("), "{text}");
    // IM-22: every contributor line names its source reference; the unresolved call is
    // named once, under "incomplete project" (IM-14).
    assert!(
        text.contains("[other] Main n1/op0 direction-unknown-pin (writes Top) @main.scl:"),
        "{text}"
    );
    assert_eq!(text.matches("Missing_FC").count(), 1, "{text}");
    assert!(r.to_json().contains("\"incompleteness\""));
}
