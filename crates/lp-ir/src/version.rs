//! Version constants and the tool-version record of a snapshot (`IR_SPEC.md` §12, IR-35).

use std::collections::BTreeMap;

/// Value of the document `schema` field of an LPIR document (ADR-0005).
pub const LPIR_SCHEMA: &str = "lpir/1.0";

/// Canonical-form version. Any change to canonical form, hash composition or normalisation
/// rules in this crate MUST increment it (IR-35). Hashes from different versions are never
/// compared.
pub const CANON_VERSION: &str = "lpir-canon/1";

/// Analysis version (ADR-0025 condition 8, IR-35). **Bump it whenever a change to lowering,
/// linking, the project model, graph construction, slicing, diff or impact can change a
/// semantic hash (`unit.sem`, `project.sem`) or an analysis result (slice, change set,
/// verdict) for the same input files.** Stored snapshots and results carry it; a stored
/// result whose analysis version differs from the running tool is never compared or reused
/// but re-derived from the raw artefacts (`ToolVersions::hashes_comparable`). It is printed
/// in the JSON of `logicproof slice`, `diff` and `impact` and is part of the diff and impact
/// hashes. History: `lp-analysis/1` (2026-12-16) = M5 after the ADR-0025 fixes F-1..F-6
/// (uncalled units not executed, F-runtime group activation, member-granular SD operands,
/// timer result references, empty OBs, SCL `#FcName :=` return values of M5 part B);
/// `lp-analysis/2` (2026-12-16) = fixes of the holdout2 findings F-1..F-8 (L5X tag data and
/// nested Siemens start values in the model, code no declared task runs widened, handler
/// programs executing, equal protected L5X content established, IEC timer instance family,
/// startup code `restart-only`, task moves, moved statements, catalogue 2026.12.3);
/// `lp-analysis/3` (2026-12-16) = SIMATIC SD LAD/FBD networks in the documented subset
/// (contacts, coils, A/O/NOT, branches, TON; `lp-sd` SD-19) are folded precisely instead of
/// one provisional opaque op;
/// `lp-analysis/4` (2026-12-16) = L5X aliases and undeclared names: register references to
/// alias tags are rewritten to the alias's base (lp-safety SB-15; unresolvable aliases give
/// no criterion and verdict unknown), and in controller exports an undeclared name is an
/// enumeration constant only as a non-output operand of a safety instruction, otherwise
/// unresolved and widened (lp-l5x L5-14, L5-21);
/// `lp-analysis/5` (2026-12-17) = analysis coverage (ADR-0054): catalogue 2026.12.4 with
/// vendor-documented IEC counters (`CTU`/`CTD`/`CTUD` and their typed variants), `TONR`,
/// `IEC_COUNTER`/`IEC_TIMER` data blocks called as `"Db".CTU(...)`, set/reset-dominant
/// `SR`/`RS`, and `ABS`/`SQRT`/`MIN`/`MAX`/`LIMIT`/`SEL` as pure functions; a pure function
/// called with an output argument (`ENO => x`) is lowered as an unresolved call instead of
/// dropping the write; variable array indices with a proven range are lowered as guarded
/// element accesses instead of widening to every element (lp-lower L-19);
/// `lp-analysis/6` (2026-12-17) = holdout3 fixes (ADR-0057): a system instance type keeps its
/// declared name (`siemens.ctu:CTU_SINT`), so a changed instance width (`CTU_INT` ->
/// `CTU_SINT`) is a change; a unit-level change of a data block seeds every access of the
/// block (was an unmapped unit seed), and a change that cannot be placed in the graph makes
/// every function at least unknown (rule `unmapped`); a unit that only unknown code may run
/// in a task no longer gets an execution-context seed (paths through the unknown call stay
/// widened) and does not make that task a safety task;
/// `lp-analysis/7` (2026-12-18) = analysis coverage part 2 (ADR-0058): catalogue 2026.12.5 with
/// `SQR` and `MUX` (pure only when its selector `K` cannot be negative) and documented
/// `EN`/`ENO` pins of the standard functions; `ENO => x` on such a function is lowered as the
/// pure value plus a write of `x` that depends on every argument and the old `x` (was an
/// unresolved call); one write with an unprovable index no longer joins the elements of its
/// array (lp-graph G-23, holdout3 F-1: accesses of `arr[*]` are expanded to the element
/// locations the program uses, with `W(variable-index)` on their edges);
/// `lp-analysis/8` (2026-12-18) = grouped incompleteness contributors (ADR-0061): the element
/// locations an op reaches through its own access of a variable-index location `W` are listed
/// in one contributor for `W` with their names in `elements`, instead of one contributor per
/// element (lp-slice S-15). Verdicts, counts and the listed elements are unchanged.
pub const ANALYSIS_VERSION: &str = "lp-analysis/8";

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
    /// `analysis`, the lowering/analysis version ([`ANALYSIS_VERSION`]), e.g. `lp-analysis/1`.
    pub analysis: String,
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
            analysis: ANALYSIS_VERSION.to_owned(),
            components: BTreeMap::new(),
        }
    }

    /// `true` if semantic hashes of the two snapshots may be compared: same `canon`, `hash_alg`,
    /// `catalogue`, `attr_table` and `analysis` (IR-35, `ANALYSIS_SPEC.md` §f.1). Otherwise
    /// both snapshots must be re-derived from their raw artefacts with one tool version.
    pub fn hashes_comparable(&self, other: &Self) -> bool {
        self.analysis == other.analysis
            && self.canon == other.canon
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
        assert_eq!(a.analysis, ANALYSIS_VERSION);
        let mut d = a.clone();
        d.analysis = "lp-analysis/0".into();
        assert!(
            !a.hashes_comparable(&d),
            "another analysis version re-derives"
        );
    }
}
