//! Offline verification of a change record (PRD F-056, FR-063): a list of named checks, each
//! ok, FAILED (with the reason) or skipped (with why it could not be run). Any FAILED check
//! fails the verification.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use lp_canon::Sha256Digest;

use crate::dsse::{Envelope, PAYLOAD_TYPE_IN_TOTO};
use crate::keys::PublicKey;
use crate::record::{ChangeRecord, InputVersion, NOTICE, snapshot_of};
use crate::statement::Statement;

/// Result of one check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// The check passed.
    Ok,
    /// The check failed.
    Failed,
    /// The check could not be run (missing file, different tool version).
    Skipped,
}

impl Status {
    /// Fixed-width label for text output.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ok => "ok     ",
            Self::Failed => "FAILED ",
            Self::Skipped => "skipped",
        }
    }
}

/// One named check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Check {
    /// Stable check name, e.g. `signature` or `inputs.old.files`.
    pub name: String,
    /// Outcome.
    pub status: Status,
    /// What was compared, or why it failed or was skipped.
    pub detail: String,
}

/// The checks of one verification run.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Verification {
    /// Checks in the order they ran.
    pub checks: Vec<Check>,
}

impl Verification {
    fn push(&mut self, name: &str, status: Status, detail: impl Into<String>) {
        self.checks.push(Check {
            name: name.to_owned(),
            status,
            detail: detail.into(),
        });
    }

    /// Adds a passed check.
    pub fn ok(&mut self, name: &str, detail: impl Into<String>) {
        self.push(name, Status::Ok, detail);
    }

    /// Adds a failed check.
    pub fn failed(&mut self, name: &str, detail: impl Into<String>) {
        self.push(name, Status::Failed, detail);
    }

    /// Adds a skipped check.
    pub fn skipped(&mut self, name: &str, detail: impl Into<String>) {
        self.push(name, Status::Skipped, detail);
    }

    /// Compares a recorded hash with a recomputed one.
    pub fn compare(&mut self, name: &str, recorded: &Sha256Digest, actual: &Sha256Digest) {
        if recorded == actual {
            self.ok(name, format!("{actual} matches"));
        } else {
            self.failed(name, format!("recorded {recorded}, recomputed {actual}"));
        }
    }

    /// `true` if no check failed (and at least one ran).
    pub fn passed(&self) -> bool {
        !self.checks.is_empty() && self.checks.iter().all(|c| c.status != Status::Failed)
    }

    /// Text output: one line per check, a summary and the notice on what a signature shows.
    pub fn render_text(&self) -> String {
        let width = self.checks.iter().map(|c| c.name.len()).max().unwrap_or(0);
        let mut s = String::new();
        for c in &self.checks {
            let _ = writeln!(s, "{}  {:<width$}  {}", c.status.label(), c.name, c.detail);
        }
        let failed = self
            .checks
            .iter()
            .filter(|c| c.status == Status::Failed)
            .count();
        let skipped = self
            .checks
            .iter()
            .filter(|c| c.status == Status::Skipped)
            .count();
        s.push('\n');
        if self.passed() {
            let _ = writeln!(
                s,
                "Result: all {} checks that could be run passed ({skipped} skipped).",
                self.checks.len() - skipped
            );
        } else {
            let _ = writeln!(
                s,
                "Result: FAILED ({failed} of {} checks failed, {skipped} skipped). Do not rely on this record.",
                self.checks.len()
            );
        }
        s.push('\n');
        s.push_str(NOTICE);
        s
    }
}

/// Verifies a record file against a trusted public key: envelope form, payload type,
/// signature, statement form, record schema, `record` hash, the re-serialised statement and
/// the snapshot ids recomputed from the subject list. Returns the record if it could be read
/// (even when a check failed, so the caller can report more).
pub fn verify_record(bytes: &[u8], trusted: &PublicKey) -> (Verification, Option<ChangeRecord>) {
    let mut v = Verification::default();
    let env = match Envelope::parse(bytes) {
        Ok(e) => {
            v.ok("envelope", "canonical DSSE envelope");
            e
        }
        Err(e) => {
            v.failed("envelope", e.to_string());
            return (v, None);
        }
    };
    if env.payload_type == PAYLOAD_TYPE_IN_TOTO {
        v.ok("envelope.payload-type", PAYLOAD_TYPE_IN_TOTO);
    } else {
        v.failed(
            "envelope.payload-type",
            format!("{:?}, expected {PAYLOAD_TYPE_IN_TOTO:?}", env.payload_type),
        );
    }
    match env.verify(trusted) {
        Ok(()) => v.ok(
            "signature",
            format!(
                "valid Ed25519 signature by the trusted key {}",
                trusted.key_id()
            ),
        ),
        Err(e) => v.failed("signature", e),
    }
    let st = match Statement::parse(&env.payload) {
        Ok(s) => {
            v.ok("statement", "in-toto Statement v1");
            s
        }
        Err(e) => {
            v.failed("statement", e.to_string());
            return (v, None);
        }
    };
    let (record, stated) = match ChangeRecord::from_statement(&st) {
        Ok(r) => {
            v.ok("record", "change record, schema logicproof.change-record/1");
            r
        }
        Err(e) => {
            v.failed("record", e.to_string());
            return (v, None);
        }
    };
    v.compare("record.hash", &stated, &record.binding.record_hash());
    if record.statement().to_bytes() == env.payload {
        v.ok(
            "record.form",
            "the statement is exactly what this record re-serialises to",
        );
    } else {
        v.failed(
            "record.form",
            "the statement differs from its re-serialised form (extra, missing or reordered subjects, or a stated value that is derived differently)",
        );
    }
    for (side, iv) in [("old", &record.binding.old), ("new", &record.binding.new)] {
        let name = format!("inputs.{side}.snapshot");
        match snapshot_of(&iv.files) {
            Ok(s) => v.compare(&name, &iv.snapshot_id, &s),
            Err(e) => v.failed(&name, e),
        }
    }
    match record.binding.check() {
        Ok(()) => v.ok("record.binding", "consistent"),
        Err(errors) => v.failed("record.binding", errors.join("; ")),
    }
    if let Err(errors) = record.decision.check() {
        v.failed("decision", errors.join("; "));
    } else {
        v.ok(
            "decision",
            format!(
                "{} by {:?} at {} (stated by the caller; not authenticated by this tool)",
                record.decision.decision.as_str(),
                record.decision.reviewer,
                record.decision.at
            ),
        );
    }
    stated_inputs(&mut v, &record.binding);
    (v, Some(record))
}

/// Informational lines for inputs a binding states (vendor-compare list, rule checks).
fn stated_inputs(v: &mut Verification, binding: &crate::Binding) {
    if let Some(vc) = &binding.vendor_compare {
        v.ok(
            "vendor-compare",
            format!(
                "the analysis used a typed vendor-compare list (SHA-256 {}, content hash {}), typed by {:?} (stated, not authenticated)",
                vc.sha256, vc.content_hash, vc.typed_by
            ),
        );
    }
    if let Some(r) = &binding.rules {
        let blocking = r.findings.iter().filter(|f| f.blocking).count();
        v.ok(
            "rules",
            format!(
                "safety rule checks {} {} (content hash {}) ran: {} findings, {blocking} \
                 blocking, {} rules not fully checked (flags for review, never a verdict)",
                r.set_id,
                r.set_version,
                r.content_hash,
                r.findings.len(),
                r.not_fully_checked
            ),
        );
    }
    if let Some(l) = &binding.limits {
        v.ok(
            "limits",
            format!(
                "the analysis ran with graph size settings other than the defaults: \
                 analysis.max_counted_nodes {} and analysis.is_clone_budget {} (ADR-0060)",
                l.max_counted_nodes, l.is_clone_budget
            ),
        );
    }
}

/// Compares the files of one version as recorded with the files found now (path, plain
/// SHA-256), naming every changed, missing and extra file, and the recomputed snapshot id.
pub fn check_files(
    v: &mut Verification,
    side: &str,
    recorded: &InputVersion,
    actual: &[(String, Sha256Digest)],
) {
    let name = format!("inputs.{side}.files");
    let rec: BTreeMap<&str, &Sha256Digest> = recorded
        .files
        .iter()
        .map(|(p, h)| (p.as_str(), h))
        .collect();
    let act: BTreeMap<&str, &Sha256Digest> = actual.iter().map(|(p, h)| (p.as_str(), h)).collect();
    let mut problems = Vec::new();
    for (p, h) in &rec {
        match act.get(p) {
            None => problems.push(format!("missing: {p}")),
            Some(a) if a != h => problems.push(format!("changed: {p}")),
            Some(_) => {}
        }
    }
    for p in act.keys() {
        if !rec.contains_key(p) {
            problems.push(format!("extra: {p}"));
        }
    }
    if problems.is_empty() {
        v.ok(
            &name,
            format!("{} files, every SHA-256 matches", recorded.files.len()),
        );
    } else {
        v.failed(&name, problems.join("; "));
    }
    let sname = format!("inputs.{side}.snapshot-recomputed");
    match snapshot_of(actual) {
        Ok(s) => v.compare(&sname, &recorded.snapshot_id, &s),
        Err(e) => v.failed(&sname, e),
    }
}
