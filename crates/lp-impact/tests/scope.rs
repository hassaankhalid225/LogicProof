//! Revalidation-scope suggestion (`ANALYSIS_SPEC.md` §h; FR-038): oracles O-02 (S5), O-08
//! (S7), O-30 (S8), an I/O-address change (S6), unknown verdicts (S2), plan-only rules
//! (S3, S4), flags, determinism and the monotonicity property "adding unknowns never
//! reduces the suggestion" (`DESIGN_NOTES.md` RV-04). SYNTHETIC fixtures (self-authored SCL),
//! not vendor exports.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{changes, ingest_scl};
use lp_diff::{Category, ChangeRecord, ChangeSet, ElementRef, Tag};
use lp_impact::scope::{PlanTest, Rule, TestTag, ValidationPlan, suggest, suggest_from};
use lp_impact::{FunctionImpact, ImpactOptions, ImpactReport, Qualifier, Verdict, impact};
use lp_ir::Sik;
use lp_safety::register::Register;
use proptest::prelude::*;

const IO: &[(&str, &str)] = &[
    ("a", "%I0.0"),
    ("b", "%I0.1"),
    ("c", "%I0.2"),
    ("dd", "%I0.3"),
    ("x", "%I1.1"),
    ("x2", "%I1.2"),
    ("Q_SF1", "%Q0.0"),
    ("Q_SF2", "%Q0.2"),
    ("lamp", "%Q0.1"),
];

/// A register: `(id, outputs, tests, status)`.
fn register(sfs: &[(&str, &[&str], &[&str], &str)]) -> Register {
    let mut list = Vec::new();
    for (id, outs, tests, status) in sfs {
        let q = |s: &str| lp_canon::to_canonical_string(&lp_canon::Value::from(s));
        let outs: Vec<String> = outs
            .iter()
            .map(|o| format!("{{\"ref\":{}}}", q(o)))
            .collect();
        let tests: Vec<String> = tests
            .iter()
            .map(|t| format!("{{\"id\":\"{t}\",\"text\":\"Test {t}\"}}"))
            .collect();
        let conf = if *status == "confirmed" {
            ",\"confirmed_by\":\"Test\",\"confirmed_at\":\"2026-12-16\""
        } else {
            ""
        };
        list.push(format!(
            "{{\"id\":\"{id}\",\"name\":\"Function {id}\",\"outputs\":[{}],\"tests\":[{}],\"status\":\"{status}\"{conf}}}",
            outs.join(","),
            tests.join(",")
        ));
    }
    Register::parse(&format!(
        "{{\"schema\":\"logicproof.sf-register/1\",\"safety_functions\":[{}]}}",
        list.join(",")
    ))
    .expect("register")
}

fn edit(src: &str, from: &str, to: &str) -> String {
    assert_eq!(src.matches(from).count(), 1, "edit anchor {from:?}");
    src.replacen(from, to, 1)
}

fn run(old: &str, new: &str, tags_new: &[(&str, &str)], reg: &Register) -> ImpactReport {
    let (o, n) = (ingest_scl(old, IO), ingest_scl(new, tags_new));
    let cat = lp_catalog::Catalogue::builtin().unwrap();
    impact(
        &o.model,
        &n.model,
        &changes(&o, &n),
        reg,
        cat,
        &ImpactOptions::default(),
    )
    .unwrap()
}

fn test<'a>(
    s: &'a lp_impact::scope::RevalidationScope,
    id: &str,
) -> &'a lp_impact::scope::TestSuggestion {
    s.tests
        .iter()
        .find(|t| t.id == id)
        .unwrap_or_else(|| panic!("{}", s.render_text()))
}

const TWO: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Q_SF1" := "a" AND "b";
  "Q_SF2" := "x";
  "lamp" := "c";
END_ORGANIZATION_BLOCK
"#;

#[test]
fn o02_unrelated_change_suggests_nothing_and_says_why() {
    let reg = register(&[
        ("SF-1", &["\"Q_SF1\""], &["VT-01"], "confirmed"),
        ("SF-2", &["\"Q_SF2\""], &["VT-02"], "confirmed"),
    ]);
    let r = run(TWO, &edit(TWO, ":= \"c\"", ":= \"dd\""), IO, &reg);
    let s = suggest(&r, &ValidationPlan::from_register(&reg));
    assert!(s.suggested().is_empty(), "{}", s.render_text());
    for id in ["VT-01", "VT-02"] {
        let t = test(&s, id);
        assert_eq!(t.rule, Rule::S5);
        assert!(!t.suggested);
        assert_eq!(t.reasons.len(), 1);
        assert!(
            t.reasons[0]
                .text
                .starts_with("no dependence path from any of the "),
            "{}",
            t.reasons[0].text
        );
        assert!(t.reasons[0].text.contains(&r.hash()[..12]));
    }
    assert!(s.items.is_empty() && s.flags.is_empty());
    assert!(!s.has_findings());
}

#[test]
fn s1_affected_function_suggests_its_tests_with_the_path() {
    let reg = register(&[
        ("SF-1", &["\"Q_SF1\""], &["VT-01", "VT-03"], "confirmed"),
        ("SF-2", &["\"Q_SF2\""], &["VT-02", "VT-03"], "confirmed"),
    ]);
    let r = run(
        TWO,
        &edit(TWO, "\"a\" AND \"b\"", "\"a\" OR \"b\""),
        IO,
        &reg,
    );
    let s = suggest(&r, &ValidationPlan::from_register(&reg));
    assert_eq!(
        s.suggested(),
        ["VT-01", "VT-03"].into(),
        "{}",
        s.render_text()
    );
    let t = test(&s, "VT-01");
    assert_eq!(t.rule, Rule::S1);
    assert!(t.reasons[0].text.starts_with("SF-1 affected: "));
    assert!(t.reasons[0].text.contains("hops)"), "{}", t.reasons[0].text);
    // VT-03 is linked to both functions: suggested by S1; the not-affected link adds no S5.
    let t3 = test(&s, "VT-03");
    assert_eq!(t3.functions, ["SF-1".to_owned(), "SF-2".to_owned()].into());
    assert!(t3.reasons.iter().all(|r| r.rule == Rule::S1));
    assert_eq!(test(&s, "VT-02").rule, Rule::S5);
    assert_eq!(t.title.as_deref(), Some("Test VT-01"));
}

const O08: &str = r#"
ORGANIZATION_BLOCK "Main"
BEGIN
  "Door_DB"(x := "a");
  "Q_SF1" := "Door_DB".q;
END_ORGANIZATION_BLOCK
FUNCTION_BLOCK "FB_Door"
VAR_INPUT x : Bool; END_VAR
VAR_OUTPUT q : Bool; END_VAR
VAR t1 : TON; END_VAR
BEGIN
  #t1(IN := #x, PT := T#500ms);
  #q := #t1.Q;
END_FUNCTION_BLOCK
DATA_BLOCK "Door_DB"
"FB_Door"
BEGIN
END_DATA_BLOCK
"#;

#[test]
fn o08_timer_preset_gives_the_timing_item_s7() {
    let reg = register(&[("SF-1", &["\"Q_SF1\""], &["VT-01"], "confirmed")]);
    let r = run(O08, &edit(O08, "T#500ms", "T#300ms"), IO, &reg);
    assert_eq!(r.function("SF-1").unwrap().verdict, Verdict::Affected);
    let mut plan = ValidationPlan::from_register(&reg);
    plan.tests
        .get_mut("VT-01")
        .unwrap()
        .tags
        .insert(TestTag::Timing);
    let s = suggest(&r, &plan);
    let t = test(&s, "VT-01");
    assert_eq!(t.rule, Rule::S1);
    assert!(
        t.reasons[0].text.contains("timing:"),
        "{}",
        t.reasons[0].text
    );
    assert!(
        t.reasons.iter().any(|r| r.rule == Rule::S7),
        "{}",
        s.render_text()
    );
    let items: Vec<_> = s
        .items
        .iter()
        .map(|i| (i.rule, i.subject.as_str()))
        .collect();
    assert_eq!(items, [(Rule::S7, "SF-1")], "{}", s.render_text());
    assert!(
        s.items[0]
            .text
            .starts_with("check the response / reaction time of SF-1")
    );
    assert_eq!(s.items[0].changes.len(), 1);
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
fn o30_start_value_change_gives_the_restart_item_s8() {
    let reg = register(&[("SF-1", &["\"Q_SF1\""], &["VT-01"], "confirmed")]);
    let r = run(O30, &edit(O30, ":= 0;", ":= 5;"), IO, &reg);
    let s = suggest(&r, &ValidationPlan::from_register(&reg));
    assert_eq!(test(&s, "VT-01").rule, Rule::S1);
    let items: Vec<_> = s
        .items
        .iter()
        .map(|i| (i.rule, i.subject.as_str()))
        .collect();
    assert_eq!(items, [(Rule::S8, "SF-1")], "{}", s.render_text());
}

#[test]
fn s6_io_address_change_gives_a_wiring_item() {
    let reg = register(&[("SF-1", &["\"Q_SF1\""], &["VT-01"], "confirmed")]);
    let moved: Vec<(&str, &str)> = IO
        .iter()
        .map(|(n, a)| if *n == "a" { (*n, "%I0.7") } else { (*n, *a) })
        .collect();
    let r = run(TWO, TWO, &moved, &reg);
    assert!(
        r.changes
            .semantic()
            .any(|c| c.categories.contains(&Category::IoAddress)),
        "{}",
        r.changes.render_text()
    );
    let mut plan = ValidationPlan::from_register(&reg);
    plan.tests
        .get_mut("VT-01")
        .unwrap()
        .tags
        .insert(TestTag::Wiring);
    let s = suggest(&r, &plan);
    let w: Vec<_> = s.items.iter().filter(|i| i.rule == Rule::S6).collect();
    assert_eq!(w.len(), 1, "{}", s.render_text());
    assert!(
        w[0].text.starts_with("wiring test suggested for tag \"a\""),
        "{}",
        w[0].text
    );
    assert!(
        w[0].text.contains("bit=0") && w[0].text.contains("bit=7"),
        "{}",
        w[0].text
    );
    assert!(w[0].functions.contains("SF-1"));
    let t = test(&s, "VT-01");
    assert!(t.suggested);
    assert!(t.reasons.iter().any(|r| r.rule == Rule::S6));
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
fn s2_unknown_function_suggests_its_tests_and_flags_missing_tests() {
    let reg = register(&[
        ("SF-1", &["\"Q_SF1\""], &[], "confirmed"),
        ("SF-9", &["\"lamp\""], &["VT-09"], "draft"),
    ]);
    let r = run(O25, &edit(O25, ":= \"x\"", ":= \"x2\""), IO, &reg);
    assert_eq!(r.function("SF-1").unwrap().verdict, Verdict::Unknown);
    let s = suggest(&r, &ValidationPlan::from_register(&reg));
    // SF-1 is unknown with no test: flag. SF-9 is a draft: its test is suggested (S2).
    assert_eq!(s.flags.len(), 1, "{}", s.render_text());
    assert_eq!(s.flags[0].function, "SF-1");
    assert_eq!(s.flags[0].rule, Rule::NoTest);
    let t = test(&s, "VT-09");
    assert_eq!(t.rule, Rule::S2);
    assert!(
        t.reasons[0].text.contains("not analysed (status draft)"),
        "{}",
        t.reasons[0].text
    );
}

#[test]
fn s2_unknown_test_reason_names_the_rule() {
    let reg = register(&[("SF-1", &["\"Q_SF1\""], &["VT-01"], "confirmed")]);
    let r = run(O25, &edit(O25, ":= \"x\"", ":= \"x2\""), IO, &reg);
    let s = suggest(&r, &ValidationPlan::from_register(&reg));
    let t = test(&s, "VT-01");
    assert_eq!(t.rule, Rule::S2);
    assert!(
        t.reasons[0].text.starts_with("SF-1 unknown: rule V3"),
        "{}",
        t.reasons[0].text
    );
}

fn record(element: ElementRef, cats: &[Category], tags: &[Tag]) -> ChangeRecord {
    let mut r = ChangeRecord::new(Some(element.clone()), Some(element));
    r.categories = cats.iter().copied().collect();
    r.tags = tags.iter().copied().collect();
    r.seal()
}

fn set(records: Vec<ChangeRecord>) -> ChangeSet {
    ChangeSet {
        records,
        units: Vec::new(),
        renames: lp_diff::Renames::default(),
        notes: BTreeSet::new(),
    }
}

fn verdict(id: &str, v: Verdict, changes: &[&ChangeRecord]) -> FunctionImpact {
    FunctionImpact {
        id: id.to_owned(),
        name: format!("Function {id}"),
        verdict: v,
        qualifiers: BTreeSet::new(),
        rule: match v {
            Verdict::Affected => "V2".to_owned(),
            Verdict::Unknown => "V3 widened".to_owned(),
            Verdict::NotAffected => "V5".to_owned(),
        },
        reason: String::from("test"),
        changes: changes.iter().map(|c| c.id.clone()).collect(),
        path: None,
        modes: BTreeMap::new(),
        inputs_added: Vec::new(),
        inputs_removed: Vec::new(),
        notes: Vec::new(),
        incompleteness: BTreeMap::new(),
    }
}

/// `(id, functions, code SIKs, tags)`.
type TestSpec<'a> = (&'a str, &'a [&'a str], &'a [&'a str], &'a [TestTag]);

fn plan(tests: &[TestSpec<'_>]) -> ValidationPlan {
    ValidationPlan {
        source: String::from("test plan"),
        tests: tests
            .iter()
            .map(|(id, fs, code, tags)| {
                (
                    (*id).to_owned(),
                    PlanTest {
                        id: (*id).to_owned(),
                        title: None,
                        functions: fs.iter().map(|s| (*s).to_owned()).collect(),
                        code: code.iter().map(|s| (*s).to_owned()).collect(),
                        tags: tags.iter().copied().collect(),
                    },
                )
            })
            .collect(),
    }
}

#[test]
fn s3_changed_code_element_and_s4_unlinked_test() {
    let dev = Sik::device("dev");
    let unit = Sik::siemens_unit(&dev, "", "FB_X");
    let other = Sik::siemens_unit(&dev, "", "FB_Y");
    let r = record(
        ElementRef::Unit {
            unit: unit.clone(),
            name: "FB_X".into(),
        },
        &[Category::Logic],
        &[],
    );
    let cs = set(vec![r]);
    let p = plan(&[
        ("T-code", &[], &[unit.as_str()], &[]),
        ("T-free", &[], &[], &[]),
        ("T-other", &[], &[other.as_str()], &[]),
    ]);
    let s = suggest_from(&[], &[], &cs, &p, "0123456789abcdef");
    let t = test(&s, "T-code");
    assert_eq!((t.rule, t.suggested), (Rule::S3, true));
    assert!(
        t.reasons[0].text.contains("unit \"FB_X\""),
        "{}",
        t.reasons[0].text
    );
    let t = test(&s, "T-free");
    assert_eq!((t.rule, t.suggested), (Rule::S4, true));
    assert!(t.reasons[0].text.contains("cannot be excluded"));
    let t = test(&s, "T-other");
    assert_eq!((t.rule, t.suggested), (Rule::S5, false));
    assert!(
        t.reasons[0]
            .text
            .contains("none of the 1 linked code elements changed")
    );
}

#[test]
fn unknown_suggests_at_least_what_affected_would() {
    let rt = record(
        ElementRef::Tag {
            sik: Sik::tag(&Sik::device("dev"), "a"),
            name: "a".into(),
        },
        &[Category::TimerPreset],
        &[Tag::Timing],
    );
    let rr = record(
        ElementRef::Tag {
            sik: Sik::tag(&Sik::device("dev"), "b"),
            name: "b".into(),
        },
        &[Category::Attribute],
        &[Tag::RestartOnly],
    );
    let cs = set(vec![rt.clone(), rr.clone()]);
    let p = plan(&[("T1", &["SF-1"], &[], &[TestTag::Timing, TestTag::Restart])]);
    let mut a = verdict("SF-1", Verdict::Affected, &[&rt, &rr]);
    a.qualifiers.insert(Qualifier::Coarse);
    let sa = suggest_from(&[a.clone()], &[], &cs, &p, "h");
    let mut u = a;
    u.verdict = Verdict::Unknown;
    u.qualifiers.clear();
    let su = suggest_from(&[u], &[], &cs, &p, "h");
    assert_eq!(sa.suggested(), su.suggested());
    let key = |s: &lp_impact::scope::RevalidationScope| {
        s.items
            .iter()
            .map(|i| (i.rule, i.subject.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(key(&sa), key(&su));
    assert_eq!(
        key(&sa),
        [(Rule::S7, "SF-1".to_owned()), (Rule::S8, "SF-1".to_owned())]
    );
    let rules = |s: &lp_impact::scope::RevalidationScope| {
        s.tests[0]
            .reasons
            .iter()
            .map(|r| r.rule)
            .collect::<BTreeSet<_>>()
    };
    assert!(rules(&su).is_superset(&rules(&sa).into_iter().filter(|r| *r != Rule::S1).collect()));
}

#[test]
fn wording_suggests_and_never_says_skip() {
    let reg = register(&[
        ("SF-1", &["\"Q_SF1\""], &["VT-01"], "confirmed"),
        ("SF-2", &["\"Q_SF2\""], &["VT-02"], "confirmed"),
    ]);
    let r = run(
        TWO,
        &edit(TWO, "\"a\" AND \"b\"", "\"a\" OR \"b\""),
        IO,
        &reg,
    );
    let s = suggest(&r, &ValidationPlan::from_register(&reg));
    let text = s.render_text();
    assert!(text.contains("suggested"));
    for out in [text.to_lowercase(), s.to_json().to_lowercase()] {
        for banned in [
            "certif",
            "guarantee",
            "ensure",
            "prove",
            "skip",
            "safely",
            "safe to",
            "omit",
        ] {
            assert!(!out.contains(banned), "banned word {banned}:\n{out}");
        }
    }
}

#[test]
fn determinism_same_inputs_same_bytes_and_hash() {
    let reg = register(&[
        ("SF-1", &["\"Q_SF1\""], &["VT-01", "VT-03"], "confirmed"),
        ("SF-2", &["\"Q_SF2\""], &["VT-02"], "confirmed"),
    ]);
    let new = edit(TWO, "\"a\" AND \"b\"", "\"a\" OR \"b\"");
    let a = suggest(
        &run(TWO, &new, IO, &reg),
        &ValidationPlan::from_register(&reg),
    );
    let b = suggest(
        &run(TWO, &new, IO, &reg),
        &ValidationPlan::from_register(&reg),
    );
    assert_eq!(a.to_json(), b.to_json());
    assert_eq!(a.hash(), b.hash());
    assert_eq!(a.render_text(), b.render_text());
    assert!(lp_canon::is_canonical(a.to_json().as_bytes()).unwrap());
    // The register's function and test order does not matter.
    let reg2 = register(&[
        ("SF-2", &["\"Q_SF2\""], &["VT-02"], "confirmed"),
        ("SF-1", &["\"Q_SF1\""], &["VT-03", "VT-01"], "confirmed"),
    ]);
    let c = suggest(
        &run(TWO, &new, IO, &reg2),
        &ValidationPlan::from_register(&reg2),
    );
    assert_eq!(a.to_json(), c.to_json());
}

const VERDICTS: [Verdict; 3] = [Verdict::Affected, Verdict::Unknown, Verdict::NotAffected];

/// Functions (verdict index, record mask), tests (function, code, tag masks), the pick.
type Case = (Vec<(u8, u8)>, Vec<(u8, u8, u8)>, usize);

fn arb_case() -> impl Strategy<Value = Case> {
    // Functions SF-0..SF-5: (verdict index, record mask); tests: (function mask, code mask,
    // tag mask); the function to turn unknown.
    (
        prop::collection::vec((0_u8..3, 0_u8..8), 1..6),
        prop::collection::vec((0_u8..64, 0_u8..4, 0_u8..8), 0..8),
        0_usize..6,
    )
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    /// RV-04: turning any function's verdict into unknown (or adding an unknown function)
    /// never removes a suggested test, an item or a flag.
    #[test]
    fn adding_unknowns_never_reduces_the_suggestion((fns, tests, pick) in arb_case()) {
        let recs = [
            record(ElementRef::Tag { sik: Sik::tag(&Sik::device("dev"), "t"), name: "t".into() },
                &[Category::TimerPreset], &[Tag::Timing]),
            record(ElementRef::Tag { sik: Sik::tag(&Sik::device("dev"), "r"), name: "r".into() },
                &[Category::Attribute], &[Tag::RestartOnly]),
            record(ElementRef::Tag { sik: Sik::tag(&Sik::device("dev"), "w"), name: "w".into() },
                &[Category::IoAddress], &[]),
        ];
        let cs = set(recs.to_vec());
        let make = |i: usize, (v, mask): (u8, u8)| {
            let rs: Vec<&ChangeRecord> =
                (0..3).filter(|b| mask & (1 << b) != 0).map(|b| &recs[b]).collect();
            verdict(&format!("SF-{i}"), VERDICTS[v as usize], &rs)
        };
        let functions: Vec<FunctionImpact> =
            fns.iter().enumerate().map(|(i, f)| make(i, *f)).collect();
        let codes = [
            Sik::tag(&Sik::device("dev"), "t").as_str().to_owned(),
            Sik::tag(&Sik::device("dev"), "zz").as_str().to_owned(),
        ];
        let tags = [TestTag::Wiring, TestTag::Timing, TestTag::Restart];
        let p = ValidationPlan {
            source: String::from("p"),
            tests: tests.iter().enumerate().map(|(i, (fm, cm, tm))| {
                let id = format!("T{i}");
                (id.clone(), PlanTest {
                    id,
                    title: None,
                    functions: (0..6).filter(|b| fm & (1 << b) != 0).map(|b| format!("SF-{b}")).collect(),
                    code: (0..2).filter(|b| cm & (1 << b) != 0).map(|b| codes[b].clone()).collect(),
                    tags: (0..3).filter(|b| tm & (1 << b) != 0).map(|b| tags[b]).collect(),
                })
            }).collect(),
        };
        let before = suggest_from(&functions, &[], &cs, &p, "h");
        let mut after_fns = functions.clone();
        if pick < after_fns.len() {
            after_fns[pick].verdict = Verdict::Unknown;
            after_fns[pick].qualifiers.clear();
        } else {
            after_fns.push(make(pick, (1, 0)));
        }
        let after = suggest_from(&after_fns, &[], &cs, &p, "h");
        prop_assert!(after.suggested().is_superset(&before.suggested()));
        let items = |s: &lp_impact::scope::RevalidationScope| {
            s.items.iter().map(|i| (i.rule, i.subject.clone())).collect::<BTreeSet<_>>()
        };
        prop_assert!(items(&after).is_superset(&items(&before)));
        let flags = |s: &lp_impact::scope::RevalidationScope| {
            s.flags.iter().map(|f| f.function.clone()).collect::<BTreeSet<_>>()
        };
        prop_assert!(flags(&after).is_superset(&flags(&before)));
        // Deterministic.
        prop_assert_eq!(after.to_json(), suggest_from(&after_fns, &[], &cs, &p, "h").to_json());
    }
}
