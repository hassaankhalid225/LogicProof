//! Namespace-keyed handlers (FR-002, IR-07).
//!
//! One handler per namespace URI and version. A Siemens Openness namespace of a known family
//! with a version not in the table is "unsupported version": blocking for the file (the units
//! become opaque) unless the caller asks for the nearest supported version, which is then used
//! with `ProvisionalVersion` widening. The table holds the versions observed in
//! `docs/research/08-format-samples.md` §1.1. `StatementList/v5` was seen only in a synthetic
//! fixture (UNVERIFIED); STL is opaque anyway.

/// Common prefix of the Openness namespaces.
pub const BASE: &str = "http://www.siemens.com/automation/Openness/SW/";

/// A namespace family.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Family {
    /// `Interface/vN`: block interfaces.
    Interface,
    /// `NetworkSource/FlgNet/vN`: LAD/FBD graphs.
    FlgNet,
    /// `NetworkSource/StructuredText/vN`: SCL token streams.
    StructuredText,
    /// `NetworkSource/StatementList/vN`: STL (opaque).
    StatementList,
    /// `NetworkSource/Graph/vN`: GRAPH sequencers (opaque).
    Graph,
}

impl Family {
    const fn path(self) -> &'static str {
        match self {
            Self::Interface => "Interface/v",
            Self::FlgNet => "NetworkSource/FlgNet/v",
            Self::StructuredText => "NetworkSource/StructuredText/v",
            Self::StatementList => "NetworkSource/StatementList/v",
            Self::Graph => "NetworkSource/Graph/v",
        }
    }

    const ALL: [Self; 5] = [
        Self::Interface,
        Self::FlgNet,
        Self::StructuredText,
        Self::StatementList,
        Self::Graph,
    ];
}

/// A handler: one supported namespace URI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Handler {
    /// The namespace URI.
    pub uri: &'static str,
    /// Its family.
    pub family: Family,
    /// Its version number.
    pub version: u32,
}

macro_rules! handlers {
    ($($fam:ident $path:literal $v:literal),* $(,)?) => {
        /// The supported namespaces.
        pub const HANDLERS: &[Handler] = &[
            $(Handler {
                uri: concat!("http://www.siemens.com/automation/Openness/SW/", $path, $v),
                family: Family::$fam,
                version: $v,
            }),*
        ];
    };
}

handlers! {
    Interface "Interface/v" 3,
    Interface "Interface/v" 4,
    Interface "Interface/v" 5,
    FlgNet "NetworkSource/FlgNet/v" 3,
    FlgNet "NetworkSource/FlgNet/v" 4,
    FlgNet "NetworkSource/FlgNet/v" 5,
    StructuredText "NetworkSource/StructuredText/v" 2,
    StructuredText "NetworkSource/StructuredText/v" 3,
    StructuredText "NetworkSource/StructuredText/v" 4,
    StatementList "NetworkSource/StatementList/v" 5,
    Graph "NetworkSource/Graph/v" 4,
}

/// How a namespace URI classifies.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NsMatch {
    /// A supported handler.
    Supported(&'static Handler),
    /// A known family with an unsupported version (as written after `v`).
    Unsupported {
        /// Family.
        family: Family,
        /// Version text.
        version: String,
    },
    /// Not an Openness namespace this reader knows (or none).
    Foreign,
}

/// Classifies a namespace URI.
pub fn classify(uri: Option<&str>) -> NsMatch {
    let Some(uri) = uri else {
        return NsMatch::Foreign;
    };
    if let Some(h) = HANDLERS.iter().find(|h| h.uri == uri) {
        return NsMatch::Supported(h);
    }
    let Some(rest) = uri.strip_prefix(BASE) else {
        return NsMatch::Foreign;
    };
    for family in Family::ALL {
        if let Some(v) = rest.strip_prefix(family.path()) {
            return NsMatch::Unsupported {
                family,
                version: v.chars().take(32).collect(),
            };
        }
    }
    NsMatch::Foreign
}

/// The supported handler of `family` whose version is nearest to `version` (ties: the
/// higher one). `None` if the version is not a number.
pub fn nearest(family: Family, version: &str) -> Option<&'static Handler> {
    let v: u32 = version.parse().ok()?;
    HANDLERS
        .iter()
        .filter(|h| h.family == family)
        .min_by_key(|h| (h.version.abs_diff(v), std::cmp::Reverse(h.version)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification() {
        let u = "http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v4";
        assert!(matches!(classify(Some(u)), NsMatch::Supported(h) if h.version == 4));
        let u9 = "http://www.siemens.com/automation/Openness/SW/NetworkSource/FlgNet/v9";
        assert_eq!(
            classify(Some(u9)),
            NsMatch::Unsupported {
                family: Family::FlgNet,
                version: "9".to_owned()
            }
        );
        assert_eq!(classify(Some("urn:other")), NsMatch::Foreign);
        assert_eq!(classify(None), NsMatch::Foreign);
        assert_eq!(nearest(Family::FlgNet, "9").map(|h| h.version), Some(5));
        assert_eq!(
            nearest(Family::StructuredText, "1").map(|h| h.version),
            Some(2)
        );
        assert!(nearest(Family::FlgNet, "x").is_none());
    }
}
