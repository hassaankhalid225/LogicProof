//! `.s7res` resource files: multilingual texts referenced by `.s7dcl` pragmas (`MLC_…` ids;
//! research/08 §2, Excerpt D; `IR_SPEC.md` §13 texts are presentation).
//!
//! No YAML library is used (`DESIGN_NOTES.md` SD-10). This module reads exactly the subset that
//! public `.s7res` samples show, line by line, and rejects everything else as unsupported —
//! the whole file, with a blocking diagnostic and a line:column, never a partial guess:
//!
//! ```text
//! file    := [BOM] { blank | comment } ( 'MultiLingualTexts:' [' []'] ) { entry }
//! entry   := INDENT '- ' key ':' value NL { INDENT '  ' key ':' value NL }
//! key     := 'id' | culture                         // culture: en-US, de-DE, …
//! value   := plain | 'single' | "double" | '|' ['-' | '+'] NL block-lines
//! ```
//!
//! Not supported (rejected): tabs in indentation, flow collections other than an empty `[]`
//! list, anchors, aliases, tags, directives, document markers, folded (`>`) and multi-line
//! plain or quoted scalars, explicit keys, nested mappings, block indentation indicators.
//! The XML variant (`<root />`, seen in TIA readback of SD files) is read with `lp-xml`.

use std::collections::{BTreeMap, BTreeSet};

use lp_canon::Sha256Digest;
use lp_ir::{ArtefactFormat, Diagnostic, MultilingualText, Severity, SourceRef, Span, VendorKey};

use crate::limits::SdLimits;

/// Which form a resource file has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ResVariant {
    /// The YAML subset.
    Yaml,
    /// An XML document with no texts (`<root />`).
    XmlEmpty,
    /// No content at all.
    Empty,
    /// Not read (unsupported or broken); see the diagnostics.
    Rejected,
}

impl ResVariant {
    /// The canonical spelling.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Yaml => "yaml",
            Self::XmlEmpty => "xml-empty",
            Self::Empty => "empty",
            Self::Rejected => "rejected",
        }
    }
}

/// A read `.s7res` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResFile {
    /// Normalised artefact path.
    pub path: String,
    /// SHA-256 of the artefact bytes.
    pub artefact_sha256: Sha256Digest,
    /// The form found.
    pub variant: ResVariant,
    /// Texts by id; each text maps culture → text.
    pub texts: BTreeMap<String, MultilingualText>,
    /// Diagnostics.
    pub diagnostics: Vec<Diagnostic>,
}

impl ResFile {
    /// `true` if a blocking diagnostic was reported.
    pub fn has_blocking(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == Severity::Blocking)
    }

    /// Canonical JSON form (texts and variant), for dumps and hashes.
    pub fn to_canonical(&self) -> lp_canon::Value {
        let mut texts = lp_canon::Object::new();
        for (id, t) in &self.texts {
            let mut o = lp_canon::Object::new();
            for (c, s) in &t.0 {
                o.insert(c.clone(), lp_canon::Value::String(s.clone()));
            }
            texts.insert(id.clone(), lp_canon::Value::Object(o));
        }
        let mut root = lp_canon::Object::new();
        root.insert(
            "variant",
            lp_canon::Value::String(self.variant.as_str().into()),
        );
        root.insert("texts", lp_canon::Value::Object(texts));
        lp_canon::Value::Object(root)
    }
}

const BOM: &str = "\u{feff}";

struct Cx<'a> {
    path: &'a str,
    sha: Sha256Digest,
    diags: Vec<Diagnostic>,
}

/// An unsupported construct: stops reading.
struct Reject {
    code: &'static str,
    message: String,
    line: u32,
    col: u32,
}

fn reject(code: &'static str, message: impl Into<String>, line: usize, col: usize) -> Reject {
    Reject {
        code,
        message: message.into(),
        line: u32::try_from(line).unwrap_or(u32::MAX),
        col: u32::try_from(col).unwrap_or(u32::MAX),
    }
}

impl Cx<'_> {
    fn sref(&self, line: u32, col: u32) -> SourceRef {
        let mut r = SourceRef::artefact(self.sha, self.path, ArtefactFormat::SimaticSdRes);
        r.vendor_key = VendorKey::Line(line);
        r.span = Some(Span {
            line,
            col,
            end_line: line,
            end_col: col,
        });
        r
    }

    fn diag(
        &mut self,
        code: &str,
        severity: Severity,
        message: impl Into<String>,
        line: u32,
        col: u32,
    ) {
        let source = Some(self.sref(line, col));
        self.diags.push(Diagnostic {
            code: code.to_owned(),
            severity,
            message: message.into(),
            source,
        });
    }
}

/// Reads an `.s7res` file. Never panics; anything outside the supported subset rejects the
/// file with a blocking diagnostic (`sdres.*`) and yields no texts.
pub fn read_s7res(bytes: &[u8], path: &str, limits: SdLimits) -> ResFile {
    let sha = lp_canon::sha256(bytes);
    let mut cx = Cx {
        path,
        sha,
        diags: Vec::new(),
    };
    let mut out = ResFile {
        path: path.to_owned(),
        artefact_sha256: sha,
        variant: ResVariant::Rejected,
        texts: BTreeMap::new(),
        diagnostics: Vec::new(),
    };
    if bytes.len() > limits.max_input_bytes() {
        cx.diag(
            "sdres.too-large",
            Severity::Blocking,
            format!(
                "resource file is {} bytes; the limit is {} bytes",
                bytes.len(),
                limits.max_input_bytes()
            ),
            1,
            1,
        );
        out.diagnostics = cx.diags;
        return out;
    }
    let text = match std::str::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            cx.diag(
                "sdres.invalid-utf8",
                Severity::Blocking,
                format!(
                    "resource file is not valid UTF-8 (first invalid byte at offset {})",
                    e.valid_up_to()
                ),
                1,
                1,
            );
            out.diagnostics = cx.diags;
            return out;
        }
    };
    let body = text.strip_prefix(BOM).unwrap_or(text);
    let first = body.trim_start_matches([' ', '\t', '\r', '\n']);
    if first.starts_with('<') {
        out.variant = read_xml(bytes, &mut cx);
    } else {
        match read_yaml(body, limits, &mut cx) {
            Ok((variant, texts)) => {
                out.variant = variant;
                out.texts = texts;
            }
            Err(r) => {
                cx.diag(
                    r.code,
                    Severity::Blocking,
                    format!(
                        "{}; the resource file is not read (supported: the MultiLingualTexts \
                         subset described in lp-sd DESIGN_NOTES SD-10)",
                        r.message
                    ),
                    r.line,
                    r.col,
                );
            }
        }
    }
    out.diagnostics = cx.diags;
    out
}

fn read_xml(bytes: &[u8], cx: &mut Cx<'_>) -> ResVariant {
    let index = lp_xml::LineIndex::new(bytes);
    let pos = |offset: u64| {
        let lc = index.line_col(offset);
        (
            u32::try_from(lc.line).unwrap_or(u32::MAX),
            u32::try_from(lc.column).unwrap_or(u32::MAX),
        )
    };
    let mut reader = match lp_xml::XmlReader::new(bytes, lp_xml::Limits::default()) {
        Ok(r) => r,
        Err(e) => {
            let (l, c) = pos(e.offset().unwrap_or(0));
            cx.diag("sdres.xml-error", Severity::Blocking, e.to_string(), l, c);
            return ResVariant::Rejected;
        }
    };
    let mut starts = 0_u32;
    let mut root: Option<String> = None;
    loop {
        match reader.next_event() {
            Ok(None) => break,
            Ok(Some(ev)) => match ev.kind {
                lp_xml::EventKind::Start(el) => {
                    starts += 1;
                    if starts > 1 || !el.attributes.is_empty() {
                        let (l, c) = pos(ev.offset);
                        cx.diag(
                            "sdres.xml-unsupported",
                            Severity::Blocking,
                            format!(
                                "XML resource content <{}> is not supported (only an empty root \
                                 element is; UNVERIFIED format)",
                                el.name
                            ),
                            l,
                            c,
                        );
                        return ResVariant::Rejected;
                    }
                    root = Some(el.name);
                }
                lp_xml::EventKind::Text(t) if t.trim().is_empty() => {}
                lp_xml::EventKind::Text(_) => {
                    let (l, c) = pos(ev.offset);
                    cx.diag(
                        "sdres.xml-unsupported",
                        Severity::Blocking,
                        "XML resource with text content is not supported",
                        l,
                        c,
                    );
                    return ResVariant::Rejected;
                }
                lp_xml::EventKind::End(_) => {}
            },
            Err(e) => {
                let (l, c) = pos(e.offset().unwrap_or(0));
                cx.diag("sdres.xml-error", Severity::Blocking, e.to_string(), l, c);
                return ResVariant::Rejected;
            }
        }
    }
    cx.diag(
        "sdres.xml-variant",
        Severity::Info,
        format!(
            "XML resource variant with an empty <{}> element: no texts",
            root.unwrap_or_default()
        ),
        1,
        1,
    );
    ResVariant::XmlEmpty
}

/// `true` for a culture key such as `en-US`, `de-DE`, `zh-Hans-CN`.
fn is_culture(key: &str) -> bool {
    let mut parts = key.split('-');
    let Some(lang) = parts.next() else {
        return false;
    };
    (2..=3).contains(&lang.len())
        && lang.bytes().all(|b| b.is_ascii_lowercase())
        && parts.all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()))
}

fn is_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-' || b == b'.')
}

struct Line<'a> {
    no: usize,
    indent: usize,
    text: &'a str,
}

fn split_lines(body: &str, limits: SdLimits) -> Result<Vec<Line<'_>>, Reject> {
    let mut out = Vec::new();
    for (i, raw) in body.split('\n').enumerate() {
        let no = i + 1;
        if raw.len() > limits.max_res_line_bytes() {
            return Err(reject(
                "sdres.limit",
                format!("line longer than {} bytes", limits.max_res_line_bytes()),
                no,
                1,
            ));
        }
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(p) = raw.find('\r') {
            return Err(reject(
                "sdres.unsupported",
                "a lone carriage return",
                no,
                p + 1,
            ));
        }
        let indent = raw.len() - raw.trim_start_matches(' ').len();
        let text = &raw[indent..];
        if text.starts_with('\t') {
            return Err(reject(
                "sdres.unsupported",
                "tab in indentation",
                no,
                indent + 1,
            ));
        }
        out.push(Line { no, indent, text });
    }
    Ok(out)
}

fn is_blank_or_comment(l: &Line<'_>) -> bool {
    let t = l.text.trim_end();
    t.is_empty() || t.starts_with('#')
}

type Texts = BTreeMap<String, MultilingualText>;

#[allow(clippy::too_many_lines)] // the whole subset grammar in one loop
fn read_yaml(body: &str, limits: SdLimits, cx: &mut Cx<'_>) -> Result<(ResVariant, Texts), Reject> {
    let lines = split_lines(body, limits)?;
    let mut i = 0;
    while i < lines.len() && is_blank_or_comment(&lines[i]) {
        i += 1;
    }
    let Some(head) = lines.get(i) else {
        cx.diag(
            "sdres.empty",
            Severity::Info,
            "empty resource file: no texts",
            1,
            1,
        );
        return Ok((ResVariant::Empty, BTreeMap::new()));
    };
    if head.indent != 0 {
        return Err(reject(
            "sdres.unsupported",
            "indented top-level content",
            head.no,
            1,
        ));
    }
    let (key, rest) = split_key(head.text).ok_or_else(|| {
        reject(
            "sdres.unsupported",
            "expected `MultiLingualTexts:`",
            head.no,
            1,
        )
    })?;
    if key != "MultiLingualTexts" {
        return Err(reject(
            "sdres.unsupported",
            format!("top-level key `{key}` is not supported"),
            head.no,
            1,
        ));
    }
    let rest = strip_comment(rest).trim();
    i += 1;
    let mut texts: Texts = BTreeMap::new();
    if rest == "[]" {
        ensure_rest_blank(&lines, i)?;
        return Ok((ResVariant::Yaml, texts));
    }
    if !rest.is_empty() {
        return Err(reject(
            "sdres.unsupported",
            "MultiLingualTexts must be a block list",
            head.no,
            head.text.len() - rest.len() + 1,
        ));
    }
    let mut seq_indent: Option<usize> = None;
    let mut entries = 0_usize;
    while i < lines.len() {
        let l = &lines[i];
        if is_blank_or_comment(l) {
            i += 1;
            continue;
        }
        if l.indent == 0 && !l.text.starts_with("- ") {
            return Err(reject(
                "sdres.unsupported",
                "a second top-level key is not supported",
                l.no,
                1,
            ));
        }
        let Some(after_dash) = l.text.strip_prefix("- ") else {
            return Err(reject(
                "sdres.unsupported",
                "expected a list entry `- id: …`",
                l.no,
                l.indent + 1,
            ));
        };
        match seq_indent {
            None => seq_indent = Some(l.indent),
            Some(s) if s != l.indent => {
                return Err(reject(
                    "sdres.unsupported",
                    "inconsistent list indentation",
                    l.no,
                    l.indent + 1,
                ));
            }
            Some(_) => {}
        }
        entries += 1;
        if entries > limits.max_res_entries() {
            return Err(reject(
                "sdres.limit",
                format!("more than {} text entries", limits.max_res_entries()),
                l.no,
                1,
            ));
        }
        let key_col = l.indent + 2;
        let after_dash_ws = after_dash.trim_start_matches(' ');
        let key_col_first = key_col + (after_dash.len() - after_dash_ws.len());
        let entry_line = l.no;
        let mut fields: BTreeMap<String, (String, usize)> = BTreeMap::new();
        let (k, v, next) = key_value(&lines, i, after_dash_ws, key_col_first)?;
        fields.insert(k, (v, entry_line));
        i = next;
        while i < lines.len() {
            let l2 = &lines[i];
            if is_blank_or_comment(l2) {
                i += 1;
                continue;
            }
            if l2.indent < key_col {
                break;
            }
            if l2.indent > key_col_first.max(key_col)
                || (l2.indent != key_col && l2.indent != key_col_first)
            {
                return Err(reject(
                    "sdres.unsupported",
                    "unexpected indentation",
                    l2.no,
                    l2.indent + 1,
                ));
            }
            let (k, v, next) = key_value(&lines, i, l2.text, l2.indent)?;
            if fields.contains_key(&k) {
                return Err(reject(
                    "sdres.unsupported",
                    format!("duplicate key `{k}` in one entry"),
                    l2.no,
                    l2.indent + 1,
                ));
            }
            fields.insert(k, (v, l2.no));
            i = next;
        }
        let Some((id, _)) = fields.remove("id") else {
            cx.diag(
                "sdres.missing-id",
                Severity::Warning,
                "text entry without `id`; its texts are not used",
                u32::try_from(entry_line).unwrap_or(u32::MAX),
                1,
            );
            continue;
        };
        let mut text = MultilingualText::new();
        let mut unknown = BTreeSet::new();
        for (k, (v, _)) in fields {
            if is_culture(&k) {
                text.0.insert(k, v);
            } else {
                unknown.insert(k);
            }
        }
        if !unknown.is_empty() {
            cx.diag(
                "sdres.unknown-key",
                Severity::Warning,
                format!(
                    "text `{id}` has keys that are not cultures, not used: {}",
                    unknown.into_iter().collect::<Vec<_>>().join(", ")
                ),
                u32::try_from(entry_line).unwrap_or(u32::MAX),
                1,
            );
        }
        if texts.contains_key(&id) {
            cx.diag(
                "sdres.duplicate-id",
                Severity::Warning,
                format!("text id `{id}` appears again; the first entry is used"),
                u32::try_from(entry_line).unwrap_or(u32::MAX),
                1,
            );
            continue;
        }
        texts.insert(id, text);
    }
    Ok((ResVariant::Yaml, texts))
}

fn ensure_rest_blank(lines: &[Line<'_>], from: usize) -> Result<(), Reject> {
    match lines.iter().skip(from).find(|l| !is_blank_or_comment(l)) {
        Some(l) => Err(reject(
            "sdres.unsupported",
            "content after the text list",
            l.no,
            l.indent + 1,
        )),
        None => Ok(()),
    }
}

/// Splits `key: rest` (the colon followed by a space or the end of the line).
fn split_key(text: &str) -> Option<(&str, &str)> {
    let colon = text.find(':')?;
    let key = &text[..colon];
    let rest = &text[colon + 1..];
    if !is_key(key) || !(rest.is_empty() || rest.starts_with(' ')) {
        return None;
    }
    Some((key, rest))
}

/// Removes a ` # comment` from unquoted text.
fn strip_comment(text: &str) -> &str {
    if text.trim_start().starts_with('#') {
        return "";
    }
    match text.find(" #") {
        Some(p) => &text[..p],
        None => text,
    }
}

/// Reads `key: value` at line `i` (whose content after indentation is `text`, starting at
/// column `col`); returns the key, the value and the index of the next line.
fn key_value(
    lines: &[Line<'_>],
    i: usize,
    text: &str,
    col: usize,
) -> Result<(String, String, usize), Reject> {
    let no = lines.get(i).map_or(0, |l| l.no);
    let (key, rest) = split_key(text)
        .ok_or_else(|| reject("sdres.unsupported", "expected `key: value`", no, col + 1))?;
    let value_col = col + key.len() + 2;
    let v = rest.trim_start_matches(' ');
    let vcol =
        value_col + (rest.len().saturating_sub(1) - v.len().min(rest.len().saturating_sub(1)));
    if v.starts_with('|') {
        let (value, next) = block_scalar(lines, i, v, col, vcol)?;
        return Ok((key.to_owned(), value, next));
    }
    let value = scalar(v, no, vcol)?;
    // A continuation line (more indented, not a key of this entry) would make a multi-line
    // plain scalar.
    if let Some(n) = lines.get(i + 1)
        && !is_blank_or_comment(n)
        && n.indent > col
        && !n.text.starts_with("- ")
        && split_key(n.text).is_none()
    {
        return Err(reject(
            "sdres.unsupported",
            "multi-line scalars are not supported",
            n.no,
            n.indent + 1,
        ));
    }
    Ok((key.to_owned(), value, i + 1))
}

fn scalar(v: &str, no: usize, col: usize) -> Result<String, Reject> {
    if v.trim().is_empty() || strip_comment(v).trim().is_empty() {
        return Err(reject(
            "sdres.unsupported",
            "empty value (YAML null) is not supported",
            no,
            col,
        ));
    }
    if let Some(inner) = v.strip_prefix('\'') {
        let mut out = String::new();
        let mut chars = inner.char_indices().peekable();
        while let Some((p, c)) = chars.next() {
            if c == '\'' {
                if chars.peek().map(|(_, n)| *n) == Some('\'') {
                    chars.next();
                    out.push('\'');
                    continue;
                }
                return after_quote(&inner[p + 1..], no, col).map(|()| out);
            }
            out.push(c);
        }
        return Err(reject(
            "sdres.unsupported",
            "multi-line quoted scalar",
            no,
            col,
        ));
    }
    if let Some(inner) = v.strip_prefix('"') {
        let mut out = String::new();
        let mut chars = inner.char_indices();
        while let Some((p, c)) = chars.next() {
            match c {
                '"' => return after_quote(&inner[p + 1..], no, col).map(|()| out),
                '\\' => {
                    let e = chars.next().map(|(_, e)| e);
                    match e {
                        Some('\\') => out.push('\\'),
                        Some('"') => out.push('"'),
                        Some('/') => out.push('/'),
                        Some('n') => out.push('\n'),
                        Some('t') => out.push('\t'),
                        Some('r') => out.push('\r'),
                        Some('u') => {
                            let hex: String = (0..4)
                                .filter_map(|_| chars.next().map(|(_, h)| h))
                                .collect();
                            match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                                Some(ch) if hex.len() == 4 => out.push(ch),
                                _ => {
                                    return Err(reject(
                                        "sdres.unsupported",
                                        "bad \\u escape",
                                        no,
                                        col,
                                    ));
                                }
                            }
                        }
                        _ => {
                            return Err(reject(
                                "sdres.unsupported",
                                "escape sequence not supported",
                                no,
                                col,
                            ));
                        }
                    }
                }
                c => out.push(c),
            }
        }
        return Err(reject(
            "sdres.unsupported",
            "multi-line quoted scalar",
            no,
            col,
        ));
    }
    let first = v.chars().next().unwrap_or(' ');
    if "[]{},#&*!|>%@`".contains(first)
        || ["- ", "? ", ": "].iter().any(|p| v.starts_with(p))
        || ["-", "?", ":"].contains(&v.trim_end())
    {
        return Err(reject(
            "sdres.unsupported",
            format!("value starting with `{first}` is not supported"),
            no,
            col,
        ));
    }
    let plain = strip_comment(v).trim_end();
    if plain.contains(": ") || plain.ends_with(':') {
        return Err(reject(
            "sdres.unsupported",
            "`: ` inside a plain value",
            no,
            col,
        ));
    }
    if ["~", "null", "Null", "NULL"].contains(&plain) {
        return Err(reject(
            "sdres.unsupported",
            "null value is not supported",
            no,
            col,
        ));
    }
    Ok(plain.to_owned())
}

fn after_quote(rest: &str, no: usize, col: usize) -> Result<(), Reject> {
    let r = rest.trim_start_matches(' ');
    if r.is_empty() || (r.starts_with('#') && rest.len() > r.len()) {
        Ok(())
    } else {
        Err(reject(
            "sdres.unsupported",
            "text after a quoted value",
            no,
            col,
        ))
    }
}

/// A literal block scalar `|`, `|-`, `|+` (optionally followed by a comment).
fn block_scalar(
    lines: &[Line<'_>],
    i: usize,
    header: &str,
    key_col: usize,
    col: usize,
) -> Result<(String, usize), Reject> {
    let no = lines.get(i).map_or(0, |l| l.no);
    let h = strip_comment(header).trim_end();
    let chomp = match h {
        "|" => Chomp::Clip,
        "|-" => Chomp::Strip,
        "|+" => Chomp::Keep,
        _ => {
            return Err(reject(
                "sdres.unsupported",
                format!("block scalar header `{h}` is not supported"),
                no,
                col,
            ));
        }
    };
    let mut j = i + 1;
    let mut indent: Option<usize> = None;
    let mut built: Vec<String> = Vec::new();
    while let Some(l) = lines.get(j) {
        let full = l.indent + l.text.len();
        if l.text.trim_end_matches(' ').is_empty() {
            // A blank line is part of the scalar; spaces beyond the content indentation stay.
            built.push(" ".repeat(indent.map_or(0, |n| full.saturating_sub(n))));
            j += 1;
            continue;
        }
        if l.indent <= key_col {
            break;
        }
        let n = *indent.get_or_insert(l.indent);
        if l.indent < n {
            break;
        }
        // Text more indented than the content indentation keeps its extra spaces.
        built.push(format!("{}{}", " ".repeat(l.indent - n), l.text));
        j += 1;
    }
    // Trailing blank lines are handled by chomping.
    let mut trailing = 0_usize;
    while built.last().is_some_and(|s| s.trim_matches(' ').is_empty()) {
        built.pop();
        trailing += 1;
    }
    let mut value = built.join("\n");
    match chomp {
        Chomp::Strip => {}
        Chomp::Clip => {
            if !built.is_empty() {
                value.push('\n');
            }
        }
        Chomp::Keep => {
            if !built.is_empty() {
                value.push('\n');
            }
            // The last split piece is the text after the final newline of the file; it is not a
            // line of its own.
            let at_eof = j >= lines.len();
            let n = if at_eof {
                trailing.saturating_sub(1)
            } else {
                trailing
            };
            for _ in 0..n {
                value.push('\n');
            }
        }
    }
    Ok((value, j))
}

#[derive(Clone, Copy)]
enum Chomp {
    Clip,
    Strip,
    Keep,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(s: &str) -> ResFile {
        read_s7res(s.as_bytes(), "t.s7res", SdLimits::default())
    }

    fn text(f: &ResFile, id: &str, c: &str) -> Option<String> {
        f.texts.get(id).and_then(|t| t.0.get(c)).cloned()
    }

    #[test]
    fn reads_the_observed_subset() {
        let f = read(
            "\u{feff}MultiLingualTexts:\n  - id: MLC_a\n    en-US: 'It''s here'\n    de-DE: Plain text\n  # comment\n  - id: MLC_b\n    en-US: |-\n      line 1\n\n        line 2\n  - id: MLC_c\n    en-US: \"q\\\"x\"\n",
        );
        assert_eq!(f.variant, ResVariant::Yaml, "{:?}", f.diagnostics);
        assert!(f.diagnostics.is_empty(), "{:?}", f.diagnostics);
        assert_eq!(text(&f, "MLC_a", "en-US").as_deref(), Some("It's here"));
        assert_eq!(text(&f, "MLC_a", "de-DE").as_deref(), Some("Plain text"));
        assert_eq!(
            text(&f, "MLC_b", "en-US").as_deref(),
            Some("line 1\n\n  line 2")
        );
        assert_eq!(text(&f, "MLC_c", "en-US").as_deref(), Some("q\"x"));
    }

    #[test]
    fn block_chomping() {
        let f = read(
            "MultiLingualTexts:\n- id: a\n  en-US: |\n    x\n- id: b\n  en-US: |+\n    y\n\n- id: c\n  en-US: |-\n    z\n",
        );
        assert!(!f.has_blocking(), "{:?}", f.diagnostics);
        assert_eq!(text(&f, "a", "en-US").as_deref(), Some("x\n"));
        assert_eq!(text(&f, "b", "en-US").as_deref(), Some("y\n\n"));
        assert_eq!(text(&f, "c", "en-US").as_deref(), Some("z"));
    }

    #[test]
    fn empty_forms() {
        assert_eq!(read("").variant, ResVariant::Empty);
        assert_eq!(read("\u{feff}").variant, ResVariant::Empty);
        assert_eq!(read("MultiLingualTexts: []\n").variant, ResVariant::Yaml);
        assert_eq!(read("MultiLingualTexts:\n").variant, ResVariant::Yaml);
        let x = read("\u{feff}<root />");
        assert_eq!(x.variant, ResVariant::XmlEmpty);
        assert!(!x.has_blocking());
    }

    #[test]
    fn rejects_everything_else() {
        for bad in [
            "// comment\nMultiLingualTexts:\n",
            "Other: 1\n",
            "MultiLingualTexts:\n  - id: &a x\n",
            "MultiLingualTexts:\n  - id: *a\n",
            "MultiLingualTexts:\n  - id: !!str x\n",
            "MultiLingualTexts:\n  - {id: x}\n",
            "MultiLingualTexts:\n  - id: x\n    en-US: >\n      folded\n",
            "MultiLingualTexts:\n  - id: x\n    en-US: 'open\n      more'\n",
            "MultiLingualTexts:\n  - id: x\n    en-US: plain\n      continued\n",
            "MultiLingualTexts:\n\t- id: x\n",
            "%YAML 1.2\n---\nMultiLingualTexts:\n",
            "MultiLingualTexts:\n  - id: x\n    en-US:\n",
            "MultiLingualTexts:\n  - id: x\n    en-US: a: b\n",
            "MultiLingualTexts:\n  - id: x\n    id: y\n",
            "MultiLingualTexts:\n  - id: x\nOther: 1\n",
            "<root><t>x</t></root>",
            "<root a='1'/>",
            "<!DOCTYPE r [<!ENTITY e 'x'>]><r>&e;</r>",
        ] {
            let f = read(bad);
            assert_eq!(f.variant, ResVariant::Rejected, "{bad:?}");
            assert!(f.texts.is_empty());
            assert!(f.has_blocking(), "{bad:?}");
            assert!(
                f.diagnostics
                    .iter()
                    .all(|d| d.source.as_ref().and_then(|s| s.span).is_some())
            );
        }
        let f = read_s7res(&[0xff, 0xfe], "x", SdLimits::default());
        assert!(f.has_blocking());
    }

    #[test]
    fn duplicates_and_unknown_keys_warn() {
        let f = read(
            "MultiLingualTexts:\n  - id: a\n    en-US: one\n    note: x\n  - id: a\n    en-US: two\n  - en-US: lost\n",
        );
        assert!(!f.has_blocking());
        assert_eq!(text(&f, "a", "en-US").as_deref(), Some("one"));
        let codes: Vec<&str> = f.diagnostics.iter().map(|d| d.code.as_str()).collect();
        assert!(codes.contains(&"sdres.duplicate-id"));
        assert!(codes.contains(&"sdres.unknown-key"));
        assert!(codes.contains(&"sdres.missing-id"));
    }
}
