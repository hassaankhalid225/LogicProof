//! Canonical forms of ops, networks, units and projects, and their semantic hashes
//! (`IR_SPEC.md` §11, IR-33).
//!
//! | Hash | Input (semantic form) |
//! |---|---|
//! | `op` | one op: kind fields, guard, widening; locations by SIK/local name; expressions as trees |
//! | `network.sem` | op hashes (a sorted multiset for graph networks, a list otherwise), the order relation over op hashes, labels, language, content kind |
//! | `network.pres` | the presentation form of the network |
//! | `unit.sem` | kind, semantic attributes, interface, `network.sem` list (or opaque body), language, safety, protection, number |
//! | `project.sem` | per device: (SIK → `unit.sem`) plus tags, tasks, runtime groups and device facts |
//!
//! The `snapshot` hash is in [`snapshot_id`](crate::snapshot_id).

use std::collections::BTreeSet;

use lp_canon::{HashKind, Object, Sha256Digest, Value, hash_value, to_canonical_bytes};

use crate::body::{Access, AccessSeg, Endpoint, Wire};
use crate::body::{Body, GraphL2, Network, NetworkContent, Node, NodeKey, OpaqueBody, TextL2};
use crate::canon::{
    Form, ToCanonical, diagnostics, fact, map, multiset, num, obj, provenance, set, str_set,
    string_map,
};
use crate::error::IrError;
use crate::expr::{Expr, ExprId};
use crate::op::{Callee, NetworkOps, Op, OpKind, OpOrder, PinIn, PinOut};
use crate::project::{Device, Project, RuntimeGroup, Task};
use crate::snapshot::Snapshot;
use crate::unit::Unit;
use crate::version::ToolVersions;

#[derive(Clone, Copy)]
enum OpState {
    Unvisited,
    InProgress,
    Done(Sha256Digest),
}

/// Serialisation context for one network's L3: caches expression values per form and op
/// hashes, and detects `OpResult` cycles.
struct NetCtx<'a> {
    net: &'a NetworkOps,
    sem_exprs: Vec<Option<Value>>,
    pres_exprs: Vec<Option<Value>>,
    ops: Vec<OpState>,
}

fn not_supplied() -> Value {
    obj([("k", "not-supplied".into())]).into()
}

impl<'a> NetCtx<'a> {
    fn new(net: &'a NetworkOps) -> Self {
        Self {
            net,
            sem_exprs: vec![None; net.exprs.len()],
            pres_exprs: vec![None; net.exprs.len()],
            ops: vec![OpState::Unvisited; net.ops.len()],
        }
    }

    fn expr(&mut self, id: ExprId, form: Form) -> Result<Value, IrError> {
        let len = self.net.exprs.len();
        let dangling = IrError::DanglingExpr { id: id.0, len };
        let idx = usize::try_from(id.0).map_err(|_| dangling.clone())?;
        let cache = match form {
            Form::Semantic => &self.sem_exprs,
            Form::Presentation => &self.pres_exprs,
        };
        if let Some(Some(v)) = cache.get(idx) {
            return Ok(v.clone());
        }
        let net = self.net;
        let expr = net.exprs.get(id).ok_or(dangling)?;
        let value = self.expr_uncached(expr, form)?;
        let cache = match form {
            Form::Semantic => &mut self.sem_exprs,
            Form::Presentation => &mut self.pres_exprs,
        };
        if let Some(slot) = cache.get_mut(idx) {
            *slot = Some(value.clone());
        }
        Ok(value)
    }

    fn exprs(&mut self, ids: &[ExprId], form: Form) -> Result<Vec<Value>, IrError> {
        ids.iter().map(|id| self.expr(*id, form)).collect()
    }

    fn expr_uncached(&mut self, expr: &Expr, form: Form) -> Result<Value, IrError> {
        Ok(match expr {
            Expr::Const(lit) => obj([("k", "const".into()), ("lit", lit.to_canonical(form))]),
            Expr::Read(loc) => obj([("k", "read".into()), ("loc", loc.to_canonical(form))]),
            Expr::Unary { op, arg } => obj([
                ("k", "unary".into()),
                ("op", op.as_str().into()),
                ("arg", self.expr(*arg, form)?),
            ]),
            Expr::Binary { op, lhs, rhs } => obj([
                ("k", "binary".into()),
                ("op", op.as_str().into()),
                ("l", self.expr(*lhs, form)?),
                ("r", self.expr(*rhs, form)?),
            ]),
            Expr::Nary { op, args } => obj([
                ("k", "nary".into()),
                ("op", op.as_str().into()),
                ("args", multiset(self.exprs(args, form)?)),
            ]),
            Expr::Ite { cond, then, els } => obj([
                ("k", "ite".into()),
                ("c", self.expr(*cond, form)?),
                ("t", self.expr(*then, form)?),
                ("e", self.expr(*els, form)?),
            ]),
            Expr::Cmp { op, lhs, rhs } => obj([
                ("k", "cmp".into()),
                ("op", op.as_str().into()),
                ("l", self.expr(*lhs, form)?),
                ("r", self.expr(*rhs, form)?),
            ]),
            Expr::PureCall { catalogue_id, args } => obj([
                ("k", "call".into()),
                ("id", catalogue_id.as_str().into()),
                ("args", Value::Array(self.exprs(args, form)?)),
            ]),
            Expr::Opaque { reason, inputs } => obj([
                ("k", "opaque".into()),
                ("reason", reason.as_str().into()),
                ("inputs", set(self.exprs(inputs, form)?)),
            ]),
            Expr::OpResult { op, pin } => {
                let target = usize::try_from(*op).map_err(|_| IrError::DanglingOpRef {
                    target: *op,
                    len: self.net.ops.len(),
                })?;
                let hash = self.op_hash(target, Some(*op))?;
                obj([
                    ("k", "result".into()),
                    ("op", hash.to_hex().into()),
                    ("pin", pin.as_str().into()),
                ])
            }
        }
        .into())
    }

    /// The `op` hash of op `i` (always over the semantic form).
    fn op_hash(&mut self, i: usize, raw: Option<u32>) -> Result<Sha256Digest, IrError> {
        let len = self.net.ops.len();
        match self.ops.get(i) {
            None => {
                return Err(IrError::DanglingOpRef {
                    target: raw.unwrap_or(u32::MAX),
                    len,
                });
            }
            Some(OpState::Done(h)) => return Ok(*h),
            Some(OpState::InProgress) => return Err(IrError::OpRefCycle(i)),
            Some(OpState::Unvisited) => {}
        }
        self.ops[i] = OpState::InProgress;
        let net = self.net;
        let v = self.op_value(&net.ops[i], Form::Semantic)?;
        let h = hash_value(HashKind::Op, &v);
        self.ops[i] = OpState::Done(h);
        Ok(h)
    }

    fn pins_in(
        &mut self,
        pins: &std::collections::BTreeMap<String, PinIn>,
        form: Form,
    ) -> Result<Value, IrError> {
        let mut o = Object::new();
        for (name, pin) in pins {
            let v = match pin {
                PinIn::Expr(e) => self.expr(*e, form)?,
                PinIn::NotSupplied => not_supplied(),
            };
            o.insert(name.clone(), v);
        }
        Ok(o.into())
    }

    fn op_value(&mut self, op: &Op, form: Form) -> Result<Value, IrError> {
        let mut o = self.op_kind_value(&op.kind, form)?;
        o.insert("k", op.kind.name());
        o.insert("guard", self.expr(op.guard, form)?);
        o.insert(
            "widening",
            str_set(op.widening.iter().map(crate::op::Widening::as_str)),
        );
        if form == Form::Presentation {
            if let Some(d) = op.doc_order {
                o.insert("doc_order", num(d));
            }
            o.insert("provenance", provenance(&op.provenance));
        }
        Ok(o.into())
    }

    fn op_kind_value(&mut self, kind: &OpKind, form: Form) -> Result<Object, IrError> {
        let loc = |l: &crate::location::Location| l.to_canonical(form);
        Ok(match kind {
            OpKind::Assign { target, value } => {
                obj([("target", loc(target)), ("value", self.expr(*value, form)?)])
            }
            OpKind::SetReset {
                target,
                set: s,
                reset,
                dominance,
            } => obj([
                ("target", loc(target)),
                ("set", self.expr(*s, form)?),
                ("reset", self.expr(*reset, form)?),
                ("dominance", dominance_str(*dominance).into()),
            ]),
            OpKind::Edge {
                edge,
                input,
                mem,
                out,
            } => {
                let mut o = obj([
                    ("edge", edge_str(*edge).into()),
                    ("input", self.expr(*input, form)?),
                    ("mem", loc(mem)),
                ]);
                if let Some(out) = out {
                    o.insert("out", loc(out));
                }
                o
            }
            OpKind::Stateful {
                catalogue_id,
                version,
                instance,
                in_bind,
                out_bind,
            } => obj([
                ("id", catalogue_id.as_str().into()),
                ("version", fact(version, form, |v| v.as_str().into())),
                ("instance", loc(instance)),
                ("in", self.pins_in(in_bind, form)?),
                ("out", pins_out(out_bind, form)),
            ]),
            OpKind::Call {
                callee,
                instance,
                in_bind,
                inout_bind,
                out_bind,
                en,
            } => {
                let mut o = obj([
                    ("callee", callee_value(callee)),
                    ("in", self.pins_in(in_bind, form)?),
                    ("inout", pins_out(inout_bind, form)),
                    ("out", pins_out(out_bind, form)),
                    ("en", self.expr(*en, form)?),
                ]);
                if let Some(i) = instance {
                    o.insert("instance", loc(i));
                }
                o
            }
            OpKind::Jump {
                cond,
                target,
                negate,
            } => obj([
                ("cond", self.expr(*cond, form)?),
                ("target", target.as_str().into()),
                ("negate", (*negate).into()),
            ]),
            OpKind::JumpList { index, targets } => obj([
                ("index", self.expr(*index, form)?),
                (
                    "targets",
                    Value::Array(targets.iter().map(|t| t.as_str().into()).collect()),
                ),
            ]),
            OpKind::Return { cond } => obj([("cond", self.expr(*cond, form)?)]),
            OpKind::ZoneBegin { zone, cond } | OpKind::ZoneEnd { zone, cond } => obj([
                ("zone", zone_str(*zone).into()),
                ("cond", self.expr(*cond, form)?),
            ]),
            OpKind::Label { name } => obj([("name", name.as_str().into())]),
            OpKind::Opaque { .. } => opaque_op_value(kind, form),
        })
    }
}

fn opaque_op_value(kind: &OpKind, form: Form) -> Object {
    let OpKind::Opaque {
        reason,
        reads,
        writes,
        state,
        content_status,
    } = kind
    else {
        return Object::new();
    };
    let loc = |l: &crate::location::Location| l.to_canonical(form);
    obj([
        ("reason", reason.as_str().into()),
        ("reads", set(reads.iter().map(loc))),
        ("writes", set(writes.iter().map(loc))),
        ("state", loc(state)),
        ("content", content_status.as_str().into()),
    ])
}

fn callee_value(callee: &Callee) -> Value {
    match callee {
        Callee::Unit(sik) => obj([("k", "unit".into()), ("sik", sik.as_str().into())]),
        Callee::Unresolved(name) => {
            obj([("k", "unresolved".into()), ("name", name.as_str().into())])
        }
    }
    .into()
}

fn dominance_str(d: crate::op::Dominance) -> &'static str {
    match d {
        crate::op::Dominance::Set => "set",
        crate::op::Dominance::Reset => "reset",
        crate::op::Dominance::Unknown => "unknown",
    }
}

fn edge_str(e: crate::op::EdgeKind) -> &'static str {
    match e {
        crate::op::EdgeKind::Rising => "rising",
        crate::op::EdgeKind::Falling => "falling",
    }
}

fn zone_str(z: crate::op::ZoneKind) -> &'static str {
    match z {
        crate::op::ZoneKind::Mcr => "mcr",
        crate::op::ZoneKind::AfiLike => "afi-like",
        crate::op::ZoneKind::Tnd => "tnd",
    }
}

fn pins_out(pins: &std::collections::BTreeMap<String, PinOut>, form: Form) -> Value {
    map(pins, |p| match p {
        PinOut::Loc(l) => l.to_canonical(form),
        PinOut::NotSupplied => not_supplied(),
    })
}

/// Transitive reduction of a partial order over `n` ops (unique for a DAG), so equal orders
/// given as reduced or closed relations hash the same (`DESIGN_NOTES.md` D-09).
fn transitive_reduction(
    n: usize,
    before: &BTreeSet<(u32, u32)>,
) -> Result<Vec<(usize, usize)>, IrError> {
    let index = |i: u32| {
        usize::try_from(i)
            .ok()
            .filter(|&u| u < n)
            .ok_or(IrError::OrderIndex { index: i, len: n })
    };
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in before {
        let (a, b) = (index(a)?, index(b)?);
        succ[a].push(b);
    }
    // reach[a] = set of ops reachable from a by one or more steps.
    let mut reach: Vec<BTreeSet<usize>> = vec![BTreeSet::new(); n];
    for start in 0..n {
        let mut stack: Vec<usize> = succ[start].clone();
        while let Some(x) = stack.pop() {
            if reach[start].insert(x) {
                stack.extend(succ[x].iter().copied());
            }
        }
        if reach[start].contains(&start) {
            return Err(IrError::OrderCycle);
        }
    }
    let mut edges = Vec::new();
    for a in 0..n {
        for &b in &reach[a] {
            let implied = reach[a].iter().any(|&c| c != b && reach[c].contains(&b));
            if !implied {
                edges.push((a, b));
            }
        }
    }
    Ok(edges)
}

fn content_sem(content: &NetworkContent) -> Value {
    match content {
        NetworkContent::Empty => obj([("k", "empty".into())]),
        NetworkContent::Graph(_) => obj([("k", "graph".into())]),
        NetworkContent::Text(_) => obj([("k", "text".into())]),
        NetworkContent::Opaque { reason } => {
            obj([("k", "opaque".into()), ("reason", reason.as_str().into())])
        }
    }
    .into()
}

fn node_key(k: NodeKey) -> Value {
    match k {
        NodeKey::Uid(u) => format!("u{u}").into(),
        NodeKey::Element { rung, index } => format!("r{rung}.{index}").into(),
    }
}

fn access_value(a: &Access) -> Value {
    let path = a
        .path
        .iter()
        .map(|s| match s {
            AccessSeg::Field(n) => obj([("k", "field".into()), ("name", n.as_str().into())]).into(),
            AccessSeg::Index(ix) => obj([
                ("k", "index".into()),
                ("idx", Value::Array(ix.iter().map(access_value).collect())),
            ])
            .into(),
        })
        .collect();
    let mut o = obj([
        ("scope", a.scope.as_str().into()),
        ("path", Value::Array(path)),
    ]);
    if let Some(c) = &a.constant {
        o.insert("constant", c.to_canonical(Form::Presentation));
    }
    o.into()
}

fn opt_access(o: &mut Object, a: Option<&Access>) {
    if let Some(a) = a {
        o.insert("instance", access_value(a));
    }
}

fn node_value(n: &Node) -> Value {
    match n {
        Node::Operand { key, access } => obj([
            ("k", "operand".into()),
            ("key", node_key(*key)),
            ("access", access_value(access)),
        ]),
        Node::Instr {
            key,
            vendor_name,
            version,
            template_values,
            negated_pins,
            instance,
            disabled_eno,
            automatic_typed,
        } => {
            let mut o = obj([
                ("k", "instr".into()),
                ("key", node_key(*key)),
                ("name", vendor_name.as_str().into()),
                ("templates", string_map(template_values)),
                ("negated", str_set(negated_pins.iter().map(String::as_str))),
                ("disabled_eno", (*disabled_eno).into()),
                (
                    "automatic_typed",
                    str_set(automatic_typed.iter().map(String::as_str)),
                ),
            ]);
            if let Some(v) = version {
                o.insert("version", v.as_str());
            }
            opt_access(&mut o, instance.as_ref());
            o
        }
        Node::Call {
            key,
            callee_name,
            block_type,
            instance,
            params,
        } => {
            let mut o = obj([
                ("k", "call".into()),
                ("key", node_key(*key)),
                ("callee", callee_name.as_str().into()),
                ("block_type", block_type.as_str().into()),
                (
                    "params",
                    Value::Array(
                        params
                            .iter()
                            .map(|p| {
                                obj([
                                    ("name", p.name.as_str().into()),
                                    ("section", p.section.as_str().into()),
                                    ("type", p.ty.as_str().into()),
                                ])
                                .into()
                            })
                            .collect(),
                    ),
                ),
            ]);
            opt_access(&mut o, instance.as_ref());
            o
        }
        Node::Rail { key } => obj([("k", "rail".into()), ("key", node_key(*key))]),
        Node::Label { key, name } => obj([
            ("k", "label".into()),
            ("key", node_key(*key)),
            ("name", name.as_str().into()),
        ]),
    }
    .into()
}

fn endpoint_value(e: &Endpoint) -> Value {
    match e {
        Endpoint::Powerrail => obj([("k", "powerrail".into())]),
        Endpoint::IdentCon(n) => obj([("k", "ident".into()), ("node", node_key(*n))]),
        Endpoint::NameCon { node, pin } => obj([
            ("k", "name".into()),
            ("node", node_key(*node)),
            ("pin", pin.as_str().into()),
        ]),
        Endpoint::OpenCon(n) => obj([("k", "open".into()), ("node", node_key(*n))]),
    }
    .into()
}

/// Wires sorted by (driver, sorted sinks) (IR-29); the wire key does not affect the order.
fn wires_value(wires: &[Wire]) -> Value {
    let mut keyed: Vec<(Vec<u8>, Value)> = wires
        .iter()
        .map(|w| {
            let shape = obj([
                ("driver", endpoint_value(&w.driver)),
                ("sinks", multiset(w.sinks.iter().map(endpoint_value))),
            ]);
            let sort_key = to_canonical_bytes(&shape.clone().into());
            let mut full = shape;
            if let Some(k) = w.key {
                full.insert("key", node_key(k));
            }
            (sort_key, full.into())
        })
        .collect();
    keyed.sort_by(|a, b| a.0.cmp(&b.0));
    Value::Array(keyed.into_iter().map(|(_, v)| v).collect())
}

fn graph_value(g: &GraphL2) -> Value {
    obj([
        ("k", "graph".into()),
        (
            "nodes",
            Value::Array(g.nodes.iter().map(node_value).collect()),
        ),
        ("wires", wires_value(&g.wires)),
    ])
    .into()
}

fn text_value(t: &TextL2) -> Value {
    obj([
        ("k", "text".into()),
        ("text", t.text.as_str().into()),
        (
            "tokens",
            Value::Array(
                t.tokens
                    .iter()
                    .map(|s| Value::Array(vec![num(s.start), num(s.end), node_key(s.key)]))
                    .collect(),
            ),
        ),
    ])
    .into()
}

fn content_pres(content: &NetworkContent) -> Value {
    match content {
        NetworkContent::Graph(g) => graph_value(g),
        NetworkContent::Text(t) => text_value(t),
        NetworkContent::Empty | NetworkContent::Opaque { .. } => content_sem(content),
    }
}

fn index_list(ix: &[u32]) -> Value {
    Value::Array(ix.iter().map(|i| num(*i)).collect())
}

fn check_cfg(ops_len: usize, entry: u32, blocks: &[crate::op::CfgBlock]) -> Result<(), IrError> {
    let in_range = |i: u32, len: usize| usize::try_from(i).is_ok_and(|u| u < len);
    let blocks_len = blocks.len();
    if !blocks.is_empty() && !in_range(entry, blocks_len) {
        return Err(IrError::CfgIndex {
            what: "block",
            index: entry,
            len: blocks_len,
        });
    }
    for b in blocks {
        if let Some(&i) = b.ops.iter().find(|&&i| !in_range(i, ops_len)) {
            return Err(IrError::CfgIndex {
                what: "op",
                index: i,
                len: ops_len,
            });
        }
        if let Some(&i) = b.succs.iter().find(|&&i| !in_range(i, blocks_len)) {
            return Err(IrError::CfgIndex {
                what: "block",
                index: i,
                len: blocks_len,
            });
        }
    }
    Ok(())
}

fn cfg_value(entry: u32, blocks: &[crate::op::CfgBlock]) -> Value {
    obj([
        ("k", "cfg".into()),
        ("entry", num(entry)),
        (
            "blocks",
            Value::Array(
                blocks
                    .iter()
                    .map(|b| {
                        let succs: BTreeSet<u32> = b.succs.iter().copied().collect();
                        obj([
                            ("ops", index_list(&b.ops)),
                            ("succ", Value::Array(succs.into_iter().map(num).collect())),
                        ])
                        .into()
                    })
                    .collect(),
            ),
        ),
    ])
    .into()
}

impl NetworkOps {
    /// The `op` hash of every op, index-aligned with [`NetworkOps::ops`].
    ///
    /// # Errors
    /// [`IrError::DanglingExpr`], [`IrError::DanglingOpRef`] or [`IrError::OpRefCycle`].
    pub fn op_hashes(&self) -> Result<Vec<Sha256Digest>, IrError> {
        let mut ctx = NetCtx::new(self);
        (0..self.ops.len()).map(|i| ctx.op_hash(i, None)).collect()
    }

    /// The semantic form of op `index` (the input of its `op` hash).
    ///
    /// # Errors
    /// As [`NetworkOps::op_hashes`], or [`IrError::DanglingOpRef`] if `index` is out of range.
    pub fn op_value(&self, index: usize, form: Form) -> Result<Value, IrError> {
        let op = self.ops.get(index).ok_or(IrError::DanglingOpRef {
            target: u32::try_from(index).unwrap_or(u32::MAX),
            len: self.ops.len(),
        })?;
        NetCtx::new(self).op_value(op, form)
    }

    /// `ops` and `order` members of the network semantic form.
    fn sem_members(&self) -> Result<(Value, Value), IrError> {
        let hashes = self.op_hashes()?;
        let hex = |i: usize| Value::from(hashes[i].to_hex());
        Ok(match &self.order {
            OpOrder::Partial { before } => {
                let pairs = transitive_reduction(hashes.len(), before)?
                    .into_iter()
                    .map(|(a, b)| Value::Array(vec![hex(a), hex(b)]));
                (
                    multiset((0..hashes.len()).map(hex)),
                    obj([("k", "partial".into()), ("before", multiset(pairs))]).into(),
                )
            }
            OpOrder::Sequential => (
                Value::Array((0..hashes.len()).map(hex).collect()),
                obj([("k", "seq".into())]).into(),
            ),
            OpOrder::Cfg { entry, blocks } => {
                check_cfg(hashes.len(), *entry, blocks)?;
                (
                    Value::Array((0..hashes.len()).map(hex).collect()),
                    cfg_value(*entry, blocks),
                )
            }
        })
    }

    fn pres_members(&self) -> Result<(Value, Value), IrError> {
        let mut ctx = NetCtx::new(self);
        let ops = self
            .ops
            .iter()
            .map(|op| ctx.op_value(op, Form::Presentation))
            .collect::<Result<Vec<_>, _>>()?;
        let order = match &self.order {
            OpOrder::Partial { before } => obj([
                ("k", "partial".into()),
                (
                    "before",
                    Value::Array(
                        before
                            .iter()
                            .map(|(a, b)| Value::Array(vec![num(*a), num(*b)]))
                            .collect(),
                    ),
                ),
            ])
            .into(),
            OpOrder::Sequential => obj([("k", "seq".into())]).into(),
            OpOrder::Cfg { entry, blocks } => cfg_value(*entry, blocks),
        };
        Ok((Value::Array(ops), order))
    }
}

impl Network {
    /// The semantic form (input of `network.sem`). The ordinal, L2 content, titles, comments
    /// and provenance are excluded (IR-32); only the content kind is kept.
    ///
    /// # Errors
    /// Structural errors of the L3 content ([`IrError`]).
    pub fn sem_value(&self) -> Result<Value, IrError> {
        let (ops, order) = self.ops.sem_members()?;
        Ok(obj([
            ("content", content_sem(&self.content)),
            ("labels", str_set(self.labels.iter().map(String::as_str))),
            (
                "language",
                fact(&self.language, Form::Semantic, |l| l.as_str().into()),
            ),
            ("ops", ops),
            ("order", order),
        ])
        .into())
    }

    /// The `network.sem` hash.
    ///
    /// # Errors
    /// As [`Network::sem_value`].
    pub fn sem_hash(&self) -> Result<Sha256Digest, IrError> {
        Ok(hash_value(HashKind::NetworkSem, &self.sem_value()?))
    }

    /// The presentation form (input of `network.pres`): everything, including L2, op details
    /// in list order, titles, comments, provenance and the `network.sem` hash.
    ///
    /// # Errors
    /// As [`Network::sem_value`].
    pub fn pres_value(&self) -> Result<Value, IrError> {
        let (ops, order) = self.ops.pres_members()?;
        Ok(obj([
            ("ordinal", num(self.ordinal)),
            ("content", content_pres(&self.content)),
            ("labels", str_set(self.labels.iter().map(String::as_str))),
            (
                "language",
                fact(&self.language, Form::Presentation, |l| l.as_str().into()),
            ),
            ("ops", ops),
            ("order", order),
            ("title", self.title.to_canonical(Form::Presentation)),
            ("comment", self.comment.to_canonical(Form::Presentation)),
            ("provenance", provenance(&self.provenance)),
            ("sem", self.sem_hash()?.to_hex().into()),
        ])
        .into())
    }

    /// The `network.pres` hash.
    ///
    /// # Errors
    /// As [`Network::sem_value`].
    pub fn pres_hash(&self) -> Result<Sha256Digest, IrError> {
        Ok(hash_value(HashKind::NetworkPres, &self.pres_value()?))
    }
}

fn opaque_body_value(b: &OpaqueBody, form: Form) -> Value {
    let mut o = obj([
        ("k", "opaque".into()),
        ("reason", b.reason.as_str().into()),
        (
            "operands",
            fact(&b.operand_set, form, |s| {
                set(s.iter().map(|l| l.to_canonical(form)))
            }),
        ),
        ("content", b.content_status.as_str().into()),
    ]);
    if let Some(d) = b.content_digest {
        o.insert("digest", d.to_hex());
    }
    o.into()
}

impl Unit {
    fn common(&self, form: Form) -> Object {
        let mut o = obj([
            ("kind", self.kind.as_str().into()),
            (
                "language",
                fact(&self.language, form, |l| l.as_str().into()),
            ),
            ("safety", self.safety.to_canonical(form)),
            (
                "protection",
                fact(&self.protection, form, |p| p.as_str().into()),
            ),
            (
                "interface",
                Value::Array(
                    self.interface
                        .iter()
                        .map(|d| d.to_canonical(form))
                        .collect(),
                ),
            ),
            ("attributes", self.attributes.to_canonical(form)),
        ]);
        if let Some(n) = &self.number {
            o.insert("number", fact(n, form, |v| num(*v)));
        }
        o
    }

    /// The semantic form (input of `unit.sem`). The unit's own name, namespace and SIK are
    /// excluded so that a renamed but otherwise equal unit has an equal `unit.sem`
    /// (`ANALYSIS_SPEC.md` §f.3; `DESIGN_NOTES.md` D-10).
    ///
    /// # Errors
    /// Structural errors of a network ([`IrError`]).
    pub fn sem_value(&self) -> Result<Value, IrError> {
        let mut o = self.common(Form::Semantic);
        match &self.body {
            None => {}
            Some(Body::Networks(nets)) => {
                let hashes = nets
                    .iter()
                    .map(|n| Ok(n.sem_hash()?.to_hex().into()))
                    .collect::<Result<Vec<Value>, IrError>>()?;
                o.insert(
                    "body",
                    obj([("k", "networks".into()), ("networks", Value::Array(hashes))]),
                );
            }
            Some(Body::Opaque(b)) => {
                o.insert("body", opaque_body_value(b, Form::Semantic));
            }
        }
        Ok(o.into())
    }

    /// The `unit.sem` hash.
    ///
    /// # Errors
    /// As [`Unit::sem_value`].
    pub fn sem_hash(&self) -> Result<Sha256Digest, IrError> {
        Ok(hash_value(HashKind::UnitSem, &self.sem_value()?))
    }

    /// The presentation form: everything, with full networks.
    ///
    /// # Errors
    /// As [`Unit::sem_value`].
    pub fn pres_value(&self) -> Result<Value, IrError> {
        let form = Form::Presentation;
        let mut o = self.common(form);
        o.insert("sik", self.sik.as_str());
        o.insert("name", self.name.as_str());
        if let Some(ns) = &self.namespace {
            o.insert("namespace", ns.as_str());
        }
        o.insert("title", self.title.to_canonical(form));
        o.insert("comment", self.comment.to_canonical(form));
        o.insert("provenance", provenance(&self.provenance));
        o.insert("diagnostics", diagnostics(&self.diagnostics));
        match &self.body {
            None => {}
            Some(Body::Networks(nets)) => {
                let nets = nets
                    .iter()
                    .map(Network::pres_value)
                    .collect::<Result<Vec<_>, _>>()?;
                o.insert(
                    "body",
                    obj([("k", "networks".into()), ("networks", Value::Array(nets))]),
                );
            }
            Some(Body::Opaque(b)) => {
                o.insert("body", opaque_body_value(b, form));
            }
        }
        o.insert("sem", self.sem_hash()?.to_hex());
        Ok(o.into())
    }
}

fn sik_set<'a>(s: impl IntoIterator<Item = &'a crate::ident::Sik>) -> Value {
    str_set(s.into_iter().map(crate::ident::Sik::as_str))
}

impl ToCanonical for Task {
    fn to_canonical(&self, form: Form) -> Value {
        let mut o = obj([
            ("kind", fact(&self.kind, form, |k| k.as_str().into())),
            ("priority", fact(&self.priority, form, |p| num(*p))),
            (
                "period_ns",
                fact(&self.period_ns, form, |p| p.to_string().into()),
            ),
            ("roots", fact(&self.roots, form, |r| sik_set(r))),
            ("class", fact(&self.class, form, |c| c.as_str().into())),
            ("restart_only", self.restart_only.into()),
        ]);
        if form == Form::Presentation {
            o.insert("name", self.name.as_str());
            o.insert("provenance", provenance(&self.provenance));
        }
        o.into()
    }
}

impl ToCanonical for RuntimeGroup {
    fn to_canonical(&self, form: Form) -> Value {
        let mut o = obj([
            (
                "calling_task",
                fact(&self.calling_task, form, |s| s.as_str().into()),
            ),
            (
                "main_block",
                fact(&self.main_block, form, |s| s.as_str().into()),
            ),
            (
                "cycle_time_ns",
                fact(&self.cycle_time_ns, form, |p| p.to_string().into()),
            ),
            (
                "f_monitoring_time_ns",
                fact(&self.f_monitoring_time_ns, form, |p| p.to_string().into()),
            ),
            ("members", sik_set(&self.members)),
            (
                "signature",
                fact(&self.group_signature, form, |s| s.as_str().into()),
            ),
        ]);
        if form == Form::Presentation {
            o.insert("id", self.id.as_str());
            o.insert("provenance", provenance(&self.provenance));
        }
        o.into()
    }
}

impl Device {
    fn value(&self, form: Form) -> Result<Value, IrError> {
        let mut units = Object::new();
        for (sik, unit) in &self.units {
            let v = match form {
                Form::Semantic => unit.sem_hash()?.to_hex().into(),
                Form::Presentation => unit.pres_value()?,
            };
            units.insert(sik.as_str(), v);
        }
        let by_sik = |items: Vec<(&crate::ident::Sik, Value)>| -> Value {
            Value::Object(
                items
                    .into_iter()
                    .map(|(k, v)| (k.as_str().to_owned(), v))
                    .collect(),
            )
        };
        let mut o = obj([
            (
                "processor_type",
                fact(&self.processor_type, form, |s| s.as_str().into()),
            ),
            (
                "safety_level",
                fact(&self.safety_level, form, |s| s.as_str().into()),
            ),
            ("safety_info", string_map(&self.safety_info)),
            (
                "signatures",
                set(self
                    .signatures
                    .iter()
                    .map(|f| fact(f, form, |s| s.as_str().into()))),
            ),
            (
                "process_image",
                fact(&self.process_image_model, form, |m| m.as_str().into()),
            ),
            ("units", units.into()),
            (
                "tags",
                by_sik(
                    self.tags
                        .iter()
                        .map(|(k, d)| (k, d.to_canonical(form)))
                        .collect(),
                ),
            ),
            (
                "tasks",
                by_sik(
                    self.tasks
                        .iter()
                        .map(|(k, t)| (k, t.to_canonical(form)))
                        .collect(),
                ),
            ),
            (
                "runtime_groups",
                by_sik(
                    self.runtime_groups
                        .iter()
                        .map(|(k, g)| (k, g.to_canonical(form)))
                        .collect(),
                ),
            ),
        ]);
        if form == Form::Presentation {
            o.insert("name", self.name.as_str());
            o.insert("provenance", provenance(&self.provenance));
        }
        Ok(o.into())
    }
}

impl Project {
    fn value(&self, form: Form) -> Result<Value, IrError> {
        let mut devices = Object::new();
        for (sik, d) in &self.devices {
            devices.insert(sik.as_str(), d.value(form)?);
        }
        let mut o = obj([
            ("vendor", self.vendor.as_str().into()),
            ("devices", devices.into()),
        ]);
        if form == Form::Presentation {
            o.insert(
                "engineering_version",
                fact(&self.engineering_version, form, |s| s.as_str().into()),
            );
            o.insert(
                "installed_products",
                Value::Array(
                    self.installed_products
                        .iter()
                        .map(|s| s.as_str().into())
                        .collect(),
                ),
            );
            if let Some(h) = self.safety_function_map_ref {
                o.insert("safety_function_map_ref", h.to_hex());
            }
            o.insert("sem", self.sem_hash()?.to_hex());
        }
        Ok(o.into())
    }

    /// The semantic form (input of `project.sem`): a Merkle node over the devices, each with
    /// its units as (SIK → `unit.sem`), plus tags, tasks, runtime groups and device facts.
    ///
    /// # Errors
    /// Structural errors of a unit ([`IrError`]).
    pub fn sem_value(&self) -> Result<Value, IrError> {
        self.value(Form::Semantic)
    }

    /// The `project.sem` hash.
    ///
    /// # Errors
    /// As [`Project::sem_value`].
    pub fn sem_hash(&self) -> Result<Sha256Digest, IrError> {
        Ok(hash_value(HashKind::ProjectSem, &self.sem_value()?))
    }

    /// The presentation form: everything, with full units.
    ///
    /// # Errors
    /// As [`Project::sem_value`].
    pub fn pres_value(&self) -> Result<Value, IrError> {
        self.value(Form::Presentation)
    }
}

impl ToCanonical for ToolVersions {
    fn to_canonical(&self, _form: Form) -> Value {
        obj([
            ("lpir_schema", self.lpir_schema.as_str().into()),
            ("canon", self.canon.as_str().into()),
            ("catalogue", self.catalogue.as_str().into()),
            ("attr_table", self.attr_table.as_str().into()),
            ("hash_alg", self.hash_alg.as_str().into()),
            ("analysis", self.analysis.as_str().into()),
            ("components", string_map(&self.components)),
        ])
        .into()
    }
}

impl Snapshot {
    /// The full snapshot document (presentation form) with `schema` = `lpir/1.0`, the tool
    /// versions, the snapshot id, artefacts sorted by path, and the project.
    ///
    /// # Errors
    /// As [`Snapshot::id`] and [`Project::pres_value`].
    pub fn document(&self) -> Result<Value, IrError> {
        let form = Form::Presentation;
        let mut artefacts: Vec<&crate::snapshot::Artefact> = self.artefacts.iter().collect();
        artefacts.sort_by(|a, b| a.path.as_str().as_bytes().cmp(b.path.as_str().as_bytes()));
        let artefacts = artefacts
            .into_iter()
            .map(|a| {
                obj([
                    ("path", a.path.as_str().into()),
                    ("sha256", a.sha256.to_hex().into()),
                    ("size", num(a.size)),
                    ("format", a.format.as_str().into()),
                    (
                        "format_keys",
                        map(&a.format_keys, |vals| {
                            str_set(vals.iter().map(String::as_str))
                        }),
                    ),
                    ("diagnostics", diagnostics(&a.diagnostics)),
                ])
                .into()
            })
            .collect();
        Ok(obj([
            ("schema", crate::version::LPIR_SCHEMA.into()),
            ("tool_versions", self.tool_versions.to_canonical(form)),
            ("snapshot_id", self.id()?.to_hex().into()),
            (
                "export_method",
                fact(&self.export_method, form, |m| m.as_str().into()),
            ),
            ("artefacts", Value::Array(artefacts)),
            ("project", self.project.pres_value()?),
            ("diagnostics", diagnostics(&self.diagnostics)),
        ])
        .into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduction_is_unique_and_detects_cycles() {
        let closed: BTreeSet<(u32, u32)> = [(0, 1), (1, 2), (0, 2)].into_iter().collect();
        let reduced: BTreeSet<(u32, u32)> = [(0, 1), (1, 2)].into_iter().collect();
        assert_eq!(
            transitive_reduction(3, &closed).unwrap(),
            transitive_reduction(3, &reduced).unwrap()
        );
        assert_eq!(
            transitive_reduction(3, &reduced).unwrap(),
            vec![(0, 1), (1, 2)]
        );
        let cyclic: BTreeSet<(u32, u32)> = [(0, 1), (1, 0)].into_iter().collect();
        assert_eq!(transitive_reduction(2, &cyclic), Err(IrError::OrderCycle));
        let self_loop: BTreeSet<(u32, u32)> = [(0, 0)].into_iter().collect();
        assert_eq!(
            transitive_reduction(1, &self_loop),
            Err(IrError::OrderCycle)
        );
        let out: BTreeSet<(u32, u32)> = [(0, 5)].into_iter().collect();
        assert_eq!(
            transitive_reduction(2, &out),
            Err(IrError::OrderIndex { index: 5, len: 2 })
        );
    }
}
