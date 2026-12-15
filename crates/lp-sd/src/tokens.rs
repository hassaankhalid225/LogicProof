//! Significant tokens of an `.s7dcl` text, produced by the `lp-st` lexer.
//!
//! SD text uses SCL lexical rules (comments, quoted names, literals), so the SCL lexer is
//! reused; SD structure words (`NETWORK`, `RUNG`, `wire`) are plain identifiers to it. Trivia
//! (whitespace, comments) is dropped here; it never changes a result (IR-32).

use lp_st::{Dialect, Limits, SyntaxKind};

/// One significant token: kind and byte range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Tok {
    pub kind: SyntaxKind,
    pub start: usize,
    pub end: usize,
}

/// The significant tokens of a text.
#[derive(Debug, Clone)]
pub(crate) struct Toks<'t> {
    pub text: &'t str,
    pub toks: Vec<Tok>,
}

impl<'t> Toks<'t> {
    /// Lexes `text` with the SCL lexer under `limits`.
    pub fn lex(text: &'t str, limits: &Limits) -> Self {
        let lexed = lp_st::lex(text, Dialect::SiemensScl, limits);
        let toks = lexed
            .tokens
            .iter()
            .filter(|t| !t.kind.is_trivia())
            .map(|t| Tok {
                kind: t.kind,
                start: usize::from(t.range.start()),
                end: usize::from(t.range.end()),
            })
            .collect();
        Self { text, toks }
    }

    pub fn len(&self) -> usize {
        self.toks.len()
    }

    pub fn kind(&self, i: usize) -> SyntaxKind {
        self.toks.get(i).map_or(SyntaxKind::EOF, |t| t.kind)
    }

    pub fn text_of(&self, i: usize) -> &'t str {
        self.toks
            .get(i)
            .and_then(|t| self.text.get(t.start..t.end))
            .unwrap_or("")
    }

    /// Byte offset where token `i` starts (end of text when past the end).
    pub fn start(&self, i: usize) -> usize {
        self.toks.get(i).map_or(self.text.len(), |t| t.start)
    }

    /// Byte offset where token `i` ends (end of text when past the end).
    pub fn end(&self, i: usize) -> usize {
        self.toks.get(i).map_or(self.text.len(), |t| t.end)
    }

    /// `true` if token `i` is identifier-shaped (an identifier or a keyword).
    pub fn is_wordlike(&self, i: usize) -> bool {
        let k = self.kind(i);
        k == SyntaxKind::IDENT || k.is_keyword()
    }

    /// `true` if token `i` is the word `w` (ASCII case-insensitive).
    pub fn is_word(&self, i: usize, w: &str) -> bool {
        self.is_wordlike(i) && self.text_of(i).eq_ignore_ascii_case(w)
    }

    /// `true` if no line break lies between the end of token `a` and the start of token `b`.
    pub fn same_line(&self, a: usize, b: usize) -> bool {
        let (from, to) = (self.end(a), self.start(b));
        self.text
            .get(from.min(to)..to)
            .is_some_and(|gap| !gap.contains(['\n', '\r']))
    }

    /// `true` if `wire # name` starts at token `i`.
    pub fn is_wire(&self, i: usize) -> bool {
        self.is_word(i, "wire")
            && self.kind(i + 1) == SyntaxKind::HASH
            && self.is_wordlike(i + 2)
            && self.end(i) == self.start(i + 1)
            && self.end(i + 1) == self.start(i + 2)
    }

    /// The tokens from `from` to `to` (exclusive), joined by single spaces: a whitespace- and
    /// comment-insensitive rendering used for digests of unparsed text.
    pub fn normalised(&self, from: usize, to: usize) -> String {
        let mut s = String::new();
        for i in from..to.min(self.len()) {
            if !s.is_empty() {
                s.push(' ');
            }
            s.push_str(self.text_of(i));
        }
        s
    }
}

/// Removes one level of `"…"` or `'…'` quotes (a doubled quote inside is one quote).
pub(crate) fn unquote(text: &str) -> String {
    for q in ['"', '\''] {
        if text.len() >= 2 && text.starts_with(q) && text.ends_with(q) {
            let inner = &text[1..text.len() - 1];
            let doubled: String = [q, q].iter().collect();
            return inner.replace(&doubled, &q.to_string());
        }
    }
    text.to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sd_words_are_identifiers_and_trivia_is_dropped() {
        let t = Toks::lex(
            "RUNG wire#w1 // c\n  Contact( #a ) (* x *) END_RUNG",
            &Limits::default(),
        );
        assert!(t.is_word(0, "RUNG"));
        assert!(t.is_wire(1));
        assert_eq!(t.text_of(3), "w1");
        assert!(t.is_word(4, "contact"));
        assert_eq!(t.kind(5), SyntaxKind::LPAREN);
        assert!(t.is_word(9, "END_RUNG"));
        assert_eq!(t.kind(10), SyntaxKind::EOF);
        assert!(!t.same_line(3, 4));
        assert_eq!(t.normalised(4, 9), "Contact ( # a )");
    }

    #[test]
    fn wire_needs_adjacent_tokens() {
        let t = Toks::lex("wire # w1", &Limits::default());
        assert!(!t.is_wire(0));
    }

    #[test]
    fn unquote_one_level() {
        assert_eq!(unquote("\"TRUE\""), "TRUE");
        assert_eq!(unquote("'a''b'"), "a'b");
        assert_eq!(unquote("x"), "x");
        assert_eq!(unquote("\""), "\"");
    }
}
