//! Parameter passing and instance storage at model level (`IR_SPEC.md` IR-19, §5, §6.7;
//! `ANALYSIS_SPEC.md` §b.6, §d.3; `crates/lp-ir/DESIGN_NOTES.md` Q-7; `DESIGN_NOTES.md` LM-12).
//!
//! Siemens by-value / by-reference rules are UNVERIFIED (IQ-6). LPIR therefore treats every
//! binding as copy-in/copy-out **plus** a may-alias between formal and actual. This module
//! records the bindings per formal and resolves a location written in one unit's frame to the
//! set of storage locations it may denote in context-insensitive (CI) mode:
//!
//! - a member of an FB's own instance (`#x` with `x` an input/output/in-out/static) →
//!   `InstT(fb).x`; through multi-instances (`#m.y`, `m` of FB type `G`) → `InstT(G).y`;
//! - a member of an instance DB (`"Motor_DB".on`) → the DB location **and** `InstT(fb).on`
//!   (all instances of one FB merged, `M(merged-instances)` in §b.6);
//! - a formal of an FC (any direction) or an in-out of an FB → its own copy **and** every
//!   actual bound to it at any call site, resolved in the caller's frame, transitively;
//! - anything that cannot be resolved within [`MAX_ALIAS_DEPTH`] steps → `Top`.
//!
//! Treating a by-value parameter as possibly by-reference only adds dependences (IR-19).

use std::collections::{BTreeMap, BTreeSet};

use lp_ir::{
    Body, Callee, Location, NetworkOps, OpKind, PinIn, PinOut, Root, Scope, Sel, Sik, Unit,
    UnitKind,
};

use crate::calls::CallSite;
use crate::scope::{ATTR_DB_BASED_ON, GlobalKind, GlobalScope};
use crate::types::{MAX_TYPE_DEPTH, TypeTable, is_instance_member};

/// Maximum number of caller frames followed when resolving formals to actuals.
pub const MAX_ALIAS_DEPTH: usize = 16;

/// Parameter direction at a call site.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Direction {
    /// Input (`:=`).
    In,
    /// In/out.
    InOut,
    /// Output (`=>`).
    Out,
}

impl Direction {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::In => "in",
            Self::InOut => "inout",
            Self::Out => "out",
        }
    }
}

/// The actual of one binding.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Actual {
    /// A location in the caller's frame.
    Loc(Location),
    /// A computed value (no alias possible).
    Value,
    /// Not supplied (the instance keeps its previous value, §6.7).
    NotSupplied,
}

/// One binding of a formal at a call site.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Binding {
    /// The call site (its unit is the caller).
    pub site: CallSite,
    /// Direction.
    pub dir: Direction,
    /// Actual.
    pub actual: Actual,
}

/// A storage location: a frame-independent [`Location`], or a location in one unit's frame
/// (temps and FC formal copies).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Storage {
    /// The frame for `Root::Local` locations; `None` for global storage.
    pub frame: Option<Sik>,
    /// The location.
    pub loc: Location,
}

/// The may-alias set of one location.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AliasSet {
    /// Storage locations the location may denote.
    pub storage: BTreeSet<Storage>,
    /// Why the set is wider than one location (`shared-formal`, `merged-instances`,
    /// `alias-depth`, `undeclared-local` ...).
    pub widened: BTreeSet<String>,
}

/// Bindings of every formal, and what is needed to resolve frames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AliasModel {
    /// Bindings per (callee, formal name).
    pub bindings: BTreeMap<(Sik, String), BTreeSet<Binding>>,
    /// The FB of each instance DB.
    pub instance_dbs: BTreeMap<Sik, Sik>,
}

/// What [`AliasModel::resolve`] reads besides the bindings: the units (their kind and
/// interface) and the type table the model was built from. Borrowed, not copied into the
/// alias model (memory, LM-21, ADR-0050).
#[derive(Debug, Clone, Copy)]
pub struct AliasCx<'a> {
    /// The bindings.
    pub model: &'a AliasModel,
    /// The units by SIK.
    pub units: &'a BTreeMap<Sik, Unit>,
    /// The type table of `units`.
    pub types: &'a TypeTable,
}

fn bind_value(ops: &NetworkOps, p: &PinIn) -> Actual {
    match p {
        PinIn::NotSupplied => Actual::NotSupplied,
        PinIn::Expr(e) => match ops.exprs.get(*e) {
            Some(lp_ir::Expr::Read(l)) => Actual::Loc(l.clone()),
            _ => Actual::Value,
        },
    }
}

fn bind_loc(p: &PinOut) -> Actual {
    match p {
        PinOut::Loc(l) => Actual::Loc(l.clone()),
        PinOut::NotSupplied => Actual::NotSupplied,
    }
}

impl AliasModel {
    /// Collects the bindings of every resolved call.
    pub fn build(units: &BTreeMap<Sik, Unit>, scope: &GlobalScope) -> Self {
        let mut m = Self::default();
        for (sik, u) in units {
            if u.kind == UnitKind::InstanceDb {
                let fb = u
                    .attributes
                    .get(ATTR_DB_BASED_ON)
                    .and_then(|b| scope.block_in(u.namespace.as_deref(), &b.value))
                    .filter(|s| matches!(s.kind, GlobalKind::Block { .. }))
                    .map(|s| s.sik.clone());
                if let Some(fb) = fb {
                    m.instance_dbs.insert(sik.clone(), fb);
                }
            }
            let Some(Body::Networks(nets)) = &u.body else {
                continue;
            };
            for net in nets {
                for (i, op) in (0_u32..).zip(net.ops.ops.iter()) {
                    let OpKind::Call {
                        callee: Callee::Unit(callee),
                        in_bind,
                        inout_bind,
                        out_bind,
                        ..
                    } = &op.kind
                    else {
                        continue;
                    };
                    let site = CallSite {
                        unit: sik.clone(),
                        network: net.ordinal,
                        index: i,
                    };
                    let mut add = |formal: &str, dir: Direction, actual: Actual| {
                        m.bindings
                            .entry((callee.clone(), formal.to_owned()))
                            .or_default()
                            .insert(Binding {
                                site: site.clone(),
                                dir,
                                actual,
                            });
                    };
                    for (f, p) in in_bind {
                        add(f, Direction::In, bind_value(&net.ops, p));
                    }
                    for (f, p) in inout_bind {
                        add(f, Direction::InOut, bind_loc(p));
                    }
                    for (f, p) in out_bind {
                        add(f, Direction::Out, bind_loc(p));
                    }
                }
            }
        }
        m
    }
}

impl AliasCx<'_> {
    /// The innermost instance storage for `fields` below an instance of `fb`: follows
    /// multi-instance members (arrays of instances merged) to the deepest FB type.
    fn instance_storage(&self, fb: &Sik, path: &[Sel]) -> Location {
        let mut owner = fb.clone();
        let mut rest: &[Sel] = path;
        for _ in 0..MAX_TYPE_DEPTH {
            let Some((Sel::Field(name), tail)) = rest.split_first() else {
                break;
            };
            let Some(members) = self.types.fb_interface(&owner) else {
                break;
            };
            let Some(d) = members.iter().find(|d| &d.name == name) else {
                break;
            };
            let Some(inner) = self.types.instance_fb(&d.ty) else {
                break;
            };
            // Skip the element selectors of an instance array.
            let mut t = tail;
            while let Some((Sel::Elem(_) | Sel::AnyElem, more)) = t.split_first() {
                t = more;
            }
            owner = inner.clone();
            rest = t;
        }
        Location {
            root: Root::InstT { fb: owner },
            path: rest.to_vec(),
        }
    }

    /// The may-alias set of `loc` written in the frame of `unit` (CI mode).
    pub fn resolve(&self, unit: &Sik, loc: &Location) -> AliasSet {
        let mut out = AliasSet::default();
        let mut work: Vec<(Sik, Location, usize)> = vec![(unit.clone(), loc.clone(), 0)];
        let mut seen: BTreeSet<(Sik, Location)> = BTreeSet::new();
        while let Some((frame, loc, depth)) = work.pop() {
            if !seen.insert((frame.clone(), loc.clone())) {
                continue;
            }
            if depth > MAX_ALIAS_DEPTH {
                out.widened.insert("alias-depth".to_owned());
                out.storage.insert(Storage {
                    frame: None,
                    loc: Location::top(),
                });
                continue;
            }
            match &loc.root {
                Root::Local { name } => {
                    self.local(&frame, name, &loc, depth, &mut out, &mut work);
                }
                Root::Db { sik } => {
                    out.storage.insert(Storage {
                        frame: None,
                        loc: loc.clone(),
                    });
                    if let Some(fb) = self.model.instance_dbs.get(sik) {
                        out.widened.insert("merged-instances".to_owned());
                        out.storage.insert(Storage {
                            frame: None,
                            loc: self.instance_storage(fb, &loc.path),
                        });
                    }
                }
                _ => {
                    out.storage.insert(Storage {
                        frame: None,
                        loc: loc.clone(),
                    });
                }
            }
        }
        out
    }

    fn local(
        &self,
        frame: &Sik,
        name: &str,
        loc: &Location,
        depth: usize,
        out: &mut AliasSet,
        work: &mut Vec<(Sik, Location, usize)>,
    ) {
        let own = Storage {
            frame: Some(frame.clone()),
            loc: loc.clone(),
        };
        let Some((kind, iface)) = self.units.get(frame).map(|u| (u.kind, &u.interface)) else {
            out.widened.insert("unknown-frame".to_owned());
            out.storage.insert(own);
            return;
        };
        let Some(decl) = iface.iter().find(|d| d.name == name) else {
            out.widened.insert("undeclared-local".to_owned());
            out.storage.insert(own);
            return;
        };
        let is_fb = matches!(kind, UnitKind::Fb | UnitKind::Aoi);
        let mut path = vec![Sel::Field(name.to_owned())];
        path.extend(loc.path.iter().cloned());
        if is_fb && is_instance_member(decl.scope) {
            out.storage.insert(Storage {
                frame: None,
                loc: self.instance_storage(frame, &path),
            });
        } else {
            out.storage.insert(own);
            // A parameter instance of FB type: all instances of that FB (CI).
            if let Some(fb) = self.types.instance_fb(&decl.ty) {
                out.widened.insert("parameter-instance".to_owned());
                out.storage.insert(Storage {
                    frame: None,
                    loc: self.instance_storage(fb, &loc.path),
                });
            }
        }
        let formal = matches!(decl.scope, Scope::InOut)
            || (!is_fb && matches!(decl.scope, Scope::Input | Scope::Output));
        if !formal {
            return;
        }
        let Some(bs) = self.model.bindings.get(&(frame.clone(), name.to_owned())) else {
            return;
        };
        let callers: BTreeSet<&Sik> = bs.iter().map(|b| &b.site.unit).collect();
        if bs.len() > 1 || callers.len() > 1 {
            out.widened.insert("shared-formal".to_owned());
        }
        for b in bs {
            if let Actual::Loc(a) = &b.actual {
                let mut target = a.clone();
                target.path.extend(loc.path.iter().cloned());
                work.push((b.site.unit.clone(), target, depth + 1));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_ir::{Declaration, ExprPool, Network, NetworkContent, Op, OpOrder, Type};
    use std::collections::BTreeMap as Map;

    fn dev() -> Sik {
        Sik::device("cpu0")
    }

    fn call(callee: &Sik, io_bind: (&str, Location), in_pin: (&str, Location)) -> Network {
        let mut exprs = ExprPool::new();
        let t = exprs
            .intern(lp_ir::Expr::Const(lp_ir::Literal::bool(true)))
            .unwrap();
        let r = exprs.intern(lp_ir::Expr::Read(in_pin.1)).unwrap();
        let op = Op::new(
            OpKind::Call {
                callee: Callee::Unit(callee.clone()),
                instance: None,
                in_bind: [(in_pin.0.to_owned(), PinIn::Expr(r))]
                    .into_iter()
                    .collect(),
                inout_bind: [(io_bind.0.to_owned(), PinOut::Loc(io_bind.1))]
                    .into_iter()
                    .collect(),
                out_bind: Map::new(),
                en: t,
            },
            t,
        );
        Network::new(
            1,
            lp_ir::Fact::not_recorded(),
            NetworkContent::Empty,
            NetworkOps {
                exprs,
                ops: vec![op],
                order: OpOrder::Sequential,
            },
        )
    }

    #[test]
    fn fc_formals_alias_their_actuals_transitively() {
        let d = dev();
        let fc = Sik::siemens_unit(&d, "", "Fc");
        let fb = Sik::siemens_unit(&d, "", "Fb");
        let tag = Sik::tag(&d, "T");
        let mut func = Unit::new(fc.clone(), UnitKind::Fc, "Fc");
        func.interface = vec![
            Declaration::new("io", Scope::InOut, Type::elementary("Int")),
            Declaration::new("i", Scope::Input, Type::elementary("Int")),
        ];
        let mut block = Unit::new(fb.clone(), UnitKind::Fb, "Fb");
        block.interface = vec![Declaration::new(
            "s",
            Scope::Static,
            Type::elementary("Int"),
        )];
        block.body = Some(Body::Networks(vec![call(
            &fc,
            ("io", Location::local("s", &[])),
            ("i", Location::decl(tag.clone(), &[])),
        )]));
        let units: Map<Sik, Unit> = [(fc.clone(), func), (fb.clone(), block)]
            .into_iter()
            .collect();
        let types = TypeTable::new(units.values());
        let model = AliasModel::build(&units, &GlobalScope::new());
        let m = AliasCx {
            model: &model,
            units: &units,
            types: &types,
        };
        let set = m.resolve(&fc, &Location::local("io", &[]));
        assert!(set.storage.contains(&Storage {
            frame: None,
            loc: Location {
                root: Root::InstT { fb: fb.clone() },
                path: vec![Sel::Field("s".into())]
            }
        }));
        assert!(set.storage.contains(&Storage {
            frame: Some(fc.clone()),
            loc: Location::local("io", &[])
        }));
        let input = m.resolve(&fc, &Location::local("i", &[]));
        assert!(input.storage.contains(&Storage {
            frame: None,
            loc: Location::decl(tag, &[])
        }));
    }
}
