//! Maps the graph-independent seeds of `lp-diff` (`ANALYSIS_SPEC.md` §f.7) to the nodes of
//! one ScanDG (`DESIGN_NOTES.md` IM-03).

use std::collections::{BTreeMap, BTreeSet};

use lp_diff::{ChangeSet, LocRef, SeedRef};
use lp_graph::{NodeKind, OpRef, ScanDg};
use lp_ir::{Location, Root, Sel, Sik};

/// Which version a graph belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Side {
    /// The old version.
    Old,
    /// The new version.
    New,
}

impl Side {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Old => "old",
            Self::New => "new",
        }
    }
}

/// The seeds of one version in one graph.
#[derive(Debug, Clone, Default)]
pub struct SeedMap {
    /// Seed node → indices of the change records that seed it.
    pub nodes: BTreeMap<u32, BTreeSet<usize>>,
    /// Records with a device-level seed (no node: every function is unknown).
    pub device: BTreeSet<usize>,
    /// Seeds that map to no node (rendered), for the evidence.
    pub unmapped: BTreeSet<String>,
}

fn sel_overlap(a: &Sel, b: &Sel) -> bool {
    match (a, b) {
        (Sel::Whole, _)
        | (_, Sel::Whole)
        | (Sel::AnyElem, Sel::Elem(_) | Sel::AnyElem)
        | (Sel::Elem(_), Sel::AnyElem) => true,
        _ => a == b,
    }
}

/// Two paths under the same root overlap if one is a prefix of the other (selector-wise).
fn path_overlap(a: &[Sel], b: &[Sel]) -> bool {
    a.iter().zip(b).all(|(x, y)| sel_overlap(x, y))
}

/// Index of the graph for seed mapping.
struct Index<'g> {
    g: &'g ScanDg,
    ops: BTreeMap<OpRef, Vec<u32>>,
    frames_of: BTreeMap<Sik, Vec<u32>>,
    nodes_of_frame: BTreeMap<u32, Vec<u32>>,
    /// Interned locations by (frame, root).
    by_root: BTreeMap<(Option<u32>, Root), Vec<u32>>,
}

impl<'g> Index<'g> {
    fn new(g: &'g ScanDg) -> Self {
        let mut ops: BTreeMap<OpRef, Vec<u32>> = BTreeMap::new();
        let mut nodes_of_frame: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (n, info) in (0_u32..).zip(g.nodes()) {
            if let Some(r) = g.op_ref(n) {
                ops.entry(r).or_default().push(n);
            }
            if let Some(f) = info.kind.frame() {
                nodes_of_frame.entry(f).or_default().push(n);
            }
        }
        let mut frames_of: BTreeMap<Sik, Vec<u32>> = BTreeMap::new();
        for (f, fr) in (0_u32..).zip(g.frames()) {
            frames_of.entry(fr.unit.clone()).or_default().push(f);
        }
        let mut by_root: BTreeMap<(Option<u32>, Root), Vec<u32>> = BTreeMap::new();
        for (i, k) in g.locs().iter() {
            by_root
                .entry((k.frame, k.loc.root.clone()))
                .or_default()
                .push(i);
        }
        Self {
            g,
            ops,
            frames_of,
            nodes_of_frame,
            by_root,
        }
    }

    fn locs_under(&self, frame: Option<u32>, loc: &Location, out: &mut BTreeSet<u32>) {
        if let Some(list) = self.by_root.get(&(frame, loc.root.clone())) {
            for &i in list {
                if self
                    .g
                    .locs()
                    .key(i)
                    .is_some_and(|k| path_overlap(&k.loc.path, &loc.path))
                {
                    out.insert(i);
                }
            }
        }
    }

    /// Location ids of a seed location.
    fn locs(&self, r: &LocRef) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        match r {
            LocRef::Global(l) => {
                self.locs_under(None, l, &mut out);
                if let Some(id) = self.g.global_loc(l) {
                    out.insert(id);
                    out.extend(self.g.overlaps().of(id).iter().map(|(o, _)| *o));
                }
            }
            LocRef::Local { unit, loc } => {
                for &f in self.frames_of.get(unit).into_iter().flatten() {
                    self.locs_under(Some(f), loc, &mut out);
                }
                // Context-insensitive FB storage: `InstT(F).name...` (lp-graph G-10).
                if let Root::Local { name } = &loc.root {
                    let mut path = vec![Sel::Field(name.clone())];
                    path.extend(loc.path.iter().cloned());
                    let l = Location {
                        root: Root::InstT { fb: unit.clone() },
                        path,
                    };
                    self.locs_under(None, &l, &mut out);
                }
            }
        }
        out
    }

    fn loc_nodes(&self, l: u32, kinds: &[&str], out: &mut BTreeSet<u32>) {
        for k in kinds {
            let kind = match *k {
                "Init" => NodeKind::Init(l),
                "Ext" => NodeKind::Ext(l),
                "In" => NodeKind::In(l),
                "Out" => NodeKind::Out(l),
                _ => continue,
            };
            out.extend(self.g.find(&kind));
        }
    }

    fn frame_nodes(&self, unit: &Sik, code: bool, entry: bool, out: &mut BTreeSet<u32>) {
        for f in self.frames_of.get(unit).into_iter().flatten() {
            for &n in self.nodes_of_frame.get(f).into_iter().flatten() {
                let Some(info) = self.g.node(n) else { continue };
                let is_entry = matches!(info.kind, NodeKind::Fi { .. } | NodeKind::Fo { .. });
                if (code && info.kind.is_code()) || (entry && is_entry) {
                    out.insert(n);
                }
            }
        }
    }

    fn nodes(&self, s: &SeedRef) -> BTreeSet<u32> {
        let mut out = BTreeSet::new();
        match s {
            SeedRef::Op { unit, net, op } => {
                let r = OpRef {
                    unit: unit.clone(),
                    net: *net,
                    op: *op,
                };
                out.extend(self.ops.get(&r).into_iter().flatten().copied());
            }
            SeedRef::Unit { unit } => self.frame_nodes(unit, true, true, &mut out),
            SeedRef::Entry { unit } => self.frame_nodes(unit, false, true, &mut out),
            SeedRef::Init(r) => {
                for l in self.locs(r) {
                    self.loc_nodes(l, &["Init"], &mut out);
                }
            }
            SeedRef::Ext(r) => {
                for l in self.locs(r) {
                    self.loc_nodes(l, &["Ext"], &mut out);
                }
            }
            SeedRef::Io(r) => {
                for l in self.locs(r) {
                    self.loc_nodes(l, &["In", "Out"], &mut out);
                }
            }
            SeedRef::Access(r) => {
                for l in self.locs(r) {
                    out.extend(self.g.defs_of(l).iter().copied());
                    out.extend(self.g.uses_of(l).iter().copied());
                    self.loc_nodes(l, &["Init", "Ext", "In", "Out"], &mut out);
                }
            }
            SeedRef::Device => {}
        }
        out
    }
}

/// Global locations named by the seeds of one version (interned in the graph as `extra`).
pub fn seed_locations(changes: &ChangeSet, side: Side) -> BTreeSet<Location> {
    let mut out = BTreeSet::new();
    for r in changes.semantic() {
        let seeds = match side {
            Side::Old => &r.seeds_old,
            Side::New => &r.seeds_new,
        };
        for s in seeds {
            if let SeedRef::Init(LocRef::Global(l))
            | SeedRef::Ext(LocRef::Global(l))
            | SeedRef::Io(LocRef::Global(l))
            | SeedRef::Access(LocRef::Global(l)) = s
            {
                out.insert(l.clone());
            }
        }
    }
    out
}

/// Maps every seed of one version to graph nodes.
pub fn map_seeds(g: &ScanDg, changes: &ChangeSet, side: Side) -> SeedMap {
    let ix = Index::new(g);
    let mut m = SeedMap::default();
    for (i, r) in changes.records.iter().enumerate() {
        if !r.semantic {
            continue;
        }
        let seeds = match side {
            Side::Old => &r.seeds_old,
            Side::New => &r.seeds_new,
        };
        for s in seeds {
            if *s == SeedRef::Device {
                m.device.insert(i);
                continue;
            }
            let nodes = ix.nodes(s);
            if nodes.is_empty() {
                m.unmapped.insert(seed_text(s));
            }
            for n in nodes {
                m.nodes.entry(n).or_default().insert(i);
            }
        }
    }
    m
}

fn loc_text(r: &LocRef) -> String {
    match r {
        LocRef::Global(l) => lp_model::model::fmt_location(l),
        LocRef::Local { unit, loc } => format!(
            "{}: {}",
            lp_diff::sik_name(unit.as_str()),
            lp_model::model::fmt_location(loc)
        ),
    }
}

/// Text form of a seed.
pub fn seed_text(s: &SeedRef) -> String {
    match s {
        SeedRef::Op { unit, net, op } => {
            format!(
                "op {} network {net} op {op}",
                lp_diff::sik_name(unit.as_str())
            )
        }
        SeedRef::Unit { unit } => format!("unit {}", lp_diff::sik_name(unit.as_str())),
        SeedRef::Entry { unit } => format!("entry of {}", lp_diff::sik_name(unit.as_str())),
        SeedRef::Init(r) => format!("start value of {}", loc_text(r)),
        SeedRef::Ext(r) => format!("external access of {}", loc_text(r)),
        SeedRef::Io(r) => format!("I/O binding of {}", loc_text(r)),
        SeedRef::Access(r) => format!("accesses of {}", loc_text(r)),
        SeedRef::Device => "device".to_owned(),
    }
}
