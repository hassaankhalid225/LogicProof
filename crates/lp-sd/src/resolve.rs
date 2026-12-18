//! Name resolution for SD graphical operands (`IR_SPEC.md` §5, `crates/lp-ir` D-02, D-05).
//!
//! Only the *base* variable of an access is resolved (`#a.b[1]` → `#a`): the operand set of a
//! provisional SD network is a coarse, conservative over-approximation (IR-21), as for
//! `lp-lower` opaque statements. Rules follow `crates/lp-lower/DESIGN_NOTES.md` L-03: `#x` is
//! a local, `"x"` is a global tag or data block, an unquoted name is local then global.

use lp_ir::{Location, PseudoKind, Root, Scope, Sik, Type, UnitKind};
use lp_lower::namespace::NamespacedScope;
use lp_model::scope::{GlobalKind, GlobalScope, LocalSymbol, UnitScope};

/// What a global name denotes, as far as SD operands are concerned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum GlobalRef {
    /// A global tag (`Root::Decl`).
    Tag { sik: Sik, constant: bool },
    /// A data block (`Root::Db`).
    Db { sik: Sik },
    /// A code block (not a location).
    Block { kind: UnitKind },
    /// A user data type (not a location).
    Type,
    /// Not known.
    Missing,
}

/// What an operand root presents to member accesses.
pub(crate) enum RootTy {
    /// A typed symbol.
    Ty(Type),
    /// A data block's own members (declared spelling, type).
    Members(Vec<(String, Type)>),
}

/// The root of an operand access, for [`Resolver::root_type`].
pub(crate) enum RootName<'a> {
    /// `#name`.
    Local(&'a str),
    /// `"name"`.
    Global(&'a str),
    /// An unquoted name: local, then global.
    Plain(&'a str),
}

/// Resolves names against one unit interface and the global symbols, seen from the unit's
/// namespace (`lp_lower::namespace`, `DESIGN_NOTES.md` SD-18).
pub(crate) struct Resolver<'a> {
    locals: UnitScope,
    globals: &'a GlobalScope,
    view: NamespacedScope<'a>,
    device: Sik,
}

impl<'a> Resolver<'a> {
    pub fn new(
        interface: &[lp_ir::Declaration],
        globals: &'a GlobalScope,
        namespace: &str,
        device: Sik,
    ) -> Self {
        let (locals, _) = UnitScope::from_interface(interface);
        Self {
            locals,
            globals,
            view: NamespacedScope::new(vec![globals], namespace),
            device,
        }
    }

    pub fn local_symbol(&self, name: &str) -> Option<&LocalSymbol> {
        self.locals.locals.lookup(name).found()
    }

    pub fn global(&self, name: &str) -> GlobalRef {
        if let Some(t) = self.view.tag(name).found()
            && let GlobalKind::Tag { constant, .. } = t.kind
        {
            return GlobalRef::Tag {
                sik: t.sik.clone(),
                constant,
            };
        }
        if let Some(b) = self.view.block(name).found() {
            return match &b.kind {
                GlobalKind::DataBlock { .. } => GlobalRef::Db { sik: b.sik.clone() },
                GlobalKind::Block { kind, .. } => GlobalRef::Block { kind: *kind },
                _ => GlobalRef::Missing,
            };
        }
        if self.view.ty(name).found().is_some() {
            return GlobalRef::Type;
        }
        GlobalRef::Missing
    }

    /// The name under which the global tag or data block `name` (as seen from the unit's
    /// namespace) is registered in the global scope: the qualified name of a namespaced data
    /// block (`lp_lower::namespace::registered_name`), the tag name otherwise. `None` when
    /// `name` is not exactly one tag or data block.
    pub fn registered_global(&self, name: &str) -> Option<String> {
        if let Some(t) = self.view.tag(name).found()
            && matches!(t.kind, GlobalKind::Tag { .. })
        {
            return Some(t.name.clone());
        }
        let b = self.view.block(name).found()?;
        matches!(b.kind, GlobalKind::DataBlock { .. }).then(|| b.name.clone())
    }

    /// Location of a local `#name`.
    pub fn local_location(&self, name: &str) -> Location {
        match self.local_symbol(name) {
            Some(sym) if sym.scope == Scope::GlobalTag => match self.global(&sym.name) {
                GlobalRef::Tag { sik, .. } => Location::decl(sik, &[]),
                _ => Location::pseudo(PseudoKind::Unresolved, format!("#{name}")),
            },
            Some(sym) => Location::local(sym.name.clone(), &[]),
            None => Location::pseudo(PseudoKind::Unresolved, format!("#{name}")),
        }
    }

    /// Location of a quoted global `"name"`; `None` for code blocks and types.
    pub fn global_location(&self, name: &str) -> Option<Location> {
        match self.global(name) {
            GlobalRef::Tag { sik, .. } => Some(Location::decl(sik, &[])),
            GlobalRef::Db { sik } => Some(Location::db(sik, &[])),
            GlobalRef::Block { .. } | GlobalRef::Type => None,
            GlobalRef::Missing => Some(Location::pseudo(
                PseudoKind::Unresolved,
                format!("\"{name}\""),
            )),
        }
    }

    /// Location of an unquoted name: a local, then a global; unresolved otherwise.
    pub fn plain_location(&self, name: &str) -> Option<Location> {
        if self.local_symbol(name).is_some() {
            return Some(self.local_location(name));
        }
        match self.global(name) {
            GlobalRef::Missing => Some(Location::pseudo(PseudoKind::Unresolved, name)),
            _ => self.global_location(name),
        }
    }

    /// Location of a direct address such as `%I0.0`.
    pub fn address_location(&self, text: &str) -> Location {
        match lp_lower::address::parse(text) {
            Some(a) => Location {
                root: Root::Abs {
                    device: self.device.clone(),
                    area: a.area,
                    bit_offset: a.bit_offset,
                    bit_width: a.bit_width,
                },
                path: Vec::new(),
            },
            None => Location::pseudo(PseudoKind::Unresolved, text),
        }
    }

    /// `true` if the local `name` is declared in a constant section.
    pub fn is_local_constant(&self, name: &str) -> bool {
        self.local_symbol(name)
            .is_some_and(|s| s.scope == Scope::Constant)
    }

    /// `true` if the local `name` is an instance of a system FB (`TON_TIME`, `R_TRIG` ...).
    pub fn is_system_instance(&self, name: &str) -> bool {
        self.local_symbol(name)
            .is_some_and(|s| matches!(s.ty, Type::SysInstance { .. }))
    }

    /// The type of a symbol named by an operand root, for member-granular operands (SD-05a):
    /// a local's declared type, a global tag's type, or a data block's member list. `None`
    /// when not known.
    pub fn root_type(&self, root: &RootName<'_>) -> Option<RootTy> {
        let global = |name: &str| -> Option<RootTy> {
            if let Some(t) = self.view.tag(name).found()
                && let GlobalKind::Tag { ty, .. } = &t.kind
            {
                return Some(RootTy::Ty(ty.clone()));
            }
            let b = self.view.block(name).found()?;
            let GlobalKind::DataBlock {
                based_on, members, ..
            } = &b.kind
            else {
                return None;
            };
            match based_on {
                None => Some(RootTy::Members(
                    members
                        .iter()
                        .map(|p| (p.name.clone(), p.ty.clone()))
                        .collect(),
                )),
                Some(b) => {
                    if let Some(s) = self.view.block(b).found()
                        && matches!(
                            s.kind,
                            GlobalKind::Block {
                                kind: UnitKind::Fb,
                                ..
                            }
                        )
                    {
                        return Some(RootTy::Ty(Type::FbInstance { fb: s.sik.clone() }));
                    }
                    self.view
                        .ty(b)
                        .found()
                        .map(|s| RootTy::Ty(Type::UserType { sik: s.sik.clone() }))
                }
            }
        };
        match root {
            RootName::Local(n) => {
                let sym = self.local_symbol(n)?;
                if sym.scope == Scope::GlobalTag {
                    return global(&sym.name);
                }
                Some(RootTy::Ty(sym.ty.clone()))
            }
            RootName::Global(n) => global(n),
            RootName::Plain(n) => match self.local_symbol(n) {
                Some(_) => self.root_type(&RootName::Local(n)),
                None => global(n),
            },
        }
    }

    /// The members of a type with their declared spelling, or `None` when the type has no
    /// member list we can trust (system instances, opaque or unresolved types).
    pub fn members(&self, ty: &Type) -> Option<Vec<(String, Type)>> {
        self.members_at(ty, 0)
    }

    fn members_at(&self, ty: &Type, depth: u32) -> Option<Vec<(String, Type)>> {
        if depth > 32 {
            return None;
        }
        match ty {
            Type::Struct { fields } => Some(
                fields
                    .iter()
                    .map(|f| (f.name.clone(), f.ty.clone()))
                    .collect(),
            ),
            Type::UserType { sik } | Type::FbInstance { fb: sik } => {
                let sym = [&self.globals.types, &self.globals.blocks]
                    .into_iter()
                    .find_map(|t| t.by_sik(sik))?;
                match &sym.kind {
                    GlobalKind::Type { ty } => self.members_at(ty, depth + 1),
                    GlobalKind::Block { members, .. }
                    | GlobalKind::DataBlock {
                        based_on: None,
                        members,
                        ..
                    } => Some(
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

    /// The callee name of a local FB instance, if its type names one.
    pub fn instance_callee(&self, name: &str) -> Option<String> {
        let sym = self.local_symbol(name)?;
        let ty = match &sym.ty {
            Type::Array { elem, .. } => elem.as_ref(),
            t => t,
        };
        match ty {
            Type::FbInstance { fb } => self
                .globals
                .blocks
                .iter()
                .find(|b| &b.sik == fb)
                .map(|b| b.name.clone()),
            Type::SysInstance { catalogue_id, .. } => {
                Some(lp_ir::sys_entry_id(catalogue_id).to_owned())
            }
            Type::Opaque { reason } => reason
                .strip_prefix("unresolved-type:")
                .map(|s| s.trim_matches('"').to_owned()),
            _ => None,
        }
    }
}
