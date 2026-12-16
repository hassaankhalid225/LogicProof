//! Semantic diff of two LPIR project models (`ANALYSIS_SPEC.md` §f; FR-030..FR-034).
//!
//! Matching works in three levels: units by SIK, then signature, then similarity (Level 1);
//! networks by alignment (Level 2); ops and expressions (Level 3). Values are compared after
//! normalisation, so layout, comments, `UId` renumbering and wire order give zero changes
//! (FR-032). Every change record carries categories (§f.5), tags (§f.6) and graph-independent
//! seeds for both versions (§f.7), which `lp-impact` maps to ScanDG nodes.
//!
//! The result is deterministic: records are sorted, every collection is ordered, and the
//! canonical JSON form ([`ChangeSet::to_value`]) is hashed with `lp-canon`. Design decisions
//! are in `DESIGN_NOTES.md` (DF-xx).
#![forbid(unsafe_code)]
#![allow(
    clippy::many_single_char_names,
    reason = "old/new pairs follow the spec notation (a/b, x/y, o/n)"
)]

mod access;
mod change;
mod control;
mod engine;
mod exec;
mod matching;
mod norm;
mod walk;

use std::collections::BTreeSet;
use std::fmt::Write as _;

use lp_canon::{HashKind, Object, Value, hash_value, to_canonical_string};
use lp_catalog::Catalogue;
use lp_model::ProjectModel;

pub use change::{Category, ChangeRecord, Edit, ElementRef, LocRef, SeedRef, Tag};
pub use matching::Frac;
pub use norm::Renames;
pub use walk::sik_name;

/// Schema identifier of the change-set JSON.
pub const SCHEMA: &str = "logicproof.diff/1";

/// Options of the diff (`ANALYSIS_SPEC.md` §j D-02, D-03, D-11).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffOptions {
    /// Similarity threshold for "renamed and modified" units (`θ_unit`, default 4/5).
    pub theta_unit: Frac,
    /// Similarity threshold for pairing modified networks (`θ_net`, default 1/2).
    pub theta_net: Frac,
    /// Count limit of LCS alignment cells (above it: similarity pairing only).
    pub lcs_cell_limit: u64,
}

impl Default for DiffOptions {
    fn default() -> Self {
        Self {
            theta_unit: Frac::new(4, 5),
            theta_net: Frac::new(1, 2),
            lcs_cell_limit: 4_000_000,
        }
    }
}

/// Errors of the diff.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiffError {
    /// A model has no device.
    NoDevice {
        /// `old` or `new`.
        side: &'static str,
    },
    /// The LPIR of a unit could not be hashed.
    Ir {
        /// Unit SIK.
        unit: String,
        /// Error text.
        message: String,
    },
}

impl std::fmt::Display for DiffError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoDevice { side } => write!(f, "the {side} project has no device"),
            Self::Ir { unit, message } => write!(f, "{unit}: {message}"),
        }
    }
}

impl std::error::Error for DiffError {}

/// Match status of a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnitStatus {
    /// Same SIK, equal semantics.
    Unchanged,
    /// Same SIK, semantic change.
    Modified,
    /// Matched by signature or similarity under another SIK, no semantic change.
    Renamed,
    /// Matched under another SIK, with semantic changes.
    RenamedModified,
    /// Only in the new version.
    Added,
    /// Only in the old version.
    Removed,
}

impl UnitStatus {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Unchanged => "unchanged",
            Self::Modified => "modified",
            Self::Renamed => "renamed",
            Self::RenamedModified => "renamed-modified",
            Self::Added => "added",
            Self::Removed => "removed",
        }
    }
}

/// One unit match.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct UnitMatch {
    /// SIK in the old version.
    pub old: Option<lp_ir::Sik>,
    /// SIK in the new version.
    pub new: Option<lp_ir::Sik>,
    /// Status.
    pub status: UnitStatus,
}

/// The diff result (`ANALYSIS_SPEC.md` §f.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangeSet {
    /// Change records, sorted by element, then id.
    pub records: Vec<ChangeRecord>,
    /// Unit matches, sorted.
    pub units: Vec<UnitMatch>,
    /// Matched renames (old → new).
    pub renames: Renames,
    /// Notes on limits that applied (e.g. alignment count limit).
    pub notes: BTreeSet<String>,
}

impl ChangeSet {
    /// Semantic records (informational ones excluded).
    pub fn semantic(&self) -> impl Iterator<Item = &ChangeRecord> {
        self.records.iter().filter(|r| r.semantic)
    }

    /// `true` if there is no semantic change.
    pub fn is_empty(&self) -> bool {
        self.semantic().next().is_none()
    }

    /// New SIKs of units without semantic change (unchanged or only renamed).
    pub fn unchanged_units(&self) -> BTreeSet<lp_ir::Sik> {
        self.units
            .iter()
            .filter(|m| matches!(m.status, UnitStatus::Unchanged | UnitStatus::Renamed))
            .filter_map(|m| m.new.clone())
            .collect()
    }

    /// The canonical JSON value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", SCHEMA);
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        o.insert(
            "changes",
            Value::Array(self.records.iter().map(ChangeRecord::to_value).collect()),
        );
        let units: Vec<Value> = self
            .units
            .iter()
            .map(|m| {
                let mut u = Object::new();
                if let Some(s) = &m.old {
                    u.insert("old", s.as_str());
                }
                if let Some(s) = &m.new {
                    u.insert("new", s.as_str());
                }
                u.insert("status", m.status.as_str());
                Value::Object(u)
            })
            .collect();
        o.insert("units", Value::Array(units));
        let pairs = |m: &std::collections::BTreeMap<lp_ir::Sik, lp_ir::Sik>| {
            Value::Array(
                m.iter()
                    .map(|(a, b)| {
                        Value::Array(vec![Value::from(a.as_str()), Value::from(b.as_str())])
                    })
                    .collect(),
            )
        };
        let mut r = Object::new();
        r.insert("units", pairs(&self.renames.units));
        r.insert("tags", pairs(&self.renames.tags));
        let mut members = Object::new();
        for (u, m) in &self.renames.members {
            let mut x = Object::new();
            for (a, b) in m {
                x.insert(a.as_str(), b.as_str());
            }
            members.insert(u.as_str(), Value::Object(x));
        }
        r.insert("members", Value::Object(members));
        o.insert("renames", Value::Object(r));
        o.insert(
            "notes",
            Value::Array(self.notes.iter().map(|n| Value::from(n.as_str())).collect()),
        );
        let mut s = Object::new();
        let count = |f: &dyn Fn(&UnitStatus) -> bool| {
            u32::try_from(self.units.iter().filter(|m| f(&m.status)).count()).unwrap_or(u32::MAX)
        };
        s.insert(
            "changes",
            u32::try_from(self.semantic().count()).unwrap_or(u32::MAX),
        );
        s.insert(
            "informational",
            u32::try_from(self.records.iter().filter(|r| !r.semantic).count()).unwrap_or(u32::MAX),
        );
        s.insert(
            "units_changed",
            count(&|x| !matches!(x, UnitStatus::Unchanged | UnitStatus::Renamed)),
        );
        s.insert(
            "units_unchanged",
            count(&|x| matches!(x, UnitStatus::Unchanged | UnitStatus::Renamed)),
        );
        o.insert("summary", Value::Object(s));
        Value::Object(o)
    }

    /// Canonical JSON text (RFC 8785).
    pub fn to_json(&self) -> String {
        to_canonical_string(&self.to_value())
    }

    /// Hash of the canonical JSON (`analysis` kind), hex.
    pub fn hash(&self) -> String {
        hash_value(HashKind::Analysis, &self.to_value()).to_hex()
    }

    /// Human-readable text.
    pub fn render_text(&self) -> String {
        let mut s = String::new();
        let n = self.semantic().count();
        let info = self.records.len() - n;
        if n == 0 {
            let _ = writeln!(s, "No semantic changes found.");
        } else {
            let _ = writeln!(s, "{n} semantic change(s) found.");
        }
        if info > 0 {
            let _ = writeln!(s, "{info} informational record(s) (renames, moves).");
        }
        for r in &self.records {
            let el = match (&r.element_old, &r.element_new) {
                (Some(a), Some(b)) if a.label() != b.label() => {
                    format!("{} -> {}", a.label(), b.label())
                }
                (Some(a), _) => a.label(),
                (None, Some(b)) => b.label(),
                (None, None) => String::from("?"),
            };
            let cats: Vec<&str> = r.categories.iter().map(|c| c.as_str()).collect();
            let tags: Vec<&str> = r.tags.iter().map(|t| t.as_str()).collect();
            let _ = write!(
                s,
                "\n{} {el} [{}]",
                if r.semantic { "*" } else { "-" },
                cats.join(", ")
            );
            if !tags.is_empty() {
                let _ = write!(s, " ({})", tags.join(", "));
            }
            let _ = writeln!(s);
            for e in &r.edits {
                let at = if e.at.is_empty() {
                    String::new()
                } else {
                    format!("{}: ", e.at)
                };
                let _ = writeln!(
                    s,
                    "    {at}{} -> {}",
                    e.old.as_deref().unwrap_or("(none)"),
                    e.new.as_deref().unwrap_or("(none)")
                );
            }
            if r.edits.is_empty() {
                if let Some(v) = &r.value_old {
                    let _ = writeln!(s, "    old: {v}");
                }
                if let Some(v) = &r.value_new {
                    let _ = writeln!(s, "    new: {v}");
                }
            }
            if let Some(nt) = &r.note {
                let _ = writeln!(s, "    note: {nt}");
            }
            for src in r.source_old.iter().take(3) {
                let _ = writeln!(s, "    old source: {src}");
            }
            for src in r.source_new.iter().take(3) {
                let _ = writeln!(s, "    new source: {src}");
            }
        }
        for nt in &self.notes {
            let _ = writeln!(s, "\nnote: {nt}");
        }
        s
    }
}

/// Diffs two project models (first device of each; `ANALYSIS_SPEC.md` §f).
///
/// # Errors
/// A model without a device, or LPIR that cannot be hashed.
pub fn diff(
    old: &ProjectModel,
    new: &ProjectModel,
    catalog: &Catalogue,
    opts: &DiffOptions,
) -> Result<ChangeSet, DiffError> {
    let od = old
        .project
        .devices
        .get(&old.device)
        .ok_or(DiffError::NoDevice { side: "old" })?;
    let nd = new
        .project
        .devices
        .get(&new.device)
        .ok_or(DiffError::NoDevice { side: "new" })?;
    let mut cs = diff_devices((&old.device, od), (&new.device, nd), catalog, opts)?;
    exec::execution_changes(old, new, &mut cs);
    exec::restart_only_changes(old, new, &mut cs);
    Ok(cs)
}

/// Diffs two devices.
///
/// # Errors
/// LPIR that cannot be hashed.
pub fn diff_devices(
    old: (&lp_ir::Sik, &lp_ir::Device),
    new: (&lp_ir::Sik, &lp_ir::Device),
    catalog: &Catalogue,
    opts: &DiffOptions,
) -> Result<ChangeSet, DiffError> {
    let mut e = engine::Engine::new((old.1, old.0), (new.1, new.0), catalog, opts)?;
    e.run();
    let mut units = e.units;
    units.sort();
    Ok(ChangeSet {
        records: e.records,
        units,
        renames: e.renames,
        notes: e.notes,
    })
}

/// Hook for §f.8 (vendor compare cross-check). Not implemented in M5: always `None`.
/// See `DESIGN_NOTES.md` DF-14.
pub fn vendor_cross_check(_set: &ChangeSet) -> Option<Vec<String>> {
    None
}
