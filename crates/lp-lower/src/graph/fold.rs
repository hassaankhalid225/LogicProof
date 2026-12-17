//! The folding algorithm (`IR_SPEC.md` §7.1). See the module documentation of `graph`.
//!
//! Naming: `k` is the node being folded, `v` a value, `o` an operand, `t` a target node,
//! `e` an expression; the short names keep the per-instruction rules readable.
#![allow(clippy::many_single_char_names)]

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use lp_canon::sha256;
use lp_ir::{
    Access, AccessScope, AccessSeg, BinaryOp, Callee, ContentStatus, Diagnostic, Endpoint, Expr,
    ExprId, ExprPool, Fact, GraphL2, Literal, LiteralValue, Location, NaryOp, Node, NodeKey, Op,
    OpKind, OpOrder, OpaqueReason, PinIn, PinOut, PseudoKind, Root, Sel, Severity, SourceRef,
    UnaryOp, Unit, Widening,
};
use lp_model::scope::{GlobalKind, GlobalScope, UnitScope};

use super::catalog::{ArithKind, CatalogEntry, InstructionCatalog, PinRole, SemStatus, Semantics};

/// Resource limits of one fold (beyond them the network is opaque, IR-40).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldLimits {
    /// Maximum number of nodes in one network.
    pub max_nodes: usize,
    /// Maximum expression depth (canonical serialisation is recursive).
    pub max_expr_depth: u32,
    /// Maximum expression tree size after expanding shared sub-expressions (`lp-ir` D-06).
    pub max_expr_size: u64,
}

impl Default for FoldLimits {
    fn default() -> Self {
        Self {
            max_nodes: 20_000,
            max_expr_depth: 200,
            max_expr_size: 200_000,
        }
    }
}

/// Everything one fold needs.
#[derive(Clone, Copy)]
pub struct FoldInput<'a> {
    /// The network graph.
    pub graph: &'a GraphL2,
    /// The unit that owns the network (interface for local names).
    pub unit: &'a Unit,
    /// Global names (tags, DBs, blocks, types).
    pub globals: &'a GlobalScope,
    /// Instruction catalogue.
    pub catalog: &'a dyn InstructionCatalog,
    /// Provenance of each node (artefact, XML position, `UId`).
    pub node_refs: &'a BTreeMap<NodeKey, SourceRef>,
    /// Provenance of the network (fallback).
    pub network_ref: &'a SourceRef,
    /// Limits.
    pub limits: FoldLimits,
}

impl std::fmt::Debug for FoldInput<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FoldInput")
            .field("unit", &self.unit.sik)
            .field("nodes", &self.graph.nodes.len())
            .field("catalog", &self.catalog.version())
            .finish_non_exhaustive()
    }
}

/// Result of folding one network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoldedNetwork {
    /// L3 ops in a partial order.
    pub ops: lp_ir::NetworkOps,
    /// Declared labels.
    pub labels: BTreeSet<String>,
    /// Diagnostics (warnings; one blocking diagnostic if the network was made opaque).
    pub diagnostics: Vec<Diagnostic>,
    /// `true` if a blocking problem made the network one opaque op.
    pub opaque: bool,
}

/// What drives an input pin.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Src {
    Rail,
    Operand(NodeKey),
    Pin(NodeKey, String),
    Open,
}

/// Where an output pin goes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Snk {
    Operand(NodeKey),
    Pin,
    Open,
}

/// A value on a wire: its expression, the ops whose results flow into it, and the nodes
/// folded into it (for provenance: every equation names the `UId`s it came from).
#[derive(Debug, Clone)]
struct Val {
    e: ExprId,
    prod: BTreeSet<u32>,
    src: BTreeSet<NodeKey>,
    /// Widenings of the operands read into the value (an op that consumes it inherits them).
    w: BTreeSet<Widening>,
}

/// Provenance cone cap per value (presentation only; bounds memory on long chains,
/// `DESIGN_NOTES.md` G-12).
const MAX_CONE: usize = 256;

fn add_src(set: &mut BTreeSet<NodeKey>, more: impl IntoIterator<Item = NodeKey>) {
    for k in more {
        if set.len() >= MAX_CONE {
            break;
        }
        set.insert(k);
    }
}

/// An operand access, resolved.
#[derive(Debug, Clone)]
struct Operand {
    read: ExprId,
    loc: Option<Location>,
    /// Address guard of a write through a variable index (`DESIGN_NOTES.md` L-07).
    addr: Option<ExprId>,
    label: Option<String>,
    widen: BTreeSet<Widening>,
}

/// Why a network is made opaque.
#[derive(Debug, Clone)]
struct Blocking {
    code: &'static str,
    message: String,
    at: Option<NodeKey>,
}

fn block(code: &'static str, message: impl Into<String>, at: Option<NodeKey>) -> Blocking {
    Blocking {
        code,
        message: message.into(),
        at,
    }
}

/// Direction of a pin as used by the fold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dir {
    Power,
    In,
    Out,
    InOut,
    Label,
    /// Not known: read and written (CR-2, `DESIGN_NOTES.md` G-04).
    Unknown,
}

impl From<PinRole> for Dir {
    fn from(r: PinRole) -> Self {
        match r {
            PinRole::PowerIn => Self::Power,
            PinRole::In => Self::In,
            PinRole::Out => Self::Out,
            PinRole::InOut => Self::InOut,
            PinRole::Label => Self::Label,
        }
    }
}

fn idx(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

struct Folder<'a> {
    inp: FoldInput<'a>,
    locals: UnitScope,
    pool: ExprPool,
    /// `(depth, tree size)` per expression id.
    metrics: Vec<(u32, u64)>,
    too_big: bool,
    ops: Vec<Op>,
    before: BTreeSet<(u32, u32)>,
    diags: Vec<Diagnostic>,
    /// Node key → position in `graph.nodes` (the `doc_order` hint).
    nodes: BTreeMap<NodeKey, usize>,
    sources: BTreeMap<(NodeKey, String), Src>,
    sinks: BTreeMap<(NodeKey, String), Vec<Snk>>,
    outputs: BTreeMap<NodeKey, BTreeMap<String, Val>>,
    labels: BTreeSet<String>,
}

/// Folds one graph network into ops (see the module documentation).
pub fn fold_graph(input: &FoldInput<'_>) -> FoldedNetwork {
    let (locals, _) = UnitScope::from_interface(&input.unit.interface);
    let mut f = Folder {
        inp: *input,
        locals,
        pool: ExprPool::new(),
        metrics: Vec::new(),
        too_big: false,
        ops: Vec::new(),
        before: BTreeSet::new(),
        diags: Vec::new(),
        nodes: BTreeMap::new(),
        sources: BTreeMap::new(),
        sinks: BTreeMap::new(),
        outputs: BTreeMap::new(),
        labels: BTreeSet::new(),
    };
    match f.run() {
        Ok(()) => FoldedNetwork {
            ops: lp_ir::NetworkOps {
                exprs: f.pool,
                ops: f.ops,
                order: OpOrder::Partial { before: f.before },
            },
            labels: f.labels,
            diagnostics: f.diags,
            opaque: false,
        },
        Err(b) => opaque_network(input, &b, f.diags),
    }
}

/// A digest of the graph that ignores `UId`s, wire `UId`s and wire order: nodes are numbered
/// by their position in `Parts`. Used for the state key of an opaque network, so a change in a
/// broken network is still visible in `unit.sem`.
pub fn graph_digest(graph: &GraphL2) -> String {
    let pos: BTreeMap<NodeKey, usize> = graph
        .nodes
        .iter()
        .enumerate()
        .map(|(i, n)| (node_key(n), i))
        .collect();
    let key = |k: &NodeKey| {
        pos.get(k)
            .map_or_else(|| format!("?{k:?}"), |i| format!("n{i}"))
    };
    let mut s = String::new();
    for n in &graph.nodes {
        let line = match n {
            Node::Operand { access, .. } => format!("A{}", access_text(access)),
            Node::Instr {
                vendor_name,
                version,
                template_values,
                negated_pins,
                instance,
                disabled_eno,
                automatic_typed,
                ..
            } => format!(
                "P{vendor_name}|{version:?}|{template_values:?}|{negated_pins:?}|{}|{disabled_eno}|{automatic_typed:?}",
                instance.as_ref().map(access_text).unwrap_or_default()
            ),
            Node::Call {
                callee_name,
                block_type,
                instance,
                params,
                ..
            } => format!(
                "C{callee_name}|{block_type}|{}|{params:?}",
                instance.as_ref().map(access_text).unwrap_or_default()
            ),
            Node::Rail { .. } => "R".to_owned(),
            Node::Label { name, .. } => format!("L{name}"),
        };
        s.push_str(&line);
        s.push('\n');
    }
    let ep = |e: &Endpoint| match e {
        Endpoint::Powerrail => "rail".to_owned(),
        Endpoint::IdentCon(k) => format!("id:{}", key(k)),
        Endpoint::NameCon { node, pin } => format!("pin:{}.{pin}", key(node)),
        Endpoint::OpenCon(_) => "open".to_owned(),
    };
    let mut wires: Vec<String> = graph
        .wires
        .iter()
        .map(|w| {
            let mut sinks: Vec<String> = w.sinks.iter().map(ep).collect();
            sinks.sort();
            format!("{}->{}", ep(&w.driver), sinks.join(","))
        })
        .collect();
    wires.sort();
    s.push_str(&wires.join("\n"));
    let hex = sha256(s.as_bytes()).to_hex();
    hex.get(..16).unwrap_or(&hex).to_owned()
}

/// A readable, deterministic text of an access (for keys and digests).
fn access_text(a: &Access) -> String {
    let mut s = format!("{}:", a.scope.as_str());
    for (i, seg) in a.path.iter().enumerate() {
        match seg {
            AccessSeg::Field(n) => {
                if i > 0 {
                    s.push('.');
                }
                s.push_str(n);
            }
            AccessSeg::Index(ix) => {
                s.push('[');
                s.push_str(&ix.iter().map(access_text).collect::<Vec<_>>().join(","));
                s.push(']');
            }
        }
    }
    if let Some(c) = &a.constant {
        let _ = write!(s, "={:?}/{:?}", c.value, c.ty);
    }
    s
}

/// The key of a graph node.
pub fn node_key(n: &Node) -> NodeKey {
    match n {
        Node::Operand { key, .. }
        | Node::Instr { key, .. }
        | Node::Call { key, .. }
        | Node::Rail { key }
        | Node::Label { key, .. } => *key,
    }
}

/// The blocking fallback: one opaque op that reads and writes every visible operand.
fn opaque_network(
    input: &FoldInput<'_>,
    b: &Blocking,
    mut diags: Vec<Diagnostic>,
) -> FoldedNetwork {
    let (locals, _) = UnitScope::from_interface(&input.unit.interface);
    let mut f = Folder {
        inp: *input,
        locals,
        pool: ExprPool::new(),
        metrics: Vec::new(),
        too_big: false,
        ops: Vec::new(),
        before: BTreeSet::new(),
        diags: Vec::new(),
        nodes: BTreeMap::new(),
        sources: BTreeMap::new(),
        sinks: BTreeMap::new(),
        outputs: BTreeMap::new(),
        labels: BTreeSet::new(),
    };
    let mut operands = BTreeSet::new();
    let mut widen = BTreeSet::new();
    let mut labels = BTreeSet::new();
    for n in &input.graph.nodes {
        let access = match n {
            Node::Operand { access, .. } => Some(access),
            Node::Instr { instance, .. } | Node::Call { instance, .. } => instance.as_ref(),
            Node::Label { name, .. } => {
                labels.insert(name.clone());
                None
            }
            Node::Rail { .. } => None,
        };
        if let Some(a) = access {
            let o = f.access(a, 0);
            widen.extend(o.widen);
            if let Some(l) = o.loc {
                operands.insert(l);
            }
        }
    }
    let state = Location::pseudo(
        PseudoKind::State,
        format!("network:{}", graph_digest(input.graph)),
    );
    let guard = f.tru();
    let mut op = Op::new(
        OpKind::Opaque {
            reason: OpaqueReason::ParseFailure,
            reads: operands.clone(),
            writes: operands,
            state,
            content_status: ContentStatus::Visible,
        },
        guard,
    );
    widen.insert(Widening::Other("parse-failure".to_owned()));
    op.widening = widen;
    op.provenance = vec![input.network_ref.clone()];
    let source =
        b.at.and_then(|k| input.node_refs.get(&k).cloned())
            .unwrap_or_else(|| input.network_ref.clone());
    diags.push(Diagnostic {
        code: b.code.to_owned(),
        severity: Severity::Blocking,
        message: format!("{}; the network is kept as one opaque op", b.message),
        source: Some(source),
    });
    FoldedNetwork {
        ops: lp_ir::NetworkOps {
            exprs: f.pool,
            ops: vec![op],
            order: OpOrder::Partial {
                before: BTreeSet::new(),
            },
        },
        labels,
        diagnostics: diags,
        opaque: true,
    }
}

impl Folder<'_> {
    // ------------------------------------------------------------------ expressions

    fn e(&mut self, x: Expr) -> ExprId {
        let (mut depth, mut size) = (1_u32, 1_u64);
        for c in x.children() {
            if let Some(&(d, s)) = self.metrics.get(c.0 as usize) {
                depth = depth.max(d.saturating_add(1));
                size = size.saturating_add(s);
            }
        }
        if depth > self.inp.limits.max_expr_depth || size > self.inp.limits.max_expr_size {
            self.too_big = true;
        }
        if let Ok(id) = self.pool.intern(x) {
            if id.0 as usize == self.metrics.len() {
                self.metrics.push((depth, size));
            }
            id
        } else {
            // Children are always interned first, so this is pool exhaustion: block.
            self.too_big = true;
            self.pool
                .intern(Expr::Opaque {
                    reason: "internal".to_owned(),
                    inputs: Vec::new(),
                })
                .unwrap_or(ExprId(0))
        }
    }

    fn tru(&mut self) -> ExprId {
        self.e(Expr::Const(Literal::bool(true)))
    }

    fn is_true(&self, e: ExprId) -> bool {
        self.pool.is_true(e)
    }

    fn opaque(&mut self, reason: &str, inputs: Vec<ExprId>) -> ExprId {
        let mut inputs = inputs;
        inputs.sort();
        inputs.dedup();
        self.e(Expr::Opaque {
            reason: reason.to_owned(),
            inputs,
        })
    }

    fn not(&mut self, x: ExprId) -> ExprId {
        if let Some(Expr::Unary {
            op: UnaryOp::Not,
            arg,
        }) = self.pool.get(x)
        {
            return *arg;
        }
        self.e(Expr::Unary {
            op: UnaryOp::Not,
            arg: x,
        })
    }

    /// `AND` with `TRUE` operands removed and nested `AND`s flattened (exact for Booleans).
    fn and(&mut self, xs: &[ExprId]) -> ExprId {
        let mut args = Vec::new();
        for &x in xs {
            if self.is_true(x) {
                continue;
            }
            match self.pool.get(x) {
                Some(Expr::Nary {
                    op: NaryOp::And,
                    args: inner,
                }) => args.extend(inner.iter().copied()),
                _ => args.push(x),
            }
        }
        match args.as_slice() {
            [] => self.tru(),
            [one] => *one,
            _ => self.e(Expr::Nary {
                op: NaryOp::And,
                args,
            }),
        }
    }

    /// `OR` with nested `OR`s flattened.
    fn or(&mut self, xs: &[ExprId]) -> ExprId {
        let mut args = Vec::new();
        for &x in xs {
            match self.pool.get(x) {
                Some(Expr::Nary {
                    op: NaryOp::Or,
                    args: inner,
                }) => args.extend(inner.iter().copied()),
                _ => args.push(x),
            }
        }
        match args.as_slice() {
            [] => self.e(Expr::Const(Literal::bool(false))),
            [one] => *one,
            _ => self.e(Expr::Nary {
                op: NaryOp::Or,
                args,
            }),
        }
    }

    fn val(e: ExprId, prods: &[&Val]) -> Val {
        let mut prod = BTreeSet::new();
        let mut src = BTreeSet::new();
        let mut w = BTreeSet::new();
        for p in prods {
            prod.extend(p.prod.iter().copied());
            add_src(&mut src, p.src.iter().copied());
            w.extend(p.w.iter().cloned());
        }
        Val { e, prod, src, w }
    }

    fn const_val(&mut self, value: bool) -> Val {
        Val {
            e: self.e(Expr::Const(Literal::bool(value))),
            prod: BTreeSet::new(),
            src: BTreeSet::new(),
            w: BTreeSet::new(),
        }
    }

    // ------------------------------------------------------------------ operands

    fn unresolved(key: String) -> (Location, BTreeSet<Widening>) {
        (
            Location::pseudo(PseudoKind::Unresolved, key),
            BTreeSet::from([Widening::UnresolvedSymbol]),
        )
    }

    /// Resolves an access (`IR_SPEC.md` §7.1 step 1). `depth` bounds index nesting.
    #[allow(clippy::too_many_lines)] // one arm per access scope
    fn access(&mut self, a: &Access, depth: u32) -> Operand {
        let mut widen = BTreeSet::new();
        let constant = |f: &mut Self, lit: Literal| Operand {
            read: f.e(Expr::Const(lit)),
            loc: None,
            addr: None,
            label: None,
            widen: BTreeSet::new(),
        };
        let first = match a.path.first() {
            Some(AccessSeg::Field(n)) => Some(n.clone()),
            _ => None,
        };
        match &a.scope {
            AccessScope::LiteralConstant | AccessScope::TypedConstant => {
                if let Some(lit) = &a.constant {
                    return constant(self, lit.clone());
                }
                let read = self.opaque("constant-without-value", Vec::new());
                return Operand {
                    read,
                    loc: None,
                    addr: None,
                    label: None,
                    widen: BTreeSet::from([Widening::Other("constant-without-value".to_owned())]),
                };
            }
            AccessScope::Label => {
                let read = self.opaque("label", Vec::new());
                return Operand {
                    read,
                    loc: None,
                    addr: None,
                    label: first,
                    widen,
                };
            }
            AccessScope::LocalConstant => {
                if let Some(name) = &first {
                    let found = self.locals.locals.lookup(name).found().cloned();
                    if let Some(sym) = found {
                        if let Some(v) = sym.int_value {
                            return constant(self, Literal::int(v, None));
                        }
                        let loc = Location::local(sym.name.clone(), &[]);
                        let read = self.e(Expr::Read(loc));
                        return Operand {
                            read,
                            loc: None,
                            addr: None,
                            label: None,
                            widen,
                        };
                    }
                }
            }
            AccessScope::GlobalConstant => {
                if let Some(name) = &first {
                    let found = self.inp.globals.tags.lookup(name).found().cloned();
                    if let Some(sym) = found {
                        if let GlobalKind::Tag {
                            int_value: Some(v), ..
                        } = sym.kind
                        {
                            return constant(self, Literal::int(v, None));
                        }
                        let read = self.e(Expr::Read(Location::decl(sym.sik, &[])));
                        return Operand {
                            read,
                            loc: None,
                            addr: None,
                            label: None,
                            widen,
                        };
                    }
                }
            }
            _ => {}
        }
        // Variables (and constants that did not resolve: read as a location).
        let local = matches!(
            a.scope,
            AccessScope::LocalVariable | AccessScope::LocalConstant
        );
        let global = matches!(
            a.scope,
            AccessScope::GlobalVariable | AccessScope::GlobalConstant
        );
        let root = match (&first, local, global) {
            (Some(name), true, _) => self
                .locals
                .locals
                .lookup(name)
                .found()
                .map(|s| Root::Local {
                    name: s.name.clone(),
                }),
            (Some(name), _, true) => {
                let tag = self
                    .inp
                    .globals
                    .tags
                    .lookup(name)
                    .found()
                    .map(|s| Root::Decl { sik: s.sik.clone() });
                tag.or_else(|| {
                    self.inp
                        .globals
                        .blocks
                        .lookup(name)
                        .found()
                        .filter(|s| matches!(s.kind, GlobalKind::DataBlock { .. }))
                        .map(|s| Root::Db { sik: s.sik.clone() })
                })
            }
            _ => None,
        };
        let (mut loc, rest) = if let Some(r) = root {
            (
                Location {
                    root: r,
                    path: Vec::new(),
                },
                1,
            )
        } else {
            let prefix = match a.scope {
                AccessScope::LocalVariable | AccessScope::LocalConstant => "#".to_owned(),
                AccessScope::GlobalVariable | AccessScope::GlobalConstant => String::new(),
                ref other => format!("{}:", other.as_str()),
            };
            // The root name is the unresolved key; fields and indices follow as selectors, so
            // constant indices stay distinct (`<unresolved:X>.Bit[700]` ≠ `.Bit[701]`).
            if let Some(AccessSeg::Field(n)) = a.path.first() {
                let (l, w) = Self::unresolved(format!("{prefix}{n}"));
                widen.extend(w);
                (l, 1)
            } else {
                let (l, w) = Self::unresolved(format!("{prefix}{}", access_text_path(a)));
                widen.extend(w);
                (l, a.path.len())
            }
        };
        let mut index_reads = Vec::new();
        for seg in a.path.iter().skip(rest) {
            match seg {
                AccessSeg::Field(n) => loc.path.push(Sel::Field(n.clone())),
                AccessSeg::Index(ix) => {
                    let mut consts = Vec::new();
                    let mut all_const = true;
                    for i in ix {
                        if depth > 32 {
                            all_const = false;
                            widen.insert(Widening::VariableIndex);
                            continue;
                        }
                        let o = self.access(i, depth + 1);
                        widen.extend(o.widen.iter().cloned());
                        match self.pool.get(o.read) {
                            Some(Expr::Const(Literal {
                                value: LiteralValue::Int(v),
                                ..
                            })) if i64::try_from(*v).is_ok() => {
                                consts.push(i64::try_from(*v).unwrap_or_default());
                            }
                            _ => {
                                all_const = false;
                            }
                        }
                        index_reads.push(o.read);
                    }
                    if all_const {
                        loc.path.push(Sel::Elem(consts));
                    } else {
                        loc.path.push(Sel::AnyElem);
                        widen.insert(Widening::VariableIndex);
                    }
                }
            }
        }
        let var_index = loc.path.contains(&Sel::AnyElem);
        let base = self.e(Expr::Read(loc.clone()));
        let (read, addr) = if var_index {
            let mut args = vec![base];
            args.extend(index_reads.iter().copied());
            let read = self.e(Expr::PureCall {
                catalogue_id: "lp.index".to_owned(),
                args,
            });
            let addr = self.opaque("target-address", index_reads);
            (read, Some(addr))
        } else {
            (base, None)
        };
        Operand {
            read,
            loc: Some(loc),
            addr,
            label: None,
            widen,
        }
    }

    fn operand(&mut self, k: NodeKey) -> Option<Operand> {
        let pos = *self.nodes.get(&k)?;
        let graph = self.inp.graph;
        match graph.nodes.get(pos)? {
            Node::Operand { access, .. } => Some(self.access(access, 0)),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ provenance and ops

    /// Provenance: the op's own node first (its position is what a dump shows), then every
    /// other contributing node in canonical order.
    fn refs(&self, keys: &[NodeKey]) -> Vec<SourceRef> {
        let own = keys
            .first()
            .and_then(|k| self.inp.node_refs.get(k).cloned());
        let mut rest: Vec<SourceRef> = keys
            .iter()
            .skip(1)
            .filter_map(|k| self.inp.node_refs.get(k).cloned())
            .filter(|r| Some(r) != own.as_ref())
            .collect();
        rest.sort();
        rest.dedup();
        let mut v: Vec<SourceRef> = own.into_iter().collect();
        v.extend(rest);
        if v.is_empty() {
            v.push(self.inp.network_ref.clone());
        }
        v
    }

    /// Emits an op for node `n`. `inputs` are the values it consumes (for the wire order);
    /// `extra` are the operand nodes it touches (for provenance).
    fn emit(
        &mut self,
        n: NodeKey,
        kind: OpKind,
        guard: ExprId,
        inputs: &[&Val],
        extra: &[NodeKey],
        widen: BTreeSet<Widening>,
    ) -> u32 {
        let i = idx(self.ops.len());
        let mut op = Op::new(kind, guard);
        let mut keys = vec![n];
        keys.extend_from_slice(extra);
        let mut widen = widen;
        for v in inputs {
            keys.extend(v.src.iter().copied());
            widen.extend(v.w.iter().cloned());
        }
        op.widening = widen;
        op.provenance = self.refs(&keys);
        op.doc_order = self.nodes.get(&n).map(|p| idx(*p));
        for v in inputs {
            for &p in &v.prod {
                if p != i {
                    self.before.insert((p, i));
                }
            }
        }
        self.ops.push(op);
        i
    }

    fn diag(&mut self, code: &str, severity: Severity, msg: impl Into<String>, at: NodeKey) {
        let source = self
            .inp
            .node_refs
            .get(&at)
            .cloned()
            .unwrap_or_else(|| self.inp.network_ref.clone());
        self.diags.push(Diagnostic {
            code: code.to_owned(),
            severity,
            message: msg.into(),
            source: Some(source),
        });
    }

    // ------------------------------------------------------------------ wiring

    fn set_source(&mut self, node: NodeKey, pin: &str, src: Src) -> Result<(), Blocking> {
        if self.sources.insert((node, pin.to_owned()), src).is_some() {
            return Err(block(
                "graph.multi-driver-pin",
                format!("pin '{pin}' has more than one driving wire (IR-12)"),
                Some(node),
            ));
        }
        Ok(())
    }

    fn is_operand(&self, k: NodeKey) -> bool {
        self.nodes
            .get(&k)
            .and_then(|p| self.inp.graph.nodes.get(*p))
            .is_some_and(|n| matches!(n, Node::Operand { .. }))
    }

    fn is_pin_node(&self, k: NodeKey) -> bool {
        self.nodes
            .get(&k)
            .and_then(|p| self.inp.graph.nodes.get(*p))
            .is_some_and(|n| matches!(n, Node::Instr { .. } | Node::Call { .. }))
    }

    fn index_wires(&mut self) -> Result<(), Blocking> {
        let graph = self.inp.graph;
        for w in &graph.wires {
            match &w.driver {
                Endpoint::Powerrail | Endpoint::OpenCon(_) => {
                    let src = if matches!(w.driver, Endpoint::Powerrail) {
                        Src::Rail
                    } else {
                        Src::Open
                    };
                    for s in &w.sinks {
                        match s {
                            Endpoint::NameCon { node, pin } => {
                                self.check_pin_node(*node)?;
                                self.set_source(*node, pin, src.clone())?;
                            }
                            Endpoint::OpenCon(_) => {}
                            Endpoint::IdentCon(k) => {
                                return Err(block(
                                    "graph.unsupported-wire",
                                    "a wire from the power rail or an open connection ends at an operand",
                                    Some(*k),
                                ));
                            }
                            Endpoint::Powerrail => {
                                return Err(block(
                                    "graph.unsupported-wire",
                                    "a wire ends at the power rail",
                                    None,
                                ));
                            }
                        }
                    }
                }
                Endpoint::IdentCon(k) => {
                    if !self.is_operand(*k) {
                        return Err(block(
                            "graph.dangling-reference",
                            "IdentCon does not refer to an operand (Access) of this network",
                            Some(*k),
                        ));
                    }
                    for s in &w.sinks {
                        match s {
                            Endpoint::NameCon { node, pin } => {
                                self.check_pin_node(*node)?;
                                self.set_source(*node, pin, Src::Operand(*k))?;
                            }
                            Endpoint::OpenCon(_) => {}
                            Endpoint::IdentCon(_) | Endpoint::Powerrail => {
                                return Err(block(
                                    "graph.unsupported-wire",
                                    "a wire connects an operand to an operand or to the power rail",
                                    Some(*k),
                                ));
                            }
                        }
                    }
                }
                Endpoint::NameCon { node, pin } => {
                    self.check_pin_node(*node)?;
                    let key = (*node, pin.clone());
                    self.sinks.entry(key.clone()).or_default();
                    for s in &w.sinks {
                        let snk = match s {
                            Endpoint::NameCon { node: n2, pin: p2 } => {
                                self.check_pin_node(*n2)?;
                                self.set_source(*n2, p2, Src::Pin(*node, pin.clone()))?;
                                Snk::Pin
                            }
                            Endpoint::IdentCon(k) => {
                                if !self.is_operand(*k) {
                                    return Err(block(
                                        "graph.dangling-reference",
                                        "IdentCon does not refer to an operand (Access) of this network",
                                        Some(*k),
                                    ));
                                }
                                Snk::Operand(*k)
                            }
                            Endpoint::OpenCon(_) => Snk::Open,
                            Endpoint::Powerrail => {
                                return Err(block(
                                    "graph.unsupported-wire",
                                    "a wire ends at the power rail",
                                    Some(*node),
                                ));
                            }
                        };
                        self.sinks.entry(key.clone()).or_default().push(snk);
                    }
                }
            }
        }
        Ok(())
    }

    fn check_pin_node(&self, k: NodeKey) -> Result<(), Blocking> {
        if self.is_pin_node(k) {
            Ok(())
        } else {
            Err(block(
                "graph.dangling-reference",
                "NameCon does not refer to an instruction or call of this network",
                Some(k),
            ))
        }
    }

    /// Wire-induced evaluation order of instruction nodes (Kahn's algorithm, ties broken by
    /// `Parts` position; the result does not depend on it semantically).
    fn topo_order(&self) -> Result<Vec<NodeKey>, Blocking> {
        let mut deps: BTreeMap<NodeKey, BTreeSet<NodeKey>> = BTreeMap::new();
        let mut users: BTreeMap<NodeKey, BTreeSet<NodeKey>> = BTreeMap::new();
        for ((n, _), src) in &self.sources {
            deps.entry(*n).or_default();
            if let Src::Pin(m, _) = src {
                if m == n {
                    return Err(block(
                        "graph.cycle",
                        "a wire connects a node to itself (undeclared cycle, §7.1 step 7)",
                        Some(*n),
                    ));
                }
                deps.entry(*n).or_default().insert(*m);
                users.entry(*m).or_default().insert(*n);
            }
        }
        let mut indeg: BTreeMap<NodeKey, usize> = BTreeMap::new();
        for (k, p) in &self.nodes {
            let _ = p;
            indeg.insert(*k, deps.get(k).map_or(0, BTreeSet::len));
        }
        let mut ready: BTreeSet<(usize, NodeKey)> = indeg
            .iter()
            .filter(|(_, d)| **d == 0)
            .filter_map(|(k, _)| self.nodes.get(k).map(|p| (*p, *k)))
            .collect();
        let mut order = Vec::new();
        while let Some(first) = ready.iter().next().copied() {
            ready.remove(&first);
            let (_, k) = first;
            order.push(k);
            if let Some(us) = users.get(&k) {
                for u in us {
                    if let Some(d) = indeg.get_mut(u) {
                        *d = d.saturating_sub(1);
                        if *d == 0
                            && let Some(p) = self.nodes.get(u)
                        {
                            ready.insert((*p, *u));
                        }
                    }
                }
            }
        }
        if order.len() != self.nodes.len() {
            let stuck = indeg.iter().find(|(_, d)| **d > 0).map(|(k, _)| *k);
            return Err(block(
                "graph.cycle",
                "the wires form a cycle (undeclared feedback, §7.1 step 7)",
                stuck,
            ));
        }
        Ok(order)
    }

    // ------------------------------------------------------------------ driver

    fn run(&mut self) -> Result<(), Blocking> {
        let graph = self.inp.graph;
        if graph.nodes.len() > self.inp.limits.max_nodes {
            return Err(block(
                "graph.too-large",
                format!(
                    "{} nodes; the limit is {}",
                    graph.nodes.len(),
                    self.inp.limits.max_nodes
                ),
                None,
            ));
        }
        for (i, n) in graph.nodes.iter().enumerate() {
            if self.nodes.insert(node_key(n), i).is_some() {
                return Err(block(
                    "graph.duplicate-uid",
                    "two nodes of the network have the same UId (IR-14)",
                    Some(node_key(n)),
                ));
            }
        }
        self.index_wires()?;
        let order = self.topo_order()?;
        for k in order {
            self.eval(k);
            if self.too_big {
                return Err(block(
                    "graph.expression-limit",
                    "an expression exceeds the depth or size limit",
                    Some(k),
                ));
            }
        }
        Ok(())
    }

    fn eval(&mut self, k: NodeKey) {
        let Some(&pos) = self.nodes.get(&k) else {
            return;
        };
        let graph = self.inp.graph;
        let Some(node) = graph.nodes.get(pos) else {
            return;
        };
        match node {
            Node::Operand { .. } | Node::Rail { .. } => {}
            Node::Label { name, .. } => {
                self.labels.insert(name.clone());
                let t = self.tru();
                self.emit(
                    k,
                    OpKind::Label { name: name.clone() },
                    t,
                    &[],
                    &[],
                    BTreeSet::new(),
                );
            }
            Node::Instr { .. } => self.instr(k, node),
            Node::Call { .. } => self.call(k, node),
        }
    }

    // ------------------------------------------------------------------ pins

    /// Every pin of node `k` that a wire mentions, in name order.
    fn pins_of(&self, k: NodeKey) -> BTreeSet<String> {
        let mut s = BTreeSet::new();
        for (n, p) in self.sources.keys().chain(self.sinks.keys()) {
            if *n == k {
                s.insert(p.clone());
            }
        }
        s
    }

    /// The value arriving at an input pin, with pin negation (`None` = not supplied).
    fn input(
        &mut self,
        k: NodeKey,
        pin: &str,
        negated: &BTreeSet<String>,
    ) -> Option<(Val, Vec<NodeKey>)> {
        let src = self.sources.get(&(k, pin.to_owned())).cloned()?;
        let (v, extra) = match src {
            Src::Rail => (self.const_val(true), Vec::new()),
            Src::Open => return None,
            Src::Operand(o) => {
                let op = self.operand(o)?;
                (
                    Val {
                        e: op.read,
                        prod: BTreeSet::new(),
                        src: BTreeSet::from([o]),
                        w: op.widen,
                    },
                    vec![o],
                )
            }
            Src::Pin(m, p) => {
                let v = self.outputs.get(&m).and_then(|outs| outs.get(&p)).cloned();
                if let Some(v) = v {
                    (v, Vec::new())
                } else {
                    {
                        // The driving node has no value for this pin (not modelled): an
                        // opaque value that still orders after every op of that node.
                        let prod: BTreeSet<u32> = self
                            .outputs
                            .get(&m)
                            .map(|o| o.values().flat_map(|v| v.prod.iter().copied()).collect())
                            .unwrap_or_default();
                        let e = self.opaque(&format!("pin-output:{p}"), Vec::new());
                        (
                            Val {
                                e,
                                prod,
                                src: BTreeSet::from([m]),
                                w: BTreeSet::new(),
                            },
                            Vec::new(),
                        )
                    }
                }
            }
        };
        if negated.contains(pin) {
            let e = self.not(v.e);
            Some((Val { e, ..v }, extra))
        } else {
            Some((v, extra))
        }
    }

    /// A required input: not supplied → an opaque value with no inputs.
    fn input_req(
        &mut self,
        k: NodeKey,
        pin: &str,
        negated: &BTreeSet<String>,
        extra: &mut Vec<NodeKey>,
    ) -> Val {
        match self.input(k, pin, negated) {
            Some((v, e)) => {
                extra.extend(e);
                v
            }
            None => Val {
                e: self.opaque(&format!("not-supplied:{pin}"), Vec::new()),
                prod: BTreeSet::new(),
                src: BTreeSet::new(),
                w: BTreeSet::new(),
            },
        }
    }

    /// A power/enable input: unwired or open means TRUE (`DESIGN_NOTES.md` G-05).
    fn power(
        &mut self,
        k: NodeKey,
        pins: &[&str],
        negated: &BTreeSet<String>,
        extra: &mut Vec<NodeKey>,
    ) -> Val {
        for p in pins {
            if let Some((v, e)) = self.input(k, p, negated) {
                extra.extend(e);
                return v;
            }
        }
        self.const_val(true)
    }

    /// Operand nodes bound to a pin (as its source or as sinks of its wire).
    fn bound_operands(&self, k: NodeKey, pin: &str) -> Vec<NodeKey> {
        let key = (k, pin.to_owned());
        let mut v = Vec::new();
        if let Some(Src::Operand(o)) = self.sources.get(&key) {
            v.push(*o);
        }
        if let Some(sinks) = self.sinks.get(&key) {
            for s in sinks {
                if let Snk::Operand(o) = s {
                    v.push(*o);
                }
            }
        }
        v
    }

    fn set_output(&mut self, k: NodeKey, pin: &str, v: Val, negated: &BTreeSet<String>) {
        let mut v = if negated.contains(pin) {
            let e = self.not(v.e);
            Val { e, ..v }
        } else {
            v
        };
        add_src(&mut v.src, [k]);
        self.outputs.entry(k).or_default().insert(pin.to_owned(), v);
    }

    /// Writes `value` to every operand bound to output pin `pin` (one *Assign* each), guarded
    /// by `guard`. Returns the op indices.
    #[allow(clippy::too_many_arguments)]
    fn write_targets(
        &mut self,
        k: NodeKey,
        pin: &str,
        value: &Val,
        guard: &Val,
        negated: &BTreeSet<String>,
        widen: &BTreeSet<Widening>,
        warn_missing: bool,
    ) -> Vec<u32> {
        let targets = self.bound_operands(k, pin);
        if targets.is_empty() && warn_missing {
            self.diag(
                "graph.missing-operand",
                Severity::Warning,
                format!("output pin '{pin}' is not connected to an operand; nothing is written"),
                k,
            );
        }
        let value_e = if negated.contains(pin) {
            self.not(value.e)
        } else {
            value.e
        };
        let mut out = Vec::new();
        for t in targets {
            let Some(o) = self.operand(t) else { continue };
            let Some(loc) = o.loc.clone() else {
                self.diag(
                    "graph.write-to-constant",
                    Severity::Warning,
                    format!("pin '{pin}' writes to an operand that is not a variable; ignored"),
                    t,
                );
                continue;
            };
            let mut w = widen.clone();
            w.extend(o.widen.iter().cloned());
            let g = match o.addr {
                Some(a) => self.and(&[guard.e, a]),
                None => guard.e,
            };
            let i = self.emit(
                k,
                OpKind::Assign {
                    target: loc,
                    value: value_e,
                },
                g,
                &[value, guard],
                &[t],
                w,
            );
            out.push(i);
        }
        out
    }

    fn template_suffix(templates: &BTreeMap<String, String>) -> Option<String> {
        let parts: Vec<String> = templates
            .iter()
            .filter(|(k, _)| k.as_str() != "Card")
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        (!parts.is_empty()).then(|| parts.join(","))
    }

    /// Wraps a value so that type templates (`SrcType`, …) are part of the semantic form
    /// (`INSTRUCTION_SEMANTICS.md` §3.6: template changes are reported).
    fn templated(&mut self, e: ExprId, templates: &BTreeMap<String, String>) -> ExprId {
        match Self::template_suffix(templates) {
            Some(s) => self.e(Expr::PureCall {
                catalogue_id: format!("lp.tpl:{s}"),
                args: vec![e],
            }),
            None => e,
        }
    }

    fn eno(&mut self, en: &Val, inputs: &[&Val], disabled: bool) -> Val {
        if disabled {
            return en.clone();
        }
        let ins: Vec<ExprId> = inputs.iter().map(|v| v.e).collect();
        let ok = self.opaque("eno-ok", ins);
        let e = self.and(&[en.e, ok]);
        let mut all: Vec<&Val> = inputs.to_vec();
        all.push(en);
        Self::val(e, &all)
    }

    /// The value a box output carries to another pin when the box has an enable.
    fn gated(&mut self, en: &Val, v: &Val) -> Val {
        if self.is_true(en.e) {
            return v.clone();
        }
        let disabled = self.opaque("output-when-disabled", Vec::new());
        let e = self.e(Expr::Ite {
            cond: en.e,
            then: v.e,
            els: disabled,
        });
        Self::val(e, &[en, v])
    }

    /// Numbered pins `prefix1..` of a node: the `Card` template if present, else the highest
    /// wired number. Returns pin names in numeric order.
    fn numbered(&self, k: NodeKey, prefix: &str, first: u32, card: Option<u32>) -> Vec<String> {
        let wired: Vec<u32> = self
            .pins_of(k)
            .iter()
            .filter_map(|p| p.strip_prefix(prefix).and_then(|t| t.parse::<u32>().ok()))
            .collect();
        let max_wired = wired.iter().copied().max();
        let last = match (card, max_wired) {
            (Some(c), Some(m)) => (first + c.saturating_sub(1)).max(m),
            (Some(c), None) => first + c.saturating_sub(1),
            (None, Some(m)) => m,
            (None, None) => return Vec::new(),
        };
        // Bound the loop: a hostile Card cannot allocate unbounded pins.
        let last = last.min(first + 1024);
        (first..=last).map(|i| format!("{prefix}{i}")).collect()
    }

    // ------------------------------------------------------------------ instructions

    #[allow(clippy::too_many_lines)] // one arm per semantics; splitting hides the mapping
    fn instr(&mut self, k: NodeKey, node: &Node) {
        let Node::Instr {
            vendor_name,
            version,
            template_values,
            negated_pins,
            instance,
            disabled_eno,
            ..
        } = node
        else {
            return;
        };
        let entry = self.inp.catalog.lookup(vendor_name, version.as_deref());
        let Some(entry) = entry else {
            self.unknown(k, node, None);
            return;
        };
        let neg = negated_pins;
        let card = template_values
            .get("Card")
            .and_then(|c| c.trim().parse::<u32>().ok());
        let coarse: BTreeSet<Widening> = if entry.status == SemStatus::Unverified {
            BTreeSet::from([Widening::CatalogueDefault])
        } else {
            BTreeSet::new()
        };
        let mut extra = Vec::new();
        match &entry.semantics {
            Semantics::Contact => {
                let pw = self.power(k, &["in"], neg, &mut extra);
                let o = self.input_req(k, "operand", neg, &mut extra);
                let e = self.and(&[pw.e, o.e]);
                let v = Self::val(e, &[&pw, &o]);
                self.set_output(k, "out", v, neg);
            }
            Semantics::Coil | Semantics::SetCoil | Semantics::ResetCoil => {
                let pw = self.power(k, &["in"], neg, &mut extra);
                let (value, guard) = match entry.semantics {
                    Semantics::Coil => (pw.clone(), self.const_val(true)),
                    Semantics::SetCoil => (self.const_val(true), pw.clone()),
                    _ => (self.const_val(false), pw.clone()),
                };
                let written = self.write_targets(k, "operand", &value, &guard, neg, &coarse, true);
                let mut out = pw;
                out.prod.extend(written);
                self.set_output(k, "out", out, neg);
            }
            Semantics::And | Semantics::Or => {
                let pins = self.numbered(k, "in", 1, card);
                let vals: Vec<Val> = pins
                    .iter()
                    .map(|p| self.input_req(k, p, neg, &mut extra))
                    .collect();
                let es: Vec<ExprId> = vals.iter().map(|v| v.e).collect();
                let e = if entry.semantics == Semantics::And {
                    self.and(&es)
                } else {
                    self.or(&es)
                };
                let refs: Vec<&Val> = vals.iter().collect();
                let v = Self::val(e, &refs);
                self.set_output(k, "out", v, neg);
            }
            Semantics::Not => {
                let i = self.input_req(k, "in", neg, &mut extra);
                let e = self.not(i.e);
                let v = Self::val(e, &[&i]);
                self.set_output(k, "out", v, neg);
            }
            Semantics::EdgeBox(edge) | Semantics::EdgeContact(edge) => {
                let contact = matches!(entry.semantics, Semantics::EdgeContact(_));
                let (input, guard, prods) = if contact {
                    let pw = self.power(k, &["pre", "in"], neg, &mut extra);
                    let o = self.input_req(k, "operand", neg, &mut extra);
                    // Which signal is edge-tested is UNVERIFIED (VB-3): the edge input depends
                    // on both; the memory update is a may-definition unless powered (G-07).
                    let input = self.opaque("edge-contact-signal", vec![pw.e, o.e]);
                    let guard = if self.is_true(pw.e) {
                        self.tru()
                    } else {
                        self.opaque("edge-memory-update", vec![pw.e])
                    };
                    (input, guard, vec![pw, o])
                } else {
                    let i = self.input_req(k, "in", neg, &mut extra);
                    let t = self.tru();
                    (i.e, t, vec![i])
                };
                let mem = self.bound_operands(k, "bit");
                let mem_op = mem.first().and_then(|m| self.operand(*m).map(|o| (*m, o)));
                let Some((
                    mk,
                    Operand {
                        loc: Some(mem_loc),
                        widen: mw,
                        ..
                    },
                )) = mem_op
                else {
                    self.unknown(k, node, Some(&entry));
                    return;
                };
                extra.push(mk);
                let mut w = coarse.clone();
                w.extend(mw);
                let refs: Vec<&Val> = prods.iter().collect();
                let i = self.emit(
                    k,
                    OpKind::Edge {
                        edge: *edge,
                        input,
                        mem: mem_loc,
                        out: None,
                    },
                    guard,
                    &refs,
                    &extra,
                    w,
                );
                let r = self.e(Expr::OpResult {
                    op: i,
                    pin: "out".to_owned(),
                });
                let mut v = Self::val(r, &refs);
                v.prod.insert(i);
                self.set_output(k, "out", v.clone(), neg);
                let t = self.const_val(true);
                self.write_targets(k, "out", &v, &t, neg, &BTreeSet::new(), false);
            }
            Semantics::EdgeFb {
                edge,
                input,
                output,
            } => {
                // R_TRIG/F_TRIG as a Part: memory is the instance (IR_SPEC §6.5); the stored
                // bit's member name is not used (whole-instance memory, conservative).
                let en = self.power(k, &["en"], neg, &mut extra);
                let i = self.input_req(k, input, neg, &mut extra);
                let (inst, mut w) = self.instance_loc(instance.as_ref(), &entry.id);
                w.extend(coarse.iter().cloned());
                let op = self.emit(
                    k,
                    OpKind::Edge {
                        edge: *edge,
                        input: i.e,
                        mem: inst,
                        out: None,
                    },
                    en.e,
                    &[&i, &en],
                    &extra,
                    w,
                );
                let r = self.e(Expr::OpResult {
                    op,
                    pin: output.clone(),
                });
                let mut v = Self::val(r, &[&i, &en]);
                v.prod.insert(op);
                self.set_output(k, output, v.clone(), neg);
                let t = self.const_val(true);
                self.write_targets(k, output, &v, &t, neg, &BTreeSet::new(), false);
                let eno = self.eno(&en, &[&i], *disabled_eno);
                self.set_output(k, "eno", eno, neg);
            }
            Semantics::FlipFlop {
                set,
                reset,
                dominance,
            } => {
                let s = self.input_req(k, set, neg, &mut extra);
                let r = self.input_req(k, reset, neg, &mut extra);
                let mem = self.bound_operands(k, "operand");
                let target = mem.first().and_then(|m| self.operand(*m).map(|o| (*m, o)));
                let Some((
                    mk,
                    Operand {
                        loc: Some(loc),
                        widen: mw,
                        ..
                    },
                )) = target
                else {
                    self.unknown(k, node, Some(&entry));
                    return;
                };
                extra.push(mk);
                let mut w = coarse.clone();
                w.extend(mw);
                let t = self.tru();
                let i = self.emit(
                    k,
                    OpKind::SetReset {
                        target: loc,
                        set: s.e,
                        reset: r.e,
                        dominance: *dominance,
                    },
                    t,
                    &[&s, &r],
                    &extra,
                    w,
                );
                let q = self.e(Expr::OpResult {
                    op: i,
                    pin: "q".to_owned(),
                });
                let mut v = Self::val(q, &[&s, &r]);
                v.prod.insert(i);
                self.set_output(k, "q", v.clone(), neg);
                let tv = self.const_val(true);
                self.write_targets(k, "q", &v, &tv, neg, &BTreeSet::new(), false);
            }
            Semantics::Compare(op) => {
                let pw = self.power(k, &["pre", "in"], neg, &mut extra);
                let a = self.input_req(k, "in1", neg, &mut extra);
                let b = self.input_req(k, "in2", neg, &mut extra);
                let c = self.e(Expr::Cmp {
                    op: *op,
                    lhs: a.e,
                    rhs: b.e,
                });
                let c = self.templated(c, template_values);
                let e = self.and(&[pw.e, c]);
                let v = Self::val(e, &[&pw, &a, &b]);
                self.set_output(k, "out", v, neg);
            }
            Semantics::Move | Semantics::Arith(_) | Semantics::PureBox(_) => {
                let en = self.power(k, &["en"], neg, &mut extra);
                let (value, ins, outs) = match &entry.semantics {
                    Semantics::Move => {
                        let i = self.input_req(k, "in", neg, &mut extra);
                        let mut outs = self.numbered(k, "out", 1, card);
                        if outs.is_empty() {
                            outs.push("out1".to_owned());
                        }
                        let e = self.templated(i.e, template_values);
                        (Self::val(e, &[&i]), vec![i], outs)
                    }
                    Semantics::Arith(kind) => {
                        let pins = self.numbered(k, "in", 1, card);
                        let vals: Vec<Val> = pins
                            .iter()
                            .map(|p| self.input_req(k, p, neg, &mut extra))
                            .collect();
                        let op = match kind {
                            ArithKind::Add => BinaryOp::Add,
                            ArithKind::Mul => BinaryOp::Mul,
                        };
                        let mut acc: Option<ExprId> = None;
                        for v in &vals {
                            acc = Some(match acc {
                                None => v.e,
                                Some(l) => self.e(Expr::Binary {
                                    op,
                                    lhs: l,
                                    rhs: v.e,
                                }),
                            });
                        }
                        let e = match acc {
                            Some(e) => e,
                            None => self.opaque("not-supplied:in1", Vec::new()),
                        };
                        let e = self.templated(e, template_values);
                        let refs: Vec<&Val> = vals.iter().collect();
                        (Self::val(e, &refs), vals.clone(), vec!["out".to_owned()])
                    }
                    Semantics::PureBox(f) => {
                        let i = self.input_req(k, "in", neg, &mut extra);
                        let e = self.e(Expr::PureCall {
                            catalogue_id: f.clone(),
                            args: vec![i.e],
                        });
                        let e = self.templated(e, template_values);
                        (Self::val(e, &[&i]), vec![i], vec!["out".to_owned()])
                    }
                    _ => return,
                };
                for p in &outs {
                    self.write_targets(k, p, &value, &en, neg, &coarse, false);
                    let g = self.gated(&en, &value);
                    self.set_output(k, p, g, neg);
                }
                let refs: Vec<&Val> = ins.iter().collect();
                let eno = self.eno(&en, &refs, *disabled_eno);
                let t = self.const_val(true);
                self.write_targets(k, "eno", &eno, &t, neg, &BTreeSet::new(), false);
                self.set_output(k, "eno", eno, neg);
            }
            Semantics::Decrement => {
                let en = self.power(k, &["en"], neg, &mut extra);
                let targets = self.bound_operands(k, "operand");
                let Some(t) = targets.first().copied() else {
                    self.unknown(k, node, Some(&entry));
                    return;
                };
                let Some(o) = self.operand(t) else { return };
                let value = self.opaque("Dec", vec![o.read]);
                let v = Val {
                    e: value,
                    prod: BTreeSet::new(),
                    src: BTreeSet::from([t]),
                    w: o.widen.clone(),
                };
                self.write_targets(k, "operand", &v, &en, neg, &coarse, true);
                let eno = self.eno(&en, &[&v], *disabled_eno);
                self.set_output(k, "eno", eno, neg);
            }
            Semantics::Jump => {
                let pw = self.power(k, &["in"], neg, &mut extra);
                let label = self.label_of(k, &mut extra);
                let Some(label) = label else {
                    self.unknown(k, node, Some(&entry));
                    return;
                };
                let t = self.tru();
                self.emit(
                    k,
                    OpKind::Jump {
                        cond: pw.e,
                        target: label,
                        negate: false,
                    },
                    t,
                    &[&pw],
                    &extra,
                    BTreeSet::new(),
                );
            }
            Semantics::JumpList => {
                let en = self.power(k, &["en"], neg, &mut extra);
                let index = self.input_req(k, "k", neg, &mut extra);
                let dests = self.numbered(k, "dest", 0, card);
                let mut targets = Vec::new();
                for d in &dests {
                    let ops = self.bound_operands(k, d);
                    let label = ops.first().and_then(|o| {
                        extra.push(*o);
                        self.operand(*o).and_then(|x| x.label)
                    });
                    targets.push(label.unwrap_or_default());
                }
                self.emit(
                    k,
                    OpKind::JumpList {
                        index: index.e,
                        targets,
                    },
                    en.e,
                    &[&en, &index],
                    &extra,
                    BTreeSet::new(),
                );
            }
            Semantics::Stateful { .. } | Semantics::GenericBox => {
                let generic = entry.semantics == Semantics::GenericBox;
                self.stateful(k, node, &entry, instance.as_ref(), generic, coarse);
            }
            Semantics::KnownNameUnverified => self.unknown(k, node, Some(&entry)),
        }
    }

    fn label_of(&mut self, k: NodeKey, extra: &mut Vec<NodeKey>) -> Option<String> {
        for p in self.pins_of(k) {
            for o in self.bound_operands(k, &p) {
                if let Some(l) = self.operand(o).and_then(|x| x.label) {
                    extra.push(o);
                    return Some(l);
                }
            }
        }
        None
    }

    /// The direction of pin `p` of node `k` (CR-2; `DESIGN_NOTES.md` G-04).
    fn dir(&self, k: NodeKey, p: &str, entry: Option<&CatalogEntry>) -> Dir {
        if let Some((role, _)) = entry.and_then(|e| e.pin(p)) {
            return role.into();
        }
        let key = (k, p.to_owned());
        let src = self.sources.get(&key);
        let drives = self.sinks.contains_key(&key);
        match (src, drives) {
            (Some(_), true) | (None, false) => Dir::Unknown,
            (None, true) => Dir::Out,
            // An operand bound to a pin is listed first in its wire whatever the pin's
            // direction (coil `operand` is written): topology cannot tell. Known names with
            // an unlisted pin list follow CR-2 (sink = input); unknown instructions and
            // listed entries meeting an unlisted pin read and write it.
            (Some(Src::Operand(_)), false) => match entry {
                Some(e) if !e.pin_list_observed => Dir::In,
                _ => Dir::Unknown,
            },
            (Some(_), false) => Dir::In,
        }
    }

    fn instance_loc(&mut self, a: Option<&Access>, id: &str) -> (Location, BTreeSet<Widening>) {
        match a {
            Some(a) => {
                let o = self.access(a, 0);
                match o.loc {
                    Some(l) => (l, o.widen),
                    None => (
                        Location::pseudo(PseudoKind::State, format!("instance:{id}")),
                        BTreeSet::from([Widening::Other("missing-instance".to_owned())]),
                    ),
                }
            }
            None => (
                Location::pseudo(PseudoKind::State, format!("instance:{id}")),
                BTreeSet::from([Widening::Other("missing-instance".to_owned())]),
            ),
        }
    }

    /// Timers, counters, edge FBs and F-system instructions: one *Stateful* op (CR-1).
    #[allow(clippy::too_many_lines)] // pin binding then result wiring
    fn stateful(
        &mut self,
        k: NodeKey,
        node: &Node,
        entry: &CatalogEntry,
        instance: Option<&Access>,
        generic: bool,
        coarse: BTreeSet<Widening>,
    ) {
        let Node::Instr {
            version,
            template_values,
            negated_pins: neg,
            disabled_eno,
            ..
        } = node
        else {
            return;
        };
        let mut extra = Vec::new();
        let mut widen = coarse;
        let en = self.power(k, &["en"], neg, &mut extra);
        let mut in_bind = BTreeMap::new();
        let mut out_bind = BTreeMap::new();
        let mut ins: Vec<Val> = Vec::new();
        let mut out_pins = Vec::new();
        for p in self.pins_of(k) {
            if p == "en" || p == "eno" {
                continue;
            }
            let d = self.dir(k, &p, Some(entry));
            if matches!(
                d,
                Dir::In | Dir::Power | Dir::InOut | Dir::Unknown | Dir::Label
            ) {
                match self.input(k, &p, neg) {
                    Some((v, e)) => {
                        extra.extend(e);
                        in_bind.insert(p.clone(), PinIn::Expr(v.e));
                        ins.push(v);
                    }
                    None => {
                        in_bind.insert(p.clone(), PinIn::NotSupplied);
                    }
                }
            }
            if matches!(d, Dir::Out | Dir::InOut | Dir::Unknown) {
                if d == Dir::Unknown {
                    widen.insert(Widening::DirectionUnknownPin);
                }
                out_pins.push(p.clone());
            }
        }
        for (name, value) in template_values {
            let c = self.e(Expr::Const(Literal::raw(value.clone(), None)));
            in_bind.insert(format!("$tpl:{name}"), PinIn::Expr(c));
        }
        let mut first_targets = BTreeMap::new();
        for p in &out_pins {
            let targets = self.bound_operands(k, p);
            let mut bound = PinOut::NotSupplied;
            for t in &targets {
                if let Some(o) = self.operand(*t)
                    && let Some(l) = o.loc
                {
                    widen.extend(o.widen);
                    bound = PinOut::Loc(l);
                    extra.push(*t);
                    first_targets.insert(p.clone(), *t);
                    break;
                }
            }
            if neg.contains(p) && matches!(bound, PinOut::Loc(_)) {
                widen.insert(Widening::Other("negated-output-pin".to_owned()));
            }
            out_bind.insert(p.clone(), bound);
        }
        let (inst, iw) = self.instance_loc(instance, &entry.id);
        widen.extend(iw);
        let mut refs: Vec<&Val> = ins.iter().collect();
        refs.push(&en);
        let i = if generic {
            // Known name, semantics UNVERIFIED: each output := opaque(all inputs) when `en`.
            let inputs: Vec<ExprId> = ins.iter().map(|v| v.e).collect();
            let value = self.opaque(&entry.id, inputs);
            let v = Self::val(value, &refs);
            let mut last = None;
            for p in &out_pins {
                let ops = self.write_targets(k, p, &v, &en, neg, &widen, false);
                last = ops.last().copied().or(last);
                let g = self.gated(&en, &v);
                self.set_output(k, p, g, neg);
            }
            let eno = self.eno(&en, &refs, *disabled_eno);
            self.set_output(k, "eno", eno, neg);
            let _ = last;
            return;
        } else {
            let version = match version {
                Some(v) => Fact::exported(v.clone()),
                None => Fact::unknown("not-in-export"),
            };
            self.emit(
                k,
                OpKind::Stateful {
                    catalogue_id: entry.id.clone(),
                    version,
                    instance: inst,
                    in_bind,
                    out_bind,
                },
                en.e,
                &refs,
                &extra,
                widen,
            )
        };
        for p in &out_pins {
            let r = self.e(Expr::OpResult {
                op: i,
                pin: p.clone(),
            });
            let mut v = Self::val(r, &refs);
            v.prod.insert(i);
            // Further operands on the same output wire (fan-out) get a copy.
            let first = first_targets.get(p).copied();
            let rest: Vec<NodeKey> = self
                .bound_operands(k, p)
                .into_iter()
                .filter(|t| Some(*t) != first)
                .collect();
            for t in rest {
                self.copy_to(k, t, &v);
            }
            self.set_output(k, p, v, neg);
        }
        let r = self.e(Expr::OpResult {
            op: i,
            pin: "eno".to_owned(),
        });
        let eno = if *disabled_eno {
            en.clone()
        } else {
            let mut v = Self::val(r, &refs);
            v.prod.insert(i);
            v
        };
        let t = self.const_val(true);
        self.write_targets(k, "eno", &eno, &t, neg, &BTreeSet::new(), false);
        self.set_output(k, "eno", eno, neg);
    }

    fn copy_to(&mut self, k: NodeKey, t: NodeKey, v: &Val) {
        let Some(o) = self.operand(t) else { return };
        let Some(loc) = o.loc else { return };
        let g = match o.addr {
            Some(a) => a,
            None => self.tru(),
        };
        self.emit(
            k,
            OpKind::Assign {
                target: loc,
                value: v.e,
            },
            g,
            &[v],
            &[t],
            o.widen,
        );
    }

    /// Unknown instruction (IR-36, CR-3) or `known-name-unverified`: one opaque op whose
    /// outputs depend on all inputs plus fresh state; never identity or no-op.
    #[allow(clippy::too_many_lines)] // pin classification then result wiring
    fn unknown(&mut self, k: NodeKey, node: &Node, entry: Option<&CatalogEntry>) {
        let Node::Instr {
            vendor_name,
            version,
            template_values,
            negated_pins: neg,
            instance,
            disabled_eno,
            ..
        } = node
        else {
            return;
        };
        let mut extra = Vec::new();
        let mut reads = BTreeSet::new();
        let mut writes = BTreeSet::new();
        let mut widen = BTreeSet::new();
        widen.insert(match entry {
            Some(_) => Widening::Other("unverified-semantics".to_owned()),
            None => Widening::Other("unknown-instruction".to_owned()),
        });
        let mut ins = Vec::new();
        let mut out_pins = Vec::new();
        for p in self.pins_of(k) {
            let d = self.dir(k, &p, entry);
            let src = self.sources.get(&(k, p.clone())).cloned();
            if matches!(
                d,
                Dir::In | Dir::Power | Dir::InOut | Dir::Unknown | Dir::Label
            ) {
                if let Some((v, e)) = self.input(k, &p, neg) {
                    extra.extend(e);
                    ins.push(v);
                }
                if let Some(Src::Operand(o)) = src
                    && let Some(op) = self.operand(o)
                {
                    widen.extend(op.widen.iter().cloned());
                    if let Some(l) = op.loc {
                        reads.insert(l);
                    }
                }
            }
            if matches!(d, Dir::Out | Dir::InOut | Dir::Unknown) {
                if d == Dir::Unknown {
                    widen.insert(Widening::DirectionUnknownPin);
                }
                out_pins.push(p.clone());
                for t in self.bound_operands(k, &p) {
                    if let Some(op) = self.operand(t) {
                        widen.extend(op.widen.iter().cloned());
                        if let Some(l) = op.loc {
                            writes.insert(l);
                            extra.push(t);
                        }
                    }
                }
            }
        }
        if let Some(a) = instance {
            let o = self.access(a, 0);
            widen.extend(o.widen);
            if let Some(l) = o.loc {
                reads.insert(l.clone());
                writes.insert(l);
            }
        }
        // Everything that identifies the instruction is in the state key, so a change of
        // name, version, template or negation changes the op hash.
        let ident = format!(
            "{vendor_name}|{version:?}|{template_values:?}|{neg:?}|{disabled_eno}|{:?}",
            self.pins_of(k)
        );
        let hex = sha256(ident.as_bytes()).to_hex();
        let state = Location::pseudo(
            PseudoKind::State,
            format!("instr:{vendor_name}:{}", hex.get(..16).unwrap_or(&hex)),
        );
        let inputs: Vec<ExprId> = ins.iter().map(|v| v.e).collect();
        let guard = if inputs.is_empty() {
            self.tru()
        } else {
            self.opaque("instruction-inputs", inputs)
        };
        let refs: Vec<&Val> = ins.iter().collect();
        let i = self.emit(
            k,
            OpKind::Opaque {
                reason: OpaqueReason::UnknownInstruction,
                reads,
                writes,
                state,
                content_status: ContentStatus::Visible,
            },
            guard,
            &refs,
            &extra,
            widen,
        );
        self.diag(
            "graph.unknown-instruction",
            Severity::Warning,
            format!(
                "instruction '{vendor_name}' is not in the catalogue; modelled as opaque (every output depends on every input)"
            ),
            k,
        );
        for p in out_pins.iter().chain(std::iter::once(&"eno".to_owned())) {
            let r = self.e(Expr::OpResult {
                op: i,
                pin: p.clone(),
            });
            let mut v = Self::val(r, &refs);
            v.prod.insert(i);
            self.set_output(k, p, v, neg);
        }
    }

    // ------------------------------------------------------------------ calls

    /// A user block call (`Call` node): one *Call* op (IR-19, IR-20).
    #[allow(clippy::too_many_lines)] // binding rules per section
    fn call(&mut self, k: NodeKey, node: &Node) {
        let Node::Call {
            callee_name,
            block_type,
            instance,
            params,
            ..
        } = node
        else {
            return;
        };
        let neg = BTreeSet::new();
        let mut extra = Vec::new();
        let mut widen = BTreeSet::new();
        let callee = match self.inp.globals.blocks.lookup(callee_name).found() {
            Some(s) if matches!(s.kind, GlobalKind::Block { .. }) => Callee::Unit(s.sik.clone()),
            _ => {
                widen.insert(Widening::UnresolvedSymbol);
                Callee::Unresolved(callee_name.clone())
            }
        };
        let inst = match instance {
            Some(a) => {
                let o = self.access(a, 0);
                widen.extend(o.widen);
                o.loc
            }
            None => None,
        };
        let en = self.power(k, &["en"], &neg, &mut extra);
        let section: BTreeMap<&str, &str> = params
            .iter()
            .map(|p| (p.name.as_str(), p.section.as_str()))
            .collect();
        let mut in_bind = BTreeMap::new();
        let mut inout_bind = BTreeMap::new();
        let mut out_bind = BTreeMap::new();
        let mut ins = Vec::new();
        let mut out_pins = Vec::new();
        let mut first_targets = BTreeMap::new();
        let mut names: BTreeSet<String> = self.pins_of(k);
        names.extend(params.iter().map(|p| p.name.clone()));
        for p in names {
            if p == "en" || p == "eno" {
                continue;
            }
            let dir = match section.get(p.as_str()) {
                Some(&"Input") => Dir::In,
                Some(&"Output" | &"Return") => Dir::Out,
                Some(&"InOut") => Dir::InOut,
                _ => {
                    let d = self.dir(k, &p, None);
                    if d == Dir::Unknown {
                        widen.insert(Widening::DirectionUnknownPin);
                    }
                    d
                }
            };
            match dir {
                Dir::In | Dir::Power | Dir::Label => match self.input(k, &p, &neg) {
                    Some((v, e)) => {
                        extra.extend(e);
                        in_bind.insert(p.clone(), PinIn::Expr(v.e));
                        ins.push(v);
                    }
                    None => {
                        in_bind.insert(p.clone(), PinIn::NotSupplied);
                    }
                },
                Dir::Out => {
                    let mut bound = PinOut::NotSupplied;
                    for t in self.bound_operands(k, &p) {
                        if let Some(o) = self.operand(t)
                            && let Some(l) = o.loc
                        {
                            widen.extend(o.widen);
                            bound = PinOut::Loc(l);
                            extra.push(t);
                            first_targets.insert(p.clone(), t);
                            break;
                        }
                    }
                    out_bind.insert(p.clone(), bound);
                    out_pins.push(p.clone());
                }
                Dir::InOut | Dir::Unknown => {
                    // In/out actuals are locations: read and may-written (IR-19).
                    let src = self.sources.get(&(k, p.clone())).cloned();
                    match src {
                        Some(Src::Operand(o)) => {
                            let op = self.operand(o);
                            match op.and_then(|x| x.loc.clone().map(|l| (l, x))) {
                                Some((l, x)) => {
                                    widen.extend(x.widen);
                                    extra.push(o);
                                    inout_bind.insert(p.clone(), PinOut::Loc(l));
                                    ins.push(Val {
                                        e: x.read,
                                        prod: BTreeSet::new(),
                                        src: BTreeSet::from([o]),
                                        w: BTreeSet::new(),
                                    });
                                }
                                None => {
                                    if let Some((v, e)) = self.input(k, &p, &neg) {
                                        extra.extend(e);
                                        in_bind.insert(p.clone(), PinIn::Expr(v.e));
                                        ins.push(v);
                                    }
                                }
                            }
                        }
                        Some(_) => {
                            // A wired value, not a location: an input whose write-back has no
                            // target (recorded as an input; `DESIGN_NOTES.md` G-10).
                            if let Some((v, e)) = self.input(k, &p, &neg) {
                                extra.extend(e);
                                in_bind.insert(p.clone(), PinIn::Expr(v.e));
                                ins.push(v);
                            }
                            widen.insert(Widening::Other("inout-without-location".to_owned()));
                        }
                        None => {
                            inout_bind.insert(p.clone(), PinOut::NotSupplied);
                        }
                    }
                    if self.sinks.contains_key(&(k, p.clone())) {
                        out_pins.push(p.clone());
                    }
                }
            }
        }
        let _ = block_type;
        let mut refs: Vec<&Val> = ins.iter().collect();
        refs.push(&en);
        // The guard is TRUE: EN is a field of the call (IR-20).
        let t = self.tru();
        let i = self.emit(
            k,
            OpKind::Call {
                callee,
                instance: inst,
                in_bind,
                inout_bind,
                out_bind,
                en: en.e,
            },
            t,
            &refs,
            &extra,
            widen,
        );
        for p in &out_pins {
            let r = self.e(Expr::OpResult {
                op: i,
                pin: p.clone(),
            });
            let mut v = Self::val(r, &refs);
            v.prod.insert(i);
            let first = first_targets.get(p).copied();
            let rest: Vec<NodeKey> = self
                .bound_operands(k, p)
                .into_iter()
                .filter(|t| Some(*t) != first)
                .collect();
            for t in rest {
                if self.sources.get(&(k, p.clone())) != Some(&Src::Operand(t)) {
                    self.copy_to(k, t, &v);
                }
            }
            self.set_output(k, p, v, &neg);
        }
        let r = self.e(Expr::OpResult {
            op: i,
            pin: "eno".to_owned(),
        });
        let mut eno = Self::val(r, &refs);
        eno.prod.insert(i);
        let t = self.const_val(true);
        self.write_targets(k, "eno", &eno, &t, &neg, &BTreeSet::new(), false);
        self.set_output(k, "eno", eno, &neg);
    }
}

fn access_text_path(a: &Access) -> String {
    let mut s = String::new();
    for (i, seg) in a.path.iter().enumerate() {
        match seg {
            AccessSeg::Field(n) => {
                if i > 0 {
                    s.push('.');
                }
                s.push_str(n);
            }
            AccessSeg::Index(_) => s.push_str("[*]"),
        }
    }
    s
}
