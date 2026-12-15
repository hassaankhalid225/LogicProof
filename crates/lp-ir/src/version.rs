//! Version constants and the tool-version record of a snapshot (`IR_SPEC.md` §12, IR-35).

use std::collections::BTreeMap;

/// Value of the document `schema` field of an LPIR document (ADR-0005).
pub const LPIR_SCHEMA: &str = "lpir/1.0";

/// Canonical-form version. Any change to canonical form, hash composition or normalisation
/// rules in this crate MUST increment it (IR-35). Hashes from different versions are never
/// compared.
pub const CANON_VERSION: &str = "lpir-canon/1";

/// Hash algorithm name, spelled as the manifest `alg` field (ADR-0005).
pub const HASH_ALG: &str = "sha256";

/// Version of the elementary type-name → kind table in
/// [`ElementaryKind::from_type_name`](crate::ElementaryKind::from_type_name) (IR-10).
pub const ELEMENTARY_KIND_TABLE: &str = "lpir-elem/1";

/// The versions that produced a snapshot (IR-35). Part of the snapshot document, never part of
/// a semantic hash.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ToolVersions {
    /// `lpir_schema`, e.g. `lpir/1.0`.
    pub lpir_schema: String,
    /// `canon`, e.g. `lpir-canon/1`.
    pub canon: String,
    /// `catalogue`, the instruction catalogue version, e.g. `2026.12.0`.
    pub catalogue: String,
    /// `attr_table`, the attribute-class table version.
    pub attr_table: String,
    /// `hash_alg`, e.g. `sha256`.
    pub hash_alg: String,
    /// Other component versions (parser, folder, ...), by component name.
    pub components: BTreeMap<String, String>,
}

impl ToolVersions {
    /// Versions of this build of `lp-ir` plus the given catalogue and attribute-table versions.
    pub fn current(catalogue: impl Into<String>, attr_table: impl Into<String>) -> Self {
        Self {
            lpir_schema: LPIR_SCHEMA.to_owned(),
            canon: CANON_VERSION.to_owned(),
            catalogue: catalogue.into(),
            attr_table: attr_table.into(),
            hash_alg: HASH_ALG.to_owned(),
            components: BTreeMap::new(),
        }
    }

    /// `true` if semantic hashes of the two snapshots may be compared: same `canon`, `hash_alg`,
    /// `catalogue` and `attr_table` (IR-35, `ANALYSIS_SPEC.md` §f.1). Otherwise both snapshots
    /// must be re-derived from their raw artefacts with one tool version.
    pub fn hashes_comparable(&self, other: &Self) -> bool {
        self.canon == other.canon
            && self.hash_alg == other.hash_alg
            && self.catalogue == other.catalogue
            && self.attr_table == other.attr_table
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_versions_and_comparability() {
        let a = ToolVersions::current("2026.12.0", "attr/1");
        assert_eq!(a.lpir_schema, "lpir/1.0");
        assert_eq!(a.canon, "lpir-canon/1");
        assert_eq!(a.hash_alg, "sha256");
        let mut b = a.clone();
        b.components.insert("parser".into(), "0.1.0".into());
        assert!(a.hashes_comparable(&b), "component versions do not matter");
        b.canon = "lpir-canon/2".into();
        assert!(!a.hashes_comparable(&b));
        let c = ToolVersions::current("2027.1.0", "attr/1");
        assert!(!a.hashes_comparable(&c));
    }
}
