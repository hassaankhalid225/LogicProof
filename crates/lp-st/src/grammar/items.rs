//! Top-level declarations: POUs, `TYPE` blocks, block headers, pragmas.

use rowan::TextRange;

use super::{
    ITEM_END, ITEM_START, VAR_SECTION_START, at_unsupported_block, decls, item_kinds, name, stmts,
};
use crate::SyntaxKind::{self, *};
use crate::diagnostic::DiagnosticCode;
use crate::parser::{Parser, TokenSet};

/// Words of block header attributes (`NAME : value` or `NAME = value`), as in TIA Portal SCL
/// sources. The list is UNVERIFIED against the SCL reference (not read in research).
const HEADER_ATTRS: &[&str] = &["TITLE", "VERSION", "AUTHOR", "FAMILY", "NAME"];

/// Bare block header flags. `NON_RETAIN`/`RETAIN` are keywords; the others are UNVERIFIED words
/// recalled from TIA Portal sources and accepted for tolerance.
const HEADER_FLAGS: &[&str] = &["KNOW_HOW_PROTECT", "UNLINKED", "READ_ONLY"];

/// Tokens that end a pragma even without `}` (so an unclosed `{` cannot swallow a block).
const PRAGMA_STOP: TokenSet = ITEM_START
    .union(ITEM_END)
    .union(VAR_SECTION_START)
    .union(TokenSet::new(&[BEGIN_KW, END_VAR_KW, END_STRUCT_KW]));

pub(super) fn item(p: &mut Parser<'_>) {
    let kind = p.current();
    if kind == LBRACE {
        pragma(p);
    } else if p.dialect.namespaces() && p.at_word(NAMESPACE_WORD) {
        namespace_decl(p);
    } else if item_kinds(kind).is_some() {
        pou(p, kind);
    } else if kind == TYPE_KW {
        type_decl(p);
    } else if VAR_SECTION_START.contains(kind) {
        decls::var_section(p);
    } else if at_unsupported_block(p) {
        unsupported_block(p);
    } else {
        p.error_expected("a declaration such as FUNCTION_BLOCK, FUNCTION, TYPE or VAR_GLOBAL");
        let stop = ITEM_START
            .union(VAR_SECTION_START)
            .union(TokenSet::new(&[LBRACE]));
        p.start(ERROR);
        loop {
            p.bump();
            if p.at(EOF) || p.at_set(stop) || at_unsupported_block(p) || at_namespace_word(p) {
                break;
            }
        }
        p.finish();
    }
}

/// Contextual word that opens a namespace block (an identifier, not a keyword, so names such as
/// `#Namespace` stay valid).
const NAMESPACE_WORD: &str = "NAMESPACE";
/// Contextual word that closes a namespace block.
const END_NAMESPACE_WORD: &str = "END_NAMESPACE";

/// `true` at `NAMESPACE`/`END_NAMESPACE` in a dialect with namespace blocks (error recovery
/// stops there so a broken declaration cannot swallow the end of its namespace).
fn at_namespace_word(p: &mut Parser<'_>) -> bool {
    p.dialect.namespaces() && (p.at_word(NAMESPACE_WORD) || p.at_word(END_NAMESPACE_WORD))
}

/// `NAMESPACE A.B <declarations> END_NAMESPACE` (SIMATIC SD / SCL; UNVERIFIED, seen in public
/// sources only). The path is a dot-separated list of plain identifiers. A `NAMESPACE` inside a
/// namespace is not supported: it is reported (`ST0202`) and kept as an error node up to its
/// `END_NAMESPACE`, so its declarations are never given a guessed namespace.
fn namespace_decl(p: &mut Parser<'_>) {
    if !p.enter() {
        return;
    }
    p.start(NAMESPACE_DECL);
    p.bump();
    namespace_name(p);
    loop {
        if p.at(EOF) {
            p.error_expected("END_NAMESPACE");
            break;
        }
        if p.at_word(END_NAMESPACE_WORD) {
            p.bump();
            break;
        }
        if p.at_word(NAMESPACE_WORD) {
            p.error_at_current(
                DiagnosticCode::UnsupportedConstruct,
                "nested NAMESPACE blocks are not supported; the inner block is kept as an \
                 unparsed error node"
                    .to_owned(),
            );
            p.start(ERROR);
            loop {
                let is_end = p.at_word(END_NAMESPACE_WORD);
                p.bump();
                if is_end || p.at(EOF) {
                    break;
                }
            }
            p.finish();
            continue;
        }
        item(p);
    }
    p.finish();
    p.leave();
}

/// `Ident { . Ident }` on the line of `NAMESPACE`. Anything else is an error; the namespace then
/// has no usable name and `lp-lower` does not lower its content.
fn namespace_name(p: &mut Parser<'_>) {
    if p.current() != IDENT || p.newline_before_current() {
        p.error_expected("a namespace name such as Unit.Part");
        return;
    }
    p.start(NAMESPACE_NAME);
    p.bump();
    while p.at(DOT) {
        p.bump();
        if p.current() == IDENT && !p.newline_before_current() {
            p.bump();
        } else {
            p.error_expected("a namespace name segment after '.'");
            break;
        }
    }
    p.finish();
}

/// `FUNCTION`, `FUNCTION_BLOCK`, `PROGRAM`, `ORGANIZATION_BLOCK`, `DATA_BLOCK`.
fn pou(p: &mut Parser<'_>, keyword: SyntaxKind) {
    let Some((kind, end)) = item_kinds(keyword) else {
        return;
    };
    if !p.enter() {
        return;
    }
    p.start(kind);
    p.bump();
    name(p, "a block name");
    let mut db_typed = false;
    if kind == FUNCTION_DECL && p.at(COLON) {
        p.start(RETURN_TYPE);
        p.bump();
        decls::type_ref(p);
        p.finish();
    } else if kind == DATA_BLOCK_DECL && p.at(COLON) {
        // SIMATIC SD form `DATA_BLOCK name : "UDT"` (seen in public `.s7dcl` sources); the type
        // is a direct child, as in the TIA form `DATA_BLOCK "DB" "UDT"`.
        p.bump();
        decls::type_ref(p);
        p.eat(SEMICOLON);
        db_typed = true;
    }
    p.push_closers(TokenSet::new(&[end]).union(ITEM_END).union(ITEM_START));
    header(p, kind, db_typed);
    loop {
        let current = p.current();
        if VAR_SECTION_START.contains(current) {
            decls::var_section(p);
        } else if current == LBRACE {
            pragma(p);
        } else {
            break;
        }
    }
    p.eat(BEGIN_KW);
    stmts::stmt_list(p, false);
    p.pop_closers();
    close_item(p, end);
    p.finish();
    p.leave();
}

/// Expects the `END_*` keyword of a declaration. A different `END_*` keyword is consumed as an
/// error so it cannot close an outer construct.
fn close_item(p: &mut Parser<'_>, end: SyntaxKind) {
    if p.eat(end) {
        return;
    }
    if p.at_set(ITEM_END) {
        let found = p.found();
        p.error_at_current(
            DiagnosticCode::Expected,
            format!("expected {}, found {found}", end.describe()),
        );
        p.bump_as_error();
    } else {
        p.error_expected(end.describe());
    }
}

/// Block header between the name and the declarations: pragmas, Siemens header attributes and
/// flags, and for `DATA_BLOCK` the instance or structure type.
pub(super) fn header(p: &mut Parser<'_>, kind: SyntaxKind, db_typed: bool) {
    let mut seen_db_type = db_typed;
    loop {
        let current = p.current();
        if current == LBRACE {
            pragma(p);
        } else if current == IDENT
            && p.dialect.header_attributes()
            && matches!(p.peek(1), COLON | EQ)
            && word_in(p.nth_text(0), HEADER_ATTRS)
        {
            header_attr(p);
        } else if (current == IDENT
            && p.dialect.header_attributes()
            && word_in(p.nth_text(0), HEADER_FLAGS))
            || (kind == DATA_BLOCK_DECL && matches!(current, NON_RETAIN_KW | RETAIN_KW))
        {
            p.start(HEADER_FLAG);
            p.bump();
            p.finish();
        } else if kind == DATA_BLOCK_DECL
            && !seen_db_type
            && matches!(current, IDENT | QUOTED_IDENT | STRUCT_KW)
        {
            decls::type_ref(p);
            p.eat(SEMICOLON);
            seen_db_type = true;
        } else {
            break;
        }
    }
}

fn word_in(text: &str, words: &[&str]) -> bool {
    words.iter().any(|w| text.eq_ignore_ascii_case(w))
}

/// `TITLE = text` / `VERSION : 0.1`: the value is the rest of the line.
fn header_attr(p: &mut Parser<'_>) {
    p.start(HEADER_ATTR);
    p.bump();
    p.bump();
    let stop = VAR_SECTION_START.union(TokenSet::new(&[LBRACE, BEGIN_KW]));
    while !p.at(EOF) && !p.newline_before_current() && !p.at_set(stop) && !p.at_closer() {
        p.bump();
    }
    p.finish();
}

/// `{ name := value; ... }` attribute list or pragma. Content that is not `name := value` is kept
/// as a raw `PRAGMA_ITEM` with a warning.
pub(crate) fn pragma(p: &mut Parser<'_>) {
    let open = p.current_range();
    p.start(PRAGMA);
    p.bump();
    loop {
        let current = p.current();
        if matches!(current, RBRACE | EOF) || PRAGMA_STOP.contains(current) {
            break;
        }
        if current == SEMICOLON {
            p.bump();
        } else if matches!(current, IDENT | QUOTED_IDENT) && p.peek(1) == ASSIGN {
            p.start(PRAGMA_ENTRY);
            name(p, "an attribute name");
            p.bump();
            while !matches!(p.current(), SEMICOLON | RBRACE | EOF) && !p.at_set(PRAGMA_STOP) {
                p.bump();
            }
            p.finish();
        } else {
            let start = p.current_range().start();
            p.start(PRAGMA_ITEM);
            loop {
                p.bump();
                if matches!(p.current(), SEMICOLON | RBRACE | EOF) || p.at_set(PRAGMA_STOP) {
                    break;
                }
            }
            p.finish();
            let range = TextRange::new(start, p.prev_end().max(start));
            p.warning(
                DiagnosticCode::UnrecognisedPragma,
                range,
                "pragma content is not 'name := value'; it is kept uninterpreted".to_owned(),
            );
        }
    }
    if !p.eat(RBRACE) {
        p.error_at_range(
            DiagnosticCode::UnterminatedPragma,
            open,
            "'{' is not closed by '}'",
        );
    }
    p.finish();
}

/// `TYPE ... END_TYPE` with IEC (`name : type;`) or Siemens (`"UDT" VERSION : 0.1 STRUCT ...
/// END_STRUCT;`) definitions.
fn type_decl(p: &mut Parser<'_>) {
    if !p.enter() {
        return;
    }
    p.start(TYPE_DECL);
    p.bump();
    p.push_closers(
        TokenSet::new(&[END_TYPE_KW])
            .union(ITEM_START)
            .union(ITEM_END),
    );
    loop {
        match p.current() {
            EOF => break,
            _ if p.at_closer() => break,
            LBRACE => pragma(p),
            IDENT | QUOTED_IDENT => type_def(p),
            _ => {
                p.error_expected("a type name or END_TYPE");
                p.skip_until(TokenSet::new(&[SEMICOLON, IDENT, QUOTED_IDENT, LBRACE]));
                p.eat(SEMICOLON);
            }
        }
    }
    p.pop_closers();
    close_item(p, END_TYPE_KW);
    p.finish();
    p.leave();
}

fn type_def(p: &mut Parser<'_>) {
    p.start(TYPE_DEF);
    name(p, "a type name");
    if p.eat(COLON) {
        decls::type_ref(p);
        if p.eat(ASSIGN) {
            decls::initializer(p);
        }
        // The `;` before `END_TYPE` is optional (`TYPE T : STRUCT ... END_STRUCT END_TYPE`, as
        // CODESYS-style sources write it; accepted for tolerance).
        if !p.at(END_TYPE_KW) {
            decls::decl_semicolon(p);
        }
    } else {
        header(p, TYPE_DEF, false);
        decls::type_ref(p);
        p.eat(SEMICOLON);
    }
    p.finish();
}

/// A recognised but unsupported block (`CONFIGURATION`, `METHOD`, ...): reported and kept as an
/// error node up to its `END_` word.
fn unsupported_block(p: &mut Parser<'_>) {
    let word = p.nth_text(0).to_ascii_uppercase();
    let end_word = format!("END_{word}");
    p.error_at_current(
        DiagnosticCode::UnsupportedConstruct,
        format!("{word} blocks are not supported yet; the block is kept as an unparsed error node"),
    );
    p.start(ERROR);
    loop {
        let is_end = p.at_word(&end_word);
        p.bump();
        if is_end || p.at(EOF) {
            break;
        }
    }
    p.finish();
}
