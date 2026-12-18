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

pub mod render;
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

/// Analyses a job in this process (the body of `lp-analyzer run`) without a result cache.
/// `sandbox` is the report of the sandbox this process runs in; it is copied into
/// `summary.json` only.
///
/// # Errors
/// See [`Refused`].
pub fn analyse(
    job_dir: &Path,
    job: &Job,
    job_sha256: &str,
    sandbox: &SandboxReport,
) -> Result<Finished, Refused> {
    analyse_cached(job_dir, job, job_sha256, sandbox, None)
}

/// The project's result cache, opened before the sandbox is applied (ADR-0042;
/// `DESIGN_NOTES.md` AZ-11).
#[derive(Debug)]
pub struct JobCache {
    store: lp_incr::Store,
    build: lp_canon::Sha256Digest,
}

impl JobCache {
    /// Opens (creating its folders if needed) the cache in `opts.dir`, evicts the oldest
    /// entries down to `opts.max_mib` and reads this executable's build id. Must run before
    /// the sandbox: it creates folders, lists, removes files and reads the executable.
    /// `max_output_mib` (the output cap, `RLIMIT_FSIZE`) bounds the size of an entry, so a
    /// cache write can never hit the file-size limit.
    ///
    /// # Errors
    /// A message; the job then runs without a cache.
    pub fn prepare(opts: &CacheOptions, max_output_mib: Option<u64>) -> Result<Self, String> {
        let max_entry = max_output_mib
            .map_or(lp_incr::store::DEFAULT_MAX_ENTRY, |m| m.saturating_mul(MIB))
            .min(lp_incr::store::DEFAULT_MAX_ENTRY);
        let store = lp_incr::Store::create(
            &opts.dir,
            lp_incr::Options {
                // The sandbox refuses changing file times; eviction is by write age.
                touch_on_hit: false,
                max_entry,
            },
        )
        .map_err(|e| format!("cache folder: {}", e.kind()))?;
        store
            .evict(opts.max_mib.saturating_mul(MIB))
            .map_err(|e| format!("cache eviction: {}", e.kind()))?;
        let build = lp_incr::executable_id()?;
        Ok(Self { store, build })
    }

    /// The folder the sandbox must let the process use.
    pub fn objects_dir(&self) -> &Path {
        self.store.objects_dir()
    }

    /// This handle's counters.
    pub fn counters(&self) -> lp_incr::Counters {
        self.store.counters()
    }
}

/// The cached part of a finished job: everything but the job hash and the sandbox report.
struct Cached {
    result: Vec<u8>,
    binding: Vec<u8>,
    counts: [u32; 4],
    flagged: Vec<Flagged>,
}

/// Query name and record layout of a cached job (`DESIGN_NOTES.md` AZ-11).
const JOB_QUERY: &str = "analyzer.job/1";

fn encode_cached(c: &Cached) -> Result<lp_incr::Record, String> {
    let counts = c.counts.map(|n| n.to_string()).join(",");
    Ok(lp_incr::Record::new()
        .with("result", c.result.clone())
        .with("binding", c.binding.clone())
        .with("counts", counts.into_bytes())
        .with("flagged", canonical(&c.flagged)?))
}

fn decode_cached(r: &lp_incr::Record) -> Option<Cached> {
    let mut counts = [0_u32; 4];
    let parts: Vec<&str> = r.text("counts")?.split(',').collect();
    if parts.len() != 4 {
        return None;
    }
    for (slot, p) in counts.iter_mut().zip(parts) {
        *slot = p.parse().ok()?;
    }
    Some(Cached {
        result: r.get("result")?.to_vec(),
        binding: r.get("binding")?.to_vec(),
        counts,
        flagged: serde_json::from_slice(r.get("flagged")?).ok()?,
    })
}

/// [`analyse`] with the project's result cache: a job whose inputs (both folders as walked,
/// the register, hints and vendor-compare bytes and who typed the list), options and
/// analyzer build equal an earlier job's gets that job's result, binding and counts; any
/// other job is computed and stored. `summary.json` says which (`cache`).
///
/// # Errors
/// See [`Refused`].
pub fn analyse_cached(
    job_dir: &Path,
    job: &Job,
    job_sha256: &str,
    sandbox: &SandboxReport,
    cache: Option<&JobCache>,
) -> Result<Finished, Refused> {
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
    let old = lp_pipeline::walk(&SpoolSource::new(&job.old, &blobs));
    let new = lp_pipeline::walk(&SpoolSource::new(&job.new, &blobs));
    let key = cache.and_then(|c| {
        use lp_pipeline::incr::{file_input, inventory_hash};
        let k = lp_pipeline::incr::key(JOB_QUERY, &c.build)
            .ok()?
            .input("old", inventory_hash(&old).to_hex())
            .input("new", inventory_hash(&new).to_hex())
            .input("register", file_input(Some(&register_bytes)))
            .input("hints", file_input(hints_bytes.as_deref()))
            .input("vendor_compare", file_input(vendor_bytes.as_deref()))
            .input(
                "vendor_compare_typed_by",
                job.vendor_compare
                    .as_ref()
                    .map_or(lp_canon::Value::Null, |v| v.typed_by.as_str().into()),
            );
        // The graph size settings only when they are not the defaults (ADR-0060), so the
        // key of a job with the defaults is unchanged.
        let k = match job.limits {
            Some(l) => k.input("limits", l.analysis().to_value()),
            None => k,
        };
        k.build().ok()
    });
    let compute = || -> Result<(Cached, lp_incr::Record), Refused> {
        let c = compute_job(
            old,
            new,
            &hints,
            register,
            vendor,
            &register_bytes,
            hints_bytes.as_deref(),
            vendor_bytes.as_deref(),
            job,
        )?;
        let rec = encode_cached(&c).map_err(|e| refused("analysis.internal", e))?;
        Ok((c, rec))
    };
    let (c, source) = if let (Some(jc), Some(k)) = (cache, &key) {
        lp_incr::memo(Some(&jc.store), k, decode_cached, compute)?
    } else {
        let (c, _) = compute()?;
        (c, lp_incr::Source::Off)
    };
    let summary = Summary {
        schema: SUMMARY_SCHEMA.to_owned(),
        job_sha256: job_sha256.to_owned(),
        affected: c.counts[0],
        not_affected: c.counts[1],
        unknown: c.counts[2],
        unresolved_calls: c.counts[3],
        flagged: c.flagged,
        sandbox: sandbox.clone(),
        cache: cache.map(|_| source.as_str().to_owned()),
    };
    Ok(Finished {
        result: c.result,
        binding: c.binding,
        summary: canonical(&summary).map_err(|e| refused("analysis.internal", e))?,
    })
}

/// The analysis of a job (no cache): intake of both walked folders, diff, impact with the
/// rule checks, revalidation scope, record binding.
#[allow(
    clippy::too_many_arguments,
    reason = "the inputs of one job, read and checked above"
)]
fn compute_job(
    old: lp_intake::Inventory,
    new: lp_intake::Inventory,
    hints: &Hints,
    register: Register,
    vendor: Option<VendorCompare>,
    register_bytes: &[u8],
    hints_bytes: Option<&[u8]>,
    vendor_bytes: Option<&[u8]>,
    job: &Job,
) -> Result<Cached, Refused> {
    let internal = |e: lp_pipeline::PipelineError| refused("analysis.internal", e.message);
    // A graph over `analysis.max_counted_nodes` is refused with its own code (ADR-0060).
    let failed = |e: lp_pipeline::PipelineError| {
        if e.too_large.is_some() {
            refused("analysis.too-large", e.message)
        } else {
            refused("analysis.internal", e.message)
        }
    };
    let old = lp_pipeline::ingest_inventory(old, hints);
    let new = lp_pipeline::ingest_inventory(new, hints);
    let pair = lp_pipeline::Pair::new(old, new).map_err(internal)?;
    // ADR-0038: the safety rule checks run for every analysis (FR-041), with the same hints
    // the versions were ingested with (their `external_access` facts for RC-01, if any).
    let run = lp_pipeline::analyse_with_rules(
        pair,
        register,
        vendor,
        lp_pipeline::Options {
            limits: job.analysis_limits(),
            ..lp_pipeline::Options::default()
        },
        Some(hints),
    )
    .map_err(failed)?;
    let scope = run.revalidation();
    let result = run.result_bytes(Some(&scope)).map_err(internal)?;
    let binding = run
        .binding(&lp_pipeline::BoundFiles {
            register: register_bytes,
            hints: hints_bytes,
            vendor_compare: vendor_bytes
                .zip(job.vendor_compare.as_ref().map(|v| v.typed_by.as_str())),
        })
        .map_err(internal)?;
    let c = run.counts();
    Ok(Cached {
        result,
        binding: lp_canon::to_canonical_bytes(&binding.to_transfer_value()),
        counts: [
            u32_of(c.affected),
            u32_of(c.not_affected),
            u32_of(c.unknown),
            u32_of(run.report.unresolved_calls()),
        ],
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
    })
}

/// The project's result cache of `lp-analyzer run --cache <dir>` (ADR-0042).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheOptions {
    /// Cache folder (the server's per-project folder below its data folder).
    pub dir: std::path::PathBuf,
    /// Size limit in MiB, applied before each job (oldest entries first).
    pub max_mib: u64,
}

/// Options of `lp-analyzer run`, set by the server from its configuration.
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// The project's result cache (`--cache`, `--cache-max-mib`); `None`: no cache.
    pub cache: Option<CacheOptions>,
}

impl Default for RunOptions {
    fn default() -> Self {
        Self {
            sandbox: sandbox::Mode::Required,
            max_memory_mib: None,
            max_output_mib: None,
            max_cpu_secs: None,
            cache: None,
        }
    }
}

const MIB: u64 = 1024 * 1024;

/// Applies the sandbox for a job folder whose `out.tmp/` exists.
pub fn sandbox_job(job_dir: &Path, opts: &RunOptions) -> SandboxReport {
    sandbox_job_with_cache(job_dir, opts, None)
}

/// [`sandbox_job`], also allowing the result cache's objects folder (files only).
pub fn sandbox_job_with_cache(
    job_dir: &Path,
    opts: &RunOptions,
    cache_dir: Option<&Path>,
) -> SandboxReport {
    let write_dir = job_dir.join(OUT_TMP_DIR);
    sandbox::apply(
        opts.sandbox,
        &sandbox::Policy {
            job_dir: Some(job_dir),
            write_dir: Some(&write_dir),
            cache_dir,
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
    // Before the sandbox: the cache may create its folders, evict and read the executable.
    let cache = opts
        .cache
        .as_ref()
        .and_then(|c| match JobCache::prepare(c, opts.max_output_mib) {
            Ok(jc) => Some(jc),
            Err(e) => {
                log(&format!("result cache not used: {e}"));
                None
            }
        });
    let report = sandbox_job_with_cache(job_dir, opts, cache.as_ref().map(JobCache::objects_dir));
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
            Ok((job, sha)) => (
                analyse_cached(job_dir, &job, &sha, &report, cache.as_ref()),
                Some(sha),
            ),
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
            cache_dir: None,
            max_address_space: None,
            max_file_size: None,
            max_memory: None,
            max_cpu_secs: None,
        },
    )
}
