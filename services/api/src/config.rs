//! Server configuration: one JSON file given with `--config` (no environment variables, no
//! defaults that open the server to the network).

use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use serde::Deserialize;

/// The configuration file.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent site options of the configuration file, not a state machine"
)]
pub struct Config {
    /// Bind address; default loopback only (`127.0.0.1:8080`).
    #[serde(default = "default_bind")]
    pub bind: String,
    /// Data directory: `state.json`, `audit.log`, `objects/` (content-addressed results and
    /// records). Created if missing.
    pub data_dir: PathBuf,
    /// The only folder analyses may read from. Every path in an API request is relative to it;
    /// `..`, absolute paths and symbolic links are refused (`services/api/DESIGN_NOTES.md`
    /// API-06).
    pub input_root: PathBuf,
    /// Name shown in the UI for the input root (the absolute path is never sent to clients).
    #[serde(default = "default_root_label")]
    pub input_root_label: String,
    /// Ed25519 private key (PKCS#8 PEM, from `logicproof keygen`) that signs records. On Unix
    /// the file must not be readable by group or others.
    pub signing_key: PathBuf,
    /// Built web app (`apps/web/dist`) to serve from the same origin; none = API only.
    #[serde(default)]
    pub web_dist: Option<PathBuf>,
    /// The server is reached through TLS (a reverse proxy on the same host): cookies get the
    /// `Secure` attribute. A non-loopback bind address requires this.
    #[serde(default)]
    pub behind_tls: bool,
    /// The analysis worker process and its limits (ADR-0006; `DESIGN_NOTES.md` API-14).
    #[serde(default)]
    pub analyzer: AnalyzerConfig,
    /// A second folder for the signed audit checkpoint (`audit.checkpoint`), ideally on
    /// another disk or a share the host owner controls (M8 review F-07, SR-040). At start-up
    /// the log must match every checkpoint found. None: the data folder only.
    #[serde(default)]
    pub audit_checkpoint_copy: Option<PathBuf>,
    /// The two-admin rule (threat model SR-043/SR-044, M8 review F-05, re-check N-04): an
    /// approval is refused when one administrator, directly or through administrator
    /// accounts they control, created, set the password of, or granted the project roles of
    /// both the author's and the approver's account; granting the admin flag needs a second,
    /// independent administrator's confirmation. Without it, only the password chain counts.
    /// Accounts added by the host operator (`user-add`) do not count. Default off (a
    /// single-admin site could not approve); not switched on by the admin count (ADR-0032).
    #[serde(default)]
    pub two_admin_rule: bool,
    /// Four-eyes per disposition (ADR-0034 Q-34-2, ADR-0038): by default (`false`) the
    /// approver may not approve an analysis in which they recorded or last changed the
    /// disposition of a blocking finding (`four-eyes.disposition`). `true` allows it; the
    /// policy then has the id `lp.four-eyes.approver-dispositions`, which every approval
    /// statement and audit entry names.
    #[serde(default)]
    pub approver_may_disposition: bool,
    /// Site policy for shared workstations (ADR-0052; ADR-0049 Q-3): the web app deletes the
    /// unsent texts (drafts) it keeps in the browser's storage when a person signs out. Drafts
    /// never reach the server; the server only passes the setting on in `GET /session`.
    /// Default off: drafts survive a sign-out and a session timeout.
    #[serde(default)]
    pub clear_drafts_on_sign_out: bool,
    /// Host names (without port) the server answers to (M8 review F-15: DNS rebinding).
    /// Requests with another `Host` get `421 host.not-allowed`. Empty: `localhost`,
    /// `127.0.0.1`, `::1` and the bind address, which is what a reverse proxy sends unless it
    /// passes the original host on; then list the names users type (e.g.
    /// `logicproof.plant.example`).
    #[serde(default)]
    pub allowed_hosts: Vec<String>,
    /// Single sign-on with an `OpenID` Connect provider (ADR-0041); none: local accounts only.
    /// Local accounts always keep working (FR-081).
    #[serde(default)]
    pub sso: Option<lp_oidc::SsoConfig>,
    /// Where the workflow state and the audit log are kept (ADR-0044): the data folder (the
    /// default) or a PostgreSQL database. Results, records and packs are always in the
    /// content-addressed store (`lp-cas`): `<cas_dir>/objects`, by default `data_dir/objects`
    /// (ADR-0051).
    #[serde(default)]
    pub store: StoreConfig,
    /// Limits for the anonymous single sign-on routes (ADR-0056 §1); every field has a
    /// default, so the section can be left out.
    #[serde(default)]
    pub rate_limit: crate::limit::RateLimitConfig,
    /// The analysis settings of every analysis this server runs (ADR-0060): the graph size
    /// limits `analysis.max_counted_nodes` and `analysis.is_clone_budget`. Every field has a
    /// default, so the section can be left out.
    #[serde(default)]
    pub analysis: AnalysisConfig,
}

/// The `analysis` section (ADR-0060; `ANALYSIS_SPEC` AN-04, AN-04a). Server-wide: every
/// project's analyses use the same values. A value other than the default is written into the
/// analyzer job, the impact report (`limits`) and the record binding (`record-binding/4`); a
/// change of a value makes the approval of an analysis made before it fail with
/// `409 inputs.changed` (the re-run gives another record hash).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalysisConfig {
    /// The most counted nodes (op, parameter and call-linkage nodes) a graph may have
    /// (default 5,000,000; 1,000 to 100,000,000). A graph over it is refused with
    /// `analysis.too-large`. Raise it only for a server with the memory for larger graphs
    /// (ADR-0059 measured 1.1 to 5 KiB per counted node).
    #[serde(default = "default_max_counted_nodes")]
    pub max_counted_nodes: u64,
    /// The most cloned ops of an instance-sensitive (`is`) graph before the remaining
    /// subtrees fall back to `ci` (AN-04; default 5,000,000; 1,000 to 100,000,000).
    #[serde(default = "default_is_clone_budget")]
    pub is_clone_budget: u64,
}

const fn default_max_counted_nodes() -> u64 {
    lp_evidence::AnalysisLimits::DEFAULT_MAX_COUNTED_NODES
}
const fn default_is_clone_budget() -> u64 {
    lp_evidence::AnalysisLimits::DEFAULT_IS_CLONE_BUDGET
}

impl Default for AnalysisConfig {
    fn default() -> Self {
        Self {
            max_counted_nodes: default_max_counted_nodes(),
            is_clone_budget: default_is_clone_budget(),
        }
    }
}

impl AnalysisConfig {
    /// The settings as the record binding names them.
    pub const fn limits(&self) -> lp_evidence::AnalysisLimits {
        lp_evidence::AnalysisLimits {
            max_counted_nodes: self.max_counted_nodes,
            is_clone_budget: self.is_clone_budget,
        }
    }

    /// Checks the ranges.
    ///
    /// # Errors
    /// A message naming the setting and the range.
    pub fn check(&self) -> Result<(), String> {
        self.limits().check().map_err(|e| e.join("; "))
    }
}

/// The `store` section.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum StoreConfig {
    /// `state.json`, `state.seal` and `audit.log` in the data folder (the default).
    File(FileStoreConfig),
    /// A PostgreSQL database (`DESIGN_NOTES.md` API-21; operator guide
    /// `docs/user-guide/postgresql-store.md`).
    Postgres(PgConfig),
}

impl Default for StoreConfig {
    fn default() -> Self {
        Self::file()
    }
}

impl StoreConfig {
    /// The file store with every default (objects in `data_dir/objects`).
    pub const fn file() -> Self {
        Self::File(FileStoreConfig { cas_dir: None })
    }

    /// The configured object-store folder (`cas_dir`), if any.
    pub fn cas_dir(&self) -> Option<&Path> {
        match self {
            Self::File(f) => f.cas_dir.as_deref(),
            Self::Postgres(p) => p.cas_dir.as_deref(),
        }
    }

    fn cas_dir_mut(&mut self) -> Option<&mut PathBuf> {
        match self {
            Self::File(f) => f.cas_dir.as_mut(),
            Self::Postgres(p) => p.cas_dir.as_mut(),
        }
    }
}

/// `store` with `"kind": "file"` (the default).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileStoreConfig {
    /// Folder of the content-addressed object store (`<cas_dir>/objects`, `<cas_dir>/tmp`),
    /// for example on another disk (ADR-0051). None: the data folder.
    #[serde(default)]
    pub cas_dir: Option<PathBuf>,
}

/// `store` with `"kind": "postgres"`. Connection strings are read from a file or a named
/// environment variable, never written into this file, never logged and never audited.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PgConfig {
    /// File holding the server's connection string (`postgres://user@host:port/db?...`); on
    /// Unix it must not be readable by group or others. One of `url_file`, `url_env`.
    #[serde(default)]
    pub url_file: Option<PathBuf>,
    /// Name of an environment variable holding the server's connection string.
    #[serde(default)]
    pub url_env: Option<String>,
    /// Connection string of the role that owns the schema and runs the migrations (ADR-0010
    /// decision 3: the server's own role then has only `SELECT`/`INSERT` on the audit table).
    /// None: the server's role runs the migrations itself and owns the tables (the trigger
    /// still refuses changes to the audit log; a warning is logged).
    #[serde(default)]
    pub migration_url_file: Option<PathBuf>,
    /// Environment-variable form of `migration_url_file`.
    #[serde(default)]
    pub migration_url_env: Option<String>,
    /// The server's database role, granted its privileges after the migrations (only with a
    /// migration connection). Letters, digits and `_`.
    #[serde(default)]
    pub app_role: Option<String>,
    /// Seconds to wait for a connection (default 10).
    #[serde(default = "default_pg_connect")]
    pub connect_timeout_secs: u64,
    /// Seconds a request waits for another server process's critical section before it is
    /// answered `503 store.unavailable` (default 30).
    #[serde(default = "default_pg_lock")]
    pub lock_timeout_secs: u64,
    /// Folder of the content-addressed object store shared by every server process that uses
    /// this database (ADR-0051, follow-up F-2 of ADR-0044): each process has its own
    /// `data_dir` (job folder, result cache) and all of them read and write objects and the
    /// signed audit checkpoint here. None: the data folder (one process only).
    #[serde(default)]
    pub cas_dir: Option<PathBuf>,
}

const fn default_pg_connect() -> u64 {
    10
}
const fn default_pg_lock() -> u64 {
    30
}

impl PgConfig {
    /// A configuration reading the connection string from `url_file` (tests, tools).
    pub fn with_url_file(path: PathBuf) -> Self {
        Self {
            url_file: Some(path),
            url_env: None,
            migration_url_file: None,
            migration_url_env: None,
            app_role: None,
            connect_timeout_secs: default_pg_connect(),
            lock_timeout_secs: default_pg_lock(),
            cas_dir: None,
        }
    }

    /// Checks the section.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn check(&self) -> Result<(), String> {
        if self.url_file.is_some() == self.url_env.is_some() {
            return Err("store: exactly one of url_file, url_env".to_owned());
        }
        if self.migration_url_file.is_some() && self.migration_url_env.is_some() {
            return Err("store: at most one of migration_url_file, migration_url_env".to_owned());
        }
        for v in [&self.url_env, &self.migration_url_env]
            .into_iter()
            .flatten()
        {
            if v.is_empty() || !v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
                return Err(format!(
                    "store: environment variable name {v:?}: A-Z, 0-9, _"
                ));
            }
        }
        if let Some(r) = &self.app_role {
            let ok = r.len() <= 63
                && r.bytes()
                    .next()
                    .is_some_and(|b| b.is_ascii_lowercase() || b == b'_')
                && r.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
            if !ok {
                return Err(format!(
                    "store.app_role {r:?}: 1 to 63 characters a-z, 0-9, _ (not starting with a digit)"
                ));
            }
            if self.migration_url_file.is_none() && self.migration_url_env.is_none() {
                return Err(
                    "store.app_role needs a migration connection (migration_url_file or migration_url_env)"
                        .to_owned(),
                );
            }
        }
        if !(1..=300).contains(&self.connect_timeout_secs) {
            return Err("store.connect_timeout_secs: 1 to 300".to_owned());
        }
        if !(1..=3600).contains(&self.lock_timeout_secs) {
            return Err("store.lock_timeout_secs: 1 to 3600".to_owned());
        }
        Ok(())
    }
}

/// The `analyzer` section: how lp-server starts `lp-analyzer` for each analysis.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AnalyzerConfig {
    /// The `lp-analyzer` binary; default: `lp-analyzer` next to the `lp-server` binary.
    #[serde(default)]
    pub program: Option<PathBuf>,
    /// Optional command put in front of the analyzer to sandbox it further with operating
    /// system tools, e.g. `["/usr/bin/prlimit", "--as=8589934592", "--"]` or
    /// `["/usr/bin/unshare", "--user", "--net", "--"]` (Linux). The server appends the program
    /// and `run <job folder>`. Empty by default.
    #[serde(default)]
    pub launcher: Vec<String>,
    /// Wall-clock limit per analysis in seconds (default 1800); the process is killed after it.
    #[serde(default = "default_timeout")]
    pub timeout_secs: u64,
    /// Resident-memory limit per analysis in MiB (default 8192, NFR-003); the process is killed
    /// above it. Enforced on Linux; 0 switches the check off.
    #[serde(default = "default_memory")]
    pub memory_mib: u64,
    /// Analyses run at the same time (default 2); further jobs wait in the queue.
    #[serde(default = "default_parallel")]
    pub max_parallel: usize,
    /// Size cap of each analyzer output file in MiB (default 512).
    #[serde(default = "default_output")]
    pub max_output_mib: u64,
    /// The analyzer's in-process operating-system sandbox (`crates/lp-analyzer/DESIGN_NOTES.md`
    /// AZ-09): `required` (default) refuses to start the server, and refuses every job, if a
    /// core layer (Linux: Landlock filesystem rules, seccomp, resource limits) cannot be
    /// enforced; `best-effort` runs analyses in a degraded sandbox and logs the gaps.
    #[serde(default)]
    pub sandbox: SandboxMode,
    /// Size limit in MiB of each project's analysis result cache in
    /// `<data_dir>/cache/<project id>` (ADR-0042; default 2048). Older entries are evicted
    /// before each job; 0 switches the cache off. The re-run at approval never uses it.
    #[serde(default = "default_cache")]
    pub cache_mib: u64,
    /// Lease of an analysis job in seconds (ADR-0056 §3; default 120, 2 to 3600). The process
    /// that runs a job renews it about four times per lease; with the PostgreSQL store another
    /// server process marks a job failed (`job.lease-expired`) when it was not renewed for
    /// longer than this, so the job of a process that died does not stay "queued" or
    /// "running". Keep it well above `store.lock_timeout_secs` and the clock difference
    /// between hosts.
    #[serde(default = "default_job_lease")]
    pub job_lease_secs: u64,
}

/// `analyzer.sandbox`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SandboxMode {
    /// Every core layer must be enforced (the default).
    #[default]
    Required,
    /// Run with what the system supports and report the gaps.
    BestEffort,
}

impl SandboxMode {
    /// The `lp-analyzer --sandbox` value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Required => "required",
            Self::BestEffort => "best-effort",
        }
    }
}

const fn default_timeout() -> u64 {
    1800
}
const fn default_memory() -> u64 {
    8192
}
const fn default_parallel() -> usize {
    2
}
const fn default_output() -> u64 {
    512
}
const fn default_cache() -> u64 {
    2048
}
const fn default_job_lease() -> u64 {
    120
}

impl Default for AnalyzerConfig {
    fn default() -> Self {
        Self {
            program: None,
            launcher: Vec::new(),
            timeout_secs: default_timeout(),
            memory_mib: default_memory(),
            max_parallel: default_parallel(),
            max_output_mib: default_output(),
            sandbox: SandboxMode::Required,
            cache_mib: default_cache(),
            job_lease_secs: default_job_lease(),
        }
    }
}

impl AnalyzerConfig {
    /// Checks the ranges.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn check(&self) -> Result<(), String> {
        if !(1..=86_400).contains(&self.timeout_secs) {
            return Err("analyzer.timeout_secs: 1 to 86400".to_owned());
        }
        if self.memory_mib > 1024 * 1024 {
            return Err("analyzer.memory_mib: at most 1048576 (0 = off)".to_owned());
        }
        if !(1..=64).contains(&self.max_parallel) {
            return Err("analyzer.max_parallel: 1 to 64".to_owned());
        }
        if !(1..=65_536).contains(&self.max_output_mib) {
            return Err("analyzer.max_output_mib: 1 to 65536".to_owned());
        }
        if self.cache_mib > 1024 * 1024 {
            return Err("analyzer.cache_mib: at most 1048576 (0 = off)".to_owned());
        }
        if !(2..=3600).contains(&self.job_lease_secs) {
            return Err("analyzer.job_lease_secs: 2 to 3600".to_owned());
        }
        if self
            .launcher
            .iter()
            .any(|a| a.is_empty() || a.contains('\0'))
        {
            return Err("analyzer.launcher: empty or NUL-containing argument".to_owned());
        }
        Ok(())
    }
}

fn default_bind() -> String {
    crate::DEFAULT_BIND.to_owned()
}

fn default_root_label() -> String {
    "input root".to_owned()
}

impl Config {
    /// Reads and checks a configuration file. Relative paths are taken relative to the file's
    /// folder.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut c: Self =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        // Relative paths become absolute (F-19: `--config server.json` left `data_dir`
        // relative, and the analyzer, started in the job folder, could not find its job).
        let file = std::path::absolute(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let base = file.parent().unwrap_or_else(|| Path::new("/"));
        for p in [&mut c.data_dir, &mut c.input_root, &mut c.signing_key] {
            if p.is_relative() {
                *p = base.join(&*p);
            }
        }
        if let Some(w) = &mut c.web_dist
            && w.is_relative()
        {
            *w = base.join(&*w);
        }
        if let Some(p) = &mut c.analyzer.program
            && p.is_relative()
        {
            *p = base.join(&*p);
        }
        if let Some(p) = &mut c.audit_checkpoint_copy
            && p.is_relative()
        {
            *p = base.join(&*p);
        }
        if let Some(s) = &mut c.sso {
            s.make_absolute(base);
        }
        if let StoreConfig::Postgres(pg) = &mut c.store {
            for p in [&mut pg.url_file, &mut pg.migration_url_file]
                .into_iter()
                .flatten()
            {
                if p.is_relative() {
                    *p = base.join(&*p);
                }
            }
        }
        if let Some(p) = c.store.cas_dir_mut()
            && p.is_relative()
        {
            *p = base.join(&*p);
        }
        c.check()?;
        Ok(c)
    }

    /// The root of the content-addressed object store: `store.cas_dir`, else the data folder
    /// (objects in `<root>/objects`, ADR-0051).
    pub fn cas_root(&self) -> &Path {
        self.store.cas_dir().unwrap_or(&self.data_dir)
    }

    /// The folder of the signed audit checkpoint (`audit.checkpoint`): the data folder; with
    /// the PostgreSQL store and a `store.cas_dir`, that shared folder, so that every server
    /// process of the database writes and checks the same checkpoint (ADR-0051). Writes are
    /// serialised by the store's advisory lock.
    pub fn checkpoint_dir(&self) -> &Path {
        match &self.store {
            StoreConfig::Postgres(p) => p.cas_dir.as_deref().unwrap_or(&self.data_dir),
            StoreConfig::File(_) => &self.data_dir,
        }
    }

    /// The bind address.
    ///
    /// # Errors
    /// The address does not parse.
    pub fn bind_addr(&self) -> Result<SocketAddr, String> {
        self.bind
            .parse()
            .map_err(|e| format!("bind {:?}: {e}", self.bind))
    }

    /// Start-up warnings about the configuration that do not stop the server: how the single
    /// sign-on rate limits see client addresses behind a proxy (ADR-0062,
    /// [`crate::limit::address_warnings`]). Each is one log line.
    pub fn start_warnings(&self) -> Vec<String> {
        self.bind_addr().map_or_else(
            |_| Vec::new(),
            |bind| {
                crate::limit::address_warnings(
                    bind,
                    self.behind_tls,
                    self.sso.is_some(),
                    &self.rate_limit,
                )
            },
        )
    }

    /// The host names the server answers to (lower case, no port): `allowed_hosts`, or the
    /// loopback names and the bind address.
    pub fn host_names(&self) -> Vec<String> {
        let mut v: Vec<String> = if self.allowed_hosts.is_empty() {
            let mut d = vec![
                "localhost".to_owned(),
                "127.0.0.1".to_owned(),
                "::1".to_owned(),
            ];
            if let Ok(a) = self.bind_addr() {
                d.push(a.ip().to_string());
            }
            d
        } else {
            self.allowed_hosts.clone()
        };
        for h in &mut v {
            *h = h
                .trim()
                .trim_start_matches('[')
                .trim_end_matches(']')
                .to_ascii_lowercase();
        }
        v.sort();
        v.dedup();
        v
    }

    /// Checks the secure defaults: a non-loopback bind needs TLS in front.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn check(&self) -> Result<(), String> {
        let addr = self.bind_addr()?;
        if !addr.ip().is_loopback() && !self.behind_tls {
            return Err(format!(
                "bind {addr} is not loopback: put a TLS reverse proxy in front and set \"behind_tls\": true (NFR-024)"
            ));
        }
        if self.input_root_label.trim().is_empty() || self.input_root_label.len() > 120 {
            return Err("input_root_label: 1 to 120 characters".to_owned());
        }
        if let Some(s) = &self.sso {
            s.check(crate::sso::CALLBACK_PATH)?;
        }
        self.rate_limit.check()?;
        if let StoreConfig::Postgres(pg) = &self.store {
            pg.check()?;
        }
        if let Some(cas) = self.store.cas_dir() {
            check_cas_dir(cas, &self.data_dir)?;
        }
        self.analysis.check()?;
        self.analyzer.check()
    }
}

/// `store.cas_dir` must be a plain absolute path that does not overlap the folders the server
/// clears or owns per process (ADR-0051): not the job folder or the cache of the data folder
/// (both are emptied), and the data folder must not lie inside the store's `objects/` or
/// `tmp/` (it would show up as stray files there).
fn check_cas_dir(cas: &Path, data_dir: &Path) -> Result<(), String> {
    use std::path::Component;
    let shown = cas.display();
    if !cas.is_absolute() {
        return Err(format!("store.cas_dir {shown}: must be an absolute path"));
    }
    if cas
        .components()
        .any(|c| matches!(c, Component::ParentDir | Component::CurDir))
    {
        return Err(format!(
            "store.cas_dir {shown}: must not contain . or .. components"
        ));
    }
    for owned in [
        crate::analyzer::SPOOL_DIR,
        crate::analyzer::CACHE_DIR,
        "archive",
    ] {
        if cas.starts_with(data_dir.join(owned)) {
            return Err(format!(
                "store.cas_dir {shown}: must not be inside the data folder's {owned}/ (the server clears or owns it)"
            ));
        }
    }
    for inner in ["objects", "tmp"] {
        if data_dir.starts_with(cas.join(inner)) {
            return Err(format!(
                "store.cas_dir {shown}: data_dir must not be inside the object store's {inner}/ folder"
            ));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cfg(bind: &str, tls: bool) -> Config {
        Config {
            bind: bind.to_owned(),
            data_dir: "d".into(),
            input_root: "i".into(),
            input_root_label: "inputs".to_owned(),
            signing_key: "k".into(),
            web_dist: None,
            behind_tls: tls,
            analyzer: AnalyzerConfig::default(),
            audit_checkpoint_copy: None,
            two_admin_rule: false,
            approver_may_disposition: false,
            clear_drafts_on_sign_out: false,
            rate_limit: crate::limit::RateLimitConfig::default(),
            analysis: AnalysisConfig::default(),
            allowed_hosts: Vec::new(),
            sso: None,
            store: StoreConfig::file(),
        }
    }

    #[test]
    fn analysis_section() {
        let base = r#""data_dir":"d","input_root":"i","signing_key":"k""#;
        let c: Config = serde_json::from_str(&format!("{{{base}}}")).unwrap();
        assert_eq!(c.analysis, AnalysisConfig::default());
        assert!(c.analysis.limits().is_default());
        let c: Config = serde_json::from_str(&format!(
            r#"{{{base},"analysis":{{"max_counted_nodes":6000000}}}}"#
        ))
        .unwrap();
        assert_eq!(c.analysis.max_counted_nodes, 6_000_000);
        assert_eq!(c.analysis.is_clone_budget, 5_000_000);
        assert!(c.check().is_ok());
        // Zero, absurd values and unknown members are refused with the setting's name.
        for (bad, name) in [
            (r#"{"max_counted_nodes":0}"#, "analysis.max_counted_nodes"),
            (
                r#"{"max_counted_nodes":100000001}"#,
                "analysis.max_counted_nodes",
            ),
            (r#"{"is_clone_budget":999}"#, "analysis.is_clone_budget"),
        ] {
            let c: Config =
                serde_json::from_str(&format!(r#"{{{base},"analysis":{bad}}}"#)).unwrap();
            let e = c.check().unwrap_err();
            assert!(e.contains(name) && e.contains("1000 to 100000000"), "{e}");
        }
        for bad in [
            r#"{"max_graph_nodes":6000000}"#,
            r#"{"max_counted_nodes":-1}"#,
            r#"{"max_counted_nodes":"6000000"}"#,
        ] {
            let r: Result<Config, _> =
                serde_json::from_str(&format!(r#"{{{base},"analysis":{bad}}}"#));
            assert!(r.is_err(), "{bad}");
        }
    }

    #[test]
    fn store_section() {
        let c: Config =
            serde_json::from_str(r#"{"data_dir":"d","input_root":"i","signing_key":"k"}"#).unwrap();
        assert_eq!(c.store, StoreConfig::file());
        let c: Config = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","store":{"kind":"file"}}"#,
        )
        .unwrap();
        assert_eq!(c.store, StoreConfig::file());
        assert_eq!(c.cas_root(), Path::new("d"));
        let c: Config = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","store":{"kind":"postgres","url_file":"pg.url","migration_url_env":"LP_PG_OWNER","app_role":"logicproof_app"}}"#,
        )
        .unwrap();
        let StoreConfig::Postgres(pg) = &c.store else {
            panic!("postgres expected");
        };
        assert_eq!(pg.url_file.as_deref(), Some(Path::new("pg.url")));
        assert_eq!(pg.lock_timeout_secs, 30);
        assert!(c.check().is_ok());
        // Unknown fields, a connection string in the file itself, unknown kinds: refused.
        for bad in [
            r#"{"kind":"postgres","url_file":"f","url":"postgres://u:pw@h/db"}"#,
            r#"{"kind":"sqlite"}"#,
            r#"{"kind":"postgres","url_file":"f","colour":1}"#,
        ] {
            let r: Result<Config, _> = serde_json::from_str(&format!(
                r#"{{"data_dir":"d","input_root":"i","signing_key":"k","store":{bad}}}"#
            ));
            assert!(r.is_err(), "{bad}");
        }
        // Checked: exactly one url source, env names, role names, a role needs a migration
        // connection, ranges.
        let mut pg = PgConfig::with_url_file("f".into());
        assert!(pg.check().is_ok());
        pg.url_env = Some("LP_PG".to_owned());
        assert!(pg.check().is_err());
        pg.url_file = None;
        assert!(pg.check().is_ok());
        pg.url_env = Some("LP-PG".to_owned());
        assert!(pg.check().is_err());
        pg.url_env = Some("LP_PG".to_owned());
        pg.app_role = Some("app".to_owned());
        assert!(
            pg.check().is_err(),
            "app_role without a migration connection"
        );
        pg.migration_url_env = Some("LP_PG_OWNER".to_owned());
        assert!(pg.check().is_ok());
        for r in ["App", "1app", "a;drop", "a\"b", ""] {
            pg.app_role = Some(r.to_owned());
            assert!(pg.check().is_err(), "{r}");
        }
        pg.app_role = None;
        pg.lock_timeout_secs = 0;
        assert!(pg.check().is_err());
    }

    /// ADR-0051: `store.cas_dir` for both kinds; checked at start-up.
    #[test]
    fn cas_dir_is_checked() {
        // An absolute path on this system (`/srv/…` is relative on Windows).
        let a = |s: &str| {
            if cfg!(windows) {
                format!("C:{s}")
            } else {
                s.to_owned()
            }
        };
        let c: Config = serde_json::from_str(&format!(
            r#"{{"data_dir":"{}","input_root":"i","signing_key":"k","store":{{"kind":"file","cas_dir":"{}"}}}}"#,
            a("/srv/lp/a"),
            a("/srv/lp/cas")
        ))
        .unwrap();
        assert_eq!(c.cas_root(), Path::new(&a("/srv/lp/cas")));
        assert_eq!(c.checkpoint_dir(), Path::new(&a("/srv/lp/a")), "file store");
        assert!(c.check().is_ok());
        let c: Config = serde_json::from_str(&format!(
            r#"{{"data_dir":"{}","input_root":"i","signing_key":"k","store":{{"kind":"postgres","url_file":"f","cas_dir":"{}"}}}}"#,
            a("/srv/lp/a"),
            a("/srv/lp/cas")
        ))
        .unwrap();
        assert_eq!(c.cas_root(), Path::new(&a("/srv/lp/cas")));
        assert_eq!(c.checkpoint_dir(), Path::new(&a("/srv/lp/cas")), "shared");
        assert!(c.check().is_ok());
        let r: Result<Config, _> = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","store":{"kind":"file","cas":"/x"}}"#,
        );
        assert!(r.is_err(), "unknown field");
        let with = |data: &str, cas: &str| {
            let mut c = cfg("127.0.0.1:8080", false);
            c.data_dir = a(data).into();
            c.store = StoreConfig::File(FileStoreConfig {
                cas_dir: Some(
                    if cas.starts_with('/') {
                        a(cas)
                    } else {
                        cas.to_owned()
                    }
                    .into(),
                ),
            });
            c.check()
        };
        assert!(with("/srv/lp/a", "/srv/lp/a").is_ok(), "same folder");
        assert!(with("/srv/lp/a", "/srv/lp/a/shared").is_ok());
        for (data, cas, want) in [
            ("/srv/lp/a", "cas", "absolute"),
            ("/srv/lp/a", "/srv/lp/../cas", ".."),
            ("/srv/lp/a", "/srv/lp/a/spool/x", "spool/"),
            ("/srv/lp/a", "/srv/lp/a/cache", "cache/"),
            ("/srv/lp/a", "/srv/lp/a/archive/c", "archive/"),
            ("/srv/lp/cas/objects/a", "/srv/lp/cas", "objects/"),
            ("/srv/lp/cas/tmp", "/srv/lp/cas", "tmp/"),
        ] {
            let e = with(data, cas).unwrap_err();
            assert!(
                e.starts_with("store.cas_dir") && e.contains(want),
                "{cas}: {e}"
            );
        }
    }

    #[test]
    fn non_loopback_needs_tls() {
        assert!(cfg("127.0.0.1:8080", false).check().is_ok());
        assert!(cfg("[::1]:8080", false).check().is_ok());
        assert!(cfg("0.0.0.0:8080", false).check().is_err());
        assert!(cfg("0.0.0.0:8080", true).check().is_ok());
        assert!(cfg("nonsense", false).check().is_err());
    }

    #[test]
    fn unknown_fields_are_refused() {
        let r: Result<Config, _> = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","telemetry":true}"#,
        );
        assert!(r.is_err());
        let c: Config =
            serde_json::from_str(r#"{"data_dir":"d","input_root":"i","signing_key":"k"}"#).unwrap();
        assert_eq!(c.bind, crate::DEFAULT_BIND);
        assert!(!c.behind_tls);
        assert_eq!(c.analyzer, AnalyzerConfig::default());
        assert_eq!(c.analyzer.sandbox, SandboxMode::Required);
        let c: Config = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","analyzer":{"sandbox":"best-effort"}}"#,
        )
        .unwrap();
        assert_eq!(c.analyzer.sandbox, SandboxMode::BestEffort);
        let r: Result<Config, _> = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","analyzer":{"sandbox":"off"}}"#,
        );
        assert!(r.is_err());
        let r: Result<Config, _> = serde_json::from_str(
            r#"{"data_dir":"d","input_root":"i","signing_key":"k","analyzer":{"network":true}}"#,
        );
        assert!(r.is_err());
    }

    #[test]
    fn analyzer_limits_are_checked() {
        let mut c = cfg("127.0.0.1:8080", false);
        c.analyzer.timeout_secs = 0;
        assert!(c.check().is_err());
        let mut c = cfg("127.0.0.1:8080", false);
        c.analyzer.max_parallel = 0;
        assert!(c.check().is_err());
        let mut c = cfg("127.0.0.1:8080", false);
        c.analyzer.launcher = vec![String::new()];
        assert!(c.check().is_err());
    }
}
