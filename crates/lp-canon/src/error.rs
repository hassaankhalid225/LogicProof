//! Error type.

/// Why a value cannot be represented in, or read as, canonical JSON.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CanonError {
    /// An integer outside ±(2^53−1). Such values must be encoded as strings (IR-30).
    #[error("integer {0} is outside the canonical range ±(2^53-1); encode it as a string")]
    IntegerOutOfRange(String),
    /// A floating-point number. Hashed documents never contain JSON floats (ADR-0005).
    #[error("floating-point number {0} is not allowed in canonical JSON (ADR-0005, IR-30)")]
    FloatNotAllowed(String),
    /// The input is not valid JSON.
    #[error("invalid JSON: {0}")]
    InvalidJson(String),
    /// A Rust value could not be converted to JSON (for example a map with non-string keys).
    #[error("cannot convert value to JSON: {0}")]
    Serialize(String),
    /// A digest string is not exactly 64 lowercase hexadecimal characters.
    #[error("invalid SHA-256 digest: expected 64 lowercase hexadecimal characters")]
    InvalidDigest,
}
