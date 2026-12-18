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
mod incomplete;
mod reach;
mod report;
mod witness;

use std::collections::{BTreeMap, BTreeSet};

use lp_catalog::Catalogue;
use lp_graph::{BitSet, GraphError, GraphOptions, IoClass, Mode, NodeKind, OpRef, ScanDg};
use lp_ir::Location;
use lp_model::ProjectModel;

pub use criterion::{Criterion, CriterionKind};
pub use incomplete::{Contributor, ContributorKind, Incompleteness};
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

/// The ops of node tiers `best` as sorted `(unit rank, network, op)` slots of `g`
/// ([`ScanDg::op_slot`]) with their best tier.
fn op_slots(g: &ScanDg, best: &[Option<Tier>]) -> Vec<((u32, u32, u32), Tier)> {
    let mut acc: BTreeMap<(u32, u32, u32), Tier> = BTreeMap::new();
    for (node, tier) in best.iter().enumerate() {
        let (Some(tier), Ok(node)) = (tier, u32::try_from(node)) else {
            continue;
        };
        if let Some(slot) = g.op_slot(node) {
            let e = acc.entry(slot).or_insert(*tier);
            if *tier > *e {
                *e = *tier;
            }
        }
    }
    acc.into_iter().collect()
}

/// The ops of node tiers `best` with their best tier.
fn op_tiers_of(g: &ScanDg, best: &[Option<Tier>]) -> BTreeMap<OpRef, Tier> {
    op_slots(g, best)
        .into_iter()
        .filter_map(|((rank, net, op), t)| {
            let unit = g.op_unit(rank)?.clone();
            Some((OpRef { unit, net, op }, t))
        })
        .collect()
}

/// `true` if every op of `sub` (slots of graph `gs`) is an op of `sup` (slots of graph `gp`):
/// unit ranks are mapped through the SIKs, both lists are sorted, one merge pass.
fn ops_subset(
    gs: &ScanDg,
    sub: &[((u32, u32, u32), Tier)],
    gp: &ScanDg,
    sup: &[((u32, u32, u32), Tier)],
) -> bool {
    let mut j = 0;
    let mut rank_map: BTreeMap<u32, Option<u32>> = BTreeMap::new();
    for &((r, net, op), _) in sub {
        let mapped = *rank_map.entry(r).or_insert_with(|| {
            let sik = gs.op_unit(r)?;
            let i = gp.op_units().binary_search(sik).ok()?;
            u32::try_from(i).ok()
        });
        let Some(pr) = mapped else {
            return false;
        };
        let key = (pr, net, op);
        while j < sup.len() && sup[j].0 < key {
            j += 1;
        }
        if j >= sup.len() || sup[j].0 != key {
            return false;
        }
    }
    true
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
    /// The `is` graph was refused as too large (ADR-0059): not built again.
    is_refused: Option<GraphError>,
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
            is_refused: None,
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
        if mode == Mode::Is
            && let Some(e) = &self.is_refused
        {
            return Err(e.clone());
        }
        if slot.is_none() {
            let opts = GraphOptions {
                mode,
                ..self.opts.clone()
            };
            match ScanDg::build(self.model, self.catalog, &opts, &self.extra) {
                Ok(g) => *slot = Some(g),
                Err(e) => {
                    if mode == Mode::Is && matches!(e, GraphError::TooLarge { .. }) {
                        self.is_refused = Some(e.clone());
                    }
                    return Err(e);
                }
            }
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
                let ci_ops = op_slots(ci, &ci_best);
                let refine = |triggered: bool, is_ops: usize, projection_ok: bool| Refine {
                    triggered,
                    ci_ops: ci_ops.len(),
                    is_ops,
                    projection_ok,
                    is_refused: false,
                };
                if !ci_ops.iter().any(|(_, t)| *t == Tier::Unwidened) {
                    let mut r = SliceReport::from_tiers(ci, c, "ci+refine", ci_seeds, &ci_best);
                    r.refine = Some(refine(false, ci_ops.len(), true));
                    return Ok(r);
                }
                // ADR-0059: an is graph over the size limit keeps the ci slice (sound, AN-03).
                match self.graph(Mode::Is) {
                    Ok(_) => {}
                    Err(GraphError::TooLarge { .. }) => {
                        let ci = self.ci.as_ref().ok_or(GraphError::NoDevice)?;
                        let mut r =
                            SliceReport::from_tiers(ci, c, "ci+refine", ci_seeds, &ci_best);
                        r.refine = Some(Refine {
                            is_refused: true,
                            ..refine(true, 0, true)
                        });
                        return Ok(r);
                    }
                    Err(e) => return Err(e),
                }
                let (Some(ci), Some(is)) = (self.ci.as_ref(), self.is.as_ref()) else {
                    return Err(GraphError::NoDevice);
                };
                let (is_seeds, is_best) = sliced(is, c);
                let is_ops = op_slots(is, &is_best);
                // AN-03: π(Slice_is) ⊆ Slice_ci. If it does not hold (an internal error), keep
                // the larger ci slice: never report less because of a refinement.
                if !ops_subset(is, &is_ops, ci, &ci_ops) {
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

#[cfg(test)]
mod tests {
    #![allow(clippy::expect_used, clippy::unwrap_used, reason = "unit tests")]

    use std::fmt::Write as _;

    use super::*;

    const SRC: &str = "\
ORGANIZATION_BLOCK \"Main\"\nBEGIN\n  \"D\".a := \"i0\";\n  \"Fc\"(x := \"D\".a, r => \"D\".b);\n  \"Q1\" := \"D\".b;\n  \"D\".c := \"i1\";\n  \"Fc\"(x := \"D\".c, r => \"D\".d);\n  \"Q2\" := \"D\".d;\nEND_ORGANIZATION_BLOCK\n\
FUNCTION \"Fc\" : Void\nVAR_INPUT x : Bool; END_VAR\nVAR_OUTPUT r : Bool; END_VAR\nBEGIN\n  #r := #x;\nEND_FUNCTION\n\
DATA_BLOCK \"D\"\nVAR a : Bool; b : Bool; c : Bool; d : Bool; END_VAR\nBEGIN\nEND_DATA_BLOCK\n";

    fn tags() -> String {
        let mut s = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<Document>\n  <Engineering version=\"V19\" />\n  <SW.Tags.PlcTagTable ID=\"0\">\n    <AttributeList><Name>IO</Name></AttributeList>\n    <ObjectList>\n",
        );
        for (i, (n, a)) in [
            ("i0", "%I0.0"),
            ("i1", "%I0.1"),
            ("Q1", "%Q0.0"),
            ("Q2", "%Q0.1"),
        ]
        .iter()
        .enumerate()
        {
            let _ = writeln!(
                s,
                "      <SW.Tags.PlcTag ID=\"{}\" CompositionName=\"Tags\"><AttributeList><DataTypeName>Bool</DataTypeName><LogicalAddress>{a}</LogicalAddress><Name>{n}</Name></AttributeList></SW.Tags.PlcTag>",
                i + 1
            );
        }
        s.push_str("    </ObjectList>\n  </SW.Tags.PlcTagTable>\n</Document>\n");
        s
    }

    fn criterion(ing: &lp_intake::Ingested, tag: &str) -> Criterion {
        let dev = &ing.model.project.devices[&ing.model.device];
        let (sik, _) = dev.tags.iter().find(|(_, d)| d.name == tag).unwrap();
        Criterion {
            id: tag.to_owned(),
            locations: vec![Location::decl(sik.clone(), &[])],
            kind: CriterionKind::SafetyOutput,
        }
    }

    /// The slot-based subset check agrees with the subset of `OpRef` sets, across graphs.
    #[test]
    fn ops_subset_agrees_with_opref_sets() {
        let mut m = lp_intake::MemSource::new();
        m.file("main.scl", SRC.as_bytes().to_vec());
        m.file("PLC tags/IO.xml", tags().into_bytes());
        let ing = lp_intake::ingest(&m, &lp_intake::IngestOptions::default());
        let cat = Catalogue::builtin().unwrap();
        let cs = [criterion(&ing, "Q1"), criterion(&ing, "Q2")];
        let ci = ScanDg::build(&ing.model, cat, &GraphOptions::default(), &[]).unwrap();
        let is_opts = GraphOptions {
            mode: Mode::Is,
            ..GraphOptions::default()
        };
        let is = ScanDg::build(&ing.model, cat, &is_opts, &[]).unwrap();
        let mut checked = 0;
        for a in &cs {
            for b in &cs {
                for (ga, gb) in [(&is, &ci), (&ci, &is), (&ci, &ci), (&is, &is)] {
                    let (_, best_a) = sliced(ga, a);
                    let (_, best_b) = sliced(gb, b);
                    let sa = op_slots(ga, &best_a);
                    let sb = op_slots(gb, &best_b);
                    let ra: BTreeSet<OpRef> = op_tiers_of(ga, &best_a).into_keys().collect();
                    let rb: BTreeSet<OpRef> = op_tiers_of(gb, &best_b).into_keys().collect();
                    assert_eq!(ops_subset(ga, &sa, gb, &sb), ra.is_subset(&rb));
                    checked += usize::from(!ra.is_subset(&rb));
                }
            }
        }
        assert!(checked > 0, "no negative case exercised");
    }
}
