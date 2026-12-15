//! Error type. Every error is fatal: a catalogue that does not validate is not used (fail
//! closed).

/// Why a catalogue cannot be loaded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CatalogueError {
    /// A file is larger than [`MAX_FILE_BYTES`](crate::MAX_FILE_BYTES).
    #[error("{file}: {size} bytes exceeds the limit of {limit} bytes")]
    TooLarge {
        /// File name.
        file: String,
        /// Size in bytes.
        size: usize,
        /// Limit in bytes.
        limit: usize,
    },
    /// A file is not valid JSON for the schema (syntax, unknown field, unknown value, wrong
    /// type, duplicate field, number out of range, trailing data).
    #[error("{file}: {message}")]
    Parse {
        /// File name.
        file: String,
        /// Parser message (with line and column).
        message: String,
    },
    /// The manifest and the supplied files do not match.
    #[error("{0}")]
    Files(String),
    /// A manifest-level rule is violated.
    #[error("manifest: {0}")]
    Manifest(String),
    /// An entry violates a rule.
    #[error("entry {id}: {message}")]
    Entry {
        /// Entry id (or `<file>#<index>` if the id itself is invalid).
        id: String,
        /// What is wrong.
        message: String,
    },
    /// The content cannot be canonicalised for hashing.
    #[error("canonical form: {0}")]
    Canon(String),
}
