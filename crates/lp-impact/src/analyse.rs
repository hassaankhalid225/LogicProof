//! One safety function in one graph of one version (`ANALYSIS_SPEC.md` §g.2, §g.3, §g.5,
//! §g.6).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use lp_graph::{BitSet, NodeKind, OpRef, ScanDg};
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
    /// Some seed is reached without `W` flags, but only through `M` flags.
    pub merged_any: bool,
    /// Some seed is reached on a path without `W` and `K` flags.
    pub not_coarse: bool,
    /// Explanation path (affected seeds first, else widened seeds).
    pub path: Option<Path>,
    /// Backward slice at every tier (`Back_v(SF)`).
    pub back_all: BitSet,
    /// Backward slice without widened paths.
    pub back_unwidened: BitSet,
    /// Ops of the backward slice (AN-03 check).
    pub back_ops: BTreeSet<OpRef>,
    /// Invisible-content units in the backward slice (V4).
    pub invisible: BTreeSet<Sik>,
    /// Inputs (`In`, `Ext`, `Init`) of the backward slice: location key → (label, kinds).
    pub inputs: BTreeMap<String, (String, BTreeSet<&'static str>)>,
    /// Criterion locations with no node.
    pub unmatched: Vec<String>,
    /// The witness tree (for paths through unchanged units); dropped (`None`) once the
    /// function is assessed and no change reaches it.
    pub tree: Option<WitnessTree>,
}

/// Backward reachability from the criterion seeds over edges without `W` and `K` flags
/// (and without widened nodes): the paths that are not `coarse` (§g.3).
fn reach_not_coarse(g: &ScanDg, crit: &[Seed]) -> BitSet {
    let mut seen = BitSet::new(g.node_count());
    let mut work: VecDeque<u32> = VecDeque::new();
    let ok_node = |n: u32| !g.node(n).is_some_and(|x| x.widened);
    for s in crit {
        if matches!(s.tier, Tier::Fine | Tier::Unwidened)
            && ok_node(s.node)
            && seen.insert(s.node as usize)
        {
            work.push_back(s.node);
        }
    }
    while let Some(v) = work.pop_front() {
        for &e in g.in_edges(v) {
            let Some(edge) = g.edge(e) else { continue };
            let f = g.flags(edge.flags);
            if f.w != 0 || !f.k.is_empty() || !ok_node(edge.src) {
                continue;
            }
            if seen.insert(edge.src as usize) {
                work.push_back(edge.src);
            }
        }
    }
    seen
}

fn path_of(g: &ScanDg, tree: &WitnessTree, cands: &BTreeSet<u32>) -> Option<Path> {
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
            .is_some_and(|x| x.widen_reasons.iter().any(|r| r == "not-scheduled"))
    });
    let unknown_caller = on_path.iter().any(|n| {
        g.node(*n)
            .is_some_and(|x| x.widen_reasons.iter().any(|r| r == "unknown-caller"))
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

/// Analyses one criterion against the seeds of one version.
pub fn analyse(
    g: &ScanDg,
    crit: &Criterion,
    delta: &SeedMap,
    invisible_units: &BTreeSet<Sik>,
    renames: Option<&lp_diff::Renames>,
) -> SideResult {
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
    let nc = reach_not_coarse(g, &cs.seeds);
    let not_coarse = affected.iter().any(|n| nc.contains(*n as usize));
    let tree = WitnessTree::new(g, &cs.seeds, Direction::Backward);
    let path = if affected.is_empty() {
        path_of(g, &tree, &widened)
    } else {
        path_of(g, &tree, &affected)
    };
    let mut back_all = BitSet::new(g.node_count());
    let mut back_unwidened = BitSet::new(g.node_count());
    let mut back_ops = BTreeSet::new();
    let mut invisible = BTreeSet::new();
    let mut inputs = BTreeMap::new();
    for (i, t) in best.iter().enumerate() {
        let (Some(t), Ok(n)) = (t, u32::try_from(i)) else {
            continue;
        };
        back_all.insert(i);
        if *t >= Tier::Unwidened {
            back_unwidened.insert(i);
        }
        if let Some(r) = g.op_ref(n) {
            if invisible_units.contains(&r.unit) {
                invisible.insert(r.unit.clone());
            }
            back_ops.insert(r);
        }
        if let Some(f) = g.frame_of(n)
            && invisible_units.contains(&f.unit)
        {
            invisible.insert(f.unit.clone());
        }
        let kind = match g.node(n).map(|x| &x.kind) {
            Some(NodeKind::In(l)) => Some(("input", *l)),
            Some(NodeKind::Ext(l)) => Some(("external write", *l)),
            Some(NodeKind::Init(l)) => Some(("start value", *l)),
            _ => None,
        };
        if let Some((k, l)) = kind
            && let Some(key) = g.locs().key(l)
        {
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
            inputs
                .entry(id)
                .or_insert_with(|| (label, BTreeSet::new()))
                .1
                .insert(k);
        }
    }
    SideResult {
        affected,
        widened,
        unmerged,
        merged_any,
        not_coarse,
        path,
        back_all,
        back_unwidened,
        back_ops,
        invisible,
        inputs,
        unmatched: cs.unmatched,
        tree: Some(tree),
    }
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
