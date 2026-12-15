//! Golden tests: every self-authored fixture in `tests/fixtures/` (synthetic; no vendor, customer
//! or third-party files) is read twice (determinism) and compared with
//! `tests/golden/<file>.golden`: the dump plus `unit.sem` of every unit. An `.s7dcl` with a
//! sibling `.s7res` of the same stem gets its texts applied. Set `LP_SD_BLESS=1` to rewrite the
//! golden files after review.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lp_sd::{SdLimits, SdOptions, apply_texts, read_s7dcl, read_s7res};

fn render(path: &Path) -> String {
    let bytes = std::fs::read(path).unwrap();
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    if path.extension().is_some_and(|e| e == "s7res") {
        let r = read_s7res(&bytes, &name, SdLimits::default());
        let mut s = format!("variant {}\n", r.variant.as_str());
        s.push_str(&lp_canon::to_canonical_string(&r.to_canonical()));
        s.push('\n');
        for d in &r.diagnostics {
            let at = d
                .source
                .as_ref()
                .and_then(|x| x.span)
                .map(|sp| format!("@{}:{}", sp.line, sp.col))
                .unwrap_or_default();
            let _ = writeln!(
                s,
                "diag {} {} {at} {}",
                d.severity.as_str(),
                d.code,
                d.message
            );
        }
        return s;
    }
    let mut f = read_s7dcl(&bytes, &name, &SdOptions::default());
    let res = path.with_extension("s7res");
    let mut applied = None;
    if res.exists() {
        let rb = std::fs::read(&res).unwrap();
        let rname = res.file_name().unwrap().to_string_lossy().into_owned();
        let r = read_s7res(&rb, &rname, SdLimits::default());
        applied = Some(apply_texts(&mut f, &r));
    }
    let mut s = lp_sd::dump::file(&f);
    if let Some(n) = applied {
        let _ = writeln!(s, "# texts applied: {n}");
    }
    s.push_str("# unit.sem\n");
    for u in &f.lowered.units {
        let _ = writeln!(s, "{}  {}", u.sem_hash().unwrap().to_hex(), u.sik.as_str());
    }
    s
}

fn fixtures() -> Vec<PathBuf> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "s7dcl" || e == "s7res"))
        .collect();
    v.sort();
    v
}

#[allow(clippy::disallowed_methods, reason = "test-only bless switch")]
fn bless() -> bool {
    std::env::var_os("LP_SD_BLESS").is_some()
}

#[test]
fn fixtures_match_golden_files() {
    let golden_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut failures = Vec::new();
    let files = fixtures();
    assert!(files.len() >= 10, "fixtures missing");
    for path in &files {
        let first = render(path);
        assert_eq!(first, render(path), "non-deterministic: {}", path.display());
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let golden = golden_dir.join(format!("{name}.golden"));
        if bless() {
            std::fs::write(&golden, &first).unwrap();
            continue;
        }
        match std::fs::read_to_string(&golden) {
            Ok(expected) if expected == first => {}
            Ok(_) => failures.push(format!("{name}: output differs")),
            Err(_) => failures.push(format!("{name}: golden file missing")),
        }
    }
    assert!(
        failures.is_empty(),
        "golden mismatches (rerun with LP_SD_BLESS=1 after review):\n{}",
        failures.join("\n")
    );
}
