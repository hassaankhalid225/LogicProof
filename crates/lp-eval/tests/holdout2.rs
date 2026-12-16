//! `holdout2`: fresh blind hold-out by a second independent evaluator (see
//! `crates/lp-eval/RESULTS_HOLDOUT2.md`).
//!
//! - `holdout2` (`#[ignore]`): run once, after the corpus is frozen; every pair twice.
//! - `holdout2_parse_check` (`#[ignore]`): input check before freezing (parse/link diagnostics
//!   only, never diff or impact).
//! - `holdout2_generation_is_deterministic`, `holdout2_corpus_is_committed`: generator checks.
//!
//! Reports: `target/lp-eval/holdout2.md`, `target/lp-eval/holdout2/pairs.tsv`.

#![allow(clippy::print_stdout, clippy::expect_used)]

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

#[test]
#[ignore = "hold-out set: run once at the end of an evaluation round"]
fn holdout2() {
    let r = lp_eval::run_holdout2();
    println!("{}", r.markdown);
    assert!(r.errors.is_empty(), "CLI errors: {:?}", r.errors);
    assert!(
        r.nondeterministic.is_empty(),
        "non-deterministic pairs: {:?}",
        r.nondeterministic
    );
}

#[test]
#[ignore = "input check before freezing the hold-out"]
fn holdout2_parse_check() {
    let p = lp_eval::holdout2_parse_check();
    for x in &p {
        println!("{x}");
    }
}

#[test]
fn holdout2_generation_is_deterministic() {
    let a = lp_eval::holdout2_fingerprint();
    let b = lp_eval::holdout2_fingerprint();
    println!("{a:?}");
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

/// The committed `corpus-holdout2/` equals what the generator renders (the frozen hold-out).
/// Re-bless only with a reason: `LP_EVAL_BLESS_H2=1 cargo test -p lp-eval --test holdout2`.
#[test]
fn holdout2_corpus_is_committed() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus-holdout2");
    let files = lp_eval::holdout2_files();
    if std::env::var_os("LP_EVAL_BLESS_H2").is_some() {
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
    assert_eq!(on_disk, expected, "holdout2 file list differs");
    for (path, text) in &files {
        let got = std::fs::read(dir.join(path)).expect("read");
        assert!(got == text.as_bytes(), "{path} differs from the generator");
    }
}
