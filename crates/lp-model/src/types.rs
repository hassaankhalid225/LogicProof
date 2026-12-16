//! Type resolution across files (`IR_SPEC.md` §4.8, §5 IR-17; `DESIGN_NOTES.md` LM-05).
//!
//! Lowering refers to a user data type by SIK ([`Type::UserType`]) and to an FB instance by the
//! FB's SIK ([`Type::FbInstance`]). The [`TypeTable`] resolves both against the linked units, so
//! that a member path (`"Db".motor.speed`) can be typed even when the UDT is defined in another
//! file. Anything that does not resolve stays opaque: all its members overlap (§5), and the
//! caller widens.

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{Declaration, Scope, Sel, Sik, StructField, Type, Unit, UnitKind};

/// Maximum number of named types followed while resolving one type (bounds UDT cycles and
/// very deep nesting).
pub const MAX_TYPE_DEPTH: usize = 64;

/// A type after resolving one level of names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resolved<'a> {
    /// Elementary, array, pointer or system instance: as written.
    Plain(&'a Type),
    /// A struct: inline or a UDT's member list.
    Struct(&'a [StructField]),
    /// A user UDT whose definition is not a struct (alias of another type).
    Alias(&'a Type),
    /// An FB instance: the FB's interface.
    Fb {
        /// The FB.
        fb: &'a Sik,
        /// Its interface (members accessible through the instance).
        members: &'a [Declaration],
    },
    /// Not resolvable: all members overlap.
    Opaque(String),
}

/// Named types and FB interfaces of the linked project.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TypeTable {
    udts: BTreeMap<Sik, Vec<StructField>>,
    aliases: BTreeMap<Sik, Type>,
    fbs: BTreeMap<Sik, Vec<Declaration>>,
    opaque: BTreeMap<Sik, String>,
}

impl TypeTable {
    /// The table of a set of units: UDTs (their interface is their member list) and FBs.
    pub fn new<'a>(units: impl IntoIterator<Item = &'a Unit>) -> Self {
        let mut t = Self::default();
        for u in units {
            match u.kind {
                UnitKind::Udt => {
                    if let Some(def) = u.attributes.get(crate::scope::ATTR_TYPE_DEF) {
                        // Not a struct; lowering records the definition as text only.
                        t.opaque
                            .insert(u.sik.clone(), format!("type-def:{}", def.value));
                    } else if u.attributes.get("lp.link.conflict").is_some() {
                        t.opaque
                            .insert(u.sik.clone(), "conflicting-definitions".to_owned());
                    } else {
                        t.udts.insert(
                            u.sik.clone(),
                            u.interface
                                .iter()
                                .map(|d| StructField {
                                    name: d.name.clone(),
                                    ty: d.ty.clone(),
                                    start_value: d.start_value.clone(),
                                    attributes: d.attributes.clone(),
                                    comment: d.comment.clone(),
                                })
                                .collect(),
                        );
                    }
                }
                UnitKind::Fb | UnitKind::Aoi => {
                    t.fbs.insert(u.sik.clone(), u.interface.clone());
                }
                _ => {}
            }
        }
        t
    }

    /// Adds a type alias (a UDT whose definition is another type).
    pub fn add_alias(&mut self, sik: Sik, ty: Type) {
        self.aliases.insert(sik, ty);
    }

    /// Number of UDTs with a member list.
    pub fn udt_count(&self) -> usize {
        self.udts.len()
    }

    /// The interface of an FB, if it is a linked FB.
    pub fn fb_interface(&self, fb: &Sik) -> Option<&[Declaration]> {
        self.fbs.get(fb).map(Vec::as_slice)
    }

    /// Resolves one level of names.
    pub fn resolve<'a>(&'a self, ty: &'a Type) -> Resolved<'a> {
        match ty {
            Type::Struct { fields } => Resolved::Struct(fields),
            Type::UserType { sik } => {
                if let Some(fields) = self.udts.get(sik) {
                    Resolved::Struct(fields)
                } else if let Some(t) = self.aliases.get(sik) {
                    Resolved::Alias(t)
                } else if let Some(r) = self.opaque.get(sik) {
                    Resolved::Opaque(r.clone())
                } else {
                    Resolved::Opaque(format!("unresolved-type:{}", sik.as_str()))
                }
            }
            Type::FbInstance { fb } => self.fbs.get(fb).map_or_else(
                || Resolved::Opaque(format!("unresolved-fb:{}", fb.as_str())),
                |members| Resolved::Fb { fb, members },
            ),
            Type::Opaque { reason } => Resolved::Opaque(reason.clone()),
            other => Resolved::Plain(other),
        }
    }

    /// The type of `ty` after following `path` (fields, elements). `Err(reason)` when a step
    /// cannot be typed (unknown member, opaque type, too deep); the caller widens.
    ///
    /// # Errors
    /// The reason the path could not be typed.
    pub fn member_type<'a>(&'a self, ty: &'a Type, path: &[Sel]) -> Result<&'a Type, String> {
        let mut cur = ty;
        let mut aliases = 0usize;
        let mut i = 0usize;
        loop {
            let resolved = self.resolve(cur);
            if let Resolved::Alias(t) = resolved {
                aliases += 1;
                if aliases > MAX_TYPE_DEPTH {
                    return Err("type-depth".to_owned());
                }
                cur = t;
                continue;
            }
            let Some(sel) = path.get(i) else {
                return Ok(cur);
            };
            i += 1;
            let field = |name: &str| format!("unknown-member:{name}");
            cur = match (resolved, sel) {
                (Resolved::Opaque(r), _) => return Err(r),
                (Resolved::Struct(fields), Sel::Field(name)) => {
                    match fields.iter().find(|f| &f.name == name) {
                        Some(f) => &f.ty,
                        None => return Err(field(name)),
                    }
                }
                (Resolved::Fb { members, .. }, Sel::Field(name)) => {
                    match members.iter().find(|d| &d.name == name) {
                        Some(d) => &d.ty,
                        None => return Err(field(name)),
                    }
                }
                (Resolved::Plain(Type::SysInstance { members, .. }), Sel::Field(name)) => {
                    match members.iter().find(|m| &m.name == name) {
                        Some(m) => &m.ty,
                        None => return Err(field(name)),
                    }
                }
                (Resolved::Plain(Type::Array { elem, .. }), Sel::Elem(_) | Sel::AnyElem) => elem,
                (Resolved::Plain(_), Sel::Bit(_) | Sel::Whole) => return Ok(cur),
                _ => return Err("selector-mismatch".to_owned()),
            };
        }
    }

    /// The FB a type instantiates, looking through arrays and aliases: `Some(fb)` for
    /// `FbInstance` and arrays of it.
    pub fn instance_fb<'a>(&'a self, ty: &'a Type) -> Option<&'a Sik> {
        let mut cur = ty;
        for _ in 0..MAX_TYPE_DEPTH {
            match cur {
                Type::FbInstance { fb } => return Some(fb),
                Type::Array { elem, .. } => cur = elem,
                Type::UserType { sik } => cur = self.aliases.get(sik)?,
                _ => return None,
            }
        }
        None
    }

    /// UDTs that contain themselves (directly or through other UDTs or arrays): their layout is
    /// infinite, so they are reported and treated as opaque by callers.
    pub fn recursive_udts(&self) -> BTreeSet<Sik> {
        let mut out = BTreeSet::new();
        for start in self.udts.keys() {
            let mut stack: Vec<&Sik> = vec![start];
            let mut seen: BTreeSet<&Sik> = BTreeSet::new();
            while let Some(s) = stack.pop() {
                let Some(fields) = self.udts.get(s) else {
                    continue;
                };
                for f in fields {
                    for r in user_types_in(&f.ty) {
                        if r == start {
                            out.insert(start.clone());
                        } else if seen.insert(r) {
                            stack.push(r);
                        }
                    }
                }
            }
        }
        out
    }
}

/// The UDT SIKs a type mentions directly (through arrays and inline structs).
fn user_types_in(ty: &Type) -> Vec<&Sik> {
    let mut out = Vec::new();
    let mut stack = vec![ty];
    while let Some(t) = stack.pop() {
        match t {
            Type::UserType { sik } => out.push(sik),
            Type::Array { elem, .. } => stack.push(elem),
            Type::Struct { fields } => stack.extend(fields.iter().map(|f| &f.ty)),
            _ => {}
        }
    }
    out
}

/// `true` for the sections whose members live in an FB instance (IR §4.9, §6.7).
pub const fn is_instance_member(scope: Scope) -> bool {
    matches!(
        scope,
        Scope::Input | Scope::Output | Scope::InOut | Scope::Static
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn udt(name: &str, fields: &[(&str, Type)]) -> Unit {
        let d = Sik::device("cpu0");
        let mut u = Unit::new(Sik::type_(&d, name), UnitKind::Udt, name);
        u.interface = fields
            .iter()
            .map(|(n, t)| Declaration::new(*n, Scope::DbMember, t.clone()))
            .collect();
        u
    }

    #[test]
    fn member_types_resolve_across_udts() {
        let d = Sik::device("cpu0");
        let inner = udt("Inner", &[("speed", Type::elementary("Int"))]);
        let outer = udt(
            "Outer",
            &[(
                "motor",
                Type::UserType {
                    sik: Sik::type_(&d, "Inner"),
                },
            )],
        );
        let t = TypeTable::new([&inner, &outer]);
        let ty = Type::UserType {
            sik: Sik::type_(&d, "Outer"),
        };
        let path = [Sel::Field("motor".into()), Sel::Field("speed".into())];
        assert_eq!(t.member_type(&ty, &path), Ok(&Type::elementary("Int")));
        assert_eq!(
            t.member_type(&ty, &[Sel::Field("nope".into())]),
            Err("unknown-member:nope".to_owned())
        );
        let missing = Type::UserType {
            sik: Sik::type_(&d, "Missing"),
        };
        assert!(
            t.member_type(&missing, &[Sel::Field("x".into())])
                .unwrap_err()
                .starts_with("unresolved-type:")
        );
        assert!(t.recursive_udts().is_empty());
    }

    #[test]
    fn recursive_udts_are_found() {
        let d = Sik::device("cpu0");
        let a = udt(
            "A",
            &[(
                "b",
                Type::UserType {
                    sik: Sik::type_(&d, "B"),
                },
            )],
        );
        let b = udt(
            "B",
            &[(
                "a",
                Type::Array {
                    dims: vec![lp_ir::ArrayDim::Fixed { lo: 0, hi: 1 }],
                    elem: Box::new(Type::UserType {
                        sik: Sik::type_(&d, "A"),
                    }),
                },
            )],
        );
        let t = TypeTable::new([&a, &b]);
        assert_eq!(t.recursive_udts().len(), 2);
    }
}
