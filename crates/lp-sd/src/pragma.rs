//! SD pragma blocks `{ Name := "value"; ... }` (research/08 §2): block header, member, network
//! and instruction pragmas.

use lp_st::SyntaxKind;

use crate::error::SdError;
use crate::tokens::{Toks, unquote};

/// One `name := value` entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Name as written.
    pub name: String,
    /// Value with one level of quotes removed; several value tokens are joined by spaces.
    pub value: String,
    /// Byte range of the entry.
    pub start: usize,
    pub end: usize,
}

/// A parsed pragma block.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pragma {
    pub entries: Vec<Entry>,
    /// Byte range of the whole block, braces included.
    pub start: usize,
    pub end: usize,
}

impl Pragma {
    /// The value of the last entry called `name` (ASCII case-insensitive).
    #[cfg(test)]
    pub fn get(&self, name: &str) -> Option<&str> {
        self.entries
            .iter()
            .rev()
            .find(|e| e.name.eq_ignore_ascii_case(name))
            .map(|e| e.value.as_str())
    }
}

/// Words that end an unterminated pragma: structure keywords never appear inside one.
fn is_stop(t: &Toks<'_>, i: usize) -> bool {
    matches!(
        t.kind(i),
        SyntaxKind::EOF
            | SyntaxKind::LBRACE
            | SyntaxKind::END_FUNCTION_BLOCK_KW
            | SyntaxKind::END_FUNCTION_KW
            | SyntaxKind::END_ORGANIZATION_BLOCK_KW
            | SyntaxKind::END_DATA_BLOCK_KW
            | SyntaxKind::END_TYPE_KW
            | SyntaxKind::END_VAR_KW
    ) || ["NETWORK", "END_NETWORK", "RUNG", "END_RUNG"]
        .iter()
        .any(|w| t.is_word(i, w))
}

/// Parses the pragma block that starts with `{` at token `i`. Returns the block and the index
/// after `}`. On error, the index of the token where parsing stopped is in the error.
pub(crate) fn parse(
    t: &Toks<'_>,
    i: usize,
    max_entries: usize,
) -> Result<(Pragma, usize), SdError> {
    let start = t.start(i);
    let mut p = i + 1;
    let mut entries = Vec::new();
    loop {
        match t.kind(p) {
            SyntaxKind::RBRACE => {
                return Ok((
                    Pragma {
                        entries,
                        start,
                        end: t.end(p),
                    },
                    p + 1,
                ));
            }
            SyntaxKind::SEMICOLON => {
                p += 1;
                continue;
            }
            _ => {}
        }
        if is_stop(t, p) {
            return Err(SdError::new(
                "sd.pragma-unterminated",
                "pragma block has no closing '}'",
                start,
                t.start(p),
            ));
        }
        if entries.len() >= max_entries {
            return Err(SdError::new(
                "sd.limit",
                format!("pragma block has more than {max_entries} entries"),
                start,
                t.end(p),
            ));
        }
        if !(t.is_wordlike(p) && t.kind(p + 1) == SyntaxKind::ASSIGN) {
            return Err(SdError::new(
                "sd.pragma-syntax",
                format!(
                    "expected 'name := value' in pragma, found '{}'",
                    t.text_of(p)
                ),
                t.start(p),
                t.end(p),
            ));
        }
        let name = t.text_of(p).to_owned();
        let e_start = t.start(p);
        let mut q = p + 2;
        let v_start = q;
        while !matches!(t.kind(q), SyntaxKind::SEMICOLON | SyntaxKind::RBRACE) && !is_stop(t, q) {
            q += 1;
        }
        let value = if q == v_start + 1 {
            unquote(t.text_of(v_start))
        } else {
            t.normalised(v_start, q)
        };
        entries.push(Entry {
            name,
            value,
            start: e_start,
            end: t.end(q.saturating_sub(1).max(p + 1)),
        });
        p = q;
    }
}

/// Parses an `S7_Templates` value such as `time_type := Time` or
/// `[SrcType := Real, DestType := Int]` into name/value pairs. `None` if the value has another
/// shape (it is then kept raw).
pub(crate) fn templates(value: &str) -> Option<Vec<(String, String)>> {
    let inner = value.trim();
    let inner = match inner.strip_prefix('[') {
        Some(rest) => rest.strip_suffix(']')?,
        None => inner,
    };
    let mut out = Vec::new();
    for part in inner.split(',') {
        let (k, v) = part.split_once(":=")?;
        let (k, v) = (k.trim(), v.trim());
        let wordlike = |s: &str| {
            !s.is_empty()
                && s.chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
        };
        if !wordlike(k) || !wordlike(v) {
            return None;
        }
        out.push((k.to_owned(), v.to_owned()));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_st::Limits;

    #[test]
    fn header_pragma() {
        let t = Toks::lex(
            "{\n S7_Optimized := \"TRUE\";\n S7_Version := \"0.1\"\n} FUNCTION_BLOCK",
            &Limits::default(),
        );
        let (p, next) = parse(&t, 0, 10).expect("valid");
        assert_eq!(p.get("s7_optimized"), Some("TRUE"));
        assert_eq!(p.get("S7_Version"), Some("0.1"));
        assert_eq!(t.kind(next), SyntaxKind::FUNCTION_BLOCK_KW);
    }

    #[test]
    fn unterminated_pragma_stops_at_structure_word() {
        let t = Toks::lex("{ S7_Language := \"LAD\" NETWORK", &Limits::default());
        let e = parse(&t, 0, 10).expect_err("unterminated");
        assert_eq!(e.code, "sd.pragma-unterminated");
    }

    #[test]
    fn entry_limit() {
        let t = Toks::lex("{ a := 1; b := 2; c := 3 }", &Limits::default());
        assert_eq!(parse(&t, 0, 2).expect_err("limit").code, "sd.limit");
    }

    #[test]
    fn template_values() {
        assert_eq!(
            templates("time_type := Time"),
            Some(vec![("time_type".to_owned(), "Time".to_owned())])
        );
        assert_eq!(
            templates("[SrcType := Real, DestType := Int]").map(|v| v.len()),
            Some(2)
        );
        assert_eq!(templates("weird"), None);
    }
}
