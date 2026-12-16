//! The change analysis, run in-process through the library APIs (no shelling out): intake of
//! both folders (`lp-intake` safe walk), semantic diff (`lp-diff`), impact verdicts
//! (`lp-impact`, mode `ci+refine`, kills on) and the revalidation-scope suggestion
//! (`lp-impact::scope`), plus the record binding (`lp-evidence`).
//!
//! It is the same pipeline as `logicproof impact --json --revalidation` and `logicproof record`
//! (`crates/lp-cli/src/change.rs`, `evidence.rs`), so `logicproof verify` re-runs it and gets the
//! same hashes. The stored result is byte-identical to the CLI's JSON output. The pipeline is a
//! third copy (EV-08 follow-up: a shared helper crate; `services/api/DESIGN_NOTES.md` API-04).

use std::path::Path;

use lp_canon::{HashKind, Object, Sha256Digest, Value, semantic_hash, sha256, to_canonical_bytes};
use lp_diff::DiffOptions;
use lp_evidence::{Binding, FunctionVerdict, InputVersion};
use lp_impact::ImpactOptions;
use lp_impact::scope::ValidationPlan;
use lp_intake::{IngestOptions, Ingested};
use lp_safety::{Hints, Register};
use lp_slice::SliceMode;

/// What an analysis reads.
#[derive(Debug, Clone)]
pub struct Inputs<'a> {
    /// Old folder (resolved, under the input root).
    pub old: &'a Path,
    /// New folder (resolved, under the input root).
    pub new: &'a Path,
    /// Register file bytes.
    pub register: &'a [u8],
    /// Hints file bytes, if any.
    pub hints: Option<&'a [u8]>,
}

/// The analysis output.
#[derive(Debug, Clone)]
pub struct Output {
    /// Canonical JSON of the result document (as `logicproof impact --json --revalidation`).
    pub result: Vec<u8>,
    /// Everything a record binds; `binding.record_hash()` is what an approval binds (FR-054).
    pub binding: Binding,
    /// Verdict counts: affected, not affected, unknown.
    pub counts: (u32, u32, u32),
    /// Calls of unknown code that limit verdicts.
    pub unresolved_calls: u32,
}

/// Why an analysis could not run. [`AnalysisError::code`] is stable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisError {
    /// The register is not valid.
    Register(String),
    /// The hints file is not valid.
    Hints(String),
    /// A folder could not be opened.
    Folder(String),
    /// An internal error of the analysis.
    Internal(String),
}

impl AnalysisError {
    /// Stable code.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Register(_) => "input.register-invalid",
            Self::Hints(_) => "input.hints-invalid",
            Self::Folder(_) => "input.folder",
            Self::Internal(_) => "analysis.internal",
        }
    }

    /// Detail text.
    pub fn detail(&self) -> &str {
        match self {
            Self::Register(m) | Self::Hints(m) | Self::Folder(m) | Self::Internal(m) => m,
        }
    }
}

fn u32_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn input_version(i: &Ingested) -> Result<InputVersion, AnalysisError> {
    let snapshot_id = i
        .inventory
        .snapshot_id
        .ok_or_else(|| AnalysisError::Folder("a folder has no snapshot id".to_owned()))?;
    Ok(InputVersion {
        files: i
            .inventory
            .entries
            .iter()
            .filter_map(|e| e.sha256.map(|h| (e.path.clone(), h)))
            .collect(),
        snapshot_id,
        project_sem: i.project_sem().map_err(AnalysisError::Internal)?,
        blocking: i.has_blocking(),
    })
}

fn digest(s: &str) -> Result<Sha256Digest, AnalysisError> {
    s.parse()
        .map_err(|_| AnalysisError::Internal(format!("not a SHA-256 hex digest: {s:?}")))
}

/// Runs the analysis. Deterministic: the same inputs give byte-identical results and the same
/// binding.
///
/// # Errors
/// See [`AnalysisError`].
#[allow(
    clippy::too_many_lines,
    reason = "the pipeline in order, as the CLI runs it"
)]
pub fn run(inputs: &Inputs<'_>) -> Result<Output, AnalysisError> {
    let internal = |e: String| AnalysisError::Internal(e);
    let reg_text = std::str::from_utf8(inputs.register)
        .map_err(|_| AnalysisError::Register("not UTF-8".to_owned()))?;
    let register = Register::parse(reg_text).map_err(|e| AnalysisError::Register(e.join("; ")))?;
    let hints = match inputs.hints {
        Some(b) => {
            let t =
                std::str::from_utf8(b).map_err(|_| AnalysisError::Hints("not UTF-8".to_owned()))?;
            Hints::parse(t).map_err(|e| AnalysisError::Hints(e.join("; ")))?
        }
        None => Hints::none(),
    };
    let options = IngestOptions {
        hints: hints.model_hints(),
        ..IngestOptions::default()
    };
    let mut ingested = Vec::with_capacity(2);
    for (side, folder) in [("old", inputs.old), ("new", inputs.new)] {
        let src = lp_intake::FsSource::new(folder)
            .map_err(|e| AnalysisError::Folder(format!("{side} folder: {e}")))?;
        ingested.push(lp_intake::ingest(&src, &options));
    }
    let (Some(new), Some(old)) = (ingested.pop(), ingested.pop()) else {
        return Err(internal("two versions expected".to_owned()));
    };
    if old.tool_versions != new.tool_versions {
        return Err(internal(
            "the two versions were read with different tool versions".to_owned(),
        ));
    }
    let catalog = lp_catalog::Catalogue::builtin().map_err(|e| internal(e.to_string()))?;
    let changes = lp_diff::diff(&old.model, &new.model, catalog, &DiffOptions::default())
        .map_err(|e| internal(e.to_string()))?;
    let mode = SliceMode::CiRefine;
    let kills = true;
    let opts = ImpactOptions {
        mode,
        graph: lp_graph::GraphOptions {
            kills,
            ..lp_graph::GraphOptions::default()
        },
        ..ImpactOptions::default()
    };
    let report = lp_impact::impact(&old.model, &new.model, &changes, &register, catalog, &opts)
        .map_err(|e| internal(e.to_string()))?;
    let scope = lp_impact::scope::suggest(&report, &ValidationPlan::from_register(&register));

    // The result document: the same members as `logicproof impact --json --revalidation`.
    let sem_old = old.project_sem().map_err(internal)?;
    let sem_new = new.project_sem().map_err(internal)?;
    let mut doc = Object::new();
    doc.insert("old_project_sem", sem_old.to_hex());
    doc.insert("new_project_sem", sem_new.to_hex());
    doc.insert("register_hash", register.hash().to_hex());
    doc.insert("impact", report.to_value());
    doc.insert("impact_hash", report.hash());
    doc.insert("revalidation", scope.to_value());
    doc.insert("revalidation_hash", scope.hash());
    let result = to_canonical_bytes(&Value::Object(doc));

    // The record binding, as `logicproof record` builds it.
    let rbytes = to_canonical_bytes(&report.to_value());
    let binding = Binding {
        tool_version: env!("CARGO_PKG_VERSION").to_owned(),
        tool_versions: old.tool_versions.clone(),
        catalogue_version: catalog.version().to_owned(),
        catalogue_hash: catalog.content_hash(),
        mode: mode.as_str().to_owned(),
        kills,
        old: input_version(&old)?,
        new: input_version(&new)?,
        register_sha256: sha256(inputs.register),
        register_hash: register.hash(),
        hints_sha256: inputs.hints.map(sha256),
        diff_hash: digest(&changes.hash())?,
        impact_schema: lp_impact::SCHEMA.to_owned(),
        impact_sha256: sha256(&rbytes),
        impact_hash: semantic_hash(HashKind::Analysis, &rbytes),
        functions: report
            .functions
            .iter()
            .map(|f| FunctionVerdict {
                id: f.id.clone(),
                verdict: f.verdict.as_str().to_owned(),
            })
            .collect(),
        unresolved_calls: u64::try_from(report.unresolved_calls()).unwrap_or(u64::MAX),
    };
    binding
        .check()
        .map_err(|e| internal(format!("binding: {}", e.join("; "))))?;
    let count =
        |v: lp_impact::Verdict| u32_of(report.functions.iter().filter(|f| f.verdict == v).count());
    Ok(Output {
        result,
        counts: (
            count(lp_impact::Verdict::Affected),
            count(lp_impact::Verdict::NotAffected),
            count(lp_impact::Verdict::Unknown),
        ),
        unresolved_calls: u32_of(report.unresolved_calls()),
        binding,
    })
}
