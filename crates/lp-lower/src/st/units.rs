//! The file driver: names, interfaces, bodies (see the module documentation of `st`).

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    AttrClass, Attributes, Body, ContentStatus, Declaration, Diagnostic, Fact, Language,
    OpaqueBody, OpaqueReason, Protection, Safety, Scope, Severity, Sik, Type, Unit, UnitKind,
};
use lp_model::scope::{
    ATTR_DB_BASED_ON, ATTR_TYPE_DEF, GlobalKind, GlobalScope, GlobalSymbol, InsertOutcome,
    UnitScope,
};
use lp_st::ast::{self, AstNode};
use lp_st::{Dialect, Entry, ParseOptions, SyntaxKind, SyntaxNode, TextRange};

use super::body::{self, UnitCx};
use super::ctx::{ErrorMap, FileCx, key, normalised_text, short_digest};
use super::decls::{DeclCx, Scopes, const_literal, constant_ints, pragma_attrs, type_text};
use super::opaque;
use super::{LoweredFile, StOptions, TextOrigin, UnparsedRegion};
use crate::builtins;
use crate::lines::LineIndex;
use crate::literal::RealWidth;
use crate::namespace::qualified;

/// Attribute set when a variable section could not be parsed completely.
pub(crate) const ATTR_INTERFACE_PARSE_FAILURE: &str = "lp.interface.parse_failure";
/// Attribute set on a data/type unit whose own syntax is broken.
pub(crate) const ATTR_UNIT_PARSE_FAILURE: &str = "lp.unit.parse_failure";
/// Prefix of data-block start-value attributes (`BEGIN` section).
pub(crate) const ATTR_INIT_PREFIX: &str = "init:";

/// Registers a lowered unit in a global scope (namespaced units under their qualified name,
/// `crate::namespace`).
pub(crate) fn register_unit(scope: &mut GlobalScope, unit: &Unit) -> InsertOutcome {
    crate::namespace::register_unit(scope, unit)
}

/// One top-level item with its pass-1 identity. `ns` is the namespace of the item (`""` for
/// the root namespace).
enum Planned {
    Pou {
        pou: ast::Pou,
        name: String,
        sik: Sik,
        kind: UnitKind,
        ns: String,
    },
    Type {
        def: ast::TypeDef,
        name: String,
        sik: Sik,
        ns: String,
    },
    Globals(ast::VarSection),
}

impl Planned {
    fn ns(&self) -> &str {
        match self {
            Self::Pou { ns, .. } | Self::Type { ns, .. } => ns,
            Self::Globals(_) => "",
        }
    }
}

/// Pass 1 state: the plan and the unit keys seen so far.
struct Collect<'c, 'a> {
    f: &'c FileCx<'a>,
    out: &'c mut LoweredFile,
    plan: Vec<Planned>,
    seen_units: BTreeSet<Sik>,
}

impl Collect<'_, '_> {
    /// Plans the items among `children` (the root's or a namespace block's) in namespace `ns`.
    fn items(&mut self, children: impl Iterator<Item = SyntaxNode>, ns: &str) {
        let f = self.f;
        for child in children {
            if child.kind() == SyntaxKind::ERROR {
                unparsed(f, self.out, &child, "parse-failure");
                continue;
            }
            let Some(item) = ast::Item::cast(child.clone()) else {
                continue;
            };
            match item {
                ast::Item::Pou(pou) => {
                    let Some(name) = pou.name().and_then(|n| n.text()) else {
                        unparsed(f, self.out, &child, "missing-unit-name");
                        continue;
                    };
                    let sik = Sik::siemens_unit(&f.device, ns, &name);
                    if !self.seen_units.insert(sik.clone()) {
                        unparsed(f, self.out, &child, "duplicate-unit");
                        continue;
                    }
                    let kind = pou_kind(&pou, f.options.dialect);
                    self.plan.push(Planned::Pou {
                        pou,
                        name,
                        sik,
                        kind,
                        ns: ns.to_owned(),
                    });
                }
                ast::Item::TypeDecl(td) => {
                    if f.errors.units.contains(&key(td.syntax().text_range())) {
                        // Errors between type definitions: keep the definitions that parsed.
                        unparsed(f, self.out, &child, "type-block-parse-failure");
                    }
                    for def in td.defs() {
                        let Some(name) = def.name().and_then(|n| n.text()) else {
                            unparsed(f, self.out, def.syntax(), "missing-type-name");
                            continue;
                        };
                        let sik = Sik::namespaced_type(&f.device, ns, &name);
                        if !self.seen_units.insert(sik.clone()) {
                            unparsed(f, self.out, def.syntax(), "duplicate-type");
                            continue;
                        }
                        self.plan.push(Planned::Type {
                            def,
                            name,
                            sik,
                            ns: ns.to_owned(),
                        });
                    }
                }
                ast::Item::VarSection(s) if ns.is_empty() => self.plan.push(Planned::Globals(s)),
                ast::Item::VarSection(_) => {
                    // Global variables have no namespace in LPIR (`Sik::tag`); a guessed key
                    // could merge two variables (L-17).
                    unparsed(f, self.out, &child, "namespace-globals");
                }
                ast::Item::Namespace(block) => self.namespace(&block),
                ast::Item::Pragma(p) => {
                    // A pragma between units: kept as a file-level warning, never dropped
                    // silently.
                    self.out.diagnostics.push(f.diag(
                        "lower.file-pragma",
                        Severity::Warning,
                        format!("pragma outside any unit: {}", normalised_text(p.syntax())),
                        p.syntax().text_range(),
                        None,
                    ));
                }
            }
        }
    }

    /// A `NAMESPACE` block: its path is absolute (it replaces `StOptions::namespace`). Without
    /// a well-formed path the content is not lowered (no guessed namespace).
    fn namespace(&mut self, block: &ast::NamespaceDecl) {
        match block.name().and_then(|n| n.path()) {
            Some(path) => self.items(block.syntax().children(), &path),
            None => unparsed(self.f, self.out, block.syntax(), "namespace-parse-failure"),
        }
    }
}

fn pou_kind(pou: &ast::Pou, dialect: Dialect) -> UnitKind {
    match pou.kind() {
        ast::PouKind::Function if dialect == Dialect::Iec61131 => UnitKind::Function,
        ast::PouKind::Function => UnitKind::Fc,
        ast::PouKind::FunctionBlock => UnitKind::Fb,
        ast::PouKind::Program => UnitKind::Program,
        ast::PouKind::OrganizationBlock => UnitKind::Ob,
        ast::PouKind::DataBlock => UnitKind::GlobalDb,
    }
}

/// Body language of a dialect.
pub(crate) fn language(dialect: Dialect) -> Language {
    if dialect == Dialect::Iec61131 {
        Language::St
    } else {
        Language::Scl
    }
}

fn convert_parse_diag(f: &FileCx<'_>, d: &lp_st::Diagnostic) -> Diagnostic {
    let severity = match d.severity() {
        lp_st::Severity::Error => Severity::Blocking,
        lp_st::Severity::Warning => Severity::Warning,
    };
    f.diag(d.code().as_str(), severity, d.message(), d.range(), None)
}

/// The DB a `DATA_BLOCK` is based on, as written.
fn based_on(pou: &ast::Pou) -> Option<(String, bool)> {
    match pou.data_block_type()? {
        ast::TypeRef::Named(n) => Some((n.text(), n.is_quoted())),
        // An inline `STRUCT`: its members are the DB's members (see `lower_interface`).
        ast::TypeRef::Struct(_) => None,
        other => Some((normalised_text(other.syntax()), false)),
    }
}

#[allow(clippy::too_many_lines)] // one arm per syntax/op kind; splitting hides the mapping
/// Lowers one file.
pub(crate) fn lower_file(
    bytes: &[u8],
    origin: &TextOrigin,
    options: &StOptions,
    externals: &GlobalScope,
) -> LoweredFile {
    let popts = ParseOptions::new(options.dialect).with_limits(options.limits);
    let parse = lp_st::parse_bytes(bytes, &popts, Entry::SourceFile);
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
    let mut out = LoweredFile {
        units: Vec::new(),
        tags: BTreeMap::new(),
        diagnostics: parse
            .diagnostics()
            .iter()
            .map(|d| convert_parse_diag(&f, d))
            .collect(),
        unparsed: Vec::new(),
        lossless: parse.is_lossless(),
    };

    if text.is_empty() && !bytes.is_empty() {
        // Nothing was parsed (invalid UTF-8 or a resource limit): the whole file is unparsed.
        let range = TextRange::empty(0.into());
        out.diagnostics.push(f.diag(
            "lower.unparsed",
            Severity::Blocking,
            "the file was not parsed; it is listed as one unparsed region",
            range,
            None,
        ));
        let hex = lp_canon::sha256(bytes).to_hex();
        out.unparsed.push(UnparsedRegion {
            reason: "not-parsed".to_owned(),
            source: f.sref(range, None, None),
            digest: hex.get(..16).unwrap_or(&hex).to_owned(),
        });
    }

    // ---------------------------------------------------------------- pass 1: names
    let mut pre = GlobalScope::new();
    let mut collect = Collect {
        f: &f,
        out: &mut out,
        plan: Vec::new(),
        seen_units: BTreeSet::new(),
    };
    collect.items(root.children(), &options.namespace);
    let mut plan = collect.plan;
    // Placeholder symbols (kinds only) so that pass 2 can resolve every name of the file.
    for p in &plan {
        match p {
            Planned::Pou {
                name,
                sik,
                kind,
                ns,
                ..
            } => {
                pre.blocks.insert(GlobalSymbol {
                    name: qualified(ns, name),
                    sik: sik.clone(),
                    kind: GlobalKind::Block {
                        kind: *kind,
                        members: Vec::new(),
                    },
                });
            }
            Planned::Type { name, sik, ns, .. } => {
                pre.types.insert(GlobalSymbol {
                    name: qualified(ns, name),
                    sik: sik.clone(),
                    kind: GlobalKind::Type {
                        ty: Type::Opaque {
                            reason: "pending".to_owned(),
                        },
                    },
                });
            }
            Planned::Globals(s) => {
                for d in s.decls() {
                    let int_value = match d.initializer() {
                        Some(ast::Initializer::Expr(e)) if s.is_constant() => {
                            const_literal(&e, RealWidth::Double).and_then(|c| {
                                match c.literal.value {
                                    lp_ir::LiteralValue::Int(i) => Some(i),
                                    _ => None,
                                }
                            })
                        }
                        _ => None,
                    };
                    for n in d.names().filter_map(|n| n.text()) {
                        pre.tags.insert(GlobalSymbol {
                            sik: Sik::tag(&f.device, &n),
                            name: n,
                            kind: GlobalKind::Tag {
                                ty: Type::Opaque {
                                    reason: "pending".to_owned(),
                                },
                                constant: s.is_constant(),
                                int_value,
                            },
                        });
                    }
                }
            }
        }
    }
    // Data block kinds: instance DB if based on a function block.
    let mut db_kinds: BTreeMap<Sik, (UnitKind, Option<String>)> = BTreeMap::new();
    for p in &plan {
        if let Planned::Pou {
            pou, sik, kind, ns, ..
        } = p
            && *kind == UnitKind::GlobalDb
        {
            let base = based_on(pou);
            let scopes = Scopes::new(&pre, externals, ns);
            let is_fb = base.as_ref().is_some_and(|(b, _)| {
                matches!(
                    scopes.block(b).found().map(|s| &s.kind),
                    Some(GlobalKind::Block {
                        kind: UnitKind::Fb,
                        ..
                    })
                )
            });
            let kind = if is_fb {
                UnitKind::InstanceDb
            } else {
                UnitKind::GlobalDb
            };
            db_kinds.insert(sik.clone(), (kind, base.map(|b| b.0)));
        }
    }
    for p in &mut plan {
        if let Planned::Pou { sik, kind, .. } = p
            && let Some((k, _)) = db_kinds.get(sik)
        {
            *kind = *k;
        }
    }
    let pre = rebuild_with_db_kinds(&pre, &db_kinds);

    // ---------------------------------------------------------------- pass 2: interfaces
    let mut full = GlobalScope::new();
    let mut units: Vec<(Unit, Option<ast::Pou>)> = Vec::new();
    {
        for p in &plan {
            let scopes = Scopes::new(&pre, externals, p.ns());
            match p {
                Planned::Type {
                    def, name, sik, ns, ..
                } => {
                    let (unit, ty) = lower_type_def(&f, &scopes, def, name, sik, ns);
                    full.types.insert(GlobalSymbol {
                        name: qualified(ns, name),
                        sik: sik.clone(),
                        kind: GlobalKind::Type { ty },
                    });
                    units.push((unit, None));
                }
                Planned::Globals(s) => {
                    lower_globals(&f, &scopes, s, &mut out, &mut full);
                }
                Planned::Pou {
                    pou,
                    name,
                    sik,
                    kind,
                    ns,
                } => {
                    let mut unit = lower_interface(&f, &scopes, pou, name, sik, *kind, &db_kinds);
                    unit.namespace = (!ns.is_empty()).then(|| ns.clone());
                    units.push((unit, Some(pou.clone())));
                }
            }
        }
    }
    for (u, _) in &units {
        if u.kind != UnitKind::Udt {
            register_unit(&mut full, u);
        }
    }

    // ---------------------------------------------------------------- pass 3: bodies
    for (mut unit, pou) in units {
        if let Some(pou) = pou {
            let scopes = Scopes::new(&full, externals, unit.namespace.as_deref().unwrap_or(""));
            lower_unit_body(&f, &scopes, &pou, &mut unit);
        }
        out.units.push(unit);
    }
    out
}

fn rebuild_with_db_kinds(
    pre: &GlobalScope,
    db_kinds: &BTreeMap<Sik, (UnitKind, Option<String>)>,
) -> GlobalScope {
    let mut out = GlobalScope::new();
    for s in pre.blocks.iter() {
        let mut s = s.clone();
        if let Some((kind, based_on)) = db_kinds.get(&s.sik) {
            s.kind = GlobalKind::DataBlock {
                kind: *kind,
                based_on: based_on.clone(),
                members: Vec::new(),
            };
        }
        out.blocks.insert(s);
    }
    for s in pre.types.iter() {
        out.types.insert(s.clone());
    }
    for s in pre.tags.iter() {
        out.tags.insert(s.clone());
    }
    out
}

fn unparsed(f: &FileCx<'_>, out: &mut LoweredFile, node: &SyntaxNode, reason: &str) {
    let range = node.text_range();
    out.diagnostics.push(f.diag(
        "lower.unparsed",
        Severity::Blocking,
        format!("text not lowered ({reason}); it is listed as an unparsed region"),
        range,
        None,
    ));
    out.unparsed.push(UnparsedRegion {
        reason: reason.to_owned(),
        source: f.sref(range, None, None),
        digest: short_digest(node),
    });
}

/// Attribute class of a header attribute (`TITLE` goes to the unit title).
fn header_class(key: &str) -> AttrClass {
    match key.to_ascii_uppercase().as_str() {
        "VERSION" | "AUTHOR" | "FAMILY" | "NAME" => AttrClass::Presentation,
        _ => AttrClass::Unknown,
    }
}

fn header_attrs(
    attrs: &mut Attributes,
    title: &mut lp_ir::MultilingualText,
    items: impl Iterator<Item = ast::HeaderAttr>,
) {
    for h in items {
        let Some(k) = h.key() else { continue };
        let k = k.text().to_owned();
        let v = h.value_text();
        if k.eq_ignore_ascii_case("TITLE") {
            title.0.insert("und".to_owned(), v);
        } else {
            attrs.insert(
                format!("header:{}", k.to_ascii_uppercase()),
                v,
                header_class(&k),
            );
        }
    }
}

fn lower_type_def(
    f: &FileCx<'_>,
    scopes: &Scopes<'_>,
    def: &ast::TypeDef,
    name: &str,
    sik: &Sik,
    ns: &str,
) -> (Unit, Type) {
    let mut unit = Unit::new(sik.clone(), UnitKind::Udt, name);
    if !ns.is_empty() {
        unit.namespace = Some(ns.to_owned());
    }
    unit.language = Fact::exported(Language::Data);
    unit.protection = Fact::exported(Protection::None);
    unit.provenance = vec![f.sref(def.syntax().text_range(), Some(sik), None)];
    header_attrs(&mut unit.attributes, &mut unit.title, def.header_attrs());
    let mut dcx = DeclCx {
        f,
        scopes,
        consts: BTreeMap::new(),
        unit: Some(sik.clone()),
        diags: Vec::new(),
    };
    let broken = f.errors.units.contains(&key(def.syntax().text_range()));
    let mut type_attrs = Attributes::new();
    let ty = match def.ty() {
        Some(ast::TypeRef::Struct(s)) => {
            let fields = dcx.struct_fields(&s);
            for field in &fields {
                let mut d = Declaration::new(field.name.clone(), Scope::Static, field.ty.clone());
                d.start_value.clone_from(&field.start_value);
                d.attributes = field.attributes.clone();
                unit.interface.push(d);
            }
            Type::Struct { fields }
        }
        other => {
            let ty = dcx.ty(other, &mut type_attrs);
            unit.attributes
                .insert(ATTR_TYPE_DEF, type_text(&ty), AttrClass::Semantic);
            ty
        }
    };
    for (k, v) in type_attrs.0 {
        unit.attributes.insert(k, v.value, v.class);
    }
    if broken {
        unit.attributes.insert(
            ATTR_UNIT_PARSE_FAILURE,
            short_digest(def.syntax()),
            AttrClass::Unknown,
        );
        dcx.diags.push(f.diag(
            "lower.opaque-unit",
            Severity::Blocking,
            "type definition has syntax errors; its members may be incomplete",
            def.syntax().text_range(),
            Some(sik),
        ));
    }
    unit.diagnostics = dcx.diags;
    (unit, ty)
}

fn lower_globals(
    f: &FileCx<'_>,
    scopes: &Scopes<'_>,
    s: &ast::VarSection,
    out: &mut LoweredFile,
    full: &mut GlobalScope,
) {
    let mut dcx = DeclCx {
        f,
        scopes,
        consts: constant_ints(std::iter::once(s.clone())),
        unit: None,
        diags: Vec::new(),
    };
    let scope = if s.is_constant() {
        Scope::Constant
    } else {
        Scope::GlobalTag
    };
    let mut decls = Vec::new();
    dcx.section(s, scope, &Safety::not_recorded(), &mut decls);
    if f.errors.sections.contains(&key(s.syntax().text_range())) {
        dcx.diags.push(f.diag(
            "lower.opaque-section",
            Severity::Blocking,
            "global variable section has syntax errors; declarations may be missing",
            s.syntax().text_range(),
            None,
        ));
    }
    for d in decls {
        let sik = Sik::tag(&f.device, &d.name);
        if out.tags.contains_key(&sik) {
            dcx.diags.push(f.diag(
                "lower.duplicate-tag",
                Severity::Blocking,
                format!(
                    "global variable '{}' is declared twice; the first one is kept",
                    d.name
                ),
                s.syntax().text_range(),
                None,
            ));
            continue;
        }
        full.add_tag(sik.clone(), &d);
        out.tags.insert(sik, d);
    }
    out.diagnostics.extend(dcx.diags);
}

fn section_scope(kind: Option<ast::VarSectionKind>, unit: UnitKind, constant: bool) -> Scope {
    use ast::VarSectionKind as K;
    if constant {
        return Scope::Constant;
    }
    if matches!(unit, UnitKind::GlobalDb | UnitKind::InstanceDb) {
        return Scope::DbMember;
    }
    match kind {
        Some(K::Input) => Scope::Input,
        Some(K::Output) => Scope::Output,
        Some(K::InOut) => Scope::InOut,
        Some(K::Temp) => Scope::Temp,
        Some(K::Stat) => Scope::Static,
        Some(K::Global | K::External) => Scope::GlobalTag,
        Some(K::Var) | None => match unit {
            UnitKind::Fc | UnitKind::Function => Scope::Temp,
            _ => Scope::Static,
        },
    }
}

#[allow(clippy::too_many_lines)] // one arm per syntax/op kind; splitting hides the mapping
fn lower_interface(
    f: &FileCx<'_>,
    scopes: &Scopes<'_>,
    pou: &ast::Pou,
    name: &str,
    sik: &Sik,
    kind: UnitKind,
    db_kinds: &BTreeMap<Sik, (UnitKind, Option<String>)>,
) -> Unit {
    let mut unit = Unit::new(sik.clone(), kind, name);
    let is_db = matches!(kind, UnitKind::GlobalDb | UnitKind::InstanceDb);
    unit.language = Fact::exported(if is_db {
        Language::Data
    } else {
        language(f.options.dialect)
    });
    unit.provenance = vec![f.sref(pou.syntax().text_range(), Some(sik), None)];
    header_attrs(&mut unit.attributes, &mut unit.title, pou.header_attrs());
    let mut protected = false;
    for flag in pou.header_flags() {
        if let Some(t) = flag.token() {
            let word = t.text().to_ascii_uppercase();
            protected |= word == "KNOW_HOW_PROTECT";
            unit.attributes
                .insert(format!("flag:{word}"), "true", AttrClass::Unknown);
        }
    }
    // A source text is readable, so the unit is not protected unless the header says so
    // (the effect of `KNOW_HOW_PROTECT` in a source file is UNVERIFIED; recorded as written).
    unit.protection = Fact::exported(if protected {
        Protection::KnowHowProtected
    } else {
        Protection::None
    });
    pragma_attrs(pou.pragmas(), &mut unit.attributes);
    if let Some((_, Some(base))) = db_kinds.get(sik) {
        unit.attributes
            .insert(ATTR_DB_BASED_ON, base.clone(), AttrClass::Semantic);
    } else if is_db && let Some((b, _)) = based_on(pou) {
        unit.attributes
            .insert(ATTR_DB_BASED_ON, b, AttrClass::Semantic);
    }

    let mut dcx = DeclCx {
        f,
        scopes,
        consts: constant_ints(pou.var_sections()),
        unit: Some(sik.clone()),
        diags: Vec::new(),
    };
    if is_db && let Some(ast::TypeRef::Struct(st)) = pou.data_block_type() {
        for field in dcx.struct_fields(&st) {
            let mut d = Declaration::new(field.name, Scope::DbMember, field.ty);
            d.start_value = field.start_value;
            d.attributes = field.attributes;
            d.provenance = vec![f.sref(st.syntax().text_range(), Some(sik), None)];
            unit.interface.push(d);
        }
    }
    for s in pou.var_sections() {
        let scope = section_scope(s.kind(), kind, s.is_constant());
        let start = unit.interface.len();
        dcx.section(&s, scope, &Safety::not_recorded(), &mut unit.interface);
        let quals = s.word_qualifiers();
        if !quals.is_empty() {
            for d in unit.interface.get_mut(start..).into_iter().flatten() {
                d.attributes
                    .insert("lp.section.qualifiers", quals.join(" "), AttrClass::Unknown);
            }
        }
        if s.kind() == Some(ast::VarSectionKind::External) {
            for d in unit.interface.get_mut(start..).into_iter().flatten() {
                d.attributes.insert(
                    super::decls::ATTR_SECTION,
                    "VAR_EXTERNAL",
                    AttrClass::Semantic,
                );
            }
        }
        if f.errors.sections.contains(&key(s.syntax().text_range())) {
            let prev = unit
                .attributes
                .get(ATTR_INTERFACE_PARSE_FAILURE)
                .map(|a| format!("{} ", a.value))
                .unwrap_or_default();
            unit.attributes.insert(
                ATTR_INTERFACE_PARSE_FAILURE,
                format!("{prev}{}", short_digest(s.syntax())),
                AttrClass::Unknown,
            );
            dcx.diags.push(f.diag(
                "lower.opaque-section",
                Severity::Blocking,
                "variable section has syntax errors; declarations may be missing",
                s.syntax().text_range(),
                Some(sik),
            ));
        }
    }
    if matches!(kind, UnitKind::Fc | UnitKind::Function) {
        let mut attrs = Attributes::new();
        let ty = match pou.return_type() {
            Some(t) => dcx.ty(Some(t), &mut attrs),
            None => Type::elementary("VOID"),
        };
        let is_void =
            matches!(&ty, Type::Elementary { name, .. } if name.eq_ignore_ascii_case("VOID"));
        if !is_void {
            let mut d = Declaration::new(builtins::RET_VAL, Scope::Return, ty);
            d.attributes = attrs;
            d.provenance = vec![f.sref(pou.syntax().text_range(), Some(sik), None)];
            unit.interface.push(d);
        }
    }
    let (_, clashes) = UnitScope::from_interface(&unit.interface);
    for (n, outcome) in clashes {
        let (sev, what) = match outcome {
            InsertOutcome::Duplicate => (Severity::Blocking, "is declared twice"),
            _ => (
                Severity::Warning,
                "differs from another declaration only in letter case",
            ),
        };
        dcx.diags.push(f.diag(
            "lower.name-clash",
            sev,
            format!("'{n}' {what}"),
            pou.syntax().text_range(),
            Some(sik),
        ));
    }
    unit.diagnostics = dcx.diags;
    unit
}

/// Pass 3 for one POU: body (code units) or start values (data blocks).
fn lower_unit_body(f: &FileCx<'_>, scopes: &Scopes<'_>, pou: &ast::Pou, unit: &mut Unit) {
    let range = pou.syntax().text_range();
    let broken = f.errors.units.contains(&key(range));
    let is_db = matches!(unit.kind, UnitKind::GlobalDb | UnitKind::InstanceDb);
    let mut ucx = UnitCx::new(f, scopes, unit);
    if is_db {
        if let Some(b) = pou.body() {
            body::lower_db_init(&mut ucx, &b, &mut unit.attributes);
        }
        if broken {
            unit.attributes.insert(
                ATTR_UNIT_PARSE_FAILURE,
                short_digest(pou.syntax()),
                AttrClass::Unknown,
            );
            ucx.diags.push(f.diag(
                "lower.opaque-unit",
                Severity::Blocking,
                "data block has syntax errors outside its declarations",
                range,
                Some(&unit.sik),
            ));
        }
    } else if broken {
        let operands = opaque::operand_set(&ucx, pou.syntax());
        ucx.diags.push(f.diag(
            "lower.opaque-unit",
            Severity::Blocking,
            "unit has syntax errors outside statements and declarations; its body is opaque",
            range,
            Some(&unit.sik),
        ));
        unit.body = Some(Body::Opaque(OpaqueBody {
            reason: OpaqueReason::ParseFailure,
            operand_set: Fact::exported(operands),
            content_status: ContentStatus::Visible,
            content_digest: Some(lp_canon::sha256(
                normalised_text(pou.body().as_ref().map_or(pou.syntax(), |b| b.syntax()))
                    .as_bytes(),
            )),
        }));
    } else {
        let network = match pou.body() {
            Some(b) => {
                let r = b.syntax().text_range();
                body::lower_text_network(&mut ucx, &[b.syntax().clone()], r)
            }
            None => body::lower_text_network(&mut ucx, &[], TextRange::empty(range.end())),
        };
        unit.body = Some(Body::Networks(vec![network]));
    }
    let diags = std::mem::take(&mut ucx.diags);
    unit.diagnostics.extend(diags);
}
