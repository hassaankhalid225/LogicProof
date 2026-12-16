//! Ed25519 keys: PEM files (PKCS#8 private key, `SubjectPublicKeyInfo` public key), key ids and
//! the [`Signer`] trait (ADR-0009 decisions 3 and 4; ADR-0021 D-01).
//!
//! The key file formats are the ones `openssl genpkey -algorithm ed25519` writes and
//! `openssl pkey -pubout` reads (RFC 8410), so a third party can verify with standard tools.
//! Key id = SHA-256 of the DER `SubjectPublicKeyInfo` (ADR-0009 decision 4), lowercase hex.

use std::fmt;

use ed25519_dalek::{Signer as _, SigningKey, VerifyingKey};
use lp_canon::{Sha256Digest, sha256};
use zeroize::Zeroizing;

use crate::EvidenceError;
use crate::base64;

/// DER prefix of an RFC 8410 Ed25519 `OneAsymmetricKey` (PKCS#8 v1) with a 32-byte seed:
/// `SEQUENCE { INTEGER 0, SEQUENCE { OID 1.3.101.112 }, OCTET STRING { OCTET STRING (32) } }`.
const PKCS8_PREFIX: [u8; 16] = [
    0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20,
];

/// DER prefix of an RFC 8410 Ed25519 `SubjectPublicKeyInfo`:
/// `SEQUENCE { SEQUENCE { OID 1.3.101.112 }, BIT STRING (0 unused bits, 32 bytes) }`.
const SPKI_PREFIX: [u8; 12] = [
    0x30, 0x2a, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x03, 0x21, 0x00,
];

const PRIVATE_LABEL: &str = "PRIVATE KEY";
const PUBLIC_LABEL: &str = "PUBLIC KEY";

fn pem(label: &str, der: &[u8]) -> String {
    let b64 = base64::encode(der);
    let mut out = format!("-----BEGIN {label}-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(&String::from_utf8_lossy(line));
        out.push('\n');
    }
    out.push_str("-----END ");
    out.push_str(label);
    out.push_str("-----\n");
    out
}

/// The DER bytes inside one PEM block with the given label. Accepts LF or CRLF line ends and
/// a trailing newline; nothing else may surround the block.
fn unpem(label: &str, text: &str) -> Result<Zeroizing<Vec<u8>>, EvidenceError> {
    let bad = |m: &str| EvidenceError::Key(format!("not an Ed25519 {label} PEM file: {m}"));
    let lines: Vec<&str> = text
        .lines()
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
        .collect();
    let begin = format!("-----BEGIN {label}-----");
    let end = format!("-----END {label}-----");
    let (Some(first), Some(last)) = (lines.first(), lines.last()) else {
        return Err(bad("empty"));
    };
    if *first != begin || *last != end || lines.len() < 3 {
        return Err(bad("missing or wrong BEGIN/END line"));
    }
    let mut b64 = Zeroizing::new(String::new());
    for l in &lines[1..lines.len() - 1] {
        b64.push_str(l);
    }
    base64::decode(&b64)
        .map(Zeroizing::new)
        .map_err(|e| bad(&e))
}

/// An Ed25519 public key that is a valid curve point.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PublicKey {
    key: VerifyingKey,
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey(keyid {})", self.key_id())
    }
}

impl PublicKey {
    /// From the 32 raw key bytes.
    ///
    /// # Errors
    /// [`EvidenceError::Key`] if the bytes are not a valid Ed25519 point encoding.
    pub fn from_raw(bytes: &[u8; 32]) -> Result<Self, EvidenceError> {
        VerifyingKey::from_bytes(bytes)
            .map(|key| Self { key })
            .map_err(|_| EvidenceError::Key("not a valid Ed25519 public key".to_owned()))
    }

    /// Parses a `-----BEGIN PUBLIC KEY-----` PEM file (RFC 8410 `SubjectPublicKeyInfo`).
    ///
    /// # Errors
    /// [`EvidenceError::Key`] for anything but an Ed25519 public key in that form.
    pub fn from_pem(text: &str) -> Result<Self, EvidenceError> {
        let der = unpem(PUBLIC_LABEL, text)?;
        let raw = der
            .strip_prefix(&SPKI_PREFIX)
            .and_then(|r| <[u8; 32]>::try_from(r).ok())
            .ok_or_else(|| {
                EvidenceError::Key("not an Ed25519 SubjectPublicKeyInfo (RFC 8410)".to_owned())
            })?;
        Self::from_raw(&raw)
    }

    /// The 32 raw key bytes.
    pub fn to_raw(&self) -> [u8; 32] {
        self.key.to_bytes()
    }

    /// DER `SubjectPublicKeyInfo`.
    pub fn spki_der(&self) -> Vec<u8> {
        let mut der = SPKI_PREFIX.to_vec();
        der.extend_from_slice(&self.to_raw());
        der
    }

    /// PEM text of the public key.
    pub fn to_pem(&self) -> String {
        pem(PUBLIC_LABEL, &self.spki_der())
    }

    /// Key id: SHA-256 of the DER `SubjectPublicKeyInfo` (ADR-0009 decision 4).
    pub fn key_id_digest(&self) -> Sha256Digest {
        sha256(&self.spki_der())
    }

    /// Key id as lowercase hex.
    pub fn key_id(&self) -> String {
        self.key_id_digest().to_hex()
    }

    /// Strict Ed25519 verification (`verify_strict`: rejects small-order keys and
    /// non-canonical signatures, ADR-0009 decision 3).
    pub fn verify(&self, message: &[u8], signature: &[u8]) -> bool {
        let Ok(sig) = <[u8; 64]>::try_from(signature) else {
            return false;
        };
        let sig = ed25519_dalek::Signature::from_bytes(&sig);
        self.key.verify_strict(message, &sig).is_ok()
    }
}

/// Something that signs evidence: a local key file now (`FileSigner`), a PKCS#11 token or the
/// `lp-server` signing module later (ADR-0021 D-01, D-04). It signs only the bytes it is given
/// (DSSE PAE); building what is signed stays in this crate.
pub trait Signer {
    /// The public key that verifies this signer's signatures.
    fn public_key(&self) -> PublicKey;

    /// Signs `message` (Ed25519, deterministic per RFC 8032).
    ///
    /// # Errors
    /// [`EvidenceError::Sign`] if the signing device fails.
    fn sign(&self, message: &[u8]) -> Result<[u8; 64], EvidenceError>;
}

/// A signer that holds an Ed25519 private key read from a PKCS#8 PEM file. The key bytes are
/// wiped on drop; `Debug` never prints them.
pub struct FileSigner {
    key: SigningKey,
}

impl fmt::Debug for FileSigner {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "FileSigner(keyid {}, private key not shown)",
            self.public_key().key_id()
        )
    }
}

impl FileSigner {
    /// Parses a `-----BEGIN PRIVATE KEY-----` PEM file (RFC 8410 PKCS#8 v1, unencrypted).
    ///
    /// # Errors
    /// [`EvidenceError::Key`] for anything else (encrypted PKCS#8, other algorithms, PKCS#8 v2
    /// with an embedded public key). The message never contains key material.
    pub fn from_pem(text: &str) -> Result<Self, EvidenceError> {
        let der = unpem(PRIVATE_LABEL, text)?;
        let seed = der
            .strip_prefix(&PKCS8_PREFIX)
            .and_then(|r| <[u8; 32]>::try_from(r).ok())
            .map(Zeroizing::new)
            .ok_or_else(|| {
                EvidenceError::Key(
                    "not an unencrypted Ed25519 PKCS#8 private key (RFC 8410)".to_owned(),
                )
            })?;
        Ok(Self {
            key: SigningKey::from_bytes(&seed),
        })
    }

    /// A signer from a 32-byte seed (tests and key generation).
    pub fn from_seed(seed: &[u8; 32]) -> Self {
        Self {
            key: SigningKey::from_bytes(seed),
        }
    }

    /// PEM text of the private key. The caller must write it only to a file readable by its
    /// owner (the CLI uses mode 0600 on Unix) and never log it.
    pub fn to_pem(&self) -> Zeroizing<String> {
        let seed = Zeroizing::new(self.key.to_bytes());
        let mut der = Zeroizing::new(PKCS8_PREFIX.to_vec());
        der.extend_from_slice(seed.as_ref());
        Zeroizing::new(pem(PRIVATE_LABEL, &der))
    }

    /// A new key from the operating system's random number generator.
    ///
    /// # Errors
    /// [`EvidenceError::Key`] if the OS has no randomness available.
    pub fn generate() -> Result<Self, EvidenceError> {
        let mut seed = Zeroizing::new([0_u8; 32]);
        getrandom::fill(seed.as_mut())
            .map_err(|e| EvidenceError::Key(format!("no OS randomness: {e}")))?;
        Ok(Self::from_seed(&seed))
    }
}

impl Signer for FileSigner {
    fn public_key(&self) -> PublicKey {
        PublicKey {
            key: self.key.verifying_key(),
        }
    }

    fn sign(&self, message: &[u8]) -> Result<[u8; 64], EvidenceError> {
        Ok(self.key.sign(message).to_bytes())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// RFC 8032 §7.1 TEST 1.
    const SEED: [u8; 32] = [
        0x9d, 0x61, 0xb1, 0x9d, 0xef, 0xfd, 0x5a, 0x60, 0xba, 0x84, 0x4a, 0xf4, 0x92, 0xec, 0x2c,
        0xc4, 0x44, 0x49, 0xc5, 0x69, 0x7b, 0x32, 0x69, 0x19, 0x70, 0x3b, 0xac, 0x03, 0x1c, 0xae,
        0x7f, 0x60,
    ];
    const PUBLIC: &str = "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a";
    const SIG: &str = "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b";

    fn hex(b: &[u8]) -> String {
        b.iter().fold(String::new(), |mut s, x| {
            use std::fmt::Write as _;
            let _ = write!(s, "{x:02x}");
            s
        })
    }

    #[test]
    fn rfc8032_test_1() {
        let s = FileSigner::from_seed(&SEED);
        assert_eq!(hex(&s.public_key().to_raw()), PUBLIC);
        let sig = s.sign(b"").unwrap();
        assert_eq!(hex(&sig), SIG);
        assert!(s.public_key().verify(b"", &sig));
        assert!(!s.public_key().verify(b"x", &sig));
        assert!(!s.public_key().verify(b"", &sig[..63]));
    }

    #[test]
    fn pem_round_trip_and_openssl_layout() {
        let s = FileSigner::from_seed(&SEED);
        let pem = s.to_pem();
        assert!(pem.starts_with("-----BEGIN PRIVATE KEY-----\nMC4CAQAwBQYDK2VwBCIEI"));
        let back = FileSigner::from_pem(&pem).unwrap();
        assert_eq!(back.public_key(), s.public_key());
        let pubpem = s.public_key().to_pem();
        assert!(pubpem.starts_with("-----BEGIN PUBLIC KEY-----\nMCowBQYDK2VwAyEA"));
        assert_eq!(PublicKey::from_pem(&pubpem).unwrap(), s.public_key());
        let crlf = pubpem.replace('\n', "\r\n");
        assert_eq!(PublicKey::from_pem(&crlf).unwrap(), s.public_key());
        assert_eq!(s.public_key().key_id().len(), 64);
    }

    #[test]
    fn rejects_wrong_key_files() {
        let s = FileSigner::from_seed(&SEED);
        let pubpem = s.public_key().to_pem();
        assert!(FileSigner::from_pem(&pubpem).is_err());
        assert!(PublicKey::from_pem(&s.to_pem()).is_err());
        assert!(PublicKey::from_pem("").is_err());
        assert!(PublicKey::from_pem(&format!("junk\n{pubpem}")).is_err());
        // A different OID (X25519, 1.3.101.110) is refused.
        let x25519 = pubpem.replace("MCowBQYDK2VwAyEA", "MCowBQYDK2VuAyEA");
        assert!(PublicKey::from_pem(&x25519).is_err());
    }

    #[test]
    fn debug_never_prints_key_material() {
        let s = FileSigner::from_seed(&SEED);
        let d = format!("{s:?}");
        assert!(!d.contains("9d61"), "{d}");
        assert!(d.contains("not shown"));
    }

    #[test]
    fn generated_keys_differ() {
        let a = FileSigner::generate().unwrap();
        let b = FileSigner::generate().unwrap();
        assert_ne!(a.public_key(), b.public_key());
    }
}
