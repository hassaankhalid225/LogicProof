//! lp-safety on self-authored synthetic projects (no vendor, customer or third-party files):
//! `tests/projects/press` (this crate) and the lp-intake `plant` project.
//!
//! Golden outputs live in `tests/golden/`; set `LP_SAFETY_BLESS=1` to rewrite them after review.
//! Also: determinism (two runs, folder vs in-memory source), strict register and hints parsing
//! (all-or-nothing), hash invariance, and the FR-022 rule that suggestions and unconfirmed
//! safety functions never become slicing criteria.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::path::{Path, PathBuf};

use lp_canon::to_canonical_string;
use lp_intake::{FsSource, IngestOptions, Ingested, MemSource, Source, ingest};
use lp_ir::Severity;
use lp_safety::criteria::{self, CriterionKind};
use lp_safety::refs::RefError;
use lp_safety::register::Status;
use lp_safety::{Boundary, Hints, Register, Resolver, check, suggest};

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn press_dir() -> PathBuf {
    here().join("tests/projects/press")
}

fn plant_dir() -> PathBuf {
    here().join("../lp-intake/tests/projects/plant")
}

fn data(name: &str) -> String {
    std::fs::read_to_string(here().join("tests/data").join(name)).unwrap()
}

fn press_hints() -> Hints {
    Hints::parse(&data("press-hints.json")).unwrap()
}

fn press_register() -> Register {
    Register::parse(&data("press-register.json")).unwrap()
}

#[allow(clippy::disallowed_methods, reason = "test-only bless switch")]
fn bless() -> bool {
    std::env::var_os("LP_SAFETY_BLESS").is_some()
}

fn golden(name: &str, actual: &str) {
    let path = here().join("tests/golden").join(name);
    if bless() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, actual).unwrap();
        return;
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e} (run with LP_SAFETY_BLESS=1)", path.display()));
    assert!(
        expected == actual,
        "{name} differs from the golden file; run with LP_SAFETY_BLESS=1 and review\n--- actual ---\n{actual}"
    );
}

fn ingest_with(source: &dyn Source, hints: &Hints) -> Ingested {
    let opts = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    let ing = ingest(source, &opts);
    assert!(
        !ing.has_blocking(),
        "{:#?}",
        ing.all_diagnostics().collect::<Vec<_>>()
    );
    ing
}

fn ingest_dir(dir: &Path, hints: &Hints) -> Ingested {
    ingest_with(&FsSource::new(dir).unwrap(), hints)
}

/// Loads a folder into memory (same relative paths).
fn load(dir: &Path) -> MemSource {
    let mut m = MemSource::new();
    let mut stack = vec![(dir.to_path_buf(), String::new())];
    while let Some((d, prefix)) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let e = e.unwrap();
            let name = e.file_name().into_string().unwrap();
            let rel = if prefix.is_empty() {
                name
            } else {
                format!("{prefix}/{name}")
            };
            if e.file_type().unwrap().is_dir() {
                stack.push((e.path(), rel));
            } else {
                m.file(&rel, std::fs::read(e.path()).unwrap());
            }
        }
    }
    m
}

/// Everything lp-safety produces for one project, as text.
struct Outputs {
    boundary_text: String,
    boundary_json: String,
    suggest_json: String,
    check_text: String,
    check_json: String,
    criteria_json: String,
}

fn outputs(ing: &Ingested, hints: &Hints) -> Outputs {
    let b = Boundary::compute(&ing.model, hints);
    let r = Resolver::new(&ing.model);
    let reg = press_register();
    let report = check(&reg, &b, &r);
    let (mut crit, _) = criteria::from_register(&reg, &r);
    crit.extend(criteria::from_boundary(&b));
    Outputs {
        boundary_text: b.text(&r),
        boundary_json: to_canonical_string(&b.to_value(&r)),
        suggest_json: suggest(&b, &r, None).to_pretty_json().unwrap(),
        check_text: report.text(),
        check_json: to_canonical_string(&report.to_value()),
        criteria_json: to_canonical_string(&criteria::to_value(&crit)),
    }
}

// --- golden outputs ---------------------------------------------------------------------------

#[test]
fn press_golden_without_hints() {
    let ing = ingest_dir(&press_dir(), &Hints::none());
    let o = outputs(&ing, &Hints::none());
    golden("press.boundary.txt", &o.boundary_text);
    golden("press.suggest.json", &o.suggest_json);
}

#[test]
fn press_golden_with_hints() {
    let hints = press_hints();
    let ing = ingest_dir(&press_dir(), &hints);
    let o = outputs(&ing, &hints);
    golden("press-hints.boundary.txt", &o.boundary_text);
    golden(
        "press-hints.boundary.json",
        &format!("{}\n", o.boundary_json),
    );
    golden("press-hints.suggest.json", &o.suggest_json);
    golden("press-hints.check.txt", &o.check_text);
    golden(
        "press-hints.criteria.json",
        &format!("{}\n", o.criteria_json),
    );
}

#[test]
fn plant_golden() {
    let ing = ingest_dir(&plant_dir(), &Hints::none());
    let b = Boundary::compute(&ing.model, &Hints::none());
    let r = Resolver::new(&ing.model);
    golden("plant.boundary.txt", &b.text(&r));
}

// --- determinism ------------------------------------------------------------------------------

#[test]
fn deterministic_across_runs_and_sources() {
    let hints = press_hints();
    let a = outputs(&ingest_dir(&press_dir(), &hints), &hints);
    let b = outputs(&ingest_dir(&press_dir(), &hints), &hints);
    let c = outputs(&ingest_with(&load(&press_dir()), &hints), &hints);
    for o in [&b, &c] {
        assert_eq!(a.boundary_text, o.boundary_text);
        assert_eq!(a.boundary_json, o.boundary_json);
        assert_eq!(a.suggest_json, o.suggest_json);
        assert_eq!(a.check_text, o.check_text);
        assert_eq!(a.check_json, o.check_json);
        assert_eq!(a.criteria_json, o.criteria_json);
    }
}

#[test]
fn suggestions_are_stable_when_fed_back() {
    let hints = press_hints();
    let ing = ingest_dir(&press_dir(), &hints);
    let b = Boundary::compute(&ing.model, &hints);
    let r = Resolver::new(&ing.model);
    let first = suggest(&b, &r, None);
    // Every safety output is covered, so a second pass adds nothing.
    let again = suggest(&b, &r, Some(&first));
    assert_eq!(first, again);
    // Round trip through the file format keeps the hash.
    let text = first.to_pretty_json().unwrap();
    assert_eq!(Register::parse(&text).unwrap().hash(), first.hash());
}

// --- boundary facts ---------------------------------------------------------------------------

#[test]
fn hints_confirm_runtime_groups_and_f_io() {
    let none = Hints::none();
    let ing = ingest_dir(&press_dir(), &none);
    let b = Boundary::compute(&ing.model, &none);
    assert!(!b.groups_confirmed(), "inferred groups are not confirmed");
    assert!(
        b.diagnostics
            .iter()
            .any(|d| d.code == "boundary.rtg-unconfirmed")
    );

    let hints = press_hints();
    let ing = ingest_dir(&press_dir(), &hints);
    let b = Boundary::compute(&ing.model, &hints);
    assert!(b.groups_confirmed());
    assert!(
        !b.diagnostics
            .iter()
            .any(|d| d.code == "boundary.rtg-unconfirmed")
    );
    let r = Resolver::new(&ing.model);
    let mut outs: Vec<String> = b
        .outputs()
        .map(|(s, _)| r.display_or_fmt(&lp_ir::Location::decl(s.clone(), &[])))
        .collect();
    outs.sort();
    assert_eq!(outs, ["\"door_lock\"", "\"valve_a\"", "\"valve_b\""]);
    // B contains the standard tags read by the safety program (Siemens §11.9 list).
    let b_tags: Vec<String> = b
        .b_tags()
        .map(|(k, _)| r.display_or_fmt(&k.location))
        .collect();
    assert!(b_tags.contains(&"\"mode_auto\"".to_owned()), "{b_tags:?}");
    assert!(b_tags.contains(&"\"ack_btn\"".to_owned()), "{b_tags:?}");
    let b_db: Vec<String> = b
        .b_db()
        .map(|(k, _)| r.display_or_fmt(&k.location))
        .collect();
    assert!(b_db.contains(&"\"Cell\".running".to_owned()), "{b_db:?}");
    // Standard code writing the F-DB is flagged (RC-03).
    assert!(
        b.diagnostics
            .iter()
            .any(|d| d.code == "boundary.standard-writes-safety-data")
    );
}

#[test]
fn resolver_reports_unknown_and_bad_members() {
    let ing = ingest_dir(&press_dir(), &Hints::none());
    let r = Resolver::new(&ing.model);
    assert!(r.resolve_text("valve_a").is_ok());
    assert!(r.resolve_text("\"Cell\".rec.speed").is_ok());
    assert!(matches!(
        r.resolve_text("\"nope\""),
        Err(RefError::Unknown(_))
    ));
    assert!(matches!(
        r.resolve_text("\"Cell\".speed"),
        Err(RefError::UnknownMember(_))
    ));
    assert!(matches!(
        r.resolve_text("\"Cell\" .x"),
        Err(RefError::Syntax(_))
    ));
    // Quoting is optional for identifiers; both forms give one location.
    assert_eq!(
        r.resolve_text("valve_a").unwrap().location,
        r.resolve_text("\"valve_a\"").unwrap().location
    );
}

// --- FR-022: suggestions never become criteria ------------------------------------------------

#[test]
fn unconfirmed_suggestions_never_produce_criteria() {
    let hints = press_hints();
    let ing = ingest_dir(&press_dir(), &hints);
    let b = Boundary::compute(&ing.model, &hints);
    let r = Resolver::new(&ing.model);
    let mut reg = suggest(&b, &r, None);
    assert!(!reg.safety_functions.is_empty());
    assert!(
        reg.safety_functions
            .iter()
            .all(|s| s.status == Status::Draft)
    );
    let (crit, diags) = criteria::from_register(&reg, &r);
    assert!(crit.is_empty(), "drafts gave criteria: {crit:?}");
    assert!(diags.is_empty());

    // Rejected functions do not count either.
    for sf in &mut reg.safety_functions {
        sf.status = Status::Rejected;
    }
    assert!(criteria::from_register(&reg, &r).0.is_empty());

    // Confirming one function produces criteria for that function only.
    let sf = &mut reg.safety_functions[0];
    sf.status = Status::Confirmed;
    sf.confirmed_by = Some("tester".to_owned());
    sf.confirmed_at = Some("2026-12-16".to_owned());
    let id = sf.id.clone();
    reg.validate().unwrap();
    let (crit, diags) = criteria::from_register(&reg, &r);
    assert!(diags.is_empty(), "{diags:?}");
    assert!(!crit.is_empty());
    assert!(crit.iter().all(|c| c.id == id));
    assert!(crit.iter().any(|c| c.kind == CriterionKind::SafetyOutput));
}

#[test]
fn confirmed_function_with_unresolved_ref_is_blocking() {
    let hints = press_hints();
    let ing = ingest_dir(&press_dir(), &hints);
    let r = Resolver::new(&ing.model);
    let (crit, diags) = criteria::from_register(&press_register(), &r);
    // SF-03 names "Cell".speed, which does not exist: no criteria for it, one blocking diag.
    assert!(crit.iter().all(|c| c.id == "SF-01"), "{crit:?}");
    assert!(crit.iter().any(|c| c.id == "SF-01"));
    assert_eq!(diags.len(), 1);
    assert_eq!(diags[0].code, "criteria.unresolved-ref");
    assert_eq!(diags[0].severity, Severity::Blocking);
    assert!(diags[0].message.starts_with("SF-03"));

    let b = Boundary::compute(&ing.model, &hints);
    let report = check(&press_register(), &b, &r);
    assert!(report.needs_review());
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.code == "register.orphan-safety-output"
                && f.reference.as_deref() == Some("\"door_lock\""))
    );
}

#[test]
fn boundary_criteria_cover_k2_and_k4() {
    let hints = press_hints();
    let ing = ingest_dir(&press_dir(), &hints);
    let b = Boundary::compute(&ing.model, &hints);
    let crit = criteria::from_boundary(&b);
    let kinds: Vec<CriterionKind> = crit.iter().map(|c| c.kind).collect();
    assert!(kinds.contains(&CriterionKind::SafetyDomainOutput));
    assert!(kinds.contains(&CriterionKind::StandardTagReadBySafety));
    assert!(crit.iter().all(|c| c.id == criteria::BOUNDARY_ID));
    for c in &crit {
        let mut sorted = c.locations.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted, c.locations);
    }
}

// --- strict register parsing ------------------------------------------------------------------

const MIN_SF: &str = r#"{"id":"SF-1","name":"E-stop","status":"draft"}"#;

fn reg_with(sf: &str) -> String {
    format!(r#"{{"schema":"logicproof.sf-register/1","safety_functions":[{sf}]}}"#)
}

#[test]
fn register_minimal_parses() {
    let r = Register::parse(&reg_with(MIN_SF)).unwrap();
    assert_eq!(r.safety_functions.len(), 1);
    Register::parse(r#"{"schema":"logicproof.sf-register/1"}"#).unwrap();
}

#[test]
#[allow(clippy::too_many_lines, reason = "one table of invalid register files")]
fn register_rejects_invalid_files() {
    let confirmed =
        r#"{"id":"SF-1","name":"x","status":"confirmed","confirmed_by":"a","confirmed_at":"b"}"#;
    Register::parse(&reg_with(confirmed)).unwrap();
    let bad: &[(&str, String)] = &[
        ("not json", "{".to_owned()),
        ("trailing", format!("{} x", reg_with(MIN_SF))),
        ("missing schema", r#"{"safety_functions":[]}"#.to_owned()),
        (
            "schema/2",
            r#"{"schema":"logicproof.sf-register/2"}"#.to_owned(),
        ),
        (
            "unknown top field",
            r#"{"schema":"logicproof.sf-register/1","extra":1}"#.to_owned(),
        ),
        (
            "duplicate top field",
            r#"{"schema":"logicproof.sf-register/1","schema":"logicproof.sf-register/1"}"#
                .to_owned(),
        ),
        (
            "unknown sf field",
            reg_with(r#"{"id":"SF-1","name":"x","status":"draft","plr ":"d"}"#),
        ),
        (
            "duplicate sf field",
            reg_with(r#"{"id":"SF-1","id":"SF-2","name":"x","status":"draft"}"#),
        ),
        (
            "unknown signal field",
            reg_with(r#"{"id":"SF-1","name":"x","status":"draft","inputs":[{"ref":"a","x":1}]}"#),
        ),
        (
            "bad status",
            reg_with(r#"{"id":"SF-1","name":"x","status":"Draft"}"#),
        ),
        ("missing status", reg_with(r#"{"id":"SF-1","name":"x"}"#)),
        (
            "missing name",
            reg_with(r#"{"id":"SF-1","status":"draft"}"#),
        ),
        (
            "number id",
            reg_with(r#"{"id":1,"name":"x","status":"draft"}"#),
        ),
        (
            "float plr",
            reg_with(r#"{"id":"SF-1","name":"x","plr":1.5,"status":"draft"}"#),
        ),
        (
            "bad id",
            reg_with(r#"{"id":"SF 1","name":"x","status":"draft"}"#),
        ),
        (
            "leading dash id",
            reg_with(r#"{"id":"-SF","name":"x","status":"draft"}"#),
        ),
        (
            "empty name",
            reg_with(r#"{"id":"SF-1","name":" ","status":"draft"}"#),
        ),
        (
            "control char",
            reg_with(r#"{"id":"SF-1","name":"a\u0007","status":"draft"}"#),
        ),
        (
            "duplicate ids ignoring case",
            reg_with(&format!(
                r#"{MIN_SF},{{"id":"sf-1","name":"y","status":"draft"}}"#
            )),
        ),
        (
            "confirmed without confirmed_by",
            reg_with(r#"{"id":"SF-1","name":"x","status":"confirmed","confirmed_at":"b"}"#),
        ),
        (
            "draft with confirmed_by",
            reg_with(r#"{"id":"SF-1","name":"x","status":"draft","confirmed_by":"a"}"#),
        ),
        (
            "bad ref syntax",
            reg_with(r#"{"id":"SF-1","name":"x","status":"draft","inputs":[{"ref":"a b"}]}"#),
        ),
        (
            "duplicate refs (same parsed form)",
            reg_with(
                r#"{"id":"SF-1","name":"x","status":"draft","outputs":[{"ref":"a"},{"ref":"\"a\""}]}"#,
            ),
        ),
        (
            "duplicate test ids",
            reg_with(
                r#"{"id":"SF-1","name":"x","status":"draft","tests":[{"id":"T1"},{"id":"T1"}]}"#,
            ),
        ),
        (
            "bad confidence",
            reg_with(
                r#"{"id":"SF-1","name":"x","status":"draft","suggested_by":[{"rule":"SG-01","confidence":"certain","rationale":"r"}]}"#,
            ),
        ),
    ];
    for (what, text) in bad {
        let errs = match Register::parse(text) {
            Ok(r) => panic!("{what}: accepted {r:?}"),
            Err(e) => e,
        };
        assert!(!errs.is_empty(), "{what}");
    }
}

#[test]
fn register_reports_all_row_errors() {
    // FR-020: all-or-nothing, with every row error reported.
    let text = reg_with(
        r#"{"id":"SF-1","name":" ","status":"draft"},{"id":"SF 2","name":"x","status":"confirmed"}"#,
    );
    let errs = Register::parse(&text).unwrap_err();
    assert!(errs.len() >= 3, "{errs:?}");
}

// --- hash invariance --------------------------------------------------------------------------

#[test]
fn register_hash_ignores_layout_and_order() {
    let a = r#"{"schema":"logicproof.sf-register/1","safety_functions":[
        {"id":"SF-2","name":"Door","status":"draft","outputs":[{"ref":"door_lock"}]},
        {"id":"SF-1","name":"E-stop","status":"draft","inputs":[{"ref":"estop_ch"},{"ref":"ack_btn"}],
         "outputs":[{"ref":"valve_b"},{"ref":"valve_a"}],"tests":[]}]}"#;
    let b = r#"{
      "safety_functions": [
        { "status": "draft", "outputs": [ {"ref": "\"valve_a\""}, {"ref": "\"valve_b\""} ],
          "inputs": [ {"ref": "\"ack_btn\""}, {"ref": "\"estop_ch\""} ], "name": "E-stop", "id": "SF-1",
          "description": null },
        { "outputs": [ {"ref": "\"door_lock\""} ], "name": "Door", "id": "SF-2", "status": "draft" }
      ],
      "schema": "logicproof.sf-register/1"
    }"#;
    let ha = Register::parse(a).unwrap().hash();
    assert_eq!(ha, Register::parse(b).unwrap().hash());
    let c = a.replace("\"Door\"", "\"Door lock\"");
    assert_ne!(ha, Register::parse(&c).unwrap().hash());
    let d = a.replace("\"valve_b\"", "\"valve_c\"");
    assert_ne!(ha, Register::parse(&d).unwrap().hash());
}

mod prop {
    use std::fmt::Write as _;

    use lp_safety::Register;
    use proptest::prelude::*;

    /// One safety function as `(key, json value)` pairs, in a chosen order and spacing.
    fn render(fields: &[(&str, String)], order: &[usize], ws: &str) -> String {
        let mut s = String::from("{");
        for (n, &i) in order.iter().enumerate() {
            if n > 0 {
                s.push(',');
            }
            let (k, v) = &fields[i];
            write!(s, "{ws}\"{k}\"{ws}:{ws}{v}{ws}").unwrap();
        }
        s.push('}');
        s
    }

    fn sf_fields(
        id: &str,
        name: &str,
        refs: &[String],
        quote: bool,
    ) -> Vec<(&'static str, String)> {
        let sigs: Vec<String> = refs
            .iter()
            .map(|r| {
                if quote {
                    format!(r#"{{"ref":"\"{r}\""}}"#)
                } else {
                    format!(r#"{{"ref":"{r}"}}"#)
                }
            })
            .collect();
        vec![
            ("id", format!("\"{id}\"")),
            ("name", format!("\"{name}\"")),
            ("status", "\"draft\"".to_owned()),
            ("outputs", format!("[{}]", sigs.join(","))),
            ("tests", "[]".to_owned()),
        ]
    }

    proptest! {
        #![proptest_config(ProptestConfig { cases: 64, ..ProptestConfig::default() })]

        #[test]
        fn hash_independent_of_order_whitespace_and_quoting(
            names in proptest::collection::btree_set("[a-z][a-z0-9_]{0,8}", 1..4),
            refs in proptest::collection::btree_set("[a-z][a-z0-9_]{0,8}", 1..5),
            perm in Just(vec![0usize, 1, 2, 3, 4]).prop_shuffle(),
            ws in prop_oneof![Just(""), Just(" "), Just("\n  "), Just("\t")],
            reverse in any::<bool>(),
            quote in any::<bool>(),
        ) {
            let refs: Vec<String> = refs.into_iter().collect();
            let mut rev_refs = refs.clone();
            rev_refs.reverse();
            let ids: Vec<String> = (0..names.len()).map(|i| format!("SF-{i}")).collect();
            let canonical: Vec<String> = ids
                .iter()
                .zip(&names)
                .map(|(id, n)| render(&sf_fields(id, n, &refs, false), &[0, 1, 2, 3, 4], ""))
                .collect();
            let mut shuffled: Vec<String> = ids
                .iter()
                .zip(&names)
                .map(|(id, n)| {
                    let r = if reverse { &rev_refs } else { &refs };
                    render(&sf_fields(id, n, r, quote), &perm, ws)
                })
                .collect();
            if reverse {
                shuffled.reverse();
            }
            let a = format!(
                r#"{{"schema":"logicproof.sf-register/1","safety_functions":[{}]}}"#,
                canonical.join(",")
            );
            let b = format!(
                "{{{ws}\"safety_functions\"{ws}:{ws}[{}]{ws},{ws}\"schema\":\"logicproof.sf-register/1\"{ws}}}",
                shuffled.join(&format!(",{ws}"))
            );
            let ha = Register::parse(&a).unwrap().hash();
            let hb = Register::parse(&b).unwrap().hash();
            prop_assert_eq!(ha, hb);
        }
    }
}

// --- strict hints parsing ---------------------------------------------------------------------

#[test]
fn press_hints_parse_and_reject_unknown_fields() {
    let h = press_hints();
    assert_eq!(h.model_hints().runtime_groups.len(), 1);
    let bad = data("press-hints.json").replacen('{', r#"{"unexpected":true,"#, 1);
    assert!(Hints::parse(&bad).is_err());
}

#[test]
fn hints_change_the_project_hash() {
    let none = ingest_dir(&press_dir(), &Hints::none());
    let with = ingest_dir(&press_dir(), &press_hints());
    assert_ne!(none.project_sem().unwrap(), with.project_sem().unwrap());
    let again = ingest_dir(&press_dir(), &press_hints());
    assert_eq!(with.project_sem().unwrap(), again.project_sem().unwrap());
}
