//! Scale-measurement helper (ADR-0053): writes a drawing job for `lp-analyzer render` from a
//! program folder, the way `lp-server` spools one for a release pack (the files intake reads,
//! content-addressed blobs, the hints blob, the language).
//!
//! ```text
//! cargo run --release -p lp-analyzer --example spool_render_job -- \
//!     <program folder> <empty job folder> [--hints <file>] [--lang en|de]
//! ```
//!
//! Then `lp-analyzer render <job folder> --max-output-mib <n> …` draws it. Not used by the
//! product; it exists so that the size of `drawings.json` can be measured on large SYNTHETIC
//! inputs without a running server.
#![allow(clippy::print_stderr, reason = "command-line helper")]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lp_intake::FsSource;
use lp_spool::render::{RENDER_JOB_SCHEMA, RenderJob, tree_of_files};
use lp_spool::{BLOBS_DIR, JOB_FILE};

fn spool(src: &Path, job_dir: &Path, hints: Option<&Path>, lang: &str) -> Result<(), String> {
    let blobs = job_dir.join(BLOBS_DIR);
    std::fs::create_dir_all(&blobs).map_err(|e| format!("{}: {e}", blobs.display()))?;
    let inv = lp_pipeline::walk(&FsSource::new(src)?);
    let mut listed = Vec::new();
    for e in inv.entries.iter().filter(|e| e.sha256.is_some()) {
        let b = std::fs::read(src.join(&e.path)).map_err(|x| format!("{}: {x}", e.path))?;
        let id = lp_spool::write_blob(&blobs, &b).map_err(|x| format!("{x:?}"))?;
        listed.push((e.path.clone(), id, b.len() as u64));
    }
    let hints = match hints {
        Some(p) => {
            let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
            Some(lp_spool::write_blob(&blobs, &b).map_err(|x| format!("{x:?}"))?)
        }
        None => None,
    };
    let job = RenderJob {
        schema: RENDER_JOB_SCHEMA.to_owned(),
        tool_version: lp_pipeline::TOOL_VERSION.to_owned(),
        version: tree_of_files(&listed).map_err(|e| e.0)?,
        hints,
        lang: lang.to_owned(),
    };
    let bytes = job.to_bytes().map_err(|e| e.0)?;
    std::fs::write(job_dir.join(JOB_FILE), bytes).map_err(|e| e.to_string())?;
    eprintln!("spooled {} files into {}", listed.len(), job_dir.display());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut pos, mut hints, mut lang) = (Vec::new(), None, "en".to_owned());
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--hints" => hints = it.next().map(PathBuf::from),
            "--lang" => lang = it.next().unwrap_or_default(),
            _ => pos.push(PathBuf::from(a)),
        }
    }
    let [src, job] = pos.as_slice() else {
        eprintln!(
            "usage: spool_render_job <program folder> <job folder> [--hints <file>] [--lang en|de]"
        );
        return ExitCode::from(2);
    };
    match spool(src, job, hints.as_deref(), &lang) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("spool_render_job: {e}");
            ExitCode::FAILURE
        }
    }
}
