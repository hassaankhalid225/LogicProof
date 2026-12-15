//! Per-op reads and writes (def/use) as the lowering intends them to be read
//! (`IR_SPEC.md` §6, IR-16, IR-19, IR-20, IR-21; `DESIGN_NOTES.md` L-06).
//!
//! A write is a **must**-definition only if the op always performs it (guard and `EN` are
//! `TRUE`) and the location is precise (no `AnyElem`, no `Top`, no unresolved root, no
//! widening). Everything else is a **may**-definition. A call of an unresolved callee has
//! unknown effects: analysis treats it as reading and writing `Top` (D-05).

use std::collections::BTreeSet;

use lp_ir::{
    Expr, ExprId, Location, NetworkOps, OpKind, PinIn, PinOut, PseudoKind, Root, Sel, Widening,
};

/// Reads and writes of one op.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DefUse {
    /// Locations whose values the op uses (data dependence).
    pub uses: BTreeSet<Location>,
    /// Locations read by the guard or `EN` (control dependence).
    pub control_uses: BTreeSet<Location>,
    /// Locations the op always writes.
    pub must_defs: BTreeSet<Location>,
    /// Locations the op may write.
    pub may_defs: BTreeSet<Location>,
    /// The op's effects are not known (unresolved callee): reads and writes `Top`.
    pub unknown_effects: bool,
}

/// Locations read by an expression tree.
pub fn expr_reads(ops: &NetworkOps, root: ExprId) -> BTreeSet<Location> {
    let mut out = BTreeSet::new();
    let mut stack = vec![root];
    let mut seen = BTreeSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(e) = ops.exprs.get(id) {
            if let Expr::Read(loc) = e {
                out.insert(loc.clone());
            }
            stack.extend(e.children());
        }
    }
    out
}

/// `true` if a location names exactly one storage place.
pub fn is_precise(loc: &Location) -> bool {
    !matches!(
        loc.root,
        Root::Pseudo {
            kind: PseudoKind::Top | PseudoKind::Unresolved,
            ..
        }
    ) && !loc.path.iter().any(|s| matches!(s, Sel::AnyElem))
}

#[allow(clippy::too_many_lines)] // one arm per op kind
/// Def/use of op `index`, or `None` if there is no such op.
pub fn op_defuse(ops: &NetworkOps, index: usize) -> Option<DefUse> {
    let op = ops.ops.get(index)?;
    let mut du = DefUse::default();
    let always = ops.exprs.is_true(op.guard);
    du.control_uses.extend(expr_reads(ops, op.guard));
    // A byte/word slice write changes part of its location only (L-08).
    let widened = op
        .widening
        .iter()
        .any(|w| matches!(w, Widening::Other(s) if s == "partial-slice"));
    let def = |du: &mut DefUse, loc: &Location, sure: bool| {
        if sure && !widened && is_precise(loc) {
            du.must_defs.insert(loc.clone());
        } else {
            du.may_defs.insert(loc.clone());
        }
    };
    let pin_ins = |du: &mut DefUse, bind: &std::collections::BTreeMap<String, PinIn>| {
        for p in bind.values() {
            if let PinIn::Expr(e) = p {
                du.uses.extend(expr_reads(ops, *e));
            }
        }
    };
    match &op.kind {
        OpKind::Assign { target, value } => {
            du.uses.extend(expr_reads(ops, *value));
            def(&mut du, target, always);
        }
        OpKind::SetReset {
            target, set, reset, ..
        } => {
            du.uses.extend(expr_reads(ops, *set));
            du.uses.extend(expr_reads(ops, *reset));
            def(&mut du, target, false);
        }
        OpKind::Edge {
            input, mem, out, ..
        } => {
            du.uses.extend(expr_reads(ops, *input));
            du.uses.insert(mem.clone());
            def(&mut du, mem, always);
            if let Some(o) = out {
                def(&mut du, o, always);
            }
        }
        OpKind::Stateful {
            instance,
            in_bind,
            out_bind,
            ..
        } => {
            pin_ins(&mut du, in_bind);
            du.uses.insert(instance.clone());
            du.may_defs.insert(instance.clone());
            for p in out_bind.values() {
                if let PinOut::Loc(l) = p {
                    def(&mut du, l, false);
                }
            }
        }
        OpKind::Call {
            callee,
            instance,
            in_bind,
            inout_bind,
            out_bind,
            en,
        } => {
            pin_ins(&mut du, in_bind);
            du.control_uses.extend(expr_reads(ops, *en));
            let sure = always && ops.exprs.is_true(*en);
            if let Some(i) = instance {
                // Instance state is read and written by the call (IR-19).
                du.uses.insert(i.clone());
                du.may_defs.insert(i.clone());
            }
            for p in inout_bind.values() {
                if let PinOut::Loc(l) = p {
                    du.uses.insert(l.clone());
                    def(&mut du, l, false);
                }
            }
            for p in out_bind.values() {
                if let PinOut::Loc(l) = p {
                    def(&mut du, l, sure);
                }
            }
            if matches!(callee, lp_ir::Callee::Unresolved(_)) {
                du.unknown_effects = true;
                du.uses.insert(Location::top());
                du.may_defs.insert(Location::top());
            }
        }
        OpKind::Jump { cond, .. }
        | OpKind::Return { cond }
        | OpKind::JumpList { index: cond, .. }
        | OpKind::ZoneBegin { cond, .. }
        | OpKind::ZoneEnd { cond, .. } => {
            du.control_uses.extend(expr_reads(ops, *cond));
        }
        OpKind::Label { .. } => {}
        OpKind::Opaque {
            reads,
            writes,
            state,
            ..
        } => {
            du.uses.extend(reads.iter().cloned());
            du.uses.insert(state.clone());
            du.may_defs.extend(writes.iter().cloned());
            du.may_defs.insert(state.clone());
        }
    }
    Some(du)
}
