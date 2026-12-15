//! Expressions: precedence climbing over IEC 61131-3 operator priorities.
//!
//! Binding power, highest first (IEC 61131-3 ST operator table as commonly documented; the
//! standard text and the Siemens SCL reference were not read, so the exact SCL table is
//! UNVERIFIED):
//!
//! | Power | Operators | Associativity |
//! |---|---|---|
//! | postfix | `.member`, `[index]`, `(args)`, `^` | left |
//! | 9 | unary `-`, `+`, `NOT` | prefix |
//! | 8 | `**` | left (IEC: equal priorities evaluate left to right; UNVERIFIED for SCL) |
//! | 7 | `*`, `/`, `MOD` | left |
//! | 6 | `+`, `-` | left |
//! | 5 | `<`, `>`, `<=`, `>=` | left |
//! | 4 | `=`, `<>` | left |
//! | 3 | `AND`, `&` | left |
//! | 2 | `XOR` | left |
//! | 1 | `OR` | left |
//!
//! Unary minus binds tighter than `**` (`-a**2` is `(-a)**2`), as in IEC 61131-3 edition 3
//! (UNVERIFIED: edition 2 lists `**` above negation). `AND_THEN`/`OR_ELSE` are not supported:
//! they could not be verified for either dialect.

use super::name;
use crate::SyntaxKind::{self, *};
use crate::diagnostic::DiagnosticCode;
use crate::parser::Parser;

const PREFIX_POWER: u8 = 9;

fn infix_power(kind: SyntaxKind) -> Option<u8> {
    Some(match kind {
        OR_KW => 1,
        XOR_KW => 2,
        AND_KW | AMP => 3,
        EQ | NEQ => 4,
        LT | LE | GT | GE => 5,
        PLUS | MINUS => 6,
        STAR | SLASH | MOD_KW => 7,
        POWER => 8,
        _ => return None,
    })
}

/// Parses an expression. Returns the kind of the outermost node, or `None` if no expression
/// could start here (an error was reported and nothing was consumed).
pub(crate) fn expr(p: &mut Parser<'_>) -> Option<SyntaxKind> {
    expr_bp(p, 0)
}

fn expr_bp(p: &mut Parser<'_>, min_power: u8) -> Option<SyntaxKind> {
    if !p.enter() {
        return None;
    }
    let result = expr_bp_inner(p, min_power);
    p.leave();
    result
}

fn expr_bp_inner(p: &mut Parser<'_>, min_power: u8) -> Option<SyntaxKind> {
    let checkpoint = p.checkpoint();
    let mut kind = unary(p)?;
    let mut chain = 0;
    while let Some(power) = infix_power(p.current()) {
        if power <= min_power {
            break;
        }
        // Each operator adds one tree level (left-nested binary nodes).
        if !p.enter() {
            break;
        }
        chain += 1;
        p.start_at(checkpoint, BIN_EXPR);
        p.bump();
        expr_bp(p, power);
        p.finish();
        kind = BIN_EXPR;
    }
    p.leave_by(chain);
    Some(kind)
}

fn unary(p: &mut Parser<'_>) -> Option<SyntaxKind> {
    if matches!(p.current(), MINUS | PLUS | NOT_KW) {
        p.start(UNARY_EXPR);
        p.bump();
        expr_bp(p, PREFIX_POWER);
        p.finish();
        return Some(UNARY_EXPR);
    }
    postfix(p)
}

fn postfix(p: &mut Parser<'_>) -> Option<SyntaxKind> {
    let checkpoint = p.checkpoint();
    let mut kind = primary(p)?;
    let mut chain = 0;
    loop {
        let next = match p.current() {
            DOT => MEMBER_EXPR,
            LBRACKET => INDEX_EXPR,
            LPAREN => CALL_EXPR,
            CARET => DEREF_EXPR,
            _ => break,
        };
        if !p.enter() {
            break;
        }
        chain += 1;
        p.start_at(checkpoint, next);
        match next {
            MEMBER_EXPR => {
                p.bump();
                member(p);
            }
            INDEX_EXPR => {
                p.bump();
                expr(p);
                while p.eat(COMMA) {
                    expr(p);
                }
                p.expect(RBRACKET, "']'");
            }
            CALL_EXPR => arg_list(p),
            _ => p.bump(),
        }
        p.finish();
        kind = next;
    }
    p.leave_by(chain);
    Some(kind)
}

/// Member after `.`: a name, a quoted name, a bit or slice access (`.%X3`, `.0`), or `#name`.
///
/// After `.` a keyword is a member name (e.g. `#Settings.Scaling.Type`, seen in SIMATIC SD
/// exports): a member position cannot start a statement or an expression, so this is
/// unambiguous. The token keeps its keyword kind in the lossless tree; `NameRef::text` reads it.
fn member(p: &mut Parser<'_>) {
    match p.current() {
        IDENT | QUOTED_IDENT | DIRECT_ADDRESS | INT_NUMBER => {
            p.start(NAME_REF);
            p.bump();
            p.finish();
        }
        k if k.is_keyword() => {
            p.start(NAME_REF);
            p.bump();
            p.finish();
        }
        HASH => local_ref(p),
        _ => p.error_expected("a member name"),
    }
}

fn primary(p: &mut Parser<'_>) -> Option<SyntaxKind> {
    let kind = match p.current() {
        INT_NUMBER | REAL_NUMBER | STRING_LIT | WSTRING_LIT | TYPED_LIT | TIME_LIT | DATE_LIT
        | TOD_LIT | DT_LIT | TRUE_KW | FALSE_KW => {
            p.start(LITERAL);
            p.bump();
            p.finish();
            LITERAL
        }
        IDENT | QUOTED_IDENT
            if p.peek(1) == HASH && p.peek(2) == IDENT && p.touches(0) && p.touches(1) =>
        {
            p.start(ENUM_VALUE);
            p.bump();
            p.bump();
            p.bump();
            p.finish();
            ENUM_VALUE
        }
        IDENT | QUOTED_IDENT => {
            p.start(NAME_REF);
            p.bump();
            p.finish();
            NAME_REF
        }
        HASH => {
            local_ref(p);
            LOCAL_REF
        }
        DIRECT_ADDRESS => {
            p.start(ADDRESS_REF);
            p.bump();
            p.finish();
            ADDRESS_REF
        }
        LPAREN => {
            p.start(PAREN_EXPR);
            p.bump();
            expr(p);
            p.expect(RPAREN, "')'");
            p.finish();
            PAREN_EXPR
        }
        _ => {
            p.error_expected("an expression");
            return None;
        }
    };
    Some(kind)
}

/// `#name` (Siemens SCL local reference).
fn local_ref(p: &mut Parser<'_>) {
    let hash = p.current_range();
    p.start(LOCAL_REF);
    p.bump();
    if matches!(p.current(), IDENT | QUOTED_IDENT) {
        p.bump();
    } else {
        p.error_expected("a local variable name after '#'");
    }
    p.finish();
    if !p.dialect.local_prefix() {
        p.error_at_range(
            DiagnosticCode::DialectMismatch,
            hash,
            "'#name' local references are Siemens SCL syntax, not IEC 61131-3 ST",
        );
    }
}

/// `( arg, name := value, name => target, NOT name => target )`.
fn arg_list(p: &mut Parser<'_>) {
    p.start(ARG_LIST);
    p.bump();
    if !p.at(RPAREN) {
        loop {
            arg(p);
            if !p.eat(COMMA) {
                break;
            }
        }
    }
    p.expect(RPAREN, "')'");
    p.finish();
}

fn arg(p: &mut Parser<'_>) {
    let named = matches!(p.current(), IDENT | QUOTED_IDENT);
    match p.peek(1) {
        ASSIGN if named => {
            p.start(NAMED_ARG);
            name(p, "a parameter name");
            p.bump();
            optional_arg_value(p);
            p.finish();
        }
        ARROW if named => {
            p.start(OUTPUT_ARG);
            name(p, "a parameter name");
            p.bump();
            optional_arg_value(p);
            p.finish();
        }
        IDENT | QUOTED_IDENT if p.at(NOT_KW) && p.peek(2) == ARROW => {
            p.start(OUTPUT_ARG);
            p.bump();
            name(p, "a parameter name");
            p.bump();
            optional_arg_value(p);
            p.finish();
        }
        _ => {
            p.start(ARG);
            expr(p);
            p.finish();
        }
    }
}

/// Empty actual parameters (`ACK_NEC := ,`, `et =>`) occur in SIMATIC SD sources
/// (research/08 edge case 19) and are accepted.
fn optional_arg_value(p: &mut Parser<'_>) {
    if !matches!(p.current(), COMMA | RPAREN) {
        expr(p);
    }
}
