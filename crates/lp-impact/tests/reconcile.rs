//! Reconciliation with the vendor compare (`ANALYSIS_SPEC.md` §i; FR-040): oracles O-34a/b/c,
//! R2, R3, the noise case, the V4 source of §g.3 (O-27 with the vendor list), the input
//! format and determinism. SYNTHETIC fixtures (self-authored SCL, SIMATIC SD and SimaticML),
//! not vendor exports; the vendor-compare list is the LogicProof-defined, user-typed
//! `logicproof.vendor-compare/1` file, not a vendor format.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::collections::BTreeSet;

use common::{changes, ingest_files, register, tags_xml};
use lp_impact::reconcile::{Filter, FindingKind, Reconciliation, VendorCompare, reconcile};
use lp_impact::{ImpactOptions, Verdict, impact};
use lp_intake::{IngestOptions, Ingested};
use lp_model::ModelHints;
use lp_model::tasks::RuntimeGroupHint;

const MAIN: &str = r#"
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

const SAFE: &str = r#"{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION_BLOCK "FB_Safe"
    VAR
        x : Bool;
    END_VAR

    { S7_Language := "SCL" }
    NETWORK
        "Q_SF1" := "DataToSafety".run AND "Estop_OK" AND "Std_A";
    END_NETWORK
END_FUNCTION_BLOCK
"#;

const OTHER: &str = r#"{ S7_Optimized := "TRUE"; S7_Safety := "TRUE" }
FUNCTION_BLOCK "FB_Other"
    VAR
        y : Bool;
    END_VAR

    { S7_Language := "SCL" }
    NETWORK
        #y := "Estop_OK";
    END_NETWORK
END_FUNCTION_BLOCK
"#;

const SAFE_DB: &str = r#"DATA_BLOCK "Safe_DB"
VERSION : 0.1
"FB_Safe"
BEGIN
END_DATA_BLOCK
"#;

fn project(main: &str, safe: &str, std_a: &str) -> Ingested {
    let tags = tags_xml(&[
        ("Start_PB", "%I0.0"),
        ("Fault", "%I0.1"),
        ("Fault2", "%I0.3"),
        ("Estop_OK", "%I0.2"),
        ("Std_A", std_a),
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
            ("safety/FB_Safe.s7dcl", safe),
            ("safety/FB_Other.s7dcl", OTHER),
            ("safety/Safe_DB.db", SAFE_DB),
            ("PLC tags/IO.xml", &tags),
        ],
        &opts,
    )
}

fn list(filter: &str, names: &[&str], sig: Option<(&str, &str)>) -> VendorCompare {
    let entries: Vec<String> = names
        .iter()
        .map(|n| format!("{{\"name\":\"{n}\"}}"))
        .collect();
    let sig = sig.map_or(String::new(), |(a, b)| {
        format!(",\"collective_signature_old\":\"{a}\",\"collective_signature_new\":\"{b}\"")
    });
    VendorCompare::parse(&format!(
        "{{\"schema\":\"logicproof.vendor-compare/1\",\"source\":\"typed from the compare \
         editor (test)\",\"filter\":\"{filter}\",\"changed\":[{}]{sig}}}",
        entries.join(",")
    ))
    .expect("vendor list")
}

fn rec(old: &Ingested, new: &Ingested, v: &VendorCompare) -> Reconciliation {
    reconcile(
        &old.model,
        &new.model,
        &changes(old, new),
        v,
        &BTreeSet::new(),
    )
}

fn kinds(r: &Reconciliation) -> Vec<(FindingKind, String)> {
    r.findings
        .iter()
        .map(|f| (f.kind, f.subject.clone()))
        .collect()
}

#[test]
fn o34a_tag_address_change_matches_the_vendor_list() {
    let old = project(MAIN, SAFE, "%I0.4");
    let new = project(MAIN, SAFE, "%I0.5");
    let r = rec(&old, &new, &list("f-blocks", &["FB_Safe"], None));
    assert!(r.findings.is_empty(), "{}", r.render_text());
    let why = &r.matched["FB_Safe"];
    assert!(
        why.iter()
            .any(|w| w.starts_with("dependency: accesses tag \"Std_A\" (address changed)")),
        "{why:?}"
    );
    assert!(!r.blocking());
}

#[test]
fn o34a_without_the_vendor_entry_is_r2() {
    let old = project(MAIN, SAFE, "%I0.4");
    let new = project(MAIN, SAFE, "%I0.5");
    let r = rec(&old, &new, &list("f-blocks", &[], None));
    assert_eq!(
        kinds(&r),
        [(FindingKind::R2, "FB_Safe".to_owned())],
        "{}",
        r.render_text()
    );
    let c = &r.findings[0].candidates;
    assert!(
        c.iter()
            .any(|x| x.contains("only a declaration it accesses changed"))
    );
}

#[test]
fn o34b_vendor_lists_an_unchanged_block_r1() {
    let old = project(MAIN, SAFE, "%I0.4");
    let new = project(
        &MAIN.replace("NOT \"Fault\"", "NOT \"Fault2\""),
        SAFE,
        "%I0.4",
    );
    let r = rec(&old, &new, &list("f-blocks", &["FB_Other"], None));
    assert_eq!(
        kinds(&r),
        [(FindingKind::R1, "FB_Other".to_owned())],
        "{}",
        r.render_text()
    );
    let f = &r.findings[0];
    assert!(f.candidates.iter().any(|c| c.contains("byte-identical")));
    assert!(f.candidates.iter().any(|c| c.contains("[S28] §10.5")));
    assert!(f.candidates.iter().any(|c| c.contains("P0 product defect")));
    assert!(r.blocking());
}

#[test]
fn r1_noise_only_change_is_listed_with_the_noise_candidate() {
    let old = project(MAIN, SAFE, "%I0.4");
    let noisy = SAFE.replace(
        "\"Q_SF1\" :=",
        "// comment added by the engineer\n        \"Q_SF1\" :=",
    );
    let new = project(MAIN, &noisy, "%I0.4");
    let r = rec(&old, &new, &list("f-blocks", &["FB_Safe"], None));
    assert_eq!(
        kinds(&r),
        [(FindingKind::R1, "FB_Safe".to_owned())],
        "{}",
        r.render_text()
    );
    assert!(
        r.findings[0]
            .candidates
            .iter()
            .any(|c| c.contains("treats as noise")),
        "{}",
        r.render_text()
    );
}

#[test]
fn r1_unknown_name_offers_a_case_variant() {
    let old = project(MAIN, SAFE, "%I0.4");
    let r = rec(
        &old,
        &old,
        &list("f-blocks", &["fb_safe", "FB_Ghost"], None),
    );
    assert_eq!(
        kinds(&r),
        [
            (FindingKind::R1, "FB_Ghost".to_owned()),
            (FindingKind::R1, "fb_safe".to_owned())
        ],
        "{}",
        r.render_text()
    );
    let f = r.findings.iter().find(|f| f.subject == "fb_safe").unwrap();
    assert!(f.candidates.iter().any(|c| c.contains("FB_Safe")));
}

#[test]
fn o34c_collective_signature_equal_but_f_unit_changed_r4() {
    let old = project(MAIN, SAFE, "%I0.4");
    let new = project(
        MAIN,
        &SAFE.replace("AND \"Std_A\"", "OR \"Std_A\""),
        "%I0.4",
    );
    let r = rec(
        &old,
        &new,
        &list(
            "f-blocks",
            &["FB_Safe"],
            Some(("16#1234_ABCD", "16#1234abcd")),
        ),
    );
    assert_eq!(
        kinds(&r),
        [(FindingKind::R4, "collective F-signature".to_owned())],
        "{}",
        r.render_text()
    );
    assert!(r.findings[0].text.contains("FB_Safe"));
    // Signature changed but no F-unit change: R4 too.
    let r = rec(&old, &old, &list("f-blocks", &[], Some(("16#1", "16#2"))));
    assert_eq!(
        kinds(&r),
        [(FindingKind::R4, "collective F-signature".to_owned())]
    );
    // Consistent signatures: nothing.
    let r = rec(
        &old,
        &new,
        &list("f-blocks", &["FB_Safe"], Some(("1", "2"))),
    );
    assert!(r.findings.is_empty(), "{}", r.render_text());
}

#[test]
fn filter_scope_standard_blocks() {
    let old = project(MAIN, SAFE, "%I0.4");
    let new = project(
        &MAIN.replace("NOT \"Fault\"", "NOT \"Fault2\""),
        &SAFE.replace("AND \"Std_A\"", "OR \"Std_A\""),
        "%I0.4",
    );
    // Standard compare: the F-block change is out of scope; Main is R2 until listed.
    let r = rec(&old, &new, &list("standard-blocks", &[], None));
    assert_eq!(kinds(&r), [(FindingKind::R2, "Main".to_owned())]);
    let r = rec(&old, &new, &list("standard-blocks", &["Main"], None));
    assert!(r.findings.is_empty(), "{}", r.render_text());
    // Listing the F-block in a standard compare: out of scope → R1 (misclassification
    // candidate).
    let r = rec(
        &old,
        &new,
        &list("standard-blocks", &["Main", "FB_Safe"], None),
    );
    assert_eq!(kinds(&r), [(FindingKind::R1, "FB_Safe".to_owned())]);
    assert!(
        r.findings[0]
            .candidates
            .iter()
            .any(|c| c.contains("possible misclassification"))
    );
}

// --- Know-how-protected block (O-27 with the vendor list, §g.3 V4 source) -------------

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
  "lamp" := "c"; // comment
END_ORGANIZATION_BLOCK
DATA_BLOCK "Lib_DB"
"FB_Lib"
BEGIN
END_DATA_BLOCK
"#;

fn khp(main: &str) -> Ingested {
    let tags = tags_xml(&[
        ("a", "%I0.0"),
        ("c", "%I0.2"),
        ("Q_SF1", "%Q0.0"),
        ("lamp", "%Q0.1"),
    ]);
    ingest_files(
        &[
            ("main.scl", main),
            ("lib/FB_Lib.xml", KHP_FB),
            ("PLC tags/IO.xml", &tags),
        ],
        &IngestOptions::default(),
    )
}

fn khp_impact(
    old: &Ingested,
    new: &Ingested,
    v: Option<&Reconciliation>,
) -> lp_impact::ImpactReport {
    let reg = register(&[("SF-1", &["\"Q_SF1\""])]);
    let opts = ImpactOptions {
        unchanged_evidence: v
            .map(Reconciliation::established_unchanged)
            .unwrap_or_default(),
        ..ImpactOptions::default()
    };
    impact(
        &old.model,
        &new.model,
        &changes(old, new),
        &reg,
        lp_catalog::Catalogue::builtin().unwrap(),
        &opts,
    )
    .unwrap()
}

#[test]
fn o27_vendor_list_not_naming_the_protected_block_establishes_unchanged_status() {
    let old = khp(O27);
    let new = khp(&O27.replace("// comment", "// other comment"));
    let before = khp_impact(&old, &new, None);
    assert_eq!(before.function("SF-1").unwrap().verdict, Verdict::Unknown);
    assert_eq!(
        before.function("SF-1").unwrap().rule,
        "V4 content-not-visible"
    );
    assert!(before.unchanged_status.is_empty());
    let r = rec(&old, &new, &list("all", &[], None));
    assert!(r.findings.is_empty(), "{}", r.render_text());
    assert_eq!(r.established.len(), 1, "{}", r.render_text());
    let after = khp_impact(&old, &new, Some(&r));
    assert_eq!(
        after.function("SF-1").unwrap().verdict,
        Verdict::NotAffected,
        "{}",
        after.render_text()
    );
    assert_eq!(after.unchanged_status.len(), 1);
    assert_eq!(after.unchanged_status[0].name, "FB_Lib");
    let src: Vec<&String> = after.unchanged_status[0].sources.iter().collect();
    assert!(src[0].starts_with("vendor compare list "), "{src:?}");
    assert!(after.to_json().contains("\"unchanged_status\""));
    assert!(!before.to_json().contains("\"unchanged_status\""));
    assert_ne!(before.hash(), after.hash());
}

#[test]
fn o27_vendor_list_naming_the_protected_block_keeps_v4() {
    let old = khp(O27);
    let new = khp(&O27.replace("// comment", "// other comment"));
    let r = rec(&old, &new, &list("all", &["FB_Lib"], None));
    assert!(r.findings.is_empty(), "{}", r.render_text());
    assert!(r.invisible_named.contains("FB_Lib"));
    assert!(r.established.is_empty());
    assert!(r.matched["FB_Lib"][0].contains("content not visible"));
    let after = khp_impact(&old, &new, Some(&r));
    assert_eq!(after.function("SF-1").unwrap().verdict, Verdict::Unknown);
    assert_eq!(
        after.function("SF-1").unwrap().rule,
        "V4 content-not-visible"
    );
}

#[test]
fn o27_no_unchanged_status_when_scope_or_list_is_in_doubt() {
    let old = khp(O27);
    let new = khp(&O27.replace("// comment", "// other comment"));
    // FB_Lib is a standard block: an F-block compare does not cover it.
    let r = rec(&old, &new, &list("f-blocks", &[], None));
    assert!(r.established.is_empty());
    // Which blocks this filter covers is UNVERIFIED.
    let r = rec(
        &old,
        &new,
        &list("f-blocks-relevant-for-certification", &[], None),
    );
    assert!(r.established.is_empty());
    assert!(r.notes.iter().any(|n| n.contains("UNVERIFIED")));
    // A name that resolves to no block may be a typo of the protected block.
    let r = rec(&old, &new, &list("all", &["FB_Lb"], None));
    assert!(r.established.is_empty());
    // The protected block stays in L_invisible, so its absence from the list is R2 as well.
    assert_eq!(
        kinds(&r),
        [
            (FindingKind::R1, "FB_Lb".to_owned()),
            (FindingKind::R2, "FB_Lib".to_owned())
        ]
    );
    let after = khp_impact(&old, &new, Some(&r));
    assert_eq!(after.function("SF-1").unwrap().verdict, Verdict::Unknown);
}

#[test]
fn r3_block_number_mismatch() {
    let old = khp(O27);
    let v = VendorCompare::parse(
        r#"{"schema":"logicproof.vendor-compare/1","filter":"all","changed":[{"name":"FB_Lib","number":7}]}"#,
    )
    .unwrap();
    let r = rec(&old, &old, &v);
    // The entry does not resolve, so the protected block is not named either (R2).
    assert_eq!(
        kinds(&r),
        [
            (FindingKind::R2, "FB_Lib".to_owned()),
            (FindingKind::R3, "FB_Lib".to_owned())
        ]
    );
    assert!(r.findings[1].text.contains("105"));
    let v = VendorCompare::parse(
        r#"{"schema":"logicproof.vendor-compare/1","filter":"all","changed":[{"name":"FB_Lib","number":105}]}"#,
    )
    .unwrap();
    assert!(rec(&old, &old, &v).findings.is_empty());
}

#[test]
fn input_is_strict() {
    let ok = r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","changed":[]}"#;
    let v = VendorCompare::parse(ok).unwrap();
    assert_eq!(v.filter, Filter::FBlocks);
    for bad in [
        r#"{"schema":"logicproof.vendor-compare/2","filter":"f-blocks","changed":[]}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"everything","changed":[]}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","changed":[],"extra":1}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","filter":"all","changed":[]}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","changed":[{"name":"A"},{"name":"A"}]}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","changed":[{"name":"A","number":1.5}]}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","changed":[{"name":" "}]}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","changed":[{"name":"A\u0007"}]}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","changed":[],"collective_signature_old":"1"}"#,
        r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks"}"#,
        r"[]",
    ] {
        assert!(VendorCompare::parse(bad).is_err(), "{bad}");
    }
}

#[test]
fn determinism_and_input_order_independence() {
    let old = project(MAIN, SAFE, "%I0.4");
    let new = project(
        &MAIN.replace("NOT \"Fault\"", "NOT \"Fault2\""),
        SAFE,
        "%I0.5",
    );
    let a = rec(
        &old,
        &new,
        &list("all", &["FB_Safe", "Main", "FB_Ghost"], None),
    );
    let b = rec(
        &old,
        &new,
        &list("all", &["FB_Ghost", "Main", "FB_Safe"], None),
    );
    assert_eq!(a.to_json(), b.to_json());
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.input_hash, b.input_hash);
    assert_eq!(a.render_text(), b.render_text());
    assert!(lp_canon::is_canonical(a.to_json().as_bytes()).unwrap());
    let c = rec(
        &old,
        &new,
        &list("all", &["FB_Safe", "Main", "FB_Ghost"], None),
    );
    assert_eq!(a, c);
}

#[test]
fn wording_flags_and_never_certifies() {
    let old = project(MAIN, SAFE, "%I0.4");
    let new = project(MAIN, SAFE, "%I0.5");
    let r = rec(
        &old,
        &new,
        &list("f-blocks", &["FB_Other", "FB_Ghost"], Some(("1", "1"))),
    );
    for out in [r.render_text().to_lowercase(), r.to_json().to_lowercase()] {
        for banned in [
            "certifies",
            "certified",
            "guarantee",
            "ensure",
            "prove",
            "safely",
        ] {
            assert!(!out.contains(banned), "banned word {banned}:\n{out}");
        }
    }
    assert!(r.render_text().contains("not a vendor file"));
}

#[test]
fn o27_established_status_does_not_clear_v3() {
    // A change that reaches the protected body (it may read anything) stays V3, named after
    // the protected unit, even when the vendor list establishes its unchanged status (IM-08).
    let old = khp(O27);
    let new = khp(&O27.replace("\"lamp\" := \"c\"", "\"lamp\" := \"a\""));
    let r = rec(&old, &new, &list("all", &["Main"], None));
    assert!(r.findings.is_empty(), "{}", r.render_text());
    assert_eq!(r.established.len(), 1);
    let after = khp_impact(&old, &new, Some(&r));
    let f = after.function("SF-1").unwrap();
    assert_eq!(f.verdict, Verdict::Unknown, "{}", after.render_text());
    assert_eq!(f.rule, "V3 content-not-visible");
    assert!(f.reason.contains("FB_Lib"));
}
