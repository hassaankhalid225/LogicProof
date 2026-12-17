//! Statement lists → one text network with a CFG of ops (`IR_SPEC.md` §6.9, IR-22).
//!
//! # CFG conventions (`DESIGN_NOTES.md` L-05)
//! - Every op has guard `TRUE` except calls with `EN` (IR-20) and writes through a variable
//!   index (L-07); control dependence comes from the CFG.
//! - Structured statements become conditional `Jump` ops whose target is a role name
//!   (`$else`, `$case-next`, `$loop-exit`, `$loop-head`). A block that ends in a conditional
//!   jump has two successors: the **next block index** is the fall-through (condition false
//!   after `negate`), the other one is the jump target.
//! - `EXIT`, `CONTINUE` and `GOTO` are unconditional jumps (`$loop-exit`, `$loop-continue`,
//!   the label name); `RETURN` is a `Return` op; the block after them has no predecessor.
//! - Blocks without successors are exits.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    AttrClass, Attributes, CfgBlock, CmpOp, Diagnostic, Expr, ExprId, ExprPool, Fact, Form,
    Location, NaryOp, Network, NetworkContent, NetworkOps, NodeKey, Op, OpKind, OpOrder,
    PseudoKind, Severity, Sik, TextL2, ToCanonical, TokenSpan, UnitKind, Widening,
};
use lp_model::scope::{GlobalScope, UnitScope, fold_key};
use lp_st::ast::{self, AstNode};
use lp_st::{Entry, ParseOptions, SyntaxKind, SyntaxNode, TextRange};

use super::ctx::{ErrorMap, FileCx, is_stmt_kind, key, normalised_text, short_digest};
use super::decls::{Scopes, const_literal};
use super::opaque;
use super::range::{self, RangeState, Written};
use super::{StOptions, TextOrigin};
use crate::lines::LineIndex;
use crate::literal::RealWidth;

/// What lowering knows about the unit whose body is lowered.
pub(crate) struct UnitCx<'f, 'a, 's> {
    pub f: &'f FileCx<'a>,
    pub scopes: &'f Scopes<'s>,
    pub sik: Sik,
    pub kind: UnitKind,
    pub name: String,
    pub locals: UnitScope,
    /// Variables that may carry index range facts (L-19).
    pub range_vars: BTreeMap<String, range::TrackedVar>,
    pub diags: Vec<Diagnostic>,
}

impl<'f, 'a, 's> UnitCx<'f, 'a, 's> {
    pub(crate) fn new(f: &'f FileCx<'a>, scopes: &'f Scopes<'s>, unit: &lp_ir::Unit) -> Self {
        let (locals, _) = UnitScope::from_interface(&unit.interface);
        Self {
            f,
            scopes,
            sik: unit.sik.clone(),
            kind: unit.kind,
            name: unit.name.clone(),
            locals,
            range_vars: range::tracked_vars(unit),
            diags: Vec::new(),
        }
    }

    pub(crate) fn diag(
        &mut self,
        code: &str,
        severity: Severity,
        msg: impl Into<String>,
        range: TextRange,
    ) {
        let d = self.f.diag(code, severity, msg, range, Some(&self.sik));
        self.diags.push(d);
    }
}

#[derive(Default)]
struct LoopFrame {
    exits: Vec<u32>,
    continues: Vec<u32>,
}

/// Builds the ops and the CFG of one body.
pub(crate) struct Lowerer<'u, 'f, 'a, 's> {
    pub u: &'u mut UnitCx<'f, 'a, 's>,
    pub pool: ExprPool,
    pub ops: Vec<Op>,
    pub op_ranges: Vec<TextRange>,
    blocks: Vec<CfgBlock>,
    cur: u32,
    loops: Vec<LoopFrame>,
    labels: BTreeMap<String, u32>,
    gotos: Vec<(u32, String, TextRange)>,
    to_sink: Vec<u32>,
    /// Widening collected while lowering expressions; attached to the next emitted op.
    pub pending_widen: BTreeSet<Widening>,
    /// Index range facts (L-19).
    pub(crate) rng: RangeState,
}

fn idx(n: usize) -> u32 {
    u32::try_from(n).unwrap_or(u32::MAX)
}

impl<'u, 'f, 'a, 's> Lowerer<'u, 'f, 'a, 's> {
    pub(crate) fn new(u: &'u mut UnitCx<'f, 'a, 's>) -> Self {
        Self {
            u,
            pool: ExprPool::new(),
            ops: Vec::new(),
            op_ranges: Vec::new(),
            blocks: vec![CfgBlock {
                ops: Vec::new(),
                succs: Vec::new(),
            }],
            cur: 0,
            loops: Vec::new(),
            labels: BTreeMap::new(),
            gotos: Vec::new(),
            to_sink: Vec::new(),
            pending_widen: BTreeSet::new(),
            rng: RangeState::default(),
        }
    }

    // ------------------------------------------------------------------ expression pool

    /// Interns an expression. Children are always interned first, so this cannot fail; the
    /// fallback keeps the function total.
    pub(crate) fn e(&mut self, x: Expr) -> ExprId {
        match self.pool.intern(x) {
            Ok(id) => id,
            Err(_) => self
                .pool
                .intern(Expr::Opaque {
                    reason: "internal".to_owned(),
                    inputs: Vec::new(),
                })
                .unwrap_or(ExprId(0)),
        }
    }

    pub(crate) fn tru(&mut self) -> ExprId {
        self.e(Expr::Const(lp_ir::Literal::bool(true)))
    }

    // ------------------------------------------------------------------ CFG

    fn new_block(&mut self) -> u32 {
        self.blocks.push(CfgBlock {
            ops: Vec::new(),
            succs: Vec::new(),
        });
        idx(self.blocks.len() - 1)
    }

    fn edge(&mut self, from: u32, to: u32) {
        if let Some(b) = self.blocks.get_mut(from as usize) {
            b.succs.push(to);
        }
    }

    /// Starts a new block reached from the current one by fall-through.
    fn fall_into_new(&mut self) -> u32 {
        let b = self.new_block();
        self.edge(self.cur, b);
        self.cur = b;
        b
    }

    /// Starts a new block that nothing falls into (after an unconditional transfer).
    fn start_unreachable(&mut self) {
        self.cur = self.new_block();
    }

    /// The current block may also leave the body (an opaque statement with `EXIT`, `RETURN`
    /// ...): an edge to the exit sink, then a fresh fall-through block.
    pub(crate) fn may_leave(&mut self) {
        self.to_sink.push(self.cur);
        self.fall_into_new();
    }

    /// Emits an op into the current block; pending widening is attached.
    pub(crate) fn emit(&mut self, kind: OpKind, guard: Option<ExprId>, range: TextRange) -> u32 {
        let guard = match guard {
            Some(g) => g,
            None => self.tru(),
        };
        let mut op = Op::new(kind, guard);
        op.widening = std::mem::take(&mut self.pending_widen);
        op.provenance = vec![self.u.f.sref(range, Some(&self.u.sik), Some(1))];
        let i = idx(self.ops.len());
        self.ops.push(op);
        self.op_ranges.push(range);
        if let Some(b) = self.blocks.get_mut(self.cur as usize) {
            b.ops.push(i);
        }
        i
    }

    fn jump(&mut self, cond: ExprId, target: &str, negate: bool, range: TextRange) {
        self.emit(
            OpKind::Jump {
                cond,
                target: target.to_owned(),
                negate,
            },
            None,
            range,
        );
    }

    /// The state pseudo-location of an opaque statement.
    pub(crate) fn stmt_state(node: &SyntaxNode) -> Location {
        Location::pseudo(PseudoKind::State, format!("stmt:{}", short_digest(node)))
    }

    // ------------------------------------------------------------------ statements

    /// Lowers the children of a statement list (ERROR nodes and pragmas included).
    pub(crate) fn list(&mut self, list: Option<&SyntaxNode>) {
        let Some(list) = list else { return };
        for child in list.children() {
            self.child(&child);
        }
    }

    /// Lowers one element of a statement list.
    fn child(&mut self, child: &SyntaxNode) {
        let kind = child.kind();
        if kind == SyntaxKind::STMT_LIST {
            self.list(Some(child));
        } else if is_stmt_kind(kind) {
            if self.u.f.errors.stmts.contains(&key(child.text_range())) {
                self.rng.forget_all();
                opaque::opaque_stmt(self, child, "statement has syntax errors");
            } else if let Some(s) = ast::Stmt::cast(child.clone()) {
                self.stmt(&s);
            }
        } else if kind == SyntaxKind::ERROR {
            self.rng.forget_all();
            opaque::opaque_stmt(self, child, "text that is not a statement");
        } else if kind == SyntaxKind::PRAGMA {
            opaque::pragma_op(self, child);
        } else if kind == SyntaxKind::PAREN_COMMENT {
            // Presentation only.
        } else {
            self.rng.forget_all();
            opaque::opaque_stmt(self, child, "unexpected element in a statement list");
        }
    }

    fn sub(&mut self, l: Option<ast::StmtList>) {
        let node = l.map(|x| x.syntax().clone());
        self.list(node.as_ref());
    }

    /// Lowers one statement and carries the index range facts across it (L-19): compound
    /// statements manage the facts of their parts themselves; after any other statement the
    /// facts of every variable it may write are gone (an assignment may set a new one).
    fn stmt(&mut self, s: &ast::Stmt) {
        if matches!(
            s,
            ast::Stmt::If(_)
                | ast::Stmt::Case(_)
                | ast::Stmt::For(_)
                | ast::Stmt::While(_)
                | ast::Stmt::Repeat(_)
                | ast::Stmt::Region(_)
        ) {
            self.stmt_lower(s);
            return;
        }
        let w = self.rwritten(s.syntax());
        let pre = self.rng.flow.clone();
        self.rng.active = pre.clone();
        w.apply(&mut self.rng.active);
        self.stmt_lower(s);
        let mut post = pre.clone();
        w.apply(&mut post);
        if let ast::Stmt::Assign(a) = s
            && w.names.len() == 1
            && !w.all
        {
            self.assign_fact(a, &pre, &mut post);
        }
        self.rng.flow = post;
    }

    fn stmt_lower(&mut self, s: &ast::Stmt) {
        let range = s.syntax().text_range();
        match s {
            ast::Stmt::Assign(a) => self.assign(a, range),
            ast::Stmt::Expr(x) => match x.expr() {
                Some(ast::Expr::Call(c)) => self.call_stmt(&c, range),
                Some(other) => {
                    let v = self.expr(&other);
                    opaque::discarded(self, v, s.syntax(), "expression-statement");
                }
                None => opaque::opaque_stmt(self, s.syntax(), "empty expression statement"),
            },
            ast::Stmt::If(i) => self.if_stmt(i, range),
            ast::Stmt::Case(c) => self.case_stmt(c, range),
            ast::Stmt::For(f) => self.for_stmt(f, range),
            ast::Stmt::While(w) => {
                // Facts of variables written anywhere in the loop do not hold at its head.
                let mut base = self.rng.flow.clone();
                self.rwritten(w.syntax()).apply(&mut base);
                self.rng.active = base.clone();
                let head = self.fall_into_new();
                let cond = w.condition();
                let c = self.cond(cond.clone());
                self.jump(c, "$loop-exit", true, range);
                self.fall_into_new();
                self.loops.push(LoopFrame::default());
                self.rng.flow = self.refined(&base, cond.as_ref());
                self.sub(w.body());
                self.rng.flow = base;
                self.edge(self.cur, head);
                let frame = self.loops.pop().unwrap_or_default();
                let exit = self.new_block();
                self.edge(head, exit);
                self.close_loop(frame, exit, head);
                self.cur = exit;
            }
            ast::Stmt::Repeat(r) => {
                let mut base = self.rng.flow.clone();
                self.rwritten(r.syntax()).apply(&mut base);
                self.rng.flow = base.clone();
                let body = self.fall_into_new();
                self.loops.push(LoopFrame::default());
                self.sub(r.body());
                // `CONTINUE` reaches the test too: only loop-invariant facts hold there.
                self.rng.active = base.clone();
                self.rng.flow = base;
                let test = self.fall_into_new();
                let c = self.cond(r.condition());
                self.jump(c, "$loop-head", true, range);
                self.edge(test, body);
                let frame = self.loops.pop().unwrap_or_default();
                let exit = self.new_block();
                self.edge(test, exit);
                self.close_loop(frame, exit, test);
                self.cur = exit;
            }
            ast::Stmt::Exit(_) => self.loop_transfer(true, range),
            ast::Stmt::Continue(_) => self.loop_transfer(false, range),
            ast::Stmt::Return(_) => {
                let c = self.tru();
                self.emit(OpKind::Return { cond: c }, None, range);
                self.start_unreachable();
            }
            ast::Stmt::Goto(g) => {
                let name = g.label().and_then(|l| l.text()).unwrap_or_default();
                let c = self.tru();
                self.jump(c, &name, false, range);
                self.gotos.push((self.cur, name, range));
                self.start_unreachable();
            }
            ast::Stmt::Label(l) => {
                let name = l.name().and_then(|n| n.text()).unwrap_or_default();
                let b = self.fall_into_new();
                self.emit(OpKind::Label { name: name.clone() }, None, range);
                if self.labels.insert(name.clone(), b).is_some() {
                    self.u.diag(
                        "lower.duplicate-label",
                        Severity::Blocking,
                        format!("label '{name}' is defined twice; jumps go to the last one"),
                        range,
                    );
                }
            }
            ast::Stmt::Region(r) => self.sub(r.body()),
            ast::Stmt::Empty(_) => {}
        }
    }

    fn close_loop(&mut self, frame: LoopFrame, exit: u32, cont: u32) {
        for b in frame.exits {
            self.edge(b, exit);
        }
        for b in frame.continues {
            self.edge(b, cont);
        }
    }

    fn loop_transfer(&mut self, exit: bool, range: TextRange) {
        let c = self.tru();
        let target = if exit { "$loop-exit" } else { "$loop-continue" };
        self.jump(c, target, false, range);
        let cur = self.cur;
        match self.loops.last_mut() {
            Some(frame) if exit => frame.exits.push(cur),
            Some(frame) => frame.continues.push(cur),
            None => {
                self.to_sink.push(cur);
                self.u.diag(
                    "lower.jump-outside-loop",
                    Severity::Blocking,
                    format!(
                        "{} outside a loop; treated as leaving the body",
                        if exit { "EXIT" } else { "CONTINUE" }
                    ),
                    range,
                );
            }
        }
        self.start_unreachable();
    }

    /// A condition expression; a missing one is an opaque Boolean.
    fn cond(&mut self, e: Option<ast::Expr>) -> ExprId {
        match e {
            Some(e) => self.expr(&e),
            None => self.e(Expr::Opaque {
                reason: "missing-condition".to_owned(),
                inputs: Vec::new(),
            }),
        }
    }

    fn assign(&mut self, a: &ast::AssignStmt, range: TextRange) {
        let Some(target) = a.target() else {
            opaque::opaque_stmt(self, a.syntax(), "assignment without target");
            return;
        };
        let place = self.place(&target);
        let value = match (a.compound_op(), a.rhs()) {
            (Some(op), Some(rhs)) => {
                // `x += e` is `x := x + e`: a read and a write of x.
                let cur = self.read_place(&place);
                let r = self.expr(&rhs);
                self.binary(op, cur, r)
            }
            (None, Some(v)) => self.expr(&v),
            (_, None) => self.e(Expr::Opaque {
                reason: "missing-value".to_owned(),
                inputs: Vec::new(),
            }),
        };
        if let Some(alts) = self.ranged_alternatives(&place) {
            // One guarded write per element the index can denote (L-19).
            let mut widen = std::mem::take(&mut self.pending_widen);
            widen.extend(
                place
                    .widen
                    .iter()
                    .filter(|w| **w != Widening::VariableIndex)
                    .cloned(),
            );
            for (target, guard) in alts {
                self.pending_widen.clone_from(&widen);
                self.emit(OpKind::Assign { target, value }, Some(guard), range);
            }
            return;
        }
        let guard = self.place_guard(&place);
        self.pending_widen.extend(place.widen.iter().cloned());
        self.emit(
            OpKind::Assign {
                target: place.loc,
                value,
            },
            guard,
            range,
        );
    }

    fn if_stmt(&mut self, i: &ast::IfStmt, range: TextRange) {
        let mut branches = vec![(i.condition(), i.then_branch())];
        branches.extend(i.elsif_branches().map(|b| (b.condition(), b.body())));
        let flow0 = self.rng.flow.clone();
        let mut conds_written = Written::default();
        let mut ends = Vec::new();
        for (cond, body) in branches {
            if let Some(c) = &cond {
                conds_written.merge(&self.rwritten(c.syntax()));
            }
            let mut base = flow0.clone();
            conds_written.apply(&mut base);
            self.rng.active = base.clone();
            let c = self.cond(cond.clone());
            self.jump(c, "$else", true, range);
            let test = self.cur;
            self.fall_into_new();
            self.rng.flow = self.refined(&base, cond.as_ref());
            self.sub(body);
            ends.push(self.cur);
            let els = self.new_block();
            self.edge(test, els);
            self.cur = els;
        }
        let mut base = flow0.clone();
        conds_written.apply(&mut base);
        self.rng.flow = base;
        self.sub(i.else_branch());
        ends.push(self.cur);
        let join = self.new_block();
        for b in ends {
            self.edge(b, join);
        }
        self.cur = join;
        let mut post = flow0;
        self.rwritten(i.syntax()).apply(&mut post);
        self.rng.flow = post;
    }

    fn case_stmt(&mut self, c: &ast::CaseStmt, range: TextRange) {
        let flow0 = self.rng.flow.clone();
        let mut base = flow0.clone();
        if let Some(s) = c.selector() {
            self.rwritten(s.syntax()).apply(&mut base);
        }
        self.rng.active = base.clone();
        let sel = self.cond(c.selector());
        let mut ends = Vec::new();
        for arm in c.arms() {
            self.rng.active = base.clone();
            let mut tests = Vec::new();
            for label in arm.labels() {
                let t = match label {
                    ast::CaseLabel::Value(v) => {
                        let v = self.expr(&v);
                        self.e(Expr::Cmp {
                            op: CmpOp::Eq,
                            lhs: sel,
                            rhs: v,
                        })
                    }
                    ast::CaseLabel::Range(r) => {
                        let lo = self.cond(r.lower());
                        let hi = self.cond(r.upper());
                        let ge = self.e(Expr::Cmp {
                            op: CmpOp::Ge,
                            lhs: sel,
                            rhs: lo,
                        });
                        let le = self.e(Expr::Cmp {
                            op: CmpOp::Le,
                            lhs: sel,
                            rhs: hi,
                        });
                        self.e(Expr::Nary {
                            op: NaryOp::And,
                            args: vec![ge, le],
                        })
                    }
                };
                tests.push(t);
            }
            let test = match tests.len() {
                0 => self.e(Expr::Opaque {
                    reason: "missing-case-label".to_owned(),
                    inputs: vec![sel],
                }),
                1 => tests[0],
                _ => self.e(Expr::Nary {
                    op: NaryOp::Or,
                    args: tests,
                }),
            };
            let arm_range = arm.syntax().text_range();
            self.jump(test, "$case-next", true, arm_range);
            let test_block = self.cur;
            self.fall_into_new();
            self.rng.flow = self.case_refined(&base, c, &arm);
            self.sub(arm.body());
            ends.push(self.cur);
            let next = self.new_block();
            self.edge(test_block, next);
            self.cur = next;
        }
        let _ = range;
        self.rng.flow = base;
        self.sub(c.else_branch());
        ends.push(self.cur);
        let join = self.new_block();
        for b in ends {
            self.edge(b, join);
        }
        self.cur = join;
        let mut post = flow0;
        self.rwritten(c.syntax()).apply(&mut post);
        self.rng.flow = post;
    }

    fn for_stmt(&mut self, f: &ast::ForStmt, range: TextRange) {
        let Some(var) = f.variable() else {
            opaque::opaque_stmt(self, f.syntax(), "FOR without control variable");
            return;
        };
        let flow0 = self.rng.flow.clone();
        let mut base = flow0.clone();
        self.rwritten(f.syntax()).apply(&mut base);
        let var_fact = self.for_fact(f, &flow0, &base);
        self.rng.active = flow0.clone();
        if let Some(s) = f.start() {
            self.rwritten(s.syntax()).apply(&mut self.rng.active);
        }
        let place = self.place(&var);
        let start = self.cond(f.start());
        self.rng.active = base.clone();
        let guard = self.place_guard(&place);
        self.pending_widen.extend(place.widen.iter().cloned());
        self.emit(
            OpKind::Assign {
                target: place.loc.clone(),
                value: start,
            },
            guard,
            range,
        );
        let head = self.fall_into_new();
        let end = self.cond(f.end());
        let step_expr = f.step();
        let step_sign = step_expr
            .as_ref()
            .and_then(|s| const_literal(s, RealWidth::Double))
            .and_then(|c| match c.literal.value {
                lp_ir::LiteralValue::Int(i) => Some(i.signum()),
                _ => None,
            });
        let step = match &step_expr {
            Some(s) => self.expr(s),
            None => self.e(Expr::Const(lp_ir::Literal::int(1, None))),
        };
        let v = self.read_place(&place);
        let cond = match (step_expr.is_none(), step_sign) {
            (true, _) | (false, Some(1)) => self.e(Expr::Cmp {
                op: CmpOp::Le,
                lhs: v,
                rhs: end,
            }),
            (false, Some(-1)) => self.e(Expr::Cmp {
                op: CmpOp::Ge,
                lhs: v,
                rhs: end,
            }),
            _ => self.e(Expr::Opaque {
                reason: "for-condition".to_owned(),
                inputs: vec![v, end, step],
            }),
        };
        self.jump(cond, "$loop-exit", true, range);
        self.fall_into_new();
        self.loops.push(LoopFrame::default());
        let mut body_flow = base.clone();
        if let Some((k, fact)) = var_fact {
            body_flow.insert(k, fact);
        }
        self.rng.flow = body_flow;
        self.sub(f.body());
        self.rng.active = base.clone();
        self.rng.flow = base;
        let incr = self.fall_into_new();
        let v = self.read_place(&place);
        let next = self.binary(ast::BinaryOp::Add, v, step);
        let guard = self.place_guard(&place);
        self.pending_widen.extend(place.widen.iter().cloned());
        self.emit(
            OpKind::Assign {
                target: place.loc.clone(),
                value: next,
            },
            guard,
            range,
        );
        self.edge(incr, head);
        let frame = self.loops.pop().unwrap_or_default();
        let exit = self.new_block();
        self.edge(head, exit);
        self.close_loop(frame, exit, incr);
        self.cur = exit;
    }

    /// Resolves gotos, adds the sink block and returns the ops and CFG.
    fn finish(mut self) -> (NetworkOps, BTreeSet<String>, Vec<TextRange>) {
        let gotos = std::mem::take(&mut self.gotos);
        for (from, name, range) in gotos {
            let target = self.labels.get(&name).copied().or_else(|| {
                let mut found = self
                    .labels
                    .iter()
                    .filter(|(l, _)| fold_key(l) == fold_key(&name))
                    .map(|(_, b)| *b);
                match (found.next(), found.next()) {
                    (Some(b), None) => Some(b),
                    _ => None,
                }
            });
            if let Some(t) = target {
                self.edge(from, t);
            } else {
                self.u.diag(
                    "lower.unknown-label",
                    Severity::Blocking,
                    format!(
                        "GOTO target '{name}' is not a label of this body; the jump may go anywhere"
                    ),
                    range,
                );
                for b in 0..idx(self.blocks.len()) {
                    self.edge(from, b);
                }
            }
        }
        if !self.to_sink.is_empty() {
            let sink = self.new_block();
            for b in std::mem::take(&mut self.to_sink) {
                self.edge(b, sink);
            }
        }
        for b in &mut self.blocks {
            b.succs.sort_unstable();
            b.succs.dedup();
        }
        let labels = self.labels.keys().cloned().collect();
        let ops = NetworkOps {
            exprs: self.pool,
            ops: self.ops,
            order: OpOrder::Cfg {
                entry: 0,
                blocks: self.blocks,
            },
        };
        (ops, labels, self.op_ranges)
    }
}

/// Lowers statement lists and stray elements, in order, into network 1 of a unit. `range` is
/// the text the network covers.
pub(crate) fn lower_text_network(
    ucx: &mut UnitCx<'_, '_, '_>,
    parts: &[SyntaxNode],
    range: TextRange,
) -> Network {
    let f = ucx.f;
    let mut l = Lowerer::new(ucx);
    l.rng.on = !range::has_jumps(parts);
    for p in parts {
        l.child(p);
    }
    let (ops, labels, ranges) = l.finish();
    let start = usize::from(range.start());
    let text = f
        .text
        .get(start..usize::from(range.end()))
        .unwrap_or_default()
        .to_owned();
    let to_chars = |off: usize| -> u32 {
        idx(f
            .text
            .get(start..off.max(start))
            .map_or(0, |s| s.chars().count()))
    };
    let tokens = ranges
        .iter()
        .enumerate()
        .map(|(i, r)| TokenSpan {
            start: to_chars(usize::from(r.start())),
            end: to_chars(usize::from(r.end())),
            key: NodeKey::Element {
                rung: 1,
                index: idx(i),
            },
        })
        .collect();
    let lang = super::units::language(f.options.dialect);
    let mut net = Network::new(
        1,
        Fact::exported(lang),
        NetworkContent::Text(TextL2 { text, tokens }),
        ops,
    );
    net.labels = labels;
    net.provenance = vec![f.sref(range, Some(&ucx.sik), Some(1))];
    net
}

/// Data block `BEGIN` section: each `member := literal;` becomes a semantic attribute
/// `init:<canonical location>` (`DESIGN_NOTES.md` L-14); anything else is kept as unknown text.
pub(crate) fn lower_db_init(
    ucx: &mut UnitCx<'_, '_, '_>,
    list: &ast::StmtList,
    attrs: &mut Attributes,
) {
    let mut l = Lowerer::new(ucx);
    for child in list.syntax().children() {
        let range = child.text_range();
        let broken = l.u.f.errors.stmts.contains(&key(range)) || child.kind() == SyntaxKind::ERROR;
        let assign = if broken {
            None
        } else {
            ast::AssignStmt::cast(child.clone())
        };
        match assign.and_then(|a| Some((a.target()?, a.value()?))) {
            Some((t, v)) => {
                let place = l.place(&t);
                let loc = lp_canon::to_canonical_string(&place.loc.to_canonical(Form::Semantic));
                let value = match const_literal(&v, RealWidth::Double) {
                    Some(c) => {
                        lp_canon::to_canonical_string(&c.literal.to_canonical(Form::Semantic))
                    }
                    None => format!("non-literal:{}", normalised_text(v.syntax())),
                };
                let class = if place.widen.is_empty() {
                    AttrClass::Semantic
                } else {
                    AttrClass::Unknown
                };
                attrs.insert(
                    format!("{}{loc}", super::units::ATTR_INIT_PREFIX),
                    value,
                    class,
                );
            }
            None if child.kind() == SyntaxKind::EMPTY_STMT
                || child.kind() == SyntaxKind::PAREN_COMMENT => {}
            None => {
                attrs.insert(
                    format!(
                        "{}unparsed:{}",
                        super::units::ATTR_INIT_PREFIX,
                        short_digest(&child)
                    ),
                    normalised_text(&child),
                    AttrClass::Unknown,
                );
                l.u.diag(
                    "lower.db-init",
                    if broken {
                        Severity::Blocking
                    } else {
                        Severity::Warning
                    },
                    "data block start value is not a simple assignment; kept as unknown text",
                    range,
                );
            }
        }
    }
}

/// A bare statement list lowered in the context of a unit interface.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoweredBody {
    /// The network (ordinal 1).
    pub network: Network,
    /// Diagnostics (parser and lowering).
    pub diagnostics: Vec<Diagnostic>,
    /// `true` if the parse tree reproduces the input text exactly.
    pub lossless: bool,
}

/// Lowers a bare SCL/ST statement list (for example an SD SCL network or a `StructuredText`
/// body rebuilt from SimaticML) in the context of a unit. `interface` gives the unit's local
/// names; `externals` the global names.
pub fn lower_st_body(
    bytes: &[u8],
    origin: &TextOrigin,
    options: &StOptions,
    unit: &lp_ir::Unit,
    externals: &GlobalScope,
) -> LoweredBody {
    let popts = ParseOptions::new(options.dialect).with_limits(options.limits);
    let parse = lp_st::parse_bytes(bytes, &popts, Entry::Statements);
    let root = parse.syntax();
    let text = root.to_string();
    let f = FileCx {
        text: &text,
        lines: LineIndex::with_origin(&text, origin.line, origin.col),
        origin,
        options,
        device: Sik::device(&options.device),
        errors: ErrorMap::build(&root, &parse),
    };
    let empty = GlobalScope::new();
    let scopes = Scopes::new(&empty, externals, unit.namespace.as_deref().unwrap_or(""));
    let mut ucx = UnitCx::new(&f, &scopes, unit);
    let parts: Vec<SyntaxNode> = root.children().collect();
    let network = lower_text_network(&mut ucx, &parts, root.text_range());
    let mut diagnostics: Vec<Diagnostic> = parse
        .diagnostics()
        .iter()
        .map(|d| {
            let severity = match d.severity() {
                lp_st::Severity::Error => Severity::Blocking,
                lp_st::Severity::Warning => Severity::Warning,
            };
            f.diag(
                d.code().as_str(),
                severity,
                d.message(),
                d.range(),
                Some(&unit.sik),
            )
        })
        .collect();
    diagnostics.append(&mut ucx.diags);
    LoweredBody {
        network,
        diagnostics,
        lossless: parse.is_lossless(),
    }
}
