//! Backward and forward slicing over the folded ScanDG (`ANALYSIS_SPEC.md` §d.1, §d.2) and the
//! precision tiers of a slice.
//!
//! Reachability on the folded graph is the closure over unboundedly many scans (§d.2), so a
//! slice is plain worklist reachability. Edge kinds are never filtered (FR-030). Each node also
//! gets the best **tier** on which it is reached:
//!
//! - `fine`: through edges without any flag and no widened node;
//! - `unmerged`: `K` (coarse catalogue entries) allowed;
//! - `unwidened`: `K` and `M` (context merging) allowed;
//! - `all`: anything, including `W` edges and widened nodes (missing information).
//!
//! A node reached only on the `all` tier is in the slice **because of missing information**;
//! the report lists it as such (decision support, never a smaller slice).

use std::collections::VecDeque;

use lp_graph::{BitSet, ScanDg};

/// Slice direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Direction {
    /// `Back(G, S)`: everything the seeds depend on.
    Backward,
    /// `Fwd(G, S)`: everything that depends on the seeds.
    Forward,
}

impl Direction {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Backward => "backward",
            Self::Forward => "forward",
        }
    }
}

/// Precision tier (ordered from least to most precise).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// Reached only through a `W` edge or a widened node.
    All = 0,
    /// Reached without `W`, but only through an `M` edge.
    Unwidened = 1,
    /// Reached without `W`/`M`, but only through a `K` edge.
    Unmerged = 2,
    /// Reached through unflagged edges.
    Fine = 3,
}

impl Tier {
    /// Every tier, least precise first.
    pub const ALL: [Self; 4] = [Self::All, Self::Unwidened, Self::Unmerged, Self::Fine];

    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::All => "widened",
            Self::Unwidened => "merged",
            Self::Unmerged => "coarse",
            Self::Fine => "precise",
        }
    }
}

/// The tier an edge allows (the least precise class of its flags).
pub fn edge_tier(g: &ScanDg, e: u32) -> Tier {
    let Some(edge) = g.edge(e) else {
        return Tier::All;
    };
    let f = g.flags(edge.flags);
    if f.w != 0 {
        Tier::All
    } else if f.m != 0 {
        Tier::Unwidened
    } else if !f.k.is_empty() {
        Tier::Unmerged
    } else {
        Tier::Fine
    }
}

/// The tier a node allows (widened nodes: `All`).
pub fn node_tier(g: &ScanDg, n: u32) -> Tier {
    if g.node(n).is_some_and(|x| x.widened) {
        Tier::All
    } else {
        Tier::Fine
    }
}

/// A seed: a node and the tier its selection allows (a seed chosen through a flagged
/// location overlap is not `fine`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Seed {
    /// Node.
    pub node: u32,
    /// Tier of the selection.
    pub tier: Tier,
}

/// Reachability from `seeds` restricted to paths whose every edge, node and seed allows at
/// least `min` (`Tier::All` = plain reachability).
pub fn reach(g: &ScanDg, seeds: &[Seed], dir: Direction, min: Tier) -> BitSet {
    let mut seen = BitSet::new(g.node_count());
    let mut work: VecDeque<u32> = VecDeque::new();
    for s in seeds {
        if s.tier >= min && node_tier(g, s.node) >= min && seen.insert(s.node as usize) {
            work.push_back(s.node);
        }
    }
    while let Some(v) = work.pop_front() {
        let adj = match dir {
            Direction::Backward => g.in_edges(v),
            Direction::Forward => g.out_edges(v),
        };
        for &e in adj {
            let Some(edge) = g.edge(e) else { continue };
            let next = match dir {
                Direction::Backward => edge.src,
                Direction::Forward => edge.dst,
            };
            if seen.contains(next as usize) {
                continue;
            }
            if min > Tier::All && (edge_tier(g, e) < min || node_tier(g, next) < min) {
                continue;
            }
            seen.insert(next as usize);
            work.push_back(next);
        }
    }
    seen
}

/// The best tier of every reached node (`None` = not reached).
pub fn tiers(g: &ScanDg, seeds: &[Seed], dir: Direction) -> Vec<Option<Tier>> {
    let mut best: Vec<Option<Tier>> = vec![None; g.node_count()];
    for t in Tier::ALL {
        let r = reach(g, seeds, dir, t);
        for n in r.iter() {
            best[n] = Some(t);
        }
    }
    best
}
