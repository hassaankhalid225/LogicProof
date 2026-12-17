//! The relying party: discovery (or static endpoints), the authorization request with PKCE
//! S256, `state` and `nonce`, the code exchange, ID-token verification against the cached JWK
//! set, and the RP-initiated logout URL. OIDC-01..OIDC-10 in `DESIGN_NOTES.md`.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use serde_json::Value;
use zeroize::Zeroizing;

use crate::claims::{self, Expect, IdClaims};
use crate::config::{ClientAuth, SsoConfig};
use crate::http::{HttpClient, Response, Trust};
use crate::jose::{self, Alg, Jwk};
use crate::url::{self, Url};

/// Seconds a sign-on may take from the redirect to the callback.
pub const FLOW_TTL_SECS: u64 = 10 * 60;
/// Sign-ons in progress kept at most; the oldest go first.
pub const MAX_FLOWS: usize = 10_000;
/// The discovery document and the JWK set are refreshed after this many seconds.
pub const CACHE_TTL_SECS: u64 = 60 * 60;
/// A JWK set is fetched again for an unknown key id at most this often (seconds).
pub const JWKS_MIN_REFRESH_SECS: u64 = 60;
/// After a failed discovery, the next attempt waits this long (seconds).
pub const DISCOVERY_RETRY_SECS: u64 = 10;
/// Re-authentication for an approval must be this recent at the provider (ADR-0011: 5 min).
pub const REAUTH_MAX_AGE_SECS: u64 = 5 * 60;
/// Largest response accepted from the provider (bytes).
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;
/// Longest authorization code accepted from the callback.
pub const MAX_CODE_BYTES: usize = 4096;

/// Why a sign-on was started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Purpose {
    /// Sign in (no session yet).
    Login,
    /// Link the provider identity to the signed-in local account.
    Link {
        /// The signed-in person.
        actor_id: String,
        /// SHA-256 key of the session that asked (`lp_auth::session_key`).
        session_key: String,
    },
    /// Fresh sign-in at the provider before an approval (`prompt=login`, `max_age=0`).
    Reauth {
        /// The signed-in person.
        actor_id: String,
        /// SHA-256 key of the session that asked.
        session_key: String,
    },
}

impl Purpose {
    /// `login`, `link` or `reauth`.
    pub const fn as_str(&self) -> &'static str {
        match self {
            Self::Login => "login",
            Self::Link { .. } => "link",
            Self::Reauth { .. } => "reauth",
        }
    }
}

/// A sign-on in progress (held only by this server, keyed by the SHA-256 of `state`).
#[derive(Debug, Clone)]
pub struct Flow {
    /// Why it was started.
    pub purpose: Purpose,
    /// When (Unix seconds).
    pub started: u64,
    nonce: Zeroizing<String>,
    verifier: Zeroizing<String>,
    binding_key: String,
}

/// Where to send the browser, and the browser-binding value for the short-lived cookie.
#[derive(Debug, Clone)]
pub struct Begin {
    /// The provider's authorization URL with all parameters.
    pub authorization_url: String,
    /// Random value for the `lp_sso` cookie; the callback must present it (binds the flow to
    /// the browser that started it, so a stolen or injected callback URL is refused).
    pub binding: String,
}

/// A verified identity from the provider.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    /// `iss`.
    pub issuer: String,
    /// `sub`.
    pub subject: String,
    /// `auth_time`, if given.
    pub auth_time: Option<u64>,
    /// Display hints from the token (never used to identify).
    pub name: Option<String>,
    /// Display hint.
    pub preferred_username: Option<String>,
    /// Display hint.
    pub email: Option<String>,
    /// The ID token, kept in memory with the session as `id_token_hint` for RP-initiated
    /// logout only. Never logged or stored on disk.
    pub id_token: Zeroizing<String>,
}

/// A refusal with a stable code for the client and a detail for the server log. Neither
/// contains a token, code, secret or nonce.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OidcError {
    /// Stable code (`sso.unavailable`, `sso.state`, `sso.token`, `sso.id-token`,
    /// `sso.reauth-stale`).
    pub code: &'static str,
    /// Short reason for the audit trail (`signature`, `aud`, `nonce`, `kid`, …).
    pub reason: String,
    /// Detail for the server log.
    pub detail: String,
}

impl OidcError {
    fn new(code: &'static str, reason: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            code,
            reason: reason.into(),
            detail: detail.into(),
        }
    }
}

impl std::fmt::Display for OidcError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}): {}", self.code, self.reason, self.detail)
    }
}

/// Provider metadata in use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Metadata {
    /// Authorization endpoint.
    pub authorization_endpoint: Url,
    /// Token endpoint.
    pub token_endpoint: Url,
    /// JWK set URL (absent when a JWK file is configured and the document has none).
    pub jwks_uri: Option<Url>,
    /// RP-initiated logout endpoint.
    pub end_session_endpoint: Option<Url>,
}

#[derive(Debug, Default)]
struct Cache {
    meta: Option<(Metadata, u64)>,
    /// Last discovery attempt (started), successful or not.
    meta_tried_at: Option<u64>,
    jwks: Vec<Jwk>,
    jwks_at: Option<u64>,
    jwks_tried_at: Option<u64>,
    flows: BTreeMap<String, Flow>,
}

/// The relying party for one configured provider.
pub struct OidcClient {
    cfg: SsoConfig,
    issuer: Url,
    redirect: Url,
    algs: Vec<Alg>,
    secret: Option<Zeroizing<String>>,
    http: HttpClient,
    cache: Mutex<Cache>,
}

impl std::fmt::Debug for OidcClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OidcClient")
            .field("issuer", &self.cfg.issuer)
            .field("client_id", &self.cfg.client_id)
            .finish_non_exhaustive()
    }
}

fn sha256_hex(s: &str) -> String {
    use std::fmt::Write as _;
    let d = ring::digest::digest(&ring::digest::SHA256, s.as_bytes());
    d.as_ref()
        .iter()
        .fold(String::with_capacity(64), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn random_b64(n: usize) -> Result<String, OidcError> {
    let mut b = vec![0u8; n];
    ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut b)
        .map_err(|_| OidcError::new("sso.unavailable", "random", "OS random source failed"))?;
    Ok(jose::b64url_encode(&b))
}

/// The PKCE S256 challenge of a verifier (RFC 7636 §4.2).
pub fn pkce_challenge(verifier: &str) -> String {
    jose::b64url_encode(ring::digest::digest(&ring::digest::SHA256, verifier.as_bytes()).as_ref())
}

impl OidcClient {
    /// Builds the client from a checked configuration: reads the client secret and the CA file.
    /// Makes no network call (discovery happens at the first sign-in).
    ///
    /// # Errors
    /// A message naming the problem (never a secret).
    pub fn new(cfg: SsoConfig, callback_path: &str) -> Result<Self, String> {
        cfg.check(callback_path)?;
        let issuer = Url::https(&cfg.issuer).map_err(|e| format!("sso.issuer: {e}"))?;
        let redirect = Url::https_or_loopback_http(&cfg.redirect_uri)
            .map_err(|e| format!("sso.redirect_uri: {e}"))?;
        let algs = cfg.algorithms()?;
        let secret = match &cfg.client_secret_file {
            Some(p) => Some(crate::config::read_secret_file(p)?),
            None => None,
        };
        let trust = match &cfg.ca_file {
            None => Trust::System,
            Some(p) => {
                let pem = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
                Trust::Only(pem_certificates(&pem).map_err(|e| format!("{}: {e}", p.display()))?)
            }
        };
        let mut allowed = vec![issuer.authority()];
        allowed.extend(cfg.extra_authorities()?);
        if let Some(e) = &cfg.endpoints {
            for u in [Some(&e.token_endpoint), e.jwks_uri.as_ref()]
                .into_iter()
                .flatten()
            {
                allowed.push(Url::https(u)?.authority());
            }
        }
        allowed.sort();
        allowed.dedup();
        let http = HttpClient::new(
            &trust,
            Duration::from_secs(cfg.timeout_secs),
            MAX_RESPONSE_BYTES,
            allowed,
        )
        .map_err(|e| format!("sso: {e}"))?;
        Ok(Self {
            cfg,
            issuer,
            redirect,
            algs,
            secret,
            http,
            cache: Mutex::new(Cache::default()),
        })
    }

    /// The configuration.
    pub fn config(&self) -> &SsoConfig {
        &self.cfg
    }

    fn lock(&self) -> MutexGuard<'_, Cache> {
        self.cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn unavailable(detail: impl Into<String>) -> OidcError {
        OidcError::new("sso.unavailable", "provider", detail)
    }

    /// The metadata: static, cached, or fetched by discovery.
    ///
    /// # Errors
    /// `sso.unavailable` when discovery fails or the document breaks a rule.
    pub async fn metadata(&self, now: u64) -> Result<Metadata, OidcError> {
        if let Some(e) = &self.cfg.endpoints {
            let parse = |s: &str| Url::https(s).map_err(Self::unavailable);
            return Ok(Metadata {
                authorization_endpoint: parse(&e.authorization_endpoint)?,
                token_endpoint: parse(&e.token_endpoint)?,
                jwks_uri: e.jwks_uri.as_deref().map(parse).transpose()?,
                end_session_endpoint: e.end_session_endpoint.as_deref().map(parse).transpose()?,
            });
        }
        {
            let mut c = self.lock();
            if let Some((m, at)) = &c.meta
                && now.saturating_sub(*at) < CACHE_TTL_SECS
            {
                return Ok(m.clone());
            }
            // One discovery attempt per DISCOVERY_RETRY_SECS, however many sign-ins start at
            // the same time: anyone can call the sign-in route, so it must not turn into one
            // outbound request each (internal review OIDC-R-06). Meanwhile a stale document is
            // used; without one the sign-in is refused.
            if c.meta_tried_at
                .is_some_and(|t| now.saturating_sub(t) < DISCOVERY_RETRY_SECS)
            {
                return match &c.meta {
                    Some((m, _)) => Ok(m.clone()),
                    None => Err(Self::unavailable(
                        "discovery is in progress or failed moments ago; not retried yet",
                    )),
                };
            }
            c.meta_tried_at = Some(now);
        }
        match self.discover().await {
            Ok(m) => {
                let mut c = self.lock();
                c.meta = Some((m.clone(), now));
                Ok(m)
            }
            Err(e) => {
                let c = self.lock();
                // A stale document is still used while the provider is unreachable.
                if let Some((m, _)) = &c.meta {
                    return Ok(m.clone());
                }
                Err(e)
            }
        }
    }

    async fn discover(&self) -> Result<Metadata, OidcError> {
        let base = self.cfg.issuer.trim_end_matches('/');
        let url = Url::https(&format!("{base}/.well-known/openid-configuration"))
            .map_err(Self::unavailable)?;
        let r = self
            .http
            .get(&url)
            .await
            .map_err(|e| Self::unavailable(format!("discovery: {e}")))?;
        let doc = json_ok(&r).map_err(|e| Self::unavailable(format!("discovery: {e}")))?;
        // OIDC Discovery §4.3: the document's issuer is the configured one, exactly.
        if doc.get("issuer").and_then(Value::as_str) != Some(self.cfg.issuer.as_str()) {
            return Err(Self::unavailable(
                "discovery: the document's issuer differs from sso.issuer (OIDC Discovery 4.3)",
            ));
        }
        let endpoint = |name: &str, required: bool| -> Result<Option<Url>, OidcError> {
            match doc.get(name).and_then(Value::as_str) {
                None if required => Err(Self::unavailable(format!("discovery: no {name}"))),
                None => Ok(None),
                Some(s) => {
                    let u = Url::https(s)
                        .map_err(|e| Self::unavailable(format!("discovery: {name}: {e}")))?;
                    if !self.http.allows(&u) {
                        return Err(Self::unavailable(format!(
                            "discovery: {name} is on {}, which is not the issuer's host; list it in sso.extra_hosts if it belongs to the provider",
                            u.authority()
                        )));
                    }
                    Ok(Some(u))
                }
            }
        };
        let authorization_endpoint = endpoint("authorization_endpoint", true)?
            .ok_or_else(|| Self::unavailable("discovery: no authorization_endpoint"))?;
        let token_endpoint = endpoint("token_endpoint", true)?
            .ok_or_else(|| Self::unavailable("discovery: no token_endpoint"))?;
        let jwks_uri = endpoint("jwks_uri", self.cfg.jwks_file.is_none())?;
        let end_session_endpoint = endpoint("end_session_endpoint", false)?;
        // RFC 8414 §2: a provider that lists its PKCE methods must list S256.
        if let Some(m) = doc
            .get("code_challenge_methods_supported")
            .and_then(Value::as_array)
            && !m.iter().any(|x| x.as_str() == Some("S256"))
        {
            return Err(Self::unavailable(
                "discovery: the provider does not offer PKCE S256 (code_challenge_methods_supported)",
            ));
        }
        Ok(Metadata {
            authorization_endpoint,
            token_endpoint,
            jwks_uri,
            end_session_endpoint,
        })
    }

    /// Starts a sign-on: returns the authorization URL and the browser binding.
    ///
    /// # Errors
    /// `sso.unavailable` (discovery or the random source failed).
    pub async fn begin(&self, purpose: Purpose, now: u64) -> Result<Begin, OidcError> {
        let meta = self.metadata(now).await?;
        let state = random_b64(32)?;
        let nonce = Zeroizing::new(random_b64(32)?);
        let verifier = Zeroizing::new(random_b64(48)?);
        let binding = random_b64(32)?;
        let mut scope = String::from("openid");
        for s in &self.cfg.extra_scopes {
            scope.push(' ');
            scope.push_str(s);
        }
        let challenge = pkce_challenge(&verifier);
        let mut params: Vec<(&str, &str)> = vec![
            ("response_type", "code"),
            ("client_id", &self.cfg.client_id),
            ("redirect_uri", self.redirect.as_str()),
            ("scope", &scope),
            ("state", &state),
            ("nonce", &nonce),
            ("code_challenge", &challenge),
            ("code_challenge_method", "S256"),
        ];
        if matches!(purpose, Purpose::Reauth { .. }) {
            // OIDC Core §3.1.2.1: the provider must authenticate the user again.
            params.push(("prompt", "login"));
            params.push(("max_age", "0"));
        }
        let authorization_url = meta.authorization_endpoint.with_query(&params);
        let flow = Flow {
            purpose,
            started: now,
            nonce,
            verifier,
            binding_key: sha256_hex(&binding),
        };
        let mut c = self.lock();
        c.flows
            .retain(|_, f| now.saturating_sub(f.started) < FLOW_TTL_SECS);
        while c.flows.len() >= MAX_FLOWS {
            // Anyone can start a sign-in flow, but only a signed-in person a link or a
            // re-authentication. So a flood of sign-in starts evicts sign-in flows first and
            // can never push out an approver's pending re-authentication (internal review
            // OIDC-R-02). Among flows of the same kind the oldest goes.
            let oldest = c
                .flows
                .iter()
                .min_by_key(|(k, f)| (!matches!(f.purpose, Purpose::Login), f.started, *k))
                .map(|(k, _)| k.clone());
            match oldest {
                Some(k) => {
                    c.flows.remove(&k);
                }
                None => break,
            }
        }
        c.flows.insert(sha256_hex(&state), flow);
        Ok(Begin {
            authorization_url,
            binding,
        })
    }

    /// Takes the flow of a callback (single use: a second callback with the same `state` is
    /// refused). The `binding` cookie must be the one set when the flow started.
    ///
    /// # Errors
    /// `sso.state`: unknown, replayed or expired `state`, or another browser.
    pub fn take_flow(
        &self,
        state: &str,
        binding: Option<&str>,
        now: u64,
    ) -> Result<Flow, OidcError> {
        if state.is_empty() || state.len() > 256 {
            return Err(OidcError::new(
                "sso.state",
                "state",
                "missing or oversized state",
            ));
        }
        let flow = self
            .lock()
            .flows
            .remove(&sha256_hex(state))
            .ok_or_else(|| OidcError::new("sso.state", "state", "unknown or already used state"))?;
        if now.saturating_sub(flow.started) >= FLOW_TTL_SECS {
            return Err(OidcError::new(
                "sso.state",
                "expired",
                "the sign-on took longer than 10 minutes",
            ));
        }
        let ok = binding.is_some_and(|b| {
            lp_auth::constant_time_eq(sha256_hex(b).as_bytes(), flow.binding_key.as_bytes())
        });
        if !ok {
            return Err(OidcError::new(
                "sso.state",
                "binding",
                "the callback came to another browser than the one that started the sign-on",
            ));
        }
        Ok(flow)
    }

    /// Exchanges the code and verifies the ID token for `flow`.
    ///
    /// # Errors
    /// `sso.unavailable`, `sso.token` (the provider refused the code, e.g. a wrong PKCE
    /// verifier), `sso.id-token` (signature, algorithm, key or claims), `sso.reauth-stale`
    /// (a re-authentication without a fresh `auth_time`).
    pub async fn finish(&self, flow: &Flow, code: &str, now: u64) -> Result<Identity, OidcError> {
        if code.is_empty()
            || code.len() > MAX_CODE_BYTES
            || !code.bytes().all(|b| b.is_ascii_graphic())
        {
            return Err(OidcError::new(
                "sso.token",
                "code",
                "missing or malformed authorization code",
            ));
        }
        let meta = self.metadata(now).await?;
        let id_token = Zeroizing::new(self.redeem(&meta, code, &flow.verifier).await?);
        let claims = self.verify(&meta, &id_token, &flow.nonce, now).await?;
        if matches!(flow.purpose, Purpose::Reauth { .. }) {
            check_reauth(claims.auth_time, flow.started, now, self.skew())?;
        }
        Ok(Identity {
            issuer: claims.iss,
            subject: claims.sub,
            auth_time: claims.auth_time,
            name: claims.name,
            preferred_username: claims.preferred_username,
            email: claims.email,
            id_token,
        })
    }

    fn skew(&self) -> u64 {
        self.cfg.clock_skew_secs.min(claims::MAX_CLOCK_SKEW_SECS)
    }

    async fn redeem(
        &self,
        meta: &Metadata,
        code: &str,
        verifier: &str,
    ) -> Result<String, OidcError> {
        let mut params: Vec<(&str, &str)> = vec![
            ("grant_type", "authorization_code"),
            ("code", code),
            ("redirect_uri", self.redirect.as_str()),
            ("code_verifier", verifier),
        ];
        let secret = self.secret.as_deref().map_or("", String::as_str);
        let basic;
        let mut headers: Vec<(&str, &str)> = Vec::new();
        match self.cfg.client_auth {
            ClientAuth::ClientSecretBasic => {
                let pair = Zeroizing::new(format!(
                    "{}:{}",
                    url::form_encode(&self.cfg.client_id),
                    url::form_encode(secret)
                ));
                basic = Zeroizing::new(format!(
                    "Basic {}",
                    <base64ct::Base64 as base64ct::Encoding>::encode_string(pair.as_bytes())
                ));
                headers.push(("Authorization", basic.as_str()));
            }
            ClientAuth::ClientSecretPost => {
                params.push(("client_id", &self.cfg.client_id));
                params.push(("client_secret", secret));
            }
            ClientAuth::None => params.push(("client_id", &self.cfg.client_id)),
        }
        let body = Zeroizing::new(url::form_body(&params));
        let r = self
            .http
            .post_form(&meta.token_endpoint, &headers, &body)
            .await
            .map_err(|e| Self::unavailable(format!("token endpoint: {e}")))?;
        if r.status != 200 {
            // Only the OAuth error code is logged (RFC 6749 §5.2), never the body.
            let err = serde_json::from_slice::<Value>(&r.body)
                .ok()
                .and_then(|v| v.get("error").and_then(Value::as_str).map(sanitize))
                .unwrap_or_else(|| "none".to_owned());
            return Err(OidcError::new(
                "sso.token",
                format!("token-endpoint:{err}"),
                format!("token endpoint answered {} (error {err:?})", r.status),
            ));
        }
        let doc = json_ok(&r).map_err(|e| OidcError::new("sso.token", "token-response", e))?;
        doc.get("id_token")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                OidcError::new(
                    "sso.token",
                    "no-id-token",
                    "token response without id_token",
                )
            })
    }

    /// Verifies an ID token: allowed algorithm, a fitting key of the provider (refetching the
    /// JWK set once for an unknown key id, OIDC-07), the signature, then the claims.
    async fn verify(
        &self,
        meta: &Metadata,
        token: &str,
        nonce: &str,
        now: u64,
    ) -> Result<IdClaims, OidcError> {
        let bad = |reason: &str, d: String| OidcError::new("sso.id-token", reason, d);
        let jws = jose::parse(token, &self.algs).map_err(|e| {
            let reason = match &e {
                jose::JoseError::Algorithm(_) => "alg",
                jose::JoseError::Header(_) => "header",
                _ => "malformed",
            };
            bad(reason, e.to_string())
        })?;
        let keys = self.keys_for(meta, &jws, now).await?;
        jws.verify(&keys).map_err(|e| {
            let reason = match e {
                jose::JoseError::NoKey => "kid",
                _ => "signature",
            };
            bad(reason, e.to_string())
        })?;
        claims::validate(
            &jws.payload,
            &Expect {
                issuer: self.issuer.as_str(),
                client_id: &self.cfg.client_id,
                nonce,
                now,
                skew: self.skew(),
            },
        )
        .map_err(|e| bad(e.code(), e.to_string()))
    }

    async fn keys_for(
        &self,
        meta: &Metadata,
        jws: &jose::Jws,
        now: u64,
    ) -> Result<Vec<Jwk>, OidcError> {
        let refresh = {
            let mut c = self.lock();
            let fresh = c
                .jwks_at
                .is_some_and(|t| now.saturating_sub(t) < CACHE_TTL_SECS);
            if fresh && !jws.candidates(&c.jwks).is_empty() {
                return Ok(c.jwks.clone());
            }
            // Stale cache: refresh. Unknown key id in a fresh cache: refresh at most once a
            // minute (key rotation), so forged key ids cannot make the server hammer the IdP.
            let may = !fresh
                || c.jwks_tried_at
                    .is_none_or(|t| now.saturating_sub(t) >= JWKS_MIN_REFRESH_SECS);
            if may {
                c.jwks_tried_at = Some(now);
            }
            may
        };
        if refresh {
            match self.fetch_jwks(meta).await {
                Ok(keys) => {
                    let mut c = self.lock();
                    c.jwks = keys;
                    c.jwks_at = Some(now);
                }
                Err(e) => {
                    if self.lock().jwks.is_empty() {
                        return Err(e);
                    }
                }
            }
        }
        Ok(self.lock().jwks.clone())
    }

    async fn fetch_jwks(&self, meta: &Metadata) -> Result<Vec<Jwk>, OidcError> {
        let bytes = if let Some(p) = &self.cfg.jwks_file {
            let b =
                std::fs::read(p).map_err(|e| Self::unavailable(format!("{}: {e}", p.display())))?;
            if b.len() > MAX_RESPONSE_BYTES {
                return Err(Self::unavailable(format!(
                    "{}: larger than 1 MiB",
                    p.display()
                )));
            }
            b
        } else {
            let u = meta
                .jwks_uri
                .as_ref()
                .ok_or_else(|| Self::unavailable("no jwks_uri"))?;
            let r = self
                .http
                .get(u)
                .await
                .map_err(|e| Self::unavailable(format!("JWK set: {e}")))?;
            if r.status != 200 || !r.is_json() {
                return Err(Self::unavailable(format!(
                    "JWK set: status {} or not JSON",
                    r.status
                )));
            }
            r.body
        };
        jose::parse_jwks(&bytes).map_err(|e| Self::unavailable(format!("JWK set: {e}")))
    }

    /// The RP-initiated logout URL (`OpenID` Connect RP-Initiated Logout 1.0 §2), if the
    /// provider advertises an `end_session_endpoint` (from cached metadata; no network call).
    pub fn logout_url(&self, id_token_hint: Option<&str>) -> Option<String> {
        let end = match &self.cfg.endpoints {
            Some(e) => Url::https(e.end_session_endpoint.as_deref()?).ok()?,
            None => self.lock().meta.as_ref()?.0.end_session_endpoint.clone()?,
        };
        let mut params: Vec<(&str, &str)> = vec![("client_id", &self.cfg.client_id)];
        if let Some(h) = id_token_hint {
            params.push(("id_token_hint", h));
        }
        if let Some(p) = &self.cfg.post_logout_redirect_uri {
            params.push(("post_logout_redirect_uri", p));
        }
        Some(end.with_query(&params))
    }

    /// Sign-ons in progress (for tests and limits).
    pub fn flows_in_progress(&self) -> usize {
        self.lock().flows.len()
    }
}

/// Re-authentication freshness (ADR-0011, OIDC-08): `auth_time` must be present, not before
/// the flow started (the provider really authenticated after we asked), and not older than
/// [`REAUTH_MAX_AGE_SECS`].
///
/// # Errors
/// `sso.reauth-stale`.
pub fn check_reauth(
    auth_time: Option<u64>,
    started: u64,
    now: u64,
    skew: u64,
) -> Result<u64, OidcError> {
    let stale = |r: &str, d: &str| OidcError::new("sso.reauth-stale", r, d);
    let t = auth_time.ok_or_else(|| {
        stale(
            "no-auth_time",
            "the provider sent no auth_time although max_age was requested",
        )
    })?;
    if t.saturating_add(skew) < started {
        return Err(stale(
            "auth_time-before-request",
            "the provider did not authenticate again (auth_time before the request)",
        ));
    }
    if now.saturating_sub(t) > REAUTH_MAX_AGE_SECS.saturating_add(skew) {
        return Err(stale("auth_time-old", "auth_time is older than 5 minutes"));
    }
    if t > now.saturating_add(skew) {
        return Err(stale("auth_time-future", "auth_time is in the future"));
    }
    Ok(t)
}

fn sanitize(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '-')
        .take(64)
        .collect()
}

fn json_ok(r: &Response) -> Result<Value, String> {
    if r.status != 200 {
        return Err(format!("status {}", r.status));
    }
    if !r.is_json() {
        return Err("not JSON (Content-Type)".to_owned());
    }
    let v: Value = serde_json::from_slice(&r.body).map_err(|_| "invalid JSON".to_owned())?;
    if !v.is_object() {
        return Err("not a JSON object".to_owned());
    }
    Ok(v)
}

/// The DER certificates of a PEM file.
///
/// # Errors
/// No certificate, or a malformed PEM section.
pub fn pem_certificates(pem: &[u8]) -> Result<Vec<Vec<u8>>, String> {
    use rustls_pki_types::pem::PemObject as _;
    let mut out = Vec::new();
    for c in rustls_pki_types::CertificateDer::pem_slice_iter(pem) {
        out.push(c.map_err(|e| format!("PEM: {e}"))?.as_ref().to_vec());
    }
    if out.is_empty() {
        return Err("no CERTIFICATE in the PEM file".to_owned());
    }
    Ok(out)
}

#[cfg(test)]
#[allow(clippy::similar_names, reason = "tests")]
mod tests {
    use super::*;

    #[test]
    fn pkce_rfc7636_appendix_b() {
        // RFC 7636 Appendix B example.
        assert_eq!(
            pkce_challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        );
    }

    #[test]
    fn reauth_freshness() {
        let started = 1_000;
        assert_eq!(
            check_reauth(Some(1_010), started, 1_020, 60).unwrap(),
            1_010
        );
        assert_eq!(
            check_reauth(None, started, 1_020, 60).unwrap_err().code,
            "sso.reauth-stale"
        );
        // The provider ignored prompt=login: the last login was long before the request.
        assert_eq!(
            check_reauth(Some(500), started, 1_020, 60)
                .unwrap_err()
                .reason,
            "auth_time-before-request"
        );
        assert!(
            check_reauth(Some(950), started, 1_020, 60).is_ok(),
            "within the skew"
        );
        assert_eq!(
            check_reauth(Some(1_010), started, 1_010 + 361, 60)
                .unwrap_err()
                .reason,
            "auth_time-old"
        );
        assert_eq!(
            check_reauth(Some(5_000), started, 1_020, 60)
                .unwrap_err()
                .reason,
            "auth_time-future"
        );
    }

    #[test]
    fn sanitize_keeps_codes_only() {
        assert_eq!(sanitize("invalid_grant"), "invalid_grant");
        assert_eq!(sanitize("a\"b<script>"), "abscript");
    }
}
