//! Locations read and written by ops, and a conservative overlap test (`IR_SPEC.md` §5,
//! IR-16, IR-17). Used for the order-sensitivity checks of §f.3 (moved networks) and §f.5
//! (`order`), and to find the ops of a unit that access a changed local declaration (§f.7).

use std::collections::BTreeSet;

use lp_ir::{Expr, ExprId, Location, NetworkOps, Op, OpKind, PinIn, PinOut, PseudoKind, Root, Sel};

/// Reads and writes of one op.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpAccess {
    /// Locations read.
    pub reads: BTreeSet<Location>,
    /// Locations written (may or must).
    pub writes: BTreeSet<Location>,
}

fn reads_of(net: &NetworkOps, id: ExprId, out: &mut BTreeSet<Location>) {
    let mut stack = vec![id];
    let mut seen = BTreeSet::new();
    while let Some(e) = stack.pop() {
        if !seen.insert(e) {
            continue;
        }
        let Some(x) = net.exprs.get(e) else { continue };
        match x {
            Expr::Const(_) | Expr::OpResult { .. } => {}
            Expr::Read(l) => {
                out.insert(l.clone());
            }
            Expr::Unary { arg, .. } => stack.push(*arg),
            Expr::Binary { lhs, rhs, .. } | Expr::Cmp { lhs, rhs, .. } => {
                stack.push(*lhs);
                stack.push(*rhs);
            }
            Expr::Nary { args, .. } | Expr::PureCall { args, .. } => stack.extend(args),
            Expr::Opaque { inputs, .. } => stack.extend(inputs),
            Expr::Ite { cond, then, els } => stack.extend([*cond, *then, *els]),
        }
    }
}

/// Reads and writes of `op` in network `net`.
pub fn op_access(net: &NetworkOps, op: &Op) -> OpAccess {
    let mut a = OpAccess::default();
    reads_of(net, op.guard, &mut a.reads);
    let pins_in = |pins: &std::collections::BTreeMap<String, PinIn>, r: &mut BTreeSet<Location>| {
        for p in pins.values() {
            if let PinIn::Expr(e) = p {
                reads_of(net, *e, r);
            }
        }
    };
    let pins_out = |pins: &std::collections::BTreeMap<String, PinOut>,
                    w: &mut BTreeSet<Location>| {
        for p in pins.values() {
            if let PinOut::Loc(l) = p {
                w.insert(l.clone());
            }
        }
    };
    match &op.kind {
        OpKind::Assign { target, value } => {
            reads_of(net, *value, &mut a.reads);
            a.writes.insert(target.clone());
        }
        OpKind::SetReset {
            target, set, reset, ..
        } => {
            reads_of(net, *set, &mut a.reads);
            reads_of(net, *reset, &mut a.reads);
            a.reads.insert(target.clone());
            a.writes.insert(target.clone());
        }
        OpKind::Edge {
            input, mem, out, ..
        } => {
            reads_of(net, *input, &mut a.reads);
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
            pins_in(in_bind, &mut a.reads);
            pins_out(out_bind, &mut a.writes);
            a.reads.insert(instance.clone());
            a.writes.insert(instance.clone());
        }
        OpKind::Call {
            instance,
            in_bind,
            inout_bind,
            out_bind,
            en,
            ..
        } => {
            reads_of(net, *en, &mut a.reads);
            pins_in(in_bind, &mut a.reads);
            pins_out(out_bind, &mut a.writes);
            pins_out(inout_bind, &mut a.writes);
            for p in inout_bind.values() {
                if let PinOut::Loc(l) = p {
                    a.reads.insert(l.clone());
                }
            }
            if let Some(i) = instance {
                a.reads.insert(i.clone());
                a.writes.insert(i.clone());
            }
        }
        OpKind::Jump { cond, .. }
        | OpKind::Return { cond }
        | OpKind::ZoneBegin { cond, .. }
        | OpKind::ZoneEnd { cond, .. } => reads_of(net, *cond, &mut a.reads),
        OpKind::JumpList { index, .. } => reads_of(net, *index, &mut a.reads),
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

fn is_wild(l: &Location) -> bool {
    matches!(
        l.root,
        Root::Pseudo {
            kind: PseudoKind::Top | PseudoKind::Unresolved,
            ..
        }
    )
}

fn sel_overlap(a: &Sel, b: &Sel) -> bool {
    match (a, b) {
        (Sel::Whole, _)
        | (_, Sel::Whole)
        | (Sel::AnyElem, Sel::Elem(_) | Sel::AnyElem)
        | (Sel::Elem(_), Sel::AnyElem) => true,
        _ => a == b,
    }
}

/// Conservative overlap of two locations of one version: equal roots and one selector path a
/// prefix of the other (any-element and whole selectors match anything); `Top` and
/// unresolved symbols overlap everything; absolute addresses overlap every absolute address
/// and every non-local location (their symbolic mapping is not modelled here).
pub fn overlaps(a: &Location, b: &Location) -> bool {
    if is_wild(a) || is_wild(b) {
        return true;
    }
    match (&a.root, &b.root) {
        (Root::Abs { .. }, Root::Local { .. }) | (Root::Local { .. }, Root::Abs { .. }) => false,
        (Root::Abs { .. }, _) | (_, Root::Abs { .. }) => true,
        (x, y) if x == y => a.path.iter().zip(&b.path).all(|(p, q)| sel_overlap(p, q)),
        // Instance storage of an FB type and a concrete instance may be the same storage.
        (Root::InstT { .. } | Root::Inst { .. }, Root::InstT { .. } | Root::Inst { .. }) => true,
        _ => false,
    }
}

/// `true` if the two accesses conflict: one writes what the other reads or writes.
pub fn conflict(x: &OpAccess, y: &OpAccess) -> bool {
    let any = |s: &BTreeSet<Location>, t: &BTreeSet<Location>| {
        s.iter().any(|p| t.iter().any(|q| overlaps(p, q)))
    };
    any(&x.writes, &y.writes) || any(&x.writes, &y.reads) || any(&x.reads, &y.writes)
}

/// `true` if `op` reads or writes a location overlapping `l`.
pub fn touches(net: &NetworkOps, op: &Op, l: &Location) -> bool {
    let a = op_access(net, op);
    a.reads.iter().chain(&a.writes).any(|x| overlaps(x, l))
}
