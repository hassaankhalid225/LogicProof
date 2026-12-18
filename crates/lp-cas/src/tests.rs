//! Unit and property tests of the content-addressed store (CAS-01..CAS-11).

use std::path::PathBuf;
use std::sync::Arc;

use proptest::prelude::*;

use super::*;

/// A fresh, empty folder below `<temp>/lp-cas-tests/<pid>/`. The tests cannot remove their
/// folders themselves (a store outlives the statement that names its folder), so the first call
/// of each test process removes the folders of test processes that have ended (Linux: no
/// `/proc/<pid>`); elsewhere they stay, in one place.
fn fresh(name: &str) -> PathBuf {
    static N: AtomicU64 = AtomicU64::new(0);
    static SWEEP: std::sync::Once = std::sync::Once::new();
    let root = std::env::temp_dir().join("lp-cas-tests");
    SWEEP.call_once(|| {
        if cfg!(target_os = "linux") {
            for e in fs::read_dir(&root).into_iter().flatten().flatten() {
                let pid = e.file_name().to_string_lossy().into_owned();
                let ended = pid.parse::<u32>().is_ok_and(|p| {
                    p != std::process::id() && !Path::new(&format!("/proc/{p}")).exists()
                });
                if ended {
                    let _ = fs::remove_dir_all(e.path());
                }
            }
        }
    });
    let d = root
        .join(std::process::id().to_string())
        .join(format!("{name}-{}", N.fetch_add(1, Ordering::Relaxed)));
    let _ = fs::remove_dir_all(&d);
    if let Some(parent) = d.parent() {
        let _ = fs::create_dir_all(parent);
    }
    d
}

#[test]
fn key_is_plain_sha256_of_the_uncompressed_bytes() {
    let s = Store::open(&fresh("abc")).unwrap();
    // FIPS 180-2 test vector: SHA-256("abc"), what `printf abc | sha256sum` prints.
    let k = s.put(b"abc", Compression::Zstd).unwrap();
    assert_eq!(
        k.to_hex(),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(s.get(&k).unwrap(), b"abc");
}

#[test]
fn layout_is_fanout_folder_and_62_hex_digits() {
    let root = fresh("layout");
    let s = Store::open(&root).unwrap();
    let data = vec![b'x'; 4096];
    let k = s.put(&data, Compression::None).unwrap();
    let hex = k.to_hex();
    let p = root.join("objects").join(&hex[..2]).join(&hex[2..]);
    assert_eq!(fs::read(&p).unwrap(), data);
    // The raw file can be checked with any SHA-256 tool.
    assert_eq!(lp_canon::sha256(&fs::read(&p).unwrap()), k);
    let k2 = s
        .put(b"y".repeat(4096).as_slice(), Compression::Zstd)
        .unwrap();
    let hex2 = k2.to_hex();
    let pz = root
        .join("objects")
        .join(&hex2[..2])
        .join(format!("{}.zst", &hex2[2..]));
    let frame = fs::read(&pz).unwrap();
    assert!(frame.len() < 4096, "compressed at rest");
    assert_eq!(s.encoding(&k2).unwrap(), Some(Encoding::Zstd));
}

#[test]
fn auto_compresses_only_when_it_helps() {
    let s = Store::open(&fresh("auto")).unwrap();
    let small = s.put(b"short", Compression::Auto).unwrap();
    assert_eq!(s.encoding(&small).unwrap(), Some(Encoding::Raw));
    let text = b"{\"schema\":\"x\",\"items\":[1,2,3]}".repeat(100);
    let big = s.put(&text, Compression::Auto).unwrap();
    assert_eq!(s.encoding(&big).unwrap(), Some(Encoding::Zstd));
    // Incompressible bytes stay raw.
    let mut noise = Vec::new();
    let mut x: u32 = 0x1234_5678;
    for _ in 0..4096 {
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        noise.push(x.to_le_bytes()[0]);
    }
    let n = s.put(&noise, Compression::Auto).unwrap();
    assert_eq!(s.encoding(&n).unwrap(), Some(Encoding::Raw));
}

#[test]
fn second_put_is_a_no_op_and_keeps_the_first_encoding() {
    let s = Store::open(&fresh("noop")).unwrap();
    let data = b"same bytes ".repeat(200);
    let a = s.put(&data, Compression::None).unwrap();
    let b = s.put(&data, Compression::Zstd).unwrap();
    assert_eq!(a, b);
    assert_eq!(s.encoding(&a).unwrap(), Some(Encoding::Raw));
    assert_eq!(s.list().unwrap(), vec![a]);
}

#[test]
fn invalid_keys_never_name_a_path() {
    let s = Store::open(&fresh("keys")).unwrap();
    for bad in [
        "",
        "../../etc/passwd",
        "ab/../../x",
        &"A".repeat(64),
        &"0".repeat(63),
        &"0".repeat(65),
        &format!("{}/", "0".repeat(63)),
    ] {
        assert!(
            matches!(s.get_hex(bad), Err(CasError::InvalidKey(_))),
            "{bad:?}"
        );
    }
    assert!(matches!(
        s.get_hex(&"0".repeat(64)),
        Err(CasError::NotFound(_))
    ));
}

#[test]
fn corrupt_objects_are_never_returned_and_fsck_names_them() {
    let root = fresh("corrupt");
    let s = Store::open(&root).unwrap();
    let k = s.put(b"evidence", Compression::None).unwrap();
    let p = s.object_path(&k, Encoding::Raw);
    fs::write(&p, b"evidencE").unwrap();
    assert!(matches!(s.get(&k), Err(CasError::Integrity { .. })));
    let r = s.fsck().unwrap();
    assert!(!r.is_clean());
    assert_eq!(r.problems.len(), 1);
    assert_eq!(r.problems[0].kind, ProblemKind::Corrupt);
    assert_eq!(r.problems[0].path, p);
    // put repairs a damaged copy with the right bytes.
    s.put(b"evidence", Compression::None).unwrap();
    assert_eq!(s.get(&k).unwrap(), b"evidence");
    assert!(s.fsck().unwrap().is_clean());
}

/// CAS-11: a `put` in one encoding removes a damaged copy in the other encoding (proven
/// damaged: its content does not match the key), and keeps an intact one.
#[test]
fn put_removes_only_a_damaged_copy_in_the_other_encoding() {
    let s = Store::open(&fresh("other-encoding")).unwrap();
    let bytes = b"y".repeat(4000);
    // A damaged raw copy, then a put as zstd: the raw copy goes.
    let k = s.put(&bytes, Compression::None).unwrap();
    let raw = s.object_path(&k, Encoding::Raw);
    let mut bad = bytes.clone();
    bad[0] = b'Y';
    fs::write(&raw, &bad).unwrap();
    s.put(&bytes, Compression::Zstd).unwrap();
    assert!(!raw.exists(), "the damaged raw copy is removed");
    assert_eq!(s.get(&k).unwrap(), bytes);
    // An intact raw copy next to the zstd one stays (a harmless duplicate).
    fs::write(&raw, &bytes).unwrap();
    fs::remove_file(s.object_path(&k, Encoding::Zstd)).unwrap();
    s.put(&bytes, Compression::Zstd).unwrap();
    assert!(raw.exists(), "an intact copy in the other encoding is kept");
    assert_eq!(s.get(&k).unwrap(), bytes);
}

#[test]
fn trailing_bytes_after_a_frame_are_an_integrity_error() {
    let s = Store::open(&fresh("trail")).unwrap();
    let k = s.put(&b"z".repeat(2000), Compression::Zstd).unwrap();
    let p = s.object_path(&k, Encoding::Zstd);
    let mut b = fs::read(&p).unwrap();
    b.push(0);
    fs::write(&p, &b).unwrap();
    assert!(matches!(s.get(&k), Err(CasError::Integrity { .. })));
    assert_eq!(s.fsck().unwrap().problems[0].kind, ProblemKind::Corrupt);
}

#[test]
fn leftovers_of_an_interrupted_write_are_harmless_and_reported() {
    let root = fresh("crash");
    let s = Store::open(&root).unwrap();
    let k = s.put(b"complete", Compression::None).unwrap();
    // A crash between write and rename leaves a partial temporary file, never a partial object.
    fs::write(root.join("tmp").join(format!("{k}.1-0.tmp")), b"compl").unwrap();
    assert_eq!(s.get(&k).unwrap(), b"complete");
    let r = s.fsck().unwrap();
    assert!(r.is_clean());
    assert_eq!(r.objects, 1);
    assert_eq!(r.problems.len(), 1);
    assert_eq!(r.problems[0].kind, ProblemKind::Leftover);
    assert_eq!(s.remove_leftovers().unwrap(), 1);
    assert!(s.fsck().unwrap().problems.is_empty());
}

#[test]
fn stray_files_and_duplicates_are_reported() {
    let root = fresh("stray");
    let s = Store::open(&root).unwrap();
    let k = s.put(&b"dup".repeat(300), Compression::None).unwrap();
    // Same content also compressed: a duplicate, still intact.
    let frame = zstd_compress(&b"dup".repeat(300)).unwrap();
    fs::write(s.object_path(&k, Encoding::Zstd), frame).unwrap();
    fs::write(root.join("objects").join("README"), b"x").unwrap();
    fs::create_dir_all(root.join("objects").join("zz")).unwrap();
    let hex = k.to_hex();
    fs::write(
        root.join("objects").join(&hex[..2]).join("not-an-object"),
        b"x",
    )
    .unwrap();
    let r = s.fsck().unwrap();
    let kinds: Vec<_> = r.problems.iter().map(|p| p.kind).collect();
    assert!(kinds.contains(&ProblemKind::Duplicate), "{kinds:?}");
    assert_eq!(
        kinds.iter().filter(|k| **k == ProblemKind::Stray).count(),
        3,
        "{kinds:?}"
    );
    assert!(!r.is_clean());
}

#[cfg(unix)]
#[test]
fn links_are_refused_everywhere() {
    use std::os::unix::fs::symlink;
    let outside = fresh("outside");
    fs::create_dir_all(&outside).unwrap();
    fs::write(outside.join("secret"), b"abc").unwrap();
    // Root is a link.
    let link_root = fresh("linkroot");
    symlink(&outside, &link_root).unwrap();
    assert!(matches!(Store::open(&link_root), Err(CasError::Link(_))));
    // An object file replaced by a link to a file with the right content is still refused.
    let root = fresh("linkobj");
    let s = Store::open(&root).unwrap();
    let k = key_of(b"abc");
    let p = s.object_path(&k, Encoding::Raw);
    fs::create_dir_all(p.parent().unwrap()).unwrap();
    symlink(outside.join("secret"), &p).unwrap();
    assert!(matches!(s.get(&k), Err(CasError::Link(_))));
    assert!(
        s.fsck()
            .unwrap()
            .problems
            .iter()
            .any(|x| x.kind == ProblemKind::Link)
    );
    // put_file refuses a link.
    let lf = fresh("linkfile");
    symlink(outside.join("secret"), &lf).unwrap();
    assert!(matches!(
        s.put_file(&lf, Compression::None),
        Err(CasError::Link(_))
    ));
    // A fan-out folder that is a link is refused for writing.
    let root2 = fresh("linkfan");
    let s2 = Store::open(&root2).unwrap();
    let k2 = key_of(b"other");
    let hex2 = k2.to_hex();
    symlink(&outside, root2.join("objects").join(&hex2[..2])).unwrap();
    assert!(matches!(
        s2.put(b"other", Compression::None),
        Err(CasError::Link(_))
    ));
    assert!(!outside.join(&hex2[2..]).exists());
}

#[test]
fn size_limit_applies_to_put_and_get() {
    let s = Store::open(&fresh("limit"))
        .unwrap()
        .with_max_object_bytes(100);
    assert!(matches!(
        s.put(&[0; 101], Compression::None),
        Err(CasError::TooLarge { .. })
    ));
    let k = s.put(&[0; 100], Compression::Zstd).unwrap();
    assert_eq!(s.get(&k).unwrap().len(), 100);
    // A frame that decodes to more than the limit (a decompression bomb) is refused.
    let big = Store::open(&fresh("bomb")).unwrap();
    let kb = big.put(&vec![0; 100_000], Compression::Zstd).unwrap();
    let small = Store::open(big.root()).unwrap().with_max_object_bytes(1000);
    assert!(matches!(
        small.get(&kb),
        Err(CasError::TooLarge { .. } | CasError::Integrity { .. })
    ));
}

#[test]
fn put_file_stores_the_file_content() {
    let s = Store::open(&fresh("file")).unwrap();
    let f = fresh("plain");
    fs::write(&f, b"file content").unwrap();
    let k = s.put_file(&f, Compression::Auto).unwrap();
    assert_eq!(k, key_of(b"file content"));
    assert!(s.contains(&k));
    let dir = fresh("dir");
    fs::create_dir_all(&dir).unwrap();
    assert!(matches!(
        s.put_file(&dir, Compression::Auto),
        Err(CasError::NotRegular(..))
    ));
}

#[test]
fn existing_uncompressed_server_objects_are_read() {
    // lp-server wrote `objects/ab/<62 hex>` with the raw bytes before this crate existed.
    let root = fresh("legacy");
    let data = b"{\"schema\":\"legacy\"}";
    let k = key_of(data);
    let hex = k.to_hex();
    fs::create_dir_all(root.join("objects").join(&hex[..2])).unwrap();
    fs::write(root.join("objects").join(&hex[..2]).join(&hex[2..]), data).unwrap();
    let s = Store::open(&root).unwrap();
    assert_eq!(s.get(&k).unwrap(), data);
    assert!(s.fsck().unwrap().is_clean());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// CAS-01: any bytes, any compression: the key is the SHA-256 of the bytes, the same for
    /// every compression, and the bytes read back unchanged.
    #[test]
    fn roundtrip_and_key_independent_of_compression(
        data in proptest::collection::vec(any::<u8>(), 0..3000),
        repeat in 1usize..4,
    ) {
        let data: Vec<u8> = data.repeat(repeat);
        let mut keys = Vec::new();
        for c in [Compression::None, Compression::Zstd, Compression::Auto] {
            let s = Store::open(&fresh("prop")).unwrap();
            let k = s.put(&data, c).unwrap();
            prop_assert_eq!(k, lp_canon::sha256(&data));
            prop_assert_eq!(s.get(&k).unwrap(), data.clone());
            keys.push(k);
        }
        prop_assert!(keys.windows(2).all(|w| w[0] == w[1]));
    }

    /// CAS-04: any change of any stored byte is an integrity error on read and a serious
    /// problem in fsck, except a change inside a compressed frame that still decodes to exactly
    /// the original bytes; bytes that differ from the key are never returned.
    #[test]
    fn any_stored_byte_flip_is_detected(
        data in proptest::collection::vec(any::<u8>(), 1..600),
        zstd in any::<bool>(),
        pos in any::<prop::sample::Index>(),
        mask in 1u8..=255,
    ) {
        let s = Store::open(&fresh("flip")).unwrap();
        let data = data.repeat(3);
        let c = if zstd { Compression::Zstd } else { Compression::None };
        let k = s.put(&data, c).unwrap();
        let enc = s.encoding(&k).unwrap().unwrap();
        let p = s.object_path(&k, enc);
        let mut stored = fs::read(&p).unwrap();
        let i = pos.index(stored.len());
        stored[i] ^= mask;
        fs::write(&p, &stored).unwrap();
        match s.get(&k) {
            // A flip inside a Zstandard frame can leave the decoded content unchanged (e.g. a
            // header bit with no effect): then the object is still exactly what its key says.
            Ok(b) => {
                prop_assert!(enc == Encoding::Zstd, "raw object returned after a flip");
                prop_assert_eq!(b, data);
                prop_assert!(s.fsck().unwrap().is_clean());
            }
            Err(CasError::Integrity { .. } | CasError::TooLarge { .. }) => {
                prop_assert!(!s.fsck().unwrap().is_clean());
            }
            Err(e) => prop_assert!(false, "unexpected error {e}"),
        }
    }

    /// CAS-05: truncation of a stored object at any length is detected.
    #[test]
    fn truncation_is_detected(
        data in proptest::collection::vec(any::<u8>(), 2..400),
        zstd in any::<bool>(),
        cut in any::<prop::sample::Index>(),
    ) {
        let s = Store::open(&fresh("cut")).unwrap();
        let c = if zstd { Compression::Zstd } else { Compression::None };
        let k = s.put(&data, c).unwrap();
        let enc = s.encoding(&k).unwrap().unwrap();
        let p = s.object_path(&k, enc);
        let stored = fs::read(&p).unwrap();
        let n = cut.index(stored.len());
        fs::write(&p, &stored[..n]).unwrap();
        prop_assert!(s.get(&k).is_err());
        prop_assert!(!s.fsck().unwrap().is_clean());
    }
}

/// Bytes every concurrent writer stores: `rounds` objects, each written by every writer.
fn shared_objects(rounds: usize) -> Vec<Vec<u8>> {
    (0..rounds)
        .map(|i| format!("{{\"object\":{i},\"pad\":\"{}\"}}", "ab".repeat(400)).into_bytes())
        .collect()
}

/// After concurrent writers: every object reads back intact, `fsck` finds nothing serious and
/// no write left a temporary file.
fn assert_store_whole(root: &Path, objects: &[Vec<u8>]) {
    let s = Store::open(root).unwrap();
    for b in objects {
        assert_eq!(&s.get(&key_of(b)).unwrap(), b);
    }
    let r = s.fsck().unwrap();
    assert!(r.is_clean(), "{:?}", r.problems);
    assert!(
        r.problems.iter().all(|p| p.kind == ProblemKind::Duplicate),
        "{:?}",
        r.problems
    );
    assert_eq!(fs::read_dir(root.join("tmp")).unwrap().count(), 0);
}

/// CAS-11: several writers (own `Store` each, as separate server processes have) store the
/// same objects at the same time (in lock step, object by object), half of them raw and half
/// compressed. Every object stays
/// readable: a writer never removes an intact copy another writer has just put in place.
#[test]
fn concurrent_writers_of_the_same_objects_keep_one_intact_copy() {
    let root = fresh("concurrent-threads");
    Store::open(&root).unwrap();
    let objects = Arc::new(shared_objects(64));
    let start = Arc::new(std::sync::Barrier::new(8));
    let writers: Vec<_> = (0..8)
        .map(|w| {
            let (root, objects, start) = (root.clone(), Arc::clone(&objects), Arc::clone(&start));
            std::thread::spawn(move || {
                let s = Store::open(&root).unwrap();
                let c = if w % 2 == 0 {
                    Compression::None
                } else {
                    Compression::Zstd
                };
                let mut failed = Vec::new();
                for b in objects.iter() {
                    // All writers pass `put`'s "already stored?" check together.
                    start.wait();
                    if let Err(e) = s.put(b, c) {
                        failed.push(e.to_string());
                    }
                }
                failed
            })
        })
        .collect();
    for w in writers {
        let failed = w.join().unwrap();
        assert!(failed.is_empty(), "{failed:?}");
    }
    assert_store_whole(&root, &objects);
}

/// The writer run by [`concurrent_processes_write_one_store`] in child processes (ignored
/// when run directly).
#[test]
#[ignore = "run as a child process by concurrent_processes_write_one_store"]
#[allow(
    clippy::disallowed_methods,
    reason = "test-only: the parent passes the store folder to its child processes"
)]
fn child_writer() {
    let Some(root) = std::env::var_os("LP_CAS_CHILD_ROOT") else {
        return;
    };
    let zstd = std::env::var("LP_CAS_CHILD_ZSTD").as_deref() == Ok("1");
    let s = Store::open(Path::new(&root)).unwrap();
    let c = if zstd {
        Compression::Zstd
    } else {
        Compression::None
    };
    for b in shared_objects(64) {
        s.put(&b, c).unwrap();
    }
}

/// CAS-11 with real processes: four copies of this test binary write the same objects into
/// one store folder at the same time (process ids, temporary names and renames really race).
#[test]
fn concurrent_processes_write_one_store() {
    let root = fresh("concurrent-processes");
    Store::open(&root).unwrap();
    let exe = std::env::current_exe().unwrap();
    let children: Vec<_> = (0..4)
        .map(|i| {
            std::process::Command::new(&exe)
                .args(["--exact", "tests::child_writer", "--ignored", "--quiet"])
                .env("LP_CAS_CHILD_ROOT", &root)
                .env("LP_CAS_CHILD_ZSTD", if i % 2 == 0 { "0" } else { "1" })
                .spawn()
                .unwrap()
        })
        .collect();
    for mut c in children {
        assert!(c.wait().unwrap().success());
    }
    assert_store_whole(&root, &shared_objects(64));
}

#[test]
fn the_temporary_name_nonce_is_fixed_per_process() {
    assert_eq!(process_nonce(), process_nonce());
}
