//! Positive and negative tests of RC-01..RC-03 on SYNTHETIC fixtures (RULES.md §4); RC-04
//! needs a change set and is tested in `lp-impact` (`tests/rules.rs`).
//!
//! The golden report is `tests/golden/rules-cell.json`; set `LP_RULES_BLESS=1` to rewrite it
//! after review.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;
use std::path::PathBuf;

use lp_intake::{FsSource, IngestOptions, ingest};
use lp_rules::{Finding, RuleReport, RuleSet, Status, check_version};
use lp_safety::{Hints, Register};

const REGISTER: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
 {"id":"SF-1","name":"Guard","outputs":[{"ref":"\"SafeIO:SO\".Pt00Data"}],
  "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

fn cell(hints: &Hints) -> RuleReport {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/rules-cell");
    let ing = ingest(&FsSource::new(&dir).unwrap(), &IngestOptions::default());
    assert!(!ing.has_blocking());
    check_version(
        RuleSet::builtin().unwrap(),
        &ing.model,
        lp_catalog::Catalogue::builtin().unwrap(),
        &Register::parse(REGISTER).unwrap(),
        hints,
        &lp_graph::GraphOptions::default(),
    )
    .unwrap()
}

fn tags_xml(tags: &[(&str, &str)]) -> String {
    let mut s = String::from(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- SYNTHETIC LogicProof test fixture (lp-rules). Not a TIA Portal export. -->\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
    );
    for (i, (n, a)) in tags.iter().enumerate() {
        let _ = writeln!(
            s,
            "      <SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
            i + 1
        );
    }
    s.push_str("    </ObjectList>\n  </SW.Tags.PlcTagTable>\n</Document>\n");
    s
}

const SCL: &str = "ORGANIZATION_BLOCK \"Main\"\nBEGIN\n  \"Bypass_Door\" := \"hmi_btn\";\n  \"Q_SF1\" := (\"a\" AND \"b\") OR \"Bypass_Door\";\n  \"Mutex_Lock\" := \"c\";\n  \"Bypass_Lamp\" := \"e\";\n  \"lamp\" := \"Mutex_Lock\" OR \"Bypass_Lamp\";\nEND_ORGANIZATION_BLOCK\n";

const SCL_TAGS: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("e", "%I0.3"),
    ("hmi_btn", "%M0.0"),
    ("Bypass_Door", "%M0.1"),
    ("Mutex_Lock", "%M0.2"),
    ("Bypass_Lamp", "%M0.3"),
    ("Q_SF1", "%Q0.0"),
    ("lamp", "%Q0.1"),
];

fn scl_with(register: &str, hints: &Hints) -> RuleReport {
    let mut m = lp_intake::MemSource::new();
    m.file("main.scl", SCL.as_bytes().to_vec());
    m.file("PLC tags/IO.xml", tags_xml(SCL_TAGS).into_bytes());
    let ing = ingest(&m, &IngestOptions::default());
    assert!(!ing.has_blocking());
    check_version(
        RuleSet::builtin().unwrap(),
        &ing.model,
        lp_catalog::Catalogue::builtin().unwrap(),
        &Register::parse(register).unwrap(),
        hints,
        &lp_graph::GraphOptions::default(),
    )
    .unwrap()
}

const SCL_REGISTER: &str = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
 {"id":"SF-1","name":"Interlock","outputs":[{"ref":"\"Q_SF1\""}],
  "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;

#[allow(clippy::disallowed_methods, reason = "test-only bless switch")]
fn bless() -> bool {
    std::env::var_os("LP_RULES_BLESS").is_some()
}

fn hints(text: &str) -> Hints {
    Hints::parse(text).unwrap()
}

/// `(rule, function, location)` of every finding.
fn keys(r: &RuleReport) -> Vec<(String, String, String)> {
    r.findings
        .iter()
        .map(|f: &Finding| {
            (
                f.rule.clone(),
                f.function.clone().unwrap_or_default(),
                f.location.clone(),
            )
        })
        .collect()
}

fn status(r: &RuleReport, id: &str) -> Status {
    r.rules.iter().find(|x| x.id == id).unwrap().status
}

fn k(rule: &str, f: &str, loc: &str) -> (String, String, String) {
    (rule.to_owned(), f.to_owned(), loc.to_owned())
}

#[test]
fn cell_flags_exactly_the_three_violations() {
    let r = cell(&Hints::none());
    assert_eq!(
        keys(&r),
        [
            k("RC-01", "SF-1", "\"Safe_Reset\""),
            k("RC-02", "SF-1", "\"Muting_Active\""),
            k("RC-03", "", "\"Muting_Active\""),
        ],
        "{}",
        r.render_text()
    );
    for id in ["RC-01", "RC-02", "RC-03"] {
        assert_eq!(status(&r, id), Status::Checked, "{id}");
    }
    // One version only: RC-04 says why it is not checked; it never guesses.
    assert_eq!(status(&r, "RC-04"), Status::NotChecked);
    assert!(r.rules[3].reason.contains("two versions"));
    assert_eq!(r.blocking(), 3);
    assert!(r.needs_review());
}

#[test]
fn rc01_negative_writable_but_on_no_safety_path() {
    let r = cell(&Hints::none());
    let text = r.render_text();
    assert!(!text.contains("Spare_Rw"), "{text}");
    assert!(!text.contains("Guard_Closed\" can be written"), "{text}");
}

#[test]
fn rc01_writability_source_is_shown_and_the_path_starts_at_the_external_writer() {
    let r = cell(&Hints::none());
    let f = &r.findings[0];
    assert_eq!(f.rule, "RC-01");
    assert!(f.evidence["writable"].contains("UNVERIFIED"), "{f:?}");
    assert!(
        f.path[0].starts_with("Ext [\"Safe_Reset\"]"),
        "{:?}",
        f.path
    );
    assert!(!f.path_widened);
}

#[test]
fn rc01_a_person_can_state_writability_the_export_does_not() {
    let r = cell(&hints(
        r#"{"schema":"logicproof.model-hints/1",
            "external_access":{"writable":["\"Guard_Closed\""],"note":"HMI list (test)"}}"#,
    ));
    let f = r
        .findings
        .iter()
        .find(|f| f.rule == "RC-01" && f.location == "\"Guard_Closed\"")
        .unwrap_or_else(|| panic!("{}", r.render_text()));
    assert!(f.evidence["writable"].contains("hints"), "{f:?}");
    assert_eq!(status(&r, "RC-01"), Status::Checked);
}

#[test]
fn rc01_declared_channels_are_shown_as_evidence() {
    // Hints schema 2 (ADR-0054): the channel and the source of a declaration are evidence.
    let r = cell(&hints(
        r#"{"schema":"logicproof.model-hints/2",
            "external_access":{"entries":[{"ref":"\"Guard_Closed\"","channel":"opc-ua",
                                           "source":"OPC UA server config 2026-12-01"}]}}"#,
    ));
    let f = r
        .findings
        .iter()
        .find(|f| f.rule == "RC-01" && f.location == "\"Guard_Closed\"")
        .unwrap_or_else(|| panic!("{}", r.render_text()));
    assert!(f.evidence["writable"].contains("hints"), "{f:?}");
    assert_eq!(f.evidence["channel"], "opc-ua");
    assert_eq!(f.evidence["declared-in"], "OPC UA server config 2026-12-01");
    assert_eq!(status(&r, "RC-01"), Status::Checked);
    // The plain list of schema 1 gives the same finding without channel evidence.
    let r1 = cell(&hints(
        r#"{"schema":"logicproof.model-hints/1","external_access":{"writable":["\"Guard_Closed\""]}}"#,
    ));
    let f1 = r1
        .findings
        .iter()
        .find(|f| f.rule == "RC-01" && f.location == "\"Guard_Closed\"")
        .unwrap();
    assert!(!f1.evidence.contains_key("channel"));
    assert_eq!(f1.message, f.message);
}

#[test]
fn rc01_an_unresolved_entry_is_listed_as_not_checked() {
    let r = cell(&hints(
        r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"\"Nope\"","channel":"hmi"}]}}"#,
    ));
    let rc01 = &r.rules[0];
    assert_eq!(rc01.status, Status::Partial);
    assert!(
        rc01.not_checked
            .iter()
            .any(|n| n.contains("entries[0]") && n.contains("Nope")),
        "{rc01:?}"
    );
}

#[test]
fn rc01_an_unresolved_hint_is_listed_as_not_checked() {
    let r = cell(&hints(
        r#"{"schema":"logicproof.model-hints/1","external_access":{"writable":["\"Nope\""]}}"#,
    ));
    let rc01 = &r.rules[0];
    assert_eq!(rc01.status, Status::Partial);
    assert!(
        rc01.not_checked.iter().any(|n| n.contains("Nope")),
        "{rc01:?}"
    );
}

#[test]
fn rc01_without_writability_facts_is_not_checked_and_lists_what_is_unknown() {
    let r = scl_with(SCL_REGISTER, &Hints::none());
    let rc01 = &r.rules[0];
    assert_eq!(rc01.status, Status::NotChecked, "{}", r.render_text());
    assert!(rc01.reason.contains("external_access"));
    assert!(
        rc01.not_checked
            .contains(&"\"hmi_btn\" (writability unknown)".to_owned())
    );
    assert!(!r.findings.iter().any(|f| f.rule == "RC-01"));
}

#[test]
fn rc01_a_complete_list_decides_every_location() {
    let r = scl_with(
        SCL_REGISTER,
        &hints(
            r#"{"schema":"logicproof.model-hints/1",
                "external_access":{"writable":["\"hmi_btn\"","\"e\""],"complete":true}}"#,
        ),
    );
    let rc01 = &r.rules[0];
    assert_eq!(rc01.status, Status::Checked, "{}", r.render_text());
    assert!(rc01.not_checked.is_empty());
    let ext: Vec<_> = keys(&r).into_iter().filter(|x| x.0 == "RC-01").collect();
    // "e" is writable but reaches only the lamp.
    assert_eq!(ext, [k("RC-01", "SF-1", "\"hmi_btn\"")]);
}

#[test]
fn rc01_a_declared_writer_hop_does_not_say_writability_unknown() {
    // holdout3 O-1 (ADR-0057): the export states nothing about "hmi_btn" (a memory tag), the
    // hints file declares it writable; the first hop of the path said "(writability unknown)"
    // while the evidence said "hints external_access".
    let r = scl_with(
        SCL_REGISTER,
        &hints(
            r#"{"schema":"logicproof.model-hints/2","external_access":{"entries":[{"ref":"\"hmi_btn\"","channel":"hmi"}]}}"#,
        ),
    );
    let f = r
        .findings
        .iter()
        .find(|f| f.rule == "RC-01" && f.location == "\"hmi_btn\"")
        .unwrap_or_else(|| panic!("{}", r.render_text()));
    assert!(f.evidence["writable"].contains("hints"), "{f:?}");
    assert_eq!(
        f.path[0], "Ext [\"hmi_btn\"] (writable: hints external_access)",
        "{:?}",
        f.path
    );
    assert!(
        f.path.iter().all(|h| !h.contains("writability unknown")),
        "{:?}",
        f.path
    );
    // Not declared: the hop keeps the graph's own words (negative).
    let r = scl_with(SCL_REGISTER, &Hints::none());
    assert!(
        r.findings.iter().all(|f| f.rule != "RC-01"),
        "{}",
        r.render_text()
    );
}

#[test]
fn rc01_an_incomplete_list_keeps_the_rest_not_checked() {
    let r = scl_with(
        SCL_REGISTER,
        &hints(
            r#"{"schema":"logicproof.model-hints/1","external_access":{"writable":["\"hmi_btn\""]}}"#,
        ),
    );
    let rc01 = &r.rules[0];
    assert_eq!(rc01.status, Status::Partial);
    assert!(rc01.not_checked.iter().any(|n| n.starts_with("\"a\"")));
    assert!(
        r.findings
            .iter()
            .any(|f| f.rule == "RC-01" && f.location == "\"hmi_btn\"")
    );
}

#[test]
fn rc02_positive_and_negative_in_scl() {
    let r = scl_with(SCL_REGISTER, &Hints::none());
    let rc02: Vec<_> = r.findings.iter().filter(|f| f.rule == "RC-02").collect();
    assert_eq!(rc02.len(), 1, "{}", r.render_text());
    let f = rc02[0];
    assert_eq!(f.location, "\"Bypass_Door\"");
    assert_eq!(f.source, ["main.scl:3:3"]);
    assert_eq!(f.op.as_ref().unwrap().unit_name, "Main");
    // Negatives: "Bypass_Lamp" reaches only the lamp; "Mutex_Lock" is not a muting name.
    let text = r.render_text();
    assert!(!text.contains("Bypass_Lamp"), "{text}");
    assert!(!text.contains("Mutex_Lock"), "{text}");
}

#[test]
fn rc03_without_a_safety_program_is_not_checked() {
    let r = scl_with(SCL_REGISTER, &Hints::none());
    assert_eq!(status(&r, "RC-03"), Status::NotChecked);
    assert!(r.rules[2].reason.contains("no safety program"));
}

#[test]
fn path_rules_without_confirmed_functions_are_not_checked() {
    let r = scl_with(
        r#"{"schema":"logicproof.sf-register/1","safety_functions":[
            {"id":"SF-1","name":"Draft","outputs":[{"ref":"\"Q_SF1\""}],"status":"draft"}]}"#,
        &Hints::none(),
    );
    for id in ["RC-01", "RC-02"] {
        assert_eq!(status(&r, id), Status::NotChecked, "{id}");
    }
    assert!(r.findings.is_empty());
}

#[test]
fn a_function_whose_outputs_do_not_resolve_is_listed() {
    let r = scl_with(
        r#"{"schema":"logicproof.sf-register/1","safety_functions":[
         {"id":"SF-1","name":"Interlock","outputs":[{"ref":"\"Q_SF1\""}],
          "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"},
         {"id":"SF-9","name":"Gone","outputs":[{"ref":"\"Missing\""}],
          "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#,
        &Hints::none(),
    );
    let rc02 = &r.rules[1];
    assert_eq!(rc02.status, Status::Partial);
    assert!(
        rc02.not_checked.iter().any(|n| n.starts_with("SF-9: ")),
        "{rc02:?}"
    );
    // SF-1 is still checked.
    assert!(r.findings.iter().any(|f| f.rule == "RC-02"));
}

#[test]
fn deterministic_canonical_and_content_derived_ids() {
    let a = cell(&Hints::none());
    let b = cell(&Hints::none());
    assert_eq!(a.to_json(), b.to_json());
    assert_eq!(a.hash(), b.hash());
    assert!(lp_canon::is_canonical(a.to_json().as_bytes()).unwrap());
    let ids: std::collections::BTreeSet<_> = a.findings.iter().map(|f| f.id.clone()).collect();
    assert_eq!(ids.len(), a.findings.len());
    for f in &a.findings {
        assert!(f.id.starts_with("RF-") && f.id.len() == 19, "{}", f.id);
        assert!(lp_canon::to_canonical_string(&f.to_value()).contains("\"source\":\"rule\""));
    }
    // The id does not depend on the message or the path (only on the identity): a different
    // hints file that adds a finding keeps the ids of the others.
    let c = cell(&hints(
        r#"{"schema":"logicproof.model-hints/1","external_access":{"writable":["\"Guard_Closed\""]}}"#,
    ));
    for f in &a.findings {
        assert!(c.findings.iter().any(|g| g.id == f.id), "{}", f.id);
    }
}

#[test]
fn golden_cell_report() {
    let r = cell(&Hints::none());
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden/rules-cell.json");
    let got = format!("{}\n", r.to_json());
    if bless() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &got).unwrap();
    }
    let want = std::fs::read_to_string(&path).expect("golden (bless with LP_RULES_BLESS=1)");
    assert_eq!(got, want);
}
