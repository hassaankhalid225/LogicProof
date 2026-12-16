//! The change analysis, run in-process through `lp-pipeline` (no shelling out): intake of
//! both folders (`lp-intake` safe walk), semantic diff, optional reconciliation with a typed
//! vendor-compare list, impact verdicts (mode `ci+refine`, kills on) and the
//! revalidation-scope suggestion, plus the record binding (`lp-evidence`).
//!
//! It is the pipeline of `logicproof impact --json --revalidation` and `logicproof record`:
//! both call `lp-pipeline` (EV-08, API-04), so `logicproof verify` re-runs it and gets the
//! same hashes, and the stored result is byte-identical to the CLI's JSON output.

use std::path::Path;

use lp_evidence::Binding;
use lp_impact::Verdict;
use lp_impact::reconcile::VendorCompare;
use lp_safety::{Hints, Register};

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
    /// A typed vendor-compare list (`logicproof.vendor-compare/1`) and who typed it, if any.
    pub vendor_compare: Option<(&'a [u8], &'a str)>,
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

/// The analysis output.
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
}

/// Why an analysis could not run. [`AnalysisError::code`] is stable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisError {
    /// The register is not valid.
    Register(String),
    /// The hints file is not valid.
    Hints(String),
    /// The vendor-compare list is not valid.
    VendorCompare(String),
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
            Self::VendorCompare(_) => "input.vendor-compare-invalid",
            Self::Folder(_) => "input.folder",
            Self::Internal(_) => "analysis.internal",
        }
    }

    /// Detail text.
    pub fn detail(&self) -> &str {
        match self {
            Self::Register(m)
            | Self::Hints(m)
            | Self::VendorCompare(m)
            | Self::Folder(m)
            | Self::Internal(m) => m,
        }
    }
}

fn u32_of(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

fn text(b: &[u8], e: fn(String) -> AnalysisError) -> Result<&str, AnalysisError> {
    std::str::from_utf8(b).map_err(|_| e("not UTF-8".to_owned()))
}

/// Runs the analysis through `lp-pipeline` with the CLI defaults (`ci+refine`, kills on) and
/// the revalidation scope. Deterministic: the same inputs give byte-identical results and the
/// same binding.
///
/// # Errors
/// See [`AnalysisError`].
pub fn run(inputs: &Inputs<'_>) -> Result<Output, AnalysisError> {
    let internal = |e: lp_pipeline::PipelineError| AnalysisError::Internal(e.0);
    let register = Register::parse(text(inputs.register, AnalysisError::Register)?)
        .map_err(|e| AnalysisError::Register(e.join("; ")))?;
    let hints = match inputs.hints {
        Some(b) => Hints::parse(text(b, AnalysisError::Hints)?)
            .map_err(|e| AnalysisError::Hints(e.join("; ")))?,
        None => Hints::none(),
    };
    let vendor = match inputs.vendor_compare {
        Some((b, _)) => Some(
            VendorCompare::parse(text(b, AnalysisError::VendorCompare)?)
                .map_err(|e| AnalysisError::VendorCompare(e.join("; ")))?,
        ),
        None => None,
    };
    let mut ingested = Vec::with_capacity(2);
    for (side, folder) in [("old", inputs.old), ("new", inputs.new)] {
        let src = lp_intake::FsSource::new(folder)
            .map_err(|e| AnalysisError::Folder(format!("{side} folder: {e}")))?;
        ingested.push(lp_pipeline::ingest(&src, &hints));
    }
    let (Some(new), Some(old)) = (ingested.pop(), ingested.pop()) else {
        return Err(AnalysisError::Internal("two versions expected".to_owned()));
    };
    let pair = lp_pipeline::Pair::new(old, new).map_err(internal)?;
    let run = lp_pipeline::analyse(pair, register, vendor, lp_pipeline::Options::default())
        .map_err(internal)?;
    let scope = run.revalidation();
    let result = run.result_bytes(Some(&scope)).map_err(internal)?;
    let binding = run
        .binding(&lp_pipeline::BoundFiles {
            register: inputs.register,
            hints: inputs.hints,
            vendor_compare: inputs.vendor_compare,
        })
        .map_err(internal)?;
    let c = run.counts();
    Ok(Output {
        result,
        counts: (
            u32_of(c.affected),
            u32_of(c.not_affected),
            u32_of(c.unknown),
        ),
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
        binding,
    })
}
