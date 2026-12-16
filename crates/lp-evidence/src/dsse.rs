//! DSSE envelopes (ADR-0009 decision 1): `{"payload", "payloadType", "signatures":[{"keyid",
//! "sig"}]}`, payload and signature in standard Base64, signature over
//! `PAE(payloadType, payload)`.
//!
//! Our envelope files are the canonical JSON of the envelope, with no trailing newline
//! (EV-06), so exactly one byte string is a valid file for a given signed payload.

use lp_canon::{Object, Value, to_canonical_bytes};

use crate::EvidenceError;
use crate::base64;
use crate::json::{Fields, parse_canonical};
use crate::keys::{PublicKey, Signer};

/// DSSE payload type of an in-toto statement.
pub const PAYLOAD_TYPE_IN_TOTO: &str = "application/vnd.in-toto+json";

/// DSSE pre-authentication encoding:
/// `"DSSEv1" SP LEN(type) SP type SP LEN(body) SP body`, lengths as ASCII decimal byte counts.
pub fn pae(payload_type: &str, payload: &[u8]) -> Vec<u8> {
    let mut out = format!(
        "DSSEv1 {} {} {} ",
        payload_type.len(),
        payload_type,
        payload.len()
    )
    .into_bytes();
    out.extend_from_slice(payload);
    out
}

/// One envelope signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnvelopeSignature {
    /// Key id (SHA-256 of the signer's `SubjectPublicKeyInfo`, hex).
    pub keyid: String,
    /// Raw signature bytes.
    pub sig: Vec<u8>,
}

/// A DSSE envelope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Envelope {
    /// Payload type.
    pub payload_type: String,
    /// Raw payload bytes.
    pub payload: Vec<u8>,
    /// Signatures.
    pub signatures: Vec<EnvelopeSignature>,
}

impl Envelope {
    /// Signs `payload` with one signer.
    ///
    /// # Errors
    /// The signer's error.
    pub fn sign(
        payload_type: &str,
        payload: Vec<u8>,
        signer: &dyn Signer,
    ) -> Result<Self, EvidenceError> {
        let sig = signer.sign(&pae(payload_type, &payload))?;
        Ok(Self {
            payload_type: payload_type.to_owned(),
            payload,
            signatures: vec![EnvelopeSignature {
                keyid: signer.public_key().key_id(),
                sig: sig.to_vec(),
            }],
        })
    }

    /// The canonical JSON value.
    pub fn to_value(&self) -> Value {
        let mut o = Object::new();
        o.insert("payload", base64::encode(&self.payload));
        o.insert("payloadType", self.payload_type.as_str());
        o.insert(
            "signatures",
            Value::Array(
                self.signatures
                    .iter()
                    .map(|s| {
                        let mut x = Object::new();
                        x.insert("keyid", s.keyid.as_str());
                        x.insert("sig", base64::encode(&s.sig));
                        Value::Object(x)
                    })
                    .collect(),
            ),
        );
        Value::Object(o)
    }

    /// The envelope file bytes: canonical JSON, no trailing newline.
    pub fn to_bytes(&self) -> Vec<u8> {
        to_canonical_bytes(&self.to_value())
    }

    /// Parses envelope file bytes strictly: canonical JSON, exactly the DSSE members, strict
    /// Base64.
    ///
    /// # Errors
    /// [`EvidenceError::Format`] naming the first problem.
    pub fn parse(bytes: &[u8]) -> Result<Self, EvidenceError> {
        let v = parse_canonical(bytes, "envelope")?;
        let mut f = Fields::new(&v, "envelope")?;
        let payload = base64::decode(f.str("payload")?)
            .map_err(|e| EvidenceError::Format(format!("envelope.payload: {e}")))?;
        let payload_type = f.str("payloadType")?.to_owned();
        let mut signatures = Vec::new();
        for (i, s) in f.array("signatures")?.iter().enumerate() {
            let ctx = format!("envelope.signatures[{i}]");
            let mut g = Fields::new(s, &ctx)?;
            let keyid = g.str("keyid")?.to_owned();
            let sig = base64::decode(g.str("sig")?)
                .map_err(|e| EvidenceError::Format(format!("{ctx}.sig: {e}")))?;
            g.done()?;
            signatures.push(EnvelopeSignature { keyid, sig });
        }
        f.done()?;
        Ok(Self {
            payload_type,
            payload,
            signatures,
        })
    }

    /// Checks that the envelope has exactly one signature, by `trusted`, valid over the PAE.
    ///
    /// # Errors
    /// A message saying which part failed.
    pub fn verify(&self, trusted: &PublicKey) -> Result<(), String> {
        let [s] = self.signatures.as_slice() else {
            return Err(format!(
                "expected exactly one signature, found {}",
                self.signatures.len()
            ));
        };
        if s.keyid != trusted.key_id() {
            return Err(format!(
                "signed with key {}, not with the trusted key {}",
                s.keyid,
                trusted.key_id()
            ));
        }
        if trusted.verify(&pae(&self.payload_type, &self.payload), &s.sig) {
            Ok(())
        } else {
            Err("the Ed25519 signature does not match the envelope content".to_owned())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::FileSigner;

    #[test]
    fn pae_matches_the_dsse_protocol_example() {
        // DSSE protocol.md test vector: PAE("http://example.com/HelloWorld", "hello world").
        assert_eq!(
            pae("http://example.com/HelloWorld", b"hello world"),
            b"DSSEv1 29 http://example.com/HelloWorld 11 hello world".to_vec()
        );
    }

    #[test]
    fn sign_parse_verify() {
        let k = FileSigner::from_seed(&[7; 32]);
        let e = Envelope::sign(PAYLOAD_TYPE_IN_TOTO, b"{}".to_vec(), &k).unwrap();
        let bytes = e.to_bytes();
        let back = Envelope::parse(&bytes).unwrap();
        assert_eq!(back, e);
        assert!(back.verify(&k.public_key()).is_ok());
        let other = FileSigner::from_seed(&[8; 32]);
        assert!(back.verify(&other.public_key()).is_err());
        let mut two = back.clone();
        two.signatures.push(two.signatures[0].clone());
        assert!(two.verify(&k.public_key()).is_err());
        let mut with_nl = bytes.clone();
        with_nl.push(b'\n');
        assert!(Envelope::parse(&with_nl).is_err());
    }
}
