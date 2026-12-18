//! Test oracle of the two-phase analysis (IM-25): the first version's per-function
//! analysis (`analyse`, one pass with the whole witness tree, the ops of the slice as a set
//! of [`OpRef`], the inputs as a map keyed by location id) and its `ci+refine` choice. In test
//! builds every call of `analyse_both` runs this oracle next to the new code and panics on
//! any difference, so every impact test (press fixture, random programs, chains, generated
//! S-03 projects, the golden files) also checks the new code against the first version.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use lp_graph::{BitSet, NodeKind, OpRef, ScanDg};
use lp_ir::Sik;
use lp_slice::{Criterion, Direction, Seed, SliceMode, Tier, WitnessTree, seeds, tiers};

use crate::analyse::{Path, Prepared, SideResult, path_of};
use crate::map::SeedMap;

/// The first version's result of one function in one graph.
#[derive(Debug, Clone)]
pub struct Old {
    pub affected: BTreeSet<u32>,
    pub widened: BTreeSet<u32>,
    pub unmerged: bool,
    pub merged_any: bool,
    pub not_coarse: bool,
    pub path: Option<Path>,
    pub back_all: BitSet,
    pub back_unwidened: BitSet,
    pub back_ops: BTreeSet<OpRef>,
    pub invisible: BTreeSet<Sik>,
    pub inputs: BTreeMap<String, (String, BTreeSet<&'static str>)>,
    pub unmatched: Vec<String>,
}

/// The first version's not-coarse search: the whole set.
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

/// The first version's analysis of one criterion against the seeds of one version.
pub fn analyse(
    g: &ScanDg,
    crit: &Criterion,
    delta: &SeedMap,
    invisible_units: &BTreeSet<Sik>,
    renames: Option<&lp_diff::Renames>,
) -> Old {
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
    drop(tree);
    Old {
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
    }
}

/// One version's graphs as the oracle sees them: (graph, seeds, invisible units, renames)
/// for a graph mode.
pub struct Side<'a> {
    pub ci: (&'a ScanDg, &'a SeedMap),
    pub is: Option<(&'a ScanDg, &'a SeedMap)>,
    pub invisible: &'a BTreeSet<Sik>,
    pub renames: Option<&'a lp_diff::Renames>,
    /// The note of an is graph refused as too large (ADR-0059).
    pub refused: Option<String>,
}

/// The first version's `analyse_both` (§g.2, ADR-0021 D-08): the mode and result per
/// version, and the notes.
pub fn analyse_both(
    o: &Side<'_>,
    n: &Side<'_>,
    crit_old: &Criterion,
    crit_new: &Criterion,
    mode: SliceMode,
) -> ((lp_graph::Mode, Old), (lp_graph::Mode, Old), Vec<String>) {
    use lp_graph::Mode;
    let run = |s: &Side<'_>, crit: &Criterion, m: Mode| {
        let (g, d) = match (m, s.is) {
            (Mode::Is, Some(x)) => x,
            _ => s.ci,
        };
        (m, analyse(g, crit, d, s.invisible, s.renames))
    };
    let mut notes = Vec::new();
    if mode == SliceMode::Is {
        return (
            run(o, crit_old, Mode::Is),
            run(n, crit_new, Mode::Is),
            notes,
        );
    }
    let co = run(o, crit_old, Mode::Ci);
    let cn = run(n, crit_new, Mode::Ci);
    let needs = |d: &Old| d.merged_any || (d.affected.is_empty() && !d.widened.is_empty());
    if mode == SliceMode::Ci || !(needs(&co.1) || needs(&cn.1)) {
        return (co, cn, notes);
    }
    // ADR-0059: the old version's is graph is built first; a refused one keeps ci for both.
    if let Some(note) = o.refused.as_ref().or(n.refused.as_ref()) {
        notes.push(note.clone());
        return (co, cn, notes);
    }
    let io = run(o, crit_old, Mode::Is);
    let inn = run(n, crit_new, Mode::Is);
    let ok_o = io.1.back_ops.is_subset(&co.1.back_ops);
    let ok_n = inn.1.back_ops.is_subset(&cn.1.back_ops);
    if ok_o && ok_n {
        return (io, inn, notes);
    }
    for (ok, side) in [(ok_o, "old"), (ok_n, "new")] {
        if !ok {
            notes.push(format!(
                "{side} version: instance-sensitive slice is not contained in the ci slice \
                 (AN-03); the ci results are kept"
            ));
        }
    }
    (co, cn, notes)
}

/// The first version's §g.6 lists: the inputs of `a` that `b` does not have.
pub fn inputs_not_in(
    a: &BTreeMap<String, (String, BTreeSet<&'static str>)>,
    b: &BTreeMap<String, (String, BTreeSet<&'static str>)>,
) -> Vec<String> {
    a.iter()
        .filter(|(k, _)| !b.contains_key(*k))
        .map(|(_, (label, kinds))| {
            format!(
                "{label} ({})",
                kinds.iter().copied().collect::<Vec<_>>().join(", ")
            )
        })
        .collect()
}

/// The new result `r` (tables `prep`) equals the first version's `old`; panics otherwise.
pub fn assert_same(what: &str, r: &SideResult, prep: &Prepared, old: &Old) {
    assert_eq!(r.affected, old.affected, "{what}: affected");
    assert_eq!(r.widened, old.widened, "{what}: widened");
    assert_eq!(r.unmerged, old.unmerged, "{what}: unmerged");
    assert_eq!(r.not_coarse, old.not_coarse, "{what}: not_coarse");
    assert_eq!(r.path, old.path, "{what}: path");
    assert_eq!(r.back_all, old.back_all, "{what}: back_all");
    assert_eq!(
        r.back_unwidened, old.back_unwidened,
        "{what}: back_unwidened"
    );
    assert_eq!(r.invisible, old.invisible, "{what}: invisible");
    assert_eq!(r.unmatched, old.unmatched, "{what}: unmatched");
    assert_eq!(prep.inputs_map(&r.inputs), old.inputs, "{what}: inputs");
    assert_eq!(
        r.tree.is_some(),
        !r.affected.is_empty(),
        "{what}: the whole witness tree is kept exactly for affected results"
    );
}
