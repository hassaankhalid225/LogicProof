//! Oracles of `ANALYSIS_SPEC.md` §m.2 that concern slices and witness paths (the change,
//! diff and verdict parts belong to later milestones). "Affected by a change of X" is read as
//! "the op that reads X is in the slice"; the expected tier is part of each test.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{crit, ingest_scl, slice, tier_at, witness};
use lp_intake::IngestOptions;
use lp_model::ModelHints;
use lp_model::tasks::RuntimeGroupHint;
use lp_slice::{CriterionKind, SliceMode, Tier};

const OUT: CriterionKind = CriterionKind::SafetyOutput;

fn hops(path: &[String], kind: &str) -> usize {
    path.iter()
        .filter(|l| l.contains(&format!("--{kind}")))
        .count()
}

const O01: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "a" AND "b"; // NW1
  "lamp" := "c"; // NW2
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o01_o02_series_logic_and_unrelated_change() {
    let ing = ingest_scl(
        O01,
        &[
            ("a", "%I0.0"),
            ("b", "%I0.1"),
            ("c", "%I0.2"),
            ("Q_SF1", "%Q0.0"),
            ("lamp", "%Q0.1"),
        ],
    );
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(tier_at(&r, "main.scl", O01, "// NW1"), Some(Tier::Fine));
    assert_eq!(tier_at(&r, "main.scl", O01, "// NW2"), None, "O-02");
    assert!(r.sources.inputs.iter().any(|i| i.contains("\"a\"")));
    assert!(r.sources.inputs.iter().any(|i| i.contains("\"b\"")));
    assert!(!r.sources.inputs.iter().any(|i| i.contains("\"c\"")));
    assert!(r.widened.is_empty());
}

const O03: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".run := ("start" OR "D".run) AND NOT "stop"; // L1
  "Q_SF1" := "D".run; // L2
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR run : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o03_seal_in_latch_same_scan() {
    let ing = ingest_scl(
        O03,
        &[("start", "%I0.0"), ("stop", "%I0.1"), ("Q_SF1", "%Q0.0")],
    );
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(tier_at(&r, "main.scl", O03, "// L1"), Some(Tier::Fine));
    let w = witness(&r, "In [\"stop\"]").expect("stop reaches Q_SF1");
    assert_eq!(hops(w, "NS"), 0, "{w:?}");
    let g = common::graph(&ing, lp_graph::Mode::Ci, &[]);
    assert!(g.edges().iter().any(|e| e.kind == lp_graph::EdgeKind::Ns
        && g.node_label(e.src).starts_with("Post [\"D\".run]")
        && g.node_label(e.dst).starts_with("Pre [\"D\".run]")));
}

const O04: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "D".run; // NW1
  IF "start" THEN // NW2
    "D".run := TRUE; // S
  END_IF;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR run : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o04_latch_observed_in_the_next_scan() {
    let ing = ingest_scl(O04, &[("start", "%I0.0"), ("Q_SF1", "%Q0.0")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(tier_at(&r, "main.scl", O04, "// NW2"), Some(Tier::Fine));
    let w = witness(&r, "In [\"start\"]").expect("start reaches Q_SF1");
    assert_eq!(hops(w, "NS"), 1, "{w:?}");
}

const O36: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "D".s3; // NW1
  "D".s3 := "D".s2; // NW2
  "D".s2 := "D".s1; // NW3
  "D".s1 := "In_X"; // NW4
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR s1 : Bool; s2 : Bool; s3 : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o36_multi_scan_chain_has_three_ns_hops() {
    let ing = ingest_scl(O36, &[("In_X", "%I0.0"), ("Q_SF1", "%Q0.0")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(tier_at(&r, "main.scl", O36, "// NW4"), Some(Tier::Fine));
    let w = witness(&r, "In [\"In_X\"]").expect("In_X in the slice");
    assert_eq!(hops(w, "NS"), 3, "{w:?}");
}

const O09: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "F_DB"(x := "x");
  "Q_SF1" := "F_DB".q;
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "F"
VAR_INPUT x : Bool; END_VAR
VAR_OUTPUT q : Bool; END_VAR
VAR t1 : TON; END_VAR
BEGIN
  #t1(IN := #x, PT := T#2s); // NW1
  #q := #t1.Q; // NW2
END_FUNCTION_BLOCK
DATA_BLOCK "F_DB"
"F"
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o09_timer_output_read_via_the_instance() {
    let ing = ingest_scl(O09, &[("x", "%I0.0"), ("Q_SF1", "%Q0.0")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert!(tier_at(&r, "main.scl", O09, "// NW1").is_some());
    assert!(r.sources.clock);
    assert!(r.sources.inputs.iter().any(|i| i.contains("\"x\"")));
}

const O10: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "F_DB"();
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "F"
VAR e1 : R_TRIG; e2 : R_TRIG; END_VAR
BEGIN
  #e1(CLK := "a"); // A
  "Q_SF1" := #e1.Q;
  #e2(CLK := "c"); // C2
  "lamp" := #e2.Q;
  #e1(CLK := "c3"); // C3
  "lamp2" := #e1.Q;
END_FUNCTION_BLOCK
DATA_BLOCK "F_DB"
"F"
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o10_o11_shared_edge_memory_and_unmerged_system_instances() {
    let ing = ingest_scl(
        O10,
        &[
            ("a", "%I0.0"),
            ("c", "%I0.1"),
            ("c3", "%I0.2"),
            ("Q_SF1", "%Q0.0"),
            ("lamp", "%Q0.1"),
            ("lamp2", "%Q0.2"),
        ],
    );
    for mode in [SliceMode::Ci, SliceMode::Is] {
        let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), mode);
        assert!(tier_at(&r, "main.scl", O10, "// A").is_some());
        // O-10: the second call of the same instance reaches Q_SF1 (next scan via the
        // instance memory).
        assert!(
            tier_at(&r, "main.scl", O10, "// C3").is_some(),
            "{}",
            r.render_text(false)
        );
        // O-11: another instance of the same system FB is never merged.
        assert_eq!(tier_at(&r, "main.scl", O10, "// C2"), None, "{mode:?}");
    }
}

const O12: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "DataToSafety".run := "Start_PB" AND NOT "Fault"; // STD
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
        "lamp" := "Std_B" AND "StdDB".c;
    END_NETWORK
END_FUNCTION_BLOCK
"#;

const O12_DB: &str = r#"DATA_BLOCK "Safe_DB"
VERSION : 0.1
"FB_Safe"
BEGIN
END_DATA_BLOCK
DATA_BLOCK "StdDB"
VERSION : 0.1
   VAR
      c : Bool;
   END_VAR
BEGIN
END_DATA_BLOCK
"#;

fn o12_project() -> lp_intake::Ingested {
    let tags = common::tags_xml(&[
        ("Start_PB", "%I0.0"),
        ("Fault", "%I0.1"),
        ("Estop_OK", "%I0.2"),
        ("Std_B", "%M0.0"),
        ("Q_SF1", "%Q0.0"),
        ("lamp", "%Q0.1"),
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
    common::ingest_files(
        &[
            ("main.scl", O12),
            ("safety/FB_Safe.s7dcl", O12_SAFE),
            ("safety/Safe_DB.db", O12_DB),
            ("PLC tags/IO.xml", &tags),
        ],
        &opts,
    )
}

#[test]
fn o12_standard_to_safety_across_tasks() {
    let ing = o12_project();
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(
        tier_at(&r, "main.scl", O12, "// STD"),
        Some(Tier::Fine),
        "{}",
        r.render_text(true)
    );
    let w = witness(&r, "In [\"Fault\"]").expect("Fault reaches Q_SF1");
    assert_eq!(hops(w, "X"), 1, "{w:?}");
    // F-runtime group boundary: the safety op runs in its own context.
    let g = common::graph(&ing, lp_graph::Mode::Ci, &[]);
    assert!(g.contexts().iter().any(|c| c.kind == "runtime-group"));
}

#[test]
fn o13_boundary_set_and_feeder_trace() {
    let ing = o12_project();
    let g = common::graph(&ing, lp_graph::Mode::Ci, &[]);
    let t = lp_slice::feeder::trace(&g);
    let names: Vec<(&str, &str)> = t
        .entries
        .iter()
        .map(|e| (e.boundary.as_str(), e.class))
        .collect();
    assert!(names.contains(&("\"DataToSafety\".run", "db")), "{names:?}");
    assert!(names.contains(&("\"StdDB\".c", "db")), "{names:?}");
    assert!(names.contains(&("\"Std_B\"", "tag")), "{names:?}");
    // §11.9: the standard writer of "DataToSafety".run appears with its task.
    let e = t
        .entries
        .iter()
        .find(|e| e.boundary == "\"DataToSafety\".run")
        .unwrap();
    assert!(e.writers.iter().any(|w| w.unit == "Main"), "{e:?}");
    assert!(e.inputs.iter().any(|i| i.contains("Start_PB")));
    assert!(t.incomplete.is_empty());
}

const O14: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  CASE "D".mode OF // BR
    2: "D".sls := 250; // SLS
    3: "Lamp" := TRUE; // LAMP
  END_CASE;
  "Q_SF1" := "D".sls > 100;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR mode : Int; sls : Int; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o14_control_dependence_does_not_flow_back_from_a_branch_body() {
    let ing = ingest_scl(O14, &[("Q_SF1", "%Q0.0"), ("Lamp", "%Q0.1")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert!(tier_at(&r, "main.scl", O14, "// SLS").is_some());
    // The CASE selector read (attributed to the case label) controls the SLS write.
    assert!(
        r.sources
            .ext_unknown
            .iter()
            .any(|e| e.contains("\"D\".mode")),
        "{}",
        r.render_text(false)
    );
    assert_eq!(tier_at(&r, "main.scl", O14, "// LAMP"), None);
}

const O18: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  IF "Maint" THEN // JMP
    GOTO L1;
  END_IF;
  "Q_SF1" := "a"; // NW2
L1:
  "lamp" := "c"; // NW4
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o18_o20_jump_over_a_statement() {
    let ing = ingest_scl(
        O18,
        &[
            ("Maint", "%I0.0"),
            ("a", "%I0.1"),
            ("c", "%I0.2"),
            ("Q_SF1", "%Q0.0"),
            ("lamp", "%Q0.1"),
        ],
    );
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert!(
        r.sources.inputs.iter().any(|i| i.contains("Maint")),
        "{}",
        r.render_text(false)
    );
    assert_eq!(tier_at(&r, "main.scl", O18, "// NW4"), None, "O-20");
}

const O21: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Door1"(closed := "D1_closed", locked := "L1");
  "Door2"(closed := "D2_closed", locked := "L2"); // DOOR2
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
fn o21_multi_instance_fb_ci_merged_is_separate_refine_uses_is() {
    let tags = [
        ("D1_closed", "%I0.0"),
        ("D2_closed", "%I0.1"),
        ("L1", "%I0.2"),
        ("L2", "%I0.3"),
        ("Q_SF1", "%Q0.0"),
    ];
    let ing = ingest_scl(O21, &tags);
    let c = crit(&ing, OUT, &["\"Q_SF1\""]);
    let ci = slice(&ing, &c, SliceMode::Ci);
    assert_eq!(
        tier_at(&ci, "main.scl", O21, "// DOOR2"),
        Some(Tier::Unwidened),
        "{}",
        ci.render_text(false)
    );
    assert!(ci.flags.keys().any(|k| k.starts_with("M(")));
    let is = slice(&ing, &c, SliceMode::Is);
    assert_eq!(tier_at(&is, "main.scl", O21, "// DOOR2"), None);
    let ci_ops = ci.ops_at(Tier::All);
    assert!(is.ops_at(Tier::All).is_subset(&ci_ops), "AN-03");
    let rf = slice(&ing, &c, SliceMode::CiRefine);
    let info = rf.refine.expect("refine info");
    assert!(info.triggered && info.projection_ok);
    assert_eq!(tier_at(&rf, "main.scl", O21, "// DOOR2"), None);
}

const O22: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "FC_And"(x := "i_a", y := "i_b", r => "D".r1);
  "FC_And"(x := "i_c", y := "i_d", r => "D".r2); // SECOND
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
    let ing = ingest_scl(
        O22,
        &[
            ("i_a", "%I0.0"),
            ("i_b", "%I0.1"),
            ("i_c", "%I0.2"),
            ("i_d", "%I0.3"),
            ("Q_SF1", "%Q0.0"),
            ("lamp", "%Q0.1"),
        ],
    );
    let c = crit(&ing, OUT, &["\"Q_SF1\""]);
    let ci = slice(&ing, &c, SliceMode::Ci);
    assert_eq!(
        tier_at(&ci, "main.scl", O22, "// SECOND"),
        Some(Tier::Unwidened),
        "{}",
        ci.render_text(false)
    );
    let is = slice(&ing, &c, SliceMode::Is);
    assert_eq!(
        tier_at(&is, "main.scl", O22, "// SECOND"),
        None,
        "{}",
        is.render_text(false)
    );
    assert!(is.ops_at(Tier::All).is_subset(&ci.ops_at(Tier::All)));
}

const O23: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".cmd := FALSE;
  "Q_SF1" := "D".cmd AND "Ready";
END_ORGANIZATION_BLOCK
ORGANIZATION_BLOCK "Cyc"
BEGIN
  "D".cmd := "Remote_Req"; // CYC
  "D".diag := "Other"; // DIAG
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR cmd : Bool; diag : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o23_task_preemption_defeats_a_kill() {
    let ing = ingest_scl(
        O23,
        &[
            ("Ready", "%I0.0"),
            ("Remote_Req", "%I0.1"),
            ("Other", "%I0.2"),
            ("Q_SF1", "%Q0.0"),
        ],
    );
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(tier_at(&r, "main.scl", O23, "// CYC"), Some(Tier::Fine));
    assert_eq!(tier_at(&r, "main.scl", O23, "// DIAG"), None, "O-23b");
    let w = witness(&r, "In [\"Remote_Req\"]").unwrap();
    assert_eq!(hops(w, "X"), 1, "{w:?}");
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
  "Q_SF1" := #tmp; // READ
END_FUNCTION
FUNCTION "FC_B" : Void
VAR_TEMP t2 : Bool; END_VAR
BEGIN
  #t2 := "x"; // WRITE
  "lamp" := #t2;
END_FUNCTION
"#;

#[test]
fn o24_undefined_temp() {
    let ing = ingest_scl(
        O24,
        &[("x", "%I0.0"), ("Q_SF1", "%Q0.0"), ("lamp", "%Q0.1")],
    );
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(
        tier_at(&r, "main.scl", O24, "// WRITE"),
        Some(Tier::All),
        "{}",
        r.render_text(false)
    );
    assert!(r.flags.contains_key("W(undefined-temp)"));
    assert!(!r.sources.undefined.is_empty());
}

const O25: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".arr["D".i] := "x"; // VAR
  "Q_SF1" := "D".arr[3];
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR arr : Array[0..9] of Bool; i : Int; END_VAR
BEGIN
END_DATA_BLOCK
"#;

const O25B: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".arr[2] := "x"; // CONST
  "Q_SF1" := "D".arr[3];
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR arr : Array[0..9] of Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o25_arrays() {
    let ing = ingest_scl(O25, &[("x", "%I0.0"), ("Q_SF1", "%Q0.0")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(
        tier_at(&r, "main.scl", O25, "// VAR"),
        Some(Tier::All),
        "{}",
        r.render_text(false)
    );
    assert!(r.flags.contains_key("W(variable-index)"));
    let ing = ingest_scl(O25B, &[("x", "%I0.0"), ("Q_SF1", "%Q0.0")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert_eq!(tier_at(&r, "main.scl", O25B, "// CONST"), None, "O-25b");
    assert!(!r.sources.inputs.iter().any(|i| i.contains("\"x\"")));
}

const O26: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "D".v := FOO_BAR(IN := "a"); // FOO
  "Q_SF1" := "D".v > 3;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR v : Int; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o26_unknown_instruction_is_widened_never_dropped() {
    let ing = ingest_scl(O26, &[("a", "%I0.0"), ("Q_SF1", "%Q0.0")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    assert!(
        tier_at(&r, "main.scl", O26, "// FOO").is_some(),
        "{}",
        r.render_text(false)
    );
    assert!(!r.widened.is_empty());
    assert!(r.sources.inputs.iter().any(|i| i.contains("\"a\"")));
    assert!(r.tiers.unwidened < r.tiers.all);
}

const O28: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  IF "c" THEN // EN
    "D".speed_lim := 5;
  END_IF;
  "Q_SF1" := "D".speed_lim > 3;
END_ORGANIZATION_BLOCK
DATA_BLOCK "D"
VAR speed_lim : Int; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o28_enable_controls_the_definition() {
    let ing = ingest_scl(O28, &[("c", "%I0.0"), ("Q_SF1", "%Q0.0")]);
    let r = slice(&ing, &crit(&ing, OUT, &["\"Q_SF1\""]), SliceMode::Ci);
    let w = witness(&r, "In [\"c\"]").unwrap();
    assert_eq!(hops(w, "C"), 1, "{w:?}");
}

#[test]
fn o30_restart_values_reach_the_slice() {
    let ing = ingest_scl(
        O03,
        &[("start", "%I0.0"), ("stop", "%I0.1"), ("Q_SF1", "%Q0.0")],
    );
    let g = common::graph(&ing, lp_graph::Mode::Ci, &[]);
    assert!(
        g.edges()
            .iter()
            .any(|e| e.kind == lp_graph::EdgeKind::R && g.node_label(e.src) == "Init [\"D\".run]")
    );
}

#[test]
fn o35_determinism_including_file_order() {
    let ing = o12_project();
    let c = crit(&ing, OUT, &["\"Q_SF1\""]);
    let a = lp_canon::to_canonical_string(&slice(&ing, &c, SliceMode::CiRefine).to_value());
    let b =
        lp_canon::to_canonical_string(&slice(&o12_project(), &c, SliceMode::CiRefine).to_value());
    assert_eq!(a, b);
    // Reverse file order.
    let tags = common::tags_xml(&[
        ("Start_PB", "%I0.0"),
        ("Fault", "%I0.1"),
        ("Estop_OK", "%I0.2"),
        ("Std_B", "%M0.0"),
        ("Q_SF1", "%Q0.0"),
        ("lamp", "%Q0.1"),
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
    let rev = common::ingest_files(
        &[
            ("PLC tags/IO.xml", &tags),
            ("safety/Safe_DB.db", O12_DB),
            ("safety/FB_Safe.s7dcl", O12_SAFE),
            ("main.scl", O12),
        ],
        &opts,
    );
    let c2 = crit(&rev, OUT, &["\"Q_SF1\""]);
    let r = lp_canon::to_canonical_string(&slice(&rev, &c2, SliceMode::CiRefine).to_value());
    assert_eq!(a, r);
    let g1 = common::graph(&ing, lp_graph::Mode::Ci, &[]);
    let g2 = common::graph(&rev, lp_graph::Mode::Ci, &[]);
    assert_eq!(g1.digest(), g2.digest());
}
