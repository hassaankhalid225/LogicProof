//! Release evidence pack: manifest, signed manifest statement and offline verification (PRD
//! FR-061, FR-063, §8.2; ARCHITECTURE §12.5; ADR-0040; `DESIGN_NOTES.md` EV-25).
//!
//! A pack is a set of files with `/`-separated relative paths. Two of them are fixed:
//!
//! - `manifest.json`: canonical JSON (`logicproof.pack-manifest/1`) listing every other file
//!   with its element id (`EP-01` … `EP-15`, `EP-17`, or `pack` for the reading aids), kind,
//!   media type, size and plain SHA-256;
//! - `manifest.dsse.json`: a DSSE envelope over an in-toto Statement v1 whose subjects are
//!   `manifest.json` and every file the manifest lists, and whose predicate
//!   (`<base>/release-pack/v1`) names the pack, the release and the manifest's SHA-256.
//!
//! [`verify_pack`] checks the signature, the statement, the manifest and every file, names the
//! element and path of each file that is missing, changed or extra, and verifies the signed
//! change records and approval statements the pack carries. It reads no file itself (the
//! caller passes the files) and needs no network.
//!
//! The pack content (EP-01 … EP-17) is assembled by `lp-pack`; this module only knows what a
//! valid pack looks like, so that the verifier stays small.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{Int, Object, Sha256Digest, Value, sha256, to_canonical_bytes};

use crate::EvidenceError;
use crate::approval::verify_approval;
use crate::dsse::{Envelope, PAYLOAD_TYPE_IN_TOTO};
use crate::json::{Fields, parse_canonical};
use crate::keys::{PublicKey, Signer};
use crate::statement::{PREDICATE_BASE, Statement, Subject};
use crate::verify::{Status, Verification, verify_record};

/// The manifest file.
pub const MANIFEST_JSON: &str = "manifest.json";
/// The signed manifest statement.
pub const MANIFEST_DSSE: &str = "manifest.dsse.json";
/// `schema` of `manifest.json`.
pub const PACK_MANIFEST_SCHEMA: &str = "logicproof.pack-manifest/1";
/// `schema` of the predicate of `manifest.dsse.json`.
pub const PACK_SCHEMA: &str = "logicproof.release-pack/1";
/// Element id of reading aids that are not a PRD element (`VERIFY.md`).
pub const PACK_ELEMENT: &str = "pack";
/// Largest file a pack may list (64 MiB).
pub const MAX_PACK_FILE_BYTES: u64 = 64 * 1024 * 1024;
/// Largest number of files in a pack.
pub const MAX_PACK_FILES: usize = 20_000;

/// What a pack signature shows, printed by `verify-pack`.
pub const PACK_NOTICE: &str = "A valid pack signature shows that every file of the pack is unchanged since the holder of the signing key generated it. It does not show that the analysis, the dispositions or the tests are correct or complete, and the pack is not an acceptance or a certification. LogicProof flags and suggests; people decide.";

/// The PRD §8.2 elements a v1 pack contains (EP-16 field reconciliation and EP-18 manual text
/// blocks are not produced by v1; ADR-0040).
pub const ELEMENTS: [(&str, &str); 16] = [
    ("EP-01", "Header and identifiers"),
    ("EP-02", "Input inventory"),
    ("EP-03", "Baseline reference"),
    ("EP-04", "Safety-function register snapshot"),
    ("EP-05", "Change set"),
    ("EP-06", "Impact analysis"),
    ("EP-07", "Revalidation scope and test references"),
    ("EP-08", "Rule checks and deviations"),
    ("EP-09", "Coverage and limitations"),
    ("EP-10", "Dispositions, reviews, approvals"),
    ("EP-11", "Identification manifest and SBOM-style list"),
    ("EP-12", "Serial assignment"),
    ("EP-13", "Reproducibility block"),
    ("EP-14", "Regulatory cross-reference annex"),
    ("EP-15", "Signatures and log anchor"),
    ("EP-17", "Programming-logic archive reference"),
];

/// Kinds of pack files. `change-record` and `approval` files are verified as signed
/// statements; the others by their hash only.
pub const FILE_KINDS: [&str; 12] = [
    "json",
    "html",
    "text",
    "cyclonedx",
    "svg",
    "source",
    "change-record",
    "approval",
    "public-key",
    "report-json",
    "export",
    "guide",
];

/// Predicate type of a pack manifest statement.
pub fn pack_type() -> String {
    format!("{PREDICATE_BASE}/release-pack/v1")
}

/// Whether a pack path is acceptable: 1 to 200 bytes of `A-Z a-z 0-9 . _ -` in `/`-separated
/// components, none empty, `.` or `..` or starting with `.`, not one of the two manifest files.
/// The narrow character set keeps paths portable (Windows, tar) and free of look-alikes.
pub fn is_pack_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 200
        && p != MANIFEST_JSON
        && p != MANIFEST_DSSE
        && p.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
        && p.split('/').all(|c| !c.is_empty() && !c.starts_with('.'))
}

/// One file of a pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackFile {
    /// Relative path.
    pub path: String,
    /// Element id ([`ELEMENTS`] or [`PACK_ELEMENT`]).
    pub element: String,
    /// One of [`FILE_KINDS`].
    pub kind: String,
    /// Media type.
    pub media_type: String,
    /// For `change-record` and `approval` files: the change id they belong to.
    pub change: Option<String>,
    /// Size in bytes.
    pub size: u64,
    /// Plain SHA-256.
    pub sha256: Sha256Digest,
}

/// The manifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackManifest {
    /// Pack id.
    pub pack_id: String,
    /// Release id.
    pub release_id: String,
    /// Files in path order.
    pub files: Vec<PackFile>,
}

fn int(n: u64) -> Result<Value, EvidenceError> {
    Int::try_from(n)
        .map(Value::Int)
        .map_err(|e| EvidenceError::Invalid(vec![e.to_string()]))
}

fn id_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 120
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

impl PackManifest {
    /// Problems that make the manifest invalid (empty when valid).
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if !id_ok(&self.pack_id) {
            p.push(format!(
                "pack id {:?}: 1 to 120 of A-Z a-z 0-9 . _ -",
                self.pack_id
            ));
        }
        if !id_ok(&self.release_id) {
            p.push(format!(
                "release id {:?}: 1 to 120 of A-Z a-z 0-9 . _ -",
                self.release_id
            ));
        }
        if self.files.len() > MAX_PACK_FILES {
            p.push(format!("more than {MAX_PACK_FILES} files"));
        }
        for w in self.files.windows(2) {
            if let [a, b] = w
                && a.path >= b.path
            {
                p.push(format!("{:?} out of order or duplicate", b.path));
            }
        }
        for f in &self.files {
            if !is_pack_path(&f.path) {
                p.push(format!("{:?} is not a valid pack path", f.path));
            }
            if f.element != PACK_ELEMENT && !ELEMENTS.iter().any(|(id, _)| *id == f.element) {
                p.push(format!("{}: unknown element {:?}", f.path, f.element));
            }
            if !FILE_KINDS.contains(&f.kind.as_str()) {
                p.push(format!("{}: unknown kind {:?}", f.path, f.kind));
            }
            let needs_change = matches!(f.kind.as_str(), "change-record" | "approval");
            if needs_change != f.change.as_deref().is_some_and(id_ok) {
                p.push(format!(
                    "{}: a change id is required for change records and approvals only",
                    f.path
                ));
            }
            if f.media_type.is_empty()
                || f.media_type.len() > 100
                || f.media_type.chars().any(char::is_control)
            {
                p.push(format!("{}: media type", f.path));
            }
            if f.size > MAX_PACK_FILE_BYTES {
                p.push(format!(
                    "{}: larger than {MAX_PACK_FILE_BYTES} bytes",
                    f.path
                ));
            }
        }
        p
    }

    /// The canonical JSON value.
    ///
    /// # Errors
    /// A size outside the canonical integer range.
    pub fn to_value(&self) -> Result<Value, EvidenceError> {
        let mut files = Vec::new();
        for f in &self.files {
            let mut x = Object::new();
            x.insert("path", f.path.as_str());
            x.insert("element", f.element.as_str());
            x.insert("kind", f.kind.as_str());
            x.insert("media_type", f.media_type.as_str());
            x.insert(
                "change",
                f.change.as_deref().map_or(Value::Null, Value::from),
            );
            x.insert("size", int(f.size)?);
            x.insert("sha256", f.sha256.to_hex());
            files.push(Value::Object(x));
        }
        let mut elements = Vec::new();
        for (id, title) in ELEMENTS {
            let mut x = Object::new();
            x.insert("id", id);
            x.insert("title", title);
            elements.push(Value::Object(x));
        }
        let mut o = Object::new();
        o.insert("schema", PACK_MANIFEST_SCHEMA);
        o.insert("pack_id", self.pack_id.as_str());
        o.insert("release_id", self.release_id.as_str());
        o.insert("elements", Value::Array(elements));
        o.insert("files", Value::Array(files));
        Ok(Value::Object(o))
    }

    /// Bytes of `manifest.json`: canonical JSON, no trailing newline.
    ///
    /// # Errors
    /// See [`PackManifest::to_value`].
    pub fn to_bytes(&self) -> Result<Vec<u8>, EvidenceError> {
        Ok(to_canonical_bytes(&self.to_value()?))
    }

    /// Parses `manifest.json` strictly.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] naming the first problem.
    pub fn parse(bytes: &[u8]) -> Result<Self, EvidenceError> {
        let v = parse_canonical(bytes, "manifest")?;
        let mut f = Fields::new(&v, "manifest")?;
        let schema = f.str("schema")?;
        if schema != PACK_MANIFEST_SCHEMA {
            return Err(EvidenceError::Format(format!(
                "manifest.schema: {schema:?}, expected {PACK_MANIFEST_SCHEMA:?}"
            )));
        }
        let pack_id = f.str("pack_id")?.to_owned();
        let release_id = f.str("release_id")?.to_owned();
        let elements = f.array("elements")?;
        let expected: Vec<Value> = {
            let mut out = Vec::new();
            for (id, title) in ELEMENTS {
                let mut x = Object::new();
                x.insert("id", id);
                x.insert("title", title);
                out.push(Value::Object(x));
            }
            out
        };
        if elements != expected.as_slice() {
            return Err(EvidenceError::Format(
                "manifest.elements: not the element list of this pack version".to_owned(),
            ));
        }
        let mut files = Vec::new();
        for (i, x) in f.array("files")?.iter().enumerate() {
            let ctx = format!("manifest.files[{i}]");
            let mut g = Fields::new(x, &ctx)?;
            let change = match g.get("change")? {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                _ => {
                    return Err(EvidenceError::Format(format!(
                        "{ctx}.change: expected a string or null"
                    )));
                }
            };
            files.push(PackFile {
                path: g.str("path")?.to_owned(),
                element: g.str("element")?.to_owned(),
                kind: g.str("kind")?.to_owned(),
                media_type: g.str("media_type")?.to_owned(),
                change,
                size: g.uint("size")?,
                sha256: g.digest("sha256")?,
            });
            g.done()?;
        }
        f.done()?;
        let m = Self {
            pack_id,
            release_id,
            files,
        };
        match m.problems().first() {
            Some(p) => Err(EvidenceError::Format(format!("manifest: {p}"))),
            None => Ok(m),
        }
    }

    fn statement(&self, manifest_sha256: Sha256Digest) -> Statement {
        let mut subjects = vec![Subject {
            name: MANIFEST_JSON.to_owned(),
            sha256: manifest_sha256,
        }];
        subjects.extend(self.files.iter().map(|f| Subject {
            name: f.path.clone(),
            sha256: f.sha256,
        }));
        let mut p = Object::new();
        p.insert("schema", PACK_SCHEMA);
        p.insert("pack_id", self.pack_id.as_str());
        p.insert("release_id", self.release_id.as_str());
        p.insert("manifest_sha256", manifest_sha256.to_hex());
        p.insert("notice", PACK_NOTICE);
        Statement {
            subjects,
            predicate_type: pack_type(),
            predicate: Value::Object(p),
        }
    }

    /// Signs the manifest: returns the bytes of `manifest.json` and of `manifest.dsse.json`.
    ///
    /// # Errors
    /// [`EvidenceError::Invalid`] listing every problem ([`PackManifest::problems`]), or the
    /// signer's error.
    pub fn sign(&self, signer: &dyn Signer) -> Result<(Vec<u8>, Vec<u8>), EvidenceError> {
        let problems = self.problems();
        if !problems.is_empty() {
            return Err(EvidenceError::Invalid(problems));
        }
        let manifest = self.to_bytes()?;
        let st = self.statement(sha256(&manifest));
        let env = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), signer)?;
        Ok((manifest, env.to_bytes()))
    }
}

/// The predicate of a pack statement, read strictly.
struct Predicate {
    pack_id: String,
    release_id: String,
    manifest_sha256: Sha256Digest,
}

fn read_predicate(st: &Statement) -> Result<Predicate, EvidenceError> {
    if st.predicate_type != pack_type() {
        return Err(EvidenceError::Format(format!(
            "predicate type {:?}, expected {:?}",
            st.predicate_type,
            pack_type()
        )));
    }
    let mut f = Fields::new(&st.predicate, "predicate")?;
    let schema = f.str("schema")?;
    if schema != PACK_SCHEMA {
        return Err(EvidenceError::Format(format!(
            "predicate.schema: {schema:?}, expected {PACK_SCHEMA:?}"
        )));
    }
    let p = Predicate {
        pack_id: f.str("pack_id")?.to_owned(),
        release_id: f.str("release_id")?.to_owned(),
        manifest_sha256: f.digest("manifest_sha256")?,
    };
    if f.str("notice")? != PACK_NOTICE {
        return Err(EvidenceError::Format(
            "predicate.notice: not the notice of this pack version".to_owned(),
        ));
    }
    f.done()?;
    Ok(p)
}

/// Name of the check of one listed file: `<element> <path>`.
pub fn file_check_name(f: &PackFile) -> String {
    format!("{} {}", f.element, f.path)
}

/// Verifies a pack offline. `files` are all files found in the pack (relative path → bytes),
/// including the two manifest files. Every check names what it covers; a changed, missing or
/// extra file fails a check named after its element and path. Returns the manifest if it could
/// be read (even when a check failed).
#[allow(clippy::too_many_lines, reason = "one block per check, in order")]
pub fn verify_pack(
    files: &BTreeMap<String, Vec<u8>>,
    trusted: &PublicKey,
) -> (Verification, Option<PackManifest>) {
    let mut v = Verification::default();
    let Some(dsse) = files.get(MANIFEST_DSSE) else {
        v.failed("pack.signature", format!("{MANIFEST_DSSE} is missing"));
        return (v, None);
    };
    let env = match Envelope::parse(dsse) {
        Ok(e) => e,
        Err(e) => {
            v.failed("pack.signature", format!("{MANIFEST_DSSE}: {e}"));
            return (v, None);
        }
    };
    if env.payload_type != PAYLOAD_TYPE_IN_TOTO {
        v.failed(
            "pack.signature",
            format!("{MANIFEST_DSSE}: payload type {:?}", env.payload_type),
        );
        return (v, None);
    }
    match env.verify(trusted) {
        Ok(()) => v.ok(
            "pack.signature",
            format!("{MANIFEST_DSSE}: Ed25519, key id {}", trusted.key_id()),
        ),
        Err(e) => v.failed("pack.signature", format!("{MANIFEST_DSSE}: {e}")),
    }
    let st = match Statement::parse(&env.payload) {
        Ok(s) => s,
        Err(e) => {
            v.failed("pack.statement", e.to_string());
            return (v, None);
        }
    };
    let pred = match read_predicate(&st) {
        Ok(p) => {
            v.ok(
                "pack.statement",
                format!("pack {} of release {}", p.pack_id, p.release_id),
            );
            p
        }
        Err(e) => {
            v.failed("pack.statement", e.to_string());
            return (v, None);
        }
    };
    let Some(mbytes) = files.get(MANIFEST_JSON) else {
        v.failed("pack.manifest", format!("{MANIFEST_JSON} is missing"));
        return (v, None);
    };
    v.compare(
        &format!("pack.manifest {MANIFEST_JSON}"),
        &pred.manifest_sha256,
        &sha256(mbytes),
    );
    let m = match PackManifest::parse(mbytes) {
        Ok(m) => m,
        Err(e) => {
            v.failed("pack.manifest-form", e.to_string());
            return (v, None);
        }
    };
    if m.pack_id == pred.pack_id && m.release_id == pred.release_id {
        v.ok(
            "pack.manifest-form",
            format!("{} files, ids match the statement", m.files.len()),
        );
    } else {
        v.failed(
            "pack.manifest-form",
            "pack or release id differs between manifest and statement",
        );
    }
    // The signed subject list must be exactly the manifest plus every listed file.
    let mut expected: BTreeMap<&str, Sha256Digest> = m
        .files
        .iter()
        .map(|f| (f.path.as_str(), f.sha256))
        .collect();
    expected.insert(MANIFEST_JSON, pred.manifest_sha256);
    let signed: BTreeMap<&str, Sha256Digest> = st
        .subjects
        .iter()
        .map(|s| (s.name.as_str(), s.sha256))
        .collect();
    if signed == expected && signed.len() == st.subjects.len() {
        v.ok(
            "pack.subjects",
            format!("{} signed subjects = manifest + listed files", signed.len()),
        );
    } else {
        let differ: Vec<&str> = expected
            .keys()
            .chain(signed.keys())
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .filter(|k| expected.get(k) != signed.get(k))
            .collect();
        v.failed(
            "pack.subjects",
            format!("signed subjects and manifest differ: {}", differ.join(", ")),
        );
    }
    // Every listed file, named by element and path.
    for f in &m.files {
        let name = file_check_name(f);
        match files.get(&f.path) {
            None => v.failed(&name, "missing"),
            Some(b) => {
                let actual = sha256(b);
                if actual != f.sha256 {
                    v.failed(
                        &name,
                        format!("changed: recorded {}, recomputed {actual}", f.sha256),
                    );
                } else if b.len() as u64 != f.size {
                    v.failed(
                        &name,
                        format!("size recorded {}, found {}", f.size, b.len()),
                    );
                } else {
                    v.ok(&name, format!("{actual} matches"));
                }
            }
        }
    }
    let extra: Vec<&str> = files
        .keys()
        .map(String::as_str)
        .filter(|p| {
            *p != MANIFEST_JSON && *p != MANIFEST_DSSE && !m.files.iter().any(|f| f.path == *p)
        })
        .collect();
    if extra.is_empty() {
        v.ok("pack.extra", "no file outside the manifest");
    } else {
        v.failed(
            "pack.extra",
            format!("files not listed in the manifest: {}", extra.join(", ")),
        );
    }
    let present: BTreeSet<&str> = m.files.iter().map(|f| f.element.as_str()).collect();
    let absent: Vec<&str> = ELEMENTS
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !present.contains(id))
        .collect();
    if absent.is_empty() {
        v.ok(
            "pack.elements",
            format!("all {} elements present", ELEMENTS.len()),
        );
    } else {
        v.failed(
            "pack.elements",
            format!("no file for {}", absent.join(", ")),
        );
    }
    verify_statements(&mut v, files, &m, trusted);
    (v, Some(m))
}

/// The public keys the pack carries (`public-key` files), by key id.
fn pack_keys(files: &BTreeMap<String, Vec<u8>>, m: &PackManifest) -> BTreeMap<String, PublicKey> {
    m.files
        .iter()
        .filter(|f| f.kind == "public-key")
        .filter_map(|f| files.get(&f.path))
        .filter_map(|b| std::str::from_utf8(b).ok())
        .filter_map(|t| PublicKey::from_pem(t).ok())
        .map(|k| (k.key_id(), k))
        .collect()
}

fn first_failure(v: &Verification) -> Option<String> {
    v.checks
        .iter()
        .find(|c| c.status == Status::Failed)
        .map(|c| format!("{}: {}", c.name, c.detail))
}

/// The signer key id of an envelope, if it parses.
fn signer_of(bytes: &[u8]) -> Option<String> {
    Envelope::parse(bytes)
        .ok()
        .and_then(|e| e.signatures.first().map(|s| s.keyid.clone()))
}

/// Verifies every change record and approval statement the pack carries. A record may be
/// signed with the pack key or with a key the pack carries in `keys/` (then the pack
/// signature vouches for that key).
fn verify_statements(
    v: &mut Verification,
    files: &BTreeMap<String, Vec<u8>>,
    m: &PackManifest,
    trusted: &PublicKey,
) {
    let keys = pack_keys(files, m);
    let key_for = |bytes: &[u8]| -> (PublicKey, &'static str) {
        match signer_of(bytes) {
            Some(id) if id == trusted.key_id() => (*trusted, "pack key"),
            Some(id) => keys
                .get(&id)
                .map_or((*trusted, "pack key"), |k| (*k, "key carried in the pack")),
            None => (*trusted, "pack key"),
        }
    };
    let mut records: BTreeMap<&str, (&[u8], Option<crate::record::ChangeRecord>)> = BTreeMap::new();
    for f in m.files.iter().filter(|f| f.kind == "change-record") {
        let name = format!("{} (signed record)", file_check_name(f));
        let Some(bytes) = files.get(&f.path) else {
            v.failed(&name, "missing");
            continue;
        };
        let (key, which) = key_for(bytes);
        let (rv, rec) = verify_record(bytes, &key);
        match first_failure(&rv) {
            None => v.ok(
                &name,
                format!(
                    "{} checks passed, {which} {}",
                    rv.checks.len(),
                    key.key_id()
                ),
            ),
            Some(e) => v.failed(&name, e),
        }
        if let Some(c) = f.change.as_deref() {
            records.insert(c, (bytes.as_slice(), rec));
        }
    }
    for f in m.files.iter().filter(|f| f.kind == "approval") {
        let name = format!("{} (signed approval)", file_check_name(f));
        let Some(bytes) = files.get(&f.path) else {
            v.failed(&name, "missing");
            continue;
        };
        let Some((rbytes, rec)) = f.change.as_deref().and_then(|c| records.get(c)) else {
            v.failed(&name, "the pack carries no change record for this approval");
            continue;
        };
        let (key, which) = key_for(bytes);
        let (av, _) = verify_approval(bytes, &key, rbytes, rec.as_ref());
        match first_failure(&av) {
            None => v.ok(
                &name,
                format!(
                    "{} checks passed, {which} {}",
                    av.checks.len(),
                    key.key_id()
                ),
            ),
            Some(e) => v.failed(&name, e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::FileSigner;

    fn file(path: &str, element: &str, body: &[u8]) -> (PackFile, Vec<u8>) {
        (
            PackFile {
                path: path.to_owned(),
                element: element.to_owned(),
                kind: "json".to_owned(),
                media_type: "application/json".to_owned(),
                change: None,
                size: body.len() as u64,
                sha256: sha256(body),
            },
            body.to_vec(),
        )
    }

    fn sample() -> (FileSigner, BTreeMap<String, Vec<u8>>) {
        let k = FileSigner::from_seed(&[3; 32]);
        let mut listed = Vec::new();
        let mut files = BTreeMap::new();
        for (i, (id, _)) in ELEMENTS.iter().enumerate() {
            let (f, b) = file(
                &format!("elements/{id}-x.json"),
                id,
                format!("{{\"n\":{i}}}").as_bytes(),
            );
            files.insert(f.path.clone(), b);
            listed.push(f);
        }
        listed.sort_by(|a, b| a.path.cmp(&b.path));
        let m = PackManifest {
            pack_id: "lp-pack-0011223344556677".to_owned(),
            release_id: "R-1".to_owned(),
            files: listed,
        };
        let (mj, md) = m.sign(&k).unwrap();
        files.insert(MANIFEST_JSON.to_owned(), mj);
        files.insert(MANIFEST_DSSE.to_owned(), md);
        (k, files)
    }

    #[test]
    fn untouched_pack_passes() {
        let (k, files) = sample();
        let (v, m) = verify_pack(&files, &k.public_key());
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(m.unwrap().files.len(), ELEMENTS.len());
    }

    #[test]
    fn changed_missing_and_extra_files_are_named() {
        let (k, files) = sample();
        let mut f = files.clone();
        f.insert("elements/EP-06-x.json".to_owned(), b"{\"n\":99}".to_vec());
        let (v, _) = verify_pack(&f, &k.public_key());
        assert!(!v.passed());
        let failed: Vec<_> = v
            .checks
            .iter()
            .filter(|c| c.status == Status::Failed)
            .map(|c| c.name.as_str())
            .collect();
        assert_eq!(failed, vec!["EP-06 elements/EP-06-x.json"]);
        let mut f = files.clone();
        f.remove("elements/EP-12-x.json");
        let (v, _) = verify_pack(&f, &k.public_key());
        assert!(
            v.checks
                .iter()
                .any(|c| c.name == "EP-12 elements/EP-12-x.json"
                    && c.status == Status::Failed
                    && c.detail == "missing")
        );
        let mut f = files;
        f.insert("extra.txt".to_owned(), b"x".to_vec());
        let (v, _) = verify_pack(&f, &k.public_key());
        assert!(
            v.checks
                .iter()
                .any(|c| c.name == "pack.extra" && c.status == Status::Failed)
        );
    }

    #[test]
    fn manifest_change_and_wrong_key_fail() {
        let (k, files) = sample();
        let mut f = files.clone();
        let mut mj = f[MANIFEST_JSON].clone();
        let i = mj.len() / 2;
        mj[i] ^= 1;
        f.insert(MANIFEST_JSON.to_owned(), mj);
        let (v, _) = verify_pack(&f, &k.public_key());
        assert!(
            v.checks
                .iter()
                .any(|c| c.name.starts_with("pack.manifest") && c.status == Status::Failed)
        );
        let other = FileSigner::from_seed(&[4; 32]);
        let (v, _) = verify_pack(&files, &other.public_key());
        assert!(
            v.checks
                .iter()
                .any(|c| c.name == "pack.signature" && c.status == Status::Failed)
        );
    }

    #[test]
    fn invalid_manifests_are_refused_before_signing() {
        let k = FileSigner::from_seed(&[3; 32]);
        let (mut f, _) = file("../x.json", "EP-01", b"{}");
        let mut m = PackManifest {
            pack_id: "p".to_owned(),
            release_id: "r".to_owned(),
            files: vec![f.clone()],
        };
        assert!(m.sign(&k).is_err());
        f.path = "a.json".to_owned();
        f.element = "EP-99".to_owned();
        m.files = vec![f.clone()];
        assert!(m.sign(&k).is_err());
        f.element = "EP-01".to_owned();
        f.kind = "approval".to_owned();
        m.files = vec![f];
        assert!(m.sign(&k).is_err(), "approval without change id");
        for bad in [
            "",
            "a//b",
            ".hidden",
            "a/./b",
            "a b",
            "a\\b",
            "manifest.json",
            "ä",
        ] {
            assert!(!is_pack_path(bad), "{bad:?}");
        }
        assert!(is_pack_path("elements/EP-01-header.json"));
    }
}
