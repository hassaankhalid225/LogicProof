//! The store seam (ADR-0044): where the workflow state and the audit log are kept.
//!
//! Handlers work on the in-memory [`State`] and append to the [`Audit`] log while they hold
//! the state lock ([`crate::AppState::lock`]); a [`StoreBackend`] makes that durable:
//!
//! - [`file::FileBackend`] (the default): `state.json` + `state.seal` + `audit.log` in the data
//!   folder, exactly as before the seam (byte for byte; no migration).
//! - [`postgres::PgBackend`] (`store.kind = "postgres"`): one row per user, project, analysis,
//!   release, ... and one row per audit entry; every critical section is one database
//!   transaction under a session advisory lock, so several server processes can share the
//!   database (`DESIGN_NOTES.md` API-21).
//!
//! Both keep the same seal over the same state bytes and the same audit-log lines, so every
//! hash, record and checkpoint is identical whichever store is used. Immutable documents
//! (results, records, statements, packs) live in the content-addressed store ([`crate::store::Objects`],
//! `lp-cas`) for both.

pub(crate) mod file;
pub(crate) mod postgres;

use lp_api_types::AuditStatus;
use lp_canon::Sha256Digest;
use lp_evidence::audit::{AuditEntry, EntryInput};
use lp_evidence::{FileSigner, PublicKey};

use std::collections::BTreeMap;

use crate::config::{Config, StoreConfig};
use crate::store::State;
use crate::{Inner, JobEntry};

/// How strictly [`StoreBackend::open`] checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Check {
    /// Server start, `user-add`: every rule (seal at the log head, checkpoint present).
    Strict,
    /// `reseal`: the operator has checked the state; seal and missing-checkpoint problems are
    /// reported, not refused (the reseal is audited). Cut or rewritten logs still refuse.
    Reseal,
}

/// Bookkeeping of the backend for one in-memory copy of the state.
#[derive(Debug, Default)]
pub(crate) struct TxState {
    /// Why the store could not be reached when the lock was taken (the request is answered
    /// `503 store.unavailable`; never contains a connection string).
    pub(crate) unavailable: Option<String>,
    /// A checkpoint was asked for while audit entries were not committed yet; written after
    /// the commit (a checkpoint must never name an entry that may be rolled back).
    pub(crate) checkpoint_due: bool,
    /// A database transaction (and the advisory lock) is open.
    pub(crate) open: bool,
    /// Generation of the state as last read or committed (PostgreSQL).
    pub(crate) generation: i64,
    /// The state as last committed (PostgreSQL): what is written is the difference to it, and
    /// what an aborted critical section falls back to.
    pub(crate) committed: Option<Box<State>>,
    /// Generation of the shared sessions, lockout and jobs as last read or written
    /// (PostgreSQL, `lp_runtime`; ADR-0051). `None`: not read yet, or a write failed.
    pub(crate) runtime_generation: Option<i64>,
    /// Sessions, lockout and jobs as last read or written (PostgreSQL): what is written at the
    /// end of a critical section is the difference to it.
    pub(crate) runtime: Option<Box<Runtime>>,
}

/// The per-request bookkeeping that is not part of the sealed state: sign-in sessions (keyed
/// by the SHA-256 of their token), the failed-login lockout and analysis jobs. The file store
/// keeps it in memory; the PostgreSQL store shares it between server processes (ADR-0051).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Runtime {
    pub(crate) sessions: BTreeMap<String, lp_auth::Session>,
    pub(crate) lockout: BTreeMap<String, lp_auth::Attempts>,
    pub(crate) jobs: BTreeMap<String, JobEntry>,
}

impl Runtime {
    /// A copy of what `inner` holds.
    pub(crate) fn of(inner: &Inner) -> Self {
        Self {
            sessions: inner.sessions.entries().clone(),
            lockout: inner.lockout.entries().clone(),
            jobs: inner.jobs.clone(),
        }
    }

    /// `true` if `inner` holds the same.
    pub(crate) fn same_as(&self, inner: &Inner) -> bool {
        self.sessions == *inner.sessions.entries()
            && self.lockout == *inner.lockout.entries()
            && self.jobs == inner.jobs
    }

    /// Puts this into `inner`.
    pub(crate) fn install(self, inner: &mut Inner) {
        inner.sessions = lp_auth::SessionStore::from_entries(self.sessions);
        inner.lockout = lp_auth::Lockout::from_entries(self.lockout);
        inner.jobs = self.jobs;
    }
}

/// What [`StoreBackend::open`] found, checked.
pub(crate) struct Loaded {
    pub(crate) state: State,
    pub(crate) audit: Audit,
    pub(crate) state_sha256: Option<Sha256Digest>,
    pub(crate) tx: TxState,
}

/// A place to keep the workflow state and the audit log.
pub(crate) trait StoreBackend: Send + Sync + std::fmt::Debug {
    /// `file` or `postgres` (logs and `verify-store` output).
    fn kind(&self) -> &'static str;

    /// Reads and checks the state and the audit log (chain, signed checkpoints, state seal;
    /// ADR-0010, M8 review F-07), creating an empty store with its genesis entry if there is
    /// none.
    fn open(
        &self,
        config: &Config,
        signer: &FileSigner,
        now: &str,
        check: Check,
    ) -> Result<Loaded, String>;

    /// Starts a critical section (the state lock was just taken): PostgreSQL takes the
    /// advisory lock, opens a transaction and re-reads the state if another server process
    /// changed it.
    ///
    /// # Errors
    /// The store cannot be reached.
    fn begin(&self, _inner: &mut Inner) -> Result<(), String> {
        Ok(())
    }

    /// Makes the in-memory state and the audit entries appended so far durable, sealed at the
    /// audit head (one transaction in PostgreSQL).
    ///
    /// # Errors
    /// Writing failed; PostgreSQL: nothing of the critical section is kept.
    fn persist(&self, inner: &mut Inner, signer: &FileSigner, now: &str) -> Result<(), String>;

    /// Audit entries the store owes for changes made to it outside the request path (ADR-0047,
    /// ADR-0044 F-6): PostgreSQL schema migrations not yet named by a `store-migration` entry.
    /// Called inside a critical section at server start and by the offline commands, which
    /// append them first. The file store owes none (its layout has no migrations), so a file
    /// store opens byte for byte as before.
    ///
    /// # Errors
    /// The store cannot be read.
    fn store_events(&self, _inner: &Inner, _now: &str) -> Result<Vec<EntryInput>, String> {
        Ok(Vec::new())
    }

    /// Ends a critical section (the state lock is about to be released): PostgreSQL rolls
    /// back what was not persisted, restores the in-memory state to the committed one and
    /// releases the advisory lock.
    fn end(&self, _inner: &mut Inner) {}
}

/// The backend the configuration names.
///
/// # Errors
/// An unreadable connection setting, or the database worker cannot start.
pub(crate) fn open_backend(
    config: &Config,
    key: &PublicKey,
) -> Result<Box<dyn StoreBackend>, String> {
    match &config.store {
        StoreConfig::File(_) => Ok(Box::new(file::FileBackend {
            dir: config.data_dir.clone(),
        })),
        StoreConfig::Postgres(pg) => Ok(Box::new(postgres::PgBackend::new(pg, *key)?)),
    }
}

/// The audit log, wherever it is kept (ADR-0010; the same lines in both stores).
#[derive(Debug)]
pub(crate) enum Audit {
    /// `audit.log` in the data folder (`lp-audit`).
    File(lp_audit::AuditLog),
    /// The `lp_audit_log` table.
    Db(postgres::DbAudit),
}

impl Audit {
    /// Appends one entry (PostgreSQL: inside the open transaction).
    ///
    /// # Errors
    /// Invalid entry, I/O or database error.
    pub(crate) fn append(&mut self, input: EntryInput) -> Result<AuditEntry, String> {
        match self {
            Self::File(l) => l.append(input).map_err(|e| e.to_string()),
            Self::Db(d) => d.append(input),
        }
    }

    /// The last entry.
    pub(crate) fn head(&self) -> &AuditEntry {
        match self {
            Self::File(l) => l.head(),
            Self::Db(d) => d.head(),
        }
    }

    /// The log as lines (exactly the bytes of `audit.log`), up to the head.
    ///
    /// # Errors
    /// I/O or database error.
    pub(crate) fn log_bytes(&self) -> Result<Vec<u8>, String> {
        match self {
            Self::File(l) => {
                std::fs::read(l.path()).map_err(|e| format!("{}: {e}", l.path().display()))
            }
            Self::Db(d) => d.log_bytes(),
        }
    }

    /// Re-reads the log and walks the chain (ADR-0010 decision 6, on demand).
    pub(crate) fn status(&self) -> AuditStatus {
        match self {
            Self::File(l) => l.status(),
            Self::Db(_) => match self.log_bytes() {
                Err(e) => AuditStatus {
                    intact: false,
                    entries: 0,
                    head_hash: None,
                    detail: Some(e),
                },
                Ok(bytes) => match lp_evidence::audit::verify_chain(&bytes) {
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
            },
        }
    }

    /// Signs a checkpoint of the whole log (`lp_evidence::audit` checkpoint format).
    ///
    /// # Errors
    /// Reading or signing failed.
    pub(crate) fn sign_checkpoint(
        &self,
        signer: &dyn lp_evidence::Signer,
        ts: &str,
    ) -> Result<Vec<u8>, String> {
        match self {
            Self::File(l) => l.sign_checkpoint(signer, ts).map_err(|e| e.to_string()),
            Self::Db(_) => {
                let b = self.log_bytes()?;
                lp_evidence::audit::sign_checkpoint(&b, ts, signer).map_err(|e| e.to_string())
            }
        }
    }

    /// Entries appended that the store has not committed yet (PostgreSQL only).
    pub(crate) fn uncommitted(&self) -> bool {
        match self {
            Self::File(_) => false,
            Self::Db(d) => d.uncommitted(),
        }
    }
}
