//! ScanDG construction (`ANALYSIS_SPEC.md` §b.3 steps 1–10).

use std::collections::{BTreeMap, BTreeSet};

use lp_catalog::Catalogue;
use lp_ir::{Declaration, Location, OpKind, PinIn, PinOut, Root, Scope, Sel, Sik, Unit, UnitKind};
use lp_model::ProjectModel;

use crate::bitset::BitSet;
use crate::frames::Frames;
use crate::graph::{
    ContextInfo, Csr, Edge, EdgeKind, FlagTable, Flags, FrameInfo, MReason, NodeInfo, NodeKind,
    Rule, WReason,
};
use crate::loc::{self, InstRoot, IoClass, LocTable, Overlaps, StoreKey};
use crate::steps::{FrameBody, Res, Step};
use crate::{Coverage, GraphError, GraphOptions, Mode, ScanDg};

/// Node interning.
#[derive(Debug, Default)]
pub(crate) struct NodeTable {
    pub index: BTreeMap<NodeKind, u32>,
    pub info: Vec<NodeInfo>,
}

impl NodeTable {
    pub(crate) fn node(&mut self, kind: NodeKind) -> u32 {
        if let Some(i) = self.index.get(&kind) {
            return *i;
        }
        let i = u32::try_from(self.info.len()).unwrap_or(u32::MAX);
        self.info.push(NodeInfo::new(kind.clone()));
        self.index.insert(kind, i);
        i
    }

    fn find(&self, kind: &NodeKind) -> Option<u32> {
        self.index.get(kind).copied()
    }
}

/// Construction state.
pub(crate) struct Builder<'a> {
    pub model: &'a ProjectModel,
    pub catalog: &'a Catalogue,
    pub units: &'a BTreeMap<Sik, Unit>,
    pub tags: &'a BTreeMap<Sik, Declaration>,
    pub frames: Frames,
    pub f_units: BTreeSet<Sik>,
    pub locs: LocTable,
    pub flags: FlagTable,
    pub nodes: NodeTable,
    pub edges: Vec<Edge>,
    /// FC input formals the FC writes (by-reference copy-out, IR-19).
    pub formal_writes: BTreeMap<Sik, BTreeSet<String>>,
    /// Per frame: formal name → global actual locations bound at its call sites (IR-19).
    pub actuals: Vec<BTreeMap<String, BTreeSet<Location>>>,
    /// Per call site `(frame, net, op)`: `(formal, global actual)` bound at that site (IR-19).
    pub site_actuals: BTreeMap<(u32, u32, u32), BTreeSet<(String, Location)>>,
    /// Per frame: formals whose IR-19 alias targets the body defines.
    pub alias_written: Vec<BTreeSet<String>>,
    /// `ci` only: instance roots of FB types with merged instances, by root (G-10).
    pub canon_roots: BTreeMap<Root, Vec<(Vec<Sel>, Sik)>>,
    /// Flags of each node's outgoing data edges.
    pub node_flags: Vec<u32>,
    pub opts: GraphOptions,
    violations: Vec<String>,
    temps_initialized: bool,
}

/// One definition in a frame's reaching-definitions problem.
#[derive(Debug, Clone, Copy)]
struct DefRec {
    /// Step node, or `u32::MAX` for the entry value.
    node: u32,
    loc: u32,
    must: bool,
    alias: bool,
    /// Body op index (`u32::MAX` for entry).
    op: u32,
    /// Call op `(net, op)` of a parameter/linkage step.
    call: Option<(u32, u32)>,
    /// A piece definition of a variable-index location (G-23).
    piece: bool,
}

/// A step taking part in a cross-task hub: (step node, IR-19 alias with several call sites,
/// piece of a variable-index location, G-23).
type HubAccess = (u32, bool, bool);

fn u32of(x: usize) -> u32 {
    u32::try_from(x).unwrap_or(u32::MAX)
}

/// Locations an op defines, as written (for the FC formal-write pre-pass).
fn written(kind: &OpKind) -> Vec<&Location> {
    match kind {
        OpKind::Assign { target, .. } | OpKind::SetReset { target, .. } => vec![target],
        OpKind::Edge { mem, out, .. } => {
            let mut v = vec![mem];
            v.extend(out.iter());
            v
        }
        OpKind::Stateful {
            instance, out_bind, ..
        } => {
            let mut v = vec![instance];
            v.extend(out_bind.values().filter_map(|p| match p {
                PinOut::Loc(l) => Some(l),
                PinOut::NotSupplied => None,
            }));
            v
        }
        OpKind::Call {
            inout_bind,
            out_bind,
            ..
        } => inout_bind
            .values()
            .chain(out_bind.values())
            .filter_map(|p| match p {
                PinOut::Loc(l) => Some(l),
                PinOut::NotSupplied => None,
            })
            .collect(),
        OpKind::Opaque { writes, .. } => writes.iter().collect(),
        _ => Vec::new(),
    }
}

/// Tarjan's SCC over `succ`, iterative; SCCs come out callees first.
fn sccs(n: usize, succ: &[Vec<u32>]) -> Vec<Vec<u32>> {
    let mut index = vec![u32::MAX; n];
    let mut low = vec![0_u32; n];
    let mut on = vec![false; n];
    let mut stack: Vec<u32> = Vec::new();
    let mut out = Vec::new();
    let mut next = 0_u32;
    for root in 0..n {
        if index[root] != u32::MAX {
            continue;
        }
        let mut work: Vec<(u32, usize)> = vec![(u32of(root), 0)];
        index[root] = next;
        low[root] = next;
        next += 1;
        stack.push(u32of(root));
        on[root] = true;
        while let Some(&mut (v, ref mut i)) = work.last_mut() {
            let vu = v as usize;
            if let Some(&w) = succ[vu].get(*i) {
                *i += 1;
                let wu = w as usize;
                if index[wu] == u32::MAX {
                    index[wu] = next;
                    low[wu] = next;
                    next += 1;
                    stack.push(w);
                    on[wu] = true;
                    work.push((w, 0));
                } else if on[wu] {
                    low[vu] = low[vu].min(index[wu]);
                }
            } else {
                work.pop();
                if let Some(&(p, _)) = work.last() {
                    low[p as usize] = low[p as usize].min(low[vu]);
                }
                if low[vu] == index[vu] {
                    let mut comp = Vec::new();
                    while let Some(w) = stack.pop() {
                        on[w as usize] = false;
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    comp.sort_unstable();
                    out.push(comp);
                }
            }
        }
    }
    out
}

/// Number of instance roots reachable for FB `fb` (≥ 2, or an array of instances, means
/// `InstT(fb)` merges instances).
fn merged_fb(roots: &BTreeMap<Sik, Vec<InstRoot>>, fb: &Sik, depth: usize) -> bool {
    if depth > 32 {
        return true;
    }
    let Some(r) = roots.get(fb) else {
        return false;
    };
    r.len() >= 2
        || r.iter().any(|x| {
            x.path.iter().any(|s| matches!(s, Sel::AnyElem))
                || matches!(&x.root, Root::InstT { fb: g } if merged_fb(roots, g, depth + 1))
        })
}

impl<'a> Builder<'a> {
    pub(crate) fn new(
        model: &'a ProjectModel,
        catalog: &'a Catalogue,
        opts: &GraphOptions,
    ) -> Result<Self, GraphError> {
        let dev = model
            .project
            .devices
            .get(&model.device)
            .ok_or(GraphError::NoDevice)?;
        let units = &dev.units;
        let frames = Frames::build(units, model, opts.mode, opts.is_clone_budget);
        let mut f_units: BTreeSet<Sik> = units
            .iter()
            .filter(|(_, u)| u.safety.class == lp_ir::SafetyClass::Safety)
            .map(|(s, _)| s.clone())
            .collect();
        for rg in model.tasks.runtime_groups.values() {
            f_units.extend(rg.members.iter().cloned());
        }
        for c in model.tasks.contexts.values() {
            if c.kind == lp_model::tasks::ContextKind::RuntimeGroup {
                f_units.extend(c.reach.iter().cloned());
                f_units.extend(c.roots.iter().cloned());
            }
        }
        let n = frames.frames.len();
        let mut canon_roots: BTreeMap<Root, Vec<(Vec<Sel>, Sik)>> = BTreeMap::new();
        if opts.mode == Mode::Ci {
            let roots = loc::instance_roots(units, model);
            for (fb, r_strict) in &roots {
                if merged_fb(&roots, fb, 0) {
                    for r in r_strict {
                        canon_roots
                            .entry(r.root.clone())
                            .or_default()
                            .push((r.path.clone(), fb.clone()));
                    }
                }
            }
            for v in canon_roots.values_mut() {
                v.sort();
            }
        }
        Ok(Self {
            model,
            catalog,
            units,
            tags: &dev.tags,
            frames,
            f_units,
            locs: LocTable::default(),
            flags: FlagTable::new(),
            nodes: NodeTable::default(),
            edges: Vec::new(),
            formal_writes: BTreeMap::new(),
            actuals: vec![BTreeMap::new(); n],
            site_actuals: BTreeMap::new(),
            alias_written: vec![BTreeSet::new(); n],
            canon_roots,
            node_flags: Vec::new(),
            opts: opts.clone(),
            violations: Vec::new(),
            temps_initialized: opts
                .temps_initialized
                .unwrap_or_else(|| catalog.temps_initialized()),
        })
    }

    fn edge(&mut self, src: u32, dst: u32, kind: EdgeKind, flags: u32, rule: Rule, loc: u32) {
        self.edges.push(Edge {
            src,
            dst,
            kind,
            flags,
            rule,
            loc,
        });
    }

    fn nflags(&self, n: u32) -> u32 {
        self.node_flags.get(n as usize).copied().unwrap_or(0)
    }

    fn set_nflags(&mut self, n: u32, f: u32) {
        let i = n as usize;
        if self.node_flags.len() <= i {
            self.node_flags.resize(i + 1, 0);
        }
        self.node_flags[i] = self.flags.union(self.node_flags[i], f);
    }

    /// Refuses a graph with more than `max_counted_nodes` counted nodes (ADR-0059): `counted`
    /// so far.
    fn check_size(&self, counted: u64, frames: usize) -> Result<(), GraphError> {
        let limit = self.opts.max_counted_nodes;
        if counted > limit {
            return Err(GraphError::TooLarge {
                mode: self.opts.mode,
                counted,
                frames: frames as u64,
                limit,
            });
        }
        Ok(())
    }

    /// Pre-pass: FC input formals written by the FC (IR-19).
    fn formal_writes_pass(&mut self) {
        for (sik, u) in self.units {
            if matches!(u.kind, UnitKind::Fb | UnitKind::Aoi) || !lp_model::calls::is_code(u.kind) {
                continue;
            }
            let Some(lp_ir::Body::Networks(nets)) = &u.body else {
                continue;
            };
            let inputs: BTreeSet<&str> = u
                .interface
                .iter()
                .filter(|d| d.scope == Scope::Input)
                .map(|d| d.name.as_str())
                .collect();
            let mut w = BTreeSet::new();
            for net in nets {
                for op in &net.ops.ops {
                    for l in written(&op.kind) {
                        if let Root::Local { name } = &l.root
                            && inputs.contains(name.as_str())
                        {
                            w.insert(name.clone());
                        }
                    }
                }
            }
            if !w.is_empty() {
                self.formal_writes.insert(sik.clone(), w);
            }
        }
    }

    /// Pre-pass: global actuals bound to each formal of each frame (IR-19).
    fn actuals_pass(&mut self) {
        for f in 0..u32of(self.frames.frames.len()) {
            let Some(unit) = self.frame_unit(f) else {
                continue;
            };
            let Some(lp_ir::Body::Networks(nets)) = &unit.body else {
                continue;
            };
            let mut binds: Vec<(u32, String, Location, u32, u32)> = Vec::new();
            for net in nets {
                for (oi, op) in (0_u32..).zip(&net.ops.ops) {
                    let Some(&t) = self.frames.frames[f as usize]
                        .targets
                        .get(&(net.ordinal, oi))
                    else {
                        continue;
                    };
                    let OpKind::Call {
                        in_bind,
                        inout_bind,
                        out_bind,
                        ..
                    } = &op.kind
                    else {
                        continue;
                    };
                    let callee_fc = self
                        .frame_unit(t)
                        .is_some_and(|u| !matches!(u.kind, UnitKind::Fb | UnitKind::Aoi));
                    for (p, b) in inout_bind {
                        if let PinOut::Loc(l) = b {
                            binds.push((t, p.clone(), l.clone(), net.ordinal, oi));
                        }
                    }
                    if callee_fc {
                        for (p, b) in out_bind {
                            if let PinOut::Loc(l) = b {
                                binds.push((t, p.clone(), l.clone(), net.ordinal, oi));
                            }
                        }
                        for (p, b) in in_bind {
                            if let PinIn::Expr(e) = b
                                && let Some(lp_ir::Expr::Read(l)) = net.ops.exprs.get(*e)
                            {
                                binds.push((t, p.clone(), l.clone(), net.ordinal, oi));
                            }
                        }
                    }
                }
            }
            for (t, p, l, net, op) in binds {
                if let Res::Loc(id, _) = self.resolve(f, &l)
                    && let Some(k) = self.locs.key(id)
                    && k.frame.is_none()
                {
                    let k = k.loc.clone();
                    self.site_actuals
                        .entry((f, net, op))
                        .or_default()
                        .insert((p.clone(), k.clone()));
                    if let Some(m) = self.actuals.get_mut(t as usize) {
                        m.entry(p).or_default().insert(k);
                    }
                }
            }
        }
    }

    /// IR-19: a use/def of formal `p` (path suffix `suffix`) in frame `f` also uses/defines
    /// every global actual bound to `p`.
    pub(crate) fn alias_targets(&mut self, f: u32, p: &str, suffix: &[Sel]) -> Vec<(u32, bool)> {
        let Some(acts) = self.actuals.get(f as usize).and_then(|m| m.get(p)).cloned() else {
            return Vec::new();
        };
        let merged = self.frames.frames[f as usize].sites.len() > 1;
        let mut out = Vec::new();
        for a in acts {
            let mut path = a.path.clone();
            path.extend(suffix.iter().cloned());
            let key = StoreKey {
                frame: None,
                loc: Location { root: a.root, path },
            };
            let id = if let Some(i) = self.locs.get(&key) {
                i
            } else {
                let info = self.classify(&key);
                self.locs.intern(key, |_| info)
            };
            out.push((id, merged));
        }
        out
    }

    fn is_root_like(&self, f: u32) -> bool {
        let fr = &self.frames.frames[f as usize];
        !fr.root_of.is_empty() || fr.external_unknown
    }

    /// Contexts whose activation boundary (`Pre`/`Post`) a frame's entry/exit values are:
    /// the contexts it is the root of, else every context that may run it.
    fn activation_contexts(&self, f: u32) -> Vec<u32> {
        let fr = &self.frames.frames[f as usize];
        let v: Vec<u32> = if fr.root_of.is_empty() {
            fr.contexts.iter().copied().collect()
        } else {
            fr.root_of.iter().copied().collect()
        };
        if v.is_empty() { vec![0] } else { v }
    }

    fn is_startup(&self, f: u32) -> bool {
        let fr = &self.frames.frames[f as usize];
        !fr.root_of.is_empty()
            && fr.root_of.iter().all(|c| {
                self.frames
                    .restart_only
                    .get(*c as usize)
                    .copied()
                    .unwrap_or(false)
            })
    }

    /// G-23 (ADR-0058): every use of a variable-index location `W` that has pieces also uses
    /// each piece, and every definition of `W` also may-defines each piece (marked `piece`);
    /// the keep use of a definition of `W` is dropped.
    /// A location accessed through an IR-19 alias with several call sites is not expanded
    /// (such accesses are linked by the bound actual's path, which a piece does not have).
    fn expand_pieces(&self, bodies: &mut [FrameBody]) -> BTreeMap<u32, Vec<u32>> {
        let mut cand: BTreeSet<u32> = BTreeSet::new();
        let mut aliased: BTreeSet<u32> = BTreeSet::new();
        for b in bodies.iter() {
            for op in &b.ops {
                for s in &op.steps {
                    let accesses = s
                        .uses
                        .iter()
                        .map(|u| (u.loc, u.alias_merged))
                        .chain(s.defs.iter().map(|d| (d.loc, d.alias_merged)));
                    for (l, alias) in accesses {
                        if alias {
                            aliased.insert(l);
                        } else {
                            cand.insert(l);
                        }
                    }
                }
            }
        }
        for a in &aliased {
            cand.remove(a);
        }
        let pieces = loc::pieces(&self.locs, &cand);
        if pieces.is_empty() {
            return pieces;
        }
        for b in bodies.iter_mut() {
            for op in &mut b.ops {
                for s in &mut op.steps {
                    // The keep use of an expanded location's may-definition is dropped: the
                    // step node joins all its uses to all its definitions, so a kept old piece
                    // would flow into every other piece. Keep is redundant for a definition
                    // that kills nothing (ADR-0058 Lemma 0): the old value reaches every later
                    // read directly.
                    s.uses.retain(|u| !(u.keep && pieces.contains_key(&u.loc)));
                    let mut uses = Vec::new();
                    for u in &s.uses {
                        for &c in pieces.get(&u.loc).into_iter().flatten() {
                            uses.push(crate::steps::Use {
                                loc: c,
                                ctrl: u.ctrl,
                                alias_merged: false,
                                piece: true,
                                keep: false,
                            });
                        }
                    }
                    let mut defs = Vec::new();
                    for d in &s.defs {
                        for &c in pieces.get(&d.loc).into_iter().flatten() {
                            defs.push(crate::steps::Def {
                                loc: c,
                                must: false,
                                alias_merged: false,
                                piece: true,
                            });
                        }
                    }
                    s.uses.extend(uses);
                    s.defs.extend(defs);
                }
            }
        }
        pieces
    }

    /// Entry value sources of location `l` in frame `f` (§b.4 upward-exposed reads, §b.9).
    fn entry_sources(&mut self, f: u32, l: u32) -> Vec<(u32, u32, Rule)> {
        let Some(info) = self.locs.info(l).cloned() else {
            return Vec::new();
        };
        let frame_local = self.locs.key(l).is_some_and(|k| k.frame.is_some());
        let fr = self.frames.frames[f as usize].clone();
        let mut out = Vec::new();
        if !info.persistent {
            if info.formal.is_some() {
                let n = self.nodes.node(NodeKind::Fi { frame: f, loc: l });
                out.push((n, 0, Rule::EntryValue));
            } else if !self.temps_initialized {
                let fl = self.flags.intern(&Flags::w(WReason::UndefinedTemp));
                for c in &fr.contexts {
                    let n = self.nodes.node(NodeKind::Undef(*c));
                    self.mark_node_widened(n, "undefined-temp");
                    out.push((n, fl, Rule::Undefined));
                }
            }
            return out;
        }
        if frame_local || !fr.root_of.is_empty() || fr.external_unknown {
            let fl = if fr.external_unknown && fr.root_of.is_empty() && !frame_local {
                self.flags.intern(&Flags::w(WReason::UnknownCaller))
            } else {
                0
            };
            for ctx in self.activation_contexts(f) {
                let n = self.nodes.node(NodeKind::Pre { loc: l, ctx });
                out.push((n, fl, Rule::EntryValue));
            }
        }
        if !frame_local && !fr.sites.is_empty() {
            let n = self.nodes.node(NodeKind::Fi { frame: f, loc: l });
            out.push((n, 0, Rule::EntryValue));
        }
        out
    }

    fn mark_node_widened(&mut self, node: u32, reason: &str) {
        if let Some(info) = self.nodes.info.get_mut(node as usize) {
            info.widened = true;
            info.add_widen_reason(reason);
        }
    }

    /// Exit targets of location `l` defined in frame `f` (§b.4 exit values, §b.8 startup).
    fn exit_targets(&mut self, f: u32, l: u32) -> Vec<(u32, EdgeKind, Rule)> {
        let Some(info) = self.locs.info(l).cloned() else {
            return Vec::new();
        };
        let frame_local = self.locs.key(l).is_some_and(|k| k.frame.is_some());
        let has_sites = !self.frames.frames[f as usize].sites.is_empty();
        let mut out = Vec::new();
        if info.persistent && (frame_local || self.is_root_like(f)) {
            if self.is_startup(f) {
                // A startup task's results are seen by every context afterwards (§b.8).
                for ctx in 0..u32of(self.frames.contexts.len().max(1)) {
                    out.push((
                        self.nodes.node(NodeKind::Pre { loc: l, ctx }),
                        EdgeKind::R,
                        Rule::StartupExit,
                    ));
                }
            } else {
                for ctx in self.activation_contexts(f) {
                    out.push((
                        self.nodes.node(NodeKind::Post { loc: l, ctx }),
                        EdgeKind::D,
                        Rule::ExitValue,
                    ));
                }
            }
        }
        if has_sites && ((info.persistent && !frame_local) || info.formal.is_some()) {
            out.push((
                self.nodes.node(NodeKind::Fo { frame: f, loc: l }),
                EdgeKind::D,
                Rule::ExitValue,
            ));
        }
        out
    }

    /// Builds the whole graph.
    #[allow(
        clippy::too_many_lines,
        clippy::needless_range_loop,
        reason = "the §b.3 pipeline in order; frames are indexed in several tables"
    )]
    pub(crate) fn run(mut self, extra: &[Location]) -> Result<ScanDg, GraphError> {
        self.formal_writes_pass();
        self.actuals_pass();
        let nf = self.frames.frames.len();
        // Step 4a: per-op steps.
        let mut bodies: Vec<FrameBody> = Vec::with_capacity(nf);
        for f in 0..u32of(nf) {
            let b = self.extract(f);
            bodies.push(b);
        }
        for l in extra {
            let key = StoreKey {
                frame: None,
                loc: l.clone(),
            };
            if self.locs.get(&key).is_none() {
                let info = self.classify(&key);
                self.locs.intern(key, |_| info);
            }
        }
        // G-23 (ADR-0058): accesses of a variable-index location also access its pieces.
        let pieces = self.expand_pieces(&mut bodies);
        // Step 2: REF/MOD over frames (globals only), SCCs callees first.
        //
        // A global a frame touches only through IR-19 aliasing of a formal with several call
        // sites (`alias_merged`) is accessed by name in the caller that binds it (the actual of
        // the call op), so it enters REF/MOD there. It is linked only at the call sites that
        // bind it: at any other site it is a merge artefact with no real flow, and linking it
        // at every site makes linkage quadratic in the number of call sites (S-03 scale run).
        let mut ref_p: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        let mut mod_p: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        let mut ref_a: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        let mut mod_a: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        // MOD through non-piece definitions only (G-23: a location a callee writes only as a
        // piece is a may-definition at the call).
        let mut own_mod_strict: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        let mut own_ref_strict: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        let mut succ: Vec<Vec<u32>> = vec![Vec::new(); nf];
        // Size bound (ADR-0059): the op nodes exist; each call op will add one linkage node
        // per global of its callee's REF ∪ MOD and one per global of its MOD (alias-only
        // globals bound at a site come on top, so the count is a lower bound). The closures
        // are counted as they are made, so a refused graph never holds them all.
        let mut nodes = self.nodes.info.len() as u64;
        self.check_size(nodes, nf)?;
        let mut calls_to: Vec<u64> = vec![0; nf];
        for (f, b) in bodies.iter().enumerate() {
            for op in &b.ops {
                if let Some(c) = &op.call {
                    succ[f].push(c.callee);
                    calls_to[c.callee as usize] += 1;
                }
                for s in &op.steps {
                    for u in &s.uses {
                        if self.locs.key(u.loc).is_some_and(|k| k.frame.is_none()) {
                            if u.alias_merged {
                                ref_a[f].insert(u.loc);
                            } else {
                                ref_p[f].insert(u.loc);
                                if !u.piece {
                                    own_ref_strict[f].insert(u.loc);
                                }
                            }
                        }
                    }
                    for d in &s.defs {
                        if self.locs.key(d.loc).is_some_and(|k| k.frame.is_none()) {
                            if d.alias_merged {
                                mod_a[f].insert(d.loc);
                            } else {
                                mod_p[f].insert(d.loc);
                                if !d.piece {
                                    own_mod_strict[f].insert(d.loc);
                                }
                            }
                        }
                    }
                }
            }
            succ[f].sort_unstable();
            succ[f].dedup();
        }
        let mut refs: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        let mut mods: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        // REF/MOD through non-piece accesses (G-23).
        let mut refs_strict: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        let mut mods_strict: Vec<BTreeSet<u32>> = vec![BTreeSet::new(); nf];
        for comp in sccs(nf, &succ) {
            let mut r = BTreeSet::new();
            let mut m = BTreeSet::new();
            let mut r_strict = BTreeSet::new();
            let mut m_strict = BTreeSet::new();
            for &f in &comp {
                r.extend(ref_p[f as usize].iter().copied());
                m.extend(mod_p[f as usize].iter().copied());
                r_strict.extend(own_ref_strict[f as usize].iter().copied());
                m_strict.extend(own_mod_strict[f as usize].iter().copied());
                for &c in &succ[f as usize] {
                    if !comp.contains(&c) {
                        r.extend(refs[c as usize].iter().copied());
                        m.extend(mods[c as usize].iter().copied());
                        r_strict.extend(refs_strict[c as usize].iter().copied());
                        m_strict.extend(mods_strict[c as usize].iter().copied());
                    }
                }
            }
            let link = (r.union(&m).count() + m.len()) as u64;
            for &f in &comp {
                nodes = nodes.saturating_add(calls_to[f as usize].saturating_mul(link));
                refs[f as usize].clone_from(&r);
                mods[f as usize].clone_from(&m);
                refs_strict[f as usize].clone_from(&r_strict);
                mods_strict[f as usize].clone_from(&m_strict);
            }
            self.check_size(nodes, nf)?;
        }
        // Step 5a: linkage steps (Ai(c, g) for REF ∪ MOD, Ao(c, g) for MOD).
        //
        // Alias-only globals of a callee, grouped by storage root, so that a call site finds
        // the ones under its bound actuals without scanning every alias global of the callee
        // (a shared FC has one per call site: scanning them per site was quadratic, S-03).
        let mut alias_roots: Vec<Option<BTreeMap<Root, Vec<u32>>>> = vec![None; nf];
        for f in 0..nf {
            let fu = u32of(f);
            let n_ops = bodies[f].ops.len();
            for oi in 0..n_ops {
                let Some(call) = bodies[f].ops[oi].call.clone() else {
                    continue;
                };
                let (net, op) = (bodies[f].ops[oi].net, bodies[f].ops[oi].op);
                let call_node = bodies[f].ops[oi].primary.unwrap_or(u32::MAX);
                let callee = call.callee as usize;
                let mut ins: BTreeSet<u32> = refs[callee].clone();
                ins.extend(mods[callee].iter().copied());
                let mut outs: BTreeSet<u32> = mods[callee].clone();
                // `g` (an alias-only global of the callee) is linked if it is (under) an
                // actual bound at this site; for copy-out, bound to a formal whose alias
                // targets the callee defines.
                if let Some(acts) = self.site_actuals.get(&(fu, net, op)) {
                    let written = &self.alias_written[callee];
                    let index = alias_roots[callee].get_or_insert_with(|| {
                        let mut m: BTreeMap<Root, Vec<u32>> = BTreeMap::new();
                        for &g in ref_a[callee].union(&mod_a[callee]) {
                            if let Some(k) = self.locs.key(g) {
                                m.entry(k.loc.root.clone()).or_default().push(g);
                            }
                        }
                        m
                    });
                    for (p, a) in acts {
                        let Some(cands) = index.get(&a.root) else {
                            continue;
                        };
                        for &g in cands {
                            if !self
                                .locs
                                .key(g)
                                .is_some_and(|k| k.loc.path.starts_with(&a.path))
                            {
                                continue;
                            }
                            ins.insert(g);
                            if written.contains(p) && mod_a[callee].contains(&g) {
                                outs.insert(g);
                            }
                        }
                    }
                }
                let mut link_steps = Vec::new();
                for g in ins {
                    let node = self.nodes.node(NodeKind::Link {
                        frame: fu,
                        net,
                        op,
                        loc: g,
                        input: true,
                    });
                    let mut s = Step {
                        node,
                        link: true,
                        flags_out: call.flags,
                        ..Step::default()
                    };
                    // G-23: the callee accesses `g` only as a piece of a variable-index
                    // location: the linkage carries `W(variable-index)` like that access.
                    let piece = (refs[callee].contains(&g) || mods[callee].contains(&g))
                        && !refs_strict[callee].contains(&g)
                        && !mods_strict[callee].contains(&g);
                    s.uses.push(crate::steps::Use {
                        loc: g,
                        ctrl: false,
                        alias_merged: false,
                        piece,
                        keep: false,
                    });
                    s.in_edges.push(crate::steps::InEdge {
                        src: call_node,
                        kind: EdgeKind::C,
                        flags: 0,
                        rule: Rule::CallControl,
                        loc: u32::MAX,
                    });
                    link_steps.push(s);
                }
                for g in outs {
                    let node = self.nodes.node(NodeKind::Link {
                        frame: fu,
                        net,
                        op,
                        loc: g,
                        input: false,
                    });
                    let precise = self.locs.key(g).is_some_and(|k| {
                        !k.loc
                            .path
                            .iter()
                            .any(|s| matches!(s, Sel::AnyElem | Sel::Whole))
                    });
                    let mut s = Step {
                        node,
                        link: true,
                        flags_out: call.flags,
                        ..Step::default()
                    };
                    // G-23: written by the callee only as a piece: a may-definition that
                    // carries `W(variable-index)` like the callee's write.
                    let piece_only = mods[callee].contains(&g) && !mods_strict[callee].contains(&g);
                    s.defs.push(crate::steps::Def {
                        loc: g,
                        must: call.sure && precise && !piece_only,
                        alias_merged: false,
                        piece: piece_only,
                    });
                    s.in_edges.push(crate::steps::InEdge {
                        src: call_node,
                        kind: EdgeKind::C,
                        flags: 0,
                        rule: Rule::CallControl,
                        loc: u32::MAX,
                    });
                    link_steps.push(s);
                }
                let at = call.link_at.min(bodies[f].ops[oi].steps.len());
                bodies[f].ops[oi].steps.splice(at..at, link_steps);
            }
        }
        // Overlaps (IR-16/17) over every interned location.
        let inst_roots = loc::instance_roots(self.units, self.model);
        // The graph is built over the relation without the (variable-index location, piece)
        // pairs (G-23); `ScanDg::overlaps` keeps the full relation for seeding.
        let overlaps_full = loc::compute(&self.locs, &inst_roots, &mut self.flags);
        let overlaps = overlaps_full.without_pieces(&pieces);
        let var_flag = self.flags.intern(&Flags::w(WReason::VariableIndex));
        let merged_inst: Vec<bool> = self
            .locs
            .keys
            .iter()
            .map(|k| match &k.loc.root {
                Root::InstT { fb } => merged_fb(&inst_roots, fb, 0),
                _ => false,
            })
            .collect();
        let shared_formal = self.flags.intern(&Flags::m(MReason::SharedFormal));
        let merged_inst_flag = self.flags.intern(&Flags::m(MReason::MergedInstances));
        // Node flags of steps (used by fixed in-edges and global edges).
        for b in &bodies {
            for op in &b.ops {
                for s in &op.steps {
                    self.set_nflags(s.node, s.flags_out);
                }
            }
        }
        // Step 4b: reaching definitions and data/control edges per frame.
        // Hub participants per location and context: (step node, IR-19 alias with several
        // call sites).
        let mut hub_w: BTreeMap<u32, BTreeMap<u32, Vec<HubAccess>>> = BTreeMap::new();
        let mut hub_r: BTreeMap<u32, BTreeMap<u32, Vec<HubAccess>>> = BTreeMap::new();
        let multi_ctx = self.frames.contexts.len() >= 2;
        let mut top_writers: Vec<u32> = Vec::new();
        let mut top_readers: Vec<u32> = Vec::new();
        let mut def_steps: Vec<u32> = Vec::new();
        let mut use_steps: Vec<u32> = Vec::new();
        let mut defs_by_loc: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        let mut uses_by_loc: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
        for f in 0..nf {
            let fu = u32of(f);
            self.flow(
                fu,
                &bodies[f],
                &overlaps,
                &merged_inst,
                shared_formal,
                merged_inst_flag,
            );
            self.control(fu, &bodies[f]);
            let ctxs: Vec<u32> = self.frames.frames[f].contexts.iter().copied().collect();
            let clock = self.nodes.node(NodeKind::Clock);
            for op in &bodies[f].ops {
                for s in &op.steps {
                    // Fixed in-edges (OpResult, call control).
                    for e in &s.in_edges {
                        if e.src == u32::MAX {
                            continue;
                        }
                        let fl = self.flags.union(e.flags, self.nflags(e.src));
                        let fl = if e.kind == EdgeKind::C && e.rule == Rule::CallControl {
                            e.flags
                        } else {
                            fl
                        };
                        self.edge(e.src, s.node, e.kind, fl, e.rule, e.loc);
                    }
                    if s.timed {
                        self.edge(clock, s.node, EdgeKind::D, 0, Rule::Clock, u32::MAX);
                    }
                    if s.top_read {
                        top_readers.push(s.node);
                        if let Some(i) = self.nodes.info.get_mut(s.node as usize) {
                            i.reads_top = true;
                        }
                    }
                    if s.top_write {
                        top_writers.push(s.node);
                    }
                    if (!s.defs.is_empty() || s.top_write)
                        && let Some(i) = self.nodes.info.get_mut(s.node as usize)
                    {
                        i.defines = true;
                    }
                    if s.link {
                        continue;
                    }
                    if !s.uses.is_empty() || s.top_read {
                        use_steps.push(s.node);
                    }
                    if !s.defs.is_empty() {
                        def_steps.push(s.node);
                    }
                    let mut ext_done = BTreeSet::new();
                    for u in &s.uses {
                        let global = self.locs.key(u.loc).is_some_and(|k| k.frame.is_none());
                        if u.piece {
                            // G-23: a piece has the hub edges of the access it expands; its
                            // Ext/In edges and the location index stay with that access.
                            if global && multi_ctx {
                                for c in &ctxs {
                                    hub_r
                                        .entry(u.loc)
                                        .or_default()
                                        .entry(*c)
                                        .or_default()
                                        .push((s.node, u.alias_merged, true));
                                }
                            }
                            continue;
                        }
                        uses_by_loc.entry(u.loc).or_default().insert(s.node);
                        let Some(info) = self.locs.info(u.loc).cloned() else {
                            continue;
                        };
                        if global && info.ext != crate::ExtClass::No && ext_done.insert(u.loc) {
                            let n = self.nodes.node(NodeKind::Ext(u.loc));
                            self.edge(n, s.node, EdgeKind::E, 0, Rule::External, u.loc);
                        }
                        if s.immediate && info.io == IoClass::Input {
                            let n = self.nodes.node(NodeKind::In(u.loc));
                            self.edge(n, s.node, EdgeKind::Io, 0, Rule::Immediate, u.loc);
                        }
                        if global && multi_ctx {
                            for c in &ctxs {
                                hub_r
                                    .entry(u.loc)
                                    .or_default()
                                    .entry(*c)
                                    .or_default()
                                    .push((s.node, u.alias_merged, false));
                            }
                        }
                    }
                    for d in &s.defs {
                        let key_frame = self.locs.key(d.loc).and_then(|k| k.frame);
                        if d.piece {
                            if key_frame.is_none() && multi_ctx {
                                for c in &ctxs {
                                    hub_w
                                        .entry(d.loc)
                                        .or_default()
                                        .entry(*c)
                                        .or_default()
                                        .push((s.node, d.alias_merged, true));
                                }
                            }
                            continue;
                        }
                        defs_by_loc.entry(d.loc).or_default().insert(s.node);
                        let Some(info) = self.locs.info(d.loc).cloned() else {
                            continue;
                        };
                        if s.immediate && info.io == IoClass::Output {
                            let n = self.nodes.node(NodeKind::Out(d.loc));
                            self.edge(s.node, n, EdgeKind::Io, s.flags_out, Rule::Immediate, d.loc);
                        }
                        if key_frame.is_some()
                            && !info.persistent
                            && info.formal.is_none()
                            && !self.temps_initialized
                        {
                            let fl = self.flags.intern(&Flags::w(WReason::UndefinedTemp));
                            let fl = self.flags.union(fl, s.flags_out);
                            for c in &ctxs {
                                let n = self.nodes.node(NodeKind::Undef(*c));
                                self.mark_node_widened(n, "undefined-temp");
                                self.edge(s.node, n, EdgeKind::D, fl, Rule::Undefined, d.loc);
                            }
                        }
                        if key_frame.is_none() && multi_ctx {
                            for c in &ctxs {
                                hub_w
                                    .entry(d.loc)
                                    .or_default()
                                    .entry(*c)
                                    .or_default()
                                    .push((s.node, d.alias_merged, false));
                            }
                        }
                    }
                }
            }
        }
        // Step 5b: P edges.
        self.param_edges(&bodies);
        // Step 6: NS (same context), IO, R.
        let mut pre_of: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
        let mut post_of: Vec<(u32, u32, u32)> = Vec::new();
        for (k, &n) in &self.nodes.index {
            match k {
                NodeKind::Pre { loc, ctx } => pre_of.entry(*loc).or_default().push((*ctx, n)),
                NodeKind::Post { loc, ctx } => post_of.push((*loc, *ctx, n)),
                _ => {}
            }
        }
        for (l, c, post) in post_of {
            for &(l2, ov) in overlaps.of(l) {
                for &(c2, pre) in pre_of.get(&l2).map_or(&[][..], Vec::as_slice) {
                    if c2 != c {
                        continue;
                    }
                    let mut fl = ov;
                    if merged_inst.get(l as usize).copied().unwrap_or(false)
                        || merged_inst.get(l2 as usize).copied().unwrap_or(false)
                    {
                        fl = self.flags.union(fl, merged_inst_flag);
                    }
                    self.edge(post, pre, EdgeKind::Ns, fl, Rule::NextScan, l);
                }
            }
            if self.locs.info(l).is_some_and(|i| i.io == IoClass::Output) {
                let out = self.nodes.node(NodeKind::Out(l));
                self.edge(post, out, EdgeKind::Io, 0, Rule::ProcessImage, l);
            }
        }
        for (l, pres) in pre_of {
            let input = self.locs.info(l).is_some_and(|i| i.io == IoClass::Input);
            for (_, pre) in pres {
                if input {
                    let i = self.nodes.node(NodeKind::In(l));
                    self.edge(i, pre, EdgeKind::Io, 0, Rule::ProcessImage, l);
                }
                let init = self.nodes.node(NodeKind::Init(l));
                self.edge(init, pre, EdgeKind::R, 0, Rule::Restart, l);
            }
        }
        // Step 7: cross-task hubs (AN-01).
        let pairs: Vec<(u32, u32)> = hub_r
            .keys()
            .flat_map(|&lr| {
                overlaps
                    .of(lr)
                    .iter()
                    .filter(|(lw, _)| hub_w.contains_key(lw))
                    .map(move |&(lw, _)| (lr, lw))
                    .collect::<Vec<_>>()
            })
            .collect();
        let mut hub_in_done: BTreeSet<(u32, u32)> = BTreeSet::new();
        let mut hub_out_done: BTreeSet<(u32, u32)> = BTreeSet::new();
        for (lr, lw) in pairs {
            let ov = overlaps
                .of(lr)
                .iter()
                .find(|(x, _)| *x == lw)
                .map_or(0, |(_, f)| *f);
            let readers = hub_r.get(&lr).cloned().unwrap_or_default();
            let writers = hub_w.get(&lw).cloned().unwrap_or_default();
            for (&t2, rnodes) in &readers {
                for (&t1, wnodes) in &writers {
                    if t1 == t2 {
                        continue;
                    }
                    let hout = self.nodes.node(NodeKind::Hub {
                        loc: lw,
                        ctx: t1,
                        out: true,
                    });
                    let hin = self.nodes.node(NodeKind::Hub {
                        loc: lr,
                        ctx: t2,
                        out: false,
                    });
                    if hub_out_done.insert((lw, t1)) {
                        for &(w, alias, piece) in wnodes {
                            let mut fl = self.nflags(w);
                            if alias {
                                fl = self.flags.union(fl, shared_formal);
                            }
                            if piece {
                                fl = self.flags.union(fl, var_flag);
                            }
                            self.edge(w, hout, EdgeKind::X, fl, Rule::CrossTask, lw);
                        }
                    }
                    // Merged `InstT(F)` storage in two contexts: possibly two instances.
                    let mut fl = ov;
                    if merged_inst.get(lw as usize).copied().unwrap_or(false)
                        || merged_inst.get(lr as usize).copied().unwrap_or(false)
                    {
                        fl = self.flags.union(fl, merged_inst_flag);
                    }
                    self.edge(hout, hin, EdgeKind::X, fl, Rule::CrossTask, lr);
                    if hub_in_done.insert((lr, t2)) {
                        for &(r, alias, piece) in rnodes {
                            let mut fl = if alias { shared_formal } else { 0 };
                            if piece {
                                fl = self.flags.union(fl, var_flag);
                            }
                            self.edge(hin, r, EdgeKind::X, fl, Rule::CrossTask, lr);
                        }
                    }
                }
            }
        }
        // §d.5: Top hubs.
        if !top_writers.is_empty() {
            let hub = self.nodes.node(NodeKind::TopIn);
            self.mark_node_widened(hub, "top");
            let pt = self.flags.intern(&Flags::w(WReason::PointerTarget));
            for &w in &top_writers {
                let fl = self.flags.union(pt, self.nflags(w));
                self.edge(w, hub, EdgeKind::D, fl, Rule::Top, u32::MAX);
            }
            for &r in &use_steps {
                self.edge(hub, r, EdgeKind::D, pt, Rule::Top, u32::MAX);
            }
        }
        if !top_readers.is_empty() {
            let hub = self.nodes.node(NodeKind::TopOut);
            self.mark_node_widened(hub, "top");
            let pt = self.flags.intern(&Flags::w(WReason::PointerTarget));
            for &d in &def_steps {
                let fl = self.flags.union(pt, self.nflags(d));
                self.edge(d, hub, EdgeKind::D, fl, Rule::Top, u32::MAX);
            }
            let sources: Vec<u32> = (0..u32of(self.nodes.info.len()))
                .filter(|n| {
                    matches!(
                        self.nodes.info[*n as usize].kind,
                        NodeKind::Pre { .. } | NodeKind::In(_) | NodeKind::Ext(_)
                    )
                })
                .collect();
            for s in sources {
                self.edge(s, hub, EdgeKind::D, pt, Rule::Top, u32::MAX);
            }
            for &r in &top_readers {
                self.edge(hub, r, EdgeKind::D, pt, Rule::Top, u32::MAX);
            }
        }
        self.mark_not_scheduled();
        self.finish(overlaps_full, defs_by_loc, uses_by_loc, pieces)
    }

    /// G-19 (holdout2 F-4): every node of a frame whose unit no declared task reaches
    /// (`TaskModel::not_scheduled`, lp-model LM-20) is widened with reason `not-scheduled`.
    /// The code stays in the graph (it may execute; UNVERIFIED), but a path through it is
    /// widened, so it never makes a function `affected` on its own (V3 at most).
    ///
    /// G-20 (holdout2 F-6): likewise, every node of a frame entered only from unknown code
    /// (no resolved call site and not a context root, `Frame::external_unknown`) is widened
    /// with reason `unknown-caller`: the code runs only if some unknown callee calls it, so a
    /// path through it is not a path the export shows.
    fn mark_not_scheduled(&mut self) {
        let ns = &self.model.tasks.not_scheduled;
        let frames: Vec<Option<&'static str>> = self
            .frames
            .frames
            .iter()
            .map(|f| {
                if ns.contains(&f.unit) {
                    Some("not-scheduled")
                } else if f.external_unknown {
                    Some("unknown-caller")
                } else {
                    None
                }
            })
            .collect();
        if frames.iter().all(Option::is_none) {
            return;
        }
        for n in 0..u32of(self.nodes.info.len()) {
            let hit = self.nodes.info[n as usize]
                .kind
                .frame()
                .and_then(|f| frames.get(f as usize).copied().flatten());
            if let Some(reason) = hit {
                self.mark_node_widened(n, reason);
            }
        }
    }

    /// Reaching definitions of frame `f` and emission of `D`/`DO`/`C` data edges, entry and
    /// exit edges (§b.4).
    #[allow(
        clippy::too_many_lines,
        clippy::needless_range_loop,
        reason = "one fixpoint plus one emission pass over local indices"
    )]
    fn flow(
        &mut self,
        f: u32,
        body: &FrameBody,
        ov: &Overlaps,
        merged_inst: &[bool],
        shared_formal: u32,
        merged_inst_flag: u32,
    ) {
        let var_flag = self.flags.intern(&Flags::w(WReason::VariableIndex));
        // Merged `InstT(F)` storage seen from a frame that is not a frame of `F`: every
        // access there may be another instance's (weak update, `M(merged-instances)`).
        let funit = self.frames.frames[f as usize].unit.clone();
        let foreign_inst = |b: &Self, l: u32| {
            merged_inst.get(l as usize).copied().unwrap_or(false)
                && b.locs
                    .key(l)
                    .is_some_and(|k| matches!(&k.loc.root, Root::InstT { fb } if *fb != funit))
        };
        // Universe and definition records.
        let mut universe: BTreeSet<u32> = BTreeSet::new();
        for op in &body.ops {
            for s in &op.steps {
                universe.extend(s.uses.iter().map(|u| u.loc));
                universe.extend(s.defs.iter().map(|d| d.loc));
            }
        }
        // Expand the universe by overlap so that entry values exist for every overlapping
        // location read (a read of `x.a` sees the entry value of `x.a`, a must-def of `x`
        // kills it).
        let mut defs: Vec<DefRec> = Vec::new();
        for &l in &universe {
            defs.push(DefRec {
                node: u32::MAX,
                loc: l,
                must: true,
                alias: false,
                op: u32::MAX,
                call: None,
                piece: false,
            });
        }
        let n_entry = defs.len();
        let mut step_defs: Vec<Vec<Vec<u32>>> = Vec::with_capacity(body.ops.len());
        for (oi, op) in body.ops.iter().enumerate() {
            let call_key = Some((op.net, op.op));
            let mut per_step = Vec::with_capacity(op.steps.len());
            for s in &op.steps {
                let is_call_step = matches!(
                    self.nodes.info.get(s.node as usize).map(|i| &i.kind),
                    Some(NodeKind::Param { .. } | NodeKind::Link { .. })
                );
                let mut ids = Vec::new();
                for d in &s.defs {
                    ids.push(u32of(defs.len()));
                    defs.push(DefRec {
                        node: s.node,
                        loc: d.loc,
                        // A call step's definition of merged FB storage `InstT(F)` is a
                        // weak update (one instance's member): it may kill because the old
                        // value is kept through the step (see `keep` in the use loop).
                        must: d.must && self.opts.kills,
                        alias: d.alias_merged,
                        op: u32of(oi),
                        call: if is_call_step { call_key } else { None },
                        piece: d.piece,
                    });
                }
                per_step.push(ids);
            }
            step_defs.push(per_step);
        }
        let nd = defs.len();
        let mut by_loc: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for (i, d) in defs.iter().enumerate() {
            by_loc.entry(d.loc).or_default().push(u32of(i));
        }
        // Segment of each op, local index, and partial-order relations.
        let mut seg_of_op: Vec<(usize, usize)> = vec![(0, 0); body.ops.len()];
        for (si, seg) in body.segs.iter().enumerate() {
            for (li, &o) in seg.ops.iter().enumerate() {
                if let Some(x) = seg_of_op.get_mut(o as usize) {
                    *x = (si, li);
                }
            }
        }
        // In partial segments: a def is must only if its op is ordered against every other op
        // of the segment that defines an overlapping location (§b.4, IR-23).
        for d in defs.iter_mut().skip(n_entry) {
            if !d.must {
                continue;
            }
            let (si, li) = seg_of_op[d.op as usize];
            let Some(before) = &body.segs[si].before else {
                continue;
            };
            let seg = &body.segs[si];
            let overl: BTreeSet<u32> = ov.of(d.loc).iter().map(|(x, _)| *x).collect();
            for (lj, &oj) in seg.ops.iter().enumerate() {
                if lj == li {
                    continue;
                }
                let defines = body.ops[oj as usize]
                    .steps
                    .iter()
                    .any(|s| s.defs.iter().any(|x| overl.contains(&x.loc)));
                if defines && !before[li].contains(lj) && !before[lj].contains(li) {
                    d.must = false;
                    break;
                }
            }
        }
        let kill_set = |l: u32, out: &mut Vec<u32>| {
            for &c in ov.covers(l) {
                if let Some(v) = by_loc.get(&c) {
                    out.extend(v.iter().copied());
                }
            }
        };
        // Transfer function of a segment.
        let nseg = body.segs.len();
        let transfer = |seg: usize, inp: &BitSet| -> BitSet {
            let s = &body.segs[seg];
            let mut cur = inp.clone();
            let mut k = Vec::new();
            if s.before.is_some() {
                let mut gen_ = BitSet::new(nd);
                for &o in &s.ops {
                    for (si, _) in body.ops[o as usize].steps.iter().enumerate() {
                        for &d in &step_defs[o as usize][si] {
                            let dr = defs[d as usize];
                            if dr.must {
                                kill_set(dr.loc, &mut k);
                            }
                            gen_.insert(d as usize);
                        }
                    }
                }
                for x in k {
                    cur.remove(x as usize);
                }
                cur.union_with(&gen_);
                return cur;
            }
            for &o in &s.ops {
                for (si, _) in body.ops[o as usize].steps.iter().enumerate() {
                    k.clear();
                    for &d in &step_defs[o as usize][si] {
                        let dr = defs[d as usize];
                        if dr.must {
                            kill_set(dr.loc, &mut k);
                        }
                    }
                    for &x in &k {
                        cur.remove(x as usize);
                    }
                    for &d in &step_defs[o as usize][si] {
                        cur.insert(d as usize);
                    }
                }
            }
            cur
        };
        let mut entry_set = BitSet::new(nd);
        for i in 0..n_entry {
            entry_set.insert(i);
        }
        let mut preds: Vec<Vec<usize>> = vec![Vec::new(); nseg];
        for (si, s) in body.segs.iter().enumerate() {
            for &t in &s.succs {
                if let Some(p) = preds.get_mut(t as usize) {
                    p.push(si);
                }
            }
        }
        let mut inp: Vec<BitSet> = vec![BitSet::new(nd); nseg];
        let mut outp: Vec<BitSet> = vec![BitSet::new(nd); nseg];
        for si in 0..nseg {
            if si == 0 || preds[si].is_empty() {
                inp[si].union_with(&entry_set);
            }
        }
        loop {
            let mut changed = false;
            for si in 0..nseg {
                let mut i = inp[si].clone();
                for &p in &preds[si] {
                    i.union_with(&outp[p]);
                }
                let o = transfer(si, &i);
                if o != outp[si] {
                    outp[si] = o;
                    changed = true;
                }
                inp[si] = i;
            }
            if !changed {
                break;
            }
        }
        // Emission.
        let mut entry_cache: BTreeMap<u32, Vec<(u32, u32, Rule)>> = BTreeMap::new();
        let mut pending: Vec<Edge> = Vec::new();
        let mut entry_needed: Vec<(u32, u32, EdgeKind, u32, u32)> = Vec::new(); // (loc, dst, kind, flags, uloc)
        let mut uncovered: Vec<String> = Vec::new();
        for (si, seg) in body.segs.iter().enumerate() {
            let partial = seg.before.as_ref();
            let mut cur = inp[si].clone();
            // Partial: preds of each local op.
            let n_local = seg.ops.len();
            for (li, &o) in seg.ops.iter().enumerate() {
                let op = &body.ops[o as usize];
                // Reaching set for this op in a partial segment.
                let (reach, unordered): (BitSet, BTreeSet<u32>) = if let Some(before) = partial {
                    let mut r = inp[si].clone();
                    let mut un = BTreeSet::new();
                    let mut k = Vec::new();
                    for lj in 0..n_local {
                        if lj == li {
                            continue;
                        }
                        let oj = seg.ops[lj];
                        let ordered_before = before[lj].contains(li);
                        let after = before[li].contains(lj);
                        if after {
                            continue;
                        }
                        for (sj, _) in body.ops[oj as usize].steps.iter().enumerate() {
                            for &d in &step_defs[oj as usize][sj] {
                                if ordered_before {
                                    if defs[d as usize].must {
                                        kill_set(defs[d as usize].loc, &mut k);
                                    }
                                } else {
                                    un.insert(d);
                                }
                            }
                        }
                    }
                    // Kills apply only to definitions from before the network.
                    for x in k {
                        if (x as usize) < nd
                            && defs[x as usize].op != u32::MAX
                            && seg_of_op[defs[x as usize].op as usize].0 == si
                        {
                            continue;
                        }
                        r.remove(x as usize);
                    }
                    for lj in 0..n_local {
                        let oj = seg.ops[lj];
                        if lj != li && before[lj].contains(li) {
                            for (sj, _) in body.ops[oj as usize].steps.iter().enumerate() {
                                for &d in &step_defs[oj as usize][sj] {
                                    r.insert(d as usize);
                                }
                            }
                        }
                    }
                    for &d in &un {
                        r.insert(d as usize);
                    }
                    (r, un)
                } else {
                    (cur.clone(), BTreeSet::new())
                };
                let mut local = reach;
                for (sidx, s) in op.steps.iter().enumerate() {
                    let step_call = matches!(
                        self.nodes.info.get(s.node as usize).map(|i| &i.kind),
                        Some(NodeKind::Param { .. } | NodeKind::Link { .. })
                    )
                    .then_some((op.net, op.op));
                    // Weak update (§d.3 `ci`): a call step that defines merged `InstT(F)`
                    // storage also uses the old value, so values of other instances flow
                    // through it (flagged `M(merged-instances)`) instead of every definition
                    // reaching every later read (quadratic in the call sites of `F`).
                    let keep: Vec<crate::steps::Use> = if step_call.is_some()
                        || s.defs.iter().any(|d| foreign_inst(self, d.loc))
                    {
                        s.defs
                            .iter()
                            .filter(|d| {
                                (step_call.is_some()
                                    && merged_inst.get(d.loc as usize).copied().unwrap_or(false))
                                    || foreign_inst(self, d.loc)
                            })
                            .map(|d| crate::steps::Use {
                                loc: d.loc,
                                ctrl: false,
                                alias_merged: false,
                                piece: d.piece,
                                keep: false,
                            })
                            .collect()
                    } else {
                        Vec::new()
                    };
                    for u in s.uses.iter().chain(&keep) {
                        let mut any = false;
                        let kind_base = if u.ctrl { EdgeKind::C } else { EdgeKind::D };
                        for &(l2, ovf) in ov.of(u.loc) {
                            let Some(ids) = by_loc.get(&l2) else {
                                continue;
                            };
                            for &d in ids {
                                if !local.contains(d as usize) {
                                    continue;
                                }
                                let dr = defs[d as usize];
                                if dr.node == s.node {
                                    continue;
                                }
                                any = true;
                                let mut fl = ovf;
                                if dr.alias || u.alias_merged {
                                    fl = self.flags.union(fl, shared_formal);
                                }
                                if dr.piece || u.piece {
                                    fl = self.flags.union(fl, var_flag);
                                }
                                let inst_merge =
                                    ((merged_inst.get(u.loc as usize).copied().unwrap_or(false)
                                        || merged_inst.get(l2 as usize).copied().unwrap_or(false))
                                        && dr.call.is_some()
                                        && step_call.is_some()
                                        && dr.call != step_call)
                                        || ((foreign_inst(self, u.loc) || foreign_inst(self, l2))
                                            && dr.call.is_none_or(|c| step_call != Some(c)));
                                if inst_merge {
                                    fl = self.flags.union(fl, merged_inst_flag);
                                }
                                if dr.node == u32::MAX {
                                    entry_needed.push((l2, s.node, kind_base, fl, u.loc));
                                    continue;
                                }
                                let kind = if unordered.contains(&d) && !u.ctrl {
                                    EdgeKind::Do
                                } else {
                                    kind_base
                                };
                                let fl = self.flags.union(fl, self.nflags(dr.node));
                                pending.push(Edge {
                                    src: dr.node,
                                    dst: s.node,
                                    kind,
                                    flags: fl,
                                    rule: Rule::ReachingDef,
                                    loc: u.loc,
                                });
                            }
                        }
                        let persistent = self.locs.info(u.loc).is_some_and(|i| i.persistent);
                        if persistent && !any {
                            uncovered.push(format!(
                                "frame {f}: read of {} at node {} has no reaching definition",
                                self.locs.display(u.loc),
                                s.node
                            ));
                        }
                    }
                    // Apply this step's kills and gens (sequential: also to `cur`).
                    let mut k = Vec::new();
                    for &d in &step_defs[o as usize][sidx] {
                        if defs[d as usize].must {
                            kill_set(defs[d as usize].loc, &mut k);
                        }
                    }
                    for &x in &k {
                        local.remove(x as usize);
                        if partial.is_none() {
                            cur.remove(x as usize);
                        }
                    }
                    for &d in &step_defs[o as usize][sidx] {
                        local.insert(d as usize);
                        if partial.is_none() {
                            cur.insert(d as usize);
                        }
                    }
                }
            }
        }
        // Exit values.
        let mut exit_set = BitSet::new(nd);
        let mut any_exit = false;
        for (si, s) in body.segs.iter().enumerate() {
            if s.exit {
                exit_set.union_with(&outp[si]);
                any_exit = true;
            }
        }
        if !any_exit {
            for o in &outp {
                exit_set.union_with(o);
            }
        }
        let defined: BTreeSet<u32> = defs[n_entry..].iter().map(|d| d.loc).collect();
        for l in defined {
            let targets = self.exit_targets(f, l);
            if targets.is_empty() {
                continue;
            }
            for &(l2, ovf) in ov.of(l) {
                let Some(ids) = by_loc.get(&l2) else {
                    continue;
                };
                for &d in ids {
                    if !exit_set.contains(d as usize) {
                        continue;
                    }
                    let dr = defs[d as usize];
                    let mut fl = ovf;
                    if dr.alias {
                        fl = self.flags.union(fl, shared_formal);
                    }
                    if dr.piece {
                        fl = self.flags.union(fl, var_flag);
                    }
                    if dr.node == u32::MAX {
                        for &(tn, tk, _) in &targets {
                            entry_needed.push((l2, tn, tk, fl, u32::MAX - 1));
                        }
                        continue;
                    }
                    let fl = self.flags.union(fl, self.nflags(dr.node));
                    for &(tn, tk, tr) in &targets {
                        pending.push(Edge {
                            src: dr.node,
                            dst: tn,
                            kind: tk,
                            flags: fl,
                            rule: tr,
                            loc: l,
                        });
                    }
                }
            }
        }
        // Entry edges (created lazily so unused entry nodes do not exist).
        for (l2, dst, kind, fl, uloc) in entry_needed {
            let srcs = if let Some(v) = entry_cache.get(&l2) {
                v.clone()
            } else {
                let v = self.entry_sources(f, l2);
                entry_cache.insert(l2, v.clone());
                v
            };
            let pass = uloc == u32::MAX - 1;
            for (src, sfl, rule) in srcs {
                let flags = self.flags.union(fl, sfl);
                let (rule, loc) = if pass {
                    (Rule::PassThrough, l2)
                } else {
                    (rule, uloc)
                };
                if pass && src == dst {
                    continue;
                }
                pending.push(Edge {
                    src,
                    dst,
                    kind,
                    flags,
                    rule,
                    loc,
                });
            }
        }
        self.edges.extend(pending);
        self.violations.extend(uncovered);
    }

    /// Control dependence over the segment CFG (§b.5), in-segment branches and zones.
    #[allow(
        clippy::too_many_lines,
        clippy::needless_range_loop,
        reason = "post-dominators and zone scan over segment indices"
    )]
    fn control(&mut self, _f: u32, body: &FrameBody) {
        let nseg = body.segs.len();
        if nseg == 0 {
            return;
        }
        let exit = nseg;
        let n = nseg + 1;
        let mut succ: Vec<Vec<usize>> = body
            .segs
            .iter()
            .map(|s| {
                let mut v: Vec<usize> = s.succs.iter().map(|x| *x as usize).collect();
                if s.exit {
                    v.push(exit);
                }
                v
            })
            .collect();
        succ.push(Vec::new());
        // Nodes that cannot reach the exit get an edge to it (loops without exit).
        let mut reaches = vec![false; n];
        reaches[exit] = true;
        loop {
            let mut ch = false;
            for i in 0..nseg {
                if !reaches[i] && succ[i].iter().any(|&s| reaches[s]) {
                    reaches[i] = true;
                    ch = true;
                }
            }
            if !ch {
                break;
            }
        }
        for i in 0..nseg {
            if !reaches[i] {
                succ[i].push(exit);
            }
        }
        // Post-dominator sets.
        let mut pdom: Vec<BitSet> = (0..n)
            .map(|i| {
                let mut b = BitSet::new(n);
                if i == exit {
                    b.insert(exit);
                } else {
                    b.fill();
                }
                b
            })
            .collect();
        loop {
            let mut ch = false;
            for i in (0..nseg).rev() {
                let mut acc: Option<BitSet> = None;
                for &s in &succ[i] {
                    match &mut acc {
                        None => acc = Some(pdom[s].clone()),
                        Some(a) => a.intersect_with(&pdom[s]),
                    }
                }
                let mut nb = acc.unwrap_or_else(|| BitSet::new(n));
                nb.insert(i);
                if nb != pdom[i] {
                    pdom[i] = nb;
                    ch = true;
                }
            }
            if !ch {
                break;
            }
        }
        let ipdom = |x: usize| -> Option<usize> {
            let c = pdom[x].count();
            pdom[x].iter().find(|&y| y != x && pdom[y].count() + 1 == c)
        };
        // Controlling nodes of each segment: its branch nodes.
        let branch_nodes = |si: usize| -> Vec<u32> {
            let s = &body.segs[si];
            let mut v: Vec<u32> = s
                .ops
                .iter()
                .filter(|o| {
                    body.ops[**o as usize].branch
                        && !body.ops[**o as usize].zone_begin
                        && !body.ops[**o as usize].zone_end
                })
                .filter_map(|o| body.ops[*o as usize].primary)
                .collect();
            if v.is_empty()
                && let Some(last) = s.ops.last()
                && let Some(p) = body.ops[*last as usize].primary
            {
                v.push(p);
            }
            v
        };
        let mut cd: Vec<(usize, usize)> = Vec::new();
        for a in 0..nseg {
            if succ[a].len() < 2 {
                continue;
            }
            let stop = ipdom(a);
            for &b in &succ[a] {
                let mut y = Some(b);
                while let Some(cur) = y {
                    if Some(cur) == stop || cur == exit {
                        break;
                    }
                    cd.push((a, cur));
                    if cur == a {
                        break;
                    }
                    y = ipdom(cur);
                }
            }
        }
        cd.sort_unstable();
        cd.dedup();
        let mut new_edges = Vec::new();
        for (a, b) in cd {
            let ctl = branch_nodes(a);
            for &o in &body.segs[b].ops {
                for s in &body.ops[o as usize].steps {
                    for &c in &ctl {
                        if c != s.node {
                            new_edges.push((c, s.node, Rule::ControlDep));
                        }
                    }
                }
            }
        }
        // Branches inside a segment control the ops after them.
        for seg in &body.segs {
            for (li, &o) in seg.ops.iter().enumerate() {
                let op = &body.ops[o as usize];
                if !op.branch || op.zone_begin || op.zone_end {
                    continue;
                }
                let Some(c) = op.primary else { continue };
                for (lj, &o2) in seg.ops.iter().enumerate() {
                    let later = match &seg.before {
                        Some(b) => lj != li && !b[lj].contains(li),
                        None => lj > li,
                    };
                    if later {
                        for s in &body.ops[o2 as usize].steps {
                            new_edges.push((c, s.node, Rule::ControlDep));
                        }
                    }
                }
            }
        }
        // Zones: in body order.
        let mut open: Vec<u32> = Vec::new();
        for op in &body.ops {
            if op.zone_end {
                open.pop();
                continue;
            }
            for &z in &open {
                for s in &op.steps {
                    new_edges.push((z, s.node, Rule::Zone));
                }
            }
            if op.zone_begin
                && let Some(p) = op.primary
            {
                open.push(p);
            }
        }
        for (src, dst, rule) in new_edges {
            let fl = self.nflags(src);
            self.edge(src, dst, EdgeKind::C, fl, rule, u32::MAX);
        }
    }

    /// `P` edges (§b.6).
    fn param_edges(&mut self, bodies: &[FrameBody]) {
        let mut formal_locs: BTreeMap<(u32, String), Vec<u32>> = BTreeMap::new();
        for (i, k) in self.locs.iter() {
            if let (Some(fr), Some(info)) = (k.frame, self.locs.info(i))
                && let Some(p) = &info.formal
            {
                formal_locs.entry((fr, p.clone())).or_default().push(i);
            }
        }
        let shared = self.flags.intern(&Flags::m(MReason::SharedCallSites));
        let mut out = Vec::new();
        for (f, b) in bodies.iter().enumerate() {
            for op in &b.ops {
                let Some(call) = &op.call else { continue };
                let t = call.callee;
                let fl = if self.frames.frames[t as usize].sites.len() > 1 {
                    shared
                } else {
                    0
                };
                for s in &op.steps {
                    let Some(kind) = self.nodes.info.get(s.node as usize).map(|i| i.kind.clone())
                    else {
                        continue;
                    };
                    match kind {
                        NodeKind::Link {
                            loc, input: true, ..
                        } => {
                            if let Some(fi) = self.nodes.find(&NodeKind::Fi { frame: t, loc }) {
                                out.push((s.node, fi, fl, Rule::Link, loc));
                            }
                        }
                        NodeKind::Link {
                            loc, input: false, ..
                        } => {
                            if let Some(fo) = self.nodes.find(&NodeKind::Fo { frame: t, loc }) {
                                out.push((fo, s.node, fl, Rule::Link, loc));
                            }
                        }
                        NodeKind::Param { pin, input, .. } => {
                            let Some(ls) = formal_locs.get(&(t, pin.clone())) else {
                                continue;
                            };
                            for &l in ls {
                                if input {
                                    if let Some(fi) =
                                        self.nodes.find(&NodeKind::Fi { frame: t, loc: l })
                                    {
                                        out.push((s.node, fi, fl, Rule::Param, l));
                                    }
                                } else if let Some(fo) =
                                    self.nodes.find(&NodeKind::Fo { frame: t, loc: l })
                                {
                                    out.push((fo, s.node, fl, Rule::Param, l));
                                }
                            }
                        }
                        _ => {}
                    }
                }
                let _ = f;
            }
        }
        for (src, dst, fl, rule, loc) in out {
            let fl = self.flags.union(fl, self.nflags(src));
            self.edge(src, dst, EdgeKind::P, fl, rule, loc);
        }
    }

    /// Step 10 and finalisation: canonical node order, edge dedup, CSR, invariants.
    #[allow(clippy::too_many_lines, reason = "finalisation and invariant checks")]
    fn finish(
        mut self,
        overlaps: Overlaps,
        defs_by_loc: BTreeMap<u32, BTreeSet<u32>>,
        uses_by_loc: BTreeMap<u32, BTreeSet<u32>>,
        pieces: BTreeMap<u32, Vec<u32>>,
    ) -> Result<ScanDg, GraphError> {
        // Invariant 1: op nodes have a source reference.
        for info in &self.nodes.info {
            if matches!(info.kind, NodeKind::Op { .. } | NodeKind::Br { .. })
                && info.source().is_empty()
            {
                self.violations.push(format!(
                    "b.11-1: op node {:?} has no source reference",
                    info.kind
                ));
            }
        }
        // Invariant 3: W flags from the closed list.
        let all_w: u32 = WReason::ALL.iter().fold(0, |a, r| a | r.bit());
        for fs in &self.flags.sets {
            if fs.w & !all_w != 0 {
                self.violations
                    .push("b.11-3: W flag outside the closed list".to_owned());
            }
        }
        if !self.violations.is_empty() {
            self.violations.sort();
            self.violations.dedup();
            return Err(GraphError::Invariant(self.violations));
        }
        // Canonical node order (by kind key; deterministic, D-01).
        let n = self.nodes.info.len();
        let mut order: Vec<u32> = (0..u32of(n)).collect();
        order.sort_by(|a, b| {
            self.nodes.info[*a as usize]
                .kind
                .cmp(&self.nodes.info[*b as usize].kind)
        });
        let mut remap = vec![0_u32; n];
        for (new, old) in order.iter().enumerate() {
            remap[*old as usize] = u32of(new);
        }
        // Move the nodes into canonical order (no second copy at the peak, G-21); the
        // interning index is not needed any more.
        self.nodes.index = BTreeMap::new();
        let mut slots: Vec<Option<NodeInfo>> = std::mem::take(&mut self.nodes.info)
            .into_iter()
            .map(Some)
            .collect();
        let mut nodes: Vec<NodeInfo> = order
            .iter()
            .filter_map(|o| slots.get_mut(*o as usize).and_then(Option::take))
            .collect();
        drop(slots);
        for nd in &mut nodes {
            nd.normalise_source();
        }
        let mut edges: Vec<Edge> = std::mem::take(&mut self.edges)
            .into_iter()
            .filter(|e| (e.src as usize) < n && (e.dst as usize) < n)
            .map(|e| Edge {
                src: remap[e.src as usize],
                dst: remap[e.dst as usize],
                ..e
            })
            .collect();
        edges.sort_unstable();
        edges.dedup_by(|b, a| {
            a.src == b.src && a.dst == b.dst && a.kind == b.kind && a.flags == b.flags
        });
        let fwd = Csr::build(n, &edges, |e| e.src);
        let rev = Csr::build(n, &edges, |e| e.dst);
        let map_set = |m: BTreeMap<u32, BTreeSet<u32>>, nl: usize| -> Vec<Vec<u32>> {
            let mut v = vec![Vec::new(); nl];
            for (l, s) in m {
                if let Some(slot) = v.get_mut(l as usize) {
                    let mut x: Vec<u32> = s.into_iter().map(|o| remap[o as usize]).collect();
                    x.sort_unstable();
                    *slot = x;
                }
            }
            v
        };
        let nl = self.locs.len();
        let defs_by_loc = map_set(defs_by_loc, nl);
        let uses_by_loc = map_set(uses_by_loc, nl);
        // Frames and contexts.
        let fr_infos: Vec<FrameInfo> = self
            .frames
            .frames
            .iter()
            .map(|fr| FrameInfo {
                unit: fr.unit.clone(),
                unit_name: self
                    .units
                    .get(&fr.unit)
                    .map_or_else(|| fr.unit.as_str().to_owned(), |u| u.name.clone()),
                shared: fr.shared,
                path: fr
                    .path
                    .iter()
                    .map(|(pf, net, op)| (self.frames.frames[*pf as usize].unit.clone(), *net, *op))
                    .collect(),
                instance: fr.inst_root.as_ref().map(|l| {
                    self.display_key(&StoreKey {
                        frame: None,
                        loc: l.clone(),
                    })
                }),
                contexts: fr.contexts.iter().copied().collect(),
                root_of: fr.root_of.iter().copied().collect(),
                call_sites: u32of(fr.sites.len()),
                calls: fr.targets.clone(),
                f_unit: self.f_units.contains(&fr.unit),
                external_unknown: fr.external_unknown,
            })
            .collect();
        let contexts: Vec<ContextInfo> = self
            .frames
            .contexts
            .iter()
            .enumerate()
            .map(|(i, s)| ContextInfo {
                sik: s.clone(),
                kind: self.frames.context_kinds.get(i).copied().unwrap_or("task"),
                restart_only: self.frames.restart_only.get(i).copied().unwrap_or(false),
            })
            .collect();
        // Kinds are unique (interned) and sorted: `ScanDg::find` searches `nodes` directly.
        debug_assert!(nodes.windows(2).all(|w| w[0].kind < w[1].kind));
        let fallbacks: Vec<(String, String)> = {
            let mut v: Vec<(String, String)> = self
                .frames
                .fallbacks
                .iter()
                .map(|(s, r)| (s.as_str().to_owned(), (*r).to_owned()))
                .collect();
            v.sort();
            v.dedup();
            v
        };
        let coverage = Coverage::compute(
            &nodes,
            &edges,
            &self.flags.sets,
            &fr_infos,
            self.opts.mode,
            self.frames.cloned_ops,
            fallbacks,
        );
        let mut widened = BitSet::new(nodes.len());
        let mut hubs = BitSet::new(nodes.len());
        for (i, n) in nodes.iter().enumerate() {
            if n.widened {
                widened.insert(i);
            }
            if matches!(n.kind, NodeKind::Hub { .. }) {
                hubs.insert(i);
            }
        }
        let mut units: Vec<&Sik> = fr_infos.iter().map(|f| &f.unit).collect();
        units.sort();
        units.dedup();
        let frame_unit: Vec<u32> = fr_infos
            .iter()
            .map(|f| u32of(units.binary_search(&&f.unit).unwrap_or(usize::MAX)))
            .collect();
        let units: Vec<Sik> = units.into_iter().cloned().collect();
        Ok(ScanDg {
            mode: self.opts.mode,
            widened,
            hubs,
            units,
            frame_unit,
            pieces,
            nodes,
            edges,
            fwd,
            rev,
            flag_sets: self.flags.sets,
            locs: self.locs,
            overlaps,
            frames: fr_infos,
            contexts,
            defs_by_loc,
            uses_by_loc,
            coverage,
        })
    }
}
