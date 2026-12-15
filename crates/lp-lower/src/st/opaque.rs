//! Opaque ops for text that is not lowered precisely (`IR_SPEC.md` §6.10, IR-21, IR-40).
//!
//! The *operand set* of a broken element is every location its tokens name: `#locals`,
//! unquoted and quoted names that resolve to variables, data blocks or global variables,
//! direct addresses, and `Top` for a dereference (`^`). Member names after `.` are covered by
//! their base (the whole variable). Names that do not resolve are kept as
//! `Pseudo(Unresolved)`; names of code blocks, types and standard functions are not operands.
//! The op reads **and** writes the whole set (conservative: what a broken statement does is
//! not known).

use std::collections::BTreeSet;

use lp_ir::{
    ContentStatus, Expr, ExprId, Location, OpKind, OpaqueReason, PseudoKind, Root, Severity,
    Widening,
};
use lp_model::scope::GlobalKind;
use lp_st::{SyntaxKind, SyntaxNode, SyntaxToken};

use super::body::{Lowerer, UnitCx};
use super::ctx::{normalised_text, significant_tokens};
use crate::{address, builtins};

fn prev_is_dot(tokens: &[SyntaxToken], i: usize) -> bool {
    i.checked_sub(1)
        .and_then(|j| tokens.get(j))
        .is_some_and(|t| t.kind() == SyntaxKind::DOT)
}

fn resolve(u: &UnitCx<'_, '_, '_>, name: &str, quoted: bool, hash: bool) -> Option<Location> {
    if hash || !quoted {
        if let Some(sym) = u.locals.locals.lookup(name).found() {
            if sym.scope == lp_ir::Scope::GlobalTag
                && let Some(t) = u.scopes.tag(&sym.name).found()
            {
                return Some(Location::decl(t.sik.clone(), &[]));
            }
            return Some(Location::local(sym.name.clone(), &[]));
        }
        if hash {
            return Some(Location::pseudo(PseudoKind::Unresolved, format!("#{name}")));
        }
    }
    if let Some(t) = u.scopes.tag(name).found() {
        return Some(Location::decl(t.sik.clone(), &[]));
    }
    if let Some(b) = u.scopes.block(name).found() {
        return match b.kind {
            GlobalKind::DataBlock { .. } => Some(Location::db(b.sik.clone(), &[])),
            _ => None,
        };
    }
    if u.scopes.ty(name).found().is_some() {
        return None;
    }
    if !quoted
        && (builtins::pure_function(name).is_some()
            || builtins::system_type(name).is_some()
            || builtins::is_elementary(name)
            || name.eq_ignore_ascii_case(builtins::ENO)
            || name.eq_ignore_ascii_case("EN"))
    {
        return None;
    }
    let shown = if quoted {
        format!("\"{name}\"")
    } else {
        name.to_owned()
    };
    Some(Location::pseudo(PseudoKind::Unresolved, shown))
}

/// The operand set of a node.
pub(crate) fn operand_set(u: &UnitCx<'_, '_, '_>, node: &SyntaxNode) -> BTreeSet<Location> {
    let tokens = significant_tokens(node);
    let mut out = BTreeSet::new();
    for (i, t) in tokens.iter().enumerate() {
        let in_local = t
            .parent()
            .is_some_and(|p| p.kind() == SyntaxKind::LOCAL_REF);
        let in_enum = t
            .parent_ancestors()
            .any(|p| p.kind() == SyntaxKind::ENUM_VALUE);
        match t.kind() {
            SyntaxKind::IDENT | SyntaxKind::QUOTED_IDENT
                if !prev_is_dot(&tokens, i) && !in_enum =>
            {
                let quoted = t.kind() == SyntaxKind::QUOTED_IDENT;
                let hash = in_local
                    || i.checked_sub(1)
                        .and_then(|j| tokens.get(j))
                        .is_some_and(|p| p.kind() == SyntaxKind::HASH);
                let name = lp_st::ast::unquote(t.text());
                out.extend(resolve(u, &name, quoted, hash));
            }
            SyntaxKind::DIRECT_ADDRESS if !prev_is_dot(&tokens, i) => {
                let loc = match address::parse(t.text()) {
                    Some(a) => Location {
                        root: Root::Abs {
                            device: u.f.device.clone(),
                            area: a.area,
                            bit_offset: a.bit_offset,
                            bit_width: a.bit_width,
                        },
                        path: Vec::new(),
                    },
                    None => Location::pseudo(PseudoKind::Unresolved, t.text()),
                };
                out.insert(loc);
            }
            SyntaxKind::CARET => {
                out.insert(Location::top());
            }
            _ => {}
        }
    }
    out
}

/// `true` if a node contains a control-transfer keyword.
fn has_control_transfer(node: &SyntaxNode) -> bool {
    significant_tokens(node).iter().any(|t| {
        matches!(
            t.kind(),
            SyntaxKind::EXIT_KW
                | SyntaxKind::CONTINUE_KW
                | SyntaxKind::RETURN_KW
                | SyntaxKind::GOTO_KW
        )
    })
}

/// Lowers a broken or unsupported element as an opaque op with its operand set.
pub(crate) fn opaque_stmt(l: &mut Lowerer<'_, '_, '_, '_>, node: &SyntaxNode, why: &str) {
    let set = operand_set(l.u, node);
    let range = node.text_range();
    l.u.diag(
        "lower.opaque-statement",
        Severity::Blocking,
        format!(
            "{why}; lowered as an opaque op that reads and writes every operand it names: {}",
            normalised_text(node)
        ),
        range,
    );
    l.pending_widen
        .insert(Widening::Other("parse-failure".to_owned()));
    l.emit(
        OpKind::Opaque {
            reason: OpaqueReason::ParseFailure,
            reads: set.clone(),
            writes: set,
            state: Lowerer::stmt_state(node),
            content_status: ContentStatus::Visible,
        },
        None,
        range,
    );
    if has_control_transfer(node) {
        l.may_leave();
    }
}

/// A pragma inside a body: kept as an opaque op without effects so a change is visible.
pub(crate) fn pragma_op(l: &mut Lowerer<'_, '_, '_, '_>, node: &SyntaxNode) {
    let range = node.text_range();
    l.u.diag(
        "lower.body-pragma",
        Severity::Warning,
        format!(
            "pragma inside a body is not interpreted: {}",
            normalised_text(node)
        ),
        range,
    );
    l.emit(
        OpKind::Opaque {
            reason: OpaqueReason::Other("pragma".to_owned()),
            reads: BTreeSet::new(),
            writes: BTreeSet::new(),
            state: Lowerer::stmt_state(node),
            content_status: ContentStatus::Visible,
        },
        None,
        range,
    );
}

/// Locations read by an expression.
pub(crate) fn reads_of(l: &Lowerer<'_, '_, '_, '_>, root: ExprId) -> BTreeSet<Location> {
    let mut out = BTreeSet::new();
    let mut stack = vec![root];
    let mut seen = BTreeSet::new();
    while let Some(id) = stack.pop() {
        if !seen.insert(id) {
            continue;
        }
        if let Some(e) = l.pool.get(id) {
            if let Expr::Read(loc) = e {
                out.insert(loc.clone());
            }
            stack.extend(e.children());
        }
    }
    out
}

/// A value computed and discarded (a standard-function call or an expression as a statement).
pub(crate) fn discarded(
    l: &mut Lowerer<'_, '_, '_, '_>,
    value: ExprId,
    node: &SyntaxNode,
    reason: &str,
) {
    let reads = reads_of(l, value);
    l.u.diag(
        "lower.discarded-value",
        Severity::Warning,
        format!("value computed and discarded: {}", normalised_text(node)),
        node.text_range(),
    );
    l.emit(
        OpKind::Opaque {
            reason: OpaqueReason::Other(reason.to_owned()),
            reads,
            writes: BTreeSet::new(),
            state: Lowerer::stmt_state(node),
            content_status: ContentStatus::Visible,
        },
        None,
        node.text_range(),
    );
}
