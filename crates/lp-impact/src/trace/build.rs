//! Builder of the traceability graphs (ADR-0039 rules, ADR-0045 representation; IM-24).
//!
//! The graph of a function is defined node by node over the function's slice (see the module
//! documentation). Building it with strings for every slice node, as the first version did,
//! cost seconds per function on a large project (a few hundred thousand slice nodes, element
//! keys formatted and compared as text for each). This builder computes the same graph with
//! integers:
//!
//! - the element of every ScanDG node is computed once per graph (version and mode), with
//!   element keys, labels and locations interned; only the few nodes of a function's declared
//!   register signals (process-image I/O and start/end-of-activation values) are re-mapped per
//!   function;
//! - the per-function passes (impact marks, the contraction through transparent nodes, the
//!   chain collapse) are the first version's, step for step and in the same order, on integer
//!   keys; where that order was the text order of element ids it is restored by sorting;
//! - each finished graph is split into rows of the shared tables, which deduplicate equal
//!   elements and connections across functions.
//!
//! The first version's builder is kept as a test oracle (`legacy.rs`, unit tests only): on the
//! press fixture and on random projects, every expanded function is byte-identical to it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use lp_diff::Renames;
use lp_graph::{ExtClass, FrameInfo, Mode, NodeKind, ScanDg};
use lp_ir::{Body, ContentStatus, Form, Location, ToCanonical};
use lp_model::ProjectModel;
use lp_safety::refs::Resolver;
use lp_safety::register::SafetyFunction;

use super::{
    Basis, COLLAPSE_MIN, EdgeRow, ElementKind, FunctionInput, FunctionRow, Impact, NONE, NodeRow,
    PathStep, ReportPath, SideInput, TracePath, TraceSet, UnchangedPath, VIA_MAX, kind_bit,
    side_bit,
};
use crate::Side;

// ---------------------------------------------------------------- interning

/// Interned strings (indices are stable for one build).
#[derive(Default)]
struct Strings {
    ix: BTreeMap<String, u32>,
    v: Vec<String>,
}

impl Strings {
    fn intern(&mut self, s: &str) -> u32 {
        if let Some(i) = self.ix.get(s) {
            return *i;
        }
        let i = u32::try_from(self.v.len()).unwrap_or(NONE);
        self.v.push(s.to_owned());
        self.ix.insert(s.to_owned(), i);
        i
    }

    fn get(&self, s: &str) -> Option<u32> {
        self.ix.get(s).copied()
    }

    fn s(&self, i: u32) -> &str {
        self.v.get(i as usize).map_or("", String::as_str)
    }
}

/// An element as one version sees it (the first version's `Elem` without its member).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Desc {
    key: u32,
    kind: ElementKind,
    label: u32,
    detail: Option<u32>,
    declared: bool,
}

/// Interned element descriptions.
#[derive(Default)]
struct Descs {
    ix: BTreeMap<Desc, u32>,
    v: Vec<Desc>,
}

impl Descs {
    fn intern(&mut self, d: Desc) -> u32 {
        if let Some(i) = self.ix.get(&d) {
            return *i;
        }
        let i = u32::try_from(self.v.len()).unwrap_or(NONE);
        self.v.push(d);
        self.ix.insert(d, i);
        i
    }

    fn get(&self, i: u32) -> Option<Desc> {
        self.v.get(i as usize).copied()
    }
}

// ---------------------------------------------------------------- mapping (text form)

/// An element as one version sees it.
struct Elem {
    key: String,
    kind: ElementKind,
    label: String,
    detail: Option<String>,
    declared: bool,
    member: Option<String>,
}

/// Maps the nodes of one version's graph to elements (the first version's mapper; used for
/// the per-graph tables, a function's declared signals and the path mapping).
struct Mapper<'a> {
    g: &'a ScanDg,
    model: &'a ProjectModel,
    renames: Option<&'a Renames>,
    /// Location id (overlap of a register output) → (actuator key, label, detail).
    outputs: BTreeMap<u32, (String, String, String)>,
    /// Location id (overlap of a register input) → (sensor key, label, detail).
    inputs: BTreeMap<u32, (String, String, String)>,
}

fn canonical_loc(renames: Option<&Renames>, l: &Location) -> String {
    let loc = renames.map_or_else(|| l.clone(), |r| r.loc(l, None));
    lp_canon::to_canonical_string(&loc.to_canonical(Form::Semantic))
}

impl<'a> Mapper<'a> {
    /// A mapper without declared signals (the function-independent mapping).
    fn bare(g: &'a ScanDg, model: &'a ProjectModel, renames: Option<&'a Renames>) -> Self {
        Self {
            g,
            model,
            renames,
            outputs: BTreeMap::new(),
            inputs: BTreeMap::new(),
        }
    }

    fn new(inp: &SideInput<'a>, sf: &SafetyFunction) -> Self {
        let mut m = Self::bare(inp.g, inp.model, inp.renames);
        let r = Resolver::new(inp.model);
        for (signals, out) in [(&sf.outputs, true), (&sf.inputs, false)] {
            for s in signals {
                let Ok(x) = r.resolve_text(&s.reference) else {
                    continue;
                };
                let Some(l) = inp.g.global_loc(&x.location) else {
                    continue;
                };
                let key = format!(
                    "{}:{}",
                    if out { "out" } else { "in" },
                    canonical_loc(inp.renames, &x.location)
                );
                let detail = inp.g.locs().display(l).to_owned();
                let target = if out { &mut m.outputs } else { &mut m.inputs };
                for &(l2, _) in inp.g.overlaps().of(l) {
                    target
                        .entry(l2)
                        .or_insert_with(|| (key.clone(), s.reference.clone(), detail.clone()));
                }
            }
        }
        m
    }

    fn loc_key(&self, l: u32) -> String {
        match self.g.locs().key(l) {
            Some(k) if k.frame.is_none() => canonical_loc(self.renames, &k.loc),
            _ => format!("local:{}", self.g.locs().display(l)),
        }
    }

    fn display(&self, l: u32) -> String {
        self.g.locs().display(l).to_owned()
    }

    fn declared(&self, l: u32, out: bool) -> Option<Elem> {
        let map = if out { &self.outputs } else { &self.inputs };
        map.get(&l).map(|(key, label, detail)| Elem {
            key: key.clone(),
            kind: if out {
                ElementKind::Actuator
            } else {
                ElementKind::Sensor
            },
            label: label.clone(),
            detail: (detail != label).then(|| detail.clone()),
            declared: true,
            member: None,
        })
    }

    fn simple(key: &str, kind: ElementKind, label: String, detail: Option<String>) -> Elem {
        Elem {
            key: key.to_owned(),
            kind,
            label,
            detail,
            declared: false,
            member: None,
        }
    }

    /// The element of node `n`, or `None` for a transparent node.
    fn elem(&self, n: u32) -> Option<Elem> {
        let info = self.g.node(n)?;
        if self.is_call_glue(n) {
            return None;
        }
        self.unit_elem(n).or_else(|| self.other_elem(&info.kind))
    }

    /// Call linkage (actual parameters, implicit globals, the resolved call op) is glue
    /// between the caller and the callee: transparent for the edges, counted for the caller.
    fn is_call_glue(&self, n: u32) -> bool {
        match self.g.node(n).map(|x| &x.kind) {
            Some(NodeKind::Param { .. } | NodeKind::Link { .. }) => true,
            Some(NodeKind::Op { frame, net, op }) => self
                .g
                .frames()
                .get(*frame as usize)
                .is_some_and(|f| f.calls.contains_key(&(*net, *op))),
            _ => false,
        }
    }

    /// The calling frame and the callee frame (if resolved) of a call-glue node.
    fn call_of(&self, n: u32) -> Option<(u32, Option<u32>)> {
        let (frame, net, op) = match &self.g.node(n)?.kind {
            NodeKind::Param { frame, net, op, .. }
            | NodeKind::Link { frame, net, op, .. }
            | NodeKind::Op { frame, net, op } => (*frame, *net, *op),
            _ => return None,
        };
        let callee = self
            .g
            .frames()
            .get(frame as usize)?
            .calls
            .get(&(net, op))
            .copied();
        Some((frame, callee))
    }

    /// The block element of a node that belongs to a frame (call glue included).
    fn unit_elem(&self, n: u32) -> Option<Elem> {
        Some(self.frame_elem(self.g.frame_of(n)?))
    }

    /// The block element of a frame.
    fn frame_elem(&self, fr: &FrameInfo) -> Elem {
        let sik = self
            .renames
            .map_or_else(|| fr.unit.clone(), |r| r.unit(&fr.unit));
        let unit = self
            .model
            .project
            .devices
            .get(&self.model.device)
            .and_then(|d| d.units.get(&fr.unit));
        let (kind, detail) = match unit.map(|u| (&u.body, u.kind)) {
            Some((Some(Body::Opaque(o)), k)) => (
                ElementKind::OpaqueBlock,
                Some(format!(
                    "{}, content {}",
                    k.as_str(),
                    match o.content_status {
                        ContentStatus::Visible => "visible",
                        ContentStatus::Invisible => "not visible",
                    }
                )),
            ),
            Some((_, k)) if fr.f_unit => (ElementKind::FBlock, Some(k.as_str().to_owned())),
            Some((_, k)) => (ElementKind::StandardBlock, Some(k.as_str().to_owned())),
            None if fr.f_unit => (ElementKind::FBlock, None),
            None => (ElementKind::StandardBlock, None),
        };
        Self::simple(
            &format!("unit:{}", sik.as_str()),
            kind,
            fr.unit_name.clone(),
            detail,
        )
    }

    /// The element of a node that belongs to no frame, or `None` (transparent).
    fn other_elem(&self, kind: &NodeKind) -> Option<Elem> {
        Some(match kind {
            NodeKind::In(l) => self.declared(*l, false).unwrap_or_else(|| {
                Self::simple(
                    &format!("in:{}", self.loc_key(*l)),
                    ElementKind::Sensor,
                    self.display(*l),
                    None,
                )
            }),
            // Declared-writable locations are one element each; locations whose writability
            // is not known (treated as writable, A-07) are listed in one element.
            NodeKind::Ext(l) => match self.g.locs().info(*l).map(|i| i.ext) {
                Some(ExtClass::Writable) => Self::simple(
                    &format!("ext:{}", self.loc_key(*l)),
                    ElementKind::ExternalWrite,
                    self.display(*l),
                    Some("writability writable".to_owned()),
                ),
                _ => Elem {
                    member: Some(self.display(*l)),
                    ..Self::simple(
                        "external-writes-unknown",
                        ElementKind::ExternalWrite,
                        String::new(),
                        Some("writability unknown".to_owned()),
                    )
                },
            },
            NodeKind::Init(l) => Elem {
                member: Some(self.display(*l)),
                ..Self::simple(
                    "start-values",
                    ElementKind::StartValues,
                    String::new(),
                    None,
                )
            },
            NodeKind::Clock => Self::simple("clock", ElementKind::Clock, String::new(), None),
            NodeKind::Undef(_) => Self::simple(
                "undefined-values",
                ElementKind::UndefinedValues,
                String::new(),
                None,
            ),
            NodeKind::TopIn | NodeKind::TopOut => Self::simple(
                "unknown-code",
                ElementKind::UnknownCode,
                String::new(),
                None,
            ),
            NodeKind::Out(l) => self.declared(*l, true).unwrap_or_else(|| {
                Self::simple(
                    &format!("out:{}", self.loc_key(*l)),
                    ElementKind::Actuator,
                    self.display(*l),
                    None,
                )
            }),
            NodeKind::Post { loc, .. } => return self.declared(*loc, true),
            NodeKind::Pre { loc, .. } => return self.declared(*loc, false),
            _ => return None,
        })
    }
}

// ---------------------------------------------------------------- per-graph tables

/// The function-independent mapping of one graph (version and mode).
struct Base {
    /// Element description of every non-glue node (`NONE`: transparent), without declared
    /// signals.
    elem: Vec<u32>,
    /// Element key of every non-glue node (`NONE`: transparent or glue).
    key: Vec<u32>,
    /// Call glue: the calling block's description (`NONE` for other nodes).
    caller: Vec<u32>,
    /// Call glue: the callee block's description when resolved (`NONE` otherwise).
    callee: Vec<u32>,
    /// Member text of the node's element (start values, external writes of unknown
    /// writability), or `NONE`.
    member: Vec<u32>,
    /// Nodes that a declared register output re-maps, by location: `Out(l)`, `Post(l)`.
    outs: BTreeMap<u32, Vec<u32>>,
    /// Nodes that a declared register input re-maps, by location: `In(l)`, `Pre(l)`.
    ins: BTreeMap<u32, Vec<u32>>,
    /// Display text of locations by location id, interned on first use (`NONE`: not yet).
    display: Vec<u32>,
    /// Number of frames.
    frames: usize,
}

fn intern_elem(strings: &mut Strings, descs: &mut Descs, e: &Elem) -> u32 {
    let d = Desc {
        key: strings.intern(&e.key),
        kind: e.kind,
        label: strings.intern(&e.label),
        detail: e.detail.as_deref().map(|d| strings.intern(d)),
        declared: e.declared,
    };
    descs.intern(d)
}

impl Base {
    fn new(m: &Mapper<'_>, strings: &mut Strings, descs: &mut Descs) -> Self {
        let g = m.g;
        let n = g.node_count();
        let mut b = Self {
            elem: vec![NONE; n],
            key: vec![NONE; n],
            caller: vec![NONE; n],
            callee: vec![NONE; n],
            member: vec![NONE; n],
            outs: BTreeMap::new(),
            ins: BTreeMap::new(),
            display: Vec::new(),
            frames: g.frames().len(),
        };
        let frame_desc: Vec<u32> = g
            .frames()
            .iter()
            .map(|fr| intern_elem(strings, descs, &m.frame_elem(fr)))
            .collect();
        let fd = |f: u32| frame_desc.get(f as usize).copied().unwrap_or(NONE);
        for (i, info) in g.nodes().iter().enumerate() {
            let Ok(node) = u32::try_from(i) else { break };
            match &info.kind {
                NodeKind::In(l) | NodeKind::Pre { loc: l, .. } => {
                    b.ins.entry(*l).or_default().push(node);
                }
                NodeKind::Out(l) | NodeKind::Post { loc: l, .. } => {
                    b.outs.entry(*l).or_default().push(node);
                }
                _ => {}
            }
            if m.is_call_glue(node) {
                if let Some((frame, callee)) = m.call_of(node) {
                    b.caller[i] = fd(frame);
                    b.callee[i] = callee.map_or(NONE, fd);
                }
                continue;
            }
            let d = match info.kind.frame() {
                Some(f) => fd(f),
                None => match m.other_elem(&info.kind) {
                    Some(e) => {
                        if let Some(t) = &e.member {
                            b.member[i] = strings.intern(t);
                        }
                        intern_elem(strings, descs, &e)
                    }
                    None => NONE,
                },
            };
            b.elem[i] = d;
            b.key[i] = descs.get(d).map_or(NONE, |x| x.key);
        }
        b
    }

    fn display(&mut self, g: &ScanDg, strings: &mut Strings, l: u32) -> u32 {
        let i = l as usize;
        if i >= self.display.len() {
            self.display.resize(i + 1, NONE);
        }
        match self.display.get_mut(i) {
            Some(x) if *x == NONE => {
                *x = strings.intern(g.locs().display(l));
                *x
            }
            Some(x) => *x,
            None => strings.intern(g.locs().display(l)),
        }
    }
}

// ---------------------------------------------------------------- one function

/// An element of the graph under construction.
#[derive(Clone)]
#[allow(
    clippy::struct_excessive_bools,
    reason = "independent JSON flags of the schema"
)]
struct NodeAcc {
    kind: ElementKind,
    label: u32,
    detail: Option<u32>,
    versions: u8,
    /// Change record indices.
    changes: BTreeSet<usize>,
    impact: Impact,
    basis: Option<Basis>,
    on_path: bool,
    unchanged_affected: bool,
    declared: bool,
    widened: bool,
    /// Member texts (sorted by text at the end).
    members: BTreeSet<u32>,
    /// Members of a collapsed chain, in chain order.
    chain: Vec<u32>,
}

/// A connection of the graph under construction.
#[derive(Clone)]
struct EdgeAcc {
    kinds: u16,
    via: BTreeSet<u32>,
    call: bool,
    versions: u8,
    impact: Impact,
    basis: Option<Basis>,
    on_path: bool,
}

/// The graph of one function under construction (both versions), keyed by interned ids.
#[derive(Default)]
struct Acc {
    nodes: BTreeMap<u32, NodeAcc>,
    edges: BTreeMap<(u32, u32), EdgeAcc>,
    notes: BTreeSet<String>,
}

fn level_impact(level: u8) -> (Impact, Option<Basis>) {
    match level {
        2 => (Impact::Affected, Some(Basis::ChangePath)),
        1 => (Impact::Unknown, Some(Basis::WidenedChangePath)),
        _ => (Impact::None, None),
    }
}

fn raise(impact: &mut Impact, basis: &mut Option<Basis>, level: u8) {
    let (i, b) = level_impact(level);
    if i > *impact {
        *impact = i;
        *basis = b;
    }
}

const fn impact_level(i: Impact) -> u8 {
    match i {
        Impact::Affected => 2,
        Impact::Unknown => 1,
        Impact::None => 0,
    }
}

impl Acc {
    fn node(&mut self, d: Desc, side: Side, member: u32) -> &mut NodeAcc {
        let n = self.nodes.entry(d.key).or_insert_with(|| NodeAcc {
            kind: d.kind,
            label: d.label,
            detail: d.detail,
            versions: 0,
            changes: BTreeSet::new(),
            impact: Impact::None,
            basis: None,
            on_path: false,
            unchanged_affected: false,
            declared: d.declared,
            widened: false,
            members: BTreeSet::new(),
            chain: Vec::new(),
        });
        // The new version names the element when both have it.
        if side == Side::New {
            n.label = d.label;
            n.detail = d.detail;
            n.kind = d.kind;
        }
        n.declared |= d.declared;
        n.versions |= side_bit(side);
        if member != NONE {
            n.members.insert(member);
        }
        n
    }

    fn edge(&mut self, from: u32, to: u32, side: Side) -> &mut EdgeAcc {
        let e = self.edges.entry((from, to)).or_insert_with(|| EdgeAcc {
            kinds: 0,
            via: BTreeSet::new(),
            call: false,
            versions: 0,
            impact: Impact::None,
            basis: None,
            on_path: false,
        });
        e.versions |= side_bit(side);
        e
    }
}

/// Reusable per-graph scratch space for the contraction.
#[derive(Default)]
struct Scratch {
    /// Stamp of the element node whose search last saw the node.
    seen_at: Vec<u32>,
    /// Level the node was seen with.
    seen_lv: Vec<u8>,
    /// The location lists of the current search as a persistent list: (location, parent
    /// entry, `NONE` = empty list). A list is extended without copying it (IM-25).
    via: Vec<(u32, u32)>,
    /// A location list, oldest location first.
    shown: Vec<u32>,
}

/// `true` if the location list `at` (see [`Scratch::via`]) holds `loc`.
fn via_contains(via: &[(u32, u32)], mut at: u32, loc: u32) -> bool {
    while let Some(&(l, parent)) = via.get(at as usize) {
        if l == loc {
            return true;
        }
        at = parent;
    }
    false
}

/// The builder: per-graph tables, interned strings, and the shared tables of the result.
pub(crate) struct Builder {
    strings: Strings,
    descs: Descs,
    bases: BTreeMap<(Side, Mode), Base>,
    scratch: Scratch,
    node_rows: BTreeMap<NodeRow, u32>,
    edge_rows: BTreeMap<EdgeRow, u32>,
    functions: Vec<FunctionRow>,
    aux: [u32; 4],
}

/// One work item of the contraction: node, level, edge kinds, locations on the path.
type Work = (u32, u8, u16, u32);

impl Builder {
    pub(crate) fn new() -> Self {
        let mut strings = Strings::default();
        let aux = [
            "start-values",
            "clock",
            "undefined-values",
            "external-writes-unknown",
        ]
        .map(|s| strings.intern(s));
        Self {
            strings,
            descs: Descs::default(),
            bases: BTreeMap::new(),
            scratch: Scratch::default(),
            node_rows: BTreeMap::new(),
            edge_rows: BTreeMap::new(),
            functions: Vec::new(),
            aux,
        }
    }

    /// Adds the graph of one function.
    pub(crate) fn add(&mut self, f: &FunctionInput<'_>) {
        #[cfg(test)]
        super::legacy::record(f);
        let mut acc = Acc::default();
        let mut mappers: BTreeMap<Side, Mapper<'_>> = BTreeMap::new();
        for s in &f.sides {
            let m = self.add_side(&mut acc, s, f);
            mappers.insert(s.side, m);
        }
        for u in &f.ua_units {
            let key = format!("unit:{}", u.as_str());
            match self.strings.get(&key).and_then(|k| acc.nodes.get_mut(&k)) {
                Some(n) => n.unchanged_affected = true,
                None => {
                    acc.notes.insert(format!(
                        "unchanged but affected unit {} is not in the graph",
                        lp_diff::sik_name(u.as_str())
                    ));
                }
            }
        }
        let path = f.path.as_ref().and_then(|p| {
            mappers
                .get(&p.side)
                .map(|m| self.map_path(&mut acc, m, p, true))
        });
        let unchanged_paths = f
            .ua_paths
            .iter()
            .filter_map(|u| {
                let m = mappers.get(&u.path.side)?;
                Some(UnchangedPath {
                    node: format!("unit:{}", u.unit.as_str()),
                    name: u.name.clone(),
                    path: self.map_path(&mut acc, m, &u.path, false),
                })
            })
            .collect();
        if f.sides.is_empty() {
            acc.notes.insert(format!(
                "no graph: the function was not sliced ({})",
                f.impact.rule
            ));
        }
        self.collapse(&mut acc);
        let (nodes, edges) = self.rows(acc.nodes, acc.edges, f);
        self.functions.push(FunctionRow {
            id: f.impact.id.clone(),
            name: f.impact.name.clone(),
            verdict: f.impact.verdict,
            rule: f.impact.rule.clone(),
            reason: f.impact.reason.clone(),
            modes: f.impact.modes.clone(),
            nodes,
            edges,
            path,
            unchanged_paths,
            notes: acc.notes.into_iter().collect(),
        });
    }

    /// Adds one version's contraction of the function's slice to `acc`. Returns the mapper
    /// (with the function's declared signals) for the path mapping.
    #[allow(
        clippy::too_many_lines,
        reason = "one pass over the slice; splitting hides the order"
    )]
    fn add_side<'m>(
        &mut self,
        acc: &mut Acc,
        inp: &SideInput<'m>,
        f: &FunctionInput<'_>,
    ) -> Mapper<'m> {
        let m = Mapper::new(inp, f.sf);
        let g = inp.g;
        let Self {
            strings,
            descs,
            bases,
            scratch,
            ..
        } = self;
        let base = bases
            .entry((inp.side, inp.mode))
            .or_insert_with(|| Base::new(&Mapper::bare(g, inp.model, inp.renames), strings, descs));
        // The function's declared signals re-map their I/O and activation-value nodes.
        let mut elem = base.elem.clone();
        let mut key = base.key.clone();
        for (map, nodes, out) in [
            (&m.outputs, &base.outs, true),
            (&m.inputs, &base.ins, false),
        ] {
            for l in map.keys() {
                let Some(e) = m.declared(*l, out) else {
                    continue;
                };
                let d = intern_elem(strings, descs, &e);
                let k = descs.get(d).map_or(NONE, |x| x.key);
                for &n in nodes.get(l).into_iter().flatten() {
                    if let (Some(x), Some(y)) = (elem.get_mut(n as usize), key.get_mut(n as usize))
                    {
                        *x = d;
                        *y = k;
                    }
                }
            }
        }
        let level = |n: usize| -> u8 {
            if inp.fwd_unwidened.contains(n) && inp.back_unwidened.contains(n) {
                2
            } else {
                u8::from(inp.fwd_all.contains(n) && inp.back_all.contains(n))
            }
        };
        let at = |v: &Vec<u32>, n: usize| v.get(n).copied().unwrap_or(NONE);
        // Element of every slice node; impact, widening and changes of the elements.
        let mut in_slice: Vec<u32> = Vec::new();
        for n in inp.back_all.iter() {
            let Ok(node) = u32::try_from(n) else { continue };
            let caller = at(&base.caller, n);
            let glue = caller != NONE;
            let d = if glue { caller } else { at(&elem, n) };
            let Some(e) = descs.get(d) else { continue };
            if glue
                && let Some(ce) = descs.get(at(&base.callee, n))
                && ce.key != e.key
            {
                acc.node(ce, inp.side, NONE);
                let edge = acc.edge(e.key, ce.key, inp.side);
                edge.call = true;
                raise(&mut edge.impact, &mut edge.basis, level(n));
            }
            let member = if glue { NONE } else { at(&base.member, n) };
            let x = acc.node(e, inp.side, member);
            raise(&mut x.impact, &mut x.basis, level(n));
            x.widened |= g.is_widened(node);
            if let Some(recs) = inp.seeds.nodes.get(&node) {
                let known = f.changes.records.len();
                x.changes
                    .extend(recs.iter().copied().filter(|i| *i < known));
            }
            if !glue {
                in_slice.push(node);
            }
        }
        // Register outputs and inputs are shown even when no slice node maps to them.
        for (map, out) in [(&m.outputs, true), (&m.inputs, false)] {
            for l in map.keys() {
                if let Some(e) = m.declared(*l, out) {
                    let d = intern_elem(strings, descs, &e);
                    if let Some(x) = descs.get(d) {
                        acc.node(x, inp.side, NONE);
                    }
                }
            }
        }
        // V4: invisible units in the slice.
        if f.impact.rule.starts_with("V4") {
            let invisible: Vec<bool> = (0..base.frames)
                .map(|i| {
                    g.frames()
                        .get(i)
                        .is_some_and(|fr| inp.invisible.contains(&fr.unit))
                })
                .collect();
            for &n in &in_slice {
                let Some(fr) = g.node(n).and_then(|x| x.kind.frame()) else {
                    continue;
                };
                if !invisible.get(fr as usize).copied().unwrap_or(false) {
                    continue;
                }
                if let Some(node) = acc.nodes.get_mut(&at(&key, n as usize))
                    && node.impact == Impact::None
                {
                    node.impact = Impact::Unknown;
                    node.basis = Some(Basis::ContentNotVisible);
                }
            }
        }
        // Contraction: from every element node through transparent nodes to the next
        // elements (breadth first, as in the first version: the kinds and locations an edge
        // lists are those of the paths this search walks).
        let nn = g.node_count();
        scratch.seen_at.clear();
        scratch.seen_at.resize(nn, NONE);
        scratch.seen_lv.clear();
        scratch.seen_lv.resize(nn, 0);
        let mut work: VecDeque<Work> = VecDeque::new();
        let push_out = |work: &mut VecDeque<Work>,
                        vias: &mut Vec<(u32, u32)>,
                        n: u32,
                        lv: u8,
                        mask: u16,
                        via: u32| {
            for &ei in g.out_edges(n) {
                let Some(e) = g.edge(ei) else { continue };
                if !inp.back_all.contains(e.dst as usize) {
                    continue;
                }
                let v = if e.loc != u32::MAX && !via_contains(vias, via, e.loc) {
                    vias.push((e.loc, via));
                    u32::try_from(vias.len() - 1).unwrap_or(NONE)
                } else {
                    via
                };
                work.push_back((
                    e.dst,
                    lv.min(level(e.dst as usize)),
                    mask | kind_bit(e.kind),
                    v,
                ));
            }
        };
        // The connections one search finds, merged per target element before they enter the
        // graph (`kinds` and `via` are unions, the impact is the highest level: the order of
        // the hits does not matter, IM-25): target key, kinds, highest level, locations.
        let mut found: Vec<(u32, u16, u8, Vec<u32>)> = Vec::new();
        for (stamp, &a) in in_slice.iter().enumerate() {
            let ka = at(&key, a as usize);
            if ka == NONE {
                continue;
            }
            let stamp = u32::try_from(stamp).unwrap_or(NONE - 1);
            work.clear();
            scratch.via.clear();
            found.clear();
            push_out(&mut work, &mut scratch.via, a, level(a as usize), 0, NONE);
            while let Some((b, lv, mask, via)) = work.pop_front() {
                let bi = b as usize;
                let kb = at(&key, bi);
                if kb != NONE {
                    if kb == ka {
                        continue;
                    }
                    scratch.shown.clear();
                    let mut cur = via;
                    while let Some(&(l, parent)) = scratch.via.get(cur as usize) {
                        scratch.shown.push(l);
                        cur = parent;
                    }
                    let slot = found.iter().position(|x| x.0 == kb).unwrap_or_else(|| {
                        found.push((kb, 0, 0, Vec::new()));
                        found.len() - 1
                    });
                    let Some(x) = found.get_mut(slot) else {
                        continue;
                    };
                    x.1 |= mask;
                    x.2 = x.2.max(lv);
                    // Oldest location first, as the locations were met (the order in which
                    // display texts are interned).
                    for l in scratch.shown.iter().rev() {
                        let d = base.display(g, strings, *l);
                        if !x.3.contains(&d) {
                            x.3.push(d);
                        }
                    }
                    continue;
                }
                let (Some(sa), Some(sl)) =
                    (scratch.seen_at.get_mut(bi), scratch.seen_lv.get_mut(bi))
                else {
                    continue;
                };
                if *sa == stamp && *sl >= lv {
                    continue;
                }
                *sa = stamp;
                *sl = lv;
                push_out(&mut work, &mut scratch.via, b, lv, mask, via);
            }
            for (kb, mask, lv, via) in found.drain(..) {
                let edge = acc.edge(ka, kb, inp.side);
                edge.kinds |= mask;
                edge.via.extend(via);
                raise(&mut edge.impact, &mut edge.basis, lv);
            }
        }
        m
    }

    /// Maps `p` and checks that its elements and their links are in the graph; marks them
    /// when `mark` is set. Missing pieces are noted.
    fn map_path(&self, acc: &mut Acc, m: &Mapper<'_>, p: &ReportPath, mark: bool) -> TracePath {
        let steps = steps_of(m, p);
        if p.line_nodes.len() != p.lines.len() || steps.is_empty() {
            acc.notes
                .insert("a path of the report could not be mapped onto the graph".to_owned());
        }
        let id = |s: &str| self.strings.get(s);
        for s in &steps {
            match id(&s.node).and_then(|k| acc.nodes.get_mut(&k)) {
                Some(n) => n.on_path |= mark,
                None => {
                    acc.notes
                        .insert(format!("path element {} is not in the graph", s.node));
                }
            }
        }
        for w in steps.windows(2) {
            let (Some(a), Some(b)) = (w.first(), w.get(1)) else {
                continue;
            };
            let e = id(&a.node)
                .zip(id(&b.node))
                .and_then(|k| acc.edges.get_mut(&k));
            match e {
                Some(e) => e.on_path |= mark,
                None => {
                    acc.notes.insert(format!(
                        "path link {} → {} is not in the graph",
                        a.node, b.node
                    ));
                }
            }
        }
        TracePath {
            version: p.side,
            steps,
            hops: p.lines.clone(),
        }
    }

    /// `true` for an element that may be hidden in a collapsed chain.
    fn plain(n: &NodeAcc) -> bool {
        matches!(n.kind, ElementKind::StandardBlock | ElementKind::FBlock)
            && n.impact == Impact::None
            && !n.on_path
            && !n.unchanged_affected
            && !n.declared
            && n.changes.is_empty()
            && !n.widened
    }

    /// Edges that do not count for chains: from an aggregated value source (start values,
    /// clock, undefined values, external writes of unknown writability), or a call without a
    /// dependence path. Collapsing redirects them to the collapsed node.
    fn structural(&self, from: u32, e: &EdgeAcc) -> bool {
        self.aux.contains(&from) || e.kinds == 0
    }

    /// Collapses maximal chains of at least [`COLLAPSE_MIN`] plain elements of one kind and
    /// one version set, each with exactly one predecessor and one successor over plain edges
    /// (the first version's `collapse`, in the text order of element ids).
    #[allow(
        clippy::too_many_lines,
        reason = "find chains, then rewrite; one invariant"
    )]
    fn collapse(&mut self, acc: &mut Acc) {
        type Key = (u32, u32);
        type Chain = (Vec<u32>, (Key, EdgeAcc), (Key, EdgeAcc));
        let mut preds: BTreeMap<u32, Vec<Key>> = BTreeMap::new();
        let mut succs: BTreeMap<u32, Vec<Key>> = BTreeMap::new();
        for (k, e) in &acc.edges {
            if !self.structural(k.0, e) {
                succs.entry(k.0).or_default().push(*k);
                preds.entry(k.1).or_default().push(*k);
            }
        }
        let edges = &acc.edges;
        let nodes = &acc.nodes;
        let one = |m: &BTreeMap<u32, Vec<Key>>, id: u32| -> Option<(Key, EdgeAcc)> {
            match m.get(&id).map(Vec::as_slice) {
                Some([k]) => edges
                    .get(k)
                    .filter(|e| e.impact == Impact::None && !e.on_path)
                    .map(|e| (*k, e.clone())),
                _ => None,
            }
        };
        let inner = |id: u32| -> bool {
            nodes.get(&id).is_some_and(Self::plain)
                && one(&preds, id).is_some()
                && one(&succs, id).is_some()
        };
        let same = |a: u32, b: u32| {
            matches!(
                (nodes.get(&a), nodes.get(&b)),
                (Some(x), Some(y)) if x.kind == y.kind && x.versions == y.versions
            )
        };
        let mut order: Vec<u32> = nodes.keys().copied().collect();
        order.sort_by(|a, b| self.strings.s(*a).cmp(self.strings.s(*b)));
        let mut used: BTreeSet<u32> = BTreeSet::new();
        let mut chains: Vec<Chain> = Vec::new();
        for &id in &order {
            if used.contains(&id) || !inner(id) {
                continue;
            }
            // Start of a chain: the predecessor is not an inner node of the same kind.
            let Some(pe) = one(&preds, id) else { continue };
            let pfrom = pe.0.0;
            if inner(pfrom) && same(pfrom, id) {
                continue;
            }
            let mut chain = vec![id];
            let mut cur = id;
            while let Some((sk, _)) = one(&succs, cur) {
                let to = sk.1;
                if !inner(to) || !same(to, cur) || chain.contains(&to) {
                    break;
                }
                chain.push(to);
                cur = to;
            }
            let Some(se) = one(&succs, cur) else {
                continue;
            };
            let sto = se.0.1;
            // Neighbouring chains are not collapsed into each other's ends.
            if chain.len() >= COLLAPSE_MIN
                && !used.contains(&pfrom)
                && !used.contains(&sto)
                && !chain.contains(&pfrom)
                && !chain.contains(&sto)
            {
                used.extend(chain.iter().copied());
                chains.push((chain, pe, se));
            }
        }
        for (chain, (pk, pe), (sk, se)) in chains {
            if used.contains(&pk.0) || used.contains(&sk.1) {
                continue;
            }
            let Some(&first) = chain.first() else {
                continue;
            };
            let Some(proto) = acc.nodes.get(&first).cloned() else {
                continue;
            };
            let id = self
                .strings
                .intern(&format!("collapsed:{}", self.strings.s(first)));
            let members: Vec<u32> = chain
                .iter()
                .filter_map(|c| acc.nodes.get(c).map(|n| n.label))
                .collect();
            for c in &chain {
                acc.nodes.remove(c);
            }
            let ids: BTreeSet<u32> = chain.iter().copied().collect();
            let mut aux: Vec<(Key, EdgeAcc)> = Vec::new();
            acc.edges.retain(|(a, b), e| {
                let touches = ids.contains(a) || ids.contains(b);
                if touches
                    && (self.aux.contains(a) || e.kinds == 0)
                    && !(ids.contains(a) && ids.contains(b))
                {
                    aux.push(((*a, *b), e.clone()));
                }
                !touches
            });
            // The first version merged them in the text order of (source, target).
            aux.sort_by(|x, y| {
                (self.strings.s(x.0.0), self.strings.s(x.0.1))
                    .cmp(&(self.strings.s(y.0.0), self.strings.s(y.0.1)))
            });
            let empty = self.strings.intern("");
            let detail = self.strings.intern(proto.kind.as_str());
            acc.nodes.insert(
                id,
                NodeAcc {
                    kind: ElementKind::Collapsed,
                    label: empty,
                    detail: Some(detail),
                    chain: members,
                    ..proto
                },
            );
            for ((a, b), e) in aux {
                let k = if ids.contains(&a) { (id, b) } else { (a, id) };
                let x = acc.edges.entry(k).or_insert_with(|| EdgeAcc {
                    kinds: 0,
                    via: BTreeSet::new(),
                    versions: 0,
                    ..e.clone()
                });
                x.kinds |= e.kinds;
                x.via.extend(e.via.iter().copied());
                x.versions |= e.versions;
                x.call |= e.call;
                raise(&mut x.impact, &mut x.basis, impact_level(e.impact));
            }
            acc.edges.insert((pk.0, id), pe);
            acc.edges.insert((id, sk.1), se);
        }
    }

    /// Splits a finished graph into rows of the shared tables; returns the function's
    /// provisional row numbers in its own order (renumbered by [`Builder::finish`]).
    fn rows(
        &mut self,
        nodes: BTreeMap<u32, NodeAcc>,
        edges: BTreeMap<(u32, u32), EdgeAcc>,
        f: &FunctionInput<'_>,
    ) -> (Vec<u32>, Vec<u32>) {
        let mut nrows: Vec<NodeRow> = Vec::with_capacity(nodes.len());
        for (k, n) in nodes {
            let mut changes: Vec<&str> = n
                .changes
                .iter()
                .filter_map(|i| f.changes.records.get(*i).map(|r| r.id.as_str()))
                .collect();
            changes.sort_unstable();
            changes.dedup();
            let changes: Vec<u32> = changes.iter().map(|c| self.strings.intern(c)).collect();
            let members = if n.kind == ElementKind::Collapsed {
                n.chain
            } else {
                let mut v: Vec<u32> = n.members.into_iter().collect();
                v.sort_by(|a, b| self.strings.s(*a).cmp(self.strings.s(*b)));
                v
            };
            nrows.push(NodeRow {
                id: k,
                kind: n.kind,
                label: n.label,
                detail: n.detail,
                versions: n.versions,
                changes,
                impact: n.impact,
                basis: n.basis,
                on_path: n.on_path,
                unchanged_affected: n.unchanged_affected,
                declared: n.declared,
                widened: n.widened,
                members,
            });
        }
        let s = &self.strings;
        // The function's element order: column, kind, label, id.
        nrows.sort_by(|a, b| {
            (a.kind.role(), a.kind, s.s(a.label), s.s(a.id)).cmp(&(
                b.kind.role(),
                b.kind,
                s.s(b.label),
                s.s(b.id),
            ))
        });
        let mut erows: Vec<EdgeRow> = edges
            .into_iter()
            .map(|((a, b), e)| {
                let mut via: Vec<u32> = e.via.into_iter().collect();
                via.sort_by(|x, y| s.s(*x).cmp(s.s(*y)));
                let via_total = u32::try_from(via.len()).unwrap_or(u32::MAX);
                via.truncate(VIA_MAX);
                EdgeRow {
                    from: a,
                    to: b,
                    kinds: e.kinds,
                    via,
                    via_total,
                    call: e.call,
                    versions: e.versions,
                    impact: e.impact,
                    basis: e.basis,
                    on_path: e.on_path,
                }
            })
            .collect();
        // The function's connection order: source id, target id.
        erows.sort_by(|a, b| (s.s(a.from), s.s(a.to)).cmp(&(s.s(b.from), s.s(b.to))));
        let n_ix = nrows
            .into_iter()
            .map(|r| {
                let next = u32::try_from(self.node_rows.len()).unwrap_or(NONE);
                *self.node_rows.entry(r).or_insert(next)
            })
            .collect();
        let e_ix = erows
            .into_iter()
            .map(|r| {
                let next = u32::try_from(self.edge_rows.len()).unwrap_or(NONE);
                *self.edge_rows.entry(r).or_insert(next)
            })
            .collect();
        (n_ix, e_ix)
    }

    /// The finished set: the shared tables in their canonical order (elements by column,
    /// kind, label, id and content; connections by source id, target id and content), each
    /// function's rows renumbered, and the table of element ids.
    pub(crate) fn finish(self) -> TraceSet {
        fn table<R>(rows: BTreeMap<R, u32>) -> Vec<R> {
            let mut v: Vec<(u32, R)> = rows.into_iter().map(|(r, i)| (i, r)).collect();
            v.sort_by_key(|x| x.0);
            v.into_iter().map(|x| x.1).collect()
        }
        let mut t = TraceSet {
            strings: self.strings.v,
            ids: Vec::new(),
            nodes: table(self.node_rows),
            edges: table(self.edge_rows),
            functions: self.functions,
        };
        let canon = |v: lp_canon::Value| lp_canon::to_canonical_string(&v);
        let node_keys: Vec<_> = t
            .nodes
            .iter()
            .map(|r| {
                (
                    r.kind.role(),
                    r.kind,
                    t.s(r.label).to_owned(),
                    t.s(r.id).to_owned(),
                    canon(t.node(r).to_value()),
                )
            })
            .collect();
        let edge_keys: Vec<_> = t
            .edges
            .iter()
            .map(|r| {
                (
                    t.s(r.from).to_owned(),
                    t.s(r.to).to_owned(),
                    canon(t.edge(r).to_value()),
                )
            })
            .collect();
        let node_perm = order(&node_keys);
        let edge_perm = order(&edge_keys);
        t.nodes = permute(std::mem::take(&mut t.nodes), &node_perm);
        t.edges = permute(std::mem::take(&mut t.edges), &edge_perm);
        let node_new = inverse(&node_perm);
        let edge_new = inverse(&edge_perm);
        for f in &mut t.functions {
            for i in &mut f.nodes {
                *i = node_new.get(*i as usize).copied().unwrap_or(NONE);
            }
            for i in &mut f.edges {
                *i = edge_new.get(*i as usize).copied().unwrap_or(NONE);
            }
            // The table order restricted to one function is the function's own order (its
            // ids are unique in it); sorting only makes the runs explicit.
            f.nodes.sort_unstable();
            f.edges.sort_unstable();
        }
        let mut ids: Vec<u32> = t
            .nodes
            .iter()
            .map(|r| r.id)
            .chain(t.edges.iter().flat_map(|r| [r.from, r.to]))
            .collect();
        ids.sort_by(|a, b| t.s(*a).cmp(t.s(*b)));
        ids.dedup();
        t.ids = ids;
        t
    }
}

/// The permutation that sorts `keys` (stable, so equal keys keep their order).
fn order<K: Ord>(keys: &[K]) -> Vec<u32> {
    let mut p: Vec<u32> = (0..keys.len())
        .map(|i| u32::try_from(i).unwrap_or(NONE))
        .collect();
    p.sort_by(|a, b| keys.get(*a as usize).cmp(&keys.get(*b as usize)));
    p
}

/// `inverse(p)[p[j]] = j`.
fn inverse(p: &[u32]) -> Vec<u32> {
    let mut inv = vec![NONE; p.len()];
    for (j, &i) in p.iter().enumerate() {
        if let Some(x) = inv.get_mut(i as usize) {
            *x = u32::try_from(j).unwrap_or(NONE);
        }
    }
    inv
}

/// `rows` in the order `p` (row `p[j]` becomes row `j`).
fn permute<R>(rows: Vec<R>, p: &[u32]) -> Vec<R> {
    let mut slots: Vec<Option<R>> = rows.into_iter().map(Some).collect();
    p.iter()
        .filter_map(|i| slots.get_mut(*i as usize).and_then(Option::take))
        .collect()
}

/// Maps a report path onto element steps: each line goes to the element of its node; lines of
/// transparent nodes go to the next element (the last element at the end).
fn steps_of(m: &Mapper<'_>, p: &ReportPath) -> Vec<PathStep> {
    let mut steps: Vec<PathStep> = Vec::new();
    let mut pending: Vec<usize> = Vec::new();
    for (i, n) in p.line_nodes.iter().enumerate() {
        pending.push(i);
        // A path that starts at a changed call starts in the calling block.
        let e = if i == 0 && m.is_call_glue(*n) {
            m.unit_elem(*n)
        } else {
            m.elem(*n)
        };
        let Some(e) = e else { continue };
        match steps.last_mut() {
            Some(s) if s.node == e.key => s.lines.append(&mut pending),
            _ => steps.push(PathStep {
                node: e.key,
                lines: std::mem::take(&mut pending),
            }),
        }
    }
    if let Some(s) = steps.last_mut() {
        s.lines.append(&mut pending);
    }
    // A path ends at a criterion node: a definition of the output inside a block, or the
    // output itself. In the first case the actuator the definition writes is added as the
    // last step (no report line of its own).
    let last_is_actuator = steps.last().is_some_and(|s| s.node.starts_with("out:"));
    if !last_is_actuator && let Some(&n) = p.line_nodes.last() {
        let written = m.g.out_edges(n).iter().find_map(|&ei| {
            let e = m.g.edge(ei)?;
            m.outputs.get(&e.loc).map(|o| o.0.clone()).or_else(|| {
                m.elem(e.dst)
                    .filter(|x| x.kind == ElementKind::Actuator)
                    .map(|x| x.key)
            })
        });
        if let Some(key) = written {
            steps.push(PathStep {
                node: key,
                lines: Vec::new(),
            });
        }
    }
    steps
}
