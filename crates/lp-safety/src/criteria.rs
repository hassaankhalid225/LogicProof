//! Slicing criteria from the confirmed register and from the boundary (`ANALYSIS_SPEC.md`
//! §c.2: K1, K2, K4).
//!
//! The shape is the interface agreed with `lp-slice` (`Criterion { id, locations, kind }`);
//! `lp-slice` did not define it yet when this was written, so it is defined here and the lead
//! reconciles (`DESIGN_NOTES.md` SB-10).
//!
//! Only **confirmed** safety functions produce criteria. Drafts and rejected functions never
//! do (FR-022), and a confirmed function with a reference that does not resolve produces none
//! (fail closed: a criterion with a missing location would silently shrink the slice).

use std::collections::BTreeSet;

use lp_canon::{Object, Value};
use lp_ir::{Diagnostic, Form, Location, Severity, ToCanonical};

use crate::boundary::Boundary;
use crate::refs::Resolver;
use crate::register::{Register, Status};

/// Id of the boundary criteria (not a safety function id: `$` is not allowed in ids).
pub const BOUNDARY_ID: &str = "$boundary";

/// What a criterion's locations are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CriterionKind {
    /// K1: outputs of a confirmed safety function (backward slice seeds).
    SafetyOutput,
    /// Inputs of a confirmed safety function (forward slice / feeder seeds).
    SafetyInput,
    /// K4: standard data read by the safety program (`B`, §c.3). The slicer seeds the read
    /// ops of these locations inside F-units (§e).
    StandardTagReadBySafety,
    /// K2: F-I/O outputs and standard data written by safety code (orphan detection,
    /// FR-023). Proposed addition to the agreed interface.
    SafetyDomainOutput,
}

impl CriterionKind {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SafetyOutput => "safety-output",
            Self::SafetyInput => "safety-input",
            Self::StandardTagReadBySafety => "standard-tag-read-by-safety",
            Self::SafetyDomainOutput => "safety-domain-output",
        }
    }
}

/// A slicing criterion.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Criterion {
    /// Safety-function id (or [`BOUNDARY_ID`]).
    pub id: String,
    /// Locations, sorted and without duplicates.
    pub locations: Vec<Location>,
    /// Kind.
    pub kind: CriterionKind,
}

impl Criterion {
    /// The canonical JSON form.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("id", self.id.as_str());
        o.insert("kind", self.kind.as_str());
        o.insert(
            "locations",
            Value::Array(
                self.locations
                    .iter()
                    .map(|l| l.to_canonical(Form::Semantic))
                    .collect(),
            ),
        );
        Value::Object(o)
    }
}

fn criterion(id: &str, kind: CriterionKind, locs: BTreeSet<Location>) -> Option<Criterion> {
    (!locs.is_empty()).then(|| Criterion {
        id: id.to_owned(),
        locations: locs.into_iter().collect(),
        kind,
    })
}

/// Criteria of the confirmed safety functions, sorted by id then kind. Unresolved references
/// of a confirmed function give a blocking diagnostic and no criteria for that function.
pub fn from_register(
    register: &Register,
    resolver: &Resolver<'_>,
) -> (Vec<Criterion>, Vec<Diagnostic>) {
    let mut out = Vec::new();
    let mut diags = Vec::new();
    let mut sfs: Vec<_> = register
        .safety_functions
        .iter()
        .filter(|s| s.status == Status::Confirmed)
        .collect();
    sfs.sort_by(|a, b| a.id.cmp(&b.id));
    for sf in sfs {
        let mut errors = Vec::new();
        let mut resolve = |list: &[crate::register::Signal]| -> BTreeSet<Location> {
            list.iter()
                .filter_map(|s| match resolver.resolve_text(&s.reference) {
                    Ok(r) => Some(r.location),
                    Err(e) => {
                        errors.push(format!("{} ({})", s.reference, e.message()));
                        None
                    }
                })
                .collect()
        };
        let outputs = resolve(&sf.outputs);
        let inputs = resolve(&sf.inputs);
        if !errors.is_empty() {
            diags.push(Diagnostic {
                code: "criteria.unresolved-ref".to_owned(),
                severity: Severity::Blocking,
                message: format!(
                    "{}: no criteria produced; references do not resolve: {}",
                    sf.id,
                    errors.join("; ")
                ),
                source: None,
            });
            continue;
        }
        out.extend(criterion(&sf.id, CriterionKind::SafetyOutput, outputs));
        out.extend(criterion(&sf.id, CriterionKind::SafetyInput, inputs));
    }
    (out, diags)
}

/// Criteria from the boundary alone (K2 and K4), id [`BOUNDARY_ID`].
pub fn from_boundary(boundary: &Boundary) -> Vec<Criterion> {
    let model_dev_tag = |s: &lp_ir::Sik| Location::decl(s.clone(), &[]);
    let mut k2: BTreeSet<Location> = boundary.outputs().map(|(s, _)| model_dev_tag(s)).collect();
    k2.extend(boundary.safety_writes_to_standard.keys().cloned());
    let k4: BTreeSet<Location> = boundary
        .standard_reads
        .keys()
        .filter(|k| k.frame.is_none())
        .map(|k| k.location.clone())
        .collect();
    let mut out = Vec::new();
    out.extend(criterion(
        BOUNDARY_ID,
        CriterionKind::StandardTagReadBySafety,
        k4,
    ));
    out.extend(criterion(
        BOUNDARY_ID,
        CriterionKind::SafetyDomainOutput,
        k2,
    ));
    out
}

/// The criteria as a canonical JSON array.
pub fn to_value(criteria: &[Criterion]) -> Value {
    Value::Array(criteria.iter().map(Criterion::to_value).collect())
}
