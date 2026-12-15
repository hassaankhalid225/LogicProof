//! Parser errors with stable codes. They become `lp-ir` diagnostics with a source span.

/// A problem found while reading SD text: a stable code (`sd.*`), a message and a byte range.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SdError {
    pub code: &'static str,
    pub message: String,
    pub start: usize,
    pub end: usize,
}

impl SdError {
    pub fn new(code: &'static str, message: impl Into<String>, start: usize, end: usize) -> Self {
        Self {
            code,
            message: message.into(),
            start,
            end: end.max(start),
        }
    }
}
