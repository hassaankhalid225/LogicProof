//! The RLL neutral rung text (`IR_SPEC.md` §13.8): `rung := element* ';'`,
//! `element := MNEMONIC '(' args ')' | '[' seq (',' seq)* ']'`.
//!
//! Arguments are split at top-level commas only: parentheses (`CPT(D,(A+B)*C)`), brackets
//! (`Arr[1,2]`) and single-quoted strings nest. Arguments keep inner spaces
//! (`Equivalent - Active High`) and lose leading and trailing whitespace. Whitespace between
//! elements and around branch separators is ignored (`[XIC(A) ,XIC(B) ]`, research/08 §3).
//! The parser never panics and has a nesting and an element limit (`DESIGN_NOTES.md` L5-05).

/// One instruction of a rung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Instr {
    /// Mnemonic or AOI name as written.
    pub mnemonic: String,
    /// Arguments as written (trimmed); `?` and empty arguments are kept.
    pub args: Vec<String>,
    /// Character offset of the mnemonic in the rung text.
    pub at: u32,
}

/// A rung element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Elem {
    /// An instruction.
    Instr(Instr),
    /// A parallel branch: legs in order. A leg may be empty (a short).
    Branch(Vec<Vec<Elem>>),
}

/// A parsed rung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rung {
    /// Elements in series.
    pub elems: Vec<Elem>,
    /// `false` if the text did not end with `;` (accepted, reported).
    pub terminated: bool,
}

/// A parse error: message and character offset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RungError {
    pub message: String,
    pub at: u32,
}

/// Maximum branch nesting.
pub(crate) const MAX_DEPTH: usize = 64;
/// Maximum instructions plus branches in one rung.
pub(crate) const MAX_ELEMENTS: usize = 20_000;

struct P<'a> {
    chars: Vec<char>,
    pos: usize,
    count: usize,
    _text: &'a str,
}

fn u32_of(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

impl P<'_> {
    fn err(&self, message: impl Into<String>) -> RungError {
        RungError {
            message: message.into(),
            at: u32_of(self.pos),
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn ws(&mut self) {
        while self.peek().is_some_and(char::is_whitespace) {
            self.pos += 1;
        }
    }

    fn bump_count(&mut self) -> Result<(), RungError> {
        self.count += 1;
        if self.count > MAX_ELEMENTS {
            return Err(self.err(format!("more than {MAX_ELEMENTS} elements in one rung")));
        }
        Ok(())
    }

    /// Elements in series until `]`, `,` (inside a branch), `;` or the end.
    fn seq(&mut self, depth: usize) -> Result<Vec<Elem>, RungError> {
        let mut out = Vec::new();
        loop {
            self.ws();
            match self.peek() {
                None | Some(';' | ']' | ',') => return Ok(out),
                Some('[') => {
                    if depth >= MAX_DEPTH {
                        return Err(self.err(format!("branches nested deeper than {MAX_DEPTH}")));
                    }
                    self.bump_count()?;
                    self.pos += 1;
                    let mut legs = vec![self.seq(depth + 1)?];
                    loop {
                        self.ws();
                        match self.peek() {
                            Some(',') => {
                                self.pos += 1;
                                legs.push(self.seq(depth + 1)?);
                            }
                            Some(']') => {
                                self.pos += 1;
                                break;
                            }
                            _ => return Err(self.err("unterminated branch: expected ',' or ']'")),
                        }
                    }
                    out.push(Elem::Branch(legs));
                }
                Some(c) if c.is_ascii_alphanumeric() || c == '_' => {
                    self.bump_count()?;
                    out.push(Elem::Instr(self.instr()?));
                }
                Some(c) => return Err(self.err(format!("unexpected character {c:?}"))),
            }
        }
    }

    fn instr(&mut self) -> Result<Instr, RungError> {
        let at = u32_of(self.pos);
        let mut mnemonic = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_alphanumeric() || c == '_' {
                mnemonic.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        self.ws();
        if self.peek() != Some('(') {
            return Err(self.err(format!("expected '(' after {mnemonic}")));
        }
        self.pos += 1;
        let mut args = Vec::new();
        let mut cur = String::new();
        let mut paren = 0_usize;
        let mut bracket = 0_usize;
        loop {
            let Some(c) = self.peek() else {
                return Err(self.err(format!("unterminated operand list of {mnemonic}")));
            };
            self.pos += 1;
            match c {
                '\'' => {
                    cur.push(c);
                    loop {
                        let Some(d) = self.peek() else {
                            return Err(self.err("unterminated string literal"));
                        };
                        self.pos += 1;
                        cur.push(d);
                        if d == '\'' {
                            // `''` is an escaped quote only if followed by another quote.
                            if self.peek() == Some('\'') {
                                self.pos += 1;
                                cur.push('\'');
                                continue;
                            }
                            break;
                        }
                    }
                }
                '(' => {
                    paren += 1;
                    if paren > MAX_DEPTH {
                        return Err(self.err("operand parentheses nested too deeply"));
                    }
                    cur.push(c);
                }
                '[' => {
                    bracket += 1;
                    if bracket > MAX_DEPTH {
                        return Err(self.err("operand brackets nested too deeply"));
                    }
                    cur.push(c);
                }
                ']' => {
                    if bracket == 0 {
                        return Err(self.err("unbalanced ']' in an operand"));
                    }
                    bracket -= 1;
                    cur.push(c);
                }
                ')' if paren == 0 => {
                    if bracket != 0 {
                        return Err(self.err("unbalanced '[' in an operand"));
                    }
                    let a = cur.trim().to_owned();
                    // `NOP()`: no operand at all.
                    if !(args.is_empty() && a.is_empty()) {
                        args.push(a);
                    }
                    break;
                }
                ')' => {
                    paren -= 1;
                    cur.push(c);
                }
                ',' if paren == 0 && bracket == 0 => {
                    args.push(cur.trim().to_owned());
                    cur.clear();
                }
                c => cur.push(c),
            }
        }
        Ok(Instr { mnemonic, args, at })
    }
}

/// Parses one rung text.
pub(crate) fn parse(text: &str) -> Result<Rung, RungError> {
    let mut p = P {
        chars: text.chars().collect(),
        pos: 0,
        count: 0,
        _text: text,
    };
    let elems = p.seq(0)?;
    p.ws();
    let terminated = match p.peek() {
        Some(';') => {
            p.pos += 1;
            p.ws();
            if p.peek().is_some() {
                return Err(p.err("text after the end of the rung (';')"));
            }
            true
        }
        None => false,
        Some(']') => return Err(p.err("']' without a branch")),
        Some(',') => return Err(p.err("',' outside a branch")),
        Some(c) => return Err(p.err(format!("unexpected character {c:?}"))),
    };
    Ok(Rung { elems, terminated })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(elems: &[Elem]) -> String {
        let mut s = String::new();
        for e in elems {
            match e {
                Elem::Instr(i) => {
                    s.push_str(&i.mnemonic);
                    s.push('(');
                    s.push_str(&i.args.join("|"));
                    s.push(')');
                }
                Elem::Branch(legs) => {
                    s.push('[');
                    let l: Vec<String> = legs.iter().map(|l| names(l)).collect();
                    s.push_str(&l.join(","));
                    s.push(']');
                }
            }
        }
        s
    }

    #[test]
    fn series_and_branches() {
        let r = parse("XIC(A)[XIC(B) ,XIO(C) XIC(D) ]OTE(E);").unwrap();
        assert!(r.terminated);
        assert_eq!(names(&r.elems), "XIC(A)[XIC(B),XIO(C)XIC(D)]OTE(E)");
        let r = parse("[XIC(A) ,]OTE(B);").unwrap();
        assert_eq!(names(&r.elems), "[XIC(A),]OTE(B)");
        assert!(parse(";").unwrap().elems.is_empty());
    }

    #[test]
    fn operands_nest_and_keep_spaces() {
        let r = parse("CPT(D,(A+B)*Arr[1,2]) DCS(X,Equivalent - Active High,'a,b''c',?);").unwrap();
        assert_eq!(
            names(&r.elems),
            "CPT(D|(A+B)*Arr[1,2])DCS(X|Equivalent - Active High|'a,b''c'|?)"
        );
        let r = parse("NOP()AFI()TON(T1,,);").unwrap();
        assert_eq!(names(&r.elems), "NOP()AFI()TON(T1||)");
    }

    #[test]
    fn errors_are_reported_not_panicked() {
        for bad in [
            "XIC(A", "[XIC(A)", "XIC(A)]", "XIC A", "XIC(A]);", "XIC(A);X", "XIC(')", ",",
            "XIC(A))",
        ] {
            assert!(parse(bad).is_err(), "{bad}");
        }
        assert!(!parse("XIC(A)").unwrap().terminated);
        let deep = format!("{}XIC(A){};", "[".repeat(100), "]".repeat(100));
        assert!(parse(&deep).is_err());
    }
}
