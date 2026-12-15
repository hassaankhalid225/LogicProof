//! logos-based lexer. Every byte of the input ends up in exactly one token (lossless).
//!
//! The logos automaton recognises token *shapes*; callbacks finish the context-sensitive parts
//! (comments, strings, typed literals such as `T#1s` or `WORD#16#FF`, direct addresses).
//! Identifiers are classified into keywords afterwards, case-insensitively and per dialect.

use logos::{Lexer, Logos};
use rowan::{TextRange, TextSize};

use crate::diagnostic::{Diagnostic, DiagnosticCode, echo};
use crate::{Dialect, Limits, SyntaxKind};

/// One token: kind and byte range in the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    /// Token kind.
    pub kind: SyntaxKind,
    /// Byte range in the input.
    pub range: TextRange,
}

/// Lexer output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lexed {
    /// Tokens covering the whole input without gaps, in order.
    pub tokens: Vec<Token>,
    /// Lexical diagnostics, in input order.
    pub diagnostics: Vec<Diagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Extras {
    nested_comments: bool,
    slash_star: bool,
    quoted_names: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WordKind {
    Ident,
    Typed,
    Time,
    Date,
    Tod,
    Dt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NumKind {
    Int,
    Real,
}

#[derive(Logos, Debug, Clone, Copy, PartialEq, Eq)]
#[logos(extras = Extras)]
enum Raw {
    #[regex(r"[ \t\r\n\x0B\x0C\u{FEFF}]+")]
    Whitespace,
    #[regex(r"//[^\r\n]*", allow_greedy = true)]
    LineComment,
    #[token("(*", paren_comment)]
    ParenComment(bool),
    #[token("/*", slash_comment)]
    SlashComment(Option<bool>),
    #[token("'", |lex| quoted(lex, b'\'', true))]
    SingleQuoted(bool),
    #[token("\"", |lex| { let esc = !lex.extras.quoted_names; quoted(lex, b'"', esc) })]
    DoubleQuoted(bool),
    #[regex(r"[_\p{L}][_\p{L}\p{N}]*", word)]
    Word(WordKind),
    #[regex(r"[0-9][0-9_]*", number)]
    Number(NumKind),
    #[regex(r"%[A-Za-z]+", direct_address)]
    Address,
    #[token(":=")]
    Assign,
    #[token("=>")]
    Arrow,
    #[token(":")]
    Colon,
    #[token(";")]
    Semicolon,
    #[token(",")]
    Comma,
    #[token(".")]
    Dot,
    #[token("..")]
    DotDot,
    #[token("(")]
    LParen,
    #[token(")")]
    RParen,
    #[token("[")]
    LBracket,
    #[token("]")]
    RBracket,
    #[token("{")]
    LBrace,
    #[token("}")]
    RBrace,
    #[token("+")]
    Plus,
    #[token("-")]
    Minus,
    #[token("*")]
    Star,
    #[token("**")]
    Power,
    #[token("/")]
    Slash,
    #[token("=")]
    Eq,
    #[token("<>")]
    Neq,
    #[token("<")]
    Lt,
    #[token("<=")]
    Le,
    #[token(">")]
    Gt,
    #[token(">=")]
    Ge,
    #[token("&")]
    Amp,
    #[token("#")]
    Hash,
    #[token("^")]
    Caret,
    #[token("+=")]
    PlusAssign,
    #[token("-=")]
    MinusAssign,
    #[token("*=")]
    StarAssign,
    #[token("/=")]
    SlashAssign,
}

/// Scans a `(* ... *)` comment after the opener. Returns `false` if unterminated.
fn paren_comment(lex: &mut Lexer<'_, Raw>) -> bool {
    let rem = lex.remainder().as_bytes();
    let nested = lex.extras.nested_comments;
    let mut depth = 1_usize;
    let mut i = 0;
    while i < rem.len() {
        if rem[i] == b'*' && rem.get(i + 1) == Some(&b')') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                lex.bump(i);
                return true;
            }
        } else if nested && rem[i] == b'(' && rem.get(i + 1) == Some(&b'*') {
            depth += 1;
            i += 2;
        } else {
            i += 1;
        }
    }
    lex.bump(rem.len());
    false
}

/// Scans a `/* ... */` comment. `None` when the dialect has no such comments; the two characters
/// are then split into `/` and `*` tokens.
fn slash_comment(lex: &mut Lexer<'_, Raw>) -> Option<bool> {
    if !lex.extras.slash_star {
        return None;
    }
    let rem = lex.remainder();
    if let Some(end) = rem.find("*/") {
        lex.bump(end + 2);
        Some(true)
    } else {
        lex.bump(rem.len());
        Some(false)
    }
}

/// Length of a quoted run after the opening quote, and whether it was closed. A string never
/// spans a line break; `$` escapes the next character when `escapes` is set.
fn quoted_len(rem: &[u8], quote: u8, escapes: bool) -> (usize, bool) {
    let mut i = 0;
    while i < rem.len() {
        let b = rem[i];
        if b == quote {
            return (i + 1, true);
        }
        if b == b'\n' || b == b'\r' {
            return (i, false);
        }
        if escapes && b == b'$' && matches!(rem.get(i + 1), Some(c) if *c != b'\n' && *c != b'\r') {
            // Skip the escaped byte only if it is ASCII; a multi-byte character is consumed byte
            // by byte by the loop and can never be a quote or line break.
            i += if rem[i + 1].is_ascii() { 2 } else { 1 };
            continue;
        }
        i += 1;
    }
    (rem.len(), false)
}

fn quoted(lex: &mut Lexer<'_, Raw>, quote: u8, escapes: bool) -> bool {
    let (len, closed) = quoted_len(lex.remainder().as_bytes(), quote, escapes);
    lex.bump(len);
    closed
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prefix {
    Elementary,
    Time,
    Date,
    Tod,
    Dt,
}

/// Literal prefixes before `#`. Elementary type names from IEC 61131-3; `S5T`/`S5TIME`, `DTL`
/// and the STEP 7 forms `B#`, `W#`, `DW#`, `LW#`, `L#` are Siemens (UNVERIFIED for TIA SCL; they
/// are accepted for tolerance).
fn literal_prefix(word: &str) -> Option<Prefix> {
    if word.len() > 14 || !word.is_ascii() {
        return None;
    }
    let upper = word.to_ascii_uppercase();
    Some(match upper.as_str() {
        "T" | "TIME" | "LT" | "LTIME" | "S5T" | "S5TIME" => Prefix::Time,
        "D" | "DATE" | "LD" | "LDATE" => Prefix::Date,
        "TOD" | "TIME_OF_DAY" | "LTOD" | "LTIME_OF_DAY" => Prefix::Tod,
        "DT" | "DATE_AND_TIME" | "LDT" | "LDATE_AND_TIME" | "DTL" => Prefix::Dt,
        "BOOL" | "BYTE" | "WORD" | "DWORD" | "LWORD" | "SINT" | "INT" | "DINT" | "LINT"
        | "USINT" | "UINT" | "UDINT" | "ULINT" | "REAL" | "LREAL" | "CHAR" | "WCHAR" | "STRING"
        | "WSTRING" | "B" | "W" | "DW" | "LW" | "L" => Prefix::Elementary,
        _ => return None,
    })
}

fn span_while(rem: &[u8], start: usize, pred: impl Fn(u8) -> bool) -> usize {
    let mut i = start;
    while i < rem.len() && pred(rem[i]) {
        i += 1;
    }
    i
}

/// Length of a number starting at `start`: digits, `base#digits`, fraction, exponent.
fn number_len(rem: &[u8], start: usize) -> usize {
    let digits = |b: u8| b.is_ascii_digit() || b == b'_';
    let mut i = span_while(rem, start, digits);
    if i == start {
        return start;
    }
    if rem.get(i) == Some(&b'#') {
        return span_while(rem, i + 1, |b| b.is_ascii_alphanumeric() || b == b'_');
    }
    i = fraction_and_exponent(rem, i).0;
    i
}

/// Extends a digit run at `i` by `.digits` and an exponent. Returns the end and whether it is a
/// real number.
fn fraction_and_exponent(rem: &[u8], mut i: usize) -> (usize, bool) {
    let digits = |b: u8| b.is_ascii_digit() || b == b'_';
    let mut real = false;
    if rem.get(i) == Some(&b'.') && rem.get(i + 1).is_some_and(u8::is_ascii_digit) {
        i = span_while(rem, i + 1, digits);
        real = true;
    }
    if matches!(rem.get(i), Some(b'e' | b'E')) {
        let mut j = i + 1;
        if matches!(rem.get(j), Some(b'+' | b'-')) {
            j += 1;
        }
        if rem.get(j).is_some_and(u8::is_ascii_digit) {
            i = span_while(rem, j, digits);
            real = true;
        }
    }
    (i, real)
}

/// Length of the literal body after `PREFIX#` (the `#` excluded).
fn literal_body_len(rem: &[u8], prefix: Prefix) -> usize {
    match prefix {
        Prefix::Time => {
            let start = usize::from(matches!(rem.first(), Some(b'+' | b'-')));
            span_while(rem, start, |b| {
                b.is_ascii_alphanumeric() || b == b'_' || b == b'.'
            })
        }
        Prefix::Date => span_while(rem, 0, |b| b.is_ascii_digit() || b == b'-' || b == b'_'),
        Prefix::Tod => span_while(rem, 0, |b| {
            b.is_ascii_digit() || matches!(b, b':' | b'.' | b'_')
        }),
        Prefix::Dt => span_while(rem, 0, |b| {
            b.is_ascii_digit() || matches!(b, b':' | b'.' | b'-' | b'_')
        }),
        Prefix::Elementary => {
            let start = usize::from(matches!(rem.first(), Some(b'+' | b'-')));
            match rem.get(start) {
                Some(q @ (b'\'' | b'"')) => start + 1 + quoted_len(&rem[start + 1..], *q, true).0,
                Some(b) if b.is_ascii_digit() => number_len(rem, start),
                Some(b) if b.is_ascii_alphabetic() || *b == b'_' => {
                    span_while(rem, start, |b| b.is_ascii_alphanumeric() || b == b'_')
                }
                _ => start,
            }
        }
    }
}

fn word(lex: &mut Lexer<'_, Raw>) -> WordKind {
    let rem = lex.remainder().as_bytes();
    if rem.first() != Some(&b'#') {
        return WordKind::Ident;
    }
    let Some(prefix) = literal_prefix(lex.slice()) else {
        return WordKind::Ident;
    };
    let body = literal_body_len(&rem[1..], prefix);
    lex.bump(1 + body);
    match prefix {
        Prefix::Elementary => WordKind::Typed,
        Prefix::Time => WordKind::Time,
        Prefix::Date => WordKind::Date,
        Prefix::Tod => WordKind::Tod,
        Prefix::Dt => WordKind::Dt,
    }
}

fn number(lex: &mut Lexer<'_, Raw>) -> NumKind {
    let rem = lex.remainder().as_bytes();
    if rem.first() == Some(&b'#') {
        let end = span_while(rem, 1, |b| b.is_ascii_alphanumeric() || b == b'_');
        lex.bump(end);
        return NumKind::Int;
    }
    let (end, real) = fraction_and_exponent(rem, 0);
    lex.bump(end);
    if real { NumKind::Real } else { NumKind::Int }
}

/// After `%` and the area letters: `*`, or digits with `.` parts (each part may start with
/// letters, as in `%DB1.DBX0.0`), and an optional `:P` peripheral suffix.
fn direct_address(lex: &mut Lexer<'_, Raw>) {
    let rem = lex.remainder().as_bytes();
    let mut i = 0;
    if rem.first() == Some(&b'*') {
        i = 1;
    } else {
        i = span_while(rem, i, |b| b.is_ascii_digit());
        while i > 0 && rem.get(i) == Some(&b'.') {
            let letters = span_while(rem, i + 1, |b| b.is_ascii_alphabetic());
            let digits = span_while(rem, letters, |b| b.is_ascii_digit());
            if digits == letters {
                break;
            }
            i = digits;
        }
    }
    if i > 0
        && rem.get(i) == Some(&b':')
        && matches!(rem.get(i + 1), Some(b'P' | b'p'))
        && !rem
            .get(i + 2)
            .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        i += 2;
    }
    lex.bump(i);
}

fn size(n: usize) -> TextSize {
    TextSize::try_from(n).unwrap_or(TextSize::from(u32::MAX))
}

fn range(start: usize, end: usize) -> TextRange {
    TextRange::new(size(start), size(end.max(start)))
}

struct Sink<'a> {
    text: &'a str,
    dialect: Dialect,
    tokens: Vec<Token>,
    diagnostics: Vec<Diagnostic>,
}

impl Sink<'_> {
    fn push(&mut self, kind: SyntaxKind, start: usize, end: usize) {
        self.tokens.push(Token {
            kind,
            range: range(start, end),
        });
    }

    fn diag(&mut self, code: DiagnosticCode, start: usize, end: usize, message: String) {
        self.diagnostics
            .push(Diagnostic::new(code, range(start, end), message));
    }

    fn convert(&mut self, raw: Raw, start: usize, end: usize) {
        let text = &self.text[start..end];
        let kind = match raw {
            Raw::Whitespace => SyntaxKind::WHITESPACE,
            Raw::LineComment => SyntaxKind::LINE_COMMENT,
            Raw::ParenComment(closed) | Raw::SlashComment(Some(closed)) => {
                if !closed {
                    self.diag(
                        DiagnosticCode::UnterminatedComment,
                        start,
                        start + 2,
                        "block comment is not closed before the end of the input".to_owned(),
                    );
                }
                SyntaxKind::BLOCK_COMMENT
            }
            Raw::SlashComment(None) => {
                self.push(SyntaxKind::SLASH, start, start + 1);
                self.push(SyntaxKind::STAR, start + 1, end);
                return;
            }
            Raw::SingleQuoted(closed) => {
                self.check_string(text, start, closed, 2, DiagnosticCode::UnterminatedString);
                SyntaxKind::STRING_LIT
            }
            Raw::DoubleQuoted(closed) if self.dialect.quoted_names() => {
                if !closed {
                    self.diag(
                        DiagnosticCode::UnterminatedQuotedName,
                        start,
                        end,
                        "quoted name is not closed on the same line".to_owned(),
                    );
                }
                SyntaxKind::QUOTED_IDENT
            }
            Raw::DoubleQuoted(closed) => {
                self.check_string(text, start, closed, 4, DiagnosticCode::UnterminatedString);
                SyntaxKind::WSTRING_LIT
            }
            Raw::Word(kind) => self.word_kind(kind, text, start, end),
            Raw::Number(kind) => {
                self.check_number(text, start, end);
                match kind {
                    NumKind::Int => SyntaxKind::INT_NUMBER,
                    NumKind::Real => SyntaxKind::REAL_NUMBER,
                }
            }
            Raw::Address => {
                if !text.bytes().any(|b| b.is_ascii_digit() || b == b'*') {
                    self.diag(
                        DiagnosticCode::MalformedAddress,
                        start,
                        end,
                        format!("direct address '{}' has no number", echo(text)),
                    );
                }
                SyntaxKind::DIRECT_ADDRESS
            }
            Raw::Assign => SyntaxKind::ASSIGN,
            Raw::Arrow => SyntaxKind::ARROW,
            Raw::Colon => SyntaxKind::COLON,
            Raw::Semicolon => SyntaxKind::SEMICOLON,
            Raw::Comma => SyntaxKind::COMMA,
            Raw::Dot => SyntaxKind::DOT,
            Raw::DotDot => SyntaxKind::DOTDOT,
            Raw::LParen => SyntaxKind::LPAREN,
            Raw::RParen => SyntaxKind::RPAREN,
            Raw::LBracket => SyntaxKind::LBRACKET,
            Raw::RBracket => SyntaxKind::RBRACKET,
            Raw::LBrace => SyntaxKind::LBRACE,
            Raw::RBrace => SyntaxKind::RBRACE,
            Raw::Plus => SyntaxKind::PLUS,
            Raw::Minus => SyntaxKind::MINUS,
            Raw::Star => SyntaxKind::STAR,
            Raw::Power => SyntaxKind::POWER,
            Raw::Slash => SyntaxKind::SLASH,
            Raw::Eq => SyntaxKind::EQ,
            Raw::Neq => SyntaxKind::NEQ,
            Raw::Lt => SyntaxKind::LT,
            Raw::Le => SyntaxKind::LE,
            Raw::Gt => SyntaxKind::GT,
            Raw::Ge => SyntaxKind::GE,
            Raw::Amp => SyntaxKind::AMP,
            Raw::Hash => SyntaxKind::HASH,
            Raw::Caret => SyntaxKind::CARET,
            Raw::PlusAssign => SyntaxKind::PLUS_ASSIGN,
            Raw::MinusAssign => SyntaxKind::MINUS_ASSIGN,
            Raw::StarAssign => SyntaxKind::STAR_ASSIGN,
            Raw::SlashAssign => SyntaxKind::SLASH_ASSIGN,
        };
        self.push(kind, start, end);
    }

    fn word_kind(&mut self, kind: WordKind, text: &str, start: usize, end: usize) -> SyntaxKind {
        if kind != WordKind::Ident && text.ends_with('#') {
            self.diag(
                DiagnosticCode::MalformedLiteral,
                start,
                end,
                format!("literal '{}' has no value after '#'", echo(text)),
            );
        }
        match kind {
            WordKind::Ident => SyntaxKind::keyword(text, self.dialect).unwrap_or(SyntaxKind::IDENT),
            WordKind::Typed => {
                if let Some(hash) = text.find('#') {
                    let body = &text[hash + 1..];
                    if body.starts_with(['\'', '"'])
                        && !(body.len() >= 2 && body.ends_with(&body[..1]))
                    {
                        self.diag(
                            DiagnosticCode::UnterminatedString,
                            start,
                            end,
                            "string in typed literal is not closed on the same line".to_owned(),
                        );
                    } else if body.as_bytes().first().is_some_and(u8::is_ascii_digit) {
                        self.check_number(body, start + hash + 1, end);
                    }
                }
                SyntaxKind::TYPED_LIT
            }
            WordKind::Time => SyntaxKind::TIME_LIT,
            WordKind::Date => SyntaxKind::DATE_LIT,
            WordKind::Tod => SyntaxKind::TOD_LIT,
            WordKind::Dt => SyntaxKind::DT_LIT,
        }
    }

    /// Checks a based number (`16#FF`): the base must be 2, 8 or 16 and the digits must fit.
    fn check_number(&mut self, text: &str, start: usize, end: usize) {
        let Some((base, digits)) = text.split_once('#') else {
            return;
        };
        let radix = match base.replace('_', "").as_str() {
            "2" => 2,
            "8" => 8,
            "16" => 16,
            _ => {
                self.diag(
                    DiagnosticCode::MalformedLiteral,
                    start,
                    end,
                    format!("number base in '{}' must be 2, 8 or 16", echo(text)),
                );
                return;
            }
        };
        let ok = !digits.is_empty()
            && digits.chars().all(|c| c == '_' || c.is_digit(radix))
            && digits.chars().any(|c| c != '_');
        if !ok {
            self.diag(
                DiagnosticCode::MalformedLiteral,
                start,
                end,
                format!("'{}' is not a valid base-{radix} number", echo(text)),
            );
        }
    }

    /// Checks `$` escapes of a quoted string literal. `hex` is the number of hex digits of a
    /// character code (2 for `STRING`, 4 for `WSTRING`).
    fn check_string(
        &mut self,
        text: &str,
        start: usize,
        closed: bool,
        hex: usize,
        unterminated: DiagnosticCode,
    ) {
        if !closed {
            self.diag(
                unterminated,
                start,
                start + text.len(),
                "string literal is not closed on the same line".to_owned(),
            );
        }
        let bytes = text.as_bytes();
        let mut i = 1;
        while i < bytes.len() {
            if bytes[i] != b'$' {
                i += 1;
                continue;
            }
            match bytes.get(i + 1) {
                Some(
                    b'$' | b'\'' | b'"' | b'L' | b'l' | b'N' | b'n' | b'P' | b'p' | b'R' | b'r'
                    | b'T' | b't',
                ) => i += 2,
                Some(_)
                    if bytes.len() >= i + 1 + hex
                        && bytes[i + 1..i + 1 + hex].iter().all(u8::is_ascii_hexdigit) =>
                {
                    i += 1 + hex;
                }
                _ => {
                    let esc_end = text[i + 1..]
                        .chars()
                        .next()
                        .map_or(i + 1, |c| i + 1 + c.len_utf8());
                    self.diag(
                        DiagnosticCode::InvalidEscape,
                        start + i,
                        start + esc_end,
                        format!("'{}' is not a valid '$' escape", echo(&text[i..esc_end])),
                    );
                    i = esc_end;
                }
            }
        }
    }
}

/// Splits `text` into tokens. Never fails: unknown characters become [`SyntaxKind::ERROR_TOKEN`]
/// tokens with a diagnostic, and input past [`Limits::max_tokens`] becomes one error token.
///
/// The caller is responsible for [`Limits::max_input_bytes`]; see [`crate::parse`].
pub fn lex(text: &str, dialect: Dialect, limits: &Limits) -> Lexed {
    let extras = Extras {
        nested_comments: dialect.nested_comments(),
        slash_star: dialect.slash_star_comments(),
        quoted_names: dialect.quoted_names(),
    };
    let mut sink = Sink {
        text,
        dialect,
        tokens: Vec::new(),
        diagnostics: Vec::new(),
    };
    let mut lexer = Raw::lexer_with_extras(text, extras);
    let mut pos = 0;
    while pos < text.len() {
        if sink.tokens.len() >= limits.max_tokens() {
            sink.diag(
                DiagnosticCode::TooManyTokens,
                pos,
                text.len(),
                format!(
                    "more than {} tokens; the rest of the input is not parsed",
                    limits.max_tokens()
                ),
            );
            sink.push(SyntaxKind::ERROR_TOKEN, pos, text.len());
            break;
        }
        let Some(result) = lexer.next() else { break };
        let span = lexer.span();
        if span.start > pos {
            // Defensive: logos never skips input, but if it did the bytes stay in the tree.
            sink.push(SyntaxKind::ERROR_TOKEN, pos, span.start);
        }
        if span.end <= span.start {
            // Defensive: an empty token would stall; keep the rest as one error token.
            sink.push(SyntaxKind::ERROR_TOKEN, span.start, text.len());
            pos = text.len();
            break;
        }
        if let Ok(raw) = result {
            sink.convert(raw, span.start, span.end);
        } else {
            {
                let s = &text[span.clone()];
                sink.diag(
                    DiagnosticCode::UnknownCharacter,
                    span.start,
                    span.end,
                    format!("unrecognised character(s) '{}'", echo(s)),
                );
                sink.push(SyntaxKind::ERROR_TOKEN, span.start, span.end);
            }
        }
        pos = span.end;
    }
    if pos < text.len() && sink.tokens.len() < limits.max_tokens() {
        // Defensive: the lexer stopped early; keep the rest.
        sink.push(SyntaxKind::ERROR_TOKEN, pos, text.len());
    }
    Lexed {
        tokens: sink.tokens,
        diagnostics: sink.diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(text: &str, dialect: Dialect) -> Vec<(SyntaxKind, &str)> {
        let lexed = lex(text, dialect, &Limits::default());
        lexed
            .tokens
            .iter()
            .map(|t| (t.kind, &text[t.range]))
            .collect()
    }

    fn sig(text: &str, dialect: Dialect) -> Vec<(SyntaxKind, &str)> {
        kinds(text, dialect)
            .into_iter()
            .filter(|(k, _)| !k.is_trivia())
            .collect()
    }

    #[test]
    fn combined_assignment_tokens() {
        use SyntaxKind as K;
        assert_eq!(
            sig(
                "a+=1 b-=c d*=e f/=g (*=*) x>=-1 y:=-2 z**=3",
                Dialect::SiemensScl
            )
            .into_iter()
            .map(|(k, _)| k)
            .collect::<Vec<_>>(),
            vec![
                K::IDENT,
                K::PLUS_ASSIGN,
                K::INT_NUMBER,
                K::IDENT,
                K::MINUS_ASSIGN,
                K::IDENT,
                K::IDENT,
                K::STAR_ASSIGN,
                K::IDENT,
                K::IDENT,
                K::SLASH_ASSIGN,
                K::IDENT,
                K::IDENT,
                K::GE,
                K::MINUS,
                K::INT_NUMBER,
                K::IDENT,
                K::ASSIGN,
                K::MINUS,
                K::INT_NUMBER,
                K::IDENT,
                K::POWER,
                K::EQ,
                K::INT_NUMBER,
            ]
        );
    }

    #[test]
    fn scl_names_and_locals() {
        use SyntaxKind as K;
        assert_eq!(
            sig(r#"#Io := "Motor_DB".speed + #x;"#, Dialect::SiemensScl),
            vec![
                (K::HASH, "#"),
                (K::IDENT, "Io"),
                (K::ASSIGN, ":="),
                (K::QUOTED_IDENT, "\"Motor_DB\""),
                (K::DOT, "."),
                (K::IDENT, "speed"),
                (K::PLUS, "+"),
                (K::HASH, "#"),
                (K::IDENT, "x"),
                (K::SEMICOLON, ";"),
            ]
        );
        assert_eq!(
            sig(r#""abc""#, Dialect::Iec61131),
            vec![(K::WSTRING_LIT, "\"abc\"")]
        );
    }

    #[test]
    fn typed_literals() {
        use SyntaxKind as K;
        let cases: &[(&str, K)] = &[
            ("T#1s", K::TIME_LIT),
            ("t#1h2m3s4ms", K::TIME_LIT),
            ("TIME#-1.5s", K::TIME_LIT),
            ("LTIME#1h_30m", K::TIME_LIT),
            ("S5T#2s", K::TIME_LIT),
            ("D#2024-01-31", K::DATE_LIT),
            ("TOD#12:30:15.5", K::TOD_LIT),
            ("DT#2024-01-31-12:30:00", K::DT_LIT),
            ("INT#5", K::TYPED_LIT),
            ("INT#-5", K::TYPED_LIT),
            ("WORD#16#FF_FF", K::TYPED_LIT),
            ("BOOL#TRUE", K::TYPED_LIT),
            ("REAL#1.5E3", K::TYPED_LIT),
            ("STRING#'a$'b'", K::TYPED_LIT),
            ("16#FF", K::INT_NUMBER),
            ("2#1010_1010", K::INT_NUMBER),
            ("1_000", K::INT_NUMBER),
            ("1.5", K::REAL_NUMBER),
            ("1.0e-3", K::REAL_NUMBER),
            ("%I0.0", K::DIRECT_ADDRESS),
            ("%QW4", K::DIRECT_ADDRESS),
            ("%IX1.2.3", K::DIRECT_ADDRESS),
            ("%DB1.DBX0.0", K::DIRECT_ADDRESS),
            ("%IW256:P", K::DIRECT_ADDRESS),
            ("%I*", K::DIRECT_ADDRESS),
            ("'it$'s $$5 $N $0A'", K::STRING_LIT),
        ];
        for (text, kind) in cases {
            let lexed = lex(text, Dialect::SiemensScl, &Limits::default());
            assert_eq!(lexed.tokens.len(), 1, "{text}: {:?}", lexed.tokens);
            assert_eq!(lexed.tokens[0].kind, *kind, "{text}");
            assert!(
                lexed.diagnostics.is_empty(),
                "{text}: {:?}",
                lexed.diagnostics
            );
        }
    }

    #[test]
    fn ranges_and_enum_values() {
        use SyntaxKind as K;
        assert_eq!(
            sig("1..10", Dialect::Iec61131),
            vec![
                (K::INT_NUMBER, "1"),
                (K::DOTDOT, ".."),
                (K::INT_NUMBER, "10")
            ]
        );
        assert_eq!(
            sig("Color#Red", Dialect::Iec61131),
            vec![(K::IDENT, "Color"), (K::HASH, "#"), (K::IDENT, "Red")]
        );
        assert_eq!(
            sig("a**b<>c<=d", Dialect::Iec61131),
            vec![
                (K::IDENT, "a"),
                (K::POWER, "**"),
                (K::IDENT, "b"),
                (K::NEQ, "<>"),
                (K::IDENT, "c"),
                (K::LE, "<="),
                (K::IDENT, "d"),
            ]
        );
    }

    #[test]
    fn comments() {
        use SyntaxKind as K;
        assert_eq!(
            kinds("(* a *)/* b */// c\n", Dialect::SiemensScl),
            vec![
                (K::BLOCK_COMMENT, "(* a *)"),
                (K::BLOCK_COMMENT, "/* b */"),
                (K::LINE_COMMENT, "// c"),
                (K::WHITESPACE, "\n"),
            ]
        );
        let lexed = lex("(* open", Dialect::SiemensScl, &Limits::default());
        assert_eq!(lexed.tokens.len(), 1);
        assert_eq!(
            lexed.diagnostics[0].code(),
            DiagnosticCode::UnterminatedComment
        );
    }

    #[test]
    fn errors_are_lossless() {
        for text in [
            "a € b", "'open\nx", "\"open", "INT#", "16#XYZ", "3#1", "'$Q'", "%I", "@@",
        ] {
            for dialect in [Dialect::SiemensScl, Dialect::Iec61131] {
                let lexed = lex(text, dialect, &Limits::default());
                let rebuilt: String = lexed.tokens.iter().map(|t| &text[t.range]).collect();
                assert_eq!(rebuilt, text);
                assert!(!lexed.diagnostics.is_empty(), "{text}");
            }
        }
    }

    #[test]
    fn token_limit_keeps_rest_as_one_token() {
        let text = "a b c d e f";
        let lexed = lex(
            text,
            Dialect::SiemensScl,
            &Limits::default().with_max_tokens(3),
        );
        assert_eq!(lexed.tokens.len(), 4);
        assert_eq!(lexed.tokens[3].kind, SyntaxKind::ERROR_TOKEN);
        assert_eq!(&text[lexed.tokens[3].range], " c d e f");
        assert_eq!(lexed.diagnostics[0].code(), DiagnosticCode::TooManyTokens);
    }
}
