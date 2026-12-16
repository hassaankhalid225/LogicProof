//! Safety rule checks with the impact analysis (IM-21, lp-rules RULES.md): RC-04 positive and
//! negative on oracle O-08, O-16 (RC-01, RC-02) and the guarantee that the rule checks change
//! no verdict and no other part of the report. SYNTHETIC in-memory SCL projects.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use common::{changes, ingest_scl, register};
use lp_canon::Value;
use lp_impact::{ImpactOptions, ImpactReport, RuleOptions, Verdict, impact};
use lp_rules::Status;
use lp_safety::Hints;

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("hmi_bypass", "%M0.0"),
    ("key", "%I0.3"),
    ("Q_SF1", "%Q0.0"),
    ("lamp", "%Q0.1"),
];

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

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

fn run(old: &str, new: &str, rules: Option<Hints>) -> ImpactReport {
    let (o, n) = (ingest_scl(old, IO), ingest_scl(new, IO));
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let cs = changes(&o, &n);
    let opts = ImpactOptions {
        rules: rules.map(|hints| RuleOptions { hints }),
        ..ImpactOptions::default()
    };
    impact(
        &o.model,
        &n.model,
        &cs,
        &reg,
        lp_catalog::Catalogue::builtin().unwrap(),
        &opts,
    )
    .unwrap()
}

#[test]
fn rc04_flags_a_timer_preset_change_on_a_safety_path() {
    let new = edit(O08, "T#500ms", "T#300ms");
    let r = run(O08, &new, Some(Hints::none()));
    let rules = r.rules.as_ref().unwrap();
    let rc04 = &rules.rules[3];
    assert_eq!(rc04.id, "RC-04");
    assert_eq!(rc04.status, Status::Checked);
    let f: Vec<_> = rules
        .findings
        .iter()
        .filter(|f| f.rule == "RC-04")
        .collect();
    assert_eq!(f.len(), 1, "{}", r.render_text());
    let f = f[0];
    assert_eq!(f.function.as_deref(), Some("SF-1"));
    assert_eq!(f.change.as_deref(), Some(r.changes.records[0].id.as_str()));
    assert_eq!(
        f.evidence.get("new").map(String::as_str),
        Some("T#300ms"),
        "{f:?}"
    );
    assert!(!f.path.is_empty());
    assert_eq!(f.severity.as_str(), "medium");
}

#[test]
fn rc04_does_not_flag_a_timer_preset_change_off_the_safety_path() {
    let new = edit(O08, "T#2s", "T#3s");
    let r = run(O08, &new, Some(Hints::none()));
    let rules = r.rules.as_ref().unwrap();
    assert_eq!(rules.rules[3].status, Status::Checked);
    assert!(
        !rules.findings.iter().any(|f| f.rule == "RC-04"),
        "{}",
        r.render_text()
    );
}

/// The impact report without its `rules` member.
fn without_rules(r: &ImpactReport) -> Value {
    match r.to_value() {
        Value::Object(o) => {
            let mut x = lp_canon::Object::new();
            for (k, v) in o.iter().filter(|(k, _)| *k != "rules") {
                x.insert(k, v.clone());
            }
            Value::Object(x)
        }
        _ => panic!("object"),
    }
}

#[test]
fn rule_checks_change_no_verdict_and_are_absent_unless_requested() {
    for (from, to) in [("T#500ms", "T#300ms"), ("T#2s", "T#3s"), ("\"a\"", "\"b\"")] {
        let new = edit(O08, from, to);
        let plain = run(O08, &new, None);
        let with = run(O08, &new, Some(Hints::none()));
        assert!(plain.rules.is_none());
        assert!(!plain.to_json().contains("\"rules\""));
        assert!(with.to_json().contains("\"rules\":{"));
        assert_eq!(without_rules(&with), plain.to_value(), "{from} -> {to}");
        for (a, b) in plain.functions.iter().zip(&with.functions) {
            assert_eq!(a, b);
        }
        // The text adds a section after the unchanged impact text.
        assert!(with.render_text().starts_with(&plain.render_text()));
    }
}

const O16_OLD: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "DataToSafety".muting := "hmi_bypass" AND "key";
  "Q_SF1" := ("a" OR "DataToSafety".muting) AND "b";
END_ORGANIZATION_BLOCK
DATA_BLOCK "DataToSafety"
VAR muting : Bool; END_VAR
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o16_muting_from_the_hmi_flags_rc01_and_rc02() {
    let new = edit(O16_OLD, "\"hmi_bypass\" AND \"key\"", "\"hmi_bypass\"");
    let hints = Hints::parse(
        r#"{"schema":"logicproof.model-hints/1",
            "external_access":{"writable":["\"hmi_bypass\""],"complete":true}}"#,
    )
    .unwrap();
    let r = run(O16_OLD, &new, Some(hints));
    assert_eq!(r.function("SF-1").unwrap().verdict, Verdict::Affected);
    let rules = r.rules.as_ref().unwrap();
    let got: Vec<(&str, &str)> = rules
        .findings
        .iter()
        .map(|f| (f.rule.as_str(), f.location.as_str()))
        .collect();
    assert!(
        got.contains(&("RC-01", "\"hmi_bypass\"")),
        "{}",
        r.render_text()
    );
    assert!(
        got.contains(&("RC-02", "\"DataToSafety\".muting")),
        "{}",
        r.render_text()
    );
    assert_eq!(rules.rules[0].status, Status::Checked);
    // Determinism.
    let again = run(
        O16_OLD,
        &new,
        Some(
            Hints::parse(
                r#"{"schema":"logicproof.model-hints/1",
                    "external_access":{"writable":["\"hmi_bypass\""],"complete":true}}"#,
            )
            .unwrap(),
        ),
    );
    assert_eq!(r.to_json(), again.to_json());
}
