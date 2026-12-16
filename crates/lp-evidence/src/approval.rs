//! The approval statement (ADR-0009 decision 2, ADR-0011, FR-053; EV-18, EV-20): the server's
//! attestation that an authenticated person approved one change record under a four-eyes
//! policy. It is a separate DSSE envelope next to the change record:
//!
//! - one subject, `change-record`, whose digest is the plain SHA-256 of the record file (the
//!   DSSE envelope bytes of the `change-record/v1` statement);
//! - the predicate names the record's `record` hash, the approver as authenticated, how the
//!   approver re-authenticated, the policy id and version in force, the reason and the time.
//!
//! Three versions (EV-20, EV-23; ADR-0027 condition 3, ADR-0034, D-02/L-31):
//!
//! - `approval/v3` (schema `logicproof.approval/3`, written by the server since ADR-0034): as
//!   v2, plus `dispositions`, the disposition of every finding of the analysis (finding id,
//!   source and kind, disposition, justification, who, role, when) as the approver saw them
//!   (FR-052, FR-040, AN-10). `logicproof verify` compares them with the findings of the
//!   re-run analysis ([`crate::check_dispositions`]).
//! - `approval/v2` (schema `logicproof.approval/2`): the approver is only the pseudonymous
//!   person id and the role. No name is inside the signed file, so the personal data stays in
//!   the identity register, where it can be redacted. Still read and verified.
//! - `approval/v1` (schema `logicproof.approval/1`, M7): also the display name. Still read and
//!   verified; no longer written by the server.
//!
//! The change record itself is unchanged (M6-lite records stay valid; ADR-0026 on EV-01).
//! [`verify_approval`] checks an approval file of either version against the record file it
//! names.

use lp_canon::{Int, Object, Sha256Digest, Value, sha256};

use crate::EvidenceError;
use crate::dsse::{Envelope, PAYLOAD_TYPE_IN_TOTO};
use crate::findings::{DispositionEntry, check_entries, dispositions_value};
use crate::json::Fields;
use crate::keys::{PublicKey, Signer};
use crate::record::{ChangeRecord, DecisionKind, MAX_REASON_CHARS, MAX_REVIEWER_CHARS, text_field};
use crate::statement::{PREDICATE_BASE, Statement, Subject};
use crate::time::check_rfc3339;
use crate::verify::Verification;

/// `schema` of the `approval/v1` predicate (with display name; read only).
pub const APPROVAL_SCHEMA: &str = "logicproof.approval/1";
/// `schema` of the `approval/v2` predicate (pseudonymous id and role only; written by the
/// server).
pub const APPROVAL_SCHEMA_V2: &str = "logicproof.approval/2";
/// `schema` of the `approval/v3` predicate (v2 plus the dispositions of the findings; written
/// by the server since ADR-0034).
pub const APPROVAL_SCHEMA_V3: &str = "logicproof.approval/3";
/// Subject name of the change-record file.
pub const SUBJECT_CHANGE_RECORD: &str = "change-record";
/// Maximum length of the approver's display name, in characters.
pub const MAX_DISPLAY_NAME_CHARS: usize = 120;
/// Maximum length of a policy id, in characters.
const MAX_POLICY_CHARS: usize = 200;
/// Re-authentication methods this version writes and reads: the local password, or a fresh
/// sign-in at the site's `OpenID` Connect provider (`prompt=login`, `auth_time` checked;
/// ADR-0041). A verifier that predates `oidc` refuses such a statement with a clear error
/// instead of misreading it.
const REAUTH_METHODS: [&str; 2] = ["password", "oidc"];

/// What an `approval/v1` statement shows and what it does not. Part of every v1 approval.
pub const APPROVAL_NOTICE: &str = "This statement records that the named person, as authenticated by the LogicProof server that signed it, approved the change record named in its subject under the stated four-eyes policy. It is a server attestation of a human decision, not a qualified electronic signature. It does not show that the analysis is correct or complete. LogicProof flags and suggests; people decide.";

/// What an `approval/v2` statement shows and what it does not. Part of every v2 approval.
pub const APPROVAL_NOTICE_V2: &str = "This statement records that the person with the pseudonymous id stated in it, as authenticated by the LogicProof server that signed it, approved the change record named in its subject under the stated four-eyes policy. The person's name is not part of this statement; it is resolved from the identity register of that server. It is a server attestation of a human decision, not a qualified electronic signature. It does not show that the analysis is correct or complete. LogicProof flags and suggests; people decide.";

/// What an `approval/v3` statement shows and what it does not. Part of every v3 approval.
pub const APPROVAL_NOTICE_V3: &str = "This statement records that the person with the pseudonymous id stated in it, as authenticated by the LogicProof server that signed it, approved the change record named in its subject under the stated four-eyes policy, with the dispositions of the findings listed in it as they stood at the time of approval. The person's name is not part of this statement; it is resolved from the identity register of that server. It is a server attestation of human decisions, not a qualified electronic signature. It does not show that the analysis or the dispositions are correct or complete. LogicProof flags and suggests; people decide.";

/// The predicate type of an `approval/v1` statement.
pub fn approval_type() -> String {
    format!("{PREDICATE_BASE}/approval/v1")
}

/// The predicate type of an `approval/v2` statement.
pub fn approval_type_v2() -> String {
    format!("{PREDICATE_BASE}/approval/v2")
}

/// The predicate type of an `approval/v3` statement.
pub fn approval_type_v3() -> String {
    format!("{PREDICATE_BASE}/approval/v3")
}

/// The approver as authenticated by the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewer {
    /// Pseudonymous person id (ADR-0010; the same id as the record's `decision.reviewer`).
    pub id: String,
    /// Display name from the server's identity register at the time of approval: `Some` only
    /// in an `approval/v1` statement, `None` in `approval/v2` (EV-20). The version of the
    /// statement follows from it ([`Approval::version`]).
    pub display_name: Option<String>,
    /// Role the person acted in (`safety-approver`).
    pub role: String,
}

/// An approval statement: `approval/v3` when it binds dispositions, `approval/v1` when the
/// reviewer carries a display name, else `approval/v2`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    /// Plain SHA-256 of the change-record file (the subject).
    pub record_sha256: Sha256Digest,
    /// The record's `record` hash (what the approval binds, FR-054).
    pub record_hash: Sha256Digest,
    /// The approver.
    pub reviewer: Reviewer,
    /// How the approver re-authenticated for this approval (`password`).
    pub reauthentication: String,
    /// Four-eyes policy id.
    pub policy_id: String,
    /// Four-eyes policy version.
    pub policy_version: u64,
    /// The reason given.
    pub reason: String,
    /// Time of the approval (RFC 3339, server clock).
    pub at: String,
    /// The head of the server's audit log when the approval was signed (ADR-0010 decision 4,
    /// `THREAT_MODEL.md` SR-040; M8 security review F-07): anyone holding the approval can show
    /// that the log reached this entry, so cutting the log back below it is detected
    /// (`logicproof audit verify --anchor-from`). Optional: approvals signed before 0.1 and
    /// those of the CLI carry none.
    pub audit_anchor: Option<AuditAnchor>,
    /// The disposition of every finding, sorted by finding id (`approval/v3`, EV-23); `None`
    /// in v1 and v2. `Some(vec![])` is a v3 approval of an analysis without findings.
    pub dispositions: Option<Vec<DispositionEntry>>,
}

/// An audit-log position: sequence number and entry hash of one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditAnchor {
    /// Sequence number of the entry.
    pub seq: u64,
    /// Its `entry_hash`.
    pub entry_hash: Sha256Digest,
}

fn role_ok(r: &str) -> bool {
    !r.is_empty() && r.len() <= 64 && r.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

impl Approval {
    /// The statement version: 1 with a display name (EV-20), 3 with dispositions (EV-23), else
    /// 2. A display name together with dispositions is invalid ([`Approval::check`]).
    pub const fn version(&self) -> u8 {
        if self.reviewer.display_name.is_some() {
            1
        } else if self.dispositions.is_some() {
            3
        } else {
            2
        }
    }

    /// The predicate schema of this version.
    pub const fn schema(&self) -> &'static str {
        match self.version() {
            1 => APPROVAL_SCHEMA,
            3 => APPROVAL_SCHEMA_V3,
            _ => APPROVAL_SCHEMA_V2,
        }
    }

    /// The predicate type of this version.
    pub fn predicate_type(&self) -> String {
        match self.version() {
            1 => approval_type(),
            3 => approval_type_v3(),
            _ => approval_type_v2(),
        }
    }

    /// The notice of this version.
    pub const fn notice(&self) -> &'static str {
        match self.version() {
            1 => APPROVAL_NOTICE,
            3 => APPROVAL_NOTICE_V3,
            _ => APPROVAL_NOTICE_V2,
        }
    }

    /// Checks the fields.
    ///
    /// # Errors
    /// Every problem, one message each.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let r = &self.reviewer;
        text_field(&mut errors, "reviewer.id", &r.id, MAX_REVIEWER_CHARS, false);
        if let Some(dn) = &r.display_name {
            text_field(
                &mut errors,
                "reviewer.display_name",
                dn,
                MAX_DISPLAY_NAME_CHARS,
                false,
            );
        }
        if !role_ok(&r.role) {
            errors.push("reviewer.role: 1 to 64 characters a-z and '-'".to_owned());
        }
        if !REAUTH_METHODS.contains(&self.reauthentication.as_str()) {
            errors.push(format!(
                "reauthentication: {:?}, expected one of {}",
                self.reauthentication,
                REAUTH_METHODS.join(", ")
            ));
        }
        text_field(
            &mut errors,
            "policy.id",
            &self.policy_id,
            MAX_POLICY_CHARS,
            false,
        );
        if self.policy_version == 0 || Int::try_from(self.policy_version).is_err() {
            errors.push("policy.version: must be a positive integer".to_owned());
        }
        text_field(&mut errors, "reason", &self.reason, MAX_REASON_CHARS, true);
        if let Err(e) = check_rfc3339(&self.at) {
            errors.push(format!("at: {e}"));
        }
        if let Some(d) = &self.dispositions {
            if r.display_name.is_some() {
                errors.push(
                    "dispositions: an approval with dispositions (v3) carries no display name"
                        .to_owned(),
                );
            }
            check_entries(d, &mut errors);
        }
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The predicate.
    pub fn predicate(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", self.schema());
        o.insert("decision", DecisionKind::Approved.as_str());
        o.insert("record_hash", self.record_hash.to_hex());
        let mut r = Object::new();
        r.insert("id", self.reviewer.id.as_str());
        if let Some(dn) = &self.reviewer.display_name {
            r.insert("display_name", dn.as_str());
        }
        r.insert("role", self.reviewer.role.as_str());
        o.insert("reviewer", Value::Object(r));
        o.insert("reviewer_authenticated", true);
        o.insert("reauthentication", self.reauthentication.as_str());
        let mut p = Object::new();
        p.insert("id", self.policy_id.as_str());
        p.insert(
            "version",
            Int::try_from(self.policy_version).map_or(Value::Null, Value::Int),
        );
        o.insert("policy", Value::Object(p));
        o.insert("reason", self.reason.as_str());
        o.insert("at", self.at.as_str());
        o.insert("notice", self.notice());
        if let Some(a) = &self.audit_anchor {
            let mut x = Object::new();
            x.insert("seq", Int::try_from(a.seq).map_or(Value::Null, Value::Int));
            x.insert("entry_hash", a.entry_hash.to_hex());
            o.insert("audit_anchor", Value::Object(x));
        }
        if let Some(d) = &self.dispositions {
            o.insert("dispositions", dispositions_value(d));
        }
        Value::Object(o)
    }

    /// The in-toto statement.
    pub fn statement(&self) -> Statement {
        Statement {
            subjects: vec![Subject {
                name: SUBJECT_CHANGE_RECORD.to_owned(),
                sha256: self.record_sha256,
            }],
            predicate_type: self.predicate_type(),
            predicate: self.predicate(),
        }
    }

    /// Checks the approval and signs it: the DSSE envelope file bytes. Deterministic for the
    /// same approval and key.
    ///
    /// # Errors
    /// [`EvidenceError::Invalid`] for invalid fields, or the signer's error.
    pub fn sign(&self, signer: &dyn Signer) -> Result<Vec<u8>, EvidenceError> {
        self.check().map_err(EvidenceError::Invalid)?;
        let env = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, self.statement().to_bytes(), signer)?;
        Ok(env.to_bytes())
    }

    /// Reads an approval back from a statement (`approval/v1`, `/v2` or `/v3`).
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if the statement is not an approval of any version, or mixes
    /// them (a v2 or v3 statement with a display name, a v1 statement without, dispositions
    /// outside v3, a v3 statement without them).
    #[allow(
        clippy::too_many_lines,
        reason = "one member after the other, strictly"
    )]
    pub fn from_statement(st: &Statement) -> Result<Self, EvidenceError> {
        let fmt = |m: String| EvidenceError::Format(m);
        let (schema_expected, notice_expected, version) = if st.predicate_type == approval_type() {
            (APPROVAL_SCHEMA, APPROVAL_NOTICE, 1)
        } else if st.predicate_type == approval_type_v2() {
            (APPROVAL_SCHEMA_V2, APPROVAL_NOTICE_V2, 2)
        } else if st.predicate_type == approval_type_v3() {
            (APPROVAL_SCHEMA_V3, APPROVAL_NOTICE_V3, 3)
        } else {
            return Err(fmt(format!(
                "predicateType {:?}, expected {:?}, {:?} or {:?}",
                st.predicate_type,
                approval_type_v3(),
                approval_type_v2(),
                approval_type()
            )));
        };
        let v1 = version == 1;
        let [subject] = st.subjects.as_slice() else {
            return Err(fmt(format!(
                "expected exactly one subject ({SUBJECT_CHANGE_RECORD:?}), found {}",
                st.subjects.len()
            )));
        };
        if subject.name != SUBJECT_CHANGE_RECORD {
            return Err(fmt(format!(
                "subject {:?}, expected {SUBJECT_CHANGE_RECORD:?}",
                subject.name
            )));
        }
        let mut p = Fields::new(&st.predicate, "predicate")?;
        let schema = p.str("schema")?;
        if schema != schema_expected {
            return Err(fmt(format!(
                "predicate.schema {schema:?}, expected {schema_expected:?}"
            )));
        }
        if p.str("decision")? != DecisionKind::Approved.as_str() {
            return Err(fmt("predicate.decision: expected \"approved\"".to_owned()));
        }
        if !p.bool("reviewer_authenticated")? {
            return Err(fmt(
                "predicate.reviewer_authenticated: an approval statement names an authenticated person"
                    .to_owned(),
            ));
        }
        if p.str("notice")? != notice_expected {
            return Err(fmt("predicate.notice: not the expected text".to_owned()));
        }
        let mut r = Fields::new(p.get("reviewer")?, "predicate.reviewer")?;
        let id = r.str("id")?.to_owned();
        // v1 names the person; v2 must not (EV-20). `done` refuses any extra member.
        let display_name = if v1 {
            Some(r.str("display_name")?.to_owned())
        } else {
            None
        };
        let reviewer = Reviewer {
            id,
            display_name,
            role: r.str("role")?.to_owned(),
        };
        r.done()?;
        let mut pol = Fields::new(p.get("policy")?, "predicate.policy")?;
        let policy_id = pol.str("id")?.to_owned();
        let policy_version = pol.uint("version")?;
        pol.done()?;
        let audit_anchor = match p.opt("audit_anchor") {
            None => None,
            Some(v) => {
                let mut anchor = Fields::new(v, "predicate.audit_anchor")?;
                let found = AuditAnchor {
                    seq: anchor.uint("seq")?,
                    entry_hash: anchor.digest("entry_hash")?,
                };
                anchor.done()?;
                Some(found)
            }
        };
        // Only v3 has dispositions; `done` refuses the member in v1 and v2.
        let dispositions = if version == 3 {
            let items = p.array("dispositions")?;
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let mut d = Fields::new(item, &format!("predicate.dispositions[{i}]"))?;
                out.push(DispositionEntry {
                    finding_id: d.str("finding_id")?.to_owned(),
                    source: d.str("source")?.to_owned(),
                    finding_kind: d.str("finding_kind")?.to_owned(),
                    disposition: d.str("disposition")?.to_owned(),
                    justification: d.str("justification")?.to_owned(),
                    by: d.str("by")?.to_owned(),
                    role: d.str("role")?.to_owned(),
                    at: d.str("at")?.to_owned(),
                });
                d.done()?;
            }
            Some(out)
        } else {
            None
        };
        let out = Self {
            record_sha256: subject.sha256,
            record_hash: p.digest("record_hash")?,
            reviewer,
            reauthentication: p.str("reauthentication")?.to_owned(),
            policy_id,
            policy_version,
            reason: p.str("reason")?.to_owned(),
            at: p.str("at")?.to_owned(),
            audit_anchor,
            dispositions,
        };
        p.done()?;
        Ok(out)
    }
}

/// Verifies an approval file against a trusted key and the change-record file it names:
/// envelope form, payload type, signature, statement and approval form, the subject digest
/// against the record file, and, given the record as read, its `record` hash and the decision
/// it carries. Check names start with `approval`.
#[allow(clippy::too_many_lines, reason = "one block per check, in order")]
pub fn verify_approval(
    bytes: &[u8],
    trusted: &PublicKey,
    record_file: &[u8],
    record: Option<&ChangeRecord>,
) -> (Verification, Option<Approval>) {
    let mut v = Verification::default();
    let env = match Envelope::parse(bytes) {
        Ok(e) => {
            v.ok("approval.envelope", "canonical DSSE envelope");
            e
        }
        Err(e) => {
            v.failed("approval.envelope", e.to_string());
            return (v, None);
        }
    };
    if env.payload_type == PAYLOAD_TYPE_IN_TOTO {
        v.ok("approval.payload-type", PAYLOAD_TYPE_IN_TOTO);
    } else {
        v.failed(
            "approval.payload-type",
            format!("{:?}, expected {PAYLOAD_TYPE_IN_TOTO:?}", env.payload_type),
        );
    }
    match env.verify(trusted) {
        Ok(()) => v.ok(
            "approval.signature",
            format!(
                "valid Ed25519 signature by the trusted key {}",
                trusted.key_id()
            ),
        ),
        Err(e) => v.failed("approval.signature", e),
    }
    let st = match Statement::parse(&env.payload) {
        Ok(s) => {
            v.ok("approval.statement", "in-toto Statement v1");
            s
        }
        Err(e) => {
            v.failed("approval.statement", e.to_string());
            return (v, None);
        }
    };
    let ap = match Approval::from_statement(&st) {
        Ok(a) => {
            v.ok(
                "approval",
                format!("approval statement, schema {}", a.schema()),
            );
            a
        }
        Err(e) => {
            v.failed("approval", e.to_string());
            return (v, None);
        }
    };
    if ap.statement().to_bytes() == env.payload {
        v.ok(
            "approval.form",
            "the statement is exactly what this approval re-serialises to",
        );
    } else {
        v.failed(
            "approval.form",
            "the statement differs from its re-serialised form",
        );
    }
    match ap.check() {
        Ok(()) => v.ok(
            "approval.reviewer",
            format!(
                "approved by {}{} as {}, authenticated by the server ({} re-authentication), policy {}@{}, at {}",
                ap.reviewer.id,
                ap.reviewer
                    .display_name
                    .as_ref()
                    .map_or_else(String::new, |n| format!(" ({n:?})")),
                ap.reviewer.role,
                ap.reauthentication,
                ap.policy_id,
                ap.policy_version,
                ap.at
            ),
        ),
        Err(e) => v.failed("approval.reviewer", e.join("; ")),
    }
    match &ap.audit_anchor {
        Some(a) => v.ok(
            "approval.audit-anchor",
            format!(
                "the server's audit log had reached seq {} (entry_hash {}) when this was signed; check the log with `logicproof audit verify <log> --anchor-from <this file>`",
                a.seq, a.entry_hash
            ),
        ),
        None => v.skipped(
            "approval.audit-anchor",
            "no audit-log anchor in this approval",
        ),
    }
    match &ap.dispositions {
        Some(d) => {
            let mut by_kind = std::collections::BTreeMap::<&str, usize>::new();
            for x in d {
                *by_kind.entry(x.disposition.as_str()).or_default() += 1;
            }
            let kinds = by_kind
                .iter()
                .map(|(k, n)| format!("{n} {k}"))
                .collect::<Vec<_>>()
                .join(", ");
            v.ok(
                "approval.dispositions",
                format!(
                    "binds {} finding disposition(s){}{} (dispositions sha256 {}); compare them with the analysis using --old, --new and --register",
                    d.len(),
                    if kinds.is_empty() { "" } else { ": " },
                    kinds,
                    crate::findings::dispositions_sha256(d)
                ),
            );
        }
        None => v.skipped(
            "approval.dispositions",
            format!("approval/v{} binds no finding dispositions", ap.version()),
        ),
    }
    v.compare(
        "approval.record-file",
        &ap.record_sha256,
        &sha256(record_file),
    );
    match record {
        None => {
            v.skipped(
                "approval.record-hash",
                "the change record could not be read",
            );
        }
        Some(rec) => check_against_record(&mut v, &ap, rec),
    }
    (v, Some(ap))
}

/// The `approval.record-hash` and `approval.decision` checks against the record as read.
fn check_against_record(v: &mut Verification, ap: &Approval, rec: &ChangeRecord) {
    v.compare(
        "approval.record-hash",
        &ap.record_hash,
        &rec.binding.record_hash(),
    );
    let d = &rec.decision;
    let mut diffs = Vec::new();
    if d.decision != DecisionKind::Approved {
        diffs.push(format!("the record states {:?}", d.decision.as_str()));
    }
    if d.reviewer != ap.reviewer.id {
        diffs.push("reviewer differs".to_owned());
    }
    if d.reason != ap.reason {
        diffs.push("reason differs".to_owned());
    }
    if d.at != ap.at {
        diffs.push("time differs".to_owned());
    }
    if diffs.is_empty() {
        v.ok(
            "approval.decision",
            "the record's decision names the same approver, reason and time",
        );
    } else {
        v.failed("approval.decision", diffs.join("; "));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::FileSigner;

    fn sample() -> Approval {
        Approval {
            record_sha256: sha256(b"record"),
            record_hash: sha256(b"hash"),
            reviewer: Reviewer {
                id: "p-0123456789abcdef".to_owned(),
                display_name: None,
                role: "safety-approver".to_owned(),
            },
            reauthentication: "password".to_owned(),
            policy_id: "lp.four-eyes.default".to_owned(),
            policy_version: 1,
            reason: "Evidence path checked; re-test planned.".to_owned(),
            at: "2026-12-16T09:30:00Z".to_owned(),
            audit_anchor: None,
            dispositions: None,
        }
    }

    fn sample_v3() -> Approval {
        let mut a = sample();
        let id = |c: char| format!("f-{}", c.to_string().repeat(64));
        a.dispositions = Some(vec![
            DispositionEntry {
                finding_id: id('1'),
                source: "reconciliation".to_owned(),
                finding_kind: "R1".to_owned(),
                disposition: "product-defect".to_owned(),
                justification: "The vendor compare lists FB_Ghost; LogicProof missed it."
                    .to_owned(),
                by: "p-author".to_owned(),
                role: "author".to_owned(),
                at: "2026-12-16T09:00:00Z".to_owned(),
            },
            DispositionEntry {
                finding_id: id('a'),
                source: "verdict".to_owned(),
                finding_kind: "affected".to_owned(),
                disposition: "confirmed".to_owned(),
                justification: String::new(),
                by: "p-author".to_owned(),
                role: "author".to_owned(),
                at: "2026-12-16T09:01:00Z".to_owned(),
            },
        ]);
        a
    }

    /// ADR-0034: v3 binds the dispositions; they round-trip, every member is signed, and the
    /// versions cannot be mixed.
    #[test]
    fn v3_binds_dispositions() {
        let s = FileSigner::from_seed(&[7; 32]);
        let a = sample_v3();
        assert_eq!(a.version(), 3);
        let b = a.sign(&s).unwrap();
        assert_eq!(b, a.sign(&s).unwrap());
        let (v, back) = verify_approval(&b, &s.public_key(), b"record", None);
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap(), a);
        assert!(
            v.render_text()
                .contains("binds 2 finding disposition(s): 1 confirmed, 1 product-defect")
        );
        let text = String::from_utf8(Envelope::parse(&b).unwrap().payload).unwrap();
        assert!(text.contains("/approval/v3"));
        assert!(text.contains(APPROVAL_SCHEMA_V3));
        assert!(!text.contains("display_name"));
        // An empty list is still v3 (an analysis without findings).
        let mut empty = sample();
        empty.dispositions = Some(Vec::new());
        assert_eq!(empty.version(), 3);
        let (v, back) = verify_approval(&empty.sign(&s).unwrap(), &s.public_key(), b"record", None);
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap().dispositions, Some(Vec::new()));
        // v3 type without the member, v2 type with it: refused.
        for (ty, with) in [(approval_type_v3(), false), (approval_type_v2(), true)] {
            let mut st = if with { sample_v3() } else { sample() }.statement();
            st.predicate_type = ty;
            if let Value::Object(o) = &mut st.predicate {
                o.insert(
                    "schema",
                    if with {
                        APPROVAL_SCHEMA_V2
                    } else {
                        APPROVAL_SCHEMA_V3
                    },
                );
                o.insert(
                    "notice",
                    if with {
                        APPROVAL_NOTICE_V2
                    } else {
                        APPROVAL_NOTICE_V3
                    },
                );
            }
            let forged = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &s)
                .unwrap()
                .to_bytes();
            assert!(
                !verify_approval(&forged, &s.public_key(), b"record", None)
                    .0
                    .passed()
            );
        }
        // Invalid entries are refused before signing.
        let mut bad = sample_v3();
        if let Some(d) = &mut bad.dispositions {
            d.swap(0, 1);
        }
        assert!(bad.sign(&s).is_err());
        let mut named = sample_v3();
        named.reviewer.display_name = Some("Rita".to_owned());
        assert!(named.sign(&s).is_err());
    }

    fn sample_v1() -> Approval {
        let mut a = sample();
        a.reviewer.display_name = Some("Rita Reviewer".to_owned());
        a
    }

    #[test]
    fn round_trip_and_determinism() {
        let s = FileSigner::from_seed(&[7; 32]);
        let a = sample();
        assert_eq!(a.version(), 2);
        let b1 = a.sign(&s).unwrap();
        assert_eq!(b1, a.sign(&s).unwrap());
        let (v, back) = verify_approval(&b1, &s.public_key(), b"record", None);
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap(), a);
        let text = String::from_utf8(Envelope::parse(&b1).unwrap().payload).unwrap();
        assert!(text.contains("\"reviewer_authenticated\":true"));
        assert!(text.contains("/approval/v2"));
        assert!(text.contains(APPROVAL_SCHEMA_V2));
        // No display name, no name of any kind: only the pseudonymous id and the role.
        assert!(!text.contains("display_name"));
        assert!(!text.contains("Rita"));
    }

    /// M8 review F-07: an approval may carry the audit-log head; it round-trips, and a
    /// changed anchor breaks the signature like any other member.
    #[test]
    fn audit_anchor_round_trips() {
        let s = FileSigner::from_seed(&[7; 32]);
        let mut a = sample();
        a.audit_anchor = Some(AuditAnchor {
            seq: 41,
            entry_hash: sha256(b"entry"),
        });
        let b = a.sign(&s).unwrap();
        let (v, back) = verify_approval(&b, &s.public_key(), b"record", None);
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap(), a);
        assert!(v.render_text().contains("seq 41"));
        let text = String::from_utf8(Envelope::parse(&b).unwrap().payload).unwrap();
        assert!(text.contains("\"audit_anchor\":{\"entry_hash\":"));
    }

    #[test]
    fn v1_statements_still_verify() {
        let s = FileSigner::from_seed(&[7; 32]);
        let a = sample_v1();
        assert_eq!(a.version(), 1);
        let b = a.sign(&s).unwrap();
        let (v, back) = verify_approval(&b, &s.public_key(), b"record", None);
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap(), a);
        let text = String::from_utf8(Envelope::parse(&b).unwrap().payload).unwrap();
        assert!(text.contains("/approval/v1"));
        assert!(text.contains("\"display_name\":\"Rita Reviewer\""));
    }

    #[test]
    fn mixed_versions_are_refused() {
        // A v2 predicate type with a display name, and a v1 type without one, both validly
        // signed: neither reads as an approval.
        let s = FileSigner::from_seed(&[7; 32]);
        let mut st = sample_v1().statement();
        st.predicate_type = approval_type_v2();
        let b = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &s)
            .unwrap()
            .to_bytes();
        assert!(
            !verify_approval(&b, &s.public_key(), b"record", None)
                .0
                .passed()
        );
        let mut st = sample().statement();
        st.predicate_type = approval_type();
        let b = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &s)
            .unwrap()
            .to_bytes();
        assert!(
            !verify_approval(&b, &s.public_key(), b"record", None)
                .0
                .passed()
        );
        // v2 type and schema, but the v1 notice.
        let mut st = sample().statement();
        if let Value::Object(o) = &mut st.predicate {
            o.insert("notice", APPROVAL_NOTICE);
        }
        let b = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), &s)
            .unwrap()
            .to_bytes();
        assert!(
            !verify_approval(&b, &s.public_key(), b"record", None)
                .0
                .passed()
        );
    }

    #[test]
    fn wrong_record_file_and_key_fail() {
        let s = FileSigner::from_seed(&[7; 32]);
        let other = FileSigner::from_seed(&[8; 32]);
        let b = sample().sign(&s).unwrap();
        let (v, _) = verify_approval(&b, &s.public_key(), b"another record", None);
        assert!(!v.passed());
        assert!(
            v.checks
                .iter()
                .any(|c| c.name == "approval.record-file" && c.status == crate::Status::Failed)
        );
        let (v, _) = verify_approval(&b, &other.public_key(), b"record", None);
        assert!(!v.passed());
    }

    /// ADR-0041: an approval re-authenticated at the `OpenID` Connect provider.
    #[test]
    fn oidc_reauthentication_signs_and_verifies() {
        let s = FileSigner::from_seed(&[7; 32]);
        let mut a = sample();
        a.reauthentication = "oidc".to_owned();
        let b = a.sign(&s).unwrap();
        let (v, parsed) = verify_approval(&b, &s.public_key(), b"record", None);
        assert!(v.passed(), "{v:?}");
        assert_eq!(parsed.unwrap().reauthentication, "oidc");
    }

    #[test]
    fn invalid_approvals_are_refused_before_signing() {
        let s = FileSigner::from_seed(&[7; 32]);
        for f in [
            |a: &mut Approval| a.reviewer.id = String::new(),
            |a: &mut Approval| a.reviewer.display_name = Some("x\u{7}".to_owned()),
            |a: &mut Approval| a.reviewer.display_name = Some(String::new()),
            |a: &mut Approval| a.reviewer.role = "Safety Approver".to_owned(),
            |a: &mut Approval| a.reauthentication = "none".to_owned(),
            |a: &mut Approval| a.policy_version = 0,
            |a: &mut Approval| a.reason = " ".to_owned(),
            |a: &mut Approval| a.at = "today".to_owned(),
        ] {
            let mut a = sample();
            f(&mut a);
            assert!(a.sign(&s).is_err(), "{a:?}");
        }
    }

    #[test]
    fn notice_uses_decision_support_wording() {
        for notice in [APPROVAL_NOTICE, APPROVAL_NOTICE_V2, APPROVAL_NOTICE_V3] {
            let lower = notice.to_lowercase();
            for w in lower.split(|c: char| !c.is_alphanumeric()) {
                for banned in ["certif", "guarant", "ensur", "compliant"] {
                    assert!(!w.starts_with(banned), "{w}");
                }
                assert!(!matches!(w, "prove" | "proves" | "proven"), "{w}");
            }
        }
    }
}
