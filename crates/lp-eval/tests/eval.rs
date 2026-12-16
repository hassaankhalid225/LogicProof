//! M5 evaluation harness tests (see `crates/lp-eval/RESULTS.md`).
//!
//! - `ci_subset` (normal CI): one open mutation per (project, operator, placement), every pair
//!   run twice through the `logicproof` CLI. Fails on CLI errors, non-determinism, noise
//!   failures, base-sanity failures, recall below 95 %, and on any miss or false positive that
//!   is not in the known lists below (a ratchet: the lists only shrink).
//! - `full_open` (`#[ignore]`): every open (non-hold-out) mutation.
//! - `holdout` (`#[ignore]`): the hold-out mutations; run once, at the end of an evaluation
//!   round, never while changing the corpus or the analysis.
//! - `generation_is_deterministic`, `corpus_files_are_committed`: generator checks.
//!
//! Reports are written to `target/lp-eval/<set>.md` and `target/lp-eval/<set>/mutations.tsv`.

// The report is the product of these tests; helpers outside #[test] fns may panic.
#![allow(clippy::print_stdout, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Known misses of the CI subset (`<mutation>/<SF>`). Empty: every seeded safety-relevant
/// change of the subset is flagged.
const KNOWN_MISSES: &[&str] = &[];

/// Known false positives of the CI subset (`<mutation>/<SF>`), each explained in RESULTS.md.
const KNOWN_FP: &[&str] = &[
    // Finding F-1: change of the F-runtime group attribute seeds every SF of the group.
    "RC-MO10-N07-target/SF-02",
    "PK-MO10-F02-type/SF-02",
    // Finding F-2: blocks that are never called are analysed as if they ran.
    "PK-MO01-V01-neg2/SF-01",
    "PK-MO02-V01-swap1/SF-01",
    "PK-MO03-V01-drop2/SF-01",
    "PK-MO06-V04-pt/SF-01",
    "PK-MO07-V05-sr/SF-01",
    "PK-MO08-V01-bypass/SF-01",
    "PK-MO11-V01-latch/SF-01",
    "PR-MO01-R01-negrhs/SF-02",
    "PR-MO05-R01-const0/SF-02",
    "PR-MO08-R01-bypass/SF-02",
    "PR-MO18-R01-dneg/SF-02",
];

fn check(r: &lp_eval::SetReport, known_misses: &[&str], known_fp: &[&str]) {
    println!("{}", r.markdown);
    assert!(
        r.errors.is_empty(),
        "CLI errors or sanity failures: {:?}",
        r.errors
    );
    assert!(
        r.nondeterministic.is_empty(),
        "non-deterministic pairs: {:?}",
        r.nondeterministic
    );
    assert!(
        r.noise_failures.is_empty(),
        "noise mutations with changes: {:?}",
        r.noise_failures
    );
    let (pairs, hits) = r.recall;
    assert!(pairs > 0, "no safety-relevant pairs");
    assert!(hits * 100 >= pairs * 95, "recall {hits}/{pairs} below 95 %");
    let km: BTreeSet<&str> = known_misses.iter().copied().collect();
    let new_misses: Vec<&String> = r
        .misses
        .iter()
        .filter(|m| !km.contains(m.as_str()))
        .collect();
    assert!(new_misses.is_empty(), "new misses: {new_misses:?}");
    let kf: BTreeSet<&str> = known_fp.iter().copied().collect();
    let new_fp: Vec<&String> = r
        .false_positives
        .iter()
        .filter(|m| !kf.contains(m.as_str()))
        .collect();
    assert!(new_fp.is_empty(), "new false positives: {new_fp:?}");
    let gone: Vec<&&str> = known_fp
        .iter()
        .filter(|k| !r.false_positives.iter().any(|f| f == *k))
        .collect();
    if !gone.is_empty() {
        println!("known false positives no longer reported (shrink KNOWN_FP): {gone:?}");
    }
}

#[test]
fn ci_subset() {
    let r = lp_eval::run_set(lp_eval::Set::Ci);
    check(&r, KNOWN_MISSES, KNOWN_FP);
}

/// Full open set. Misses and false positives are reported (RESULTS.md), not asserted.
#[test]
#[ignore = "full evaluation run (several minutes); see RESULTS.md"]
fn full_open() {
    let r = lp_eval::run_set(lp_eval::Set::Open);
    let fp: Vec<&str> = r.false_positives.iter().map(String::as_str).collect();
    let miss: Vec<&str> = r.misses.iter().map(String::as_str).collect();
    check(&r, &miss, &fp);
}

/// Hold-out set: run once at the end of an evaluation round only.
#[test]
#[ignore = "hold-out set: run once at the end of an evaluation round"]
fn holdout() {
    let r = lp_eval::run_set(lp_eval::Set::Holdout);
    println!("{}", r.markdown);
    assert!(r.errors.is_empty(), "CLI errors: {:?}", r.errors);
    assert!(
        r.nondeterministic.is_empty(),
        "non-deterministic pairs: {:?}",
        r.nondeterministic
    );
}

#[test]
fn generation_is_deterministic() {
    let a = lp_eval::generation_fingerprint();
    let b = lp_eval::generation_fingerprint();
    assert!(a.0 > 600, "only {} mutations", a.0);
    assert_eq!(a, b);
}

fn walk(dir: &Path, base: &Path, out: &mut BTreeSet<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd {
        let p = e.expect("entry").path();
        if p.is_dir() {
            walk(&p, base, out);
        } else {
            let rel = p
                .strip_prefix(base)
                .expect("prefix")
                .to_string_lossy()
                .replace('\\', "/");
            out.insert(rel);
        }
    }
}

/// The committed corpus under `crates/lp-eval/corpus/` equals what the generator renders.
/// Re-bless with `LP_EVAL_BLESS=1 cargo test -p lp-eval --test eval corpus_files_are_committed`.
#[test]
fn corpus_files_are_committed() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let files = lp_eval::corpus_files();
    if std::env::var_os("LP_EVAL_BLESS").is_some() {
        if dir.exists() {
            std::fs::remove_dir_all(&dir).expect("clean corpus dir");
        }
        for (path, text) in &files {
            let p = dir.join(path);
            std::fs::create_dir_all(p.parent().expect("parent")).expect("mkdir");
            std::fs::write(&p, text).expect("write");
        }
    }
    let mut on_disk = BTreeSet::new();
    walk(&dir, &dir, &mut on_disk);
    let expected: BTreeSet<String> = files.iter().map(|(p, _)| p.clone()).collect();
    assert_eq!(
        on_disk, expected,
        "corpus file list differs; re-bless with LP_EVAL_BLESS=1"
    );
    for (path, text) in &files {
        let got = std::fs::read_to_string(dir.join(path)).expect("read");
        assert!(
            got == *text,
            "{path} differs from the generator; re-bless with LP_EVAL_BLESS=1"
        );
    }
}
