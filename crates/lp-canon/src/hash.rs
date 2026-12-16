//! SHA-256 hashing: plain for artefacts, domain-separated for semantic hashes (IR-33).

use std::fmt;
use std::str::FromStr;

use sha2::{Digest as _, Sha256};

use crate::error::CanonError;
use crate::serialize::to_canonical_bytes;
use crate::value::Value;

/// Prefix of every semantic hash input: the ASCII bytes `LPIR/1` followed by a NUL byte.
///
/// Changing it, the separator or any [`HashKind`] string changes every semantic hash and
/// requires a new canonical-form version (`IR_SPEC.md` IR-35).
pub const DOMAIN_PREFIX: &[u8] = b"LPIR/1\x00";

/// The kinds of semantic hash (`IR_SPEC.md` §11). The string form is part of the hash input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[non_exhaustive]
pub enum HashKind {
    /// Sorted list of (normalised path, artefact SHA-256) of a snapshot (FR-008).
    Snapshot,
    /// Semantic form of one normalised op.
    Op,
    /// Noise-free semantic form of a network.
    NetworkSem,
    /// Presentation form of a network (rendering cache).
    NetworkPres,
    /// Semantic form of a unit (POU/type/data).
    UnitSem,
    /// Merkle root over the units, tasks and runtime groups of a project.
    ProjectSem,
    /// The canonical analysis output; the "analysis output hash" (EP-13, FR-042).
    Analysis,
    /// Canonical change-record binding document: what an approval is bound to, used for the
    /// stale-approval check (FR-053, FR-054; composition in ADR-0011).
    Record,
    /// Canonical audit-log entry including the previous entry's `entry_hash`, forming the
    /// hash chain (FR-065; composition in ADR-0010).
    AuditEntry,
    /// Canonical form of a loaded instruction catalogue (entries sorted by id, plus its
    /// version), so every output can name the exact catalogue content used (FR-015, IR-35).
    /// Added by `lp-catalog` (M2); not yet listed in `IR_SPEC.md` §11 (proposal).
    Catalogue,
    /// Canonical form of a safety-function register (`lp-safety`): what a mapping version
    /// is (PRD FR-024, EP-04), so approvals can bind to it. Added by `lp-safety` (M4); not yet
    /// listed in `IR_SPEC.md` §11 (proposal).
    SfRegister,
}

impl HashKind {
    /// Every kind, in declaration order.
    pub const ALL: [Self; 11] = [
        Self::Snapshot,
        Self::Op,
        Self::NetworkSem,
        Self::NetworkPres,
        Self::UnitSem,
        Self::ProjectSem,
        Self::Analysis,
        Self::Record,
        Self::AuditEntry,
        Self::Catalogue,
        Self::SfRegister,
    ];

    /// The kind string used inside the hash input. Never contains a NUL byte.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Snapshot => "snapshot",
            Self::Op => "op",
            Self::NetworkSem => "network.sem",
            Self::NetworkPres => "network.pres",
            Self::UnitSem => "unit.sem",
            Self::ProjectSem => "project.sem",
            Self::Analysis => "analysis",
            Self::Record => "record",
            Self::AuditEntry => "audit.entry",
            Self::Catalogue => "catalogue",
            Self::SfRegister => "sf.register",
        }
    }
}

impl fmt::Display for HashKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A SHA-256 digest. Its text form is 64 lowercase hexadecimal characters.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Sha256Digest([u8; 32]);

impl Sha256Digest {
    /// Wraps raw digest bytes.
    pub const fn from_bytes(bytes: [u8; 32]) -> Self {
        Self(bytes)
    }

    /// The raw digest bytes.
    pub const fn as_bytes(&self) -> &[u8; 32] {
        &self.0
    }

    /// Lowercase hexadecimal form.
    pub fn to_hex(&self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        let mut out = String::with_capacity(64);
        for byte in self.0 {
            out.push(char::from(HEX[usize::from(byte >> 4)]));
            out.push(char::from(HEX[usize::from(byte & 0x0f)]));
        }
        out
    }
}

impl fmt::Display for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_hex())
    }
}

impl fmt::Debug for Sha256Digest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "sha256:{}", self.to_hex())
    }
}

impl FromStr for Sha256Digest {
    type Err = CanonError;

    /// Parses exactly 64 **lowercase** hexadecimal characters, the only canonical form.
    fn from_str(s: &str) -> Result<Self, CanonError> {
        fn nibble(c: u8) -> Result<u8, CanonError> {
            match c {
                b'0'..=b'9' => Ok(c - b'0'),
                b'a'..=b'f' => Ok(c - b'a' + 10),
                _ => Err(CanonError::InvalidDigest),
            }
        }
        let bytes = s.as_bytes();
        if bytes.len() != 64 {
            return Err(CanonError::InvalidDigest);
        }
        let mut out = [0_u8; 32];
        for (i, pair) in bytes.chunks_exact(2).enumerate() {
            out[i] = (nibble(pair[0])? << 4) | nibble(pair[1])?;
        }
        Ok(Self(out))
    }
}

/// Plain SHA-256 of raw bytes (artefacts, CAS keys, evidence-pack files). Recomputable with
/// `sha256sum`.
pub fn sha256(bytes: &[u8]) -> Sha256Digest {
    Sha256Digest(Sha256::digest(bytes).into())
}

/// Domain-separated semantic hash over canonical bytes (`IR_SPEC.md` IR-33):
/// `SHA-256("LPIR/1" || 0x00 || kind || 0x00 || canonical_bytes)`.
pub fn semantic_hash(kind: HashKind, canonical_bytes: &[u8]) -> Sha256Digest {
    let mut hasher = Sha256::new();
    hasher.update(DOMAIN_PREFIX);
    hasher.update(kind.as_str().as_bytes());
    hasher.update([0_u8]);
    hasher.update(canonical_bytes);
    Sha256Digest(hasher.finalize().into())
}

/// Canonicalises `value` and returns its semantic hash of the given kind.
pub fn hash_value(kind: HashKind, value: &Value) -> Sha256Digest {
    semantic_hash(kind, &to_canonical_bytes(value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(d: Sha256Digest) -> String {
        d.to_hex()
    }

    /// Known-answer tests: FIPS 180-2 SHA-256 examples (one block, two blocks, one million
    /// times "a") and the empty message. Values cross-checked with Python `hashlib`.
    #[test]
    fn sha256_known_answers() {
        assert_eq!(
            hex(sha256(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(sha256(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            hex(sha256(
                b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
            )),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
        assert_eq!(
            hex(sha256(&vec![b'a'; 1_000_000])),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    /// Known answers for the domain-separation scheme, computed independently with Python:
    /// `hashlib.sha256(b"LPIR/1\x00" + kind + b"\x00" + data).hexdigest()`.
    #[test]
    fn semantic_hash_known_answers() {
        assert_eq!(
            hex(semantic_hash(HashKind::Analysis, b"{}")),
            "51a240d6ba8c8fd2ef5ec3f97e6bb9f9e7473822c8cdc734c87c13c6b0ff1875"
        );
        assert_eq!(
            hex(semantic_hash(HashKind::UnitSem, b"abc")),
            "2863642e45bd836b367416c7dd5513786c1bf13f2e6beb0241cb520e30dcc30a"
        );
        assert_eq!(
            hex(semantic_hash(HashKind::Snapshot, b"[]")),
            "311dbe5aee892e45928be2bad1b500c5c51f44988eb436f95f750d2869a5db08"
        );
        assert_eq!(
            hex(semantic_hash(HashKind::Record, b"{}")),
            "120bc2070fa149082d37e822f89e681fedfa74bc749a1aa6d86060555f5a53d2"
        );
        assert_eq!(
            hex(semantic_hash(HashKind::AuditEntry, b"{}")),
            "a3e4a0e28091056f63ba0aeaf41fb4647c221ab619a07b098c56094350a12bef"
        );
        assert_eq!(
            hex(semantic_hash(HashKind::Catalogue, b"{}")),
            "895b21f7b27f9f9505a021a033c9ac4322289affc34bb5ab5915d3b2ba41fdea"
        );
        assert_eq!(
            hex(semantic_hash(HashKind::SfRegister, b"{}")),
            "216ed50cbd61f4ea35529f4daabc986f0dd00e62beea6779809d9ee1684e6dfb"
        );
    }

    /// The kind strings are part of every hash; this pins them to `IR_SPEC.md` §11.
    #[test]
    fn kind_strings_match_ir_spec() {
        let strings: Vec<&str> = HashKind::ALL.iter().map(|k| k.as_str()).collect();
        assert_eq!(
            strings,
            [
                "snapshot",
                "op",
                "network.sem",
                "network.pres",
                "unit.sem",
                "project.sem",
                "analysis",
                "record",
                "audit.entry",
                "catalogue",
                "sf.register",
            ]
        );
    }

    #[test]
    fn semantic_hash_equals_plain_hash_of_prefixed_input() {
        let mut manual = DOMAIN_PREFIX.to_vec();
        manual.extend_from_slice(b"op\x00[1]");
        assert_eq!(semantic_hash(HashKind::Op, b"[1]"), sha256(&manual));
    }

    #[test]
    fn kinds_are_domain_separated() {
        let mut seen = std::collections::BTreeSet::new();
        for kind in HashKind::ALL {
            assert!(!kind.as_str().contains('\0'));
            assert!(
                seen.insert(semantic_hash(kind, b"same bytes")),
                "{kind} collides"
            );
        }
        assert!(!seen.contains(&sha256(b"same bytes")));
    }

    #[test]
    fn hex_round_trip_and_strict_parsing() {
        let d = sha256(b"abc");
        assert_eq!(d.to_hex().parse::<Sha256Digest>(), Ok(d));
        assert_eq!(format!("{d:?}"), format!("sha256:{d}"));
        let upper = d.to_hex().to_uppercase();
        assert_eq!(
            upper.parse::<Sha256Digest>(),
            Err(CanonError::InvalidDigest)
        );
        assert_eq!(
            "abc".parse::<Sha256Digest>(),
            Err(CanonError::InvalidDigest)
        );
        assert_eq!(
            "g".repeat(64).parse::<Sha256Digest>(),
            Err(CanonError::InvalidDigest)
        );
    }

    #[test]
    fn hash_value_hashes_canonical_bytes() {
        let value: Value = [("b", 1), ("a", 2)]
            .into_iter()
            .collect::<crate::Object>()
            .into();
        assert_eq!(
            hash_value(HashKind::Analysis, &value),
            semantic_hash(HashKind::Analysis, br#"{"a":2,"b":1}"#)
        );
    }
}
