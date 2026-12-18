//! Expressions, places (locations) and calls (`IR_SPEC.md` §5, §6.1, §6.7, IR-19, IR-20).

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    BinaryOp, Callee, CmpOp, Expr, ExprId, Fact, Location, NaryOp, OpKind, PinIn, PinOut,
    PseudoKind, Root, Scope, Sel, Severity, Sik, Type, UnaryOp, UnitKind, Widening,
};
use lp_model::scope::{GlobalKind, GlobalSymbol, Lookup, Param, fold_key};
use lp_st::TextRange;
use lp_st::ast::{self, AstNode};

use super::body::Lowerer;
use super::ctx::normalised_text;
use super::decls::const_literal;
use super::opaque;
use crate::literal::{self, RealWidth};
use crate::{address, builtins};

/// A resolved place (an lvalue).
#[derive(Debug, Clone)]
pub(crate) struct Place {
    pub loc: Location,
    /// Static type, when known.
    pub ty: Option<Type>,
    pub widen: BTreeSet<Widening>,
    /// Values a variable index depends on (address dependence, L-07).
    pub index_reads: Vec<ExprId>,
    /// Pointer values a dereference depends on.
    pub pointer_reads: Vec<ExprId>,
    /// `true` if the root is a resolved variable (not unresolved/non-place).
    pub resolved: bool,
    /// Proven range of the variable index, if any (L-19): the access may be lowered as one
    /// guarded access per element instead of widening to every element.
    pub ranged: Option<super::range::Ranged>,
}

impl Place {
    fn new(loc: Location, ty: Option<Type>) -> Self {
        Self {
            loc,
            ty,
            widen: BTreeSet::new(),
            index_reads: Vec::new(),
            pointer_reads: Vec::new(),
            resolved: true,
            ranged: None,
        }
    }

    fn unresolved(key: String, widening: Widening) -> Self {
        let mut p = Self::new(Location::pseudo(PseudoKind::Unresolved, key), None);
        p.widen.insert(widening);
        p.resolved = false;
        p
    }
}

/// What a call statement calls.
enum Target {
    /// FB instance call.
    Fb {
        fb: Sik,
        instance: Place,
        members: Option<Vec<Param>>,
    },
    /// System FB instance (stateful instruction).
    Sys {
        id: String,
        version: Fact<String>,
        instance: Place,
    },
    /// FC / function / program call without instance.
    Unit { sik: Sik, members: Vec<Param> },
    /// Side-effect-free standard function.
    Pure { id: String },
    /// Unknown callee.
    Unresolved {
        name: String,
        instance: Option<Place>,
    },
}

/// `true` if an expression denotes a location.
pub(crate) fn is_place_expr(e: &ast::Expr) -> bool {
    match e {
        ast::Expr::NameRef(_)
        | ast::Expr::LocalRef(_)
        | ast::Expr::Member(_)
        | ast::Expr::Index(_)
        | ast::Expr::Deref(_)
        | ast::Expr::AddressRef(_) => true,
        ast::Expr::Paren(p) => p.inner().is_some_and(|i| is_place_expr(&i)),
        _ => false,
    }
}

/// Significant tokens of a callee expression without separators (`#motors[1].sub`).
pub(crate) fn compact_text(node: &lp_st::SyntaxNode) -> String {
    super::ctx::significant_tokens(node)
        .iter()
        .map(|t| t.text().to_owned())
        .collect()
}

fn found(l: Lookup<'_, GlobalSymbol>) -> Option<&GlobalSymbol> {
    l.found()
}

impl Lowerer<'_, '_, '_, '_> {
    // ------------------------------------------------------------------ types

    /// The type a data block presents to member accesses.
    fn db_type(&self, sym: &GlobalSymbol) -> Option<Type> {
        let GlobalKind::DataBlock {
            based_on, members, ..
        } = &sym.kind
        else {
            return None;
        };
        if let Some(b) = based_on {
            if let Some(s) = found(self.u.scopes.block(b))
                && matches!(
                    s.kind,
                    GlobalKind::Block {
                        kind: UnitKind::Fb,
                        ..
                    }
                )
            {
                return Some(Type::FbInstance { fb: s.sik.clone() });
            }
            if let Some(s) = found(self.u.scopes.ty(b)) {
                return Some(Type::UserType { sik: s.sik.clone() });
            }
            if let Some(id) = builtins::system_type_key(b) {
                return Some(Type::SysInstance {
                    catalogue_id: id,
                    version: Fact::not_recorded(),
                    members: Vec::new(),
                    member_list_incomplete: true,
                });
            }
            return None;
        }
        // The DB's own members: referred to by SIK (`Scopes::members` reads them from the
        // symbol) instead of copying every member into a struct type on each access. The
        // type only steers member lookup and call targets in this crate; it is never
        // written to the IR. If the SIK leads to another symbol (conflicting definitions),
        // the members are copied as before.
        if self
            .u
            .scopes
            .by_sik(&sym.sik)
            .is_some_and(|s| std::ptr::eq(s, sym))
        {
            return Some(Type::UserType {
                sik: sym.sik.clone(),
            });
        }
        Some(Type::Struct {
            fields: members
                .iter()
                .map(|m| lp_ir::StructField {
                    name: m.name.clone(),
                    ty: m.ty.clone(),
                    start_value: None,
                    attributes: lp_ir::Attributes::new(),
                    comment: lp_ir::MultilingualText::new(),
                })
                .collect(),
        })
    }

    /// Members of a block (for formal parameter lookup).
    fn block_members(&self, sik: &Sik) -> Option<Vec<Param>> {
        match &self.u.scopes.by_sik(sik)?.kind {
            GlobalKind::Block { members, .. } => Some(members.clone()),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ names

    /// Resolves a base name. `hash` is `#name`; `quoted` is `"name"`.
    fn name_place(&mut self, name: &str, quoted: bool, hash: bool, range: TextRange) -> Place {
        if matches!(self.u.kind, UnitKind::Fc | UnitKind::Function)
            && fold_key(name) == fold_key(&self.u.name)
            && self.u.locals.locals.lookup(name).found().is_none()
            && let Some(sym) = self.u.locals.locals.lookup(builtins::RET_VAL).found()
        {
            // The function's own name is its return value, in every spelling: `Fc`, `"Fc"`
            // and the SCL local form `#Fc` (TIA Portal; UNVERIFIED, `DESIGN_NOTES.md` L-06).
            // No local of that name exists (checked above), so `#Fc` can name nothing else.
            return Place::new(Location::local(sym.name.clone(), &[]), Some(sym.ty.clone()));
        }
        if hash || !quoted || self.u.f.options.dialect == lp_st::Dialect::Iec61131 {
            match self.u.locals.locals.lookup(name) {
                Lookup::Exact(sym) | Lookup::Folded(sym) => {
                    let sym = sym.clone();
                    if sym.scope == Scope::GlobalTag {
                        // VAR_EXTERNAL / VAR_GLOBAL inside a unit: the global variable itself.
                        if let Some(t) = found(self.u.scopes.tag(&sym.name)) {
                            return Place::new(Location::decl(t.sik.clone(), &[]), Some(sym.ty));
                        }
                        return Place::unresolved(sym.name, Widening::UnresolvedSymbol);
                    }
                    return Place::new(Location::local(sym.name, &[]), Some(sym.ty));
                }
                Lookup::Ambiguous => {
                    self.u.diag(
                        "lower.ambiguous-name",
                        Severity::Warning,
                        format!("'{name}' matches several declarations that differ only in case"),
                        range,
                    );
                    return Place::unresolved(format!("#{name}"), Widening::UnresolvedSymbol);
                }
                Lookup::Missing => {}
            }
            if name.eq_ignore_ascii_case(builtins::ENO) {
                // ENO is implicit (IR-20); kept as an undeclared local (L-09).
                return Place::new(
                    Location::local(builtins::ENO, &[]),
                    Some(Type::elementary("BOOL")),
                );
            }
        }
        if !hash {
            if let Some(t) = found(self.u.scopes.tag(name)) {
                let ty = match &t.kind {
                    GlobalKind::Tag { ty, .. } => Some(ty.clone()),
                    _ => None,
                };
                return Place::new(Location::decl(t.sik.clone(), &[]), ty);
            }
            if let Some(b) = found(self.u.scopes.block(name))
                && matches!(b.kind, GlobalKind::DataBlock { .. })
            {
                let ty = self.db_type(b);
                return Place::new(Location::db(b.sik.clone(), &[]), ty);
            }
        }
        if quoted
            && !hash
            && let Some(sym) = self.u.locals.locals.lookup(name).found()
        {
            // `"member"` in a data block's start values, or a quoted local name that is not a
            // global (precedence of global over local quoted names: L-03).
            let sym = sym.clone();
            return Place::new(Location::local(sym.name, &[]), Some(sym.ty));
        }
        if !hash && !self.u.scopes.namespace().is_empty() && self.u.scopes.ambiguous_global(name) {
            self.u.diag(
                "lower.ambiguous-namespace",
                Severity::Warning,
                format!(
                    "'{name}' may denote a symbol of namespace '{}' or of another namespace; it \
                     is left unresolved (L-17)",
                    self.u.scopes.namespace()
                ),
                range,
            );
        }
        let shown = if hash {
            format!("#{name}")
        } else if quoted {
            format!("\"{name}\"")
        } else {
            name.to_owned()
        };
        Place::unresolved(shown, Widening::UnresolvedSymbol)
    }

    /// Spelling and type of a member of a type.
    fn member_of(&self, ty: Option<&Type>, name: &str) -> (String, Option<Type>) {
        let Some(ty) = ty else {
            return (name.to_owned(), None);
        };
        if let Type::SysInstance { members, .. } = ty {
            // System FB members: IEC pin names are upper case (UNVERIFIED for every vendor
            // instruction; the member list is usually not catalogued yet).
            let upper = name.to_ascii_uppercase();
            let t = members
                .iter()
                .find(|m| m.name == upper)
                .map(|m| m.ty.clone());
            return (upper, t);
        }
        match self.u.scopes.members(ty) {
            Some(m) => {
                let hit = m.iter().find(|(n, _)| *n == name).or_else(|| {
                    let mut it = m.iter().filter(|(n, _)| fold_key(n) == fold_key(name));
                    match (it.next(), it.next()) {
                        (Some(x), None) => Some(x),
                        _ => None,
                    }
                });
                match hit {
                    Some((n, t)) => ((*n).to_owned(), Some((*t).clone())),
                    None => (name.to_owned(), None),
                }
            }
            None => (name.to_owned(), None),
        }
    }

    /// Integer value of an index expression if it is constant.
    pub(crate) fn const_index(&self, e: &ast::Expr) -> Option<i64> {
        if let Some(c) = const_literal(e, RealWidth::Double)
            && let lp_ir::LiteralValue::Int(i) = c.literal.value
        {
            return i64::try_from(i).ok();
        }
        let (name, hash) = match e {
            ast::Expr::NameRef(n) if !n.is_quoted() => (n.text()?, false),
            ast::Expr::LocalRef(n) => (n.text()?, true),
            ast::Expr::Paren(p) => return self.const_index(&p.inner()?),
            _ => return None,
        };
        if let Some(sym) = self.u.locals.locals.lookup(&name).found() {
            return sym.int_value.and_then(|v| i64::try_from(v).ok());
        }
        if hash {
            return None;
        }
        match &found(self.u.scopes.tag(&name))?.kind {
            GlobalKind::Tag {
                constant: true,
                int_value: Some(v),
                ..
            } => i64::try_from(*v).ok(),
            _ => None,
        }
    }

    // ------------------------------------------------------------------ places

    #[allow(clippy::too_many_lines, clippy::many_single_char_names)] // one arm per syntax/op kind; splitting hides the mapping
    /// Resolves an expression used as a location.
    pub(crate) fn place(&mut self, e: &ast::Expr) -> Place {
        let range = e.syntax().text_range();
        match e {
            ast::Expr::NameRef(n) => {
                let name = n.text().unwrap_or_default();
                self.name_place(&name, n.is_quoted(), false, range)
            }
            ast::Expr::LocalRef(n) => {
                let name = n.text().unwrap_or_default();
                self.name_place(&name, false, true, range)
            }
            ast::Expr::Paren(p) => match p.inner() {
                Some(i) => self.place(&i),
                None => self.non_place(e),
            },
            ast::Expr::AddressRef(a) => {
                let text = a.token().map(|t| t.text().to_owned()).unwrap_or_default();
                self.address_place(&text)
            }
            ast::Expr::Member(m) => {
                let Some(base) = m.base() else {
                    return self.non_place(e);
                };
                let mut p = self.place(&base);
                match m.member() {
                    Some(ast::Expr::NameRef(n))
                        if n.token()
                            .is_some_and(|t| t.kind() == lp_st::SyntaxKind::DIRECT_ADDRESS) =>
                    {
                        let text = n.token().map(|t| t.text().to_owned()).unwrap_or_default();
                        Self::slice(&mut p, &text);
                    }
                    Some(ast::Expr::NameRef(n)) => {
                        let name = n.text().unwrap_or_default();
                        let (spelled, ty) = self.member_of(p.ty.as_ref(), &name);
                        p.loc = p.loc.with(Sel::Field(spelled));
                        p.ty = ty;
                    }
                    Some(ast::Expr::LocalRef(n)) => {
                        let name = n.text().unwrap_or_default();
                        let (spelled, ty) = self.member_of(p.ty.as_ref(), &name);
                        p.loc = p.loc.with(Sel::Field(spelled));
                        p.ty = ty;
                    }
                    Some(ast::Expr::AddressRef(a)) => {
                        let text = a.token().map(|t| t.text().to_owned()).unwrap_or_default();
                        Self::slice(&mut p, &text);
                    }
                    Some(other) => {
                        p.loc = p.loc.with(Sel::Field(normalised_text(other.syntax())));
                        p.widen
                            .insert(Widening::Other("member-expression".to_owned()));
                        p.ty = None;
                    }
                    None => {
                        p.widen.insert(Widening::Other("missing-member".to_owned()));
                        p.ty = None;
                    }
                }
                p
            }
            ast::Expr::Index(ix) => {
                let Some(base) = ix.base() else {
                    return self.non_place(e);
                };
                let mut p = self.place(&base);
                let indices = ix.indices();
                let consts: Vec<Option<i64>> =
                    indices.iter().map(|i| self.const_index(i)).collect();
                if !indices.is_empty() && consts.iter().all(Option::is_some) {
                    p.loc = p
                        .loc
                        .with(Sel::Elem(consts.into_iter().flatten().collect()));
                } else {
                    // A proven range (L-19) is only used on an otherwise exact place.
                    let facts = if p.widen.is_empty()
                        && p.pointer_reads.is_empty()
                        && p.index_reads.is_empty()
                        && p.resolved
                    {
                        self.index_facts(&indices, p.ty.as_ref())
                    } else {
                        None
                    };
                    let pos = p.loc.path.len();
                    p.loc = p.loc.with(Sel::AnyElem);
                    p.widen.insert(Widening::VariableIndex);
                    for i in &indices {
                        let v = self.expr(i);
                        p.index_reads.push(v);
                    }
                    p.ranged = facts.map(|(elements, tested, explanation)| super::range::Ranged {
                        pos,
                        elements,
                        tested,
                        indices: p.index_reads.clone(),
                        explanation,
                        range: ix.syntax().text_range(),
                    });
                }
                p.ty = match p.ty.take() {
                    Some(Type::Array { elem, .. }) => Some(*elem),
                    _ => None,
                };
                p
            }
            ast::Expr::Deref(d) => {
                let ptr = d.base().map(|b| self.expr(&b));
                let mut p = Place::new(Location::top(), None);
                p.widen.insert(Widening::PointerTarget);
                p.pointer_reads.extend(ptr);
                p
            }
            _ => self.non_place(e),
        }
    }

    /// Applies a slice access (`.%X3`, `.%B0`) to a place.
    fn slice(p: &mut Place, text: &str) {
        match address::parse_slice(text) {
            Some(address::Slice::Bit(n)) => {
                p.loc = p.loc.clone().with(Sel::Bit(n));
                p.ty = Some(Type::elementary("BOOL"));
            }
            Some(address::Slice::Part) => {
                // Byte/word slices have no selector in LPIR v1: the whole value is the
                // location (writes are partial, L-08).
                p.widen.insert(Widening::Other("partial-slice".to_owned()));
                p.ty = None;
            }
            None => {
                p.loc = p.loc.clone().with(Sel::Field(text.to_owned()));
                p.widen.insert(Widening::UnknownAddress);
                p.ty = None;
            }
        }
    }

    fn non_place(&mut self, e: &ast::Expr) -> Place {
        let mut p = Place::unresolved(
            normalised_text(e.syntax()),
            Widening::Other("non-place".to_owned()),
        );
        // The expression's own reads still count.
        let v = self.expr(e);
        p.index_reads.push(v);
        p
    }

    fn address_place(&mut self, text: &str) -> Place {
        match address::parse(text) {
            Some(a) => {
                let mut p = Place::new(
                    Location {
                        root: Root::Abs {
                            device: self.u.f.device.clone(),
                            area: a.area,
                            bit_offset: a.bit_offset,
                            bit_width: a.bit_width,
                        },
                        path: Vec::new(),
                    },
                    None,
                );
                if a.peripheral {
                    p.widen
                        .insert(Widening::Other("peripheral-access".to_owned()));
                }
                p
            }
            None => Place::unresolved(text.to_owned(), Widening::UnknownAddress),
        }
    }

    /// The value of a place.
    pub(crate) fn read_place(&mut self, p: &Place) -> ExprId {
        if let Some(alts) = self.ranged_alternatives(p) {
            // `Ite(i = k1, a[k1], Ite(i = k2, a[k2], ... a[kn]))` (L-19).
            self.pending_widen.extend(
                p.widen
                    .iter()
                    .filter(|w| **w != Widening::VariableIndex)
                    .cloned(),
            );
            let mut alts = alts.into_iter().rev();
            let mut v = match alts.next() {
                Some((loc, _)) => self.e(Expr::Read(loc)),
                None => self.tru(),
            };
            for (loc, cond) in alts {
                let then = self.e(Expr::Read(loc));
                v = self.e(Expr::Ite { cond, then, els: v });
            }
            return v;
        }
        self.pending_widen.extend(p.widen.iter().cloned());
        let base = self.e(Expr::Read(p.loc.clone()));
        let mut v = base;
        if !p.index_reads.is_empty() {
            let mut args = vec![base];
            args.extend(p.index_reads.iter().copied());
            v = self.e(Expr::PureCall {
                catalogue_id: "lp.index".to_owned(),
                args,
            });
        }
        if !p.pointer_reads.is_empty() {
            let mut inputs = vec![v];
            inputs.extend(p.pointer_reads.iter().copied());
            v = self.e(Expr::Opaque {
                reason: "pointer-target".to_owned(),
                inputs,
            });
        }
        v
    }

    /// Guard of a write to a place: `None` (TRUE) unless the address depends on values.
    pub(crate) fn place_guard(&mut self, p: &Place) -> Option<ExprId> {
        let mut inputs: Vec<ExprId> = p.index_reads.clone();
        inputs.extend(p.pointer_reads.iter().copied());
        if inputs.is_empty() {
            None
        } else {
            Some(self.e(Expr::Opaque {
                reason: "target-address".to_owned(),
                inputs,
            }))
        }
    }

    // ------------------------------------------------------------------ values

    pub(crate) fn binary(&mut self, op: ast::BinaryOp, l: ExprId, r: ExprId) -> ExprId {
        use ast::BinaryOp as B;
        let cmp = |op| Expr::Cmp { op, lhs: l, rhs: r };
        let bin = |op| Expr::Binary { op, lhs: l, rhs: r };
        let x = match op {
            B::And => return self.nary(NaryOp::And, l, r),
            B::Or => return self.nary(NaryOp::Or, l, r),
            B::Xor => return self.nary(NaryOp::Xor, l, r),
            B::Eq => cmp(CmpOp::Eq),
            B::Ne => cmp(CmpOp::Ne),
            B::Lt => cmp(CmpOp::Lt),
            B::Le => cmp(CmpOp::Le),
            B::Gt => cmp(CmpOp::Gt),
            B::Ge => cmp(CmpOp::Ge),
            B::Add => bin(BinaryOp::Add),
            B::Sub => bin(BinaryOp::Sub),
            B::Mul => bin(BinaryOp::Mul),
            B::Div => bin(BinaryOp::Div),
            B::Mod => bin(BinaryOp::Mod),
            B::Pow => bin(BinaryOp::Pow),
        };
        self.e(x)
    }

    /// Flattened n-ary Boolean operator: `a AND (b AND c)` = `AND(a, b, c)`.
    fn nary(&mut self, op: NaryOp, l: ExprId, r: ExprId) -> ExprId {
        let mut args = Vec::new();
        for x in [l, r] {
            match self.pool.get(x) {
                Some(Expr::Nary { op: o, args: inner }) if *o == op => {
                    args.extend(inner.iter().copied());
                }
                _ => args.push(x),
            }
        }
        self.e(Expr::Nary { op, args })
    }

    /// Lowers an expression to a value.
    pub(crate) fn expr(&mut self, e: &ast::Expr) -> ExprId {
        match e {
            ast::Expr::Literal(l) => {
                let Some(t) = l.token() else {
                    return self.opaque_expr("missing-literal", e);
                };
                let c = literal::convert(t.kind(), t.text(), RealWidth::Double);
                if let Some(problem) = c.problem {
                    self.u.diag(
                        "lower.literal",
                        Severity::Warning,
                        problem,
                        e.syntax().text_range(),
                    );
                }
                self.e(Expr::Const(c.literal))
            }
            ast::Expr::EnumValue(_) => match const_literal(e, RealWidth::Double) {
                Some(c) => self.e(Expr::Const(c.literal)),
                None => self.opaque_expr("enum-value", e),
            },
            ast::Expr::Paren(p) => match p.inner() {
                Some(i) => self.expr(&i),
                None => self.opaque_expr("missing-expression", e),
            },
            ast::Expr::Unary(u) => {
                if let Some(c) = const_literal(e, RealWidth::Double) {
                    return self.e(Expr::Const(c.literal));
                }
                let Some(operand) = u.operand() else {
                    return self.opaque_expr("missing-operand", e);
                };
                let v = self.expr(&operand);
                match u.op() {
                    Some(ast::UnaryOp::Not) => self.e(Expr::Unary {
                        op: UnaryOp::Not,
                        arg: v,
                    }),
                    Some(ast::UnaryOp::Neg) => self.e(Expr::Unary {
                        op: UnaryOp::Neg,
                        arg: v,
                    }),
                    Some(ast::UnaryOp::Plus) => v,
                    None => self.e(Expr::Opaque {
                        reason: "unknown-operator".to_owned(),
                        inputs: vec![v],
                    }),
                }
            }
            ast::Expr::Binary(b) => {
                let l = match b.lhs() {
                    Some(x) => self.expr(&x),
                    None => self.opaque_expr("missing-operand", e),
                };
                let r = match b.rhs() {
                    Some(x) => self.expr(&x),
                    None => self.opaque_expr("missing-operand", e),
                };
                match b.op() {
                    Some(op) => self.binary(op, l, r),
                    None => self.e(Expr::Opaque {
                        reason: "unknown-operator".to_owned(),
                        inputs: vec![l, r],
                    }),
                }
            }
            ast::Expr::Call(c) => self.call_expr(c),
            ast::Expr::NameRef(_)
            | ast::Expr::LocalRef(_)
            | ast::Expr::Member(_)
            | ast::Expr::Index(_)
            | ast::Expr::Deref(_)
            | ast::Expr::AddressRef(_) => {
                let p = self.place(e);
                self.read_place(&p)
            }
        }
    }

    fn opaque_expr(&mut self, reason: &str, e: &ast::Expr) -> ExprId {
        self.u.diag(
            "lower.opaque-expression",
            Severity::Warning,
            format!(
                "expression not understood ({reason}): {}",
                normalised_text(e.syntax())
            ),
            e.syntax().text_range(),
        );
        self.e(Expr::Opaque {
            reason: reason.to_owned(),
            inputs: Vec::new(),
        })
    }

    // ------------------------------------------------------------------ calls

    fn classify(&mut self, callee: &ast::Expr) -> Target {
        let range = callee.syntax().text_range();
        let (name, quoted) = match callee {
            ast::Expr::NameRef(n) => (n.text().unwrap_or_default(), n.is_quoted()),
            _ => (String::new(), false),
        };
        let is_name = matches!(callee, ast::Expr::NameRef(_));
        // 1. A variable (FB/system instance, instance DB).
        let var_first = !is_name
            || self.u.locals.locals.lookup(&name).found().is_some()
            || found(self.u.scopes.tag(&name)).is_some()
            || found(self.u.scopes.block(&name))
                .is_some_and(|b| matches!(b.kind, GlobalKind::DataBlock { .. }));
        let block = found(self.u.scopes.block(&name))
            .filter(|b| matches!(b.kind, GlobalKind::Block { .. }))
            .cloned();
        // 0. `"Db".CTU(...)`: an instruction called on a data block of an IEC instance type
        //    (`IEC_COUNTER`, `IEC_TIMER`, catalogue 2026.12.4, ADR-0054). The op names the
        //    called instruction's entry, so `.TON` -> `.TOF` stays a change; the instance is
        //    the data block itself.
        if let Some(t) = self.iec_method_call(callee) {
            return t;
        }
        if var_first {
            let p = self.place(callee);
            let callable = matches!(
                p.ty,
                Some(Type::FbInstance { .. } | Type::SysInstance { .. } | Type::Opaque { .. })
            );
            if p.resolved && !callable && is_name && block.is_some() {
                // A variable whose name also names a code block (case-insensitive match in
                // IEC ST): the call means the block.
            } else if p.resolved {
                return match p.ty.clone() {
                    Some(Type::FbInstance { fb }) => {
                        let members = self.block_members(&fb);
                        Target::Fb {
                            fb,
                            instance: p,
                            members,
                        }
                    }
                    Some(Type::SysInstance {
                        catalogue_id,
                        version,
                        ..
                    }) => Target::Sys {
                        // The op names the catalogue entry; the declared type name stays in
                        // the declaration's type (ADR-0057).
                        id: lp_ir::sys_entry_id(&catalogue_id).to_owned(),
                        version,
                        instance: p,
                    },
                    Some(Type::Opaque { reason }) => Target::Unresolved {
                        name: reason,
                        instance: Some(p),
                    },
                    _ => Target::Unresolved {
                        name: compact_text(callee.syntax()),
                        instance: Some(p),
                    },
                };
            }
            if !is_name {
                return Target::Unresolved {
                    name: compact_text(callee.syntax()),
                    instance: Some(p),
                };
            }
        }
        // 2. A code block of this file or of the externals.
        if let Some(b) = block
            && let GlobalKind::Block { kind, members } = &b.kind
        {
            if *kind == UnitKind::Fb {
                self.u.diag(
                    "lower.fb-without-instance",
                    Severity::Warning,
                    format!("function block '{name}' called without an instance"),
                    range,
                );
            }
            return Target::Unit {
                sik: b.sik.clone(),
                members: members.clone(),
            };
        }
        // 3. A standard function.
        if !quoted && let Some(id) = builtins::pure_function(&name) {
            return Target::Pure { id };
        }
        Target::Unresolved {
            name: if quoted { format!("\"{name}\"") } else { name },
            instance: None,
        }
    }

    #[allow(clippy::too_many_lines)] // one arm per syntax/op kind; splitting hides the mapping
    /// Lowers the arguments of a call against the callee's members.
    fn bindings(
        &mut self,
        call: &ast::CallExpr,
        members: Option<&[Param]>,
        upper_pins: bool,
    ) -> Bindings {
        let mut b = Bindings::default();
        let positional_formals: Vec<&Param> = members
            .map(|m| {
                m.iter()
                    .filter(|p| matches!(p.scope, Scope::Input | Scope::InOut | Scope::Output))
                    .collect()
            })
            .unwrap_or_default();
        let lookup = |name: &str| -> Option<Param> {
            let m = members?;
            m.iter()
                .find(|p| p.name == name)
                .or_else(|| {
                    let mut it = m.iter().filter(|p| fold_key(&p.name) == fold_key(name));
                    match (it.next(), it.next()) {
                        (Some(x), None) => Some(x),
                        _ => None,
                    }
                })
                .cloned()
        };
        let spell = |name: &str| {
            if upper_pins {
                name.to_ascii_uppercase()
            } else {
                name.to_owned()
            }
        };
        for (i, arg) in call.args().enumerate() {
            match arg {
                ast::Arg::Positional(p) => {
                    let Some(v) = p.value() else { continue };
                    if let Some(formal) = positional_formals.get(i) {
                        let formal = (*formal).clone();
                        self.bind_input(&mut b, &formal.name, Some(formal.scope), Some(&v));
                    } else {
                        {
                            if members.is_some() {
                                self.u.diag(
                                    "lower.extra-argument",
                                    Severity::Warning,
                                    "more positional arguments than parameters",
                                    p.syntax().text_range(),
                                );
                            }
                            b.widen.insert(Widening::DirectionUnknownPin);
                            self.bind_input(&mut b, &format!("${i}"), None, Some(&v));
                        }
                    }
                }
                ast::Arg::Named(n) => {
                    let name = n.name().and_then(|x| x.text()).unwrap_or_default();
                    if name.eq_ignore_ascii_case("EN") {
                        if let Some(v) = n.value() {
                            b.en = Some(self.expr(&v));
                        }
                        continue;
                    }
                    let formal = lookup(&name);
                    if formal.is_none() && !upper_pins {
                        b.widen.insert(Widening::DirectionUnknownPin);
                        if members.is_some() {
                            self.u.diag(
                                "lower.unknown-parameter",
                                Severity::Warning,
                                format!("'{name}' is not a parameter of the callee"),
                                n.syntax().text_range(),
                            );
                        }
                    }
                    let (key, scope) = match &formal {
                        Some(f) => (f.name.clone(), Some(f.scope)),
                        None => (spell(&name), None),
                    };
                    let scope = if upper_pins {
                        Some(Scope::Input)
                    } else {
                        scope
                    };
                    self.bind_input(&mut b, &key, scope, n.value().as_ref());
                }
                ast::Arg::Output(o) => {
                    let name = o.name().and_then(|x| x.text()).unwrap_or_default();
                    let key = if name.eq_ignore_ascii_case(builtins::ENO) {
                        builtins::ENO.to_owned()
                    } else if let Some(f) = lookup(&name) {
                        f.name
                    } else {
                        if members.is_some() {
                            self.u.diag(
                                "lower.unknown-parameter",
                                Severity::Warning,
                                format!("'{name}' is not a parameter of the callee"),
                                o.syntax().text_range(),
                            );
                        }
                        spell(&name)
                    };
                    let key = if o.is_negated() {
                        format!("NOT {key}")
                    } else {
                        key
                    };
                    let pin = match o.target() {
                        Some(t) => {
                            let p = self.place(&t);
                            b.absorb(self, &p);
                            PinOut::Loc(p.loc)
                        }
                        None => PinOut::NotSupplied,
                    };
                    b.outs.insert(key, pin);
                }
            }
        }
        b
    }

    /// Binds an input-side argument (`:=` or positional) by the formal's direction.
    fn bind_input(
        &mut self,
        b: &mut Bindings,
        key: &str,
        scope: Option<Scope>,
        v: Option<&ast::Expr>,
    ) {
        let Some(v) = v else {
            match scope {
                Some(Scope::InOut) => {
                    b.inouts.insert(key.to_owned(), PinOut::NotSupplied);
                }
                Some(Scope::Output) => {
                    b.outs.insert(key.to_owned(), PinOut::NotSupplied);
                }
                _ => {
                    b.ins.insert(key.to_owned(), PinIn::NotSupplied);
                }
            }
            return;
        };
        let place_like = is_place_expr(v);
        match scope {
            Some(Scope::Output) if place_like => {
                let p = self.place(v);
                b.absorb(self, &p);
                b.outs.insert(key.to_owned(), PinOut::Loc(p.loc));
            }
            // In/out, or unknown direction with a location: read and written (IR-19).
            Some(Scope::InOut) | None if place_like => {
                let p = self.place(v);
                b.absorb(self, &p);
                b.inouts.insert(key.to_owned(), PinOut::Loc(p.loc));
            }
            _ => {
                let x = self.expr(v);
                b.ins.insert(key.to_owned(), PinIn::Expr(x));
            }
        }
    }

    #[allow(clippy::too_many_lines)] // one arm per syntax/op kind; splitting hides the mapping
    /// Emits the op of a call; returns the op index, or the value for a pure function.
    fn call(&mut self, c: &ast::CallExpr, range: TextRange) -> CallResult {
        let Some(callee) = c.callee() else {
            return CallResult::Missing;
        };
        let mut target = self.classify(&callee);
        if let Target::Pure { id } = &target
            && let Some(why) = self.pure_call_unresolved(c, id)
        {
            // Not modelled as a pure value (L-09): an output argument other than a documented
            // `ENO` (ADR-0054: the write must not be lost), or a selector that may be
            // negative (ADR-0058, `MUX`: a negative selector changes an input tag).
            self.u.diag(
                "lower.pure-call-unresolved",
                Severity::Info,
                format!(
                    "standard function '{}' is lowered as an unresolved call: {why}",
                    compact_text(callee.syntax())
                ),
                range,
            );
            target = Target::Unresolved {
                name: compact_text(callee.syntax()),
                instance: None,
            };
        }
        match target {
            Target::Pure { id } => {
                let mut named: BTreeMap<String, ExprId> = BTreeMap::new();
                let mut positional = Vec::new();
                let mut eno_targets: Vec<ast::Expr> = Vec::new();
                for arg in c.args() {
                    match arg {
                        ast::Arg::Positional(p) => {
                            if let Some(v) = p.value() {
                                positional.push(self.expr(&v));
                            }
                        }
                        ast::Arg::Named(n) => {
                            let k = n
                                .name()
                                .and_then(|x| x.text())
                                .unwrap_or_default()
                                .to_ascii_uppercase();
                            let v = match n.value() {
                                Some(v) => self.expr(&v),
                                None => self.e(Expr::Opaque {
                                    reason: "not-supplied".to_owned(),
                                    inputs: Vec::new(),
                                }),
                            };
                            named.insert(k, v);
                        }
                        ast::Arg::Output(o) => {
                            // Only a documented `ENO` reaches here (`pure_call_unresolved`).
                            if let Some(t) = o.target() {
                                eno_targets.push(t);
                            }
                        }
                    }
                }
                let catalogue_id = if named.is_empty() {
                    id
                } else {
                    format!(
                        "{id}({})",
                        named.keys().cloned().collect::<Vec<_>>().join(",")
                    )
                };
                let mut args = positional;
                args.extend(named.into_values());
                for t in &eno_targets {
                    self.eno_write(&catalogue_id, &args, t, range);
                }
                CallResult::Value(self.e(Expr::PureCall { catalogue_id, args }))
            }
            Target::Sys {
                id,
                version,
                instance,
            } => CallResult::Op(self.sys_call(c, id, version, &instance, range)),
            Target::Fb {
                fb,
                instance,
                members,
            } => {
                let mut b = self.bindings(c, members.as_deref(), false);
                if members.is_none() {
                    b.widen.insert(Widening::DirectionUnknownPin);
                }
                b.absorb(self, &instance);
                let op = self.emit_call(
                    Callee::Unit(fb),
                    Some(instance.loc.clone()),
                    b,
                    &instance.widen,
                    range,
                );
                CallResult::Op(op)
            }
            Target::Unit { sik, members } => {
                let b = self.bindings(c, Some(&members), false);
                let op = self.emit_call(Callee::Unit(sik), None, b, &BTreeSet::new(), range);
                CallResult::Op(op)
            }
            Target::Unresolved { name, instance } => {
                let mut b = self.bindings(c, None, false);
                b.widen.insert(Widening::UnresolvedSymbol);
                let (loc, widen) = match instance {
                    Some(p) => {
                        b.absorb(self, &p);
                        (Some(p.loc.clone()), p.widen)
                    }
                    None => (None, BTreeSet::new()),
                };
                self.u.diag(
                    "lower.unresolved-callee",
                    Severity::Warning,
                    format!("callee '{name}' is not known; its effects are unknown (treat as Top)"),
                    range,
                );
                let op = self.emit_call(Callee::Unresolved(name), loc, b, &widen, range);
                CallResult::Op(op)
            }
        }
    }

    /// Why a call of the catalogue pure function `id` cannot be lowered as a pure value, or
    /// `None` if it can (L-09). Side-effect free apart from the type lookup of a selector.
    fn pure_call_unresolved(&mut self, c: &ast::CallExpr, id: &str) -> Option<String> {
        for a in c.args() {
            if let ast::Arg::Output(o) = a {
                let name = o.name().and_then(|x| x.text()).unwrap_or_default();
                if !name.eq_ignore_ascii_case(builtins::ENO) {
                    return Some(format!("output argument '{name}' of a standard function"));
                }
                if !builtins::pure_function_has_eno(id) {
                    return Some("its ENO output is not documented in the catalogue".to_owned());
                }
            }
        }
        if let Some(k) = builtins::negative_selector(id) {
            let sel = c.args().enumerate().find_map(|(i, a)| match a {
                ast::Arg::Named(n)
                    if n.name()
                        .and_then(|x| x.text())
                        .is_some_and(|t| t.eq_ignore_ascii_case(k)) =>
                {
                    n.value()
                }
                ast::Arg::Positional(p) if i == 0 => p.value(),
                _ => None,
            });
            if !sel.as_ref().is_some_and(|e| self.never_negative(e)) {
                return Some(format!(
                    "'{k}' may be negative (not a non-negative constant or an unsigned integer \
                     operand), and the vendor help says a negative '{k}' changes a tag given \
                     at the input parameters (ADR-0058)"
                ));
            }
        }
        // `MUX` without `INELSE`: the vendor SCL page says the function value is "invalid"
        // when `K` is outside the available inputs and `INELSE` is not used, without saying
        // what the target then holds. A pure value would kill the target's old value, so the
        // call stays unresolved (ADR-0058, lead decision 2).
        if id.split(':').next() == Some("siemens.mux")
            && !c.args().any(|a| {
                matches!(a, ast::Arg::Named(n) if n
                    .name()
                    .and_then(|x| x.text())
                    .is_some_and(|t| t.eq_ignore_ascii_case("INELSE")))
            })
        {
            return Some(
                "no 'INELSE' argument: the vendor help says the function value is invalid when \
                 'K' is outside the available inputs and 'INELSE' is not used (ADR-0058)"
                    .to_owned(),
            );
        }
        None
    }

    /// `true` if `e` is a non-negative integer constant or a plain operand (names and members,
    /// no index or pointer) of an unsigned integer type. Diagnostics of the lookup are dropped:
    /// the argument is lowered (and diagnosed) once, later.
    fn never_negative(&mut self, e: &ast::Expr) -> bool {
        fn plain(e: &ast::Expr) -> bool {
            match e {
                ast::Expr::NameRef(_) | ast::Expr::LocalRef(_) => true,
                ast::Expr::Paren(p) => p.inner().is_some_and(|i| plain(&i)),
                ast::Expr::Member(m) => {
                    m.base().is_some_and(|b| plain(&b))
                        && matches!(
                            m.member(),
                            Some(ast::Expr::NameRef(_) | ast::Expr::LocalRef(_))
                        )
                }
                _ => false,
            }
        }
        if let Some(v) = self.const_index(e) {
            return v >= 0;
        }
        if !plain(e) {
            return false;
        }
        let n = self.u.diags.len();
        let p = self.place(e);
        self.u.diags.truncate(n);
        p.resolved
            && p.widen.is_empty()
            && matches!(
                p.ty,
                Some(Type::Elementary {
                    kind: lp_ir::ElementaryKind::Uint,
                    ..
                })
            )
    }

    /// `ENO => t` on a documented pure function (catalogue `2026.12.5`, ADR-0058): `t` is
    /// written with a value that depends on every argument (`EN` included when named) and on
    /// the old `t` (whether and when the function writes it is UNVERIFIED, so `t` may keep its
    /// value). Emitted before the statement that uses the function value. The op takes a copy
    /// of the pending widening (the arguments' reads) plus the target's own.
    fn eno_write(&mut self, catalogue_id: &str, args: &[ExprId], t: &ast::Expr, range: TextRange) {
        let p = self.place(t);
        let mut inputs = args.to_vec();
        inputs.push(self.e(Expr::Read(p.loc.clone())));
        let value = self.e(Expr::Opaque {
            reason: format!("eno:{catalogue_id}"),
            inputs,
        });
        let guard = self.place_guard(&p);
        let saved = self.pending_widen.clone();
        self.pending_widen.extend(p.widen.iter().cloned());
        self.emit(
            OpKind::Assign {
                target: p.loc,
                value,
            },
            guard,
            range,
        );
        self.pending_widen = saved;
    }

    /// `<base>.<METHOD>` where `<base>` is a plain name of an IEC instance type and `METHOD`
    /// an instruction documented for that type ([`builtins::iec_instance_method`]).
    fn iec_method_call(&mut self, callee: &ast::Expr) -> Option<Target> {
        let ast::Expr::Member(m) = callee else {
            return None;
        };
        let base = m.base()?;
        if !matches!(base, ast::Expr::NameRef(_) | ast::Expr::LocalRef(_)) {
            return None;
        }
        let Some(ast::Expr::NameRef(n)) = m.member() else {
            return None;
        };
        let method = n.text()?;
        // A plain name creates no expressions; only diagnostics, dropped when this is not
        // the form (the caller resolves the callee again).
        let mark = self.u.diags.len();
        let p = self.place(&base);
        if let Some(Type::SysInstance {
            catalogue_id,
            version,
            ..
        }) = &p.ty
            && p.resolved
            && let Some(id) =
                builtins::iec_instance_method(lp_ir::sys_entry_id(catalogue_id), &method)
        {
            return Some(Target::Sys {
                id: id.to_owned(),
                version: version.clone(),
                instance: p,
            });
        }
        self.u.diags.truncate(mark);
        None
    }

    /// A call of a system instance (`DESIGN_NOTES.md` L-09): the catalogue entry of the
    /// instance type decides between a *Stateful* op, an *Edge* op (`R_TRIG`/`F_TRIG`,
    /// `IR_SPEC.md` §6.5) and a widened *Stateful* op (`known-name-unverified`).
    fn sys_call(
        &mut self,
        c: &ast::CallExpr,
        id: String,
        version: Fact<String>,
        instance: &Place,
        range: TextRange,
    ) -> u32 {
        let mut b = self.bindings(c, None, true);
        b.absorb(self, instance);
        let guard = b.guard(self);
        let mut widen: BTreeSet<Widening> = b.widen.clone();
        widen.extend(instance.widen.iter().cloned());
        let kind = builtins::sys_call(&id, version.value().map(String::as_str));
        if let builtins::SysCall::Edge {
            edge,
            input,
            output,
            coarse,
        } = &kind
            && b.inouts.is_empty()
            && b.ins.keys().all(|k| k == input)
            && b.outs.keys().all(|k| k == output)
        {
            let value = match b.ins.get(input) {
                Some(PinIn::Expr(e)) => *e,
                _ => self.e(Expr::Opaque {
                    reason: format!("not-supplied:{input}"),
                    inputs: Vec::new(),
                }),
            };
            self.pending_widen.extend(widen.iter().cloned());
            if *coarse {
                self.pending_widen.insert(Widening::CatalogueDefault);
            }
            let op = self.emit(
                OpKind::Edge {
                    edge: *edge,
                    input: value,
                    mem: instance.loc.clone(),
                    out: None,
                },
                guard,
                range,
            );
            // `Q => x`: copy-out of the edge result, guarded like the call (IR-20).
            if let Some(PinOut::Loc(target)) = b.outs.get(output) {
                let r = self.e(Expr::OpResult {
                    op,
                    pin: output.clone(),
                });
                self.pending_widen.extend(widen.iter().cloned());
                self.emit(
                    OpKind::Assign {
                        target: target.clone(),
                        value: r,
                    },
                    guard,
                    range,
                );
            }
            return op;
        }
        match kind {
            builtins::SysCall::Stateful { coarse } | builtins::SysCall::Edge { coarse, .. } => {
                if coarse || matches!(kind, builtins::SysCall::Edge { .. }) {
                    // An edge FB called with other pins than its input and output: kept as
                    // one stateful op on the instance, coarse.
                    widen.insert(Widening::CatalogueDefault);
                }
            }
            builtins::SysCall::Unverified => {
                widen.insert(Widening::Other("unverified-semantics".to_owned()));
                self.u.diag(
                    "lower.unverified-instruction",
                    Severity::Warning,
                    format!(
                        "instruction '{id}' is known only by name (or this version is not covered); modelled as opaque (every output depends on every input)"
                    ),
                    range,
                );
            }
        }
        self.pending_widen.extend(widen);
        let mut out_bind = b.outs;
        out_bind.extend(b.inouts);
        self.emit(
            OpKind::Stateful {
                catalogue_id: id,
                version,
                instance: instance.loc.clone(),
                in_bind: b.ins,
                out_bind,
            },
            guard,
            range,
        )
    }

    fn emit_call(
        &mut self,
        callee: Callee,
        instance: Option<Location>,
        b: Bindings,
        widen: &BTreeSet<Widening>,
        range: TextRange,
    ) -> u32 {
        let en = match b.en {
            Some(e) => e,
            None => self.tru(),
        };
        let guard = if b.address_reads.is_empty() {
            None
        } else {
            let inputs = b.address_reads.clone();
            Some(self.e(Expr::Opaque {
                reason: "target-address".to_owned(),
                inputs,
            }))
        };
        self.pending_widen.extend(b.widen.iter().cloned());
        self.pending_widen.extend(widen.iter().cloned());
        self.emit(
            OpKind::Call {
                callee,
                instance,
                in_bind: b.ins,
                inout_bind: b.inouts,
                out_bind: b.outs,
                en,
            },
            guard,
            range,
        )
    }

    /// A call statement.
    pub(crate) fn call_stmt(&mut self, c: &ast::CallExpr, range: TextRange) {
        match self.call(c, range) {
            CallResult::Op(_) => {}
            CallResult::Value(v) => opaque::discarded(self, v, c.syntax(), "discarded-result"),
            CallResult::Missing => opaque::opaque_stmt(self, c.syntax(), "call without callee"),
        }
    }

    /// A call inside an expression: the op is emitted first (hoisted), its result is the value.
    fn call_expr(&mut self, c: &ast::CallExpr) -> ExprId {
        let range = c.syntax().text_range();
        match self.call(c, range) {
            CallResult::Value(v) => v,
            CallResult::Op(op) => self.e(Expr::OpResult {
                op,
                pin: builtins::RET_VAL.to_owned(),
            }),
            CallResult::Missing => self.e(Expr::Opaque {
                reason: "missing-callee".to_owned(),
                inputs: Vec::new(),
            }),
        }
    }
}

enum CallResult {
    Op(u32),
    Value(ExprId),
    Missing,
}

#[derive(Default)]
struct Bindings {
    ins: BTreeMap<String, PinIn>,
    inouts: BTreeMap<String, PinOut>,
    outs: BTreeMap<String, PinOut>,
    en: Option<ExprId>,
    widen: BTreeSet<Widening>,
    /// Values that select a written location (variable indices, pointers).
    address_reads: Vec<ExprId>,
}

impl Bindings {
    fn absorb(&mut self, _l: &Lowerer<'_, '_, '_, '_>, p: &Place) {
        self.widen.extend(p.widen.iter().cloned());
        self.address_reads.extend(p.index_reads.iter().copied());
        self.address_reads.extend(p.pointer_reads.iter().copied());
    }

    /// Guard of a stateful op: `EN` and the address dependence.
    fn guard(&self, l: &mut Lowerer<'_, '_, '_, '_>) -> Option<ExprId> {
        let addr = if self.address_reads.is_empty() {
            None
        } else {
            Some(l.e(Expr::Opaque {
                reason: "target-address".to_owned(),
                inputs: self.address_reads.clone(),
            }))
        };
        match (self.en, addr) {
            (None, None) => None,
            (Some(e), None) | (None, Some(e)) => Some(e),
            (Some(a), Some(b)) => Some(l.e(Expr::Nary {
                op: NaryOp::And,
                args: vec![a, b],
            })),
        }
    }
}
