//! The analyzer over a spooled job, on SYNTHETIC fixtures (the lp-safety `press` project, a
//! self-authored test project, with one logic edit):
//!
//! - the capture's ceilings are intake's ceilings;
//! - a walk over a captured folder gives the same inventory (and the same linked project) as
//!   a walk over the folder itself, including links, hidden and VCS folders, special files and
//!   names that are not UTF-8;
//! - `lp-analyzer run` (the binary) gives byte-identical results and bindings to the
//!   in-process pipeline that `logicproof impact --json --revalidation` and `logicproof record`
//!   use, with and without a vendor-compare list, and the server-side reader accepts them;
//! - refusals (invalid register, another version, broken jobs), path confinement (blob ids are
//!   the only names that become paths; links and mismatching blobs are refused) and
//!   determinism.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::print_stderr,
    reason = "integration tests"
)]

use std::path::{Path, PathBuf};
use std::process::Command;

use lp_analyzer::SpoolSource;
use lp_intake::{FsSource, IntakeLimits};
use lp_safety::{Hints, Register};
use lp_spool::output::{Produced, read_output};
use lp_spool::{BLOBS_DIR, JOB_FILE, Job, Limits, OUT_DIR, RESULT_FILE};

const VENDOR_LIST: &str = r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","source":"typed from the compare editor (test)","changed":[{"name":"SafetyMain"}]}"#;

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn scratch(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-analyzer-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// `press/old`, `press/new` (AND → OR in SF-03's network), register and hints under `dir`.
fn press(dir: &Path) -> (PathBuf, PathBuf, Vec<u8>, Vec<u8>) {
    let fixture = repo().join("crates/lp-safety/tests/projects/press");
    let (old, new) = (dir.join("old"), dir.join("new"));
    copy_dir(&fixture, &old);
    copy_dir(&fixture, &new);
    let f = new.join("safety/SafetyMain.s7dcl");
    let t = std::fs::read_to_string(&f).unwrap();
    let edited = t.replace(
        "\"SafeData\".out := #Enable AND \"SafeData\".release;",
        "\"SafeData\".out := #Enable OR \"SafeData\".release;",
    );
    assert_ne!(t, edited);
    std::fs::write(&f, edited).unwrap();
    let data = repo().join("crates/lp-safety/tests/data");
    (
        old,
        new,
        std::fs::read(data.join("press-register.json")).unwrap(),
        std::fs::read(data.join("press-hints.json")).unwrap(),
    )
}

/// Writes a job folder as lp-server does.
fn spool(
    job_dir: &Path,
    old: &Path,
    new: &Path,
    register: &[u8],
    hints: Option<&[u8]>,
    vendor: Option<(&[u8], &str)>,
) -> (Job, String) {
    spool_with(
        job_dir,
        old,
        new,
        register,
        hints,
        vendor,
        lp_evidence::AnalysisLimits::DEFAULT,
    )
}

/// [`spool`] with graph size settings (ADR-0060; the defaults are not written).
fn spool_with(
    job_dir: &Path,
    old: &Path,
    new: &Path,
    register: &[u8],
    hints: Option<&[u8]>,
    vendor: Option<(&[u8], &str)>,
    limits: lp_evidence::AnalysisLimits,
) -> (Job, String) {
    let blobs = job_dir.join(BLOBS_DIR);
    std::fs::create_dir_all(&blobs).unwrap();
    let limits = lp_spool::JobLimits::of(limits);
    let job = Job {
        schema: Job::schema_for(limits).to_owned(),
        tool_version: lp_pipeline::TOOL_VERSION.to_owned(),
        old: lp_spool::capture(old, &blobs, &Limits::DEFAULT).unwrap(),
        new: lp_spool::capture(new, &blobs, &Limits::DEFAULT).unwrap(),
        register: lp_spool::write_blob(&blobs, register).unwrap(),
        hints: hints.map(|h| lp_spool::write_blob(&blobs, h).unwrap()),
        vendor_compare: vendor.map(|(b, by)| lp_spool::job::VendorCompareInput {
            list: lp_spool::write_blob(&blobs, b).unwrap(),
            typed_by: by.to_owned(),
        }),
        limits,
    };
    let bytes = job.to_bytes().unwrap();
    std::fs::write(job_dir.join(JOB_FILE), &bytes).unwrap();
    (job, lp_canon::sha256(&bytes).to_hex())
}

/// `required` where this system can enforce the analyzer sandbox (checked once with
/// `lp-analyzer sandbox-status`), else `best-effort` (Windows, or a kernel without Landlock).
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
            eprintln!(
                "note: analyzer sandbox not enforceable here, tests use best-effort: {}",
                String::from_utf8_lossy(&o.stdout)
            );
            "best-effort"
        }
    })
}

fn run_bin_mode(job_dir: &Path, mode: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lp-analyzer"))
        .arg("run")
        .arg(job_dir)
        .args([
            "--sandbox",
            mode,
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

fn run_bin(job_dir: &Path) -> std::process::Output {
    run_bin_mode(job_dir, sandbox_mode())
}

/// The in-process pipeline on the folders themselves: what `logicproof impact --json
/// --revalidation --rules [--vendor-compare]` prints (without the newline) and the
/// `logicproof record --rules` binding (ADR-0038: the analyzer always runs the rule checks).
fn direct(
    old: &Path,
    new: &Path,
    register: &[u8],
    hints: Option<&[u8]>,
    vendor: Option<(&[u8], &str)>,
) -> (Vec<u8>, lp_evidence::Binding) {
    direct_with(
        old,
        new,
        register,
        hints,
        vendor,
        lp_pipeline::Options::default(),
    )
}

/// [`direct`] with other options (graph size settings, ADR-0060).
fn direct_with(
    old: &Path,
    new: &Path,
    register: &[u8],
    hints: Option<&[u8]>,
    vendor: Option<(&[u8], &str)>,
    options: lp_pipeline::Options,
) -> (Vec<u8>, lp_evidence::Binding) {
    let h = hints.map_or_else(Hints::none, |b| {
        Hints::parse(std::str::from_utf8(b).unwrap()).unwrap()
    });
    let reg = Register::parse(std::str::from_utf8(register).unwrap()).unwrap();
    let vc = vendor.map(|(b, _)| {
        lp_impact::reconcile::VendorCompare::parse(std::str::from_utf8(b).unwrap()).unwrap()
    });
    let o = lp_pipeline::ingest(&FsSource::new(old).unwrap(), &h);
    let n = lp_pipeline::ingest(&FsSource::new(new).unwrap(), &h);
    let pair = lp_pipeline::Pair::new(o, n).unwrap();
    let run = lp_pipeline::analyse_with_rules(pair, reg, vc, options, Some(&h)).unwrap();
    let scope = run.revalidation();
    let result = run.result_bytes(Some(&scope)).unwrap();
    let binding = run
        .binding(&lp_pipeline::BoundFiles {
            register,
            hints,
            vendor_compare: vendor,
        })
        .unwrap();
    (result, binding)
}

#[test]
fn capture_ceilings_are_the_intake_ceilings() {
    let i = IntakeLimits::DEFAULT;
    let c = Limits::DEFAULT;
    assert_eq!(c.max_entries, i.max_files());
    assert_eq!(c.max_file_bytes, i.max_file_bytes());
    assert_eq!(c.max_total_bytes, i.max_total_bytes());
    assert_eq!(c.max_depth, i.max_depth());
}

#[test]
fn a_walk_over_the_capture_equals_a_walk_over_the_folder() {
    let d = scratch("walk");
    let (old, _, _, hints) = press(&d);
    // Things intake skips or reports, each in its own way.
    std::fs::create_dir_all(old.join(".git/objects/ab")).unwrap();
    std::fs::write(old.join(".git/objects/ab/cd"), b"git object").unwrap();
    std::fs::create_dir_all(old.join(".hidden")).unwrap();
    std::fs::write(old.join(".hidden/x.scl"), b"FUNCTION x : VOID END_FUNCTION").unwrap();
    std::fs::write(old.join(".dotfile.scl"), b"hidden file").unwrap();
    std::fs::create_dir_all(old.join("empty/deeper")).unwrap();
    std::fs::write(old.join("blocks/notes.txt"), b"not a PLC file").unwrap();
    std::fs::write(old.join("blocks/archive.zip"), b"PK\x03\x04zip").unwrap();
    std::fs::write(old.join("blocks/Line copy.SCL"), b"\0binary").unwrap();
    // Path collision after case folding.
    std::fs::write(
        old.join("blocks/CASE.scl"),
        b"FUNCTION a : VOID END_FUNCTION",
    )
    .unwrap();
    std::fs::write(
        old.join("blocks/case.scl"),
        b"FUNCTION b : VOID END_FUNCTION",
    )
    .unwrap();
    #[cfg(unix)]
    {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt as _;
        std::os::unix::fs::symlink(d.join("old/blocks/Line.scl"), old.join("link.scl")).unwrap();
        std::os::unix::fs::symlink(d.join("old/blocks"), old.join("dirlink")).unwrap();
        std::os::unix::fs::symlink("/nonexistent", old.join("dangling")).unwrap();
        std::fs::write(old.join(OsStr::from_bytes(b"bad\xffname.scl")), b"x").unwrap();
        std::fs::create_dir_all(old.join(OsStr::from_bytes(b"bad\xfedir"))).unwrap();
        let _sock = std::os::unix::net::UnixListener::bind(old.join("a.sock")).unwrap();
        std::fs::write(old.join("back\\slash.scl"), b"x").unwrap();
        std::fs::write(old.join("colon:name.scl"), b"x").unwrap();
    }
    let job = d.join("job");
    let blobs = job.join(BLOBS_DIR);
    std::fs::create_dir_all(&blobs).unwrap();
    let tree = lp_spool::capture(&old, &blobs, &Limits::DEFAULT).unwrap();
    let fs = FsSource::new(&old).unwrap();
    let sp = SpoolSource::new(&tree, &blobs);
    let a = lp_intake::walk(&fs, IntakeLimits::DEFAULT);
    let b = lp_intake::walk(&sp, IntakeLimits::DEFAULT);
    assert_eq!(a, b);
    // Only Unix builds the symbolic links above.
    #[cfg(unix)]
    assert!(a.entries.iter().any(|e| e.reason.starts_with("symlink")));
    // Two names that differ only in case exist only on a case-sensitive file system
    // (not on Windows or a default macOS volume).
    let case_sensitive = std::fs::read_dir(old.join("blocks"))
        .unwrap()
        .filter(|e| {
            e.as_ref()
                .unwrap()
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case("case.scl")
        })
        .count()
        == 2;
    if case_sensitive {
        assert!(
            a.entries
                .iter()
                .any(|e| e.reason.starts_with("path-collision"))
        );
    }
    // The whole ingested project, too.
    let h = Hints::parse(std::str::from_utf8(&hints).unwrap()).unwrap();
    let x = lp_pipeline::ingest(&fs, &h);
    let y = lp_pipeline::ingest(&sp, &h);
    assert_eq!(x.to_json(true).unwrap(), y.to_json(true).unwrap());
    assert_eq!(x.project_sem(), y.project_sem());
    // The .git folder was not copied.
    assert!(
        !tree
            .nodes
            .iter()
            .any(|n| n.name == "cd" || n.name == "objects")
    );
}

#[test]
fn the_analyzer_process_gives_the_cli_bytes_with_and_without_a_vendor_list() {
    let d = scratch("identity");
    let (old, new, register, hints) = press(&d);
    for (i, vendor) in [None, Some((VENDOR_LIST.as_bytes(), "p-0123456789abcdef"))]
        .into_iter()
        .enumerate()
    {
        let job_dir = d.join(format!("job{i}"));
        let (job, sha) = spool(&job_dir, &old, &new, &register, Some(&hints), vendor);
        let out = run_bin(&job_dir);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let result = std::fs::read(job_dir.join(OUT_DIR).join(RESULT_FILE)).unwrap();
        let (want, binding) = direct(&old, &new, &register, Some(&hints), vendor);
        assert_eq!(result, want, "result bytes differ from the CLI pipeline");
        let Produced::Done(done) = read_output(&job_dir, &job, &sha, 64 << 20).unwrap() else {
            panic!("refused")
        };
        assert_eq!(done.result, want);
        assert_eq!(done.binding, binding);
        assert_eq!(done.binding.record_hash(), binding.record_hash());
        assert_eq!(done.summary.affected, 1);
        assert_eq!(done.binding.vendor_compare.is_some(), vendor.is_some());
        // ADR-0038: the rule checks ran; the binding is record-binding/3 with the rule set.
        let rules = done.binding.rules.as_ref().expect("rule checks ran");
        assert_eq!(rules.set_id, "logicproof.safety-rules");
        assert!(String::from_utf8_lossy(&done.result).contains("\"rules\":{"));
        // Determinism: the same job again gives the same bytes.
        let again = d.join(format!("again{i}"));
        let (_, sha2) = spool(&again, &old, &new, &register, Some(&hints), vendor);
        assert_eq!(sha, sha2, "the job bytes are deterministic");
        assert_eq!(run_bin(&again).status.code(), Some(0));
        for f in ["result.json", "binding.json", "summary.json"] {
            assert_eq!(
                std::fs::read(job_dir.join(OUT_DIR).join(f)).unwrap(),
                std::fs::read(again.join(OUT_DIR).join(f)).unwrap(),
                "{f}"
            );
        }
    }
}

#[test]
fn rockwell_l5x_folders_give_the_cli_bytes_too() {
    // SYNTHETIC L5X fixture of lp-l5x (M3); a safety rung gains a contact. No hints file.
    let d = scratch("l5x");
    let src =
        std::fs::read_to_string(repo().join("crates/lp-l5x/tests/fixtures/cell/Cell.L5X")).unwrap();
    let from = "XIC(Ok_Local)[XIC(Reset_PB) ,XIC(SF1_Out) ]OTE(SF1_Out);";
    assert!(src.contains(from));
    let (old, new) = (d.join("old"), d.join("new"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(&new).unwrap();
    std::fs::write(old.join("Cell.L5X"), &src).unwrap();
    std::fs::write(
        new.join("Cell.L5X"),
        src.replacen(
            from,
            "XIC(Ok_Local)[XIC(Reset_PB) ,XIC(SF1_Out) ,XIC(Lamp) ]OTE(SF1_Out);",
            1,
        ),
    )
    .unwrap();
    let register = br#"{"schema":"logicproof.sf-register/1","safety_functions":[
        {"id":"SF-1","name":"Door interlock","outputs":[{"ref":"\"SafeIO:SO\".Pt00Data"}],
         "status":"confirmed","confirmed_by":"Test","confirmed_at":"2026-12-16"}]}"#;
    let job_dir = d.join("job");
    let (job, sha) = spool(&job_dir, &old, &new, register, None, None);
    let out = run_bin(&job_dir);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (want, binding) = direct(&old, &new, register, None, None);
    let Produced::Done(done) = read_output(&job_dir, &job, &sha, 64 << 20).unwrap() else {
        panic!("refused")
    };
    assert_eq!(
        done.result, want,
        "result bytes differ from the CLI pipeline"
    );
    assert_eq!(done.binding, binding);
    assert_eq!(done.summary.affected, 1, "SF-1 is flagged");
}

/// A SYNTHETIC uncalled FC of `n` assignments: about four counted graph nodes per statement
/// in a folder without hints (each unscheduled unit is analysed, ADR-0059).
fn bulk_fc(n: usize) -> String {
    use std::fmt::Write as _;
    let mut t = String::from("FUNCTION \"Bulk\" : Void\nVAR_TEMP\n");
    for i in 0..8 {
        writeln!(t, "  t{i} : Bool;").unwrap();
    }
    t.push_str("END_VAR\nBEGIN\n");
    for i in 0..n {
        writeln!(
            t,
            "  #t{} := #t{} AND #t{};",
            i % 8,
            (i + 1) % 8,
            (i + 3) % 8
        )
        .unwrap();
    }
    t.push_str("END_FUNCTION\n");
    t
}

/// ADR-0060: graph size settings travel in the job (schema 2), give the bytes of the
/// in-process pipeline with the same options and are bound into the record (schema 4); a
/// graph over `analysis.max_counted_nodes` is refused with `analysis.too-large`, not
/// `analysis.internal`.
#[test]
fn graph_limits_travel_in_the_job_and_a_too_large_graph_has_its_own_code() {
    let d = scratch("limits");
    let (old, new, register, _) = press(&d);
    for dir in [&old, &new] {
        std::fs::write(dir.join("Bulk.scl"), bulk_fc(1500)).unwrap();
    }
    let raised = lp_evidence::AnalysisLimits {
        max_counted_nodes: 6_000_000,
        is_clone_budget: 4_000_000,
    };
    let j = d.join("j-raised");
    let (job, sha) = spool_with(&j, &old, &new, &register, None, None, raised);
    assert_eq!(job.schema, lp_spool::job::JOB_SCHEMA_V2);
    let out = run_bin(&j);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let (want, binding) = direct_with(
        &old,
        &new,
        &register,
        None,
        None,
        lp_pipeline::Options {
            limits: raised,
            ..lp_pipeline::Options::default()
        },
    );
    let Produced::Done(done) = read_output(&j, &job, &sha, 64 << 20).unwrap() else {
        panic!("refused")
    };
    assert_eq!(done.result, want);
    assert_eq!(done.binding, binding);
    assert_eq!(done.binding.limits, Some(raised));
    assert_eq!(done.binding.schema(), lp_evidence::BINDING_SCHEMA_V4);
    assert!(
        String::from_utf8_lossy(&done.result)
            .contains("\"limits\":{\"is_clone_budget\":4000000,\"max_counted_nodes\":6000000}")
    );
    // The server refuses an output whose binding names other settings than its job.
    let mut other = job.clone();
    other.limits = None;
    other.schema = lp_spool::job::JOB_SCHEMA.to_owned();
    assert!(read_output(&j, &other, &sha, 64 << 20).is_err());
    // Below the graph's count: refused with its own code and the setting in the detail.
    let low = lp_evidence::AnalysisLimits {
        max_counted_nodes: 1_000,
        ..lp_evidence::AnalysisLimits::DEFAULT
    };
    let j = d.join("j-low");
    let (job, sha) = spool_with(&j, &old, &new, &register, None, None, low);
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "analysis.too-large");
    match read_output(&j, &job, &sha, 1 << 20).unwrap() {
        Produced::Refused { code, detail } => {
            assert_eq!(code, "analysis.too-large");
            assert!(detail.contains("analysis.max_counted_nodes"), "{detail}");
            assert!(detail.contains("more than 1000"), "{detail}");
        }
        Produced::Done(_) => panic!("done"),
    }
    // An out-of-range or default-valued limits member is an invalid job.
    let j = d.join("j-bad");
    let (mut job, _) = spool_with(&j, &old, &new, &register, None, None, low);
    if let Some(l) = job.limits.as_mut() {
        l.max_counted_nodes = 0;
    }
    std::fs::write(j.join(JOB_FILE), job.to_bytes().unwrap()).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.invalid");
}

fn refusal_code(job_dir: &Path) -> String {
    let b = std::fs::read(job_dir.join(OUT_DIR).join("error.json")).unwrap();
    let v: serde_json_lite::Refusal = serde_json_lite::parse(&b);
    v.code
}

/// Tiny reader for the refusal file (keeps `serde_json` out of this crate's dependencies).
mod serde_json_lite {
    pub struct Refusal {
        pub code: String,
    }

    pub fn parse(b: &[u8]) -> Refusal {
        let t = std::str::from_utf8(b).unwrap();
        let start = t.find("\"code\":\"").unwrap() + 8;
        let end = start + t[start..].find('"').unwrap();
        Refusal {
            code: t[start..end].to_owned(),
        }
    }
}

#[test]
fn refusals_are_structured() {
    let d = scratch("refusals");
    let (old, new, register, hints) = press(&d);
    // Invalid register.
    let j = d.join("j-register");
    let (job, sha) = spool(&j, &old, &new, b"{\"schema\":\"nope\"}", Some(&hints), None);
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "input.register-invalid");
    match read_output(&j, &job, &sha, 1 << 20).unwrap() {
        Produced::Refused { code, .. } => assert_eq!(code, "input.register-invalid"),
        Produced::Done(_) => panic!("done"),
    }
    // Invalid vendor-compare list.
    let j = d.join("j-vendor");
    spool(
        &j,
        &old,
        &new,
        &register,
        Some(&hints),
        Some((b"{}", "p-1")),
    );
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "input.vendor-compare-invalid");
    // Another tool version.
    let j = d.join("j-version");
    let (mut job, _) = spool(&j, &old, &new, &register, Some(&hints), None);
    job.tool_version = "0.0.0-other".to_owned();
    std::fs::write(j.join(JOB_FILE), job.to_bytes().unwrap()).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.version");
    // Not canonical, missing, or a directory instead of a file.
    let j = d.join("j-form");
    spool(&j, &old, &new, &register, Some(&hints), None);
    let mut b = std::fs::read(j.join(JOB_FILE)).unwrap();
    b.push(b'\n');
    std::fs::write(j.join(JOB_FILE), b).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.invalid");
    let j = d.join("j-missing");
    std::fs::create_dir_all(&j).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.invalid");
    // An out/ folder that exists already is never overwritten: the run fails (exit 1, which
    // the server reports as a crash).
    let j = d.join("j-out");
    spool(&j, &old, &new, &register, Some(&hints), None);
    std::fs::create_dir_all(j.join(OUT_DIR)).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(1));
    // Usage.
    let o = Command::new(env!("CARGO_BIN_EXE_lp-analyzer"))
        .arg("bogus")
        .output()
        .unwrap();
    assert_eq!(o.status.code(), Some(2));
}

#[test]
fn only_blob_ids_become_paths() {
    let d = scratch("confine");
    let (old, new, register, hints) = press(&d);
    std::fs::write(d.join("secret.txt"), b"outside the job folder").unwrap();
    // A blob id that is a path: the job is refused before anything is read.
    let j = d.join("j-traversal");
    let (job, _) = spool(&j, &old, &new, &register, Some(&hints), None);
    let text = String::from_utf8(job.to_bytes().unwrap()).unwrap();
    let forged = text.replacen(&job.register, "../../secret.txt", 1);
    std::fs::write(j.join(JOB_FILE), forged).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.invalid");
    // Names in a tree are only names: an entry called "../secret.txt" is reported by intake
    // as an unsafe name and nothing outside the job folder is read.
    let j = d.join("j-names");
    let (mut job, _) = spool(&j, &old, &new, &register, Some(&hints), None);
    let secret = lp_spool::write_blob(&j.join(BLOBS_DIR), b"outside the job folder").unwrap();
    job.new.nodes.push(lp_spool::Node {
        parent: None,
        name: "../secret.txt".to_owned(),
        bad_name: false,
        entry: lp_spool::NodeKind::File {
            size: 22,
            content: lp_spool::FileContent::Blob {
                sha256: secret,
                len: 22,
            },
        },
    });
    std::fs::write(j.join(JOB_FILE), job.to_bytes().unwrap()).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(0));
    let tree = &job.new;
    let inv = lp_intake::walk(
        &SpoolSource::new(tree, j.join(BLOBS_DIR)),
        IntakeLimits::DEFAULT,
    );
    let e = inv
        .entries
        .iter()
        .find(|e| e.path.contains("secret"))
        .unwrap();
    assert!(e.reason.starts_with("unsafe-name"), "{}", e.reason);
    // A blob replaced by a link to a file outside, or by other bytes: not read.
    #[cfg(unix)]
    {
        let j = d.join("j-link");
        let (job, _) = spool(&j, &old, &new, &register, Some(&hints), None);
        let (path, id) = job.new.files().into_iter().next().unwrap();
        let blob = j.join(BLOBS_DIR).join(id);
        std::fs::remove_file(&blob).unwrap();
        std::os::unix::fs::symlink(d.join("secret.txt"), &blob).unwrap();
        let inv = lp_intake::walk(
            &SpoolSource::new(&job.new, j.join(BLOBS_DIR)),
            IntakeLimits::DEFAULT,
        );
        let e = inv.entries.iter().find(|e| e.path == path).unwrap();
        assert!(e.reason.contains("blob does not match"), "{}", e.reason);
        assert!(e.sha256.is_none());
    }
    let j = d.join("j-tamper");
    let (job, _) = spool(&j, &old, &new, &register, Some(&hints), None);
    let blob = j.join(BLOBS_DIR).join(&job.register);
    let mut b = std::fs::read(&blob).unwrap();
    b[0] ^= 0x20;
    std::fs::write(&blob, b).unwrap();
    assert_eq!(run_bin(&j).status.code(), Some(3));
    assert_eq!(refusal_code(&j), "job.invalid");
}

#[test]
fn the_server_reader_refuses_inconsistent_outputs() {
    let d = scratch("reader");
    let (old, new, register, hints) = press(&d);
    let j = d.join("job");
    let (job, sha) = spool(&j, &old, &new, &register, Some(&hints), None);
    assert_eq!(run_bin(&j).status.code(), Some(0));
    let out = j.join(OUT_DIR);
    let original = std::fs::read(out.join(RESULT_FILE)).unwrap();
    // Another job's hash, a cap below the result size, a changed result, an extra file.
    assert!(read_output(&j, &job, &"0".repeat(64), 64 << 20).is_err());
    assert!(matches!(
        read_output(&j, &job, &sha, 100),
        Err(lp_spool::output::OutputError::TooLarge(_))
    ));
    let changed =
        String::from_utf8(original.clone())
            .unwrap()
            .replacen("\"affected\"", "\"unknown\"", 1);
    std::fs::write(out.join(RESULT_FILE), changed).unwrap();
    assert!(read_output(&j, &job, &sha, 64 << 20).is_err());
    std::fs::write(out.join(RESULT_FILE), &original).unwrap();
    assert!(read_output(&j, &job, &sha, 64 << 20).is_ok());
    std::fs::write(out.join("extra.json"), b"{}").unwrap();
    assert!(read_output(&j, &job, &sha, 64 << 20).is_err());
    std::fs::remove_file(out.join("extra.json")).unwrap();
    // The binding names a register the server did not send.
    let mut other = job.clone();
    other.register = "f".repeat(64);
    assert!(read_output(&j, &other, &sha, 64 << 20).is_err());
    // The binding names a file the server did not capture.
    let mut other = job;
    other.new.nodes.retain(|n| n.name != "SafetyMain.s7dcl");
    assert!(read_output(&j, &other, &sha, 64 << 20).is_err());
}

// ---------------------------------------------------------------- in-process sandbox (AZ-09)

#[test]
fn sandboxed_runs_give_the_cli_bytes_and_report_the_sandbox() {
    let d = scratch("sandbox-bytes");
    let (old, new, register, hints) = press(&d);
    let (want, binding) = direct(&old, &new, &register, Some(&hints), None);
    for mode in ["required", "best-effort"] {
        if mode == "required" && sandbox_mode() != "required" {
            continue;
        }
        let job_dir = d.join(format!("job-{mode}"));
        let (job, sha) = spool(&job_dir, &old, &new, &register, Some(&hints), None);
        let out = run_bin_mode(&job_dir, mode);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let Produced::Done(done) = read_output(&job_dir, &job, &sha, 64 << 20).unwrap() else {
            panic!("refused")
        };
        assert_eq!(done.result, want, "the sandbox must not change the result");
        assert_eq!(done.binding, binding);
        let s = &done.summary.sandbox;
        assert_eq!(s.mode, mode);
        assert_eq!(s.platform, std::env::consts::OS);
        if sandbox_mode() == "required" {
            assert!(s.enforced, "{}", s.one_line());
            for core in ["rlimits", "no-new-privs", "landlock-fs", "seccomp"] {
                let l = s.layers.iter().find(|l| l.name == core).unwrap();
                assert!(l.state == "enforced" || l.state == "partial", "{l:?}");
            }
            let r = s.layers.iter().find(|l| l.name == "rlimits").unwrap();
            assert!(
                r.detail.contains("core=0")
                    && r.detail.contains("nproc=0")
                    && r.detail.contains(&format!("as={}", 8192_u64 << 20))
                    && r.detail.contains(&format!("fsize={}", 512_u64 << 20))
                    && r.detail.contains("cpu=600"),
                "{r:?}"
            );
            // Q-AZ-5: the kernel and its Landlock ABI are reported.
            assert!(s.kernel.as_deref().is_some_and(|k| k.starts_with("Linux ")));
            assert!(s.landlock_abi.is_some_and(|a| a >= 1));
        }
    }
}

/// Runs `f` on a new thread whose system calls `landlock_*` fail with `ENOSYS` (as on a
/// kernel without Landlock); processes it starts inherit that.
#[cfg(target_os = "linux")]
fn without_landlock<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T {
    std::thread::spawn(move || {
        let rules = [
            libc::SYS_landlock_create_ruleset,
            libc::SYS_landlock_add_rule,
            libc::SYS_landlock_restrict_self,
        ]
        .into_iter()
        .map(|nr| (nr, Vec::new()))
        .collect();
        #[cfg(target_arch = "x86_64")]
        let arch = seccompiler::TargetArch::x86_64;
        #[cfg(target_arch = "aarch64")]
        let arch = seccompiler::TargetArch::aarch64;
        let filter = seccompiler::SeccompFilter::new(
            rules,
            seccompiler::SeccompAction::Allow,
            seccompiler::SeccompAction::Errno(u32::try_from(libc::ENOSYS).unwrap()),
            arch,
        )
        .unwrap();
        let prog = seccompiler::BpfProgram::try_from(filter).unwrap();
        seccompiler::apply_filter(&prog).unwrap();
        f()
    })
    .join()
    .unwrap()
}

#[cfg(target_os = "linux")]
#[test]
fn without_landlock_required_refuses_and_best_effort_reports_the_gap() {
    if sandbox_mode() != "required" {
        eprintln!("skipped: the analyzer sandbox is not enforceable on this system");
        return;
    }
    let d = scratch("sandbox-degraded");
    let (old, new, register, hints) = press(&d);
    let (want, _) = direct(&old, &new, &register, Some(&hints), None);
    // Required: refused before the job is read, with a structured refusal naming the job.
    let j = d.join("required");
    let (job, sha) = spool(&j, &old, &new, &register, Some(&hints), None);
    let jj = j.clone();
    let out = without_landlock(move || run_bin_mode(&jj, "required"));
    assert_eq!(out.status.code(), Some(3));
    assert_eq!(refusal_code(&j), "sandbox.unavailable");
    let Produced::Refused { code, detail } = read_output(&j, &job, &sha, 64 << 20).unwrap() else {
        panic!("not refused")
    };
    assert_eq!(code, "sandbox.unavailable");
    assert!(detail.contains("landlock-fs"), "{detail}");
    // Best effort: analysed, same bytes, the gap is reported.
    let j = d.join("best-effort");
    let (job, sha) = spool(&j, &old, &new, &register, Some(&hints), None);
    let jj = j.clone();
    let out = without_landlock(move || run_bin_mode(&jj, "best-effort"));
    assert_eq!(out.status.code(), Some(0));
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("DEGRADED"),
        "the degraded sandbox is logged"
    );
    let Produced::Done(done) = read_output(&j, &job, &sha, 64 << 20).unwrap() else {
        panic!("refused")
    };
    assert_eq!(done.result, want);
    let s = &done.summary.sandbox;
    assert!(!s.enforced);
    let fs = s.layers.iter().find(|l| l.name == "landlock-fs").unwrap();
    assert_eq!(fs.state, "unavailable", "{fs:?}");
    let sc = s.layers.iter().find(|l| l.name == "seccomp").unwrap();
    assert_eq!(sc.state, "enforced", "seccomp still applies: {sc:?}");
    // The status probe says the same.
    let o = without_landlock(|| {
        Command::new(env!("CARGO_BIN_EXE_lp-analyzer"))
            .arg("sandbox-status")
            .env_clear()
            .output()
            .unwrap()
    });
    assert_eq!(o.status.code(), Some(3));
    assert!(String::from_utf8_lossy(&o.stdout).contains("\"enforced\":false"));
}

/// Environment variable that turns the next test into the sandboxed child (test-only; the
/// `lp-analyzer` binary has no such mode).
#[cfg(target_os = "linux")]
const CHILD: &str = "LP_ANALYZER_SANDBOX_TEST_CHILD";

/// What a sandboxed job may and may not do. The parent re-runs this test binary as a child
/// process that applies the analyzer's sandbox to a job folder exactly as `lp-analyzer run`
/// does and then tries to leave it; the child prints one line per attempt.
#[cfg(target_os = "linux")]
#[test]
fn a_sandboxed_job_cannot_reach_outside_its_folder_or_the_network() {
    use std::io::Write as _;
    if let Ok(spec) = std::env::var(CHILD) {
        // Child: <job folder>\n<outside file>\n<port>
        let mut parts = spec.split('\n');
        let job = PathBuf::from(parts.next().unwrap());
        let outside = PathBuf::from(parts.next().unwrap());
        let port: u16 = parts.next().unwrap().parse().unwrap();
        lp_spool::output::begin_output(&job).unwrap();
        let report = lp_analyzer::sandbox_job(&job, &lp_analyzer::RunOptions::default());
        let mut lines = vec![format!("enforced {}", report.enforced)];
        let mut probe = |name: &str, r: std::io::Result<()>| {
            lines.push(match r {
                Ok(()) => format!("{name} allowed"),
                Err(e) => format!("{name} denied {:?}", e.kind()),
            });
        };
        probe("read-job", std::fs::read(job.join(JOB_FILE)).map(drop));
        probe("read-outside", std::fs::read(&outside).map(drop));
        probe("read-etc", std::fs::read("/etc/hostname").map(drop));
        probe("list-parent", std::fs::read_dir(job.join("..")).map(drop));
        probe(
            "write-job-root",
            std::fs::write(job.join("planted.txt"), b"x"),
        );
        probe(
            "overwrite-job",
            std::fs::OpenOptions::new()
                .write(true)
                .open(job.join(JOB_FILE))
                .map(drop),
        );
        probe(
            "write-outside",
            std::fs::write(outside.with_extension("new"), b"x"),
        );
        probe(
            "write-out-tmp",
            std::fs::write(job.join(lp_spool::OUT_TMP_DIR).join("x.json"), b"x"),
        );
        probe(
            "udp-socket",
            std::net::UdpSocket::bind("127.0.0.1:0").map(drop),
        );
        probe(
            "tcp-connect",
            std::net::TcpStream::connect(("127.0.0.1", port)).map(drop),
        );
        probe(
            "unix-socket",
            std::os::unix::net::UnixDatagram::unbound().map(drop),
        );
        probe("exec", Command::new("/bin/true").status().map(drop));
        probe(
            "publish-out",
            std::fs::rename(job.join(lp_spool::OUT_TMP_DIR), job.join(OUT_DIR)),
        );
        let mut o = std::io::stdout().lock();
        for l in lines {
            writeln!(o, "SANDBOX-PROBE {l}").unwrap();
        }
        return;
    }
    if sandbox_mode() != "required" {
        eprintln!("skipped: the analyzer sandbox is not enforceable on this system");
        return;
    }
    let d = scratch("sandbox-escape");
    let (old, new, register, hints) = press(&d);
    let job = d.join("job");
    spool(&job, &old, &new, &register, Some(&hints), None);
    let outside = d.join("secret.txt");
    std::fs::write(&outside, b"not for the analyzer").unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let out = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "a_sandboxed_job_cannot_reach_outside_its_folder_or_the_network",
            "--nocapture",
            "--test-threads=1",
        ])
        .env(
            CHILD,
            format!("{}\n{}\n{port}", job.display(), outside.display()),
        )
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    let got: Vec<&str> = text
        .lines()
        .filter_map(|l| l.split_once("SANDBOX-PROBE ").map(|(_, x)| x))
        .collect();
    let want = [
        "enforced true",
        "read-job allowed",
        "read-outside denied PermissionDenied",
        "read-etc denied PermissionDenied",
        "list-parent denied PermissionDenied",
        "write-job-root denied PermissionDenied",
        "overwrite-job denied PermissionDenied",
        "write-outside denied PermissionDenied",
        "write-out-tmp allowed",
        "udp-socket denied PermissionDenied",
        "tcp-connect denied PermissionDenied",
        "unix-socket denied PermissionDenied",
        "exec denied PermissionDenied",
        "publish-out allowed",
    ];
    assert_eq!(
        got,
        want,
        "child output:\n{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(out.status.success());
    // Nothing was planted outside out/, and the listener saw no connection.
    assert!(!job.join("planted.txt").exists());
    assert!(!outside.with_extension("new").exists());
    listener.set_nonblocking(true).unwrap();
    assert!(listener.accept().is_err());
}

fn run_bin_cached(job_dir: &Path, cache: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lp-analyzer"))
        .arg("run")
        .arg(job_dir)
        .args(["--sandbox", sandbox_mode(), "--max-output-mib", "512"])
        .arg("--cache")
        .arg(cache)
        .args(["--cache-max-mib", "64"])
        .env_clear()
        .output()
        .unwrap()
}

fn summary_of(job_dir: &Path) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(job_dir.join(OUT_DIR).join("summary.json")).unwrap())
        .unwrap()
}

fn cache_entries(cache: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(cache.join("lp-incr-1/objects"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    v.sort();
    v
}

/// ADR-0042: the project's result cache, used inside the sandbox. A cached job gives the
/// bytes of the uncached job (result, binding; the summary differs only by `cache`); another
/// input is a miss; a damaged entry is refused, recomputed and replaced from inside the
/// sandbox.
#[test]
fn the_result_cache_gives_the_uncached_bytes_inside_the_sandbox() {
    let d = scratch("cache");
    let cache = d.join("cache");
    let (old, new, register, hints) = press(&d);
    let plain = d.join("plain");
    spool(&plain, &old, &new, &register, Some(&hints), None);
    assert_eq!(run_bin(&plain).status.code(), Some(0));
    let read = |j: &Path, f: &str| std::fs::read(j.join(OUT_DIR).join(f)).unwrap();
    let mut source = Vec::new();
    for i in 0..3 {
        if i == 2 {
            // Damage the entry: truncated by one byte.
            let e = cache_entries(&cache);
            assert_eq!(e.len(), 1);
            let b = std::fs::read(&e[0]).unwrap();
            std::fs::write(&e[0], &b[..b.len() - 1]).unwrap();
        }
        let j = d.join(format!("cached{i}"));
        let (job, sha) = spool(&j, &old, &new, &register, Some(&hints), None);
        let out = run_bin_cached(&j, &cache);
        assert_eq!(
            out.status.code(),
            Some(0),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert_eq!(
            read(&j, "result.json"),
            read(&plain, "result.json"),
            "run {i}"
        );
        assert_eq!(
            read(&j, "binding.json"),
            read(&plain, "binding.json"),
            "run {i}"
        );
        let mut s = summary_of(&j);
        source.push(s["cache"].as_str().unwrap().to_owned());
        s.as_object_mut().unwrap().remove("cache");
        // The sandbox report names the cache folder and this run's limits; the rest is equal.
        // The file-system layer (Landlock) exists only on Linux.
        #[cfg(target_os = "linux")]
        assert!(
            s["sandbox"]["layers"][2]["detail"]
                .as_str()
                .unwrap()
                .contains("result cache folder")
        );
        let mut p = summary_of(&plain);
        s.as_object_mut().unwrap().remove("sandbox");
        p.as_object_mut().unwrap().remove("sandbox");
        assert_eq!(s, p, "run {i}: summary apart from `cache` and `sandbox`");
        assert!(matches!(
            read_output(&j, &job, &sha, 64 << 20).unwrap(),
            Produced::Done(_)
        ));
    }
    assert_eq!(source, ["miss", "hit", "corrupt"]);
    assert!(summary_of(&plain).get("cache").is_none());
    // The damaged entry was replaced (rename inside the sandbox): intact again.
    let store = lp_incr::Store::open(&cache, lp_incr::Options::default()).unwrap();
    let v = store.verify(false).unwrap();
    assert!(v.corrupt.is_empty(), "{v:?}");
    assert_eq!(v.ok.get("analyzer.job/1").map(|x| x.0), Some(1));
    // Another input (a vendor-compare list) is another entry, with the uncached bytes.
    let vendor = Some((VENDOR_LIST.as_bytes(), "p-0123456789abcdef"));
    let pv = d.join("plain-vendor");
    spool(&pv, &old, &new, &register, Some(&hints), vendor);
    assert_eq!(run_bin(&pv).status.code(), Some(0));
    let cv = d.join("cached-vendor");
    spool(&cv, &old, &new, &register, Some(&hints), vendor);
    assert_eq!(run_bin_cached(&cv, &cache).status.code(), Some(0));
    assert_eq!(summary_of(&cv)["cache"], "miss");
    assert_eq!(read(&cv, "result.json"), read(&pv, "result.json"));
    assert_eq!(read(&cv, "binding.json"), read(&pv, "binding.json"));
    assert_eq!(cache_entries(&cache).len(), 2);
    // Only entries are written into the cache (no stray temporary files).
    assert!(
        cache_entries(&cache).iter().all(|p| !p
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with('.'))
    );
}

/// A cache folder that cannot be prepared never fails a job: it runs without a cache.
#[test]
fn an_unusable_cache_folder_runs_the_job_without_a_cache() {
    let d = scratch("cache-unusable");
    let (old, new, register, hints) = press(&d);
    let blocker = d.join("not-a-folder");
    std::fs::write(&blocker, b"x").unwrap();
    let j = d.join("job");
    spool(&j, &old, &new, &register, Some(&hints), None);
    let out = run_bin_cached(&j, &blocker.join("cache"));
    assert_eq!(out.status.code(), Some(0));
    assert!(summary_of(&j).get("cache").is_none());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("result cache not used"),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
