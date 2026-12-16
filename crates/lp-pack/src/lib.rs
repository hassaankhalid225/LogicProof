//! Release evidence pack (PRD J5, FR-061..FR-069, §8.2 EP-01..EP-15 and EP-17; master prompt
//! §11; ARCHITECTURE §12.5; ADR-0040). Specification and decisions: `DESIGN_NOTES.md` (PK-xx).
//!
//! [`build_pack`] turns a recorded release ([`PackInput`]: the release definition, the approved
//! change records with their results, approvals and recorded tests, the register, the serial
//! assignments and the programming-logic archive) into a set of files with a signed manifest
//! (`lp_evidence::pack`). It refuses with the list of missing items when a release
//! precondition (FR-062) is not met. [`Pack::to_tar`] gives the deterministic archive the
//! server offers for download; `lp_evidence::pack::verify_pack` checks a pack offline
//! (FR-063).
//!
//! Deterministic: the same input gives byte-identical files and archive. Every time inside
//! hashed content comes from a recorded event (release, approval, test record, serial
//! assignment), never from the clock at generation time; the crate reads no clock, no
//! environment and no file.
//!
//! PDF is not produced (ADR-0035, `docs/legal/OPEN_QUESTIONS.md` L-46): the header element
//! and the cover page say so; the HTML pages can be printed.
#![forbid(unsafe_code)]
#![allow(
    clippy::too_many_lines,
    reason = "element builders and checks are written as one block per element or rule, in order"
)]

pub mod annex;
pub mod cyclonedx;
mod elements;
pub mod html;
pub mod model;
pub mod serials;
pub mod tar;

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::{Object, Sha256Digest, Value, sha256, to_canonical_bytes};
use lp_evidence::pack::MANIFEST_JSON;
use lp_evidence::{
    Approval, ChangeRecord, DecisionKind, Finding, PublicKey, Signer, Status, Verification,
    verify_approval, verify_record,
};
use lp_report::{RecordInput, Report, ResultInput, Workflow};

pub use model::{
    AuditRef, Component, IdentItem, Person, PreviousRelease, ReleaseDef, SerialEvent, TestEntry,
    TestOutcome, TestRecord, VendorSignature,
};

/// Schema of the hashed release input the pack id is derived from. Version 2: the review
/// history enters by the SHA-256 of its canonical JSON ([`REVIEW_HISTORY_SCHEMA`]), no longer
/// of its Rust `Debug` form (version 1).
pub const PACK_INPUT_SCHEMA: &str = "logicproof.release-pack-input/2";

/// Schema of the canonical review-history form hashed into the pack id (PK-04).
pub const REVIEW_HISTORY_SCHEMA: &str = "logicproof.review-history/1";

/// Why there is no PDF in the pack (shown in EP-01 and on the cover page).
pub const PDF_REASON: &str = "PDF output is not available in this version: the PDF libraries evaluated (Typst) do not pass the dependency licence and advisory gates (ADR-0035, docs/legal/OPEN_QUESTIONS.md L-46). The HTML pages of this pack can be printed to PDF.";

/// Largest programming-logic archive (all files together).
pub const MAX_LOGIC_BYTES: u64 = 512 * 1024 * 1024;

/// One change of the release, as recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeInput {
    /// Change id (A-Z a-z 0-9 . _ -; the server's analysis id).
    pub id: String,
    /// Title.
    pub title: String,
    /// The signed change record file.
    pub record: Vec<u8>,
    /// The signed approval statement, if the change was approved on a server. Without it the
    /// record's own decision must be `approved` (CLI records).
    pub approval: Option<Vec<u8>>,
    /// The analysis result document (`logicproof impact --json`, as the server stores it).
    pub result: Vec<u8>,
    /// The recorded tests.
    pub tests: Option<TestRecord>,
    /// The server's review history, if any (names are resolved by the caller).
    pub workflow: Option<Workflow>,
}

/// Kind of a programming-logic archive file (FR-069).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LogicKind {
    /// Text source as exported (SCL, ST).
    Source,
    /// Rendered LAD/FBD network (`lp-render`).
    Svg,
    /// An export file of the final version as it is (server packs: the server does not parse
    /// vendor files, ADR-0029).
    Export,
}

impl LogicKind {
    /// Spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Source => "source",
            Self::Svg => "svg",
            Self::Export => "export",
        }
    }
}

/// One file of the programming-logic archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicFile {
    /// What the file shows: the export path, or `<block> network <n>` for a rendering.
    pub origin: String,
    /// Kind.
    pub kind: LogicKind,
    /// Bytes.
    pub bytes: Vec<u8>,
}

/// Who made the programming-logic archive and how (shown in EP-17).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogicSource {
    /// `logicproof pack`: SCL text and LAD/FBD rendered by `lp-render` from the final version.
    CliRendered,
    /// `lp-server`: the export files of the final version, checked against the signed record;
    /// no renderings (releases made before ADR-0047, rebuilt byte for byte).
    ServerExports,
    /// `lp-server` since ADR-0047: the export files of the final version, checked against the
    /// signed record, and LAD/FBD networks drawn by `lp-render` in the sandboxed analyzer
    /// process (the server itself still parses no vendor file).
    ServerRendered,
}

impl LogicSource {
    /// Spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CliRendered => "cli-rendered",
            Self::ServerExports => "server-exports",
            Self::ServerRendered => "server-rendered",
        }
    }
}

/// Everything a pack is built from.
#[derive(Debug, Clone)]
pub struct PackInput {
    /// The release definition.
    pub release: ReleaseDef,
    /// The changes since the previous release, oldest first.
    pub changes: Vec<ChangeInput>,
    /// The register file the last change was analysed with.
    pub register: Option<Vec<u8>>,
    /// Serial assignment events (all of the project; the pack keeps those of this release).
    pub serial_events: Vec<SerialEvent>,
    /// Programming-logic archive files.
    pub logic: Vec<LogicFile>,
    /// How the archive was made.
    pub logic_source: LogicSource,
    /// Keys trusted to have signed the change records and approvals (the pack key is always
    /// trusted).
    pub record_keys: Vec<PublicKey>,
    /// Version of the generating tool.
    pub tool: String,
}

/// Why no pack was built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackError {
    /// The input is malformed (each problem listed).
    Invalid(Vec<String>),
    /// A release precondition is not met (FR-062): the missing items.
    Preconditions(Vec<String>),
    /// Signing or rendering failed.
    Internal(String),
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Invalid(p) => write!(f, "the release input is not valid: {}", p.join("; ")),
            Self::Preconditions(p) => write!(
                f,
                "the release pack was not generated; missing: {}",
                p.join("; ")
            ),
            Self::Internal(m) => write!(f, "internal error: {m}"),
        }
    }
}

impl std::error::Error for PackError {}

/// A generated pack.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pack {
    /// Pack id (also the archive's top folder).
    pub pack_id: String,
    /// Release id.
    pub release_id: String,
    /// Files by relative path, including `manifest.json` and `manifest.dsse.json`.
    pub files: BTreeMap<String, Vec<u8>>,
    /// Modification time written into the archive (the release time).
    pub mtime: u64,
}

impl Pack {
    /// The deterministic ustar archive (top folder = pack id).
    ///
    /// # Errors
    /// A path that does not fit a ustar header (cannot happen for pack paths).
    pub fn to_tar(&self) -> Result<Vec<u8>, String> {
        tar::write_tar(&self.pack_id, &self.files, self.mtime)
    }

    /// SHA-256 of `manifest.json` (what EP-03 of the next release names).
    pub fn manifest_sha256(&self) -> Sha256Digest {
        sha256(self.files.get(MANIFEST_JSON).map_or(&[][..], Vec::as_slice))
    }
}

// ------------------------------------------------------------------ small JSON readers

pub(crate) fn field<'a>(v: &'a Value, k: &str) -> Option<&'a Value> {
    match v {
        Value::Object(o) => o.get(k),
        _ => None,
    }
}

pub(crate) fn text<'a>(v: &'a Value, k: &str) -> &'a str {
    match field(v, k) {
        Some(Value::String(s)) => s,
        _ => "",
    }
}

pub(crate) fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match field(v, k) {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

// ------------------------------------------------------------------ preconditions

/// A change that passed every check, ready for the elements.
pub(crate) struct Prepared<'a> {
    pub(crate) input: &'a ChangeInput,
    pub(crate) record: ChangeRecord,
    pub(crate) record_key: PublicKey,
    pub(crate) approval: Option<Approval>,
    pub(crate) approval_key: Option<PublicKey>,
    pub(crate) result: ResultInput,
    pub(crate) report: Report,
    pub(crate) findings: Vec<Finding>,
    pub(crate) tests: &'a TestRecord,
}

fn first_failure(v: &Verification) -> String {
    v.checks
        .iter()
        .find(|c| c.status == Status::Failed)
        .map_or_else(String::new, |c| format!("{}: {}", c.name, c.detail))
}

fn key_for(bytes: &[u8], keys: &[PublicKey]) -> Option<PublicKey> {
    let env = lp_evidence::Envelope::parse(bytes).ok()?;
    let id = env.signatures.first()?.keyid.clone();
    keys.iter().find(|k| k.key_id() == id).copied()
}

/// The tests suggested by the change's revalidation scope (test ids).
pub fn suggested_tests(result: &Value) -> Vec<String> {
    let Some(r) = field(result, "revalidation") else {
        return Vec::new();
    };
    list(r, "tests")
        .iter()
        .filter(|t| matches!(field(t, "suggested"), Some(Value::Bool(true))))
        .map(|t| text(t, "id").to_owned())
        .filter(|s| !s.is_empty())
        .collect()
}

/// Checks one change; pushes missing items (prefixed with the change id).
fn prepare_change<'a>(
    ch: &'a ChangeInput,
    keys: &[PublicKey],
    tool: &str,
    missing: &mut Vec<String>,
) -> Option<Prepared<'a>> {
    let m0 = missing.len();
    let mut miss = |s: String| missing.push(format!("change {}: {s}", ch.id));
    let Some(record_key) = key_for(&ch.record, keys) else {
        miss("the change record is not signed by a trusted key".to_owned());
        return None;
    };
    let (rv, record) = verify_record(&ch.record, &record_key);
    let record = match record {
        Some(r) if rv.passed() => r,
        _ => {
            miss(format!(
                "the signed change record does not verify ({})",
                first_failure(&rv)
            ));
            return None;
        }
    };
    let (approval, approval_key) = if let Some(ab) = &ch.approval {
        if let Some(k) = key_for(ab, keys) {
            let (av, ap) = verify_approval(ab, &k, &ch.record, Some(&record));
            match ap {
                Some(a) if av.passed() => (Some(a), Some(k)),
                _ => {
                    miss(format!(
                        "the approval statement does not verify ({})",
                        first_failure(&av)
                    ));
                    (None, None)
                }
            }
        } else {
            miss("the approval statement is not signed by a trusted key".to_owned());
            (None, None)
        }
    } else {
        if record.decision.decision != DecisionKind::Approved {
            miss(format!(
                "no approved record: the record's decision is {:?} and there is no approval statement",
                record.decision.decision.as_str()
            ));
        }
        (None, None)
    };
    let result = match ResultInput::parse(&ch.result) {
        Ok(r) => r,
        Err(e) => {
            miss(format!("the analysis result cannot be read ({e})"));
            return None;
        }
    };
    let rec_in = match RecordInput::read(&ch.record, Some(&record_key)) {
        Ok(r) => r,
        Err(e) => {
            miss(format!("the change record cannot be read ({e})"));
            return None;
        }
    };
    let mut report = match Report::new(tool, result.clone()).with_record(rec_in) {
        Ok(r) => r,
        Err(e) => {
            miss(format!(
                "the analysis result does not belong to the change record ({e})"
            ));
            return None;
        }
    };
    if let (Some(ab), Some(k)) = (&ch.approval, approval_key.as_ref())
        && let Err(e) = report.add_approval(ab, Some(k))
    {
        miss(format!(
            "the approval does not belong to the change record ({e})"
        ));
    }
    report.workflow.clone_from(&ch.workflow);
    let findings = lp_evidence::findings_of_result(&result.doc).unwrap_or_default();
    let Some(tests) = &ch.tests else {
        miss("no recorded tests (attach the test-result references after approval)".to_owned());
        return None;
    };
    for p in tests.problems() {
        miss(format!("recorded tests: {p}"));
    }
    let rh = record.binding.record_hash().to_hex();
    if tests.record_hash != rh {
        miss(format!(
            "the recorded tests belong to record {}, not to the approved record {rh}",
            tests.record_hash
        ));
    }
    if !tests.acceptance_confirmed {
        miss(
            "the recorded tests do not confirm that the vendor's acceptance steps were done"
                .to_owned(),
        );
    }
    for t in tests
        .tests
        .iter()
        .filter(|t| t.outcome == TestOutcome::Failed)
    {
        miss(format!("test {} is recorded as failed", t.test_id));
    }
    let entered: BTreeSet<&str> = tests.tests.iter().map(|t| t.test_id.as_str()).collect();
    for s in suggested_tests(&result.doc) {
        if !entered.contains(s.as_str()) {
            miss(format!(
                "suggested test {s} has no recorded result (enter it, or enter it as not run with a reason)"
            ));
        }
    }
    if missing.len() > m0 {
        return None;
    }
    Some(Prepared {
        input: ch,
        record,
        record_key,
        approval,
        approval_key,
        result,
        report,
        findings,
        tests,
    })
}

/// The release preconditions (FR-062): every missing item, in a stable order. Empty when the
/// pack can be generated. Also used by the server to show what is missing before the release
/// manager asks for the pack.
pub fn preconditions(input: &PackInput, pack_key: &PublicKey) -> Vec<String> {
    match prepare(input, pack_key) {
        Ok(_) => Vec::new(),
        Err(PackError::Preconditions(m) | PackError::Invalid(m)) => m,
        Err(PackError::Internal(e)) => vec![e],
    }
}

fn prepare<'a>(input: &'a PackInput, pack_key: &PublicKey) -> Result<Vec<Prepared<'a>>, PackError> {
    let rel = &input.release;
    let mut invalid = rel.problems();
    let mut ids = BTreeSet::new();
    for ch in &input.changes {
        if !model::id_ok(&ch.id) {
            invalid.push(format!(
                "change id {:?}: 1 to 64 of A-Z a-z 0-9 . _ -",
                ch.id
            ));
        } else if !ids.insert(ch.id.as_str()) {
            invalid.push(format!("change {} listed twice", ch.id));
        }
        if !model::short_ok(&ch.title) {
            invalid.push(format!("change {}: title", ch.id));
        }
    }
    for e in &input.serial_events {
        if e.serials.is_empty()
            || !e.serials.iter().all(|s| serials::serial_ok(s))
            || !e.serials.windows(2).all(|w| w[0] < w[1])
        {
            invalid.push(format!(
                "serial event {}: serial numbers must be valid, sorted and unique",
                e.seq
            ));
        }
    }
    for l in &input.logic {
        if l.bytes.len() as u64 > lp_evidence::pack::MAX_PACK_FILE_BYTES
            || !model::short_ok(&l.origin)
        {
            invalid.push(format!(
                "logic file {:?}: origin 1 to 200 printable characters, at most {} bytes",
                l.origin,
                lp_evidence::pack::MAX_PACK_FILE_BYTES
            ));
        }
    }
    if !invalid.is_empty() {
        return Err(PackError::Invalid(invalid));
    }
    let mut keys = vec![*pack_key];
    keys.extend(input.record_keys.iter().copied());
    let mut missing = Vec::new();
    if input.changes.is_empty() {
        missing.push(
            "no change: a release needs at least one approved change record since the previous release"
                .to_owned(),
        );
    }
    let mut prepared = Vec::new();
    for ch in &input.changes {
        if let Some(p) = prepare_change(ch, &keys, &input.tool, &mut missing) {
            prepared.push(p);
        }
    }
    // The versions must form one chain from the previous release to the final version.
    if prepared.len() == input.changes.len() {
        if let (Some(prev), Some(first)) = (&rel.previous, prepared.first()) {
            let base = first.record.binding.old.snapshot_id.to_hex();
            if base != prev.final_snapshot {
                missing.push(format!(
                    "change {}: its old version (snapshot {base}) is not the final version of the previous release {} (snapshot {})",
                    first.input.id, prev.release_id, prev.final_snapshot
                ));
            }
        }
        for w in prepared.windows(2) {
            if let [a, b] = w
                && a.record.binding.new.snapshot_id != b.record.binding.old.snapshot_id
            {
                missing.push(format!(
                    "change {}: its old version is not the new version of change {} (the changes do not form one chain)",
                    b.input.id, a.input.id
                ));
            }
        }
        if let Some(last) = prepared.last() {
            let files: BTreeSet<&str> = last
                .record
                .binding
                .new
                .files
                .iter()
                .map(|(p, _)| p.as_str())
                .collect();
            for it in &rel.identification {
                if let Some(f) = &it.file
                    && !files.contains(f.as_str())
                {
                    missing.push(format!(
                        "identification {}: file {f:?} is not part of the final version",
                        it.name
                    ));
                }
            }
            match &input.register {
                None => missing.push("the register file of the last change is missing".to_owned()),
                Some(r) if sha256(r) != last.record.binding.register_sha256 => missing.push(format!(
                    "the register file given (SHA-256 {}) is not the one the last change was analysed with ({})",
                    sha256(r),
                    last.record.binding.register_sha256
                )),
                Some(_) => {}
            }
        }
    }
    if rel.signatures.is_empty() {
        missing.push(
            "no final vendor signature: enter the collective signature from the safety printout"
                .to_owned(),
        );
    }
    if rel.identification.is_empty() {
        missing.push(
            "the identification manifest lists no safety-relevant program or block".to_owned(),
        );
    }
    if input.logic.is_empty() {
        missing.push("the programming-logic archive is empty".to_owned());
    }
    let logic_bytes: u64 = input.logic.iter().map(|l| l.bytes.len() as u64).sum();
    if logic_bytes > MAX_LOGIC_BYTES {
        missing.push(format!(
            "the programming-logic archive is larger than {MAX_LOGIC_BYTES} bytes"
        ));
    }
    if missing.is_empty() {
        Ok(prepared)
    } else {
        Err(PackError::Preconditions(missing))
    }
}

/// The canonical form of a server review history (`logicproof.review-history/1`, PK-04):
/// every field of [`Workflow`], absent optional fields as `null`, history in recorded order.
pub fn review_history_value(w: &Workflow) -> Value {
    let mut o = Object::new();
    o.insert("schema", REVIEW_HISTORY_SCHEMA);
    o.insert("title", w.title.as_str());
    o.insert("status", w.status.as_str());
    o.insert("author", w.author.as_str());
    o.insert("created_at", w.created_at.as_str());
    o.insert(
        "history",
        Value::Array(
            w.history
                .iter()
                .map(|h| {
                    let mut x = Object::new();
                    x.insert("at", h.at.as_str());
                    x.insert("actor", h.actor.as_str());
                    x.insert("action", h.action.as_str());
                    x.insert("role", h.role.as_deref());
                    x.insert("status", h.status.as_str());
                    x.insert("reason", h.reason.as_deref());
                    Value::Object(x)
                })
                .collect(),
        ),
    );
    o.insert(
        "approval",
        w.approval.as_ref().map(|a| {
            let mut x = Object::new();
            x.insert("approver", a.approver.as_str());
            x.insert("role", a.role.as_str());
            x.insert("at", a.at.as_str());
            x.insert("reason", a.reason.as_str());
            x.insert("record_hash", a.record_hash.as_str());
            x.insert("key_id", a.key_id.as_str());
            x.insert("policy", a.policy.as_str());
            x.insert("approval_sha256", a.approval_sha256.as_deref());
            Value::Object(x)
        }),
    );
    Value::Object(o)
}

/// The canonical value the pack id is derived from: everything that goes into the pack, by
/// hash.
fn pack_input_value(input: &PackInput, events: &[&SerialEvent]) -> Value {
    let mut o = Object::new();
    o.insert("schema", PACK_INPUT_SCHEMA);
    o.insert("tool", input.tool.as_str());
    o.insert("release", input.release.to_value());
    o.insert(
        "changes",
        Value::Array(
            input
                .changes
                .iter()
                .map(|c| {
                    let mut x = Object::new();
                    x.insert("id", c.id.as_str());
                    x.insert("title", c.title.as_str());
                    x.insert("record_sha256", sha256(&c.record).to_hex());
                    x.insert(
                        "approval_sha256",
                        c.approval.as_ref().map(|a| sha256(a).to_hex()),
                    );
                    x.insert("result_sha256", sha256(&c.result).to_hex());
                    x.insert(
                        "tests_sha256",
                        c.tests.as_ref().map(|t| t.sha256().to_hex()),
                    );
                    x.insert(
                        "workflow_sha256",
                        c.workflow.as_ref().map(|w| {
                            sha256(&to_canonical_bytes(&review_history_value(w))).to_hex()
                        }),
                    );
                    Value::Object(x)
                })
                .collect(),
        ),
    );
    o.insert(
        "register_sha256",
        input.register.as_ref().map(|r| sha256(r).to_hex()),
    );
    o.insert(
        "serial_events",
        Value::Array(events.iter().map(|e| e.to_value()).collect()),
    );
    o.insert("logic_source", input.logic_source.as_str());
    o.insert(
        "logic",
        Value::Array(
            input
                .logic
                .iter()
                .map(|l| {
                    let mut x = Object::new();
                    x.insert("origin", l.origin.as_str());
                    x.insert("kind", l.kind.as_str());
                    x.insert("sha256", sha256(&l.bytes).to_hex());
                    Value::Object(x)
                })
                .collect(),
        ),
    );
    Value::Object(o)
}

/// Builds the pack.
///
/// # Errors
/// [`PackError::Invalid`] for a malformed input, [`PackError::Preconditions`] with every
/// missing item (FR-062), [`PackError::Internal`] when signing or a rendering fails.
pub fn build_pack(input: &PackInput, signer: &dyn Signer) -> Result<Pack, PackError> {
    let pack_key = signer.public_key();
    let prepared = prepare(input, &pack_key)?;
    let events = serials::events_for_release(&input.serial_events, &input.release.release_id);
    let id_hash = sha256(&to_canonical_bytes(&pack_input_value(input, &events)));
    let pack_id = format!("lp-pack-{}", &id_hash.to_hex()[..20]);
    let files = elements::build(input, &prepared, &events, &pack_id, &pack_key)?;
    let manifest = lp_evidence::pack::PackManifest {
        pack_id: pack_id.clone(),
        release_id: input.release.release_id.clone(),
        files: files.list,
    };
    let (mj, md) = manifest
        .sign(signer)
        .map_err(|e| PackError::Internal(format!("manifest: {e}")))?;
    let mut all = files.bytes;
    all.insert(MANIFEST_JSON.to_owned(), mj);
    all.insert(lp_evidence::pack::MANIFEST_DSSE.to_owned(), md);
    Ok(Pack {
        pack_id,
        release_id: input.release.release_id.clone(),
        files: all,
        mtime: tar::epoch_seconds(&input.release.released_at),
    })
}

/// Reads a pack from its files and returns what a following release needs about it (EP-03):
/// release id, pack id, manifest SHA-256, final snapshot and signatures. The pack must verify
/// with `trusted`.
///
/// # Errors
/// A message naming the first problem.
pub fn previous_of(
    files: &BTreeMap<String, Vec<u8>>,
    trusted: &PublicKey,
) -> Result<PreviousRelease, String> {
    let (v, m) = lp_evidence::pack::verify_pack(files, trusted);
    if !v.passed() {
        return Err(format!(
            "the previous pack does not verify ({})",
            first_failure(&v)
        ));
    }
    let m = m.ok_or("the previous pack has no manifest")?;
    let header = files
        .get(elements::HEADER_PATH)
        .ok_or("the previous pack has no EP-01 header")?;
    let h: serde_json::Value =
        serde_json::from_slice(header).map_err(|e| format!("EP-01 header: {e}"))?;
    let final_snapshot = h["final_snapshot"]
        .as_str()
        .ok_or("EP-01 header: no final_snapshot")?
        .to_owned();
    let signatures: Vec<VendorSignature> = h["signatures"]
        .as_array()
        .ok_or("EP-01 header: no signatures")?
        .iter()
        .map(|s| {
            Ok(VendorSignature {
                name: s["name"].as_str().ok_or("signature name")?.to_owned(),
                value: s["value"].as_str().ok_or("signature value")?.to_owned(),
                source: s["source"].as_str().ok_or("signature source")?.to_owned(),
                confirmed_by: s["confirmed_by"].as_str().ok_or("confirmed_by")?.to_owned(),
                confirmed_at: s["confirmed_at"].as_str().ok_or("confirmed_at")?.to_owned(),
            })
        })
        .collect::<Result<_, &str>>()
        .map_err(|e| format!("EP-01 header: {e}"))?;
    Ok(PreviousRelease {
        release_id: m.release_id,
        pack_id: m.pack_id,
        manifest_sha256: sha256(&files[MANIFEST_JSON]).to_hex(),
        final_snapshot,
        signatures,
    })
}

#[cfg(test)]
mod tamper;
#[cfg(test)]
mod tests;
