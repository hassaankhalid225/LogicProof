//! `lp-analyzer render <job folder>`: LAD/FBD drawings of one program version for a
//! server-built release pack (ADR-0047; `DESIGN_NOTES.md` AZ-12).
//!
//! The job (`lp_spool::render::RenderJob`) holds the files of the release's final version as
//! the server checked them against the signed change record, the hints file of the analysis
//! and the pack language. The process applies the same sandbox as `run`, walks the files
//! through [`SpoolSource`], ingests them with the hints (`lp_pipeline::ingest_inventory`, as
//! `logicproof pack` does through `lp_pipeline::ingest`) and draws every graphical network
//! with `lp_render::render_network`, in the order and with the names `logicproof pack` uses.
//! It writes `out/drawings.json` or `out/error.json`.

use std::path::Path;

use lp_ir::{Body, NetworkContent};
use lp_safety::Hints;
use lp_spool::job::MAX_JOB_BYTES;
use lp_spool::output::{REFUSAL_SCHEMA, Refusal, SandboxReport, canonical};
use lp_spool::render::{DRAWINGS_FILE, DRAWINGS_SCHEMA, Drawing, Drawings, ReadFile, RenderJob};
use lp_spool::{BLOBS_DIR, ERROR_FILE, JOB_FILE};

use crate::{Refused, RunOptions, SpoolSource, read_regular, read_side_blob, refused, text};

/// Reads and checks a drawing job; returns it and the SHA-256 of its bytes (hex).
///
/// # Errors
/// `job.invalid` for an unreadable or invalid job, `job.version` for another tool version.
pub fn read_render_job(job_dir: &Path) -> Result<(RenderJob, String), (Refused, Option<String>)> {
    let bytes =
        read_regular(&job_dir.join(JOB_FILE), MAX_JOB_BYTES, JOB_FILE).map_err(|e| (e, None))?;
    let sha = lp_canon::sha256(&bytes).to_hex();
    let job =
        RenderJob::parse(&bytes).map_err(|e| (refused("job.invalid", e.0), Some(sha.clone())))?;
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

/// Draws the networks of a job in this process (the body of `lp-analyzer render`); returns
/// the canonical bytes of `drawings.json`.
///
/// # Errors
/// `input.hints-invalid`, `job.invalid` (a blob), `render.failed`, `analysis.internal`.
pub fn draw(
    job_dir: &Path,
    job: &RenderJob,
    job_sha256: &str,
    sandbox: &SandboxReport,
) -> Result<Vec<u8>, Refused> {
    let hints = match job.hints.as_deref() {
        Some(h) => {
            let b = read_side_blob(job_dir, h, "hints")?;
            Hints::parse(text(&b, "input.hints-invalid")?)
                .map_err(|e| refused("input.hints-invalid", e.join("; ")))?
        }
        None => Hints::none(),
    };
    let lang = lp_i18n::Lang::parse(&job.lang)
        .ok_or_else(|| refused("job.invalid", format!("lang {:?}", job.lang)))?;
    let blobs = job_dir.join(BLOBS_DIR);
    let ing = lp_pipeline::ingest_inventory(
        lp_pipeline::walk(&SpoolSource::new(&job.version, &blobs)),
        &hints,
    );
    let mut files: Vec<ReadFile> = lp_pipeline::files_of(&ing)
        .into_iter()
        .map(|(path, h)| ReadFile {
            path,
            sha256: h.to_hex(),
        })
        .collect();
    files.sort();
    let mut drawings = Vec::new();
    for u in ing.linked.units.values() {
        let Some(Body::Networks(ns)) = &u.body else {
            continue;
        };
        for n in ns {
            if !matches!(n.content, NetworkContent::Graph(_)) {
                continue;
            }
            let view = lp_render::render_network(n, &u.name, lang, &format!("n{}", n.ordinal))
                .map_err(|e| {
                    refused(
                        "render.failed",
                        format!("{}: network {}: {}", u.name, n.ordinal, e.0),
                    )
                })?;
            drawings.push(Drawing {
                origin: format!("{} network {}", u.name, n.ordinal),
                svg: view.svg,
            });
        }
    }
    let doc = Drawings {
        schema: DRAWINGS_SCHEMA.to_owned(),
        job_sha256: job_sha256.to_owned(),
        render_version: lp_render::RENDER_VERSION.to_owned(),
        sandbox: sandbox.clone(),
        files,
        drawings,
    };
    canonical(&doc).map_err(|e| refused("analysis.internal", e))
}

/// Runs one drawing job and writes its output folder (as [`crate::run_job`], without a
/// result cache). Returns the process exit code.
///
/// # Errors
/// The output could not be written (the server treats the job as crashed).
pub fn render_job(job_dir: &Path, opts: &RunOptions) -> std::io::Result<i32> {
    lp_spool::output::begin_output(job_dir)?;
    let report = crate::sandbox_job(job_dir, opts);
    if !report.enforced {
        crate::log(&format!("sandbox {}", report.one_line()));
    }
    let (outcome, sha) = if opts.sandbox == crate::sandbox::Mode::Required && !report.enforced {
        let sha = read_regular(&job_dir.join(JOB_FILE), MAX_JOB_BYTES, JOB_FILE)
            .ok()
            .map(|b| lp_canon::sha256(&b).to_hex());
        let detail = format!(
            "the analyzer sandbox is required but not available: {}",
            report.gaps().join("; ")
        );
        (Err(refused("sandbox.unavailable", detail)), sha)
    } else {
        match read_render_job(job_dir) {
            Ok((job, sha)) => (draw(job_dir, &job, &sha, &report), Some(sha)),
            Err((r, sha)) => (Err(r), sha),
        }
    };
    match outcome {
        Ok(bytes) => {
            lp_spool::output::finish_output(job_dir, &[(DRAWINGS_FILE, &bytes)])?;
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
