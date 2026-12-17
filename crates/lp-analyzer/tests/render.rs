//! `lp-analyzer render` (ADR-0047) on SYNTHETIC fixtures (the lp-safety `press` project, a
//! self-authored test project):
//!
//! - the drawings of a drawing job equal those `logicproof pack` draws for the same folder,
//!   hints and language (in-process `lp_pipeline::ingest` + `lp_render::render_network`), in
//!   the same order with the same names;
//! - the output is byte-identical when run twice, and differs by language;
//! - the server-side reader (`lp_spool::render::read_drawings`) accepts it and refuses a
//!   drawing with active content, a file the job did not give, another job's hash;
//! - refusals are structured (another tool version, a broken hints blob).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stderr,
    reason = "integration tests"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use lp_intake::FsSource;
use lp_ir::{Body, NetworkContent};
use lp_safety::Hints;
use lp_spool::render::{
    DRAWINGS_FILE, ProducedDrawings, RENDER_JOB_SCHEMA, RenderJob, read_drawings, tree_of_files,
};
use lp_spool::{BLOBS_DIR, JOB_FILE, OUT_DIR};

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-analyzer-render-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn press() -> PathBuf {
    repo().join("crates/lp-safety/tests/projects/press")
}

fn hints() -> Vec<u8> {
    std::fs::read(repo().join("crates/lp-safety/tests/data/press-hints.json")).unwrap()
}

/// The files of a folder as intake reads them (what a signed record lists).
fn files_of(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let inv = lp_pipeline::walk(&FsSource::new(dir).unwrap());
    inv.entries
        .iter()
        .filter(|e| e.sha256.is_some())
        .map(|e| (e.path.clone(), std::fs::read(dir.join(&e.path)).unwrap()))
        .collect()
}

/// Writes a drawing job as lp-server does.
fn spool(
    job_dir: &Path,
    files: &[(String, Vec<u8>)],
    hints: Option<&[u8]>,
    lang: &str,
) -> (RenderJob, String) {
    let blobs = job_dir.join(BLOBS_DIR);
    std::fs::create_dir_all(&blobs).unwrap();
    let listed: Vec<(String, String, u64)> = files
        .iter()
        .map(|(p, b)| {
            (
                p.clone(),
                lp_spool::write_blob(&blobs, b).unwrap(),
                b.len() as u64,
            )
        })
        .collect();
    let job = RenderJob {
        schema: RENDER_JOB_SCHEMA.to_owned(),
        tool_version: lp_pipeline::TOOL_VERSION.to_owned(),
        version: tree_of_files(&listed).unwrap(),
        hints: hints.map(|h| lp_spool::write_blob(&blobs, h).unwrap()),
        lang: lang.to_owned(),
    };
    let bytes = job.to_bytes().unwrap();
    std::fs::write(job_dir.join(JOB_FILE), &bytes).unwrap();
    (job, lp_canon::sha256(&bytes).to_hex())
}

/// `required` where this system can enforce the analyzer sandbox, else `best-effort`.
fn sandbox_mode() -> &'static str {
    static MODE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    MODE.get_or_init(|| {
        let o = Command::new(env!("CARGO_BIN_EXE_lp-analyzer"))
            .arg("sandbox-status")
            .env_clear()
            .output()
            .unwrap();
        if o.status.success() {
            "required"
        } else {
            eprintln!("note: analyzer sandbox not enforceable here, tests use best-effort");
            "best-effort"
        }
    })
}

fn render_bin(job_dir: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lp-analyzer"))
        .arg("render")
        .arg(job_dir)
        .args([
            "--sandbox",
            sandbox_mode(),
            "--max-memory-mib",
            "4096",
            "--max-output-mib",
            "512",
            "--max-cpu-secs",
            "600",
        ])
        .env_clear()
        .output()
        .unwrap()
}

/// What `logicproof pack` draws (`crates/lp-cli/src/pack.rs` `logic_of`).
fn direct(dir: &Path, hints: &[u8], lang: lp_i18n::Lang) -> Vec<(String, String)> {
    let h = Hints::parse(std::str::from_utf8(hints).unwrap()).unwrap();
    let ing = lp_pipeline::ingest(&FsSource::new(dir).unwrap(), &h);
    let mut out = Vec::new();
    for u in ing.linked.units.values() {
        let Some(Body::Networks(ns)) = &u.body else {
            continue;
        };
        for n in ns {
            if !matches!(n.content, NetworkContent::Graph(_)) {
                continue;
            }
            let v =
                lp_render::render_network(n, &u.name, lang, &format!("n{}", n.ordinal)).unwrap();
            out.push((format!("{} network {}", u.name, n.ordinal), v.svg));
        }
    }
    out
}

fn drawings(job_dir: &Path, job: &RenderJob, sha: &str) -> lp_spool::render::Drawings {
    match read_drawings(job_dir, job, sha, 512 << 20).unwrap() {
        ProducedDrawings::Done(d) => *d,
        ProducedDrawings::Refused { code, detail } => panic!("{code}: {detail}"),
    }
}

#[test]
fn the_drawings_are_those_of_logicproof_pack() {
    let d = scratch("cli");
    let files = files_of(&press());
    let h = hints();
    let mut by_lang = Vec::new();
    for (tag, lang) in [("en", lp_i18n::Lang::En), ("de", lp_i18n::Lang::De)] {
        let j = d.join(tag);
        let (job, sha) = spool(&j, &files, Some(&h), tag);
        let o = render_bin(&j);
        assert_eq!(
            o.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&o.stderr)
        );
        let got = drawings(&j, &job, &sha);
        let want = direct(&press(), &h, lang);
        assert!(!want.is_empty(), "the press project has graphical networks");
        let pairs: Vec<(String, String)> = got
            .drawings
            .iter()
            .map(|x| (x.origin.clone(), x.svg.clone()))
            .collect();
        assert_eq!(pairs, want, "{tag}");
        assert_eq!(got.render_version, lp_render::RENDER_VERSION);
        // Every file of the job was read, with its hash.
        let mut given: Vec<(String, String)> = files
            .iter()
            .map(|(p, b)| (p.clone(), lp_canon::sha256(b).to_hex()))
            .collect();
        given.sort();
        let read: Vec<(String, String)> = got
            .files
            .iter()
            .map(|f| (f.path.clone(), f.sha256.clone()))
            .collect();
        assert_eq!(read, given);
        by_lang.push(std::fs::read(j.join(OUT_DIR).join(DRAWINGS_FILE)).unwrap());
        // The same job again: the same bytes.
        let again = d.join(format!("{tag}-again"));
        let (_, sha2) = spool(&again, &files, Some(&h), tag);
        assert_eq!(sha2, sha);
        assert_eq!(render_bin(&again).status.code(), Some(0));
        assert_eq!(
            std::fs::read(again.join(OUT_DIR).join(DRAWINGS_FILE)).unwrap(),
            by_lang[by_lang.len() - 1]
        );
    }
    assert_ne!(by_lang[0], by_lang[1], "titles follow the pack language");
}

#[test]
fn the_server_reader_refuses_altered_drawings() {
    let d = scratch("reader");
    let files = files_of(&press());
    let j = d.join("job");
    let (job, sha) = spool(&j, &files, Some(&hints()), "en");
    assert_eq!(render_bin(&j).status.code(), Some(0));
    let path = j.join(OUT_DIR).join(DRAWINGS_FILE);
    let original = std::fs::read(&path).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&original).unwrap();
    // Another job's hash; a cap below the size.
    assert!(read_drawings(&j, &job, &"0".repeat(64), 512 << 20).is_err());
    assert!(matches!(
        read_drawings(&j, &job, &sha, 100),
        Err(lp_spool::output::OutputError::TooLarge(_))
    ));
    let canonical =
        |v: &serde_json::Value| lp_canon::to_canonical_bytes(&lp_canon::to_value(v).unwrap());
    // Active content in a drawing.
    let mut bad = v.clone();
    let svg = bad["drawings"][0]["svg"].as_str().unwrap().to_owned();
    bad["drawings"][0]["svg"] = svg.replacen("<g ", "<g onclick=\"alert(1)\" ", 1).into();
    std::fs::write(&path, canonical(&bad)).unwrap();
    let e = read_drawings(&j, &job, &sha, 512 << 20).unwrap_err();
    assert!(e.to_string().contains("onclick"), "{e}");
    let mut bad = v.clone();
    bad["drawings"][0]["svg"] = svg
        .replacen("</svg>", "<script>alert(1)</script></svg>", 1)
        .into();
    std::fs::write(&path, canonical(&bad)).unwrap();
    assert!(read_drawings(&j, &job, &sha, 512 << 20).is_err());
    // A file the job did not give.
    let mut bad = v.clone();
    bad["files"][0]["path"] = "elsewhere/x.scl".into();
    std::fs::write(&path, canonical(&bad)).unwrap();
    assert!(read_drawings(&j, &job, &sha, 512 << 20).is_err());
    // Not canonical.
    std::fs::write(&path, serde_json::to_vec_pretty(&v).unwrap()).unwrap();
    assert!(read_drawings(&j, &job, &sha, 512 << 20).is_err());
    // The original is accepted.
    std::fs::write(&path, &original).unwrap();
    assert!(matches!(
        read_drawings(&j, &job, &sha, 512 << 20).unwrap(),
        ProducedDrawings::Done(_)
    ));
}

fn refusal_code(job_dir: &Path) -> String {
    let b = std::fs::read(job_dir.join(OUT_DIR).join("error.json")).unwrap();
    let v: serde_json::Value = serde_json::from_slice(&b).unwrap();
    v["code"].as_str().unwrap().to_owned()
}

#[test]
fn render_refusals_are_structured() {
    let d = scratch("refusals");
    let files = files_of(&press());
    // Another tool version.
    let j = d.join("version");
    let (mut job, _) = spool(&j, &files, None, "en");
    job.tool_version = "0.0.0-other".to_owned();
    std::fs::write(j.join(JOB_FILE), job.to_bytes().unwrap()).unwrap();
    assert_eq!(render_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.version");
    // Hints that do not parse.
    let j = d.join("hints");
    spool(&j, &files, Some(b"{not hints"), "en");
    assert_eq!(render_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "input.hints-invalid");
    // An analysis job is not a drawing job.
    let j = d.join("kind");
    let (job, _) = spool(&j, &files, None, "en");
    let mut v: serde_json::Value = serde_json::from_slice(&job.to_bytes().unwrap()).unwrap();
    v["schema"] = lp_spool::job::JOB_SCHEMA.into();
    std::fs::write(
        j.join(JOB_FILE),
        lp_canon::to_canonical_bytes(&lp_canon::to_value(&v).unwrap()),
    )
    .unwrap();
    assert_eq!(render_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.invalid");
}

/// ADR-0053: drawings that do not fit the output limit are refused with `render.too-large`
/// (never written cut off); under the limit the bytes do not depend on it.
#[test]
fn drawings_over_the_output_limit_are_refused_whole() {
    let d = scratch("limit");
    let files = files_of(&press());
    let j = d.join("job");
    let (job, sha) = spool(&j, &files, Some(&hints()), "en");
    assert_eq!(render_bin(&j).status.code(), Some(0));
    let written = std::fs::read(j.join(OUT_DIR).join(DRAWINGS_FILE)).unwrap();
    let report = drawings(&j, &job, &sha).sandbox;
    let draw = |limit: Option<u64>| lp_analyzer::render::draw(&j, &job, &sha, &report, limit);
    // No limit, and a limit of exactly the file's size: the same bytes the binary wrote.
    let len = written.len() as u64;
    assert_eq!(draw(None).unwrap(), written);
    assert_eq!(draw(Some(len)).unwrap(), written);
    assert_eq!(draw(Some(512 << 20)).unwrap(), written);
    // One byte less: the whole document is refused (checked after it was built).
    let e = draw(Some(len - 1)).unwrap_err();
    assert_eq!(e.code, lp_analyzer::render::TOO_LARGE);
    assert!(e.detail.contains("make a file of"), "{}", e.detail);
    assert!(e.detail.contains("analyzer.max_output_mib"), "{}", e.detail);
    // Far below: refused while drawing, as soon as the SVG text alone is over the limit.
    let e = draw(Some(100)).unwrap_err();
    assert_eq!(e.code, lp_analyzer::render::TOO_LARGE);
    assert!(e.detail.contains("bytes of SVG"), "{}", e.detail);
    assert!(lp_spool::output::REFUSAL_CODES.contains(&e.code));
}
