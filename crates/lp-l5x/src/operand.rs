//! Instruction operands of the neutral rung text: tag references, literals, `?` and
//! expressions (`DESIGN_NOTES.md` L5-06).
//!
//! A tag reference is `Name` (`Local:1:I` module tags included), followed by members
//! (`.Name`), bits (`.0`) and indices (`[i]`, `[i,j]`, `[i+1]`). An operand that is neither a
//! literal nor a tag reference is an expression (`CPT`/`CMP`): only the tag references inside
//! it are extracted, as reads.

use lp_ir::Literal;

/// An index expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Index {
    /// A constant integer.
    Const(i64),
    /// A tag reference.
    Path(TagPath),
    /// Anything else: the tag references it reads (possibly none).
    Expr(Vec<TagPath>),
}

/// A path segment after the root name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Seg {
    /// `.Member` or `.3` (bit number).
    Field(String),
    /// `[i, j]`.
    Index(Vec<Index>),
}

/// A tag reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TagPath {
    /// Root name as written (`Local:1:I`, `Timer1`).
    pub root: String,
    /// Segments.
    pub segs: Vec<Seg>,
}

impl TagPath {
    /// `true` if any segment is an index.
    pub fn has_index(&self) -> bool {
        self.segs.iter().any(|s| matches!(s, Seg::Index(_)))
    }

    /// The text form (indices rebuilt; for keys and messages).
    pub fn text(&self) -> String {
        let mut s = self.root.clone();
        for seg in &self.segs {
            match seg {
                Seg::Field(f) => {
                    s.push('.');
                    s.push_str(f);
                }
                Seg::Index(ix) => {
                    s.push('[');
                    let parts: Vec<String> = ix
                        .iter()
                        .map(|i| match i {
                            Index::Const(c) => c.to_string(),
                            Index::Path(p) => p.text(),
                            Index::Expr(_) => "?".to_owned(),
                        })
                        .collect();
                    s.push_str(&parts.join(","));
                    s.push(']');
                }
            }
        }
        s
    }
}

/// A parsed operand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Operand {
    /// `?` or an empty argument: not supplied.
    Unspecified,
    /// A literal.
    Literal(Literal),
    /// A tag reference.
    Path(TagPath),
    /// An expression: the tag references it reads.
    Expr(Vec<TagPath>),
}

/// Maximum recursion of index expressions.
const MAX_NEST: u32 = 16;

fn is_name_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// Parses an integer literal: decimal with optional sign, or `2#`/`8#`/`16#` with `_`.
pub(crate) fn int_literal(text: &str) -> Option<i128> {
    let t = text.trim();
    let (neg, body) = match t.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, t.strip_prefix('+').unwrap_or(t)),
    };
    let v = if let Some((base, digits)) = body.split_once('#') {
        let radix = match base {
            "2" => 2,
            "8" => 8,
            "16" => 16,
            "10" => 10,
            _ => return None,
        };
        let d: String = digits.chars().filter(|c| *c != '_').collect();
        if d.is_empty() || !d.chars().all(|c| c.is_digit(radix)) {
            return None;
        }
        i128::from_str_radix(&d, radix).ok()?
    } else {
        if body.is_empty() || !body.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        body.parse::<i128>().ok()?
    };
    Some(if neg { -v } else { v })
}

fn real_literal(text: &str) -> Option<Literal> {
    let t = text.trim();
    let body = t.strip_prefix(['-', '+']).unwrap_or(t);
    let mut seen_digit = false;
    let mut seen_point_or_exp = false;
    let mut chars = body.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '0'..='9' => seen_digit = true,
            '.' => seen_point_or_exp = true,
            'e' | 'E' => {
                seen_point_or_exp = true;
                if let Some('+' | '-') = chars.peek() {
                    chars.next();
                }
            }
            _ => return None,
        }
    }
    if !seen_digit || !seen_point_or_exp {
        return None;
    }
    Some(
        Literal::real32_from_decimal(t, Some("REAL"))
            .unwrap_or_else(|_| Literal::raw(t.to_owned(), Some("REAL"))),
    )
}

/// A literal, if `text` is one (numbers, `1.#INF`-like specials, single-quoted strings).
pub(crate) fn literal(text: &str) -> Option<Literal> {
    let t = text.trim();
    if let Some(v) = int_literal(t) {
        return Some(Literal::int(v, None));
    }
    if let Some(l) = real_literal(t) {
        return Some(l);
    }
    if t.len() >= 2 && t.starts_with('\'') && t.ends_with('\'') {
        let inner = &t[1..t.len() - 1];
        return Some(Literal::string(inner.replace("''", "'"), None));
    }
    // `1.#INF`, `-1.#QNAN` and similar special float spellings: kept as written.
    let body = t.strip_prefix(['-', '+']).unwrap_or(t);
    if body.starts_with(|c: char| c.is_ascii_digit()) && body.contains('#') {
        return Some(Literal::raw(t.to_owned(), None));
    }
    None
}

struct Cur<'a> {
    s: &'a [char],
    pos: usize,
}

impl Cur<'_> {
    fn peek(&self) -> Option<char> {
        self.s.get(self.pos).copied()
    }

    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    /// A tag path starting at the cursor (which is at a name start). `None` if malformed.
    fn path(&mut self, depth: u32) -> Option<TagPath> {
        let mut root = String::new();
        loop {
            while let Some(c) = self.peek() {
                if is_name_char(c) {
                    root.push(c);
                    self.pos += 1;
                } else {
                    break;
                }
            }
            // Module tags: `Local:1:I`, `Drive:SO` (a `:` followed by a name character).
            if self.peek() == Some(':')
                && self.s.get(self.pos + 1).is_some_and(|c| is_name_char(*c))
            {
                root.push(':');
                self.pos += 1;
                continue;
            }
            break;
        }
        if root.is_empty() {
            return None;
        }
        let mut segs = Vec::new();
        loop {
            match self.peek() {
                Some('.') => {
                    self.pos += 1;
                    let mut f = String::new();
                    while let Some(c) = self.peek() {
                        if is_name_char(c) {
                            f.push(c);
                            self.pos += 1;
                        } else {
                            break;
                        }
                    }
                    if f.is_empty() {
                        return None;
                    }
                    segs.push(Seg::Field(f));
                }
                Some('[') => {
                    self.pos += 1;
                    let start = self.pos;
                    let mut d = 1_u32;
                    while let Some(c) = self.peek() {
                        match c {
                            '[' => d += 1,
                            ']' => {
                                d -= 1;
                                if d == 0 {
                                    break;
                                }
                            }
                            _ => {}
                        }
                        self.pos += 1;
                    }
                    if self.peek() != Some(']') {
                        return None;
                    }
                    let inner: String = self.s[start..self.pos].iter().collect();
                    self.pos += 1;
                    let mut ix = Vec::new();
                    for part in split_top(&inner) {
                        ix.push(index(&part, depth + 1));
                    }
                    segs.push(Seg::Index(ix));
                }
                _ => break,
            }
        }
        Some(TagPath { root, segs })
    }
}

/// Splits at commas outside brackets and parentheses.
fn split_top(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut d = 0_i32;
    for c in s.chars() {
        match c {
            '[' | '(' => {
                d += 1;
                cur.push(c);
            }
            ']' | ')' => {
                d -= 1;
                cur.push(c);
            }
            ',' if d == 0 => out.push(std::mem::take(&mut cur)),
            c => cur.push(c),
        }
    }
    out.push(cur);
    out
}

fn index(text: &str, depth: u32) -> Index {
    let t = text.trim();
    if let Some(v) = int_literal(t).and_then(|v| i64::try_from(v).ok()) {
        return Index::Const(v);
    }
    if depth > MAX_NEST {
        return Index::Expr(Vec::new());
    }
    match parse_nested(t, depth) {
        Operand::Path(p) => Index::Path(p),
        Operand::Expr(ps) => Index::Expr(ps),
        Operand::Literal(_) | Operand::Unspecified => Index::Expr(Vec::new()),
    }
}

/// Operators and function names of `CPT`/`CMP` expressions, which are not tag references
/// (general knowledge of Logix expressions, UNVERIFIED; an operator misread as a tag only
/// adds an unresolved, widened read).
const EXPR_WORDS: &[&str] = &["AND", "OR", "XOR", "NOT", "MOD"];

fn parse_nested(text: &str, depth: u32) -> Operand {
    let t = text.trim();
    if t.is_empty() || t == "?" {
        return Operand::Unspecified;
    }
    if let Some(l) = literal(t) {
        return Operand::Literal(l);
    }
    let chars: Vec<char> = t.chars().collect();
    if chars.first().is_some_and(|c| is_name_start(*c)) {
        let mut c = Cur { s: &chars, pos: 0 };
        if let Some(p) = c.path(depth)
            && c.pos == chars.len()
        {
            return Operand::Path(p);
        }
    }
    Operand::Expr(expr_paths(&chars, depth))
}

/// Tag references inside an expression.
fn expr_paths(chars: &[char], depth: u32) -> Vec<TagPath> {
    let mut out = Vec::new();
    let mut c = Cur { s: chars, pos: 0 };
    while let Some(ch) = c.peek() {
        if ch == '\'' {
            c.pos += 1;
            while let Some(d) = c.peek() {
                c.pos += 1;
                if d == '\'' {
                    break;
                }
            }
        } else if ch.is_ascii_digit() {
            // A number (possibly `16#FF`, `1.5e3`): skip it whole.
            while c
                .peek()
                .is_some_and(|d| d.is_ascii_alphanumeric() || d == '#' || d == '.' || d == '_')
            {
                c.pos += 1;
            }
        } else if is_name_start(ch) {
            let start = c.pos;
            match c.path(depth) {
                Some(p) => {
                    let save = c.pos;
                    c.ws();
                    let call = c.peek() == Some('(');
                    c.pos = save;
                    let word = p.segs.is_empty()
                        && EXPR_WORDS.iter().any(|w| w.eq_ignore_ascii_case(&p.root));
                    if !call && !word {
                        out.push(p);
                    }
                }
                None => c.pos = start + 1,
            }
        } else {
            c.pos += 1;
        }
    }
    out
}

/// Parses one operand.
pub(crate) fn parse(text: &str) -> Operand {
    parse_nested(text, 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(t: &str) -> TagPath {
        match parse(t) {
            Operand::Path(p) => p,
            o => panic!("{t}: {o:?}"),
        }
    }

    #[test]
    fn tag_paths() {
        let p = path("Local:1:I.Pt00Data");
        assert_eq!(p.root, "Local:1:I");
        assert_eq!(p.segs, vec![Seg::Field("Pt00Data".to_owned())]);
        let p = path("Std_ToSafety[0].5");
        assert_eq!(
            p.segs,
            vec![
                Seg::Index(vec![Index::Const(0)]),
                Seg::Field("5".to_owned())
            ]
        );
        let p = path("A[i,2].B[j+1]");
        assert_eq!(p.text(), "A[i,2].B[?]");
        assert!(
            matches!(&p.segs[2], Seg::Index(v) if matches!(&v[0], Index::Expr(x) if x.len() == 1))
        );
        assert!(p.has_index());
        assert_eq!(path("Robot_Drive:SO.SafeTorqueOff").root, "Robot_Drive:SO");
    }

    #[test]
    fn literals_and_unspecified() {
        assert_eq!(parse("?"), Operand::Unspecified);
        assert_eq!(parse(""), Operand::Unspecified);
        assert_eq!(parse("-12"), Operand::Literal(Literal::int(-12, None)));
        assert_eq!(
            parse("16#FF_FF"),
            Operand::Literal(Literal::int(65535, None))
        );
        assert_eq!(parse("2#1010"), Operand::Literal(Literal::int(10, None)));
        assert!(matches!(parse("1.5"), Operand::Literal(_)));
        assert!(matches!(parse("1.0e-3"), Operand::Literal(_)));
        assert!(matches!(parse("1.#INF"), Operand::Literal(_)));
        assert!(matches!(parse("'a,b'"), Operand::Literal(_)));
    }

    #[test]
    fn expressions_yield_their_tags() {
        let Operand::Expr(ps) = parse("(A + B.C[2]) * ABS(D) MOD 16#10 AND NOT E") else {
            panic!()
        };
        let names: Vec<String> = ps.iter().map(TagPath::text).collect();
        assert_eq!(names, vec!["A", "B.C[2]", "D", "E"]);
        let Operand::Expr(ps) = parse("Equivalent - Active High") else {
            panic!()
        };
        assert_eq!(ps.len(), 3);
    }
}
