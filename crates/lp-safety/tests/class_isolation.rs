//! Class isolation (`CL-01`..`CL-10`, `DESIGN_NOTES.md` SB-13..SB-15) on SYNTHETIC L5X
//! fixtures: `crates/lp-l5x/tests/fixtures/isolation` (every rule) and `.../cell` (CL-03).
//!
//! Golden outputs live in `tests/golden/`; set `LP_SAFETY_BLESS=1` to rewrite them after review.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use lp_canon::to_canonical_string;
use lp_intake::{FsSource, IngestOptions, Ingested, MemSource, ingest};
use lp_ir::{SafetyClass, Severity};
use lp_safety::boundary::ClassFinding;
use lp_safety::class::{AliasBase, ClassRule};
use lp_safety::{Boundary, Hints, Register, Resolver, check, criteria};

fn here() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn fixture(name: &str) -> PathBuf {
    here().join("../lp-l5x/tests/fixtures").join(name)
}

#[allow(clippy::disallowed_methods, reason = "test-only bless switch")]
fn bless() -> bool {
    std::env::var_os("LP_SAFETY_BLESS").is_some()
}

fn golden(name: &str, actual: &str) {
    let path = here().join("tests/golden").join(name);
    if bless() {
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

fn ingest_dir(dir: &Path) -> Ingested {
    let ing = ingest(&FsSource::new(dir).unwrap(), &IngestOptions::default());
    assert!(
        !ing.has_blocking(),
        "{:#?}",
        ing.all_diagnostics().collect::<Vec<_>>()
    );
    ing
}

fn register() -> Register {
    Register::parse(
        &std::fs::read_to_string(here().join("tests/data/isolation-register.json")).unwrap(),
    )
    .unwrap()
}

fn rules(b: &Boundary) -> BTreeSet<&'static str> {
    b.class_findings.iter().map(|f| f.rule.id()).collect()
}

fn find<'a>(
    b: &'a Boundary,
    r: &Resolver<'_>,
    rule: ClassRule,
    subject: &str,
) -> Vec<&'a ClassFinding> {
    b.class_findings
        .iter()
        .filter(|f| f.rule == rule && f.subject(r) == subject)
        .collect()
}

#[test]
fn isolation_golden() {
    let ing = ingest_dir(&fixture("isolation"));
    let b = Boundary::compute(&ing.model, &Hints::none());
    let r = Resolver::new(&ing.model);
    golden("isolation.boundary.txt", &b.text(&r));
    golden(
        "isolation.boundary.json",
        &to_canonical_string(&b.to_value(&r)),
    );
    let report = check(&register(), &b, &r);
    golden("isolation.check.txt", &report.text());
    assert!(report.needs_review());
}

#[test]
fn every_rule_fires_on_the_fixtures() {
    let ing = ingest_dir(&fixture("isolation"));
    let b = Boundary::compute(&ing.model, &Hints::none());
    let r = Resolver::new(&ing.model);
    let expected: BTreeSet<&str> = [
        "CL-01", "CL-02", "CL-04", "CL-05", "CL-06", "CL-07", "CL-08", "CL-09",
    ]
    .into();
    assert_eq!(rules(&b), expected);
    let report = check(&register(), &b, &r);
    let cl10: Vec<_> = report
        .findings
        .iter()
        .filter(|f| f.rule.as_deref() == Some("CL-10"))
        .collect();
    assert_eq!(cl10.len(), 1, "{:#?}", report.findings);
    // A confirmed function naming an alias fails closed in the check.
    assert_eq!(cl10[0].severity, Severity::Blocking);
    assert_eq!(cl10[0].reference.as_deref(), Some("\"Door_Closed\""));
    // Every class finding reaches the check report with its rule id.
    let in_check: BTreeSet<&str> = report
        .findings
        .iter()
        .filter_map(|f| f.rule.as_deref())
        .collect();
    assert!(expected.is_subset(&in_check), "{in_check:?}");

    // CL-03 needs code that may write anything: the cell fixture's protected, SFC and
    // source-protected AOI units.
    let ing = ingest_dir(&fixture("cell"));
    let b = Boundary::compute(&ing.model, &Hints::none());
    let r = Resolver::new(&ing.model);
    let cl03: BTreeSet<String> = b
        .class_findings
        .iter()
        .filter(|f| f.rule == ClassRule::StandardMayWriteSafetyTag)
        .map(|f| f.subject(&r))
        .collect();
    assert_eq!(
        cl03,
        ["Secret", "Seq", "VendorBlock"]
            .into_iter()
            .map(str::to_owned)
            .collect()
    );
    assert!(
        b.diagnostics
            .iter()
            .any(|d| d.code == "boundary.standard-may-write-safety-tag")
    );
}

#[test]
fn evidence_names_unit_statement_classes_and_alias_chain() {
    let ing = ingest_dir(&fixture("isolation"));
    let b = Boundary::compute(&ing.model, &Hints::none());
    let r = Resolver::new(&ing.model);

    // A chain of two aliases ending at a safety module input point.
    let f = find(
        &b,
        &r,
        ClassRule::StandardWritesSafetyIo,
        "\"SafeIO:SI\".Pt00Data",
    );
    assert_eq!(f.len(), 1);
    let f = f[0];
    assert_eq!(
        f.alias_chain,
        ["Door_Ch2", "Door_Closed", "SafeIO:SI.Pt00Data"]
    );
    assert_eq!(f.statement.as_deref(), Some("rung 2"));
    assert_eq!(f.unit_class, Some(SafetyClass::Standard));
    assert_eq!(f.tag_class, Some(SafetyClass::Safety));
    assert_eq!(
        f.at.as_ref().unwrap().unit.as_str(),
        "dev:cpu0/prog:mainprogram/routine:mainroutine"
    );

    // A member alias and a program-scope alias.
    let f = find(
        &b,
        &r,
        ClassRule::StandardWritesSafetyTag,
        "\"Safe_Cmd\".Run",
    );
    assert_eq!(f[0].alias_chain, ["Safe_Run", "Safe_Cmd.Run"]);
    let f = find(
        &b,
        &r,
        ClassRule::StandardWritesSafetyTag,
        "\"Safe_Cmd\".Stop",
    );
    assert_eq!(f[0].alias_chain, ["P_Stop", "Safe_Cmd.Stop"]);

    // A direct write in ST: the statement is the ST line.
    let st: Vec<_> = find(&b, &r, ClassRule::StandardWritesSafetyTag, "\"SF_Enable\"")
        .into_iter()
        .filter_map(|f| f.statement.clone())
        .collect();
    assert_eq!(st, ["line 2", "rung 0"]);

    // Safety code: a standard write and a direct standard read.
    let f = find(&b, &r, ClassRule::SafetyWritesStandardTag, "\"Std_Out\"");
    assert_eq!(f[0].unit_class, Some(SafetyClass::Safety));
    let f = find(&b, &r, ClassRule::SafetyReadsStandardTag, "\"Mode\"");
    assert_eq!(
        f.len(),
        1,
        "actuals passed by standard code are not safety reads"
    );

    // A safety AOI called from standard code, with its instance.
    let f = find(&b, &r, ClassRule::SafetyAoiInStandardCode, "TwoOfTwo");
    assert_eq!(f[0].detail.as_deref(), Some("instance \"TwoOfTwo_X\""));
}

#[test]
fn aliases_are_classified_by_their_ultimate_base() {
    let ing = ingest_dir(&fixture("isolation"));
    let b = Boundary::compute(&ing.model, &Hints::none());
    let by_name = |n: &str| {
        b.aliases
            .values()
            .find(|a| a.name == n)
            .unwrap_or_else(|| panic!("no alias {n}"))
    };
    let chain = by_name("Door_Ch2");
    assert!(matches!(&chain.base, AliasBase::Resolved { sik, path }
            if sik.as_str() == "dev:cpu0/tag:safeio%3Asi" && path == &["pt00data"]));
    assert_eq!(chain.class(), SafetyClass::Safety);
    // Declared standard, base safety: classified by the base, and flagged.
    let view = by_name("Std_View");
    assert_eq!(view.declared_class, SafetyClass::Standard);
    assert_eq!(view.class(), SafetyClass::Safety);
    // Program-scope alias (class inherited from its standard program).
    let p = by_name("P_Stop");
    assert_eq!(p.declared_class, SafetyClass::Standard);
    assert_eq!(p.class(), SafetyClass::Safety);
    // Cycles and missing bases: unknown, flagged.
    assert_eq!(by_name("Loop_A").base, AliasBase::Cycle);
    assert_eq!(by_name("Loop_A").class(), SafetyClass::Unknown);
    assert_eq!(
        by_name("Ghost").base,
        AliasBase::NotFound("Missing_Tag".to_owned())
    );
    let r = Resolver::new(&ing.model);
    for alias in ["\"Loop_A\"", "\"Loop_B\"", "\"Ghost\""] {
        assert!(
            !find(&b, &r, ClassRule::AliasUnresolved, alias).is_empty(),
            "{alias}"
        );
    }
    // The write through the cycle and the use of the missing base are flagged where they are.
    assert!(
        find(&b, &r, ClassRule::AliasUnresolved, "\"Loop_A\"")
            .iter()
            .any(|f| f.statement.as_deref() == Some("rung 6"))
    );
    assert!(
        find(&b, &r, ClassRule::AliasUnresolved, "\"Ghost\"")
            .iter()
            .any(|f| f.statement.as_deref() == Some("rung 9"))
    );
}

#[test]
fn class_findings_are_deterministic_and_never_criteria() {
    let dir = fixture("isolation");
    let a = ingest_dir(&dir);
    let mut mem = MemSource::new();
    mem.file(
        "Isolation.L5X",
        std::fs::read(dir.join("Isolation.L5X")).unwrap(),
    );
    let m = ingest(&mem, &IngestOptions::default());
    let ba = Boundary::compute(&a.model, &Hints::none());
    let bm = Boundary::compute(&m.model, &Hints::none());
    let ra = Resolver::new(&a.model);
    let rm = Resolver::new(&m.model);
    assert_eq!(ba.text(&ra), bm.text(&rm));
    assert_eq!(
        to_canonical_string(&ba.to_value(&ra)),
        to_canonical_string(&Boundary::compute(&a.model, &Hints::none()).to_value(&ra))
    );
    // AL-11: class findings and aliases are flags; slicing criteria do not depend on them.
    let mut stripped = ba.clone();
    stripped.class_findings.clear();
    stripped.aliases.clear();
    assert_eq!(
        criteria::from_boundary(&ba),
        criteria::from_boundary(&stripped)
    );
}

#[test]
fn siemens_projects_get_no_class_findings() {
    let ing = ingest_dir(&here().join("tests/projects/press"));
    let b = Boundary::compute(&ing.model, &Hints::none());
    assert!(b.class_findings.is_empty());
    assert!(b.aliases.is_empty());
}
