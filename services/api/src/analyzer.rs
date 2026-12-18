//! Runs a change analysis in a separate `lp-analyzer` process (ADR-0006, NFR-022; ADR-0027
//! condition 4; `services/api/DESIGN_NOTES.md` API-14, `crates/lp-analyzer/DESIGN_NOTES.md`).
//!
//! For each analysis the server:
//!
//! 1. creates `<data_dir>/spool/<job id>/` and copies the two input folders (`lp_spool::capture`,
//!    which lists and copies bytes but parses nothing) and the register, hints and
//!    vendor-compare list into its content-addressed `blobs/`, then writes `job.json`;
//! 2. starts `lp-analyzer run <job folder>` (optionally behind an admin-configured launcher
//!    such as `prlimit`, `unshare` or `systemd-run`) with an **empty environment**, standard
//!    input and output closed, standard error to a file in the job folder, the job folder as
//!    working directory; every handle the server holds (listening socket, audit log, state)
//!    is opened close-on-exec by the Rust standard library, so none is inherited; the signing
//!    key is only in the server's memory;
//!    The analyzer confines itself before it reads the job (`--sandbox`, Linux: Landlock,
//!    seccomp, resource limits; Windows: Job Object, privileges, low integrity, never reported
//!    as enforced; `crates/lp-analyzer/DESIGN_NOTES.md` AZ-09); the server checks the sandbox
//!    once at start-up (`lp-analyzer sandbox-status`) and in every job summary, and stores
//!    both with the analysis (`DESIGN_NOTES.md` API-15);
//! 3. waits with a **wall-clock limit** and, on Linux, a **memory limit** on the resident set
//!    read from `/proc/<pid>/status`; over either limit the process is killed;
//! 4. reads `out/` through `lp_spool::output::read_output` (size cap, canonical form, job
//!    hash, binding and result cross-checked against what the server captured), and maps
//!    every other ending (signal, unexpected exit code, missing or broken output) to a
//!    structured error;
//! 5. deletes the job folder (it holds copies of customer files) whatever happened.
//!
//! The server itself never parses an input file any more: `lp-server` does not link
//! `lp-intake`, the parsers or the analysis crates.
//!
//! A release uses the same process for its LAD/FBD drawings ([`Analyzer::render`], ADR-0047):
//! a drawing job holds the final version's files exactly as the release checked them against
//! the signed record, `lp-analyzer render` draws them in the same sandbox and under the same
//! limits, and `lp_spool::render::read_drawings` checks the output (every drawing through an
//! SVG allow-list) before anything goes into the pack.

use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use lp_evidence::Binding;
use lp_spool::output::{OutputError, Produced, SandboxReport, read_output};

use crate::config::SandboxMode;
use lp_spool::{BLOBS_DIR, CaptureError, JOB_FILE, Job, Limits};

/// Name of the spool folder in the data folder.
pub const SPOOL_DIR: &str = "spool";

/// Name of the folder in the data folder that holds one result cache per project (ADR-0042).
pub const CACHE_DIR: &str = "cache";

/// File in a job folder that receives the analyzer's standard error.
const STDERR_FILE: &str = "analyzer.stderr";

/// The analyzer program and its limits, resolved from the configuration.
#[derive(Debug, Clone)]
pub struct Analyzer {
    /// The `lp-analyzer` binary.
    pub program: PathBuf,
    /// Optional launcher argv put in front of the program (admin-configured OS sandbox).
    pub launcher: Vec<String>,
    /// Wall-clock limit per job.
    pub timeout: Duration,
    /// Resident-memory limit per job in bytes (enforced on Linux).
    pub memory_bytes: Option<u64>,
    /// Size cap of each output file.
    pub max_output_bytes: u64,
    /// The spool folder.
    pub spool: PathBuf,
    /// The analyzer's in-process sandbox mode.
    pub sandbox: SandboxMode,
    /// The per-project result caches (ADR-0042): the folder holding them and the size limit
    /// of each in MiB; `None`: no cache.
    pub cache: Option<(PathBuf, u64)>,
}

/// What an analysis reads: folders opened below the input root (descriptors on Unix, so the
/// capture never re-resolves a path, M8 review F-06), file bytes already read.
#[derive(Debug, Clone)]
pub struct Request {
    /// Old folder.
    pub old: lp_spool::InputDir,
    /// New folder.
    pub new: lp_spool::InputDir,
    /// Register file bytes.
    pub register: Vec<u8>,
    /// Hints file bytes, if any.
    pub hints: Option<Vec<u8>>,
    /// Vendor-compare list bytes and who typed it (the author's id), if any.
    pub vendor_compare: Option<(Vec<u8>, String)>,
    /// The project whose result cache the job may use (ADR-0042); `None` computes afresh
    /// (the re-run at approval, FR-054).
    pub cache_project: Option<String>,
    /// The graph size settings (`analysis` section of the configuration, ADR-0060); the
    /// defaults are not written into the job.
    pub limits: lp_evidence::AnalysisLimits,
}

/// A function the analysis did not find "not affected" (for the dashboard).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Flagged {
    /// Function id.
    pub id: String,
    /// Function name.
    pub name: String,
    /// `affected` or `unknown`.
    pub verdict: String,
}

/// A finished analysis, checked.
#[derive(Debug, Clone)]
pub struct Output {
    /// Canonical JSON of the result document (as `logicproof impact --json --revalidation`,
    /// plus `--vendor-compare` when a list was given).
    pub result: Vec<u8>,
    /// Everything a record binds; `binding.record_hash()` is what an approval binds (FR-054).
    pub binding: Binding,
    /// Verdict counts: affected, not affected, unknown.
    pub counts: (u32, u32, u32),
    /// Calls of unknown code that limit verdicts.
    pub unresolved_calls: u32,
    /// Functions flagged affected or unknown, in report order.
    pub flagged: Vec<Flagged>,
    /// The sandbox the analyzer ran in.
    pub sandbox: SandboxReport,
}

/// Why an analysis did not give a result. [`AnalysisError::code`] is stable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisError {
    /// The analyzer refused the job (an input error such as `input.register-invalid`, a
    /// graph over `analysis.max_counted_nodes` (`analysis.too-large`, ADR-0060), or `job.*` /
    /// `analysis.internal`).
    Refused {
        /// Code from `lp_spool::output::REFUSAL_CODES`.
        code: String,
        /// Detail (cleaned).
        detail: String,
    },
    /// An input folder is over the intake ceilings.
    TooLarge(String),
    /// Over the wall-clock limit; killed.
    Timeout(u64),
    /// Over the memory limit; killed.
    Memory(u64),
    /// Ended by a signal, an unexpected exit code, or without output.
    Crashed(String),
    /// An output file over the size cap.
    OutputTooLarge(String),
    /// The output is malformed or does not match the job.
    OutputInvalid(String),
    /// The job could not be prepared or the analyzer not started.
    Internal(String),
}

impl AnalysisError {
    /// Stable code.
    pub fn code(&self) -> &str {
        match self {
            Self::Refused { code, .. } => code,
            Self::TooLarge(_) => "input.too-large",
            Self::Timeout(_) => "analysis.timeout",
            Self::Memory(_) => "analysis.memory",
            Self::Crashed(_) => "analysis.crashed",
            Self::OutputTooLarge(_) => "analysis.output-too-large",
            Self::OutputInvalid(_) => "analysis.output-invalid",
            Self::Internal(_) => "analysis.internal",
        }
    }

    /// English detail (no host paths).
    pub fn detail(&self) -> String {
        match self {
            Self::Refused { detail, .. } => detail.clone(),
            Self::TooLarge(m) => format!("an input folder is too large to analyse: {m}"),
            Self::Timeout(s) => {
                format!("the analysis took longer than {s} s and was stopped")
            }
            Self::Memory(mib) => {
                format!("the analysis used more than {mib} MiB of memory and was stopped")
            }
            Self::Crashed(m) => format!("the analysis process ended abnormally ({m})"),
            Self::OutputTooLarge(m) => format!("the analysis output is too large ({m})"),
            Self::OutputInvalid(m) => format!("the analysis output was refused ({m})"),
            Self::Internal(m) => m.clone(),
        }
    }

    /// The error is the caller's input, not the server's: an input error, or a project too
    /// large for the configured graph size limit (`analysis.too-large`, ADR-0060).
    pub fn is_input(&self) -> bool {
        self.code().starts_with("input.") || self.code() == "analysis.too-large"
    }
}

fn internal(e: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Internal(e.to_string())
}

/// The stored form of a sandbox report (Q-AZ-5): layer names and states, the gaps with their
/// reasons, kernel and Landlock ABI. The long layer descriptions stay in the job summary.
pub fn sandbox_state(r: &SandboxReport) -> lp_api_types::SandboxState {
    lp_api_types::SandboxState {
        platform: r.platform.clone(),
        mode: r.mode.clone(),
        enforced: r.enforced,
        layers: r
            .layers
            .iter()
            .map(|l| lp_api_types::SandboxLayerState {
                name: l.name.clone(),
                state: l.state.clone(),
            })
            .collect(),
        gaps: r.gaps(),
        kernel: r.kernel.clone(),
        landlock_abi: r.landlock_abi,
    }
}

/// Resident set size of a process in bytes (Linux; `None` elsewhere or when unreadable).
fn resident_bytes(pid: u32) -> Option<u64> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = status.lines().find(|l| l.starts_with("VmRSS:"))?;
    let kib: u64 = line
        .trim_start_matches("VmRSS:")
        .trim()
        .trim_end_matches("kB")
        .trim()
        .parse()
        .ok()?;
    kib.checked_mul(1024)
}

#[allow(clippy::print_stderr, reason = "server log (stderr), as main.rs")]
fn log(msg: &str) {
    eprintln!("lp-server: {msg}");
}

/// Output files an analyzer may write (`result`, `binding`, `summary`, or `error`).
const OUTPUT_FILES: u64 = 4;

/// Entries the analyzer may create in `out.tmp/` and `out/` together (files and folders).
const MAX_OUTPUT_ENTRIES: u64 = 16;

/// Disk space a file takes: its allocated blocks or its length, whichever is larger (M8
/// re-check N-02: `fallocate(FALLOC_FL_KEEP_SIZE)` allocates blocks without growing the
/// length, so the length alone undercounts).
fn disk_bytes(m: &std::fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt as _;
        m.len().max(m.blocks().saturating_mul(512))
    }
    #[cfg(not(unix))]
    {
        m.len()
    }
}

/// Entries and bytes below `<job>/out.tmp` and `<job>/out` (links not followed), plus the
/// bytes of the analyzer's standard-error file, or `None` when the walk itself goes over
/// [`MAX_OUTPUT_ENTRIES`] (F-01: `RLIMIT_FSIZE` caps one file, not how many a compromised
/// analyzer writes to fill the disk that holds the audit log). Bytes are allocated space, not
/// lengths ([`disk_bytes`]).
fn output_usage(job_dir: &Path) -> Option<(u64, u64)> {
    let mut stack = vec![
        job_dir.join(lp_spool::OUT_TMP_DIR),
        job_dir.join(lp_spool::OUT_DIR),
    ];
    let (mut n, mut bytes) = (0_u64, 0_u64);
    if let Ok(m) = std::fs::symlink_metadata(job_dir.join(STDERR_FILE)) {
        bytes = disk_bytes(&m);
    }
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in rd.flatten() {
            n += 1;
            if n > MAX_OUTPUT_ENTRIES {
                return None;
            }
            if let Ok(m) = std::fs::symlink_metadata(e.path()) {
                if m.is_dir() {
                    stack.push(e.path());
                } else {
                    bytes = bytes.saturating_add(disk_bytes(&m));
                }
            }
        }
    }
    Some((n, bytes))
}

/// Kills the child's process group (Unix); the child is its group leader.
fn kill_group(child: &std::process::Child) {
    #[cfg(unix)]
    {
        let _ = rustix::process::kill_process_group(
            rustix::process::Pid::from_child(child),
            rustix::process::Signal::KILL,
        );
    }
    #[cfg(not(unix))]
    {
        let _ = child;
    }
}

/// Removes a job folder tree: iterative and descriptor-based, so a deep or long-named tree
/// is removed too (M8 re-check N-03). A failure is logged; the folder name is never reused.
fn remove(dir: &Path) {
    if let Err(e) = lp_spool::remove_tree(dir) {
        log(&format!(
            "could not remove job folder {}: {e}",
            dir.display()
        ));
    }
}

/// The first bytes of the analyzer's standard error, made printable (for the server log).
fn stderr_excerpt(job_dir: &Path) -> String {
    let mut b = Vec::new();
    if let Ok(f) = std::fs::File::open(job_dir.join(STDERR_FILE)) {
        let _ = f.take(2048).read_to_end(&mut b);
    }
    String::from_utf8_lossy(&b)
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect::<String>()
        .trim()
        .to_owned()
}

impl Analyzer {
    /// Removes job folders left by a previous run (a crash or a stop during a job). Called once
    /// at start-up.
    ///
    /// # Errors
    /// The spool folder cannot be created.
    pub fn reset_spool(&self) -> Result<(), String> {
        if let Ok(rd) = std::fs::read_dir(&self.spool) {
            for e in rd.flatten() {
                let p = e.path();
                // Links and files are removed, never followed; folders as a whole tree.
                remove(&p);
            }
        }
        crate::store::create_private_dir(&self.spool)
            .map_err(|e| format!("{}: {e}", self.spool.display()))
    }

    /// Runs `lp-analyzer sandbox-status --sandbox <mode>` (without the launcher) and answers
    /// the report. In `required` mode a sandbox that cannot be enforced is an error, so the
    /// server does not start; in `best-effort` mode the caller logs the gaps.
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn check_sandbox(&self) -> Result<SandboxReport, String> {
        let out = Command::new(&self.program)
            .args(["sandbox-status", "--sandbox", self.sandbox.as_str()])
            .env_clear()
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("analyzer {}: {e}", self.program.display()))?;
        let report: SandboxReport = serde_json::from_slice(out.stdout.trim_ascii_end())
            .map_err(|e| format!("analyzer sandbox-status: unreadable report: {e}"))?;
        lp_spool::output::check_sandbox_report(&report)
            .map_err(|e| format!("analyzer sandbox-status: {e}"))?;
        match (self.sandbox, out.status.code(), report.enforced) {
            (_, Some(0), true) | (SandboxMode::BestEffort, Some(0), false) => Ok(report),
            (SandboxMode::Required, Some(3), false) => Err(format!(
                "the analyzer sandbox is required (analyzer.sandbox) but not available on this \
                 system: {}. {}",
                report.gaps().join("; "),
                if report.platform == "windows" {
                    "On Windows the analyzer has Job Object limits and low integrity only (no \
                     network or read confinement); set analyzer.sandbox to \"best-effort\" to \
                     accept that explicitly"
                } else {
                    "Enable Landlock in the kernel, or set analyzer.sandbox to \"best-effort\" to \
                     run analyses in a degraded sandbox"
                }
            )),
            (_, code, _) => Err(format!(
                "analyzer sandbox-status: unexpected answer (exit {code:?}, enforced {})",
                report.enforced
            )),
        }
    }

    /// Checks that the program is an `lp-analyzer` of this version (`--version`).
    ///
    /// # Errors
    /// A message naming the problem.
    pub fn check_program(&self) -> Result<(), String> {
        let out = Command::new(&self.program)
            .arg("--version")
            .env_clear()
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .map_err(|e| format!("analyzer {}: {e}", self.program.display()))?;
        let want = format!("lp-analyzer {}", env!("CARGO_PKG_VERSION"));
        let got = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if out.status.success() && got == want {
            Ok(())
        } else {
            Err(format!(
                "analyzer {}: expected {want:?}, got {got:?}",
                self.program.display()
            ))
        }
    }

    /// Runs one analysis (blocking; call it off the async runtime). The job folder is deleted
    /// before this returns.
    ///
    /// # Errors
    /// See [`AnalysisError`].
    pub fn run(&self, job_id: &str, req: &Request) -> Result<Output, AnalysisError> {
        let dir = self.spool.join(job_id);
        let r = self.run_in(&dir, req);
        remove(&dir);
        r
    }

    fn prepare(dir: &Path, req: &Request) -> Result<(Job, String), AnalysisError> {
        let blobs = dir.join(BLOBS_DIR);
        crate::store::create_private_dir(&blobs).map_err(internal)?;
        let cap = |e: CaptureError| match e {
            CaptureError::TooLarge(m) => AnalysisError::TooLarge(m),
            CaptureError::Io(m) => AnalysisError::Internal(m),
        };
        let blob = |b: &[u8]| lp_spool::write_blob(&blobs, b).map_err(cap);
        // ADR-0060: settings other than the defaults go into the job (schema 2).
        let limits = lp_spool::JobLimits::of(req.limits);
        let job = Job {
            schema: Job::schema_for(limits).to_owned(),
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            old: lp_spool::capture_dir(&req.old, &blobs, &Limits::DEFAULT).map_err(cap)?,
            new: lp_spool::capture_dir(&req.new, &blobs, &Limits::DEFAULT).map_err(cap)?,
            register: blob(&req.register)?,
            hints: req.hints.as_deref().map(blob).transpose()?,
            vendor_compare: req
                .vendor_compare
                .as_ref()
                .map(|(b, by)| {
                    Ok::<_, AnalysisError>(lp_spool::job::VendorCompareInput {
                        list: blob(b)?,
                        typed_by: by.clone(),
                    })
                })
                .transpose()?,
            limits,
        };
        let bytes = job.to_bytes().map_err(|e| AnalysisError::TooLarge(e.0))?;
        let tmp = dir.join("job.json.tmp");
        std::fs::write(&tmp, &bytes).map_err(internal)?;
        std::fs::rename(&tmp, dir.join(JOB_FILE)).map_err(internal)?;
        Ok((job, lp_canon::sha256(&bytes).to_hex()))
    }

    fn command(
        &self,
        dir: &Path,
        sub: &str,
        cache_project: Option<&str>,
    ) -> Result<Command, AnalysisError> {
        let mut cmd = match self.launcher.split_first() {
            Some((first, rest)) => {
                let mut c = Command::new(first);
                c.args(rest).arg(&self.program);
                c
            }
            None => Command::new(&self.program),
        };
        let stderr = crate::store::private_file()
            .write(true)
            .create_new(true)
            .open(dir.join(STDERR_FILE))
            .map_err(internal)?;
        cmd.arg(sub)
            .arg(dir)
            .args(["--sandbox", self.sandbox.as_str()])
            .arg("--max-output-mib")
            .arg((self.max_output_bytes / (1024 * 1024)).max(1).to_string())
            // CPU time cannot exceed the wall clock of a single-threaded analyzer, so this
            // never ends a job before the timeout does; it bounds a process that outlives a
            // stopped server (Linux RLIMIT_CPU, Windows Job Object).
            .arg("--max-cpu-secs")
            .arg(self.timeout.as_secs().max(1).to_string());
        if let Some(m) = self.memory_bytes {
            cmd.arg("--max-memory-mib")
                .arg((m / (1024 * 1024)).max(1).to_string());
        }
        if let (Some(folder), Some((_, mib))) = (
            cache_project.and_then(|p| self.cache_folder(p)),
            &self.cache,
        ) {
            cmd.arg("--cache")
                .arg(folder)
                .arg("--cache-max-mib")
                .arg(mib.to_string());
        }
        cmd.current_dir(dir)
            .env_clear()
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(stderr);
        Ok(cmd)
    }

    /// The result cache folder of a project (ADR-0042): `<cache>/<project id>` for ids of
    /// letters, digits, `-` and `_` (the server's ids are `P-0001`); none for other ids or
    /// when the cache is off.
    pub fn cache_folder(&self, p: &str) -> Option<PathBuf> {
        let (root, _) = self.cache.as_ref()?;
        let plain = !p.is_empty()
            && p.len() <= 64
            && p.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
        plain.then(|| root.join(p))
    }

    /// Starts the process and waits under the limits. On Unix the process (and a launcher's
    /// children) run in their own process group, and every ending kills the whole group
    /// (M8 review F-13), so a launcher that does not exec in place cannot leave the analyzer
    /// running past a limit.
    fn supervise(&self, mut cmd: Command, dir: &Path) -> Result<ExitStatus, AnalysisError> {
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt as _;
            cmd.process_group(0);
        }
        let mut child = cmd
            .spawn()
            .map_err(|e| AnalysisError::Internal(format!("cannot start lp-analyzer: {e}")))?;
        let start = Instant::now();
        let mut pause = Duration::from_millis(2);
        let max_out = self.max_output_bytes.saturating_mul(OUTPUT_FILES);
        loop {
            if let Some(st) = child.try_wait().map_err(internal)? {
                // The leader is gone; anything left in its group is killed too. A process
                // group id is not reused while any member lives, so this cannot hit others.
                kill_group(&child);
                return Ok(st);
            }
            let over_time = start.elapsed() > self.timeout;
            let over_memory = self
                .memory_bytes
                .is_some_and(|limit| resident_bytes(child.id()).is_some_and(|rss| rss > limit));
            let over_output =
                output_usage(dir).is_none_or(|(n, b)| n > MAX_OUTPUT_ENTRIES || b > max_out);
            if over_time || over_memory || over_output {
                kill_group(&child);
                let _ = child.kill();
                let _ = child.wait();
                return Err(if over_time {
                    AnalysisError::Timeout(self.timeout.as_secs())
                } else if over_memory {
                    AnalysisError::Memory(self.memory_bytes.unwrap_or(0) / (1024 * 1024))
                } else {
                    AnalysisError::OutputTooLarge(format!(
                        "more than {MAX_OUTPUT_ENTRIES} entries or {} MiB written",
                        max_out / (1024 * 1024)
                    ))
                });
            }
            std::thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(50));
        }
    }

    /// A job's sandbox report against the configured mode: in `required` mode a degraded
    /// sandbox is refused (the analyzer should have refused the job itself); in `best-effort`
    /// mode it is logged.
    ///
    /// # Errors
    /// [`AnalysisError::OutputInvalid`] for a degraded sandbox in `required` mode.
    pub fn check_job_sandbox(&self, report: &SandboxReport) -> Result<(), AnalysisError> {
        if report.enforced {
            return Ok(());
        }
        match self.sandbox {
            SandboxMode::Required => Err(AnalysisError::OutputInvalid(
                "the analyzer ran without the required sandbox".to_owned(),
            )),
            SandboxMode::BestEffort => {
                log(&format!(
                    "analysis ran in a DEGRADED sandbox (analyzer.sandbox = best-effort): {}",
                    report.gaps().join("; ")
                ));
                Ok(())
            }
        }
    }

    fn run_in(&self, dir: &Path, req: &Request) -> Result<Output, AnalysisError> {
        if std::fs::symlink_metadata(dir).is_ok() {
            return Err(internal("job folder exists already"));
        }
        let (job, job_sha256) = Self::prepare(dir, req)?;
        let status =
            self.supervise(self.command(dir, "run", req.cache_project.as_deref())?, dir)?;
        let produced = read_output(dir, &job, &job_sha256, self.max_output_bytes);
        match (status.code(), produced) {
            (Some(lp_spool::EXIT_DONE), Ok(Produced::Done(d))) => {
                let s = d.summary;
                self.check_job_sandbox(&s.sandbox)?;
                Ok(Output {
                    result: d.result,
                    binding: d.binding,
                    counts: (s.affected, s.not_affected, s.unknown),
                    unresolved_calls: s.unresolved_calls,
                    flagged: s
                        .flagged
                        .into_iter()
                        .map(|f| Flagged {
                            id: f.id,
                            name: f.name,
                            verdict: f.verdict,
                        })
                        .collect(),
                    sandbox: s.sandbox,
                })
            }
            (Some(lp_spool::EXIT_REFUSED), Ok(Produced::Refused { code, detail })) => {
                Err(AnalysisError::Refused { code, detail })
            }
            (Some(0 | 3), Err(OutputError::TooLarge(m))) => Err(AnalysisError::OutputTooLarge(m)),
            (Some(0 | 3), Err(e @ (OutputError::Invalid(_) | OutputError::Missing(_)))) => {
                Err(AnalysisError::OutputInvalid(e.to_string()))
            }
            (Some(0 | 3), Ok(_)) => Err(AnalysisError::OutputInvalid(
                "the exit code does not match the output".to_owned(),
            )),
            (code, _) => {
                let how = code.map_or_else(
                    || "ended by a signal".to_owned(),
                    |c| format!("exit code {c}"),
                );
                // The analyzer's standard error goes to the server log only, never to the client.
                let err = stderr_excerpt(dir);
                if !err.is_empty() {
                    log(&format!("lp-analyzer {how}; standard error: {err}"));
                }
                Err(AnalysisError::Crashed(how))
            }
        }
    }
}

/// The files of a version to draw: (path in the version, bytes), as checked by the caller.
pub type VersionFiles = [(String, Vec<u8>)];

impl Analyzer {
    /// Draws the LAD/FBD networks of one program version for a release pack (blocking; call
    /// it off the async runtime, holding an analyzer slot). `files` are the files of the
    /// version as the caller checked them against the signed record; `hints` the hints file
    /// the analysis used. The job folder is deleted before this returns.
    ///
    /// The drawings are those `logicproof pack` draws for the same files, hints and language
    /// (same `lp-render`, same order and names).
    ///
    /// # Errors
    /// See [`AnalysisError`]; `OutputInvalid` also when the analyzer read a file the job did
    /// not give it, or did not read every file it was given.
    pub fn render(
        &self,
        job_id: &str,
        files: &VersionFiles,
        hints: Option<&[u8]>,
        lang: &str,
    ) -> Result<lp_spool::render::Drawings, AnalysisError> {
        let dir = self.spool.join(job_id);
        let r = self.render_in(&dir, files, hints, lang);
        remove(&dir);
        r
    }

    fn render_in(
        &self,
        dir: &Path,
        files: &VersionFiles,
        hints: Option<&[u8]>,
        lang: &str,
    ) -> Result<lp_spool::render::Drawings, AnalysisError> {
        use lp_spool::render::{ProducedDrawings, RENDER_JOB_SCHEMA, RenderJob, read_drawings};
        if std::fs::symlink_metadata(dir).is_ok() {
            return Err(internal("job folder exists already"));
        }
        let blobs = dir.join(BLOBS_DIR);
        crate::store::create_private_dir(&blobs).map_err(internal)?;
        let blob = |b: &[u8]| {
            lp_spool::write_blob(&blobs, b).map_err(|e| match e {
                CaptureError::TooLarge(m) => AnalysisError::TooLarge(m),
                CaptureError::Io(m) => AnalysisError::Internal(m),
            })
        };
        let mut listed = Vec::new();
        for (path, bytes) in files {
            let len = u64::try_from(bytes.len()).map_err(internal)?;
            listed.push((path.clone(), blob(bytes)?, len));
        }
        let job = RenderJob {
            schema: RENDER_JOB_SCHEMA.to_owned(),
            tool_version: env!("CARGO_PKG_VERSION").to_owned(),
            version: lp_spool::render::tree_of_files(&listed)
                .map_err(|e| AnalysisError::Internal(e.0))?,
            hints: hints.map(blob).transpose()?,
            lang: lang.to_owned(),
        };
        let bytes = job.to_bytes().map_err(|e| AnalysisError::TooLarge(e.0))?;
        let job_sha256 = lp_canon::sha256(&bytes).to_hex();
        let tmp = dir.join("job.json.tmp");
        std::fs::write(&tmp, &bytes).map_err(internal)?;
        std::fs::rename(&tmp, dir.join(JOB_FILE)).map_err(internal)?;
        let status = self.supervise(self.command(dir, "render", None)?, dir)?;
        let produced = read_drawings(dir, &job, &job_sha256, self.max_output_bytes);
        match (status.code(), produced) {
            (Some(lp_spool::EXIT_DONE), Ok(ProducedDrawings::Done(d))) => {
                self.check_job_sandbox(&d.sandbox)?;
                let mut given: Vec<(String, String)> = job
                    .version
                    .files()
                    .into_iter()
                    .map(|(p, h)| (p, h.to_owned()))
                    .collect();
                given.sort();
                let read: Vec<(String, String)> = d
                    .files
                    .iter()
                    .map(|f| (f.path.clone(), f.sha256.clone()))
                    .collect();
                if read != given {
                    return Err(AnalysisError::OutputInvalid(
                        "the drawing job did not read exactly the files of the final version"
                            .to_owned(),
                    ));
                }
                Ok(*d)
            }
            (Some(lp_spool::EXIT_REFUSED), Ok(ProducedDrawings::Refused { code, detail })) => {
                Err(AnalysisError::Refused { code, detail })
            }
            (Some(0 | 3), Err(OutputError::TooLarge(m))) => Err(AnalysisError::OutputTooLarge(m)),
            (Some(0 | 3), Err(e @ (OutputError::Invalid(_) | OutputError::Missing(_)))) => {
                Err(AnalysisError::OutputInvalid(e.to_string()))
            }
            (Some(0 | 3), Ok(_)) => Err(AnalysisError::OutputInvalid(
                "the exit code does not match the output".to_owned(),
            )),
            (code, _) => {
                let how = code.map_or_else(
                    || "ended by a signal".to_owned(),
                    |c| format!("exit code {c}"),
                );
                let err = stderr_excerpt(dir);
                if !err.is_empty() {
                    log(&format!("lp-analyzer render {how}; standard error: {err}"));
                }
                Err(AnalysisError::Crashed(how))
            }
        }
    }
}
