//! `FsSource` walks by file descriptor on Unix (M8 security review F-06 and the §9 residual
//! "`lp_intake::FsSource` (CLI only) still walks by path"): a folder or file that is swapped for
//! a symbolic link (or a FIFO) while the walk runs is never followed, and nothing outside the
//! root is read.
//!
//! The race test mirrors `crates/lp-spool/tests/capture_race.rs`: a thread flips a folder and
//! a link to an outside folder with `renameat2(RENAME_EXCHANGE)`, so every walk races. Linux
//! only (the exchange flag).
#![cfg(target_os = "linux")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "integration test"
)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use lp_intake::source::{EntryKind, ReadError};
use lp_intake::{FsSource, IntakeLimits, Source};

const SECRET: &[u8] = b"not really a key (test)";

fn scratch(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-intake-race-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `root/{sub/ok.st, f000..f049.txt}`, `outside/server.key`; `root/swap` is a link to
/// `outside` that the swapper exchanges with `sub`.
fn setup(w: &Path) -> PathBuf {
    let root = w.join("root");
    let outside = w.join("outside");
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(root.join("sub/ok.st"), "harmless").unwrap();
    std::fs::write(outside.join("server.key"), SECRET).unwrap();
    for i in 0..50 {
        std::fs::write(root.join(format!("f{i:03}.txt")), "x").unwrap();
    }
    std::os::unix::fs::symlink(&outside, root.join("swap")).unwrap();
    root
}

fn swapper(root: PathBuf, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<u64> {
    std::thread::spawn(move || {
        let mut n = 0_u64;
        while !stop.load(Ordering::Relaxed) {
            rustix::fs::renameat_with(
                rustix::fs::CWD,
                root.join("sub"),
                rustix::fs::CWD,
                root.join("swap"),
                rustix::fs::RenameFlags::EXCHANGE,
            )
            .unwrap();
            n += 1;
        }
        n
    })
}

fn segs(p: &[&str]) -> Vec<String> {
    p.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn a_folder_swapped_for_a_link_is_never_followed_by_the_walk() {
    let w = scratch("walk");
    let root = setup(&w);
    let secret = lp_canon::sha256(SECRET);
    let stop = Arc::new(AtomicBool::new(false));
    let t = swapper(root.clone(), Arc::clone(&stop));
    let (mut walks, mut read_sub, mut refused) = (0_u32, 0_u32, 0_u32);
    let src = FsSource::new(&root).unwrap();
    while walks < 600 {
        let inv = lp_intake::walk(&src, IntakeLimits::DEFAULT);
        for e in &inv.entries {
            assert!(
                !e.path.contains("server.key") && e.sha256 != Some(secret),
                "walk {walks}: a file outside the root was read: {e:?}"
            );
        }
        if inv
            .entries
            .iter()
            .any(|e| e.path == "sub/ok.st" && e.sha256.is_some())
        {
            read_sub += 1;
        }
        if inv.entries.iter().any(|e| {
            e.reason.starts_with("unreadable-directory") || e.reason.starts_with("changed-while")
        }) {
            refused += 1;
        }
        // A direct read through the swapped name never leaves the root either.
        match src.read(&segs(&["sub", "server.key"]), 1 << 20) {
            Err(ReadError::Changed | ReadError::Io(_)) => {}
            Ok(b) => panic!("read outside the root: {}", String::from_utf8_lossy(&b)),
            Err(e) => panic!("unexpected error {e:?}"),
        }
        if let Ok(list) = src.list(&segs(&["sub"])) {
            assert!(
                list.iter().all(|e| e.name.as_deref() != Ok("server.key")),
                "listed the outside folder"
            );
        }
        walks += 1;
    }
    stop.store(true, Ordering::Relaxed);
    let swaps = t.join().unwrap();
    assert!(swaps > 100, "the swapper ran ({swaps} swaps)");
    // The real folder was read in some walks: the test raced for real.
    assert!(
        read_sub > 0,
        "{read_sub} walks read sub/ok.st, {refused} saw a swap"
    );
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn entries_swapped_after_the_listing_are_refused() {
    let w = scratch("swapped");
    let root = setup(&w);
    std::fs::write(root.join("file.st"), "x").unwrap();
    std::fs::write(root.join("fifo.st"), "x").unwrap();
    let src = FsSource::new(&root).unwrap();
    let listed = src.list(&[]).unwrap();
    let kind = |n: &str| {
        listed
            .iter()
            .find(|e| e.name.as_deref() == Ok(n))
            .unwrap()
            .kind
    };
    assert_eq!(kind("sub"), EntryKind::Dir);
    assert_eq!(kind("swap"), EntryKind::Symlink);
    assert_eq!(kind("file.st"), EntryKind::File { size: 1 });
    // A file replaced by a link to an outside file: refused, not followed.
    std::fs::remove_file(root.join("file.st")).unwrap();
    std::os::unix::fs::symlink(w.join("outside/server.key"), root.join("file.st")).unwrap();
    assert_eq!(
        src.read(&segs(&["file.st"]), 1 << 20).unwrap_err(),
        ReadError::Changed
    );
    // A file replaced by a FIFO: refused without blocking on the open.
    std::fs::remove_file(root.join("fifo.st")).unwrap();
    rustix::fs::mknodat(
        rustix::fs::CWD,
        root.join("fifo.st"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::from_raw_mode(0o600),
        0,
    )
    .unwrap();
    assert_eq!(
        src.read(&segs(&["fifo.st"]), 1 << 20).unwrap_err(),
        ReadError::Changed
    );
    // A folder replaced by a link: neither listed nor read through.
    std::fs::rename(root.join("sub"), w.join("sub-moved")).unwrap();
    std::os::unix::fs::symlink(w.join("outside"), root.join("sub")).unwrap();
    assert!(src.list(&segs(&["sub"])).is_err());
    assert_eq!(
        src.read(&segs(&["sub", "server.key"]), 1 << 20)
            .unwrap_err(),
        ReadError::Changed
    );
    // Names the walk never produces are refused, not resolved.
    for bad in ["..", ".", "", "a/b"] {
        assert!(src.list(&segs(&[bad])).is_err(), "{bad:?}");
        assert!(src.read(&segs(&[bad, "x"]), 10).is_err(), "{bad:?}");
    }
    // Limits still apply, and an ordinary file reads.
    assert_eq!(
        src.read(&segs(&["f000.txt"]), 0).unwrap_err(),
        ReadError::TooLarge
    );
    assert_eq!(src.read(&segs(&["f000.txt"]), 1).unwrap(), b"x");
    let inv = lp_intake::walk(&src, IntakeLimits::DEFAULT);
    assert!(
        inv.entries
            .iter()
            .all(|e| e.sha256 != Some(lp_canon::sha256(SECRET)))
    );
    assert!(
        inv.entries
            .iter()
            .any(|e| e.path == "f000.txt" && e.sha256.is_some())
    );
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn a_root_swapped_for_a_link_is_refused() {
    let w = scratch("root");
    let root = setup(&w);
    let link = w.join("root-link");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    assert!(FsSource::new(&link).is_err());
    // The root is opened once: renaming it afterwards does not redirect the walk.
    let src = FsSource::new(&root).unwrap();
    std::fs::rename(&root, w.join("root-moved")).unwrap();
    std::os::unix::fs::symlink(w.join("outside"), &root).unwrap();
    let inv = lp_intake::walk(&src, IntakeLimits::DEFAULT);
    assert!(inv.entries.iter().any(|e| e.path == "f000.txt"));
    assert!(inv.entries.iter().all(|e| !e.path.contains("server.key")));
    let _ = std::fs::remove_dir_all(&w);
}
