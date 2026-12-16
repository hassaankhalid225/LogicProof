//! Frames: the analysed copies of unit bodies (`ANALYSIS_SPEC.md` §b.3 step 3, §d.3).
//!
//! - `ci`: one shared frame per code unit; every call site of the unit links to it.
//! - `is`: one clone per call path from each context root (task OB, F-runtime group main
//!   block, `$unscheduled` root). An FB clone knows the concrete storage of its instance, so
//!   its members are that storage rather than `InstT(F)`. Recursion (IR-11) and calls beyond
//!   the clone budget (AN-04, a count, never a time, D-03) fall back to shared frames, which
//!   are context-insensitive below that point.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use lp_ir::{Body, Callee, Location, OpKind, Root, Sel, Sik, Unit, UnitKind};
use lp_model::ProjectModel;
use lp_model::calls::is_code;

use crate::Mode;

/// One frame.
#[derive(Debug, Clone)]
pub(crate) struct Frame {
    pub unit: Sik,
    pub shared: bool,
    /// Call path: (caller frame, network ordinal, op index) per call.
    pub path: Vec<(u32, u32, u32)>,
    /// Instance storage of an FB frame: `None` = `InstT(unit)`.
    pub inst_root: Option<Location>,
    pub contexts: BTreeSet<u32>,
    pub root_of: BTreeSet<u32>,
    /// Call sites linked to this frame: (caller frame, network ordinal, op index).
    pub sites: Vec<(u32, u32, u32)>,
    /// Callee frame per call op (network ordinal, op index).
    pub targets: BTreeMap<(u32, u32), u32>,
    /// No resolved caller and not a context root: entered from unknown code.
    pub external_unknown: bool,
}

/// The frames of a project and the execution contexts.
#[derive(Debug, Clone, Default)]
pub(crate) struct Frames {
    pub frames: Vec<Frame>,
    /// Context SIKs (index = context id).
    pub contexts: Vec<Sik>,
    pub context_kinds: Vec<&'static str>,
    pub restart_only: Vec<bool>,
    /// Calls that fell back to a shared frame in `is` mode (AN-04): (unit, reason).
    pub fallbacks: Vec<(Sik, &'static str)>,
    /// Ops cloned in `is` mode.
    pub cloned_ops: u64,
}

fn op_count(u: &Unit) -> u64 {
    match &u.body {
        Some(Body::Networks(n)) => n.iter().map(|n| n.ops.ops.len() as u64).sum(),
        Some(Body::Opaque(_)) => 1,
        None => 0,
    }
}

/// The code unit a call op calls, if it is a resolved code unit.
pub(crate) fn call_target<'a>(units: &'a BTreeMap<Sik, Unit>, kind: &OpKind) -> Option<&'a Sik> {
    match kind {
        OpKind::Call {
            callee: Callee::Unit(u),
            ..
        } => units
            .get_key_value(u)
            .filter(|(_, x)| is_code(x.kind))
            .map(|(k, _)| k),
        _ => None,
    }
}

/// Every call op of a unit body: (network ordinal, op index, callee, instance).
fn calls_of<'a>(
    units: &'a BTreeMap<Sik, Unit>,
    u: &'a Unit,
) -> Vec<(u32, u32, &'a Sik, Option<&'a Location>)> {
    let mut out = Vec::new();
    let Some(Body::Networks(nets)) = &u.body else {
        return out;
    };
    for net in nets {
        for (i, op) in (0_u32..).zip(&net.ops.ops) {
            if let Some(t) = call_target(units, &op.kind) {
                let inst = match &op.kind {
                    OpKind::Call { instance, .. } => instance.as_ref(),
                    _ => None,
                };
                out.push((net.ordinal, i, t, inst));
            }
        }
    }
    out
}

/// The instance storage of a call `instance` written in a caller frame (`is` mode).
fn instance_storage(caller: &Frame, caller_unit: &Unit, inst: &Location) -> Option<Location> {
    match &inst.root {
        // Instance DBs and AOI-typed tags (L5X) are the instance storage.
        Root::Db { .. } | Root::Decl { .. } => Some(inst.clone()),
        Root::Local { name } => {
            if !matches!(caller_unit.kind, UnitKind::Fb | UnitKind::Aoi) {
                return None;
            }
            let d = caller_unit.interface.iter().find(|d| &d.name == name)?;
            if !lp_model::types::is_instance_member(d.scope)
                || matches!(d.scope, lp_ir::Scope::InOut)
            {
                return None;
            }
            let base = caller.inst_root.clone().unwrap_or_else(|| Location {
                root: Root::InstT {
                    fb: caller.unit.clone(),
                },
                path: Vec::new(),
            });
            let mut path = base.path;
            path.push(Sel::Field(name.clone()));
            path.extend(inst.path.iter().cloned());
            Some(Location {
                root: base.root,
                path,
            })
        }
        _ => None,
    }
}

impl Frames {
    #[allow(
        clippy::too_many_lines,
        reason = "ci and is frame construction in one place"
    )]
    pub(crate) fn build(
        units: &BTreeMap<Sik, Unit>,
        model: &ProjectModel,
        mode: Mode,
        budget: u64,
    ) -> Self {
        let mut f = Self::default();
        let ctx_index: BTreeMap<&Sik, u32> = model.tasks.contexts.keys().zip(0_u32..).collect();
        for (sik, c) in &model.tasks.contexts {
            f.contexts.push(sik.clone());
            f.context_kinds.push(c.kind.as_str());
            let restart = model.tasks.tasks.get(sik).is_some_and(|t| {
                t.restart_only || matches!(t.kind.value(), Some(lp_ir::TaskKind::Startup))
            });
            f.restart_only.push(restart);
        }
        // A clone runs in its caller's contexts, restricted to the callee's own contexts: a
        // call of an F-runtime group main block from its OB is the group's activation and runs
        // in the group's context only (lp-model LM-17, G-18).
        let callee_contexts = |parent: &BTreeSet<u32>, u: &Sik| -> BTreeSet<u32> {
            let own: BTreeSet<u32> = model
                .tasks
                .pou_contexts
                .get(u)
                .map(|cs| {
                    cs.iter()
                        .filter_map(|c| ctx_index.get(c).copied())
                        .collect()
                })
                .unwrap_or_default();
            let both: BTreeSet<u32> = parent.intersection(&own).copied().collect();
            if both.is_empty() { own } else { both }
        };
        let contexts_of = |u: &Sik| -> BTreeSet<u32> {
            model
                .tasks
                .pou_contexts
                .get(u)
                .map(|cs| {
                    cs.iter()
                        .filter_map(|c| ctx_index.get(c).copied())
                        .collect()
                })
                .unwrap_or_default()
        };
        let root_of = |u: &Sik| -> BTreeSet<u32> {
            model
                .tasks
                .contexts
                .iter()
                .filter(|(_, c)| c.roots.contains(u))
                .filter_map(|(s, _)| ctx_index.get(s).copied())
                .collect()
        };
        // Units that no task or group executes, with a confirmed task model, get no frame
        // (lp-model LM-18, G-18): their code is not analysed as executing.
        let code: Vec<&Sik> = units
            .iter()
            .filter(|(s, u)| is_code(u.kind) && !model.tasks.not_called.contains(*s))
            .map(|(s, _)| s)
            .collect();
        let mut shared_of: BTreeMap<Sik, u32> = BTreeMap::new();
        let new_shared = |f: &mut Self, shared_of: &mut BTreeMap<Sik, u32>, u: &Sik| -> u32 {
            if let Some(i) = shared_of.get(u) {
                return *i;
            }
            let i = u32::try_from(f.frames.len()).unwrap_or(u32::MAX);
            f.frames.push(Frame {
                unit: u.clone(),
                shared: true,
                path: Vec::new(),
                inst_root: None,
                contexts: contexts_of(u),
                root_of: root_of(u),
                sites: Vec::new(),
                targets: BTreeMap::new(),
                external_unknown: false,
            });
            shared_of.insert(u.clone(), i);
            i
        };
        match mode {
            Mode::Ci => {
                for u in &code {
                    new_shared(&mut f, &mut shared_of, u);
                }
            }
            Mode::Is => {
                let recursive: BTreeSet<&Sik> = model.calls.recursive.iter().flatten().collect();
                let mut queue: VecDeque<u32> = VecDeque::new();
                for (sik, c) in &model.tasks.contexts {
                    let Some(ci) = ctx_index.get(sik).copied() else {
                        continue;
                    };
                    for r in &c.roots {
                        let Some(unit) = units.get(r).filter(|u| is_code(u.kind)) else {
                            continue;
                        };
                        // An FB root with exactly one instance DB runs on that instance.
                        let dbs: Vec<&Sik> = model
                            .aliases
                            .instance_dbs
                            .iter()
                            .filter(|(_, fb)| *fb == r)
                            .map(|(db, _)| db)
                            .collect();
                        let inst_root = match (unit.kind, dbs.as_slice()) {
                            (UnitKind::Fb | UnitKind::Aoi, [one]) => Some(Location {
                                root: Root::Db {
                                    sik: (*one).clone(),
                                },
                                path: Vec::new(),
                            }),
                            _ => None,
                        };
                        f.cloned_ops += op_count(unit);
                        let i = u32::try_from(f.frames.len()).unwrap_or(u32::MAX);
                        f.frames.push(Frame {
                            unit: r.clone(),
                            shared: false,
                            path: Vec::new(),
                            inst_root,
                            contexts: [ci].into(),
                            root_of: [ci].into(),
                            sites: Vec::new(),
                            targets: BTreeMap::new(),
                            external_unknown: false,
                        });
                        queue.push_back(i);
                    }
                }
                while let Some(fi) = queue.pop_front() {
                    let frame = f.frames[fi as usize].clone();
                    let Some(unit) = units.get(&frame.unit) else {
                        continue;
                    };
                    for (net, op, callee, inst) in calls_of(units, unit) {
                        let on_path = callee == &frame.unit
                            || frame
                                .path
                                .iter()
                                .any(|(pf, _, _)| f.frames[*pf as usize].unit == *callee);
                        let callee_unit = &units[callee];
                        let target = if frame.shared {
                            None
                        } else if on_path || recursive.contains(callee) {
                            f.fallbacks.push((callee.clone(), "recursion"));
                            None
                        } else if f.cloned_ops + op_count(callee_unit) > budget {
                            f.fallbacks.push((callee.clone(), "clone-budget"));
                            None
                        } else {
                            Some(())
                        };
                        let ti = if target.is_some() {
                            f.cloned_ops += op_count(callee_unit);
                            let inst_root = match callee_unit.kind {
                                UnitKind::Fb | UnitKind::Aoi => {
                                    inst.and_then(|l| instance_storage(&frame, unit, l))
                                }
                                _ => None,
                            };
                            let mut path = frame.path.clone();
                            path.push((fi, net, op));
                            let i = u32::try_from(f.frames.len()).unwrap_or(u32::MAX);
                            f.frames.push(Frame {
                                unit: callee.clone(),
                                shared: false,
                                path,
                                inst_root,
                                contexts: callee_contexts(&frame.contexts, callee),
                                root_of: BTreeSet::new(),
                                sites: Vec::new(),
                                targets: BTreeMap::new(),
                                external_unknown: false,
                            });
                            queue.push_back(i);
                            i
                        } else {
                            let before = f.frames.len();
                            let i = new_shared(&mut f, &mut shared_of, callee);
                            if f.frames.len() > before {
                                queue.push_back(i);
                            }
                            i
                        };
                        f.frames[fi as usize].targets.insert((net, op), ti);
                    }
                }
                // Code no clone covers (only reachable through unknown code).
                for u in &code {
                    if !f.frames.iter().any(|fr| &fr.unit == *u) {
                        new_shared(&mut f, &mut shared_of, u);
                    }
                }
            }
        }
        // Call targets of shared frames (shared frames call shared frames), and call sites of
        // every frame. The frame list can grow while it is walked.
        let mut fi = 0;
        while fi < f.frames.len() {
            if f.frames[fi].shared {
                let unit_sik = f.frames[fi].unit.clone();
                if let Some(unit) = units.get(&unit_sik) {
                    for (net, op, callee, _) in calls_of(units, unit) {
                        let t = new_shared(&mut f, &mut shared_of, callee);
                        f.frames[fi].targets.insert((net, op), t);
                    }
                }
            }
            fi += 1;
        }
        let fi_u32 = |i: usize| u32::try_from(i).unwrap_or(u32::MAX);
        let mut sites: Vec<(u32, (u32, u32, u32))> = Vec::new();
        for (fi, fr) in f.frames.iter().enumerate() {
            for ((net, op), t) in &fr.targets {
                sites.push((*t, (fi_u32(fi), *net, *op)));
            }
        }
        sites.sort_unstable();
        for (t, s) in sites {
            if let Some(fr) = f.frames.get_mut(t as usize) {
                fr.sites.push(s);
            }
        }
        for fr in &mut f.frames {
            fr.external_unknown = fr.root_of.is_empty() && fr.sites.is_empty();
            if fr.contexts.is_empty() {
                // Not executed by any known context: keep it analysable in every context.
                fr.contexts = (0..u32::try_from(f.contexts.len()).unwrap_or(0)).collect();
            }
        }
        f
    }
}
