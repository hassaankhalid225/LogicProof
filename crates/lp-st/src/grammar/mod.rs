//! Hand-written recursive-descent grammar (ADR-0003).
//!
//! Written from IEC 61131-3 ST as commonly documented, the Siemens SCL facts collected in
//! `docs/research/02-plc-formats.md` and `08-format-samples.md`, and our own knowledge of TIA
//! Portal SCL sources. No grammar or parser source of another project was copied; see
//! `SPIKE_S02.md`. Every rule that is not backed by a source we read is marked UNVERIFIED in the
//! crate documentation.
#![allow(clippy::enum_glob_use)]

mod decls;
mod exprs;
mod items;
mod stmts;

use crate::SyntaxKind::{self, *};
use crate::parser::{Parser, TokenSet};

/// Keywords that start a top-level declaration.
pub(crate) const ITEM_START: TokenSet = TokenSet::new(&[
    FUNCTION_KW,
    FUNCTION_BLOCK_KW,
    PROGRAM_KW,
    ORGANIZATION_BLOCK_KW,
    DATA_BLOCK_KW,
    TYPE_KW,
]);

/// `END_*` keywords of top-level declarations.
pub(crate) const ITEM_END: TokenSet = TokenSet::new(&[
    END_FUNCTION_KW,
    END_FUNCTION_BLOCK_KW,
    END_PROGRAM_KW,
    END_ORGANIZATION_BLOCK_KW,
    END_DATA_BLOCK_KW,
    END_TYPE_KW,
]);

/// Keywords that open a variable section.
pub(crate) const VAR_SECTION_START: TokenSet = TokenSet::new(&[
    VAR_KW,
    VAR_INPUT_KW,
    VAR_OUTPUT_KW,
    VAR_IN_OUT_KW,
    VAR_TEMP_KW,
    VAR_STAT_KW,
    VAR_GLOBAL_KW,
    VAR_EXTERNAL_KW,
]);

/// Top-level words this parser recognises but does not support (IEC configuration elements and
/// object-oriented extensions). They are kept as error nodes up to their `END_` word.
const UNSUPPORTED_BLOCKS: &[&str] = &[
    "CONFIGURATION",
    "RESOURCE",
    "NAMESPACE",
    "INTERFACE",
    "CLASS",
    "METHOD",
    "PROPERTY",
    "ACTION",
    "TRANSITION",
    "STEP",
    "INITIAL_STEP",
];

/// Entry point for a source file with declarations (`FUNCTION_BLOCK ... END_FUNCTION_BLOCK`,
/// `TYPE`, `DATA_BLOCK`, global `VAR_GLOBAL`, ...).
pub(crate) fn source_file(p: &mut Parser<'_>) {
    p.start_root(SOURCE_FILE);
    while !p.at(EOF) {
        items::item(p);
    }
}

/// Entry point for a bare statement list (a block body as rebuilt from SimaticML
/// `StructuredText`, or an L5X `STContent`).
pub(crate) fn statements(p: &mut Parser<'_>) {
    p.start_root(SOURCE_FILE);
    stmts::stmt_list(p, false);
    // Anything left is a stray closer such as an extra END_IF.
    while !p.at(EOF) {
        p.error_expected("a statement");
        p.bump_as_error();
        stmts::stmt_list(p, false);
    }
}

/// Bumps a declared name (identifier or quoted name) inside a `NAME` node.
pub(crate) fn name(p: &mut Parser<'_>, what: &str) -> bool {
    if matches!(p.current(), IDENT | QUOTED_IDENT) {
        p.start(NAME);
        p.bump();
        p.finish();
        true
    } else {
        p.error_expected(what);
        false
    }
}

/// `true` if the current word is an unsupported top-level block keyword.
fn at_unsupported_block(p: &mut Parser<'_>) -> bool {
    p.current() == IDENT
        && UNSUPPORTED_BLOCKS
            .iter()
            .any(|w| p.nth_text(0).eq_ignore_ascii_case(w))
}

/// Kind of declaration opened by a keyword, with its closing keyword.
fn item_kinds(kind: SyntaxKind) -> Option<(SyntaxKind, SyntaxKind)> {
    Some(match kind {
        FUNCTION_KW => (FUNCTION_DECL, END_FUNCTION_KW),
        FUNCTION_BLOCK_KW => (FUNCTION_BLOCK_DECL, END_FUNCTION_BLOCK_KW),
        PROGRAM_KW => (PROGRAM_DECL, END_PROGRAM_KW),
        ORGANIZATION_BLOCK_KW => (ORGANIZATION_BLOCK_DECL, END_ORGANIZATION_BLOCK_KW),
        DATA_BLOCK_KW => (DATA_BLOCK_DECL, END_DATA_BLOCK_KW),
        _ => return None,
    })
}
