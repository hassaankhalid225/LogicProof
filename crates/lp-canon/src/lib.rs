//! Canonical JSON and SHA-256 content hashing for everything LogicProof hashes.
//!
//! This crate is the **single implementation** of "what bytes are hashed" for the analyzer,
//! the server, the CLI and the offline verifier (ADR-0005). Two independent implementations
//! would eventually disagree and break evidence verification.
//!
//! # Canonical JSON
//!
//! [`to_canonical_bytes`] follows the RFC 8785 JSON Canonicalization Scheme (JCS) for the
//! subset of JSON that LogicProof allows in hashed documents (`IR_SPEC.md` IR-28 to IR-30):
//!
//! - no whitespace between tokens;
//! - object members sorted by the **UTF-16 code units** of their names (RFC 8785 §3.2.3), not
//!   by UTF-8 bytes; the two orders differ for names with characters above U+FFFF;
//! - strings escaped as ECMAScript `JSON.stringify` does (RFC 8785 §3.2.2.2): `\"`, `\\`,
//!   `\b \t \n \f \r`, other C0 controls as lowercase `\u00hh`, everything else as-is;
//! - **no floating-point numbers**: only integers within ±(2^53−1) are allowed, so number
//!   formatting is plain decimal and identical to ECMAScript. Other numeric values (REAL bit
//!   patterns, TIME in nanoseconds, large integers) are strings, as defined in IR-30.
//!
//! The [`Value`] type cannot hold a float, and [`Value::from_json`] / [`to_value`] reject any
//! float or out-of-range integer instead of rounding it.
//!
//! # Hashes (`IR_SPEC.md` §11, IR-33)
//!
//! - Plain SHA-256 of raw bytes ([`sha256`]) for artefacts, CAS keys and files listed in an
//!   evidence-pack manifest, so anyone can recompute them with `sha256sum`.
//! - Domain-separated semantic hashes ([`semantic_hash`]):
//!   `SHA-256("LPIR/1" || 0x00 || kind || 0x00 || canonical_bytes)`, so a hash of one
//!   [`HashKind`] can never be mistaken for another.
//!
//! # Example
//!
//! ```
//! use lp_canon::{HashKind, Object, Value, semantic_hash, to_canonical_bytes};
//!
//! let mut doc = Object::new();
//! doc.insert("schema", "lp-result/1.0");
//! doc.insert("count", 3);
//! let bytes = to_canonical_bytes(&Value::Object(doc));
//! assert_eq!(bytes, br#"{"count":3,"schema":"lp-result/1.0"}"#);
//! let hash = semantic_hash(HashKind::Analysis, &bytes);
//! assert_eq!(hash.to_hex().len(), 64);
//! ```
#![forbid(unsafe_code)]
#![deny(clippy::float_arithmetic, clippy::float_cmp)]

mod error;
mod hash;
mod serialize;
mod value;

pub use error::CanonError;
pub use hash::{DOMAIN_PREFIX, HashKind, Sha256Digest, hash_value, semantic_hash, sha256};
pub use serialize::{is_canonical, to_canonical_bytes, to_canonical_string};
pub use value::{Int, Object, Value, to_value};
