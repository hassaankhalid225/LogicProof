//! Change impact record (PRD §8.3, FR-050–FR-056) as a single self-contained HTML file, as
//! canonical JSON (`logicproof.report/1`, schema in `schemas/report/report-1.schema.json`) and
//! as SARIF 2.1.0. PDF is not available in this version (ADR-0035): [`Format::Pdf`] gives
//! [`ReportError::PdfUnavailable`].
//!
//! The report is built from an analysis result (the `logicproof impact --json` document or a
//! bare impact report), optionally a signed change record, approval statements, server
//! workflow data and network diagrams. Every input is checked against the others before
//! anything is rendered (RP-02): a record that binds a different impact report, or an
//! approval of a different record, is refused.
//!
//! Language is chosen per rendering. The JSON form has no language: it carries codes and the
//! analysis output verbatim, so a translation never changes an analysis hash or the report
//! hash (RP-04). Design notes: `DESIGN_NOTES.md` (RP-xx).
#![forbid(unsafe_code)]
#![allow(
    clippy::many_single_char_names,
    reason = "short locals for record, binding and object builders"
)]

use std::fmt;

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value, sha256, to_canonical_bytes};
use lp_evidence::{
    Approval, ChangeRecord, Envelope, PublicKey, Statement, verify_approval, verify_record,
};
use lp_i18n::Lang;
use lp_ir::Network;
pub use rules::{RuleFinding, RuleSetId};

mod html;
pub mod regulation;
mod rules;
mod sarif;
mod views;

/// Schema id of the report JSON.
pub const REPORT_SCHEMA: &str = "logicproof.report/1";
/// Schema id of the language-specific view document the web app reads.
pub const VIEWS_SCHEMA: &str = "logicproof.report-views/1";
/// Version of the report templates (HTML layout, SARIF mapping). Part of the report JSON.
pub const TEMPLATE_VERSION: &str = "lp-report/2";
/// The impact-report schema this version reads.
pub const IMPACT_SCHEMA: &str = "logicproof.impact/1";
/// Largest input this crate reads (result documents, records, approvals).
pub const MAX_INPUT_BYTES: usize = 64 * 1024 * 1024;
/// Known limitations listed in every report (PRD §9.2).
pub const LIMITATIONS: [&str; 16] = [
    "L1", "L2", "L3", "L4", "L5", "L6", "L7", "L8", "L9", "L10", "L11", "L12", "L13", "L14", "L15",
    "L16",
];
/// The decision-support notice of the JSON and SARIF forms (PRD §8.3 H, verbatim).
pub const DISCLAIMER: &str = "This record supports the acceptance procedure of the PLC vendor. It does not replace the vendor compare, the safety printout or the functional tests, and it is not an acceptance or a certification.";

/// Output formats.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Format {
    /// Single self-contained HTML file.
    Html,
    /// Canonical JSON (`logicproof.report/1`).
    Json,
    /// SARIF 2.1.0.
    Sarif,
    /// PDF: not available in this version (ADR-0035).
    Pdf,
}

impl Format {
    /// Every format.
    pub const ALL: [Self; 4] = [Self::Html, Self::Json, Self::Sarif, Self::Pdf];

    /// Spelling on the command line and in the API.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Json => "json",
            Self::Sarif => "sarif",
            Self::Pdf => "pdf",
        }
    }

    /// Parses the spelling (exact, lowercase).
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|f| f.as_str() == s)
    }

    /// Media type of the output.
    pub const fn media_type(self) -> &'static str {
        match self {
            Self::Html => "text/html; charset=utf-8",
            Self::Json => "application/json",
            Self::Sarif => "application/sarif+json",
            Self::Pdf => "application/pdf",
        }
    }

    /// Usual file extension.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Json => "json",
            Self::Sarif => "sarif",
            Self::Pdf => "pdf",
        }
    }
}

/// Errors. Messages name the problem and what to do; they never contain key material.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReportError {
    /// An input file cannot be read as what it should be.
    Input(String),
    /// Inputs do not belong together (e.g. a record that binds another impact report).
    Inconsistent(String),
    /// A signature check failed.
    Signature(String),
    /// PDF output is not available in this version.
    PdfUnavailable,
    /// The message catalogue or a rendering failed (an internal error).
    Internal(String),
}

impl fmt::Display for ReportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Input(m) => write!(f, "input: {m}"),
            Self::Inconsistent(m) => write!(f, "inputs do not belong together: {m}"),
            Self::Signature(m) => write!(f, "signature check failed: {m}"),
            Self::PdfUnavailable => f.write_str(
                "PDF output is not available in this version: the PDF libraries evaluated \
                 (Typst) do not pass the dependency licence and advisory gates (ADR-0035, \
                 docs/legal/OPEN_QUESTIONS.md L-46). Use --format html and print it to PDF, or \
                 use json or sarif.",
            ),
            Self::Internal(m) => write!(f, "internal error: {m}"),
        }
    }
}

impl std::error::Error for ReportError {}

// ---------------------------------------------------------------------------------------------
// Small readers over canonical values (the result document is analysis output: read leniently,
// never trusted to have a field; a missing field shows as empty, never as "not affected").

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

pub(crate) fn opt_text<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    match field(v, k) {
        Some(Value::String(s)) => Some(s),
        _ => None,
    }
}

pub(crate) fn list<'a>(v: &'a Value, k: &str) -> &'a [Value] {
    match field(v, k) {
        Some(Value::Array(a)) => a,
        _ => &[],
    }
}

pub(crate) fn int(v: &Value, k: &str) -> i64 {
    match field(v, k) {
        Some(Value::Int(i)) => i.get(),
        _ => 0,
    }
}

pub(crate) fn strings(v: &Value, k: &str) -> Vec<String> {
    list(v, k)
        .iter()
        .filter_map(|x| match x {
            Value::String(s) => Some(s.clone()),
            _ => None,
        })
        .collect()
}

fn parse_json(bytes: &[u8], what: &str) -> Result<Value, ReportError> {
    if bytes.len() > MAX_INPUT_BYTES {
        return Err(ReportError::Input(format!(
            "{what}: larger than {MAX_INPUT_BYTES} bytes"
        )));
    }
    let j: serde_json::Value = serde_json::from_slice(bytes)
        .map_err(|e| ReportError::Input(format!("{what}: not JSON ({e})")))?;
    Value::from_json(&j).map_err(|e| ReportError::Input(format!("{what}: {e}")))
}

// ---------------------------------------------------------------------------------------------
// Inputs

/// What the result input was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceKind {
    /// The result document of `logicproof impact --json` or of the server.
    Result,
    /// A bare impact report (e.g. `record --report-out`).
    Impact,
}

impl SourceKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Result => "result",
            Self::Impact => "impact",
        }
    }
}

/// An analysis result, checked: the stated hashes match the content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultInput {
    /// The result document (a bare impact report is wrapped as `{impact, impact_hash}`).
    pub doc: Value,
    /// What the input was.
    pub kind: SourceKind,
    /// SHA-256 of the input file bytes.
    pub file_sha256: Sha256Digest,
    /// SHA-256 of the canonical impact-report bytes (what a change record binds).
    pub impact_sha256: Sha256Digest,
    /// `analysis` hash of the impact report.
    pub impact_hash: Sha256Digest,
}

impl ResultInput {
    /// Reads a result document or a bare impact report and checks its hashes (RP-02).
    ///
    /// # Errors
    /// Not JSON, floats, an unknown impact schema, or a stated hash that does not match the
    /// content.
    pub fn parse(bytes: &[u8]) -> Result<Self, ReportError> {
        let v = parse_json(bytes, "result")?;
        Self::from_value(v, sha256(bytes))
    }

    /// Checks an already parsed document (see [`ResultInput::parse`]).
    ///
    /// # Errors
    /// See [`ResultInput::parse`].
    pub fn from_value(v: Value, file_sha256: Sha256Digest) -> Result<Self, ReportError> {
        let (doc, kind) = if text(&v, "schema") == IMPACT_SCHEMA {
            let h = hash_value(HashKind::Analysis, &v);
            let mut o = Object::new();
            o.insert("impact_hash", h.to_hex());
            o.insert("impact", v);
            (Value::Object(o), SourceKind::Impact)
        } else if field(&v, "impact").is_some() {
            (v, SourceKind::Result)
        } else {
            return Err(ReportError::Input(
                "result: neither a result document (no \"impact\" member) nor an impact report"
                    .to_owned(),
            ));
        };
        let Some(impact) = field(&doc, "impact") else {
            return Err(ReportError::Input("result: no impact report".to_owned()));
        };
        let schema = text(impact, "schema");
        if schema != IMPACT_SCHEMA {
            return Err(ReportError::Input(format!(
                "result: impact schema {schema:?}, this version reads {IMPACT_SCHEMA:?}"
            )));
        }
        let impact_hash = hash_value(HashKind::Analysis, impact);
        let impact_sha256 = sha256(&to_canonical_bytes(impact));
        let check = |name: &str, member: &str| -> Result<(), ReportError> {
            let Some(part) = field(&doc, member) else {
                return Ok(());
            };
            let stated = text(&doc, name);
            let actual = hash_value(HashKind::Analysis, part).to_hex();
            if stated == actual {
                Ok(())
            } else {
                Err(ReportError::Inconsistent(format!(
                    "result: {name} is {stated:?}, but the content hashes to {actual}"
                )))
            }
        };
        check("impact_hash", "impact")?;
        check("revalidation_hash", "revalidation")?;
        check("vendor_compare_hash", "vendor_compare")?;
        if let Some(r) = field(&doc, "revalidation") {
            let bound = text(r, "impact_hash");
            if bound != impact_hash.to_hex() {
                return Err(ReportError::Inconsistent(format!(
                    "result: the revalidation scope was made for impact report {bound:?}, not \
                     for {impact_hash}"
                )));
            }
        }
        Ok(Self {
            doc,
            kind,
            file_sha256,
            impact_sha256,
            impact_hash,
        })
    }

    /// The impact report.
    pub fn impact(&self) -> &Value {
        field(&self.doc, "impact").unwrap_or(&Value::Null)
    }
}

/// Outcome of a signature check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SigCheck {
    /// Verified against the trusted key with this key id.
    Verified(String),
    /// No key given: read, but the signature was not checked.
    NotChecked,
}

impl SigCheck {
    fn to_value(&self) -> Value {
        let mut o = Object::new();
        match self {
            Self::Verified(k) => {
                o.insert("status", "verified");
                o.insert("key_id", k.as_str());
            }
            Self::NotChecked => {
                o.insert("status", "not-checked");
            }
        }
        Value::Object(o)
    }
}

fn failed_checks(v: &lp_evidence::Verification) -> String {
    v.checks
        .iter()
        .filter(|c| c.status == lp_evidence::Status::Failed)
        .map(|c| format!("{}: {}", c.name, c.detail))
        .collect::<Vec<_>>()
        .join("; ")
}

/// A signed change record (`logicproof record`), read and checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordInput {
    /// The record.
    pub record: ChangeRecord,
    /// SHA-256 of the record file.
    pub file_sha256: Sha256Digest,
    /// The `record` hash.
    pub record_hash: Sha256Digest,
    /// Signature check outcome.
    pub signature: SigCheck,
    file: Vec<u8>,
}

impl RecordInput {
    /// Reads a record file. With a key, every check of `logicproof verify` that needs only the
    /// file must pass; without, the record is read and its stated hash checked.
    ///
    /// # Errors
    /// Not a change record, a stated hash that does not match, or a failed signature check.
    pub fn read(bytes: &[u8], key: Option<&PublicKey>) -> Result<Self, ReportError> {
        let (record, signature) = if let Some(k) = key {
            let (v, rec) = verify_record(bytes, k);
            if !v.passed() {
                return Err(ReportError::Signature(format!(
                    "change record: {}",
                    failed_checks(&v)
                )));
            }
            let rec = rec
                .ok_or_else(|| ReportError::Input("change record: could not be read".to_owned()))?;
            (rec, SigCheck::Verified(k.key_id()))
        } else {
            let env = Envelope::parse(bytes)
                .map_err(|e| ReportError::Input(format!("change record: {e}")))?;
            let st = Statement::parse(&env.payload)
                .map_err(|e| ReportError::Input(format!("change record: {e}")))?;
            let (rec, stated) = ChangeRecord::from_statement(&st)
                .map_err(|e| ReportError::Input(format!("change record: {e}")))?;
            if stated != rec.binding.record_hash() {
                return Err(ReportError::Inconsistent(format!(
                    "change record: stated record hash {stated} does not match its content ({})",
                    rec.binding.record_hash()
                )));
            }
            (rec, SigCheck::NotChecked)
        };
        Ok(Self {
            record_hash: record.binding.record_hash(),
            record,
            file_sha256: sha256(bytes),
            signature,
            file: bytes.to_vec(),
        })
    }

    fn to_value(&self) -> Value {
        let b = &self.record.binding;
        let d = &self.record.decision;
        let mut o = Object::new();
        o.insert("file_sha256", self.file_sha256.to_hex());
        o.insert("record_hash", self.record_hash.to_hex());
        o.insert("signature", self.signature.to_value());
        o.insert("tool_version", b.tool_version.as_str());
        o.insert("analysis", b.tool_versions.analysis.as_str());
        o.insert("catalogue_version", b.catalogue_version.as_str());
        o.insert("catalogue_hash", b.catalogue_hash.to_hex());
        o.insert("mode", b.mode.as_str());
        o.insert("kills", b.kills);
        if let Some(l) = &b.limits {
            o.insert("limits", l.to_value());
        }
        for (name, iv) in [("old", &b.old), ("new", &b.new)] {
            let mut x = Object::new();
            x.insert("snapshot_id", iv.snapshot_id.to_hex());
            x.insert("project_sem", iv.project_sem.to_hex());
            x.insert(
                "files",
                lp_canon::Int::try_from(iv.files.len() as u64).map_or(Value::Null, Value::Int),
            );
            x.insert("blocking", iv.blocking);
            o.insert(name, Value::Object(x));
        }
        o.insert("register_sha256", b.register_sha256.to_hex());
        if let Some(h) = &b.hints_sha256 {
            o.insert("hints_sha256", h.to_hex());
        }
        if let Some(vc) = &b.vendor_compare {
            let mut x = Object::new();
            x.insert("sha256", vc.sha256.to_hex());
            x.insert("content_hash", vc.content_hash.to_hex());
            x.insert("typed_by", vc.typed_by.as_str());
            o.insert("vendor_compare", Value::Object(x));
        }
        let mut dv = Object::new();
        dv.insert("reviewer", d.reviewer.as_str());
        dv.insert("decision", d.decision.as_str());
        dv.insert("reason", d.reason.as_str());
        dv.insert("at", d.at.as_str());
        o.insert("decision", Value::Object(dv));
        Value::Object(o)
    }
}

/// A signed approval statement (server, `approval/v1` or `/v2`), read and checked against the
/// record it approves.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalInput {
    /// The approval.
    pub approval: Approval,
    /// SHA-256 of the approval file.
    pub file_sha256: Sha256Digest,
    /// Signature check outcome.
    pub signature: SigCheck,
}

impl ApprovalInput {
    /// Reads an approval of `record`.
    ///
    /// # Errors
    /// Not an approval, an approval of another record, or a failed signature check.
    pub fn read(
        bytes: &[u8],
        key: Option<&PublicKey>,
        record: &RecordInput,
    ) -> Result<Self, ReportError> {
        let (approval, signature) = if let Some(k) = key {
            let (v, ap) = verify_approval(bytes, k, &record.file, Some(&record.record));
            if !v.passed() {
                return Err(ReportError::Signature(format!(
                    "approval: {}",
                    failed_checks(&v)
                )));
            }
            let ap = ap.ok_or_else(|| ReportError::Input("approval: could not be read".into()))?;
            (ap, SigCheck::Verified(k.key_id()))
        } else {
            let env =
                Envelope::parse(bytes).map_err(|e| ReportError::Input(format!("approval: {e}")))?;
            let st = Statement::parse(&env.payload)
                .map_err(|e| ReportError::Input(format!("approval: {e}")))?;
            let ap = Approval::from_statement(&st)
                .map_err(|e| ReportError::Input(format!("approval: {e}")))?;
            (ap, SigCheck::NotChecked)
        };
        if approval.record_sha256 != record.file_sha256
            || approval.record_hash != record.record_hash
        {
            return Err(ReportError::Inconsistent(format!(
                "approval: it approves record {} (file {}), not the given record {} (file {})",
                approval.record_hash,
                approval.record_sha256,
                record.record_hash,
                record.file_sha256
            )));
        }
        Ok(Self {
            approval,
            file_sha256: sha256(bytes),
            signature,
        })
    }

    fn to_value(&self) -> Value {
        let a = &self.approval;
        let mut o = Object::new();
        o.insert("file_sha256", self.file_sha256.to_hex());
        o.insert("signature", self.signature.to_value());
        o.insert("version", u32::from(a.version()));
        o.insert("record_hash", a.record_hash.to_hex());
        o.insert("record_sha256", a.record_sha256.to_hex());
        let mut r = Object::new();
        r.insert("id", a.reviewer.id.as_str());
        if let Some(n) = &a.reviewer.display_name {
            r.insert("display_name", n.as_str());
        }
        r.insert("role", a.reviewer.role.as_str());
        o.insert("reviewer", Value::Object(r));
        o.insert("reauthentication", a.reauthentication.as_str());
        o.insert("policy_id", a.policy_id.as_str());
        o.insert(
            "policy_version",
            lp_canon::Int::try_from(a.policy_version).map_or(Value::Null, Value::Int),
        );
        o.insert("reason", a.reason.as_str());
        o.insert("at", a.at.as_str());
        if let Some(an) = &a.audit_anchor {
            let mut x = Object::new();
            x.insert(
                "seq",
                lp_canon::Int::try_from(an.seq).map_or(Value::Null, Value::Int),
            );
            x.insert("entry_hash", an.entry_hash.to_hex());
            o.insert("audit_anchor", Value::Object(x));
        }
        Value::Object(o)
    }
}

/// One step of the server review history.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryStep {
    /// Time (server clock, RFC 3339).
    pub at: String,
    /// Person (display name and pseudonymous id as the server shows them).
    pub actor: String,
    /// Action (`created`, `submit`, `approve`, ...).
    pub action: String,
    /// Role acted in, if any.
    pub role: Option<String>,
    /// Status after the step.
    pub status: String,
    /// Reason given, if any.
    pub reason: Option<String>,
}

/// The server approval as stored with the analysis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerApproval {
    /// Approver (display name and id).
    pub approver: String,
    /// Role.
    pub role: String,
    /// Time.
    pub at: String,
    /// Reason.
    pub reason: String,
    /// Record hash approved.
    pub record_hash: String,
    /// Signing key id.
    pub key_id: String,
    /// Four-eyes policy (`id@version`).
    pub policy: String,
    /// SHA-256 of the signed approval statement, if stored.
    pub approval_sha256: Option<String>,
}

/// Review workflow data from the server (G).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Workflow {
    /// Analysis title.
    pub title: String,
    /// Current status.
    pub status: String,
    /// Author (display name and id).
    pub author: String,
    /// Creation time.
    pub created_at: String,
    /// Review history in order.
    pub history: Vec<HistoryStep>,
    /// The approval, if approved.
    pub approval: Option<ServerApproval>,
}

fn opt_insert(o: &mut Object, k: &str, v: Option<&String>) {
    if let Some(v) = v {
        o.insert(k, v.as_str());
    }
}

impl Workflow {
    fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("title", self.title.as_str());
        o.insert("status", self.status.as_str());
        o.insert("author", self.author.as_str());
        o.insert("created_at", self.created_at.as_str());
        let hist = self
            .history
            .iter()
            .map(|h| {
                let mut x = Object::new();
                x.insert("at", h.at.as_str());
                x.insert("actor", h.actor.as_str());
                x.insert("action", h.action.as_str());
                opt_insert(&mut x, "role", h.role.as_ref());
                x.insert("status", h.status.as_str());
                opt_insert(&mut x, "reason", h.reason.as_ref());
                Value::Object(x)
            })
            .collect::<Vec<_>>();
        o.insert("history", Value::Array(hist));
        if let Some(a) = &self.approval {
            let mut x = Object::new();
            x.insert("approver", a.approver.as_str());
            x.insert("role", a.role.as_str());
            x.insert("at", a.at.as_str());
            x.insert("reason", a.reason.as_str());
            x.insert("record_hash", a.record_hash.as_str());
            x.insert("key_id", a.key_id.as_str());
            x.insert("policy", a.policy.as_str());
            opt_insert(&mut x, "approval_sha256", a.approval_sha256.as_ref());
            o.insert("approval", Value::Object(x));
        }
        Value::Object(o)
    }
}

/// The result of one rule of the rule set (FR-041; optional section, RP-06). Filled from the
/// result's `impact.rules` by [`Report::new`] (ADR-0038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleCheck {
    /// Rule id (`RC-01`).
    pub rule: String,
    /// Check status: `checked`, `partial` or `not-checked` (RULES.md §1.3). Anything else is
    /// shown as recorded, never as checked.
    pub result: String,
    /// Rule name (`external-write-on-safety-path`).
    pub subject: String,
    /// Why the rule is partial or not checked (engine text, English; empty when checked).
    pub text: String,
    /// Rule version.
    pub version: u32,
    /// What could not be checked.
    pub not_checked: Vec<String>,
    /// The rule's findings, in rule-report order.
    pub findings: Vec<RuleFinding>,
}

/// A per-finding disposition by a person (optional section, RP-06), as bound by a signed
/// `approval/3` statement (filled by [`Report::add_approval`], ADR-0038).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disposition {
    /// Finding id (`f-` and 64 hex digits).
    pub finding: String,
    /// Disposition (`confirmed`, `not-relevant`, `product-defect`).
    pub disposition: String,
    /// Who (pseudonymous id).
    pub by: String,
    /// When.
    pub at: String,
    /// Justification as entered.
    pub reason: String,
    /// Finding source (`reconciliation`, `verdict`, `rule`).
    pub source: String,
    /// Finding kind (`R1`, `affected`, `RC-03`, ...).
    pub finding_kind: String,
    /// Role the person acted in.
    pub role: String,
    /// What the finding is about, when the result names it (block, function id, location).
    pub subject: Option<String>,
    /// The rule finding id (`RF-…`) of a rule finding.
    pub rule_finding: Option<String>,
}

/// One network to draw, old and new version (either may be absent).
#[derive(Debug, Clone, PartialEq)]
pub struct Diagram {
    /// Block name.
    pub unit: String,
    /// Network number (1-based).
    pub network: u32,
    /// Old version of the network.
    pub old: Option<Network>,
    /// New version of the network.
    pub new: Option<Network>,
}

/// A change impact record ready to render.
#[derive(Debug, Clone, PartialEq)]
pub struct Report {
    /// Version of the tool producing the report.
    pub generator: String,
    /// The analysis result.
    pub result: ResultInput,
    /// Signed change record, if given.
    pub record: Option<RecordInput>,
    /// Approvals of the record.
    pub approvals: Vec<ApprovalInput>,
    /// Server workflow data.
    pub workflow: Option<Workflow>,
    /// Network diagrams of changed networks.
    pub diagrams: Vec<Diagram>,
    /// The rule set the result was checked with, when the rule checks ran.
    pub rule_set: Option<RuleSetId>,
    /// Rule checks (FR-041), when a rule set ran.
    pub rule_checks: Option<Vec<RuleCheck>>,
    /// Dispositions of findings, when an approval binds them.
    pub dispositions: Option<Vec<Disposition>>,
    /// The project exports were read for diagrams (`--old`/`--new`): an empty diagram list then
    /// means that no LAD/FBD network changed, not that diagrams were not asked for.
    pub projects_read: bool,
}

impl Report {
    /// A report of a result only.
    ///
    /// The rule set and rule checks are taken from the result (`impact.rules`), when the rule
    /// checks ran.
    pub fn new(generator: impl Into<String>, result: ResultInput) -> Self {
        let (rule_set, rule_checks) = match rules::rule_checks_of(&result.doc) {
            Some((s, c)) => (Some(s), Some(c)),
            None => (None, None),
        };
        Self {
            generator: generator.into(),
            result,
            record: None,
            approvals: Vec::new(),
            workflow: None,
            diagrams: Vec::new(),
            rule_set,
            rule_checks,
            dispositions: None,
            projects_read: false,
        }
    }

    /// Adds the change record after checking that it binds exactly this result (RP-02).
    ///
    /// # Errors
    /// [`ReportError::Inconsistent`] naming the first mismatch.
    pub fn with_record(mut self, rec: RecordInput) -> Result<Self, ReportError> {
        let b = &rec.record.binding;
        let r = &self.result;
        let mism = |what: &str, bound: &str, shown: &str| {
            Err(ReportError::Inconsistent(format!(
                "the change record binds {what} {bound}, the result has {shown}"
            )))
        };
        if b.impact_sha256 != r.impact_sha256 {
            return mism(
                "the impact report",
                &b.impact_sha256.to_hex(),
                &r.impact_sha256.to_hex(),
            );
        }
        if b.impact_hash != r.impact_hash {
            return mism(
                "impact hash",
                &b.impact_hash.to_hex(),
                &r.impact_hash.to_hex(),
            );
        }
        for (what, bound, key) in [
            ("old project hash", b.old.project_sem, "old_project_sem"),
            ("new project hash", b.new.project_sem, "new_project_sem"),
            ("register hash", b.register_hash, "register_hash"),
        ] {
            if let Some(shown) = opt_text(&r.doc, key)
                && shown != bound.to_hex()
            {
                return mism(what, &bound.to_hex(), shown);
            }
        }
        self.record = Some(rec);
        Ok(self)
    }

    /// Reads and adds an approval of the record (needs [`Report::with_record`] first). The
    /// dispositions an `approval/3` binds become the report's dispositions (those of the last
    /// approval that binds any).
    ///
    /// # Errors
    /// No record, or see [`ApprovalInput::read`].
    pub fn add_approval(
        &mut self,
        bytes: &[u8],
        key: Option<&PublicKey>,
    ) -> Result<(), ReportError> {
        let Some(rec) = &self.record else {
            return Err(ReportError::Inconsistent(
                "an approval needs the change record it approves".to_owned(),
            ));
        };
        let a = ApprovalInput::read(bytes, key, rec)?;
        if let Some(ds) = rules::dispositions_of(&a.approval, &self.result.doc) {
            self.dispositions = Some(ds);
        }
        self.approvals.push(a);
        Ok(())
    }

    /// The language-independent report document (`logicproof.report/1`).
    pub fn to_value(&self) -> Value {
        let r = &self.result;
        let mut o = Object::new();
        o.insert("schema", REPORT_SCHEMA);
        let mut g = Object::new();
        g.insert("tool", self.generator.as_str());
        g.insert("template", TEMPLATE_VERSION);
        g.insert("render", lp_render::RENDER_VERSION);
        o.insert("generator", Value::Object(g));
        o.insert("notice", DISCLAIMER);
        let mut s = Object::new();
        s.insert("kind", r.kind.as_str());
        s.insert("file_sha256", r.file_sha256.to_hex());
        s.insert("impact_sha256", r.impact_sha256.to_hex());
        s.insert("impact_hash", r.impact_hash.to_hex());
        s.insert("analysis_version", text(r.impact(), "analysis_version"));
        o.insert("source", Value::Object(s));
        o.insert("result", r.doc.clone());
        if let Some(rec) = &self.record {
            o.insert("record", rec.to_value());
        }
        o.insert(
            "approvals",
            Value::Array(self.approvals.iter().map(ApprovalInput::to_value).collect()),
        );
        if let Some(w) = &self.workflow {
            o.insert("workflow", w.to_value());
        }
        o.insert(
            "diagrams",
            Value::Array(
                self.diagrams
                    .iter()
                    .map(|d| {
                        let mut x = Object::new();
                        x.insert("unit", d.unit.as_str());
                        x.insert("network", d.network);
                        x.insert("old", d.old.is_some());
                        x.insert("new", d.new.is_some());
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        o.insert(
            "regulation",
            Value::Array(
                regulation::QUOTES
                    .iter()
                    .map(|q| Value::from(q.id))
                    .collect(),
            ),
        );
        o.insert(
            "limitations",
            Value::Array(LIMITATIONS.iter().map(|l| Value::from(*l)).collect()),
        );
        if let Some(rs) = &self.rule_set {
            o.insert("rule_set", rs.to_value());
        }
        if let Some(rc) = &self.rule_checks {
            o.insert(
                "rule_checks",
                Value::Array(rc.iter().map(rules::rule_check_value).collect()),
            );
        }
        if let Some(ds) = &self.dispositions {
            o.insert(
                "dispositions",
                Value::Array(ds.iter().map(rules::disposition_value).collect()),
            );
        }
        if self.projects_read {
            o.insert("projects_read", true);
        }
        Value::Object(o)
    }

    /// The report JSON: canonical bytes (RFC 8785), no trailing newline.
    pub fn json_bytes(&self) -> Vec<u8> {
        to_canonical_bytes(&self.to_value())
    }

    /// SHA-256 of [`Report::json_bytes`]: the report hash shown in every rendering.
    pub fn report_sha256(&self) -> Sha256Digest {
        sha256(&self.json_bytes())
    }

    /// Renders the report.
    ///
    /// # Errors
    /// [`ReportError::PdfUnavailable`] for PDF; [`ReportError::Internal`] if the message
    /// catalogue does not load.
    pub fn render(&self, format: Format, lang: Lang) -> Result<Vec<u8>, ReportError> {
        match format {
            Format::Html => Ok(html::render(self, lang)?.into_bytes()),
            Format::Json => Ok(self.json_bytes()),
            Format::Sarif => Ok(sarif::render(self)),
            Format::Pdf => Err(ReportError::PdfUnavailable),
        }
    }

    /// The language-specific view document for the web diff page (`logicproof.report-views/1`):
    /// a text-diff view per change and a diagram view per network.
    ///
    /// # Errors
    /// [`ReportError::Internal`] if the message catalogue does not load.
    pub fn views(&self, lang: Lang) -> Result<Vec<u8>, ReportError> {
        views::render(self, lang)
    }
}

#[cfg(test)]
mod tests;
