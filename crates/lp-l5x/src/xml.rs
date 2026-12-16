//! Pull access to `lp-xml` events with namespace resolution, and node-limited subtrees.
//!
//! The document and block levels are streamed. Only small, self-contained elements (one
//! attribute, the interface, one compile unit, one tag) are read into an [`El`] tree, and
//! each tree has a node limit (ARCHITECTURE §9.2, `THREAT_MODEL.md`: "no full DOM unless
//! node-count limited"; copied from `lp-simaticml` (SM-02); `DESIGN_NOTES.md` L5-02).

use std::fmt::Write as _;

use lp_canon::{Sha256Digest, sha256};
use lp_xml::{EventKind, Limits, XmlError, XmlReader};

/// An element read into memory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct El {
    /// Local name (prefix removed).
    pub name: String,
    /// Namespace (index into [`Cursor::uris`]), if any.
    pub ns: Option<u32>,
    /// Attributes in document order, namespace declarations removed.
    pub attrs: Vec<(String, String)>,
    /// Children.
    pub kids: Vec<Kid>,
    /// Byte offset of the start tag.
    pub start: u64,
    /// Byte offset of the end tag (equal to `start` for an empty-element tag).
    pub end: u64,
}

/// A child of an element.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Kid {
    El(El),
    Text(String),
}

impl El {
    fn from_head(h: Head) -> Self {
        Self {
            name: h.name,
            ns: h.ns,
            attrs: h.attrs,
            kids: Vec::new(),
            start: h.start,
            end: h.start,
        }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn elems(&self) -> impl Iterator<Item = &El> {
        self.kids.iter().filter_map(|k| match k {
            Kid::El(e) => Some(e),
            Kid::Text(_) => None,
        })
    }

    pub fn child(&self, name: &str) -> Option<&El> {
        self.elems().find(|e| e.name == name)
    }

    pub fn children<'s>(&'s self, name: &'s str) -> impl Iterator<Item = &'s El> + 's {
        self.elems().filter(move |e| e.name == name)
    }

    /// The direct text content, concatenated.
    pub fn text(&self) -> String {
        let mut s = String::new();
        for k in &self.kids {
            if let Kid::Text(t) = k {
                s.push_str(t);
            }
        }
        s
    }

    /// A canonical one-line text of the element: name, sorted attributes, children in
    /// document order and non-blank text (trimmed). Used for tag data whose structure is not
    /// interpreted (`Data Format="Decorated"`, `DESIGN_NOTES.md` L5-19).
    pub fn canonical_text(&self) -> String {
        let mut s = String::new();
        self.canonical_into(&mut s);
        s
    }

    fn canonical_into(&self, s: &mut String) {
        s.push_str(&self.name);
        let mut attrs: Vec<&(String, String)> = self.attrs.iter().collect();
        attrs.sort();
        if !attrs.is_empty() {
            s.push('(');
            for (i, (k, v)) in attrs.into_iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                let _ = write!(s, "{k}={v:?}");
            }
            s.push(')');
        }
        let kids: Vec<&Kid> = self
            .kids
            .iter()
            .filter(|k| !matches!(k, Kid::Text(t) if t.trim().is_empty()))
            .collect();
        if !kids.is_empty() {
            s.push('[');
            for (i, k) in kids.into_iter().enumerate() {
                if i > 0 {
                    s.push(';');
                }
                match k {
                    Kid::El(e) => e.canonical_into(s),
                    Kid::Text(t) => {
                        let _ = write!(s, "{:?}", t.trim());
                    }
                }
            }
            s.push(']');
        }
    }

    /// Digest of the element without noise: `UId`/`ID` attributes, namespace declarations
    /// and whitespace-only text are left out, attributes are sorted (IR-32).
    pub fn digest(&self) -> Sha256Digest {
        let mut s = String::new();
        self.digest_into(&mut s);
        sha256(s.as_bytes())
    }

    fn digest_into(&self, s: &mut String) {
        let _ = write!(s, "<{}", self.name.len());
        s.push_str(&self.name);
        let mut attrs: Vec<&(String, String)> = self
            .attrs
            .iter()
            .filter(|(k, _)| k != "UId" && k != "ID")
            .collect();
        attrs.sort();
        for (k, v) in attrs {
            let _ = write!(s, " {}:{k}={}:{v}", k.len(), v.len());
        }
        s.push('>');
        for k in &self.kids {
            match k {
                Kid::El(e) => e.digest_into(s),
                Kid::Text(t) => {
                    if !t.trim().is_empty() {
                        let _ = write!(s, "\"{}:{t}", t.len());
                    }
                }
            }
        }
        s.push_str("</>");
    }
}

/// A start tag.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Head {
    pub name: String,
    pub ns: Option<u32>,
    pub attrs: Vec<(String, String)>,
    pub start: u64,
}

impl Head {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

/// One pull event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Ev {
    Start(Head),
    End(u64),
    Text(String),
    Eof,
}

#[derive(Debug, Clone, Default)]
struct Frame {
    default: Option<u32>,
    prefixes: Vec<(String, u32)>,
}

/// The pull cursor.
pub(crate) struct Cursor<'a> {
    r: XmlReader<'a>,
    frames: Vec<Frame>,
    /// Namespace URIs seen, indexed by [`El::ns`].
    pub uris: Vec<String>,
}

impl<'a> Cursor<'a> {
    pub fn new(bytes: &'a [u8], limits: Limits) -> Result<Self, XmlError> {
        Ok(Self {
            r: XmlReader::new(bytes, limits)?,
            frames: Vec::new(),
            uris: Vec::new(),
        })
    }

    fn intern(&mut self, uri: &str) -> u32 {
        if let Some(i) = self.uris.iter().position(|u| u == uri) {
            return u32::try_from(i).unwrap_or(u32::MAX);
        }
        self.uris.push(uri.to_owned());
        u32::try_from(self.uris.len() - 1).unwrap_or(u32::MAX)
    }

    pub fn next(&mut self) -> Result<Ev, XmlError> {
        let Some(ev) = self.r.next_event()? else {
            return Ok(Ev::Eof);
        };
        Ok(match ev.kind {
            EventKind::Start(el) => {
                let mut frame = self.frames.last().cloned().unwrap_or_default();
                let mut attrs = Vec::with_capacity(el.attributes.len());
                for a in el.attributes {
                    if a.name == "xmlns" {
                        frame.default = (!a.value.is_empty()).then(|| self.intern(&a.value));
                    } else if let Some(p) = a.name.strip_prefix("xmlns:") {
                        let i = self.intern(&a.value);
                        frame.prefixes.retain(|(q, _)| q != p);
                        frame.prefixes.push((p.to_owned(), i));
                    } else {
                        attrs.push((a.name, a.value));
                    }
                }
                let (name, ns) = match el.name.split_once(':') {
                    Some((p, local)) => {
                        let ns = frame.prefixes.iter().find(|(q, _)| q == p).map(|(_, i)| *i);
                        (local.to_owned(), ns)
                    }
                    None => (el.name, frame.default),
                };
                self.frames.push(frame);
                Ev::Start(Head {
                    name,
                    ns,
                    attrs,
                    start: ev.offset,
                })
            }
            EventKind::End(_) => {
                self.frames.pop();
                Ev::End(ev.offset)
            }
            EventKind::Text(t) => Ev::Text(t),
        })
    }

    /// Skips the rest of the element whose start was just returned (counts its own events,
    /// so an empty-element tag reported as start + end is handled).
    pub fn skip(&mut self) -> Result<(), XmlError> {
        let mut open = 1_usize;
        while open > 0 {
            match self.next()? {
                Ev::Start(_) => open += 1,
                Ev::End(_) => open -= 1,
                Ev::Text(_) => {}
                Ev::Eof => return Err(eof(self.r.depth())),
            }
        }
        Ok(())
    }

    /// Reads the rest of the element whose start `head` was just returned into a tree of at
    /// most `max` elements. `Ok(None)` if the limit is exceeded (the element is consumed).
    pub fn subtree(&mut self, head: Head, max: usize) -> Result<Option<El>, XmlError> {
        let mut count = 1_usize;
        let mut stack = vec![El::from_head(head)];
        loop {
            match self.next()? {
                Ev::Start(h) => {
                    count += 1;
                    if count > max {
                        self.skip()?;
                        let mut open = stack.len();
                        while open > 0 {
                            match self.next()? {
                                Ev::Start(_) => open += 1,
                                Ev::End(_) => open -= 1,
                                Ev::Text(_) => {}
                                Ev::Eof => return Err(eof(self.r.depth())),
                            }
                        }
                        return Ok(None);
                    }
                    stack.push(El::from_head(h));
                }
                Ev::End(off) => {
                    let Some(mut el) = stack.pop() else {
                        return Err(eof(0));
                    };
                    el.end = off;
                    match stack.last_mut() {
                        Some(p) => p.kids.push(Kid::El(el)),
                        None => return Ok(Some(el)),
                    }
                }
                Ev::Text(t) => {
                    if let Some(p) = stack.last_mut() {
                        p.kids.push(Kid::Text(t));
                    }
                }
                Ev::Eof => return Err(eof(self.r.depth())),
            }
        }
    }
}

fn eof(depth: usize) -> XmlError {
    XmlError::Malformed {
        offset: 0,
        message: format!("unexpected end of input at depth {depth}"),
    }
}
