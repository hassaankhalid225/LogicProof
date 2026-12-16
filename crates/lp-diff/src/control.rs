//! Control-dependence parents of every op of a unit body, for the `control-flow` category
//! (`ANALYSIS_SPEC.md` §f.5, §b.5).
//!
//! The construction follows the one of `lp-graph` (`DESIGN_NOTES.md` G-11) on the IR alone, so `lp-diff`
//! needs no graph: segments are the CFG blocks of text networks and whole graph/sequential
//! networks; networks are wired by fall-through, jumps to labels (an unknown label goes to
//! every network and the exit) and returns; post-dominators over the segment graph with a
//! virtual exit give segment control dependence (Ferrante et al.); the controllers of a
//! segment are its jump/return ops (or its last op); inside a segment a jump controls the ops
//! after it. Zones (L5X MCR) are not modelled here (`DESIGN_NOTES.md` DF-10).

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{Network, Op, OpKind, OpOrder};

/// An op of a unit body: (network index in the body, op index).
pub type OpId = (usize, usize);

#[derive(Debug, Default)]
struct Seg {
    ops: Vec<OpId>,
    succs: BTreeSet<usize>,
}

const fn is_branch(op: &Op) -> bool {
    matches!(
        op.kind,
        OpKind::Jump { .. } | OpKind::JumpList { .. } | OpKind::Return { .. }
    )
}

fn targets(op: &Op) -> Vec<String> {
    match &op.kind {
        OpKind::Jump { target, .. } => vec![target.clone()],
        OpKind::JumpList { targets, .. } => targets.clone(),
        _ => Vec::new(),
    }
}

/// One exit of a network: (segment, falls through, label targets, returns).
type Exit = (usize, bool, Vec<String>, bool);

/// `ctrl[o]` = the ops that `o` is control dependent on.
#[allow(
    clippy::too_many_lines,
    reason = "segment construction, post-dominators and dependence in one pass"
)]
pub fn control_parents(nets: &[Network]) -> BTreeMap<OpId, BTreeSet<OpId>> {
    let mut segs: Vec<Seg> = Vec::new();
    // Per network: first segment, and exits (segment, falls through, label targets, returns).
    let mut firsts: Vec<usize> = Vec::new();
    let mut outs: Vec<Vec<Exit>> = Vec::new();
    let mut partial_before: BTreeMap<usize, BTreeSet<(usize, usize)>> = BTreeMap::new();
    for (ni, net) in nets.iter().enumerate() {
        let ops = &net.ops.ops;
        let first = segs.len();
        firsts.push(first);
        let mut net_outs = Vec::new();
        match &net.ops.order {
            OpOrder::Cfg { entry, blocks } if !blocks.is_empty() => {
                let mut order: Vec<usize> = vec![*entry as usize];
                order.extend((0..blocks.len()).filter(|b| *b != *entry as usize));
                let seg_of: BTreeMap<usize, usize> = order
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (*b, first + i))
                    .collect();
                for b in &order {
                    let Some(blk) = blocks.get(*b) else { continue };
                    let ids: Vec<OpId> = blk
                        .ops
                        .iter()
                        .map(|o| *o as usize)
                        .filter(|o| *o < ops.len())
                        .map(|o| (ni, o))
                        .collect();
                    let succs: BTreeSet<usize> = blk
                        .succs
                        .iter()
                        .filter_map(|s| seg_of.get(&(*s as usize)).copied())
                        .collect();
                    let ret = ids
                        .iter()
                        .any(|(_, o)| matches!(ops[*o].kind, OpKind::Return { .. }));
                    let sid = segs.len();
                    if blk.succs.is_empty() || ret {
                        net_outs.push((sid, blk.succs.is_empty() && !ret, Vec::new(), ret));
                    }
                    segs.push(Seg { ops: ids, succs });
                }
            }
            order => {
                let ids: Vec<OpId> = (0..ops.len()).map(|o| (ni, o)).collect();
                let mut t = Vec::new();
                let mut falls = true;
                let mut ret = false;
                for op in ops {
                    let always = net.ops.exprs.is_true(op.guard)
                        && match &op.kind {
                            OpKind::Jump { cond, negate, .. } => {
                                net.ops.exprs.is_true(*cond) && !negate
                            }
                            OpKind::Return { cond } => net.ops.exprs.is_true(*cond),
                            _ => false,
                        };
                    if matches!(op.kind, OpKind::Return { .. }) {
                        ret = true;
                    }
                    if always {
                        falls = false;
                    }
                    t.extend(targets(op));
                }
                let sid = segs.len();
                if let OpOrder::Partial { before } = order {
                    let pairs = closure(ops.len(), before);
                    partial_before.insert(sid, pairs);
                }
                segs.push(Seg {
                    ops: ids,
                    succs: BTreeSet::new(),
                });
                net_outs.push((sid, falls, t, ret));
            }
        }
        outs.push(net_outs);
    }
    let exit = segs.len();
    let mut exits: BTreeSet<usize> = BTreeSet::new();
    let label_net: BTreeMap<&str, usize> = nets
        .iter()
        .enumerate()
        .flat_map(|(i, n)| n.labels.iter().map(move |l| (l.as_str(), i)))
        .collect();
    for (i, list) in outs.iter().enumerate() {
        for (sid, falls, tg, ret) in list {
            let mut add: Vec<usize> = Vec::new();
            if *falls {
                match firsts.get(i + 1) {
                    Some(n) => add.push(*n),
                    None => {
                        exits.insert(*sid);
                    }
                }
            }
            if *ret {
                exits.insert(*sid);
            }
            for t in tg {
                if let Some(j) = label_net.get(t.as_str()) {
                    add.push(firsts[*j]);
                } else if !t.starts_with('$') {
                    add.extend(firsts.iter().copied());
                    exits.insert(*sid);
                }
            }
            segs[*sid].succs.extend(add);
        }
    }
    for (i, s) in segs.iter().enumerate() {
        if s.succs.is_empty() {
            exits.insert(i);
        }
    }
    let n = segs.len() + 1;
    let succ: Vec<Vec<usize>> = (0..n)
        .map(|i| {
            if i == exit {
                return Vec::new();
            }
            let mut v: Vec<usize> = segs[i].succs.iter().copied().collect();
            if exits.contains(&i) {
                v.push(exit);
            }
            v
        })
        .collect();
    // Post-dominator sets (iterative; small per unit).
    let all: BTreeSet<usize> = (0..n).collect();
    let mut pdom: Vec<BTreeSet<usize>> = (0..n)
        .map(|i| {
            if i == exit {
                BTreeSet::from([exit])
            } else {
                all.clone()
            }
        })
        .collect();
    loop {
        let mut changed = false;
        for i in (0..n).rev() {
            if i == exit {
                continue;
            }
            let mut acc: Option<BTreeSet<usize>> = None;
            for &s in &succ[i] {
                acc = Some(match acc {
                    None => pdom[s].clone(),
                    Some(a) => a.intersection(&pdom[s]).copied().collect(),
                });
            }
            let mut nb = acc.unwrap_or_default();
            nb.insert(i);
            if nb != pdom[i] {
                pdom[i] = nb;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    let ipdom = |x: usize| -> Option<usize> {
        let c = pdom[x].len();
        pdom[x]
            .iter()
            .copied()
            .find(|&y| y != x && pdom[y].len() + 1 == c)
    };
    let op_of = |id: OpId| -> Option<&Op> { nets.get(id.0).and_then(|n| n.ops.ops.get(id.1)) };
    let controllers = |si: usize| -> Vec<OpId> {
        let s = &segs[si];
        let mut v: Vec<OpId> = s
            .ops
            .iter()
            .copied()
            .filter(|id| op_of(*id).is_some_and(is_branch))
            .collect();
        if v.is_empty()
            && let Some(last) = s.ops.last()
        {
            v.push(*last);
        }
        v
    };
    let mut ctrl: BTreeMap<OpId, BTreeSet<OpId>> = BTreeMap::new();
    for (a, sa) in succ.iter().enumerate().take(segs.len()) {
        if sa.len() < 2 {
            continue;
        }
        let stop = ipdom(a);
        let ca = controllers(a);
        for &b in sa {
            let mut y = Some(b);
            let mut guard = 0;
            while let Some(cur) = y {
                if Some(cur) == stop || cur == exit || guard > n {
                    break;
                }
                for &o in &segs[cur].ops {
                    ctrl.entry(o)
                        .or_default()
                        .extend(ca.iter().copied().filter(|c| *c != o));
                }
                if cur == a {
                    break;
                }
                y = ipdom(cur);
                guard += 1;
            }
        }
    }
    // Branches inside a segment control the ops after them.
    for (si, s) in segs.iter().enumerate() {
        for (li, &o) in s.ops.iter().enumerate() {
            if !op_of(o).is_some_and(is_branch) {
                continue;
            }
            for (lj, &o2) in s.ops.iter().enumerate() {
                let later = match partial_before.get(&si) {
                    Some(pairs) => pairs.contains(&(o.1, o2.1)),
                    None => lj > li,
                };
                if later {
                    ctrl.entry(o2).or_default().insert(o);
                }
            }
        }
    }
    ctrl
}

/// Transitive closure of a partial order given as index pairs.
pub fn closure(n: usize, before: &BTreeSet<(u32, u32)>) -> BTreeSet<(usize, usize)> {
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in before {
        let (a, b) = (a as usize, b as usize);
        if a < n && b < n {
            succ[a].push(b);
        }
    }
    let mut out = BTreeSet::new();
    for start in 0..n {
        let mut stack = succ[start].clone();
        let mut seen = BTreeSet::new();
        while let Some(x) = stack.pop() {
            if seen.insert(x) {
                out.insert((start, x));
                stack.extend(succ[x].iter().copied());
            }
        }
    }
    out
}
