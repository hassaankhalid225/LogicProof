//! ST routines (`STContent`) → `lp-st` → `lp-lower` (`DESIGN_NOTES.md` L5-15).
//!
//! The `Line` elements are joined with `\n` (one text line per `Line`, document order) and
//! adapted to the dialect `lp-st` reads (Siemens SCL, which has `//`, `(* *)`, `/* */`
//! comments and `.0` bit access like Logix ST):
//! - module tag names (`Local:1:I.Data`) are quoted (`"Local:1:I".Data`), because `:` is not
//!   an identifier character; quoted names resolve as global tags;
//! - alias tags are replaced by their `AliasFor` target;
//! - `JSR(Routine, n, args...)` becomes `Routine(args...)` when `Routine` is a routine of the
//!   program, so the call is a call of that routine (the input count is dropped).
//!
//! Line numbers are kept (no line is added or removed); columns after a rewrite move. Op
//! provenance is mapped back to the XML line of each `Line` element.

use std::collections::BTreeSet;

use lp_canon::Sha256Digest;
use lp_ir::{
    ArtefactFormat, Diagnostic, Network, NetworkContent, SourceRef, Span, TextL2, Unit, VendorKey,
};
use lp_lower::{StOptions, TextOrigin};
use lp_model::scope::fold_key;
use lp_st::Dialect;

use crate::names::Names;

fn is_ident_start(c: char) -> bool {
    c.is_ascii_alphabetic() || c == '_'
}

fn is_ident(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// The rewritten text and the module-tag roots it references.
pub(crate) struct Adapted {
    pub text: String,
    pub module_roots: BTreeSet<String>,
    /// Alias tags named in the text, as written (L5-21).
    pub aliases: BTreeSet<String>,
}

/// Quotes the module-tag root of an operand text (`Local:1:I.Data` → `"Local:1:I".Data`).
fn quote_root(target: &str, roots: &mut BTreeSet<String>) -> String {
    let end = target.find(['.', '[']).unwrap_or(target.len());
    let (root, rest) = target.split_at(end);
    if root.contains(':') {
        roots.insert(root.to_owned());
        format!("\"{root}\"{rest}")
    } else {
        target.to_owned()
    }
}

/// Statement keywords of Logix ST (IEC 61131-3 ST statements and operators; general knowledge,
/// the Logix ST reference was not read: UNVERIFIED).
const LOGIX_ST_KEYWORDS: &[&str] = &[
    "IF",
    "THEN",
    "ELSIF",
    "ELSE",
    "END_IF",
    "CASE",
    "OF",
    "END_CASE",
    "FOR",
    "TO",
    "BY",
    "DO",
    "END_FOR",
    "WHILE",
    "END_WHILE",
    "REPEAT",
    "UNTIL",
    "END_REPEAT",
    "EXIT",
    "RETURN",
    "AND",
    "OR",
    "XOR",
    "NOT",
    "MOD",
    "TRUE",
    "FALSE",
];

/// A keyword of the SCL parser that is not a Logix ST keyword.
fn is_foreign_keyword(word: &str) -> bool {
    lp_st::SyntaxKind::keyword(word, Dialect::SiemensScl).is_some()
        && !LOGIX_ST_KEYWORDS
            .iter()
            .any(|k| k.eq_ignore_ascii_case(word))
}

/// Adapts Logix ST text (see the module docs). `routines` holds folded routine names.
#[allow(clippy::too_many_lines)] // one character scanner
pub(crate) fn adapt(text: &str, names: &Names<'_>, routines: &BTreeSet<String>) -> Adapted {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len() + 16);
    let mut roots = BTreeSet::new();
    let mut aliases = BTreeSet::new();
    let mut i = 0;
    let n = c.len();
    let at = |k: usize| c.get(k).copied();
    while i < n {
        let ch = c[i];
        // Comments and strings are copied verbatim.
        if ch == '/' && at(i + 1) == Some('/') {
            while i < n && c[i] != '\n' {
                out.push(c[i]);
                i += 1;
            }
            continue;
        }
        if (ch == '(' && at(i + 1) == Some('*')) || (ch == '/' && at(i + 1) == Some('*')) {
            let close = if ch == '(' { ')' } else { '/' };
            out.push(ch);
            out.push('*');
            i += 2;
            while i < n && !(c[i] == '*' && at(i + 1) == Some(close)) {
                out.push(c[i]);
                i += 1;
            }
            if i < n {
                out.push('*');
                out.push(close);
                i += 2;
            }
            continue;
        }
        if ch == '\'' || ch == '"' {
            out.push(ch);
            i += 1;
            while i < n && c[i] != ch {
                out.push(c[i]);
                i += 1;
            }
            if i < n {
                out.push(c[i]);
                i += 1;
            }
            continue;
        }
        let prev_ident = i > 0 && (is_ident(c[i - 1]) || c[i - 1] == '#');
        if is_ident_start(ch) && !prev_ident {
            let start = i;
            while i < n && is_ident(c[i]) {
                i += 1;
            }
            let mut word: String = c[start..i].iter().collect();
            // Module tag: `a:b:c` (never `:=`).
            let mut module = false;
            while at(i) == Some(':') && at(i + 1).is_some_and(is_ident) {
                module = true;
                word.push(':');
                i += 1;
                while i < n && is_ident(c[i]) {
                    word.push(c[i]);
                    i += 1;
                }
            }
            let member = out.trim_end().ends_with('.');
            if module {
                roots.insert(word.clone());
                out.push('"');
                out.push_str(&word);
                out.push('"');
                continue;
            }
            if member {
                out.push_str(&word);
                continue;
            }
            // A word that the SCL parser reserves but Logix ST does not (`PROGRAM` as a GSV
            // class name, a tag named `Region` ...) is quoted: an ordinary name (L5-15).
            if is_foreign_keyword(&word) {
                out.push('"');
                out.push_str(&word);
                out.push('"');
                continue;
            }
            let key = fold_key(&word);
            if let Some(target) = names.aliases.get(&key)
                && !names.locals.contains(&key)
            {
                let resolved = names.dealias(&crate::operand::TagPath {
                    root: word.clone(),
                    segs: Vec::new(),
                });
                aliases.insert(word.clone());
                let t = if resolved.root == word {
                    target.clone()
                } else {
                    resolved.text()
                };
                out.push_str(&quote_root(&t, &mut roots));
                continue;
            }
            if word.eq_ignore_ascii_case("JSR")
                && let Some((callee, next)) = jsr(&c, i, routines)
            {
                out.push_str(&callee);
                out.push('(');
                i = next;
                continue;
            }
            out.push_str(&word);
            continue;
        }
        // `tag.[expr]` (bit of a word by a computed index) → `tag[expr]`: read and written
        // as a variable index into the tag (widened to the whole tag, L5-15).
        if ch == '.' && c[i + 1..].iter().find(|x| !x.is_whitespace()) == Some(&'[') {
            i += 1;
            continue;
        }
        // `.5` (a REAL literal without a leading digit) → `0.5`.
        if ch == '.'
            && at(i + 1).is_some_and(|x| x.is_ascii_digit())
            && !out
                .chars()
                .next_back()
                .is_some_and(|p| is_ident(p) || matches!(p, ']' | ')' | '.' | '"'))
        {
            out.push_str("0.");
            i += 1;
            continue;
        }
        // An empty operand (`GSV(WallClockTime, , CurrentValue, Now)`) → the literal `0`,
        // which reads nothing (L5-15).
        let next = c[i + 1..]
            .iter()
            .find(|x| *x != &' ' && *x != &'\t')
            .copied();
        if (ch == ',' && matches!(next, Some(',' | ')'))) || (ch == '(' && next == Some(',')) {
            out.push(ch);
            out.push('0');
            i += 1;
            continue;
        }
        out.push(ch);
        i += 1;
    }
    Adapted {
        text: out,
        module_roots: roots,
        aliases,
    }
}

/// After `JSR` at `i`: `( Routine [, n] (,|) )`. Returns the routine name and the index to
/// continue at (after the dropped `, n ,`, or at the closing `)`).
fn jsr(c: &[char], mut i: usize, routines: &BTreeSet<String>) -> Option<(String, usize)> {
    let ws = |chars: &[char], mut at: usize| {
        while chars.get(at).is_some_and(|x| *x == ' ' || *x == '\t') {
            at += 1;
        }
        at
    };
    i = ws(c, i);
    if c.get(i) != Some(&'(') {
        return None;
    }
    i = ws(c, i + 1);
    let start = i;
    while c.get(i).is_some_and(|x| is_ident(*x)) {
        i += 1;
    }
    let name: String = c.get(start..i)?.iter().collect();
    if name.is_empty() || !routines.contains(&fold_key(&name)) {
        return None;
    }
    i = ws(c, i);
    match c.get(i) {
        Some(')') => Some((name, i)),
        Some(',') => {
            // Drop the input count.
            let j = ws(c, i + 1);
            let mut k = j;
            while c.get(k).is_some_and(char::is_ascii_digit) {
                k += 1;
            }
            if k == j {
                return Some((name, i + 1));
            }
            let k = ws(c, k);
            match c.get(k) {
                Some(',') => Some((name, k + 1)),
                Some(')') => Some((name, k)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// One ST routine body: `lines` are (text, XML line, `Number` attribute).
pub(crate) struct StIn<'a> {
    pub lines: &'a [(String, u32, Option<u32>)],
    pub path: &'a str,
    pub sha: Sha256Digest,
    pub device: &'a str,
    pub limits: lp_st::Limits,
}

/// The lowered network and its diagnostics.
pub(crate) struct StOut {
    pub network: Network,
    pub diagnostics: Vec<Diagnostic>,
}

/// Lowers an adapted ST text.
pub(crate) fn lower(input: &StIn<'_>, adapted: &str, unit: &Unit, names: &Names<'_>) -> StOut {
    let origin = TextOrigin {
        path: input.path.to_owned(),
        artefact_sha256: input.sha,
        format: ArtefactFormat::L5x,
        line: 1,
        col: 1,
    };
    let mut options = StOptions::new(Dialect::SiemensScl);
    input.device.clone_into(&mut options.device);
    options.limits = input.limits;
    let lowered =
        lp_lower::lower_st_body(adapted.as_bytes(), &origin, &options, unit, names.globals);
    let map = |r: &mut SourceRef| {
        r.unit = Some(unit.sik.clone());
        r.network_ordinal = Some(1);
        if let Some(s) = r.span {
            let xl = |l: u32| input.lines.get(l.saturating_sub(1) as usize).map(|x| x.1);
            if let (Some(a), Some(b)) = (xl(s.line), xl(s.end_line)) {
                r.span = Some(Span {
                    line: a,
                    col: s.col,
                    end_line: b,
                    end_col: s.end_col,
                });
                r.xml_line = Some(a);
            }
            if let Some(num) = input
                .lines
                .get(s.line.saturating_sub(1) as usize)
                .and_then(|x| x.2)
            {
                r.vendor_key = VendorKey::Line(num);
            }
        }
    };
    let mut n = lowered.network;
    for op in &mut n.ops.ops {
        op.provenance.iter_mut().for_each(map);
    }
    let mut diagnostics = Vec::new();
    for mut d in lowered.diagnostics {
        if let Some(r) = d.source.as_mut() {
            map(r);
        }
        diagnostics.push(d);
    }
    n.content = NetworkContent::Text(TextL2 {
        text: adapted.to_owned(),
        tokens: Vec::new(),
    });
    n.ordinal = 1;
    n.language = lp_ir::Fact::exported(lp_ir::Language::St);
    StOut {
        network: n,
        diagnostics,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use lp_model::scope::GlobalScope;

    use super::*;

    #[test]
    fn module_tags_aliases_and_jsr_are_adapted() {
        let globals = GlobalScope::new();
        let mut aliases = BTreeMap::new();
        aliases.insert("start_pb".to_owned(), "Local:1:I.Data.0".to_owned());
        let aois = BTreeMap::new();
        let names = Names {
            globals: &globals,
            locals: BTreeSet::new(),
            aliases: &aliases,
            enums: false,
            aois: &aois,
        };
        let routines = BTreeSet::from(["valves".to_owned()]);
        let a = adapt(
            "IF Start_PB AND Drive:SI.Ok THEN x := 1; END_IF; // Local:9:I\nJSR(Valves, 0);\nJSR(Other,0);\ns := 'a:b';",
            &names,
            &routines,
        );
        assert_eq!(
            a.text,
            "IF \"Local:1:I\".Data.0 AND \"Drive:SI\".Ok THEN x := 1; END_IF; // Local:9:I\nValves();\nJSR(Other,0);\ns := 'a:b';"
        );
        assert_eq!(
            a.module_roots,
            BTreeSet::from(["Drive:SI".to_owned(), "Local:1:I".to_owned()])
        );
        let a = adapt("JSR(Valves,2,a,b);", &names, &routines);
        assert_eq!(a.text, "Valves(a,b);");
    }
}
