//! Hardened streaming XML reader for untrusted vendor exports (SimaticML, L5X, later PLCopen).
//!
//! `lp-xml` wraps [quick-xml](https://github.com/tafia/quick-xml) (MIT) and enforces the
//! settings of ADR-0004 and ARCHITECTURE §9.2. Every format frontend reads XML through this
//! crate and never through quick-xml directly.
//!
//! | Control | Behaviour |
//! |---|---|
//! | DOCTYPE | Any `<!DOCTYPE` aborts the file with [`XmlError::DoctypeNotAllowed`]. This removes XXE and entity expansion ("billion laughs") by construction. |
//! | Entities | Only `&lt;` `&gt;` `&amp;` `&apos;` `&quot;` and numeric character references. Anything else is [`XmlError::EntityNotAllowed`]. No resolver exists. |
//! | External resources | Never fetched. The reader only sees the byte slice it is given and has no I/O. |
//! | Encoding | UTF-8 only; a leading BOM is accepted and skipped; invalid UTF-8 is an error. |
//! | Limits | Input size, element depth, total elements, attributes per element, attribute value length and text length; see [`Limits`]. Defaults are also hard ceilings: limits can be tightened, never raised, without a code change and an ADR. |
//! | Namespaces | `xmlns` / `xmlns:*` values containing whitespace or control characters are rejected as corrupted (research/08 edge case 3). Matching known URIs is the frontend's job. |
//! | Positions | Every event carries the byte offset of its start in the original input (BOM included). [`LineIndex`] turns offsets into 1-based line/column. |
//!
//! The reader is iterative (no recursion), so deep nesting cannot overflow the stack; the depth
//! limit bounds memory for the frontends that keep a stack of open elements.
//!
//! Comments and processing instructions are skipped: they carry no semantics for LogicProof
//! (`IR_SPEC.md` IR-32). Text is reported with XML 1.0 end-of-line normalisation applied and with
//! references resolved; adjacent text, CDATA and references are merged into one
//! [`EventKind::Text`] event.
//!
//! # Example
//!
//! ```
//! use lp_xml::{EventKind, Limits, XmlReader};
//!
//! let mut reader = XmlReader::new(br#"<Block Name="Main">a &amp; b</Block>"#, Limits::default())?;
//! let block = reader.expect_start("Block")?;
//! assert_eq!(block.attr("Name"), Some("Main"));
//! let text = reader.next_event()?.map(|e| e.kind);
//! assert_eq!(text, Some(EventKind::Text("a & b".to_owned())));
//! # Ok::<(), lp_xml::XmlError>(())
//! ```
#![forbid(unsafe_code)]

mod error;
mod escape;
mod limits;
mod line_index;
mod reader;

pub use error::XmlError;
pub use limits::Limits;
pub use line_index::{LineCol, LineIndex};
pub use reader::{Attribute, Element, EventKind, XmlEvent, XmlReader};
