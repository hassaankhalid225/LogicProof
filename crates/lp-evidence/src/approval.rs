//! The `approval/v1` statement (ADR-0009 decision 2, ADR-0011, FR-053; EV-18): the server's
//! attestation that an authenticated person approved one change record under a four-eyes
//! policy. It is a separate DSSE envelope next to the change record:
//!
//! - one subject, `change-record`, whose digest is the plain SHA-256 of the record file (the
//!   DSSE envelope bytes of the `change-record/v1` statement);
//! - the predicate names the record's `record` hash, the approver as authenticated (pseudonymous
//!   person id, display name, role), `reviewer_authenticated: true`, how the approver
//!   re-authenticated, the policy id and version in force, the reason and the time.
//!
//! The change record itself is unchanged (M6-lite records stay valid; ADR-0026 on EV-01).
//! [`verify_approval`] checks an approval file against the record file it names.

use lp_canon::{Int, Object, Sha256Digest, Value, sha256};

use crate::EvidenceError;
use crate::dsse::{Envelope, PAYLOAD_TYPE_IN_TOTO};
use crate::json::Fields;
use crate::keys::{PublicKey, Signer};
use crate::record::{ChangeRecord, DecisionKind, MAX_REASON_CHARS, MAX_REVIEWER_CHARS, text_field};
use crate::statement::{PREDICATE_BASE, Statement, Subject};
use crate::time::check_rfc3339;
use crate::verify::Verification;

/// `schema` of the approval predicate.
pub const APPROVAL_SCHEMA: &str = "logicproof.approval/1";
/// Subject name of the change-record file.
pub const SUBJECT_CHANGE_RECORD: &str = "change-record";
/// Maximum length of the approver's display name, in characters.
pub const MAX_DISPLAY_NAME_CHARS: usize = 120;
/// Maximum length of a policy id, in characters.
const MAX_POLICY_CHARS: usize = 200;
/// Re-authentication methods this version writes and reads.
const REAUTH_METHODS: [&str; 1] = ["password"];

/// What an approval statement shows and what it does not. Part of every approval.
pub const APPROVAL_NOTICE: &str = "This statement records that the named person, as authenticated by the LogicProof server that signed it, approved the change record named in its subject under the stated four-eyes policy. It is a server attestation of a human decision, not a qualified electronic signature. It does not show that the analysis is correct or complete. LogicProof flags and suggests; people decide.";

/// The predicate type of an approval.
pub fn approval_type() -> String {
    format!("{PREDICATE_BASE}/approval/v1")
}

/// The approver as authenticated by the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reviewer {
    /// Pseudonymous person id (ADR-0010; the same id as the record's `decision.reviewer`).
    pub id: String,
    /// Display name from the server's identity register at the time of approval.
    pub display_name: String,
    /// Role the person acted in (`safety-approver`).
    pub role: String,
}

/// An approval statement (`approval/v1`).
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
}

fn role_ok(r: &str) -> bool {
    !r.is_empty() && r.len() <= 64 && r.bytes().all(|b| b.is_ascii_lowercase() || b == b'-')
}

impl Approval {
    /// Checks the fields.
    ///
    /// # Errors
    /// Every problem, one message each.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut errors = Vec::new();
        let r = &self.reviewer;
        text_field(&mut errors, "reviewer.id", &r.id, MAX_REVIEWER_CHARS, false);
        text_field(
            &mut errors,
            "reviewer.display_name",
            &r.display_name,
            MAX_DISPLAY_NAME_CHARS,
            false,
        );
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
        if errors.is_empty() {
            Ok(())
        } else {
            Err(errors)
        }
    }

    /// The predicate.
    pub fn predicate(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", APPROVAL_SCHEMA);
        o.insert("decision", DecisionKind::Approved.as_str());
        o.insert("record_hash", self.record_hash.to_hex());
        let mut r = Object::new();
        r.insert("id", self.reviewer.id.as_str());
        r.insert("display_name", self.reviewer.display_name.as_str());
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
        o.insert("notice", APPROVAL_NOTICE);
        Value::Object(o)
    }

    /// The in-toto statement.
    pub fn statement(&self) -> Statement {
        Statement {
            subjects: vec![Subject {
                name: SUBJECT_CHANGE_RECORD.to_owned(),
                sha256: self.record_sha256,
            }],
            predicate_type: approval_type(),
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

    /// Reads an approval back from a statement.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] if the statement is not an approval of this schema.
    pub fn from_statement(st: &Statement) -> Result<Self, EvidenceError> {
        let fmt = |m: String| EvidenceError::Format(m);
        if st.predicate_type != approval_type() {
            return Err(fmt(format!(
                "predicateType {:?}, expected {:?}",
                st.predicate_type,
                approval_type()
            )));
        }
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
        if schema != APPROVAL_SCHEMA {
            return Err(fmt(format!(
                "predicate.schema {schema:?}, expected {APPROVAL_SCHEMA:?}"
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
        if p.str("notice")? != APPROVAL_NOTICE {
            return Err(fmt("predicate.notice: not the expected text".to_owned()));
        }
        let mut r = Fields::new(p.get("reviewer")?, "predicate.reviewer")?;
        let reviewer = Reviewer {
            id: r.str("id")?.to_owned(),
            display_name: r.str("display_name")?.to_owned(),
            role: r.str("role")?.to_owned(),
        };
        r.done()?;
        let mut pol = Fields::new(p.get("policy")?, "predicate.policy")?;
        let policy_id = pol.str("id")?.to_owned();
        let policy_version = pol.uint("version")?;
        pol.done()?;
        let out = Self {
            record_sha256: subject.sha256,
            record_hash: p.digest("record_hash")?,
            reviewer,
            reauthentication: p.str("reauthentication")?.to_owned(),
            policy_id,
            policy_version,
            reason: p.str("reason")?.to_owned(),
            at: p.str("at")?.to_owned(),
        };
        p.done()?;
        Ok(out)
    }
}

/// Verifies an approval file against a trusted key and the change-record file it names:
/// envelope form, payload type, signature, statement and approval form, the subject digest
/// against the record file, and, given the record as read, its `record` hash and the decision
/// it carries. Check names start with `approval`.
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
                format!("approval statement, schema {APPROVAL_SCHEMA}"),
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
                "approved by {} ({:?}) as {}, authenticated by the server ({} re-authentication), policy {}@{}, at {}",
                ap.reviewer.id,
                ap.reviewer.display_name,
                ap.reviewer.role,
                ap.reauthentication,
                ap.policy_id,
                ap.policy_version,
                ap.at
            ),
        ),
        Err(e) => v.failed("approval.reviewer", e.join("; ")),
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
                display_name: "Rita Reviewer".to_owned(),
                role: "safety-approver".to_owned(),
            },
            reauthentication: "password".to_owned(),
            policy_id: "lp.four-eyes.default".to_owned(),
            policy_version: 1,
            reason: "Evidence path checked; re-test planned.".to_owned(),
            at: "2026-12-16T09:30:00Z".to_owned(),
        }
    }

    #[test]
    fn round_trip_and_determinism() {
        let s = FileSigner::from_seed(&[7; 32]);
        let a = sample();
        let b1 = a.sign(&s).unwrap();
        assert_eq!(b1, a.sign(&s).unwrap());
        let (v, back) = verify_approval(&b1, &s.public_key(), b"record", None);
        assert!(v.passed(), "{}", v.render_text());
        assert_eq!(back.unwrap(), a);
        let text = String::from_utf8(Envelope::parse(&b1).unwrap().payload).unwrap();
        assert!(text.contains("\"reviewer_authenticated\":true"));
        assert!(text.contains("/approval/v1"));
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

    #[test]
    fn invalid_approvals_are_refused_before_signing() {
        let s = FileSigner::from_seed(&[7; 32]);
        for f in [
            |a: &mut Approval| a.reviewer.id = String::new(),
            |a: &mut Approval| a.reviewer.display_name = "x\u{7}".to_owned(),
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
        let lower = APPROVAL_NOTICE.to_lowercase();
        for w in lower.split(|c: char| !c.is_alphanumeric()) {
            for banned in ["certif", "guarant", "ensur", "compliant"] {
                assert!(!w.starts_with(banned), "{w}");
            }
            assert!(!matches!(w, "prove" | "proves" | "proven"), "{w}");
        }
    }
}
