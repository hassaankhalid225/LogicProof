//! Error type of the hardened reader.

/// Longest name or URI copied into an error message; longer values are truncated so that a
/// hostile input cannot make error messages (and logs) arbitrarily large.
const MAX_ECHO_CHARS: usize = 64;

/// Why an XML input was rejected.
///
/// All offsets are byte offsets into the original input (a leading BOM included). Use
/// [`crate::LineIndex`] to turn them into line and column numbers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum XmlError {
    /// The input is larger than [`crate::Limits::max_input_bytes`].
    #[error("input is {size} bytes; the limit is {limit} bytes")]
    InputTooLarge {
        /// Input size in bytes.
        size: u64,
        /// Configured limit in bytes.
        limit: u64,
    },
    /// The input is not valid UTF-8.
    #[error("invalid UTF-8 at byte {offset}")]
    InvalidUtf8 {
        /// Offset of the first invalid byte.
        offset: u64,
    },
    /// The XML declaration names an encoding other than UTF-8.
    #[error("unsupported encoding {encoding:?} at byte {offset}: only UTF-8 is accepted")]
    UnsupportedEncoding {
        /// Offset of the XML declaration.
        offset: u64,
        /// Declared encoding (truncated).
        encoding: String,
    },
    /// The XML declaration names a version other than 1.0.
    #[error("unsupported XML version {version:?} at byte {offset}: only 1.0 is accepted")]
    UnsupportedVersion {
        /// Offset of the XML declaration.
        offset: u64,
        /// Declared version (truncated).
        version: String,
    },
    /// A `<!DOCTYPE` declaration was found. DTDs are never processed (ADR-0004).
    #[error("DTD not allowed (DOCTYPE at byte {offset})")]
    DoctypeNotAllowed {
        /// Offset of the DOCTYPE declaration.
        offset: u64,
    },
    /// An entity reference other than the five predefined ones was found.
    #[error(
        "entity reference &{name}; at byte {offset} is not allowed: only the five predefined \
         entities and character references are accepted"
    )]
    EntityNotAllowed {
        /// Offset of the text node or element that contains the reference.
        offset: u64,
        /// Entity name (truncated).
        name: String,
    },
    /// A character reference is malformed or names a character XML does not allow.
    #[error("invalid character reference &{reference}; at byte {offset}")]
    InvalidCharRef {
        /// Offset of the text node or element that contains the reference.
        offset: u64,
        /// Reference text without `&` and `;` (truncated).
        reference: String,
    },
    /// A literal character outside the XML 1.0 `Char` production was found.
    #[error("character U+{code:04X} is not allowed in XML (near byte {offset})")]
    InvalidChar {
        /// Offset of the text node or element that contains the character.
        offset: u64,
        /// Unicode scalar value.
        code: u32,
    },
    /// Elements are nested deeper than [`crate::Limits::max_depth`].
    #[error("element nesting deeper than {limit} at byte {offset}")]
    DepthLimitExceeded {
        /// Offset of the element that exceeded the limit.
        offset: u64,
        /// Configured limit.
        limit: u64,
    },
    /// The document has more elements than [`crate::Limits::max_elements`].
    #[error("more than {limit} elements (at byte {offset})")]
    ElementLimitExceeded {
        /// Offset of the element that exceeded the limit.
        offset: u64,
        /// Configured limit.
        limit: u64,
    },
    /// An element has more attributes than [`crate::Limits::max_attributes`].
    #[error("more than {limit} attributes on the element at byte {offset}")]
    AttributeLimitExceeded {
        /// Offset of the element.
        offset: u64,
        /// Configured limit.
        limit: u64,
    },
    /// An attribute value is longer than [`crate::Limits::max_attr_value_bytes`].
    #[error("attribute value longer than {limit} bytes on the element at byte {offset}")]
    AttributeValueTooLong {
        /// Offset of the element.
        offset: u64,
        /// Configured limit.
        limit: u64,
    },
    /// A text node is longer than [`crate::Limits::max_text_bytes`].
    #[error("text node longer than {limit} bytes at byte {offset}")]
    TextTooLong {
        /// Offset where the text node starts.
        offset: u64,
        /// Configured limit.
        limit: u64,
    },
    /// A namespace declaration has a value that cannot be a well-formed URI (for example a URI
    /// wrapped across lines). The file is treated as corrupted; we never guess.
    #[error("corrupted namespace URI {uri:?} on the element at byte {offset}")]
    CorruptedNamespace {
        /// Offset of the element.
        offset: u64,
        /// The rejected value (truncated).
        uri: String,
    },
    /// The input is not well-formed XML.
    #[error("malformed XML at byte {offset}: {message}")]
    Malformed {
        /// Best-known offset of the problem.
        offset: u64,
        /// Description of the problem.
        message: String,
    },
    /// A pull helper expected a different event.
    #[error("expected {expected} at byte {offset}, found {found}")]
    Unexpected {
        /// Offset of the event that was found.
        offset: u64,
        /// What the caller expected.
        expected: String,
        /// What was found.
        found: String,
    },
}

impl XmlError {
    /// Byte offset associated with the error, if any.
    pub fn offset(&self) -> Option<u64> {
        match self {
            Self::InputTooLarge { .. } => None,
            Self::InvalidUtf8 { offset }
            | Self::UnsupportedEncoding { offset, .. }
            | Self::UnsupportedVersion { offset, .. }
            | Self::DoctypeNotAllowed { offset }
            | Self::EntityNotAllowed { offset, .. }
            | Self::InvalidCharRef { offset, .. }
            | Self::InvalidChar { offset, .. }
            | Self::DepthLimitExceeded { offset, .. }
            | Self::ElementLimitExceeded { offset, .. }
            | Self::AttributeLimitExceeded { offset, .. }
            | Self::AttributeValueTooLong { offset, .. }
            | Self::TextTooLong { offset, .. }
            | Self::CorruptedNamespace { offset, .. }
            | Self::Malformed { offset, .. }
            | Self::Unexpected { offset, .. } => Some(*offset),
        }
    }
}

/// Copies at most [`MAX_ECHO_CHARS`] characters of untrusted text into an error message.
pub(crate) fn echo(text: &str) -> String {
    let mut out: String = text.chars().take(MAX_ECHO_CHARS).collect();
    if text.chars().nth(MAX_ECHO_CHARS).is_some() {
        out.push('…');
    }
    out
}
