//! Statements.

use super::{exprs, items, name};
use crate::SyntaxKind::{self, *};
use crate::diagnostic::DiagnosticCode;
use crate::parser::{Parser, TokenSet};

/// Keywords that start a statement; recovery stops before them.
const STMT_KEYWORDS: TokenSet = TokenSet::new(&[
    IF_KW,
    CASE_KW,
    FOR_KW,
    WHILE_KW,
    REPEAT_KW,
    EXIT_KW,
    CONTINUE_KW,
    RETURN_KW,
    GOTO_KW,
    REGION_KW,
]);

/// Siemens SCL combined assignment operators.
const COMPOUND_ASSIGN: TokenSet =
    TokenSet::new(&[PLUS_ASSIGN, MINUS_ASSIGN, STAR_ASSIGN, SLASH_ASSIGN]);

/// Tokens that start an assignment or call statement.
const STMT_START: TokenSet = TokenSet::new(&[IDENT, QUOTED_IDENT, HASH, DIRECT_ADDRESS]);

/// Statements until a closer of an enclosing construct. In a `CASE` alternative (`in_case`),
/// the list also ends before the next case label.
pub(crate) fn stmt_list(p: &mut Parser<'_>, in_case: bool) {
    p.start(STMT_LIST);
    loop {
        if p.at(EOF) || p.at_closer() || (in_case && looks_like_case_label(p)) {
            break;
        }
        stmt(p);
    }
    p.finish();
}

fn stmt(p: &mut Parser<'_>) {
    if !p.enter() {
        return;
    }
    match p.current() {
        SEMICOLON => {
            p.start(EMPTY_STMT);
            p.bump();
            p.finish();
        }
        IF_KW => if_stmt(p),
        CASE_KW => case_stmt(p),
        FOR_KW => for_stmt(p),
        WHILE_KW => while_stmt(p),
        REPEAT_KW => repeat_stmt(p),
        EXIT_KW => keyword_stmt(p, EXIT_STMT),
        CONTINUE_KW => keyword_stmt(p, CONTINUE_STMT),
        RETURN_KW => keyword_stmt(p, RETURN_STMT),
        GOTO_KW => {
            p.start(GOTO_STMT);
            p.bump();
            if p.at(IDENT) {
                p.start(NAME_REF);
                p.bump();
                p.finish();
            } else {
                p.error_expected("a label name");
            }
            semicolon(p);
            p.finish();
        }
        REGION_KW => region_stmt(p),
        LBRACE => items::pragma(p),
        LPAREN if p.peek(1) == RPAREN && p.comment_after(0) => {
            // `(/* ... */)`: a comment in parentheses, as TIA Portal block templates place it in
            // `REGION DESCRIPTION` (UNVERIFIED against the SCL reference; see `COVERAGE.md`).
            // Never a valid statement otherwise, so it is kept as a comment node.
            p.start(PAREN_COMMENT);
            p.bump();
            p.bump();
            p.finish();
        }
        IDENT if p.peek(1) == COLON => {
            p.start(LABEL_STMT);
            name(p, "a label");
            p.bump();
            p.finish();
        }
        IDENT | QUOTED_IDENT | HASH | DIRECT_ADDRESS => assign_or_call(p),
        _ => {
            p.error_expected("a statement");
            p.start(ERROR);
            loop {
                let was_semicolon = p.at(SEMICOLON);
                p.bump();
                if was_semicolon
                    || p.at(EOF)
                    || p.at_set(STMT_KEYWORDS)
                    || p.at_closer()
                    || (p.at_set(STMT_START) && p.newline_before_current())
                {
                    break;
                }
            }
            p.finish();
        }
    }
    p.leave();
}

/// `;` after a statement. On error, skips the rest of the broken statement on the same line; a
/// statement on the next line is never swallowed.
fn semicolon(p: &mut Parser<'_>) {
    if p.eat(SEMICOLON) {
        return;
    }
    p.error_expected("';'");
    skip_rest_of_statement(p);
}

fn skip_rest_of_statement(p: &mut Parser<'_>) {
    if !p.newline_before_current() && !p.at_set(STMT_KEYWORDS) {
        p.skip_until(TokenSet::new(&[SEMICOLON]).union(STMT_KEYWORDS));
        p.eat(SEMICOLON);
    }
}

fn keyword_stmt(p: &mut Parser<'_>, kind: SyntaxKind) {
    p.start(kind);
    p.bump();
    semicolon(p);
    p.finish();
}

/// `target := value;` or `call(...);`.
fn assign_or_call(p: &mut Parser<'_>) {
    let checkpoint = p.checkpoint();
    let kind = exprs::expr(p);
    if p.at(ASSIGN) {
        p.start_at(checkpoint, ASSIGN_STMT);
        p.bump();
        exprs::expr(p);
    } else if p.at_set(COMPOUND_ASSIGN) {
        // Siemens SCL combined assignment (`#x += 1;`). Kept as an ASSIGN_STMT whose operator
        // token is not `:=`, so `AssignStmt::value()` stays `None` for consumers that do not
        // know the form; `AssignStmt::compound_op()` and `rhs()` give its meaning.
        p.start_at(checkpoint, ASSIGN_STMT);
        if !p.dialect.compound_assignment() {
            let range = p.current_range();
            p.error_at_range(
                DiagnosticCode::DialectMismatch,
                range,
                "combined assignments such as '+=' are Siemens SCL syntax, not IEC 61131-3 ST",
            );
        }
        p.bump();
        exprs::expr(p);
    } else {
        p.start_at(checkpoint, EXPR_STMT);
        if kind.is_some() && kind != Some(CALL_EXPR) {
            p.error_expected("':=' (an expression statement must be an assignment or a call)");
            // One error per broken statement: skip to its end without a second diagnostic.
            if !p.eat(SEMICOLON) {
                skip_rest_of_statement(p);
            }
            p.finish();
            return;
        }
    }
    semicolon(p);
    p.finish();
}

/// `END_X` with an optional `;`.
fn end_keyword(p: &mut Parser<'_>, keyword: SyntaxKind) {
    if p.expect(keyword, keyword.describe()) {
        p.eat(SEMICOLON);
    }
}

fn if_stmt(p: &mut Parser<'_>) {
    p.start(IF_STMT);
    p.bump();
    exprs::expr(p);
    p.expect(THEN_KW, "THEN");
    p.push_closers(TokenSet::new(&[ELSIF_KW, ELSE_KW, END_IF_KW]));
    stmt_list(p, false);
    while p.at(ELSIF_KW) {
        p.start(ELSIF_BRANCH);
        p.bump();
        exprs::expr(p);
        p.expect(THEN_KW, "THEN");
        stmt_list(p, false);
        p.finish();
    }
    if p.at(ELSE_KW) {
        p.start(ELSE_BRANCH);
        p.bump();
        stmt_list(p, false);
        p.finish();
    }
    p.pop_closers();
    end_keyword(p, END_IF_KW);
    p.finish();
}

fn case_stmt(p: &mut Parser<'_>) {
    p.start(CASE_STMT);
    p.bump();
    exprs::expr(p);
    p.expect(OF_KW, "OF");
    p.push_closers(TokenSet::new(&[ELSE_KW, END_CASE_KW]));
    loop {
        if p.at(EOF) || p.at_closer() {
            break;
        }
        if p.at(LBRACE) {
            items::pragma(p);
        } else {
            case_arm(p);
        }
    }
    if p.at(ELSE_KW) {
        p.start(CASE_ELSE);
        p.bump();
        stmt_list(p, false);
        p.finish();
    }
    p.pop_closers();
    end_keyword(p, END_CASE_KW);
    p.finish();
}

/// `1, 2, 5..10, Color#Red: statements`.
fn case_arm(p: &mut Parser<'_>) {
    p.start(CASE_ARM);
    if looks_like_case_label(p) {
        loop {
            let checkpoint = p.checkpoint();
            exprs::expr(p);
            if p.at(DOTDOT) {
                p.start_at(checkpoint, CASE_RANGE);
                p.bump();
                exprs::expr(p);
                p.finish();
            }
            if !p.eat(COMMA) {
                break;
            }
        }
        p.expect(COLON, "':'");
    } else {
        p.error_expected("a CASE label such as '1:' or '2..5:'");
    }
    stmt_list(p, true);
    p.finish();
}

/// Bounded lookahead: label tokens up to a `:` (not `:=`). A jump label inside a CASE
/// alternative is read as a case label (documented limitation).
fn looks_like_case_label(p: &Parser<'_>) -> bool {
    let mut depth = 0_usize;
    for i in 0..1024 {
        match p.peek(i) {
            COLON if depth == 0 => return true,
            INT_NUMBER | REAL_NUMBER | TYPED_LIT | STRING_LIT | WSTRING_LIT | IDENT
            | QUOTED_IDENT | HASH | DOT | DOTDOT | COMMA | MINUS | PLUS | STAR | SLASH | MOD_KW => {
            }
            LPAREN => depth += 1,
            RPAREN if depth > 0 => depth -= 1,
            _ => return false,
        }
    }
    false
}

fn for_stmt(p: &mut Parser<'_>) {
    p.start(FOR_STMT);
    p.bump();
    exprs::expr(p);
    p.expect(ASSIGN, "':='");
    exprs::expr(p);
    p.expect(TO_KW, "TO");
    exprs::expr(p);
    if p.eat(BY_KW) {
        exprs::expr(p);
    }
    p.expect(DO_KW, "DO");
    loop_body(p, END_FOR_KW);
    end_keyword(p, END_FOR_KW);
    p.finish();
}

fn while_stmt(p: &mut Parser<'_>) {
    p.start(WHILE_STMT);
    p.bump();
    exprs::expr(p);
    p.expect(DO_KW, "DO");
    loop_body(p, END_WHILE_KW);
    end_keyword(p, END_WHILE_KW);
    p.finish();
}

fn loop_body(p: &mut Parser<'_>, end: SyntaxKind) {
    p.push_closers(TokenSet::new(&[end]));
    stmt_list(p, false);
    p.pop_closers();
}

fn repeat_stmt(p: &mut Parser<'_>) {
    p.start(REPEAT_STMT);
    p.bump();
    p.push_closers(TokenSet::new(&[UNTIL_KW, END_REPEAT_KW]));
    stmt_list(p, false);
    p.pop_closers();
    if p.expect(UNTIL_KW, "UNTIL") {
        exprs::expr(p);
    }
    end_keyword(p, END_REPEAT_KW);
    p.finish();
}

/// `REGION title-to-end-of-line statements END_REGION` (Siemens SCL).
fn region_stmt(p: &mut Parser<'_>) {
    p.start(REGION_STMT);
    p.bump();
    if !p.at(EOF) && !p.newline_before_current() {
        p.start(REGION_NAME);
        while !p.at(EOF) && !p.newline_before_current() {
            p.bump();
        }
        p.finish();
    }
    loop_body(p, END_REGION_KW);
    if p.expect(END_REGION_KW, "END_REGION") && !p.eat(SEMICOLON) {
        region_end_name(p);
    }
    p.finish();
}

/// Longest `END_REGION` title, in tokens.
const REGION_END_NAME_MAX_TOKENS: usize = 64;

/// Text after `END_REGION` on the same line (`END_REGION Inputs`), as TIA Portal templates
/// write it (UNVERIFIED against the SCL reference; see `COVERAGE.md`). A rest of line that holds
/// an assignment operator or `;` is parsed as statements instead, so code is never taken for a
/// title.
fn region_end_name(p: &mut Parser<'_>) {
    if p.at(EOF) || p.newline_before_current() {
        return;
    }
    // Bounded scan: a longer rest of line is parsed as statements.
    for i in 0..REGION_END_NAME_MAX_TOKENS {
        let kind = p.peek(i);
        if kind == EOF || (i > 0 && p.newline_before(i)) {
            break;
        }
        if i + 1 == REGION_END_NAME_MAX_TOKENS {
            return;
        }
        if matches!(kind, ASSIGN | SEMICOLON) || COMPOUND_ASSIGN.contains(kind) {
            return;
        }
    }
    p.start(REGION_END_NAME);
    while !p.at(EOF) && !p.newline_before_current() {
        p.bump();
    }
    p.finish();
}
