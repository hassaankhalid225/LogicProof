//! ID-token claim checks (`OpenID` Connect Core 1.0 §3.1.3.7, steps 2–5 and 9–13), after the
//! signature has been verified (`jose`). OIDC-06 in `DESIGN_NOTES.md`.

use serde_json::{Map, Value};

/// Largest clock skew tolerated (seconds), whatever the configuration says.
pub const MAX_CLOCK_SKEW_SECS: u64 = 300;
/// Oldest `iat` accepted (seconds before now, plus the skew): the token comes straight from the
/// token endpoint, so it is fresh.
pub const MAX_TOKEN_AGE_SECS: u64 = 600;

/// What the token must say.
#[derive(Debug, Clone, Copy)]
pub struct Expect<'a> {
    /// The configured issuer (exact match).
    pub issuer: &'a str,
    /// This client's id: the only audience trusted.
    pub client_id: &'a str,
    /// The nonce sent in the authentication request.
    pub nonce: &'a str,
    /// Now (Unix seconds).
    pub now: u64,
    /// Tolerated clock skew (seconds, at most [`MAX_CLOCK_SKEW_SECS`]).
    pub skew: u64,
}

/// The checked claims LogicProof uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdClaims {
    /// Issuer.
    pub iss: String,
    /// Subject (stable, unique within the issuer).
    pub sub: String,
    /// Time of the end-user authentication at the provider, if given.
    pub auth_time: Option<u64>,
    /// Issued at.
    pub iat: u64,
    /// Display hints only (never used to identify or authorise): `name`.
    pub name: Option<String>,
    /// Display hint: `preferred_username`.
    pub preferred_username: Option<String>,
    /// Display hint: `email`.
    pub email: Option<String>,
}

/// Why a token's claims were refused. The text names the claim, never its value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClaimError {
    /// Payload is not a JSON object.
    Malformed,
    /// `iss` differs from the configured issuer.
    Issuer,
    /// `aud` does not contain the client id, or contains another audience.
    Audience,
    /// `azp` is present and is not the client id.
    AuthorizedParty,
    /// `exp` passed.
    Expired,
    /// `iat` missing, in the future or too old; or `nbf` in the future.
    IssuedAt,
    /// `nonce` missing or different.
    Nonce,
    /// `sub` missing or unusable.
    Subject,
    /// A date claim is not a number.
    Date(&'static str),
}

impl ClaimError {
    /// Stable short name for logs and the audit trail.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Malformed => "claims-malformed",
            Self::Issuer => "iss",
            Self::Audience => "aud",
            Self::AuthorizedParty => "azp",
            Self::Expired => "exp",
            Self::IssuedAt => "iat",
            Self::Nonce => "nonce",
            Self::Subject => "sub",
            Self::Date(c) => c,
        }
    }
}

impl std::fmt::Display for ClaimError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "ID token claim check failed: {}", self.code())
    }
}

/// A `NumericDate` (RFC 7519 §2): a non-negative number of seconds; fractions are cut.
fn date(o: &Map<String, Value>, name: &'static str) -> Result<Option<u64>, ClaimError> {
    match o.get(name) {
        None => Ok(None),
        Some(Value::Number(n)) => {
            if let Some(u) = n.as_u64() {
                return Ok(Some(u));
            }
            match n.as_f64() {
                #[allow(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "checked finite, non-negative and below 2^53 first"
                )]
                Some(f) if f.is_finite() && (0.0..9_007_199_254_740_992.0).contains(&f) => {
                    Ok(Some(f as u64))
                }
                _ => Err(ClaimError::Date(name)),
            }
        }
        Some(_) => Err(ClaimError::Date(name)),
    }
}

/// Bidirectional-text controls (Unicode UAX #9: LRM, RLM, ALM, LRE…RLO, LRI…PDI) and
/// invisible separators. In a display hint they can make a name or address shown to an
/// administrator read differently from its characters (internal review OIDC-R-07).
fn is_spoofing_char(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{2028}'..='\u{202E}'
            | '\u{2060}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

/// A display hint: a short string without control, bidirectional or invisible characters,
/// else nothing.
fn hint(o: &Map<String, Value>, name: &str) -> Option<String> {
    o.get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| {
            !s.is_empty()
                && s.chars().count() <= 200
                && !s.chars().any(|c| c.is_control() || is_spoofing_char(c))
        })
        .map(str::to_owned)
}

/// Checks the claims of a verified ID token.
///
/// # Errors
/// The first [`ClaimError`] found, in the order of OIDC Core §3.1.3.7.
pub fn validate(payload: &[u8], e: &Expect<'_>) -> Result<IdClaims, ClaimError> {
    let skew = e.skew.min(MAX_CLOCK_SKEW_SECS);
    let v: Value = serde_json::from_slice(payload).map_err(|_| ClaimError::Malformed)?;
    let o = v.as_object().ok_or(ClaimError::Malformed)?;
    // Step 2: iss exactly.
    let iss = o
        .get("iss")
        .and_then(Value::as_str)
        .ok_or(ClaimError::Issuer)?;
    if iss != e.issuer {
        return Err(ClaimError::Issuer);
    }
    // Step 3: aud contains the client id; no other (untrusted) audience.
    let aud: Vec<&str> = match o.get("aud") {
        Some(Value::String(s)) => vec![s.as_str()],
        Some(Value::Array(a)) => a
            .iter()
            .map(|x| x.as_str().ok_or(ClaimError::Audience))
            .collect::<Result<_, _>>()?,
        _ => return Err(ClaimError::Audience),
    };
    if aud.is_empty() || aud.iter().any(|a| *a != e.client_id) {
        return Err(ClaimError::Audience);
    }
    // Steps 4–5: azp, when present, is the client id.
    match o.get("azp") {
        None => {}
        Some(Value::String(a)) if a == e.client_id => {}
        Some(_) => return Err(ClaimError::AuthorizedParty),
    }
    // Step 9: exp in the future (with skew).
    let exp = date(o, "exp")?.ok_or(ClaimError::Expired)?;
    if e.now >= exp.saturating_add(skew) {
        return Err(ClaimError::Expired);
    }
    // Step 10: iat neither in the future nor too old; nbf (RFC 7519 §4.1.5) passed.
    let iat = date(o, "iat")?.ok_or(ClaimError::IssuedAt)?;
    if iat > e.now.saturating_add(skew)
        || e.now.saturating_sub(iat) > MAX_TOKEN_AGE_SECS.saturating_add(skew)
    {
        return Err(ClaimError::IssuedAt);
    }
    if date(o, "nbf")?.is_some_and(|nbf| nbf > e.now.saturating_add(skew)) {
        return Err(ClaimError::IssuedAt);
    }
    // Step 11: nonce equal (constant time).
    let nonce = o
        .get("nonce")
        .and_then(Value::as_str)
        .ok_or(ClaimError::Nonce)?;
    if !lp_auth::constant_time_eq(nonce.as_bytes(), e.nonce.as_bytes()) {
        return Err(ClaimError::Nonce);
    }
    // sub: present, at most 255 bytes, no control characters (OIDC Core §2).
    let sub = o
        .get("sub")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty() && s.len() <= 255 && !s.chars().any(char::is_control))
        .ok_or(ClaimError::Subject)?;
    // Step 13: auth_time read here; its freshness is checked by the caller that asked for it.
    let auth_time = date(o, "auth_time")?;
    Ok(IdClaims {
        iss: iss.to_owned(),
        sub: sub.to_owned(),
        auth_time,
        iat,
        name: hint(o, "name"),
        preferred_username: hint(o, "preferred_username"),
        email: hint(o, "email"),
    })
}

#[cfg(test)]
#[allow(clippy::similar_names, reason = "tests")]
mod tests {
    use super::*;
    use serde_json::json;

    const NOW: u64 = 1_800_000_000;

    fn expect() -> Expect<'static> {
        Expect {
            issuer: "https://idp.example/realms/plant",
            client_id: "logicproof",
            nonce: "n-123",
            now: NOW,
            skew: 60,
        }
    }

    fn good() -> Value {
        json!({
            "iss": "https://idp.example/realms/plant",
            "sub": "248289761001",
            "aud": "logicproof",
            "exp": NOW + 300,
            "iat": NOW - 5,
            "nonce": "n-123",
            "auth_time": NOW - 10,
            "name": "Ada Example",
            "preferred_username": "ada",
        })
    }

    fn check(v: &Value) -> Result<IdClaims, ClaimError> {
        validate(v.to_string().as_bytes(), &expect())
    }

    fn with(k: &str, val: Value) -> Value {
        let mut v = good();
        v[k] = val;
        v
    }

    fn without(k: &str) -> Value {
        let mut v = good();
        v.as_object_mut().unwrap().remove(k);
        v
    }

    #[test]
    fn happy_path() {
        let c = check(&good()).unwrap();
        assert_eq!(c.sub, "248289761001");
        assert_eq!(c.auth_time, Some(NOW - 10));
        assert_eq!(c.preferred_username.as_deref(), Some("ada"));
        assert!(c.email.is_none());
        // Array audience with only us, azp = us, fractional dates.
        let mut v = with("aud", json!(["logicproof"]));
        v["azp"] = json!("logicproof");
        v["exp"] = json!(1_800_000_300.5);
        assert!(check(&v).is_ok());
    }

    #[test]
    fn each_rule() {
        assert_eq!(
            check(&with("iss", json!("https://idp.example/realms/other"))),
            Err(ClaimError::Issuer)
        );
        assert_eq!(
            check(&with("iss", json!("https://idp.example/realms/plant/"))),
            Err(ClaimError::Issuer)
        );
        assert_eq!(check(&without("iss")), Err(ClaimError::Issuer));
        assert_eq!(
            check(&with("aud", json!("someone-else"))),
            Err(ClaimError::Audience)
        );
        assert_eq!(
            check(&with("aud", json!(["logicproof", "other"]))),
            Err(ClaimError::Audience)
        );
        assert_eq!(check(&with("aud", json!([]))), Err(ClaimError::Audience));
        assert_eq!(check(&with("aud", json!([1]))), Err(ClaimError::Audience));
        assert_eq!(check(&without("aud")), Err(ClaimError::Audience));
        assert_eq!(
            check(&with("azp", json!("other"))),
            Err(ClaimError::AuthorizedParty)
        );
        assert_eq!(
            check(&with("exp", json!(NOW - 61))),
            Err(ClaimError::Expired)
        );
        assert!(
            check(&with("exp", json!(NOW - 59))).is_ok(),
            "within the skew"
        );
        assert_eq!(check(&without("exp")), Err(ClaimError::Expired));
        assert_eq!(
            check(&with("exp", json!("tomorrow"))),
            Err(ClaimError::Date("exp"))
        );
        assert_eq!(check(&with("exp", json!(-1))), Err(ClaimError::Date("exp")));
        assert_eq!(
            check(&with("iat", json!(NOW + 61))),
            Err(ClaimError::IssuedAt)
        );
        assert_eq!(
            check(&with("iat", json!(NOW - MAX_TOKEN_AGE_SECS - 61))),
            Err(ClaimError::IssuedAt)
        );
        assert_eq!(check(&without("iat")), Err(ClaimError::IssuedAt));
        assert_eq!(
            check(&with("nbf", json!(NOW + 61))),
            Err(ClaimError::IssuedAt)
        );
        assert_eq!(
            check(&with("nonce", json!("n-124"))),
            Err(ClaimError::Nonce)
        );
        assert_eq!(check(&without("nonce")), Err(ClaimError::Nonce));
        assert_eq!(check(&with("sub", json!(""))), Err(ClaimError::Subject));
        assert_eq!(
            check(&with("sub", json!("a".repeat(256)))),
            Err(ClaimError::Subject)
        );
        assert_eq!(
            check(&with("sub", json!("a\u{0}b"))),
            Err(ClaimError::Subject)
        );
        assert_eq!(check(&without("sub")), Err(ClaimError::Subject));
        assert_eq!(validate(b"[]", &expect()), Err(ClaimError::Malformed));
        assert_eq!(check(&with("name", json!("a\nb"))).unwrap().name, None);
    }

    #[test]
    fn spoofing_hints_are_dropped() {
        // Internal review OIDC-R-07: a right-to-left override would make the hint read
        // differently in the administrator's list of sign-in requests.
        for bad in [
            "Ada\u{202E}elpmaxE",
            "ad\u{200B}a",
            "\u{2066}ada\u{2069}",
            "a\u{FEFF}",
        ] {
            let c = check(&with("name", json!(bad))).unwrap();
            assert!(c.name.is_none(), "{bad:?}");
        }
        let c = check(&with("name", json!("Ada Überprüfung"))).unwrap();
        assert_eq!(c.name.as_deref(), Some("Ada Überprüfung"));
    }

    #[test]
    fn skew_is_capped() {
        let mut e = expect();
        e.skew = 10_000;
        let v = with("exp", json!(NOW - MAX_CLOCK_SKEW_SECS - 1));
        assert_eq!(
            validate(v.to_string().as_bytes(), &e),
            Err(ClaimError::Expired)
        );
    }

    proptest::proptest! {
        /// A token whose exp lies more than the skew in the past is always refused.
        #[test]
        fn expired_is_always_refused(age in 61u64..1_000_000) {
            proptest::prop_assert_eq!(check(&with("exp", json!(NOW - age))), Err(ClaimError::Expired));
        }

        /// Any audience list with a foreign member is refused.
        #[test]
        fn foreign_audience_is_refused(other in "[a-z]{1,12}") {
            proptest::prop_assume!(other != "logicproof");
            proptest::prop_assert_eq!(check(&with("aud", json!(["logicproof", other]))), Err(ClaimError::Audience));
        }
    }
}
