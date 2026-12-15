//! Top-level structure of an `.s7dcl` file: block header pragmas, block keywords, variable
//! sections and the network list of code blocks (research/08 §2, Excerpts A–C).
//!
//! The scan works on significant tokens only. It finds, for every block:
//! - the header pragma `{ S7_… := "…" }` written before the block keyword;
//! - for code blocks (`FUNCTION_BLOCK`, `FUNCTION`, `ORGANIZATION_BLOCK`), every
//!   `[pragma] NETWORK … END_NETWORK` and anything else between networks (stray content).
//!
//! Everything else (names, return types, variable sections, member pragmas, data blocks,
//! types) is left to `lp-lower`, which reads it as SCL text. The *skeleton* handed to
//! `lp-lower` is the original text with header pragmas and network regions replaced by
//! spaces (line breaks kept), so offsets and line numbers of the rest stay exact.

use lp_st::SyntaxKind;

use crate::error::SdError;
use crate::limits::SdLimits;
use crate::pragma::{self, Pragma};
use crate::tokens::Toks;

/// Block kinds as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BlockKw {
    FunctionBlock,
    Function,
    OrganizationBlock,
    DataBlock,
    Type,
}

impl BlockKw {
    fn of(kind: SyntaxKind) -> Option<Self> {
        Some(match kind {
            SyntaxKind::FUNCTION_BLOCK_KW => Self::FunctionBlock,
            SyntaxKind::FUNCTION_KW => Self::Function,
            SyntaxKind::ORGANIZATION_BLOCK_KW => Self::OrganizationBlock,
            SyntaxKind::DATA_BLOCK_KW => Self::DataBlock,
            SyntaxKind::TYPE_KW => Self::Type,
            _ => return None,
        })
    }

    fn end(self) -> SyntaxKind {
        match self {
            Self::FunctionBlock => SyntaxKind::END_FUNCTION_BLOCK_KW,
            Self::Function => SyntaxKind::END_FUNCTION_KW,
            Self::OrganizationBlock => SyntaxKind::END_ORGANIZATION_BLOCK_KW,
            Self::DataBlock => SyntaxKind::END_DATA_BLOCK_KW,
            Self::Type => SyntaxKind::END_TYPE_KW,
        }
    }

    /// `true` for blocks with a body of networks.
    pub fn is_code(self) -> bool {
        matches!(
            self,
            Self::FunctionBlock | Self::Function | Self::OrganizationBlock
        )
    }
}

/// One `NETWORK … END_NETWORK`.
#[derive(Debug, Clone)]
pub(crate) struct NetSlice {
    /// The network pragma written before `NETWORK`.
    pub pragma: Option<Pragma>,
    /// Token index of `NETWORK`.
    pub net_tok: usize,
    /// Token range of the content (exclusive end).
    pub body: (usize, usize),
    /// `false` if `END_NETWORK` is missing.
    pub terminated: bool,
    /// Byte range of the whole network, pragma included.
    pub start: usize,
    pub end: usize,
}

/// An element of a code block body.
#[derive(Debug, Clone)]
pub(crate) enum Part {
    Network(NetSlice),
    /// Tokens between networks that are neither a pragma nor a network.
    Stray {
        from: usize,
        to: usize,
    },
}

/// One block of the file.
#[derive(Debug, Clone)]
pub(crate) struct Block {
    pub kw: BlockKw,
    /// Token index of the block keyword.
    pub kw_tok: usize,
    /// The block name as written after the keyword (quotes removed), when present.
    pub name: Option<String>,
    /// The header pragma.
    pub header: Option<Pragma>,
    /// Body parts in order (code blocks only).
    pub parts: Vec<Part>,
    /// `false` if the block end keyword is missing.
    pub terminated: bool,
}

/// The scan result.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scan {
    pub blocks: Vec<Block>,
    /// Byte ranges replaced by spaces in the skeleton.
    pub blanks: Vec<(usize, usize)>,
    /// Structure errors (unterminated pragmas, limits).
    pub errors: Vec<SdError>,
    /// Byte offsets of `_.` root-namespace prefixes removed from type references.
    pub root_ns: Vec<usize>,
}

fn is_var_start(t: &Toks<'_>, i: usize) -> bool {
    matches!(
        t.kind(i),
        SyntaxKind::VAR_KW
            | SyntaxKind::VAR_INPUT_KW
            | SyntaxKind::VAR_OUTPUT_KW
            | SyntaxKind::VAR_IN_OUT_KW
            | SyntaxKind::VAR_TEMP_KW
            | SyntaxKind::VAR_STAT_KW
            | SyntaxKind::VAR_GLOBAL_KW
            | SyntaxKind::VAR_EXTERNAL_KW
    )
}

fn is_block_end(t: &Toks<'_>, i: usize) -> bool {
    matches!(
        t.kind(i),
        SyntaxKind::END_FUNCTION_BLOCK_KW
            | SyntaxKind::END_FUNCTION_KW
            | SyntaxKind::END_ORGANIZATION_BLOCK_KW
            | SyntaxKind::END_DATA_BLOCK_KW
            | SyntaxKind::END_TYPE_KW
            | SyntaxKind::END_PROGRAM_KW
    ) || starts_block(t, i)
}

/// `true` if token `i` is a block keyword that starts a block (not a member such as `.Type`).
fn starts_block(t: &Toks<'_>, i: usize) -> bool {
    BlockKw::of(t.kind(i)).is_some()
        && (i == 0 || !matches!(t.kind(i - 1), SyntaxKind::DOT | SyntaxKind::HASH))
}

/// Scans the file.
pub(crate) fn scan(t: &Toks<'_>, limits: SdLimits) -> Scan {
    let mut s = Scan::default();
    let mut i = 0;
    let mut pending: Option<Pragma> = None;
    while i < t.len() {
        let kind = t.kind(i);
        if kind == SyntaxKind::LBRACE {
            match pragma::parse(t, i, limits.max_pragma_entries()) {
                Ok((p, next)) => {
                    if let Some(prev) = pending.take() {
                        // Two pragmas in a row before a block: the earlier one is left to
                        // `lp-lower`, which reports it (`lower.file-pragma`).
                        drop(prev);
                    }
                    pending = Some(p);
                    i = next;
                }
                Err(e) => {
                    s.errors.push(e);
                    i += 1;
                }
            }
            continue;
        }
        if let Some(kw) = BlockKw::of(kind).filter(|_| starts_block(t, i)) {
            if let Some(p) = &pending {
                s.blanks.push((p.start, p.end));
            }
            let header = pending.take();
            let (block, next) = block(t, i, kw, header, limits, &mut s);
            s.blocks.push(block);
            i = next;
            continue;
        }
        pending = None;
        i += 1;
    }
    root_namespace(t, &mut s);
    s
}

/// Type references written `_.Name` (`Settings : _.UDT_X;`, `Array[1..2] of _.UDT_X`). The `_`
/// is read as the root namespace (UNVERIFIED, `DESIGN_NOTES.md` SD-12) and removed in the
/// skeleton so that the name resolves like a plain SCL type name.
fn root_namespace(t: &Toks<'_>, s: &mut Scan) {
    for i in 1..t.len() {
        let in_type_position = matches!(t.kind(i - 1), SyntaxKind::COLON | SyntaxKind::OF_KW);
        if in_type_position
            && t.kind(i) == SyntaxKind::IDENT
            && t.text_of(i) == "_"
            && t.kind(i + 1) == SyntaxKind::DOT
            && (t.is_wordlike(i + 2) || t.kind(i + 2) == SyntaxKind::QUOTED_IDENT)
            && t.end(i) == t.start(i + 1)
            && t.end(i + 1) == t.start(i + 2)
            && !s
                .blanks
                .iter()
                .any(|&(a, b)| a <= t.start(i) && t.start(i) < b)
        {
            s.blanks.push((t.start(i), t.end(i + 1)));
            s.root_ns.push(t.start(i));
        }
    }
}

#[allow(clippy::too_many_lines, clippy::many_single_char_names)] // one linear token walk
fn block(
    t: &Toks<'_>,
    kw_tok: usize,
    kw: BlockKw,
    header: Option<Pragma>,
    limits: SdLimits,
    s: &mut Scan,
) -> (Block, usize) {
    let name = match t.kind(kw_tok + 1) {
        SyntaxKind::QUOTED_IDENT => Some(crate::tokens::unquote(t.text_of(kw_tok + 1))),
        _ if t.is_wordlike(kw_tok + 1) => Some(t.text_of(kw_tok + 1).to_owned()),
        _ => None,
    };
    let mut b = Block {
        kw,
        kw_tok,
        name,
        header,
        parts: Vec::new(),
        terminated: false,
    };
    let end_kind = kw.end();
    let mut i = kw_tok + 1;
    if !kw.is_code() {
        while i < t.len() {
            if t.kind(i) == end_kind {
                b.terminated = true;
                return (b, i + 1);
            }
            if starts_block(t, i) && t.kind(i) != SyntaxKind::TYPE_KW {
                return (b, i);
            }
            i += 1;
        }
        return (b, i);
    }
    // Code block: skip the declaration part, then collect networks.
    let mut body_start: Option<usize> = None;
    let mut stray_from: Option<usize> = None;
    let mut networks = 0_usize;
    while i < t.len() {
        if t.kind(i) == end_kind || is_block_end(t, i) {
            if let Some(from) = stray_from.take() {
                b.parts.push(Part::Stray { from, to: i });
            }
            b.terminated = t.kind(i) == end_kind;
            if let Some(start) = body_start {
                s.blanks.push((start, t.start(i)));
            }
            let next = if b.terminated { i + 1 } else { i };
            return (b, next);
        }
        if body_start.is_none() && is_var_start(t, i) {
            // Skip to END_VAR (member pragmas stay for lp-lower).
            while i < t.len() && t.kind(i) != SyntaxKind::END_VAR_KW && !is_block_end(t, i) {
                i += 1;
            }
            if t.kind(i) == SyntaxKind::END_VAR_KW {
                i += 1;
            }
            continue;
        }
        let (pragma, net_at) = if t.kind(i) == SyntaxKind::LBRACE {
            match pragma::parse(t, i, limits.max_pragma_entries()) {
                Ok((p, next)) if t.is_word(next, "NETWORK") => (Some(p), next),
                Ok((_, next)) => {
                    // A pragma not followed by NETWORK: a member/attribute pragma before the
                    // body (left to lp-lower), or stray content inside the body.
                    if body_start.is_some() && stray_from.is_none() {
                        stray_from = Some(i);
                    }
                    i = next;
                    continue;
                }
                Err(e) => {
                    s.errors.push(e);
                    if body_start.is_some() && stray_from.is_none() {
                        stray_from = Some(i);
                    }
                    i += 1;
                    continue;
                }
            }
        } else if t.is_word(i, "NETWORK") {
            (None, i)
        } else {
            if body_start.is_some() && stray_from.is_none() {
                stray_from = Some(i);
            }
            i += 1;
            continue;
        };
        if let Some(from) = stray_from.take() {
            b.parts.push(Part::Stray { from, to: i });
        }
        let start = pragma.as_ref().map_or(t.start(net_at), |p| p.start);
        if body_start.is_none() {
            body_start = Some(start);
        }
        networks += 1;
        if networks > limits.max_networks() {
            s.errors.push(SdError::new(
                "sd.limit",
                format!("more than {} networks in one block", limits.max_networks()),
                start,
                t.end(net_at),
            ));
            // Keep blanking the rest; the remaining networks are not read.
            let mut j = net_at;
            while j < t.len() && t.kind(j) != end_kind && !is_block_end(t, j) {
                j += 1;
            }
            b.parts.push(Part::Stray {
                from: net_at,
                to: j,
            });
            i = j;
            continue;
        }
        let mut j = net_at + 1;
        while j < t.len() && !t.is_word(j, "END_NETWORK") && !is_block_end(t, j) {
            j += 1;
        }
        let terminated = t.is_word(j, "END_NETWORK");
        let end = if terminated { t.end(j) } else { t.start(j) };
        b.parts.push(Part::Network(NetSlice {
            pragma,
            net_tok: net_at,
            body: (net_at + 1, j),
            terminated,
            start,
            end,
        }));
        i = if terminated { j + 1 } else { j };
    }
    if let Some(from) = stray_from.take() {
        b.parts.push(Part::Stray { from, to: i });
    }
    if let Some(start) = body_start {
        s.blanks.push((start, t.text.len()));
    }
    (b, i)
}

/// The skeleton text: `text` with every blank range replaced by spaces, line breaks kept.
///
/// Each byte becomes one space, so byte offsets are unchanged. A multi-byte character inside a
/// blanked range becomes several spaces; columns after it *on the same line* shift (noted in
/// `DESIGN_NOTES.md` SD-02).
pub(crate) fn skeleton(text: &str, blanks: &[(usize, usize)]) -> String {
    let mut bytes = text.as_bytes().to_vec();
    for &(from, to) in blanks {
        let to = to.min(bytes.len());
        for b in bytes.iter_mut().take(to).skip(from) {
            if *b != b'\n' && *b != b'\r' {
                *b = b' ';
            }
        }
    }
    // Only whole characters are blanked (ranges start and end on token boundaries), so the
    // result is valid UTF-8; fall back to the lossy form rather than panic.
    String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use lp_st::Limits;

    const FB: &str = "\u{feff}{ S7_Optimized := \"TRUE\" }\nFUNCTION_BLOCK \"F\"\n  VAR_INPUT\n    { S7_MLC := \"x\" }\n    a : Bool;\n  END_VAR\n  { S7_Language := \"LAD\" }\n  NETWORK\n    RUNG wire#powerrail Coil( #a ) END_RUNG\n  END_NETWORK\n  NETWORK\n  END_NETWORK\nEND_FUNCTION_BLOCK\n";

    #[test]
    fn finds_header_and_networks() {
        let t = Toks::lex(FB, &Limits::default());
        let s = scan(&t, SdLimits::default());
        assert!(s.errors.is_empty());
        assert_eq!(s.blocks.len(), 1);
        let b = &s.blocks[0];
        assert_eq!(b.name.as_deref(), Some("F"));
        assert!(b.terminated);
        assert_eq!(
            b.header.as_ref().and_then(|p| p.get("S7_Optimized")),
            Some("TRUE")
        );
        assert_eq!(b.parts.len(), 2);
        let Part::Network(n) = &b.parts[0] else {
            panic!("network expected")
        };
        assert_eq!(
            n.pragma.as_ref().and_then(|p| p.get("S7_Language")),
            Some("LAD")
        );
        assert!(n.terminated);
        let sk = skeleton(FB, &s.blanks);
        assert_eq!(sk.len(), FB.len());
        assert!(!sk.contains("S7_Optimized"));
        assert!(sk.contains("S7_MLC"));
        assert!(!sk.contains("NETWORK"));
        assert!(sk.contains("END_FUNCTION_BLOCK"));
        assert_eq!(sk.lines().count(), FB.lines().count());
    }

    #[test]
    fn stray_and_unterminated() {
        let src = "FUNCTION \"F\" : Void\nNETWORK\nEND_NETWORK\nx := 1;\nNETWORK\nRUNG END_RUNG\nEND_FUNCTION\n";
        let t = Toks::lex(src, &Limits::default());
        let s = scan(&t, SdLimits::default());
        let b = &s.blocks[0];
        assert!(matches!(b.parts[1], Part::Stray { .. }));
        let Part::Network(n) = &b.parts[2] else {
            panic!("network expected")
        };
        assert!(!n.terminated);
        assert!(b.terminated);
    }

    #[test]
    fn data_blocks_are_left_alone() {
        let src =
            "{ S7_Optimized := \"TRUE\" }\nDATA_BLOCK D\nVAR a : Int; END_VAR\nEND_DATA_BLOCK\n";
        let t = Toks::lex(src, &Limits::default());
        let s = scan(&t, SdLimits::default());
        assert_eq!(s.blocks.len(), 1);
        assert_eq!(s.blocks[0].kw, BlockKw::DataBlock);
        assert_eq!(s.blanks.len(), 1);
    }
}
