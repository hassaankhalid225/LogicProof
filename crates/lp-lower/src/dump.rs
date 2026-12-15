//! Human-readable rendering of lowered units, for golden tests and `logicproof ir --dump`.
//!
//! The format is for people and is not a stable interface; the canonical JSON of `lp-ir` is.
//! Provenance is shown as `@line:col` of each op.

use std::fmt::Write as _;

use lp_ir::{
    ArrayDim, Body, Callee, Declaration, Expr, ExprId, Fact, Literal, LiteralValue, Location,
    NetworkContent, NetworkOps, Op, OpKind, OpOrder, PinIn, PinOut, Root, Sel, Type, Unit,
};

use crate::st::LoweredFile;

fn fact<T>(f: &Fact<T>, show: impl Fn(&T) -> String) -> String {
    match f {
        Fact::Known { value, .. } => show(value),
        Fact::Unknown { reason } => format!("?({reason})"),
    }
}

/// Renders a literal.
pub fn literal(l: &Literal) -> String {
    let v = match &l.value {
        LiteralValue::Bool(b) => b.to_string().to_ascii_uppercase(),
        LiteralValue::Int(i) => i.to_string(),
        LiteralValue::Real32(b) => format!("real32:0x{b:08x}"),
        LiteralValue::Real64(b) => format!("real64:0x{b:016x}"),
        LiteralValue::Duration(ns) => format!("{ns}ns"),
        LiteralValue::Str(s) => format!("{s:?}"),
        LiteralValue::Raw(r) => format!("raw:{r}"),
    };
    match &l.ty {
        Some(t) => format!("{t}#{v}"),
        None => v,
    }
}

/// Renders a location.
pub fn location(l: &Location) -> String {
    let mut s = match &l.root {
        Root::Decl { sik } => format!("tag[{}]", sik.as_str()),
        Root::Db { sik } => format!("db[{}]", sik.as_str()),
        Root::Inst { path } => format!("inst[{}]", path.join("/")),
        Root::InstT { fb } => format!("instT[{}]", fb.as_str()),
        Root::Local { name } => format!("#{name}"),
        Root::Abs {
            area,
            bit_offset,
            bit_width,
            ..
        } => format!("%{area}@{bit_offset}:{bit_width}"),
        Root::Pseudo { kind, key } => format!("<{}:{key}>", kind.as_str()),
    };
    for sel in &l.path {
        match sel {
            Sel::Field(f) => {
                s.push('.');
                s.push_str(f);
            }
            Sel::Elem(ix) => {
                let ix: Vec<String> = ix.iter().map(ToString::to_string).collect();
                let _ = write!(s, "[{}]", ix.join(","));
            }
            Sel::AnyElem => s.push_str("[*]"),
            Sel::Bit(b) => {
                let _ = write!(s, ".%X{b}");
            }
            Sel::Whole => s.push_str(".*"),
        }
    }
    s
}

/// Renders an expression.
pub fn expr(ops: &NetworkOps, id: ExprId) -> String {
    let Some(e) = ops.exprs.get(id) else {
        return format!("<dangling {}>", id.0);
    };
    let list = |args: &[ExprId]| -> String {
        args.iter()
            .map(|a| expr(ops, *a))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match e {
        Expr::Const(l) => literal(l),
        Expr::Read(l) => location(l),
        Expr::Unary { op, arg } => format!("{}({})", op.as_str(), expr(ops, *arg)),
        Expr::Binary { op, lhs, rhs } => {
            format!("{}({}, {})", op.as_str(), expr(ops, *lhs), expr(ops, *rhs))
        }
        Expr::Nary { op, args } => format!("{}({})", op.as_str(), list(args)),
        Expr::Ite { cond, then, els } => format!(
            "ite({}, {}, {})",
            expr(ops, *cond),
            expr(ops, *then),
            expr(ops, *els)
        ),
        Expr::Cmp { op, lhs, rhs } => {
            format!("{}({}, {})", op.as_str(), expr(ops, *lhs), expr(ops, *rhs))
        }
        Expr::PureCall { catalogue_id, args } => format!("{catalogue_id}[{}]", list(args)),
        Expr::Opaque { reason, inputs } => format!("opaque:{reason}({})", list(inputs)),
        Expr::OpResult { op, pin } => format!("op{op}.{pin}"),
    }
}

fn pins_in(ops: &NetworkOps, m: &std::collections::BTreeMap<String, PinIn>) -> String {
    m.iter()
        .map(|(k, v)| match v {
            PinIn::Expr(e) => format!("{k} := {}", expr(ops, *e)),
            PinIn::NotSupplied => format!("{k} := _"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn pins_out(m: &std::collections::BTreeMap<String, PinOut>) -> String {
    m.iter()
        .map(|(k, v)| match v {
            PinOut::Loc(l) => format!("{k} => {}", location(l)),
            PinOut::NotSupplied => format!("{k} => _"),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn set(s: &std::collections::BTreeSet<Location>) -> String {
    s.iter().map(location).collect::<Vec<_>>().join(", ")
}

#[allow(clippy::too_many_lines)] // one arm per syntax/op kind; splitting hides the mapping
/// Renders one op on one line.
pub fn op(ops: &NetworkOps, o: &Op) -> String {
    let body = match &o.kind {
        OpKind::Assign { target, value } => {
            format!("{} := {}", location(target), expr(ops, *value))
        }
        OpKind::SetReset {
            target, set, reset, ..
        } => format!(
            "setreset {} s={} r={}",
            location(target),
            expr(ops, *set),
            expr(ops, *reset)
        ),
        OpKind::Edge {
            edge, input, mem, ..
        } => {
            let e = match edge {
                lp_ir::EdgeKind::Rising => "rising",
                lp_ir::EdgeKind::Falling => "falling",
            };
            format!("edge {e} {} mem={}", expr(ops, *input), location(mem))
        }
        OpKind::Stateful {
            catalogue_id,
            version,
            instance,
            in_bind,
            out_bind,
        } => format!(
            "stateful {catalogue_id}@{} inst={} in({}) out({})",
            fact(version, Clone::clone),
            location(instance),
            pins_in(ops, in_bind),
            pins_out(out_bind)
        ),
        OpKind::Call {
            callee,
            instance,
            in_bind,
            inout_bind,
            out_bind,
            en,
        } => {
            let c = match callee {
                Callee::Unit(s) => s.as_str().to_owned(),
                Callee::Unresolved(n) => format!("?{n}"),
            };
            let mut s = format!("call {c}");
            if let Some(i) = instance {
                let _ = write!(s, " inst={}", location(i));
            }
            if !ops.exprs.is_true(*en) {
                let _ = write!(s, " en={}", expr(ops, *en));
            }
            let _ = write!(
                s,
                " in({}) inout({}) out({})",
                pins_in(ops, in_bind),
                pins_out(inout_bind),
                pins_out(out_bind)
            );
            s
        }
        OpKind::Jump {
            cond,
            target,
            negate,
        } => {
            let c = expr(ops, *cond);
            if *negate {
                format!("jump {target} if not {c}")
            } else if ops.exprs.is_true(*cond) {
                format!("jump {target}")
            } else {
                format!("jump {target} if {c}")
            }
        }
        OpKind::JumpList { index, targets } => {
            format!("jumplist {} [{}]", expr(ops, *index), targets.join(", "))
        }
        OpKind::Return { .. } => "return".to_owned(),
        OpKind::ZoneBegin { cond, .. } => format!("zone-begin {}", expr(ops, *cond)),
        OpKind::ZoneEnd { cond, .. } => format!("zone-end {}", expr(ops, *cond)),
        OpKind::Label { name } => format!("label {name}"),
        OpKind::Opaque {
            reason,
            reads,
            writes,
            state,
            content_status,
        } => format!(
            "opaque {} ({}) reads[{}] writes[{}] state={}",
            reason.as_str(),
            content_status.as_str(),
            set(reads),
            set(writes),
            location(state)
        ),
    };
    let mut s = body;
    if !ops.exprs.is_true(o.guard) {
        let _ = write!(s, " when {}", expr(ops, o.guard));
    }
    if !o.widening.is_empty() {
        let w: Vec<&str> = o.widening.iter().map(lp_ir::Widening::as_str).collect();
        let _ = write!(s, " {{{}}}", w.join(","));
    }
    if let Some(span) = o.provenance.first().and_then(|p| p.span.as_ref()) {
        let _ = write!(s, " @{}:{}", span.line, span.col);
    }
    let uids: Vec<String> = o
        .provenance
        .iter()
        .filter_map(|p| match p.vendor_key {
            lp_ir::VendorKey::Uid(u) => Some(u.to_string()),
            _ => None,
        })
        .collect();
    if !uids.is_empty() {
        let _ = write!(s, " uid[{}]", uids.join(","));
    }
    s
}

/// Renders a type.
pub fn ty(t: &Type) -> String {
    match t {
        Type::Elementary { name, .. } => name.clone(),
        Type::Struct { fields } => format!(
            "STRUCT({})",
            fields
                .iter()
                .map(|f| format!("{}: {}", f.name, ty(&f.ty)))
                .collect::<Vec<_>>()
                .join("; ")
        ),
        Type::Array { dims, elem } => format!(
            "ARRAY[{}] OF {}",
            dims.iter()
                .map(|d| match d {
                    ArrayDim::Fixed { lo, hi } => format!("{lo}..{hi}"),
                    ArrayDim::Variable => "*".to_owned(),
                })
                .collect::<Vec<_>>()
                .join(", "),
            ty(elem)
        ),
        Type::UserType { sik } => format!("type[{}]", sik.as_str()),
        Type::FbInstance { fb } => format!("fb[{}]", fb.as_str()),
        Type::SysInstance {
            catalogue_id,
            version,
            ..
        } => format!("sys[{catalogue_id}@{}]", fact(version, Clone::clone)),
        Type::Pointer { kind } => format!("pointer[{}]", kind.as_str()),
        Type::Opaque { reason } => format!("opaque[{reason}]"),
    }
}

fn decl(d: &Declaration) -> String {
    let mut s = format!("{} {}: {}", d.scope.as_str(), d.name, ty(&d.ty));
    if let Some(v) = &d.start_value {
        let _ = write!(s, " := {}", fact(v, literal));
    }
    if let Some(a) = &d.address {
        let _ = write!(
            s,
            " AT {}",
            fact(a, |a| format!(
                "%{}@{}:{}",
                a.area, a.bit_offset, a.bit_width
            ))
        );
    }
    if d.constant {
        s.push_str(" CONSTANT");
    }
    if let Fact::Known { value, .. } = &d.retentive {
        let _ = write!(s, " retain={value}");
    }
    for (k, a) in &d.attributes.0 {
        let _ = write!(s, " {{{k}={} ({})}}", a.value, a.class.as_str());
    }
    s
}

/// Renders a unit.
pub fn unit(u: &Unit) -> String {
    let mut s = String::new();
    let _ = writeln!(
        s,
        "unit {} {} ({})",
        u.kind.as_str(),
        u.name,
        u.sik.as_str()
    );
    let _ = writeln!(
        s,
        "  language={} protection={}",
        fact(&u.language, |l| l.as_str().to_owned()),
        fact(&u.protection, |p| p.as_str().to_owned())
    );
    for (k, v) in &u.title.0 {
        let _ = writeln!(s, "  title[{k}] {v}");
    }
    for (k, a) in &u.attributes.0 {
        let _ = writeln!(s, "  attr {k} = {} ({})", a.value, a.class.as_str());
    }
    for d in &u.interface {
        let _ = writeln!(s, "  var {}", decl(d));
    }
    match &u.body {
        None => {}
        Some(Body::Opaque(b)) => {
            let _ = writeln!(
                s,
                "  body opaque {} ({}) operands[{}]",
                b.reason.as_str(),
                b.content_status.as_str(),
                fact(&b.operand_set, set)
            );
        }
        Some(Body::Networks(nets)) => {
            for n in nets {
                let content = match &n.content {
                    NetworkContent::Opaque { reason } => format!("opaque:{}", reason.as_str()),
                    NetworkContent::Text(_) => "text".to_owned(),
                    NetworkContent::Graph(_) => "graph".to_owned(),
                    NetworkContent::Empty => "empty".to_owned(),
                };
                let _ = writeln!(s, "  network {} {content}", n.ordinal);
                for l in &n.labels {
                    let _ = writeln!(s, "    label-decl {l}");
                }
                match &n.ops.order {
                    OpOrder::Cfg { entry, blocks } => {
                        let _ = writeln!(s, "    entry B{entry}");
                        for (bi, b) in blocks.iter().enumerate() {
                            let succ: Vec<String> =
                                b.succs.iter().map(|x| format!("B{x}")).collect();
                            let _ = writeln!(s, "    B{bi} -> [{}]", succ.join(", "));
                            for oi in &b.ops {
                                if let Some(o) = n.ops.ops.get(*oi as usize) {
                                    let _ = writeln!(s, "      op{oi}: {}", op(&n.ops, o));
                                }
                            }
                        }
                    }
                    OpOrder::Partial { before } => {
                        for (oi, o) in n.ops.ops.iter().enumerate() {
                            let _ = writeln!(s, "    op{oi}: {}", op(&n.ops, o));
                        }
                        if !before.is_empty() {
                            let pairs: Vec<String> =
                                before.iter().map(|(a, b)| format!("op{a}<op{b}")).collect();
                            let _ = writeln!(s, "    order {}", pairs.join(" "));
                        }
                    }
                    OpOrder::Sequential => {
                        for (oi, o) in n.ops.ops.iter().enumerate() {
                            let _ = writeln!(s, "    op{oi}: {}", op(&n.ops, o));
                        }
                    }
                }
            }
        }
    }
    for d in &u.diagnostics {
        let at = d
            .source
            .as_ref()
            .and_then(|r| r.span.as_ref())
            .map(|sp| format!("@{}:{}", sp.line, sp.col))
            .unwrap_or_default();
        let _ = writeln!(
            s,
            "  diag {} {} {at} {}",
            d.severity.as_str(),
            d.code,
            d.message
        );
    }
    s
}

/// Renders a whole lowered file.
pub fn file(f: &LoweredFile) -> String {
    let mut s = String::new();
    for (sik, d) in &f.tags {
        let _ = writeln!(s, "tag {} {}", sik.as_str(), decl(d));
    }
    for u in &f.units {
        s.push_str(&unit(u));
    }
    for r in &f.unparsed {
        let at = r
            .source
            .span
            .as_ref()
            .map(|sp| format!("@{}:{}", sp.line, sp.col))
            .unwrap_or_default();
        let _ = writeln!(s, "unparsed {} {at} {}", r.reason, r.digest);
    }
    for d in &f.diagnostics {
        let at = d
            .source
            .as_ref()
            .and_then(|r| r.span.as_ref())
            .map(|sp| format!("@{}:{}", sp.line, sp.col))
            .unwrap_or_default();
        let _ = writeln!(
            s,
            "diag {} {} {at} {}",
            d.severity.as_str(),
            d.code,
            d.message
        );
    }
    let _ = writeln!(s, "lossless {}", f.lossless);
    s
}
