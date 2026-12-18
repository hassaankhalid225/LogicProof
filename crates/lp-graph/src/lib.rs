//! Scan Dependence Graph (ScanDG) construction (`ANALYSIS_SPEC.md` §b; ARCHITECTURE §5, §21).
//!
//! [`ScanDg::build`] turns a linked [`lp_model::ProjectModel`] into a folded dependence graph:
//! one node per op (per frame), parameter and linkage nodes per call site, and location nodes
//! (`Pre`, `Post`, `In`, `Out`, `Ext`, `Init`, `Fi`, `Fo`, cross-task hubs, `Undef`, `Clock`,
//! `Top` hubs). Every edge has a kind (`D`, `DO`, `C`, `P`, `NS`, `X`, `E`, `IO`, `R`), a flag
//! set (`W`, `M`, `K`) and the rule that created it. Adjacency is stored as CSR arrays with
//! `u32` indices. Construction is deterministic: no hashing, no clocks, canonical node order.
//!
//! Missing information never removes an edge: opaque ops, unknown instructions, unresolved
//! callees, pointers and variable indices widen (flag `W`), and context merging in `ci` mode
//! is flagged `M`. See `DESIGN_NOTES.md` for decisions and deviations.
#![forbid(unsafe_code)]

mod bitset;
mod build;
mod frames;
mod graph;
mod loc;
mod steps;

use std::collections::BTreeMap;
use std::fmt::{self, Write as _};

use lp_catalog::Catalogue;
use lp_ir::Location;
use lp_model::ProjectModel;

pub use bitset::BitSet;
pub use graph::{
    ContextInfo, Csr, Edge, EdgeKind, Flags, FrameInfo, MReason, NodeInfo, NodeKind, NodeSet, Rule,
    WReason,
};
pub use loc::{ExtClass, IoClass, LocInfo, LocTable, Overlaps, StoreKey, TagAddr};

/// Interprocedural mode (`ANALYSIS_SPEC.md` §d.3). `ci+refine` is a slicing strategy built
/// from both graphs (`lp-slice`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub enum Mode {
    /// Context-insensitive: one frame per unit, FB storage `InstT(F)`.
    #[default]
    Ci,
    /// Instance-sensitive: one frame per call path from each context root.
    Is,
}

impl Mode {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ci => "ci",
            Self::Is => "is",
        }
    }
}

/// Construction options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphOptions {
    /// Interprocedural mode.
    pub mode: Mode,
    /// `analysis.kills` (A-08): when off, no definition kills another.
    pub kills: bool,
    /// `analysis.is_clone_budget` (AN-04): maximum cloned ops in `is` mode (a count).
    pub is_clone_budget: u64,
    /// `analysis.max_counted_nodes` (ADR-0059): the most *counted nodes* a graph may have, that
    /// is op nodes (with their parameter nodes) plus call-linkage nodes (`Link Ai/Ao`, §b.6).
    /// They are counted before the linkage is built, while REF/MOD are closed; a graph over the
    /// limit is refused with [`GraphError::TooLarge`] instead of being built. The count is a
    /// lower bound of the graph's nodes (entry and exit values, hubs and process-image nodes
    /// come on top: 2.0–2.7× on the measured inputs). A count, never a time or a memory
    /// reading, so the outcome is deterministic (D-03).
    pub max_counted_nodes: u64,
    /// Overrides the catalogue's `temps_initialized` flag (§b.9).
    pub temps_initialized: Option<bool>,
}

impl Default for GraphOptions {
    fn default() -> Self {
        Self {
            mode: Mode::Ci,
            kills: true,
            is_clone_budget: DEFAULT_IS_CLONE_BUDGET,
            max_counted_nodes: DEFAULT_MAX_COUNTED_NODES,
            temps_initialized: None,
        }
    }
}

/// Default of [`GraphOptions::max_counted_nodes`] (ADR-0059): 4.7× the count of the largest
/// benchmark graph (S-03, 159k ops: 1,066,174 in `is`).
pub const DEFAULT_MAX_COUNTED_NODES: u64 = 5_000_000;

/// Default of [`GraphOptions::is_clone_budget`] (AN-04).
pub const DEFAULT_IS_CLONE_BUDGET: u64 = 5_000_000;

/// The two size settings of a graph (`analysis.max_counted_nodes`, `analysis.is_clone_budget`),
/// as outputs record them when they are not the defaults (ADR-0060).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GraphLimits {
    /// [`GraphOptions::max_counted_nodes`].
    pub max_counted_nodes: u64,
    /// [`GraphOptions::is_clone_budget`].
    pub is_clone_budget: u64,
}

impl GraphLimits {
    /// The canonical JSON object `{is_clone_budget, max_counted_nodes}`.
    pub fn to_value(&self) -> lp_canon::Value {
        let int =
            |n: u64| lp_canon::Int::try_from(n).map_or(lp_canon::Value::Null, lp_canon::Value::Int);
        let mut o = lp_canon::Object::new();
        o.insert("max_counted_nodes", int(self.max_counted_nodes));
        o.insert("is_clone_budget", int(self.is_clone_budget));
        lp_canon::Value::Object(o)
    }

    /// One line of text: `max_counted_nodes N, is_clone_budget M`.
    pub fn text(&self) -> String {
        format!(
            "analysis.max_counted_nodes {}, analysis.is_clone_budget {}",
            self.max_counted_nodes, self.is_clone_budget
        )
    }
}

impl GraphOptions {
    /// The size settings, or `None` when both are the defaults: outputs record them only then
    /// (ADR-0060), so output with the defaults is unchanged.
    pub const fn non_default_limits(&self) -> Option<GraphLimits> {
        if self.is_clone_budget == DEFAULT_IS_CLONE_BUDGET
            && self.max_counted_nodes == DEFAULT_MAX_COUNTED_NODES
        {
            None
        } else {
            Some(GraphLimits {
                max_counted_nodes: self.max_counted_nodes,
                is_clone_budget: self.is_clone_budget,
            })
        }
    }
}

/// Construction errors. The graph fails closed: an invariant violation is an internal error,
/// never a smaller graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GraphError {
    /// The model's device is not in the project.
    NoDevice,
    /// `ANALYSIS_SPEC.md` §b.11 invariants violated (sorted messages).
    Invariant(Vec<String>),
    /// The graph would have more than [`GraphOptions::max_counted_nodes`] counted nodes
    /// (ADR-0059). Not an internal error: the input is too large for this mode.
    TooLarge {
        /// Mode of the refused graph.
        mode: Mode,
        /// Nodes counted when the limit was passed (counting stops there).
        counted: u64,
        /// Frames (analysed copies of unit bodies).
        frames: u64,
        /// The limit.
        limit: u64,
    },
}

impl fmt::Display for GraphError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoDevice => write!(f, "the model's device is not in the project"),
            Self::Invariant(v) => {
                write!(
                    f,
                    "graph invariant violated (internal error): {}",
                    v.join("; ")
                )
            }
            Self::TooLarge {
                mode,
                counted,
                frames,
                limit,
            } => write!(
                f,
                "the {} graph would have more than {limit} op and call-linkage nodes (at least \
                 {counted}; {frames} frames; analysis.max_counted_nodes)",
                mode.as_str()
            ),
        }
    }
}

impl std::error::Error for GraphError {}

/// Coverage and widening summary of a graph (FR-017, AN-04).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Coverage {
    /// Mode.
    pub mode: Mode,
    /// Frames.
    pub frames: usize,
    /// Shared (context-insensitive) frames.
    pub shared_frames: usize,
    /// Ops cloned in `is` mode.
    pub cloned_ops: u64,
    /// `is` fallbacks to shared frames: (unit SIK, reason), sorted, unique.
    pub is_fallbacks: Vec<(String, String)>,
    /// Nodes.
    pub nodes: usize,
    /// Edges.
    pub edges: usize,
    /// Edge count per kind.
    pub edges_by_kind: BTreeMap<&'static str, usize>,
    /// Edge count per flag (`W(x)`, `M(x)`, `K(x)`).
    pub flagged_edges: BTreeMap<String, usize>,
    /// Widened nodes with reasons.
    pub widened_nodes: Vec<(u32, Vec<String>)>,
    /// Nodes that read `Top`.
    pub top_reads: Vec<u32>,
    /// Nodes that write `Top`.
    pub top_writes: Vec<u32>,
    /// Frames entered from unknown code.
    pub external_unknown_frames: Vec<String>,
}

impl Coverage {
    fn compute(
        nodes: &[NodeInfo],
        edges: &[Edge],
        flag_sets: &[Flags],
        frames: &[FrameInfo],
        mode: Mode,
        cloned_ops: u64,
        is_fallbacks: Vec<(String, String)>,
    ) -> Self {
        let mut c = Self {
            mode,
            frames: frames.len(),
            shared_frames: frames.iter().filter(|f| f.shared).count(),
            cloned_ops,
            is_fallbacks,
            nodes: nodes.len(),
            edges: edges.len(),
            ..Self::default()
        };
        for e in edges {
            *c.edges_by_kind.entry(e.kind.as_str()).or_default() += 1;
            if let Some(fs) = flag_sets.get(e.flags as usize) {
                for r in fs.w_reasons() {
                    *c.flagged_edges
                        .entry(format!("W({})", r.as_str()))
                        .or_default() += 1;
                }
                for r in fs.m_reasons() {
                    *c.flagged_edges
                        .entry(format!("M({})", r.as_str()))
                        .or_default() += 1;
                }
                for k in &fs.k {
                    *c.flagged_edges.entry(format!("K({k})")).or_default() += 1;
                }
            }
        }
        for (i, n) in (0_u32..).zip(nodes) {
            if n.widened {
                c.widened_nodes.push((i, n.widen_reasons().to_vec()));
            }
            if n.reads_top {
                c.top_reads.push(i);
            }
        }
        // Top writers are the sources of edges into the TopIn hub.
        if let Some(hub) = nodes.iter().position(|n| n.kind == NodeKind::TopIn) {
            let hub = u32::try_from(hub).unwrap_or(u32::MAX);
            let mut w: Vec<u32> = edges
                .iter()
                .filter(|e| e.dst == hub)
                .map(|e| e.src)
                .collect();
            w.sort_unstable();
            w.dedup();
            c.top_writes = w;
        }
        c.external_unknown_frames = frames
            .iter()
            .filter(|f| f.external_unknown)
            .map(|f| f.unit_name.clone())
            .collect();
        c.external_unknown_frames.sort();
        c.external_unknown_frames.dedup();
        c
    }
}

/// A reference to an op of the IR, independent of frames (used to compare `ci` and `is`
/// results, AN-03).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OpRef {
    /// Unit SIK.
    pub unit: lp_ir::Sik,
    /// Network ordinal.
    pub net: u32,
    /// Op index.
    pub op: u32,
}

/// The Scan Dependence Graph.
#[derive(Debug, Clone)]
pub struct ScanDg {
    mode: Mode,
    nodes: Vec<NodeInfo>,
    edges: Vec<Edge>,
    fwd: Csr,
    rev: Csr,
    flag_sets: Vec<Flags>,
    locs: LocTable,
    overlaps: Overlaps,
    frames: Vec<FrameInfo>,
    contexts: Vec<ContextInfo>,
    defs_by_loc: Vec<Vec<u32>>,
    uses_by_loc: Vec<Vec<u32>>,
    coverage: Coverage,
    /// Derived lookup tables (not part of the dump or digest): widened nodes, hub nodes, the
    /// units of the frames sorted by SIK, and each frame's rank in that list.
    widened: BitSet,
    hubs: BitSet,
    units: Vec<lp_ir::Sik>,
    frame_unit: Vec<u32>,
    /// G-23: every expanded variable-index location with its pieces, ascending (derived, not
    /// part of the dump or digest).
    pieces: BTreeMap<u32, Vec<u32>>,
}

impl ScanDg {
    /// Builds the graph of the model's device. `extra` are global locations (criteria) that
    /// must be resolvable even if no op names them exactly.
    ///
    /// # Errors
    /// [`GraphError`] if the device is missing or an invariant (§b.11) does not hold.
    pub fn build(
        model: &ProjectModel,
        catalog: &Catalogue,
        opts: &GraphOptions,
        extra: &[Location],
    ) -> Result<Self, GraphError> {
        build::Builder::new(model, catalog, opts)?.run(extra)
    }

    /// A graph with no nodes, edges or frames. A caller that reads a graph no more replaces
    /// it with this one to free its memory early (ADR-0050); it is not the graph of any model.
    #[must_use]
    pub fn empty(mode: Mode) -> Self {
        Self {
            mode,
            nodes: Vec::new(),
            edges: Vec::new(),
            fwd: Csr::default(),
            rev: Csr::default(),
            flag_sets: Vec::new(),
            locs: LocTable::default(),
            overlaps: Overlaps::default(),
            frames: Vec::new(),
            contexts: Vec::new(),
            defs_by_loc: Vec::new(),
            uses_by_loc: Vec::new(),
            coverage: Coverage::default(),
            widened: BitSet::default(),
            hubs: BitSet::default(),
            units: Vec::new(),
            frame_unit: Vec::new(),
            pieces: BTreeMap::new(),
        }
    }

    /// The mode.
    pub const fn mode(&self) -> Mode {
        self.mode
    }

    /// Number of nodes.
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// Number of edges.
    pub fn edge_count(&self) -> usize {
        self.edges.len()
    }

    /// Node `n`.
    pub fn node(&self, n: u32) -> Option<&NodeInfo> {
        self.nodes.get(n as usize)
    }

    /// All nodes in canonical order.
    pub fn nodes(&self) -> &[NodeInfo] {
        &self.nodes
    }

    /// All edges, sorted.
    pub fn edges(&self) -> &[Edge] {
        &self.edges
    }

    /// Edge `i`.
    pub fn edge(&self, i: u32) -> Option<&Edge> {
        self.edges.get(i as usize)
    }

    /// Indices of edges leaving `n`.
    pub fn out_edges(&self, n: u32) -> &[u32] {
        self.fwd.of(n)
    }

    /// Indices of edges entering `n`.
    pub fn in_edges(&self, n: u32) -> &[u32] {
        self.rev.of(n)
    }

    /// Flag set `i` (0 = none).
    pub fn flags(&self, i: u32) -> &Flags {
        self.flag_sets.get(i as usize).unwrap_or(&graph::NO_FLAGS)
    }

    /// All flag sets.
    pub fn flag_sets(&self) -> &[Flags] {
        &self.flag_sets
    }

    /// The location table.
    pub const fn locs(&self) -> &LocTable {
        &self.locs
    }

    /// The overlap relation.
    pub const fn overlaps(&self) -> &Overlaps {
        &self.overlaps
    }

    /// Frames.
    pub fn frames(&self) -> &[FrameInfo] {
        &self.frames
    }

    /// Execution contexts.
    pub fn contexts(&self) -> &[ContextInfo] {
        &self.contexts
    }

    /// Coverage summary.
    pub const fn coverage(&self) -> &Coverage {
        &self.coverage
    }

    /// The node of a kind, if it exists. Nodes are in canonical order (sorted by kind,
    /// each kind once), so this is a binary search (no separate index, G-21).
    pub fn find(&self, kind: &NodeKind) -> Option<u32> {
        self.nodes
            .binary_search_by(|n| n.kind.cmp(kind))
            .ok()
            .and_then(|i| u32::try_from(i).ok())
    }

    /// The variable-index locations `W` expanded to pieces (G-23, ADR-0058), each with its
    /// pieces (the element locations it also accesses), ids ascending. A piece can belong to
    /// several `W`. Not part of the dump or digest: it is derived from the locations.
    pub const fn pieces(&self) -> &BTreeMap<u32, Vec<u32>> {
        &self.pieces
    }

    /// Code nodes (ops, parameter nodes) that define location `l` (linkage excluded).
    pub fn defs_of(&self, l: u32) -> &[u32] {
        self.defs_by_loc.get(l as usize).map_or(&[], Vec::as_slice)
    }

    /// Code nodes that read location `l` (linkage excluded).
    pub fn uses_of(&self, l: u32) -> &[u32] {
        self.uses_by_loc.get(l as usize).map_or(&[], Vec::as_slice)
    }

    /// Nodes of location `l` of one kind over every context (`Pre`/`Post`), sorted.
    pub fn per_context(&self, l: u32, post: bool) -> Vec<u32> {
        let n = u32::try_from(self.contexts.len().max(1)).unwrap_or(u32::MAX);
        (0..n)
            .filter_map(|ctx| {
                self.find(&if post {
                    NodeKind::Post { loc: l, ctx }
                } else {
                    NodeKind::Pre { loc: l, ctx }
                })
            })
            .collect()
    }

    /// The id of a global location, if interned.
    pub fn global_loc(&self, loc: &Location) -> Option<u32> {
        self.locs.get(&StoreKey {
            frame: None,
            loc: loc.clone(),
        })
    }

    /// The frame of a code node.
    pub fn frame_of(&self, n: u32) -> Option<&FrameInfo> {
        self.node(n)
            .and_then(|x| x.kind.frame())
            .and_then(|f| self.frames.get(f as usize))
    }

    /// The IR op of a code node (frame-independent).
    pub fn op_ref(&self, n: u32) -> Option<OpRef> {
        let (unit, net, op) = self.op_key(n)?;
        Some(OpRef {
            unit: unit.clone(),
            net,
            op,
        })
    }

    /// `true` if node `n` is widened ([`NodeInfo::widened`]), from a bitset.
    pub fn is_widened(&self, n: u32) -> bool {
        self.widened.contains(n as usize)
    }

    /// `true` if node `n` is a cross-task hub ([`NodeKind::Hub`]), from a bitset.
    pub fn is_hub(&self, n: u32) -> bool {
        self.hubs.contains(n as usize)
    }

    /// The IR op of a code node as `(unit rank, network, op)`: the rank is the position of
    /// the unit's SIK in [`ScanDg::op_unit`]'s sorted list, so these keys sort exactly like
    /// [`OpRef`] (cheap integer keys for loops over many nodes).
    pub fn op_slot(&self, n: u32) -> Option<(u32, u32, u32)> {
        let info = self.node(n)?;
        let (frame, net, op) = match &info.kind {
            NodeKind::Op { frame, net, op }
            | NodeKind::Br { frame, net, op }
            | NodeKind::Param { frame, net, op, .. }
            | NodeKind::Link { frame, net, op, .. } => (*frame, *net, *op),
            _ => return None,
        };
        Some((*self.frame_unit.get(frame as usize)?, net, op))
    }

    /// The unit SIK of a rank from [`ScanDg::op_slot`].
    pub fn op_unit(&self, rank: u32) -> Option<&lp_ir::Sik> {
        self.units.get(rank as usize)
    }

    /// The units of the frames, sorted by SIK and unique (index = rank of
    /// [`ScanDg::op_slot`]).
    pub fn op_units(&self) -> &[lp_ir::Sik] {
        &self.units
    }

    /// The IR op of a code node as `(unit, network, op)`, borrowed: the same order as
    /// [`OpRef`], without copying the unit key (for loops over many nodes).
    pub fn op_key(&self, n: u32) -> Option<(&lp_ir::Sik, u32, u32)> {
        let info = self.node(n)?;
        let (frame, net, op) = match &info.kind {
            NodeKind::Op { frame, net, op }
            | NodeKind::Br { frame, net, op }
            | NodeKind::Param { frame, net, op, .. }
            | NodeKind::Link { frame, net, op, .. } => (*frame, *net, *op),
            _ => return None,
        };
        Some((&self.frames.get(frame as usize)?.unit, net, op))
    }

    /// `true` if `n` is a code node of an F-unit.
    pub fn in_f_unit(&self, n: u32) -> bool {
        self.frame_of(n).is_some_and(|f| f.f_unit)
    }

    fn frame_label(&self, f: u32) -> String {
        match self.frames.get(f as usize) {
            Some(fr) if fr.shared => fr.unit_name.clone(),
            Some(fr) => match &fr.instance {
                Some(i) => format!("{}@{i}", fr.unit_name),
                None => format!("{}@f{f}", fr.unit_name),
            },
            None => format!("?f{f}"),
        }
    }

    /// Human-readable, deterministic label of node `n`.
    pub fn node_label(&self, n: u32) -> String {
        let Some(info) = self.node(n) else {
            return format!("?{n}");
        };
        let ctx = |c: u32| {
            self.contexts
                .get(c as usize)
                .map_or_else(|| format!("?c{c}"), |x| x.sik.as_str().to_owned())
        };
        match &info.kind {
            NodeKind::Op { frame, net, op } => {
                format!("Op {} n{net}/op{op}", self.frame_label(*frame))
            }
            NodeKind::Br { frame, net, op } => {
                format!("Br {} n{net}/op{op}", self.frame_label(*frame))
            }
            NodeKind::Param {
                frame,
                net,
                op,
                pin,
                input,
            } => format!(
                "{} {} n{net}/op{op}.{pin}",
                if *input { "Ai" } else { "Ao" },
                self.frame_label(*frame)
            ),
            NodeKind::Link {
                frame,
                net,
                op,
                loc,
                input,
            } => format!(
                "{} {} n{net}/op{op} [{}]",
                if *input { "Ai" } else { "Ao" },
                self.frame_label(*frame),
                self.locs.display(*loc)
            ),
            NodeKind::Fi { frame, loc } => {
                format!(
                    "Fi {} [{}]",
                    self.frame_label(*frame),
                    self.locs.display(*loc)
                )
            }
            NodeKind::Fo { frame, loc } => {
                format!(
                    "Fo {} [{}]",
                    self.frame_label(*frame),
                    self.locs.display(*loc)
                )
            }
            NodeKind::Pre { loc, ctx: c } => {
                format!("Pre [{}] {}", self.locs.display(*loc), ctx(*c))
            }
            NodeKind::Post { loc, ctx: c } => {
                format!("Post [{}] {}", self.locs.display(*loc), ctx(*c))
            }
            NodeKind::In(l) => format!("In [{}]", self.locs.display(*l)),
            NodeKind::Out(l) => format!("Out [{}]", self.locs.display(*l)),
            NodeKind::Ext(l) => {
                let w = self.locs.info(*l).map_or("unknown", |i| i.ext.as_str());
                format!("Ext [{}] (writability {w})", self.locs.display(*l))
            }
            NodeKind::Init(l) => format!("Init [{}]", self.locs.display(*l)),
            NodeKind::Hub { loc, ctx: c, out } => format!(
                "Hub [{}] {} {}",
                self.locs.display(*loc),
                ctx(*c),
                if *out { "out" } else { "in" }
            ),
            NodeKind::Undef(c) => format!("Undef {}", ctx(*c)),
            NodeKind::Clock => "Clock".to_owned(),
            NodeKind::TopIn => "Top (writes)".to_owned(),
            NodeKind::TopOut => "Top (reads)".to_owned(),
        }
    }

    /// Canonical text dump: one line per node and per edge. Same input, same bytes.
    pub fn dump(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(
            s,
            "scandg mode={} nodes={} edges={}",
            self.mode.as_str(),
            self.nodes.len(),
            self.edges.len()
        );
        for (i, n) in (0_u32..).zip(&self.nodes) {
            let _ = write!(s, "n{i} {}", self.node_label(i));
            if n.widened {
                let _ = write!(s, " widened({})", n.widen_reasons().join(","));
            }
            if !n.source().is_empty() {
                let _ = write!(s, " @{}", n.source().join(";"));
            }
            s.push('\n');
        }
        for e in &self.edges {
            let fl = self.flags(e.flags).text();
            let _ = writeln!(
                s,
                "e n{} -> n{} {}{}{} rule={}",
                e.src,
                e.dst,
                e.kind.as_str(),
                if fl.is_empty() { "" } else { " " },
                fl,
                e.rule.as_str()
            );
        }
        s
    }

    /// SHA-256 of [`ScanDg::dump`] (hex), for determinism checks.
    pub fn digest(&self) -> String {
        lp_canon::sha256(self.dump().as_bytes()).to_hex()
    }
}
