//! Block interfaces (`Interface/Sections`) → declarations, and `Datatype` strings → types.

use lp_canon::sha256;
use lp_ir::{
    ArrayDim, AttrClass, Declaration, Fact, Literal, MultilingualText, PinDir, Scope, StructField,
    SysMember, Type, UnitKind,
};
use lp_lower::builtins;
use lp_model::scope::{GlobalKind, GlobalScope};

use crate::access::literal;
use crate::xml::El;

/// Maximum nesting of `Member`/`Sections` and of `Array[..] of` in one type.
const MAX_TYPE_DEPTH: u32 = 32;

/// Context for type resolution.
pub(crate) struct TypeCx<'a> {
    pub globals: &'a GlobalScope,
}

impl TypeCx<'_> {
    /// A `Datatype` string. `el` is the member element (nested `Member`/`Sections`).
    pub fn datatype(&self, text: &str, el: Option<&El>, version: Option<&str>, depth: u32) -> Type {
        let t = text.trim();
        if depth > MAX_TYPE_DEPTH {
            return Type::Opaque {
                reason: "type-too-deep".to_owned(),
            };
        }
        if let Some(rest) = strip_prefix_ci(t, "Array[") {
            return self.array(rest, depth);
        }
        if t.eq_ignore_ascii_case("Struct") {
            let fields = el.map_or_else(Vec::new, |e| {
                e.children("Member")
                    .map(|m| {
                        let d = self.member(m, Scope::Static, depth + 1);
                        StructField {
                            name: d.name,
                            ty: d.ty,
                            start_value: d.start_value,
                            attributes: d.attributes,
                            comment: d.comment,
                        }
                    })
                    .collect()
            });
            return Type::Struct { fields };
        }
        if let Some(name) = t.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
            if let Some(sym) = self.globals.types.lookup(name).found() {
                return Type::UserType {
                    sik: sym.sik.clone(),
                };
            }
            if let Some(sym) = self.globals.blocks.lookup(name).found()
                && matches!(
                    sym.kind,
                    GlobalKind::Block {
                        kind: UnitKind::Fb,
                        ..
                    }
                )
            {
                return Type::FbInstance {
                    fb: sym.sik.clone(),
                };
            }
            return Type::Opaque {
                reason: format!("unresolved-type:\"{name}\""),
            };
        }
        if builtins::is_elementary(t)
            || lp_ir::ElementaryKind::from_type_name(t) != lp_ir::ElementaryKind::Other
        {
            return Type::elementary(t);
        }
        if let Some(kind) = builtins::pointer_kind(t) {
            return Type::Pointer { kind };
        }
        let nested = el.and_then(|e| e.child("Sections"));
        // System instance types resolve through the catalogue (`lp_lower::builtins`), so the
        // type carries the same catalogue id as the graph op of the instruction.
        if let Some(id) = builtins::system_type_key(t) {
            let members = nested.map_or_else(Vec::new, |s| self.sys_members(s, depth + 1));
            return Type::SysInstance {
                catalogue_id: id,
                version: version.map_or_else(Fact::not_recorded, |v| Fact::exported(v.to_owned())),
                member_list_incomplete: nested.is_none(),
                members,
            };
        }
        if nested.is_some() {
            // An instance type with an exported member list that the catalogue does not know
            // (e.g. `TONR_TIME`, `CTUD_INT`): `unknown` (IR-36). Name and version stay in the
            // type; calls through it are unresolved, with unknown effects.
            let v = version.map_or_else(String::new, |v| format!("@{v}"));
            return Type::Opaque {
                reason: format!("unknown-system-type:{t}{v}"),
            };
        }
        // Any other unquoted name: kept as an elementary name of kind `other` (IR-10).
        Type::elementary(t)
    }

    fn array(&self, rest: &str, depth: u32) -> Type {
        let Some((dims, elem)) = rest.split_once(']') else {
            return Type::Opaque {
                reason: format!("malformed-array:{}", truncate(rest)),
            };
        };
        let elem = elem.trim_start();
        let Some(elem) = strip_prefix_ci(elem, "of ") else {
            return Type::Opaque {
                reason: format!("malformed-array:{}", truncate(rest)),
            };
        };
        let dims = dims
            .split(',')
            .map(|d| {
                let (lo, hi) = d.split_once("..").unwrap_or(("", ""));
                match (lo.trim().parse::<i64>(), hi.trim().parse::<i64>()) {
                    (Ok(lo), Ok(hi)) => ArrayDim::Fixed { lo, hi },
                    _ => ArrayDim::Variable,
                }
            })
            .collect();
        Type::Array {
            dims,
            elem: Box::new(self.datatype(elem, None, None, depth + 1)),
        }
    }

    fn sys_members(&self, sections: &El, depth: u32) -> Vec<SysMember> {
        let mut out = Vec::new();
        for s in sections.children("Section") {
            let dir = match s.attr("Name") {
                Some("Input") => PinDir::Input,
                Some("Output") => PinDir::Output,
                Some("InOut") => PinDir::InOut,
                _ => PinDir::Unknown,
            };
            for m in s.children("Member") {
                out.push(SysMember {
                    name: m.attr("Name").unwrap_or_default().to_owned(),
                    dir,
                    ty: self.datatype(
                        m.attr("Datatype").unwrap_or_default(),
                        Some(m),
                        m.attr("Version"),
                        depth + 1,
                    ),
                });
            }
        }
        out
    }

    /// One `Member`.
    pub fn member(&self, m: &El, scope: Scope, depth: u32) -> Declaration {
        let name = m.attr("Name").unwrap_or_default();
        let ty = self.datatype(
            m.attr("Datatype").unwrap_or_default(),
            Some(m),
            m.attr("Version"),
            depth,
        );
        let mut d = Declaration::new(name, scope, ty);
        match m.attr("Remanence") {
            Some("Retain") => d.retentive = Fact::exported(true),
            Some("NonRetain") => d.retentive = Fact::exported(false),
            Some(other) => d.retentive = Fact::unknown(format!("remanence:{}", truncate(other))),
            None => {}
        }
        for (k, v) in &m.attrs {
            if !matches!(k.as_str(), "Name" | "Datatype" | "Remanence") {
                d.attributes
                    .insert(k.clone(), v.clone(), AttrClass::Unknown);
            }
        }
        if let Some(list) = m.child("AttributeList") {
            for a in list.elems() {
                let key = a.attr("Name").map_or_else(|| a.name.clone(), str::to_owned);
                d.attributes
                    .insert(key, a.text().trim().to_owned(), AttrClass::Unknown);
            }
        }
        if let Some(c) = m.child("Comment") {
            d.comment = multilingual(c);
        }
        if let Some(sv) = m.child("StartValue") {
            let lit = literal(&sv.text(), m.attr("Datatype"));
            // A start value that is not one literal (an expression, a constant name) is kept
            // as unknown with its text, so a change is still a change.
            d.start_value = Some(match lit.value {
                lp_ir::LiteralValue::Raw(ref r) => {
                    Fact::unknown(format!("non-literal:{}", truncate(r)))
                }
                _ => Fact::exported(lit),
            });
            if sv.attr("Informative") == Some("true") {
                d.attributes
                    .insert("StartValue.Informative", "true", AttrClass::Presentation);
            }
        }
        // Start values below the member that the type does not carry: members of a
        // PLC-data-type or FB / system instance (`Sections/Section/Member/StartValue`, e.g.
        // `PT` of an IEC timer instance) and array elements (`Subelement/StartValue`).
        // Element names follow this repository's fixtures; the vendor schema is UNVERIFIED.
        // Kept conservatively as one raw start value of the whole member (holdout2 F-3, SM-16), so a
        // change of any nested start value seeds the member's initial value.
        let mut nested = Vec::new();
        nested_start_values(m, "", true, depth, &mut nested);
        if !nested.is_empty() {
            let text = nested.join(";");
            let lit = if text.len() > MAX_NESTED_TEXT {
                format!(
                    "simaticml-nested:sha256:{}",
                    sha256(text.as_bytes()).to_hex()
                )
            } else {
                format!("simaticml-nested:{text}")
            };
            match &d.start_value {
                None => d.start_value = Some(Fact::exported(Literal::raw(lit, None))),
                Some(_) => {
                    d.attributes
                        .insert("lp.nested-start-values", lit, AttrClass::Semantic);
                }
            }
        }
        d
    }

    /// `Sections` → declarations in order.
    pub fn sections(&self, sections: &El, kind: UnitKind) -> Vec<Declaration> {
        let mut out = Vec::new();
        for s in sections.children("Section") {
            let sname = s.attr("Name").unwrap_or_default();
            let scope = section_scope(sname, kind);
            for m in s.children("Member") {
                let mut d = self.member(m, scope, 0);
                if matches!(kind, UnitKind::GlobalDb | UnitKind::InstanceDb) {
                    d.attributes
                        .insert("lp.section", sname, AttrClass::Semantic);
                }
                // `Return : Void` is no variable.
                if scope == Scope::Return
                    && m.attr("Datatype")
                        .is_some_and(|t| t.eq_ignore_ascii_case("Void"))
                {
                    continue;
                }
                out.push(d);
            }
        }
        out
    }
}

/// Longest nested start-value text kept verbatim; longer texts are kept as SHA-256.
const MAX_NESTED_TEXT: usize = 512;

/// Collects `path=value` for every `StartValue` below `el` reached through `Sections`,
/// `Section`, `Member` and `Subelement`. At the top level, direct `Member` children (fields of
/// an anonymous `Struct`, which carry their own start values) and the member's own
/// `StartValue` are skipped. Document order, so the result is deterministic.
fn nested_start_values(el: &El, path: &str, top: bool, depth: u32, out: &mut Vec<String>) {
    if depth > MAX_TYPE_DEPTH {
        out.push(format!("{path}=<too-deep>"));
        return;
    }
    for c in el.elems() {
        match c.name.as_str() {
            "Sections" | "Section" => nested_start_values(c, path, false, depth + 1, out),
            "Member" if !top => {
                let p = format!("{path}.{}", c.attr("Name").unwrap_or_default());
                if let Some(sv) = c.child("StartValue") {
                    out.push(format!("{p}={}", sv.text().trim()));
                }
                nested_start_values(c, &p, false, depth + 1, out);
            }
            "Subelement" => {
                let p = format!("{path}[{}]", c.attr("Path").unwrap_or_default());
                if let Some(sv) = c.child("StartValue") {
                    out.push(format!("{p}={}", sv.text().trim()));
                }
                nested_start_values(c, &p, false, depth + 1, out);
            }
            _ => {}
        }
    }
}

fn section_scope(name: &str, kind: UnitKind) -> Scope {
    if matches!(kind, UnitKind::GlobalDb | UnitKind::InstanceDb) {
        return Scope::DbMember;
    }
    match name {
        "Input" => Scope::Input,
        "Output" => Scope::Output,
        "InOut" => Scope::InOut,
        "Temp" => Scope::Temp,
        "Constant" => Scope::Constant,
        "Return" => Scope::Return,
        // `Static`, and `None` (PLC data types).
        _ => Scope::Static,
    }
}

/// A `Comment`/`MultiLanguageText` element → texts by language.
pub(crate) fn multilingual(c: &El) -> MultilingualText {
    let mut t = MultilingualText::new();
    for m in c.children("MultiLanguageText") {
        t.0.insert(m.attr("Lang").unwrap_or_default().to_owned(), m.text());
    }
    t
}

fn strip_prefix_ci<'s>(s: &'s str, prefix: &str) -> Option<&'s str> {
    let head = s.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| s.get(prefix.len()..))
        .flatten()
}

pub(crate) fn truncate(s: &str) -> String {
    s.chars().take(128).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn datatypes() {
        let g = GlobalScope::new();
        let cx = TypeCx { globals: &g };
        assert!(matches!(
            cx.datatype("Bool", None, None, 0),
            Type::Elementary { .. }
        ));
        let Type::Array { dims, elem } = cx.datatype("Array[0..10] of Bool", None, None, 0) else {
            panic!("not an array")
        };
        assert_eq!(dims, vec![ArrayDim::Fixed { lo: 0, hi: 10 }]);
        assert!(matches!(*elem, Type::Elementary { .. }));
        assert!(matches!(
            cx.datatype("\"UDT\"", None, None, 0),
            Type::Opaque { .. }
        ));
        assert!(matches!(
            cx.datatype("TON_TIME", None, Some("1.0"), 0),
            Type::SysInstance { .. }
        ));
        assert!(matches!(
            cx.datatype("Variant", None, None, 0),
            Type::Pointer { .. }
        ));
    }
}
