//! Literals in canonical form (`IR_SPEC.md` IR-30). No floating-point value is ever stored:
//! REAL/LREAL literals are kept as IEEE 754 bit patterns.

use crate::error::IrError;

/// The decoded value of a literal (IR-30).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LiteralValue {
    /// `TRUE`/`FALSE` (also `1`/`0` on BOOL, L5X `HIGH`/`LOW`).
    Bool(bool),
    /// Any integer or bit-string value (`SINT` … `ULINT`, `BYTE` … `LWORD`). Serialised as a
    /// decimal string; the radix of the source is presentation.
    Int(i128),
    /// A binary32 (`REAL`) bit pattern.
    Real32(u32),
    /// A binary64 (`LREAL`) bit pattern.
    Real64(u64),
    /// A `TIME`/`LTIME` duration in nanoseconds. `T#500ms` and `T#0.5s` are equal.
    Duration(i128),
    /// A decoded string or character value. Quoting and escapes are presentation.
    Str(String),
    /// A literal that the producer could not decode (e.g. a `DATE` form not yet supported).
    /// Its source text is then semantic, so any change of the text is reported (IR-31).
    Raw(String),
}

/// A literal: decoded value, declared or inferred type, and the source spelling.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Literal {
    /// The decoded value (semantic).
    pub value: LiteralValue,
    /// The type as written (`DInt`, `REAL`, `T#` → `TIME` ...), if any (semantic).
    pub ty: Option<String>,
    /// The source spelling, e.g. `16#FF` (presentation, IR-32).
    pub spelling: Option<String>,
}

impl Literal {
    fn new(value: LiteralValue, ty: Option<&str>) -> Self {
        Self {
            value,
            ty: ty.map(str::to_owned),
            spelling: None,
        }
    }

    /// A Boolean literal of type `BOOL`.
    pub fn bool(value: bool) -> Self {
        Self::new(LiteralValue::Bool(value), Some("BOOL"))
    }

    /// An integer or bit-string literal.
    pub fn int(value: i128, ty: Option<&str>) -> Self {
        Self::new(LiteralValue::Int(value), ty)
    }

    /// A `REAL` literal from its binary32 bit pattern.
    pub fn real32_bits(bits: u32, ty: Option<&str>) -> Self {
        Self::new(LiteralValue::Real32(bits), ty)
    }

    /// An `LREAL` literal from its binary64 bit pattern.
    pub fn real64_bits(bits: u64, ty: Option<&str>) -> Self {
        Self::new(LiteralValue::Real64(bits), ty)
    }

    /// A `REAL` literal from decimal text, correctly rounded (round half to even) to binary32.
    /// See [`decimal_to_f32_bits`].
    ///
    /// # Errors
    /// [`IrError::InvalidReal`] if the text is not a decimal number or overflows binary32.
    pub fn real32_from_decimal(text: &str, ty: Option<&str>) -> Result<Self, IrError> {
        Ok(Self::real32_bits(decimal_to_f32_bits(text)?, ty).with_spelling(text))
    }

    /// An `LREAL` literal from decimal text, correctly rounded to binary64.
    ///
    /// # Errors
    /// [`IrError::InvalidReal`] if the text is not a decimal number or overflows binary64.
    pub fn real64_from_decimal(text: &str, ty: Option<&str>) -> Result<Self, IrError> {
        Ok(Self::real64_bits(decimal_to_f64_bits(text)?, ty).with_spelling(text))
    }

    /// A duration literal in nanoseconds (`TIME`, `LTIME`).
    pub fn duration_ns(ns: i128, ty: Option<&str>) -> Self {
        Self::new(LiteralValue::Duration(ns), ty)
    }

    /// A decoded string or character literal.
    pub fn string(value: impl Into<String>, ty: Option<&str>) -> Self {
        Self::new(LiteralValue::Str(value.into()), ty)
    }

    /// A literal that could not be decoded; its text is kept as the semantic value.
    pub fn raw(text: impl Into<String>, ty: Option<&str>) -> Self {
        Self::new(LiteralValue::Raw(text.into()), ty)
    }

    /// Sets the source spelling (presentation).
    #[must_use]
    pub fn with_spelling(mut self, spelling: impl Into<String>) -> Self {
        self.spelling = Some(spelling.into());
        self
    }
}

/// Checks the decimal grammar accepted for REAL literals and returns the text without
/// underscores: `[+-]? digits ( '.' digits )? ( [eE] [+-]? digits )?`, where `digits` may
/// contain single `_` separators between digits (IEC 61131-3 style).
fn clean_decimal(text: &str, ty: &'static str) -> Result<String, IrError> {
    let err = |reason| IrError::InvalidReal {
        text: text.to_owned(),
        ty,
        reason,
    };
    let bytes = text.as_bytes();
    let mut i = 0;
    let mut out = String::with_capacity(text.len());
    let digits = |i: &mut usize, out: &mut String| -> Result<(), IrError> {
        let start = *i;
        let mut last_was_digit = false;
        while *i < bytes.len() {
            match bytes[*i] {
                b'0'..=b'9' => {
                    out.push(char::from(bytes[*i]));
                    last_was_digit = true;
                }
                b'_' if last_was_digit => last_was_digit = false,
                _ => break,
            }
            *i += 1;
        }
        if *i == start || !last_was_digit {
            return Err(err("expected digits"));
        }
        Ok(())
    };
    if matches!(bytes.first(), Some(b'+' | b'-')) {
        out.push(char::from(bytes[0]));
        i += 1;
    }
    digits(&mut i, &mut out)?;
    if bytes.get(i) == Some(&b'.') {
        out.push('.');
        i += 1;
        digits(&mut i, &mut out)?;
    }
    if matches!(bytes.get(i), Some(b'e' | b'E')) {
        out.push('e');
        i += 1;
        if matches!(bytes.get(i), Some(b'+' | b'-')) {
            out.push(char::from(bytes[i]));
            i += 1;
        }
        digits(&mut i, &mut out)?;
    }
    if i != bytes.len() {
        return Err(err("unexpected character"));
    }
    Ok(out)
}

/// Converts decimal text to the binary32 bit pattern of the correctly rounded value (IR-30).
///
/// Uses the standard library's decimal parser, which rounds to nearest, ties to even
/// (`DESIGN_NOTES.md` D-18). The sign of zero is kept (`-0.0` → `0x80000000`). A value that
/// rounds to infinity is rejected as out of range, never clamped.
///
/// # Errors
/// [`IrError::InvalidReal`] for text outside the grammar or an overflow.
pub fn decimal_to_f32_bits(text: &str) -> Result<u32, IrError> {
    let clean = clean_decimal(text, "REAL")?;
    let value: f32 = clean.parse().map_err(|_| IrError::InvalidReal {
        text: text.to_owned(),
        ty: "REAL",
        reason: "not a decimal number",
    })?;
    if value.is_finite() {
        Ok(value.to_bits())
    } else {
        Err(IrError::InvalidReal {
            text: text.to_owned(),
            ty: "REAL",
            reason: "out of range",
        })
    }
}

/// Converts decimal text to the binary64 bit pattern of the correctly rounded value (IR-30).
///
/// # Errors
/// [`IrError::InvalidReal`] for text outside the grammar or an overflow.
pub fn decimal_to_f64_bits(text: &str) -> Result<u64, IrError> {
    let clean = clean_decimal(text, "LREAL")?;
    let value: f64 = clean.parse().map_err(|_| IrError::InvalidReal {
        text: text.to_owned(),
        ty: "LREAL",
        reason: "not a decimal number",
    })?;
    if value.is_finite() {
        Ok(value.to_bits())
    } else {
        Err(IrError::InvalidReal {
            text: text.to_owned(),
            ty: "LREAL",
            reason: "out of range",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Expected bit patterns computed independently with Python (`struct`, `fractions` for the
    /// exact ties; see `tests/golden/compute_golden.py`).
    #[test]
    fn real32_known_answers() {
        let cases = [
            ("0.5", 0x3f00_0000),
            ("1.0", 0x3f80_0000),
            ("0.1", 0x3dcc_cccd),
            ("-0.0", 0x8000_0000),
            ("0.0", 0x0000_0000),
            ("1_000.0", 0x447a_0000),
            ("1.5E2", 0x4316_0000),
            ("3.4028235e38", 0x7f7f_ffff),
            // 1 + 2^-24: exactly halfway between 1.0 and 1 + 2^-23; ties to even → 1.0.
            ("1.000000059604644775390625", 0x3f80_0000),
            // 1 + 3·2^-24: halfway between 1 + 2^-23 (odd) and 1 + 2^-22 (even) → even.
            ("1.000000178813934326171875", 0x3f80_0002),
            // Smallest subnormal.
            ("1.401298464324817e-45", 0x0000_0001),
        ];
        for (text, bits) in cases {
            assert_eq!(decimal_to_f32_bits(text), Ok(bits), "{text}");
        }
    }

    #[test]
    fn real64_known_answers() {
        assert_eq!(decimal_to_f64_bits("0.1"), Ok(0x3fb9_9999_9999_999a));
        assert_eq!(decimal_to_f64_bits("-2.5"), Ok(0xc004_0000_0000_0000));
        assert_eq!(decimal_to_f64_bits("1e308"), Ok(0x7fe1_ccf3_85eb_c8a0));
    }

    #[test]
    fn real_rejections() {
        for text in [
            "", "1.", ".5", "1e", "1__0.0", "_1.0", "1_.0", "inf", "NaN", "1.0f", "0x10", "1,0",
            "+", "1.0e+",
        ] {
            assert!(decimal_to_f32_bits(text).is_err(), "{text:?} accepted");
        }
        assert!(matches!(
            decimal_to_f32_bits("3.5e38"),
            Err(IrError::InvalidReal {
                reason: "out of range",
                ..
            })
        ));
        assert!(decimal_to_f64_bits("1e309").is_err());
    }

    #[test]
    fn literal_constructors_keep_spelling_separate() {
        let a = Literal::real32_from_decimal("0.50", Some("REAL")).unwrap();
        let b = Literal::real32_from_decimal("5.0e-1", Some("REAL")).unwrap();
        assert_eq!(a.value, b.value);
        assert_ne!(a.spelling, b.spelling);
        let i = Literal::int(255, Some("Byte")).with_spelling("16#FF");
        assert_eq!(i.value, LiteralValue::Int(255));
    }
}
