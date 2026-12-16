//! Backward/forward slicing, standard-to-safety feeder traces and shortest witness paths
//! (`ANALYSIS_SPEC.md` §c.2, §d, §e, §g.5) over the ScanDG of `lp-graph`.
//!
//! - [`Criterion`] is the stable interface with `lp-safety`, which produces criteria from the
//!   confirmed safety-function register and the boundary.
//! - [`Slicer`] builds the graph(s) once and slices each criterion in mode `ci`, `is` or
//!   `ci+refine` (ADR-0021 D-08: pilots default to `ci+refine`).
//! - [`feeder::trace`] computes the §e feeder trace for every location of the boundary set `B`.
//!
//! Results are deterministic: node sets are bitsets over canonically ordered nodes, every list
//! is sorted, and no result depends on time. The output is decision support: it flags what a
//! change may influence and why; it never certifies anything.
#![forbid(unsafe_code)]

mod criterion;
pub mod feeder;
mod reach;
mod report;
mod witness;

use std::collections::{BTreeMap, BTreeSet};

use lp_catalog::Catalogue;
use lp_graph::{BitSet, GraphError, GraphOptions, IoClass, Mode, NodeKind, OpRef, ScanDg};
use lp_ir::Location;
use lp_model::ProjectModel;

pub use criterion::{Criterion, CriterionKind};
pub use reach::{Direction, Seed, Tier, edge_tier, node_tier, reach, tiers};
pub use report::{OpLine, Refine, SliceReport, Sources, TierCounts, WitnessLine};
pub use witness::{Cost, Hop, WitnessTree, render};

/// Slicing mode (`ANALYSIS_SPEC.md` §d.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum SliceMode {
    /// Context-insensitive.
    Ci,
    /// Instance-sensitive.
    Is,
    /// `ci`, then `is` for criteria whose `ci` slice depends on an `M` edge (ADR-0021 D-08).
    #[default]
    CiRefine,
}

impl SliceMode {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ci => "ci",
            Self::Is => "is",
            Self::CiRefine => "ci+refine",
        }
    }

    /// Parses the canonical spelling.
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Ci, Self::Is, Self::CiRefine]
            .into_iter()
            .find(|m| m.as_str() == s)
    }
}

/// The seeds of a criterion in a graph (`ANALYSIS_SPEC.md` §c.2).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Seeds {
    /// Seed nodes with the tier their selection allows, sorted, unique.
    pub seeds: Vec<Seed>,
    /// Criterion locations with no node to seed (never accessed, or not in the project).
    pub unmatched: Vec<String>,
}

/// Computes the seeds of a criterion.
///
/// - `SafetyOutput`/`SafetyDomainOutput` (K1/K2): every definition of an overlapping
///   location (also killed ones: the `Obs(l)` rule), its `Post` and its process-image `Out`.
/// - `SafetyInput`: the value sources of an overlapping location (`In`, `Pre`, `Ext`) and its
///   reads; the slice goes forward.
/// - `StandardTagReadBySafety` (K4): the read ops of an overlapping location inside F-units.
#[allow(
    clippy::many_single_char_names,
    reason = "names follow the spec notation"
)]
pub fn seeds(g: &ScanDg, c: &Criterion) -> Seeds {
    let mut out: BTreeMap<u32, Tier> = BTreeMap::new();
    let mut unmatched = Vec::new();
    let add = |n: Option<u32>, t: Tier, out: &mut BTreeMap<u32, Tier>| {
        if let Some(n) = n {
            let e = out.entry(n).or_insert(t);
            if t > *e {
                *e = t;
            }
        }
    };
    for loc in &c.locations {
        let Some(l) = g.global_loc(loc) else {
            unmatched.push(lp_model::model::fmt_location(loc));
            continue;
        };
        let before = out.len();
        for &(l2, fl) in g.overlaps().of(l) {
            let f = g.flags(fl);
            let t = if f.w != 0 {
                Tier::All
            } else if f.m != 0 {
                Tier::Unwidened
            } else {
                Tier::Fine
            };
            match c.kind {
                CriterionKind::SafetyOutput | CriterionKind::SafetyDomainOutput => {
                    for &d in g.defs_of(l2) {
                        add(Some(d), t, &mut out);
                    }
                    for p in g.per_context(l2, true) {
                        add(Some(p), t, &mut out);
                    }
                    if g.locs().info(l2).is_some_and(|i| i.io == IoClass::Output) {
                        add(g.find(&NodeKind::Out(l2)), t, &mut out);
                    }
                }
                CriterionKind::SafetyInput => {
                    for k in [NodeKind::In(l2), NodeKind::Ext(l2)] {
                        add(g.find(&k), t, &mut out);
                    }
                    for p in g.per_context(l2, false) {
                        add(Some(p), t, &mut out);
                    }
                    for &u in g.uses_of(l2) {
                        add(Some(u), t, &mut out);
                    }
                }
                CriterionKind::StandardTagReadBySafety => {
                    for (src, _) in value_sources_at_reads(g, l, l2) {
                        add(Some(src), t, &mut out);
                    }
                }
            }
        }
        if out.len() == before {
            unmatched.push(g.locs().display(l).to_owned());
        }
    }
    unmatched.sort();
    unmatched.dedup();
    Seeds {
        seeds: out
            .into_iter()
            .map(|(node, tier)| Seed { node, tier })
            .collect(),
        unmatched,
    }
}

/// The dependences that carry the value of `l` (via overlapping `l2`) into the read ops of
/// `l2` inside F-units: `(source node, read node)`. Seeding at these sources instead of the
/// read op keeps the other operands of the op out of the feeder of `l` (`DESIGN_NOTES.md` S-06).
pub fn value_sources_at_reads(g: &ScanDg, l: u32, l2: u32) -> Vec<(u32, u32)> {
    let over: BTreeSet<u32> = g.overlaps().of(l).iter().map(|(x, _)| *x).collect();
    let mut out = Vec::new();
    for &u in g.uses_of(l2) {
        if !g.in_f_unit(u) {
            continue;
        }
        for &e in g.in_edges(u) {
            let Some(edge) = g.edge(e) else { continue };
            let top = matches!(g.node(edge.src).map(|n| &n.kind), Some(NodeKind::TopIn));
            if over.contains(&edge.loc) || top {
                out.push((edge.src, u));
            }
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The direction a criterion kind is sliced in.
pub const fn direction(kind: CriterionKind) -> Direction {
    if kind.is_forward() {
        Direction::Forward
    } else {
        Direction::Backward
    }
}

/// The ops (frame-independent) of a node set.
pub fn ops_of(g: &ScanDg, set: &BitSet) -> BTreeSet<OpRef> {
    set.iter()
        .filter_map(|n| u32::try_from(n).ok())
        .filter_map(|n| g.op_ref(n))
        .collect()
}

/// The ops of a criterion's slice with the best tier on which any of their nodes is reached.
pub fn op_tiers(g: &ScanDg, c: &Criterion) -> BTreeMap<OpRef, Tier> {
    let seed = seeds(g, c);
    let best = tiers(g, &seed.seeds, direction(c.kind));
    op_tiers_of(g, &best)
}

/// The ops of node tiers `best` with their best tier (keys borrowed while collecting).
fn op_tiers_of(g: &ScanDg, best: &[Option<Tier>]) -> BTreeMap<OpRef, Tier> {
    let mut acc: BTreeMap<(&lp_ir::Sik, u32, u32), Tier> = BTreeMap::new();
    for (node, tier) in best.iter().enumerate() {
        let (Some(tier), Ok(node)) = (tier, u32::try_from(node)) else {
            continue;
        };
        if let Some(key) = g.op_key(node) {
            let slot = acc.entry(key).or_insert(*tier);
            if *tier > *slot {
                *slot = *tier;
            }
        }
    }
    acc.into_iter()
        .map(|((unit, net, op), t)| {
            (
                OpRef {
                    unit: unit.clone(),
                    net,
                    op,
                },
                t,
            )
        })
        .collect()
}

/// Seeds and node tiers of a criterion in one graph.
fn sliced(g: &ScanDg, c: &Criterion) -> (Seeds, Vec<Option<Tier>>) {
    let s = seeds(g, c);
    let best = tiers(g, &s.seeds, direction(c.kind));
    (s, best)
}

/// Builds graphs on demand and slices criteria.
#[derive(Debug)]
pub struct Slicer<'a> {
    model: &'a ProjectModel,
    catalog: &'a Catalogue,
    mode: SliceMode,
    opts: GraphOptions,
    extra: Vec<Location>,
    ci: Option<ScanDg>,
    is: Option<ScanDg>,
}

impl<'a> Slicer<'a> {
    /// A slicer for `criteria` (their locations are interned in every graph built).
    pub fn new(
        model: &'a ProjectModel,
        catalog: &'a Catalogue,
        mode: SliceMode,
        opts: &GraphOptions,
        criteria: &[Criterion],
    ) -> Self {
        let extra: BTreeSet<Location> = criteria
            .iter()
            .flat_map(|c| c.locations.iter().cloned())
            .collect();
        Self {
            model,
            catalog,
            mode,
            opts: opts.clone(),
            extra: extra.into_iter().collect(),
            ci: None,
            is: None,
        }
    }

    /// The mode.
    pub const fn mode(&self) -> SliceMode {
        self.mode
    }

    /// The graph of a mode, built on first use.
    ///
    /// # Errors
    /// [`GraphError`] from construction.
    pub fn graph(&mut self, mode: Mode) -> Result<&ScanDg, GraphError> {
        let slot = match mode {
            Mode::Ci => &mut self.ci,
            Mode::Is => &mut self.is,
        };
        if slot.is_none() {
            let opts = GraphOptions {
                mode,
                ..self.opts.clone()
            };
            *slot = Some(ScanDg::build(self.model, self.catalog, &opts, &self.extra)?);
        }
        slot.as_ref().ok_or(GraphError::NoDevice)
    }

    /// Slices one criterion.
    ///
    /// # Errors
    /// [`GraphError`] from graph construction.
    pub fn slice(&mut self, c: &Criterion) -> Result<SliceReport, GraphError> {
        match self.mode {
            SliceMode::Ci => Ok(SliceReport::compute(self.graph(Mode::Ci)?, c, "ci")),
            SliceMode::Is => Ok(SliceReport::compute(self.graph(Mode::Is)?, c, "is")),
            SliceMode::CiRefine => {
                // Decide on op tiers first; build the full report (witness tree, sources)
                // only for the graph whose slice is returned, from the tiers already computed.
                self.graph(Mode::Ci)?;
                let ci = self.ci.as_ref().ok_or(GraphError::NoDevice)?;
                let (ci_seeds, ci_best) = sliced(ci, c);
                let ci_tiers = op_tiers_of(ci, &ci_best);
                let ci_ops: BTreeSet<OpRef> = ci_tiers.keys().cloned().collect();
                let refine = |triggered: bool, is_ops: usize, projection_ok: bool| Refine {
                    triggered,
                    ci_ops: ci_ops.len(),
                    is_ops,
                    projection_ok,
                };
                if !ci_tiers.values().any(|t| *t == Tier::Unwidened) {
                    let mut r = SliceReport::from_tiers(ci, c, "ci+refine", ci_seeds, &ci_best);
                    r.refine = Some(refine(false, ci_ops.len(), true));
                    return Ok(r);
                }
                self.graph(Mode::Is)?;
                let (Some(ci), Some(is)) = (self.ci.as_ref(), self.is.as_ref()) else {
                    return Err(GraphError::NoDevice);
                };
                let (is_seeds, is_best) = sliced(is, c);
                let is_ops: BTreeSet<OpRef> = op_tiers_of(is, &is_best).into_keys().collect();
                // AN-03: π(Slice_is) ⊆ Slice_ci. If it does not hold (an internal error), keep
                // the larger ci slice: never report less because of a refinement.
                if !is_ops.is_subset(&ci_ops) {
                    let mut r = SliceReport::from_tiers(ci, c, "ci+refine", ci_seeds, &ci_best);
                    r.refine = Some(refine(true, is_ops.len(), false));
                    return Ok(r);
                }
                let mut r = SliceReport::from_tiers(is, c, "ci+refine", is_seeds, &is_best);
                r.refine = Some(refine(true, is_ops.len(), true));
                Ok(r)
            }
        }
    }
}
