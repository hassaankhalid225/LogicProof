//! Facts with provenance (`IR_SPEC.md` §3.2): a value that is either known, with its source,
//! or explicitly unknown with a reason. Unknown is never replaced by a guessed value (IR-06).

use crate::provenance::SourceRef;

/// Where a known fact came from (`IR_SPEC.md` §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FactSource {
    /// Read from the vendor export.
    Export,
    /// Supplied by the export agent.
    Agent,
    /// Entered or confirmed by a user.
    User,
    /// Taken from the instruction catalogue.
    Catalogue,
    /// Inferred by LogicProof; shown as such in evidence (IR-06).
    Inferred,
    /// A default value; shown as such in evidence (IR-06).
    Default,
}

impl FactSource {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Export => "export",
            Self::Agent => "agent",
            Self::User => "user",
            Self::Catalogue => "catalogue",
            Self::Inferred => "inferred",
            Self::Default => "default",
        }
    }
}

/// Reason used by constructors when a producer has not recorded a field at all.
pub const NOT_RECORDED: &str = "not-recorded";

/// A value that is known (with its source) or explicitly unknown (with a reason).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Fact<T> {
    /// The value is known.
    Known {
        /// The value.
        value: T,
        /// Where it came from (part of the semantic form).
        source: FactSource,
        /// Where in the input it came from (presentation only).
        source_ref: Option<Box<SourceRef>>,
    },
    /// The value is not known. Analysis applies the field's conservative rule (IR-06).
    Unknown {
        /// Why it is unknown (a short code such as `not-in-export`).
        reason: String,
    },
}

impl<T> Fact<T> {
    /// A known value from the given source.
    pub fn known(value: T, source: FactSource) -> Self {
        Self::Known {
            value,
            source,
            source_ref: None,
        }
    }

    /// A known value read from the export.
    pub fn exported(value: T) -> Self {
        Self::known(value, FactSource::Export)
    }

    /// An unknown value with a reason.
    pub fn unknown(reason: impl Into<String>) -> Self {
        Self::Unknown {
            reason: reason.into(),
        }
    }

    /// Unknown with reason [`NOT_RECORDED`]: the producer did not set this field.
    pub fn not_recorded() -> Self {
        Self::unknown(NOT_RECORDED)
    }

    /// Attaches a source reference to a known value (no effect on unknown values).
    #[must_use]
    pub fn with_ref(self, source_ref: SourceRef) -> Self {
        match self {
            Self::Known { value, source, .. } => Self::Known {
                value,
                source,
                source_ref: Some(Box::new(source_ref)),
            },
            unknown @ Self::Unknown { .. } => unknown,
        }
    }

    /// The value, if known.
    pub fn value(&self) -> Option<&T> {
        match self {
            Self::Known { value, .. } => Some(value),
            Self::Unknown { .. } => None,
        }
    }

    /// `true` if the value is known.
    pub fn is_known(&self) -> bool {
        matches!(self, Self::Known { .. })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fact_accessors() {
        let f = Fact::exported(5_i64);
        assert!(f.is_known());
        assert_eq!(f.value(), Some(&5));
        let u: Fact<i64> = Fact::not_recorded();
        assert!(!u.is_known());
        assert_eq!(u.value(), None);
        assert_eq!(
            u,
            Fact::Unknown {
                reason: NOT_RECORDED.into()
            }
        );
        assert_eq!(FactSource::Inferred.as_str(), "inferred");
    }
}
