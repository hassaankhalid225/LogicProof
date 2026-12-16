//! Display text of operand accesses and literals (presentation only; never hashed).

use lp_ir::{Access, AccessScope, AccessSeg, Literal, LiteralValue};

/// The display text of a literal: its source spelling when known, else a canonical form.
pub fn literal_text(l: &Literal) -> String {
    if let Some(s) = &l.spelling {
        return s.clone();
    }
    match &l.value {
        LiteralValue::Bool(b) => if *b { "TRUE" } else { "FALSE" }.to_owned(),
        LiteralValue::Int(n) | LiteralValue::Duration(n) => n.to_string(),
        LiteralValue::Real32(bits) => format!("REAL#16#{bits:08X}"),
        LiteralValue::Real64(bits) => format!("LREAL#16#{bits:016X}"),
        LiteralValue::Str(s) => format!("'{s}'"),
        LiteralValue::Raw(s) => s.clone(),
    }
}

fn path_text(path: &[AccessSeg]) -> String {
    let mut s = String::new();
    for (i, seg) in path.iter().enumerate() {
        match seg {
            AccessSeg::Field(f) => {
                if i > 0 {
                    s.push('.');
                }
                s.push_str(f);
            }
            AccessSeg::Index(ix) => {
                s.push('[');
                let parts: Vec<String> = ix.iter().map(access_text).collect();
                s.push_str(&parts.join(","));
                s.push(']');
            }
        }
    }
    s
}

/// The display text of an access: `#local`, `"global".member`, a constant's value, or the
/// path for other scopes.
pub fn access_text(a: &Access) -> String {
    if let Some(c) = &a.constant {
        return literal_text(c);
    }
    let path = path_text(&a.path);
    match &a.scope {
        AccessScope::LocalVariable | AccessScope::LocalConstant => format!("#{path}"),
        AccessScope::GlobalVariable | AccessScope::GlobalConstant => {
            // Quote the first component, as TIA Portal shows global names.
            match a.path.split_first() {
                Some((AccessSeg::Field(head), rest)) => {
                    let tail = path_text(rest);
                    if tail.is_empty() {
                        format!("\"{head}\"")
                    } else if tail.starts_with('[') {
                        format!("\"{head}\"{tail}")
                    } else {
                        format!("\"{head}\".{tail}")
                    }
                }
                _ => path,
            }
        }
        _ => path,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(s: &str) -> AccessSeg {
        AccessSeg::Field(s.to_owned())
    }

    #[test]
    fn renders_scopes() {
        let local = Access {
            scope: AccessScope::LocalVariable,
            path: vec![field("a"), field("b")],
            constant: None,
        };
        assert_eq!(access_text(&local), "#a.b");
        let global = Access {
            scope: AccessScope::GlobalVariable,
            path: vec![field("Tag"), field("x")],
            constant: None,
        };
        assert_eq!(access_text(&global), "\"Tag\".x");
        let indexed = Access {
            scope: AccessScope::GlobalVariable,
            path: vec![field("Arr"), AccessSeg::Index(vec![local.clone()])],
            constant: None,
        };
        assert_eq!(access_text(&indexed), "\"Arr\"[#a.b]");
        let c = Access {
            scope: AccessScope::LiteralConstant,
            path: vec![],
            constant: Some(Literal::int(5, Some("Int"))),
        };
        assert_eq!(access_text(&c), "5");
        assert_eq!(literal_text(&Literal::bool(true)), "TRUE");
    }
}
