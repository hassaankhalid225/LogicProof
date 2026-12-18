//! Impact verdicts per confirmed safety function: affected / not affected / unknown
//! (`ANALYSIS_SPEC.md` §g; FR-035..FR-037).
//!
//! Inputs: both project models, the change set of `lp-diff`, the confirmed register and the
//! slicing mode (default `ci+refine`). For each version the change seeds (§f.7) are mapped to
//! ScanDG nodes and the backward slice of each function's outputs is searched for them
//! (rules V1..V5, §g.3). **Unknown is never reported as not affected** (AN-08).
//!
//! The report also lists unchanged units on a path from a change to a function (§g.4),
//! F-units reached by a change but by no mapped output, input-set changes (§g.6) and, once,
//! the calls of unknown code that limit verdicts (ADR-0024 condition 3a). LogicProof is
//! decision support: the report flags and explains, a person reviews the evidence. Design
//! decisions are in `DESIGN_NOTES.md` (IM-xx).
#![forbid(unsafe_code)]
#![allow(
    clippy::many_single_char_names,
    reason = "graph code follows the spec notation (g, n, e, r)"
)]

// The oracle tests share the integration tests' helpers, which name this crate.
#[cfg(test)]
extern crate self as lp_impact;
#[cfg(test)]
#[path = "../tests/common/mod.rs"]
mod common;

mod analyse;
#[cfg(test)]
mod analyse_oracle;
mod map;
#[cfg(test)]
mod qualifier_tests;
pub mod reconcile;
pub mod scope;
#[cfg(test)]
mod size_limit_tests;
pub mod trace;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::{HashKind, Object, Value, hash_value, to_canonical_string};
use lp_catalog::Catalogue;
use lp_diff::{ChangeSet, Renames, Tag, UnitStatus};
use lp_graph::{BitSet, GraphError, GraphOptions, Mode, NodeKind, ScanDg};
use lp_ir::{Body, ContentStatus, Location, Root, Sik};
use lp_model::ProjectModel;
use lp_model::calls::Target;
use lp_safety::refs::{RefError, Resolver};
use lp_safety::register::{Register, Status};
use lp_slice::{ContributorKind, Criterion, CriterionKind, Incompleteness, SliceMode, WitnessTree};

use analyse::{
    Assessed, Prepared, SideResult, assess, explain, forward, forward_all, forward_unwidened,
    ops_subset,
};
pub use map::{SeedMap, Side, map_seeds, seed_text};

/// Schema identifier of the impact JSON.
pub const SCHEMA: &str = "logicproof.impact/1";

/// Options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactOptions {
    /// Slicing mode (default `ci+refine`).
    pub mode: SliceMode,
    /// Graph construction options (the mode field is set per graph).
    pub graph: GraphOptions,
    /// Invisible-content units whose unchanged status a person attested (V4 hook,
    /// `DESIGN_NOTES.md` IM-07), by SIK or name.
    pub attested_unchanged: BTreeSet<String>,
    /// Invisible-content units whose unchanged status another source of §g.3 establishes
    /// (the vendor compare list, `reconcile` RC-07), by SIK or name → the source as shown in
    /// the report (`DESIGN_NOTES.md` RC-07).
    pub unchanged_evidence: BTreeMap<String, String>,
    /// Safety rule checks to run on the new version (`lp-rules`, ADR-0036); `None`: no rule
    /// checks, and the report has no `rules` member.
    pub rules: Option<RuleOptions>,
}

/// Options of the safety rule checks (`lp-rules`). The checks only flag: their findings never
/// change a verdict (`DESIGN_NOTES.md` IM-21).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuleOptions {
    /// The hints file the analysis used: the safety boundary of the new version is computed
    /// with it, and `external_access` gives the writability RC-01 needs.
    pub hints: lp_safety::Hints,
}

impl Default for ImpactOptions {
    fn default() -> Self {
        Self {
            mode: SliceMode::CiRefine,
            graph: GraphOptions::default(),
            attested_unchanged: BTreeSet::new(),
            unchanged_evidence: BTreeMap::new(),
            rules: None,
        }
    }
}

/// Errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImpactError {
    /// Graph construction failed (fails closed).
    Graph {
        /// Version.
        side: Side,
        /// The error.
        error: GraphError,
    },
    /// The built-in rule set does not load (a build defect).
    Rules(String),
}

impl std::fmt::Display for ImpactError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Graph { side, error } => write!(f, "{} version: {error}", side.as_str()),
            Self::Rules(e) => write!(f, "rule set: {e}"),
        }
    }
}

impl std::error::Error for ImpactError {}

/// Verdict (`ANALYSIS_SPEC.md` §g.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Verdict {
    /// A path from a change to the function's outputs exists that is not widened.
    Affected,
    /// The analysis cannot decide; never shown as not affected.
    Unknown,
    /// No path from any change to the function's outputs.
    NotAffected,
}

impl Verdict {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Affected => "affected",
            Self::Unknown => "unknown",
            Self::NotAffected => "not affected",
        }
    }
}

/// Qualifier of an *affected* verdict (§g.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Qualifier {
    /// Only start values / retain flags changed on every path.
    RestartOnly,
    /// Only a timer preset changed on every path.
    Timing,
    /// Every path merges call contexts (`ci` mode).
    ContextMerged,
    /// Every path goes through an instruction whose pin-level semantics is `UNVERIFIED`.
    Coarse,
}

impl Qualifier {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::RestartOnly => "restart-only",
            Self::Timing => "timing",
            Self::ContextMerged => "context-merged",
            Self::Coarse => "coarse",
        }
    }
}

/// The verdict of one safety function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionImpact {
    /// Function id.
    pub id: String,
    /// Function name.
    pub name: String,
    /// Verdict.
    pub verdict: Verdict,
    /// Qualifiers (affected only).
    pub qualifiers: BTreeSet<Qualifier>,
    /// The rule that decided (`V1` .. `V5`, `device`), with a short code.
    pub rule: String,
    /// Explanation text.
    pub reason: String,
    /// Ids of the change records on a decisive path.
    pub changes: Vec<String>,
    /// Explanation path: version and rendered hops.
    pub path: Option<(Side, Vec<String>)>,
    /// Graph mode used per version (`ci`, `is`).
    pub modes: BTreeMap<Side, &'static str>,
    /// Inputs that reach the function only in the new version (§g.6).
    pub inputs_added: Vec<String>,
    /// Inputs that reach the function only in the old version (§g.6).
    pub inputs_removed: Vec<String>,
    /// Notes (unmatched criterion locations, refinement fallbacks).
    pub notes: Vec<String>,
    /// `V3` only: why the paths from the changes to the function are widened, per version
    /// (lp-slice S-10, over the chop of the changes and the function's slice; IM-17).
    pub incompleteness: BTreeMap<Side, Incompleteness>,
}

/// A change whose seeds lie in units that are not called in a version (lp-model LM-18,
/// IM-16): the change cannot execute there. Shown as "changed but not called".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCalled {
    /// Change record id.
    pub change: String,
    /// Element label of the record.
    pub element: String,
    /// Names of the not-called units, per version.
    pub units: BTreeMap<Side, BTreeSet<String>>,
}

/// An unchanged unit on a path from a change to a function (§g.4, FR-037).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnchangedAffected {
    /// Unit SIK (new version).
    pub unit: Sik,
    /// Unit name.
    pub name: String,
    /// F-unit.
    pub f_unit: bool,
    /// Functions whose chop contains the unit.
    pub functions: BTreeSet<String>,
    /// One explanation path through the unit: version and rendered hops.
    pub path: Option<(Side, Vec<String>)>,
}

/// An invisible-content unit whose unchanged status is established (§g.3 V4), with the
/// sources that establish it (IM-07, RC-07).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnchangedStatus {
    /// Unit name.
    pub name: String,
    /// Unit SIKs (either version).
    pub units: BTreeSet<Sik>,
    /// Sources (user attestation, vendor compare ...), as shown in the evidence.
    pub sources: BTreeSet<String>,
}

/// The impact report.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImpactReport {
    /// Mode requested.
    pub mode: SliceMode,
    /// The change set.
    pub changes: ChangeSet,
    /// Verdicts of the confirmed functions, by id.
    pub functions: Vec<FunctionImpact>,
    /// Functions not analysed (draft, rejected), as `id (status)`.
    pub not_analysed: Vec<String>,
    /// Unchanged but affected units; F-units first.
    pub unchanged_affected: Vec<UnchangedAffected>,
    /// F-units reached by a change but reaching no mapped output (possible mapping gap).
    pub reached_no_output: Vec<String>,
    /// Calls of unknown code (ADR-0024 condition 3a): text → versions.
    pub incomplete: BTreeMap<String, BTreeSet<Side>>,
    /// Seeds that map to no graph node (seeds inside not-called units are under
    /// `not_called` instead).
    pub unmapped_seeds: BTreeSet<String>,
    /// Changes inside units that are not called in a version (IM-16).
    pub not_called: Vec<NotCalled>,
    /// Invisible-content units whose unchanged status a source establishes (IM-07, RC-07),
    /// by name. Empty unless an attestation or vendor-compare evidence is given; then the
    /// JSON has `unchanged_status`.
    pub unchanged_status: Vec<UnchangedStatus>,
    /// Safety rule checks on the new version (`lp-rules`), when requested
    /// ([`ImpactOptions::rules`]); then the JSON has `rules`. Never an input of a verdict.
    pub rules: Option<lp_rules::RuleReport>,
    /// Traceability graph per analysed function (FR-055, `DESIGN_NOTES.md` IM-23). A view
    /// derived from the verdicts' slices and paths: not part of [`ImpactReport::to_value`] or
    /// its hash; its own JSON is [`ImpactReport::trace_value`].
    pub trace: trace::TraceSet,
    /// The graph size settings, when they are not the defaults (ADR-0060, IM-29); then the
    /// JSON has `limits`.
    pub limits: Option<lp_graph::GraphLimits>,
}

/// Output locations (or the resolution error) per function id.
type Resolved = BTreeMap<String, Result<Vec<Location>, String>>;

/// Resolution of one function's outputs in one version, and the functions with an output
/// that names an alias whose base cannot be resolved (lp-safety SB-15). Those stay
/// unresolved (V1): they are never mapped from the other version.
fn resolve(register: &Register, model: &ProjectModel) -> (Resolved, BTreeSet<String>) {
    let r = Resolver::new(model);
    let mut out = BTreeMap::new();
    let mut alias_unresolved = BTreeSet::new();
    for sf in register
        .safety_functions
        .iter()
        .filter(|s| s.status == Status::Confirmed)
    {
        let mut locs = BTreeSet::new();
        let mut errors = Vec::new();
        for s in &sf.outputs {
            match r.resolve_text(&s.reference) {
                Ok(x) => {
                    locs.insert(x.location);
                }
                Err(e) => {
                    if matches!(e, RefError::AliasUnresolved(_)) {
                        alias_unresolved.insert(sf.id.clone());
                    }
                    errors.push(format!("{} ({})", s.reference, e.message()));
                }
            }
        }
        let v = if !errors.is_empty() {
            Err(errors.join("; "))
        } else if locs.is_empty() {
            Err("no outputs in the register".to_owned())
        } else {
            Ok(locs.into_iter().collect())
        };
        out.insert(sf.id.clone(), v);
    }
    (out, alias_unresolved)
}

/// Maps an old location to the new version's names (renames), and back.
fn inverse(r: &Renames) -> Renames {
    let mut inv = Renames::default();
    for (a, b) in &r.units {
        inv.units.insert(b.clone(), a.clone());
    }
    for (a, b) in &r.tags {
        inv.tags.insert(b.clone(), a.clone());
    }
    for (u, m) in &r.members {
        let nu = r.unit(u);
        let e = inv.members.entry(nu).or_default();
        for (a, b) in m {
            e.insert(b.clone(), a.clone());
        }
    }
    inv
}

/// `true` if the root of `l` exists in the model's device.
fn root_exists(model: &ProjectModel, l: &Location) -> bool {
    let Some(dev) = model.project.devices.get(&model.device) else {
        return false;
    };
    match &l.root {
        Root::Decl { sik } => dev.tags.contains_key(sik),
        Root::Db { sik } => dev.units.contains_key(sik),
        _ => true,
    }
}

/// Graphs and seeds of one version.
struct Version<'a> {
    side: Side,
    model: &'a ProjectModel,
    extra: Vec<Location>,
    ci: ScanDg,
    ci_seeds: SeedMap,
    /// Per-graph tables of the ci graph (IM-25).
    ci_prep: Prepared,
    is: Option<(ScanDg, SeedMap, Prepared)>,
    /// The ci op id of every op of the is graph (AN-03).
    is_to_ci: Vec<u32>,
    invisible: BTreeSet<Sik>,
    /// Invisible units whose unchanged status is established: SIK → (name, sources).
    established: BTreeMap<Sik, (String, BTreeSet<String>)>,
    /// The ci graph and its tables were freed: nothing reads them any more (ADR-0050).
    ci_released: bool,
    /// The is graph was refused as too large (ADR-0059): it is not built again.
    is_refused: Option<GraphError>,
}

impl<'a> Version<'a> {
    fn new(
        side: Side,
        model: &'a ProjectModel,
        extra: Vec<Location>,
        catalog: &Catalogue,
        changes: &ChangeSet,
        opts: &ImpactOptions,
        signature: &BTreeMap<Sik, String>,
    ) -> Result<Self, ImpactError> {
        let g = GraphOptions {
            mode: Mode::Ci,
            ..opts.graph.clone()
        };
        let ci = ScanDg::build(model, catalog, &g, &extra)
            .map_err(|error| ImpactError::Graph { side, error })?;
        let ci_seeds = map_seeds(&ci, changes, side);
        let mut invisible = BTreeSet::new();
        let mut established = BTreeMap::new();
        if let Some(dev) = model.project.devices.get(&model.device) {
            for (sik, u) in &dev.units {
                if let Some(Body::Opaque(o)) = &u.body
                    && o.content_status == ContentStatus::Invisible
                {
                    let mut sources = unchanged_sources(opts, sik, &u.name);
                    if let Some(src) = signature.get(sik) {
                        sources.insert(src.clone());
                    }
                    if sources.is_empty() {
                        invisible.insert(sik.clone());
                    } else {
                        established.insert(sik.clone(), (u.name.clone(), sources));
                    }
                }
            }
        }
        let ci_prep = Prepared::new(&ci, &invisible, renames_of(side, changes));
        Ok(Self {
            side,
            model,
            extra,
            ci,
            ci_seeds,
            ci_prep,
            is: None,
            is_to_ci: Vec::new(),
            invisible,
            established,
            ci_released: false,
            is_refused: None,
        })
    }

    /// Whether [`Self::graph`] answers `mode` with the ci graph.
    const fn reads_ci(&self, mode: Mode) -> bool {
        !matches!((mode, &self.is), (Mode::Is, Some(_)))
    }

    /// Frees the ci graph and its tables if none of `modes` reads them (ADR-0050): called once
    /// the only passes left are those that read the graphs of the modes the verdicts used.
    fn release_ci_unless(&mut self, mut modes: impl Iterator<Item = Mode>) {
        if modes.any(|m| self.reads_ci(m)) {
            return;
        }
        self.ci = ScanDg::empty(Mode::Ci);
        self.ci_prep = Prepared::default();
        self.is_to_ci = Vec::new();
        self.ci_released = true;
    }

    fn ensure_is(
        &mut self,
        catalog: &Catalogue,
        changes: &ChangeSet,
        opts: &ImpactOptions,
    ) -> Result<(), ImpactError> {
        let side = self.side;
        if let Some(error) = &self.is_refused {
            return Err(ImpactError::Graph {
                side,
                error: error.clone(),
            });
        }
        if self.is.is_none() {
            let g = GraphOptions {
                mode: Mode::Is,
                ..opts.graph.clone()
            };
            let is = ScanDg::build(self.model, catalog, &g, &self.extra).map_err(|error| {
                if matches!(error, GraphError::TooLarge { .. }) {
                    self.is_refused = Some(error.clone());
                }
                ImpactError::Graph { side, error }
            })?;
            let seeds = map_seeds(&is, changes, side);
            let prep = Prepared::new(&is, &self.invisible, renames_of(side, changes));
            self.is_to_ci = prep.op_map(&is, &self.ci_prep, &self.ci);
            self.is = Some((is, seeds, prep));
        }
        Ok(())
    }

    fn graph(&self, mode: Mode) -> (&ScanDg, &SeedMap) {
        debug_assert!(
            !(self.ci_released && self.reads_ci(mode)),
            "the ci graph is read after it was released"
        );
        match (mode, &self.is) {
            (Mode::Is, Some((g, s, _))) => (g, s),
            _ => (&self.ci, &self.ci_seeds),
        }
    }

    fn prepared(&self, mode: Mode) -> &Prepared {
        debug_assert!(
            !(self.ci_released && self.reads_ci(mode)),
            "the ci tables are read after they were released"
        );
        match (mode, &self.is) {
            (Mode::Is, Some((_, _, p))) => p,
            _ => &self.ci_prep,
        }
    }
}

/// The renames that map a version's locations to new names: the old version's only (the
/// input ids of §g.6 compare in new names).
const fn renames_of(side: Side, changes: &ChangeSet) -> Option<&Renames> {
    match side {
        Side::Old => Some(&changes.renames),
        Side::New => None,
    }
}

/// The sources that establish the unchanged status of an invisible unit (§g.3 V4): a user
/// attestation (IM-07) or other evidence such as the vendor compare list (RC-07).
fn unchanged_sources(opts: &ImpactOptions, sik: &Sik, name: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if opts.attested_unchanged.contains(sik.as_str()) || opts.attested_unchanged.contains(name) {
        out.insert(String::from("user attestation"));
    }
    for key in [sik.as_str(), name] {
        if let Some(src) = opts.unchanged_evidence.get(key) {
            out.insert(src.clone());
        }
    }
    out
}

/// A unit named for an explanation (holdout2 F-2): its name, kind, program (L5X routines) and
/// safety class, from the new version if it exists there, else the old one. Example:
/// `secret (ROUTINE of program STD, class standard)`. The class is stated, not used: whether
/// standard code can write safety-class data (GuardLogix) is UNVERIFIED (ADR-0028, L-45), so
/// the opaque body still widens to every location.
fn unit_label(old: &ProjectModel, new: &ProjectModel, sik: &Sik) -> String {
    let name = lp_diff::sik_name(sik.as_str());
    let unit = [new, old].into_iter().find_map(|m| {
        m.project
            .devices
            .get(&m.device)
            .and_then(|d| d.units.get(sik))
    });
    let Some(u) = unit else {
        return name;
    };
    let program = u
        .attributes
        .get("l5x.program")
        .map(|a| format!(" of program {}", a.value))
        .unwrap_or_default();
    format!(
        "{name} ({}{program}, class {})",
        u.kind.as_str(),
        u.safety.class.as_str()
    )
}

/// Invisible-content units whose unchanged status the exports themselves establish (§g.3 V4,
/// `DESIGN_NOTES.md` IM-19): the unit has the same SIK in both versions, invisible content in
/// both, an equal non-empty L5X `SignatureID`, an equal SHA-256 of the encoded content
/// (`l5x.encoded-sha256`, recorded by lp-l5x without decoding) and an equal `unit.sem`
/// (interface and semantic attributes). Stricter than an equal `SignatureID` alone: a blob
/// that changed under an equal `SignatureID` stays unknown. SIK → source text.
fn signature_unchanged(old: &ProjectModel, new: &ProjectModel) -> BTreeMap<Sik, String> {
    let mut out = BTreeMap::new();
    let (Some(dold), Some(dnew)) = (
        old.project.devices.get(&old.device),
        new.project.devices.get(&new.device),
    ) else {
        return out;
    };
    let invisible = |u: &lp_ir::Unit| matches!(&u.body, Some(Body::Opaque(o)) if o.content_status == ContentStatus::Invisible);
    for (sik, uo) in &dold.units {
        let Some(un) = dnew.units.get(sik) else {
            continue;
        };
        if !invisible(uo) || !invisible(un) {
            continue;
        }
        let attr = |u: &lp_ir::Unit, k: &str| {
            u.attributes
                .get(k)
                .map(|a| a.value.clone())
                .filter(|v| !v.is_empty())
        };
        let (Some(so), Some(sn)) = (attr(uo, "l5x.SignatureID"), attr(un, "l5x.SignatureID"))
        else {
            continue;
        };
        let (Some(eo), Some(en)) = (
            attr(uo, "l5x.encoded-sha256"),
            attr(un, "l5x.encoded-sha256"),
        ) else {
            continue;
        };
        let same_sem = matches!((uo.sem_hash(), un.sem_hash()), (Ok(a), Ok(b)) if a == b);
        if so == sn && eo == en && same_sem {
            out.insert(
                sik.clone(),
                format!("equal L5X SignatureID {so} and equal encoded content (SHA-256)"),
            );
        }
    }
    out
}

/// One function in one version: the result and the graph mode it came from.
struct Done {
    mode: Mode,
    r: SideResult,
}

/// Analyses one function in both versions with the same graph mode, so that results of
/// the two versions are comparable (§g.6). `ci+refine` (ADR-0021 D-08): the
/// instance-sensitive graphs decide when a ci result of either version depends on merged
/// contexts or reaches a change only on widened paths (`DESIGN_NOTES.md` IM-05).
#[allow(
    clippy::too_many_arguments,
    reason = "both versions with their criteria"
)]
fn analyse_both(
    vo: &mut Version<'_>,
    vn: &mut Version<'_>,
    crit_old: &Criterion,
    crit_new: &Criterion,
    catalog: &Catalogue,
    changes: &ChangeSet,
    opts: &ImpactOptions,
    notes: &mut Vec<String>,
) -> Result<(Done, Done), ImpactError> {
    #[cfg(test)]
    let first_note = notes.len();
    let out = analyse_both_new(vo, vn, crit_old, crit_new, catalog, changes, opts, notes)?;
    #[cfg(test)]
    oracle_check(
        (vo, vn),
        (crit_old, crit_new),
        changes,
        opts.mode,
        &out,
        &notes[first_note..],
    );
    Ok(out)
}

/// Runs the first version's analysis of the function next to the new one (IM-25) and panics
/// on any difference (test builds only).
#[cfg(test)]
fn oracle_check(
    (vo, vn): (&Version<'_>, &Version<'_>),
    (crit_old, crit_new): (&Criterion, &Criterion),
    changes: &ChangeSet,
    mode: SliceMode,
    out: &(Done, Done),
    notes: &[String],
) {
    fn side<'a>(v: &'a Version<'_>, changes: &'a ChangeSet) -> analyse_oracle::Side<'a> {
        analyse_oracle::Side {
            ci: (&v.ci, &v.ci_seeds),
            is: v.is.as_ref().map(|(g, s, _)| (g, s)),
            invisible: &v.invisible,
            renames: renames_of(v.side, changes),
            refused: v.is_refused.as_ref().map(|e| refused_text(v.side, e)),
        }
    }
    let (so, sn) = (side(vo, changes), side(vn, changes));
    let (o, n, oracle_notes) = analyse_oracle::analyse_both(&so, &sn, crit_old, crit_new, mode);
    assert_eq!(
        notes,
        oracle_notes.as_slice(),
        "{}: AN-03 notes",
        crit_old.id
    );
    for (what, d, v, (m, old)) in [("old", &out.0, vo, &o), ("new", &out.1, vn, &n)] {
        let what = format!("{} {what} version", crit_old.id);
        assert_eq!(d.mode, *m, "{what}: graph mode");
        analyse_oracle::assert_same(&what, &d.r, v.prepared(d.mode), old);
    }
    // AN-03 in both directions (is ⊆ ci normally holds, ci ⊆ is normally does not), against
    // the first version's sets of `OpRef`.
    for (v, crit) in [(vo, crit_old), (vn, crit_new)] {
        let Some((gi, si, pi)) = &v.is else { continue };
        let s = side(v, changes);
        let c = analyse_oracle::analyse(&v.ci, crit, &v.ci_seeds, s.invisible, s.renames);
        let i = analyse_oracle::analyse(gi, crit, si, s.invisible, s.renames);
        assert_eq!(
            ops_subset(pi, &i.back_all, &v.ci_prep, &c.back_all, &v.is_to_ci),
            i.back_ops.is_subset(&c.back_ops),
            "{}: AN-03 is in ci",
            crit.id
        );
        let ci_to_is = v.ci_prep.op_map(&v.ci, pi, gi);
        assert_eq!(
            ops_subset(&v.ci_prep, &c.back_all, pi, &i.back_all, &ci_to_is),
            c.back_ops.is_subset(&i.back_ops),
            "{}: AN-03 ci in is",
            crit.id
        );
    }
    let (po, pn) = (vo.prepared(out.0.mode), vn.prepared(out.1.mode));
    assert_eq!(
        pn.inputs_not_in(&out.1.r.inputs, po, &out.0.r.inputs),
        analyse_oracle::inputs_not_in(&n.1.inputs, &o.1.inputs),
        "{}: inputs added",
        crit_old.id
    );
    assert_eq!(
        po.inputs_not_in(&out.0.r.inputs, pn, &out.1.r.inputs),
        analyse_oracle::inputs_not_in(&o.1.inputs, &n.1.inputs),
        "{}: inputs removed",
        crit_old.id
    );
}

#[allow(
    clippy::too_many_arguments,
    reason = "both versions with their criteria"
)]
fn analyse_both_new(
    vo: &mut Version<'_>,
    vn: &mut Version<'_>,
    crit_old: &Criterion,
    crit_new: &Criterion,
    catalog: &Catalogue,
    changes: &ChangeSet,
    opts: &ImpactOptions,
    notes: &mut Vec<String>,
) -> Result<(Done, Done), ImpactError> {
    // Phase 1 (verdict inputs) for every candidate result; phase 2 (explanation) only for
    // the results that are kept (IM-25).
    let assess_in = |v: &Version<'_>, crit: &Criterion, mode: Mode| {
        let (g, s) = v.graph(mode);
        assess(g, crit, s)
    };
    let explain_in = |v: &Version<'_>, a: Assessed, mode: Mode| {
        let (g, _) = v.graph(mode);
        Done {
            mode,
            r: explain(g, v.prepared(mode), a),
        }
    };
    if opts.mode == SliceMode::Is {
        vo.ensure_is(catalog, changes, opts)?;
        vn.ensure_is(catalog, changes, opts)?;
        let (io, inn) = (
            assess_in(vo, crit_old, Mode::Is),
            assess_in(vn, crit_new, Mode::Is),
        );
        return Ok((explain_in(vo, io, Mode::Is), explain_in(vn, inn, Mode::Is)));
    }
    let co = assess_in(vo, crit_old, Mode::Ci);
    let cn = assess_in(vn, crit_new, Mode::Ci);
    if opts.mode == SliceMode::Ci || !(co.needs_refine() || cn.needs_refine()) {
        return Ok((explain_in(vo, co, Mode::Ci), explain_in(vn, cn, Mode::Ci)));
    }
    // ADR-0059: an is graph over the size limit is not an internal error in ci+refine; the ci
    // results are kept (sound: the ci slice contains the projection of the is slice, AN-03),
    // with a note. The new version's graph is not built once the old one is refused.
    let built = vo
        .ensure_is(catalog, changes, opts)
        .and_then(|()| vn.ensure_is(catalog, changes, opts));
    if let Err(e) = built {
        let Some(note) = refused_note(&e) else {
            return Err(e);
        };
        notes.push(note);
        return Ok((explain_in(vo, co, Mode::Ci), explain_in(vn, cn, Mode::Ci)));
    }
    let io = assess_in(vo, crit_old, Mode::Is);
    let inn = assess_in(vn, crit_new, Mode::Is);
    let an03 = |v: &Version<'_>, is: &Assessed, ci: &Assessed| {
        ops_subset(
            v.prepared(Mode::Is),
            &is.back_all,
            &v.ci_prep,
            &ci.back_all,
            &v.is_to_ci,
        )
    };
    let ok_o = an03(vo, &io, &co);
    let ok_n = an03(vn, &inn, &cn);
    if ok_o && ok_n {
        return Ok((explain_in(vo, io, Mode::Is), explain_in(vn, inn, Mode::Is)));
    }
    // AN-03 does not hold (internal error): keep the larger ci results.
    for (ok, side) in [(ok_o, Side::Old), (ok_n, Side::New)] {
        if !ok {
            notes.push(format!(
                "{} version: instance-sensitive slice is not contained in the ci slice \
                 (AN-03); the ci results are kept",
                side.as_str()
            ));
        }
    }
    Ok((explain_in(vo, co, Mode::Ci), explain_in(vn, cn, Mode::Ci)))
}

/// The note of an is graph refused as too large in `ci+refine` (ADR-0059), or `None` for any
/// other error.
fn refused_note(e: &ImpactError) -> Option<String> {
    match e {
        ImpactError::Graph {
            side,
            error: error @ GraphError::TooLarge { .. },
        } => Some(refused_text(*side, error)),
        _ => None,
    }
}

fn refused_text(side: Side, error: &GraphError) -> String {
    format!(
        "{} version: instance-sensitive refinement not done: {error}; the ci results are kept",
        side.as_str()
    )
}

fn record_ids(seeds: &SeedMap, nodes: &BTreeSet<u32>) -> BTreeSet<usize> {
    nodes
        .iter()
        .filter_map(|n| seeds.nodes.get(n))
        .flatten()
        .copied()
        .collect()
}

fn mode_str(m: Mode) -> &'static str {
    match m {
        Mode::Ci => "ci",
        Mode::Is => "is",
    }
}

/// Computes the impact of `changes` on the confirmed functions of `register`.
///
/// # Errors
/// [`ImpactError`] when a graph cannot be built (fails closed).
#[allow(
    clippy::too_many_lines,
    reason = "the rules V1..V5 and the report sections in specification order"
)]
pub fn impact(
    old: &ProjectModel,
    new: &ProjectModel,
    changes: &ChangeSet,
    register: &Register,
    catalog: &Catalogue,
    opts: &ImpactOptions,
) -> Result<ImpactReport, ImpactError> {
    // Criteria per version; an unresolved output is mapped from the other version through
    // the matched renames (§g.1).
    let (mut res_old, fixed_old) = resolve(register, old);
    let (mut res_new, fixed_new) = resolve(register, new);
    let inv = inverse(&changes.renames);
    for (id, ro) in &mut res_old {
        let Some(rn) = res_new.get_mut(id) else {
            continue;
        };
        if fixed_old.contains(id) || fixed_new.contains(id) {
            continue;
        }
        match (&*ro, &*rn) {
            (Err(_), Ok(n)) => {
                let mapped: Vec<Location> = n.iter().map(|l| inv.loc(l, None)).collect();
                if mapped.iter().all(|l| root_exists(old, l)) {
                    *ro = Ok(mapped);
                }
            }
            (Ok(o), Err(_)) => {
                let mapped: Vec<Location> =
                    o.iter().map(|l| changes.renames.loc(l, None)).collect();
                if mapped.iter().all(|l| root_exists(new, l)) {
                    *rn = Ok(mapped);
                }
            }
            _ => {}
        }
    }
    let extra = |res: &BTreeMap<String, Result<Vec<Location>, String>>, side: Side| {
        let mut e: BTreeSet<Location> = res
            .values()
            .filter_map(|r| r.as_ref().ok())
            .flatten()
            .cloned()
            .collect();
        e.extend(map::seed_locations(changes, side));
        e.into_iter().collect::<Vec<_>>()
    };
    let signature = signature_unchanged(old, new);
    let mut vo = Version::new(
        Side::Old,
        old,
        extra(&res_old, Side::Old),
        catalog,
        changes,
        opts,
        &signature,
    )?;
    let mut vn = Version::new(
        Side::New,
        new,
        extra(&res_new, Side::New),
        catalog,
        changes,
        opts,
        &signature,
    )?;

    // IM-27 (ADR-0057, holdout3 C-2): semantic changes with a unit, entry or op seed that
    // maps to no graph node in a version where the unit is not known to be uncalled
    // (IM-16). Such a change is real but cannot be placed, so no function may end as not
    // affected because of it. (A location seed with no node is different: no analysed
    // code reads or writes that location, so nothing can depend on it.)
    let gaps: BTreeSet<usize> = [&vo, &vn]
        .into_iter()
        .flat_map(|v| {
            changes
                .records
                .iter()
                .enumerate()
                .filter(|(_, r)| r.semantic)
                .filter(|(_, r)| {
                    let seeds = match v.side {
                        Side::Old => &r.seeds_old,
                        Side::New => &r.seeds_new,
                    };
                    seeds.iter().any(|sd| is_gap(v, sd))
                })
                .map(|(i, _)| i)
                .collect::<Vec<_>>()
        })
        .collect();
    let mut functions = Vec::new();
    let mut done: BTreeMap<(String, Side), Done> = BTreeMap::new();
    // The forward closure of the changes at every tier and the W-flagged edges, once per
    // version and graph mode (the same for every function, IM-25).
    let mut fwd_all: BTreeMap<(Side, Mode), (BitSet, Vec<u32>)> = BTreeMap::new();
    // The explanation path of each function with its nodes, for the traceability graph.
    let mut chosen: BTreeMap<String, trace::ReportPath> = BTreeMap::new();
    let mut sfs: Vec<_> = register
        .safety_functions
        .iter()
        .filter(|s| s.status == Status::Confirmed)
        .collect();
    sfs.sort_by(|a, b| a.id.cmp(&b.id));
    for sf in sfs {
        let mut f = FunctionImpact {
            id: sf.id.clone(),
            name: sf.name.clone(),
            verdict: Verdict::NotAffected,
            qualifiers: BTreeSet::new(),
            rule: String::new(),
            reason: String::new(),
            changes: Vec::new(),
            path: None,
            modes: BTreeMap::new(),
            inputs_added: Vec::new(),
            inputs_removed: Vec::new(),
            notes: Vec::new(),
            incompleteness: BTreeMap::new(),
        };
        // V1.
        let crits: Vec<(Side, Result<&Vec<Location>, &String>)> = vec![
            (Side::Old, res_old[&sf.id].as_ref()),
            (Side::New, res_new[&sf.id].as_ref()),
        ];
        let failed: Vec<String> = crits
            .iter()
            .filter_map(|(s, r)| r.err().map(|e| format!("{} version: {e}", s.as_str())))
            .collect();
        if !failed.is_empty() {
            f.verdict = Verdict::Unknown;
            f.rule = String::from("V1 mapping");
            f.reason = format!(
                "an output of the function cannot be resolved in both versions: {}",
                failed.join("; ")
            );
            functions.push(f);
            continue;
        }
        let crit = |r: Result<&Vec<Location>, &String>| Criterion {
            id: sf.id.clone(),
            locations: r.cloned().unwrap_or_default(),
            kind: CriterionKind::SafetyOutput,
        };
        let (co, cn) = (crit(crits[0].1), crit(crits[1].1));
        let (res_o, res_n) = analyse_both(
            &mut vo,
            &mut vn,
            &co,
            &cn,
            catalog,
            changes,
            opts,
            &mut f.notes,
        )?;
        for (side, d) in [(Side::Old, res_o), (Side::New, res_n)] {
            f.modes.insert(side, mode_str(d.mode));
            for u in &d.r.unmatched {
                f.notes.push(format!(
                    "{} version: output {u} is not written by any analysed code",
                    side.as_str()
                ));
            }
            done.insert((sf.id.clone(), side), d);
        }
        let get = |s: Side| &done[&(sf.id.clone(), s)];
        let (dold, dnew) = (get(Side::Old), get(Side::New));
        let seeds_of = |s: Side, d: &Done| match s {
            Side::Old => vo.graph(d.mode).1,
            Side::New => vn.graph(d.mode).1,
        };
        // §g.6.
        let (po, pn) = (vo.prepared(dold.mode), vn.prepared(dnew.mode));
        f.inputs_added = pn.inputs_not_in(&dnew.r.inputs, po, &dold.r.inputs);
        f.inputs_removed = po.inputs_not_in(&dold.r.inputs, pn, &dnew.r.inputs);
        let best_path = |pick: &dyn Fn(&SideResult) -> bool| -> Option<(Side, analyse::Path)> {
            let o = dold
                .r
                .path
                .as_ref()
                .filter(|_| pick(&dold.r))
                .map(|p| (Side::Old, p.clone()));
            let n = dnew
                .r
                .path
                .as_ref()
                .filter(|_| pick(&dnew.r))
                .map(|p| (Side::New, p.clone()));
            match (o, n) {
                (Some(a), Some(b)) => Some(if a.1.cost < b.1.cost { a } else { b }),
                (a, b) => b.or(a),
            }
        };
        let any_affected = !dold.r.affected.is_empty() || !dnew.r.affected.is_empty();
        let any_widened = !dold.r.widened.is_empty() || !dnew.r.widened.is_empty();
        let device: BTreeSet<usize> = vo
            .ci_seeds
            .device
            .union(&vn.ci_seeds.device)
            .copied()
            .collect();
        let mut recs: BTreeSet<usize> = BTreeSet::new();
        if any_affected {
            // V2.
            f.verdict = Verdict::Affected;
            f.rule = String::from("V2");
            for (s, d) in [(Side::Old, dold), (Side::New, dnew)] {
                recs.extend(record_ids(seeds_of(s, d), &d.r.affected));
            }
            let all_tag = |t: Tag| recs.iter().all(|i| changes.records[*i].tags.contains(&t));
            if all_tag(Tag::RestartOnly) {
                f.qualifiers.insert(Qualifier::RestartOnly);
            }
            if all_tag(Tag::Timing) {
                f.qualifiers.insert(Qualifier::Timing);
            }
            let aff = [dold, dnew]
                .into_iter()
                .filter(|d| !d.r.affected.is_empty());
            if aff.clone().all(|d| !d.r.unmerged) {
                f.qualifiers.insert(Qualifier::ContextMerged);
            }
            if aff.clone().all(|d| !d.r.not_coarse) {
                f.qualifiers.insert(Qualifier::Coarse);
            }
            let p = best_path(&|r: &SideResult| !r.affected.is_empty());
            if let Some((side, x)) = &p {
                chosen.insert(sf.id.clone(), report_path(*side, x));
            }
            f.reason = String::from(
                "a change reaches an output of the function on a path that is not widened",
            );
            f.path = p.map(|(s, p)| (s, p.lines));
        } else if any_widened {
            // V3.
            f.verdict = Verdict::Unknown;
            for (s, d) in [(Side::Old, dold), (Side::New, dnew)] {
                recs.extend(record_ids(seeds_of(s, d), &d.r.widened));
            }
            let p = best_path(&|r: &SideResult| !r.widened.is_empty());
            if let Some((side, x)) = &p {
                chosen.insert(sf.id.clone(), report_path(*side, x));
            }
            let top = p.as_ref().is_some_and(|(_, p)| p.top || p.unknown_caller);
            let hidden: BTreeSet<&Sik> = p
                .as_ref()
                .map(|(s, p)| {
                    let v = match s {
                        Side::Old => &vo,
                        Side::New => &vn,
                    };
                    // An established unchanged status clears V4 only; the body still has
                    // unknown operands, so V3 names it too (IM-08, RC-07).
                    p.units
                        .iter()
                        .filter(|u| v.invisible.contains(*u) || v.established.contains_key(*u))
                        .collect()
                })
                .unwrap_or_default();
            if !hidden.is_empty() {
                f.rule = String::from("V3 content-not-visible");
                f.reason = format!(
                    "a change reaches the function only through units whose content is not \
                     visible, so their operands are unknown: {}",
                    hidden
                        .iter()
                        .map(|u| unit_label(old, new, u))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            } else if p.as_ref().is_some_and(|(_, p)| p.not_scheduled) {
                f.rule = String::from("V3 not-scheduled");
                f.reason = String::from(
                    "a change reaches the function only through code that no task declared in \
                     the export reaches (no scheduled program, main or fault routine, or JSR); \
                     whether such code executes is UNVERIFIED, so it is analysed as possibly \
                     executing and the result is unknown",
                );
            } else if top {
                f.rule = String::from("V3 incomplete-project");
                f.reason = String::from(
                    "a change reaches the function only through unknown code, or through \
                     code that only unknown code may call (calls listed under \"incomplete \
                     project\")",
                );
            } else {
                f.rule = String::from("V3 widened");
                f.reason = String::from("a change reaches the function only on widened paths");
            }
            // IM-17: name the missing information on the paths from the changes to the
            // function (the chop), once per version.
            for (side, d) in [(Side::Old, dold), (Side::New, dnew)] {
                if d.r.widened.is_empty() {
                    continue;
                }
                let (g, seeds) = match side {
                    Side::Old => vo.graph(d.mode),
                    Side::New => vn.graph(d.mode),
                };
                let (fa, w_edges) = fwd_all
                    .entry((side, d.mode))
                    .or_insert_with(|| (forward_all(g, seeds), Incompleteness::w_edges(g)));
                let mut chop = fa.clone();
                chop.intersect_with(&d.r.back_all);
                f.incompleteness
                    .insert(side, Incompleteness::of_nodes_in(g, &chop, w_edges));
            }
            f.path = p.map(|(s, p)| (s, p.lines));
        } else if !device.is_empty() {
            f.verdict = Verdict::Unknown;
            f.rule = String::from("device");
            f.reason = String::from(
                "a device-level setting changed; its effect on the function is not \
                        modelled",
            );
            recs.extend(device);
        } else if !gaps.is_empty() {
            f.verdict = Verdict::Unknown;
            f.rule = String::from("unmapped");
            f.reason = String::from(
                "a change could not be placed in the analysis graph (listed under \
                 \"unmapped seeds\"), so its effect on the function is not known",
            );
            recs.extend(gaps.iter().copied());
        } else {
            let invisible: BTreeSet<&Sik> =
                dold.r.invisible.iter().chain(&dnew.r.invisible).collect();
            if invisible.is_empty() {
                f.rule = String::from("V5");
                f.reason = String::from("no change reaches an output of the function");
            } else {
                // V4.
                f.verdict = Verdict::Unknown;
                f.rule = String::from("V4 content-not-visible");
                f.reason = format!(
                    "the function depends on units whose content is not visible and whose \
                     unchanged status is not established: {}",
                    invisible
                        .iter()
                        .map(|s| unit_label(old, new, s))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
        }
        let mut ids: Vec<String> = recs
            .iter()
            .map(|i| changes.records[*i].id.clone())
            .collect();
        ids.sort();
        ids.dedup();
        f.changes = ids;
        f.notes.sort();
        f.notes.dedup();
        functions.push(f);
        // Keep only what the passes after this loop read (memory, NFR-003; ADR-0045,
        // ADR-0046): the inputs of the slice are compared above, and the witness tree is read
        // again only for a function that a change reaches (§g.4, unchanged but affected;
        // `explain` already keeps no tree otherwise, IM-25).
        for side in [Side::Old, Side::New] {
            if let Some(d) = done.get_mut(&(sf.id.clone(), side)) {
                d.r.inputs = Vec::new();
                if d.r.affected.is_empty() {
                    d.r.tree = None;
                }
            }
        }
    }

    // §g.4: unchanged but affected; F-units reached, no mapped output.
    let unchanged: BTreeMap<Side, BTreeMap<Sik, Sik>> = [Side::Old, Side::New]
        .into_iter()
        .map(|s| {
            let m: BTreeMap<Sik, Sik> = changes
                .units
                .iter()
                .filter(|m| matches!(m.status, UnitStatus::Unchanged | UnitStatus::Renamed))
                .filter_map(|m| {
                    let key = match s {
                        Side::Old => m.old.clone()?,
                        Side::New => m.new.clone()?,
                    };
                    Some((key, m.new.clone()?))
                })
                .collect();
            (s, m)
        })
        .collect();
    let mut ua: BTreeMap<Sik, UnchangedAffected> = BTreeMap::new();
    // The node of each rendered line of an unchanged-but-affected path, and the function
    // whose slice it was computed in (traceability graph).
    let mut ua_nodes: BTreeMap<Sik, (String, trace::ReportPath)> = BTreeMap::new();
    let mut fwd: BTreeMap<(Side, Mode), (BitSet, WitnessTree)> = BTreeMap::new();
    let mut union_back: BTreeMap<Side, BitSet> = BTreeMap::new();
    for ((sf, side), d) in &done {
        let v = match side {
            Side::Old => &vo,
            Side::New => &vn,
        };
        if d.mode == Mode::Ci {
            union_back
                .entry(*side)
                .or_insert_with(|| BitSet::new(v.ci.node_count()))
                .union_with(&d.r.back_all);
        }
        if d.r.affected.is_empty() {
            continue;
        }
        let (g, seeds) = v.graph(d.mode);
        let (reach, tree) = fwd
            .entry((*side, d.mode))
            .or_insert_with(|| forward(g, seeds));
        let mut chop = reach.clone();
        chop.intersect_with(&d.r.back_unwidened);
        let mut best: BTreeMap<Sik, ([u32; 7], u32)> = BTreeMap::new();
        for n in chop.iter().filter_map(|n| u32::try_from(n).ok()) {
            let Some(info) = g.node(n) else { continue };
            if !info.kind.is_code() {
                continue;
            }
            let Some(fr) = g.frame_of(n) else { continue };
            let Some(new_sik) = unchanged[side].get(&fr.unit) else {
                continue;
            };
            let e = ua
                .entry(new_sik.clone())
                .or_insert_with(|| UnchangedAffected {
                    unit: new_sik.clone(),
                    name: fr.unit_name.clone(),
                    f_unit: fr.f_unit,
                    functions: BTreeSet::new(),
                    path: None,
                });
            e.f_unit |= fr.f_unit;
            e.functions.insert(sf.clone());
            let c = tree.cost(n).unwrap_or([u32::MAX; 7]);
            let slot = best.entry(new_sik.clone()).or_insert((c, n));
            if (c, n) < *slot {
                *slot = (c, n);
            }
        }
        for (u, (_, n)) in best {
            let e = ua.get_mut(&u);
            let Some(e) = e else { continue };
            if e.path.is_some() {
                continue;
            }
            let mut lines = Vec::new();
            let mut nodes = Vec::new();
            if let Some(h) = tree.path(g, n) {
                let start = h.first().map_or(n, |x| x.src);
                lines = lp_slice::render(g, start, &h);
                nodes = trace::line_nodes(g, start, &h);
            }
            if let Some(h) = d.r.tree.as_ref().and_then(|t| t.path(g, n)) {
                let back = lp_slice::render(g, n, &h);
                let back_nodes = trace::line_nodes(g, n, &h);
                if lines.is_empty() {
                    lines = back;
                    nodes = back_nodes;
                } else {
                    lines.extend(back.into_iter().skip(1));
                    nodes.extend(back_nodes.into_iter().skip(1));
                }
            }
            ua_nodes.insert(
                u.clone(),
                (
                    sf.clone(),
                    trace::ReportPath {
                        side: *side,
                        line_nodes: nodes,
                        lines: lines.clone(),
                    },
                ),
            );
            e.path = Some((*side, lines));
        }
    }
    let mut unchanged_affected: Vec<UnchangedAffected> = ua.into_values().collect();
    unchanged_affected
        .sort_by(|a, b| (!a.f_unit, &a.name, &a.unit).cmp(&(!b.f_unit, &b.name, &b.unit)));

    let mut reached_no_output: BTreeSet<String> = BTreeSet::new();
    for v in [&vo, &vn] {
        let g = &v.ci;
        let (reach, _) = fwd
            .remove(&(v.side, Mode::Ci))
            .unwrap_or_else(|| forward(g, &v.ci_seeds));
        let empty = BitSet::new(g.node_count());
        let back = union_back.get(&v.side).unwrap_or(&empty);
        let mut hit: BTreeMap<u32, bool> = BTreeMap::new();
        for n in reach.iter().filter_map(|n| u32::try_from(n).ok()) {
            let Some(info) = g.node(n) else { continue };
            let Some(f) = info.kind.frame() else { continue };
            if !g.frames().get(f as usize).is_some_and(|x| x.f_unit) {
                continue;
            }
            hit.entry(f).or_insert(false);
        }
        let back_frames: BTreeSet<u32> = back
            .iter()
            .filter_map(|n| g.node(u32::try_from(n).ok()?)?.kind.frame())
            .collect();
        for (f, slot) in &mut hit {
            *slot = back_frames.contains(f);
        }
        for (f, reached_output) in hit {
            if !reached_output && let Some(fr) = g.frames().get(f as usize) {
                reached_no_output.insert(fr.unit_name.clone());
            }
        }
    }

    // ADR-0024 condition 3a: calls of unknown code, once.
    let mut incomplete: BTreeMap<String, BTreeSet<Side>> = BTreeMap::new();
    for (side, m) in [(Side::Old, old), (Side::New, new)] {
        for e in &m.calls.edges {
            // The body of an invisible unit whose unchanged status the exports establish
            // (equal SignatureID and encoded content, IM-19) is listed under that heading,
            // not as unknown code: a person has nothing more to review for it.
            if e.via == lp_model::calls::CallVia::OpaqueBody && signature.contains_key(&e.site.unit)
            {
                continue;
            }
            if let Target::Unknown(reason) = &e.target {
                let site = if e.site.network == 0 {
                    format!("{} (body)", lp_diff::sik_name(e.site.unit.as_str()))
                } else {
                    format!(
                        "{} network {} op {}",
                        lp_diff::sik_name(e.site.unit.as_str()),
                        e.site.network,
                        e.site.index
                    )
                };
                incomplete
                    .entry(format!("{site}: {reason} ({})", e.via.as_str()))
                    .or_default()
                    .insert(side);
            }
        }
    }
    // IM-16: seeds with no node because their unit is not called in that version.
    let mut dead_seeds: BTreeSet<(Side, String)> = BTreeSet::new();
    let mut not_called: Vec<NotCalled> = Vec::new();
    for r in changes.records.iter().filter(|r| r.semantic) {
        let mut units: BTreeMap<Side, BTreeSet<String>> = BTreeMap::new();
        for v in [&vo, &vn] {
            let seeds = match v.side {
                Side::Old => &r.seeds_old,
                Side::New => &r.seeds_new,
            };
            for sd in seeds {
                let Some(u) = seed_unit(sd) else { continue };
                let text = seed_text(sd);
                if v.model.tasks.not_called.contains(u) && v.ci_seeds.unmapped.contains(&text) {
                    units
                        .entry(v.side)
                        .or_default()
                        .insert(lp_diff::sik_name(u.as_str()));
                    dead_seeds.insert((v.side, text));
                }
            }
        }
        if !units.is_empty() {
            not_called.push(NotCalled {
                change: r.id.clone(),
                element: r
                    .element_new
                    .as_ref()
                    .or(r.element_old.as_ref())
                    .map(lp_diff::ElementRef::label)
                    .unwrap_or_default(),
                units,
            });
        }
    }
    not_called.sort_by(|a, b| (&a.element, &a.change).cmp(&(&b.element, &b.change)));
    let mut unmapped_seeds: BTreeSet<String> = BTreeSet::new();
    for v in [&vo, &vn] {
        for s in &v.ci_seeds.unmapped {
            if !dead_seeds.contains(&(v.side, s.clone())) {
                unmapped_seeds.insert(format!("{} version: {s}", v.side.as_str()));
            }
        }
    }
    let mut not_analysed: Vec<String> = register
        .safety_functions
        .iter()
        .filter(|s| s.status != Status::Confirmed)
        .map(|s| format!("{} ({})", s.id, s.status.as_str()))
        .collect();
    not_analysed.sort();
    let mut status: BTreeMap<String, UnchangedStatus> = BTreeMap::new();
    for v in [&vo, &vn] {
        for (sik, (name, sources)) in &v.established {
            let e = status
                .entry(name.clone())
                .or_insert_with(|| UnchangedStatus {
                    name: name.clone(),
                    units: BTreeSet::new(),
                    sources: BTreeSet::new(),
                });
            e.units.insert(sik.clone());
            e.sources.extend(sources.iter().cloned());
        }
    }
    let rules = match &opts.rules {
        None => None,
        Some(ro) => Some(rule_checks(&vn, &res_new, changes, ro)?),
    };
    // The traceability graphs read only the graphs of the modes the verdicts used: free the
    // forward closures above and a ci graph that no verdict used before they are built (peak
    // memory, NFR-003; ADR-0050). Nothing below reads them.
    drop(fwd);
    drop(union_back);
    for v in [&mut vo, &mut vn] {
        let side = v.side;
        v.release_ci_unless(
            done.iter()
                .filter(|((_, s), _)| *s == side)
                .map(|(_, d)| d.mode),
        );
    }
    let trace = traceability(
        &TraceContext {
            vo: &vo,
            vn: &vn,
            done: &done,
            register,
            changes,
        },
        &functions,
        &unchanged_affected,
        chosen,
        ua_nodes,
    );
    // Never report less for missing nodes: an unmapped seed of a removed or added element is
    // expected; others are listed for review.
    Ok(ImpactReport {
        mode: opts.mode,
        changes: changes.clone(),
        functions,
        not_analysed,
        unchanged_affected,
        reached_no_output: reached_no_output.into_iter().collect(),
        incomplete,
        unmapped_seeds,
        not_called,
        unchanged_status: status.into_values().collect(),
        rules,
        trace,
        limits: opts.graph.non_default_limits(),
    })
}

fn report_path(side: Side, p: &analyse::Path) -> trace::ReportPath {
    trace::ReportPath {
        side,
        line_nodes: p.line_nodes.clone(),
        lines: p.lines.clone(),
    }
}

/// What the traceability graphs are built from (IM-23).
struct TraceContext<'a, 'm> {
    vo: &'a Version<'m>,
    vn: &'a Version<'m>,
    done: &'a BTreeMap<(String, Side), Done>,
    register: &'a Register,
    changes: &'a ChangeSet,
}

/// The traceability graph of every analysed function (FR-055, IM-23): the slices, change
/// seeds and paths the verdicts used, per version and graph mode.
fn traceability(
    cx: &TraceContext<'_, '_>,
    functions: &[FunctionImpact],
    unchanged_affected: &[UnchangedAffected],
    mut chosen: BTreeMap<String, trace::ReportPath>,
    ua_nodes: BTreeMap<Sik, (String, trace::ReportPath)>,
) -> trace::TraceSet {
    let version = |s: Side| match s {
        Side::Old => cx.vo,
        Side::New => cx.vn,
    };
    // The forward closures of the changes, once per version and graph mode.
    let mut fwd: BTreeMap<(Side, Mode), (BitSet, BitSet)> = BTreeMap::new();
    for ((_, side), d) in cx.done {
        fwd.entry((*side, d.mode)).or_insert_with(|| {
            let (g, seeds) = version(*side).graph(d.mode);
            (forward_unwidened(g, seeds), forward_all(g, seeds))
        });
    }
    let mut ua_by_sf: BTreeMap<String, Vec<trace::ReportUaPath>> = BTreeMap::new();
    for (unit, (sf, path)) in ua_nodes {
        let name = unchanged_affected
            .iter()
            .find(|u| u.unit == unit)
            .map(|u| u.name.clone())
            .unwrap_or_default();
        ua_by_sf
            .entry(sf)
            .or_default()
            .push(trace::ReportUaPath { unit, name, path });
    }
    let mut out = trace::Builder::new();
    for fi in functions {
        let Some(sf) = cx.register.safety_functions.iter().find(|s| s.id == fi.id) else {
            continue;
        };
        let mut sides = Vec::new();
        for side in [Side::Old, Side::New] {
            let Some(d) = cx.done.get(&(fi.id.clone(), side)) else {
                continue;
            };
            let Some((fu, fa)) = fwd.get(&(side, d.mode)) else {
                continue;
            };
            let v = version(side);
            let (g, seeds) = v.graph(d.mode);
            sides.push(trace::SideInput {
                side,
                mode: d.mode,
                g,
                model: v.model,
                seeds,
                back_all: &d.r.back_all,
                back_unwidened: &d.r.back_unwidened,
                fwd_unwidened: fu,
                fwd_all: fa,
                invisible: &d.r.invisible,
                renames: (side == Side::Old).then_some(&cx.changes.renames),
            });
        }
        out.add(&trace::FunctionInput {
            sf,
            impact: fi,
            sides,
            path: chosen.remove(&fi.id),
            ua_units: unchanged_affected
                .iter()
                .filter(|u| u.functions.contains(&fi.id))
                .map(|u| u.unit.clone())
                .collect(),
            ua_paths: ua_by_sf.remove(&fi.id).unwrap_or_default(),
            changes: cx.changes,
        });
    }
    out.finish()
}

/// The safety rule checks on the new version (IM-21): the ci graph the verdicts used, the
/// outputs as resolved for the verdicts (renames mapped) and the timer-preset changes with
/// their seed nodes. The result is reported next to the verdicts and changes none of them.
fn rule_checks(
    vn: &Version<'_>,
    res_new: &Resolved,
    changes: &ChangeSet,
    ro: &RuleOptions,
) -> Result<lp_rules::RuleReport, ImpactError> {
    let set = lp_rules::RuleSet::builtin().map_err(ImpactError::Rules)?;
    let functions: Vec<lp_rules::FunctionInput> = res_new
        .iter()
        .map(|(id, r)| lp_rules::FunctionInput {
            id: id.clone(),
            outputs: r.clone(),
        })
        .collect();
    let mut nodes_of: BTreeMap<usize, Vec<u32>> = BTreeMap::new();
    for (n, recs) in &vn.ci_seeds.nodes {
        for i in recs {
            nodes_of.entry(*i).or_default().push(*n);
        }
    }
    let timer: Vec<lp_rules::TimerChange> = changes
        .records
        .iter()
        .enumerate()
        .filter(|(_, r)| r.semantic && r.categories.contains(&lp_diff::Category::TimerPreset))
        .map(|(i, r)| {
            let edit = r
                .edits
                .iter()
                .find(|e| e.category == lp_diff::Category::TimerPreset);
            let values = match edit {
                Some(e) => e.old.clone().zip(e.new.clone()),
                None => r.value_old.clone().zip(r.value_new.clone()),
            };
            lp_rules::TimerChange {
                id: r.id.clone(),
                element: r
                    .element_new
                    .as_ref()
                    .or(r.element_old.as_ref())
                    .map(lp_diff::ElementRef::label)
                    .unwrap_or_default(),
                values,
                nodes: nodes_of.remove(&i).unwrap_or_default(),
            }
        })
        .collect();
    let boundary = lp_safety::Boundary::compute(vn.model, &ro.hints);
    Ok(lp_rules::check(
        set,
        lp_rules::Input {
            model: vn.model,
            graph: &vn.ci,
            boundary: &boundary,
            functions: &functions,
            external: ro.hints.external_access.as_ref(),
            timer_changes: Some(&timer),
        },
    ))
}

impl UnchangedStatus {
    /// Canonical JSON form: name, unit SIKs and sources.
    fn to_value(&self) -> Value {
        let mut x = Object::new();
        x.insert("name", self.name.as_str());
        x.insert(
            "units",
            Value::Array(self.units.iter().map(|s| Value::from(s.as_str())).collect()),
        );
        x.insert("sources", strs(&self.sources));
        Value::Object(x)
    }
}

impl NotCalled {
    /// Canonical JSON form: change id, element and the not-called units per version.
    fn to_value(&self) -> Value {
        let mut x = Object::new();
        x.insert("change", self.change.as_str());
        x.insert("element", self.element.as_str());
        let mut u = Object::new();
        for (side, names) in &self.units {
            u.insert(side.as_str(), strs(names));
        }
        x.insert("not_called_in", Value::Object(u));
        Value::Object(x)
    }
}

/// IM-17 JSON: the missing information per version.
fn incompleteness_value(inc: &BTreeMap<Side, Incompleteness>) -> Value {
    let mut i = Object::new();
    for (side, x) in inc {
        i.insert(side.as_str(), x.to_value());
    }
    Value::Object(i)
}

/// `true` if seed `sd` of version `v` is a unit, entry or op seed that maps to no graph node
/// although its unit is not known to be uncalled in that version (IM-27).
fn is_gap(v: &Version<'_>, sd: &lp_diff::SeedRef) -> bool {
    use lp_diff::SeedRef;
    let (SeedRef::Op { unit, .. } | SeedRef::Unit { unit } | SeedRef::Entry { unit }) = sd else {
        return false;
    };
    !v.model.tasks.not_called.contains(unit) && v.ci_seeds.unmapped.contains(&seed_text(sd))
}

/// The unit a seed lies in, if it is unit-local (IM-16).
fn seed_unit(s: &lp_diff::SeedRef) -> Option<&Sik> {
    use lp_diff::{LocRef, SeedRef};
    match s {
        SeedRef::Op { unit, .. }
        | SeedRef::Unit { unit }
        | SeedRef::Entry { unit }
        | SeedRef::Init(LocRef::Local { unit, .. })
        | SeedRef::Ext(LocRef::Local { unit, .. })
        | SeedRef::Io(LocRef::Local { unit, .. })
        | SeedRef::Access(LocRef::Local { unit, .. }) => Some(unit),
        _ => None,
    }
}

fn strs<'a>(v: impl IntoIterator<Item = &'a String>) -> Value {
    Value::Array(v.into_iter().map(|s| Value::from(s.as_str())).collect())
}

fn path_value(p: Option<&(Side, Vec<String>)>) -> Option<Value> {
    p.map(|(s, lines)| {
        let mut o = Object::new();
        o.insert("version", s.as_str());
        o.insert("hops", strs(lines));
        Value::Object(o)
    })
}

impl ImpactReport {
    /// Number of unresolved calls (both versions).
    pub fn unresolved_calls(&self) -> usize {
        self.incomplete.len()
    }

    /// The traceability graphs as canonical JSON (`logicproof.trace/2`), bound to this
    /// report's hash (FR-055, IM-23).
    pub fn trace_value(&self) -> Value {
        self.trace.to_value(&self.hash())
    }

    /// The canonical JSON value.
    #[allow(clippy::too_many_lines, reason = "one member per part of the report")]
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("schema", SCHEMA);
        o.insert("analysis_version", lp_ir::ANALYSIS_VERSION);
        o.insert("mode", self.mode.as_str());
        // Only present when a size setting is not the default (ADR-0060, IM-29), so the report
        // form with the defaults is unchanged.
        if let Some(l) = &self.limits {
            o.insert("limits", l.to_value());
        }
        o.insert("diff", self.changes.to_value());
        o.insert("diff_hash", self.changes.hash());
        let fs: Vec<Value> = self
            .functions
            .iter()
            .map(|f| {
                let mut x = Object::new();
                x.insert("id", f.id.as_str());
                x.insert("name", f.name.as_str());
                x.insert("verdict", f.verdict.as_str());
                x.insert(
                    "qualifiers",
                    Value::Array(
                        f.qualifiers
                            .iter()
                            .map(|q| Value::from(q.as_str()))
                            .collect(),
                    ),
                );
                x.insert("rule", f.rule.as_str());
                x.insert("reason", f.reason.as_str());
                x.insert("changes", strs(&f.changes));
                if let Some(p) = path_value(f.path.as_ref()) {
                    x.insert("path", p);
                }
                let mut m = Object::new();
                for (s, v) in &f.modes {
                    m.insert(s.as_str(), *v);
                }
                x.insert("modes", Value::Object(m));
                x.insert("inputs_added", strs(&f.inputs_added));
                x.insert("inputs_removed", strs(&f.inputs_removed));
                x.insert("notes", strs(&f.notes));
                if !f.incompleteness.is_empty() {
                    x.insert("incompleteness", incompleteness_value(&f.incompleteness));
                }
                Value::Object(x)
            })
            .collect();
        o.insert("functions", Value::Array(fs));
        o.insert("not_analysed", strs(&self.not_analysed));
        let ua: Vec<Value> = self
            .unchanged_affected
            .iter()
            .map(|u| {
                let mut x = Object::new();
                x.insert("unit", u.unit.as_str());
                x.insert("name", u.name.as_str());
                x.insert("f_unit", u.f_unit);
                x.insert("functions", strs(&u.functions));
                if let Some(p) = path_value(u.path.as_ref()) {
                    x.insert("path", p);
                }
                Value::Object(x)
            })
            .collect();
        o.insert("unchanged_affected", Value::Array(ua));
        o.insert("reached_no_output", strs(&self.reached_no_output));
        let inc: Vec<Value> = self
            .incomplete
            .iter()
            .map(|(t, s)| {
                let mut x = Object::new();
                x.insert("call", t.as_str());
                x.insert(
                    "versions",
                    Value::Array(s.iter().map(|v| Value::from(v.as_str())).collect()),
                );
                Value::Object(x)
            })
            .collect();
        let mut i = Object::new();
        i.insert(
            "unresolved_calls",
            u32::try_from(self.incomplete.len()).unwrap_or(u32::MAX),
        );
        i.insert("calls", Value::Array(inc));
        o.insert("incomplete", Value::Object(i));
        o.insert("unmapped_seeds", strs(&self.unmapped_seeds));
        o.insert(
            "not_called",
            Value::Array(self.not_called.iter().map(NotCalled::to_value).collect()),
        );
        // Only present when a source establishes an unchanged status (IM-07, RC-07), so the
        // report form without attestations or vendor-compare evidence is unchanged.
        if !self.unchanged_status.is_empty() {
            o.insert(
                "unchanged_status",
                Value::Array(
                    self.unchanged_status
                        .iter()
                        .map(UnchangedStatus::to_value)
                        .collect(),
                ),
            );
        }
        // Only present when the rule checks ran (IM-21), so the report form without them is
        // unchanged.
        if let Some(r) = &self.rules {
            o.insert("rules", r.to_value());
        }
        let mut s = Object::new();
        for v in [Verdict::Affected, Verdict::Unknown, Verdict::NotAffected] {
            s.insert(
                v.as_str(),
                u32::try_from(self.functions.iter().filter(|f| f.verdict == v).count())
                    .unwrap_or(u32::MAX),
            );
        }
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

    /// The verdict of one function.
    pub fn function(&self, id: &str) -> Option<&FunctionImpact> {
        self.functions.iter().find(|f| f.id == id)
    }

    /// Human-readable text.
    #[allow(clippy::too_many_lines, reason = "one section per part of the report")]
    pub fn render_text(&self) -> String {
        let mut s = String::new();
        let n = self.changes.semantic().count();
        let _ = writeln!(
            s,
            "Impact of the changes on the confirmed safety functions (decision support: \
             LogicProof flags and explains; a person reviews the evidence)."
        );
        let _ = writeln!(
            s,
            "Mode: {}. Semantic changes: {n}. Change-set hash: {}.",
            self.mode.as_str(),
            self.changes.hash()
        );
        if let Some(l) = &self.limits {
            let _ = writeln!(s, "Graph size settings (not the defaults): {}.", l.text());
        }
        if !self.incomplete.is_empty() {
            let _ = writeln!(
                s,
                "\nIncomplete project: {} unresolved calls; verdicts that depend on them are \
                 limited to unknown.",
                self.incomplete.len()
            );
            for (c, v) in &self.incomplete {
                let vs: Vec<&str> = v.iter().map(|x| x.as_str()).collect();
                let _ = writeln!(s, "  - {c} [{}]", vs.join(", "));
            }
        }
        for f in &self.functions {
            let q: Vec<&str> = f.qualifiers.iter().map(|x| x.as_str()).collect();
            let _ = write!(s, "\n{} {}: {}", f.id, f.name, f.verdict.as_str());
            if !q.is_empty() {
                let _ = write!(s, " ({})", q.join(", "));
            }
            let _ = writeln!(s);
            let _ = writeln!(s, "  rule {}: {}", f.rule, f.reason);
            let modes: Vec<String> = f
                .modes
                .iter()
                .map(|(k, v)| format!("{} {v}", k.as_str()))
                .collect();
            if !modes.is_empty() {
                let _ = writeln!(s, "  graphs: {}", modes.join(", "));
            }
            for id in &f.changes {
                if let Some(r) = self.changes.records.iter().find(|r| &r.id == id) {
                    let el = r
                        .element_new
                        .as_ref()
                        .or(r.element_old.as_ref())
                        .map(lp_diff::ElementRef::label)
                        .unwrap_or_default();
                    let cats: Vec<&str> = r.categories.iter().map(|c| c.as_str()).collect();
                    let _ = writeln!(
                        s,
                        "  change {}: {el} [{}]",
                        &id[..12.min(id.len())],
                        cats.join(", ")
                    );
                }
            }
            if let Some((side, lines)) = &f.path {
                let _ = writeln!(s, "  path ({} version):", side.as_str());
                for l in lines {
                    let _ = writeln!(s, "    {l}");
                }
            }
            for i in &f.inputs_added {
                let _ = writeln!(s, "  new input reaches the function: {i}");
            }
            for i in &f.inputs_removed {
                let _ = writeln!(s, "  input no longer reaches the function: {i}");
            }
            render_incompleteness(&mut s, &f.incompleteness);
            for nt in &f.notes {
                let _ = writeln!(s, "  note: {nt}");
            }
        }
        if self.functions.is_empty() {
            let _ = writeln!(s, "\nNo confirmed safety functions in the register.");
        }
        if !self.not_analysed.is_empty() {
            let _ = writeln!(
                s,
                "\nNot analysed (not confirmed): {}",
                self.not_analysed.join(", ")
            );
        }
        if !self.unchanged_affected.is_empty() {
            let _ = writeln!(s, "\nUnchanged but affected units:");
            for u in &self.unchanged_affected {
                let fs: Vec<&str> = u.functions.iter().map(String::as_str).collect();
                let _ = writeln!(
                    s,
                    "  {}{} -> {}",
                    u.name,
                    if u.f_unit { " (F-unit)" } else { "" },
                    fs.join(", ")
                );
                if let Some((side, lines)) = &u.path {
                    let _ = writeln!(s, "    path ({} version):", side.as_str());
                    for l in lines {
                        let _ = writeln!(s, "      {l}");
                    }
                }
            }
        }
        if !self.reached_no_output.is_empty() {
            let _ = writeln!(
                s,
                "\nF-units reached by a change, but reaching no mapped output (possible \
                 mapping gap): {}",
                self.reached_no_output.join(", ")
            );
        }
        if !self.not_called.is_empty() {
            let _ = writeln!(
                s,
                "\nChanged but not called in this version (no task or F-runtime group calls \
                 the unit, so the change cannot execute there):"
            );
            for c in &self.not_called {
                let vs: Vec<String> = c
                    .units
                    .iter()
                    .map(|(side, names)| {
                        format!(
                            "{} version: {}",
                            side.as_str(),
                            names.iter().cloned().collect::<Vec<_>>().join(", ")
                        )
                    })
                    .collect();
                let _ = writeln!(
                    s,
                    "  change {}: {} [{}]",
                    &c.change[..12.min(c.change.len())],
                    c.element,
                    vs.join("; ")
                );
            }
        }
        if !self.unchanged_status.is_empty() {
            let _ = writeln!(
                s,
                "\nUnits with invisible content whose unchanged status is established (rule V4 \
                 does not apply to them):"
            );
            for u in &self.unchanged_status {
                let src: Vec<&str> = u.sources.iter().map(String::as_str).collect();
                let _ = writeln!(s, "  {}: {}", u.name, src.join("; "));
            }
        }
        if !self.unmapped_seeds.is_empty() {
            let _ = writeln!(s, "\nChange seeds with no graph node:");
            for u in &self.unmapped_seeds {
                let _ = writeln!(s, "  - {u}");
            }
        }
        if let Some(r) = &self.rules {
            let _ = write!(s, "\n{}", r.render_text());
        }
        s
    }
}

/// Node kinds that stand for unknown code (used by tests and the CLI).
pub fn is_top(kind: &NodeKind) -> bool {
    matches!(kind, NodeKind::TopIn | NodeKind::TopOut)
}

/// At most this many contributor lines per "why widened" block; the JSON lists every one.
const MAX_WHY_LINES: usize = 20;

/// IM-17 text: the missing information per version; one block when both versions agree.
/// Each contributor names its op, reason, location and source reference (IM-22). Unresolved
/// calls are only counted here: they are named once, under "incomplete project" (IM-14).
/// Text only: the JSON `incompleteness` member is unchanged.
fn render_incompleteness(s: &mut String, inc: &BTreeMap<Side, Incompleteness>) {
    let both = match (inc.get(&Side::Old), inc.get(&Side::New)) {
        (Some(a), Some(b)) if a == b => Some(a),
        _ => None,
    };
    let blocks: Vec<(String, &Incompleteness)> = match both {
        Some(i) => vec![(String::from("both versions"), i)],
        None => inc
            .iter()
            .map(|(side, i)| (format!("{} version", side.as_str()), i))
            .collect(),
    };
    for (label, i) in blocks {
        let _ = writeln!(s, "  why widened ({label}): {}", i.headline());
        let listed: Vec<_> = i
            .contributors
            .iter()
            .filter(|c| c.kind != ContributorKind::UnresolvedCall)
            .collect();
        for c in listed.iter().take(MAX_WHY_LINES) {
            let _ = writeln!(
                s,
                "    [{}] {} n{}/op{} {}{}{}{}",
                c.kind.as_str(),
                c.unit_name,
                c.op.net,
                c.op.op,
                c.reason,
                if c.location.is_empty() {
                    String::new()
                } else {
                    format!(" {}", c.location)
                },
                if c.writes_top { " (writes Top)" } else { "" },
                if c.source.is_empty() {
                    String::new()
                } else {
                    format!(" @{}", c.source.join(";"))
                },
            );
        }
        if listed.len() > MAX_WHY_LINES {
            let _ = writeln!(
                s,
                "    ... and {} more (JSON member incompleteness lists every one)",
                listed.len() - MAX_WHY_LINES
            );
        }
    }
}
