//! Slicing criteria (`ANALYSIS_SPEC.md` §c.2). The canonical definition: `lp-safety` produces
//! them from the confirmed register and the boundary and re-exports these types.

use lp_canon::{Object, Value};
use lp_ir::{Form, Location, ToCanonical};

/// What a criterion's locations are, and so which nodes seed the slice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CriterionKind {
    /// K1: outputs of a confirmed safety function (backward slice from every definition of
    /// the location, its end-of-scan value and its process-image output).
    SafetyOutput,
    /// Inputs of a confirmed safety function (forward slice from the input's value sources).
    SafetyInput,
    /// K4: standard data read by the safety program (`B`, §c.3). The slice is seeded at the
    /// read ops of these locations inside F-units (§e).
    StandardTagReadBySafety,
    /// K2: F-I/O outputs and standard data written by safety code (orphan detection,
    /// FR-023). Seeded like [`CriterionKind::SafetyOutput`].
    SafetyDomainOutput,
}

impl CriterionKind {
    /// Every kind.
    pub const ALL: [Self; 4] = [
        Self::SafetyOutput,
        Self::SafetyInput,
        Self::StandardTagReadBySafety,
        Self::SafetyDomainOutput,
    ];

    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::SafetyOutput => "safety-output",
            Self::SafetyInput => "safety-input",
            Self::StandardTagReadBySafety => "standard-tag-read-by-safety",
            Self::SafetyDomainOutput => "safety-domain-output",
        }
    }

    /// Parses the canonical spelling.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.as_str() == s)
    }

    /// `true` for kinds sliced forward.
    pub const fn is_forward(self) -> bool {
        matches!(self, Self::SafetyInput)
    }
}

/// A slicing criterion.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Criterion {
    /// Safety-function id (or `$boundary` for boundary-wide criteria).
    pub id: String,
    /// Locations (lp-ir form, global roots), sorted and without duplicates.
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
