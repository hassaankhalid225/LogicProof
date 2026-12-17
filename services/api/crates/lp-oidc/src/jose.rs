//! The JOSE subset a relying party needs: compact JWS parsing (RFC 7515), JWK sets (RFC 7517)
//! and signature verification with `ring` for the asymmetric algorithms of RFC 7518 §3.3–3.5
//! and RFC 8037 (`EdDSA` with Ed25519).
//!
//! Rules (OIDC-05 in `DESIGN_NOTES.md`):
//! - Only asymmetric algorithms exist in [`Alg`]; `none` and every `HS*` are refused at parsing,
//!   so a token can never be "verified" with a public key used as an HMAC secret.
//! - The key type must match the algorithm family (RSA for `RS*`/`PS*`, EC with the matching
//!   curve for `ES*`, OKP Ed25519 for `EdDSA`); a key's own `alg`, when present, must equal the
//!   token's; keys marked for another use than `sig` are skipped.
//! - Header parameters that would make the token carry or point to its own key (`jwk`, `jku`,
//!   `x5u`, `x5c`) or change the processing rules (`crit`) are refused.
//! - RSA keys shorter than 2048 bits are refused by `ring`'s `*_2048_8192_*` algorithms.

use base64ct::{Base64UrlUnpadded, Encoding as _};
use ring::signature;
use serde_json::Value;

/// Longest compact token accepted (bytes).
pub const MAX_TOKEN_BYTES: usize = 16 * 1024;
/// Most keys read from a JWK set.
pub const MAX_JWKS_KEYS: usize = 64;

/// A JWS signature algorithm this client can verify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Alg {
    /// RSASSA-PKCS1-v1_5 with SHA-256.
    Rs256,
    /// RSASSA-PKCS1-v1_5 with SHA-384.
    Rs384,
    /// RSASSA-PKCS1-v1_5 with SHA-512.
    Rs512,
    /// RSASSA-PSS with SHA-256.
    Ps256,
    /// RSASSA-PSS with SHA-384.
    Ps384,
    /// RSASSA-PSS with SHA-512.
    Ps512,
    /// ECDSA P-256 with SHA-256.
    Es256,
    /// ECDSA P-384 with SHA-384.
    Es384,
    /// Ed25519.
    EdDsa,
}

impl Alg {
    /// Every algorithm, in a fixed order.
    pub const ALL: [Self; 9] = [
        Self::Rs256,
        Self::Rs384,
        Self::Rs512,
        Self::Ps256,
        Self::Ps384,
        Self::Ps512,
        Self::Es256,
        Self::Es384,
        Self::EdDsa,
    ];

    /// The JOSE name (`RS256`, …).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Rs256 => "RS256",
            Self::Rs384 => "RS384",
            Self::Rs512 => "RS512",
            Self::Ps256 => "PS256",
            Self::Ps384 => "PS384",
            Self::Ps512 => "PS512",
            Self::Es256 => "ES256",
            Self::Es384 => "ES384",
            Self::EdDsa => "EdDSA",
        }
    }

    /// The algorithm with this JOSE name; `None` for `none`, `HS*` and anything unknown.
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.as_str() == s)
    }
}

/// A public key from a JWK set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicKey {
    /// RSA modulus and exponent (big-endian).
    Rsa {
        /// Modulus.
        n: Vec<u8>,
        /// Public exponent.
        e: Vec<u8>,
    },
    /// EC point, uncompressed (`0x04 || x || y`), and its curve.
    Ec {
        /// `P-256` or `P-384`.
        crv: &'static str,
        /// Uncompressed point.
        point: Vec<u8>,
    },
    /// Ed25519 public key (32 bytes).
    Ed25519(Vec<u8>),
}

/// One verification key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jwk {
    /// Key id.
    pub kid: Option<String>,
    /// The key's own `alg`, if given.
    pub alg: Option<String>,
    /// The key.
    pub key: PublicKey,
}

impl Jwk {
    /// `true` if this key may verify a token signed with `alg`.
    pub fn fits(&self, alg: Alg) -> bool {
        if self.alg.as_deref().is_some_and(|a| a != alg.as_str()) {
            return false;
        }
        match (&self.key, alg) {
            (PublicKey::Rsa { .. }, Alg::Rs256 | Alg::Rs384 | Alg::Rs512)
            | (PublicKey::Rsa { .. }, Alg::Ps256 | Alg::Ps384 | Alg::Ps512)
            | (PublicKey::Ed25519(_), Alg::EdDsa) => true,
            (PublicKey::Ec { crv, .. }, Alg::Es256) => *crv == "P-256",
            (PublicKey::Ec { crv, .. }, Alg::Es384) => *crv == "P-384",
            _ => false,
        }
    }
}

/// Errors of this module (no token content in the text).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JoseError {
    /// Not a compact JWS, bad base64url or JSON.
    Malformed(String),
    /// The header names an algorithm that is refused or not allowed here.
    Algorithm(String),
    /// A refused header parameter.
    Header(String),
    /// No key fits (`kid` unknown, or no key of the right type).
    NoKey,
    /// The signature does not verify.
    Signature,
}

impl std::fmt::Display for JoseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Malformed(m) => write!(f, "malformed token: {m}"),
            Self::Algorithm(a) => write!(f, "algorithm {a:?} is not allowed"),
            Self::Header(h) => write!(f, "header parameter {h:?} is not allowed"),
            Self::NoKey => f.write_str("no key of the identity provider fits the token"),
            Self::Signature => f.write_str("signature does not verify"),
        }
    }
}

/// Strict base64url without padding.
///
/// # Errors
/// Bad characters, padding or non-canonical trailing bits.
pub fn b64url_decode(s: &str) -> Result<Vec<u8>, JoseError> {
    Base64UrlUnpadded::decode_vec(s).map_err(|_| JoseError::Malformed("base64url".to_owned()))
}

/// base64url without padding.
pub fn b64url_encode(b: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(b)
}

/// A parsed, not yet verified, compact JWS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Jws {
    /// Algorithm from the header (already checked against the allow-list).
    pub alg: Alg,
    /// Key id from the header.
    pub kid: Option<String>,
    /// Decoded payload.
    pub payload: Vec<u8>,
    signing_input: String,
    signature: Vec<u8>,
}

/// Parses a compact JWS whose algorithm is in `allowed`.
///
/// # Errors
/// [`JoseError`] for anything but a well-formed token with an allowed algorithm.
pub fn parse(token: &str, allowed: &[Alg]) -> Result<Jws, JoseError> {
    if token.len() > MAX_TOKEN_BYTES {
        return Err(JoseError::Malformed("too long".to_owned()));
    }
    let mut parts = token.split('.');
    let (Some(h), Some(p), Some(s), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(JoseError::Malformed(
            "not three parts (JWE and JSON forms are not accepted)".to_owned(),
        ));
    };
    let header: Value = serde_json::from_slice(&b64url_decode(h)?)
        .map_err(|_| JoseError::Malformed("header JSON".to_owned()))?;
    let header = header
        .as_object()
        .ok_or_else(|| JoseError::Malformed("header is not an object".to_owned()))?;
    for refused in ["crit", "jku", "jwk", "x5u", "x5c", "b64", "zip", "enc"] {
        if header.contains_key(refused) {
            return Err(JoseError::Header(refused.to_owned()));
        }
    }
    // Explicit typing (RFC 8725 §2.8, §3.11): an ID token is a plain JWT (`typ` absent or
    // `JWT`; media types compare case-insensitively and may carry the `application/` prefix,
    // RFC 7515 §4.1.9). A token typed as something else, such as a JWT access token (`at+jwt`,
    // RFC 9068 §2.1) or a logout token, is refused (internal review OIDC-R-04).
    match header.get("typ") {
        None => {}
        Some(Value::String(t))
            if t.eq_ignore_ascii_case("JWT") || t.eq_ignore_ascii_case("application/jwt") => {}
        Some(_) => return Err(JoseError::Header("typ".to_owned())),
    }
    let alg_name = header
        .get("alg")
        .and_then(Value::as_str)
        .ok_or_else(|| JoseError::Malformed("no alg".to_owned()))?;
    let alg = Alg::parse(alg_name)
        .filter(|a| allowed.contains(a))
        .ok_or_else(|| JoseError::Algorithm(alg_name.chars().take(16).collect()))?;
    let kid = match header.get("kid") {
        None => None,
        Some(Value::String(k)) if k.len() <= 256 => Some(k.clone()),
        Some(_) => return Err(JoseError::Malformed("kid".to_owned())),
    };
    let payload = b64url_decode(p)?;
    let signature = b64url_decode(s)?;
    let signing_input = format!("{h}.{p}");
    Ok(Jws {
        alg,
        kid,
        payload,
        signing_input,
        signature,
    })
}

impl Jws {
    /// The keys of `jwks` that fit this token: by `kid` when the token has one, else every key
    /// of the right type.
    pub fn candidates<'a>(&self, jwks: &'a [Jwk]) -> Vec<&'a Jwk> {
        jwks.iter()
            .filter(|k| k.fits(self.alg))
            .filter(|k| match &self.kid {
                Some(kid) => k.kid.as_deref() == Some(kid.as_str()),
                None => true,
            })
            .collect()
    }

    /// Verifies the signature with the fitting key.
    ///
    /// # Errors
    /// [`JoseError::NoKey`] when no key fits, or when the token has no `kid` and more than one
    /// key fits (ambiguous); [`JoseError::Signature`] when it does not verify.
    pub fn verify(&self, jwks: &[Jwk]) -> Result<(), JoseError> {
        let c = self.candidates(jwks);
        let key = match c.as_slice() {
            [k] => *k,
            _ => return Err(JoseError::NoKey),
        };
        if verify_signature(
            self.alg,
            &key.key,
            self.signing_input.as_bytes(),
            &self.signature,
        ) {
            Ok(())
        } else {
            Err(JoseError::Signature)
        }
    }
}

/// Verifies `sig` over `msg` with `key` under `alg` (`false` also for a key of the wrong type).
pub fn verify_signature(alg: Alg, key: &PublicKey, msg: &[u8], sig: &[u8]) -> bool {
    match (alg, key) {
        (
            Alg::Rs256 | Alg::Rs384 | Alg::Rs512 | Alg::Ps256 | Alg::Ps384 | Alg::Ps512,
            PublicKey::Rsa { n, e },
        ) => {
            let params: &signature::RsaParameters = match alg {
                Alg::Rs256 => &signature::RSA_PKCS1_2048_8192_SHA256,
                Alg::Rs384 => &signature::RSA_PKCS1_2048_8192_SHA384,
                Alg::Rs512 => &signature::RSA_PKCS1_2048_8192_SHA512,
                Alg::Ps256 => &signature::RSA_PSS_2048_8192_SHA256,
                Alg::Ps384 => &signature::RSA_PSS_2048_8192_SHA384,
                _ => &signature::RSA_PSS_2048_8192_SHA512,
            };
            signature::RsaPublicKeyComponents { n, e }
                .verify(params, msg, sig)
                .is_ok()
        }
        (
            Alg::Es256,
            PublicKey::Ec {
                crv: "P-256",
                point,
            },
        ) => signature::UnparsedPublicKey::new(&signature::ECDSA_P256_SHA256_FIXED, point)
            .verify(msg, sig)
            .is_ok(),
        (
            Alg::Es384,
            PublicKey::Ec {
                crv: "P-384",
                point,
            },
        ) => signature::UnparsedPublicKey::new(&signature::ECDSA_P384_SHA384_FIXED, point)
            .verify(msg, sig)
            .is_ok(),
        (Alg::EdDsa, PublicKey::Ed25519(k)) => {
            signature::UnparsedPublicKey::new(&signature::ED25519, k)
                .verify(msg, sig)
                .is_ok()
        }
        _ => false,
    }
}

fn b64_field(o: &serde_json::Map<String, Value>, name: &str) -> Option<Vec<u8>> {
    o.get(name)
        .and_then(Value::as_str)
        .and_then(|s| b64url_decode(s).ok())
}

/// Reads a JWK set (`{"keys":[…]}`). Keys that are not for signatures, of an unknown type
/// (including symmetric `oct` keys) or malformed are skipped, not fatal: an identity provider
/// may publish encryption keys next to its signing keys.
///
/// # Errors
/// The document is not a JWK set, or has more than [`MAX_JWKS_KEYS`] keys.
pub fn parse_jwks(bytes: &[u8]) -> Result<Vec<Jwk>, JoseError> {
    let v: Value = serde_json::from_slice(bytes)
        .map_err(|_| JoseError::Malformed("JWK set is not JSON".to_owned()))?;
    let keys = v
        .get("keys")
        .and_then(Value::as_array)
        .ok_or_else(|| JoseError::Malformed("JWK set without \"keys\"".to_owned()))?;
    if keys.len() > MAX_JWKS_KEYS {
        return Err(JoseError::Malformed(format!(
            "JWK set with more than {MAX_JWKS_KEYS} keys"
        )));
    }
    Ok(keys.iter().filter_map(parse_jwk).collect())
}

fn parse_jwk(v: &Value) -> Option<Jwk> {
    let o = v.as_object()?;
    if o.get("use").is_some_and(|u| u.as_str() != Some("sig")) {
        return None;
    }
    if let Some(ops) = o.get("key_ops") {
        let ops = ops.as_array()?;
        if !ops.iter().any(|x| x.as_str() == Some("verify")) {
            return None;
        }
    }
    // Private parts never belong in a published set; such a key is not used.
    if o.contains_key("d") {
        return None;
    }
    let key = match o.get("kty")?.as_str()? {
        "RSA" => PublicKey::Rsa {
            n: b64_field(o, "n")?,
            e: b64_field(o, "e")?,
        },
        "EC" => {
            let (crv, len) = match o.get("crv")?.as_str()? {
                "P-256" => ("P-256", 32),
                "P-384" => ("P-384", 48),
                _ => return None,
            };
            let x = b64_field(o, "x")?;
            let y = b64_field(o, "y")?;
            if x.len() != len || y.len() != len {
                return None;
            }
            let mut point = Vec::with_capacity(1 + 2 * len);
            point.push(4);
            point.extend_from_slice(&x);
            point.extend_from_slice(&y);
            PublicKey::Ec { crv, point }
        }
        "OKP" => {
            if o.get("crv")?.as_str()? != "Ed25519" {
                return None;
            }
            let x = b64_field(o, "x")?;
            if x.len() != 32 {
                return None;
            }
            PublicKey::Ed25519(x)
        }
        _ => return None,
    };
    let kid = match o.get("kid") {
        None => None,
        Some(k) => Some(k.as_str()?.to_owned()),
    };
    let alg = match o.get("alg") {
        None => None,
        Some(a) => Some(a.as_str()?.to_owned()),
    };
    Some(Jwk { kid, alg, key })
}

#[cfg(test)]
#[allow(clippy::similar_names, reason = "tests")]
mod tests {
    use super::*;

    /// RFC 7515 Appendix A.2: the RS256 example (a published test vector).
    fn rfc7515_a2() -> (String, Vec<Jwk>) {
        let fx: Value = serde_json::from_str(lp_oidc_mock::RFC_TEST_KEYS).unwrap();
        let mut key = fx["rfc7515_a2_key"].clone();
        let o = key.as_object_mut().unwrap();
        for private in ["d", "p", "q", "dp", "dq", "qi"] {
            o.remove(private);
        }
        let jwks = serde_json::json!({ "keys": [key] });
        (
            fx["rfc7515_a2_jws"].as_str().unwrap().to_owned(),
            parse_jwks(jwks.to_string().as_bytes()).unwrap(),
        )
    }

    #[test]
    fn rfc7515_rs256_example_verifies() {
        let (token, jwks) = rfc7515_a2();
        let jws = parse(&token, &[Alg::Rs256]).unwrap();
        assert_eq!(jws.alg, Alg::Rs256);
        jws.verify(&jwks).unwrap();
        // One flipped signature bit fails.
        let mut bad = token.clone();
        let last = bad.pop().unwrap();
        bad.push(if last == 'w' { 'g' } else { 'w' });
        assert!(
            parse(&bad, &[Alg::Rs256])
                .and_then(|j| j.verify(&jwks))
                .is_err()
        );
        // RS256 not allowed here.
        assert_eq!(
            parse(&token, &[Alg::Es256]).unwrap_err(),
            JoseError::Algorithm("RS256".to_owned())
        );
    }

    fn token(header: &Value, payload: &[u8], sig: &[u8]) -> String {
        format!(
            "{}.{}.{}",
            b64url_encode(header.to_string().as_bytes()),
            b64url_encode(payload),
            b64url_encode(sig)
        )
    }

    #[test]
    fn none_and_hmac_are_refused() {
        for alg in ["none", "None", "HS256", "HS384", "HS512", "", "RS1"] {
            let t = token(&serde_json::json!({ "alg": alg }), b"{}", b"");
            assert!(
                matches!(parse(&t, &Alg::ALL), Err(JoseError::Algorithm(_))),
                "{alg}"
            );
        }
        let t = token(&serde_json::json!({}), b"{}", b"");
        assert!(parse(&t, &Alg::ALL).is_err());
    }

    #[test]
    fn embedded_keys_and_crit_are_refused() {
        for h in ["jwk", "jku", "x5u", "x5c", "crit", "b64"] {
            let t = token(&serde_json::json!({ "alg": "RS256", h: "x" }), b"{}", b"x");
            assert_eq!(
                parse(&t, &Alg::ALL).unwrap_err(),
                JoseError::Header(h.to_owned())
            );
        }
    }

    #[test]
    fn only_plain_jwt_typ_is_accepted() {
        // Internal review OIDC-R-04: explicit typing (RFC 8725 §3.11, RFC 9068 §2.1).
        for ok in ["JWT", "jwt", "application/jwt", "Application/JWT"] {
            let t = token(
                &serde_json::json!({ "alg": "RS256", "typ": ok }),
                b"{}",
                b"x",
            );
            assert!(parse(&t, &Alg::ALL).is_ok(), "{ok}");
        }
        let t = token(&serde_json::json!({ "alg": "RS256" }), b"{}", b"x");
        assert!(parse(&t, &Alg::ALL).is_ok(), "typ absent");
        for bad in [
            serde_json::json!("at+jwt"),
            serde_json::json!("application/at+jwt"),
            serde_json::json!("logout+jwt"),
            serde_json::json!("secevent+jwt"),
            serde_json::json!("JOSE"),
            serde_json::json!(""),
            serde_json::json!(1),
            serde_json::json!(null),
        ] {
            let t = token(
                &serde_json::json!({ "alg": "RS256", "typ": bad }),
                b"{}",
                b"x",
            );
            assert_eq!(
                parse(&t, &Alg::ALL).unwrap_err(),
                JoseError::Header("typ".to_owned()),
                "{bad}"
            );
        }
    }

    #[test]
    fn malformed_tokens() {
        for t in [
            "",
            "a.b",
            "a.b.c.d",
            "a.b.c.d.e",
            "!!.e30.e30",
            "e30.e30=.e30",
        ] {
            assert!(parse(t, &Alg::ALL).is_err(), "{t}");
        }
        assert!(parse(&"a".repeat(MAX_TOKEN_BYTES + 1), &Alg::ALL).is_err());
    }

    #[test]
    fn key_type_must_fit_the_algorithm() {
        let (token, jwks) = rfc7515_a2();
        // The RSA key with a declared alg of PS256 does not verify an RS256 token.
        let mut k = jwks[0].clone();
        k.alg = Some("PS256".to_owned());
        assert_eq!(
            parse(&token, &[Alg::Rs256]).unwrap().verify(&[k.clone()]),
            Err(JoseError::NoKey)
        );
        assert!(!k.fits(Alg::Es256) && !k.fits(Alg::EdDsa));
        // An RSA key cannot verify as EC even through the low-level function.
        assert!(!verify_signature(Alg::Es256, &jwks[0].key, b"x", b"y"));
        // Two fitting keys without kid: ambiguous.
        let two = vec![jwks[0].clone(), jwks[0].clone()];
        assert_eq!(
            parse(&token, &[Alg::Rs256]).unwrap().verify(&two),
            Err(JoseError::NoKey)
        );
    }

    #[test]
    fn jwks_parsing_skips_unusable_keys() {
        let set = serde_json::json!({ "keys": [
            { "kty": "oct", "k": "AAAA" },
            { "kty": "RSA", "use": "enc", "n": "AQAB", "e": "AQAB" },
            { "kty": "RSA", "n": "AQAB", "e": "AQAB", "d": "AQAB" },
            { "kty": "EC", "crv": "P-256", "x": "AQAB", "y": "AQAB" },
            { "kty": "OKP", "crv": "X25519", "x": b64url_encode(&[0; 32]) },
            { "kty": "OKP", "crv": "Ed25519", "x": b64url_encode(&[0; 32]), "kid": "ed" },
            { "kty": "RSA", "n": "AQAB", "e": "AQAB", "key_ops": ["encrypt"] },
            "nonsense"
        ]});
        let keys = parse_jwks(set.to_string().as_bytes()).unwrap();
        assert_eq!(keys.len(), 1);
        assert_eq!(keys[0].kid.as_deref(), Some("ed"));
        assert!(parse_jwks(b"[]").is_err());
        let many = serde_json::json!({ "keys": vec![serde_json::json!({}); MAX_JWKS_KEYS + 1] });
        assert!(parse_jwks(many.to_string().as_bytes()).is_err());
    }

    proptest::proptest! {
        /// Arbitrary input never panics the parser and never verifies without a key.
        #[test]
        fn parse_never_panics(s in "[A-Za-z0-9_.=-]{0,200}") {
            if let Ok(j) = parse(&s, &Alg::ALL) {
                proptest::prop_assert!(j.verify(&[]).is_err());
            }
        }
    }
}
