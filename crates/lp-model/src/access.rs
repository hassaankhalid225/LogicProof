//! Syntactic reads and writes of L3 ops (`IR_SPEC.md` §6, `ANALYSIS_SPEC.md` §b.10), for the
//! model-level summaries (global accesses per task, `DESIGN_NOTES.md` LM-11).
//!
//! This is a coarse, flow-insensitive view: every location an op names is collected, with
//! writes as may-writes. Precise def/use (must/may, guards, reaching definitions) is
//! `lp_lower::defuse` and `lp-graph`; this module only needs to be a superset of what they use.

use std::collections::BTreeSet;

use lp_ir::{Callee, Expr, ExprId, Location, NetworkOps, Op, OpKind, PinIn, PinOut};

/// Locations an op reads and may write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpAccess {
    /// Read locations.
    pub reads: BTreeSet<Location>,
    /// May-written locations.
    pub writes: BTreeSet<Location>,
}

/// Every location read by expression `id` (iterative; shared sub-expressions visited once).
pub fn expr_reads(ops: &NetworkOps, id: ExprId, out: &mut BTreeSet<Location>) {
    let mut stack = vec![id];
    let mut seen: BTreeSet<ExprId> = BTreeSet::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        match ops.exprs.get(e) {
            Some(Expr::Read(l)) => {
                out.insert(l.clone());
            }
            Some(other) => stack.extend(other.children()),
            None => {}
        }
    }
}

fn pin_in(ops: &NetworkOps, p: &PinIn, out: &mut BTreeSet<Location>) {
    if let PinIn::Expr(e) = p {
        expr_reads(ops, *e, out);
    }
}

fn pin_out(p: &PinOut, out: &mut BTreeSet<Location>) {
    if let PinOut::Loc(l) = p {
        out.insert(l.clone());
    }
}

/// The syntactic access of one op. Unresolved callees read and write `Top` (L-09, Q-L2).
pub fn op_access(ops: &NetworkOps, op: &Op) -> OpAccess {
    let mut a = OpAccess::default();
    expr_reads(ops, op.guard, &mut a.reads);
    match &op.kind {
        OpKind::Assign { target, value } => {
            a.writes.insert(target.clone());
            expr_reads(ops, *value, &mut a.reads);
        }
        OpKind::SetReset {
            target, set, reset, ..
        } => {
            a.writes.insert(target.clone());
            a.reads.insert(target.clone());
            expr_reads(ops, *set, &mut a.reads);
            expr_reads(ops, *reset, &mut a.reads);
        }
        OpKind::Edge {
            input, mem, out, ..
        } => {
            expr_reads(ops, *input, &mut a.reads);
            a.reads.insert(mem.clone());
            a.writes.insert(mem.clone());
            if let Some(o) = out {
                a.writes.insert(o.clone());
            }
        }
        OpKind::Stateful {
            instance,
            in_bind,
            out_bind,
            ..
        } => {
            a.reads.insert(instance.clone());
            a.writes.insert(instance.clone());
            for p in in_bind.values() {
                pin_in(ops, p, &mut a.reads);
            }
            for p in out_bind.values() {
                pin_out(p, &mut a.writes);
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
            expr_reads(ops, *en, &mut a.reads);
            if let Some(i) = instance {
                a.reads.insert(i.clone());
                a.writes.insert(i.clone());
            }
            for p in in_bind.values() {
                pin_in(ops, p, &mut a.reads);
            }
            for p in inout_bind.values() {
                pin_out(p, &mut a.reads);
                pin_out(p, &mut a.writes);
            }
            for p in out_bind.values() {
                pin_out(p, &mut a.writes);
            }
            if matches!(callee, Callee::Unresolved(_)) {
                a.reads.insert(Location::top());
                a.writes.insert(Location::top());
            }
        }
        OpKind::Jump { cond, .. }
        | OpKind::Return { cond }
        | OpKind::ZoneBegin { cond, .. }
        | OpKind::ZoneEnd { cond, .. } => expr_reads(ops, *cond, &mut a.reads),
        OpKind::JumpList { index, .. } => expr_reads(ops, *index, &mut a.reads),
        OpKind::Label { .. } => {}
        OpKind::Opaque {
            reads,
            writes,
            state,
            ..
        } => {
            a.reads.extend(reads.iter().cloned());
            a.writes.extend(writes.iter().cloned());
            a.reads.insert(state.clone());
            a.writes.insert(state.clone());
        }
    }
    a
}
