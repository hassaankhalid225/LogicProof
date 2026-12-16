//! Milestone M3 check on public, permissively licensed L5X files that are **not** in this
//! repository (`M3_VERIFICATION.md`).
//!
//! `tests/public_samples.json` lists, per source repository, the pinned commit, the licence and
//! every file's SHA-256, and the hand-checked rungs (`checks`: expected op lines of
//! `lp_lower::dump` without `@line:col`, as `logicproof ir --dump`).
//!
//! `manifest_is_well_formed` always runs and needs no files. `public_samples_coverage` is
//! `#[ignore]`d and runs only when `LP_PUBLIC_SAMPLES_DIR` names a directory that holds one
//! checkout per source (`<dir>/<source id>/<path>`), for example made by
//! `python3 -I crates/lp-l5x/tests/fetch_public_samples.py <dir>`. No network access here; the
//! files are only parsed.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::cast_precision_loss,
    reason = "integration tests: helpers fail the test on unexpected input; coverage report"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use lp_ir::Severity;
use serde_json::Value;

/// Licences accepted for public samples (OSI, permissive).
const LICENCES: &[&str] = &[
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "0BSD",
    "ISC",
];

/// M3 target: share of in-scope files read without a blocking diagnostic.
const TARGET: f64 = 0.90;

fn manifest() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/public_samples.json");
    serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
}

fn str_of<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key)
        .and_then(Value::as_str)
        .unwrap_or_else(|| panic!("missing string field {key:?} in {v}"))
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or_else(
        || panic!("missing array field {key:?} in {v}"),
        Vec::as_slice,
    )
}

fn is_hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

#[test]
fn manifest_is_well_formed() {
    let m = manifest();
    assert_eq!(str_of(&m, "schema"), "lp-public-samples/1");
    let mut ids = Vec::new();
    let mut files = 0;
    for s in list(&m, "sources") {
        let id = str_of(s, "id");
        ids.push(id.to_owned());
        assert!(
            str_of(s, "repository").starts_with("https://github.com/"),
            "{id}"
        );
        assert!(is_hex(str_of(s, "commit"), 40), "{id}: commit");
        assert!(LICENCES.contains(&str_of(s, "license")), "{id}: licence");
        assert!(!str_of(s, "license_file").is_empty(), "{id}: licence file");
        for f in list(s, "files") {
            assert!(is_hex(str_of(f, "sha256"), 64), "{id}: sha256");
            let p = str_of(f, "path");
            assert!(!p.starts_with('/') && !p.contains(".."), "{id}: path {p}");
            files += 1;
        }
    }
    let mut sorted = ids.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(sorted.len(), ids.len(), "duplicate source id");
    assert!(files > 0);
    for c in list(&m, "checks") {
        assert!(ids.iter().any(|i| i == str_of(c, "source")), "check source");
        assert!(!list(c, "expected").is_empty());
    }
}

#[allow(
    clippy::disallowed_methods,
    reason = "developer check: the sample directory is named by the environment"
)]
fn samples_dir() -> Option<PathBuf> {
    std::env::var_os("LP_PUBLIC_SAMPLES_DIR").map(PathBuf::from)
}

/// The op lines (without `@line:col`) of network `n` of unit `sik` in a dump.
fn network_ops(dump: &str, sik: &str, n: u64) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_unit = false;
    let mut inside = false;
    for line in dump.lines() {
        if let Some(rest) = line.strip_prefix("unit ") {
            in_unit = rest.ends_with(&format!("({sik})"));
            inside = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("  network ") {
            inside = in_unit && rest.split(' ').next() == Some(n.to_string().as_str());
            continue;
        }
        if inside && line.starts_with("    op") {
            let l = line.trim();
            out.push(l.rsplit_once(" @").map_or(l, |(a, _)| a).to_owned());
        }
    }
    out
}

#[derive(Default)]
struct Tally {
    files: usize,
    out_of_scope: usize,
    in_scope: usize,
    clean: usize,
    hostile_rejected: usize,
    blocking_codes: BTreeMap<String, usize>,
    warning_codes: BTreeMap<String, usize>,
    rungs: u64,
    rungs_opaque: u64,
    st: u64,
    st_blocking: u64,
}

#[test]
#[ignore = "needs LP_PUBLIC_SAMPLES_DIR with the fetched public samples"]
#[allow(
    clippy::too_many_lines,
    reason = "one pass over the manifest with its report"
)]
fn public_samples_coverage() {
    let Some(dir) = samples_dir() else {
        println!("LP_PUBLIC_SAMPLES_DIR not set: nothing checked");
        return;
    };
    let m = manifest();
    let mut t = Tally::default();
    let mut dumps: BTreeMap<(String, String), String> = BTreeMap::new();
    let checked: Vec<(String, String)> = list(&m, "checks")
        .iter()
        .map(|c| (str_of(c, "source").to_owned(), str_of(c, "path").to_owned()))
        .collect();
    for s in list(&m, "sources") {
        let id = str_of(s, "id");
        for f in list(s, "files") {
            let path = str_of(f, "path");
            let bytes = std::fs::read(dir.join(id).join(path))
                .unwrap_or_else(|e| panic!("{id}/{path}: {e}"));
            assert_eq!(
                lp_canon::sha256(&bytes).to_hex(),
                str_of(f, "sha256"),
                "{id}/{path}: sha256"
            );
            t.files += 1;
            let expect_rejected = f.get("expect").and_then(Value::as_str) == Some("rejected");
            if !lp_l5x::looks_like_l5x(&bytes) && !expect_rejected {
                t.out_of_scope += 1;
                println!("out-of-scope {id}/{path}");
                continue;
            }
            t.in_scope += 1;
            let r = lp_l5x::read_default(&bytes, path);
            t.rungs += u64::from(r.stats.rungs);
            t.rungs_opaque += u64::from(r.stats.rungs_opaque);
            t.st += u64::from(r.stats.st_routines);
            t.st_blocking += u64::from(r.stats.st_blocking);
            let mut blocking: Vec<String> = Vec::new();
            for d in r.lowered.all_diagnostics() {
                match d.severity {
                    Severity::Blocking => blocking.push(d.code.clone()),
                    Severity::Warning => {
                        *t.warning_codes.entry(d.code.clone()).or_default() += 1;
                    }
                    Severity::Info => {}
                }
            }
            blocking.sort();
            blocking.dedup();
            if expect_rejected {
                // Hostile test files: must be rejected, never read.
                assert!(
                    blocking
                        .iter()
                        .any(|c| c == "l5x.xml-rejected" || c == "l5x.not-l5x"),
                    "{id}/{path}: hostile file not rejected: {blocking:?}"
                );
                assert!(
                    r.lowered.units.is_empty(),
                    "{id}/{path}: units from a hostile file"
                );
                t.hostile_rejected += 1;
                continue;
            }
            if blocking.is_empty() {
                t.clean += 1;
            } else {
                println!("blocking {id}/{path}: {}", blocking.join(","));
                for c in blocking {
                    *t.blocking_codes.entry(c).or_default() += 1;
                }
            }
            let key = (id.to_owned(), path.to_owned());
            if checked.contains(&key) {
                dumps.insert(key, lp_lower::dump::file(&r.lowered));
            }
        }
    }
    let benign = t.in_scope - t.hostile_rejected;
    let share_benign = t.clean as f64 / benign.max(1) as f64;
    println!(
        "files {} | out of scope (not RSLogix5000Content) {} | hostile, rejected as expected {} \
         | in scope {} | read without blocking diagnostics {} ({:.1}%)",
        t.files,
        t.out_of_scope,
        t.hostile_rejected,
        benign,
        t.clean,
        share_benign * 100.0
    );
    println!(
        "rungs {} opaque {}; ST routines {} with blocking {}",
        t.rungs, t.rungs_opaque, t.st, t.st_blocking
    );
    println!("blocking codes (files): {:?}", t.blocking_codes);
    println!("warning codes (count): {:?}", t.warning_codes);

    let mut failed = Vec::new();
    for c in list(&m, "checks") {
        let key = (str_of(c, "source").to_owned(), str_of(c, "path").to_owned());
        let dump = dumps.get(&key).unwrap();
        let unit = str_of(c, "unit");
        let n = c.get("network").and_then(Value::as_u64).unwrap();
        let got = network_ops(dump, unit, n);
        let want: Vec<String> = list(c, "expected")
            .iter()
            .map(|v| v.as_str().unwrap().to_owned())
            .collect();
        if got != want {
            failed.push(format!(
                "{} {unit} network {n}:\n  got  {got:#?}\n  want {want:#?}",
                str_of(c, "id")
            ));
        }
    }
    assert!(
        failed.is_empty(),
        "hand-checked rungs differ:\n{}",
        failed.join("\n")
    );
    assert!(
        share_benign >= TARGET,
        "coverage {share_benign:.3} below the M3 target {TARGET}"
    );
}
