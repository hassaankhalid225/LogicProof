//! SCL/ST lexer and recursive-descent parser producing a lossless CST.
//!
//! `lp-st` reads IEC 61131-3 Structured Text and the Siemens SCL dialect (ADR-0003):
//!
//! - a [logos](https://github.com/maciejhirsz/logos) lexer (MIT OR Apache-2.0) with byte spans on
//!   every token, case-insensitive keywords and dialect profiles ([`Dialect`]);
//! - a hand-written recursive-descent parser that builds a
//!   [rowan](https://github.com/rust-analyzer/rowan) lossless concrete syntax tree (MIT OR
//!   Apache-2.0): the tree text is byte-identical to the input, comments and whitespace included;
//! - typed AST views in [`ast`] over that tree.
//!
//! Two entry points: [`parse`] for source files with declarations (`FUNCTION_BLOCK ...
//! END_FUNCTION_BLOCK`, `TYPE`, `DATA_BLOCK`, ...) and [`parse_statements`] for bare bodies, such
//! as SCL rebuilt from a SimaticML `StructuredText` token stream (`IR_SPEC` §4.12) or an L5X
//! `STContent`.
//!
//! | Property | Behaviour |
//! |---|---|
//! | Errors | Never panics. Syntax errors produce `ERROR` nodes and [`Diagnostic`]s with byte ranges; unknown or unsupported constructs are reported, never dropped. |
//! | Lossless | `parse(text).syntax().to_string() == text` for every input within [`Limits::max_input_bytes`]. |
//! | Limits | Input size, token count, nesting depth and error count ([`Limits`]); defaults are ceilings and can only be tightened. |
//! | Determinism | No hashing-order or clock dependence; diagnostics are sorted by range, code and message. |
//! | Scope | Parsing only. Lowering to the IR lives in `lp-lower`. |
//!
//! # Example
//!
//! ```
//! use lp_st::{Dialect, ParseOptions, ast};
//!
//! let text = "FUNCTION_BLOCK \"FB_Door\"\nVAR_INPUT door_ok : Bool; END_VAR\n\
//!             VAR_OUTPUT sto : Bool; END_VAR\nBEGIN\n  #sto := NOT #door_ok;\nEND_FUNCTION_BLOCK\n";
//! let parse = lp_st::parse(text, &ParseOptions::new(Dialect::SiemensScl));
//! assert!(parse.diagnostics().is_empty());
//! assert_eq!(parse.syntax().to_string(), text);
//! let Some(ast::Item::Pou(fb)) = parse.tree().items().next() else { unreachable!() };
//! assert_eq!(fb.name().and_then(|n| n.text()).as_deref(), Some("FB_Door"));
//! ```
#![forbid(unsafe_code)]

pub mod ast;
mod diagnostic;
mod dialect;
mod grammar;
mod lexer;
mod limits;
mod parser;
mod syntax_kind;

use rowan::GreenNode;

pub use diagnostic::{Diagnostic, DiagnosticCode, Severity};
pub use dialect::Dialect;
pub use lexer::{Lexed, Token, lex};
pub use limits::Limits;
pub use rowan::{TextRange, TextSize};
pub use syntax_kind::{StLanguage, SyntaxKind};

/// A node of the concrete syntax tree.
pub type SyntaxNode = rowan::SyntaxNode<StLanguage>;
/// A token of the concrete syntax tree.
pub type SyntaxToken = rowan::SyntaxToken<StLanguage>;
/// A node or token.
pub type SyntaxElement = rowan::SyntaxElement<StLanguage>;

/// Parser settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseOptions {
    /// Source dialect.
    pub dialect: Dialect,
    /// Resource limits.
    pub limits: Limits,
}

impl ParseOptions {
    /// Options for `dialect` with default limits.
    pub const fn new(dialect: Dialect) -> Self {
        Self {
            dialect,
            limits: Limits::DEFAULT,
        }
    }

    /// Replaces the limits (they can only be tighter than the defaults, see [`Limits`]).
    #[must_use]
    pub const fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }
}

/// What the input contains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Entry {
    /// Declarations: POUs, blocks, types, global variable sections.
    SourceFile,
    /// A bare statement list (a block body).
    Statements,
}

/// Result of parsing: a lossless tree and diagnostics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parse {
    green: GreenNode,
    diagnostics: Vec<Diagnostic>,
    lossless: bool,
}

impl Parse {
    /// Root node of the concrete syntax tree.
    pub fn syntax(&self) -> SyntaxNode {
        SyntaxNode::new_root(self.green.clone())
    }

    /// Typed view of the root.
    pub fn tree(&self) -> ast::SourceFile {
        ast::SourceFile::from_root(self.syntax())
    }

    /// Diagnostics sorted by range, code and message.
    pub fn diagnostics(&self) -> &[Diagnostic] {
        &self.diagnostics
    }

    /// `true` if any diagnostic is an error.
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity() == Severity::Error)
    }

    /// `false` only if the input was rejected before lexing (too large, invalid UTF-8); the tree
    /// is then empty. Otherwise the tree text equals the input.
    pub fn is_lossless(&self) -> bool {
        self.lossless
    }

    /// Deterministic text dump of the tree (without whitespace tokens) and diagnostics, one
    /// element per line as `KIND@start..end "text"`. Used by golden tests and for debugging.
    pub fn debug_dump(&self) -> String {
        use std::fmt::Write as _;
        let mut out = String::new();
        let mut depth = 0_usize;
        for event in self.syntax().preorder_with_tokens() {
            match event {
                rowan::WalkEvent::Enter(element) => {
                    let range = element.text_range();
                    let kind = element.kind();
                    if kind != SyntaxKind::WHITESPACE {
                        let indent = "  ".repeat(depth);
                        let start = u32::from(range.start());
                        let end = u32::from(range.end());
                        let _ = match &element {
                            rowan::NodeOrToken::Node(_) => {
                                writeln!(out, "{indent}{kind:?}@{start}..{end}")
                            }
                            rowan::NodeOrToken::Token(t) => {
                                writeln!(out, "{indent}{kind:?}@{start}..{end} {:?}", t.text())
                            }
                        };
                    }
                    if element.as_node().is_some() {
                        depth += 1;
                    }
                }
                rowan::WalkEvent::Leave(element) => {
                    if element.as_node().is_some() {
                        depth = depth.saturating_sub(1);
                    }
                }
            }
        }
        for d in &self.diagnostics {
            let _ = writeln!(out, "{d}");
        }
        out
    }

    fn rejected(code: DiagnosticCode, offset: usize, message: String) -> Self {
        let offset = TextSize::try_from(offset).unwrap_or(TextSize::from(u32::MAX));
        Self {
            green: GreenNode::new(SyntaxKind::SOURCE_FILE.into(), std::iter::empty()),
            diagnostics: vec![Diagnostic::new(code, TextRange::empty(offset), message)],
            lossless: false,
        }
    }
}

/// Parses a source file with declarations.
pub fn parse(text: &str, options: &ParseOptions) -> Parse {
    run(text, options, Entry::SourceFile)
}

/// Parses a bare statement list.
pub fn parse_statements(text: &str, options: &ParseOptions) -> Parse {
    run(text, options, Entry::Statements)
}

/// Parses raw bytes, which must be UTF-8 (a leading byte-order mark is kept as whitespace).
pub fn parse_bytes(bytes: &[u8], options: &ParseOptions, entry: Entry) -> Parse {
    if bytes.len() > options.limits.max_input_bytes() {
        return too_large(bytes.len(), options);
    }
    match std::str::from_utf8(bytes) {
        Ok(text) => run(text, options, entry),
        Err(e) => Parse::rejected(
            DiagnosticCode::InvalidUtf8,
            e.valid_up_to(),
            format!(
                "input is not valid UTF-8 (first invalid byte at offset {})",
                e.valid_up_to()
            ),
        ),
    }
}

fn too_large(len: usize, options: &ParseOptions) -> Parse {
    Parse::rejected(
        DiagnosticCode::InputTooLarge,
        0,
        format!(
            "input is {len} bytes; the limit is {} bytes",
            options.limits.max_input_bytes()
        ),
    )
}

fn run(text: &str, options: &ParseOptions, entry: Entry) -> Parse {
    if text.len() > options.limits.max_input_bytes() {
        return too_large(text.len(), options);
    }
    let lexed = lex(text, options.dialect, &options.limits);
    let mut parser = parser::Parser::new(text, &lexed.tokens, options.dialect, options.limits);
    match entry {
        Entry::SourceFile => grammar::source_file(&mut parser),
        Entry::Statements => grammar::statements(&mut parser),
    }
    let (green, mut diagnostics) = parser.finish_tree();
    diagnostics.extend(lexed.diagnostics);
    Diagnostic::sort(&mut diagnostics);
    Parse {
        green,
        diagnostics,
        lossless: true,
    }
}
