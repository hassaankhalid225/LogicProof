//! Variable sections, declarations, types and initialisers.

use super::{ITEM_END, ITEM_START, VAR_SECTION_START, exprs, items, name};
use crate::SyntaxKind::{self, *};
use crate::parser::{Parser, TokenSet};

/// Section qualifiers after `VAR*`. `PERSISTENT` (CODESYS) and `DB_SPECIFIC` (TIA Portal
/// "set in IDB" retentivity, seen in public SCL sources) are contextual words, see
/// [`WORD_QUALIFIERS`]; both are UNVERIFIED against vendor manuals.
const SECTION_QUALIFIERS: TokenSet = TokenSet::new(&[CONSTANT_KW, RETAIN_KW, NON_RETAIN_KW]);

/// Contextual section-qualifier words.
const WORD_QUALIFIERS: &[&str] = &["PERSISTENT", "DB_SPECIFIC"];

/// A qualifier word, unless it is the first name of a declaration (`persistent : INT;`).
fn at_word_qualifier(p: &mut Parser<'_>) -> bool {
    p.current() == IDENT
        && WORD_QUALIFIERS
            .iter()
            .any(|w| p.nth_text(0).eq_ignore_ascii_case(w))
        && !matches!(p.peek(1), COLON | COMMA | LBRACE | AT_KW)
}

/// Tokens that end any declaration list even if its own `END_*` is missing.
const DECL_LIST_STOP: TokenSet = ITEM_START
    .union(ITEM_END)
    .union(VAR_SECTION_START)
    .union(TokenSet::new(&[BEGIN_KW]));

/// `VAR_* [CONSTANT|RETAIN|NON_RETAIN] decl* END_VAR`.
pub(crate) fn var_section(p: &mut Parser<'_>) {
    if !p.enter() {
        return;
    }
    p.start(VAR_SECTION);
    p.bump();
    while p.at_set(SECTION_QUALIFIERS) || at_word_qualifier(p) {
        p.bump();
    }
    decl_list(p, END_VAR_KW);
    p.expect(END_VAR_KW, "END_VAR");
    p.finish();
    p.leave();
}

/// Declarations until `end` (not consumed).
fn decl_list(p: &mut Parser<'_>, end: SyntaxKind) {
    p.push_closers(TokenSet::new(&[end]).union(DECL_LIST_STOP));
    loop {
        match p.current() {
            EOF => break,
            _ if p.at_closer() => break,
            LBRACE => items::pragma(p),
            IDENT | QUOTED_IDENT | AT_KW => var_decl(p),
            _ => {
                p.error_expected("a variable declaration");
                p.skip_until(TokenSet::new(&[SEMICOLON]));
                p.eat(SEMICOLON);
            }
        }
    }
    p.pop_closers();
}

/// `a, b {attrs} AT %IX0.0 : type {attrs} [R_EDGE] := init {attrs};`, and the IEC 61131-3
/// directly represented variable without a name, `AT %IX0.0 : type;`.
fn var_decl(p: &mut Parser<'_>) {
    p.start(VAR_DECL);
    if !p.at(AT_KW) {
        name(p, "a variable name");
        pragmas(p);
        while p.eat(COMMA) {
            name(p, "a variable name");
            pragmas(p);
        }
    }
    if p.at(AT_KW) {
        p.start(AT_CLAUSE);
        p.bump();
        if !p.eat(DIRECT_ADDRESS) {
            p.error_expected("a direct address such as %IX0.0");
        }
        p.finish();
    }
    if p.expect(COLON, "':'") {
        type_ref(p);
    }
    pragmas(p);
    if p.at_word("R_EDGE") || p.at_word("F_EDGE") {
        p.bump();
    }
    if p.eat(ASSIGN) {
        let checkpoint = p.checkpoint();
        initializer(p);
        if p.at(COMMA) {
            // `ARRAY[0..2] OF INT := 1, 2, 3;`: array start values without brackets, as written
            // in public SIMATIC SD sources (UNVERIFIED against the vendor reference). A `,` can
            // never follow a complete initialiser otherwise, so this is unambiguous.
            p.start_at(checkpoint, ARRAY_INIT);
            while p.eat(COMMA) {
                array_init_element(p);
            }
            p.finish();
        }
    }
    pragmas(p);
    decl_semicolon(p);
    p.finish();
}

fn pragmas(p: &mut Parser<'_>) {
    while p.at(LBRACE) {
        items::pragma(p);
    }
}

/// `;` after a declaration; on error skips to the next `;` or the end of the list.
pub(crate) fn decl_semicolon(p: &mut Parser<'_>) {
    if p.eat(SEMICOLON) {
        return;
    }
    p.error_expected("';'");
    p.skip_until(TokenSet::new(&[SEMICOLON]));
    p.eat(SEMICOLON);
}

/// A type reference or inline type.
pub(crate) fn type_ref(p: &mut Parser<'_>) {
    if !p.enter() {
        return;
    }
    match p.current() {
        ARRAY_KW => array_type(p),
        STRUCT_KW => {
            p.start(STRUCT_TYPE);
            p.bump();
            decl_list(p, END_STRUCT_KW);
            p.expect(END_STRUCT_KW, "END_STRUCT");
            p.finish();
        }
        LPAREN => {
            p.start(ENUM_TYPE);
            enum_values(p);
            p.finish();
        }
        IDENT
            if (p.at_word("STRING") || p.at_word("WSTRING"))
                && matches!(p.peek(1), LBRACKET | LPAREN) =>
        {
            string_type(p);
        }
        IDENT if p.at_word("POINTER") && p.peek(1) == TO_KW => {
            p.start(POINTER_TYPE);
            p.bump();
            p.bump();
            type_ref(p);
            p.finish();
        }
        IDENT if p.at_word("REF_TO") => {
            p.start(REF_TYPE);
            p.bump();
            type_ref(p);
            p.finish();
        }
        IDENT | QUOTED_IDENT => named_type(p),
        _ => p.error_expected("a type"),
    }
    p.leave();
}

/// `Name`, `Lib.Name`, and the forms `INT (0..100)` (subrange) and `INT (a := 1, b)` (enum with
/// base type).
fn named_type(p: &mut Parser<'_>) {
    let checkpoint = p.checkpoint();
    p.start(NAMED_TYPE);
    p.bump();
    while p.at(DOT) && matches!(p.peek(1), IDENT | QUOTED_IDENT) {
        p.bump();
        p.bump();
    }
    p.finish();
    if !p.at(LPAREN) {
        return;
    }
    if paren_has_dotdot(p) {
        p.start_at(checkpoint, SUBRANGE_TYPE);
        p.bump();
        exprs::expr(p);
        p.expect(DOTDOT, "'..'");
        exprs::expr(p);
        p.expect(RPAREN, "')'");
        p.finish();
    } else {
        p.start_at(checkpoint, ENUM_TYPE);
        enum_values(p);
        p.finish();
    }
}

/// Looks ahead from the current `(` for `..` before the matching `)`.
fn paren_has_dotdot(p: &Parser<'_>) -> bool {
    let mut depth = 0_usize;
    for i in 0..256 {
        match p.peek(i) {
            LPAREN => depth += 1,
            RPAREN => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return false;
                }
            }
            DOTDOT if depth == 1 => return true,
            EOF | SEMICOLON => return false,
            _ => {}
        }
    }
    false
}

/// `( a [:= value], b, ... )`.
fn enum_values(p: &mut Parser<'_>) {
    p.bump();
    while !p.at(RPAREN) {
        p.start(ENUM_VARIANT);
        if name(p, "an enumeration value") && p.eat(ASSIGN) {
            exprs::expr(p);
        }
        p.finish();
        if !p.eat(COMMA) {
            break;
        }
    }
    p.expect(RPAREN, "')'");
}

/// `STRING[20]`, `WSTRING(10)`.
fn string_type(p: &mut Parser<'_>) {
    p.start(STRING_TYPE);
    p.bump();
    let (close, what) = if p.at(LBRACKET) {
        (RBRACKET, "']'")
    } else {
        (RPAREN, "')'")
    };
    p.bump();
    exprs::expr(p);
    p.expect(close, what);
    p.finish();
}

/// `ARRAY [lo..hi, *] OF type`.
fn array_type(p: &mut Parser<'_>) {
    p.start(ARRAY_TYPE);
    p.bump();
    if p.expect(LBRACKET, "'['") {
        loop {
            p.start(ARRAY_DIM);
            if !p.eat(STAR) {
                exprs::expr(p);
                p.expect(DOTDOT, "'..'");
                exprs::expr(p);
            }
            p.finish();
            if !p.eat(COMMA) {
                break;
            }
        }
        p.expect(RBRACKET, "']'");
    }
    if p.expect(OF_KW, "OF") {
        type_ref(p);
    }
    p.finish();
}

/// Initial value: expression, `[1, 2, 3(0)]` or `(member := value, ...)`.
pub(crate) fn initializer(p: &mut Parser<'_>) {
    if !p.enter() {
        return;
    }
    match p.current() {
        LBRACKET => array_init(p),
        LPAREN if matches!(p.peek(1), IDENT | QUOTED_IDENT) && p.peek(2) == ASSIGN => {
            struct_init(p);
        }
        _ => {
            exprs::expr(p);
        }
    }
    p.leave();
}

fn array_init(p: &mut Parser<'_>) {
    p.start(ARRAY_INIT);
    p.bump();
    if !p.at(RBRACKET) {
        loop {
            array_init_element(p);
            if !p.eat(COMMA) {
                break;
            }
        }
    }
    p.expect(RBRACKET, "']'");
    p.finish();
}

/// One array initialiser element: a value or `n(value)`.
fn array_init_element(p: &mut Parser<'_>) {
    if p.at(INT_NUMBER) && p.peek(1) == LPAREN {
        p.start(ARRAY_INIT_REPEAT);
        p.bump();
        p.bump();
        if matches!(p.current(), IDENT | QUOTED_IDENT) && p.peek(1) == ASSIGN {
            // `2(a := 1, b := 2)`: the repeat parentheses also enclose the structure
            // initialiser (accepted for tolerance; strict IEC writes `2((a := 1))`).
            p.start(STRUCT_INIT);
            struct_init_fields(p);
            p.finish();
        } else if !p.at(RPAREN) {
            initializer(p);
        }
        p.expect(RPAREN, "')'");
        p.finish();
    } else {
        initializer(p);
    }
}

fn struct_init(p: &mut Parser<'_>) {
    p.start(STRUCT_INIT);
    p.bump();
    struct_init_fields(p);
    p.expect(RPAREN, "')'");
    p.finish();
}

/// `a := 1, b := (c := 2)` up to (not including) the closing parenthesis.
fn struct_init_fields(p: &mut Parser<'_>) {
    loop {
        p.start(STRUCT_INIT_FIELD);
        name(p, "a member name");
        p.expect(ASSIGN, "':='");
        initializer(p);
        p.finish();
        if !p.eat(COMMA) {
            break;
        }
    }
}
