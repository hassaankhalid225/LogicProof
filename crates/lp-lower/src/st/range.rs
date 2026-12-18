//! Range facts for variable array indices (`DESIGN_NOTES.md` L-19, ADR-0054).
//!
//! A variable index normally widens an access to every element (`AnyElem`,
//! `W(variable-index)`, L-07). When the lowering can **prove** from the text of the body that
//! the index lies in a small range inside the array's declared bounds, the access is lowered
//! as one guarded element access per possible index value instead (a write `a[i] := v`
//! becomes `a[k] := v when i = k` for every `k` in the range; a read becomes
//! `Ite(i = k1, a[k1], Ite(i = k2, a[k2], ... a[kn]))`). Both forms keep the index as a
//! dependence. Every narrowed access gets an `Info` diagnostic `lower.index-range` that states
//! the fact used.
//!
//! **Soundness rules** (a wrong or missing fact must widen, never narrow):
//! - Only `VAR_TEMP` variables of an integer elementary type without an absolute address are
//!   tracked. A temporary is visible to its own block only; a called block reaches it only
//!   through an argument (IEC scoping), and every variable named in a call argument (other
//!   than an argument of a catalogue pure function) counts as written.
//! - Facts come from: integer constants (literals and declared constants), assignments
//!   `i := <expr>` whose interval is computable, `FOR` bounds (constant step, bounds stable in
//!   the loop, no write of the loop variable in the body, no overflow of the increment), and
//!   `IF` / `ELSIF` / `WHILE` conditions and `CASE` labels (conjunctions of comparisons of a
//!   tracked variable with a constant).
//! - A statement that may write a variable removes its fact. A compound statement removes the
//!   facts of every variable written anywhere inside it; a loop body starts without the facts
//!   of variables written anywhere in the loop. A `GOTO` or label anywhere in the body, an
//!   assignment through a pointer or an absolute address, or a statement with syntax errors
//!   disables the analysis (for the whole body, or from that point on).
//! - Every intermediate interval must lie in the value range of every tracked variable it is
//!   computed from (no wrap-around), and the final range must lie inside the declared array
//!   bounds; otherwise the access is widened as before.
//! - At most [`MAX_ELEMENTS`] element accesses per narrowed access; more widens.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    ArrayDim, CmpOp, ElementaryKind, Expr, ExprId, Location, NaryOp, Scope, Sel, Type, Widening,
};
use lp_model::scope::fold_key;
use lp_st::ast::{self, AstNode};
use lp_st::{SyntaxKind, SyntaxNode, TextRange};

use super::body::Lowerer;
use super::decls::const_literal;
use super::expr::Place;
use crate::builtins;
use crate::literal::RealWidth;

/// Largest number of element accesses a narrowed access may expand into.
pub(crate) const MAX_ELEMENTS: i64 = 16;

/// A closed integer interval `lo..=hi` (`lo <= hi`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Interval {
    pub lo: i64,
    pub hi: i64,
}

impl Interval {
    pub(crate) const fn point(v: i64) -> Self {
        Self { lo: v, hi: v }
    }

    fn meet(self, o: Self) -> Option<Self> {
        let lo = self.lo.max(o.lo);
        let hi = self.hi.min(o.hi);
        (lo <= hi).then_some(Self { lo, hi })
    }

    fn within(self, o: Self) -> bool {
        o.lo <= self.lo && self.hi <= o.hi
    }

    fn add(self, o: Self) -> Option<Self> {
        Some(Self {
            lo: self.lo.checked_add(o.lo)?,
            hi: self.hi.checked_add(o.hi)?,
        })
    }

    fn sub(self, o: Self) -> Option<Self> {
        Some(Self {
            lo: self.lo.checked_sub(o.hi)?,
            hi: self.hi.checked_sub(o.lo)?,
        })
    }

    fn mul(self, o: Self) -> Option<Self> {
        let c = [
            self.lo.checked_mul(o.lo)?,
            self.lo.checked_mul(o.hi)?,
            self.hi.checked_mul(o.lo)?,
            self.hi.checked_mul(o.hi)?,
        ];
        Some(Self {
            lo: *c.iter().min()?,
            hi: *c.iter().max()?,
        })
    }

    fn neg(self) -> Option<Self> {
        Some(Self {
            lo: self.hi.checked_neg()?,
            hi: self.lo.checked_neg()?,
        })
    }

    /// Number of values, saturating.
    pub(crate) fn len(self) -> i64 {
        self.hi.saturating_sub(self.lo).saturating_add(1)
    }
}

impl std::fmt::Display for Interval {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.lo == self.hi {
            write!(f, "{}", self.lo)
        } else {
            write!(f, "{}..{}", self.lo, self.hi)
        }
    }
}

/// The value range of an integer elementary type, or `None` (not an integer type, or a
/// range that does not fit `i64`: `ULINT` is capped, which only shrinks what is provable).
pub(crate) fn int_range(ty: &Type) -> Option<Interval> {
    let Type::Elementary { name, kind, .. } = ty else {
        return None;
    };
    if !matches!(kind, ElementaryKind::Int | ElementaryKind::Uint) {
        return None;
    }
    let (lo, hi) = match name.to_ascii_uppercase().as_str() {
        "SINT" => (-128, 127),
        "USINT" => (0, 255),
        "INT" => (-32_768, 32_767),
        "UINT" => (0, 65_535),
        "DINT" => (i64::from(i32::MIN), i64::from(i32::MAX)),
        "UDINT" => (0, i64::from(u32::MAX)),
        "LINT" => (i64::MIN, i64::MAX),
        "ULINT" => (0, i64::MAX),
        _ => return None,
    };
    Some(Interval { lo, hi })
}

/// A tracked variable: a `VAR_TEMP` of an integer type without an absolute address.
#[derive(Debug, Clone)]
pub(crate) struct TrackedVar {
    /// Name as declared.
    pub name: String,
    /// Value range of its type.
    pub range: Interval,
}

/// The variables of a unit that may carry range facts, by [`fold_key`].
pub(crate) fn tracked_vars(unit: &lp_ir::Unit) -> BTreeMap<String, TrackedVar> {
    let mut out = BTreeMap::new();
    // An overlay (`x AT y`) can write a variable under another name: track nothing.
    if unit.interface.iter().any(|d| d.alias_of.is_some()) {
        return out;
    }
    let mut seen = BTreeSet::new();
    for d in &unit.interface {
        let key = fold_key(&d.name);
        if !seen.insert(key.clone()) {
            // Two declarations whose names differ only in case: track neither.
            out.remove(&key);
            continue;
        }
        if d.scope != Scope::Temp || d.address.is_some() || d.constant {
            continue;
        }
        if let Some(range) = int_range(&d.ty) {
            out.insert(
                key,
                TrackedVar {
                    name: d.name.clone(),
                    range,
                },
            );
        }
    }
    out
}

/// What a variable is known to hold at a point, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RangeFact {
    pub iv: Interval,
    /// The facts used, e.g. `#i in 0..3 (FOR bounds, line 12)`.
    pub why: Vec<String>,
}

/// Facts by tracked-variable key.
pub(crate) type Env = BTreeMap<String, RangeFact>;

/// Which names a piece of code may write.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Written {
    /// [`fold_key`] of every root name that may be written.
    pub names: BTreeSet<String>,
    /// Something may be written whose root is not a plain name (pointer, absolute address,
    /// unparsed text): every fact is void.
    pub all: bool,
}

impl Written {
    pub(crate) fn merge(&mut self, o: &Self) {
        self.all |= o.all;
        self.names.extend(o.names.iter().cloned());
    }

    pub(crate) fn apply(&self, env: &mut Env) {
        if self.all {
            env.clear();
        } else {
            env.retain(|k, _| !self.names.contains(k));
        }
    }
}

/// Range facts while one body is lowered.
#[derive(Debug, Default)]
pub(crate) struct RangeState {
    /// Facts may be derived (`false` for a body with jumps or labels, and for data block
    /// start values).
    pub on: bool,
    /// Facts that hold before the statement lowered next.
    pub flow: Env,
    /// Facts that hold while the expressions of the current statement are evaluated.
    pub active: Env,
    /// Index expressions already explained by a diagnostic.
    noted: BTreeSet<(u32, u32)>,
}

impl RangeState {
    /// Nothing is known any more (opaque statement).
    pub(crate) fn forget_all(&mut self) {
        self.flow.clear();
        self.active.clear();
    }
}

/// A variable index with a proven range (on [`Place::ranged`]).
#[derive(Debug, Clone)]
pub(crate) struct Ranged {
    /// Position of the `AnyElem` selector in the place's path.
    pub pos: usize,
    /// The index combinations (row-major).
    pub elements: Vec<Vec<i64>>,
    /// The index value expressions.
    pub indices: Vec<ExprId>,
    /// Per index: `false` for a constant index (no test needed).
    pub tested: Vec<bool>,
    /// The facts used, for the `lower.index-range` diagnostic.
    pub explanation: String,
    /// The index expression.
    pub range: TextRange,
}

/// `true` if the nodes contain a `GOTO` or a label: control can enter the middle of a
/// statement list, so no fact may be carried (the analysis is off for the body).
pub(crate) fn has_jumps(parts: &[SyntaxNode]) -> bool {
    parts.iter().any(|p| {
        p.descendants()
            .any(|n| matches!(n.kind(), SyntaxKind::GOTO_STMT | SyntaxKind::LABEL_STMT))
    })
}

/// The root name of a place expression (`#a[i].x` → `a`); `None` if the root is not a plain
/// name (pointer, absolute address, call result …).
pub(crate) fn root_name(e: &ast::Expr) -> Option<String> {
    match e {
        ast::Expr::NameRef(n) => n.text(),
        ast::Expr::LocalRef(n) => n.text(),
        ast::Expr::Member(m) => root_name(&m.base()?),
        ast::Expr::Index(i) => root_name(&i.base()?),
        ast::Expr::Paren(p) => root_name(&p.inner()?),
        _ => None,
    }
}

fn add_target(w: &mut Written, target: Option<&ast::Expr>) {
    match target.and_then(root_name) {
        Some(n) => {
            w.names.insert(fold_key(&n));
        }
        None => w.all = true,
    }
}

/// Every name that `node` (a statement, a statement list or an expression) may write.
/// `is_pure` says whether a callee name is a catalogue pure function (its arguments are only
/// read).
pub(crate) fn written(node: &SyntaxNode, is_pure: &dyn Fn(&str) -> bool) -> Written {
    let mut w = Written::default();
    for n in node.descendants() {
        match n.kind() {
            SyntaxKind::ERROR | SyntaxKind::GOTO_STMT | SyntaxKind::LABEL_STMT => w.all = true,
            SyntaxKind::ASSIGN_STMT => {
                if let Some(a) = ast::AssignStmt::cast(n.clone()) {
                    add_target(&mut w, a.target().as_ref());
                }
            }
            SyntaxKind::FOR_STMT => {
                if let Some(f) = ast::ForStmt::cast(n.clone()) {
                    add_target(&mut w, f.variable().as_ref());
                }
            }
            SyntaxKind::CALL_EXPR => {
                let Some(c) = ast::CallExpr::cast(n.clone()) else {
                    w.all = true;
                    continue;
                };
                let pure = match c.callee() {
                    Some(ast::Expr::NameRef(r)) if !r.is_quoted() => {
                        r.text().is_some_and(|t| is_pure(&t))
                            && !c.args().any(|a| matches!(a, ast::Arg::Output(_)))
                    }
                    _ => false,
                };
                if pure {
                    continue;
                }
                for a in c.args() {
                    for x in a.syntax().descendants() {
                        let name = match x.kind() {
                            SyntaxKind::NAME_REF => {
                                ast::NameRef::cast(x.clone()).and_then(|r| r.text())
                            }
                            SyntaxKind::LOCAL_REF => {
                                ast::LocalRef::cast(x.clone()).and_then(|r| r.text())
                            }
                            SyntaxKind::DEREF_EXPR | SyntaxKind::ADDRESS_REF => {
                                w.all = true;
                                None
                            }
                            _ => None,
                        };
                        if let Some(name) = name {
                            w.names.insert(fold_key(&name));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    w
}

/// Integer value of a constant expression (literal; declared constants are resolved by the
/// caller).
pub(crate) fn literal_int(e: &ast::Expr) -> Option<i64> {
    let c = const_literal(e, RealWidth::Double)?;
    if c.problem.is_some() {
        return None;
    }
    match c.literal.value {
        lp_ir::LiteralValue::Int(i) => i64::try_from(i).ok(),
        _ => None,
    }
}

/// The element index combinations of `ranges` (row-major), if the array type's declared
/// bounds contain every range and there are at most [`MAX_ELEMENTS`] of them.
pub(crate) fn elements(ty: Option<&Type>, ranges: &[Interval]) -> Option<Vec<Vec<i64>>> {
    let Some(Type::Array { dims, .. }) = ty else {
        return None;
    };
    if dims.len() != ranges.len() || ranges.is_empty() {
        return None;
    }
    let mut total: i64 = 1;
    for (d, r) in dims.iter().zip(ranges) {
        let ArrayDim::Fixed { lo, hi } = d else {
            return None;
        };
        if !r.within(Interval { lo: *lo, hi: *hi }) {
            return None;
        }
        total = total.checked_mul(r.len())?;
        if total > MAX_ELEMENTS {
            return None;
        }
    }
    let mut out: Vec<Vec<i64>> = vec![Vec::new()];
    for r in ranges {
        let mut next = Vec::new();
        for prefix in &out {
            for v in r.lo..=r.hi {
                let mut p = prefix.clone();
                p.push(v);
                next.push(p);
            }
        }
        out = next;
    }
    Some(out)
}

/// Interval arithmetic over an index expression. `var` resolves a name to its tracked fact
/// and its type range; `constant` resolves a declared integer constant.
pub(crate) struct Eval<'a> {
    pub var: &'a dyn Fn(&ast::Expr) -> Option<(RangeFact, Interval)>,
    pub constant: &'a dyn Fn(&ast::Expr) -> Option<i64>,
}

impl Eval<'_> {
    /// `(interval, facts used, bound)`: `bound` is the intersection of the type ranges of the
    /// variables read; every intermediate result must lie inside it.
    pub(crate) fn eval(&self, e: &ast::Expr) -> Option<(Interval, Vec<String>, Interval)> {
        let full = Interval {
            lo: i64::MIN,
            hi: i64::MAX,
        };
        let r = match e {
            ast::Expr::Paren(p) => return self.eval(&p.inner()?),
            ast::Expr::Literal(_) => (Interval::point(literal_int(e)?), Vec::new(), full),
            ast::Expr::NameRef(_) | ast::Expr::LocalRef(_) => {
                if let Some((f, ty)) = (self.var)(e) {
                    (f.iv, f.why, ty)
                } else {
                    (Interval::point((self.constant)(e)?), Vec::new(), full)
                }
            }
            ast::Expr::Unary(u) => {
                let (iv, why, b) = self.eval(&u.operand()?)?;
                match u.op()? {
                    ast::UnaryOp::Neg => (iv.neg()?, why, b),
                    ast::UnaryOp::Plus => (iv, why, b),
                    ast::UnaryOp::Not => return None,
                }
            }
            ast::Expr::Binary(b) => {
                let (l, mut wl, bl) = self.eval(&b.lhs()?)?;
                let (r, wr, br) = self.eval(&b.rhs()?)?;
                let bound = bl.meet(br)?;
                let iv = match b.op()? {
                    ast::BinaryOp::Add => l.add(r)?,
                    ast::BinaryOp::Sub => l.sub(r)?,
                    ast::BinaryOp::Mul => l.mul(r)?,
                    _ => return None,
                };
                for x in wr {
                    if !wl.contains(&x) {
                        wl.push(x);
                    }
                }
                (iv, wl, bound)
            }
            _ => return None,
        };
        // No wrap-around: the value must fit every type it was computed in.
        r.0.within(r.2).then_some(r)
    }
}

/// Resolves an expression to a tracked variable: `(key, name, type range)`.
pub(crate) type VarLookup<'a> = &'a dyn Fn(&ast::Expr) -> Option<(String, String, Interval)>;

/// Facts a condition implies when it is true: conjunctions (`AND`) of comparisons between a
/// tracked variable and a constant expression. Anything else implies nothing. `var` gives the
/// key and type range of a tracked variable.
pub(crate) fn refine(
    env: &mut Env,
    cond: &ast::Expr,
    var: VarLookup<'_>,
    constant: &dyn Fn(&ast::Expr) -> Option<i64>,
    line: u32,
) {
    match cond {
        ast::Expr::Paren(p) => {
            if let Some(i) = p.inner() {
                refine(env, &i, var, constant, line);
            }
        }
        ast::Expr::Binary(bin) => {
            let (Some(op), Some(lhs), Some(rhs)) = (bin.op(), bin.lhs(), bin.rhs()) else {
                return;
            };
            if op == ast::BinaryOp::And {
                refine(env, &lhs, var, constant, line);
                refine(env, &rhs, var, constant, line);
                return;
            }
            let (tracked, c, op) = match (var(&lhs), constant(&rhs), var(&rhs), constant(&lhs)) {
                (Some(t), Some(k), _, _) => (t, k, op),
                (_, _, Some(t), Some(k)) => (t, k, mirror(op)),
                _ => return,
            };
            let (key, name, ty) = tracked;
            let implied = match op {
                ast::BinaryOp::Eq => Interval::point(c),
                ast::BinaryOp::Lt => Interval {
                    lo: ty.lo,
                    hi: c.saturating_sub(1),
                },
                ast::BinaryOp::Le => Interval { lo: ty.lo, hi: c },
                ast::BinaryOp::Gt => Interval {
                    lo: c.saturating_add(1),
                    hi: ty.hi,
                },
                ast::BinaryOp::Ge => Interval { lo: c, hi: ty.hi },
                _ => return,
            };
            let text = format!("{name} {} {c}", op_text(op));
            let current = env.get(&key).cloned().unwrap_or(RangeFact {
                iv: ty,
                why: Vec::new(),
            });
            if let Some(iv) = current.iv.meet(implied) {
                let mut why = current.why;
                why.push(format!("condition `{text}`, line {line}"));
                env.insert(key, RangeFact { iv, why });
            }
            // An empty meet means the branch never runs; keep the current fact (sound).
        }
        _ => {}
    }
}

const fn mirror(op: ast::BinaryOp) -> ast::BinaryOp {
    match op {
        ast::BinaryOp::Lt => ast::BinaryOp::Gt,
        ast::BinaryOp::Le => ast::BinaryOp::Ge,
        ast::BinaryOp::Gt => ast::BinaryOp::Lt,
        ast::BinaryOp::Ge => ast::BinaryOp::Le,
        other => other,
    }
}

const fn op_text(op: ast::BinaryOp) -> &'static str {
    match op {
        ast::BinaryOp::Eq => "=",
        ast::BinaryOp::Lt => "<",
        ast::BinaryOp::Le => "<=",
        ast::BinaryOp::Gt => ">",
        ast::BinaryOp::Ge => ">=",
        _ => "?",
    }
}

fn join_why(into: &mut Vec<String>, more: Vec<String>) {
    for x in more {
        if !into.contains(&x) {
            into.push(x);
        }
    }
}

impl Lowerer<'_, '_, '_, '_> {
    fn line_of(&self, r: TextRange) -> u32 {
        self.u
            .f
            .lines
            .position(self.u.f.text, usize::from(r.start()))
            .0
    }

    /// `true` if a call of `name` is a call of a catalogue pure function (the same order as
    /// call classification: variables and blocks first). A function whose vendor page says a
    /// negative selector changes an input tag (`MUX`, ADR-0058) is not: its arguments may be
    /// written whenever the lowering cannot exclude a negative selector.
    fn is_pure_name(&self, name: &str) -> bool {
        self.u.locals.locals.lookup(name).found().is_none()
            && self.u.scopes.tag(name).found().is_none()
            && self.u.scopes.block(name).found().is_none()
            && builtins::pure_function(name)
                .is_some_and(|id| builtins::negative_selector(&id).is_none())
    }

    /// Names a node may write.
    pub(crate) fn rwritten(&self, node: &SyntaxNode) -> Written {
        written(node, &|n| self.is_pure_name(n))
    }

    /// The tracked variable an expression names: `(key, variable)`.
    fn tracked(&self, e: &ast::Expr) -> Option<(String, TrackedVar)> {
        let name = match e {
            ast::Expr::NameRef(n) if !n.is_quoted() => n.text()?,
            ast::Expr::LocalRef(n) => n.text()?,
            ast::Expr::Paren(p) => return self.tracked(&p.inner()?),
            _ => return None,
        };
        self.u.locals.locals.lookup(&name).found()?;
        let key = fold_key(&name);
        let v = self.u.range_vars.get(&key)?.clone();
        Some((key, v))
    }

    fn eval_in(&self, env: &Env, e: &ast::Expr) -> Option<(Interval, Vec<String>, Interval)> {
        let var = |x: &ast::Expr| {
            let (k, v) = self.tracked(x)?;
            Some((env.get(&k)?.clone(), v.range))
        };
        let constant = |x: &ast::Expr| self.const_index(x);
        Eval {
            var: &var,
            constant: &constant,
        }
        .eval(e)
    }

    /// `env` refined by a condition that is true (nothing if the condition may write).
    pub(crate) fn refined(&self, env: &Env, cond: Option<&ast::Expr>) -> Env {
        let mut out = env.clone();
        let Some(cond) = cond else { return out };
        if !self.rng.on || self.rwritten(cond.syntax()) != Written::default() {
            return out;
        }
        let var = |x: &ast::Expr| {
            let (k, v) = self.tracked(x)?;
            Some((k, v.name, v.range))
        };
        let constant = |x: &ast::Expr| self.const_index(x);
        let line = self.line_of(cond.syntax().text_range());
        refine(&mut out, cond, &var, &constant, line);
        out
    }

    /// `env` refined for one `CASE` arm whose selector is a tracked variable: the variable
    /// lies in the hull of the arm's labels.
    pub(crate) fn case_refined(&self, env: &Env, c: &ast::CaseStmt, arm: &ast::CaseArm) -> Env {
        let mut out = env.clone();
        if !self.rng.on {
            return out;
        }
        let Some(sel) = c.selector() else { return out };
        let Some((key, v)) = self.tracked(&sel) else {
            return out;
        };
        let mut hull: Option<Interval> = None;
        for label in arm.labels() {
            let iv = match label {
                ast::CaseLabel::Value(x) => self.const_index(&x).map(Interval::point),
                ast::CaseLabel::Range(r) => match (
                    r.lower().and_then(|x| self.const_index(&x)),
                    r.upper().and_then(|x| self.const_index(&x)),
                ) {
                    (Some(lo), Some(hi)) if lo <= hi => Some(Interval { lo, hi }),
                    _ => None,
                },
            };
            let Some(iv) = iv else { return out };
            hull = Some(match hull {
                None => iv,
                Some(h) => Interval {
                    lo: h.lo.min(iv.lo),
                    hi: h.hi.max(iv.hi),
                },
            });
        }
        let Some(hull) = hull else { return out };
        let current = out.get(&key).cloned().unwrap_or(RangeFact {
            iv: v.range,
            why: Vec::new(),
        });
        if let Some(iv) = current.iv.meet(hull) {
            let mut why = current.why;
            let line = self.line_of(arm.syntax().text_range());
            why.push(format!("CASE labels of {}, line {line}", v.name));
            out.insert(key, RangeFact { iv, why });
        }
        out
    }

    /// The range of a `FOR` variable inside the loop body, if provable.
    pub(crate) fn for_fact(
        &self,
        stmt: &ast::ForStmt,
        flow0: &Env,
        invariant: &Env,
    ) -> Option<(String, RangeFact)> {
        if !self.rng.on {
            return None;
        }
        let (key, var) = self.tracked(&stmt.variable()?)?;
        let step = match stmt.step() {
            None => 1,
            Some(s) => self.const_index(&s)?,
        };
        if step == 0 {
            return None;
        }
        // The loop variable must not be written by the body, the end or the step.
        let mut w = Written::default();
        if let Some(b) = stmt.body() {
            w.merge(&self.rwritten(b.syntax()));
        }
        if let Some(e) = stmt.end() {
            w.merge(&self.rwritten(e.syntax()));
        }
        if let Some(e) = stmt.step() {
            w.merge(&self.rwritten(e.syntax()));
        }
        if w.all || w.names.contains(&key) {
            return None;
        }
        let start_expr = stmt.start()?;
        let mut start_env = flow0.clone();
        self.rwritten(start_expr.syntax()).apply(&mut start_env);
        let (first, mut why, _) = self.eval_in(&start_env, &start_expr)?;
        // The end is evaluated at every iteration: only loop-invariant facts apply.
        let (last, ewhy, _) = self.eval_in(invariant, &stmt.end()?)?;
        if !first.within(var.range) || !last.within(var.range) {
            return None;
        }
        let iv = if step > 0 {
            // The last increment must not wrap around.
            if last.hi.checked_add(step)? > var.range.hi {
                return None;
            }
            Interval {
                lo: first.lo,
                hi: last.hi,
            }
        } else {
            if last.lo.checked_add(step)? < var.range.lo {
                return None;
            }
            Interval {
                lo: last.lo,
                hi: first.hi,
            }
        };
        if iv.lo > iv.hi {
            return None;
        }
        join_why(&mut why, ewhy);
        let line = self.line_of(stmt.syntax().text_range());
        why.push(format!("FOR loop bounds of {}, line {line}", var.name));
        Some((key, RangeFact { iv, why }))
    }

    /// After `v := e`: a new fact for a tracked `v` if the interval of `e` is computable from
    /// the facts before the statement and fits `v`'s type.
    pub(crate) fn assign_fact(&self, a: &ast::AssignStmt, pre: &Env, post: &mut Env) {
        if !self.rng.on || a.compound_op().is_some() {
            return;
        }
        let (Some(target), Some(value)) = (a.target(), a.value()) else {
            return;
        };
        let Some((key, v)) = self.tracked(&target) else {
            return;
        };
        if self.rwritten(value.syntax()) != Written::default() {
            return;
        }
        let Some((iv, mut why, _)) = self.eval_in(pre, &value) else {
            return;
        };
        if !iv.within(v.range) {
            return;
        }
        let line = self.line_of(a.syntax().text_range());
        why.push(format!("assignment to {}, line {line}", v.name));
        post.insert(key, RangeFact { iv, why });
    }

    /// The element combinations and the explanation for a variable index, if every index has
    /// a proven range inside the array's declared bounds.
    pub(crate) fn index_facts(
        &self,
        indices: &[ast::Expr],
        array: Option<&Type>,
    ) -> Option<(Vec<Vec<i64>>, Vec<bool>, String)> {
        if !self.rng.on || indices.is_empty() {
            return None;
        }
        let mut ranges = Vec::new();
        let mut tested = Vec::new();
        let mut parts = Vec::new();
        for i in indices {
            // An index that writes (a call with outputs) is never narrowed.
            if self.rwritten(i.syntax()) != Written::default() {
                return None;
            }
            if let Some(k) = self.const_index(i) {
                ranges.push(Interval::point(k));
                tested.push(false);
                continue;
            }
            let (iv, why, _) = self.eval_in(&self.rng.active, i)?;
            let text = super::expr::compact_text(i.syntax());
            if why.is_empty() {
                parts.push(format!("`{text}` = {iv} (constant expression)"));
            } else {
                parts.push(format!("`{text}` in {iv} ({})", why.join("; ")));
            }
            ranges.push(iv);
            tested.push(true);
        }
        let elements = elements(array, &ranges)?;
        Some((elements, tested, parts.join(", ")))
    }

    /// The guarded element accesses of a place with a proven index range, or `None` (widen).
    /// Emits the `lower.index-range` explanation once per index expression.
    pub(crate) fn ranged_alternatives(&mut self, p: &Place) -> Option<Vec<(Location, ExprId)>> {
        let r = p.ranged.as_ref()?;
        let only_index = p.widen.len() == 1 && p.widen.contains(&Widening::VariableIndex);
        if !only_index
            || !p.resolved
            || !p.pointer_reads.is_empty()
            || p.index_reads != r.indices
            || !matches!(p.loc.path.get(r.pos), Some(Sel::AnyElem))
        {
            return None;
        }
        let mut out = Vec::new();
        for combo in &r.elements {
            let mut loc = p.loc.clone();
            if let Some(s) = loc.path.get_mut(r.pos) {
                *s = Sel::Elem(combo.clone());
            }
            let mut tests = Vec::new();
            for ((idx, k), t) in r.indices.iter().zip(combo).zip(&r.tested) {
                if !t {
                    continue;
                }
                let k = self.e(Expr::Const(lp_ir::Literal::int(i128::from(*k), None)));
                tests.push(self.e(Expr::Cmp {
                    op: CmpOp::Eq,
                    lhs: *idx,
                    rhs: k,
                }));
            }
            let guard = if tests.len() == 1 {
                tests[0]
            } else if tests.is_empty() {
                self.tru()
            } else {
                self.e(Expr::Nary {
                    op: NaryOp::And,
                    args: tests,
                })
            };
            out.push((loc, guard));
        }
        let key = (u32::from(r.range.start()), u32::from(r.range.end()));
        if self.rng.noted.insert(key) {
            let n = out.len();
            let msg = format!(
                "variable index narrowed to {n} element access{}: {}",
                if n == 1 { "" } else { "es" },
                r.explanation
            );
            let range = r.range;
            self.u
                .diag("lower.index-range", lp_ir::Severity::Info, msg, range);
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn interval_arithmetic_is_checked() {
        let a = Interval { lo: 0, hi: 3 };
        assert_eq!(a.add(Interval::point(1)), Some(Interval { lo: 1, hi: 4 }));
        assert_eq!(a.sub(Interval::point(1)), Some(Interval { lo: -1, hi: 2 }));
        assert_eq!(
            a.mul(Interval { lo: -2, hi: 2 }),
            Some(Interval { lo: -6, hi: 6 })
        );
        assert_eq!(Interval::point(i64::MAX).add(Interval::point(1)), None);
        assert_eq!(Interval::point(i64::MIN).neg(), None);
        assert_eq!(a.meet(Interval { lo: 5, hi: 9 }), None);
        assert_eq!(a.len(), 4);
        assert_eq!(a.to_string(), "0..3");
        assert_eq!(Interval::point(2).to_string(), "2");
    }

    #[test]
    fn element_sets_respect_bounds_and_size() {
        let arr = |lo, hi| Type::Array {
            dims: vec![ArrayDim::Fixed { lo, hi }],
            elem: Box::new(Type::elementary("Bool")),
        };
        assert_eq!(
            elements(Some(&arr(0, 3)), &[Interval { lo: 1, hi: 2 }]),
            Some(vec![vec![1], vec![2]])
        );
        // Outside the declared bounds: widen.
        assert_eq!(
            elements(Some(&arr(0, 3)), &[Interval { lo: 0, hi: 4 }]),
            None
        );
        // Too many elements: widen.
        assert_eq!(
            elements(Some(&arr(0, 99)), &[Interval { lo: 0, hi: 16 }]),
            None
        );
        // Not an array type, or unknown bounds: widen.
        assert_eq!(elements(None, &[Interval::point(0)]), None);
        let open = Type::Array {
            dims: vec![ArrayDim::Variable],
            elem: Box::new(Type::elementary("Bool")),
        };
        assert_eq!(elements(Some(&open), &[Interval::point(0)]), None);
    }

    fn iv() -> impl proptest::strategy::Strategy<Value = Interval> {
        use proptest::prelude::*;
        (-1000_i64..1000, 0_i64..50).prop_map(|(lo, w)| Interval { lo, hi: lo + w })
    }

    proptest::proptest! {
        /// Every concrete result of an operation on members of the intervals lies in the
        /// interval result (soundness of the abstract arithmetic).
        #[test]
        fn interval_arithmetic_is_sound(a in iv(), b in iv(), x in 0_i64..51, y in 0_i64..51) {
            let va = (a.lo + x).min(a.hi);
            let vb = (b.lo + y).min(b.hi);
            let in_iv = |v: i64, r: Option<Interval>| r.is_some_and(|r| r.lo <= v && v <= r.hi);
            proptest::prop_assert!(in_iv(va + vb, a.add(b)));
            proptest::prop_assert!(in_iv(va - vb, a.sub(b)));
            proptest::prop_assert!(in_iv(va * vb, a.mul(b)));
            proptest::prop_assert!(in_iv(-va, a.neg()));
            if let Some(m) = a.meet(b) {
                proptest::prop_assert!(m.within(a) && m.within(b));
            } else {
                proptest::prop_assert!(a.hi < b.lo || b.hi < a.lo);
            }
        }
    }

    #[test]
    fn integer_type_ranges() {
        assert_eq!(
            int_range(&Type::elementary("Int")),
            Some(Interval {
                lo: -32_768,
                hi: 32_767
            })
        );
        assert_eq!(
            int_range(&Type::elementary("USInt")),
            Some(Interval { lo: 0, hi: 255 })
        );
        assert_eq!(int_range(&Type::elementary("Real")), None);
        assert_eq!(int_range(&Type::elementary("Word")), None);
    }
}
