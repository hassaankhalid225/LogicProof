//! `StructuredText` token streams → SCL text with a token map (research/08 §1.3, IR-15,
//! IR-37).
//!
//! The text is rebuilt by concatenating `Token Text`, `Blank Num` spaces, `NewLine Num` line
//! breaks, comments and rendered `Access` elements. Every `Token` and `Access` becomes a
//! [`Piece`] with its byte range in the text and its `UId`. IR-37: the rebuilt text is lexed
//! again and every piece must start and end on a lexer token boundary; otherwise the rebuild
//! is not trusted and the network is opaque.

use std::collections::BTreeSet;

use lp_st::{Dialect, Limits, lex};

use crate::xml::{El, Kid};

/// Maximum spaces or line breaks one `Blank`/`NewLine` may add.
const MAX_RUN: usize = 4096;
/// Maximum nesting of rendered elements.
const MAX_DEPTH: u32 = 64;

/// A rendered element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Piece {
    /// Byte range in the rebuilt text.
    pub start: usize,
    pub end: usize,
    /// `UId` of the element.
    pub uid: Option<u64>,
    /// Byte offsets of the element in the XML file.
    pub el_start: u64,
    pub el_end: u64,
    /// `Token`/`Access` pieces must align with lexer tokens (IR-37).
    pub check: bool,
}

/// The rebuilt text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rebuilt {
    pub text: String,
    pub pieces: Vec<Piece>,
}

/// A rebuild failure: message and XML offset.
pub(crate) type RebuildError = (String, u64);

struct R {
    text: String,
    pieces: Vec<Piece>,
}

fn uid(el: &El) -> Option<u64> {
    el.attr("UId").and_then(|u| u.trim().parse().ok())
}

fn num(el: &El) -> usize {
    el.attr("Num")
        .and_then(|n| n.trim().parse::<usize>().ok())
        .unwrap_or(1)
        .min(MAX_RUN)
}

fn is_ident(s: &str) -> bool {
    let mut c = s.chars();
    c.next()
        .is_some_and(|f| f.is_ascii_alphabetic() || f == '_')
        && c.all(|x| x.is_ascii_alphanumeric() || x == '_')
}

fn has_quotes(c: &El) -> bool {
    c.children("BooleanAttribute")
        .any(|b| b.attr("Name") == Some("HasQuotes") && b.text().trim() == "true")
}

impl R {
    fn piece(&mut self, el: &El, start: usize, check: bool) {
        self.pieces.push(Piece {
            start,
            end: self.text.len(),
            uid: uid(el),
            el_start: el.start,
            el_end: el.end,
            check,
        });
    }

    fn seq(&mut self, el: &El, depth: u32, skip: &[&str]) -> Result<(), RebuildError> {
        if depth > MAX_DEPTH {
            return Err(("SCL elements nested too deeply".to_owned(), el.start));
        }
        for k in &el.kids {
            match k {
                Kid::Text(t) if t.trim().is_empty() => {}
                Kid::Text(_) => {
                    return Err(("unexpected text in a token stream".to_owned(), el.start));
                }
                Kid::El(c) if skip.contains(&c.name.as_str()) => {}
                Kid::El(c) => self.item(c, depth + 1)?,
            }
        }
        Ok(())
    }

    fn item(&mut self, c: &El, depth: u32) -> Result<(), RebuildError> {
        let start = self.text.len();
        match c.name.as_str() {
            "Token" => {
                let t = c.attr("Text").unwrap_or_default();
                self.text.push_str(t);
                // Whitespace-only tokens (generated files write line breaks as tokens) merge
                // with neighbouring whitespace in the lexer: not boundary-checked.
                self.piece(c, start, !t.trim().is_empty());
            }
            "Blank" => {
                self.text.extend(std::iter::repeat_n(' ', num(c)));
            }
            "NewLine" => {
                self.text.extend(std::iter::repeat_n('\n', num(c)));
            }
            "LineComment" => {
                self.text.push_str("//");
                self.text.push_str(
                    &c.child("Text")
                        .map(El::text)
                        .unwrap_or_default()
                        .replace('\n', " "),
                );
                self.piece(c, start, false);
            }
            // Block comment shape is UNVERIFIED (not in research/08).
            "Comment" => {
                let body = c.child("Text").map(El::text).unwrap_or_default();
                self.text.push_str("(*");
                self.text.push_str(&body.replace("*)", "* )"));
                self.text.push_str("*)");
                self.piece(c, start, false);
            }
            "Access" => {
                self.access(c, depth)?;
                self.piece(c, start, true);
            }
            "Parameter" => {
                self.text.push_str(c.attr("Name").unwrap_or_default());
                self.seq(c, depth, &[])?;
            }
            "NamelessParameter" => self.seq(c, depth, &[])?,
            other => {
                return Err((format!("unknown StructuredText element <{other}>"), c.start));
            }
        }
        Ok(())
    }

    fn components(&mut self, sym: &El, global: bool, depth: u32) -> Result<(), RebuildError> {
        let mut first = true;
        let mut prev_component = false;
        for k in &sym.kids {
            let Kid::El(c) = k else { continue };
            match c.name.as_str() {
                "Component" => {
                    if prev_component {
                        self.text.push('.');
                    }
                    let name = c.attr("Name").unwrap_or_default();
                    if (global && first) || has_quotes(c) || !is_ident(name) {
                        self.text.push('"');
                        self.text.push_str(name);
                        self.text.push('"');
                    } else {
                        self.text.push_str(name);
                    }
                    if c.attr("AccessModifier") == Some("Array") {
                        let explicit = c.children("Token").any(|t| t.attr("Text") == Some("["));
                        if !explicit {
                            self.text.push('[');
                        }
                        self.seq(c, depth + 1, &["BooleanAttribute"])?;
                        if !explicit {
                            self.text.push(']');
                        }
                    }
                    first = false;
                    prev_component = true;
                }
                "BooleanAttribute" => {}
                _ => {
                    self.item(c, depth + 1)?;
                    prev_component = false;
                }
            }
        }
        Ok(())
    }

    fn access(&mut self, a: &El, depth: u32) -> Result<(), RebuildError> {
        let scope = a.attr("Scope").unwrap_or_default();
        match scope {
            "LocalVariable" | "LocalConstant" | "GlobalVariable" | "GlobalConstant" => {
                let global = scope.starts_with("Global");
                if !global {
                    self.text.push('#');
                }
                if let Some(sym) = a.child("Symbol") {
                    return self.components(sym, global, depth);
                }
                // Named constant as `Constant Name="..."` (shape seen only in a synthetic
                // sample, UNVERIFIED).
                let name = a
                    .child("Constant")
                    .and_then(|c| c.attr("Name"))
                    .ok_or_else(|| ("variable access without Symbol".to_owned(), a.start))?;
                if global || !is_ident(name) {
                    self.text.push('"');
                    self.text.push_str(name);
                    self.text.push('"');
                } else {
                    self.text.push_str(name);
                }
                Ok(())
            }
            "LiteralConstant" | "TypedConstant" => {
                let v = a
                    .child("Constant")
                    .and_then(|c| c.child("ConstantValue"))
                    .ok_or_else(|| ("constant access without ConstantValue".to_owned(), a.start))?;
                self.text.push_str(v.text().trim());
                Ok(())
            }
            "Label" => {
                let n = a
                    .child("Label")
                    .and_then(|l| l.attr("Name"))
                    .ok_or_else(|| ("label access without Label Name".to_owned(), a.start))?;
                self.text.push_str(n);
                Ok(())
            }
            "Call" => {
                if let Some(ci) = a.child("CallInfo") {
                    if let Some(inst) = ci.child("Instance") {
                        let global = inst.attr("Scope") == Some("GlobalVariable");
                        if !global {
                            self.text.push('#');
                        }
                        let sym = inst.child("Symbol").unwrap_or(inst);
                        self.components(sym, global, depth)?;
                    } else {
                        self.text.push('"');
                        self.text.push_str(ci.attr("Name").unwrap_or_default());
                        self.text.push('"');
                    }
                    self.seq(ci, depth, &["Instance"])
                } else if let Some(ins) = a.child("Instruction") {
                    self.text.push_str(ins.attr("Name").unwrap_or_default());
                    self.seq(ins, depth, &["TemplateValue"])
                } else {
                    Err((
                        "call access without CallInfo or Instruction".to_owned(),
                        a.start,
                    ))
                }
            }
            other => Err((format!("unsupported SCL access scope '{other}'"), a.start)),
        }
    }
}

/// Rebuilds the text of a `StructuredText` element.
pub(crate) fn rebuild(st: &El) -> Result<Rebuilt, RebuildError> {
    let mut r = R {
        text: String::new(),
        pieces: Vec::new(),
    };
    r.seq(st, 0, &[])?;
    // IR-37: piece boundaries must be token boundaries of the re-lexed text.
    let lexed = lex(&r.text, Dialect::SiemensScl, &Limits::default());
    let mut starts = BTreeSet::new();
    let mut ends = BTreeSet::new();
    for t in &lexed.tokens {
        starts.insert(usize::from(t.range.start()));
        ends.insert(usize::from(t.range.end()));
    }
    for p in r.pieces.iter().filter(|p| p.check && p.start < p.end) {
        if !starts.contains(&p.start) || !ends.contains(&p.end) {
            let shown: String = r
                .text
                .get(p.start..p.end)
                .unwrap_or_default()
                .chars()
                .take(40)
                .collect();
            return Err((
                format!("rebuilt text does not re-tokenise at '{shown}' (IR-37)"),
                p.el_start,
            ));
        }
    }
    Ok(Rebuilt {
        text: r.text,
        pieces: r.pieces,
    })
}
