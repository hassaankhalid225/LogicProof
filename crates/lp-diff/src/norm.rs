//! Normalised semantic values of ops and expressions for comparison across versions.
//!
//! The values mirror the `op` hash input of `lp-ir` (`IR_SPEC.md` §11; `lp-ir` D-06, D-07):
//! commutative operands sorted by canonical bytes, literals by value, locations by SIK or
//! unit-local name. The old version's locations are first mapped through the matched renames
//! (§f.3 Level 1), so an op that differs only by a renamed callee, tag, DB or member compares
//! equal (`DESIGN_NOTES.md` DF-05). Values are compared, never hashed or emitted.

use std::collections::BTreeMap;

use lp_canon::{Object, Value, to_canonical_bytes};
use lp_ir::{
    Callee, Expr, ExprId, Form, Location, NetworkOps, Op, OpKind, PinIn, PinOut, Root, Sel, Sik,
    ToCanonical,
};

/// Renames found by matching (old → new).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Renames {
    /// Units (code and data) renamed: old SIK → new SIK.
    pub units: BTreeMap<Sik, Sik>,
    /// Global tags renamed: old SIK → new SIK.
    pub tags: BTreeMap<Sik, Sik>,
    /// Interface members renamed per unit (keyed by the **old** unit SIK): old → new name.
    pub members: BTreeMap<Sik, BTreeMap<String, String>>,
}

impl Renames {
    /// The new SIK of an old unit SIK (itself if not renamed).
    pub fn unit(&self, s: &Sik) -> Sik {
        self.units.get(s).cloned().unwrap_or_else(|| s.clone())
    }

    fn member(&self, unit: &Sik, name: &str) -> String {
        self.members
            .get(unit)
            .and_then(|m| m.get(name))
            .cloned()
            .unwrap_or_else(|| name.to_owned())
    }

    fn first_field(&self, unit: &Sik, path: &[Sel]) -> Vec<Sel> {
        let mut p = path.to_vec();
        if let Some(Sel::Field(f)) = p.first_mut() {
            *f = self.member(unit, f);
        }
        p
    }

    /// Maps an old-version location into the new version's names. `home` is the old SIK of
    /// the unit that contains the reference (for `Root::Local`).
    pub fn loc(&self, l: &Location, home: Option<&Sik>) -> Location {
        match &l.root {
            Root::Decl { sik } => Location {
                root: Root::Decl {
                    sik: self.tags.get(sik).cloned().unwrap_or_else(|| sik.clone()),
                },
                path: l.path.clone(),
            },
            Root::Db { sik } => Location {
                root: Root::Db {
                    sik: self.unit(sik),
                },
                path: self.first_field(sik, &l.path),
            },
            Root::InstT { fb } => Location {
                root: Root::InstT { fb: self.unit(fb) },
                path: self.first_field(fb, &l.path),
            },
            Root::Local { name } => Location {
                root: Root::Local {
                    name: home.map_or_else(|| name.clone(), |h| self.member(h, name)),
                },
                path: l.path.clone(),
            },
            _ => l.clone(),
        }
    }

    /// `true` if nothing was renamed.
    pub fn is_empty(&self) -> bool {
        self.units.is_empty() && self.tags.is_empty() && self.members.is_empty()
    }
}

#[derive(Clone)]
enum KeyState {
    Todo,
    Busy,
    Done(String),
}

/// Builds normalised values and keys for the ops of one network of one version.
pub struct Normaliser<'a> {
    net: &'a NetworkOps,
    renames: Option<&'a Renames>,
    home: Option<&'a Sik>,
    keys: Vec<KeyState>,
    memo: BTreeMap<u32, Value>,
}

fn obj<const N: usize>(members: [(&str, Value); N]) -> Object {
    members.into_iter().collect()
}

fn sorted(mut v: Vec<Value>) -> Value {
    v.sort_by_cached_key(to_canonical_bytes);
    Value::Array(v)
}

impl<'a> Normaliser<'a> {
    /// `renames` is `Some` for the old version (its names are mapped to the new ones). `home`
    /// is the unit SIK in that version.
    pub fn new(net: &'a NetworkOps, renames: Option<&'a Renames>, home: Option<&'a Sik>) -> Self {
        Self {
            net,
            renames,
            home,
            keys: vec![KeyState::Todo; net.ops.len()],
            memo: BTreeMap::new(),
        }
    }

    /// The key of op `i`: SHA-256 (hex) of the canonical bytes of its normalised value. Equal
    /// keys mean equal ops modulo renames. An `OpResult` reference uses the referenced op's
    /// key (Merkle style, like the `op` hash).
    pub fn key(&mut self, i: usize) -> String {
        match self.keys.get(i) {
            None => return "dangling".to_owned(),
            Some(KeyState::Done(k)) => return k.clone(),
            Some(KeyState::Busy) => return "cycle".to_owned(),
            Some(KeyState::Todo) => {}
        }
        self.keys[i] = KeyState::Busy;
        let net = self.net;
        let v = self.op(&net.ops[i]);
        let k = lp_canon::sha256(&to_canonical_bytes(&v)).to_hex();
        self.keys[i] = KeyState::Done(k.clone());
        k
    }

    /// A location, renamed if this is the old version.
    pub fn loc(&self, l: &Location) -> Value {
        match self.renames {
            Some(r) => r.loc(l, self.home).to_canonical(Form::Semantic),
            None => l.to_canonical(Form::Semantic),
        }
    }

    fn sik(&self, s: &Sik) -> String {
        self.renames
            .map_or_else(|| s.as_str().to_owned(), |r| r.unit(s).as_str().to_owned())
    }

    /// The value of an expression.
    pub fn expr(&mut self, id: ExprId) -> Value {
        if let Some(v) = self.memo.get(&id.0) {
            return v.clone();
        }
        let v = match self.net.exprs.get(id) {
            None => obj([("k", "dangling".into())]).into(),
            Some(e) => self.expr_uncached(&e.clone()),
        };
        self.memo.insert(id.0, v.clone());
        v
    }

    fn expr_uncached(&mut self, e: &Expr) -> Value {
        match e {
            Expr::Const(lit) => obj([
                ("k", "const".into()),
                ("lit", lit.to_canonical(Form::Semantic)),
            ]),
            Expr::Read(l) => obj([("k", "read".into()), ("loc", self.loc(l))]),
            Expr::Unary { op, arg } => obj([
                ("k", "unary".into()),
                ("op", op.as_str().into()),
                ("arg", self.expr(*arg)),
            ]),
            Expr::Binary { op, lhs, rhs } => obj([
                ("k", "binary".into()),
                ("op", op.as_str().into()),
                ("l", self.expr(*lhs)),
                ("r", self.expr(*rhs)),
            ]),
            Expr::Nary { op, args } => {
                let args = args.iter().map(|a| self.expr(*a)).collect();
                obj([
                    ("k", "nary".into()),
                    ("op", op.as_str().into()),
                    ("args", sorted(args)),
                ])
            }
            Expr::Ite { cond, then, els } => obj([
                ("k", "ite".into()),
                ("c", self.expr(*cond)),
                ("t", self.expr(*then)),
                ("e", self.expr(*els)),
            ]),
            Expr::Cmp { op, lhs, rhs } => obj([
                ("k", "cmp".into()),
                ("op", op.as_str().into()),
                ("l", self.expr(*lhs)),
                ("r", self.expr(*rhs)),
            ]),
            Expr::PureCall { catalogue_id, args } => obj([
                ("k", "call".into()),
                ("id", catalogue_id.as_str().into()),
                (
                    "args",
                    Value::Array(args.iter().map(|a| self.expr(*a)).collect()),
                ),
            ]),
            Expr::Opaque { reason, inputs } => {
                let mut v: Vec<Value> = inputs.iter().map(|a| self.expr(*a)).collect();
                v.sort_by_cached_key(to_canonical_bytes);
                v.dedup();
                obj([
                    ("k", "opaque".into()),
                    ("reason", reason.as_str().into()),
                    ("inputs", Value::Array(v)),
                ])
            }
            Expr::OpResult { op, pin } => obj([
                ("k", "result".into()),
                ("op", Value::from(self.key(*op as usize))),
                ("pin", pin.as_str().into()),
            ]),
        }
        .into()
    }

    fn pins_in(&mut self, pins: &BTreeMap<String, PinIn>) -> Value {
        let mut o = Object::new();
        for (name, p) in pins {
            let v = match p {
                PinIn::Expr(e) => self.expr(*e),
                PinIn::NotSupplied => obj([("k", "not-supplied".into())]).into(),
            };
            o.insert(name.clone(), v);
        }
        o.into()
    }

    fn pins_out(&self, pins: &BTreeMap<String, PinOut>) -> Value {
        let mut o = Object::new();
        for (name, p) in pins {
            let v = match p {
                PinOut::Loc(l) => self.loc(l),
                PinOut::NotSupplied => obj([("k", "not-supplied".into())]).into(),
            };
            o.insert(name.clone(), v);
        }
        o.into()
    }

    /// The normalised value of an op (kind fields, guard, widening).
    #[allow(
        clippy::too_many_lines,
        reason = "one arm per op kind, mirroring the lp-ir op hash"
    )]
    pub fn op(&mut self, op: &Op) -> Value {
        let mut o = match &op.kind {
            OpKind::Assign { target, value } => {
                obj([("target", self.loc(target)), ("value", self.expr(*value))])
            }
            OpKind::SetReset {
                target,
                set,
                reset,
                dominance,
            } => obj([
                ("target", self.loc(target)),
                ("set", self.expr(*set)),
                ("reset", self.expr(*reset)),
                ("dominance", format!("{dominance:?}").to_lowercase().into()),
            ]),
            OpKind::Edge {
                edge,
                input,
                mem,
                out,
            } => {
                let mut o = obj([
                    ("edge", format!("{edge:?}").to_lowercase().into()),
                    ("input", self.expr(*input)),
                    ("mem", self.loc(mem)),
                ]);
                if let Some(out) = out {
                    o.insert("out", self.loc(out));
                }
                o
            }
            OpKind::Stateful {
                catalogue_id,
                version,
                instance,
                in_bind,
                out_bind,
            } => obj([
                ("id", catalogue_id.as_str().into()),
                ("version", version.to_canonical_value()),
                ("instance", self.loc(instance)),
                ("in", self.pins_in(in_bind)),
                ("out", self.pins_out(out_bind)),
            ]),
            OpKind::Call {
                callee,
                instance,
                in_bind,
                inout_bind,
                out_bind,
                en,
            } => {
                let callee = match callee {
                    Callee::Unit(s) => obj([("k", "unit".into()), ("sik", self.sik(s).into())]),
                    Callee::Unresolved(n) => {
                        obj([("k", "unresolved".into()), ("name", n.as_str().into())])
                    }
                };
                let mut o = obj([
                    ("callee", callee.into()),
                    ("in", self.pins_in(in_bind)),
                    ("inout", self.pins_out(inout_bind)),
                    ("out", self.pins_out(out_bind)),
                    ("en", self.expr(*en)),
                ]);
                if let Some(i) = instance {
                    o.insert("instance", self.loc(i));
                }
                o
            }
            OpKind::Jump {
                cond,
                target,
                negate,
            } => obj([
                ("cond", self.expr(*cond)),
                ("label", target.as_str().into()),
                ("negate", (*negate).into()),
            ]),
            OpKind::JumpList { index, targets } => obj([
                ("index", self.expr(*index)),
                (
                    "labels",
                    Value::Array(targets.iter().map(|t| t.as_str().into()).collect()),
                ),
            ]),
            OpKind::Return { cond } => obj([("cond", self.expr(*cond))]),
            OpKind::ZoneBegin { zone, cond } | OpKind::ZoneEnd { zone, cond } => obj([
                ("zone", format!("{zone:?}").to_lowercase().into()),
                ("cond", self.expr(*cond)),
            ]),
            OpKind::Label { name } => obj([("name", name.as_str().into())]),
            OpKind::Opaque {
                reason,
                reads,
                writes,
                state,
                content_status,
            } => obj([
                ("reason", reason.as_str().into()),
                ("reads", sorted(reads.iter().map(|l| self.loc(l)).collect())),
                (
                    "writes",
                    sorted(writes.iter().map(|l| self.loc(l)).collect()),
                ),
                ("state", self.loc(state)),
                ("content", content_status.as_str().into()),
            ]),
        };
        o.insert("k", op.kind.name());
        o.insert("guard", self.expr(op.guard));
        o.insert(
            "widening",
            Value::Array(
                op.widening
                    .iter()
                    .map(|w| Value::from(w.as_str()))
                    .collect(),
            ),
        );
        o.into()
    }
}

/// Canonical value of a fact (helper trait so `Fact<String>` versions compare by value).
trait FactValue {
    fn to_canonical_value(&self) -> Value;
}

impl FactValue for lp_ir::Fact<String> {
    fn to_canonical_value(&self) -> Value {
        match self {
            lp_ir::Fact::Known { value, source, .. } => obj([
                ("src", source.as_str().into()),
                ("v", value.as_str().into()),
            ])
            .into(),
            lp_ir::Fact::Unknown { reason } => obj([("unknown", reason.as_str().into())]).into(),
        }
    }
}
