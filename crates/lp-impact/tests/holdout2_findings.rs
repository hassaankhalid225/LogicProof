//! Regression tests for the findings of the second hold-out evaluation (holdout2, F-1..F-9,
//! O-1; `crates/lp-eval/RESULTS_HOLDOUT2.md`). Every fixture here is SYNTHETIC: self-authored
//! from the finding's repro description, not a vendor export and not taken from the frozen
//! hold-out corpus. Element and attribute names follow this repository's own fixtures; vendor
//! facts they rely on are UNVERIFIED.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::collections::BTreeMap;

use common::{expect, ingest_files, register, run, tags_xml};
use lp_impact::{ImpactReport, Qualifier, Verdict};
use lp_intake::{IngestOptions, Ingested};
use lp_model::ModelHints;
use lp_model::tasks::{RuntimeGroupHint, TaskHint};
use lp_slice::SliceMode;

const REFINE: SliceMode = SliceMode::CiRefine;

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

fn ingest(files: &[(&str, &str)], h: Option<ModelHints>) -> Ingested {
    let opts = IngestOptions {
        hints: h.unwrap_or_default(),
        ..IngestOptions::default()
    };
    ingest_files(files, &opts)
}

fn impact2(
    old: &[(&str, &str)],
    new: &[(&str, &str)],
    h: Option<&ModelHints>,
    sfs: &[(&str, &[&str])],
) -> ImpactReport {
    run(
        &ingest(old, h.cloned()),
        &ingest(new, h.cloned()),
        &register(sfs),
        REFINE,
    )
}

// ---------------------------------------------------------------------------------------
// F-6: the IEC timer family in SD, and a path only through an unknown callee.

const SD_IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("q1", "%Q0.0"),
    ("q2", "%Q0.1"),
];

const SD_F: &str = r#"{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION_BLOCK "F_Main"
    VAR
        t : TON_TIME;
    END_VAR

    { S7_Language := "SCL" }
    NETWORK
        #t(IN := "a", PT := T#1S);
        "q1" := #t.Q;
    END_NETWORK
END_FUNCTION_BLOCK

{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION_BLOCK "F_Old"
    { S7_Language := "SCL" }
    NETWORK
        "q2" := "b";
    END_NETWORK
END_FUNCTION_BLOCK
"#;

fn sd_impact(old: &str, new: &str) -> ImpactReport {
    let tags = tags_xml(SD_IO);
    let h = ModelHints {
        runtime_groups: vec![RuntimeGroupHint {
            id: "RTG1".to_owned(),
            main_block: "F_Main".to_owned(),
            calling_task: None,
        }],
        ..ModelHints::default()
    };
    impact2(
        &[("safety/F.s7dcl", old), ("PLC tags/IO.xml", &tags)],
        &[("safety/F.s7dcl", new), ("PLC tags/IO.xml", &tags)],
        Some(&h),
        &[("SF-1", &["\"q1\""]), ("SF-2", &["\"q2\""])],
    )
}

#[test]
fn f6_tof_time_resolves_like_ton_time() {
    let new = edit(SD_F, "t : TON_TIME;", "t : TOF_TIME;");
    let r = sd_impact(SD_F, &new);
    expect(&r, "SF-1", Verdict::Affected, &[]);
    expect(&r, "SF-2", Verdict::NotAffected, &[]);
    assert_eq!(r.unresolved_calls(), 0, "{}", r.render_text());
}

#[test]
fn f6_path_only_through_an_unknown_callee_is_unknown_not_affected() {
    // `FB_Missing` is not in the project: the group may call unknown code, so `F_Old` may
    // run, but only if that unknown code calls it. Never `affected` on such a path. (Until
    // catalogue 2026.12.4 this used `TONR_TIME`, which is now vendor-documented, ADR-0054.)
    let old = edit(SD_F, "t : TON_TIME;", "t : \"FB_Missing\";");
    let new = edit(&old, "\"q2\" := \"b\";", "\"q2\" := NOT \"b\";");
    let r = sd_impact(&old, &new);
    let f = r.function("SF-2").unwrap();
    assert_eq!(f.verdict, Verdict::Unknown, "{}", r.render_text());
    assert_eq!(f.rule, "V3 incomplete-project", "{}", r.render_text());
}

// ---------------------------------------------------------------------------------------
// F-7: a change in a startup OB is `restart-only`, like a start-value change (A-04).

const STARTUP: &str = r#"
DATA_BLOCK "D"
  VAR
    en : Bool;
  END_VAR
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Startup"
BEGIN
  "D".en := FALSE;
END_ORGANIZATION_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
  "q1" := "a" AND "D".en;
  "D".en := "a";
END_ORGANIZATION_BLOCK
"#;

fn startup_hints() -> ModelHints {
    let mut tasks = BTreeMap::new();
    tasks.insert(
        "Startup".to_owned(),
        TaskHint {
            kind: Some(lp_ir::TaskKind::Startup),
            restart_only: true,
            ..TaskHint::default()
        },
    );
    tasks.insert("Main".to_owned(), TaskHint::default());
    ModelHints {
        tasks,
        ..ModelHints::default()
    }
}

fn startup_impact(old: &str, new: &str) -> ImpactReport {
    let tags = tags_xml(SD_IO);
    impact2(
        &[("main.scl", old), ("PLC tags/IO.xml", &tags)],
        &[("main.scl", new), ("PLC tags/IO.xml", &tags)],
        Some(&startup_hints()),
        &[("SF-1", &["\"q1\""])],
    )
}

#[test]
fn f7_change_in_a_startup_ob_is_restart_only() {
    let new = edit(STARTUP, "\"D\".en := FALSE;", "\"D\".en := TRUE;");
    let r = startup_impact(STARTUP, &new);
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::RestartOnly]);
}

#[test]
fn f7_start_value_change_is_restart_only_too() {
    let new = edit(STARTUP, "en : Bool;", "en : Bool := TRUE;");
    let r = startup_impact(STARTUP, &new);
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::RestartOnly]);
}

#[test]
fn f7_change_in_the_cyclic_ob_is_not_restart_only() {
    let new = edit(STARTUP, "\"q1\" := \"a\" AND", "\"q1\" := \"b\" AND");
    let r = startup_impact(STARTUP, &new);
    expect(&r, "SF-1", Verdict::Affected, &[]);
}

// ---------------------------------------------------------------------------------------
// L5X (GuardLogix-style, SYNTHETIC; element names follow `lp-l5x` `Cell.L5X`).

const L5X_HEAD: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!-- SYNTHETIC LogicProof test fixture (lp-impact, holdout2 findings). Not a Studio 5000 export. -->
<RSLogix5000Content SchemaRevision="1.0" SoftwareRevision="33.01" TargetName="C" TargetType="Controller" ContainsContext="false" ExportOptions="NoRawData L5KData DecoratedData ForceProtectedEncoding AllProjDocTrans">
<Controller Use="Target" Name="C" ProcessorType="1756-L83ES" MajorRev="33" MinorRev="11"HANDLER>
<SafetyInfo SafetyLocked="false" SignatureRunModeProtect="false" ConfigureSafetyIOAlways="false" SafetyLevel="SIL3/PLe"/>
<Modules>
<Module Name="Local" CatalogNumber="1756-L83ES" Vendor="1" ParentModule="Local" ParentModPortId="1"><Ports><Port Id="1" Address="0" Type="ICP" Upstream="false"/></Ports></Module>
<Module Name="SafeOut" CatalogNumber="1734-OB8S" Vendor="1" ParentModule="Local" ParentModPortId="1" SafetyEnabled="true">
<Ports><Port Id="2" Address="192.168.1.21" Type="Ethernet" Upstream="true"/></Ports>
<Communications><Connections>
<Connection Name="SafetyOutput" RPI="20000" Type="Output" OutputTagSuffix="SO"><OutputTag Class="Safety" ExternalAccess="Read/Write"/></Connection>
</Connections></Communications></Module>
</Modules>
"#;

const L5X_SFS: &[(&str, &[&str])] = &[
    ("SF-0", &["\"SafeOut:SO\".Pt00Data"]),
    ("SF-1", &["\"SafeOut:SO\".Pt01Data"]),
];

fn tag(name: &str, ty: &str, class: &str, data: &str) -> String {
    format!(
        "<Tag Name=\"{name}\" TagType=\"Base\" DataType=\"{ty}\" Class=\"{class}\" ExternalAccess=\"Read/Write\">{data}</Tag>\n"
    )
}

fn routine(name: &str, rungs: &[&str]) -> String {
    let body = rungs
        .iter()
        .enumerate()
        .map(|(i, r)| {
            format!("<Rung Number=\"{i}\" Type=\"N\"><Text><![CDATA[{r}]]></Text></Rung>\n")
        })
        .collect::<Vec<_>>()
        .concat();
    format!("<Routine Name=\"{name}\" Type=\"RLL\"><RLLContent>\n{body}</RLLContent></Routine>\n")
}

fn program(name: &str, class: &str, routines: &[String]) -> String {
    format!(
        "<Program Name=\"{name}\" MainRoutineName=\"Main\" Class=\"{class}\"><Tags/><Routines>\n{}</Routines></Program>\n",
        routines.concat()
    )
}

fn task(name: &str, class: &str, programs: &[&str]) -> String {
    let p = programs
        .iter()
        .map(|p| format!("<ScheduledProgram Name=\"{p}\"/>"))
        .collect::<Vec<_>>()
        .concat();
    format!(
        "<Task Name=\"{name}\" Type=\"PERIODIC\" Rate=\"20\" Priority=\"10\" Watchdog=\"500\" Class=\"{class}\"><ScheduledPrograms>{p}</ScheduledPrograms></Task>\n"
    )
}

fn l5x(handler: &str, tags: &str, programs: &str, tasks: &str) -> String {
    format!(
        "{}<Tags>\n{tags}</Tags>\n<Programs>\n{programs}</Programs>\n<Tasks>\n{tasks}</Tasks>\n</Controller>\n</RSLogix5000Content>\n",
        L5X_HEAD.replace("HANDLER", handler)
    )
}

fn l5x_impact(old: &str, new: &str) -> ImpactReport {
    impact2(&[("P.L5X", old)], &[("P.L5X", new)], None, L5X_SFS)
}

fn l5k(text: &str) -> String {
    format!("<Data Format=\"L5K\"><![CDATA[{text}]]></Data>")
}

// F-3: structured tag data (TIMER preset) is a start value of the whole tag.

fn timer_project(data: &str) -> String {
    l5x(
        "",
        &(tag("In_A", "BOOL", "Safety", "") + &tag("T1", "TIMER", "Safety", data)),
        &program(
            "SP",
            "Safety",
            &[routine(
                "Main",
                &[
                    "XIC(In_A)TON(T1,?,?);",
                    "XIC(T1.DN)OTE(SafeOut:SO.Pt00Data);",
                ],
            )],
        ),
        &task("ST", "Safety", &["SP"]),
    )
}

#[test]
fn f3_timer_preset_in_l5k_data_is_detected() {
    let r = l5x_impact(
        &timer_project(&l5k("[0,500,0]")),
        &timer_project(&l5k("[0,2000,0]")),
    );
    assert_eq!(r.changes.semantic().count(), 1, "{}", r.render_text());
    let f = r.function("SF-0").unwrap();
    assert_eq!(f.verdict, Verdict::Affected, "{}", r.render_text());
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
}

#[test]
fn f3_decorated_data_is_preferred_and_compared() {
    let dec = |pre: u32| {
        format!(
            "{}<Data Format=\"Decorated\"><Structure DataType=\"TIMER\">\
             <DataValueMember Name=\"PRE\" DataType=\"DINT\" Radix=\"Decimal\" Value=\"{pre}\"/>\
             <DataValueMember Name=\"ACC\" DataType=\"DINT\" Radix=\"Decimal\" Value=\"0\"/>\
             </Structure></Data>",
            l5k("[0,500,0]")
        )
    };
    // Only the Decorated form changes: the change is still seen (Decorated is preferred).
    let r = l5x_impact(&timer_project(&dec(500)), &timer_project(&dec(2000)));
    assert_eq!(
        r.function("SF-0").unwrap().verdict,
        Verdict::Affected,
        "{}",
        r.render_text()
    );
    // Equal data: nothing.
    let r = l5x_impact(&timer_project(&dec(500)), &timer_project(&dec(500)));
    assert_eq!(r.changes.semantic().count(), 0);
    expect(&r, "SF-0", Verdict::NotAffected, &[]);
}

// F-4: code no declared task, main/fault routine or JSR reaches.

fn uncalled_routine(contact: &str) -> String {
    l5x(
        "",
        &(tag("X", "BOOL", "Safety", "") + &tag("Y", "BOOL", "Safety", "")),
        &program(
            "SP",
            "Safety",
            &[
                routine("Main", &["XIC(Y)OTE(SafeOut:SO.Pt00Data);"]),
                routine("Old", &[&format!("{contact}(X)OTE(SafeOut:SO.Pt01Data);")]),
            ],
        ),
        &task("ST", "Safety", &["SP"]),
    )
}

#[test]
fn f4_routine_without_jsr_is_never_affected() {
    let r = l5x_impact(&uncalled_routine("XIC"), &uncalled_routine("XIO"));
    let f = r.function("SF-1").unwrap();
    assert_eq!(f.verdict, Verdict::Unknown, "{}", r.render_text());
    assert_eq!(f.rule, "V3 not-scheduled");
    expect(&r, "SF-0", Verdict::NotAffected, &[]);
}

#[test]
fn f4_routine_called_by_jsr_is_affected() {
    let p = |c: &str| {
        uncalled_routine(c).replace("XIC(Y)OTE(SafeOut:SO.Pt00Data);", "XIC(Y)OTE(SafeOut:SO.Pt00Data);]]></Text></Rung>\n<Rung Number=\"1\" Type=\"N\"><Text><![CDATA[JSR(Old,0);")
    };
    let r = l5x_impact(&p("XIC"), &p("XIO"));
    expect(&r, "SF-1", Verdict::Affected, &[]);
}

fn unscheduled_program(handler: &str, contact: &str) -> String {
    l5x(
        handler,
        &(tag("Y", "BOOL", "Safety", "")
            + &tag("Feed", "BOOL", "Standard", "")
            + &tag("B", "BOOL", "Standard", "")),
        &(program(
            "SP",
            "Safety",
            &[routine(
                "Main",
                &["XIC(Y)XIC(Feed)OTE(SafeOut:SO.Pt00Data);"],
            )],
        ) + &program(
            "Old",
            "Standard",
            &[routine("Main", &[&format!("{contact}(B)OTE(Feed);")])],
        )),
        &task("ST", "Safety", &["SP"]),
    )
}

#[test]
fn f4_program_in_no_task_is_never_affected() {
    let r = l5x_impact(
        &unscheduled_program("", "XIC"),
        &unscheduled_program("", "XIO"),
    );
    let f = r.function("SF-0").unwrap();
    assert_eq!(f.verdict, Verdict::Unknown, "{}", r.render_text());
    assert_eq!(f.rule, "V3 not-scheduled");
}

#[test]
fn f4_handler_program_counts_as_executing() {
    // A controller attribute naming the program (fault handler; attribute name UNVERIFIED)
    // makes it a root: analysed as executing, so the change is affected.
    let h = " MajorFaultProgram=\"Old\"";
    let r = l5x_impact(
        &unscheduled_program(h, "XIC"),
        &unscheduled_program(h, "XIO"),
    );
    expect(&r, "SF-0", Verdict::Affected, &[]);
}

// F-5: a program moved into a task does not change the programs already in it.

fn tasks_project(lp_in_ft: bool) -> String {
    let tasks = if lp_in_ft {
        task("ST", "Safety", &["SP"])
            + &task("FT", "Standard", &["FP", "LP"])
            + &task("MT", "Standard", &[])
    } else {
        task("ST", "Safety", &["SP"])
            + &task("FT", "Standard", &["FP"])
            + &task("MT", "Standard", &["LP"])
    };
    l5x(
        "",
        &(tag("Btn", "BOOL", "Standard", "")
            + &tag("Feed", "BOOL", "Standard", "")
            + &tag("Lamp", "BOOL", "Standard", "")
            + &tag("Y", "BOOL", "Safety", "")),
        &(program(
            "SP",
            "Safety",
            &[routine(
                "Main",
                &["XIC(Y)XIC(Feed)OTE(SafeOut:SO.Pt00Data);"],
            )],
        ) + &program(
            "FP",
            "Standard",
            &[routine("Main", &["XIC(Btn)OTE(Feed);"])],
        ) + &program(
            "LP",
            "Standard",
            &[routine("Main", &["XIC(Btn)OTE(Lamp);"])],
        )),
        &tasks,
    )
}

#[test]
fn f5_moving_a_program_into_a_task_seeds_only_the_moved_program() {
    let r = l5x_impact(&tasks_project(false), &tasks_project(true));
    expect(&r, "SF-0", Verdict::NotAffected, &[]);
    let text = r.changes.render_text();
    assert!(text.contains("unit \"LP\""), "{text}");
    assert!(!text.contains("unit \"FP\""), "{text}");
    let timing: Vec<_> = r
        .changes
        .records
        .iter()
        .filter(|c| c.tags.contains(&lp_diff::Tag::Timing))
        .collect();
    assert_eq!(timing.len(), 1, "{text}");
    assert!(!timing[0].semantic);
}

#[test]
fn f5_moving_the_feeder_program_still_affects() {
    // The moved program writes the feeder in a second rung: its own seed reaches the
    // function.
    let p = |moved: bool| {
        tasks_project(moved).replace(
            "XIC(Btn)OTE(Lamp);]]></Text></Rung>\n",
            "XIC(Btn)OTE(Lamp);]]></Text></Rung>\n<Rung Number=\"1\" Type=\"N\"><Text><![CDATA[XIC(Lamp)OTE(Feed);]]></Text></Rung>\n",
        )
    };
    let r = l5x_impact(&p(false), &p(true));
    expect(&r, "SF-0", Verdict::Affected, &[]);
    assert_eq!(r.unresolved_calls(), 0, "{}", r.render_text());
    // Until `lp-analysis/6` the fixture put both rungs into one rung text, which does not
    // parse (opaque, writes `Top`); it was `affected` only because every unit that the
    // moved program's unknown code might call was seeded as a whole (holdout3 F-4). The
    // moved program's own path goes through its opaque rung: widened, so unknown.
    let q = |moved: bool| {
        tasks_project(moved).replace(
            "XIC(Btn)OTE(Lamp);",
            "XIC(Btn)OTE(Lamp);XIC(Lamp)OTE(Feed);",
        )
    };
    let r = l5x_impact(&q(false), &q(true));
    let f = r.function("SF-0").unwrap();
    assert_eq!(f.verdict, Verdict::Unknown, "{}", r.render_text());
    assert_eq!(f.rule, "V3 incomplete-project");
}

// F-1: equal SignatureID and equal encoded content establish unchanged protected content.

fn protected(blob: &str, sig: &str) -> String {
    let enc = format!(
        "<EncodedData EncodedType=\"Routine\" Name=\"Secret\" Type=\"RLL\" SignatureID=\"{sig}\" EncryptionConfig=\"3\">{blob}</EncodedData>\n"
    );
    l5x(
        "",
        &tag("In_A", "BOOL", "Safety", ""),
        &(program(
            "SP",
            "Safety",
            &[routine("Main", &["XIC(In_A)OTE(SafeOut:SO.Pt00Data);"])],
        ) + &program(
            "STD",
            "Standard",
            &[routine("Main", &["JSR(Secret,0);"]), enc],
        )),
        &(task("ST", "Safety", &["SP"]) + &task("MT", "Standard", &["STD"])),
    )
}

#[test]
fn f1_identical_protected_copy_is_not_affected() {
    let p = protected("U0VDUkVU", "16#0000_0001");
    let r = l5x_impact(&p, &p);
    expect(&r, "SF-0", Verdict::NotAffected, &[]);
    assert_eq!(r.unresolved_calls(), 0, "{}", r.render_text());
    assert!(r.render_text().contains("equal L5X SignatureID"));
}

#[test]
fn f1_changed_blob_or_signature_stays_unknown() {
    let base = protected("U0VDUkVU", "16#0000_0001");
    for other in [
        protected("U0VDUkVV", "16#0000_0001"),
        protected("U0VDUkVU", "16#0000_0002"),
    ] {
        let r = l5x_impact(&base, &other);
        let f = r.function("SF-0").unwrap();
        assert_eq!(f.verdict, Verdict::Unknown, "{}", r.render_text());
    }
}

#[test]
fn f1_missing_signature_stays_unknown() {
    let p = protected("U0VDUkVU", "16#0000_0001").replace(" SignatureID=\"16#0000_0001\"", "");
    let r = l5x_impact(&p, &p);
    let f = r.function("SF-0").unwrap();
    assert_eq!(f.verdict, Verdict::Unknown, "{}", r.render_text());
    assert!(f.rule.starts_with("V4"), "{}", f.rule);
}

// ---------------------------------------------------------------------------------------
// F-3 (Siemens side): start values of members of a structured instance in a data block.

const DB_TIMER_XML: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- SYNTHETIC LogicProof test fixture (holdout2 F-3); not a TIA Portal export. -->
<Document>
  <Engineering version="V19" />
  <SW.Blocks.GlobalDB ID="0">
    <AttributeList>
      <Interface>
        <Sections xmlns="http://www.siemens.com/automation/Openness/SW/Interface/v5">
          <Section Name="Static">
            <Member Name="t" Datatype="TON_TIME" Version="1.0">
              <Sections>
                <Section Name="Input">
                  <Member Name="IN" Datatype="Bool" />
                  <Member Name="PT" Datatype="Time"><StartValue>T#1S</StartValue></Member>
                </Section>
                <Section Name="Output">
                  <Member Name="Q" Datatype="Bool" />
                  <Member Name="ET" Datatype="Time" />
                </Section>
              </Sections>
            </Member>
          </Section>
        </Sections>
      </Interface>
      <MemoryLayout>Optimized</MemoryLayout>
      <Name>D</Name>
      <Number>5</Number>
      <ProgrammingLanguage>DB</ProgrammingLanguage>
    </AttributeList>
  </SW.Blocks.GlobalDB>
</Document>
"#;

const DB_TIMER_MAIN: &str = r#"ORGANIZATION_BLOCK "Main"
BEGIN
  "D".t(IN := "a");
  "q1" := "D".t.Q;
  "q2" := "b";
END_ORGANIZATION_BLOCK
"#;

#[test]
fn f3_simaticml_nested_start_value_of_a_timer_instance_is_detected() {
    let tags = tags_xml(SD_IO);
    let new_db = edit(DB_TIMER_XML, "T#1S", "T#2S");
    let r = impact2(
        &[
            ("blocks/D.xml", DB_TIMER_XML),
            ("main.scl", DB_TIMER_MAIN),
            ("PLC tags/IO.xml", &tags),
        ],
        &[
            ("blocks/D.xml", &new_db),
            ("main.scl", DB_TIMER_MAIN),
            ("PLC tags/IO.xml", &tags),
        ],
        None,
        &[("SF-1", &["\"q1\""]), ("SF-2", &["\"q2\""])],
    );
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::RestartOnly]);
    expect(&r, "SF-2", Verdict::NotAffected, &[]);
}

const DB_TIMER_SCL: &str = r#"DATA_BLOCK "D"
  VAR
    t : TON_TIME;
  END_VAR
BEGIN
  t.PT := T#1S;
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".t(IN := "a");
  "q1" := "D".t.Q;
  "q2" := "b";
END_ORGANIZATION_BLOCK
"#;

#[test]
fn f3_scl_db_begin_start_value_of_a_timer_member_is_detected() {
    let tags = tags_xml(SD_IO);
    let new = edit(DB_TIMER_SCL, "T#1S", "T#2S");
    let r = impact2(
        &[("main.scl", DB_TIMER_SCL), ("PLC tags/IO.xml", &tags)],
        &[("main.scl", &new), ("PLC tags/IO.xml", &tags)],
        None,
        &[("SF-1", &["\"q1\""]), ("SF-2", &["\"q2\""])],
    );
    expect(&r, "SF-1", Verdict::Affected, &[Qualifier::RestartOnly]);
    expect(&r, "SF-2", Verdict::NotAffected, &[]);
}

// ---------------------------------------------------------------------------------------
// F-8: a statement that only moved inside a straight-line SCL body.

const MOVED: &str = r#"FUNCTION_BLOCK "F"
BEGIN
  "q1" := "a" AND "b";
  "q2" := NOT "q1" AND "b";
END_FUNCTION_BLOCK
DATA_BLOCK "F_DB" "F"
BEGIN
END_DATA_BLOCK
ORGANIZATION_BLOCK "Main"
BEGIN
  "F_DB"();
END_ORGANIZATION_BLOCK
"#;

#[test]
fn f8_moved_statement_affects_only_the_reader_whose_input_changed() {
    let tags = tags_xml(SD_IO);
    let new = edit(
        MOVED,
        "  \"q1\" := \"a\" AND \"b\";\n  \"q2\" := NOT \"q1\" AND \"b\";",
        "  \"q2\" := NOT \"q1\" AND \"b\";\n  \"q1\" := \"a\" AND \"b\";",
    );
    let r = impact2(
        &[("main.scl", MOVED), ("PLC tags/IO.xml", &tags)],
        &[("main.scl", &new), ("PLC tags/IO.xml", &tags)],
        None,
        &[("SF-1", &["\"q1\""]), ("SF-2", &["\"q2\""])],
    );
    // q1's computation is unchanged; q2 now reads the previous scan's q1.
    expect(&r, "SF-1", Verdict::NotAffected, &[]);
    expect(&r, "SF-2", Verdict::Affected, &[]);
    assert!(r.render_text().contains("moved"), "{}", r.render_text());
}
