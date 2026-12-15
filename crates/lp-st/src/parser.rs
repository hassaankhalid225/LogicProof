//! Parser core: token cursor, rowan tree builder, diagnostics, limits and error recovery.
//!
//! The parser works on the full token list. Trivia (whitespace, comments) is never seen by the
//! grammar; it is copied into the tree in front of the next token or node, so the tree text is
//! always the input text.

use rowan::{Checkpoint, GreenNode, GreenNodeBuilder, TextRange, TextSize};

use crate::diagnostic::{Diagnostic, DiagnosticCode, echo};
use crate::lexer::Token;
use crate::{Dialect, Limits, SyntaxKind};

/// Lookahead calls without progress before the parser declares itself stuck. Loops in the
/// grammar always consume a token, so this only guards against grammar bugs.
const STUCK_LIMIT: u32 = 100_000;

/// Set of token kinds (up to 256 kinds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TokenSet([u64; 4]);

impl TokenSet {
    pub(crate) const fn new(kinds: &[SyntaxKind]) -> TokenSet {
        let mut bits = [0_u64; 4];
        let mut i = 0;
        while i < kinds.len() {
            let k = kinds[i] as u16 as usize;
            bits[k / 64] |= 1 << (k % 64);
            i += 1;
        }
        TokenSet(bits)
    }

    pub(crate) const fn union(self, other: TokenSet) -> TokenSet {
        TokenSet([
            self.0[0] | other.0[0],
            self.0[1] | other.0[1],
            self.0[2] | other.0[2],
            self.0[3] | other.0[3],
        ])
    }

    pub(crate) const fn contains(self, kind: SyntaxKind) -> bool {
        let k = kind as u16 as usize;
        k < 256 && self.0[k / 64] & (1 << (k % 64)) != 0
    }
}

pub(crate) struct Parser<'a> {
    text: &'a str,
    tokens: &'a [Token],
    /// Indices into `tokens` of the non-trivia tokens.
    sig: Vec<usize>,
    /// Current position in `sig`.
    cur: usize,
    /// Number of raw tokens already added to the tree.
    emitted: usize,
    builder: GreenNodeBuilder<'static>,
    diagnostics: Vec<Diagnostic>,
    pub(crate) dialect: Dialect,
    limits: Limits,
    depth: usize,
    errors: usize,
    aborted: bool,
    steps: u32,
    /// Closing keywords expected by enclosing constructs (innermost last).
    closers: Vec<TokenSet>,
}

impl<'a> Parser<'a> {
    pub(crate) fn new(
        text: &'a str,
        tokens: &'a [Token],
        dialect: Dialect,
        limits: Limits,
    ) -> Self {
        let sig = tokens
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.kind.is_trivia())
            .map(|(i, _)| i)
            .collect();
        Parser {
            text,
            tokens,
            sig,
            cur: 0,
            emitted: 0,
            builder: GreenNodeBuilder::new(),
            diagnostics: Vec::new(),
            dialect,
            limits,
            depth: 0,
            errors: 0,
            aborted: false,
            steps: 0,
            closers: Vec::new(),
        }
    }

    // ------------------------------------------------------------------ lookahead

    /// Kind of the `n`-th significant token ahead, or `EOF`.
    pub(crate) fn nth(&mut self, n: usize) -> SyntaxKind {
        if self.aborted {
            return SyntaxKind::EOF;
        }
        self.steps += 1;
        if self.steps > STUCK_LIMIT {
            self.abort(
                DiagnosticCode::ParserStuck,
                "internal error: the parser stopped making progress",
            );
            return SyntaxKind::EOF;
        }
        self.sig
            .get(self.cur + n)
            .map_or(SyntaxKind::EOF, |&i| self.tokens[i].kind)
    }

    /// Kind of the `n`-th significant token ahead without counting towards the stuck guard; for
    /// bounded lookahead scans.
    pub(crate) fn peek(&self, n: usize) -> SyntaxKind {
        if self.aborted {
            return SyntaxKind::EOF;
        }
        self.sig
            .get(self.cur + n)
            .map_or(SyntaxKind::EOF, |&i| self.tokens[i].kind)
    }

    pub(crate) fn current(&mut self) -> SyntaxKind {
        self.nth(0)
    }

    pub(crate) fn at(&mut self, kind: SyntaxKind) -> bool {
        self.current() == kind
    }

    pub(crate) fn at_set(&mut self, set: TokenSet) -> bool {
        set.contains(self.current())
    }

    /// Text of the `n`-th significant token ahead (empty at the end).
    pub(crate) fn nth_text(&self, n: usize) -> &'a str {
        if self.aborted {
            return "";
        }
        self.sig
            .get(self.cur + n)
            .map_or("", |&i| &self.text[self.tokens[i].range])
    }

    /// Current token is an identifier spelled `word` (ASCII case-insensitive).
    pub(crate) fn at_word(&mut self, word: &str) -> bool {
        self.nth_word(0, word)
    }

    pub(crate) fn nth_word(&mut self, n: usize, word: &str) -> bool {
        self.nth(n) == SyntaxKind::IDENT && self.nth_text(n).eq_ignore_ascii_case(word)
    }

    /// `true` if a line break separates the current token from the previous significant token.
    pub(crate) fn newline_before_current(&self) -> bool {
        self.newline_before(0)
    }

    /// `true` if a line break separates the `n`-th significant token ahead from the significant
    /// token before it (`true` past the end).
    pub(crate) fn newline_before(&self, n: usize) -> bool {
        let at = self.cur + n;
        let Some(&end) = self.sig.get(at) else {
            return true;
        };
        let start = if at == 0 { 0 } else { self.sig[at - 1] + 1 };
        self.tokens[start..end].iter().any(|t| {
            t.kind != SyntaxKind::LINE_COMMENT && self.text[t.range].contains(['\n', '\r'])
        })
    }

    /// `true` if the `n`-th and `n + 1`-th significant tokens ahead touch (no trivia between).
    pub(crate) fn touches(&self, n: usize) -> bool {
        match (self.sig.get(self.cur + n), self.sig.get(self.cur + n + 1)) {
            (Some(&a), Some(&b)) => b == a + 1,
            _ => false,
        }
    }

    /// `true` if a comment lies between the `n`-th and `n + 1`-th significant tokens ahead.
    pub(crate) fn comment_after(&self, n: usize) -> bool {
        match (self.sig.get(self.cur + n), self.sig.get(self.cur + n + 1)) {
            (Some(&a), Some(&b)) => self.tokens[a + 1..b]
                .iter()
                .any(|t| matches!(t.kind, SyntaxKind::BLOCK_COMMENT | SyntaxKind::LINE_COMMENT)),
            _ => false,
        }
    }

    /// End of the previous significant token (start of the input if there is none).
    pub(crate) fn prev_end(&self) -> TextSize {
        match self.cur.checked_sub(1).and_then(|i| self.sig.get(i)) {
            Some(&i) => self.tokens[i].range.end(),
            None => TextSize::from(0),
        }
    }

    /// Range of the current token (zero-length at the end of the input).
    pub(crate) fn current_range(&self) -> TextRange {
        match self.sig.get(self.cur) {
            Some(&i) if !self.aborted => self.tokens[i].range,
            _ => {
                let end = TextSize::try_from(self.text.len()).unwrap_or(TextSize::from(u32::MAX));
                TextRange::empty(end)
            }
        }
    }

    // ------------------------------------------------------------------ tree building

    /// Adds trivia between the last emitted token and the current significant token.
    fn flush_trivia(&mut self) {
        let upto = self.sig.get(self.cur).copied().unwrap_or(self.tokens.len());
        while self.emitted < upto {
            self.emit_raw(self.emitted);
        }
    }

    fn emit_raw(&mut self, index: usize) {
        let token = self.tokens[index];
        self.builder
            .token(token.kind.into(), &self.text[token.range]);
        self.emitted = index + 1;
    }

    pub(crate) fn bump(&mut self) {
        if self.aborted {
            return;
        }
        let Some(&index) = self.sig.get(self.cur) else {
            return;
        };
        self.flush_trivia();
        self.emit_raw(index);
        self.cur += 1;
        self.steps = 0;
    }

    pub(crate) fn eat(&mut self, kind: SyntaxKind) -> bool {
        if self.at(kind) {
            self.bump();
            true
        } else {
            false
        }
    }

    /// Opens the root node. Leading trivia goes inside it.
    pub(crate) fn start_root(&mut self, kind: SyntaxKind) {
        self.builder.start_node(kind.into());
    }

    pub(crate) fn start(&mut self, kind: SyntaxKind) {
        self.flush_trivia();
        self.builder.start_node(kind.into());
    }

    pub(crate) fn checkpoint(&mut self) -> Checkpoint {
        self.flush_trivia();
        self.builder.checkpoint()
    }

    pub(crate) fn start_at(&mut self, checkpoint: Checkpoint, kind: SyntaxKind) {
        self.builder.start_node_at(checkpoint, kind.into());
    }

    pub(crate) fn finish(&mut self) {
        self.builder.finish_node();
    }

    // ------------------------------------------------------------------ diagnostics

    /// Records an error at the current token. Errors are suppressed once parsing stopped.
    pub(crate) fn error_at_current(&mut self, code: DiagnosticCode, message: String) {
        if self.aborted {
            return;
        }
        let range = self.current_range();
        self.push_diagnostic(Diagnostic::new(code, range, message));
    }

    pub(crate) fn error_at_range(&mut self, code: DiagnosticCode, range: TextRange, message: &str) {
        if !self.aborted {
            self.push_diagnostic(Diagnostic::new(code, range, message.to_owned()));
        }
    }

    pub(crate) fn warning(&mut self, code: DiagnosticCode, range: TextRange, message: String) {
        if !self.aborted {
            self.diagnostics.push(Diagnostic::new(code, range, message));
        }
    }

    fn push_diagnostic(&mut self, diagnostic: Diagnostic) {
        self.diagnostics.push(diagnostic);
        self.errors += 1;
        if self.errors >= self.limits.max_errors() {
            let limit = self.limits.max_errors();
            self.abort(
                DiagnosticCode::TooManyErrors,
                &format!("more than {limit} errors; the rest of the input is not parsed"),
            );
        }
    }

    /// Stops parsing: from now on the grammar sees `EOF`, and [`Parser::finish_tree`] keeps the
    /// rest of the input as one error node.
    pub(crate) fn abort(&mut self, code: DiagnosticCode, message: &str) {
        if self.aborted {
            return;
        }
        let range = self.current_range();
        self.diagnostics
            .push(Diagnostic::new(code, range, message.to_owned()));
        self.aborted = true;
    }

    /// Human-readable description of the current token for messages.
    pub(crate) fn found(&mut self) -> String {
        match self.current() {
            SyntaxKind::EOF => "end of input".to_owned(),
            kind if kind.is_keyword() => {
                format!("keyword {}", self.nth_text(0).to_ascii_uppercase())
            }
            kind if kind.describe().starts_with('`') => format!("'{}'", echo(self.nth_text(0))),
            kind => format!("{} '{}'", kind.describe(), echo(self.nth_text(0))),
        }
    }

    pub(crate) fn error_expected(&mut self, what: &str) {
        let found = self.found();
        self.error_at_current(
            DiagnosticCode::Expected,
            format!("expected {what}, found {found}"),
        );
    }

    /// Bumps `kind` or reports "expected `what`". Never consumes another token.
    pub(crate) fn expect(&mut self, kind: SyntaxKind, what: &str) -> bool {
        if self.eat(kind) {
            true
        } else {
            self.error_expected(what);
            false
        }
    }

    /// Wraps tokens in an `ERROR` node until a token in `stop`, a closer of an enclosing construct
    /// or the end. Consumes at least one token unless already at such a token.
    pub(crate) fn skip_until(&mut self, stop: TokenSet) {
        if self.at(SyntaxKind::EOF) || self.at_set(stop) || self.at_closer() {
            return;
        }
        self.start(SyntaxKind::ERROR);
        loop {
            self.bump();
            if self.at(SyntaxKind::EOF) || self.at_set(stop) || self.at_closer() {
                break;
            }
        }
        self.finish();
    }

    /// Wraps exactly the current token in an `ERROR` node.
    pub(crate) fn bump_as_error(&mut self) {
        if self.at(SyntaxKind::EOF) {
            return;
        }
        self.start(SyntaxKind::ERROR);
        self.bump();
        self.finish();
    }

    // ------------------------------------------------------------------ nesting

    /// Enters one nesting level. Returns `false` (and stops parsing) past the depth limit.
    pub(crate) fn enter(&mut self) -> bool {
        self.enter_by(1)
    }

    pub(crate) fn enter_by(&mut self, levels: usize) -> bool {
        if self.depth + levels > self.limits.max_depth() {
            let limit = self.limits.max_depth();
            self.abort(
                DiagnosticCode::NestingTooDeep,
                &format!("nesting deeper than {limit} levels; the rest of the input is not parsed"),
            );
            return false;
        }
        self.depth += levels;
        true
    }

    pub(crate) fn leave(&mut self) {
        self.leave_by(1);
    }

    pub(crate) fn leave_by(&mut self, levels: usize) {
        self.depth = self.depth.saturating_sub(levels);
    }

    pub(crate) fn push_closers(&mut self, set: TokenSet) {
        self.closers.push(set);
    }

    pub(crate) fn pop_closers(&mut self) {
        self.closers.pop();
    }

    /// The current token closes an enclosing construct.
    pub(crate) fn at_closer(&mut self) -> bool {
        let kind = self.current();
        self.closers.iter().any(|set| set.contains(kind))
    }

    // ------------------------------------------------------------------ finish

    /// Adds every remaining token (inside an `ERROR` node if parsing stopped early or the grammar
    /// left tokens), closes the root and returns the tree with sorted diagnostics.
    pub(crate) fn finish_tree(mut self) -> (GreenNode, Vec<Diagnostic>) {
        let remaining_sig = self.sig.get(self.cur).copied();
        if let Some(first) = remaining_sig {
            while self.emitted < first {
                self.emit_raw(self.emitted);
            }
            self.builder.start_node(SyntaxKind::ERROR.into());
            let last = self.sig.last().copied().unwrap_or(first);
            while self.emitted <= last {
                self.emit_raw(self.emitted);
            }
            self.builder.finish_node();
        }
        while self.emitted < self.tokens.len() {
            self.emit_raw(self.emitted);
        }
        self.builder.finish_node();
        let mut diagnostics = self.diagnostics;
        Diagnostic::sort(&mut diagnostics);
        (self.builder.finish(), diagnostics)
    }
}
