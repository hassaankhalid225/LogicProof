//! Property tests over the self-authored `plant` project (`ANALYSIS_SPEC.md` D-06, FR-008):
//!
//! - linking the files in any order, or after folder renames that keep the order of the
//!   normalised paths, gives the same `project.sem`;
//! - a change in one file changes only the `unit.sem` of that file's units, plus `project.sem`
//!   and the snapshot id.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeMap;
use std::path::Path;

use lp_intake::{Entry, IngestOptions, Ingested, MemSource, ingest, link_entries, walk};
use lp_ir::Sik;
use lp_model::ProjectModel;
use proptest::prelude::*;

fn plant_files() -> Vec<(String, Vec<u8>)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/projects/plant");
    let mut out = Vec::new();
    let mut stack = vec![(dir, String::new())];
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
                out.push((rel, std::fs::read(e.path()).unwrap()));
            }
        }
    }
    out.sort();
    out
}

fn source(files: &[(String, Vec<u8>)]) -> MemSource {
    let mut m = MemSource::new();
    for (p, b) in files {
        m.file(p, b.clone());
    }
    m
}

fn unit_sems(p: &Ingested) -> BTreeMap<Sik, String> {
    p.units()
        .iter()
        .map(|(s, u)| (s.clone(), u.sem_hash().unwrap().to_hex()))
        .collect()
}

#[test]
fn baseline_is_clean() {
    let p = ingest(&source(&plant_files()), &IngestOptions::default());
    assert!(!p.has_blocking());
    assert!(p.units().len() >= 10);
}

/// Renames every top-level directory by appending `suffix` and puts everything under
/// `prefix/`; returns `None` if that changes the order of the paths.
fn renamed(
    files: &[(String, Vec<u8>)],
    prefix: &str,
    suffix: &str,
) -> Option<Vec<(String, Vec<u8>)>> {
    let out: Vec<(String, Vec<u8>)> = files
        .iter()
        .map(|(p, b)| {
            let p = match p.split_once('/') {
                Some((top, rest)) => format!("{prefix}/{top}{suffix}/{rest}"),
                None => format!("{prefix}/{p}"),
            };
            (p, b.clone())
        })
        .collect();
    let mut sorted = out.clone();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut orig = files.to_vec();
    orig.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let same_order = sorted
        .iter()
        .zip(&orig)
        .all(|(a, b)| a.1 == b.1 && renamed_from(&a.0, &b.0, prefix, suffix));
    same_order.then_some(out)
}

fn renamed_from(new: &str, old: &str, prefix: &str, suffix: &str) -> bool {
    let expect = match old.split_once('/') {
        Some((top, rest)) => format!("{prefix}/{top}{suffix}/{rest}"),
        None => format!("{prefix}/{old}"),
    };
    new == expect
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 12, ..ProptestConfig::default() })]

    #[test]
    fn link_order_does_not_change_project_sem(perm in Just(()).prop_perturb(|(), mut rng| {
        let n = plant_files().len();
        let mut idx: Vec<usize> = (0..n).collect();
        for i in (1..n).rev() {
            let j = usize::try_from(rng.next_u64() % (i as u64 + 1)).unwrap();
            idx.swap(i, j);
        }
        idx
    })) {
        let files = plant_files();
        let inv = walk(&source(&files), lp_intake::IntakeLimits::DEFAULT);
        let read: Vec<&Entry> = inv.read().collect();
        let options = IngestOptions::default();
        let sorted = link_entries(&read, &BTreeMap::new(), &options);
        let shuffled: Vec<&Entry> = perm.iter().filter_map(|i| read.get(*i).copied()).collect();
        prop_assume!(shuffled.len() == read.len());
        let other = link_entries(&shuffled, &BTreeMap::new(), &options);
        let a = ProjectModel::build(&sorted, &options.hints).project.sem_hash().unwrap();
        let b = ProjectModel::build(&other, &options.hints).project.sem_hash().unwrap();
        prop_assert_eq!(a, b);
        // Moving the units into the model (LM-21) builds the same model as copying them,
        // and keeps the rest of the link result.
        let (owned, info) = ProjectModel::build_owned(other.clone(), &options.hints);
        prop_assert_eq!(&owned, &ProjectModel::build(&other, &options.hints));
        prop_assert_eq!(&info.files, &other.files);
        prop_assert_eq!(&info.definitions, &other.definitions);
        prop_assert_eq!(&info.diagnostics, &other.diagnostics);
        prop_assert_eq!(&info.scope, &other.scope);
        prop_assert_eq!(&info.tasks, &other.tasks);
        prop_assert_eq!((info.passes, info.converged), (other.passes, other.converged));
    }

    #[test]
    fn order_preserving_renames_keep_project_sem(prefix in "[a-z]{1,6}", suffix in "[0-9]{0,3}") {
        let files = plant_files();
        let base = ingest(&source(&files), &IngestOptions::default());
        let Some(moved) = renamed(&files, &prefix, &suffix) else {
            return Err(TestCaseError::reject("order changed"));
        };
        let p = ingest(&source(&moved), &IngestOptions::default());
        prop_assert_eq!(base.project_sem(), p.project_sem());
        prop_assert_eq!(unit_sems(&base), unit_sems(&p));
        prop_assert_ne!(base.inventory.snapshot_id, p.inventory.snapshot_id);
    }
}

fn changed(path: &str, from: &str, to: &str) -> (Ingested, Ingested) {
    let files = plant_files();
    let mut other = files.clone();
    let f = other.iter_mut().find(|(p, _)| p == path).unwrap();
    let text = String::from_utf8(f.1.clone()).unwrap();
    assert!(text.contains(from), "{path}: {from}");
    f.1 = text.replace(from, to).into_bytes();
    (
        ingest(&source(&files), &IngestOptions::default()),
        ingest(&source(&other), &IngestOptions::default()),
    )
}

fn assert_only(a: &Ingested, b: &Ingested, units: &[&str]) {
    let (sa, sb) = (unit_sems(a), unit_sems(b));
    assert_eq!(sa.keys().collect::<Vec<_>>(), sb.keys().collect::<Vec<_>>());
    let diff: Vec<&str> = sa
        .iter()
        .filter(|(k, v)| sb.get(*k) != Some(*v))
        .map(|(k, _)| k.as_str())
        .collect();
    let expect: Vec<String> = units
        .iter()
        .map(|u| {
            Sik::siemens_unit(&Sik::device("cpu0"), "", u)
                .as_str()
                .to_owned()
        })
        .collect();
    assert_eq!(diff, expect);
    assert_ne!(a.project_sem(), b.project_sem());
    assert_ne!(a.inventory.snapshot_id, b.inventory.snapshot_id);
}

#[test]
fn a_change_in_one_file_changes_only_its_units() {
    let (a, b) = changed("blocks/Scale.scl", "#x * 2", "#x * 3");
    assert_only(&a, &b, &["Scale"]);
    let (a, b) = changed("safety/SafetyMain.s7dcl", "#Enable AND", "#Enable OR");
    assert_only(&a, &b, &["SafetyMain"]);
    let (a, b) = changed("obs/Main.xml", "ProgramCycle", "Startup");
    assert_only(&a, &b, &["Main"]);
    // Presentation-only changes (comments, .s7res texts) change no hash but the snapshot id.
    let (a, b) = changed("blocks/Motor.scl", "VERSION : 0.1", "VERSION : 0.1 // c");
    assert_eq!(a.project_sem(), b.project_sem());
    assert_ne!(a.inventory.snapshot_id, b.inventory.snapshot_id);
    let (a, b) = changed("safety/SafetyMain.s7res", "Emergency stop", "E-stop");
    assert_eq!(a.project_sem(), b.project_sem());
    assert_eq!(unit_sems(&a), unit_sems(&b));
}
