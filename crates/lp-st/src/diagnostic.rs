//! Diagnostics with byte spans.

use rowan::TextRange;

/// Longest piece of source text copied into a message; longer text is truncated so hostile input
/// cannot make messages (and logs) arbitrarily large.
const MAX_ECHO_CHARS: usize = 32;

/// Severity of a diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Severity {
    /// The input does not follow the grammar, or a limit was hit. The affected statement or unit
    /// must be treated as opaque by later stages (`IR_SPEC` §3.3, §6.10).
    Error,
    /// The input parsed, but contains something the parser keeps without interpreting.
    Warning,
}

/// Stable diagnostic code. The string form (`ST0001`, ...) is part of the output contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum DiagnosticCode {
    /// The input is not valid UTF-8.
    InvalidUtf8,
    /// The input is larger than [`crate::Limits::max_input_bytes`].
    InputTooLarge,
    /// The input has more tokens than [`crate::Limits::max_tokens`].
    TooManyTokens,
    /// Nesting deeper than [`crate::Limits::max_depth`].
    NestingTooDeep,
    /// More errors than [`crate::Limits::max_errors`].
    TooManyErrors,
    /// Internal safety net: the parser stopped making progress. Always a bug.
    ParserStuck,
    /// A character the lexer does not recognise.
    UnknownCharacter,
    /// A block comment without its closing delimiter.
    UnterminatedComment,
    /// A string literal without its closing quote on the same line.
    UnterminatedString,
    /// A quoted name without its closing quote on the same line.
    UnterminatedQuotedName,
    /// A `$` escape that IEC 61131-3 does not define.
    InvalidEscape,
    /// A numeric, typed, duration or date literal that is malformed.
    MalformedLiteral,
    /// A direct address without a number, such as `%I`.
    MalformedAddress,
    /// The parser expected something else.
    Expected,
    /// A construct this parser recognises but does not support yet; it is kept as an error node.
    UnsupportedConstruct,
    /// Syntax of another dialect, such as `#local` in IEC ST.
    DialectMismatch,
    /// A `{` without a matching `}`.
    UnterminatedPragma,
    /// Pragma content that is not `name := value`; it is kept raw.
    UnrecognisedPragma,
}

impl DiagnosticCode {
    /// Stable code string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::InvalidUtf8 => "ST0001",
            Self::InputTooLarge => "ST0002",
            Self::TooManyTokens => "ST0003",
            Self::NestingTooDeep => "ST0004",
            Self::TooManyErrors => "ST0005",
            Self::ParserStuck => "ST0006",
            Self::UnknownCharacter => "ST0101",
            Self::UnterminatedComment => "ST0102",
            Self::UnterminatedString => "ST0103",
            Self::UnterminatedQuotedName => "ST0104",
            Self::InvalidEscape => "ST0105",
            Self::MalformedLiteral => "ST0106",
            Self::MalformedAddress => "ST0107",
            Self::Expected => "ST0201",
            Self::UnsupportedConstruct => "ST0202",
            Self::DialectMismatch => "ST0203",
            Self::UnterminatedPragma => "ST0204",
            Self::UnrecognisedPragma => "ST0301",
        }
    }

    /// Severity of every diagnostic with this code.
    pub const fn severity(self) -> Severity {
        match self {
            Self::UnrecognisedPragma => Severity::Warning,
            _ => Severity::Error,
        }
    }

    /// `true` for codes that mean a resource limit stopped processing.
    pub const fn is_limit(self) -> bool {
        matches!(
            self,
            Self::InputTooLarge | Self::TooManyTokens | Self::NestingTooDeep | Self::TooManyErrors
        )
    }
}

/// One problem found while lexing or parsing, with the byte range it applies to.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Diagnostic {
    code: DiagnosticCode,
    range: TextRange,
    message: String,
}

impl Diagnostic {
    pub(crate) fn new(code: DiagnosticCode, range: TextRange, message: impl Into<String>) -> Self {
        Self {
            code,
            range,
            message: message.into(),
        }
    }

    /// Stable code.
    pub fn code(&self) -> DiagnosticCode {
        self.code
    }
    /// Severity (derived from the code).
    pub fn severity(&self) -> Severity {
        self.code.severity()
    }
    /// Byte range in the input. Zero-length at the end of the input for "expected" errors there.
    pub fn range(&self) -> TextRange {
        self.range
    }
    /// Human-readable English message (localisation happens in `lp-i18n` from the code).
    pub fn message(&self) -> &str {
        &self.message
    }

    /// Deterministic order: by start, end, code, message.
    pub(crate) fn sort(diagnostics: &mut [Diagnostic]) {
        diagnostics.sort_by(|a, b| {
            (a.range.start(), a.range.end(), a.code, &a.message).cmp(&(
                b.range.start(),
                b.range.end(),
                b.code,
                &b.message,
            ))
        });
    }
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let sev = match self.severity() {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(
            f,
            "{sev}[{}] {}..{}: {}",
            self.code.as_str(),
            u32::from(self.range.start()),
            u32::from(self.range.end()),
            self.message
        )
    }
}

/// Copies at most [`MAX_ECHO_CHARS`] characters of untrusted text into a message.
pub(crate) fn echo(text: &str) -> String {
    let mut out: String = text
        .chars()
        .take(MAX_ECHO_CHARS)
        .flat_map(char::escape_debug)
        .collect();
    if text.chars().nth(MAX_ECHO_CHARS).is_some() {
        out.push('…');
    }
    out
}
