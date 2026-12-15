//! Direct addresses (`%I0.0`, `%QW4`, `%MD100`, `%DB1.DBX0.0`, `%IW256:P`) and slice access
//! (`.%X3`, `.%B0`).
//!
//! The absolute-address encoding is `UNVERIFIED` (`IR_SPEC.md` §5): `bit_offset` is
//! `byte * 8 + bit`, the width is 1/8/16/32/64 bits for `X`/`B`/`W`/`D`/`L`. A peripheral
//! suffix `:P` keeps the area (it addresses the same channel, bypassing the process image) and
//! is flagged by the caller. Anything not matching these forms is not decoded.

/// A decoded direct address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectAddress {
    /// Area: `I`, `Q`, `M`, `L`, ... or `DB<n>`.
    pub area: String,
    /// Bit offset (`byte * 8 + bit`).
    pub bit_offset: u64,
    /// Width in bits.
    pub bit_width: u32,
    /// `:P` peripheral access.
    pub peripheral: bool,
}

fn width(size: char) -> Option<u32> {
    Some(match size {
        'X' => 1,
        'B' => 8,
        'W' => 16,
        'D' => 32,
        'L' => 64,
        _ => return None,
    })
}

/// Memory areas accepted without a size letter only when a bit number follows (`%I0.0`).
/// `E`/`A` are the German mnemonics for inputs/outputs; they are kept as written.
const AREAS: [&str; 6] = ["I", "Q", "M", "L", "E", "A"];

fn byte_bit(numbers: &str, bit: bool) -> Option<u64> {
    if bit {
        let (byte, bit) = numbers.split_once('.')?;
        let byte: u64 = byte.parse().ok()?;
        let bit: u64 = bit.parse().ok()?;
        if bit > 7 {
            return None;
        }
        byte.checked_mul(8)?.checked_add(bit)
    } else {
        if numbers.contains('.') {
            return None;
        }
        numbers.parse::<u64>().ok()?.checked_mul(8)
    }
}

/// Decodes a direct-address token. `None` if the form is not one listed above.
pub fn parse(token: &str) -> Option<DirectAddress> {
    let body = token.strip_prefix('%')?;
    let (body, peripheral) = match body.len().checked_sub(2) {
        Some(n) if body[n..].eq_ignore_ascii_case(":P") => (&body[..n], true),
        _ => (body, false),
    };
    let upper = body.to_ascii_uppercase();
    if let Some(rest) = upper.strip_prefix("DB") {
        // %DB<n>.DB<size><byte>[.<bit>]
        let (db, member) = rest.split_once('.')?;
        if db.is_empty() || !db.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let member = member.strip_prefix("DB")?;
        let size = member.chars().next()?;
        let bits = width(size)?;
        let offset = byte_bit(&member[1..], size == 'X')?;
        return Some(DirectAddress {
            area: format!("DB{}", db.trim_start_matches('0').max("0")),
            bit_offset: offset,
            bit_width: bits,
            peripheral,
        });
    }
    let letters_end = upper
        .find(|c: char| !c.is_ascii_alphabetic())
        .unwrap_or(upper.len());
    let (letters, numbers) = upper.split_at(letters_end);
    if numbers.is_empty() {
        return None;
    }
    let (area, bits, bit_form) = if AREAS.contains(&letters) {
        // No size letter: only the bit form `%I0.0` is decoded.
        (letters, 1, true)
    } else {
        let mut chars = letters.chars();
        let size = chars.next_back()?;
        let area = chars.as_str();
        if !AREAS.contains(&area) {
            return None;
        }
        (area, width(size)?, size == 'X')
    };
    Some(DirectAddress {
        area: area.to_owned(),
        bit_offset: byte_bit(numbers, bit_form)?,
        bit_width: bits,
        peripheral,
    })
}

/// A slice access after a dot (`%X3`, `%B0`, `%W1`, `%D0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Slice {
    /// One bit: precise (`Sel::Bit`).
    Bit(u32),
    /// A byte, word or double word of a larger value: no selector exists for it in LPIR v1.
    Part,
}

/// Decodes a slice-access token.
pub fn parse_slice(token: &str) -> Option<Slice> {
    let body = token.strip_prefix('%')?;
    let mut chars = body.chars();
    let size = chars.next()?.to_ascii_uppercase();
    let n: u32 = chars.as_str().parse().ok()?;
    match size {
        'X' => Some(Slice::Bit(n)),
        'B' | 'W' | 'D' => Some(Slice::Part),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(t: &str) -> Option<(String, u64, u32, bool)> {
        parse(t).map(|d| (d.area, d.bit_offset, d.bit_width, d.peripheral))
    }

    #[test]
    fn decodes_common_forms() {
        assert_eq!(a("%I0.0"), Some(("I".into(), 0, 1, false)));
        assert_eq!(a("%Q0.1"), Some(("Q".into(), 1, 1, false)));
        assert_eq!(a("%IX1.7"), Some(("I".into(), 15, 1, false)));
        assert_eq!(a("%IB2"), Some(("I".into(), 16, 8, false)));
        assert_eq!(a("%MW10"), Some(("M".into(), 80, 16, false)));
        assert_eq!(a("%MD100"), Some(("M".into(), 800, 32, false)));
        assert_eq!(a("%iw256:p"), Some(("I".into(), 2048, 16, true)));
        assert_eq!(a("%DB1.DBX0.0"), Some(("DB1".into(), 0, 1, false)));
        assert_eq!(a("%DB10.DBW4"), Some(("DB10".into(), 32, 16, false)));
    }

    #[test]
    fn rejects_unknown_forms() {
        for t in [
            "%I0", "%M10", "%I0.8", "%Z1", "%IX1", "%DB1", "%IW1.2", "%I", "%IX1.2.3",
        ] {
            assert_eq!(parse(t), None, "{t}");
        }
    }

    #[test]
    fn slices() {
        assert_eq!(parse_slice("%X3"), Some(Slice::Bit(3)));
        assert_eq!(parse_slice("%x0"), Some(Slice::Bit(0)));
        assert_eq!(parse_slice("%B0"), Some(Slice::Part));
        assert_eq!(parse_slice("%Q1"), None);
    }
}
