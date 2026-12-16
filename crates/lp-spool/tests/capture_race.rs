//! Regression test of the M8 security review finding F-06 (`docs/security/M8_SECURITY_REVIEW.md`):
//! a folder below the input root that is swapped for a symbolic link while the capture walks
//! must never lead the capture (or a path resolved below the root) outside the root.
//!
//! The reviewer's proof of concept swapped `sub` (a folder) and a link to an outside folder with plain
//! renames and hit after about 700 captures; here the swap uses `renameat2(RENAME_EXCHANGE)`,
//! which flips the two names atomically, so every capture races. Linux only.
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

use lp_spool::{BeneathError, InputRoot, Limits, NodeKind};

fn scratch(name: &str) -> PathBuf {
    let d = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-spool-race-{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// `inputs/proj/old/{sub/ok.st, f000..f049}` and `outside/server.key`; `inputs/proj/old/swap`
/// is a link to `outside` that the swapper exchanges with `sub`.
fn setup(w: &Path) -> (PathBuf, PathBuf) {
    let root = w.join("inputs");
    let old = root.join("proj/old");
    let outside = w.join("outside");
    std::fs::create_dir_all(old.join("sub")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(old.join("sub/ok.st"), "harmless").unwrap();
    std::fs::write(outside.join("server.key"), "not really a key (test)").unwrap();
    for i in 0..50 {
        std::fs::write(old.join(format!("f{i:03}.txt")), "x").unwrap();
    }
    std::os::unix::fs::symlink(&outside, old.join("swap")).unwrap();
    (root, old)
}

fn swapper(old: PathBuf, stop: Arc<AtomicBool>) -> std::thread::JoinHandle<u64> {
    std::thread::spawn(move || {
        let mut n = 0_u64;
        while !stop.load(Ordering::Relaxed) {
            rustix::fs::renameat_with(
                rustix::fs::CWD,
                old.join("sub"),
                rustix::fs::CWD,
                old.join("swap"),
                rustix::fs::RenameFlags::EXCHANGE,
            )
            .unwrap();
            n += 1;
        }
        n
    })
}

#[test]
fn a_folder_swapped_for_a_link_is_never_followed() {
    let w = scratch("capture");
    let (root, old) = setup(&w);
    let input = InputRoot::open(&root).unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let t = swapper(old.clone(), Arc::clone(&stop));
    let blobs = w.join("blobs");
    let mut captures = 0_u32;
    let mut saw_sub_dir = 0_u32;
    let mut resolved = 0_u32;
    while captures < 600 {
        let _ = std::fs::remove_dir_all(&blobs);
        std::fs::create_dir_all(&blobs).unwrap();
        // The folder itself, opened below the root as the server does.
        let dir = input.open_dir(&["proj", "old"]).unwrap();
        let tree = lp_spool::capture_dir(&dir, &blobs, &Limits::DEFAULT).unwrap();
        assert!(
            !tree.nodes.iter().any(|n| n.name == "server.key"),
            "capture {captures}: a file outside the input root was copied"
        );
        if tree
            .nodes
            .iter()
            .any(|n| n.name == "sub" && matches!(n.entry, NodeKind::Dir { .. }))
        {
            saw_sub_dir += 1;
        }
        // Resolving a path through the swapped name never leaves the root either.
        match input.read_file(&["proj", "old", "sub", "server.key"], 1 << 20) {
            Err(BeneathError::Symlink | BeneathError::NotFound) => {}
            Ok(b) => panic!("read outside the root: {}", String::from_utf8_lossy(&b)),
            Err(e) => panic!("unexpected error {e:?}"),
        }
        if input
            .read_file(&["proj", "old", "sub", "ok.st"], 1 << 20)
            .is_ok()
        {
            resolved += 1;
        }
        captures += 1;
    }
    stop.store(true, Ordering::Relaxed);
    let swaps = t.join().unwrap();
    assert!(swaps > 100, "the swapper ran ({swaps} swaps)");
    assert!(captures > 10);
    // Both states were seen: the test raced for real.
    assert!(saw_sub_dir > 0 && resolved > 0, "{saw_sub_dir} {resolved}");
    let _ = std::fs::remove_dir_all(&w);
}

#[test]
fn paths_below_the_root_refuse_links_and_wrong_kinds() {
    let w = scratch("resolve");
    let (root, old) = setup(&w);
    std::os::unix::fs::symlink(old.join("f000.txt"), old.join("filelink")).unwrap();
    let input = InputRoot::open(&root).unwrap();
    assert!(input.open_dir(&["proj", "old", "sub"]).is_ok());
    assert_eq!(
        input.open_dir(&["proj", "old", "swap"]).unwrap_err(),
        BeneathError::Symlink
    );
    assert_eq!(
        input
            .read_file(&["proj", "old", "swap", "server.key"], 100)
            .unwrap_err(),
        BeneathError::Symlink
    );
    assert_eq!(
        input
            .read_file(&["proj", "old", "filelink"], 100)
            .unwrap_err(),
        BeneathError::Symlink
    );
    assert_eq!(
        input.open_dir(&["proj", "old", "f000.txt"]).unwrap_err(),
        BeneathError::Kind
    );
    assert_eq!(
        input.read_file(&["proj", "old", "sub"], 100).unwrap_err(),
        BeneathError::Kind
    );
    assert_eq!(
        input.open_dir(&["proj", "nope"]).unwrap_err(),
        BeneathError::NotFound
    );
    assert_eq!(
        input
            .read_file(&["proj", "old", "f000.txt", "x"], 100)
            .unwrap_err(),
        BeneathError::NotFound
    );
    for bad in ["..", ".", "", "a/b"] {
        assert_eq!(
            input.open_dir(&["proj", bad]).unwrap_err(),
            BeneathError::Invalid
        );
    }
    assert_eq!(
        input
            .read_file(&["proj", "old", "f000.txt"], 0)
            .unwrap_err(),
        BeneathError::TooLarge
    );
    assert_eq!(
        input.read_file(&["proj", "old", "f000.txt"], 1).unwrap(),
        b"x"
    );
    let _ = std::fs::remove_dir_all(&w);
}
