//! ST/SCL literal tokens → canonical [`Literal`]s (`IR_SPEC.md` IR-30).
//!
//! - Integers: the value (radix and `_` separators are spelling only).
//! - REAL/LREAL: IEEE 754 bit pattern of the correctly rounded value (`lp-ir` D-18). An
//!   untyped real is binary64 unless the declared type of the variable it initialises is
//!   `REAL` (`DESIGN_NOTES.md` L-08).
//! - Durations: integer nanoseconds; `T#500ms` = `T#0.5s`. A duration that is not a whole number
//!   of nanoseconds, or overflows, is kept raw with a problem message (never clamped).
//! - Strings: the decoded value. Escapes whose value depends on the PLC character set or line
//!   convention (`$N`, `$hh` ≥ 0x80) keep the literal raw, so that two spellings are never
//!   merged on an assumption.
//! - Dates, times of day, dates and times: raw body text plus the canonical type name (no
//!   canonical date form exists in LPIR v1).
//!
//! Every literal keeps its source text as `spelling` (presentation only).

use lp_ir::Literal;
use lp_st::SyntaxKind;

/// A converted literal and, if the text could not be converted exactly, why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Converted {
    /// The literal (raw when conversion failed).
    pub literal: Literal,
    /// Problem description when the literal was kept raw because it is malformed or out of
    /// range (reported as a diagnostic by the caller).
    pub problem: Option<String>,
}

impl Converted {
    fn ok(literal: Literal) -> Self {
        Self {
            literal,
            problem: None,
        }
    }

    fn raw(text: &str, ty: Option<&str>, problem: Option<String>) -> Self {
        Self {
            literal: Literal::raw(text, ty),
            problem,
        }
    }
}

/// Parses an integer: decimal with `_` separators, or `base#digits` with base 2, 8 or 16. An
/// optional sign is accepted. `None` on syntax error or if the value does not fit `i128`.
pub fn parse_int(text: &str) -> Option<i128> {
    let (neg, body) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let (radix, digits) = match body.split_once('#') {
        Some((base, digits)) => {
            let radix = match base.replace('_', "").as_str() {
                "2" => 2,
                "8" => 8,
                "16" => 16,
                "10" => 10,
                _ => return None,
            };
            (radix, digits)
        }
        None => (10, body),
    };
    if digits.is_empty()
        || digits.starts_with('_')
        || digits.ends_with('_')
        || digits.contains("__")
    {
        return None;
    }
    let mut value: i128 = 0;
    let mut any = false;
    for c in digits.chars() {
        if c == '_' {
            continue;
        }
        let d = c.to_digit(radix)?;
        value = value
            .checked_mul(i128::from(radix))?
            .checked_add(i128::from(d))?;
        any = true;
    }
    if !any {
        return None;
    }
    Some(if neg { value.checked_neg()? } else { value })
}

/// Which IEEE format an untyped real literal gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RealWidth {
    /// binary32 (`REAL`).
    Single,
    /// binary64 (`LREAL`, and untyped reals).
    Double,
}

fn real(text: &str, width: RealWidth, ty: Option<&str>, spelling: &str) -> Converted {
    let result = match width {
        RealWidth::Single => Literal::real32_from_decimal(text, ty),
        RealWidth::Double => Literal::real64_from_decimal(text, ty),
    };
    match result {
        Ok(lit) => Converted::ok(lit.with_spelling(spelling)),
        Err(e) => Converted::raw(spelling, ty, Some(e.to_string())),
    }
}

const NS_PER: [(&str, i128); 7] = [
    ("d", 86_400_000_000_000),
    ("h", 3_600_000_000_000),
    ("m", 60_000_000_000),
    ("s", 1_000_000_000),
    ("ms", 1_000_000),
    ("us", 1_000),
    ("ns", 1),
];

/// Parses the body of a duration literal (after `T#`) to nanoseconds: an optional sign, then
/// components `number unit` with units `d h m s ms us ns` (any case) and optional `_`
/// separators. A component may have a fraction if the result stays a whole number of
/// nanoseconds.
///
/// # Errors
/// A description of the problem if the text is not a duration or overflows.
pub fn parse_duration_ns(body: &str) -> Result<i128, String> {
    let bytes = body.as_bytes();
    let mut i = 0;
    let neg = match bytes.first() {
        Some(b'-') => {
            i = 1;
            true
        }
        Some(b'+') => {
            i = 1;
            false
        }
        _ => false,
    };
    let mut total: i128 = 0;
    let mut components = 0;
    while i < bytes.len() {
        if bytes[i] == b'_' {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
            i += 1;
        }
        let int_part: String = body[start..i].chars().filter(|c| *c != '_').collect();
        let mut frac = String::new();
        if i < bytes.len() && bytes[i] == b'.' {
            i += 1;
            let fstart = i;
            while i < bytes.len() && (bytes[i].is_ascii_digit() || bytes[i] == b'_') {
                i += 1;
            }
            frac = body[fstart..i].chars().filter(|c| *c != '_').collect();
            if frac.is_empty() {
                return Err("fraction without digits".to_owned());
            }
        }
        if int_part.is_empty() {
            return Err("expected a number".to_owned());
        }
        let ustart = i;
        while i < bytes.len() && bytes[i].is_ascii_alphabetic() {
            i += 1;
        }
        let unit = body[ustart..i].to_ascii_lowercase();
        let Some(&(_, per)) = NS_PER.iter().find(|(u, _)| *u == unit) else {
            return Err(format!("unknown duration unit '{unit}'"));
        };
        let whole: i128 = int_part
            .parse()
            .map_err(|_| "duration component too large".to_owned())?;
        let mut ns = whole
            .checked_mul(per)
            .ok_or_else(|| "duration out of range".to_owned())?;
        if !frac.is_empty() {
            let digits: u32 = u32::try_from(frac.len()).map_err(|_| "fraction too long")?;
            let scale = 10_i128
                .checked_pow(digits)
                .ok_or_else(|| "fraction too long".to_owned())?;
            let f: i128 = frac.parse().map_err(|_| "fraction too long".to_owned())?;
            let scaled = f
                .checked_mul(per)
                .ok_or_else(|| "duration out of range".to_owned())?;
            if scaled % scale != 0 {
                return Err("duration is not a whole number of nanoseconds".to_owned());
            }
            ns = ns
                .checked_add(scaled / scale)
                .ok_or_else(|| "duration out of range".to_owned())?;
        }
        total = total
            .checked_add(ns)
            .ok_or_else(|| "duration out of range".to_owned())?;
        components += 1;
    }
    if components == 0 {
        return Err("duration without components".to_owned());
    }
    Ok(if neg { -total } else { total })
}

/// Decodes the content of a quoted string (without the quotes). `None` if an escape is invalid
/// or its value depends on the PLC character set or newline convention.
pub fn decode_string(inner: &str, quote: char, wide: bool) -> Option<String> {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '$' {
            out.push(c);
            continue;
        }
        let e = chars.next()?;
        match e {
            '$' => out.push('$'),
            '\'' | '"' => out.push(e),
            'L' | 'l' => out.push('\n'),
            'P' | 'p' => out.push('\u{000C}'),
            'R' | 'r' => out.push('\r'),
            'T' | 't' => out.push('\t'),
            c if c.is_ascii_hexdigit() => {
                let n = if wide { 4 } else { 2 };
                let mut hex = String::from(c);
                for _ in 1..n {
                    hex.push(chars.next()?);
                }
                let code = u32::from_str_radix(&hex, 16).ok()?;
                if code >= 0x80 {
                    return None;
                }
                out.push(char::from_u32(code)?);
            }
            // `$N` (newline): its expansion is implementation-defined (UNVERIFIED).
            _ => return None,
        }
    }
    let _ = quote;
    Some(out)
}

fn string(token: &str, quote: char, wide: bool, ty: Option<&str>) -> Converted {
    let inner = token
        .strip_prefix(quote)
        .and_then(|t| t.strip_suffix(quote))
        .filter(|_| token.len() >= 2);
    match inner.and_then(|i| decode_string(i, quote, wide)) {
        Some(s) => Converted::ok(Literal::string(s, ty).with_spelling(token)),
        None => Converted::raw(token, ty, None),
    }
}

fn canonical_time_prefix(upper: &str) -> &'static str {
    match upper {
        "LT" | "LTIME" => "LTIME",
        "S5T" | "S5TIME" => "S5TIME",
        _ => "TIME",
    }
}

fn canonical_date_prefix(upper: &str) -> &'static str {
    match upper {
        "LD" | "LDATE" => "LDATE",
        "TOD" | "TIME_OF_DAY" => "TOD",
        "LTOD" | "LTIME_OF_DAY" => "LTOD",
        "DT" | "DATE_AND_TIME" => "DT",
        "LDT" | "LDATE_AND_TIME" => "LDT",
        "DTL" => "DTL",
        // `D#`, `DATE#` and anything the lexer accepts as a date prefix.
        _ => "DATE",
    }
}

fn typed(token: &str) -> Converted {
    let Some((prefix, body)) = token.split_once('#') else {
        return Converted::raw(token, None, Some("typed literal without '#'".to_owned()));
    };
    let ty = prefix.to_ascii_uppercase();
    let ty = ty.as_str();
    let unsigned = body.trim_start_matches(['+', '-']);
    if unsigned.starts_with('\'') {
        let wide = ty == "WSTRING" || ty == "WCHAR";
        let neg_free = body.starts_with('\'');
        if !neg_free {
            return Converted::raw(token, Some(ty), Some("sign before a string".to_owned()));
        }
        return string_typed(token, body, '\'', wide, ty);
    }
    if unsigned.starts_with('"') {
        return string_typed(token, body, '"', true, ty);
    }
    match ty {
        "BOOL" => match body.to_ascii_uppercase().as_str() {
            "TRUE" | "1" => Converted::ok(Literal::bool(true).with_spelling(token)),
            "FALSE" | "0" => Converted::ok(Literal::bool(false).with_spelling(token)),
            _ => Converted::raw(token, Some(ty), Some("invalid BOOL literal".to_owned())),
        },
        "REAL" => real_or_int(token, body, RealWidth::Single, ty),
        "LREAL" => real_or_int(token, body, RealWidth::Double, ty),
        _ => match parse_int(body) {
            Some(v) => Converted::ok(Literal::int(v, Some(ty)).with_spelling(token)),
            None if body
                .trim_start_matches(['+', '-'])
                .starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') =>
            {
                // `Color#Red` style values are parsed as enum values, but tolerate them here.
                Converted::raw(body, Some(ty), None)
            }
            None => Converted::raw(token, Some(ty), Some("invalid typed literal".to_owned())),
        },
    }
}

fn string_typed(token: &str, body: &str, quote: char, wide: bool, ty: &str) -> Converted {
    let mut c = string(body, quote, wide, Some(ty));
    if c.problem.is_none() {
        c.literal.spelling = Some(token.to_owned());
    }
    c
}

fn real_or_int(token: &str, body: &str, width: RealWidth, ty: &str) -> Converted {
    if body.contains('#') {
        return Converted::raw(
            token,
            Some(ty),
            Some("based number for a real type".to_owned()),
        );
    }
    let mut c = real(body, width, Some(ty), token);
    if c.problem.is_some() {
        // `REAL#5` (no fraction) is accepted by the decimal parser too; anything else is raw.
        c.literal = Literal::raw(token, Some(ty));
    }
    c
}

fn prefixed(token: &str) -> (String, &str) {
    match token.split_once('#') {
        Some((p, b)) => (p.to_ascii_uppercase(), b),
        None => (String::new(), token),
    }
}

/// Converts a literal token. `real_width` applies to untyped real literals.
pub fn convert(kind: SyntaxKind, token: &str, real_width: RealWidth) -> Converted {
    match kind {
        SyntaxKind::TRUE_KW => Converted::ok(Literal::bool(true).with_spelling(token)),
        SyntaxKind::FALSE_KW => Converted::ok(Literal::bool(false).with_spelling(token)),
        SyntaxKind::INT_NUMBER => match parse_int(token) {
            Some(v) => Converted::ok(Literal::int(v, None).with_spelling(token)),
            None => Converted::raw(token, None, Some("invalid or too large integer".to_owned())),
        },
        SyntaxKind::REAL_NUMBER => real(token, real_width, None, token),
        SyntaxKind::STRING_LIT => string(token, '\'', false, None),
        SyntaxKind::WSTRING_LIT => string(token, '"', true, Some("WSTRING")),
        SyntaxKind::TYPED_LIT => typed(token),
        SyntaxKind::TIME_LIT => {
            let (prefix, body) = prefixed(token);
            let ty = canonical_time_prefix(&prefix);
            match parse_duration_ns(body) {
                Ok(ns) => Converted::ok(Literal::duration_ns(ns, Some(ty)).with_spelling(token)),
                Err(problem) => Converted::raw(token, Some(ty), Some(problem)),
            }
        }
        SyntaxKind::DATE_LIT | SyntaxKind::TOD_LIT | SyntaxKind::DT_LIT => {
            let (prefix, body) = prefixed(token);
            let ty = canonical_date_prefix(&prefix);
            Converted::ok(Literal::raw(body, Some(ty)).with_spelling(token))
        }
        _ => Converted::raw(token, None, Some("not a literal".to_owned())),
    }
}

/// Negates a converted numeric literal (folding of unary minus, so `-5` and `- 5` are the
/// same constant). `None` if the literal is not numeric.
pub fn negate(lit: &Literal) -> Option<Literal> {
    use lp_ir::LiteralValue as V;
    let value = match &lit.value {
        V::Int(i) => V::Int(i.checked_neg()?),
        V::Real32(b) => V::Real32(b ^ 0x8000_0000),
        V::Real64(b) => V::Real64(b ^ 0x8000_0000_0000_0000),
        V::Duration(ns) => V::Duration(ns.checked_neg()?),
        _ => return None,
    };
    Some(Literal {
        value,
        ty: lit.ty.clone(),
        spelling: lit.spelling.as_ref().map(|s| format!("-{s}")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_ir::LiteralValue as V;

    fn v(kind: SyntaxKind, text: &str) -> V {
        convert(kind, text, RealWidth::Double).literal.value
    }

    #[test]
    fn integers_drop_radix_and_separators() {
        assert_eq!(v(SyntaxKind::INT_NUMBER, "1_000"), V::Int(1000));
        assert_eq!(v(SyntaxKind::INT_NUMBER, "16#FF"), V::Int(255));
        assert_eq!(v(SyntaxKind::INT_NUMBER, "2#1010_1010"), V::Int(170));
        assert_eq!(v(SyntaxKind::INT_NUMBER, "8#17"), V::Int(15));
        assert_eq!(v(SyntaxKind::TYPED_LIT, "WORD#16#FF_FF"), V::Int(65535));
        assert_eq!(v(SyntaxKind::TYPED_LIT, "INT#-5"), V::Int(-5));
        assert_eq!(parse_int("16#"), None);
        assert_eq!(parse_int("3#1"), None);
        assert_eq!(parse_int("1__0"), None);
        assert_eq!(
            parse_int("999999999999999999999999999999999999999999"),
            None
        );
        let c = convert(SyntaxKind::INT_NUMBER, "16#GG", RealWidth::Double);
        assert!(c.problem.is_some());
        assert_eq!(c.literal.value, V::Raw("16#GG".into()));
    }

    #[test]
    fn reals_are_bit_patterns() {
        assert_eq!(
            v(SyntaxKind::REAL_NUMBER, "1.5"),
            v(SyntaxKind::REAL_NUMBER, "15.0E-1")
        );
        assert_eq!(
            v(SyntaxKind::REAL_NUMBER, "0.1"),
            V::Real64(0x3fb9_9999_9999_999a)
        );
        assert_eq!(
            convert(SyntaxKind::REAL_NUMBER, "0.1", RealWidth::Single)
                .literal
                .value,
            V::Real32(0x3dcc_cccd)
        );
        assert_eq!(v(SyntaxKind::TYPED_LIT, "REAL#0.5"), V::Real32(0x3f00_0000));
        assert_eq!(
            v(SyntaxKind::TYPED_LIT, "LREAL#-2.5"),
            V::Real64(0xc004_0000_0000_0000)
        );
    }

    #[test]
    fn durations_in_nanoseconds() {
        let ns = |t| v(SyntaxKind::TIME_LIT, t);
        assert_eq!(ns("T#500ms"), V::Duration(500_000_000));
        assert_eq!(ns("T#0.5s"), V::Duration(500_000_000));
        assert_eq!(ns("TIME#1s500ms"), ns("T#1.5S"));
        assert_eq!(ns("t#1h_30m"), V::Duration(5_400_000_000_000));
        assert_eq!(ns("T#-1.5s"), V::Duration(-1_500_000_000));
        assert_eq!(ns("LT#1h_2m_3s"), V::Duration(3_723_000_000_000));
        assert_eq!(ns("T#1d2h3m4s5ms6us7ns"), V::Duration(93_784_005_006_007));
        let raw = convert(SyntaxKind::TIME_LIT, "T#1.5ns", RealWidth::Double);
        assert!(raw.problem.is_some());
        let raw = convert(SyntaxKind::TIME_LIT, "T#5", RealWidth::Double);
        assert!(raw.problem.is_some());
        assert_eq!(
            convert(SyntaxKind::TIME_LIT, "S5T#2s", RealWidth::Double)
                .literal
                .ty
                .as_deref(),
            Some("S5TIME")
        );
    }

    #[test]
    fn strings_are_decoded() {
        assert_eq!(v(SyntaxKind::STRING_LIT, "'it$'s'"), V::Str("it's".into()));
        assert_eq!(
            v(SyntaxKind::STRING_LIT, "'a$$b$41$t'"),
            V::Str("a$bA\t".into())
        );
        assert_eq!(v(SyntaxKind::STRING_LIT, "'x$N'"), V::Raw("'x$N'".into()));
        assert_eq!(v(SyntaxKind::STRING_LIT, "'$E4'"), V::Raw("'$E4'".into()));
        assert_eq!(
            v(SyntaxKind::WSTRING_LIT, "\"hello\""),
            V::Str("hello".into())
        );
        assert_eq!(v(SyntaxKind::TYPED_LIT, "WSTRING#'x'"), V::Str("x".into()));
    }

    #[test]
    fn dates_stay_raw_with_canonical_type() {
        let c = convert(SyntaxKind::DATE_LIT, "D#2024-01-31", RealWidth::Double);
        assert_eq!(c.literal.value, V::Raw("2024-01-31".into()));
        assert_eq!(c.literal.ty.as_deref(), Some("DATE"));
        let d = convert(SyntaxKind::DATE_LIT, "DATE#2024-01-31", RealWidth::Double);
        assert_eq!(c.literal.value, d.literal.value);
        assert_eq!(c.literal.ty, d.literal.ty);
    }

    #[test]
    fn negation_folds() {
        let five = convert(SyntaxKind::INT_NUMBER, "5", RealWidth::Double).literal;
        assert_eq!(negate(&five).unwrap().value, V::Int(-5));
        let r = convert(SyntaxKind::REAL_NUMBER, "2.5", RealWidth::Double).literal;
        assert_eq!(negate(&r).unwrap().value, V::Real64(0xc004_0000_0000_0000));
        assert!(negate(&Literal::bool(true)).is_none());
    }
}
