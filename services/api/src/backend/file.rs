//! The file store (the default; `DESIGN_NOTES.md` API-02): `state.json`, its signed seal
//! `state.seal` and the hash-chained `audit.log` in the data folder, exactly as lp-server wrote
//! them before the store seam (ADR-0044), so existing data folders open unchanged.

use std::path::Path;

use lp_audit::AuditLog;
use lp_evidence::audit::AuditEntry;
use lp_evidence::{FileSigner, Signer as _};

use super::{Audit, Check, Loaded, StoreBackend, TxState};
use crate::config::Config;
use crate::store::{self, State};
use crate::{Inner, SERVER_ACTOR, integrity, log_line};

/// The file store in one data folder.
#[derive(Debug, Clone)]
pub(crate) struct FileBackend {
    /// The data folder.
    pub(crate) dir: std::path::PathBuf,
}

/// The state file, and the next state written before the seal (rolled forward at start-up
/// when the server stopped between the seal and the rename; M8 re-check N-05).
const STATE_FILE: &str = "state.json";
const STATE_NEXT_FILE: &str = "state.json.next";

fn read_optional(p: &Path) -> Result<Option<Vec<u8>>, String> {
    match std::fs::read(p) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

fn exists(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok()
}

impl StoreBackend for FileBackend {
    fn kind(&self) -> &'static str {
        "file"
    }

    /// Loads `state.json` and opens `audit.log`, refusing a data folder whose trail was cut,
    /// deleted or rewritten, or whose state was changed, rolled back or deleted outside the
    /// server (M8 review F-07, re-check N-05):
    ///
    /// - the audit log must exist when a state, a seal or a checkpoint does;
    /// - `audit.checkpoint` must exist once the log has entries beyond genesis, and the log
    ///   must verify against every signed checkpoint found (data folder and copy);
    /// - `state.json` must exist once the log has entries beyond genesis or a seal exists;
    /// - the seal must name the current `state.json` and the **last** log entry.
    ///
    /// A partial last log line (crash during a write) is removed after these checks pass and
    /// the repair is audited (`restore`, `what: audit-torn-tail`).
    #[allow(
        clippy::too_many_lines,
        reason = "the start-up rules in one place, in the order they are checked"
    )]
    fn open(
        &self,
        config: &Config,
        signer: &FileSigner,
        now: &str,
        check: Check,
    ) -> Result<Loaded, String> {
        let dir = &config.data_dir;
        let key = signer.public_key();
        let state_path = dir.join(STATE_FILE);
        let next_path = dir.join(STATE_NEXT_FILE);
        let seal_path = dir.join(integrity::SEAL_FILE);
        let log_path = dir.join("audit.log");
        let cp_path = dir.join(integrity::CHECKPOINT_FILE);
        let mut state_bytes = read_optional(&state_path)?;
        let next_bytes = read_optional(&next_path)?;
        let seal_bytes = read_optional(&seal_path)?;
        // Roll forward: the server stopped after writing the seal, before moving the sealed
        // state into place. Only a state.json.next that the signed seal names is used.
        if let (Some(seal), Some(next)) = (&seal_bytes, &next_bytes)
            && let Ok(digest) = integrity::sealed_state_digest(seal, &key)
            && lp_canon::sha256(next) == digest
            && state_bytes.as_deref().map(lp_canon::sha256) != Some(digest)
        {
            store::rename_synced(&next_path, &state_path)?;
            log_line(
                "state.json rolled forward from state.json.next (the server stopped while saving)",
            );
            state_bytes = Some(next.clone());
        }
        let restore = "Refusing to start; restore the data folder from the backup, or check it and run `lp-server reseal --config <file>` (audited) with the server stopped";
        let version = env!("CARGO_PKG_VERSION");
        let had_data = state_bytes.is_some() || seal_bytes.is_some() || exists(&cp_path);
        let mut audit = if had_data {
            AuditLog::open_existing(&log_path, &key, version, SERVER_ACTOR, now)
        } else {
            AuditLog::open(&log_path, &key, version, SERVER_ACTOR, now)
        }
        .map_err(|e| format!("{}: {e}", log_path.display()))?;
        let beyond_genesis = audit.head().seq > 0;
        for cp in integrity::checkpoint_paths(dir, config.audit_checkpoint_copy.as_deref()) {
            match std::fs::read(&cp) {
                Ok(b) => audit.check_checkpoint(&b, &key).map_err(|e| {
                    format!(
                        "{}: {e} (checkpoint {}); the audit trail was cut or rewritten: restore the data folder from the backup",
                        log_path.display(),
                        cp.display()
                    )
                })?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    if cp != cp_path {
                        log_line(&format!(
                            "audit checkpoint copy {} not found (first use of the copy folder?); it is written now",
                            cp.display()
                        ));
                    }
                }
                Err(e) => return Err(format!("{}: {e}", cp.display())),
            }
        }
        // Checkpoints: the one in the data folder must exist once there is history.
        if beyond_genesis && !exists(&cp_path) {
            let msg = format!(
                "{}: missing although the audit log has {} entries (M8 re-check N-05: deleting it would let entries after the last state save be cut unnoticed)",
                cp_path.display(),
                audit.head().seq.saturating_add(1)
            );
            if check == Check::Strict {
                return Err(format!("{msg}. {restore}"));
            }
            log_line(&format!("{msg}; resealing writes a new one"));
        }
        // A missing state where there is history: deleted, not new.
        if state_bytes.is_none() && (beyond_genesis || seal_bytes.is_some()) {
            let msg = format!(
                "{}: missing although {} (M8 re-check N-05: the server would start with no accounts and reuse project and analysis ids)",
                state_path.display(),
                if seal_bytes.is_some() {
                    "a state seal exists"
                } else {
                    "the audit log has entries beyond genesis"
                }
            );
            if check == Check::Strict {
                return Err(format!("{msg}. {restore}"));
            }
            log_line(&format!("{msg}; resealing an empty state"));
        }
        // The seal: names the current state and the last log entry.
        if let Some(seal) = &seal_bytes {
            let entries =
                lp_evidence::audit::verify_chain(&audit_complete_bytes(&log_path, &audit)?)
                    .map_err(|e| format!("{}: {e}", log_path.display()))?;
            let state_for_check = state_bytes.clone().unwrap_or_default();
            match integrity::check_seal(seal, &state_for_check, &key, &entries) {
                Ok(integrity::SealMatch::Current) => {}
                Ok(integrity::SealMatch::Previous) => {
                    let msg = format!(
                        "{}: the state before the last seal, and no state.json.next holds the sealed one: state.json was put back one step (M8 re-check N-05)",
                        state_path.display()
                    );
                    if check == Check::Strict {
                        return Err(format!("{msg}. {restore}"));
                    }
                    log_line(&format!("{msg} (resealing)"));
                }
                Err(e) if check == Check::Strict => {
                    return Err(format!("{}: {e}. {restore}", state_path.display()));
                }
                Err(e) => log_line(&format!("state seal: {e} (resealing)")),
            }
        } else if state_bytes.is_some() && check == Check::Strict {
            return Err(format!(
                "{}: no state seal ({}). The state was written by an older server, or the seal was removed. Check the state, then run `lp-server reseal --config <file>` (audited) with the server stopped",
                state_path.display(),
                integrity::SEAL_FILE
            ));
        }
        if exists(&next_path) {
            // Written before a seal that was never written: not the state in force.
            let _ = std::fs::remove_file(&next_path);
        }
        let state = match &state_bytes {
            Some(b) => State::parse(b, &state_path)?,
            None => State::default(),
        };
        let mut state_sha256 = state_bytes.as_deref().map(lp_canon::sha256);
        // A torn last line: the complete part passed every check above; cut it, keep it
        // aside, and record the repair (then the state is sealed at the new head).
        if audit.torn_tail().is_some() {
            let t = audit
                .repair_torn_tail()
                .map_err(|e| format!("{}: {e}", log_path.display()))?
                .ok_or("torn tail vanished")?;
            let mut d = lp_canon::Object::new();
            d.insert("what", "audit-torn-tail");
            d.insert(
                "bytes",
                lp_canon::Int::try_from(t.bytes)
                    .map_or(lp_canon::Value::Null, lp_canon::Value::Int),
            );
            d.insert("sha256", t.sha256.to_hex());
            let hash = lp_canon::hash_value(
                lp_canon::HashKind::AuditEntry,
                &lp_canon::Value::Object(d.clone()),
            );
            audit
                .append(lp_evidence::audit::EntryInput {
                    ts: now.to_owned(),
                    actor_id: SERVER_ACTOR.to_owned(),
                    action: "restore".to_owned(),
                    object_type: "audit-log".to_owned(),
                    object_id: "audit.log".to_owned(),
                    object_hash: hash,
                    details: d,
                })
                .map_err(|e| format!("{}: {e}", log_path.display()))?;
            persist_state(dir, &state, &mut state_sha256, audit.head(), signer, now)?;
            log_line(&format!(
                "audit log ended with a partial line ({} bytes, from a stop during a write); removed, kept in {}, and recorded in the log",
                t.bytes,
                t.kept_in.display()
            ));
        }
        Ok(Loaded {
            state,
            audit: Audit::File(audit),
            state_sha256,
            tx: TxState::default(),
        })
    }

    fn persist(&self, inner: &mut Inner, signer: &FileSigner, now: &str) -> Result<(), String> {
        persist_state(
            &self.dir,
            &inner.state,
            &mut inner.state_sha256,
            inner.audit.head(),
            signer,
            now,
        )
    }
}

/// The complete lines of the log as opened (a torn tail is left out).
fn audit_complete_bytes(path: &Path, audit: &AuditLog) -> Result<Vec<u8>, String> {
    let mut b = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let torn = audit.torn_tail().map_or(0, <[u8]>::len);
    b.truncate(b.len().saturating_sub(torn));
    Ok(b)
}

/// Writes the next state, its seal, then moves the state into place (M8 re-check N-05):
/// `state.json.next` (atomic, 0600), `state.seal` (atomic) naming it and the audit head,
/// then `state.json.next` → `state.json`. A stop after the seal is rolled forward at start-up.
pub(crate) fn persist_state(
    dir: &Path,
    state: &State,
    previous: &mut Option<lp_canon::Sha256Digest>,
    head: &AuditEntry,
    signer: &FileSigner,
    now: &str,
) -> Result<(), String> {
    let bytes = state.to_bytes()?;
    let seal = integrity::seal(&bytes, *previous, head, now, signer)?;
    let next = dir.join(STATE_NEXT_FILE);
    store::write_atomic(&next, &bytes)?;
    store::write_atomic(&dir.join(integrity::SEAL_FILE), &seal)?;
    store::rename_synced(&next, &dir.join(STATE_FILE))?;
    *previous = Some(lp_canon::sha256(&bytes));
    Ok(())
}
