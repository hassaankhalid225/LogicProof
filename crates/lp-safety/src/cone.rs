//! A syntactic, flow-insensitive dependence cone over safety code, for mapping suggestions
//! only (`DESIGN_NOTES.md` SB-07). It is **not** the slice (`lp-slice` computes that on the
//! ScanDG): it ignores order, guards and kills, connects call parameters coarsely, and is used
//! to group inputs with outputs in suggestions that a person then confirms or rejects.

use std::collections::{BTreeMap, BTreeSet};

use lp_catalog::Catalogue;
use lp_ir::{
    Body, Callee, Location, OpKind, OpaqueReason, PinIn, PinOut, PseudoKind, Root, Scope, Sel, Sik,
    Type, Unit,
};
use lp_model::ProjectModel;
use lp_model::access::{expr_reads, op_access};
use lp_model::calls::Target;

use crate::boundary::Boundary;
use crate::refs::overlaps;

/// A location with its frame (`Some(unit)` for locals of that unit).
pub type Key = (Option<Sik>, Location);

type RootKey = (Option<Sik>, Root);

#[derive(Debug, Clone)]
struct Effect {
    unit: Sik,
    reads: Vec<Key>,
    writes: Vec<Key>,
    safety_ops: BTreeSet<String>,
    provisional: bool,
}

/// The result of one cone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cone {
    /// Every location reached (seed included).
    pub keys: BTreeSet<Key>,
    /// Units whose ops contribute.
    pub units: BTreeSet<Sik>,
    /// Catalogue ids of F-system instructions that contribute.
    pub safety_ops: BTreeSet<String>,
    /// Why the cone may be incomplete.
    pub incomplete: BTreeSet<String>,
    /// A provisional opaque op (SD graphical network, IR-39) contributes.
    pub provisional: bool,
}

/// Effects of safety code (and of parameters passed into it), indexed by written root.
#[derive(Debug, Clone, Default)]
pub struct ConeIndex {
    effects: Vec<Effect>,
    writers: BTreeMap<RootKey, Vec<(Location, usize)>>,
    top_writers: Vec<usize>,
}

impl Effect {
    fn new(unit: &Sik, reads: Vec<Key>, writes: Vec<Key>) -> Self {
        Self {
            unit: unit.clone(),
            reads,
            writes,
            safety_ops: BTreeSet::new(),
            provisional: false,
        }
    }
}

fn key(frame: &Sik, loc: &Location) -> Key {
    match loc.root {
        Root::Local { .. } => (Some(frame.clone()), loc.clone()),
        _ => (None, loc.clone()),
    }
}

fn safety_op(cat: Option<&Catalogue>, id: &str) -> bool {
    cat.and_then(|c| c.entry(id)).is_some_and(|e| e.safety_op)
}

fn local_sys_type<'a>(u: &'a Unit, loc: &Location) -> Option<&'a str> {
    let Root::Local { name } = &loc.root else {
        return None;
    };
    u.interface.iter().find(|d| &d.name == name).and_then(|d| {
        if let Type::SysInstance { catalogue_id, .. } = &d.ty {
            Some(lp_ir::sys_entry_id(catalogue_id))
        } else {
            None
        }
    })
}

impl ConeIndex {
    /// Collects the effects of every F-unit and of every call into an F-unit.
    pub fn build(model: &ProjectModel, boundary: &Boundary) -> Self {
        let mut ix = Self::default();
        let Some(dev) = model.project.devices.get(&model.device) else {
            return ix;
        };
        let cat = Catalogue::builtin().ok();
        for sik in boundary.f_units.keys() {
            let Some(u) = dev.units.get(sik) else {
                continue;
            };
            match &u.body {
                Some(Body::Networks(nets)) => {
                    for net in nets {
                        for op in &net.ops.ops {
                            let acc = op_access(&net.ops, op);
                            let mut e = Effect::new(
                                sik,
                                acc.reads.iter().map(|l| key(sik, l)).collect(),
                                acc.writes.iter().map(|l| key(sik, l)).collect(),
                            );
                            match &op.kind {
                                OpKind::Stateful { catalogue_id, .. }
                                    if safety_op(cat, catalogue_id) =>
                                {
                                    e.safety_ops.insert(catalogue_id.clone());
                                }
                                OpKind::Opaque { reason, .. } => {
                                    e.provisional =
                                        matches!(reason, OpaqueReason::SdGraphicalProvisional);
                                    for l in &acc.reads {
                                        if let Some(id) = local_sys_type(u, l)
                                            && safety_op(cat, id)
                                        {
                                            e.safety_ops.insert(id.to_owned());
                                        }
                                    }
                                }
                                _ => {}
                            }
                            ix.push(e);
                        }
                    }
                }
                Some(Body::Opaque(b)) => {
                    let ops: Vec<Key> = b
                        .operand_set
                        .value()
                        .map(|s| s.iter().map(|l| key(sik, l)).collect())
                        .unwrap_or_default();
                    let mut reads = ops.clone();
                    let mut writes = ops;
                    if !b.operand_set.is_known()
                        || b.content_status == lp_ir::ContentStatus::Invisible
                    {
                        reads.push((None, Location::top()));
                        writes.push((None, Location::top()));
                    }
                    ix.push(Effect::new(sik, reads, writes));
                }
                None => {}
            }
        }
        ix.parameters(model, boundary);
        ix
    }

    /// Parameter passing into F-units (from any caller) and out of F-units into F callers.
    fn parameters(&mut self, model: &ProjectModel, boundary: &Boundary) {
        let Some(dev) = model.project.devices.get(&model.device) else {
            return;
        };
        for e in &model.calls.edges {
            let Target::Unit(callee) = &e.target else {
                continue;
            };
            if !boundary.f_units.contains_key(callee) {
                continue;
            }
            let site_unit = &e.site.unit;
            let Some(Body::Networks(nets)) = dev.units.get(site_unit).and_then(|u| u.body.as_ref())
            else {
                continue;
            };
            let Some(net) = nets.iter().find(|n| n.ordinal == e.site.network) else {
                continue;
            };
            let Some(op) = usize::try_from(e.site.index)
                .ok()
                .and_then(|i| net.ops.ops.get(i))
            else {
                continue;
            };
            let OpKind::Call {
                callee: Callee::Unit(c),
                instance,
                in_bind,
                inout_bind,
                out_bind,
                ..
            } = &op.kind
            else {
                continue;
            };
            if c != callee {
                continue;
            }
            let formal = |name: &str| (Some(callee.clone()), Location::local(name, &[]));
            for (f, p) in in_bind {
                if let PinIn::Expr(x) = p {
                    let mut reads = BTreeSet::new();
                    expr_reads(&net.ops, *x, &mut reads);
                    self.push(Effect::new(
                        site_unit,
                        reads.iter().map(|l| key(site_unit, l)).collect(),
                        vec![formal(f)],
                    ));
                }
            }
            for (f, p) in inout_bind {
                if let PinOut::Loc(l) = p {
                    self.push(Effect::new(
                        site_unit,
                        vec![key(site_unit, l)],
                        vec![formal(f)],
                    ));
                    self.push(Effect::new(
                        callee,
                        vec![formal(f)],
                        vec![key(site_unit, l)],
                    ));
                }
            }
            for (f, p) in out_bind {
                if let PinOut::Loc(l) = p {
                    self.push(Effect::new(
                        callee,
                        vec![formal(f)],
                        vec![key(site_unit, l)],
                    ));
                }
            }
            // Outputs read later through the instance (`#inst.Q`).
            if let (Some(inst), Some(cu)) = (instance, dev.units.get(callee)) {
                for d in cu
                    .interface
                    .iter()
                    .filter(|d| matches!(d.scope, Scope::Output | Scope::InOut))
                {
                    self.push(Effect::new(
                        callee,
                        vec![formal(&d.name)],
                        vec![key(
                            site_unit,
                            &inst.clone().with(Sel::Field(d.name.clone())),
                        )],
                    ));
                }
            }
        }
    }

    fn push(&mut self, e: Effect) {
        let i = self.effects.len();
        for (frame, loc) in &e.writes {
            if matches!(
                loc.root,
                Root::Pseudo {
                    kind: PseudoKind::Top,
                    ..
                }
            ) {
                self.top_writers.push(i);
            } else {
                self.writers
                    .entry((frame.clone(), loc.root.clone()))
                    .or_default()
                    .push((loc.clone(), i));
            }
        }
        self.effects.push(e);
    }

    /// The cone of a global location.
    pub fn cone(&self, seed: &Location) -> Cone {
        let mut c = Cone::default();
        let mut visited: BTreeSet<usize> = BTreeSet::new();
        let mut work: Vec<Key> = vec![(None, seed.clone())];
        while let Some(k) = work.pop() {
            if !c.keys.insert(k.clone()) {
                continue;
            }
            match &k.1.root {
                Root::Pseudo {
                    kind: PseudoKind::Top,
                    ..
                } => {
                    c.incomplete.insert("reads-top".to_owned());
                    continue;
                }
                Root::Pseudo {
                    kind: PseudoKind::Unresolved,
                    key,
                } => {
                    c.incomplete.insert(format!("unresolved-symbol:{key}"));
                    continue;
                }
                _ => {}
            }
            let mut hits: Vec<usize> = self
                .writers
                .get(&(k.0.clone(), k.1.root.clone()))
                .into_iter()
                .flatten()
                .filter(|(l, _)| overlaps(l, &k.1))
                .map(|(_, i)| *i)
                .collect();
            if !self.top_writers.is_empty() {
                c.incomplete.insert("writes-top".to_owned());
                hits.extend(self.top_writers.iter().copied());
            }
            for i in hits {
                if !visited.insert(i) {
                    continue;
                }
                let Some(e) = self.effects.get(i) else {
                    continue;
                };
                c.units.insert(e.unit.clone());
                c.safety_ops.extend(e.safety_ops.iter().cloned());
                c.provisional |= e.provisional;
                work.extend(e.reads.iter().cloned());
            }
        }
        c
    }
}
