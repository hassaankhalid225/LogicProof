//! Golden tests: every lp-st fixture and every lp-lower fixture is lowered, rendered with
//! `lp_lower::dump` plus its `unit.sem` hashes, and compared with
//! `tests/golden/<file>.lower`. Set `LP_LOWER_BLESS=1` to rewrite the golden files.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    reason = "integration tests: helpers fail the test on unexpected input"
)]

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use lp_ir::{ArtefactFormat, Sik, Unit, UnitKind};
use lp_lower::st::LoweredFile;
use lp_lower::{StOptions, TextOrigin, dump};
use lp_model::scope::GlobalScope;
use lp_st::Dialect;

fn dialect_of(path: &Path) -> Dialect {
    if path.extension().is_some_and(|e| e == "st") {
        Dialect::Iec61131
    } else {
        Dialect::SiemensScl
    }
}

fn lower(path: &Path) -> LoweredFile {
    let bytes = std::fs::read(path).unwrap();
    let dialect = dialect_of(path);
    let name = path.file_name().unwrap().to_string_lossy().into_owned();
    let format = if dialect == Dialect::Iec61131 {
        ArtefactFormat::StSource
    } else {
        ArtefactFormat::SclSource
    };
    let origin = TextOrigin::file(name.clone(), &bytes, format);
    let options = StOptions::new(dialect);
    if !name.contains(".body.") {
        return lp_lower::lower_st_source(&bytes, &origin, &options);
    }
    let sik = Sik::siemens_unit(&Sik::device("cpu0"), "", "BODY");
    let mut unit = Unit::new(sik, UnitKind::Fb, "BODY");
    let body = lp_lower::lower_st_body(&bytes, &origin, &options, &unit, &GlobalScope::new());
    unit.body = Some(lp_ir::Body::Networks(vec![body.network]));
    unit.diagnostics = body.diagnostics;
    LoweredFile {
        units: vec![unit],
        tags: std::collections::BTreeMap::new(),
        diagnostics: Vec::new(),
        unparsed: Vec::new(),
        lossless: body.lossless,
    }
}

fn render(f: &LoweredFile) -> String {
    let mut s = dump::file(f);
    s.push_str("# unit.sem\n");
    for u in &f.units {
        let _ = writeln!(s, "{}  {}", u.sem_hash().unwrap().to_hex(), u.sik.as_str());
    }
    s
}

fn fixtures(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "scl" || e == "st"))
        .collect();
    v.sort();
    v
}

#[allow(clippy::disallowed_methods, reason = "test-only bless switch")]
fn bless() -> bool {
    std::env::var_os("LP_LOWER_BLESS").is_some()
}

fn check_dir(dir: &Path, prefix: &str) -> usize {
    let golden_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden");
    let mut failures = Vec::new();
    let files = fixtures(dir);
    for path in &files {
        let first = lower(path);
        let second = lower(path);
        assert_eq!(
            first,
            second,
            "lowering is not deterministic for {}",
            path.display()
        );
        let actual = render(&first);
        let name = format!(
            "{prefix}{}.lower",
            path.file_name().unwrap().to_string_lossy()
        );
        let golden = golden_dir.join(&name);
        if bless() {
            std::fs::write(&golden, &actual).unwrap();
            continue;
        }
        match std::fs::read_to_string(&golden) {
            Ok(expected) if expected == actual => {}
            Ok(_) => failures.push(format!("{name}: output differs")),
            Err(_) => failures.push(format!("{name}: golden file missing")),
        }
    }
    assert!(
        failures.is_empty(),
        "golden mismatches (rerun with LP_LOWER_BLESS=1 after review):\n{}",
        failures.join("\n")
    );
    files.len()
}

#[test]
fn lp_st_fixtures_match_golden() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../lp-st/tests/fixtures");
    assert!(check_dir(&dir, "lp-st.") >= 20);
}

#[test]
fn lp_lower_fixtures_match_golden() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    assert!(check_dir(&dir, "") >= 3);
}

#[test]
fn every_op_has_line_provenance() {
    for dir in ["../lp-st/tests/fixtures", "tests/fixtures"] {
        for path in fixtures(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)) {
            let f = lower(&path);
            for u in &f.units {
                assert!(!u.provenance.is_empty() || path.to_string_lossy().contains(".body."));
                let Some(lp_ir::Body::Networks(nets)) = &u.body else {
                    continue;
                };
                for n in nets {
                    for op in &n.ops.ops {
                        let p = op.provenance.first().expect("op provenance");
                        assert!(p.span.is_some(), "op without span in {}", path.display());
                        assert!(matches!(p.vendor_key, lp_ir::VendorKey::Line(_)));
                    }
                }
            }
        }
    }
}

#[test]
fn every_blocking_parse_error_is_lowered_as_something_opaque() {
    for dir in ["../lp-st/tests/fixtures", "tests/fixtures"] {
        for path in fixtures(&Path::new(env!("CARGO_MANIFEST_DIR")).join(dir)) {
            let f = lower(&path);
            let parse_errors = f
                .all_diagnostics()
                .filter(|d| d.code.starts_with("ST0") && d.severity == lp_ir::Severity::Blocking)
                .count();
            let lowered_opaque = f
                .all_diagnostics()
                .filter(|d| d.code.starts_with("lower.") && d.severity == lp_ir::Severity::Blocking)
                .count();
            assert!(
                parse_errors == 0 || lowered_opaque > 0,
                "{}: parse errors without an opaque element",
                path.display()
            );
        }
    }
}
