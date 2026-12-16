//! `lp-analyzer`: the analysis worker (ADR-0006, NFR-022; `DESIGN_NOTES.md` AZ-xx).
//!
//! `lp-server` never parses customer files. For each change analysis it captures the two input
//! folders and the register, hints and vendor-compare list into a job folder (`lp-spool`) and
//! starts `lp-analyzer run <job folder>` as a separate process with an empty environment, no
//! inherited handles, a wall-clock and a memory limit. This crate is that process:
//!
//! 1. reads `job.json` (size cap, canonical, strict) and refuses another tool version;
//! 2. reads every input through [`SpoolSource`] (blobs re-hashed, names never turned into
//!    paths), so the folder walk sees exactly what `lp_intake::FsSource` saw in the server;
//! 3. runs the shared pipeline (`lp-pipeline`: intake, diff, reconciliation, impact, the
//!    safety rule checks, revalidation scope, record binding) with the options of `logicproof
//!    impact --json --revalidation --rules` and `logicproof record --rules` (ADR-0038: every
//!    analysis runs the rule checks, with the hints file's `external_access` when the job has
//!    a hints file; the record binding is then `record-binding/3`);
//! 4. writes `out/result.json`, `out/binding.json` and `out/summary.json` (or `out/error.json`)
//!    through `out.tmp/` and one rename.
//!
//! Before step 1 it confines itself with the operating system's sandbox ([`sandbox`], AZ-09):
//! on Linux Landlock (read only the job folder, write only `out.tmp/`, no TCP), a seccomp
//! filter (no sockets, no new processes, no `ptrace`) and resource limits. In `required` mode
//! (the default) a job is refused with `sandbox.unavailable` if a core layer cannot be
//! enforced; in `best-effort` mode it runs and `summary.json` reports the gaps.
//!
//! The result bytes are those of `logicproof impact --json --revalidation --rules
//! [--vendor-compare]` for the same inputs (without the trailing newline), and the binding is
//! the one `logicproof record --rules` builds. The crate opens no socket, reads no key, no clock and no environment, and
//! touches no file outside the job folder.
// `deny`, not `forbid`: `sandbox::windows` (Windows targets only) is the one module that may
// call windows-sys (ADR-0029 decision 2). Every other module refuses `unsafe`.
#![deny(unsafe_code)]

pub mod sandbox;
pub mod source;

use std::io::Read as _;
use std::path::Path;

use lp_impact::Verdict;
use lp_impact::reconcile::VendorCompare;
use lp_safety::{Hints, Register};
use lp_spool::job::MAX_JOB_BYTES;
use lp_spool::output::{
    Flagged, REFUSAL_SCHEMA, Refusal, SUMMARY_SCHEMA, SandboxReport, Summary, canonical,
};
use lp_spool::{
    BINDING_FILE, BLOBS_DIR, ERROR_FILE, JOB_FILE, Job, OUT_TMP_DIR, RESULT_FILE, SUMMARY_FILE,
};

pub use source::SpoolSource;

/// Maximum size of the register, hints or vendor-compare blob (as the server's input cap).
pub const MAX_SIDE_FILE: u64 = 4 * 1024 * 1024;

/// Why a job could not be analysed: a stable code (`lp_spool::output::REFUSAL_CODES`) and a
/// detail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refused {
    /// Stable code.
    pub code: &'static str,
    /// Detail.
    pub detail: String,
}

fn refused(code: &'static str, detail: impl Into<String>) -> Refused {
    Refused {
        code,
        detail: detail.into(),
    }
}

/// The outputs of a finished job, as written to `out/`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Finished {
    /// `result.json`.
    pub result: Vec<u8>,
    /// `binding.json`.
    pub binding: Vec<u8>,
    /// `summary.json`.
    pub summary: Vec<u8>,
}

fn read_regular(path: &Path, cap: u64, what: &str) -> Result<Vec<u8>, Refused> {
    let meta = std::fs::symlink_metadata(path)
        .map_err(|e| refused("job.invalid", format!("{what}: {}", e.kind())))?;
    if !meta.file_type().is_file() {
        return Err(refused(
            "job.invalid",
            format!("{what}: not a regular file"),
        ));
    }
    if meta.len() > cap {
        return Err(refused("job.invalid", format!("{what}: over {cap} bytes")));
    }
    let f = std::fs::File::open(path)
        .map_err(|e| refused("job.invalid", format!("{what}: {}", e.kind())))?;
    let mut b = Vec::new();
    f.take(cap.saturating_add(1))
        .read_to_end(&mut b)
        .map_err(|e| refused("job.invalid", format!("{what}: {}", e.kind())))?;
    if u64::try_from(b.len()).unwrap_or(u64::MAX) > cap {
        return Err(refused("job.invalid", format!("{what}: over {cap} bytes")));
    }
    Ok(b)
}

fn read_side_blob(job_dir: &Path, id: &str, what: &str) -> Result<Vec<u8>, Refused> {
    let b = read_regular(&job_dir.join(BLOBS_DIR).join(id), MAX_SIDE_FILE, what)?;
    if lp_canon::sha256(&b).to_hex() != id {
        return Err(refused(
            "job.invalid",
            format!("{what}: blob does not match its id"),
        ));
    }
    Ok(b)
}

fn text<'a>(b: &'a [u8], code: &'static str) -> Result<&'a str, Refused> {
    std::str::from_utf8(b).map_err(|_| refused(code, "not UTF-8"))
}

fn u32_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

/// Reads and checks `job.json`; returns the job and the SHA-256 of its bytes (hex).
///
/// # Errors
/// `job.invalid` for an unreadable or invalid job, `job.version` for another tool version.
pub fn read_job(job_dir: &Path) -> Result<(Job, String), (Refused, Option<String>)> {
    let bytes =
        read_regular(&job_dir.join(JOB_FILE), MAX_JOB_BYTES, JOB_FILE).map_err(|e| (e, None))?;
    let sha = lp_canon::sha256(&bytes).to_hex();
    let job = Job::parse(&bytes).map_err(|e| (refused("job.invalid", e.0), Some(sha.clone())))?;
    if job.tool_version != lp_pipeline::TOOL_VERSION {
        return Err((
            refused(
                "job.version",
                format!(
                    "the job was written by version {}, this analyzer is {}",
                    job.tool_version,
                    lp_pipeline::TOOL_VERSION
                ),
            ),
            Some(sha),
        ));
    }
    Ok((job, sha))
}

/// Analyses a job in this process (the body of `lp-analyzer run`). `sandbox` is the report of
/// the sandbox this process runs in; it is copied into `summary.json` only.
///
/// # Errors
/// See [`Refused`].
pub fn analyse(
    job_dir: &Path,
    job: &Job,
    job_sha256: &str,
    sandbox: &SandboxReport,
) -> Result<Finished, Refused> {
    let internal = |e: lp_pipeline::PipelineError| refused("analysis.internal", e.0);
    let register_bytes = read_side_blob(job_dir, &job.register, "register")?;
    let hints_bytes = job
        .hints
        .as_deref()
        .map(|h| read_side_blob(job_dir, h, "hints"))
        .transpose()?;
    let vendor_bytes = job
        .vendor_compare
        .as_ref()
        .map(|v| read_side_blob(job_dir, &v.list, "vendor-compare list"))
        .transpose()?;
    let register = Register::parse(text(&register_bytes, "input.register-invalid")?)
        .map_err(|e| refused("input.register-invalid", e.join("; ")))?;
    let hints = match &hints_bytes {
        Some(b) => Hints::parse(text(b, "input.hints-invalid")?)
            .map_err(|e| refused("input.hints-invalid", e.join("; ")))?,
        None => Hints::none(),
    };
    let vendor = match &vendor_bytes {
        Some(b) => Some(
            VendorCompare::parse(text(b, "input.vendor-compare-invalid")?)
                .map_err(|e| refused("input.vendor-compare-invalid", e.join("; ")))?,
        ),
        None => None,
    };
    let blobs = job_dir.join(BLOBS_DIR);
    let old = lp_pipeline::ingest(&SpoolSource::new(&job.old, &blobs), &hints);
    let new = lp_pipeline::ingest(&SpoolSource::new(&job.new, &blobs), &hints);
    let pair = lp_pipeline::Pair::new(old, new).map_err(internal)?;
    // ADR-0038: the safety rule checks run for every analysis (FR-041), with the same hints
    // the versions were ingested with (their `external_access` facts for RC-01, if any).
    let run = lp_pipeline::analyse_with_rules(
        pair,
        register,
        vendor,
        lp_pipeline::Options::default(),
        Some(&hints),
    )
    .map_err(internal)?;
    let scope = run.revalidation();
    let result = run.result_bytes(Some(&scope)).map_err(internal)?;
    let binding = run
        .binding(&lp_pipeline::BoundFiles {
            register: &register_bytes,
            hints: hints_bytes.as_deref(),
            vendor_compare: vendor_bytes
                .as_deref()
                .zip(job.vendor_compare.as_ref().map(|v| v.typed_by.as_str())),
        })
        .map_err(internal)?;
    let c = run.counts();
    let summary = Summary {
        schema: SUMMARY_SCHEMA.to_owned(),
        job_sha256: job_sha256.to_owned(),
        affected: u32_of(c.affected),
        not_affected: u32_of(c.not_affected),
        unknown: u32_of(c.unknown),
        unresolved_calls: u32_of(run.report.unresolved_calls()),
        flagged: run
            .report
            .functions
            .iter()
            .filter(|f| f.verdict != Verdict::NotAffected)
            .map(|f| Flagged {
                id: f.id.clone(),
                name: f.name.clone(),
                verdict: f.verdict.as_str().to_owned(),
            })
            .collect(),
        sandbox: sandbox.clone(),
    };
    Ok(Finished {
        result,
        binding: lp_canon::to_canonical_bytes(&binding.to_transfer_value()),
        summary: canonical(&summary).map_err(|e| refused("analysis.internal", e))?,
    })
}

/// Options of `lp-analyzer run`, set by the server from its configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RunOptions {
    /// Sandbox mode (default [`sandbox::Mode::Required`]).
    pub sandbox: sandbox::Mode,
    /// The server's resident-memory limit in MiB; the address space is capped at twice this
    /// (address space is always larger than the resident set; the server's resident-set kill
    /// stays the primary memory limit).
    pub max_memory_mib: Option<u64>,
    /// The server's cap per output file in MiB: no file larger than this can be written.
    pub max_output_mib: Option<u64>,
    /// The server's wall-clock timeout in seconds, applied as a CPU-time limit (Linux
    /// `RLIMIT_CPU`, Windows Job Object), so the process ends even if the server is gone.
    pub max_cpu_secs: Option<u64>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            sandbox: sandbox::Mode::Required,
            max_memory_mib: None,
            max_output_mib: None,
            max_cpu_secs: None,
        }
    }
}

const MIB: u64 = 1024 * 1024;

/// Applies the sandbox for a job folder whose `out.tmp/` exists.
pub fn sandbox_job(job_dir: &Path, opts: &RunOptions) -> SandboxReport {
    let write_dir = job_dir.join(OUT_TMP_DIR);
    sandbox::apply(
        opts.sandbox,
        &sandbox::Policy {
            job_dir: Some(job_dir),
            write_dir: Some(&write_dir),
            max_address_space: opts
                .max_memory_mib
                .map(|m| m.saturating_mul(2).saturating_mul(MIB)),
            max_file_size: opts.max_output_mib.map(|m| m.saturating_mul(MIB)),
            max_memory: opts.max_memory_mib.map(|m| m.saturating_mul(MIB)),
            max_cpu_secs: opts.max_cpu_secs,
        },
    )
}

#[allow(
    clippy::print_stderr,
    reason = "worker log line (the server keeps stderr)"
)]
fn log(msg: &str) {
    eprintln!("lp-analyzer: {msg}");
}

/// Runs one job and writes its output folder: creates `out.tmp/`, applies the sandbox, then
/// reads, analyses and publishes `out/`. Returns the process exit code
/// (`lp_spool::EXIT_DONE` or `lp_spool::EXIT_REFUSED`).
///
/// # Errors
/// The output could not be written (the server treats the job as crashed).
pub fn run_job(job_dir: &Path, opts: &RunOptions) -> std::io::Result<i32> {
    lp_spool::output::begin_output(job_dir)?;
    let report = sandbox_job(job_dir, opts);
    if !report.enforced {
        log(&format!("sandbox {}", report.one_line()));
    }
    let (outcome, sha) = if opts.sandbox == sandbox::Mode::Required && !report.enforced {
        // Hash job.json (no parsing) so the refusal names the job.
        let sha = read_regular(&job_dir.join(JOB_FILE), MAX_JOB_BYTES, JOB_FILE)
            .ok()
            .map(|b| lp_canon::sha256(&b).to_hex());
        let detail = format!(
            "the analyzer sandbox is required but not available: {}",
            report.gaps().join("; ")
        );
        (Err(refused("sandbox.unavailable", detail)), sha)
    } else {
        match read_job(job_dir) {
            Ok((job, sha)) => (analyse(job_dir, &job, &sha, &report), Some(sha)),
            Err((r, sha)) => (Err(r), sha),
        }
    };
    match outcome {
        Ok(f) => {
            lp_spool::output::finish_output(
                job_dir,
                &[
                    (RESULT_FILE, &f.result),
                    (BINDING_FILE, &f.binding),
                    (SUMMARY_FILE, &f.summary),
                ],
            )?;
            Ok(lp_spool::EXIT_DONE)
        }
        Err(r) => {
            let doc = Refusal {
                schema: REFUSAL_SCHEMA.to_owned(),
                job_sha256: sha.unwrap_or_default(),
                code: r.code.to_owned(),
                detail: r.detail,
            };
            let bytes = canonical(&doc).map_err(std::io::Error::other)?;
            lp_spool::output::finish_output(job_dir, &[(ERROR_FILE, &bytes)])?;
            Ok(lp_spool::EXIT_REFUSED)
        }
    }
}

/// `lp-analyzer sandbox-status`: applies the sandbox with no readable or writable folder to
/// this (throwaway) process and reports what the system enforces.
pub fn sandbox_status(mode: sandbox::Mode) -> SandboxReport {
    sandbox::apply(
        mode,
        &sandbox::Policy {
            job_dir: None,
            write_dir: None,
            max_address_space: None,
            max_file_size: None,
            max_memory: None,
            max_cpu_secs: None,
        },
    )
}
