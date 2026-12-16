//! The analyzer's output files and the server's checked reading of them.
//!
//! The analyzer writes `out.tmp/` and renames it to `out/` when every file is synced
//! ([`write_output`]); a crash leaves no `out/` or a complete one. The server never trusts the
//! files ([`read_output`]): every file is a regular file under a size cap and in canonical
//! form; the summary names the job by its SHA-256; the binding is re-parsed strictly
//! (`lp_evidence::Binding::from_transfer_value`) and cross-checked against the job the server
//! wrote (tool version, register, hints, vendor-compare list and typist, every bound input file
//! against the captured blobs), and the result document against the binding (`project.sem` of
//! both versions, register hash, impact report SHA-256 and analysis hash, the optional parts).

use std::io::{Read as _, Write as _};
use std::path::Path;

use lp_canon::{HashKind, Value, semantic_hash, sha256, to_canonical_bytes};
use lp_evidence::Binding;
use serde::{Deserialize, Serialize};

use crate::job::Job;
use crate::{BINDING_FILE, ERROR_FILE, OUT_DIR, OUT_TMP_DIR, RESULT_FILE, SUMMARY_FILE};

/// `schema` of the summary.
pub const SUMMARY_SCHEMA: &str = "logicproof.analyzer-summary/1";
/// `schema` of a refusal.
pub const REFUSAL_SCHEMA: &str = "logicproof.analyzer-refusal/1";

/// Codes a refusal may carry; any other code is treated as invalid output.
pub const REFUSAL_CODES: [&str; 7] = [
    "input.register-invalid",
    "input.hints-invalid",
    "input.vendor-compare-invalid",
    "input.folder",
    "job.invalid",
    "job.version",
    "analysis.internal",
];

/// Maximum characters of a refusal detail the server keeps.
pub const MAX_DETAIL_CHARS: usize = 2000;

/// A function flagged affected or unknown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Flagged {
    /// Function id.
    pub id: String,
    /// Function name.
    pub name: String,
    /// `affected` or `unknown`.
    pub verdict: String,
}

/// Counts and flagged functions of a finished job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Summary {
    /// [`SUMMARY_SCHEMA`].
    pub schema: String,
    /// SHA-256 of the `job.json` the analyzer ran.
    pub job_sha256: String,
    /// Functions affected.
    pub affected: u32,
    /// Functions not affected.
    pub not_affected: u32,
    /// Functions unknown.
    pub unknown: u32,
    /// Calls of unknown code that limit verdicts.
    pub unresolved_calls: u32,
    /// Functions flagged affected or unknown, in report order.
    pub flagged: Vec<Flagged>,
}

/// A structured refusal: the job could not be analysed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Refusal {
    /// [`REFUSAL_SCHEMA`].
    pub schema: String,
    /// SHA-256 of the `job.json` bytes the analyzer read.
    pub job_sha256: String,
    /// One of [`REFUSAL_CODES`].
    pub code: String,
    /// Detail text (untrusted; shortened and stripped of control characters by the reader).
    pub detail: String,
}

/// Canonical bytes of a serialisable output document.
///
/// # Errors
/// A number outside the canonical range.
pub fn canonical<T: Serialize>(doc: &T) -> Result<Vec<u8>, String> {
    lp_canon::to_value(doc)
        .map(|v| to_canonical_bytes(&v))
        .map_err(|e| e.to_string())
}

/// Analyzer side: writes the output files into `<job>/out.tmp/`, syncs them and renames the
/// folder to `<job>/out/`.
///
/// # Errors
/// I/O errors; an `out/` that exists already.
pub fn write_output(job_dir: &Path, files: &[(&str, &[u8])]) -> std::io::Result<()> {
    let tmp = job_dir.join(OUT_TMP_DIR);
    let out = job_dir.join(OUT_DIR);
    if std::fs::symlink_metadata(&out).is_ok() {
        return Err(std::io::Error::new(
            std::io::ErrorKind::AlreadyExists,
            "out/ exists already",
        ));
    }
    std::fs::create_dir(&tmp)?;
    for (name, bytes) in files {
        let mut f = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(tmp.join(name))?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    std::fs::rename(&tmp, &out)
}

/// What the analyzer produced, checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Produced {
    /// The job was analysed.
    Done(Box<Done>),
    /// The job was refused (code from [`REFUSAL_CODES`], cleaned detail).
    Refused {
        /// Stable code.
        code: String,
        /// Detail (at most [`MAX_DETAIL_CHARS`], no control characters).
        detail: String,
    },
}

/// A finished analysis, checked against the job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Done {
    /// Canonical JSON of the result document.
    pub result: Vec<u8>,
    /// The record binding.
    pub binding: Binding,
    /// Counts and flagged functions.
    pub summary: Summary,
}

/// Why the output is not acceptable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputError {
    /// No complete output folder.
    Missing(String),
    /// A file is over the size cap.
    TooLarge(String),
    /// The output is malformed or inconsistent with the job.
    Invalid(String),
}

impl std::fmt::Display for OutputError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Missing(m) => write!(f, "no output: {m}"),
            Self::TooLarge(m) => write!(f, "output too large: {m}"),
            Self::Invalid(m) => write!(f, "invalid output: {m}"),
        }
    }
}

impl std::error::Error for OutputError {}

fn invalid(m: impl Into<String>) -> OutputError {
    OutputError::Invalid(m.into())
}

/// Reads one output file: a regular file (not a link), at most `cap` bytes.
fn read_capped(dir: &Path, name: &str, cap: u64) -> Result<Vec<u8>, OutputError> {
    let p = dir.join(name);
    let meta =
        std::fs::symlink_metadata(&p).map_err(|e| invalid(format!("{name}: {}", e.kind())))?;
    if !meta.file_type().is_file() {
        return Err(invalid(format!("{name}: not a regular file")));
    }
    if meta.len() > cap {
        return Err(OutputError::TooLarge(format!(
            "{name}: {} bytes, limit {cap}",
            meta.len()
        )));
    }
    let f = std::fs::File::open(&p).map_err(|e| invalid(format!("{name}: {}", e.kind())))?;
    let mut bytes = Vec::new();
    f.take(cap.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(|e| invalid(format!("{name}: {}", e.kind())))?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > cap {
        return Err(OutputError::TooLarge(format!("{name}: limit {cap}")));
    }
    Ok(bytes)
}

fn canonical_value(name: &str, bytes: &[u8]) -> Result<Value, OutputError> {
    let json: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| invalid(format!("{name}: {e}")))?;
    let v = Value::from_json(&json).map_err(|e| invalid(format!("{name}: {e}")))?;
    if to_canonical_bytes(&v) != bytes {
        return Err(invalid(format!("{name}: not in canonical form")));
    }
    Ok(v)
}

fn clean_detail(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_DETAIL_CHARS)
        .collect()
}

/// Server side: reads and checks `<job>/out/` against the job the server wrote.
///
/// # Errors
/// See [`OutputError`].
pub fn read_output(
    job_dir: &Path,
    job: &Job,
    job_sha256: &str,
    cap: u64,
) -> Result<Produced, OutputError> {
    let out = job_dir.join(OUT_DIR);
    let meta = std::fs::symlink_metadata(&out)
        .map_err(|_| OutputError::Missing("the analyzer wrote no out/ folder".to_owned()))?;
    if !meta.file_type().is_dir() {
        return Err(invalid("out/ is not a folder"));
    }
    let mut names: Vec<String> = std::fs::read_dir(&out)
        .map_err(|e| invalid(format!("out/: {}", e.kind())))?
        .map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned()))
        .collect::<Result<_, _>>()
        .map_err(|e| invalid(format!("out/: {}", e.kind())))?;
    names.sort();
    if names == [ERROR_FILE] {
        let bytes = read_capped(&out, ERROR_FILE, 1024 * 1024)?;
        canonical_value(ERROR_FILE, &bytes)?;
        let r: Refusal =
            serde_json::from_slice(&bytes).map_err(|e| invalid(format!("{ERROR_FILE}: {e}")))?;
        if r.schema != REFUSAL_SCHEMA {
            return Err(invalid(format!("{ERROR_FILE}: schema {:?}", r.schema)));
        }
        if r.job_sha256 != job_sha256 {
            return Err(invalid(format!("{ERROR_FILE}: names another job")));
        }
        if !REFUSAL_CODES.contains(&r.code.as_str()) {
            return Err(invalid(format!("{ERROR_FILE}: unknown code")));
        }
        return Ok(Produced::Refused {
            code: r.code,
            detail: clean_detail(&r.detail),
        });
    }
    let mut expected = [BINDING_FILE, RESULT_FILE, SUMMARY_FILE];
    expected.sort_unstable();
    if names != expected {
        return Err(invalid(format!(
            "out/ holds {names:?}, expected {expected:?} or [{ERROR_FILE:?}]"
        )));
    }
    let summary_bytes = read_capped(&out, SUMMARY_FILE, cap)?;
    canonical_value(SUMMARY_FILE, &summary_bytes)?;
    let summary: Summary = serde_json::from_slice(&summary_bytes)
        .map_err(|e| invalid(format!("{SUMMARY_FILE}: {e}")))?;
    if summary.schema != SUMMARY_SCHEMA {
        return Err(invalid(format!("{SUMMARY_FILE}: schema")));
    }
    if summary.job_sha256 != job_sha256 {
        return Err(invalid(format!("{SUMMARY_FILE}: names another job")));
    }
    let binding_bytes = read_capped(&out, BINDING_FILE, cap)?;
    let bv = canonical_value(BINDING_FILE, &binding_bytes)?;
    let binding =
        Binding::from_transfer_value(&bv).map_err(|e| invalid(format!("{BINDING_FILE}: {e}")))?;
    let result = read_capped(&out, RESULT_FILE, cap)?;
    let rv = canonical_value(RESULT_FILE, &result)?;
    check_binding(job, &binding)?;
    check_result(&rv, &binding)?;
    check_summary(&summary, &binding)?;
    Ok(Produced::Done(Box::new(Done {
        result,
        binding,
        summary,
    })))
}

/// The binding names exactly the inputs the server captured.
fn check_binding(job: &Job, b: &Binding) -> Result<(), OutputError> {
    if b.tool_version != job.tool_version {
        return Err(invalid("binding: another tool version"));
    }
    if b.register_sha256.to_hex() != job.register {
        return Err(invalid("binding: another register file"));
    }
    if b.hints_sha256.map(|h| h.to_hex()) != job.hints {
        return Err(invalid("binding: another hints file"));
    }
    match (&b.vendor_compare, &job.vendor_compare) {
        (None, None) => {}
        (Some(x), Some(y)) if x.sha256.to_hex() == y.list && x.typed_by == y.typed_by => {}
        _ => return Err(invalid("binding: another vendor-compare list or typist")),
    }
    for (side, version, tree) in [("old", &b.old, &job.old), ("new", &b.new, &job.new)] {
        let captured: std::collections::BTreeMap<String, &str> = tree.files().into_iter().collect();
        for (path, h) in &version.files {
            if captured.get(path).copied() != Some(h.to_hex().as_str()) {
                return Err(invalid(format!(
                    "binding: {side} file {path:?} is not a file the server captured"
                )));
            }
        }
    }
    Ok(())
}

fn member<'a>(o: &'a lp_canon::Object, name: &str) -> Result<&'a Value, OutputError> {
    o.get(name)
        .ok_or_else(|| invalid(format!("{RESULT_FILE}: no {name:?}")))
}

/// The result document agrees with the binding.
fn check_result(rv: &Value, b: &Binding) -> Result<(), OutputError> {
    let Value::Object(o) = rv else {
        return Err(invalid(format!("{RESULT_FILE}: not an object")));
    };
    let s = |name: &str| -> Result<String, OutputError> {
        match member(o, name)? {
            Value::String(x) => Ok(x.clone()),
            _ => Err(invalid(format!("{RESULT_FILE}: {name:?} is not a string"))),
        }
    };
    if s("old_project_sem")? != b.old.project_sem.to_hex()
        || s("new_project_sem")? != b.new.project_sem.to_hex()
        || s("register_hash")? != b.register_hash.to_hex()
    {
        return Err(invalid(format!(
            "{RESULT_FILE}: project.sem or register hash differs from the binding"
        )));
    }
    let impact = to_canonical_bytes(member(o, "impact")?);
    if sha256(&impact) != b.impact_sha256
        || semantic_hash(HashKind::Analysis, &impact) != b.impact_hash
    {
        return Err(invalid(format!(
            "{RESULT_FILE}: impact report differs from the binding"
        )));
    }
    member(o, "revalidation")?;
    if o.get("vendor_compare").is_some() != b.vendor_compare.is_some() {
        return Err(invalid(format!(
            "{RESULT_FILE}: vendor-compare reconciliation does not match the binding"
        )));
    }
    Ok(())
}

/// The summary agrees with the bound verdicts.
fn check_summary(s: &Summary, b: &Binding) -> Result<(), OutputError> {
    let n = |v: &str| {
        u32::try_from(b.functions.iter().filter(|f| f.verdict == v).count()).unwrap_or(u32::MAX)
    };
    let flagged: Vec<(&str, &str)> = b
        .functions
        .iter()
        .filter(|f| f.verdict != "not affected")
        .map(|f| (f.id.as_str(), f.verdict.as_str()))
        .collect();
    let stated: Vec<(&str, &str)> = s
        .flagged
        .iter()
        .map(|f| (f.id.as_str(), f.verdict.as_str()))
        .collect();
    if s.affected != n("affected")
        || s.not_affected != n("not affected")
        || s.unknown != n("unknown")
        || u64::from(s.unresolved_calls) != b.unresolved_calls
        || flagged != stated
        || s.flagged
            .iter()
            .any(|f| f.name.chars().any(char::is_control) || f.name.len() > 1024)
    {
        return Err(invalid(format!(
            "{SUMMARY_FILE}: counts or flagged functions differ from the binding"
        )));
    }
    Ok(())
}
