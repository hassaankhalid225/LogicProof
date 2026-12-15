//! Reference resolution and character checks. No entity resolver exists beyond the five
//! predefined XML entities and numeric character references.

use crate::error::{XmlError, echo};

/// Longest reference body we accept between `&` and `;`. The longest legal one is a padded
/// numeric reference; 16 characters leave room for leading zeros without allowing abuse.
const MAX_REFERENCE_LEN: usize = 16;

/// XML 1.0 `Char` production (W3C XML 1.0, §2.2).
pub(crate) fn is_xml_char(c: char) -> bool {
    matches!(c,
        '\u{9}' | '\u{A}' | '\u{D}'
        | '\u{20}'..='\u{D7FF}'
        | '\u{E000}'..='\u{FFFD}'
        | '\u{10000}'..='\u{10FFFF}')
}

/// Checks that every character of `text` is allowed in XML.
pub(crate) fn check_chars(text: &str, offset: u64) -> Result<(), XmlError> {
    match text.chars().find(|&c| !is_xml_char(c)) {
        Some(c) => Err(XmlError::InvalidChar {
            offset,
            code: u32::from(c),
        }),
        None => Ok(()),
    }
}

/// Resolves the body of a reference (`lt`, `#65`, `#x41`, ...) to a character.
pub(crate) fn resolve_reference(body: &str, offset: u64) -> Result<char, XmlError> {
    match body {
        "lt" => Ok('<'),
        "gt" => Ok('>'),
        "amp" => Ok('&'),
        "apos" => Ok('\''),
        "quot" => Ok('"'),
        _ => match body.strip_prefix('#') {
            Some(number) => resolve_char_ref(number).ok_or_else(|| XmlError::InvalidCharRef {
                offset,
                reference: echo(body),
            }),
            None => Err(XmlError::EntityNotAllowed {
                offset,
                name: echo(body),
            }),
        },
    }
}

/// Parses `65` or `x41` (XML allows only a lowercase `x`) into an allowed XML character.
fn resolve_char_ref(number: &str) -> Option<char> {
    let (digits, radix) = match number.strip_prefix('x') {
        Some(hex) => (hex, 16),
        None => (number, 10),
    };
    if digits.is_empty()
        || digits.len() > MAX_REFERENCE_LEN
        || !digits.chars().all(|c| c.is_digit(radix))
    {
        return None;
    }
    let code = u32::from_str_radix(digits, radix).ok()?;
    char::from_u32(code).filter(|&c| is_xml_char(c))
}

/// Normalises a raw attribute value (XML 1.0 §3.3.3): resolves references, turns literal
/// tab/CR/LF into spaces (CRLF becomes one space) and rejects `<` and non-XML characters.
pub(crate) fn normalize_attribute_value(raw: &str, offset: u64) -> Result<String, XmlError> {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(c) = rest.chars().next() {
        rest = &rest[c.len_utf8()..];
        match c {
            '&' => {
                let end = rest
                    .find(';')
                    .filter(|&end| end <= MAX_REFERENCE_LEN + 1)
                    .ok_or_else(|| XmlError::Malformed {
                        offset,
                        message: "unterminated or overlong reference in attribute value".into(),
                    })?;
                out.push(resolve_reference(&rest[..end], offset)?);
                rest = &rest[end + 1..];
            }
            '<' => {
                return Err(XmlError::Malformed {
                    offset,
                    message: "'<' is not allowed in an attribute value".into(),
                });
            }
            '\r' => {
                rest = rest.strip_prefix('\n').unwrap_or(rest);
                out.push(' ');
            }
            '\t' | '\n' => out.push(' '),
            c if !is_xml_char(c) => {
                return Err(XmlError::InvalidChar {
                    offset,
                    code: u32::from(c),
                });
            }
            c => out.push(c),
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn predefined_entities_resolve() {
        for (body, c) in [
            ("lt", '<'),
            ("gt", '>'),
            ("amp", '&'),
            ("apos", '\''),
            ("quot", '"'),
        ] {
            assert_eq!(resolve_reference(body, 0), Ok(c));
        }
    }

    #[test]
    fn character_references_resolve() {
        assert_eq!(resolve_reference("#65", 0), Ok('A'));
        assert_eq!(resolve_reference("#x42", 0), Ok('B'));
        assert_eq!(resolve_reference("#x1F600", 0), Ok('\u{1F600}'));
        assert_eq!(resolve_reference("#0000065", 0), Ok('A'));
    }

    #[test]
    fn illegal_character_references_are_rejected() {
        for body in [
            "#0", "#x0", "#xD800", "#x110000", "#xFFFE", "#X41", "#", "#x", "#-1", "#1a",
        ] {
            assert!(
                matches!(
                    resolve_reference(body, 7),
                    Err(XmlError::InvalidCharRef { offset: 7, .. })
                ),
                "{body} must be rejected"
            );
        }
    }

    #[test]
    fn other_entities_are_rejected() {
        for body in ["xxe", "nbsp", "lol9", "LT", "%pe"] {
            assert!(matches!(
                resolve_reference(body, 0),
                Err(XmlError::EntityNotAllowed { .. })
            ));
        }
    }

    #[test]
    fn attribute_values_are_normalised() {
        assert_eq!(
            normalize_attribute_value("a\tb\r\nc\nd\re", 0).unwrap(),
            "a b c d e"
        );
        assert_eq!(
            normalize_attribute_value("&lt;&#x41;&#10;", 0).unwrap(),
            "<A\n"
        );
        assert!(normalize_attribute_value("a<b", 0).is_err());
        assert!(normalize_attribute_value("&amp", 0).is_err());
        assert!(normalize_attribute_value("\u{1}", 0).is_err());
    }
}
