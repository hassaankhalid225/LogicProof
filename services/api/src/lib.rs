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
mod backend;
pub mod clock;
pub mod config;
pub mod integrity;
pub mod limit;
mod page;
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

use backend::{Audit, Check, Loaded, StoreBackend, TxState};

use axum::{Json, Router, routing::get};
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

/// An analysis job. The file store keeps jobs in memory; the PostgreSQL store keeps them in
/// `lp_jobs`, so every server process of the database answers for them (ADR-0051). A job
/// does not survive a restart of the process that runs it: the spool is cleared at start-up,
/// the process drops its own open jobs, and a client polling such a job gets
/// `404 job.not-found`. While a job is open its process renews `heartbeat`; another process
/// that finds it older than the lease (`analyzer.job_lease_secs`) marks the job failed
/// ([`expire_jobs`], ADR-0056 §3), so a job of a process that died does not stay open.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct JobEntry {
    /// The server process that runs the job ([`AppState`]'s instance id).
    pub(crate) owner: String,
    pub(crate) project_id: String,
    pub(crate) author_id: String,
    pub(crate) created_at: String,
    pub(crate) created: u64,
    pub(crate) state: lp_api_types::JobState,
    pub(crate) analysis_id: Option<String>,
    pub(crate) error: Option<lp_api_types::JobError>,
    /// Last sign of life of the owning process (seconds; ADR-0056 §3). Rows written before
    /// the lease existed read as 0 and count from `created`.
    #[serde(default)]
    pub(crate) heartbeat: u64,
}

impl JobEntry {
    /// Queued or running.
    pub(crate) const fn is_open(&self) -> bool {
        matches!(
            self.state,
            lp_api_types::JobState::Queued | lp_api_types::JobState::Running
        )
    }
}

/// Finished jobs kept for polling.
pub(crate) const MAX_FINISHED_JOBS: usize = 500;

/// The code of a job whose process stopped renewing its lease (ADR-0056 §3).
pub(crate) const JOB_LEASE_EXPIRED: &str = "job.lease-expired";

/// Marks every open job of **another** process whose heartbeat is more than `lease` seconds
/// old as failed with [`JOB_LEASE_EXPIRED`] (ADR-0056 §3); returns how many. A process never
/// expires its own jobs: it is alive, and it renews them while they run. Pure (no clock, no
/// store): callers pass `now` and persist through the critical section.
pub(crate) fn expire_jobs(
    jobs: &mut BTreeMap<String, JobEntry>,
    me: &str,
    now: u64,
    lease: u64,
) -> usize {
    let mut n = 0;
    for j in jobs.values_mut() {
        let seen = j.heartbeat.max(j.created);
        if j.owner != me && j.is_open() && now.saturating_sub(seen) > lease {
            j.state = lp_api_types::JobState::Failed;
            j.error = Some(lp_api_types::JobError {
                code: JOB_LEASE_EXPIRED.to_owned(),
                detail: format!(
                    "the server process that ran this analysis stopped answering (no sign of life for more than {lease} s); start the analysis again"
                ),
            });
            n += 1;
        }
    }
    n
}

/// The lock file in the data folder: one process per data folder (ADR-0051).
pub const LOCK_FILE: &str = "lp-server.lock";

/// How long [`lock_data_dir`] waits for a busy lock before it refuses (milliseconds).
const LOCK_WAIT_MS: u64 = 3000;

/// The file naming this data folder's server process in shared job rows (ADR-0051).
pub const INSTANCE_FILE: &str = "instance-id";

/// Takes the data folder's lock for as long as the returned file is open (ADR-0051): a second
/// server process, or an offline command on a file store a server uses, is refused with an
/// explanation instead of clearing another process's job folder or writing over its state.
///
/// # Errors
/// Another process holds the lock, or the lock file cannot be opened.
pub fn lock_data_dir(dir: &Path) -> Result<std::fs::File, String> {
    let p = dir.join(LOCK_FILE);
    let f = store::private_file()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&p)
        .map_err(|e| format!("{}: {e}", p.display()))?;
    // A process that forks a child (the analyzer) while another thread holds this lock lends
    // the child a copy of the descriptor until it executes the new program: wait briefly
    // before calling the folder busy.
    let mut waited = 0;
    let mut r = f.try_lock();
    while matches!(r, Err(std::fs::TryLockError::WouldBlock)) && waited < LOCK_WAIT_MS {
        std::thread::sleep(std::time::Duration::from_millis(25));
        waited += 25;
        r = f.try_lock();
    }
    match r {
        Ok(()) => Ok(f),
        Err(std::fs::TryLockError::WouldBlock) => Err(format!(
            "{}: another lp-server process (a server or an offline command such as user-add) is using this data folder. One process per data folder: stop the other process first. Several server processes need the PostgreSQL store, each with its own data_dir and one shared store.cas_dir (docs/user-guide/postgresql-store.md)",
            dir.display()
        )),
        Err(std::fs::TryLockError::Error(e)) => Err(format!("{}: cannot lock: {e}", p.display())),
    }
}

/// The id of the server process that uses `dir` (created once, random; [`INSTANCE_FILE`]).
fn instance_id(dir: &Path) -> Result<String, String> {
    let p = dir.join(INSTANCE_FILE);
    match std::fs::read_to_string(&p) {
        Ok(s) => {
            let s = s.trim();
            if s.is_empty()
                || s.len() > 64
                || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err(format!(
                    "{}: not an instance id; remove the file",
                    p.display()
                ));
            }
            Ok(s.to_owned())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let t = lp_auth::random_token().map_err(|e| e.to_string())?;
            let id = format!("srv-{}", t.get(..16).unwrap_or(&t));
            store::write_atomic(&p, id.as_bytes())?;
            Ok(id)
        }
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}

/// Mutable server state behind one lock.
pub(crate) struct Inner {
    pub(crate) state: State,
    pub(crate) sessions: SessionStore,
    pub(crate) lockout: Lockout,
    pub(crate) audit: Audit,
    pub(crate) jobs: BTreeMap<String, JobEntry>,
    /// SHA-256 of the state file as last written (the seal's `previous_sha256`, F-07).
    pub(crate) state_sha256: Option<lp_canon::Sha256Digest>,
    /// The store's bookkeeping (ADR-0044).
    pub(crate) tx: TxState,
}

impl Inner {
    fn new(loaded: Loaded) -> Self {
        Self {
            state: loaded.state,
            sessions: SessionStore::new(),
            lockout: Lockout::new(),
            audit: loaded.audit,
            jobs: BTreeMap::new(),
            state_sha256: loaded.state_sha256,
            tx: loaded.tx,
        }
    }
}

/// The state lock, held for one critical section: one database transaction with the
/// PostgreSQL store (ended, and rolled back if not persisted, when the guard is dropped).
pub(crate) struct Guard<'a> {
    inner: MutexGuard<'a, Inner>,
    backend: &'a dyn StoreBackend,
}

impl std::ops::Deref for Guard<'_> {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.inner
    }
}

impl std::ops::DerefMut for Guard<'_> {
    fn deref_mut(&mut self) -> &mut Inner {
        &mut self.inner
    }
}

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.backend.end(&mut self.inner);
    }
}

/// A test hook (see [`AppState::set_test_hook`]).
pub type TestHook = Arc<dyn Fn(&str) + Send + Sync>;

/// Everything the handlers share.
pub struct AppState {
    pub(crate) config: Config,
    /// The input root, opened once at start-up (paths are resolved below its descriptor).
    pub(crate) input_root: lp_spool::InputRoot,
    pub(crate) objects: Objects,
    /// Where the state and the audit log are kept (ADR-0044).
    pub(crate) backend: Box<dyn StoreBackend>,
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
    /// Request limits of the anonymous single sign-on routes, per process (ADR-0056 §1).
    pub(crate) sso_limits: Mutex<limit::SsoLimits>,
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
    /// This process's id in shared job rows ([`INSTANCE_FILE`]).
    pub(crate) instance: String,
    /// The data folder's lock, held while the server runs ([`lock_data_dir`]).
    dir_lock: std::fs::File,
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

/// A heartbeat that waits for the store's lock cannot renew a job's lease meanwhile (ADR-0056
/// §3): with a lease shorter than twice the lock timeout another process could give up a job
/// that is still running. Logged, not refused (tests use short leases on purpose).
fn warn_short_lease(config: &Config) {
    if let config::StoreConfig::Postgres(pg) = &config.store
        && config.analyzer.job_lease_secs < pg.lock_timeout_secs.saturating_mul(2)
    {
        log_line(&format!(
            "analyzer.job_lease_secs ({}) is less than twice store.lock_timeout_secs ({}): a slow store can make another server process mark running jobs failed",
            config.analyzer.job_lease_secs, pg.lock_timeout_secs
        ));
    }
}

/// The configured analyzer, or `lp-analyzer` next to the running binary.
fn analyzer_of(config: &Config) -> Result<analyzer::Analyzer, String> {
    warn_short_lease(config);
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
        // One process per data folder (ADR-0051): before the spool is cleared below.
        let dir_lock = lock_data_dir(&config.data_dir)?;
        let instance = instance_id(&config.data_dir)?;
        let input_root = lp_spool::InputRoot::open(&config.input_root)
            .map_err(|e| format!("input_root {}: {e}", config.input_root.display()))?;
        let signer = read_signing_key(&config.signing_key)?;
        let public_key = signer.public_key();
        let now = clock::rfc3339(clock.now());
        let backend = backend::open_backend(&config, &public_key)?;
        let data = backend.open(&config, &signer, &now, Check::Strict)?;
        let objects = Objects::open(config.cas_root())?;
        check_objects_present(&data.state, &objects, config.cas_root())?;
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
            // Before `config` moves in.
            sso_limits: Mutex::new(limit::SsoLimits::new(&config.rate_limit)),
            config,
            input_root,
            objects,
            backend,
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
            instance,
            dir_lock,
            inner: Mutex::new(Inner::new(data)),
        }))
        .and_then(|s| {
            // ADR-0047 (ADR-0044 F-6): changes made to the store itself (PostgreSQL schema
            // migrations) are audited before anything else.
            let mut inner = s.lock();
            // This process's jobs of an earlier run ended with it (its spool was cleared):
            // dropped, so they do not count against the queue limits (ADR-0051).
            let before = inner.jobs.len();
            let me = s.instance.clone();
            inner.jobs.retain(|_, j| {
                j.owner != me
                    || matches!(
                        j.state,
                        lp_api_types::JobState::Done | lp_api_types::JobState::Failed
                    )
            });
            if inner.jobs.len() < before {
                log_line(&format!(
                    "{} analysis job(s) of an earlier run of this process dropped",
                    before - inner.jobs.len()
                ));
            }
            let now = clock::rfc3339(s.now());
            match append_store_events(s.backend.as_ref(), &mut inner, &now) {
                Ok(0) => {}
                Ok(n) => {
                    s.persist(&mut inner)?;
                    log_line(&format!("{n} store migration(s) recorded in the audit log"));
                }
                Err(e) => return Err(format!("recording store migrations: {e}")),
            }
            drop(inner);
            Ok(s)
        })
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

    /// Makes the state and the audit entries appended so far durable, with the seal (F-07).
    /// File store: `state.json` and `state.seal`, both atomic (the seal first, so a stop in
    /// between leaves a state that matches the seal's `previous_sha256`). PostgreSQL: one
    /// transaction with the changed rows, the audit entries and the seal (ADR-0044). A
    /// checkpoint asked for before the commit is written after it.
    pub(crate) fn persist(&self, inner: &mut Inner) -> Result<(), String> {
        if let Some(e) = &inner.tx.unavailable {
            return Err(e.clone());
        }
        let now = clock::rfc3339(self.now());
        self.backend.persist(inner, &self.signer, &now)?;
        if std::mem::take(&mut inner.tx.checkpoint_due) {
            self.write_checkpoint(inner)?;
        }
        Ok(())
    }

    /// Signs a checkpoint of the audit log and writes it to the data folder and the copy
    /// folder (F-07). Called at start-up, every `CHECKPOINT_EVERY` entries, after approvals
    /// and at shutdown.
    ///
    /// # Errors
    /// Signing or writing failed (a failed copy is logged, not returned).
    pub(crate) fn write_checkpoint(&self, inner: &mut Inner) -> Result<(), String> {
        if inner.audit.uncommitted() {
            // PostgreSQL: the entries may still be rolled back; checkpoint after the commit.
            inner.tx.checkpoint_due = true;
            return Ok(());
        }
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

    /// Locks the mutable state and starts a critical section of the store (PostgreSQL: the
    /// advisory lock and a transaction; the state is re-read if another server process
    /// changed it). A store that cannot be reached is recorded in `tx.unavailable`: requests
    /// then get `503 store.unavailable` ([`api::caller`]) and nothing is persisted. A
    /// poisoned lock (a handler panicked) is recovered: the file store persists every
    /// mutation before the lock is released, and PostgreSQL rolls back what was not
    /// committed, so the in-memory state is whole.
    pub(crate) fn lock(&self) -> Guard<'_> {
        let mut inner = self
            .inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        inner.tx.unavailable = None;
        if let Err(e) = self.backend.begin(&mut inner) {
            log_line(&format!("store unavailable: {e}"));
            inner.tx.unavailable = Some(e);
        }
        Guard {
            inner,
            backend: self.backend.as_ref(),
        }
    }

    /// The audit log as `audit.log` lines, whichever store keeps it (exports, tests).
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn audit_log_bytes(&self) -> Result<Vec<u8>, String> {
        let inner = self.lock();
        if let Some(e) = &inner.tx.unavailable {
            return Err(e.clone());
        }
        inner.audit.log_bytes()
    }

    /// The state as the file store writes `state.json`, whichever store keeps it (the same
    /// bytes in both; tests and `verify-store`).
    ///
    /// # Errors
    /// The store cannot be read.
    pub fn state_bytes(&self) -> Result<Vec<u8>, String> {
        let inner = self.lock();
        if let Some(e) = &inner.tx.unavailable {
            return Err(e.clone());
        }
        inner.state.to_bytes()
    }

    /// The configuration in force (tests).
    #[doc(hidden)]
    pub fn config(&self) -> &Config {
        &self.config
    }

    /// `file` or `postgres`.
    pub fn store_kind(&self) -> &'static str {
        self.backend.kind()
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

    /// Test support: gives the data folder's lock up as a stopped server would, so that a
    /// test can run offline commands or a restart on the folder while it keeps this value to
    /// read from (never called by the server).
    #[doc(hidden)]
    pub fn release_dir_lock(&self) {
        let _ = self.dir_lock.unlock();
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

/// The server-log line of a checkpoint with the command that checks the head later. The file
/// store's log is `audit.log` in the data folder; the PostgreSQL store keeps it in the
/// `lp_audit_log` table, so the line names the export first (ADR-0044 residual, ADR-0047;
/// `docs/user-guide/postgresql-store.md`).
fn checkpoint_line(in_database: bool, seq: u64, entry_hash: &str) -> String {
    let how = if in_database {
        format!(
            "verify later: export the log (web app audit export, GET /api/v1/audit/export, or psql \"SELECT line FROM lp_audit_log ORDER BY seq\"; docs/user-guide/postgresql-store.md) to a file, then: logicproof audit verify <exported file> --expect-head {seq}:{entry_hash}"
        )
    } else {
        format!(
            "verify later with: logicproof audit verify <audit.log> --expect-head {seq}:{entry_hash}"
        )
    };
    format!("audit checkpoint: head seq {seq} entry_hash {entry_hash} ({how})")
}

/// Signs and writes the audit checkpoint (data folder, then the copy folder).
fn write_checkpoint(
    config: &Config,
    audit: &Audit,
    signer: &FileSigner,
    now: &str,
) -> Result<(), String> {
    let cp = audit.sign_checkpoint(signer, now)?;
    let mut paths = integrity::checkpoint_paths(
        config.checkpoint_dir(),
        config.audit_checkpoint_copy.as_deref(),
    )
    .into_iter();
    if let Some(main) = paths.next() {
        if matches!(audit, Audit::Db(_)) {
            write_shared_checkpoint(&main, &cp, audit, &signer.public_key())?;
        } else {
            store::write_atomic(&main, &cp)?;
        }
    }
    // The head also goes to the server log (stderr; under systemd the journal, which the
    // service user cannot rewrite): an operator can later check that the log still holds
    // it, `logicproof audit verify --expect-head <seq>:<entry_hash>` (M8 re-check N-05).
    log_line(&checkpoint_line(
        matches!(audit, Audit::Db(_)),
        audit.head().seq,
        &audit.head().entry_hash.to_hex(),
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

/// Lock file next to the shared checkpoint of a PostgreSQL store (ADR-0051).
const CHECKPOINT_LOCK: &str = "audit.checkpoint.lock";

/// PostgreSQL (ADR-0051): every server process and offline command of the database writes
/// the one checkpoint in `store.cas_dir`. Under a file lock, the checkpoint there is replaced
/// only when this log still holds its entry (it is not newer than `cp`): a process that signs
/// a little later never puts an older head over a newer one. A checkpoint this log does not
/// verify against is kept, for the next start-up check to report.
fn write_shared_checkpoint(
    main: &Path,
    cp: &[u8],
    audit: &Audit,
    key: &PublicKey,
) -> Result<(), String> {
    let lock_path = main.with_file_name(CHECKPOINT_LOCK);
    let err = |e: std::io::Error| format!("{}: {e}", lock_path.display());
    let lock = store::private_file()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(err)?;
    lock.lock().map_err(err)?;
    if let Ok(old) = std::fs::read(main) {
        let log = audit.log_bytes()?;
        if !lp_evidence::audit::verify_log(&log, Some((&old, key))).passed() {
            log_line(&format!(
                "audit checkpoint in {} kept: it is newer than this process's log head (another server process) or does not match the log (checked at the next start)",
                main.parent().unwrap_or(main).display()
            ));
            return Ok(());
        }
    }
    store::write_atomic(main, cp)
}

/// Seals the current `state.json` after an operator has checked it (`lp-server reseal`, run
/// while the server is stopped): verifies the audit log and its checkpoints, writes an audit
/// entry `restore` (actor [`LOCAL_OPERATOR`], details `{what: "state-reseal", state_sha256}`),
/// then the seal. For data folders of servers before the seal, or after a restore.
///
/// # Errors
/// A broken or cut audit log, an unreadable key, I/O.
pub fn reseal(config: &Config, clock: &dyn Clock) -> Result<String, String> {
    let mut off = Offline::open(config, clock, Check::Reseal)?;
    let state_bytes = off.inner.state.to_bytes()?;
    let on_disk = match off.backend.kind() {
        "file" => std::fs::read(config.data_dir.join("state.json")).ok(),
        _ => None,
    };
    let digest = lp_canon::sha256(on_disk.as_deref().unwrap_or(&state_bytes));
    let mut d = lp_canon::Object::new();
    d.insert("what", "state-reseal");
    d.insert("channel", "offline");
    d.insert("state_sha256", digest.to_hex());
    let hash = lp_canon::hash_value(
        lp_canon::HashKind::AuditEntry,
        &lp_canon::Value::Object(d.clone()),
    );
    off.inner.audit.append(lp_evidence::audit::EntryInput {
        ts: off.now.clone(),
        actor_id: LOCAL_OPERATOR.to_owned(),
        action: "restore".to_owned(),
        object_type: "server-state".to_owned(),
        object_id: "state.json".to_owned(),
        object_hash: hash,
        details: d,
    })?;
    off.inner.state_sha256 = None;
    off.persist()?;
    off.checkpoint(config)?;
    Ok(digest.to_hex())
}

/// Appends the audit entries the store owes ([`StoreBackend::store_events`]) inside the open
/// critical section; returns how many. The caller persists.
fn append_store_events(
    backend: &dyn StoreBackend,
    inner: &mut Inner,
    now: &str,
) -> Result<usize, String> {
    if let Some(e) = &inner.tx.unavailable {
        return Err(e.clone());
    }
    let events = backend.store_events(inner, now)?;
    let n = events.len();
    for e in events {
        inner.audit.append(e)?;
    }
    Ok(n)
}

/// One offline critical section on the configured store (`user-add`, `reseal`; run while
/// the server is stopped): opened with the start-up checks, ended (rolled back if not
/// persisted) when dropped.
struct Offline {
    backend: Box<dyn StoreBackend>,
    inner: Inner,
    signer: FileSigner,
    now: String,
    /// File store: the data folder's lock (no server may run on it meanwhile, ADR-0051).
    _dir_lock: Option<std::fs::File>,
}

impl Offline {
    fn open(config: &Config, clock: &dyn Clock, check: Check) -> Result<Self, String> {
        // The file store has no other guard against a running server; PostgreSQL serialises
        // with the servers through its advisory lock.
        let dir_lock = match &config.store {
            config::StoreConfig::File(_) => {
                prepare_data_dir(&config.data_dir)?;
                Some(lock_data_dir(&config.data_dir)?)
            }
            config::StoreConfig::Postgres(_) => None,
        };
        let signer = read_signing_key(&config.signing_key)?;
        let now = clock::rfc3339(clock.now());
        let backend = backend::open_backend(config, &signer.public_key())?;
        let loaded = backend.open(config, &signer, &now, check)?;
        let mut inner = Inner::new(loaded);
        backend.begin(&mut inner)?;
        // Migrations applied by this command are audited with its own entries (ADR-0047).
        append_store_events(backend.as_ref(), &mut inner, &now)?;
        Ok(Self {
            backend,
            inner,
            signer,
            now,
            _dir_lock: dir_lock,
        })
    }

    fn persist(&mut self) -> Result<(), String> {
        self.backend
            .persist(&mut self.inner, &self.signer, &self.now)
    }

    fn checkpoint(&self, config: &Config) -> Result<(), String> {
        write_checkpoint(config, &self.inner.audit, &self.signer, &self.now)
    }
}

impl Drop for Offline {
    fn drop(&mut self) {
        self.backend.end(&mut self.inner);
    }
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
    prepare_data_dir(&config.data_dir)?;
    // The same checks as at server start-up (F-07): a cut or missing log, or an edited state,
    // refuses.
    let mut off = Offline::open(config, clock, Check::Strict)?;
    let now = off.now.clone();
    let dn = check_new_user(&off.inner.state, username, display_name, password).map_err(
        |e| match e {
            NewUserError::Exists => format!("user {username:?} exists already"),
            other => other.detail(),
        },
    )?;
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
    off.inner.audit.append(lp_evidence::audit::EntryInput {
        ts: now,
        actor_id: LOCAL_OPERATOR.to_owned(),
        action: "user-create".to_owned(),
        object_type: "person".to_owned(),
        object_id: actor_id.clone(),
        object_hash: hash,
        details: d,
    })?;
    off.inner.state.users.insert(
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
    off.persist()?;
    off.checkpoint(config)?;
    Ok(actor_id)
}

/// Test support (not part of the server's interface).
#[doc(hidden)]
pub mod testing {
    /// Every route path the server registers: `/healthz` and the `/api/v1` path templates
    /// (`{param}`), sorted; the OpenAPI document must list exactly these (`tests/openapi.rs`).
    pub fn route_paths() -> Vec<String> {
        let mut p = crate::api::api_paths();
        p.push("/healthz".to_owned());
        p.sort();
        p
    }

    pub use crate::backend::postgres::{session_tls, test_store};

    /// The Content-Security-Policy of the app and every API answer (`web.rs`); pages the
    /// server renders itself bring a narrower one (ADR-0062).
    pub const APP_CSP: &str = crate::web::CSP;

    /// The store the API tests use: PostgreSQL when `LP_TEST_PG_URL` names a test cluster
    /// (`just test-pg`; a fresh database per test), else the file store.
    ///
    /// # Panics
    /// The test cluster cannot be reached.
    #[allow(clippy::panic, reason = "test support")]
    /// The database is named after the test's folder (unique per test).
    pub fn store_for_test(dir: &std::path::Path) -> crate::config::StoreConfig {
        match std::env::var("LP_TEST_PG_URL") {
            Ok(url) if !url.is_empty() => crate::config::StoreConfig::Postgres(
                test_store(
                    &url,
                    &dir.file_name()
                        .map_or_else(String::new, |n| n.to_string_lossy().into_owned()),
                    &dir.join("pg"),
                )
                .unwrap_or_else(|e| panic!("LP_TEST_PG_URL: {e}")),
            ),
            _ => crate::config::StoreConfig::file(),
        }
    }

    /// Changes the stored state outside the server (no seal, no audit entry): `state.json`
    /// in the file store, the rows in PostgreSQL.
    ///
    /// # Errors
    /// The store cannot be read or written.
    pub fn tamper_state(
        config: &crate::Config,
        f: impl FnOnce(&mut serde_json::Value),
    ) -> Result<(), String> {
        match &config.store {
            crate::config::StoreConfig::File(_) => {
                let p = config.data_dir.join("state.json");
                let mut v: serde_json::Value =
                    serde_json::from_slice(&std::fs::read(&p).map_err(|e| e.to_string())?)
                        .map_err(|e| e.to_string())?;
                f(&mut v);
                std::fs::write(&p, serde_json::to_vec(&v).map_err(|e| e.to_string())?)
                    .map_err(|e| e.to_string())
            }
            crate::config::StoreConfig::Postgres(pg) => {
                crate::backend::postgres::tamper_state(pg, f)
            }
        }
    }

    /// Appends audit lines taken from another store's log (e.g. the `store-import` and
    /// `store-migration` entries a PostgreSQL import added) to the store of `config`, offline,
    /// with the same fields, then persists and writes a checkpoint: the two stores are byte
    /// for byte comparable again (ADR-0047 equivalence tests).
    ///
    /// # Errors
    /// A line that does not parse, a refused entry, I/O or database errors.
    pub fn replay_audit_lines(
        config: &crate::Config,
        clock: &dyn crate::Clock,
        lines: &[u8],
    ) -> Result<usize, String> {
        let mut off = crate::Offline::open(config, clock, crate::Check::Strict)?;
        let mut n = 0;
        for line in lines.split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            let e = lp_evidence::audit::AuditEntry::from_line(line).map_err(|e| e.to_string())?;
            off.inner.audit.append(e.input)?;
            n += 1;
        }
        off.persist()?;
        off.checkpoint(config)?;
        Ok(n)
    }

    /// `true` when the API tests run on PostgreSQL.
    pub fn on_postgres() -> bool {
        std::env::var("LP_TEST_PG_URL").is_ok_and(|u| !u.is_empty())
    }
}

pub use backend::postgres::ImportReport;

/// Copies the file store in `from` (a data folder, checked as at server start) into the
/// empty PostgreSQL database of `config` (`lp-server store-import`; every server stopped):
/// the same audit lines and state, so every checkpoint, seal anchor and approval still
/// verifies; objects are copied into `config.data_dir` when it is another folder.
///
/// # Errors
/// The source does not verify, the database is not empty, I/O or database errors.
pub fn import_file_store(
    config: &Config,
    from: &Path,
    clock: &dyn Clock,
) -> Result<ImportReport, String> {
    let signer = read_signing_key(&config.signing_key)?;
    let now = clock::rfc3339(clock.now());
    let r = backend::postgres::import_file_store(config, from, &signer, &now)?;
    // The new store passes the start-up checks, and a signed checkpoint covers the
    // `store-import` and `store-migration` entries (ADR-0047).
    let off = Offline::open(config, clock, Check::Strict)?;
    off.checkpoint(config)?;
    Ok(r)
}

/// What [`verify_store`] checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreReport {
    /// `file` or `postgres`.
    pub kind: &'static str,
    /// Audit entries (the chain verified, and against every signed checkpoint found).
    pub audit_entries: u64,
    /// Sequence number and entry hash of the last entry.
    pub head: (u64, String),
    /// SHA-256 of the state (as `state.json` bytes), matching its signed seal.
    pub state_sha256: String,
    /// Objects the state refers to, each read back and checked against its key.
    pub objects_referenced: u64,
    /// The object store's folder (`store.cas_dir`, else the data folder; ADR-0051).
    pub cas_root: std::path::PathBuf,
    /// Objects in the store, each read and checked against its key (`lp-cas` fsck).
    pub objects_stored: u64,
    /// Problems found (empty: everything verified).
    pub problems: Vec<String>,
    /// Findings that do not fail the check: temporary files of writes in progress or
    /// interrupted, and objects stored in both encodings (`lp-cas` CAS-08; several server
    /// processes may write while the check runs).
    pub notes: Vec<String>,
}

/// Checks a store after a restore (FR-084; `lp-server verify-store`, every server stopped):
/// the same checks as at server start (audit chain, signed checkpoints, state seal; the
/// server refuses on the first failure), then every object the state refers to (results,
/// signed records and statements, registers, logic files, packs) read back against its
/// SHA-256 key, and an `lp-cas` check of every stored object.
///
/// # Errors
/// A check the server start would refuse (named), I/O or database errors.
pub fn verify_store(config: &Config, clock: &dyn Clock) -> Result<StoreReport, String> {
    // The file store: not while a server (or another command) uses the data folder (ADR-0051).
    let _dir_lock = match &config.store {
        config::StoreConfig::File(_) if config.data_dir.is_dir() => {
            Some(lock_data_dir(&config.data_dir)?)
        }
        _ => None,
    };
    let signer = read_signing_key(&config.signing_key)?;
    let now = clock::rfc3339(clock.now());
    let b = backend::open_backend(config, &signer.public_key())?;
    let loaded = b.open(config, &signer, &now, Check::Strict)?;
    let log = loaded.audit.log_bytes()?;
    let entries = lp_evidence::audit::verify_chain(&log).map_err(|e| e.to_string())?;
    let head = entries.last().ok_or("empty audit log")?;
    let objects = Objects::open(config.cas_root())?;
    let mut problems = Vec::new();
    let keys = referenced_objects(&loaded.state);
    for (key, what) in &keys {
        if let Err(e) = objects.get(key) {
            problems.push(format!("{what}: {e}"));
        }
    }
    let fsck = objects.fsck()?;
    let mut notes = Vec::new();
    for p in &fsck.problems {
        let line = format!(
            "object store: {} {}: {}",
            p.kind.as_str(),
            p.path.display(),
            p.detail
        );
        if p.kind.is_serious() {
            problems.push(line);
        } else {
            notes.push(line);
        }
    }
    Ok(StoreReport {
        kind: b.kind(),
        audit_entries: u64::try_from(entries.len()).unwrap_or(u64::MAX),
        head: (head.seq, head.entry_hash.to_hex()),
        state_sha256: lp_canon::sha256(&loaded.state.to_bytes()?).to_hex(),
        objects_referenced: u64::try_from(keys.len()).unwrap_or(u64::MAX),
        cas_root: config.cas_root().to_path_buf(),
        objects_stored: fsck.objects,
        problems,
        notes,
    })
}

/// Refuses to start when the object store holds none of the objects the state refers to
/// (ADR-0051): with several server processes this means `store.cas_dir` names another folder
/// than the one the other processes use (or none). Some missing objects are only logged; run
/// `lp-server verify-store` for the list. Checks file presence only (no read), so it is cheap.
fn check_objects_present(state: &State, objects: &Objects, root: &Path) -> Result<(), String> {
    let keys = referenced_objects(state);
    if keys.is_empty() {
        return Ok(());
    }
    let missing = keys.keys().filter(|k| !objects.has(k)).count();
    if missing == keys.len() {
        return Err(format!(
            "{}: the object store holds none of the {} objects the state refers to. With several server processes every process needs the same store.cas_dir (ADR-0051); after a restore, restore the objects too (docs/user-guide/postgresql-store.md)",
            root.display(),
            keys.len()
        ));
    }
    if missing > 0 {
        log_line(&format!(
            "{missing} of {} objects the state refers to are missing from the object store {}; run `lp-server verify-store --config <file>`",
            keys.len(),
            root.display()
        ));
    }
    Ok(())
}

/// Every object key the state refers to, with what refers to it (sorted, unique).
fn referenced_objects(state: &State) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    let mut add = |k: &str, what: String| {
        m.entry(k.to_owned()).or_insert(what);
    };
    for a in state.analyses.values() {
        add(&a.result_sha256, format!("analysis {} result", a.id));
        for ap in a.approval.iter().chain(&a.superseded_approvals) {
            add(
                &ap.record_sha256,
                format!("analysis {} signed record", a.id),
            );
            if let Some(k) = &ap.approval_sha256 {
                add(k, format!("analysis {} approval statement", a.id));
            }
        }
    }
    for r in state.releases.values() {
        add(&r.register_sha256, format!("release {} register", r.id));
        add(&r.pack_sha256, format!("release {} pack", r.id));
        for l in &r.logic {
            add(
                &l.sha256,
                format!("release {} logic file {}", r.id, l.origin),
            );
        }
        for c in &r.changes {
            add(&c.record_sha256, format!("release {} record", r.id));
            add(&c.result_sha256, format!("release {} result", r.id));
            if let Some(k) = &c.approval_sha256 {
                add(k, format!("release {} approval statement", r.id));
            }
        }
    }
    m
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

#[cfg(test)]
mod tests {
    use super::{JOB_LEASE_EXPIRED, JobEntry, checkpoint_line, expire_jobs};
    use lp_api_types::JobState;

    fn job(owner: &str, state: JobState, created: u64, heartbeat: u64) -> JobEntry {
        JobEntry {
            owner: owner.to_owned(),
            project_id: "P-0001".to_owned(),
            author_id: "person-a".to_owned(),
            created_at: "2026-12-17T00:00:00Z".to_owned(),
            created,
            state,
            analysis_id: None,
            error: None,
            heartbeat,
        }
    }

    /// ADR-0056 §3: only open jobs of other processes expire, strictly after the lease, and
    /// counting from the later of creation and the last heartbeat.
    #[test]
    fn jobs_of_another_process_expire_after_the_lease() {
        let mut jobs = std::collections::BTreeMap::from([
            ("mine".to_owned(), job("me", JobState::Running, 100, 100)),
            ("queued".to_owned(), job("other", JobState::Queued, 100, 0)),
            (
                "running".to_owned(),
                job("other", JobState::Running, 50, 100),
            ),
            (
                "fresh".to_owned(),
                job("other", JobState::Running, 100, 105),
            ),
            ("done".to_owned(), job("other", JobState::Done, 1, 1)),
            ("failed".to_owned(), job("other", JobState::Failed, 1, 1)),
        ]);
        // At exactly the lease nothing expires.
        assert_eq!(expire_jobs(&mut jobs, "me", 130, 30), 0);
        assert_eq!(expire_jobs(&mut jobs, "me", 131, 30), 2);
        for id in ["queued", "running"] {
            let j = &jobs[id];
            assert_eq!(j.state, JobState::Failed, "{id}");
            let e = j.error.as_ref().unwrap();
            assert_eq!(e.code, JOB_LEASE_EXPIRED);
            assert!(e.detail.contains("more than 30 s"), "{}", e.detail);
        }
        assert_eq!(jobs["mine"].state, JobState::Running);
        assert_eq!(jobs["fresh"].state, JobState::Running);
        assert_eq!(jobs["done"].state, JobState::Done);
        assert!(jobs["failed"].error.is_none());
        // Idempotent; the fresh one goes later.
        assert_eq!(expire_jobs(&mut jobs, "me", 131, 30), 0);
        assert_eq!(expire_jobs(&mut jobs, "me", 136, 30), 1);
        // A process never expires its own jobs, however old.
        assert_eq!(expire_jobs(&mut jobs, "me", 10_000, 30), 0);
        assert_eq!(jobs["mine"].state, JobState::Running);
    }

    /// Rows written before the lease existed (no `heartbeat`) still read.
    #[test]
    fn job_rows_without_a_heartbeat_read() {
        let row = r#"{"owner":"srv-a","project_id":"P-0001","author_id":"x","created_at":"t","created":5,"state":"running","analysis_id":null,"error":null}"#;
        let j: JobEntry = serde_json::from_str(row).unwrap();
        assert_eq!(j.heartbeat, 0);
        assert!(j.is_open());
    }

    /// The journal line names the command that checks the head later: the file store's
    /// `audit.log`, or on PostgreSQL the export first (there is no `audit.log` file; ADR-0044
    /// residual, ADR-0047). The `head seq <n> entry_hash <hash>` part the operator guide greps
    /// for is the same in both.
    #[test]
    fn checkpoint_line_names_the_log_of_the_store() {
        let file = checkpoint_line(false, 7, "ab12");
        assert!(file.starts_with("audit checkpoint: head seq 7 entry_hash ab12 ("));
        assert!(file.contains("logicproof audit verify <audit.log> --expect-head 7:ab12"));
        let db = checkpoint_line(true, 7, "ab12");
        assert!(db.starts_with("audit checkpoint: head seq 7 entry_hash ab12 ("));
        assert!(!db.contains("<audit.log>"), "{db}");
        assert!(db.contains("GET /api/v1/audit/export"), "{db}");
        assert!(
            db.contains("SELECT line FROM lp_audit_log ORDER BY seq"),
            "{db}"
        );
        assert!(
            db.contains("logicproof audit verify <exported file> --expect-head 7:ab12"),
            "{db}"
        );
    }
}
