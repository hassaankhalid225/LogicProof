//! `Access` elements (operands) → `lp_ir::Access`, and constant literals.

use lp_ir::{Access, AccessScope, AccessSeg, Literal};
use lp_lower::literal::{RealWidth, convert, negate};
use lp_st::{Dialect, Limits, SyntaxKind, lex};

use crate::xml::El;

/// Maximum nesting of array-index accesses.
const MAX_INDEX_DEPTH: u32 = 32;

/// The scope attribute value → `AccessScope`.
pub(crate) fn scope(s: &str) -> AccessScope {
    match s {
        "LocalVariable" => AccessScope::LocalVariable,
        "GlobalVariable" => AccessScope::GlobalVariable,
        "LiteralConstant" => AccessScope::LiteralConstant,
        "TypedConstant" => AccessScope::TypedConstant,
        "LocalConstant" => AccessScope::LocalConstant,
        "GlobalConstant" => AccessScope::GlobalConstant,
        "Label" => AccessScope::Label,
        "Call" => AccessScope::Call,
        other => AccessScope::Other(other.chars().take(64).collect()),
    }
}

/// A literal from a `ConstantValue` text and optional `ConstantType`. Anything that is not
/// one literal token (optionally negated) is kept raw.
pub(crate) fn literal(value: &str, ty: Option<&str>) -> Literal {
    let text = value.trim();
    let width = if ty.is_some_and(|t| t.eq_ignore_ascii_case("Real")) {
        RealWidth::Single
    } else {
        RealWidth::Double
    };
    let lexed = lex(text, Dialect::SiemensScl, &Limits::default());
    let toks: Vec<_> = lexed
        .tokens
        .iter()
        .filter(|t| !t.kind.is_trivia())
        .collect();
    let slice = |t: &lp_st::Token| text.get(t.range.start().into()..t.range.end().into());
    let lit = match toks.as_slice() {
        [t] => slice(t).map(|s| convert(t.kind, s, width)),
        [m, t] if m.kind == SyntaxKind::MINUS => slice(t)
            .map(|s| convert(t.kind, s, width))
            .filter(|c| c.problem.is_none())
            .and_then(|c| negate(&c.literal))
            .map(|l| lp_lower::literal::Converted {
                literal: l,
                problem: None,
            }),
        _ => None,
    };
    match lit {
        Some(c) if c.problem.is_none() => {
            let mut l = c.literal;
            if l.ty.is_none() {
                l.ty = ty.map(str::to_owned);
            }
            l
        }
        _ => Literal::raw(text, ty),
    }
}

/// The components of a symbol (`Symbol` or `Instance` children).
fn components(parent: &El, depth: u32) -> Result<Vec<AccessSeg>, String> {
    let mut path = Vec::new();
    for c in parent.children("Component") {
        let Some(name) = c.attr("Name") else {
            return Err("Component without Name".to_owned());
        };
        path.push(AccessSeg::Field(name.to_owned()));
        if c.attr("AccessModifier") == Some("Array") {
            if depth >= MAX_INDEX_DEPTH {
                return Err("array indices nested too deeply".to_owned());
            }
            let mut ix = Vec::new();
            for a in c.children("Access") {
                ix.push(access(a, depth + 1)?);
            }
            if ix.is_empty() {
                return Err(format!("array component '{name}' without index"));
            }
            path.push(AccessSeg::Index(ix));
        }
    }
    Ok(path)
}

/// An `Access` (or `Instance`) element.
pub(crate) fn access(el: &El, depth: u32) -> Result<Access, String> {
    let sc = scope(el.attr("Scope").unwrap_or(""));
    match &sc {
        AccessScope::LiteralConstant | AccessScope::TypedConstant => {
            let c = el
                .child("Constant")
                .ok_or_else(|| "constant access without Constant".to_owned())?;
            let value = c.child("ConstantValue").map(El::text).unwrap_or_default();
            let ty = c.child("ConstantType").map(El::text);
            Ok(Access {
                scope: sc,
                path: Vec::new(),
                constant: Some(literal(&value, ty.as_deref().map(str::trim))),
            })
        }
        AccessScope::Label => {
            let name = el
                .child("Label")
                .and_then(|l| l.attr("Name"))
                .ok_or_else(|| "label access without Label Name".to_owned())?;
            Ok(Access {
                scope: sc,
                path: vec![AccessSeg::Field(name.to_owned())],
                constant: None,
            })
        }
        _ => {
            let path = match el.child("Symbol") {
                Some(s) => components(s, depth)?,
                None => components(el, depth)?,
            };
            // Constants by name may carry `Constant Name` or `Constant/ConstantName` instead
            // of a symbol (UNVERIFIED shapes); keep the name as one component.
            let path = if path.is_empty() {
                el.child("Constant")
                    .and_then(|c| {
                        c.attr("Name")
                            .map(str::to_owned)
                            .or_else(|| c.child("ConstantName").map(|n| n.text().trim().to_owned()))
                    })
                    .map(|n| vec![AccessSeg::Field(n)])
                    .unwrap_or_default()
            } else {
                path
            };
            Ok(Access {
                scope: sc,
                path,
                constant: None,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use lp_ir::LiteralValue;

    use super::*;

    #[test]
    fn literals() {
        assert_eq!(literal("1", Some("Int")).value, LiteralValue::Int(1));
        assert_eq!(literal(" -5 ", Some("Int")).value, LiteralValue::Int(-5));
        assert_eq!(
            literal("TRUE", Some("Bool")).value,
            LiteralValue::Bool(true)
        );
        assert!(matches!(
            literal("T#2s", Some("Time")).value,
            LiteralValue::Duration(2_000_000_000)
        ));
        assert!(matches!(literal("a b", None).value, LiteralValue::Raw(_)));
    }
}
