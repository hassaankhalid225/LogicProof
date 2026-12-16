//! Signed release-bundle manifests (ADR-0012 "release signing", ARCHITECTURE Appendix B;
//! `DESIGN_NOTES.md` EV-22).
//!
//! A bundle manifest is a DSSE envelope (`MANIFEST.dsse.json`) over an in-toto Statement v1
//! whose subjects are every file of the bundle (path relative to the bundle root, `/`
//! separators, plain SHA-256) and whose predicate (`<PREDICATE_BASE>/release-bundle/v1`)
//! names the product, version, target, source commit and `SOURCE_DATE_EPOCH`, plus each
//! file's size and executable bit. [`verify_bundle`] checks the signature against a trusted
//! public key and every file of a bundle folder against the manifest: nothing missing,
//! nothing extra, every hash, size and executable bit equal.
//!
//! The key is passed in by the caller (`logicproof sign-bundle --key`); the release root-key
//! custody is a founder decision (ADR-0021 D-09). A valid signature shows that the files are
//! the ones the key holder signed; it says nothing about the analysis itself.

use std::collections::BTreeMap;

use lp_canon::{Int, Object, Sha256Digest, Value};

use crate::EvidenceError;
use crate::dsse::{Envelope, PAYLOAD_TYPE_IN_TOTO};
use crate::json::Fields;
use crate::keys::{PublicKey, Signer};
use crate::statement::{PREDICATE_BASE, Statement, Subject};
use crate::verify::Verification;

/// The manifest file at the bundle root (not itself a subject).
pub const MANIFEST_FILE: &str = "MANIFEST.dsse.json";

/// `schema` member of the predicate.
pub const BUNDLE_SCHEMA: &str = "logicproof.release-bundle/1";

/// What a bundle signature shows, printed by `verify-bundle`.
pub const BUNDLE_NOTICE: &str = "A valid bundle signature shows that every file is unchanged \
since the holder of the signing key signed the manifest. It does not show that the software \
is free of defects; check the key id against the one you received separately.";

/// Predicate type URI of a bundle manifest.
pub fn bundle_type() -> String {
    format!("{PREDICATE_BASE}/release-bundle/v1")
}

/// One file of a bundle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleFile {
    /// Path relative to the bundle root, `/`-separated.
    pub path: String,
    /// Plain SHA-256 of the bytes.
    pub sha256: Sha256Digest,
    /// Size in bytes.
    pub size: u64,
    /// The file is installed executable (mode 0755 instead of 0644).
    pub executable: bool,
}

/// What the manifest says about the bundle as a whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleInfo {
    /// Product name (`LogicProof`).
    pub product: String,
    /// Release version.
    pub version: String,
    /// Target platform, e.g. `x86_64-unknown-linux-gnu`.
    pub target: String,
    /// Source commit (git), if known.
    pub source_commit: Option<String>,
    /// `SOURCE_DATE_EPOCH` the bundle was built with (seconds).
    pub source_date_epoch: u64,
}

/// A parsed manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BundleManifest {
    /// Bundle-wide fields.
    pub info: BundleInfo,
    /// Files in path order.
    pub files: Vec<BundleFile>,
}

/// Whether a manifest path is acceptable: non-empty `/`-separated components, none empty,
/// `.` or `..`, no backslash, colon or control character, not the manifest itself.
pub fn is_bundle_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 1024
        && p != MANIFEST_FILE
        && !p.chars().any(|c| c.is_control() || c == '\\' || c == ':')
        && p.split('/').all(|c| !c.is_empty() && c != "." && c != "..")
}

fn int(n: u64) -> Result<Value, EvidenceError> {
    Int::try_from(n)
        .map(Value::Int)
        .map_err(|e| EvidenceError::Invalid(vec![e.to_string()]))
}

impl BundleManifest {
    fn predicate(&self) -> Result<Value, EvidenceError> {
        let mut o = Object::new();
        o.insert("schema", BUNDLE_SCHEMA);
        o.insert("product", self.info.product.as_str());
        o.insert("version", self.info.version.as_str());
        o.insert("target", self.info.target.as_str());
        o.insert(
            "source_commit",
            self.info
                .source_commit
                .as_deref()
                .map_or(Value::Null, Value::from),
        );
        o.insert("source_date_epoch", int(self.info.source_date_epoch)?);
        let mut files = Vec::new();
        for f in &self.files {
            let mut x = Object::new();
            x.insert("path", f.path.as_str());
            x.insert("size", int(f.size)?);
            x.insert("executable", f.executable);
            files.push(Value::Object(x));
        }
        o.insert("files", Value::Array(files));
        Ok(Value::Object(o))
    }

    /// Signs the manifest: the bytes of `MANIFEST.dsse.json`.
    ///
    /// # Errors
    /// Invalid paths (see [`is_bundle_path`]), duplicate paths, an empty bundle, the signer's
    /// error.
    pub fn sign(&self, signer: &dyn Signer) -> Result<Vec<u8>, EvidenceError> {
        let mut problems = Vec::new();
        if self.files.is_empty() {
            problems.push("the bundle has no files".to_owned());
        }
        for w in self.files.windows(2) {
            if let [a, b] = w
                && a.path >= b.path
            {
                problems.push(format!("{:?} out of order or duplicate", b.path));
            }
        }
        for f in &self.files {
            if !is_bundle_path(&f.path) {
                problems.push(format!("{:?} is not a valid bundle path", f.path));
            }
        }
        for (k, v) in [
            ("product", &self.info.product),
            ("version", &self.info.version),
            ("target", &self.info.target),
        ] {
            if v.is_empty() || v.len() > 200 || v.chars().any(char::is_control) {
                problems.push(format!("{k}: 1 to 200 printable characters"));
            }
        }
        if !problems.is_empty() {
            return Err(EvidenceError::Invalid(problems));
        }
        let statement = Statement {
            subjects: self
                .files
                .iter()
                .map(|f| Subject {
                    name: f.path.clone(),
                    sha256: f.sha256,
                })
                .collect(),
            predicate_type: bundle_type(),
            predicate: self.predicate()?,
        };
        Ok(Envelope::sign(PAYLOAD_TYPE_IN_TOTO, statement.to_bytes(), signer)?.to_bytes())
    }

    fn from_statement(s: &Statement) -> Result<Self, EvidenceError> {
        let mut f = Fields::new(&s.predicate, "predicate")?;
        let schema = f.str("schema")?;
        if schema != BUNDLE_SCHEMA {
            return Err(EvidenceError::Format(format!(
                "predicate.schema: {schema:?}, expected {BUNDLE_SCHEMA:?}"
            )));
        }
        let product = f.str("product")?.to_owned();
        let version = f.str("version")?.to_owned();
        let target = f.str("target")?.to_owned();
        let source_commit = match f.get("source_commit")? {
            Value::Null => None,
            Value::String(c) => Some(c.clone()),
            _ => {
                return Err(EvidenceError::Format(
                    "predicate.source_commit: expected a string or null".to_owned(),
                ));
            }
        };
        let source_date_epoch = f.uint("source_date_epoch")?;
        let listed = f.array("files")?;
        f.done()?;
        if listed.len() != s.subjects.len() {
            return Err(EvidenceError::Format(
                "predicate.files and subject list differ in length".to_owned(),
            ));
        }
        let mut files = Vec::new();
        for (i, (v, subj)) in listed.iter().zip(&s.subjects).enumerate() {
            let ctx = format!("predicate.files[{i}]");
            let mut g = Fields::new(v, &ctx)?;
            let path = g.str("path")?.to_owned();
            let size = g.uint("size")?;
            let executable = g.bool("executable")?;
            g.done()?;
            if path != subj.name || !is_bundle_path(&path) {
                return Err(EvidenceError::Format(format!(
                    "{ctx}.path: {path:?} does not match subject {:?} or is not a valid path",
                    subj.name
                )));
            }
            if let Some(prev) = files.last().map(|x: &BundleFile| x.path.as_str())
                && prev >= path.as_str()
            {
                return Err(EvidenceError::Format(format!(
                    "{ctx}.path: out of order or duplicate"
                )));
            }
            files.push(BundleFile {
                path,
                sha256: subj.sha256,
                size,
                executable,
            });
        }
        Ok(Self {
            info: BundleInfo {
                product,
                version,
                target,
                source_commit,
                source_date_epoch,
            },
            files,
        })
    }
}

/// Verifies a bundle: `manifest` are the bytes of `MANIFEST.dsse.json`, `actual` the files
/// found in the bundle folder (without the manifest). `check_executable` is `false` where the
/// file system has no executable bit (Windows). Returns the manifest if it could be read.
pub fn verify_bundle(
    manifest: &[u8],
    trusted: &PublicKey,
    actual: &[BundleFile],
    check_executable: bool,
) -> (Verification, Option<BundleManifest>) {
    let mut v = Verification::default();
    let env = match Envelope::parse(manifest) {
        Ok(e) => {
            v.ok("envelope", "canonical DSSE envelope");
            e
        }
        Err(e) => {
            v.failed("envelope", e.to_string());
            return (v, None);
        }
    };
    if env.payload_type == PAYLOAD_TYPE_IN_TOTO {
        v.ok("payload-type", PAYLOAD_TYPE_IN_TOTO);
    } else {
        v.failed("payload-type", format!("{:?}", env.payload_type));
    }
    match env.verify(trusted) {
        Ok(()) => v.ok("signature", format!("Ed25519, key id {}", trusted.key_id())),
        Err(e) => v.failed("signature", e),
    }
    let parsed = Statement::parse(&env.payload).and_then(|s| {
        if s.predicate_type == bundle_type() {
            BundleManifest::from_statement(&s)
        } else {
            Err(EvidenceError::Format(format!(
                "predicate type {:?}, expected {:?}",
                s.predicate_type,
                bundle_type()
            )))
        }
    });
    let m = match parsed {
        Ok(m) => {
            v.ok(
                "manifest",
                format!(
                    "{} {} for {}, {} files",
                    m.info.product,
                    m.info.version,
                    m.info.target,
                    m.files.len()
                ),
            );
            m
        }
        Err(e) => {
            v.failed("manifest", e.to_string());
            return (v, None);
        }
    };
    compare_files(&mut v, &m, actual, check_executable);
    (v, Some(m))
}

/// The files of the folder against the manifest's list.
fn compare_files(
    v: &mut Verification,
    m: &BundleManifest,
    actual: &[BundleFile],
    check_executable: bool,
) {
    let found: BTreeMap<&str, &BundleFile> = actual.iter().map(|f| (f.path.as_str(), f)).collect();
    let listed: BTreeMap<&str, &BundleFile> =
        m.files.iter().map(|f| (f.path.as_str(), f)).collect();
    let missing: Vec<&str> = listed
        .keys()
        .filter(|p| !found.contains_key(*p))
        .copied()
        .collect();
    let extra: Vec<&str> = found
        .keys()
        .filter(|p| !listed.contains_key(*p))
        .copied()
        .collect();
    if missing.is_empty() {
        v.ok("files.missing", "every listed file is present");
    } else {
        v.failed("files.missing", missing.join(", "));
    }
    if extra.is_empty() {
        v.ok("files.extra", "no file outside the manifest");
    } else {
        v.failed("files.extra", extra.join(", "));
    }
    let mut changed = Vec::new();
    let mut modes = Vec::new();
    for (p, want) in &listed {
        if let Some(got) = found.get(p) {
            if got.sha256 != want.sha256 || got.size != want.size {
                changed.push(*p);
            }
            if check_executable && got.executable != want.executable {
                modes.push(*p);
            }
        }
    }
    if changed.is_empty() {
        v.ok(
            "files.sha256",
            format!("{} files match", listed.len() - missing.len()),
        );
    } else {
        v.failed("files.sha256", format!("differ: {}", changed.join(", ")));
    }
    if !check_executable {
        v.skipped("files.executable", "no executable bit on this file system");
    } else if modes.is_empty() {
        v.ok("files.executable", "executable bits match");
    } else {
        v.failed("files.executable", format!("differ: {}", modes.join(", ")));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::FileSigner;

    fn files() -> Vec<BundleFile> {
        [
            ("bin/lp-server", b"server".as_slice(), true),
            ("config/server.json", b"{}", false),
            ("install.sh", b"#!/bin/sh", true),
        ]
        .into_iter()
        .map(|(p, b, x)| BundleFile {
            path: p.to_owned(),
            sha256: lp_canon::sha256(b),
            size: b.len() as u64,
            executable: x,
        })
        .collect()
    }

    fn manifest() -> BundleManifest {
        BundleManifest {
            info: BundleInfo {
                product: "LogicProof".to_owned(),
                version: "0.1.0".to_owned(),
                target: "x86_64-unknown-linux-gnu".to_owned(),
                source_commit: Some("abc".to_owned()),
                source_date_epoch: 1_765_000_000,
            },
            files: files(),
        }
    }

    #[test]
    fn signs_deterministically_and_verifies() {
        let k = FileSigner::from_seed(&[7; 32]);
        let a = manifest().sign(&k).unwrap();
        assert_eq!(a, manifest().sign(&k).unwrap());
        let (v, m) = verify_bundle(&a, &k.public_key(), &files(), true);
        assert!(v.passed(), "{v:?}");
        assert_eq!(m.unwrap(), manifest());
    }

    #[test]
    fn detects_every_kind_of_change() {
        let k = FileSigner::from_seed(&[7; 32]);
        let a = manifest().sign(&k).unwrap();
        let pk = k.public_key();
        let failed = |v: &Verification| -> Vec<String> {
            v.checks
                .iter()
                .filter(|c| c.status == crate::verify::Status::Failed)
                .map(|c| c.name.clone())
                .collect()
        };
        // Changed content.
        let mut f = files();
        f[1].sha256 = lp_canon::sha256(b"{\"bind\":\"0.0.0.0:80\"}");
        assert_eq!(
            failed(&verify_bundle(&a, &pk, &f, true).0),
            ["files.sha256"]
        );
        // Missing and extra files.
        let mut f = files();
        let gone = f.remove(0);
        assert_eq!(
            failed(&verify_bundle(&a, &pk, &f, true).0),
            ["files.missing"]
        );
        f.push(BundleFile {
            path: "bin/planted".to_owned(),
            ..gone
        });
        assert_eq!(
            failed(&verify_bundle(&a, &pk, &f, true).0),
            ["files.missing", "files.extra"]
        );
        // Executable bit.
        let mut f = files();
        f[1].executable = true;
        assert_eq!(
            failed(&verify_bundle(&a, &pk, &f, true).0),
            ["files.executable"]
        );
        assert!(verify_bundle(&a, &pk, &f, false).0.passed());
        // Another key.
        let other = FileSigner::from_seed(&[8; 32]).public_key();
        assert_eq!(
            failed(&verify_bundle(&a, &other, &files(), true).0),
            ["signature"]
        );
        // Every single-byte change of the manifest is detected.
        for i in 0..a.len() {
            let mut b = a.clone();
            b[i] ^= 0x01;
            assert!(
                !verify_bundle(&b, &pk, &files(), true).0.passed(),
                "byte {i}"
            );
        }
    }

    #[test]
    fn bad_paths_are_refused() {
        for p in [
            "",
            "/abs",
            "a//b",
            "a/../b",
            "./a",
            "a\\b",
            "C:x",
            "a/",
            MANIFEST_FILE,
            "a\nb",
        ] {
            assert!(!is_bundle_path(p), "{p:?}");
        }
        assert!(is_bundle_path("web/assets/index-abc.js"));
        let k = FileSigner::from_seed(&[7; 32]);
        let mut m = manifest();
        m.files[0].path = "../evil".to_owned();
        assert!(m.sign(&k).is_err());
        let mut m = manifest();
        m.files.swap(0, 1);
        assert!(m.sign(&k).is_err());
    }
}
