//! Integrity of the data folder between runs (M8 security review F-07; threat model SR-040,
//! T-052, T-053; ADR-0031).
//!
//! - **Signed audit checkpoints** (`audit.checkpoint`, the `lp-evidence` checkpoint format):
//!   written at start-up, every [`CHECKPOINT_EVERY`] entries, after every approval and at
//!   shutdown; also copied to `audit_checkpoint_copy` when configured (a folder on another
//!   disk or share, ideally one the service user can write but not delete from). At start-up
//!   the log must still contain every checkpointed entry with the same bytes before it.
//! - **State seal** (`state.seal`): a signed statement over the SHA-256 of `state.json`, the
//!   SHA-256 of the state before it, and the audit-log head at the time of writing. At start-up
//!   `state.json` must be the sealed one and the sealed head must be the **last** entry of the
//!   log (M8 re-check N-05): an older `state.json`, or an older pair of `state.json` and
//!   `state.seal`, is refused because the log has gone on since. Every audited action saves
//!   the state (and so the seal) after its entry; an export, which changes no state, re-seals
//!   the unchanged state at the new head. A stop between writing the seal and the state is
//!   rolled forward from `state.json.next`; a stop between an audit entry and the state save
//!   refuses the start until the operator checks and runs the audited `lp-server reseal`.
//!
//! Both are signed with the server key, which the analyzer cannot read. They do not protect
//! against the host's owner, who holds the key and the data (RR-2): that needs checkpoint
//! copies that leave the host, and the anchors that every approval carries.

use std::path::{Path, PathBuf};

use lp_canon::{Int, Object, Sha256Digest, Value, sha256};
use lp_evidence::audit::AuditEntry;
use lp_evidence::{
    Envelope, PAYLOAD_TYPE_IN_TOTO, PREDICATE_BASE, PublicKey, Signer, Statement, Subject,
};

/// The latest signed checkpoint, in the data folder.
pub const CHECKPOINT_FILE: &str = "audit.checkpoint";
/// The state seal, in the data folder.
pub const SEAL_FILE: &str = "state.seal";
/// Entries between periodic checkpoints.
pub const CHECKPOINT_EVERY: u64 = 100;

const SEAL_SCHEMA: &str = "logicproof.server-state-seal/1";
const SEAL_SUBJECT: &str = "state.json";

fn seal_type() -> String {
    format!("{PREDICATE_BASE}/server-state-seal/v1")
}

/// Signs a seal for `state` (the bytes about to be written).
///
/// # Errors
/// The signer's error.
pub fn seal(
    state: &[u8],
    previous: Option<Sha256Digest>,
    head: &AuditEntry,
    time: &str,
    signer: &dyn Signer,
) -> Result<Vec<u8>, String> {
    let mut p = Object::new();
    p.insert("schema", SEAL_SCHEMA);
    if let Some(prev) = previous {
        p.insert("previous_sha256", prev.to_hex());
    }
    p.insert(
        "audit_seq",
        Int::try_from(head.seq).map_or(Value::Null, Value::Int),
    );
    p.insert("audit_entry_hash", head.entry_hash.to_hex());
    p.insert("time", time);
    let st = Statement {
        subjects: vec![Subject {
            name: SEAL_SUBJECT.to_owned(),
            sha256: sha256(state),
        }],
        predicate_type: seal_type(),
        predicate: Value::Object(p),
    };
    Envelope::sign(PAYLOAD_TYPE_IN_TOTO, st.to_bytes(), signer)
        .map(|e| e.to_bytes())
        .map_err(|e| e.to_string())
}

/// How the state file matches its seal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SealMatch {
    /// The sealed state.
    Current,
    /// The state before it (the server stopped between writing the seal and the state, or the
    /// state was put back one step): accepted only when `state.json.next` holds the sealed
    /// state, which is then rolled forward.
    Previous,
}

/// The SHA-256 a seal names for `state.json` (after its signature is checked).
///
/// # Errors
/// A message naming the problem.
pub fn sealed_state_digest(seal_bytes: &[u8], key: &PublicKey) -> Result<Sha256Digest, String> {
    let env = Envelope::parse(seal_bytes).map_err(|e| format!("seal: {e}"))?;
    env.verify(key).map_err(|e| format!("seal: {e}"))?;
    let st = Statement::parse(&env.payload).map_err(|e| format!("seal: {e}"))?;
    match st.subjects.as_slice() {
        [s] if st.predicate_type == seal_type() && s.name == SEAL_SUBJECT => Ok(s.sha256),
        _ => Err("seal: not a state seal".to_owned()),
    }
}

/// What a seal names, after its signature by `key` is checked: the state digest and the audit
/// head `(seq, entry_hash)` (the PostgreSQL store re-checks these when another server process
/// changed the state, ADR-0044).
///
/// # Errors
/// A message naming the problem.
pub fn seal_parts(
    seal_bytes: &[u8],
    key: &PublicKey,
) -> Result<(Sha256Digest, u64, Sha256Digest), String> {
    let env = Envelope::parse(seal_bytes).map_err(|e| format!("seal: {e}"))?;
    env.verify(key).map_err(|e| format!("seal: {e}"))?;
    let st = Statement::parse(&env.payload).map_err(|e| format!("seal: {e}"))?;
    let ([s], Value::Object(p)) = (st.subjects.as_slice(), &st.predicate) else {
        return Err("seal: not a state seal".to_owned());
    };
    if st.predicate_type != seal_type() || s.name != SEAL_SUBJECT {
        return Err("seal: not a state seal".to_owned());
    }
    let seq = match p.get("audit_seq") {
        Some(Value::Int(i)) => u64::try_from(i.get()).map_err(|_| "seal: audit_seq")?,
        _ => return Err("seal: audit_seq missing".to_owned()),
    };
    Ok((s.sha256, seq, digest_of(p, "audit_entry_hash")?))
}

fn digest_of(o: &Object, name: &str) -> Result<Sha256Digest, String> {
    match o.get(name) {
        Some(Value::String(s)) => s
            .parse()
            .map_err(|_| format!("seal: {name} is not a digest")),
        _ => Err(format!("seal: {name} missing")),
    }
}

/// Checks `state` against the seal: signature by `key`, the subject digest, and that the
/// sealed head is the last entry of the log (`entries`, verified).
///
/// # Errors
/// A message naming the mismatch.
pub fn check_seal(
    seal_bytes: &[u8],
    state: &[u8],
    key: &PublicKey,
    entries: &[AuditEntry],
) -> Result<SealMatch, String> {
    let env = Envelope::parse(seal_bytes).map_err(|e| format!("seal: {e}"))?;
    env.verify(key).map_err(|e| format!("seal: {e}"))?;
    let st = Statement::parse(&env.payload).map_err(|e| format!("seal: {e}"))?;
    if st.predicate_type != seal_type() {
        return Err("seal: not a state seal".to_owned());
    }
    let [subject] = st.subjects.as_slice() else {
        return Err("seal: expected one subject".to_owned());
    };
    let Value::Object(p) = &st.predicate else {
        return Err("seal: predicate is not an object".to_owned());
    };
    if subject.name != SEAL_SUBJECT
        || !matches!(p.get("schema"), Some(Value::String(s)) if s == SEAL_SCHEMA)
    {
        return Err("seal: unknown schema".to_owned());
    }
    let seq = match p.get("audit_seq") {
        Some(Value::Int(i)) => u64::try_from(i.get()).map_err(|_| "seal: audit_seq")?,
        _ => return Err("seal: audit_seq missing".to_owned()),
    };
    let head = digest_of(p, "audit_entry_hash")?;
    match usize::try_from(seq).ok().and_then(|i| entries.get(i)) {
        Some(e) if e.entry_hash == head => {
            let after = entries
                .get(usize::try_from(seq).unwrap_or(usize::MAX).saturating_add(1)..)
                .unwrap_or_default();
            if !after.is_empty() {
                let actions: Vec<String> = after
                    .iter()
                    .take(10)
                    .map(|e| format!("{} {}", e.seq, e.input.action))
                    .collect();
                return Err(format!(
                    "the audit log has {} entries after the state was last saved (seq {}: {}{}). Either the server stopped between writing an audit entry and saving its state, or state.json and state.seal were put back from an older copy (M8 re-check N-05). Check the state against these entries",
                    after.len(),
                    seq.saturating_add(1),
                    actions.join(", "),
                    if after.len() > 10 { ", ..." } else { "" }
                ));
            }
        }
        Some(_) => {
            return Err(format!(
                "the audit log entry {seq} differs from the one the state was sealed with: the log was rewritten"
            ));
        }
        None => {
            return Err(format!(
                "the state was sealed at audit entry {seq}, but the log ends at {}: entries were cut off the end",
                entries.len().saturating_sub(1)
            ));
        }
    }
    let now = sha256(state);
    if now == subject.sha256 {
        return Ok(SealMatch::Current);
    }
    if p.get("previous_sha256").is_some() && digest_of(p, "previous_sha256")? == now {
        return Ok(SealMatch::Previous);
    }
    Err("state.json is not the state this server wrote last (its SHA-256 differs from the sealed one): it was changed outside the server".to_owned())
}

/// Where checkpoints are written: the data folder, and the configured copy folder.
pub fn checkpoint_paths(data_dir: &Path, copy_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut v = vec![data_dir.join(CHECKPOINT_FILE)];
    if let Some(c) = copy_dir {
        v.push(c.join(CHECKPOINT_FILE));
    }
    v
}
