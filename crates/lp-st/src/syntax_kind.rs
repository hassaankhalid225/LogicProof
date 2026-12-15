//! Token and node kinds of the lossless concrete syntax tree, and the rowan language tag.

use crate::Dialect;

macro_rules! syntax_kinds {
    (
        tokens { $($tok:ident => $tokdesc:literal, $tokdoc:literal;)* }
        keywords { $($kw:ident => $kwtext:literal;)* }
        nodes { $($node:ident => $nodedoc:literal;)* }
    ) => {
        /// Kind of a token or node in the concrete syntax tree.
        ///
        /// The numeric values are internal and may change between versions; never persist them.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u16)]
        #[allow(non_camel_case_types)]
        pub enum SyntaxKind {
            $(#[doc = $tokdoc] $tok,)*
            $(#[doc = concat!("Keyword `", $kwtext, "` (case-insensitive in the source).")] $kw,)*
            $(#[doc = $nodedoc] $node,)*
        }

        impl SyntaxKind {
            /// Every kind, in discriminant order.
            pub(crate) const ALL: &'static [SyntaxKind] = &[
                $(SyntaxKind::$tok,)* $(SyntaxKind::$kw,)* $(SyntaxKind::$node,)*
            ];

            /// Converts a raw rowan kind back; unknown values map to [`SyntaxKind::ERROR`].
            pub fn from_raw(raw: u16) -> SyntaxKind {
                Self::ALL.get(usize::from(raw)).copied().unwrap_or(SyntaxKind::ERROR)
            }

            /// `true` for keyword tokens.
            pub fn is_keyword(self) -> bool {
                matches!(self, $(SyntaxKind::$kw)|*)
            }

            /// Canonical (upper-case) spelling of a keyword kind.
            pub fn keyword_text(self) -> Option<&'static str> {
                match self {
                    $(SyntaxKind::$kw => Some($kwtext),)*
                    _ => None,
                }
            }

            fn keyword_from_upper(upper: &str) -> Option<SyntaxKind> {
                match upper {
                    $($kwtext => Some(SyntaxKind::$kw),)*
                    _ => None,
                }
            }

            /// Short human-readable description used in diagnostics.
            pub fn describe(self) -> &'static str {
                match self {
                    $(SyntaxKind::$tok => $tokdesc,)*
                    $(SyntaxKind::$kw => $kwtext,)*
                    $(SyntaxKind::$node => $nodedoc,)*
                }
            }
        }
    };
}

syntax_kinds! {
    tokens {
        EOF => "end of input", "End of input (parser sentinel; never stored in a tree).";
        ERROR_TOKEN => "unrecognised character", "Characters the lexer does not recognise, or input past a limit.";
        WHITESPACE => "whitespace", "Spaces, tabs, line breaks and a byte-order mark.";
        LINE_COMMENT => "comment", "`// ...` comment up to the end of the line.";
        BLOCK_COMMENT => "comment", "`(* ... *)` or `/* ... */` comment.";
        IDENT => "identifier", "Identifier (also contextual words such as `VERSION` or `STRING`).";
        QUOTED_IDENT => "quoted name", "Siemens SCL quoted name such as `\"Motor_DB\"`.";
        INT_NUMBER => "integer literal", "Integer literal, decimal (`42`, `1_000`) or based (`16#FF`).";
        REAL_NUMBER => "real literal", "Real literal (`1.5`, `2.0E-3`).";
        STRING_LIT => "string literal", "Single-quoted string with `$` escapes.";
        WSTRING_LIT => "wide string literal", "Double-quoted string (IEC dialect only; in SCL `\"...\"` is a name).";
        TYPED_LIT => "typed literal", "Typed literal such as `INT#5`, `WORD#16#FF` or `BOOL#TRUE`.";
        TIME_LIT => "duration literal", "Duration literal such as `T#1s`, `TIME#1h_30m`, `LT#5ms` or `S5T#2s`.";
        DATE_LIT => "date literal", "Date literal such as `D#2024-01-31`.";
        TOD_LIT => "time-of-day literal", "Time-of-day literal such as `TOD#12:30:00`.";
        DT_LIT => "date-and-time literal", "Date-and-time literal such as `DT#2024-01-31-12:30:00`.";
        DIRECT_ADDRESS => "direct address", "Direct address such as `%I0.0`, `%QW4`, `%MD100` or slice `%X3`.";
        ASSIGN => "`:=`", "Assignment `:=`.";
        ARROW => "`=>`", "Output binding `=>`.";
        COLON => "`:`", "Colon `:`.";
        SEMICOLON => "`;`", "Semicolon `;`.";
        COMMA => "`,`", "Comma `,`.";
        DOT => "`.`", "Dot `.`.";
        DOTDOT => "`..`", "Range `..`.";
        LPAREN => "`(`", "Opening parenthesis.";
        RPAREN => "`)`", "Closing parenthesis.";
        LBRACKET => "`[`", "Opening bracket.";
        RBRACKET => "`]`", "Closing bracket.";
        LBRACE => "`{`", "Opening brace (pragma or attribute list).";
        RBRACE => "`}`", "Closing brace.";
        PLUS => "`+`", "Plus `+`.";
        MINUS => "`-`", "Minus `-`.";
        STAR => "`*`", "Star `*`.";
        POWER => "`**`", "Exponentiation `**`.";
        SLASH => "`/`", "Slash `/`.";
        EQ => "`=`", "Equality `=`.";
        NEQ => "`<>`", "Inequality `<>`.";
        LT => "`<`", "Less than `<`.";
        LE => "`<=`", "Less or equal `<=`.";
        GT => "`>`", "Greater than `>`.";
        GE => "`>=`", "Greater or equal `>=`.";
        AMP => "`&`", "`&` (Boolean AND in IEC ST).";
        HASH => "`#`", "`#` (Siemens SCL local-variable prefix, or enum value separator).";
        CARET => "`^`", "Dereference `^`.";
        PLUS_ASSIGN => "`+=`", "Siemens SCL combined assignment `+=`.";
        MINUS_ASSIGN => "`-=`", "Siemens SCL combined assignment `-=`.";
        STAR_ASSIGN => "`*=`", "Siemens SCL combined assignment `*=`.";
        SLASH_ASSIGN => "`/=`", "Siemens SCL combined assignment `/=`.";
    }
    keywords {
        IF_KW => "IF";
        THEN_KW => "THEN";
        ELSIF_KW => "ELSIF";
        ELSE_KW => "ELSE";
        END_IF_KW => "END_IF";
        CASE_KW => "CASE";
        OF_KW => "OF";
        END_CASE_KW => "END_CASE";
        FOR_KW => "FOR";
        TO_KW => "TO";
        BY_KW => "BY";
        DO_KW => "DO";
        END_FOR_KW => "END_FOR";
        WHILE_KW => "WHILE";
        END_WHILE_KW => "END_WHILE";
        REPEAT_KW => "REPEAT";
        UNTIL_KW => "UNTIL";
        END_REPEAT_KW => "END_REPEAT";
        EXIT_KW => "EXIT";
        CONTINUE_KW => "CONTINUE";
        RETURN_KW => "RETURN";
        GOTO_KW => "GOTO";
        REGION_KW => "REGION";
        END_REGION_KW => "END_REGION";
        AND_KW => "AND";
        OR_KW => "OR";
        XOR_KW => "XOR";
        NOT_KW => "NOT";
        MOD_KW => "MOD";
        TRUE_KW => "TRUE";
        FALSE_KW => "FALSE";
        FUNCTION_KW => "FUNCTION";
        END_FUNCTION_KW => "END_FUNCTION";
        FUNCTION_BLOCK_KW => "FUNCTION_BLOCK";
        END_FUNCTION_BLOCK_KW => "END_FUNCTION_BLOCK";
        PROGRAM_KW => "PROGRAM";
        END_PROGRAM_KW => "END_PROGRAM";
        ORGANIZATION_BLOCK_KW => "ORGANIZATION_BLOCK";
        END_ORGANIZATION_BLOCK_KW => "END_ORGANIZATION_BLOCK";
        DATA_BLOCK_KW => "DATA_BLOCK";
        END_DATA_BLOCK_KW => "END_DATA_BLOCK";
        TYPE_KW => "TYPE";
        END_TYPE_KW => "END_TYPE";
        STRUCT_KW => "STRUCT";
        END_STRUCT_KW => "END_STRUCT";
        BEGIN_KW => "BEGIN";
        VAR_KW => "VAR";
        VAR_INPUT_KW => "VAR_INPUT";
        VAR_OUTPUT_KW => "VAR_OUTPUT";
        VAR_IN_OUT_KW => "VAR_IN_OUT";
        VAR_TEMP_KW => "VAR_TEMP";
        VAR_STAT_KW => "VAR_STAT";
        VAR_GLOBAL_KW => "VAR_GLOBAL";
        VAR_EXTERNAL_KW => "VAR_EXTERNAL";
        END_VAR_KW => "END_VAR";
        CONSTANT_KW => "CONSTANT";
        RETAIN_KW => "RETAIN";
        NON_RETAIN_KW => "NON_RETAIN";
        AT_KW => "AT";
        ARRAY_KW => "ARRAY";
    }
    nodes {
        SOURCE_FILE => "source file";
        ERROR => "unparsed or unsupported input";
        PRAGMA => "pragma or attribute list `{ ... }`";
        PRAGMA_ENTRY => "pragma entry `name := value`";
        PRAGMA_ITEM => "pragma content that is not `name := value` (kept raw)";
        NAME => "declared name";
        FUNCTION_DECL => "`FUNCTION` declaration";
        FUNCTION_BLOCK_DECL => "`FUNCTION_BLOCK` declaration";
        PROGRAM_DECL => "`PROGRAM` declaration";
        ORGANIZATION_BLOCK_DECL => "`ORGANIZATION_BLOCK` declaration";
        DATA_BLOCK_DECL => "`DATA_BLOCK` declaration";
        TYPE_DECL => "`TYPE ... END_TYPE` block";
        TYPE_DEF => "one type definition inside a `TYPE` block";
        NAMESPACE_DECL => "SIMATIC SD / SCL `NAMESPACE path ... END_NAMESPACE` block";
        NAMESPACE_NAME => "dotted namespace path after `NAMESPACE`";
        RETURN_TYPE => "function return type";
        HEADER_ATTR => "block header attribute such as `VERSION : 0.1` or `TITLE = ...`";
        HEADER_FLAG => "block header flag such as `NON_RETAIN`";
        VAR_SECTION => "variable section `VAR_* ... END_VAR`";
        VAR_DECL => "variable declaration";
        AT_CLAUSE => "`AT %...` address clause";
        NAMED_TYPE => "named type reference";
        STRING_TYPE => "string type with length";
        ARRAY_TYPE => "`ARRAY` type";
        ARRAY_DIM => "array dimension";
        STRUCT_TYPE => "`STRUCT` type";
        ENUM_TYPE => "enumeration type";
        ENUM_VARIANT => "enumeration value";
        SUBRANGE_TYPE => "subrange type";
        POINTER_TYPE => "`POINTER` TO type";
        REF_TYPE => "`REF_TO` type";
        ARRAY_INIT => "array initialiser";
        ARRAY_INIT_REPEAT => "repeated array initialiser `n(value)`";
        STRUCT_INIT => "structure initialiser";
        STRUCT_INIT_FIELD => "structure initialiser field";
        STMT_LIST => "statement list";
        ASSIGN_STMT => "assignment";
        EXPR_STMT => "call statement";
        IF_STMT => "IF statement";
        ELSIF_BRANCH => "`ELSIF` branch";
        ELSE_BRANCH => "`ELSE` branch";
        CASE_STMT => "`CASE` statement";
        CASE_ARM => "`CASE` alternative";
        CASE_RANGE => "CASE range `a..b`";
        CASE_ELSE => "`CASE` `ELSE` branch";
        FOR_STMT => "`FOR` loop";
        WHILE_STMT => "`WHILE` loop";
        REPEAT_STMT => "`REPEAT` loop";
        EXIT_STMT => "`EXIT` statement";
        CONTINUE_STMT => "`CONTINUE` statement";
        RETURN_STMT => "`RETURN` statement";
        GOTO_STMT => "`GOTO` statement";
        LABEL_STMT => "jump label";
        REGION_STMT => "`REGION` block";
        REGION_NAME => "`REGION` title";
        REGION_END_NAME => "text after `END_REGION` on the same line";
        PAREN_COMMENT => "parenthesised comment `(/* ... */)` between statements";
        EMPTY_STMT => "empty statement";
        LITERAL => "literal";
        NAME_REF => "name reference";
        LOCAL_REF => "`#local` reference";
        ADDRESS_REF => "direct address reference";
        ENUM_VALUE => "typed enumeration value `Type#Value`";
        MEMBER_EXPR => "member access";
        INDEX_EXPR => "array index";
        CALL_EXPR => "call";
        ARG_LIST => "argument list";
        ARG => "positional argument";
        NAMED_ARG => "input argument `name := value`";
        OUTPUT_ARG => "output argument `name => target`";
        PAREN_EXPR => "parenthesised expression";
        BIN_EXPR => "binary expression";
        UNARY_EXPR => "unary expression";
        DEREF_EXPR => "dereference";
    }
}

impl SyntaxKind {
    /// `true` for whitespace and comments.
    pub fn is_trivia(self) -> bool {
        matches!(
            self,
            Self::WHITESPACE | Self::LINE_COMMENT | Self::BLOCK_COMMENT
        )
    }

    /// `true` for keywords that only exist in the Siemens SCL dialect.
    pub fn is_siemens_only_keyword(self) -> bool {
        matches!(
            self,
            Self::ORGANIZATION_BLOCK_KW
                | Self::END_ORGANIZATION_BLOCK_KW
                | Self::DATA_BLOCK_KW
                | Self::END_DATA_BLOCK_KW
                | Self::BEGIN_KW
                | Self::REGION_KW
                | Self::END_REGION_KW
        )
    }

    /// Looks up a keyword case-insensitively for a dialect.
    pub fn keyword(text: &str, dialect: Dialect) -> Option<SyntaxKind> {
        // The longest keyword is END_ORGANIZATION_BLOCK (22 bytes).
        if text.len() > 22 || !text.is_ascii() {
            return None;
        }
        let kind = Self::keyword_from_upper(&text.to_ascii_uppercase())?;
        if kind.is_siemens_only_keyword() && !dialect.siemens_keywords() {
            return None;
        }
        Some(kind)
    }
}

impl From<SyntaxKind> for rowan::SyntaxKind {
    fn from(kind: SyntaxKind) -> Self {
        Self(kind as u16)
    }
}

/// rowan language tag for IEC 61131-3 ST and Siemens SCL trees.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StLanguage {}

impl rowan::Language for StLanguage {
    type Kind = SyntaxKind;

    fn kind_from_raw(raw: rowan::SyntaxKind) -> SyntaxKind {
        SyntaxKind::from_raw(raw.0)
    }

    fn kind_to_raw(kind: SyntaxKind) -> rowan::SyntaxKind {
        kind.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_is_in_discriminant_order() {
        for (i, kind) in SyntaxKind::ALL.iter().enumerate() {
            assert_eq!(usize::from(*kind as u16), i, "{kind:?}");
            assert_eq!(SyntaxKind::from_raw(*kind as u16), *kind);
        }
        assert!(SyntaxKind::ALL.len() < 256, "TokenSet holds 256 kinds");
        assert_eq!(SyntaxKind::from_raw(u16::MAX), SyntaxKind::ERROR);
    }

    #[test]
    fn keywords_are_case_insensitive_and_dialect_aware() {
        assert_eq!(
            SyntaxKind::keyword("end_if", Dialect::Iec61131),
            Some(SyntaxKind::END_IF_KW)
        );
        assert_eq!(
            SyntaxKind::keyword("End_If", Dialect::SiemensScl),
            Some(SyntaxKind::END_IF_KW)
        );
        assert_eq!(
            SyntaxKind::keyword("region", Dialect::SiemensScl),
            Some(SyntaxKind::REGION_KW)
        );
        assert_eq!(SyntaxKind::keyword("region", Dialect::Iec61131), None);
        assert_eq!(SyntaxKind::keyword("motor", Dialect::SiemensScl), None);
        assert_eq!(SyntaxKind::keyword("ıf", Dialect::SiemensScl), None);
    }
}
