//! Hash-chained, append-only audit log file (ADR-0010, FR-065) and signed checkpoints.
//!
//! The file has one entry per line: the canonical JSON of the entry, then `\n`. Each entry has
//! the ADR-0010 fields `seq`, `ts`, `actor_id`, `action`, `object_type`, `object_id`,
//! `object_hash`, `details`, `prev_hash` and
//! `entry_hash = H(audit.entry, canonical JSON of all other fields)` (`IR_SPEC.md` §11). Entry 0 is
//! the genesis entry naming the signing key. Verification walks the chain and names the first
//! broken entry; it detects any changed, deleted, inserted or reordered entry. Cutting entries
//! off the end is detected only against a signed checkpoint (or another anchor) that names a
//! later entry (ADR-0010 decision 4–6; EV-15).

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value, sha256, to_canonical_bytes};

use crate::EvidenceError;
use crate::dsse::{Envelope, PAYLOAD_TYPE_IN_TOTO};
use crate::json::{Fields, parse_canonical};
use crate::keys::{PublicKey, Signer};
use crate::statement::{PREDICATE_BASE, Statement, Subject};
use crate::time::check_rfc3339;
use crate::verify::Verification;

/// Stable action codes (ADR-0010 decision 1: "enum, stable codes"). Codes are only ever
/// added. `project-create` and `user-create` were added with the second M7 slice (EV-19);
/// member-role changes use `role-change`. `user-update` (account disabled or enabled, admin
/// flag granted or revoked, password reset or changed) was added with the M8 security fixes
/// (F-11). `product-defect` (a finding dispositioned as a LogicProof defect, FR-040),
/// `comment` (a comment on a finding, FR-056) and `invalidation` (approvals invalidated by a
/// change after approval, FR-054) were added with the review workflow (ADR-0034).
/// `test-record` (test-result references attached to an approved change, J4 step 5),
/// `serial-assign` (serial numbers assigned or re-assigned to a release, FR-064) and
/// `retention` (refused deletion and archive moves, FR-066) were added with the release pack
/// (ADR-0040). The
/// `sso.*` codes (single sign-on: sign-in, link, unlink, re-authentication, refusal, sign-in
/// request and its dismissal) were added with ADR-0041. `store-import` (a file store copied
/// into the `PostgreSQL` store, appended after the copied lines) and `store-migration` (a
/// database schema migration, recorded by the import or at the next start) were added with
/// ADR-0047 (ADR-0044 follow-up F-6).
pub const ACTIONS: [&str; 31] = [
    "genesis",
    "import",
    "mapping",
    "disposition",
    "record",
    "decision",
    "approval",
    "release",
    "export",
    "reconciliation",
    "role-change",
    "checkpoint",
    "restore",
    "project-create",
    "user-create",
    "user-update",
    "product-defect",
    "comment",
    "invalidation",
    "test-record",
    "serial-assign",
    "retention",
    "sso.login",
    "sso.link",
    "sso.unlink",
    "sso.reauth",
    "sso.refused",
    "sso.request",
    "sso.request-dismiss",
    "store-import",
    "store-migration",
];

/// `prev_hash` of the genesis entry.
pub const GENESIS_PREV: Sha256Digest = Sha256Digest::from_bytes([0; 32]);

/// `schema` of a checkpoint predicate.
pub const CHECKPOINT_SCHEMA: &str = "logicproof.audit-checkpoint/1";
/// Subject name of the log prefix in a checkpoint.
pub const CHECKPOINT_SUBJECT: &str = "audit-log";

/// The predicate type of an audit checkpoint (ADR-0009 decision 2).
pub fn checkpoint_type() -> String {
    format!("{PREDICATE_BASE}/audit-checkpoint/v1")
}

/// The fields of an entry that the caller supplies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryInput {
    /// Time of the event (RFC 3339, supplied by the caller).
    pub ts: String,
    /// Pseudonymous actor id (ADR-0010: no names, no IP addresses).
    pub actor_id: String,
    /// One of [`ACTIONS`].
    pub action: String,
    /// Object type, e.g. `change-record`.
    pub object_type: String,
    /// Object id.
    pub object_id: String,
    /// SHA-256 or semantic hash of the object.
    pub object_hash: Sha256Digest,
    /// Further details: a JSON object.
    pub details: Object,
}

/// One entry of the chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    /// Position in the chain, from 0, without gaps.
    pub seq: u64,
    /// The supplied fields.
    pub input: EntryInput,
    /// `entry_hash` of the previous entry ([`GENESIS_PREV`] for entry 0).
    pub prev_hash: Sha256Digest,
    /// `H(audit.entry, canonical JSON of the other fields)`.
    pub entry_hash: Sha256Digest,
}

fn text_ok(v: &str, max: usize) -> bool {
    !v.trim().is_empty() && v.chars().count() <= max && !v.chars().any(char::is_control)
}

fn code_ok(v: &str) -> bool {
    let b = v.as_bytes();
    !b.is_empty()
        && b.len() <= 64
        && b[0].is_ascii_lowercase()
        && b.iter()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, b'.' | b'-'))
}

impl EntryInput {
    /// Checks the fields.
    ///
    /// # Errors
    /// Every problem, one message each.
    pub fn check(&self) -> Result<(), Vec<String>> {
        let mut e = Vec::new();
        if let Err(m) = check_rfc3339(&self.ts) {
            e.push(format!("ts: {m}"));
        }
        if !text_ok(&self.actor_id, 200) {
            e.push("actor_id: must be 1 to 200 characters without control characters".to_owned());
        }
        if !ACTIONS.contains(&self.action.as_str()) {
            e.push(format!(
                "action: {:?} is not one of {}",
                self.action,
                ACTIONS.join(", ")
            ));
        }
        if !code_ok(&self.object_type) {
            e.push("object_type: must match [a-z][a-z0-9.-]{0,63}".to_owned());
        }
        if !text_ok(&self.object_id, 200) {
            e.push("object_id: must be 1 to 200 characters without control characters".to_owned());
        }
        if e.is_empty() { Ok(()) } else { Err(e) }
    }
}

impl AuditEntry {
    fn body(&self) -> Object {
        let i = &self.input;
        let mut o = Object::new();
        o.insert(
            "seq",
            lp_canon::Int::try_from(self.seq).map_or(Value::Null, Value::Int),
        );
        o.insert("ts", i.ts.as_str());
        o.insert("actor_id", i.actor_id.as_str());
        o.insert("action", i.action.as_str());
        o.insert("object_type", i.object_type.as_str());
        o.insert("object_id", i.object_id.as_str());
        o.insert("object_hash", i.object_hash.to_hex());
        o.insert("details", Value::Object(i.details.clone()));
        o.insert("prev_hash", self.prev_hash.to_hex());
        o
    }

    /// The entry hash of the other fields.
    pub fn compute_hash(&self) -> Sha256Digest {
        hash_value(HashKind::AuditEntry, &Value::Object(self.body()))
    }

    /// A new entry after `prev` (or the first entry if `prev` is `None`).
    ///
    /// # Errors
    /// [`EvidenceError::Invalid`] for invalid fields, a genesis action after entry 0 or another
    /// action as entry 0.
    pub fn new(prev: Option<&Self>, input: EntryInput) -> Result<Self, EvidenceError> {
        input.check().map_err(EvidenceError::Invalid)?;
        let (seq, prev_hash) = match prev {
            None => (0, GENESIS_PREV),
            Some(p) => (p.seq + 1, p.entry_hash),
        };
        if (seq == 0) != (input.action == "genesis") {
            return Err(EvidenceError::Invalid(vec![
                "action: the first entry and only the first entry is genesis".to_owned(),
            ]));
        }
        let mut e = Self {
            seq,
            input,
            prev_hash,
            entry_hash: GENESIS_PREV,
        };
        e.entry_hash = e.compute_hash();
        Ok(e)
    }

    /// The genesis entry: records the signing key id and the tool version (ADR-0010).
    ///
    /// # Errors
    /// [`EvidenceError::Invalid`] for an invalid actor or time.
    pub fn genesis(
        key: &PublicKey,
        tool_version: &str,
        actor_id: &str,
        ts: &str,
    ) -> Result<Self, EvidenceError> {
        let mut details = Object::new();
        details.insert("tool", "logicproof");
        details.insert("tool_version", tool_version);
        Self::new(
            None,
            EntryInput {
                ts: ts.to_owned(),
                actor_id: actor_id.to_owned(),
                action: "genesis".to_owned(),
                object_type: "key".to_owned(),
                object_id: key.key_id(),
                object_hash: key.key_id_digest(),
                details,
            },
        )
    }

    /// The log line: canonical JSON including `entry_hash`, then `\n`.
    pub fn line(&self) -> Vec<u8> {
        let mut o = self.body();
        o.insert("entry_hash", self.entry_hash.to_hex());
        let mut b = to_canonical_bytes(&Value::Object(o));
        b.push(b'\n');
        b
    }

    /// Parses one log line (with or without its `\n`) and checks its own `entry_hash`; the
    /// chain links are not checked (that needs the entries before it: [`verify_chain`]). Used
    /// to read the head of a log kept elsewhere than in a file (the `PostgreSQL` store of lp-server,
    /// ADR-0044).
    ///
    /// # Errors
    /// [`EvidenceError::Format`] for an unreadable or non-canonical line or a wrong hash.
    pub fn from_line(line: &[u8]) -> Result<Self, EvidenceError> {
        let e = Self::parse(line.strip_suffix(b"\n").unwrap_or(line))?;
        if e.compute_hash() != e.entry_hash {
            return Err(EvidenceError::Format(
                "entry_hash does not match the entry: the entry was changed".to_owned(),
            ));
        }
        Ok(e)
    }

    fn parse(line: &[u8]) -> Result<Self, EvidenceError> {
        let v = parse_canonical(line, "entry")?;
        let mut f = Fields::new(&v, "entry")?;
        let Value::Object(details) = f.get("details")? else {
            return Err(EvidenceError::Format(
                "entry.details: expected an object".to_owned(),
            ));
        };
        let e = Self {
            seq: f.uint("seq")?,
            input: EntryInput {
                ts: f.str("ts")?.to_owned(),
                actor_id: f.str("actor_id")?.to_owned(),
                action: f.str("action")?.to_owned(),
                object_type: f.str("object_type")?.to_owned(),
                object_id: f.str("object_id")?.to_owned(),
                object_hash: f.digest("object_hash")?,
                details: details.clone(),
            },
            prev_hash: f.digest("prev_hash")?,
            entry_hash: f.digest("entry_hash")?,
        };
        f.done()?;
        e.input
            .check()
            .map_err(|m| EvidenceError::Format(format!("entry: {}", m.join("; "))))?;
        Ok(e)
    }
}

/// Where and why a log fails verification.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChainError {
    /// 1-based line number of the first broken entry.
    pub line: usize,
    /// What is wrong.
    pub reason: String,
}

impl std::fmt::Display for ChainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "first broken entry: line {} (seq {}): {}",
            self.line,
            self.line - 1,
            self.reason
        )
    }
}

/// Verifies the whole chain of a log file and returns its entries.
///
/// # Errors
/// [`ChainError`] for the first broken entry: unreadable or non-canonical line, wrong `seq`
/// (deleted, inserted or reordered entries), wrong `prev_hash`, wrong `entry_hash` (changed
/// entry), a misplaced genesis entry, an empty log or an incomplete last line.
pub fn verify_chain(bytes: &[u8]) -> Result<Vec<AuditEntry>, ChainError> {
    if bytes.is_empty() {
        return Err(ChainError {
            line: 1,
            reason: "empty log: no genesis entry".to_owned(),
        });
    }
    let Some(body) = bytes.strip_suffix(b"\n") else {
        return Err(ChainError {
            line: bytes.split(|b| *b == b'\n').count(),
            reason: "incomplete last line (no line end): truncated or partial write".to_owned(),
        });
    };
    let mut out: Vec<AuditEntry> = Vec::new();
    for (i, raw) in body.split(|b| *b == b'\n').enumerate() {
        let err = |reason: String| ChainError {
            line: i + 1,
            reason,
        };
        let e = AuditEntry::parse(raw).map_err(|e| err(e.to_string()))?;
        if u64::try_from(i).ok() != Some(e.seq) {
            return Err(err(format!(
                "seq {} at position {i}: an entry was deleted, inserted or moved",
                e.seq
            )));
        }
        let want_prev = out.last().map_or(GENESIS_PREV, |p| p.entry_hash);
        if e.prev_hash != want_prev {
            return Err(err(
                "prev_hash does not match the previous entry's entry_hash".to_owned(),
            ));
        }
        if (i == 0) != (e.input.action == "genesis") {
            return Err(err(
                "the first entry and only the first entry must be genesis".to_owned(),
            ));
        }
        if e.compute_hash() != e.entry_hash {
            return Err(err(
                "entry_hash does not match the entry: the entry was changed".to_owned(),
            ));
        }
        out.push(e);
    }
    Ok(out)
}

/// A signed checkpoint of the log head (ADR-0010 decision 4): `(seq, entry_hash, time)`, with
/// the plain SHA-256 of the log up to and including that entry as the subject.
///
/// # Errors
/// [`EvidenceError::Invalid`] for a broken log or an invalid time, or the signer's error.
pub fn sign_checkpoint(
    log: &[u8],
    time: &str,
    signer: &dyn Signer,
) -> Result<Vec<u8>, EvidenceError> {
    let entries = verify_chain(log).map_err(|e| EvidenceError::Invalid(vec![e.to_string()]))?;
    check_rfc3339(time).map_err(|e| EvidenceError::Invalid(vec![format!("time: {e}")]))?;
    let Some(head) = entries.last() else {
        return Err(EvidenceError::Invalid(vec!["empty log".to_owned()]));
    };
    let mut p = Object::new();
    p.insert("schema", CHECKPOINT_SCHEMA);
    p.insert(
        "seq",
        lp_canon::Int::try_from(head.seq).map_or(Value::Null, Value::Int),
    );
    p.insert("entry_hash", head.entry_hash.to_hex());
    p.insert("time", time);
    let st = Statement {
        subjects: vec![Subject {
            name: CHECKPOINT_SUBJECT.to_owned(),
            sha256: sha256(log),
        }],
        predicate_type: checkpoint_type(),
        predicate: Value::Object(p),
    };
    Ok(Envelope::sign(PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), signer)?.to_bytes())
}

/// Byte length of the first `n` lines of a log.
fn prefix_len(log: &[u8], n: usize) -> Option<usize> {
    let mut seen = 0;
    for (i, b) in log.iter().enumerate() {
        if *b == b'\n' {
            seen += 1;
            if seen == n {
                return Some(i + 1);
            }
        }
    }
    None
}

/// Verifies the chain and, if a checkpoint is given, the checkpoint signature and that the log
/// still contains the checkpointed entry with the same hash and the same bytes before it.
#[allow(clippy::too_many_lines, reason = "one block per check, in order")]
pub fn verify_log(log: &[u8], checkpoint: Option<(&[u8], &PublicKey)>) -> Verification {
    let mut v = Verification::default();
    let entries = match verify_chain(log) {
        Ok(e) => {
            v.ok(
                "audit.chain",
                format!(
                    "{} entries, seq 0..{} without gaps, every prev_hash and entry_hash matches",
                    e.len(),
                    e.len().saturating_sub(1)
                ),
            );
            Some(e)
        }
        Err(e) => {
            v.failed("audit.chain", e.to_string());
            None
        }
    };
    let Some((cp, key)) = checkpoint else {
        v.skipped(
            "audit.checkpoint",
            "no checkpoint given: entries cut off the end of the log cannot be detected",
        );
        return v;
    };
    let env = match Envelope::parse(cp) {
        Ok(e) => e,
        Err(e) => {
            v.failed("audit.checkpoint", e.to_string());
            return v;
        }
    };
    match env.verify(key) {
        Ok(()) => v.ok(
            "audit.checkpoint.signature",
            format!(
                "valid Ed25519 signature by the trusted key {}",
                key.key_id()
            ),
        ),
        Err(e) => v.failed("audit.checkpoint.signature", e),
    }
    let parsed = (|| -> Result<(u64, Sha256Digest, Sha256Digest, String), EvidenceError> {
        if env.payload_type != PAYLOAD_TYPE_IN_TOTO {
            return Err(EvidenceError::Format("payload type".to_owned()));
        }
        let st = Statement::parse(&env.payload)?;
        if st.predicate_type != checkpoint_type() {
            return Err(EvidenceError::Format(format!(
                "predicateType {:?}",
                st.predicate_type
            )));
        }
        let [s] = st.subjects.as_slice() else {
            return Err(EvidenceError::Format("expected one subject".to_owned()));
        };
        if s.name != CHECKPOINT_SUBJECT {
            return Err(EvidenceError::Format(format!("subject {:?}", s.name)));
        }
        let mut f = Fields::new(&st.predicate, "checkpoint")?;
        if f.str("schema")? != CHECKPOINT_SCHEMA {
            return Err(EvidenceError::Format("checkpoint.schema".to_owned()));
        }
        let out = (
            f.uint("seq")?,
            f.digest("entry_hash")?,
            s.sha256,
            f.str("time")?.to_owned(),
        );
        f.done()?;
        check_rfc3339(&out.3).map_err(EvidenceError::Format)?;
        Ok(out)
    })();
    let (seq, hash, prefix, _time) = match parsed {
        Ok(x) => {
            v.ok(
                "audit.checkpoint",
                format!("checkpoint of seq {} at {}", x.0, x.3),
            );
            x
        }
        Err(e) => {
            v.failed("audit.checkpoint", e.to_string());
            return v;
        }
    };
    let Some(entries) = entries else {
        v.skipped("audit.checkpoint.entry", "the chain is broken");
        return v;
    };
    let entry = usize::try_from(seq).ok().and_then(|i| entries.get(i));
    match entry {
        None => v.failed(
            "audit.checkpoint.entry",
            format!(
                "the checkpoint names seq {seq}, but the log ends at seq {}: entries were cut off the end",
                entries.len().saturating_sub(1)
            ),
        ),
        Some(e) if e.entry_hash != hash => v.failed(
            "audit.checkpoint.entry",
            format!("entry {seq} has a different entry_hash than the checkpoint: the log was rewritten"),
        ),
        Some(_) => v.ok(
            "audit.checkpoint.entry",
            format!("entry {seq} has the checkpointed entry_hash {hash}"),
        ),
    }
    let n = usize::try_from(seq).ok().and_then(|s| s.checked_add(1));
    match n.and_then(|n| prefix_len(log, n)) {
        Some(len) => v.compare("audit.checkpoint.prefix", &prefix, &sha256(&log[..len])),
        None => v.failed(
            "audit.checkpoint.prefix",
            "the log is shorter than the checkpointed prefix",
        ),
    }
    v
}

/// Checks the audit-log head an approval statement carries (M8 security review F-07): the
/// approval's signature by `key`, then that the log still contains the anchored entry with the
/// same `entry_hash`. Adds checks named `audit.anchor*` to `v`.
pub fn verify_anchor_from_approval(
    log: &[u8],
    approval: &[u8],
    key: &PublicKey,
    v: &mut Verification,
) {
    let parsed = (|| -> Result<crate::approval::Approval, String> {
        let env = Envelope::parse(approval).map_err(|e| e.to_string())?;
        env.verify(key)?;
        let st = Statement::parse(&env.payload).map_err(|e| e.to_string())?;
        crate::approval::Approval::from_statement(&st).map_err(|e| e.to_string())
    })();
    let ap = match parsed {
        Ok(a) => {
            v.ok(
                "audit.anchor.approval",
                format!("approval signed by the trusted key {}", key.key_id()),
            );
            a
        }
        Err(e) => {
            v.failed("audit.anchor.approval", e);
            return;
        }
    };
    let Some(anchor) = ap.audit_anchor else {
        v.skipped(
            "audit.anchor",
            "the approval carries no audit-log anchor (signed before anchors, or by the CLI)",
        );
        return;
    };
    let Ok(entries) = verify_chain(log) else {
        v.skipped("audit.anchor", "the chain is broken");
        return;
    };
    match usize::try_from(anchor.seq).ok().and_then(|i| entries.get(i)) {
        None => v.failed(
            "audit.anchor",
            format!(
                "the approval names seq {}, but the log ends at seq {}: entries were cut off the end",
                anchor.seq,
                entries.len().saturating_sub(1)
            ),
        ),
        Some(e) if e.entry_hash != anchor.entry_hash => v.failed(
            "audit.anchor",
            format!(
                "entry {} has a different entry_hash than the approval names: the log was rewritten",
                anchor.seq
            ),
        ),
        Some(_) => v.ok(
            "audit.anchor",
            format!(
                "entry {} has the entry_hash {} the approval names",
                anchor.seq, anchor.entry_hash
            ),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::ACTIONS;

    /// The design notes state the current number of action codes (counts in ADRs are as of
    /// their step); this keeps that one sentence true.
    #[test]
    fn design_notes_state_the_action_count() {
        let notes = include_str!("../DESIGN_NOTES.md").replace('\n', " ");
        let want = format!(
            "`lp_evidence::audit::ACTIONS` currently has {} codes",
            ACTIONS.len()
        );
        assert!(notes.contains(&want), "DESIGN_NOTES.md must say: {want}");
    }
}
