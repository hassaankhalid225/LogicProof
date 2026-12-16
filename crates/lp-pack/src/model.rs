//! What a release is made of (PRD J5, §8.2; ADR-0040 decisions D-40-2..D-40-5): the release
//! definition entered by the release manager, the recorded tests of each change, serial
//! assignments and the people named in them. The server stores these types in its state file
//! and the CLI reads them from a release file, so both build the same pack.
//!
//! Every type checks itself ([`ReleaseDef::problems`] etc.) and has one canonical JSON form,
//! which is what the pack hashes. Times are RFC 3339 texts supplied by the caller (recorded
//! events, never the clock at generation time).

use lp_canon::{Int, Object, Sha256Digest, Value};
use lp_evidence::check_rfc3339;
use serde::{Deserialize, Serialize};

/// Schema of a test record.
pub const TEST_RECORD_SCHEMA: &str = "logicproof.test-record/1";
/// Schema of a release definition.
pub const RELEASE_SCHEMA: &str = "logicproof.release/1";
/// Minimum retention period in years (NFR-050, FR-066).
pub const MIN_RETENTION_YEARS: u32 = 5;
/// Default retention period in years.
pub const DEFAULT_RETENTION_YEARS: u32 = 10;
/// Longest free text (reasons, notes, references).
pub const MAX_TEXT: usize = 2000;
/// Longest short field (names, labels, versions).
pub const MAX_SHORT: usize = 200;

/// Notice of every test record (J4 step 5: "record states LogicProof did not run or judge the
/// tests").
pub const TESTS_NOTICE: &str = "These test references were entered by the person named. LogicProof did not run, observe or judge the tests; it only checks that every suggested test has an entry.";

pub(crate) fn short_ok(s: &str) -> bool {
    !s.trim().is_empty() && s.chars().count() <= MAX_SHORT && !s.chars().any(char::is_control)
}

pub(crate) fn text_ok(s: &str) -> bool {
    s.chars().count() <= MAX_TEXT && !s.chars().any(|c| c.is_control() && c != '\n' && c != '\t')
}

pub(crate) fn uint(n: u64) -> Value {
    Int::try_from(n).map_or_else(|_| Value::from(n.to_string()), Value::Int)
}

fn opt(v: Option<&str>) -> Value {
    v.map_or(Value::Null, Value::from)
}

/// A person as the pack names them: pseudonymous id and role; the display name only where the
/// generator resolved it from its identity register (ARCHITECTURE §12.3, PD-1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// Pseudonymous person id (or a free-text id in CLI releases).
    pub id: String,
    /// Role acted in.
    pub role: String,
    /// Display name, if resolved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl Person {
    /// Canonical value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        o.insert("role", self.role.as_str());
        o.insert("name", opt(self.name.as_deref()));
        Value::Object(o)
    }

    /// How HTML pages show the person: `Name (id, role)` or `id (role)`.
    pub fn label(&self) -> String {
        match &self.name {
            Some(n) => format!("{n} ({}, {})", self.id, self.role),
            None => format!("{} ({})", self.id, self.role),
        }
    }

    fn check(&self, ctx: &str, out: &mut Vec<String>) {
        if !short_ok(&self.id) || !short_ok(&self.role) {
            out.push(format!(
                "{ctx}: id and role must be 1 to {MAX_SHORT} printable characters"
            ));
        }
        if self.name.as_deref().is_some_and(|n| !short_ok(n)) {
            out.push(format!("{ctx}.name: 1 to {MAX_SHORT} printable characters"));
        }
    }
}

/// A vendor signature as confirmed by a person from the safety printout (EP-02, J5 step 1).
/// LogicProof does not read signatures from the controller; an API value would be labelled
/// "first indication" (PRD §8.2) and is not supported in v1.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct VendorSignature {
    /// What the signature is, e.g. `collective F-signature`.
    pub name: String,
    /// The value as printed (e.g. `0x3C4F9A21`).
    pub value: String,
    /// Where it was read, e.g. `safety printout 2026-12-16, page 3`.
    pub source: String,
    /// Who confirmed it (person id).
    pub confirmed_by: String,
    /// When (RFC 3339).
    pub confirmed_at: String,
}

impl VendorSignature {
    /// Canonical value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("name", self.name.as_str());
        o.insert("value", self.value.as_str());
        o.insert("source", self.source.as_str());
        o.insert("confirmed_by", self.confirmed_by.as_str());
        o.insert("confirmed_at", self.confirmed_at.as_str());
        o.insert("confirmation", "human-confirmed");
        Value::Object(o)
    }

    fn check(&self, ctx: &str, out: &mut Vec<String>) {
        for (k, v) in [
            ("name", &self.name),
            ("value", &self.value),
            ("source", &self.source),
            ("confirmed_by", &self.confirmed_by),
        ] {
            if !short_ok(v) {
                out.push(format!("{ctx}.{k}: 1 to {MAX_SHORT} printable characters"));
            }
        }
        if let Err(e) = check_rfc3339(&self.confirmed_at) {
            out.push(format!("{ctx}.confirmed_at: {e}"));
        }
    }
}

/// Kinds of identification entries.
pub const IDENT_KINDS: [&str; 4] = ["program", "block", "library", "firmware"];

/// One safety-relevant program, block, library or firmware in the identification manifest
/// (FR-067), as confirmed by the release manager.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct IdentItem {
    /// Name as the engineering tool shows it.
    pub name: String,
    /// One of [`IDENT_KINDS`].
    pub kind: String,
    /// Version label.
    pub version: String,
    /// Vendor signature of this item (human-confirmed), if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// Export file of the final version this item is in (path as in the change record); its
    /// SHA-256 is taken from the signed record, never entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// Kinds of entered software components (FR-068: "firmware versions if entered").
pub const COMPONENT_KINDS: [&str; 4] = ["firmware", "library", "application", "device"];

/// A software component entered by the release manager for the SBOM-style list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Component {
    /// Name.
    pub name: String,
    /// One of [`COMPONENT_KINDS`].
    pub kind: String,
    /// Version.
    pub version: String,
    /// Supplier, if entered.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supplier: Option<String>,
    /// SHA-256 of the component's file, if entered (64 lowercase hex digits).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

/// The previous release this one builds on (EP-03).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PreviousRelease {
    /// Release id.
    pub release_id: String,
    /// Pack id.
    pub pack_id: String,
    /// SHA-256 of that pack's `manifest.json`.
    pub manifest_sha256: String,
    /// Snapshot id of its final version (the baseline of the first change of this release).
    pub final_snapshot: String,
    /// Its confirmed signatures.
    pub signatures: Vec<VendorSignature>,
}

/// The audit-log entry that records the release (EP-15).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AuditRef {
    /// Sequence number.
    pub seq: u64,
    /// Entry hash (64 lowercase hex digits).
    pub entry_hash: String,
}

/// Export methods (EP-02).
pub const EXPORT_METHODS: [&str; 3] = ["user-export", "agent", "git-commit"];

/// A release as entered and recorded (J5 step 1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReleaseDef {
    /// Release id (A-Z a-z 0-9 . _ -).
    pub release_id: String,
    /// Release label shown to people, e.g. `Press line V2.4`.
    pub label: String,
    /// Project id.
    pub project_id: String,
    /// Project name.
    pub project_name: String,
    /// Manufacturer.
    pub manufacturer: String,
    /// Machine type.
    pub machine_type: String,
    /// Pack language (`en`, `de`).
    pub language: String,
    /// When the release was recorded (RFC 3339; the release event, never generation time).
    pub released_at: String,
    /// Who released it.
    pub released_by: Person,
    /// How the exports were made (one of [`EXPORT_METHODS`]).
    pub export_method: String,
    /// Engineering tool and version as entered (e.g. `TIA Portal V19 Update 3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engineering_tool: Option<String>,
    /// Final vendor signatures, confirmed from the safety printout.
    pub signatures: Vec<VendorSignature>,
    /// SHA-256 of the safety printout file, if given.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub printout_sha256: Option<String>,
    /// Identification manifest entries (FR-067).
    pub identification: Vec<IdentItem>,
    /// Entered components for the SBOM-style list (FR-068).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub components: Vec<Component>,
    /// The previous release, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous: Option<PreviousRelease>,
    /// The audit entry that records the release, if generated by a server.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub audit_anchor: Option<AuditRef>,
    /// Retention period in years (≥ 5).
    pub retention_years: u32,
}

/// `true` for ids made of A-Z a-z 0-9 . _ - (1 to 64 characters).
pub fn id_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

fn hex_ok(s: &str) -> bool {
    s.parse::<Sha256Digest>().is_ok()
}

impl ReleaseDef {
    /// Everything wrong with the definition (empty when valid).
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if !id_ok(&self.release_id) {
            p.push("release_id: 1 to 64 of A-Z a-z 0-9 . _ -".to_owned());
        }
        for (k, v) in [
            ("label", &self.label),
            ("project_id", &self.project_id),
            ("project_name", &self.project_name),
            ("manufacturer", &self.manufacturer),
            ("machine_type", &self.machine_type),
        ] {
            if !short_ok(v) {
                p.push(format!("{k}: 1 to {MAX_SHORT} printable characters"));
            }
        }
        if lp_i18n::Lang::parse(&self.language).is_none() {
            p.push(format!("language {:?}: en or de", self.language));
        }
        if let Err(e) = check_rfc3339(&self.released_at) {
            p.push(format!("released_at: {e}"));
        }
        self.released_by.check("released_by", &mut p);
        if !EXPORT_METHODS.contains(&self.export_method.as_str()) {
            p.push(format!(
                "export_method {:?}: one of {}",
                self.export_method,
                EXPORT_METHODS.join(", ")
            ));
        }
        if self
            .engineering_tool
            .as_deref()
            .is_some_and(|t| !short_ok(t))
        {
            p.push(format!(
                "engineering_tool: 1 to {MAX_SHORT} printable characters"
            ));
        }
        for (i, s) in self.signatures.iter().enumerate() {
            s.check(&format!("signatures[{i}]"), &mut p);
        }
        if self.printout_sha256.as_deref().is_some_and(|h| !hex_ok(h)) {
            p.push("printout_sha256: 64 lowercase hex digits".to_owned());
        }
        for (i, it) in self.identification.iter().enumerate() {
            let ctx = format!("identification[{i}]");
            for (k, v) in [("name", &it.name), ("version", &it.version)] {
                if !short_ok(v) {
                    p.push(format!("{ctx}.{k}: 1 to {MAX_SHORT} printable characters"));
                }
            }
            if !IDENT_KINDS.contains(&it.kind.as_str()) {
                p.push(format!("{ctx}.kind: one of {}", IDENT_KINDS.join(", ")));
            }
            if it.signature.as_deref().is_some_and(|s| !short_ok(s)) {
                p.push(format!(
                    "{ctx}.signature: 1 to {MAX_SHORT} printable characters"
                ));
            }
            if it.file.as_deref().is_some_and(|s| !short_ok(s)) {
                p.push(format!("{ctx}.file: 1 to {MAX_SHORT} printable characters"));
            }
        }
        for (i, c) in self.components.iter().enumerate() {
            let ctx = format!("components[{i}]");
            for (k, v) in [("name", &c.name), ("version", &c.version)] {
                if !short_ok(v) {
                    p.push(format!("{ctx}.{k}: 1 to {MAX_SHORT} printable characters"));
                }
            }
            if !COMPONENT_KINDS.contains(&c.kind.as_str()) {
                p.push(format!("{ctx}.kind: one of {}", COMPONENT_KINDS.join(", ")));
            }
            if c.supplier.as_deref().is_some_and(|s| !short_ok(s)) {
                p.push(format!(
                    "{ctx}.supplier: 1 to {MAX_SHORT} printable characters"
                ));
            }
            if c.sha256.as_deref().is_some_and(|h| !hex_ok(h)) {
                p.push(format!("{ctx}.sha256: 64 lowercase hex digits"));
            }
        }
        if let Some(prev) = &self.previous {
            if !id_ok(&prev.release_id) || !short_ok(&prev.pack_id) {
                p.push("previous: release and pack id".to_owned());
            }
            if !hex_ok(&prev.manifest_sha256) || !hex_ok(&prev.final_snapshot) {
                p.push(
                    "previous: manifest_sha256 and final_snapshot are 64 lowercase hex digits"
                        .to_owned(),
                );
            }
            for (i, s) in prev.signatures.iter().enumerate() {
                s.check(&format!("previous.signatures[{i}]"), &mut p);
            }
        }
        if self
            .audit_anchor
            .as_ref()
            .is_some_and(|a| !hex_ok(&a.entry_hash))
        {
            p.push("audit_anchor.entry_hash: 64 lowercase hex digits".to_owned());
        }
        if self.retention_years < MIN_RETENTION_YEARS || self.retention_years > 100 {
            p.push(format!(
                "retention_years {}: at least {MIN_RETENTION_YEARS} (NFR-050), at most 100",
                self.retention_years
            ));
        }
        p
    }

    /// Canonical value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", RELEASE_SCHEMA);
        o.insert("release_id", self.release_id.as_str());
        o.insert("label", self.label.as_str());
        o.insert("project_id", self.project_id.as_str());
        o.insert("project_name", self.project_name.as_str());
        o.insert("manufacturer", self.manufacturer.as_str());
        o.insert("machine_type", self.machine_type.as_str());
        o.insert("language", self.language.as_str());
        o.insert("released_at", self.released_at.as_str());
        o.insert("released_by", self.released_by.to_value());
        o.insert("export_method", self.export_method.as_str());
        o.insert("engineering_tool", opt(self.engineering_tool.as_deref()));
        o.insert(
            "signatures",
            Value::Array(
                self.signatures
                    .iter()
                    .map(VendorSignature::to_value)
                    .collect(),
            ),
        );
        o.insert("printout_sha256", opt(self.printout_sha256.as_deref()));
        o.insert(
            "identification",
            Value::Array(
                self.identification
                    .iter()
                    .map(|i| {
                        let mut x = Object::new();
                        x.insert("name", i.name.as_str());
                        x.insert("kind", i.kind.as_str());
                        x.insert("version", i.version.as_str());
                        x.insert("signature", opt(i.signature.as_deref()));
                        x.insert("file", opt(i.file.as_deref()));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert(
            "components",
            Value::Array(
                self.components
                    .iter()
                    .map(|c| {
                        let mut x = Object::new();
                        x.insert("name", c.name.as_str());
                        x.insert("kind", c.kind.as_str());
                        x.insert("version", c.version.as_str());
                        x.insert("supplier", opt(c.supplier.as_deref()));
                        x.insert("sha256", opt(c.sha256.as_deref()));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert(
            "previous",
            self.previous.as_ref().map_or(Value::Null, |p| {
                let mut x = Object::new();
                x.insert("release_id", p.release_id.as_str());
                x.insert("pack_id", p.pack_id.as_str());
                x.insert("manifest_sha256", p.manifest_sha256.as_str());
                x.insert("final_snapshot", p.final_snapshot.as_str());
                x.insert(
                    "signatures",
                    Value::Array(p.signatures.iter().map(VendorSignature::to_value).collect()),
                );
                Value::Object(x)
            }),
        );
        o.insert(
            "audit_anchor",
            self.audit_anchor.as_ref().map_or(Value::Null, |a| {
                let mut x = Object::new();
                x.insert("seq", uint(a.seq));
                x.insert("entry_hash", a.entry_hash.as_str());
                Value::Object(x)
            }),
        );
        o.insert("retention_years", uint(u64::from(self.retention_years)));
        Value::Object(o)
    }
}

/// Outcome of one test as entered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum TestOutcome {
    /// The person reports the test passed.
    Passed,
    /// The person reports the test failed (a release is refused while one is recorded).
    Failed,
    /// Not run; the note gives the reason (a suggested test may be left out with a reason).
    NotRun,
}

impl TestOutcome {
    /// Spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Passed => "passed",
            Self::Failed => "failed",
            Self::NotRun => "not-run",
        }
    }
}

/// One test reference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestEntry {
    /// Test id (as in the validation plan / register, e.g. `VT-01`).
    pub test_id: String,
    /// Outcome as entered.
    pub outcome: TestOutcome,
    /// Reference to the customer's test result (report number, page, file name).
    pub reference: String,
    /// Note; required for `not-run`.
    #[serde(default)]
    pub note: String,
}

/// Test-result references attached to an approved change (J4 step 5, D-40-3). Bound to the
/// change record hash it belongs to, so a later change of the record makes it stale.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestRecord {
    /// [`TEST_RECORD_SCHEMA`].
    pub schema: String,
    /// `record` hash of the change record the tests belong to (hex).
    pub record_hash: String,
    /// When entered (RFC 3339).
    pub recorded_at: String,
    /// Who entered it.
    pub recorded_by: Person,
    /// The person confirms that the vendor's acceptance steps were done.
    pub acceptance_confirmed: bool,
    /// Test references.
    pub tests: Vec<TestEntry>,
}

impl TestRecord {
    /// Everything wrong with the record by itself (empty when valid).
    pub fn problems(&self) -> Vec<String> {
        let mut p = Vec::new();
        if self.schema != TEST_RECORD_SCHEMA {
            p.push(format!(
                "schema {:?}, expected {TEST_RECORD_SCHEMA:?}",
                self.schema
            ));
        }
        if !hex_ok(&self.record_hash) {
            p.push("record_hash: 64 lowercase hex digits".to_owned());
        }
        if let Err(e) = check_rfc3339(&self.recorded_at) {
            p.push(format!("recorded_at: {e}"));
        }
        self.recorded_by.check("recorded_by", &mut p);
        if self.tests.is_empty() {
            p.push("tests: at least one test reference".to_owned());
        }
        if self.tests.len() > 1000 {
            p.push("tests: at most 1000 entries".to_owned());
        }
        let mut seen = std::collections::BTreeSet::new();
        for (i, t) in self.tests.iter().enumerate() {
            let ctx = format!("tests[{i}]");
            if !short_ok(&t.test_id) {
                p.push(format!(
                    "{ctx}.test_id: 1 to {MAX_SHORT} printable characters"
                ));
            } else if !seen.insert(t.test_id.as_str()) {
                p.push(format!("{ctx}.test_id {:?} listed twice", t.test_id));
            }
            if !short_ok(&t.reference) {
                p.push(format!(
                    "{ctx}.reference: 1 to {MAX_SHORT} printable characters"
                ));
            }
            if !text_ok(&t.note) {
                p.push(format!("{ctx}.note: at most {MAX_TEXT} characters"));
            }
            if t.outcome == TestOutcome::NotRun && t.note.trim().chars().count() < 10 {
                p.push(format!(
                    "{ctx}: a test that was not run needs a note of at least 10 characters saying why"
                ));
            }
        }
        p
    }

    /// Canonical value (with the notice).
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", self.schema.as_str());
        o.insert("record_hash", self.record_hash.as_str());
        o.insert("recorded_at", self.recorded_at.as_str());
        o.insert("recorded_by", self.recorded_by.to_value());
        o.insert("acceptance_confirmed", self.acceptance_confirmed);
        o.insert(
            "tests",
            Value::Array(
                self.tests
                    .iter()
                    .map(|t| {
                        let mut x = Object::new();
                        x.insert("test_id", t.test_id.as_str());
                        x.insert("outcome", t.outcome.as_str());
                        x.insert("reference", t.reference.as_str());
                        x.insert("note", t.note.as_str());
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert("notice", TESTS_NOTICE);
        Value::Object(o)
    }

    /// SHA-256 of the canonical form (what the server's audit entry names).
    pub fn sha256(&self) -> Sha256Digest {
        lp_canon::sha256(&lp_canon::to_canonical_bytes(&self.to_value()))
    }
}

/// One serial assignment event (FR-064): serials assigned to a release with a date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SerialEvent {
    /// Order of the event (audit sequence number on the server, list position in the CLI).
    pub seq: u64,
    /// The serial numbers, expanded and sorted.
    pub serials: Vec<String>,
    /// The serials as entered (list or range).
    pub spec: String,
    /// Release they are assigned to.
    pub release_id: String,
    /// Upload or commissioning date as entered (`YYYY-MM-DD`).
    pub date: String,
    /// When recorded (RFC 3339).
    pub at: String,
    /// Who assigned.
    pub by: Person,
    /// Reason; required when a serial moves from another release.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
}

impl SerialEvent {
    /// Canonical value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("seq", uint(self.seq));
        o.insert(
            "serials",
            Value::Array(
                self.serials
                    .iter()
                    .map(|s| Value::from(s.as_str()))
                    .collect(),
            ),
        );
        o.insert("spec", self.spec.as_str());
        o.insert("release_id", self.release_id.as_str());
        o.insert("date", self.date.as_str());
        o.insert("at", self.at.as_str());
        o.insert("by", self.by.to_value());
        o.insert("reason", opt(self.reason.as_deref()));
        Value::Object(o)
    }
}
