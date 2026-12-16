//! Tamper tests (FR-063): any change of any byte of any file, the manifest or the signed
//! statement, a removed, added or renamed file, or a wrong key makes `verify_pack` fail, and
//! the failing check names the element and path of the file.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests: helpers fail the test on unexpected input"
)]

use std::collections::BTreeMap;

use lp_evidence::pack::{MANIFEST_DSSE, MANIFEST_JSON, PackManifest, file_check_name, verify_pack};
use lp_evidence::{FileSigner, Signer, Status};
use proptest::prelude::*;

use crate::tests::{built, pack_signer};

type Files = BTreeMap<String, Vec<u8>>;

fn failed(files: &Files) -> Vec<String> {
    let (v, _) = verify_pack(files, &pack_signer().public_key());
    assert!(!v.passed());
    v.checks
        .iter()
        .filter(|c| c.status == Status::Failed)
        .map(|c| c.name.clone())
        .collect()
}

/// The check that must fail when `path` is changed.
fn expected(m: &PackManifest, path: &str) -> String {
    match path {
        MANIFEST_JSON => format!("pack.manifest {MANIFEST_JSON}"),
        MANIFEST_DSSE => "pack.signature".to_owned(),
        p => file_check_name(m.files.iter().find(|f| f.path == p).unwrap()),
    }
}

fn assert_named(files: &Files, m: &PackManifest, path: &str, what: &str) {
    let f = failed(files);
    let want = expected(m, path);
    // A changed manifest.dsse.json may fail parsing (signature) or the statement.
    let ok = f.contains(&want)
        || (path == MANIFEST_DSSE && f.iter().any(|n| n.starts_with("pack.")))
        || (path == MANIFEST_JSON && f.iter().any(|n| n == "pack.manifest-form"));
    assert!(ok, "{what} of {path}: expected {want}, failed {f:?}");
}

/// Positions to change in a file of `len` bytes: every byte of files up to 48 bytes, else the
/// first and last 16 bytes and 16 positions spread over the rest. (One verification takes a
/// few milliseconds in a debug build; the property test below adds random positions.)
fn positions(len: usize) -> Vec<usize> {
    if len <= 48 {
        return (0..len).collect();
    }
    let mut p: Vec<usize> = (0..16).chain(len - 16..len).collect();
    let span = len - 32;
    p.extend((0..16).map(|k| 16 + k * span / 16));
    p.sort_unstable();
    p.dedup();
    p
}

#[test]
fn every_byte_change_is_named() {
    let pack = built();
    let m = PackManifest::parse(&pack.files[MANIFEST_JSON]).unwrap();
    let mut tried = 0_usize;
    for (path, bytes) in &pack.files {
        for i in positions(bytes.len()) {
            let mut files = pack.files.clone();
            files.get_mut(path).unwrap()[i] ^= 0x01;
            assert_named(&files, &m, path, &format!("byte {i}"));
            tried += 1;
        }
    }
    assert!(tried > 1_000, "{tried}");
}

#[test]
fn truncation_extension_removal_and_renaming_are_named() {
    let pack = built();
    let m = PackManifest::parse(&pack.files[MANIFEST_JSON]).unwrap();
    for path in pack.files.keys() {
        let mut files = pack.files.clone();
        files.get_mut(path).unwrap().pop();
        assert_named(&files, &m, path, "truncation");
        let mut files = pack.files.clone();
        files.get_mut(path).unwrap().push(b' ');
        assert_named(&files, &m, path, "extension");
        let mut files = pack.files.clone();
        files.remove(path);
        let f = failed(&files);
        let named = f.contains(&expected(&m, path))
            || (path == MANIFEST_JSON && f.contains(&"pack.manifest".to_owned()))
            || (path == MANIFEST_DSSE && f.contains(&"pack.signature".to_owned()));
        assert!(named, "removal of {path}: {f:?}");
        if path != MANIFEST_JSON && path != MANIFEST_DSSE {
            let mut files = pack.files.clone();
            let b = files.remove(path).unwrap();
            files.insert(format!("{path}.renamed"), b);
            let f = failed(&files);
            assert!(f.contains(&expected(&m, path)), "rename of {path}: {f:?}");
            assert!(
                f.contains(&"pack.extra".to_owned()),
                "rename of {path}: {f:?}"
            );
        }
    }
    // An added file.
    let mut files = pack.files.clone();
    files.insert("elements/EP-99-extra.json".to_owned(), b"{}".to_vec());
    assert_eq!(failed(&files), vec!["pack.extra".to_owned()]);
}

#[test]
fn wrong_key_and_resigned_manifest_fail() {
    let pack = built();
    let other = FileSigner::from_seed(&[1; 32]);
    let (v, _) = verify_pack(&pack.files, &other.public_key());
    assert!(!v.passed());
    assert!(
        v.checks
            .iter()
            .any(|c| c.name == "pack.signature" && c.status == Status::Failed)
    );
    // Someone changes a file and re-signs the manifest with their own key: the pack key
    // check fails.
    let mut m = PackManifest::parse(&pack.files[MANIFEST_JSON]).unwrap();
    let path = "elements/EP-06-impact.json";
    let mut files = pack.files.clone();
    files.get_mut(path).unwrap().push(b' ');
    for f in &mut m.files {
        if f.path == path {
            f.sha256 = lp_canon::sha256(&files[path]);
            f.size += 1;
        }
    }
    let (mj, md) = m.sign(&other).unwrap();
    files.insert(MANIFEST_JSON.to_owned(), mj);
    files.insert(MANIFEST_DSSE.to_owned(), md);
    let (v, _) = verify_pack(&files, &pack_signer().public_key());
    assert!(!v.passed());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]
    /// Any non-zero change of any byte of any file is detected and named.
    #[test]
    fn any_byte_change_is_detected(file in any::<prop::sample::Index>(), at in any::<prop::sample::Index>(), mask in 1_u8..=255) {
        let pack = built();
        let m = PackManifest::parse(&pack.files[MANIFEST_JSON]).unwrap();
        let path = pack.files.keys().nth(file.index(pack.files.len())).unwrap().clone();
        let mut files = pack.files.clone();
        let b = files.get_mut(&path).unwrap();
        let i = at.index(b.len());
        b[i] ^= mask;
        assert_named(&files, &m, &path, &format!("byte {i} ^ {mask:#x}"));
    }
}
