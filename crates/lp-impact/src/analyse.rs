//! One safety function in one graph of one version (`ANALYSIS_SPEC.md` §g.2, §g.3, §g.5,
//! §g.6).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use lp_graph::{BitSet, NodeKind, ScanDg};
use lp_ir::Sik;
use lp_slice::{Cost, Criterion, Direction, Seed, Tier, WitnessTree, render, seeds, tiers};

use crate::map::SeedMap;

/// A rendered explanation path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Path {
    /// Cost vector (§g.5).
    pub cost: Cost,
    /// Start node.
    pub start: u32,
    /// Rendered lines.
    pub lines: Vec<String>,
    /// The path passes through a `Top` hub (an unresolved call or unknown code).
    pub top: bool,
    /// Units whose code nodes are on the path.
    pub units: BTreeSet<Sik>,
    /// The path passes through code that no declared task reaches (lp-graph G-19).
    pub not_scheduled: bool,
    /// The path passes through code entered only from unknown code (lp-graph G-20).
    pub unknown_caller: bool,
    /// The node each rendered line stands for, aligned with `lines` (traceability graph,
    /// `DESIGN_NOTES.md` IM-23).
    pub line_nodes: Vec<u32>,
}

/// The result for one safety function in one graph.
#[derive(Debug, Clone)]
pub struct SideResult {
    /// Seeds reached on a path that is not widened.
    pub affected: BTreeSet<u32>,
    /// Seeds reached only on widened paths.
    pub widened: BTreeSet<u32>,
    /// Some seed is reached on a path without `W` and `M` flags.
    pub unmerged: bool,
    /// Some seed is reached on a path without `W` and `K` flags.
    pub not_coarse: bool,
    /// Explanation path (affected seeds first, else widened seeds).
    pub path: Option<Path>,
    /// Backward slice at every tier (`Back_v(SF)`).
    pub back_all: BitSet,
    /// Backward slice without widened paths.
    pub back_unwidened: BitSet,
    /// Invisible-content units in the backward slice (V4).
    pub invisible: BTreeSet<Sik>,
    /// Inputs (`In`, `Ext`, `Init`) of the backward slice, in location-id order: per input
    /// group of the graph's [`Prepared`] tables, the label of its first node in the slice
    /// and the kinds of its nodes in the slice ([`KINDS`] bits).
    pub inputs: Vec<(u32, u32, u8)>,
    /// Criterion locations with no node.
    pub unmatched: Vec<String>,
    /// The witness tree, kept only when a change reaches the function on a path that is not
    /// widened (it is read again for the paths through unchanged units, §g.4); `None`
    /// otherwise (IM-25).
    pub tree: Option<WitnessTree>,
}

/// The first phase of [`analyse`]: everything the verdict rules and the `ci+refine` choice
/// read (tiers, reached seeds, the slices), without the explanation (IM-25).
#[derive(Debug, Clone)]
pub struct Assessed {
    affected: BTreeSet<u32>,
    widened: BTreeSet<u32>,
    unmerged: bool,
    merged_any: bool,
    not_coarse: bool,
    /// Backward slice at every tier.
    pub back_all: BitSet,
    back_unwidened: BitSet,
    unmatched: Vec<String>,
    seeds: Vec<Seed>,
}

impl Assessed {
    /// Some seed is reached only through `M` flags, or only on widened paths: the
    /// `ci+refine` trigger (ADR-0021 D-08).
    pub fn needs_refine(&self) -> bool {
        self.merged_any || (self.affected.is_empty() && !self.widened.is_empty())
    }
}

/// The kinds of input nodes, in the order their names sort (the order of the rendered list).
pub const KINDS: [&str; 3] = ["external write", "input", "start value"];

fn kind_bit(k: &str) -> u8 {
    KINDS.iter().position(|x| *x == k).map_or(0, |i| 1_u8 << i)
}

/// One input location of a graph: the input nodes (`In`, `Ext`, `Init`) with the same id.
#[derive(Debug, Clone, Default)]
struct InputGroup {
    /// Location id (semantic canonical location in new names, or `local:<label>`).
    id: String,
    /// Members in node order: node, label index, kind bit.
    members: Vec<(u32, u32, u8)>,
}

/// Per-graph tables that every function's explanation reads (IM-25): computed once per graph
/// instead of once per function.
#[derive(Debug, Clone, Default)]
pub struct Prepared {
    /// Input groups sorted by id.
    inputs: Vec<InputGroup>,
    /// Labels of input nodes.
    labels: Vec<String>,
    /// Units whose content is invisible and that have frames in the graph.
    invisible_units: Vec<Sik>,
    /// Code nodes of those units in node order: node, index into `invisible_units`.
    invisible_nodes: Vec<(u32, u32)>,
    /// Dense op id of every node (index into `ops`), `u32::MAX` for nodes that are not code.
    op_id: Vec<u32>,
    /// The distinct ops of the graph as `ScanDg::op_slot` keys, sorted.
    ops: Vec<(u32, u32, u32)>,
}

impl Prepared {
    /// The tables of `g`. `renames` maps old-version locations to new names (old version
    /// only).
    pub fn new(
        g: &ScanDg,
        invisible_units: &BTreeSet<Sik>,
        renames: Option<&lp_diff::Renames>,
    ) -> Self {
        let mut groups: BTreeMap<String, Vec<(u32, u32, u8)>> = BTreeMap::new();
        let mut labels = Vec::new();
        for (n, info) in (0_u32..).zip(g.nodes()) {
            let (k, l) = match &info.kind {
                NodeKind::In(l) => ("input", *l),
                NodeKind::Ext(l) => ("external write", *l),
                NodeKind::Init(l) => ("start value", *l),
                _ => continue,
            };
            let Some(key) = g.locs().key(l) else {
                continue;
            };
            let label = g.locs().display(l).to_owned();
            let id = match key.frame {
                None => {
                    let loc = renames.map_or_else(|| key.loc.clone(), |r| r.loc(&key.loc, None));
                    lp_canon::to_canonical_string(&lp_ir::ToCanonical::to_canonical(
                        &loc,
                        lp_ir::Form::Semantic,
                    ))
                }
                Some(_) => format!("local:{label}"),
            };
            let li = u32::try_from(labels.len()).unwrap_or(u32::MAX);
            labels.push(label);
            groups.entry(id).or_default().push((n, li, kind_bit(k)));
        }
        let inputs = groups
            .into_iter()
            .map(|(id, members)| InputGroup { id, members })
            .collect();
        let mut inv_units: BTreeMap<&Sik, u32> = BTreeMap::new();
        for f in g.frames() {
            if invisible_units.contains(&f.unit) {
                let next = u32::try_from(inv_units.len()).unwrap_or(u32::MAX);
                inv_units.entry(&f.unit).or_insert(next);
            }
        }
        let mut invisible_nodes = Vec::new();
        if !inv_units.is_empty() {
            for (n, info) in (0_u32..).zip(g.nodes()) {
                let Some(f) = info.kind.frame().and_then(|f| g.frames().get(f as usize)) else {
                    continue;
                };
                if let Some(i) = inv_units.get(&f.unit) {
                    invisible_nodes.push((n, *i));
                }
            }
        }
        let mut order: Vec<(&Sik, u32)> = inv_units.into_iter().collect();
        order.sort_by_key(|(_, i)| *i);
        let invisible_units = order.into_iter().map(|(u, _)| u.clone()).collect();
        let slots: Vec<Option<(u32, u32, u32)>> = (0_u32..)
            .take(g.node_count())
            .map(|n| g.op_slot(n))
            .collect();
        let mut ops: Vec<(u32, u32, u32)> = slots.iter().flatten().copied().collect();
        ops.sort_unstable();
        ops.dedup();
        let op_id = slots
            .iter()
            .map(|s| {
                s.and_then(|s| ops.binary_search(&s).ok())
                    .and_then(|i| u32::try_from(i).ok())
                    .unwrap_or(u32::MAX)
            })
            .collect();
        Self {
            inputs,
            labels,
            invisible_units,
            invisible_nodes,
            op_id,
            ops,
        }
    }

    /// For each op of `self` (graph `g`), its dense op id in `other` (graph `go`), or
    /// `u32::MAX` if `go` has no such op (the AN-03 comparison, see [`ops_subset`]).
    pub fn op_map(&self, g: &ScanDg, other: &Self, go: &ScanDg) -> Vec<u32> {
        let rank: Vec<Option<u32>> = g
            .op_units()
            .iter()
            .map(|u| {
                go.op_units()
                    .binary_search(u)
                    .ok()
                    .and_then(|r| u32::try_from(r).ok())
            })
            .collect();
        self.ops
            .iter()
            .map(|(r, net, op)| {
                rank.get(*r as usize)
                    .copied()
                    .flatten()
                    .and_then(|r| other.ops.binary_search(&(r, *net, *op)).ok())
                    .and_then(|i| u32::try_from(i).ok())
                    .unwrap_or(u32::MAX)
            })
            .collect()
    }

    /// The inputs of a result as the first version's map: location id → (label, kinds).
    #[cfg(test)]
    pub fn inputs_map(
        &self,
        inputs: &[(u32, u32, u8)],
    ) -> BTreeMap<String, (String, BTreeSet<&'static str>)> {
        inputs
            .iter()
            .map(|(gi, li, kinds)| {
                let g = &self.inputs[*gi as usize];
                let ks = (0..KINDS.len())
                    .filter(|i| kinds & (1 << i) != 0)
                    .map(|i| KINDS[i])
                    .collect();
                (g.id.clone(), (self.labels[*li as usize].clone(), ks))
            })
            .collect()
    }

    /// The inputs of `mine` that `theirs` (from the tables `other`) does not have, rendered
    /// `label (kind, kind)`, in id order (§g.6).
    pub fn inputs_not_in(
        &self,
        mine: &[(u32, u32, u8)],
        other: &Self,
        theirs: &[(u32, u32, u8)],
    ) -> Vec<String> {
        let ids: BTreeSet<&str> = theirs
            .iter()
            .filter_map(|(gi, _, _)| other.inputs.get(*gi as usize))
            .map(|g| g.id.as_str())
            .collect();
        let mut out = Vec::new();
        for (gi, li, kinds) in mine {
            let Some(g) = self.inputs.get(*gi as usize) else {
                continue;
            };
            if ids.contains(g.id.as_str()) {
                continue;
            }
            let label = self.labels.get(*li as usize).map_or("?", String::as_str);
            let ks: Vec<&str> = (0..KINDS.len())
                .filter(|i| kinds & (1 << i) != 0)
                .map(|i| KINDS[i])
                .collect();
            out.push(format!("{label} ({})", ks.join(", ")));
        }
        out
    }
}

/// `true` if some node of `targets` is reached backward from the criterion seeds over edges
/// without `W` and `K` flags (and without widened nodes): a path that is not `coarse`
/// (§g.3). The search stops at the first target (IM-25).
fn reaches_not_coarse(g: &ScanDg, crit: &[Seed], targets: &BTreeSet<u32>) -> bool {
    let mut seen = BitSet::new(g.node_count());
    let mut work: VecDeque<u32> = VecDeque::new();
    let ok_node = |n: u32| !g.is_widened(n);
    // Per interned flag set: the edge may be used (no `W`, no `K`).
    let usable: Vec<bool> = g
        .flag_sets()
        .iter()
        .map(|f| f.w == 0 && f.k.is_empty())
        .collect();
    for s in crit {
        if matches!(s.tier, Tier::Fine | Tier::Unwidened)
            && ok_node(s.node)
            && seen.insert(s.node as usize)
        {
            if targets.contains(&s.node) {
                return true;
            }
            work.push_back(s.node);
        }
    }
    while let Some(v) = work.pop_front() {
        for &e in g.in_edges(v) {
            let Some(edge) = g.edge(e) else { continue };
            let ok = usable.get(edge.flags as usize).copied().unwrap_or_else(|| {
                let f = g.flags(edge.flags);
                f.w == 0 && f.k.is_empty()
            });
            if !ok || !ok_node(edge.src) {
                continue;
            }
            if seen.insert(edge.src as usize) {
                if targets.contains(&edge.src) {
                    return true;
                }
                work.push_back(edge.src);
            }
        }
    }
    false
}

pub(crate) fn path_of(g: &ScanDg, tree: &WitnessTree, cands: &BTreeSet<u32>) -> Option<Path> {
    let best = cands
        .iter()
        .filter_map(|n| tree.cost(*n).map(|c| (c, *n)))
        .min()?;
    let hops = tree.path(g, best.1)?;
    let on_path: Vec<u32> = std::iter::once(best.1)
        .chain(hops.iter().map(|h| h.dst))
        .collect();
    let top = on_path.iter().any(|n| {
        matches!(
            g.node(*n).map(|x| &x.kind),
            Some(NodeKind::TopIn | NodeKind::TopOut)
        )
    });
    let units = on_path
        .iter()
        .filter_map(|n| g.frame_of(*n).map(|f| f.unit.clone()))
        .collect();
    let not_scheduled = on_path.iter().any(|n| {
        g.node(*n)
            .is_some_and(|x| x.widen_reasons().iter().any(|r| r == "not-scheduled"))
    });
    let unknown_caller = on_path.iter().any(|n| {
        g.node(*n)
            .is_some_and(|x| x.widen_reasons().iter().any(|r| r == "unknown-caller"))
    });
    Some(Path {
        cost: best.0,
        start: best.1,
        line_nodes: crate::trace::line_nodes(g, best.1, &hops),
        lines: render(g, best.1, &hops),
        top,
        units,
        not_scheduled,
        unknown_caller,
    })
}

/// The first phase of the analysis of one criterion against the seeds of one version: the
/// tiers of the backward slice, the reached seeds and the slices (`ANALYSIS_SPEC.md` §g.2,
/// §g.3).
pub fn assess(g: &ScanDg, crit: &Criterion, delta: &SeedMap) -> Assessed {
    let cs = seeds(g, crit);
    let best = tiers(g, &cs.seeds, Direction::Backward);
    let mut affected = BTreeSet::new();
    let mut widened = BTreeSet::new();
    let mut unmerged = false;
    let mut merged_any = false;
    for &n in delta.nodes.keys() {
        match best.get(n as usize).copied().flatten() {
            Some(Tier::All) => {
                widened.insert(n);
            }
            Some(t) => {
                affected.insert(n);
                unmerged |= t >= Tier::Unmerged;
                merged_any |= t == Tier::Unwidened;
            }
            None => {}
        }
    }
    // `not_coarse` is only ever true for an affected seed.
    let not_coarse = !affected.is_empty() && reaches_not_coarse(g, &cs.seeds, &affected);
    let n = g.node_count();
    let tier = |i: usize| best.get(i).copied().flatten();
    let back_all = BitSet::from_fn(n, |i| tier(i).is_some());
    let back_unwidened = BitSet::from_fn(n, |i| tier(i).is_some_and(|t| t >= Tier::Unwidened));
    Assessed {
        affected,
        widened,
        unmerged,
        merged_any,
        not_coarse,
        back_all,
        back_unwidened,
        unmatched: cs.unmatched,
        seeds: cs.seeds,
    }
}

/// The second phase: the explanation path, the inputs and the invisible units of the slice
/// (`ANALYSIS_SPEC.md` §g.5, §g.6). Run only for the results that are kept.
pub fn explain(g: &ScanDg, prep: &Prepared, a: Assessed) -> SideResult {
    let (tree, path) = if !a.affected.is_empty() {
        // The whole tree: the paths through unchanged units (§g.4) read it again.
        let tree = WitnessTree::new(g, &a.seeds, Direction::Backward);
        let path = path_of(g, &tree, &a.affected);
        (Some(tree), path)
    } else if a.widened.is_empty() {
        (None, None)
    } else {
        // Only the path to the best widened seed is read: the search may stop once every
        // widened seed is settled (`WitnessTree::new_for`, same costs and paths).
        let tree = WitnessTree::new_for(g, &a.seeds, Direction::Backward, &a.widened);
        (None, path_of(g, &tree, &a.widened))
    };
    let mut invisible = BTreeSet::new();
    for (n, u) in &prep.invisible_nodes {
        if a.back_all.contains(*n as usize)
            && let Some(u) = prep.invisible_units.get(*u as usize)
        {
            invisible.insert(u.clone());
        }
    }
    let mut inputs = Vec::new();
    for (gi, group) in (0_u32..).zip(&prep.inputs) {
        let mut first = None;
        let mut kinds = 0_u8;
        for (n, li, k) in &group.members {
            if a.back_all.contains(*n as usize) {
                first.get_or_insert(*li);
                kinds |= k;
            }
        }
        if let Some(li) = first {
            inputs.push((gi, li, kinds));
        }
    }
    SideResult {
        affected: a.affected,
        widened: a.widened,
        unmerged: a.unmerged,
        not_coarse: a.not_coarse,
        path,
        back_all: a.back_all,
        back_unwidened: a.back_unwidened,
        invisible,
        inputs,
        unmatched: a.unmatched,
        tree,
    }
}

/// AN-03: every op of the slice `small` (in a graph with tables `ps`) is an op of the slice
/// `large` (in a graph with tables `pl`). Ops are compared frame-independently, by (unit,
/// network, op), as [`lp_graph::OpRef`]; `map` is `ps.op_map(.., pl, ..)`.
pub fn ops_subset(
    ps: &Prepared,
    small: &BitSet,
    pl: &Prepared,
    large: &BitSet,
    map: &[u32],
) -> bool {
    let mut have = BitSet::new(pl.ops.len());
    for n in large.iter() {
        if let Some(&i) = pl.op_id.get(n)
            && i != u32::MAX
        {
            have.insert(i as usize);
        }
    }
    small.iter().all(|n| match ps.op_id.get(n).copied() {
        None | Some(u32::MAX) => true,
        Some(i) => map
            .get(i as usize)
            .is_some_and(|&j| j != u32::MAX && have.contains(j as usize)),
    })
}

/// Forward reachability from all seeds of a version without widened paths (for the chop).
pub fn forward(g: &ScanDg, delta: &SeedMap) -> (BitSet, WitnessTree) {
    let s: Vec<Seed> = delta
        .nodes
        .keys()
        .map(|n| Seed {
            node: *n,
            tier: Tier::Fine,
        })
        .collect();
    (
        lp_slice::reach(g, &s, Direction::Forward, Tier::Unwidened),
        WitnessTree::new(g, &s, Direction::Forward),
    )
}

/// Forward reachability from all seeds of a version without widened paths (the traceability
/// graph's chop, without the witness tree of [`forward`]).
pub fn forward_unwidened(g: &ScanDg, delta: &SeedMap) -> BitSet {
    let s: Vec<Seed> = delta
        .nodes
        .keys()
        .map(|n| Seed {
            node: *n,
            tier: Tier::Fine,
        })
        .collect();
    lp_slice::reach(g, &s, Direction::Forward, Tier::Unwidened)
}

/// Forward reachability from all seeds of a version at every tier, widened paths included
/// (for the incompleteness summary of a `V3` verdict).
pub fn forward_all(g: &ScanDg, delta: &SeedMap) -> BitSet {
    let s: Vec<Seed> = delta
        .nodes
        .keys()
        .map(|n| Seed {
            node: *n,
            tier: Tier::Fine,
        })
        .collect();
    lp_slice::reach(g, &s, Direction::Forward, Tier::All)
}
