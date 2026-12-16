//! The server's hash-chained, append-only audit log (ADR-0010, FR-065).
//!
//! This first slice keeps the log as a file in the `lp-evidence` audit format (one canonical
//! JSON entry per line, `entry_hash = H(audit.entry, …)`, genesis entry naming the signing key),
//! so `logicproof audit verify <log>` checks it offline. A database table with DB-level append-only
//! rights (ADR-0010 decision 2–3) replaces the file when the server gets its database.
//!
//! - [`AuditLog::open`] verifies the whole chain at start-up and refuses a broken log
//!   (ADR-0010 decision 6: verification at start-up).
//! - [`AuditLog::append`] writes one line with `fsync`, after checking that nobody else changed
//!   the file since the last append (single writer).
//! - Actors are pseudonymous person ids; no names and no IP addresses (ADR-0010 decision 1).
//!
//! The crate reads no clock: callers pass times (RFC 3339).
#![forbid(unsafe_code)]

use std::fmt;
use std::io::Write as _;
use std::path::{Path, PathBuf};

use lp_api_types::AuditStatus;
use lp_evidence::PublicKey;
use lp_evidence::audit::{AuditEntry, EntryInput, verify_chain};

/// Errors of the audit log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AuditError {
    /// File-system error.
    Io(String),
    /// The chain does not verify: names the first broken entry.
    Broken(String),
    /// The file changed outside this process since the last append.
    ChangedOutside,
    /// The entry is invalid.
    Invalid(String),
}

impl fmt::Display for AuditError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "audit log: {e}"),
            Self::Broken(e) => write!(f, "audit log broken: {e}"),
            Self::ChangedOutside => {
                f.write_str("audit log changed outside the server since the last append")
            }
            Self::Invalid(e) => write!(f, "audit entry invalid: {e}"),
        }
    }
}

impl std::error::Error for AuditError {}

/// An open audit log file with its verified head.
#[derive(Debug)]
pub struct AuditLog {
    path: PathBuf,
    head: AuditEntry,
    len: u64,
}

fn io(p: &Path, e: &std::io::Error) -> AuditError {
    AuditError::Io(format!("{}: {e}", p.display()))
}

impl AuditLog {
    /// Opens the log at `path` and verifies the whole chain. If the file does not exist it is
    /// created with a genesis entry naming `key` (ADR-0010 decision 1).
    ///
    /// # Errors
    /// [`AuditError::Broken`] for a log that does not verify; [`AuditError::Io`].
    pub fn open(
        path: &Path,
        key: &PublicKey,
        tool_version: &str,
        actor_id: &str,
        ts: &str,
    ) -> Result<Self, AuditError> {
        match std::fs::read(path) {
            Ok(bytes) => {
                let entries =
                    verify_chain(&bytes).map_err(|e| AuditError::Broken(e.to_string()))?;
                let head = entries
                    .last()
                    .cloned()
                    .ok_or_else(|| AuditError::Broken("empty log".to_owned()))?;
                Ok(Self {
                    path: path.to_owned(),
                    head,
                    len: u64::try_from(bytes.len()).unwrap_or(u64::MAX),
                })
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let g = AuditEntry::genesis(key, tool_version, actor_id, ts)
                    .map_err(|e| AuditError::Invalid(e.to_string()))?;
                let line = g.line();
                let mut o = std::fs::OpenOptions::new();
                #[cfg(unix)]
                {
                    // Only the service user reads the log (M8 review F-09).
                    use std::os::unix::fs::OpenOptionsExt as _;
                    o.mode(0o600);
                }
                let mut f = o
                    .write(true)
                    .create_new(true)
                    .open(path)
                    .map_err(|e| io(path, &e))?;
                f.write_all(&line)
                    .and_then(|()| f.sync_all())
                    .map_err(|e| io(path, &e))?;
                Ok(Self {
                    path: path.to_owned(),
                    head: g,
                    len: u64::try_from(line.len()).unwrap_or(u64::MAX),
                })
            }
            Err(e) => Err(io(path, &e)),
        }
    }

    /// Opens a log that must exist (the server has state, so it has written a log before):
    /// a missing file is [`AuditError::Broken`], never a fresh genesis (M8 review F-07:
    /// deleting `audit.log` must not silently restart the trail).
    ///
    /// # Errors
    /// [`AuditError::Broken`] for a missing or broken log; [`AuditError::Io`].
    pub fn open_existing(
        path: &Path,
        key: &PublicKey,
        tool_version: &str,
        actor_id: &str,
        ts: &str,
    ) -> Result<Self, AuditError> {
        match std::fs::symlink_metadata(path) {
            Ok(_) => Self::open(path, key, tool_version, actor_id, ts),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(AuditError::Broken(
                "the audit log is missing although the server has state: it was deleted or \
                 moved; restore it from the backup (the server does not start a new trail)"
                    .to_owned(),
            )),
            Err(e) => Err(io(path, &e)),
        }
    }

    /// The log file as written by this process (checked against the length it wrote).
    fn bytes(&self) -> Result<Vec<u8>, AuditError> {
        let b = std::fs::read(&self.path).map_err(|e| io(&self.path, &e))?;
        if u64::try_from(b.len()).ok() != Some(self.len) {
            return Err(AuditError::ChangedOutside);
        }
        Ok(b)
    }

    /// Signs a checkpoint of the whole log (ADR-0010 decision 4; `lp_evidence::audit`
    /// checkpoint format): sequence number and entry hash of the head, and the SHA-256 of the
    /// log up to it.
    ///
    /// # Errors
    /// [`AuditError::ChangedOutside`], [`AuditError::Invalid`] (signing), [`AuditError::Io`].
    pub fn sign_checkpoint(
        &self,
        signer: &dyn lp_evidence::Signer,
        ts: &str,
    ) -> Result<Vec<u8>, AuditError> {
        let b = self.bytes()?;
        lp_evidence::audit::sign_checkpoint(&b, ts, signer)
            .map_err(|e| AuditError::Invalid(e.to_string()))
    }

    /// Checks the log against a signed checkpoint: signature by `key`, the checkpointed entry
    /// still present with the same hash, the same bytes before it (detects a cut or rewritten
    /// log, M8 review F-07).
    ///
    /// # Errors
    /// [`AuditError::Broken`] naming the failed checks; [`AuditError::Io`].
    pub fn check_checkpoint(&self, checkpoint: &[u8], key: &PublicKey) -> Result<(), AuditError> {
        let b = std::fs::read(&self.path).map_err(|e| io(&self.path, &e))?;
        let v = lp_evidence::audit::verify_log(&b, Some((checkpoint, key)));
        if v.passed() {
            Ok(())
        } else {
            Err(AuditError::Broken(format!(
                "does not match its signed checkpoint: {}",
                v.checks
                    .iter()
                    .filter(|c| c.status == lp_evidence::Status::Failed)
                    .map(|c| format!("{}: {}", c.name, c.detail))
                    .collect::<Vec<_>>()
                    .join("; ")
            )))
        }
    }

    /// Appends one entry and syncs it to disk.
    ///
    /// # Errors
    /// [`AuditError::Invalid`] for invalid fields, [`AuditError::ChangedOutside`] if the file
    /// length differs from what this process wrote, [`AuditError::Io`].
    pub fn append(&mut self, input: EntryInput) -> Result<AuditEntry, AuditError> {
        let e = AuditEntry::new(Some(&self.head), input)
            .map_err(|e| AuditError::Invalid(e.to_string()))?;
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&self.path)
            .map_err(|e| io(&self.path, &e))?;
        let now_len = f.metadata().map_err(|e| io(&self.path, &e))?.len();
        if now_len != self.len {
            return Err(AuditError::ChangedOutside);
        }
        let line = e.line();
        f.write_all(&line)
            .and_then(|()| f.sync_all())
            .map_err(|e| io(&self.path, &e))?;
        self.len = self
            .len
            .saturating_add(u64::try_from(line.len()).unwrap_or(u64::MAX));
        self.head = e.clone();
        Ok(e)
    }

    /// The last entry.
    pub fn head(&self) -> &AuditEntry {
        &self.head
    }

    /// The file path.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Re-reads the file and walks the chain (ADR-0010 decision 6, on demand).
    pub fn status(&self) -> AuditStatus {
        match std::fs::read(&self.path) {
            Err(e) => AuditStatus {
                intact: false,
                entries: 0,
                head_hash: None,
                detail: Some(e.to_string()),
            },
            Ok(bytes) => match verify_chain(&bytes) {
                Ok(entries) => AuditStatus {
                    intact: true,
                    entries: u64::try_from(entries.len()).unwrap_or(u64::MAX),
                    head_hash: entries.last().map(|e| e.entry_hash.to_hex()),
                    detail: None,
                },
                Err(e) => AuditStatus {
                    intact: false,
                    entries: 0,
                    head_hash: None,
                    detail: Some(e.to_string()),
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_canon::{Object, sha256};
    use lp_evidence::{FileSigner, Signer as _};

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("lp-audit-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn input(n: u8) -> EntryInput {
        let mut details = Object::new();
        details.insert("n", u32::from(n));
        EntryInput {
            ts: "2026-12-16T10:00:00Z".to_owned(),
            actor_id: "person-0011223344556677".to_owned(),
            action: "decision".to_owned(),
            object_type: "change-analysis".to_owned(),
            object_id: format!("CA-{n:04}"),
            object_hash: sha256(&[n]),
            details,
        }
    }

    #[test]
    fn genesis_append_reopen_and_tamper() {
        let d = dir("chain");
        let p = d.join("audit.log");
        let key = FileSigner::from_seed(&[7; 32]).public_key();
        let mut log =
            AuditLog::open(&p, &key, "0.1.0", "lp-server", "2026-12-16T09:00:00Z").unwrap();
        assert_eq!(log.head().seq, 0);
        for n in 1..=3 {
            assert_eq!(log.append(input(n)).unwrap().seq, u64::from(n));
        }
        let st = log.status();
        assert!(st.intact);
        assert_eq!(st.entries, 4);
        // Reopen continues the chain.
        let mut again =
            AuditLog::open(&p, &key, "0.1.0", "lp-server", "2026-12-16T09:00:00Z").unwrap();
        assert_eq!(again.head().seq, 3);
        again.append(input(4)).unwrap();
        // The first instance notices the file changed under it.
        assert_eq!(log.append(input(5)), Err(AuditError::ChangedOutside));
        // The offline verifier of lp-evidence accepts the file.
        let bytes = std::fs::read(&p).unwrap();
        assert_eq!(verify_chain(&bytes).unwrap().len(), 5);
        // Any edit breaks it and reopening refuses.
        let edited = String::from_utf8(bytes)
            .unwrap()
            .replace("CA-0002", "CA-0009");
        std::fs::write(&p, edited).unwrap();
        assert!(!again.status().intact);
        assert!(matches!(
            AuditLog::open(&p, &key, "0.1.0", "lp-server", "2026-12-16T09:00:00Z"),
            Err(AuditError::Broken(_))
        ));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn checkpoints_detect_a_cut_log_and_a_missing_log_is_refused() {
        let d = dir("checkpoint");
        let p = d.join("audit.log");
        let signer = FileSigner::from_seed(&[9; 32]);
        let key = signer.public_key();
        let ts = "2026-12-16T09:00:00Z";
        assert!(matches!(
            AuditLog::open_existing(&p, &key, "0.1.0", "lp-server", ts),
            Err(AuditError::Broken(_))
        ));
        let mut log = AuditLog::open(&p, &key, "0.1.0", "lp-server", ts).unwrap();
        for n in 1..=4 {
            log.append(input(n)).unwrap();
        }
        let cp = log.sign_checkpoint(&signer, ts).unwrap();
        log.check_checkpoint(&cp, &key).unwrap();
        // Later entries keep the checkpoint valid.
        log.append(input(5)).unwrap();
        log.check_checkpoint(&cp, &key).unwrap();
        // A log cut back below the checkpoint is refused.
        let bytes = std::fs::read(&p).unwrap();
        let cut: Vec<u8> = bytes
            .split_inclusive(|b| *b == b'\n')
            .take(3)
            .flatten()
            .copied()
            .collect();
        std::fs::write(&p, cut).unwrap();
        let again = AuditLog::open_existing(&p, &key, "0.1.0", "lp-server", ts).unwrap();
        assert!(matches!(
            again.check_checkpoint(&cp, &key),
            Err(AuditError::Broken(_))
        ));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn invalid_entries_are_refused() {
        let d = dir("invalid");
        let p = d.join("audit.log");
        let key = FileSigner::from_seed(&[8; 32]).public_key();
        let mut log =
            AuditLog::open(&p, &key, "0.1.0", "lp-server", "2026-12-16T09:00:00Z").unwrap();
        let mut bad = input(1);
        bad.action = "login".to_owned();
        assert!(matches!(log.append(bad), Err(AuditError::Invalid(_))));
        assert_eq!(log.status().entries, 1);
        let _ = std::fs::remove_dir_all(&d);
    }
}
