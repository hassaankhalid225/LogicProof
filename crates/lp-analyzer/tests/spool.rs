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
    let blobs = job_dir.join(BLOBS_DIR);
    std::fs::create_dir_all(&blobs).unwrap();
    let job = Job {
        schema: lp_spool::job::JOB_SCHEMA.to_owned(),
        tool_version: lp_pipeline::TOOL_VERSION.to_owned(),
        old: lp_spool::capture(old, &blobs, &Limits::DEFAULT).unwrap(),
        new: lp_spool::capture(new, &blobs, &Limits::DEFAULT).unwrap(),
        register: lp_spool::write_blob(&blobs, register).unwrap(),
        hints: hints.map(|h| lp_spool::write_blob(&blobs, h).unwrap()),
        vendor_compare: vendor.map(|(b, by)| lp_spool::job::VendorCompareInput {
            list: lp_spool::write_blob(&blobs, b).unwrap(),
            typed_by: by.to_owned(),
        }),
    };
    let bytes = job.to_bytes().unwrap();
    std::fs::write(job_dir.join(JOB_FILE), &bytes).unwrap();
    (job, lp_canon::sha256(&bytes).to_hex())
}

fn run_bin(job_dir: &Path) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_lp-analyzer"))
        .arg("run")
        .arg(job_dir)
        .env_clear()
        .output()
        .unwrap()
}

/// The in-process pipeline on the folders themselves: what `logicproof impact --json
/// --revalidation [--vendor-compare]` prints (without the newline) and the `logicproof record`
/// binding.
fn direct(
    old: &Path,
    new: &Path,
    register: &[u8],
    hints: Option<&[u8]>,
    vendor: Option<(&[u8], &str)>,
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
    let run = lp_pipeline::analyse(pair, reg, vc, lp_pipeline::Options::default()).unwrap();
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
    assert!(a.entries.iter().any(|e| e.reason.starts_with("symlink")));
    assert!(
        a.entries
            .iter()
            .any(|e| e.reason.starts_with("path-collision"))
    );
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
