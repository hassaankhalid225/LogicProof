//! Shortest explanation (witness) paths (`ANALYSIS_SPEC.md` §g.5, FR-036, D-11).
//!
//! Multi-source Dijkstra from all seeds with the lexicographic cost vector
//! `(w, x, ns, m, k, ext, hops)`; ties broken by the smaller node index, so the path is
//! unique. One run per criterion gives the path to every node of the slice; extracting one
//! path is linear in its length.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use lp_graph::{EdgeKind, NodeKind, ScanDg};

use crate::reach::{Direction, Seed};

/// Path cost (§g.5), compared lexicographically.
pub type Cost = [u32; 7];

const UNREACHED: Cost = [u32::MAX; 7];

fn add(a: &Cost, b: &Cost) -> Cost {
    let mut c = [0; 7];
    for i in 0..7 {
        c[i] = a[i].saturating_add(b[i]);
    }
    c
}

fn is_hub(g: &ScanDg, n: u32) -> bool {
    matches!(g.node(n).map(|x| &x.kind), Some(NodeKind::Hub { .. }))
}

/// Per-graph tables for edge costs: flag classes per interned flag set, widened and hub
/// nodes (looked up once instead of per edge relaxation).
struct EdgeCosts {
    /// Per flag set: `(w, m, k)` present.
    flags: Vec<(bool, bool, bool)>,
    widened: lp_graph::BitSet,
    hub: lp_graph::BitSet,
}

impl EdgeCosts {
    fn new(g: &ScanDg) -> Self {
        let n = g.node_count();
        let mut widened = lp_graph::BitSet::new(n);
        let mut hub = lp_graph::BitSet::new(n);
        for (i, x) in g.nodes().iter().enumerate() {
            if x.widened {
                widened.insert(i);
            }
            if matches!(x.kind, NodeKind::Hub { .. }) {
                hub.insert(i);
            }
        }
        Self {
            flags: g
                .flag_sets()
                .iter()
                .map(|f| (f.w != 0, f.m != 0, !f.k.is_empty()))
                .collect(),
            widened,
            hub,
        }
    }

    /// Cost of `edge` (in data-flow direction).
    fn of(&self, g: &ScanDg, edge: &lp_graph::Edge) -> Cost {
        let (w, m, k) = self
            .flags
            .get(edge.flags as usize)
            .copied()
            .unwrap_or_else(|| {
                let f = g.flags(edge.flags);
                (f.w != 0, f.m != 0, !f.k.is_empty())
            });
        let widened_dst = self.widened.contains(edge.dst as usize);
        let hub_hop = self.hub.contains(edge.src as usize) && self.hub.contains(edge.dst as usize);
        let kind = edge.kind;
        // `(w, x, ns, m, k, ext, hops)`, §g.5.
        [
            u32::from(w || widened_dst),
            u32::from(kind == EdgeKind::X && hub_hop),
            u32::from(matches!(kind, EdgeKind::Ns | EdgeKind::Do)),
            u32::from(m),
            u32::from(k),
            u32::from(matches!(kind, EdgeKind::E | EdgeKind::R)),
            // Hubs collapse to one X hop: only the hub-to-hub edge counts as a hop.
            u32::from(kind != EdgeKind::X || hub_hop),
        ]
    }
}

/// The shortest-path tree of one criterion.
#[derive(Debug, Clone)]
pub struct WitnessTree {
    dir: Direction,
    dist: Vec<Cost>,
    /// Next edge towards the seeds.
    next: Vec<u32>,
}

/// One hop of a witness path (in data-flow order).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hop {
    /// Source node.
    pub src: u32,
    /// Destination node.
    pub dst: u32,
    /// Edge kind.
    pub kind: EdgeKind,
    /// Flags text (`W(..) M(..) K(..)`), empty if none.
    pub flags: String,
    /// Construction rule.
    pub rule: &'static str,
}

impl WitnessTree {
    /// Runs Dijkstra from the seeds. `Backward`: paths lead from any node to a seed (data flow
    /// towards the criterion); `Forward`: from a seed to any node.
    pub fn new(g: &ScanDg, seeds: &[Seed], dir: Direction) -> Self {
        Self::search(g, seeds, dir, None)
    }

    /// As [`WitnessTree::new`], but the search stops once every node of `targets` is settled.
    /// Costs and paths of the targets (and of every node on their paths) are exactly those of
    /// [`WitnessTree::new`]: Dijkstra settles nodes in `(cost, index)` order and a settled
    /// node never changes, so the full search only continues past this point. Other nodes may
    /// be unreached.
    pub fn new_for(
        g: &ScanDg,
        seeds: &[Seed],
        dir: Direction,
        targets: &std::collections::BTreeSet<u32>,
    ) -> Self {
        Self::search(g, seeds, dir, Some(targets))
    }

    fn search(
        g: &ScanDg,
        seeds: &[Seed],
        dir: Direction,
        targets: Option<&std::collections::BTreeSet<u32>>,
    ) -> Self {
        let n = g.node_count();
        let mut dist = vec![UNREACHED; n];
        let mut next = vec![u32::MAX; n];
        if targets.is_some_and(std::collections::BTreeSet::is_empty) {
            return Self { dir, dist, next };
        }
        let mut remaining = targets.map_or(usize::MAX, |t| {
            t.iter().filter(|&&x| (x as usize) < n).count()
        });
        let costs = EdgeCosts::new(g);
        let mut via = vec![u32::MAX; n];
        let mut done = vec![false; n];
        let mut heap: BinaryHeap<Reverse<(Cost, u32)>> = BinaryHeap::new();
        for s in seeds {
            if let Some(d) = dist.get_mut(s.node as usize) {
                *d = [0; 7];
                heap.push(Reverse(([0; 7], s.node)));
            }
        }
        while let Some(Reverse((c, v))) = heap.pop() {
            let vu = v as usize;
            if done[vu] || c != dist[vu] {
                continue;
            }
            done[vu] = true;
            if let Some(t) = targets
                && t.contains(&v)
            {
                remaining -= 1;
                if remaining == 0 {
                    break;
                }
            }
            let adj = match dir {
                Direction::Backward => g.in_edges(v),
                Direction::Forward => g.out_edges(v),
            };
            for &e in adj {
                let Some(edge) = g.edge(e) else { continue };
                let u = match dir {
                    Direction::Backward => edge.src,
                    Direction::Forward => edge.dst,
                };
                let uu = u as usize;
                if done[uu] {
                    continue;
                }
                let nc = add(&c, &costs.of(g, edge));
                if nc < dist[uu] || (nc == dist[uu] && v < via[uu]) {
                    dist[uu] = nc;
                    next[uu] = e;
                    via[uu] = v;
                    heap.push(Reverse((nc, u)));
                }
            }
        }
        Self { dir, dist, next }
    }

    /// The cost of the best path through `n`, if reached.
    pub fn cost(&self, n: u32) -> Option<Cost> {
        self.dist
            .get(n as usize)
            .filter(|d| **d != UNREACHED)
            .copied()
    }

    /// The witness path for node `n`, in data-flow order (`n` first when backward, `n` last
    /// when forward). `None` if `n` is not reached.
    pub fn path(&self, g: &ScanDg, n: u32) -> Option<Vec<Hop>> {
        self.cost(n)?;
        let mut hops = Vec::new();
        let mut cur = n;
        let mut guard = 0_usize;
        while let Some(&e) = self.next.get(cur as usize) {
            if e == u32::MAX {
                break;
            }
            let edge = g.edge(e)?;
            hops.push(Hop {
                src: edge.src,
                dst: edge.dst,
                kind: edge.kind,
                flags: g.flags(edge.flags).text(),
                rule: edge.rule.as_str(),
            });
            cur = match self.dir {
                Direction::Backward => edge.dst,
                Direction::Forward => edge.src,
            };
            guard += 1;
            if guard > g.node_count() {
                return None;
            }
        }
        if self.dir == Direction::Forward {
            hops.reverse();
        }
        Some(hops)
    }
}

/// Renders a path as text lines; hub paths are shown as one `X` hop (§g.5).
pub fn render(g: &ScanDg, start: u32, hops: &[Hop]) -> Vec<String> {
    let mut out = vec![g.node_label(start)];
    let mut pending_flags: Vec<String> = Vec::new();
    for h in hops {
        if !h.flags.is_empty() {
            pending_flags.push(h.flags.clone());
        }
        if is_hub(g, h.dst) {
            continue;
        }
        let kind = if is_hub(g, h.src) {
            EdgeKind::X
        } else {
            h.kind
        };
        let flags = pending_flags.join(" ");
        pending_flags.clear();
        out.push(format!(
            "  --{}{}{}--> {}",
            kind.as_str(),
            if flags.is_empty() { "" } else { " " },
            flags,
            g.node_label(h.dst)
        ));
    }
    out
}
