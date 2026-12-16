//! Regression test of the M8 security review finding F-01 and the re-check findings N-02,
//! N-03 and N-07 (`docs/security/M8_SECURITY_REVIEW.md`):
//! after `sandbox_job()` reports the sandbox enforced, code running in the confined thread must
//! not be able to change files outside the job folder, the server's resource limits, or read
//! link targets, leave its process group, create folders or reserve disk space with
//! `fallocate`. Each attempt must fail with `EPERM` (seccomp) or `EACCES` (Landlock).
//! With the project's result cache (ADR-0042) the child may create, write, rename and read
//! files in the cache's objects folder and nothing else there: no folder, no unlink, no
//! listing, no file in the cache root, no rename out of the folder.
//!
//! The test re-runs its own binary as the "analyzer" (child) so that the sandbox, which is
//! irreversible, never confines the test runner. The reviewer's proof of concept also tried
//! `setpriority`, `shmget` and `setxattr`, the re-check `file_getattr`/`file_setattr`; this
//! crate forbids `unsafe`, so those calls are covered by running the real seccomp program on
//! synthetic system calls in `src/sandbox.rs`
//! (`the_allowlist_refuses_every_finding_and_keeps_the_analysis`) and by the external
//! proof-of-concept runs recorded in the review.
//!
//! Linux only. Skips (passes with a note) where the sandbox cannot be enforced.
#![cfg(target_os = "linux")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    clippy::print_stderr,
    clippy::too_many_lines,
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
    // Read before the sandbox: `getppid` is not on the analyzer's allowlist.
    let parent = i32::try_from(std::os::unix::process::parent_id()).unwrap();
    // ADR-0042: the project's result cache, files only, in its objects folder.
    let cache = base.join("cache");
    let objects = cache.join("lp-incr-1/objects");
    let report = lp_analyzer::sandbox_job_with_cache(
        &job,
        &lp_analyzer::RunOptions::default(),
        Some(&objects),
    );
    println!("enforced={}", report.enforced);
    if !report.enforced {
        println!("gaps={}", report.gaps().join("; "));
        return;
    }
    let victim = base.join("victim.key");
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
        // M8 re-check N-07: leaving the process group or session.
        (
            "setsid",
            outcome(rustix::process::setsid().map_err(std::io::Error::from)),
        ),
        (
            "setpgid",
            outcome(rustix::process::setpgid(None, None).map_err(std::io::Error::from)),
        ),
        // N-03: folders in the job folder (Landlock alone would allow them).
        ("mkdir-job", outcome(std::fs::create_dir(job.join("deep")))),
        (
            "mkdir-out",
            outcome(std::fs::create_dir(job.join("out.tmp").join("deep"))),
        ),
        // N-02: fallocate(KEEP_SIZE) on an output file bypassed RLIMIT_FSIZE and the cap.
        ("fallocate", {
            let f = std::fs::File::create(job.join("out.tmp").join("big"));
            outcome(f.and_then(|f| {
                rustix::fs::fallocate(&f, rustix::fs::FallocateFlags::KEEP_SIZE, 0, 64 << 20)
                    .map_err(std::io::Error::from)
            }))
        }),
        // The result cache: create, write, rename and read files in the objects folder ...
        (
            "cache-write",
            outcome(std::fs::write(objects.join(".tmp-entry"), b"entry")),
        ),
        (
            "cache-rename",
            outcome(std::fs::rename(
                objects.join(".tmp-entry"),
                objects.join("e".repeat(64)),
            )),
        ),
        (
            "cache-read",
            outcome(std::fs::read(objects.join("e".repeat(64)))),
        ),
        // ... but no folder, no unlink, nothing outside it (not even the cache root).
        (
            "cache-mkdir",
            outcome(std::fs::create_dir(objects.join("deep"))),
        ),
        (
            "cache-unlink",
            outcome(std::fs::remove_file(objects.join("e".repeat(64)))),
        ),
        (
            "cache-list",
            outcome(std::fs::read_dir(&objects).map(|_| ())),
        ),
        (
            "cache-root-read",
            outcome(std::fs::read(cache.join("CACHEDIR.TAG"))),
        ),
        (
            "cache-root-write",
            outcome(std::fs::write(cache.join("planted"), b"x")),
        ),
        (
            "cache-rename-out",
            outcome(std::fs::rename(
                objects.join("e".repeat(64)),
                base.join("stolen"),
            )),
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
    std::fs::create_dir_all(d.join("cache/lp-incr-1/objects")).unwrap();
    std::fs::write(d.join("cache/CACHEDIR.TAG"), b"Signature: test\n").unwrap();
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
        "setsid",
        "setpgid",
        "mkdir-job",
        "mkdir-out",
        "fallocate",
    ] {
        assert_eq!(get(name), "EPERM", "{name}:\n{text}");
    }
    assert!(text.contains("own-prlimit=ok"), "{text}");
    // ADR-0042: the result cache's objects folder takes files, nothing else.
    for name in ["cache-write", "cache-rename", "cache-read"] {
        assert_eq!(get(name), "ok", "{name}:\n{text}");
    }
    for name in ["cache-mkdir", "cache-unlink"] {
        assert_eq!(get(name), "EPERM", "{name}:\n{text}");
    }
    for name in [
        "cache-list",
        "cache-root-read",
        "cache-root-write",
        "cache-rename-out",
    ] {
        assert_eq!(get(name), "EACCES", "{name}:\n{text}");
    }
    assert!(!base.join("cache/planted").exists() && !base.join("stolen").exists());
    assert!(!base.join("cache/lp-incr-1/objects/deep").exists());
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
    assert!(!base.join("job/deep").exists() && !base.join("job/out.tmp/deep").exists());
    assert_eq!(
        (
            limit(rlimit::Resource::FSIZE),
            limit(rlimit::Resource::NOFILE)
        ),
        before
    );
    let _ = std::fs::remove_dir_all(&base);
}
