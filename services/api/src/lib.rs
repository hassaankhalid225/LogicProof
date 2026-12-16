//! `lp-server`: the LogicProof on-prem API server (axum).
//!
//! Serves the REST API under `/api/v1` and the web app's static files from the same origin
//! (ARCHITECTURE §13). Rules that apply from the first line of code (ADR-0006, NFR-022,
//! NFR-030):
//!
//! - **No outbound network** except single sign-on: when an `sso` section is configured,
//!   `lp-oidc` talks HTTPS to that identity provider's host only (ADR-0041); `deny.toml` bans
//!   HTTP client crates. There is no telemetry.
//! - Binds to loopback by default; a non-loopback bind needs TLS in front (`behind_tls`).
//! - Analyses read only folders and files under the configured input root ([`paths`]).
//! - **The server parses no input file.** Each analysis runs in a separate `lp-analyzer`
//!   process with an empty environment and wall-clock and memory limits; the server copies
//!   the inputs into a job folder and checks the output ([`analyzer`], ADR-0006). Analysis
//!   requests are jobs: `202 Accepted`, then the client polls the job.
//!
//! `services/api/DESIGN_NOTES.md`: local accounts, sessions with CSRF tokens, per-project
//! roles, change analyses through `lp-analyzer`, review workflow with the four-eyes policy of
//! `lp-workflow`, signed change records and `approval/v2` statements (`lp-evidence`) on
//! approval, and the hash-chained audit log (`lp-audit`).
#![forbid(unsafe_code)]

pub mod analyzer;
mod api;
pub mod clock;
pub mod config;
pub mod integrity;
pub mod paths;
mod release;
mod review;
mod sso;
pub mod store;
mod trace;
mod web;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::{Json, Router, routing::get};
use lp_audit::AuditLog;
use lp_auth::{Argon2idHasher, Lockout, PasswordHasher, SessionStore};
use lp_evidence::{FileSigner, PublicKey, Signer as _};
use lp_workflow::Policy;
use serde::Serialize;

pub use clock::{Clock, SystemClock};
pub use config::Config;
use store::{Objects, State};

/// Default bind address: loopback only (secure default, `SECURE_DEVELOPMENT.md` §15.1).
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";

/// Actor id of the server itself in the audit log (genesis entry).
pub const SERVER_ACTOR: &str = "lp-server";

/// Actor id in the audit log for accounts added offline with `lp-server user-add`: the
/// operator at the host, who is not authenticated by the server (the server is stopped).
pub const LOCAL_OPERATOR: &str = "lp-server.local-operator";

/// Actor id in the audit log for single sign-on events without an authenticated person
/// (refused sign-ins, sign-in requests) and the creator of just-in-time accounts (ADR-0041).
pub const SSO_ACTOR: &str = "lp-server.sso";

/// Body of `GET /healthz`. Deliberately reveals no version, host or configuration details.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Health {
    /// Always `"ok"` when the process can answer requests.
    pub status: &'static str,
}

async fn healthz() -> Json<Health> {
    Json(Health { status: "ok" })
}

/// The health route alone (no state needed).
pub fn health_router() -> Router {
    Router::new().route("/healthz", get(healthz))
}

/// An analysis job (in memory: jobs do not survive a restart; the spool is cleared at
/// start-up and a client polling a lost job gets `404 job.not-found`).
#[derive(Debug, Clone)]
pub(crate) struct JobEntry {
    pub(crate) project_id: String,
    pub(crate) author_id: String,
    pub(crate) created_at: String,
    pub(crate) created: u64,
    pub(crate) state: lp_api_types::JobState,
    pub(crate) analysis_id: Option<String>,
    pub(crate) error: Option<lp_api_types::JobError>,
}

/// Finished jobs kept for polling.
pub(crate) const MAX_FINISHED_JOBS: usize = 500;

/// Mutable server state behind one lock.
pub(crate) struct Inner {
    pub(crate) state: State,
    pub(crate) sessions: SessionStore,
    pub(crate) lockout: Lockout,
    pub(crate) audit: AuditLog,
    pub(crate) jobs: BTreeMap<String, JobEntry>,
    /// SHA-256 of the state file as last written (the seal's `previous_sha256`, F-07).
    pub(crate) state_sha256: Option<lp_canon::Sha256Digest>,
}

/// A test hook (see [`AppState::set_test_hook`]).
pub type TestHook = Arc<dyn Fn(&str) + Send + Sync>;

/// Everything the handlers share.
pub struct AppState {
    pub(crate) config: Config,
    /// The input root, opened once at start-up (paths are resolved below its descriptor).
    pub(crate) input_root: lp_spool::InputRoot,
    pub(crate) objects: Objects,
    pub(crate) signer: FileSigner,
    pub(crate) public_key: PublicKey,
    pub(crate) clock: Arc<dyn Clock>,
    pub(crate) hasher: Arc<dyn PasswordHasher>,
    pub(crate) policy: Policy,
    /// A valid hash of a random password, verified when a login names an unknown user so
    /// that response time does not reveal which names exist.
    pub(crate) dummy_hash: String,
    /// The analysis worker.
    pub(crate) analyzer: analyzer::Analyzer,
    /// The `OpenID` Connect relying party, when an `sso` section is configured (ADR-0041).
    pub(crate) sso: Option<lp_oidc::OidcClient>,
    /// The server's own sandbox probe at start-up (`lp-analyzer sandbox-status`), stored next
    /// to each job's self-attested report (Q-AZ-5, M8 review F-17).
    pub(crate) sandbox_probe: lp_api_types::SandboxState,
    /// When the probe ran (RFC 3339).
    pub(crate) sandbox_probe_at: String,
    /// Free analyzer slots (`analyzer.max_parallel`).
    pub(crate) slots: Arc<tokio::sync::Semaphore>,
    /// Free password-hashing slots (M8 review F-03: each Argon2id call holds 19 MiB).
    pub(crate) hash_slots: Arc<tokio::sync::Semaphore>,
    /// Requests waiting for a hashing slot.
    pub(crate) hash_waiting: std::sync::atomic::AtomicUsize,
    /// Test hook called at named points outside the state lock (`release.rs`); never set in
    /// production. Lets a test hold a pack build open while it sends a concurrent request.
    test_hook: Mutex<Option<TestHook>>,
    inner: Mutex<Inner>,
}

impl std::fmt::Debug for AppState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AppState")
            .field("bind", &self.config.bind)
            .field("key_id", &self.public_key.key_id())
            .finish_non_exhaustive()
    }
}

/// Creates the data folder `0700` if missing; an existing folder that group or others can
/// open is narrowed to `0700` (M8 review F-09: it holds password hashes and the audit log).
///
/// # Errors
/// The folder cannot be created or narrowed.
pub fn prepare_data_dir(dir: &Path) -> Result<(), String> {
    store::create_private_dir(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let m = std::fs::metadata(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mode = m.permissions().mode() & 0o7777;
        if mode & 0o077 != 0 {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(|e| {
                format!(
                    "{}: data folder is accessible by other users (mode {mode:o}) and cannot be narrowed: {e}",
                    dir.display()
                )
            })?;
            log_line(&format!(
                "data folder {} was accessible by other users (mode {mode:o}); narrowed to 700",
                dir.display()
            ));
        }
    }
    Ok(())
}

#[allow(clippy::print_stderr, reason = "server log (stderr), as main.rs")]
pub(crate) fn log_line(msg: &str) {
    eprintln!("lp-server: {msg}");
}

/// Password hashes run at the same time: the CPU count, between 1 and 4 (M8 review F-03:
/// at most 4 × 19 MiB for Argon2id, whatever the number of login requests).
pub const MAX_HASH_SLOTS: usize = 4;

fn hash_slots() -> usize {
    std::thread::available_parallelism()
        .map_or(2, std::num::NonZeroUsize::get)
        .clamp(1, MAX_HASH_SLOTS)
}

/// Reads the signing key. On Unix the file must not be accessible by group or others.
///
/// # Errors
/// A message naming the problem.
pub fn read_signing_key(path: &Path) -> Result<FileSigner, String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let m = std::fs::metadata(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mode = m.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(format!(
                "{}: signing key is accessible by other users (mode {mode:o}); run `chmod 600` on it",
                path.display()
            ));
        }
    }
    let text = zeroize::Zeroizing::new(
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?,
    );
    FileSigner::from_pem(&text).map_err(|e| format!("{}: {e}", path.display()))
}

#[allow(clippy::print_stderr, reason = "server log (stderr), as main.rs")]
fn log_sandbox(report: &lp_spool::output::SandboxReport) {
    eprintln!("lp-server: analyzer sandbox {}", report.one_line());
    for gap in report.gaps() {
        eprintln!("lp-server: analyzer sandbox gap: {gap}");
    }
}

/// The configured analyzer, or `lp-analyzer` next to the running binary.
fn analyzer_of(config: &Config) -> Result<analyzer::Analyzer, String> {
    let a = &config.analyzer;
    let program = match &a.program {
        Some(p) => p.clone(),
        None => std::env::current_exe()
            .map_err(|e| format!("cannot locate lp-analyzer: {e}"))?
            .parent()
            .ok_or("cannot locate lp-analyzer")?
            .join(format!("lp-analyzer{}", std::env::consts::EXE_SUFFIX)),
    };
    Ok(analyzer::Analyzer {
        program,
        launcher: a.launcher.clone(),
        timeout: std::time::Duration::from_secs(a.timeout_secs),
        memory_bytes: (a.memory_mib > 0).then(|| a.memory_mib.saturating_mul(1024 * 1024)),
        max_output_bytes: a.max_output_mib.saturating_mul(1024 * 1024),
        spool: config.data_dir.join(analyzer::SPOOL_DIR),
        sandbox: a.sandbox,
        cache: (a.cache_mib > 0).then(|| (config.data_dir.join(analyzer::CACHE_DIR), a.cache_mib)),
    })
}

impl AppState {
    /// Opens the server: creates the data folder, loads the state, verifies the audit chain
    /// (refusing to start on a broken chain, ADR-0010), reads the signing key, checks that the
    /// analyzer is an `lp-analyzer` of this version and clears the spool.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn open(mut config: Config, clock: Arc<dyn Clock>) -> Result<Arc<Self>, String> {
        // Absolute paths: the analyzer runs with the job folder as working directory (F-19).
        config.data_dir = std::path::absolute(&config.data_dir)
            .map_err(|e| format!("{}: {e}", config.data_dir.display()))?;
        prepare_data_dir(&config.data_dir)?;
        let input_root = lp_spool::InputRoot::open(&config.input_root)
            .map_err(|e| format!("input_root {}: {e}", config.input_root.display()))?;
        let signer = read_signing_key(&config.signing_key)?;
        let public_key = signer.public_key();
        let now = clock::rfc3339(clock.now());
        let data = DataFolder::open(&config, &signer, &now, Check::Strict)?;
        let objects = Objects::open(&config.data_dir)?;
        let analyzer = analyzer_of(&config)?;
        analyzer.check_program()?;
        let sandbox = analyzer.check_sandbox()?;
        log_sandbox(&sandbox);
        analyzer.reset_spool()?;
        let slots = Arc::new(tokio::sync::Semaphore::new(config.analyzer.max_parallel));
        // Single sign-on: built here (client secret and CA file read now), no network call
        // until the first sign-in.
        let sso = match &config.sso {
            Some(c) => Some(lp_oidc::OidcClient::new(c.clone(), sso::CALLBACK_PATH)?),
            None => None,
        };
        let approver_may_disposition = config.approver_may_disposition;
        let hasher: Arc<dyn PasswordHasher> = Arc::new(Argon2idHasher);
        let dummy_hash = hasher
            .hash(&lp_auth::random_token().map_err(|e| e.to_string())?)
            .map_err(|e| e.to_string())?;
        Ok(Arc::new(Self {
            config,
            input_root,
            objects,
            signer,
            public_key,
            clock,
            hasher,
            policy: Policy::site(approver_may_disposition),
            dummy_hash,
            analyzer,
            sso,
            sandbox_probe: analyzer::sandbox_state(&sandbox),
            sandbox_probe_at: now,
            slots,
            hash_slots: Arc::new(tokio::sync::Semaphore::new(hash_slots())),
            hash_waiting: std::sync::atomic::AtomicUsize::new(0),
            test_hook: Mutex::new(None),
            inner: Mutex::new(Inner {
                state: data.state,
                sessions: SessionStore::new(),
                lockout: Lockout::new(),
                audit: data.audit,
                jobs: BTreeMap::new(),
                state_sha256: data.state_sha256,
            }),
        }))
        .and_then(|s| {
            // FR-054: approvals made with another rule set than this server's are withdrawn
            // (audited) before the server answers requests (ADR-0038).
            let mut inner = s.lock();
            match review::invalidate_changed_rule_sets(&s, &mut inner) {
                Ok(0) => {}
                Ok(n) => log_line(&format!(
                    "{n} approval(s) withdrawn: made with another safety rule set (FR-054)"
                )),
                Err(e) => return Err(format!("withdrawing approvals of another rule set: {e}")),
            }
            drop(inner);
            Ok(s)
        })
        .inspect(|s| {
            // A start-up checkpoint: the trail as this run found it.
            let mut inner = s.lock();
            if let Err(e) = s.write_checkpoint(&mut inner) {
                log_line(&format!("audit checkpoint at start-up: {e}"));
            }
        })
    }

    /// Writes `state.json` and its seal (F-07): the seal first, then the state, both atomic,
    /// so a stop in between leaves a state that matches the seal's `previous_sha256`.
    pub(crate) fn persist(&self, inner: &mut Inner) -> Result<(), String> {
        let now = clock::rfc3339(self.now());
        persist_state(
            &self.config.data_dir,
            &inner.state,
            &mut inner.state_sha256,
            &inner.audit,
            &self.signer,
            &now,
        )
    }

    /// Signs a checkpoint of the audit log and writes it to the data folder and the copy
    /// folder (F-07). Called at start-up, every `CHECKPOINT_EVERY` entries, after approvals
    /// and at shutdown.
    ///
    /// # Errors
    /// Signing or writing failed (a failed copy is logged, not returned).
    pub(crate) fn write_checkpoint(&self, inner: &mut Inner) -> Result<(), String> {
        let now = clock::rfc3339(self.now());
        write_checkpoint(&self.config, &inner.audit, &self.signer, &now)
    }

    /// Writes a final checkpoint (call at shutdown).
    ///
    /// # Errors
    /// Signing or writing failed (M8 re-check N-08: the caller reports it as such).
    pub fn checkpoint_now(&self) -> Result<(), String> {
        let mut inner = self.lock();
        self.write_checkpoint(&mut inner)
    }

    /// Locks the mutable state. A poisoned lock (a handler panicked) is recovered: every
    /// mutation is persisted before the lock is released, so the in-memory state is whole.
    pub(crate) fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Current time in seconds.
    pub(crate) fn now(&self) -> u64 {
        self.clock.now()
    }

    /// Sets the test hook (tests only): `hook(point)` runs on the worker thread at each named
    /// point, outside the state lock (`release-built`, `pack-built`).
    #[doc(hidden)]
    pub fn set_test_hook(&self, hook: TestHook) {
        *self
            .test_hook
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(hook);
    }

    /// Runs the test hook at `point`, if one is set.
    pub(crate) fn hook(&self, point: &str) {
        let h = self
            .test_hook
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        if let Some(h) = h {
            h(point);
        }
    }

    /// Key id of the signing key.
    pub fn key_id(&self) -> String {
        self.public_key.key_id()
    }

    /// The data folder.
    pub fn data_dir(&self) -> &Path {
        &self.config.data_dir
    }
}

/// The data folder's state and audit log, checked against each other (F-07).
struct DataFolder {
    state: State,
    audit: AuditLog,
    state_sha256: Option<lp_canon::Sha256Digest>,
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

/// How strictly [`DataFolder::open`] checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Check {
    /// Server start, `user-add`: every rule (seal at the log head, checkpoint present).
    Strict,
    /// `reseal`: the operator has checked the state; seal and missing-checkpoint problems are
    /// reported, not refused (the reseal is audited). Cut or rewritten logs still refuse.
    Reseal,
}

impl DataFolder {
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
    fn open(config: &Config, signer: &FileSigner, now: &str, check: Check) -> Result<Self, String> {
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
            persist_state(dir, &state, &mut state_sha256, &audit, signer, now)?;
            log_line(&format!(
                "audit log ended with a partial line ({} bytes, from a stop during a write); removed, kept in {}, and recorded in the log",
                t.bytes,
                t.kept_in.display()
            ));
        }
        Ok(Self {
            state,
            audit,
            state_sha256,
        })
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
fn persist_state(
    dir: &Path,
    state: &State,
    previous: &mut Option<lp_canon::Sha256Digest>,
    audit: &AuditLog,
    signer: &FileSigner,
    now: &str,
) -> Result<(), String> {
    let bytes = state.to_bytes()?;
    let seal = integrity::seal(&bytes, *previous, audit.head(), now, signer)?;
    let next = dir.join(STATE_NEXT_FILE);
    store::write_atomic(&next, &bytes)?;
    store::write_atomic(&dir.join(integrity::SEAL_FILE), &seal)?;
    store::rename_synced(&next, &dir.join(STATE_FILE))?;
    *previous = Some(lp_canon::sha256(&bytes));
    Ok(())
}

/// Signs and writes the audit checkpoint (data folder, then the copy folder).
fn write_checkpoint(
    config: &Config,
    audit: &AuditLog,
    signer: &FileSigner,
    now: &str,
) -> Result<(), String> {
    let cp = audit
        .sign_checkpoint(signer, now)
        .map_err(|e| e.to_string())?;
    let mut paths =
        integrity::checkpoint_paths(&config.data_dir, config.audit_checkpoint_copy.as_deref())
            .into_iter();
    if let Some(main) = paths.next() {
        store::write_atomic(&main, &cp)?;
    }
    // The head also goes to the server log (stderr; under systemd the journal, which the
    // service user cannot rewrite): an operator can later check that the log still holds
    // it, `logicproof audit verify --expect-head <seq>:<entry_hash>` (M8 re-check N-05).
    log_line(&format!(
        "audit checkpoint: head seq {} entry_hash {} (verify later with: logicproof audit verify <audit.log> --expect-head {}:{})",
        audit.head().seq,
        audit.head().entry_hash.to_hex(),
        audit.head().seq,
        audit.head().entry_hash.to_hex()
    ));
    for copy in paths {
        if let Err(e) = store::write_atomic(&copy, &cp) {
            log_line(&format!(
                "audit checkpoint copy NOT written ({e}): the copy folder no longer protects against a cut log"
            ));
        }
    }
    Ok(())
}

/// Seals the current `state.json` after an operator has checked it (`lp-server reseal`, run
/// while the server is stopped): verifies the audit log and its checkpoints, writes an audit
/// entry `restore` (actor [`LOCAL_OPERATOR`], details `{what: "state-reseal", state_sha256}`),
/// then the seal. For data folders of servers before the seal, or after a restore.
///
/// # Errors
/// A broken or cut audit log, an unreadable key, I/O.
pub fn reseal(config: &Config, clock: &dyn Clock) -> Result<String, String> {
    let signer = read_signing_key(&config.signing_key)?;
    let now = clock::rfc3339(clock.now());
    let mut data = DataFolder::open(config, &signer, &now, Check::Reseal)?;
    let state_bytes = data.state.to_bytes()?;
    let on_disk = std::fs::read(config.data_dir.join("state.json")).ok();
    let digest = lp_canon::sha256(on_disk.as_deref().unwrap_or(&state_bytes));
    let mut d = lp_canon::Object::new();
    d.insert("what", "state-reseal");
    d.insert("channel", "offline");
    d.insert("state_sha256", digest.to_hex());
    let hash = lp_canon::hash_value(
        lp_canon::HashKind::AuditEntry,
        &lp_canon::Value::Object(d.clone()),
    );
    data.audit
        .append(lp_evidence::audit::EntryInput {
            ts: now.clone(),
            actor_id: LOCAL_OPERATOR.to_owned(),
            action: "restore".to_owned(),
            object_type: "server-state".to_owned(),
            object_id: "state.json".to_owned(),
            object_hash: hash,
            details: d,
        })
        .map_err(|e| e.to_string())?;
    let mut prev = None;
    persist_state(
        &config.data_dir,
        &data.state,
        &mut prev,
        &data.audit,
        &signer,
        &now,
    )?;
    write_checkpoint(config, &data.audit, &signer, &now)?;
    Ok(digest.to_hex())
}

/// Why a new local account was refused. [`NewUserError::code`] is stable (API error code).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewUserError {
    /// The user name breaks the rules.
    Username,
    /// The display name breaks the rules.
    DisplayName,
    /// The password breaks the rules (which rule).
    Password(String),
    /// A user with this name exists (case-insensitive).
    Exists,
}

impl NewUserError {
    /// Stable code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Username => "input.username",
            Self::DisplayName => "input.display-name",
            Self::Password(_) => "input.password",
            Self::Exists => "user.exists",
        }
    }

    /// English detail.
    pub fn detail(&self) -> String {
        match self {
            Self::Username => {
                "username: 1 to 64 characters a-z, A-Z, 0-9, '.', '_', '-'".to_owned()
            }
            Self::DisplayName => {
                "display name: 1 to 120 characters without control characters".to_owned()
            }
            Self::Password(e) => e.clone(),
            Self::Exists => "a user with this name exists already".to_owned(),
        }
    }
}

/// Checks a new account against the rules and the existing users; returns the trimmed
/// display name. The password itself is never part of an error message.
///
/// # Errors
/// The first rule broken.
pub(crate) fn check_new_user(
    state: &State,
    username: &str,
    display_name: &str,
    password: &str,
) -> Result<String, NewUserError> {
    let name_ok = !username.is_empty()
        && username.len() <= 64
        && username
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if !name_ok {
        return Err(NewUserError::Username);
    }
    let dn = display_name.trim();
    if dn.is_empty() || dn.chars().count() > 120 || dn.chars().any(char::is_control) {
        return Err(NewUserError::DisplayName);
    }
    lp_auth::check_new_password(username, password)
        .map_err(|e| NewUserError::Password(e.to_string()))?;
    if state.user_by_name(username).is_some() {
        return Err(NewUserError::Exists);
    }
    Ok(dn.to_owned())
}

/// Adds a local account to the state file of the configured data folder (CLI
/// `lp-server user-add`; run it while the server is stopped). Returns the new person id.
///
/// Like an account created by an administrator through the API (`POST /api/v1/users`), the
/// creation is written to the audit log as `user-create` (ADR-0027 condition 3, lp-evidence
/// Q-EV-7): actor [`LOCAL_OPERATOR`], details `{person, admin, channel: "offline"}`, no name and
/// no password. The audit log is verified first (a broken chain refuses, ADR-0010) and created
/// with its genesis entry if missing, so the signing key must be readable. The entry is
/// written before the state, as in the server (API-09).
///
/// # Errors
/// Invalid name or password, duplicate name, a broken audit log, an unreadable key, I/O.
pub fn add_user(
    config: &Config,
    clock: &dyn Clock,
    username: &str,
    display_name: &str,
    password: &str,
    admin: bool,
) -> Result<String, String> {
    let data_dir = &config.data_dir;
    prepare_data_dir(data_dir)?;
    let signer = read_signing_key(&config.signing_key)?;
    let now = clock::rfc3339(clock.now());
    // The same checks as at server start-up (F-07): a cut or missing log, or an edited state,
    // refuses.
    let DataFolder {
        mut state,
        mut audit,
        mut state_sha256,
    } = DataFolder::open(config, &signer, &now, Check::Strict)?;
    let dn = check_new_user(&state, username, display_name, password).map_err(|e| match e {
        NewUserError::Exists => format!("user {username:?} exists already"),
        other => other.detail(),
    })?;
    let actor_id = lp_auth::new_actor_id().map_err(|e| e.to_string())?;
    let password_hash = Argon2idHasher.hash(password).map_err(|e| e.to_string())?;
    let mut d = lp_canon::Object::new();
    d.insert("person", actor_id.as_str());
    d.insert("admin", admin);
    d.insert("channel", "offline");
    let hash = lp_canon::hash_value(
        lp_canon::HashKind::AuditEntry,
        &lp_canon::Value::Object(d.clone()),
    );
    audit
        .append(lp_evidence::audit::EntryInput {
            ts: now.clone(),
            actor_id: LOCAL_OPERATOR.to_owned(),
            action: "user-create".to_owned(),
            object_type: "person".to_owned(),
            object_id: actor_id.clone(),
            object_hash: hash,
            details: d,
        })
        .map_err(|e| e.to_string())?;
    state.users.insert(
        actor_id.clone(),
        store::User {
            username: username.to_owned(),
            actor_id: actor_id.clone(),
            display_name: dn,
            password_hash,
            admin,
            disabled: false,
            created_by: Some(LOCAL_OPERATOR.to_owned()),
            password_set_by: Some(LOCAL_OPERATOR.to_owned()),
            admin_granted_by: if admin {
                vec![LOCAL_OPERATOR.to_owned()]
            } else {
                Vec::new()
            },
            admin_requested_by: None,
            sso: None,
        },
    );
    persist_state(data_dir, &state, &mut state_sha256, &audit, &signer, &now)?;
    write_checkpoint(config, &audit, &signer, &now)?;
    Ok(actor_id)
}

/// Builds the application router: `/healthz`, `/api/v1/…` and, if configured, the web app.
pub fn app(state: Arc<AppState>) -> Router {
    let web = state.config.web_dist.clone();
    let hosts = Arc::new(state.config.host_names());
    let router = health_router().merge(api::router(state));
    let router = match web {
        Some(dist) => router.fallback(move |uri: axum::http::Uri| web::serve(dist.clone(), uri)),
        None => router,
    };
    router
        .layer(axum::middleware::from_fn_with_state(hosts, web::host_check))
        .layer(axum::middleware::from_fn(web::security_headers))
}
