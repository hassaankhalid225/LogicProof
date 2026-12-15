//! Golden tests: the CST dump and diagnostics of every fixture in `tests/fixtures` must match its
//! `.golden` file. All fixtures are synthetic and authored for these tests.
//!
//! File naming: `*.scl` parse as Siemens SCL, `*.st` as IEC ST; `*.body.*` use the statement-list
//! entry point. Fixtures starting with `err_` or `pragma_` are expected to produce diagnostics;
//! all others must parse without any.
//!
//! After an intended change, regenerate with `LP_ST_BLESS=1 cargo test -p lp-st --test golden`
//! and review the diff.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "test code"
)]

use std::fs;
use std::path::{Path, PathBuf};

use lp_st::{Dialect, Parse, ParseOptions};

fn fixtures_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
}

fn fixtures() -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = fs::read_dir(fixtures_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| matches!(p.extension().and_then(|e| e.to_str()), Some("scl" | "st")))
        .collect();
    paths.sort();
    assert!(paths.len() >= 15, "fixtures missing: {paths:?}");
    paths
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_string_lossy().into_owned()
}

fn parse_fixture(path: &Path, text: &str) -> Parse {
    let name = file_name(path);
    let dialect = if path.extension().is_some_and(|e| e == "st") {
        Dialect::Iec61131
    } else {
        Dialect::SiemensScl
    };
    let options = ParseOptions::new(dialect);
    if name.contains(".body.") {
        lp_st::parse_statements(text, &options)
    } else {
        lp_st::parse(text, &options)
    }
}

#[allow(clippy::disallowed_methods)] // test-only switch to rewrite the golden files
fn bless() -> bool {
    std::env::var_os("LP_ST_BLESS").is_some()
}

#[test]
fn fixtures_match_golden_files() {
    let mut failures = Vec::new();
    for path in fixtures() {
        let text = fs::read_to_string(&path).unwrap();
        let parse = parse_fixture(&path, &text);
        assert_eq!(
            parse.syntax().to_string(),
            text,
            "{} is not lossless",
            path.display()
        );
        let actual = parse.debug_dump();
        let golden = path.with_file_name(format!("{}.golden", file_name(&path)));
        if bless() {
            fs::write(&golden, &actual).unwrap();
            continue;
        }
        match fs::read_to_string(&golden) {
            Ok(expected) if expected == actual => {}
            Ok(_) => failures.push(format!(
                "{}: output differs from golden file",
                file_name(&path)
            )),
            Err(_) => failures.push(format!("{}: golden file missing", file_name(&path))),
        }
    }
    assert!(
        failures.is_empty(),
        "{failures:#?}\nrun `LP_ST_BLESS=1 cargo test -p lp-st --test golden` and review the diff"
    );
}

#[test]
fn valid_fixtures_have_no_diagnostics() {
    for path in fixtures() {
        let name = file_name(&path);
        if name.starts_with("err_") || name.starts_with("pragma_") {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let parse = parse_fixture(&path, &text);
        assert!(
            parse.diagnostics().is_empty(),
            "{name}: {:#?}",
            parse.diagnostics()
        );
        assert!(
            parse
                .syntax()
                .descendants()
                .all(|n| n.kind() != lp_st::SyntaxKind::ERROR),
            "{name} has error nodes"
        );
    }
}

#[test]
fn error_fixtures_report_diagnostics() {
    for path in fixtures() {
        let name = file_name(&path);
        if !(name.starts_with("err_") || name.starts_with("pragma_")) {
            continue;
        }
        let text = fs::read_to_string(&path).unwrap();
        let parse = parse_fixture(&path, &text);
        assert!(
            !parse.diagnostics().is_empty(),
            "{name} parsed without diagnostics"
        );
    }
}
