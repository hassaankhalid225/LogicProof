//! Property tests: for arbitrary input the tree text equals the input (lossless), parsing never
//! panics, and results are deterministic.
#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::many_single_char_names,
    reason = "test code"
)]

use lp_st::{Dialect, ParseOptions};
use proptest::prelude::*;

/// Fragments that exercise keywords, operators, literals, comments and broken constructs.
const FRAGMENTS: &[&str] = &[
    "FUNCTION_BLOCK",
    "END_FUNCTION_BLOCK",
    "FUNCTION",
    "END_FUNCTION",
    "ORGANIZATION_BLOCK",
    "DATA_BLOCK",
    "END_DATA_BLOCK",
    "TYPE",
    "END_TYPE",
    "STRUCT",
    "END_STRUCT",
    "VAR",
    "VAR_INPUT",
    "VAR_OUTPUT",
    "VAR_TEMP",
    "VAR_GLOBAL",
    "CONSTANT",
    "RETAIN",
    "END_VAR",
    "BEGIN",
    "IF",
    "THEN",
    "ELSIF",
    "ELSE",
    "END_IF",
    "CASE",
    "OF",
    "END_CASE",
    "FOR",
    "TO",
    "BY",
    "DO",
    "END_FOR",
    "WHILE",
    "END_WHILE",
    "REPEAT",
    "UNTIL",
    "END_REPEAT",
    "EXIT",
    "CONTINUE",
    "RETURN",
    "GOTO",
    "REGION",
    "END_REGION",
    "AND",
    "OR",
    "XOR",
    "NOT",
    "MOD",
    "TRUE",
    "false",
    "ARRAY",
    "AT",
    "STRING",
    "POINTER",
    "REF_TO",
    "VERSION",
    "TITLE",
    "x",
    "#x",
    "\"Db\"",
    ":=",
    "=>",
    ":",
    ";",
    ",",
    ".",
    "..",
    "(",
    ")",
    "[",
    "]",
    "{",
    "}",
    "+",
    "-",
    "*",
    "**",
    "/",
    "=",
    "<>",
    "<",
    "<=",
    ">",
    ">=",
    "&",
    "#",
    "^",
    "1",
    "1.5",
    "16#FF",
    "INT#5",
    "T#1s",
    "D#2024-01-01",
    "'s$'q'",
    "'",
    "\"",
    "(*",
    "*)",
    "/*",
    "*/",
    "//",
    "%I0.0",
    "%",
    "€",
    "\n",
    " ",
    "\t",
    "\r\n",
    "{ a := 'b' }",
];

fn fragment_soup() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(FRAGMENTS), 0..120).prop_map(|parts| parts.join(""))
}

fn joined_soup() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(FRAGMENTS), 0..120).prop_map(|parts| parts.join(" "))
}

fn check(text: &str) {
    for dialect in [Dialect::SiemensScl, Dialect::Iec61131] {
        let options = ParseOptions::new(dialect);
        let file = lp_st::parse(text, &options);
        assert_eq!(file.syntax().to_string(), text);
        let body = lp_st::parse_statements(text, &options);
        assert_eq!(body.syntax().to_string(), text);
        assert_eq!(lp_st::parse_statements(text, &options), body);
        let lexed = lp_st::lex(text, dialect, &options.limits);
        let mut end = lp_st::TextSize::from(0);
        for token in &lexed.tokens {
            assert_eq!(token.range.start(), end, "tokens are contiguous");
            assert!(!token.range.is_empty(), "tokens are non-empty");
            end = token.range.end();
        }
        assert_eq!(usize::from(end), text.len());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(512))]

    #[test]
    fn arbitrary_strings_round_trip(text in any::<String>()) {
        check(&text);
    }

    #[test]
    fn ascii_noise_round_trips(text in "[ -~\\n\\t]{0,400}") {
        check(&text);
    }

    #[test]
    fn fragment_soup_round_trips(text in fragment_soup()) {
        check(&text);
    }

    #[test]
    fn spaced_fragment_soup_round_trips(text in joined_soup()) {
        check(&text);
    }
}
