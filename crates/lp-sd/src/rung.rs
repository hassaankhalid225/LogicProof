//! Parser for the content of an SD graphical network: `RUNG … END_RUNG [wire#wN]`, rung start
//! values, `wire#` junctions, instruction and call elements with pin bindings, and instruction
//! pragmas (research/08 §2, Excerpt C; `IR_SPEC.md` §13.7).
//!
//! The grammar is the one *observed* in public SD samples; it is not taken from an SD
//! specification (UNVERIFIED, `DESIGN_NOTES.md` SD-03). Anything else is an error with a stable
//! code, never skipped:
//!
//! ```text
//! network  := { rung | element | pragma }
//! rung     := RUNG [start] { 'wire#' name | pragma | element } END_RUNG ['wire#' name]
//! start    := 'wire#' name | value                 // a value not followed by '('
//! element  := [NOT] head '(' [arg {',' arg}] ')' [NOT]   // trailing NOT on the same line
//! head     := word | access                        // `Contact`, `#inst.TON`, `"FC"`
//! arg      := word ':=' [value] | word '=>' [value] | value
//! value    := NOT value | 'wire#' name | access | literal
//! access   := ('#' word | quoted | word | address) { '.' (word | quoted | slice) | '[' value {',' value} ']' }
//! ```

use lp_st::SyntaxKind;

use crate::error::SdError;
use crate::limits::SdLimits;
use crate::pragma::{self, Pragma};
use crate::tokens::{Toks, unquote};

/// Root of an access path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PathRoot {
    /// `#name`.
    Local(String),
    /// `"name"`.
    Global(String),
    /// `name` (unquoted, no `#`).
    Plain(String),
    /// `%I0.0`.
    Address(String),
}

/// A selector after the root.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Seg {
    /// `.name` or `."name"`.
    Field { name: String, quoted: bool },
    /// `.%X3`.
    Slice(String),
    /// `[i, j]`.
    Index(Vec<Value>),
}

/// An operand access.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Access {
    pub root: PathRoot,
    pub segs: Vec<Seg>,
    pub start: usize,
    pub end: usize,
}

/// A literal token, possibly negated (`-5`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Lit {
    pub kind: SyntaxKind,
    pub text: String,
    pub negative: bool,
    pub start: usize,
    pub end: usize,
}

/// An operand value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Value {
    Not(Box<Value>),
    Wire {
        name: String,
        start: usize,
        end: usize,
    },
    Access(Access),
    Lit(Lit),
}

/// Element head: an instruction name or an access (instance instruction, block call).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Head {
    Instr(String),
    Path(Access),
}

/// A pin binding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Arg {
    /// `pin := value` (input or in/out); `None` = empty actual ("not supplied").
    In { pin: String, value: Option<Value> },
    /// `pin => target`; `None` = empty target ("not supplied").
    Out { pin: String, value: Option<Value> },
    /// A positional argument (`Contact( #x )`).
    Pos(Value),
}

/// An instruction or call.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    pub head: Head,
    pub neg_in: bool,
    pub neg_out: bool,
    pub pragmas: Vec<Pragma>,
    pub args: Vec<Arg>,
    pub start: usize,
    pub end: usize,
}

/// How a rung starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Start {
    None,
    Wire {
        name: String,
        start: usize,
        end: usize,
    },
    Value(Value),
}

/// An item inside a rung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum RungItem {
    Junction {
        name: String,
        start: usize,
        end: usize,
    },
    Element(Element),
    /// A pragma that no element follows (kept, reported).
    Pragma(Pragma),
}

/// A rung.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rung {
    pub start: Start,
    pub items: Vec<RungItem>,
    pub end_wire: Option<(String, usize, usize)>,
    pub span: (usize, usize),
}

/// A network-level item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NetItem {
    Rung(Rung),
    Element(Element),
    Pragma(Pragma),
}

/// Parsed content of one graphical network.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct NetAst {
    pub items: Vec<NetItem>,
}

struct P<'a, 't> {
    t: &'a Toks<'t>,
    pos: usize,
    end: usize,
    limits: SdLimits,
    count: usize,
}

const LITERALS: [SyntaxKind; 11] = [
    SyntaxKind::INT_NUMBER,
    SyntaxKind::REAL_NUMBER,
    SyntaxKind::STRING_LIT,
    SyntaxKind::WSTRING_LIT,
    SyntaxKind::TYPED_LIT,
    SyntaxKind::TIME_LIT,
    SyntaxKind::DATE_LIT,
    SyntaxKind::TOD_LIT,
    SyntaxKind::DT_LIT,
    SyntaxKind::TRUE_KW,
    SyntaxKind::FALSE_KW,
];

/// Parses tokens `from..to` (the content between `NETWORK` and `END_NETWORK`).
pub(crate) fn parse_network(
    t: &Toks<'_>,
    from: usize,
    to: usize,
    limits: SdLimits,
) -> Result<NetAst, SdError> {
    let mut p = P {
        t,
        pos: from,
        end: to.min(t.len()),
        limits,
        count: 0,
    };
    p.network()
}

impl P<'_, '_> {
    fn kind(&self, i: usize) -> SyntaxKind {
        if i >= self.end {
            SyntaxKind::EOF
        } else {
            self.t.kind(i)
        }
    }

    fn at_word(&self, i: usize, w: &str) -> bool {
        i < self.end && self.t.is_word(i, w)
    }

    fn at_wire(&self, i: usize) -> bool {
        i + 2 < self.end && self.t.is_wire(i)
    }

    fn err(&self, code: &'static str, msg: impl Into<String>) -> SdError {
        let at = self.pos.min(self.end);
        SdError::new(code, msg, self.t.start(at), self.t.end(at))
    }

    fn found(&self) -> String {
        if self.pos >= self.end {
            "end of network".to_owned()
        } else {
            format!("'{}'", self.t.text_of(self.pos))
        }
    }

    fn bump_count(&mut self) -> Result<(), SdError> {
        self.count += 1;
        if self.count > self.limits.max_network_elements() {
            return Err(self.err(
                "sd.limit",
                format!(
                    "network has more than {} rungs, elements and operands",
                    self.limits.max_network_elements()
                ),
            ));
        }
        Ok(())
    }

    fn expect(&mut self, kind: SyntaxKind, what: &str) -> Result<usize, SdError> {
        if self.kind(self.pos) == kind {
            self.pos += 1;
            Ok(self.pos - 1)
        } else {
            Err(self.err(
                "sd.rung-syntax",
                format!("expected {what}, found {}", self.found()),
            ))
        }
    }

    fn network(&mut self) -> Result<NetAst, SdError> {
        let mut ast = NetAst::default();
        let mut pending: Vec<Pragma> = Vec::new();
        while self.pos < self.end {
            if self.at_word(self.pos, "RUNG") {
                ast.items.extend(pending.drain(..).map(NetItem::Pragma));
                let r = self.rung()?;
                ast.items.push(NetItem::Rung(r));
            } else if self.kind(self.pos) == SyntaxKind::LBRACE {
                pending.push(self.pragma()?);
            } else if self.at_word(self.pos, "END_RUNG") || self.at_wire(self.pos) {
                return Err(self.err("sd.rung-syntax", format!("{} outside a rung", self.found())));
            } else {
                let e = self.element(std::mem::take(&mut pending))?;
                ast.items.push(NetItem::Element(e));
            }
        }
        ast.items.extend(pending.into_iter().map(NetItem::Pragma));
        Ok(ast)
    }

    fn pragma(&mut self) -> Result<Pragma, SdError> {
        let (p, next) = pragma::parse(self.t, self.pos, self.limits.max_pragma_entries())?;
        if next > self.end {
            return Err(self.err("sd.pragma-unterminated", "pragma runs past the network end"));
        }
        self.pos = next;
        self.bump_count()?;
        Ok(p)
    }

    fn wire(&mut self) -> Result<(String, usize, usize), SdError> {
        let start = self.t.start(self.pos);
        let name = self.t.text_of(self.pos + 2).to_owned();
        let end = self.t.end(self.pos + 2);
        self.pos += 3;
        self.bump_count()?;
        Ok((name, start, end))
    }

    fn rung(&mut self) -> Result<Rung, SdError> {
        let rung_start = self.t.start(self.pos);
        self.pos += 1;
        self.bump_count()?;
        let start = if self.at_wire(self.pos) {
            let (name, s, e) = self.wire()?;
            Start::Wire {
                name,
                start: s,
                end: e,
            }
        } else if self.can_start_value() && !self.at_word(self.pos, "END_RUNG") {
            let save = (self.pos, self.count);
            match self.value(0) {
                Ok(v) if self.kind(self.pos) != SyntaxKind::LPAREN => Start::Value(v),
                _ => {
                    (self.pos, self.count) = save;
                    Start::None
                }
            }
        } else {
            Start::None
        };
        let mut items = Vec::new();
        let mut pending: Vec<Pragma> = Vec::new();
        loop {
            if self.at_word(self.pos, "END_RUNG") {
                break;
            }
            if self.pos >= self.end || self.at_word(self.pos, "RUNG") {
                return Err(SdError::new(
                    "sd.rung-unterminated",
                    "RUNG has no END_RUNG",
                    rung_start,
                    self.t.start(self.pos.min(self.end)),
                ));
            }
            if self.kind(self.pos) == SyntaxKind::LBRACE {
                pending.push(self.pragma()?);
            } else if self.at_wire(self.pos) {
                items.extend(pending.drain(..).map(RungItem::Pragma));
                let (name, s, e) = self.wire()?;
                items.push(RungItem::Junction {
                    name,
                    start: s,
                    end: e,
                });
            } else {
                let e = self.element(std::mem::take(&mut pending))?;
                items.push(RungItem::Element(e));
            }
        }
        items.extend(pending.into_iter().map(RungItem::Pragma));
        let mut rung_end = self.t.end(self.pos);
        self.pos += 1;
        let end_wire = if self.at_wire(self.pos) {
            let w = self.wire()?;
            rung_end = w.2;
            Some(w)
        } else {
            None
        };
        Ok(Rung {
            start,
            items,
            end_wire,
            span: (rung_start, rung_end),
        })
    }

    fn can_start_value(&self) -> bool {
        let k = self.kind(self.pos);
        matches!(
            k,
            SyntaxKind::NOT_KW
                | SyntaxKind::HASH
                | SyntaxKind::QUOTED_IDENT
                | SyntaxKind::IDENT
                | SyntaxKind::DIRECT_ADDRESS
                | SyntaxKind::MINUS
        ) || LITERALS.contains(&k)
    }

    fn element(&mut self, pragmas: Vec<Pragma>) -> Result<Element, SdError> {
        let start = self.t.start(self.pos);
        self.bump_count()?;
        let mut neg_in = false;
        if self.kind(self.pos) == SyntaxKind::NOT_KW
            && self.kind(self.pos + 1) != SyntaxKind::LPAREN
        {
            neg_in = true;
            self.pos += 1;
        }
        let k = self.kind(self.pos);
        let head = if self.t.is_wordlike(self.pos)
            && self.pos < self.end
            && self.kind(self.pos + 1) == SyntaxKind::LPAREN
        {
            self.pos += 1;
            Head::Instr(self.t.text_of(self.pos - 1).to_owned())
        } else if matches!(
            k,
            SyntaxKind::HASH | SyntaxKind::QUOTED_IDENT | SyntaxKind::IDENT
        ) {
            Head::Path(self.access(0)?)
        } else {
            return Err(self.err(
                "sd.rung-syntax",
                format!(
                    "expected an instruction, a call or 'wire#', found {}",
                    self.found()
                ),
            ));
        };
        let args = self.args()?;
        let mut end = self.t.end(self.pos.saturating_sub(1));
        let mut neg_out = false;
        if self.kind(self.pos) == SyntaxKind::NOT_KW
            && self.kind(self.pos + 1) != SyntaxKind::LPAREN
            && self.t.same_line(self.pos - 1, self.pos)
        {
            neg_out = true;
            end = self.t.end(self.pos);
            self.pos += 1;
        }
        Ok(Element {
            head,
            neg_in,
            neg_out,
            pragmas,
            args,
            start,
            end,
        })
    }

    fn args(&mut self) -> Result<Vec<Arg>, SdError> {
        self.expect(SyntaxKind::LPAREN, "'('")?;
        let mut args = Vec::new();
        if self.kind(self.pos) == SyntaxKind::RPAREN {
            self.pos += 1;
            return Ok(args);
        }
        let mut pins: Vec<String> = Vec::new();
        loop {
            if args.len() >= self.limits.max_args() {
                return Err(self.err(
                    "sd.limit",
                    format!("more than {} arguments", self.limits.max_args()),
                ));
            }
            self.bump_count()?;
            let named = self.t.is_wordlike(self.pos)
                && self.pos < self.end
                && matches!(
                    self.kind(self.pos + 1),
                    SyntaxKind::ASSIGN | SyntaxKind::ARROW
                );
            let arg = if named {
                let pin = self.t.text_of(self.pos).to_owned();
                if pins.iter().any(|p| p == &pin) {
                    return Err(self.err("sd.duplicate-pin", format!("pin '{pin}' is bound twice")));
                }
                pins.push(pin.clone());
                let out = self.kind(self.pos + 1) == SyntaxKind::ARROW;
                self.pos += 2;
                let value = if matches!(self.kind(self.pos), SyntaxKind::COMMA | SyntaxKind::RPAREN)
                {
                    None
                } else {
                    Some(self.value(0)?)
                };
                if out {
                    Arg::Out { pin, value }
                } else {
                    Arg::In { pin, value }
                }
            } else if matches!(self.kind(self.pos), SyntaxKind::COMMA | SyntaxKind::RPAREN) {
                return Err(self.err("sd.rung-syntax", "empty positional argument"));
            } else {
                Arg::Pos(self.value(0)?)
            };
            args.push(arg);
            match self.kind(self.pos) {
                SyntaxKind::COMMA => self.pos += 1,
                SyntaxKind::RPAREN => {
                    self.pos += 1;
                    return Ok(args);
                }
                _ => {
                    return Err(self.err(
                        "sd.rung-syntax",
                        format!("expected ',' or ')', found {}", self.found()),
                    ));
                }
            }
        }
    }

    fn value(&mut self, depth: usize) -> Result<Value, SdError> {
        if depth >= self.limits.max_depth() {
            return Err(self.err(
                "sd.limit",
                format!("operand nesting deeper than {}", self.limits.max_depth()),
            ));
        }
        let k = self.kind(self.pos);
        if k == SyntaxKind::NOT_KW {
            self.pos += 1;
            return Ok(Value::Not(Box::new(self.value(depth + 1)?)));
        }
        if self.at_wire(self.pos) {
            let (name, start, end) = self.wire()?;
            return Ok(Value::Wire { name, start, end });
        }
        if LITERALS.contains(&k) || k == SyntaxKind::MINUS {
            return self.literal().map(Value::Lit);
        }
        if matches!(
            k,
            SyntaxKind::HASH
                | SyntaxKind::QUOTED_IDENT
                | SyntaxKind::IDENT
                | SyntaxKind::DIRECT_ADDRESS
        ) {
            return self.access(depth).map(Value::Access);
        }
        Err(self.err(
            "sd.rung-syntax",
            format!("expected an operand, found {}", self.found()),
        ))
    }

    fn literal(&mut self) -> Result<Lit, SdError> {
        let start = self.t.start(self.pos);
        let negative = self.kind(self.pos) == SyntaxKind::MINUS;
        if negative {
            self.pos += 1;
        }
        let k = self.kind(self.pos);
        if !LITERALS.contains(&k)
            || (negative
                && !matches!(
                    k,
                    SyntaxKind::INT_NUMBER
                        | SyntaxKind::REAL_NUMBER
                        | SyntaxKind::TYPED_LIT
                        | SyntaxKind::TIME_LIT
                ))
        {
            return Err(self.err(
                "sd.rung-syntax",
                format!("expected a literal, found {}", self.found()),
            ));
        }
        self.pos += 1;
        self.bump_count()?;
        Ok(Lit {
            kind: k,
            text: self.t.text_of(self.pos - 1).to_owned(),
            negative,
            start,
            end: self.t.end(self.pos - 1),
        })
    }

    #[allow(clippy::too_many_lines)] // one arm per selector form
    fn access(&mut self, depth: usize) -> Result<Access, SdError> {
        let start = self.t.start(self.pos);
        self.bump_count()?;
        let root = match self.kind(self.pos) {
            SyntaxKind::HASH
                if self.t.is_wordlike(self.pos + 1)
                    && self.pos + 1 < self.end
                    && self.t.end(self.pos) == self.t.start(self.pos + 1) =>
            {
                self.pos += 2;
                PathRoot::Local(self.t.text_of(self.pos - 1).to_owned())
            }
            SyntaxKind::HASH
                if self.kind(self.pos + 1) == SyntaxKind::QUOTED_IDENT
                    && self.t.end(self.pos) == self.t.start(self.pos + 1) =>
            {
                self.pos += 2;
                PathRoot::Local(unquote(self.t.text_of(self.pos - 1)))
            }
            SyntaxKind::QUOTED_IDENT => {
                self.pos += 1;
                PathRoot::Global(unquote(self.t.text_of(self.pos - 1)))
            }
            SyntaxKind::IDENT => {
                self.pos += 1;
                PathRoot::Plain(self.t.text_of(self.pos - 1).to_owned())
            }
            SyntaxKind::DIRECT_ADDRESS => {
                self.pos += 1;
                PathRoot::Address(self.t.text_of(self.pos - 1).to_owned())
            }
            _ => {
                return Err(self.err(
                    "sd.rung-syntax",
                    format!("expected an operand, found {}", self.found()),
                ));
            }
        };
        let mut segs = Vec::new();
        loop {
            match self.kind(self.pos) {
                SyntaxKind::DOT => {
                    self.pos += 1;
                    let k = self.kind(self.pos);
                    let seg = if k == SyntaxKind::QUOTED_IDENT {
                        Seg::Field {
                            name: unquote(self.t.text_of(self.pos)),
                            quoted: true,
                        }
                    } else if k == SyntaxKind::DIRECT_ADDRESS {
                        Seg::Slice(self.t.text_of(self.pos).to_owned())
                    } else if self.t.is_wordlike(self.pos) && self.pos < self.end {
                        Seg::Field {
                            name: self.t.text_of(self.pos).to_owned(),
                            quoted: false,
                        }
                    } else {
                        return Err(self.err(
                            "sd.rung-syntax",
                            format!("expected a member name after '.', found {}", self.found()),
                        ));
                    };
                    self.pos += 1;
                    segs.push(seg);
                }
                SyntaxKind::LBRACKET => {
                    if depth + 1 >= self.limits.max_depth() {
                        return Err(self.err(
                            "sd.limit",
                            format!("operand nesting deeper than {}", self.limits.max_depth()),
                        ));
                    }
                    self.pos += 1;
                    let mut idx = Vec::new();
                    loop {
                        let v = self.value(depth + 1)?;
                        if matches!(v, Value::Not(_) | Value::Wire { .. }) {
                            return Err(self.err(
                                "sd.rung-syntax",
                                "an array index must be a literal or an operand",
                            ));
                        }
                        idx.push(v);
                        match self.kind(self.pos) {
                            SyntaxKind::COMMA => self.pos += 1,
                            SyntaxKind::RBRACKET => {
                                self.pos += 1;
                                break;
                            }
                            _ => {
                                return Err(self.err(
                                    "sd.rung-syntax",
                                    format!("expected ',' or ']', found {}", self.found()),
                                ));
                            }
                        }
                    }
                    segs.push(Seg::Index(idx));
                }
                _ => break,
            }
        }
        Ok(Access {
            root,
            segs,
            start,
            end: self.t.end(self.pos.saturating_sub(1)),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_st::Limits;

    fn parse(text: &str) -> Result<NetAst, SdError> {
        let t = Toks::lex(text, &Limits::default());
        parse_network(&t, 0, t.len(), SdLimits::default())
    }

    #[test]
    fn lad_rung_with_junction() {
        let ast = parse(
            "RUNG wire#powerrail Contact( #a ) wire#w1 I_Contact( #b ) Not() Coil( #c ) END_RUNG\n\
             RUNG wire#w1 P_Contact( operand := #a, bit := #m ) Coil( #d ) END_RUNG",
        )
        .expect("valid");
        assert_eq!(ast.items.len(), 2);
        let NetItem::Rung(r) = &ast.items[0] else {
            panic!()
        };
        assert!(matches!(&r.start, Start::Wire { name, .. } if name == "powerrail"));
        assert_eq!(r.items.len(), 5);
        assert!(matches!(&r.items[3], RungItem::Element(e) if e.head == Head::Instr("Not".into())));
    }

    #[test]
    fn fbd_start_value_negations_and_end_wire() {
        let ast = parse(
            "RUNG #t\n A( in2 := NOT #x ) NOT\n Coil( #y )\nEND_RUNG\n\
             RUNG\n P_Contact( operand := #a, bit := #b )\nEND_RUNG wire#w2\n\
             RUNG #t\n { S7_Templates := \"time_type := Time\" }\n NOT #i.TP( pt := #c, et => )\nEND_RUNG",
        )
        .expect("valid");
        let NetItem::Rung(r0) = &ast.items[0] else {
            panic!()
        };
        assert!(matches!(r0.start, Start::Value(_)));
        let RungItem::Element(a) = &r0.items[0] else {
            panic!()
        };
        assert!(a.neg_out && !a.neg_in);
        assert!(matches!(
            &a.args[0],
            Arg::In {
                value: Some(Value::Not(_)),
                ..
            }
        ));
        let NetItem::Rung(r1) = &ast.items[1] else {
            panic!()
        };
        assert!(matches!(r1.start, Start::None));
        assert_eq!(r1.end_wire.as_ref().map(|w| w.0.as_str()), Some("w2"));
        let NetItem::Rung(r2) = &ast.items[2] else {
            panic!()
        };
        let RungItem::Element(tp) = &r2.items[0] else {
            panic!()
        };
        assert!(tp.neg_in);
        assert_eq!(tp.pragmas.len(), 1);
        assert!(matches!(&tp.args[1], Arg::Out { value: None, .. }));
    }

    #[test]
    fn not_on_its_own_line_negates_the_next_element() {
        let ast = parse("RUNG\n NOT Coil( #x )\nEND_RUNG").expect("valid");
        let NetItem::Rung(r) = &ast.items[0] else {
            panic!()
        };
        let RungItem::Element(c) = &r.items[0] else {
            panic!()
        };
        assert!(c.neg_in);
    }

    #[test]
    fn calls_paths_and_literals() {
        let ast = parse(
            "RUNG wire#powerrail \"FC\"( a := 1, b := -2.5, c := T#1s, d := \"DB\".x[1, #i].\"M\".%X3 ) END_RUNG\n\
             Label( M1 )",
        )
        .expect("valid");
        assert!(
            matches!(&ast.items[1], NetItem::Element(e) if e.head == Head::Instr("Label".into()))
        );
    }

    #[test]
    fn errors_have_codes() {
        assert_eq!(
            parse("RUNG Coil( #x )").expect_err("e").code,
            "sd.rung-unterminated"
        );
        assert_eq!(
            parse("RUNG Coil( #x, ) END_RUNG").expect_err("e").code,
            "sd.rung-syntax"
        );
        assert_eq!(parse("END_RUNG").expect_err("e").code, "sd.rung-syntax");
        assert_eq!(
            parse("RUNG Move( in := 1, in := 2 ) END_RUNG")
                .expect_err("e")
                .code,
            "sd.duplicate-pin"
        );
        assert_eq!(
            parse("RUNG Coil( #x + 1 ) END_RUNG").expect_err("e").code,
            "sd.rung-syntax"
        );
        let deep = format!("RUNG Coil( {}#x ) END_RUNG", "NOT ".repeat(100));
        assert_eq!(parse(&deep).expect_err("e").code, "sd.limit");
    }
}
