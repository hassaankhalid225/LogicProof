//! Types, declarations and initial values (`IR_SPEC.md` §4.7, §4.8, IR-30).

use std::collections::BTreeMap;

use lp_canon::{Object, Value, to_canonical_string};
use lp_ir::{
    AbsAddress, ArrayDim, AttrClass, Attributes, Declaration, Fact, Form, Literal, PointerKind,
    Safety, Scope, Severity, Sik, StructField, ToCanonical, Type,
};
use lp_model::scope::{GlobalKind, GlobalScope, GlobalSymbol, Lookup, fold_key};
use lp_st::TextRange;
use lp_st::ast::{self, AstNode};

use super::ctx::{FileCx, key, normalised_text, short_digest};
use crate::literal::{self, Converted, RealWidth};
use crate::namespace::NamespacedScope;
use crate::{address, builtins};

/// Attribute recording the target type of a pointer/reference declaration (the LPIR v1
/// `Pointer` type has no target; `DESIGN_NOTES.md` L-11).
pub(crate) const ATTR_POINTER_TARGET: &str = "lp.pointer.target";
/// Attribute recording the section keyword of a global-variable entry in an interface.
pub(crate) const ATTR_SECTION: &str = "lp.section";
/// Attribute marking a declaration without a name (keyed by its address).
pub(crate) const ATTR_UNNAMED: &str = "lp.decl.unnamed";
/// Attribute recording raw pragma content that is not `name := value`.
pub(crate) const ATTR_PRAGMA_RAW: &str = "lp.pragma.raw";

/// Global names visible while lowering one unit of a file: the file's own symbols first, then
/// the caller-supplied symbols of other files, seen from the unit's namespace
/// (`crate::namespace`, `DESIGN_NOTES.md` L-17).
pub(crate) struct Scopes<'s> {
    pub file: &'s GlobalScope,
    pub ext: &'s GlobalScope,
    view: NamespacedScope<'s>,
}

impl<'s> Scopes<'s> {
    pub(crate) fn new(file: &'s GlobalScope, ext: &'s GlobalScope, namespace: &str) -> Self {
        Self {
            file,
            ext,
            view: NamespacedScope::new(vec![file, ext], namespace),
        }
    }
    pub(crate) fn block(&self, name: &str) -> Lookup<'s, GlobalSymbol> {
        self.view.block(name)
    }
    pub(crate) fn ty(&self, name: &str) -> Lookup<'s, GlobalSymbol> {
        self.view.ty(name)
    }
    pub(crate) fn tag(&self, name: &str) -> Lookup<'s, GlobalSymbol> {
        self.view.tag(name)
    }
    /// The namespace names are resolved from (`""` for the root namespace).
    pub(crate) fn namespace(&self) -> &str {
        self.view.namespace()
    }
    /// `true` if a global lookup of `name` is ambiguous (L-03 letter case, L-17 namespaces).
    pub(crate) fn ambiguous_global(&self, name: &str) -> bool {
        [self.tag(name), self.block(name)]
            .iter()
            .any(|l| matches!(l, Lookup::Ambiguous))
    }
    /// A global symbol by SIK (file first).
    pub(crate) fn by_sik(&self, sik: &Sik) -> Option<&'s GlobalSymbol> {
        for scope in [self.file, self.ext] {
            for table in [&scope.blocks, &scope.types, &scope.tags] {
                if let Some(s) = table.iter().find(|s| &s.sik == sik) {
                    return Some(s);
                }
            }
        }
        None
    }

    /// Members of a type, for type-directed spelling of member names.
    pub(crate) fn members(&self, ty: &Type) -> Option<Vec<(String, Type)>> {
        match ty {
            Type::Struct { fields } => Some(
                fields
                    .iter()
                    .map(|f| (f.name.clone(), f.ty.clone()))
                    .collect(),
            ),
            Type::UserType { sik } | Type::FbInstance { fb: sik } => {
                match &self.by_sik(sik)?.kind {
                    GlobalKind::Type { ty } => self.members(ty),
                    GlobalKind::Block { members, .. } => Some(
                        members
                            .iter()
                            .map(|p| (p.name.clone(), p.ty.clone()))
                            .collect(),
                    ),
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

/// Strips one level of `'…'` or `"…"` from a pragma value, so `'TRUE'` and `"TRUE"` are equal.
pub(crate) fn pragma_value(raw: &str) -> String {
    let t = raw.trim();
    for q in ['\'', '"'] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return t[1..t.len() - 1].to_owned();
        }
    }
    t.to_owned()
}

/// Pragmas written on their own before a declaration inside a section or struct (the SIMATIC
/// SD layout `{ S7_SetPoint := "True" }` on the line above `x : Bool;`). They belong to the
/// declaration that follows; without this they were dropped silently (IR-08).
pub(crate) fn leading_pragmas(decl: &lp_st::SyntaxNode) -> impl Iterator<Item = ast::Pragma> {
    let mut found = Vec::new();
    let mut prev = decl.prev_sibling();
    while let Some(n) = prev {
        match ast::Pragma::cast(n.clone()) {
            Some(p) => found.push(p),
            None => break,
        }
        prev = n.prev_sibling();
    }
    found.reverse();
    found.into_iter()
}

/// Adds pragma entries as attributes of class `unknown` (no attribute-class table exists yet;
/// `lp-ir` Q-5: unclassified attributes are inserted as unknown, so a change is reported).
pub(crate) fn pragma_attrs(pragmas: impl Iterator<Item = ast::Pragma>, attrs: &mut Attributes) {
    for p in pragmas {
        for e in p.entries() {
            if let Some(name) = e.name().and_then(|n| n.text()) {
                attrs.insert(name, pragma_value(&e.value_text()), AttrClass::Unknown);
            }
        }
        if p.has_raw_items() {
            let prev = attrs.get(ATTR_PRAGMA_RAW).map(|a| a.value.clone());
            let text = normalised_text(p.syntax());
            let value = match prev {
                Some(prev) => format!("{prev} {text}"),
                None => text,
            };
            attrs.insert(ATTR_PRAGMA_RAW, value, AttrClass::Unknown);
        }
    }
}

/// Converts a constant expression (literal, signed literal, parenthesised literal, enum value).
pub(crate) fn const_literal(e: &ast::Expr, width: RealWidth) -> Option<Converted> {
    match e {
        ast::Expr::Literal(l) => {
            let t = l.token()?;
            Some(literal::convert(t.kind(), t.text(), width))
        }
        ast::Expr::Paren(p) => const_literal(&p.inner()?, width),
        ast::Expr::Unary(u) => {
            let inner = const_literal(&u.operand()?, width)?;
            match u.op()? {
                ast::UnaryOp::Plus => Some(inner),
                ast::UnaryOp::Neg => Some(Converted {
                    literal: literal::negate(&inner.literal)?,
                    problem: inner.problem,
                }),
                ast::UnaryOp::Not => None,
            }
        }
        ast::Expr::EnumValue(v) => Some(Converted {
            literal: Literal::raw(normalised_text(v.syntax()).replace(' ', ""), None)
                .with_spelling(v.syntax().text().to_string()),
            problem: None,
        }),
        _ => None,
    }
}

/// The real width of an initialiser for a declared type.
pub(crate) fn real_width(ty: &Type) -> RealWidth {
    match ty {
        Type::Elementary { name, .. } if name.eq_ignore_ascii_case("REAL") => RealWidth::Single,
        _ => RealWidth::Double,
    }
}

/// Lowers types and declarations of one unit (or of the file's global sections).
pub(crate) struct DeclCx<'f, 'a, 's> {
    pub f: &'f FileCx<'a>,
    pub scopes: &'f Scopes<'s>,
    /// Constant integer values visible for array bounds (folded name → value).
    pub consts: BTreeMap<String, i128>,
    pub unit: Option<Sik>,
    pub diags: Vec<lp_ir::Diagnostic>,
}

impl DeclCx<'_, '_, '_> {
    fn warn(&mut self, code: &str, message: String, range: TextRange) {
        let d = self
            .f
            .diag(code, Severity::Warning, message, range, self.unit.as_ref());
        self.diags.push(d);
    }

    fn broken_decl(&mut self, range: TextRange) {
        let d = self.f.diag(
            "lower.opaque-declaration",
            Severity::Blocking,
            "declaration has syntax errors; its type is opaque",
            range,
            self.unit.as_ref(),
        );
        self.diags.push(d);
    }

    /// Integer value of a constant expression: literal, signed literal, or a named constant.
    pub(crate) fn const_int(&self, e: &ast::Expr) -> Option<i128> {
        if let Some(c) = const_literal(e, RealWidth::Double)
            && let lp_ir::LiteralValue::Int(i) = c.literal.value
        {
            return Some(i);
        }
        let name = match e {
            ast::Expr::NameRef(n) => n.text()?,
            ast::Expr::LocalRef(n) => n.text()?,
            ast::Expr::Paren(p) => return self.const_int(&p.inner()?),
            _ => return None,
        };
        if let Some(v) = self.consts.get(&fold_key(&name)) {
            return Some(*v);
        }
        match self.scopes.tag(&name).found()?.kind {
            GlobalKind::Tag {
                constant: true,
                int_value: Some(v),
                ..
            } => Some(v),
            _ => None,
        }
    }

    /// Resolves a named type (`IR_SPEC.md` §4.8, IR-10).
    pub(crate) fn named_type(&self, name: &str, quoted: bool) -> Type {
        if !quoted {
            if builtins::is_elementary(name) {
                return Type::elementary(name);
            }
            if let Some(kind) = builtins::pointer_kind(name) {
                return Type::Pointer { kind };
            }
        }
        if let Some(sym) = self.scopes.ty(name).found() {
            return Type::UserType {
                sik: sym.sik.clone(),
            };
        }
        if let Some(sym) = self.scopes.block(name).found()
            && let GlobalKind::Block {
                kind: lp_ir::UnitKind::Fb,
                ..
            } = sym.kind
        {
            return Type::FbInstance {
                fb: sym.sik.clone(),
            };
        }
        if !quoted && let Some(id) = builtins::system_type(name) {
            return Type::SysInstance {
                catalogue_id: id,
                version: Fact::not_recorded(),
                members: Vec::new(),
                member_list_incomplete: true,
            };
        }
        let shown = if quoted {
            format!("\"{name}\"")
        } else {
            name.to_owned()
        };
        Type::Opaque {
            reason: format!("unresolved-type:{shown}"),
        }
    }

    #[allow(clippy::too_many_lines)] // one arm per syntax/op kind; splitting hides the mapping
    /// Lowers a type reference. Extra attributes (pointer targets) are added to `attrs`.
    pub(crate) fn ty(&mut self, t: Option<ast::TypeRef>, attrs: &mut Attributes) -> Type {
        let Some(t) = t else {
            return Type::Opaque {
                reason: "missing-type".to_owned(),
            };
        };
        match t {
            ast::TypeRef::Named(n) => self.named_type(&n.text(), n.is_quoted()),
            ast::TypeRef::String(s) => {
                let kw = s
                    .syntax()
                    .children_with_tokens()
                    .filter_map(rowan::NodeOrToken::into_token)
                    .find(|t| !t.kind().is_trivia())
                    .map_or_else(|| "STRING".to_owned(), |t| t.text().to_owned());
                match s.length().and_then(|l| self.const_int(&l)) {
                    Some(n) => Type::elementary(format!("{kw}[{n}]")),
                    None => Type::Opaque {
                        reason: format!("string-length:{}", normalised_text(s.syntax())),
                    },
                }
            }
            ast::TypeRef::Array(a) => {
                let mut dims = Vec::new();
                for d in a.dims() {
                    if d.is_star() {
                        dims.push(ArrayDim::Variable);
                        continue;
                    }
                    let lo = d.lower().and_then(|e| self.const_int(&e));
                    let hi = d.upper().and_then(|e| self.const_int(&e));
                    match (
                        lo.and_then(|v| i64::try_from(v).ok()),
                        hi.and_then(|v| i64::try_from(v).ok()),
                    ) {
                        (Some(lo), Some(hi)) => dims.push(ArrayDim::Fixed { lo, hi }),
                        _ => {
                            return Type::Opaque {
                                reason: format!("array-bounds:{}", normalised_text(a.syntax())),
                            };
                        }
                    }
                }
                let mut inner = Attributes::new();
                let elem = self.ty(a.element(), &mut inner);
                for (k, v) in inner.0 {
                    attrs.insert(format!("{k}[]"), v.value, v.class);
                }
                Type::Array {
                    dims,
                    elem: Box::new(elem),
                }
            }
            ast::TypeRef::Struct(s) => Type::Struct {
                fields: self.struct_fields(&s),
            },
            ast::TypeRef::Enum(e) => {
                let mut text = String::from("enum:");
                if let Some(b) = e.base() {
                    text.push_str(&b.text());
                }
                text.push('(');
                for (i, v) in e.variants().enumerate() {
                    if i > 0 {
                        text.push(',');
                    }
                    text.push_str(&v.name().and_then(|n| n.text()).unwrap_or_default());
                    if let Some(val) = v.value() {
                        text.push_str(":=");
                        match self.const_int(&val) {
                            Some(n) => text.push_str(&n.to_string()),
                            None => text.push_str(&normalised_text(val.syntax())),
                        }
                    }
                }
                text.push(')');
                Type::Opaque { reason: text }
            }
            ast::TypeRef::Subrange(s) => {
                let bound = |e: Option<ast::Expr>| {
                    e.map(|e| {
                        self.const_int(&e)
                            .map_or_else(|| normalised_text(e.syntax()), |v| v.to_string())
                    })
                    .unwrap_or_default()
                };
                Type::Opaque {
                    reason: format!(
                        "subrange:{}({}..{})",
                        s.base().map(|b| b.text()).unwrap_or_default(),
                        bound(s.lower()),
                        bound(s.upper())
                    ),
                }
            }
            ast::TypeRef::Pointer(p) => {
                let mut inner = Attributes::new();
                let target = self.ty(p.target(), &mut inner);
                attrs.insert(ATTR_POINTER_TARGET, type_text(&target), AttrClass::Semantic);
                Type::Pointer {
                    kind: PointerKind::Pointer,
                }
            }
            ast::TypeRef::Ref(p) => {
                let mut inner = Attributes::new();
                let target = self.ty(p.target(), &mut inner);
                attrs.insert(ATTR_POINTER_TARGET, type_text(&target), AttrClass::Semantic);
                Type::Pointer {
                    kind: PointerKind::RefTo,
                }
            }
        }
    }

    /// Struct members in order.
    pub(crate) fn struct_fields(&mut self, s: &ast::StructType) -> Vec<StructField> {
        let mut fields = Vec::new();
        for d in s.members() {
            let broken = self.f.errors.decls.contains(&key(d.syntax().text_range()));
            let mut attrs = Attributes::new();
            pragma_attrs(leading_pragmas(d.syntax()).chain(d.pragmas()), &mut attrs);
            let ty = if broken {
                self.broken_decl(d.syntax().text_range());
                Type::Opaque {
                    reason: format!("parse-failure:{}", short_digest(d.syntax())),
                }
            } else {
                self.ty(d.ty(), &mut attrs)
            };
            let start = self.start_value(d.initializer(), &ty, d.syntax().text_range());
            for name in d.names().filter_map(|n| n.text()) {
                fields.push(StructField {
                    name,
                    ty: ty.clone(),
                    start_value: start.clone(),
                    attributes: attrs.clone(),
                    comment: lp_ir::MultilingualText::new(),
                });
            }
        }
        fields
    }

    fn elem_type(ty: &Type) -> Type {
        match ty {
            Type::Array { elem, .. } => (**elem).clone(),
            _ => Type::Opaque {
                reason: "unknown".to_owned(),
            },
        }
    }

    fn field_type(&self, ty: &Type, name: &str) -> Type {
        self.scopes
            .members(ty)
            .and_then(|m| {
                m.iter()
                    .find(|(n, _)| n == name)
                    .or_else(|| m.iter().find(|(n, _)| fold_key(n) == fold_key(name)))
                    .map(|(_, t)| t.clone())
            })
            .unwrap_or(Type::Opaque {
                reason: "unknown".to_owned(),
            })
    }

    fn init_value(&mut self, init: &ast::Initializer, ty: &Type) -> Value {
        match init {
            ast::Initializer::Expr(e) => {
                if let Some(c) = const_literal(e, real_width(ty)) {
                    if let Some(p) = &c.problem {
                        self.warn("lower.literal", p.clone(), e.syntax().text_range());
                    }
                    c.literal.to_canonical(Form::Semantic)
                } else {
                    let mut o = Object::new();
                    o.insert("k", "expr");
                    o.insert("text", normalised_text(e.syntax()));
                    Value::Object(o)
                }
            }
            ast::Initializer::Array(a) => {
                let elem = Self::elem_type(ty);
                let mut items = Vec::new();
                for el in a.elements() {
                    match el {
                        ast::ArrayInitElement::Value(v) => items.push(self.init_value(&v, &elem)),
                        ast::ArrayInitElement::Repeat(r) => {
                            let mut o = Object::new();
                            o.insert("k", "repeat");
                            let n = r
                                .count()
                                .and_then(|t| literal::parse_int(t.text()))
                                .map_or_else(|| "?".to_owned(), |n| n.to_string());
                            o.insert("n", n);
                            if let Some(v) = r.value() {
                                o.insert("v", self.init_value(&v, &elem));
                            }
                            items.push(Value::Object(o));
                        }
                    }
                }
                let mut o = Object::new();
                o.insert("k", "array");
                o.insert("items", Value::Array(items));
                Value::Object(o)
            }
            ast::Initializer::Struct(s) => {
                let mut fields = Object::new();
                for f in s.fields() {
                    let name = f.name().and_then(|n| n.text()).unwrap_or_default();
                    let fty = self.field_type(ty, &name);
                    let spelled = self
                        .scopes
                        .members(ty)
                        .and_then(|m| {
                            m.iter()
                                .find(|(n, _)| fold_key(n) == fold_key(&name))
                                .map(|(n, _)| n.clone())
                        })
                        .unwrap_or(name);
                    let v = f.value().map_or(Value::Null, |v| self.init_value(&v, &fty));
                    fields.insert(spelled, v);
                }
                let mut o = Object::new();
                o.insert("k", "struct");
                o.insert("fields", Value::Object(fields));
                Value::Object(o)
            }
        }
    }

    /// The start value of a declaration (`IR_SPEC.md` §4.7, IR-31: absent stays absent).
    pub(crate) fn start_value(
        &mut self,
        init: Option<ast::Initializer>,
        ty: &Type,
        range: TextRange,
    ) -> Option<Fact<Literal>> {
        let init = init?;
        match &init {
            ast::Initializer::Expr(e) => {
                if let Some(c) = const_literal(e, real_width(ty)) {
                    if let Some(p) = c.problem {
                        self.warn("lower.literal", p, e.syntax().text_range());
                    }
                    Some(Fact::exported(c.literal))
                } else {
                    self.warn(
                        "lower.non-literal-initializer",
                        "initial value is not a literal; kept as unknown with its text".to_owned(),
                        range,
                    );
                    Some(Fact::unknown(format!(
                        "non-literal:{}",
                        normalised_text(e.syntax())
                    )))
                }
            }
            ast::Initializer::Array(_) | ast::Initializer::Struct(_) => {
                let v = self.init_value(&init, ty);
                Some(Fact::exported(
                    Literal::raw(to_canonical_string(&v), Some("AGGREGATE"))
                        .with_spelling(init.syntax().text().to_string()),
                ))
            }
        }
    }

    /// Lowers one variable section into declarations.
    pub(crate) fn section(
        &mut self,
        section: &ast::VarSection,
        scope: Scope,
        safety: &Safety,
        out: &mut Vec<Declaration>,
    ) {
        let constant = section.is_constant();
        let retentive = if section.is_retain() {
            Some(true)
        } else if section.is_non_retain() {
            Some(false)
        } else {
            None
        };
        for d in section.decls() {
            let range = d.syntax().text_range();
            let broken = self.f.errors.decls.contains(&key(range));
            let mut attrs = Attributes::new();
            pragma_attrs(leading_pragmas(d.syntax()).chain(d.pragmas()), &mut attrs);
            let ty = if broken {
                self.broken_decl(range);
                Type::Opaque {
                    reason: format!("parse-failure:{}", short_digest(d.syntax())),
                }
            } else {
                self.ty(d.ty(), &mut attrs)
            };
            let start = self.start_value(d.initializer(), &ty, range);
            let address = d.address().map(|t| match address::parse(t.text()) {
                Some(a) => Fact::exported(AbsAddress {
                    area: a.area,
                    bit_offset: a.bit_offset,
                    bit_width: a.bit_width,
                }),
                None => Fact::unknown(format!("undecoded-address:{}", t.text())),
            });
            let ty = with_lib_version(ty, &attrs);
            let mut names: Vec<String> = d.names().filter_map(|n| n.text()).collect();
            if names.is_empty() {
                // `AT %IX0.0 : BOOL;` without a name (IEC): keyed by its address as written
                // (`DESIGN_NOTES.md` L-15); without an address it cannot be referenced.
                if let Some(a) = d.address() {
                    names.push(a.text().to_owned());
                    attrs.insert(ATTR_UNNAMED, "true", AttrClass::Semantic);
                } else {
                    let msg = "declaration without a name is ignored".to_owned();
                    self.diags.push(self.f.diag(
                        "lower.unnamed-declaration",
                        Severity::Warning,
                        msg,
                        range,
                        self.unit.as_ref(),
                    ));
                }
            }
            for text in names {
                let mut decl = Declaration::new(text, scope, ty.clone());
                decl.constant = constant || scope == Scope::Constant;
                if let Some(r) = retentive {
                    decl.retentive = Fact::exported(r);
                }
                decl.start_value.clone_from(&start);
                decl.address.clone_from(&address);
                decl.attributes = attrs.clone();
                decl.safety = safety.clone();
                decl.provenance = vec![self.f.sref(range, self.unit.as_ref(), None)];
                out.push(decl);
            }
        }
    }
}

/// Uses a `LibVersion` member attribute as the version of a system instance type.
fn with_lib_version(ty: Type, attrs: &Attributes) -> Type {
    match ty {
        Type::SysInstance {
            catalogue_id,
            version,
            members,
            member_list_incomplete,
        } => {
            let version = match (attrs.get("LibVersion"), version) {
                (Some(a), Fact::Unknown { .. }) => Fact::exported(a.value.clone()),
                (_, v) => v,
            };
            Type::SysInstance {
                catalogue_id,
                version,
                members,
                member_list_incomplete,
            }
        }
        other => other,
    }
}

/// Canonical text of a type, for attributes.
pub(crate) fn type_text(ty: &Type) -> String {
    to_canonical_string(&ty.to_canonical(Form::Semantic))
}

/// Pre-scans constant sections for integer values (array bounds may use them).
pub(crate) fn constant_ints(
    sections: impl Iterator<Item = ast::VarSection>,
) -> BTreeMap<String, i128> {
    let mut out = BTreeMap::new();
    for s in sections {
        if !s.is_constant() {
            continue;
        }
        for d in s.decls() {
            let Some(ast::Initializer::Expr(e)) = d.initializer() else {
                continue;
            };
            let Some(c) = const_literal(&e, RealWidth::Double) else {
                continue;
            };
            if let lp_ir::LiteralValue::Int(v) = c.literal.value {
                for n in d.names().filter_map(|n| n.text()) {
                    out.entry(fold_key(&n)).or_insert(v);
                }
            }
        }
    }
    out
}
