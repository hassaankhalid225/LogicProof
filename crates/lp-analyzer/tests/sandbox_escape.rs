//! Regression test of the M8 security review finding F-01 (`docs/security/M8_SECURITY_REVIEW.md`):
//! after `sandbox_job()` reports the sandbox enforced, code running in the confined thread must
//! not be able to change files outside the job folder, the server's resource limits, or read
//! link targets. Each attempt must fail with `EPERM` (seccomp) or `EACCES` (Landlock).
//!
//! The test re-runs its own binary as the "analyzer" (child) so that the sandbox, which is
//! irreversible, never confines the test runner. The reviewer's proof of concept also tried
//! `setpriority`, `shmget` and `setxattr`; this crate forbids `unsafe`, so those calls are
//! covered by the filter-table test in `src/sandbox.rs` (`f01_calls_are_in_the_filter`) and
//! by the external proof-of-concept run recorded in the review's fix status.
//!
//! Linux only. Skips (passes with a note) where the sandbox cannot be enforced.
#![cfg(target_os = "linux")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::print_stderr,
    reason = "integration test"
)]

use std::os::unix::fs::{MetadataExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::process::Command;

const CHILD_ENV: &str = "LP_ANALYZER_ESCAPE_CHILD";
const CHILD_TEST: &str = "escape_attempts_in_the_confined_child";

fn outcome<T>(r: std::io::Result<T>) -> String {
    match r {
        Ok(_) => "ok".to_owned(),
        Err(e) => match e.raw_os_error() {
            Some(1) => "EPERM".to_owned(),
            Some(13) => "EACCES".to_owned(),
            Some(n) => format!("errno {n}"),
            None => e.kind().to_string(),
        },
    }
}

/// The child: confine, then try to escape. Prints `name=outcome` lines.
#[test]
fn escape_attempts_in_the_confined_child() {
    let Ok(base) = std::env::var(CHILD_ENV) else {
        return; // Only meaningful when started by the parent test below.
    };
    let base = PathBuf::from(base);
    let job = base.join("job");
    let report = lp_analyzer::sandbox_job(&job, &lp_analyzer::RunOptions::default());
    println!("enforced={}", report.enforced);
    if !report.enforced {
        println!("gaps={}", report.gaps().join("; "));
        return;
    }
    let victim = base.join("victim.key");
    let parent = i32::try_from(std::os::unix::process::parent_id()).unwrap();
    // `stat` stays possible: Landlock does not restrict metadata reads (documented residual).
    let owner = std::fs::metadata(&victim).map(|m| (m.uid(), m.gid())).ok();
    let attempts: Vec<(&str, String)> = vec![
        ("read", outcome(std::fs::read(&victim))),
        (
            "chmod",
            outcome(std::fs::set_permissions(
                &victim,
                std::fs::Permissions::from_mode(0o644),
            )),
        ),
        (
            "chmod-dir",
            outcome(std::fs::set_permissions(
                &base,
                std::fs::Permissions::from_mode(0o777),
            )),
        ),
        (
            "chown",
            outcome(std::os::unix::fs::chown(
                &victim,
                owner.map(|o| o.0),
                owner.map(|o| o.1),
            )),
        ),
        (
            "lchown",
            outcome(std::os::unix::fs::lchown(
                &victim,
                owner.map(|o| o.0),
                owner.map(|o| o.1),
            )),
        ),
        ("readlink", outcome(std::fs::read_link("/proc/self/exe"))),
        (
            "prlimit-parent-fsize",
            outcome(rlimit::prlimit(
                parent,
                rlimit::Resource::FSIZE,
                Some((1, 1)),
                None,
            )),
        ),
        (
            "prlimit-parent-nofile",
            outcome(rlimit::prlimit(
                parent,
                rlimit::Resource::NOFILE,
                Some((3, 3)),
                None,
            )),
        ),
        (
            "prlimit-parent-read",
            outcome(rlimit::prlimit(
                parent,
                rlimit::Resource::NOFILE,
                None,
                Some((&mut 0, &mut 0)),
            )),
        ),
        (
            "write-outside",
            outcome(std::fs::write(base.join("planted"), b"x")),
        ),
    ];
    for (name, r) in &attempts {
        println!("attempt {name}={r}");
    }
    // Own limits stay usable (the analyzer's own process).
    println!(
        "own-prlimit={}",
        outcome(rlimit::prlimit(
            0,
            rlimit::Resource::NOFILE,
            None,
            Some((&mut 0, &mut 0))
        ))
    );
}

fn scratch() -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lp-analyzer-escape");
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("job/out.tmp")).unwrap();
    d
}

fn limit(r: rlimit::Resource) -> (u64, u64) {
    rlimit::getrlimit(r).unwrap()
}

#[test]
fn a_confined_analyzer_cannot_touch_files_or_limits_outside_its_job() {
    if std::env::var(CHILD_ENV).is_ok() {
        return;
    }
    let base = scratch();
    let victim = base.join("victim.key");
    std::fs::write(&victim, "SECRET KEY MATERIAL (test)").unwrap();
    std::fs::set_permissions(&victim, std::fs::Permissions::from_mode(0o600)).unwrap();
    let base_mode = std::fs::metadata(&base).unwrap().permissions().mode() & 0o7777;
    let before = (
        limit(rlimit::Resource::FSIZE),
        limit(rlimit::Resource::NOFILE),
    );
    let out = Command::new(std::env::current_exe().unwrap())
        .args([CHILD_TEST, "--exact", "--nocapture", "--test-threads=1"])
        .env(CHILD_ENV, &base)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    assert!(
        out.status.success(),
        "child failed:\n{text}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    if text.contains("enforced=false") {
        eprintln!("note: analyzer sandbox not enforceable here; escape test skipped:\n{text}");
        return;
    }
    assert!(text.contains("enforced=true"), "{text}");
    let get = |name: &str| -> String {
        let key = format!("attempt {name}=");
        text.lines()
            .find_map(|l| l.strip_prefix(&key))
            .unwrap_or_else(|| panic!("no line for {name}:\n{text}"))
            .to_owned()
    };
    // Landlock refuses reads and writes outside the job folder.
    assert_eq!(get("read"), "EACCES", "{text}");
    assert_eq!(get("write-outside"), "EACCES", "{text}");
    // seccomp refuses attribute changes, link reads and other processes' limits (F-01).
    for name in [
        "chmod",
        "chmod-dir",
        "chown",
        "lchown",
        "readlink",
        "prlimit-parent-fsize",
        "prlimit-parent-nofile",
        "prlimit-parent-read",
    ] {
        assert_eq!(get(name), "EPERM", "{name}:\n{text}");
    }
    assert!(text.contains("own-prlimit=ok"), "{text}");
    // And nothing changed on this side.
    assert_eq!(
        std::fs::metadata(&victim).unwrap().permissions().mode() & 0o777,
        0o600
    );
    assert_eq!(
        std::fs::metadata(&base).unwrap().permissions().mode() & 0o7777,
        base_mode
    );
    assert!(!base.join("planted").exists());
    assert_eq!(
        (
            limit(rlimit::Resource::FSIZE),
            limit(rlimit::Resource::NOFILE)
        ),
        before
    );
    let _ = std::fs::remove_dir_all(&base);
}
