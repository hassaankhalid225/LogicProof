//! The hardened pull reader.

use quick_xml::events::{BytesDecl, BytesStart, Event};

use crate::error::{XmlError, echo};
use crate::escape::{check_chars, normalize_attribute_value, resolve_reference};
use crate::limits::Limits;

const BOM: &[u8] = b"\xEF\xBB\xBF";

/// One attribute with its normalised, unescaped value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attribute {
    /// Qualified name as written (`Name`, `xmlns:x`, ...).
    pub name: String,
    /// Value after reference resolution and attribute-value normalisation.
    pub value: String,
}

/// A start tag. Empty elements (`<a/>`) are reported as a start event followed by an end event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Element {
    /// Qualified name as written.
    pub name: String,
    /// Attributes in document order. Duplicate names are rejected by the reader.
    pub attributes: Vec<Attribute>,
}

impl Element {
    /// Value of the attribute with the given qualified name.
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|a| a.name == name)
            .map(|a| a.value.as_str())
    }
}

/// What happened at one position of the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventKind {
    /// A start tag (also emitted for empty-element tags).
    Start(Element),
    /// An end tag with its qualified name (also emitted for empty-element tags).
    End(String),
    /// Character data inside the root element: text, CDATA and references merged, references
    /// resolved and XML 1.0 line endings normalised to `\n`.
    Text(String),
}

/// An event with the byte offset of its start in the original input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XmlEvent {
    /// Byte offset into the original input (a leading BOM included).
    pub offset: u64,
    /// The event.
    pub kind: EventKind,
}

/// Hardened streaming XML reader over a byte slice. See the crate documentation for the rules
/// it enforces.
pub struct XmlReader<'a> {
    inner: quick_xml::Reader<&'a [u8]>,
    /// Bytes skipped before the inner reader's input (the BOM), added to every offset.
    base: u64,
    limits: Limits,
    depth: usize,
    elements: u64,
    root_seen: bool,
    root_closed: bool,
    text: String,
    text_offset: u64,
    pending: Option<XmlEvent>,
    finished: bool,
}

impl std::fmt::Debug for XmlReader<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("XmlReader")
            .field("base", &self.base)
            .field("limits", &self.limits)
            .field("depth", &self.depth)
            .field("elements", &self.elements)
            .finish_non_exhaustive()
    }
}

impl<'a> XmlReader<'a> {
    /// Creates a reader after checking the input size and UTF-8 validity.
    ///
    /// # Errors
    /// [`XmlError::InputTooLarge`] or [`XmlError::InvalidUtf8`].
    pub fn new(input: &'a [u8], limits: Limits) -> Result<Self, XmlError> {
        if input.len() > limits.max_input_bytes() {
            return Err(XmlError::InputTooLarge {
                size: input.len() as u64,
                limit: limits.max_input_bytes() as u64,
            });
        }
        let (base, body) = match input.strip_prefix(BOM) {
            Some(rest) => (BOM.len(), rest),
            None => (0, input),
        };
        let text = std::str::from_utf8(body).map_err(|e| XmlError::InvalidUtf8 {
            offset: (base + e.valid_up_to()) as u64,
        })?;

        let mut inner = quick_xml::Reader::from_str(text);
        let config = inner.config_mut();
        config.expand_empty_elements = true;
        config.check_end_names = true;
        config.check_comments = true;
        config.allow_dangling_amp = false;
        config.allow_unmatched_ends = false;
        config.trim_text_start = false;
        config.trim_text_end = false;

        Ok(Self {
            inner,
            base: base as u64,
            limits,
            depth: 0,
            elements: 0,
            root_seen: false,
            root_closed: false,
            text: String::new(),
            text_offset: 0,
            pending: None,
            finished: false,
        })
    }

    /// The limits this reader enforces.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// Current element depth (0 outside the root element).
    pub fn depth(&self) -> usize {
        self.depth
    }

    /// Returns the next event, `Ok(None)` at the end of a well-formed document.
    ///
    /// After an error the reader must not be used further; the input is rejected as a whole.
    ///
    /// # Errors
    /// Any [`XmlError`] describing why the input is rejected.
    pub fn next_event(&mut self) -> Result<Option<XmlEvent>, XmlError> {
        if let Some(event) = self.pending.take() {
            return Ok(Some(event));
        }
        if self.finished {
            return Ok(None);
        }
        loop {
            let offset = self.base + self.inner.buffer_position();
            let event = match self.inner.read_event() {
                Ok(event) => event,
                Err(e) => {
                    self.finished = true;
                    return Err(XmlError::Malformed {
                        offset: self.base + self.inner.error_position(),
                        message: e.to_string(),
                    });
                }
            };
            let result = match event {
                Event::Text(t) => self.push_text(&t.xml10_content(), offset).map(|()| None),
                Event::CData(c) => self.push_text(&c.xml10_content(), offset).map(|()| None),
                Event::GeneralRef(r) => {
                    let mut buf = [0_u8; 4];
                    resolve_reference(&r, offset)
                        .and_then(|c| self.push_text(c.encode_utf8(&mut buf), offset))
                        .map(|()| None)
                }
                Event::DocType(_) => Err(XmlError::DoctypeNotAllowed { offset }),
                Event::Decl(decl) => check_declaration(&decl, offset).map(|()| None),
                Event::Comment(_) | Event::PI(_) => Ok(None),
                Event::Start(start) => self.open(&start, offset).map(Some),
                // Never produced with `expand_empty_elements = true`; fail closed if it ever is.
                Event::Empty(_) => Err(XmlError::Malformed {
                    offset,
                    message: "internal: unexpected empty-element event".into(),
                }),
                Event::End(end) => {
                    let name = end.name().as_ref().to_owned();
                    Ok(Some(self.close(name, offset)))
                }
                Event::Eof => {
                    self.finished = true;
                    self.finish(offset).map(|()| None)
                }
            };
            match result {
                Err(e) => {
                    self.finished = true;
                    return Err(e);
                }
                Ok(Some(event)) => return Ok(Some(self.emit(event))),
                Ok(None) if self.finished => return Ok(self.take_text()),
                Ok(None) => {}
            }
        }
    }

    /// Skips whitespace-only text and expects a start tag with the given qualified name.
    ///
    /// # Errors
    /// [`XmlError::Unexpected`] if another event or the end of input comes first, or any
    /// reader error.
    pub fn expect_start(&mut self, name: &str) -> Result<Element, XmlError> {
        loop {
            let found = self.next_event()?;
            match found {
                Some(XmlEvent {
                    kind: EventKind::Text(t),
                    ..
                }) if t.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) => {}
                Some(XmlEvent {
                    kind: EventKind::Start(el),
                    ..
                }) if el.name == name => {
                    return Ok(el);
                }
                other => {
                    return Err(XmlError::Unexpected {
                        offset: other.as_ref().map_or(self.base, |e| e.offset),
                        expected: format!("<{}>", echo(name)),
                        found: describe(other.as_ref()),
                    });
                }
            }
        }
    }

    /// Skips the rest of the element whose start tag was just read, up to and including its
    /// end tag. Useful for elements a frontend does not interpret.
    ///
    /// # Errors
    /// Any reader error, or [`XmlError::Malformed`] if the input ends first.
    pub fn skip_element(&mut self) -> Result<(), XmlError> {
        let target = self.depth.saturating_sub(1);
        // Stop on the end-tag *event* that closes the element, not on the depth change: the
        // depth drops when the end tag is read, but text before it is returned first and the
        // end tag is held back as a pending event, which must be consumed here too.
        loop {
            match self.next_event()? {
                None => {
                    return Err(XmlError::Malformed {
                        offset: self.base + self.inner.buffer_position(),
                        message: "unexpected end of input while skipping an element".into(),
                    });
                }
                Some(XmlEvent {
                    kind: EventKind::End(_),
                    ..
                }) if self.depth == target => return Ok(()),
                Some(_) => {}
            }
        }
    }

    fn open(&mut self, start: &BytesStart<'_>, offset: u64) -> Result<XmlEvent, XmlError> {
        if self.root_closed {
            return Err(XmlError::Malformed {
                offset,
                message: "more than one root element".into(),
            });
        }
        self.root_seen = true;
        self.elements += 1;
        if self.elements > self.limits.max_elements() {
            return Err(XmlError::ElementLimitExceeded {
                offset,
                limit: self.limits.max_elements(),
            });
        }
        self.depth += 1;
        if self.depth > self.limits.max_depth() {
            return Err(XmlError::DepthLimitExceeded {
                offset,
                limit: self.limits.max_depth() as u64,
            });
        }

        let name = start.name().as_ref().to_owned();
        check_chars(&name, offset)?;
        let mut attributes = Vec::new();
        for attr in start.attributes().with_checks(true) {
            let attr = attr.map_err(|e| XmlError::Malformed {
                offset,
                message: e.to_string(),
            })?;
            if attributes.len() == self.limits.max_attributes() {
                return Err(XmlError::AttributeLimitExceeded {
                    offset,
                    limit: self.limits.max_attributes() as u64,
                });
            }
            if attr.value.len() > self.limits.max_attr_value_bytes() {
                return Err(XmlError::AttributeValueTooLong {
                    offset,
                    limit: self.limits.max_attr_value_bytes() as u64,
                });
            }
            let attr_name = attr.key.as_ref().to_owned();
            check_chars(&attr_name, offset)?;
            let value = normalize_attribute_value(&attr.value, offset)?;
            if is_namespace_declaration(&attr_name) && !is_plausible_namespace_uri(&value) {
                return Err(XmlError::CorruptedNamespace {
                    offset,
                    uri: echo(&value),
                });
            }
            attributes.push(Attribute {
                name: attr_name,
                value,
            });
        }
        Ok(XmlEvent {
            offset,
            kind: EventKind::Start(Element { name, attributes }),
        })
    }

    fn close(&mut self, name: String, offset: u64) -> XmlEvent {
        self.depth = self.depth.saturating_sub(1);
        if self.depth == 0 {
            self.root_closed = true;
        }
        XmlEvent {
            offset,
            kind: EventKind::End(name),
        }
    }

    fn finish(&mut self, offset: u64) -> Result<(), XmlError> {
        if !self.root_seen {
            return Err(XmlError::Malformed {
                offset,
                message: "no root element".into(),
            });
        }
        if self.depth != 0 {
            return Err(XmlError::Malformed {
                offset,
                message: format!(
                    "unexpected end of input: {} element(s) still open",
                    self.depth
                ),
            });
        }
        Ok(())
    }

    fn push_text(&mut self, piece: &str, offset: u64) -> Result<(), XmlError> {
        check_chars(piece, offset)?;
        if self.depth == 0 {
            // Outside the root element only whitespace is allowed (XML 1.0 `Misc`).
            return if piece.chars().all(|c| matches!(c, ' ' | '\t' | '\n' | '\r')) {
                Ok(())
            } else {
                Err(XmlError::Malformed {
                    offset,
                    message: "character data outside the root element".into(),
                })
            };
        }
        if self.text.is_empty() {
            self.text_offset = offset;
        }
        if self.text.len().saturating_add(piece.len()) > self.limits.max_text_bytes() {
            return Err(XmlError::TextTooLong {
                offset: self.text_offset,
                limit: self.limits.max_text_bytes() as u64,
            });
        }
        self.text.push_str(piece);
        Ok(())
    }

    fn take_text(&mut self) -> Option<XmlEvent> {
        if self.text.is_empty() {
            None
        } else {
            Some(XmlEvent {
                offset: self.text_offset,
                kind: EventKind::Text(std::mem::take(&mut self.text)),
            })
        }
    }

    /// Returns buffered text first (if any) and keeps `event` for the next call.
    fn emit(&mut self, event: XmlEvent) -> XmlEvent {
        match self.take_text() {
            Some(text) => {
                self.pending = Some(event);
                text
            }
            None => event,
        }
    }
}

fn check_declaration(decl: &BytesDecl<'_>, offset: u64) -> Result<(), XmlError> {
    let version = decl.version().map_err(|e| XmlError::Malformed {
        offset,
        message: e.to_string(),
    })?;
    if version.as_ref() != "1.0" {
        return Err(XmlError::UnsupportedVersion {
            offset,
            version: echo(&version),
        });
    }
    if let Some(encoding) = decl.encoding() {
        let encoding = encoding.map_err(|e| XmlError::Malformed {
            offset,
            message: e.to_string(),
        })?;
        if !encoding.eq_ignore_ascii_case("utf-8") {
            return Err(XmlError::UnsupportedEncoding {
                offset,
                encoding: echo(&encoding),
            });
        }
    }
    Ok(())
}

fn is_namespace_declaration(name: &str) -> bool {
    name == "xmlns" || name.starts_with("xmlns:")
}

/// A namespace URI must not contain whitespace or control characters (an empty value is a
/// legal default-namespace undeclaration). Matching known URIs is the frontend's job.
fn is_plausible_namespace_uri(value: &str) -> bool {
    !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn describe(event: Option<&XmlEvent>) -> String {
    match event.map(|e| &e.kind) {
        None => "end of input".into(),
        Some(EventKind::Start(el)) => format!("<{}>", echo(&el.name)),
        Some(EventKind::End(name)) => format!("</{}>", echo(name)),
        Some(EventKind::Text(_)) => "text".into(),
    }
}
