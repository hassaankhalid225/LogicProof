//! RFC 8785 serialisation of [`Value`].

use std::fmt::Write as _;

use crate::error::CanonError;
use crate::value::Value;

/// Serialises a value to canonical JSON bytes (UTF-8, no BOM, no trailing newline).
pub fn to_canonical_bytes(value: &Value) -> Vec<u8> {
    to_canonical_string(value).into_bytes()
}

/// Serialises a value to a canonical JSON string.
pub fn to_canonical_string(value: &Value) -> String {
    let mut out = String::new();
    write_value(&mut out, value);
    out
}

/// Checks that `bytes` are exactly the canonical serialisation of the JSON they contain.
///
/// Used by verifiers before trusting a hashed document: it rejects whitespace, unsorted or
/// duplicate member names, non-canonical escapes and number forms, floats and invalid UTF-8.
///
/// # Errors
/// [`CanonError::InvalidJson`] if the bytes are not JSON, or the conversion errors of
/// [`Value::from_json`]. A well-formed but non-canonical document returns `Ok(false)`.
pub fn is_canonical(bytes: &[u8]) -> Result<bool, CanonError> {
    let json: serde_json::Value =
        serde_json::from_slice(bytes).map_err(|e| CanonError::InvalidJson(e.to_string()))?;
    let value = Value::from_json(&json)?;
    Ok(to_canonical_bytes(&value) == bytes)
}

fn write_value(out: &mut String, value: &Value) {
    match value {
        Value::Null => out.push_str("null"),
        Value::Bool(true) => out.push_str("true"),
        Value::Bool(false) => out.push_str("false"),
        // Integers within ±(2^53−1) print identically in Rust and ECMAScript.
        Value::Int(i) => {
            let _ = write!(out, "{}", i.get());
        }
        Value::String(s) => write_string(out, s),
        Value::Array(items) => {
            out.push('[');
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_value(out, item);
            }
            out.push(']');
        }
        Value::Object(object) => {
            out.push('{');
            for (i, (name, item)) in object.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                write_string(out, name);
                out.push(':');
                write_value(out, item);
            }
            out.push('}');
        }
    }
}

/// RFC 8785 §3.2.2.2 string serialisation.
fn write_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{8}' => out.push_str("\\b"),
            '\t' => out.push_str("\\t"),
            '\n' => out.push_str("\\n"),
            '\u{C}' => out.push_str("\\f"),
            '\r' => out.push_str("\\r"),
            c if u32::from(c) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::{Int, Object};

    fn canon(json: &str) -> String {
        let parsed: serde_json::Value = serde_json::from_str(json).unwrap();
        to_canonical_string(&Value::from_json(&parsed).unwrap())
    }

    #[test]
    fn literals_and_integers() {
        assert_eq!(
            canon("[null, true, false, 0, -1, 9007199254740991]"),
            "[null,true,false,0,-1,9007199254740991]"
        );
        assert_eq!(
            to_canonical_string(&Value::Int(Int::new(Int::MIN).unwrap())),
            "-9007199254740991"
        );
    }

    #[test]
    fn whitespace_is_removed_and_nested_objects_are_sorted() {
        assert_eq!(
            canon(r#"{ "b" : [ 1 , { "z":1, "a":2 } ], "a" : {} }"#),
            r#"{"a":{},"b":[1,{"a":2,"z":1}]}"#
        );
    }

    #[test]
    fn array_order_is_kept() {
        assert_eq!(canon("[3,1,2]"), "[3,1,2]");
    }

    #[test]
    fn string_escapes_follow_ecmascript() {
        let s: String = (0_u8..0x20)
            .map(char::from)
            .chain("\"\\/\u{7f}\u{2028}é😀".chars())
            .collect();
        let got = to_canonical_string(&Value::String(s));
        let want = concat!(
            "\"\\u0000\\u0001\\u0002\\u0003\\u0004\\u0005\\u0006\\u0007\\b\\t\\n\\u000b\\f\\r",
            "\\u000e\\u000f\\u0010\\u0011\\u0012\\u0013\\u0014\\u0015\\u0016\\u0017\\u0018",
            "\\u0019\\u001a\\u001b\\u001c\\u001d\\u001e\\u001f\\\"\\\\/\u{7f}\u{2028}é😀\""
        );
        assert_eq!(got, want);
    }

    /// RFC 8785 §3.2.3: sorting test data and expected order.
    #[test]
    fn rfc8785_sorting_example() {
        // JSON escapes exactly as printed in RFC 8785 (UTF-16 surrogate pair for the emoji).
        let input = r#"{
            "\u20ac": "Euro Sign",
            "\r": "Carriage Return",
            "\ufb33": "Hebrew Letter Dalet With Dagesh",
            "1": "One",
            "\ud83d\ude00": "Emoji: Grinning Face",
            "\u0080": "Control",
            "\u00f6": "Latin Small Letter O With Diaeresis"
        }"#;
        let parsed: serde_json::Value = serde_json::from_str(input).unwrap();
        let Value::Object(object) = Value::from_json(&parsed).unwrap() else {
            unreachable!()
        };
        let order: Vec<Value> = object.iter().map(|(_, v)| v.clone()).collect();
        let want: Vec<Value> = [
            "Carriage Return",
            "One",
            "Control",
            "Latin Small Letter O With Diaeresis",
            "Euro Sign",
            "Emoji: Grinning Face",
            "Hebrew Letter Dalet With Dagesh",
        ]
        .into_iter()
        .map(Value::from)
        .collect();
        assert_eq!(order, want);
    }

    /// RFC 8785 §3.2.3/§3.2.4 sample without its "numbers" member (we allow no floats):
    /// the expected bytes are the RFC's bytes for the "literals" and "string" members.
    #[test]
    fn rfc8785_sample_strings_and_literals() {
        let input = r#"{
            "string": "\u20ac$\u000F\u000aA'\u0042\u0022\u005c\\\"\/",
            "literals": [null, true, false]
        }"#;
        let want: &[u8] = &[
            0x7b, 0x22, 0x6c, 0x69, 0x74, 0x65, 0x72, 0x61, 0x6c, 0x73, 0x22, 0x3a, 0x5b, 0x6e,
            0x75, 0x6c, 0x6c, 0x2c, 0x74, 0x72, 0x75, 0x65, 0x2c, 0x66, 0x61, 0x6c, 0x73, 0x65,
            0x5d, 0x2c, 0x22, 0x73, 0x74, 0x72, 0x69, 0x6e, 0x67, 0x22, 0x3a, 0x22, 0xe2, 0x82,
            0xac, 0x24, 0x5c, 0x75, 0x30, 0x30, 0x30, 0x66, 0x5c, 0x6e, 0x41, 0x27, 0x42, 0x5c,
            0x22, 0x5c, 0x5c, 0x5c, 0x5c, 0x5c, 0x22, 0x2f, 0x22, 0x7d,
        ];
        assert_eq!(canon(input).as_bytes(), want);
    }

    /// The full RFC 8785 sample contains floats, which LogicProof rejects by design.
    #[test]
    fn rfc8785_sample_with_numbers_is_rejected() {
        let input =
            r#"{"numbers": [333333333.33333329, 1E30, 4.50, 2e-3, 0.000000000000000000000000001]}"#;
        let parsed: serde_json::Value = serde_json::from_str(input).unwrap();
        assert!(matches!(
            Value::from_json(&parsed),
            Err(CanonError::FloatNotAllowed(_))
        ));
    }

    #[test]
    fn is_canonical_detects_non_canonical_input() {
        assert_eq!(is_canonical(br#"{"a":1,"b":[true]}"#), Ok(true));
        assert_eq!(is_canonical(br#"{"b":1,"a":1}"#), Ok(false));
        assert_eq!(is_canonical(br#"{"a": 1}"#), Ok(false));
        assert_eq!(is_canonical(br#"{"a":1,"a":1}"#), Ok(false));
        assert_eq!(is_canonical(br#"["\u0041"]"#), Ok(false));
        assert!(matches!(
            is_canonical(b"[1E2]"),
            Err(CanonError::FloatNotAllowed(_))
        ));
        assert!(matches!(
            is_canonical(b"{"),
            Err(CanonError::InvalidJson(_))
        ));
        assert!(matches!(
            is_canonical(b"[1.5]"),
            Err(CanonError::FloatNotAllowed(_))
        ));
    }

    #[test]
    fn object_built_in_any_order_serialises_identically() {
        let a: Object = [("x", 1), ("a", 2), ("m", 3)].into_iter().collect();
        let b: Object = [("m", 3), ("x", 1), ("a", 2)].into_iter().collect();
        assert_eq!(to_canonical_bytes(&a.into()), to_canonical_bytes(&b.into()));
    }
}
