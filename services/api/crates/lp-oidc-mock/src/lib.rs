//! **TEST ONLY.** A mock OpenID Connect provider for the tests of `lp-oidc`, `lp-server` and the
//! E2E journeys (ADR-0041). It listens on `127.0.0.1` with TLS (a throwaway CA generated at
//! start), serves discovery, a JWK set, an authorization endpoint (an HTML form that asks for a
//! subject), a token endpoint that checks the client and the PKCE verifier, and a logout page.
//! Its behaviour can be switched to misbehave (wrong signature, wrong `aud`/`iss`, expired
//! token, wrong `nonce`, algorithm confusion, unknown key id, stale `auth_time`) so that the
//! relying party's refusals can be tested end to end.
//!
//! Keys: the two RSA keys are the published examples of RFC 7515 Appendix A.2 and RFC 7517
//! Appendix A.2 (`testdata/rfc-test-keys.json`); the EC and Ed25519 keys and the TLS
//! certificates are generated at start-up. Nothing here is a secret, and nothing here is
//! shipped: `deploy/` bundles only `lp-server`, `lp-analyzer` and `logicproof`.
#![forbid(unsafe_code)]
#![allow(
    clippy::format_collect,
    clippy::uninlined_format_args,
    clippy::map_unwrap_or,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::similar_names,
    clippy::many_single_char_names,
    clippy::missing_panics_doc,
    clippy::missing_errors_doc,
    reason = "test-only crate"
)]

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::extract::{Form, Query, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64ct::{Base64, Base64UrlUnpadded, Encoding as _};
use ring::rand::SystemRandom;
use ring::signature::{self, KeyPair as _};
use serde::Deserialize;
use serde_json::{Value, json};

/// The RFC test vectors (public example keys of RFC 7515 A.2 and RFC 7517 A.2).
pub const RFC_TEST_KEYS: &str = include_str!("../testdata/rfc-test-keys.json");

/// Path of the issuer on the mock's origin.
pub const ISSUER_PATH: &str = "/idp";

/// The clock the mock issues tokens with (Unix seconds).
pub type Clock = Arc<dyn Fn() -> u64 + Send + Sync>;

/// How the mock signs ID tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signing {
    /// Correctly, with the current key.
    Good,
    /// With another key than the one named by `kid` (the signature does not verify).
    WrongKey,
    /// With a key whose id is not in the published JWK set.
    UnknownKid,
    /// Algorithm confusion: `HS256` with the provider's public RSA key as the HMAC secret.
    Hs256WithPublicKey,
    /// `alg: none`, empty signature.
    NoneAlg,
}

/// Algorithm of correctly signed tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MockAlg {
    /// RS256 with the RFC 7515 A.2 key (`rsa-1`), or `rsa-2` after [`MockIdp::rotate_keys`].
    Rs256,
    /// ES256 with a generated P-256 key (`ec-1`).
    Es256,
    /// EdDSA with a generated Ed25519 key (`ed-1`).
    EdDsa,
}

/// `auth_time` in the ID token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuthTime {
    /// When the subject submitted the sign-in form.
    AtLogin,
    /// Now plus this offset (negative: an old login, as if `prompt=login` was ignored).
    Offset(i64),
    /// Not sent.
    Omit,
}

/// Switchable behaviour.
#[derive(Debug, Clone)]
pub struct Behaviour {
    /// Signing.
    pub signing: Signing,
    /// Algorithm.
    pub alg: MockAlg,
    /// `aud` instead of the client id.
    pub aud: Option<Value>,
    /// `iss` instead of the issuer.
    pub iss: Option<String>,
    /// `azp`, if any.
    pub azp: Option<String>,
    /// `exp` = now + this.
    pub exp_offset: i64,
    /// `iat` = now + this.
    pub iat_offset: i64,
    /// `nonce` instead of the requested one.
    pub nonce: Option<String>,
    /// `auth_time`.
    pub auth_time: AuthTime,
    /// The discovery document names another issuer.
    pub discovery_issuer: Option<String>,
    /// The discovery document lists only `plain` PKCE.
    pub no_s256: bool,
}

impl Default for Behaviour {
    fn default() -> Self {
        Self {
            signing: Signing::Good,
            alg: MockAlg::Rs256,
            aud: None,
            iss: None,
            azp: None,
            exp_offset: 300,
            iat_offset: 0,
            nonce: None,
            auth_time: AuthTime::AtLogin,
            discovery_issuer: None,
            no_s256: false,
        }
    }
}

/// Options at start.
#[derive(Clone)]
pub struct MockOptions {
    /// Registered client id.
    pub client_id: String,
    /// Client secret (`None`: public client).
    pub client_secret: Option<String>,
    /// Registered redirect URI (exact match).
    pub redirect_uri: String,
    /// Port (0: any free port).
    pub port: u16,
    /// Clock.
    pub clock: Clock,
}

#[derive(Debug, Clone)]
struct CodeGrant {
    redirect_uri: String,
    nonce: Option<String>,
    challenge: Option<String>,
    method: Option<String>,
    subject: String,
    auth_time: u64,
}

struct Keys {
    rsa1: signature::RsaKeyPair,
    rsa2: signature::RsaKeyPair,
    rsa1_jwk: Value,
    rsa2_jwk: Value,
    ec: signature::EcdsaKeyPair,
    ed: signature::Ed25519KeyPair,
}

struct Inner {
    behaviour: Behaviour,
    codes: BTreeMap<String, CodeGrant>,
    rotated: bool,
    /// Every authorization request's query parameters, oldest first.
    authorize_log: Vec<BTreeMap<String, String>>,
    jwks_fetches: u64,
    discovery_fetches: u64,
    next_code: u64,
}

struct Shared {
    issuer: String,
    opts: MockOptions,
    keys: Keys,
    inner: Mutex<Inner>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

/// A running mock provider. Dropping it stops the listener.
pub struct MockIdp {
    /// `https://127.0.0.1:<port>/idp`.
    pub issuer: String,
    /// The port.
    pub port: u16,
    /// PEM of the throwaway CA that signed the TLS certificate.
    pub ca_pem: String,
    shared: Arc<Shared>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for MockIdp {
    fn drop(&mut self) {
        self.task.abort();
    }
}

// ---------------------------------------------------------------- keys

fn b64u(b: &[u8]) -> String {
    Base64UrlUnpadded::encode_string(b)
}

fn der_len(out: &mut Vec<u8>, n: usize) {
    if n < 0x80 {
        out.push(u8::try_from(n).unwrap_or(0));
    } else if n < 0x100 {
        out.extend_from_slice(&[0x81, u8::try_from(n).unwrap_or(0)]);
    } else {
        out.extend_from_slice(&[
            0x82,
            u8::try_from(n >> 8).unwrap_or(0),
            u8::try_from(n & 0xff).unwrap_or(0),
        ]);
    }
}

fn der_uint(out: &mut Vec<u8>, be: &[u8]) {
    let mut v: &[u8] = be;
    while v.len() > 1 && v[0] == 0 {
        v = &v[1..];
    }
    let pad = v.first().is_some_and(|b| b & 0x80 != 0);
    out.push(0x02);
    der_len(out, v.len() + usize::from(pad));
    if pad {
        out.push(0);
    }
    out.extend_from_slice(v);
}

/// An RSA key pair from the JWK private parameters (PKCS#1 `RSAPrivateKey`, DER).
fn rsa_from_jwk(j: &Value) -> signature::RsaKeyPair {
    let field = |n: &str| Base64UrlUnpadded::decode_vec(j[n].as_str().unwrap()).unwrap();
    let mut body = Vec::new();
    der_uint(&mut body, &[0]);
    for n in ["n", "e", "d", "p", "q", "dp", "dq", "qi"] {
        der_uint(&mut body, &field(n));
    }
    let mut der = vec![0x30];
    der_len(&mut der, body.len());
    der.extend_from_slice(&body);
    signature::RsaKeyPair::from_der(&der).unwrap()
}

fn rsa_public_jwk(j: &Value, kid: &str) -> Value {
    json!({ "kty": "RSA", "kid": kid, "use": "sig", "alg": "RS256", "n": j["n"], "e": j["e"] })
}

impl Keys {
    fn new() -> Self {
        let fx: Value = serde_json::from_str(RFC_TEST_KEYS).unwrap();
        let rng = SystemRandom::new();
        let ec_pk8 = signature::EcdsaKeyPair::generate_pkcs8(
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            &rng,
        )
        .unwrap();
        let ec = signature::EcdsaKeyPair::from_pkcs8(
            &signature::ECDSA_P256_SHA256_FIXED_SIGNING,
            ec_pk8.as_ref(),
            &rng,
        )
        .unwrap();
        let ed_pk8 = signature::Ed25519KeyPair::generate_pkcs8(&rng).unwrap();
        let ed = signature::Ed25519KeyPair::from_pkcs8(ed_pk8.as_ref()).unwrap();
        Self {
            rsa1: rsa_from_jwk(&fx["rfc7515_a2_key"]),
            rsa2: rsa_from_jwk(&fx["rfc7517_a2_rsa_key"]),
            rsa1_jwk: rsa_public_jwk(&fx["rfc7515_a2_key"], "rsa-1"),
            rsa2_jwk: rsa_public_jwk(&fx["rfc7517_a2_rsa_key"], "rsa-2"),
            ec,
            ed,
        }
    }

    fn ec_jwk(&self) -> Value {
        let p = self.ec.public_key().as_ref();
        json!({ "kty": "EC", "crv": "P-256", "kid": "ec-1", "use": "sig", "x": b64u(&p[1..33]), "y": b64u(&p[33..65]) })
    }

    fn ed_jwk(&self) -> Value {
        json!({ "kty": "OKP", "crv": "Ed25519", "kid": "ed-1", "x": b64u(self.ed.public_key().as_ref()) })
    }

    fn rsa_sign(key: &signature::RsaKeyPair, msg: &[u8]) -> Vec<u8> {
        let mut sig = vec![0; key.public().modulus_len()];
        key.sign(
            &signature::RSA_PKCS1_SHA256,
            &SystemRandom::new(),
            msg,
            &mut sig,
        )
        .unwrap();
        sig
    }
}

// ---------------------------------------------------------------- tokens

fn now_i(clock: &Clock, offset: i64) -> u64 {
    let n = i64::try_from(clock()).unwrap_or(i64::MAX);
    u64::try_from(n.saturating_add(offset)).unwrap_or(0)
}

fn compact(header: &Value, claims: &Value, sign: impl FnOnce(&[u8]) -> Vec<u8>) -> String {
    let input = format!(
        "{}.{}",
        b64u(header.to_string().as_bytes()),
        b64u(claims.to_string().as_bytes())
    );
    let sig = sign(input.as_bytes());
    format!("{input}.{}", b64u(&sig))
}

fn id_token(s: &Shared, g: &CodeGrant) -> String {
    let (b, rotated) = {
        let i = s.lock();
        (i.behaviour.clone(), i.rotated)
    };
    let clock = &s.opts.clock;
    let mut claims = json!({
        "iss": b.iss.clone().unwrap_or_else(|| s.issuer.clone()),
        "sub": g.subject,
        "aud": b.aud.clone().unwrap_or_else(|| json!(s.opts.client_id)),
        "exp": now_i(clock, b.exp_offset),
        "iat": now_i(clock, b.iat_offset),
        "name": format!("{} (mock)", g.subject),
        "preferred_username": g.subject,
    });
    if let Some(n) = b.nonce.clone().or_else(|| g.nonce.clone()) {
        claims["nonce"] = json!(n);
    }
    match b.auth_time {
        AuthTime::AtLogin => claims["auth_time"] = json!(g.auth_time),
        AuthTime::Offset(o) => claims["auth_time"] = json!(now_i(clock, o)),
        AuthTime::Omit => {}
    }
    if let Some(a) = &b.azp {
        claims["azp"] = json!(a);
    }
    let k = &s.keys;
    let (rsa_cur, rsa_kid, rsa_other) = if rotated {
        (&k.rsa2, "rsa-2", &k.rsa1)
    } else {
        (&k.rsa1, "rsa-1", &k.rsa2)
    };
    match b.signing {
        Signing::NoneAlg => compact(&json!({ "alg": "none", "typ": "JWT" }), &claims, |_| {
            Vec::new()
        }),
        Signing::Hs256WithPublicKey => {
            let public = if rotated { &k.rsa2_jwk } else { &k.rsa1_jwk };
            let key = ring::hmac::Key::new(ring::hmac::HMAC_SHA256, public.to_string().as_bytes());
            compact(&json!({ "alg": "HS256", "kid": rsa_kid }), &claims, |m| {
                ring::hmac::sign(&key, m).as_ref().to_vec()
            })
        }
        Signing::WrongKey => compact(&json!({ "alg": "RS256", "kid": rsa_kid }), &claims, |m| {
            Keys::rsa_sign(rsa_other, m)
        }),
        Signing::UnknownKid => compact(
            &json!({ "alg": "RS256", "kid": "rsa-unpublished" }),
            &claims,
            |m| Keys::rsa_sign(rsa_other, m),
        ),
        Signing::Good => match b.alg {
            MockAlg::Rs256 => compact(
                &json!({ "alg": "RS256", "kid": rsa_kid, "typ": "JWT" }),
                &claims,
                |m| Keys::rsa_sign(rsa_cur, m),
            ),
            MockAlg::Es256 => compact(&json!({ "alg": "ES256", "kid": "ec-1" }), &claims, |m| {
                k.ec.sign(&SystemRandom::new(), m)
                    .unwrap()
                    .as_ref()
                    .to_vec()
            }),
            MockAlg::EdDsa => compact(&json!({ "alg": "EdDSA", "kid": "ed-1" }), &claims, |m| {
                k.ed.sign(m).as_ref().to_vec()
            }),
        },
    }
}

// ---------------------------------------------------------------- HTTP

type St = State<Arc<Shared>>;

async fn discovery(State(s): St) -> Json<Value> {
    let b = {
        let mut i = s.lock();
        i.discovery_fetches += 1;
        i.behaviour.clone()
    };
    let iss = &s.issuer;
    Json(json!({
        "issuer": b.discovery_issuer.unwrap_or_else(|| iss.clone()),
        "authorization_endpoint": format!("{iss}/authorize"),
        "token_endpoint": format!("{iss}/token"),
        "jwks_uri": format!("{iss}/jwks"),
        "end_session_endpoint": format!("{iss}/logout"),
        "response_types_supported": ["code"],
        "subject_types_supported": ["public"],
        "id_token_signing_alg_values_supported": ["RS256", "ES256", "EdDSA"],
        "code_challenge_methods_supported": if b.no_s256 { json!(["plain"]) } else { json!(["S256"]) },
        "token_endpoint_auth_methods_supported": ["client_secret_basic", "client_secret_post", "none"],
    }))
}

async fn jwks(State(s): St) -> Json<Value> {
    let rotated = {
        let mut i = s.lock();
        i.jwks_fetches += 1;
        i.rotated
    };
    let k = &s.keys;
    let rsa = if rotated {
        k.rsa2_jwk.clone()
    } else {
        k.rsa1_jwk.clone()
    };
    Json(json!({ "keys": [rsa, k.ec_jwk(), k.ed_jwk(), { "kty": "oct", "k": "c2VjcmV0" }] }))
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `GET /authorize`: a sign-in form that carries the request parameters.
async fn authorize_form(State(s): St, Query(q): Query<BTreeMap<String, String>>) -> Response {
    s.lock().authorize_log.push(q.clone());
    if let Err(e) = check_authorize(&s, &q) {
        return (StatusCode::BAD_REQUEST, e).into_response();
    }
    let hidden: String = q
        .iter()
        .map(|(k, v)| {
            format!(
                "<input type=\"hidden\" name=\"{}\" value=\"{}\">",
                html_escape(k),
                html_escape(v)
            )
        })
        .collect();
    let reauth = if q.get("prompt").map(String::as_str) == Some("login") {
        "<p id=\"reauth\">Re-authentication requested (prompt=login).</p>"
    } else {
        ""
    };
    Html(format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Mock IdP sign-in</title></head><body><main><h1>Mock identity provider (test only)</h1>{reauth}<form method=\"post\" action=\"{}/authorize\"><label for=\"subject\">Subject</label> <input id=\"subject\" name=\"subject\" required>{hidden}<button type=\"submit\">Sign in at the mock IdP</button></form></main></body></html>",
        ISSUER_PATH
    ))
    .into_response()
}

fn check_authorize(s: &Shared, q: &BTreeMap<String, String>) -> Result<(), String> {
    let get = |k: &str| q.get(k).map(String::as_str);
    if get("response_type") != Some("code") {
        return Err("response_type must be code".to_owned());
    }
    if get("client_id") != Some(s.opts.client_id.as_str()) {
        return Err("unknown client_id".to_owned());
    }
    if get("redirect_uri") != Some(s.opts.redirect_uri.as_str()) {
        return Err("redirect_uri not registered".to_owned());
    }
    if !get("scope").is_some_and(|sc| sc.split(' ').any(|x| x == "openid")) {
        return Err("scope must contain openid".to_owned());
    }
    Ok(())
}

/// Issues a code for `subject` and returns the redirect back to the client.
fn grant(s: &Shared, q: &BTreeMap<String, String>, subject: &str) -> Result<String, String> {
    check_authorize(s, q)?;
    if subject.is_empty() {
        return Err("subject required".to_owned());
    }
    let mut i = s.lock();
    i.next_code += 1;
    let code = format!("code-{}-{}", i.next_code, b64u(&rand_bytes()));
    i.codes.insert(
        code.clone(),
        CodeGrant {
            redirect_uri: q.get("redirect_uri").cloned().unwrap_or_default(),
            nonce: q.get("nonce").cloned(),
            challenge: q.get("code_challenge").cloned(),
            method: q.get("code_challenge_method").cloned(),
            subject: subject.to_owned(),
            auth_time: (s.opts.clock)(),
        },
    );
    let mut params = vec![("code", code)];
    if let Some(st) = q.get("state") {
        params.push(("state", st.clone()));
    }
    let query: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{k}={}", enc(v)))
        .collect();
    Ok(format!("{}?{}", s.opts.redirect_uri, query.join("&")))
}

fn rand_bytes() -> [u8; 16] {
    let mut b = [0u8; 16];
    ring::rand::SecureRandom::fill(&SystemRandom::new(), &mut b).unwrap();
    b
}

fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

/// `POST /authorize`: the form was submitted.
async fn authorize_submit(State(s): St, Form(mut f): Form<BTreeMap<String, String>>) -> Response {
    let subject = f.remove("subject").unwrap_or_default();
    match grant(&s, &f, subject.trim()) {
        Ok(to) => (StatusCode::SEE_OTHER, [(header::LOCATION, to)]).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e).into_response(),
    }
}

#[derive(Debug, Deserialize)]
struct TokenForm {
    grant_type: Option<String>,
    code: Option<String>,
    redirect_uri: Option<String>,
    code_verifier: Option<String>,
    client_id: Option<String>,
    client_secret: Option<String>,
}

fn oauth_error(code: &str) -> Response {
    (StatusCode::BAD_REQUEST, Json(json!({ "error": code }))).into_response()
}

fn client_ok(s: &Shared, headers: &HeaderMap, f: &TokenForm) -> bool {
    match &s.opts.client_secret {
        None => f.client_id.as_deref() == Some(s.opts.client_id.as_str()),
        Some(secret) => {
            let basic = headers
                .get(header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.strip_prefix("Basic "))
                .and_then(|b| Base64::decode_vec(b).ok())
                .and_then(|b| String::from_utf8(b).ok());
            if let Some(pair) = basic {
                return pair == format!("{}:{}", enc_form(&s.opts.client_id), enc_form(secret));
            }
            f.client_id.as_deref() == Some(s.opts.client_id.as_str())
                && f.client_secret.as_deref() == Some(secret.as_str())
        }
    }
}

/// Form encoding as RFC 6749 Appendix B (space as `+`).
fn enc_form(s: &str) -> String {
    enc(s).replace("%20", "+")
}

async fn token(State(s): St, headers: HeaderMap, Form(f): Form<TokenForm>) -> Response {
    if f.grant_type.as_deref() != Some("authorization_code") {
        return oauth_error("unsupported_grant_type");
    }
    if !client_ok(&s, &headers, &f) {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "invalid_client" })),
        )
            .into_response();
    }
    // Codes are single use: removed whatever happens next.
    let Some(g) = f.code.as_deref().and_then(|c| s.lock().codes.remove(c)) else {
        return oauth_error("invalid_grant");
    };
    if f.redirect_uri.as_deref() != Some(g.redirect_uri.as_str()) {
        return oauth_error("invalid_grant");
    }
    // PKCE (RFC 7636 §4.6): S256 only; a missing or wrong verifier is refused.
    let pkce_ok = match (&g.challenge, g.method.as_deref(), &f.code_verifier) {
        (Some(c), Some("S256"), Some(v)) => {
            b64u(ring::digest::digest(&ring::digest::SHA256, v.as_bytes()).as_ref()) == *c
        }
        _ => false,
    };
    if !pkce_ok {
        return oauth_error("invalid_grant");
    }
    let t = id_token(&s, &g);
    Json(json!({ "access_token": "mock-access-token", "token_type": "Bearer", "expires_in": 300, "id_token": t }))
        .into_response()
}

async fn logout() -> Html<&'static str> {
    Html(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Mock IdP signed out</title></head><body><main><h1>Signed out at the mock identity provider</h1></main></body></html>",
    )
}

fn router(shared: Arc<Shared>) -> Router {
    let p = ISSUER_PATH;
    Router::new()
        .route(
            &format!("{p}/.well-known/openid-configuration"),
            get(discovery),
        )
        .route(&format!("{p}/jwks"), get(jwks))
        .route(
            &format!("{p}/authorize"),
            get(authorize_form).post(authorize_submit),
        )
        .route(&format!("{p}/token"), axum::routing::post(token))
        .route(&format!("{p}/logout"), get(logout))
        .with_state(shared)
}

fn tls_config() -> (Arc<rustls::ServerConfig>, String) {
    let ca_key = rcgen::KeyPair::generate().unwrap();
    let mut ca_params = rcgen::CertificateParams::new(Vec::<String>::new()).unwrap();
    ca_params.is_ca = rcgen::IsCa::Ca(rcgen::BasicConstraints::Unconstrained);
    ca_params.distinguished_name.push(
        rcgen::DnType::CommonName,
        "LogicProof mock IdP test CA (throwaway)",
    );
    let ca = rcgen::CertifiedIssuer::self_signed(ca_params, ca_key).unwrap();
    let leaf_key = rcgen::KeyPair::generate().unwrap();
    let mut leaf = rcgen::CertificateParams::new(vec!["localhost".to_owned()]).unwrap();
    leaf.subject_alt_names
        .push(rcgen::SanType::IpAddress(std::net::IpAddr::from([
            127, 0, 0, 1,
        ])));
    let cert = leaf.signed_by(&leaf_key, &ca).unwrap();
    let key = rustls::pki_types::PrivateKeyDer::try_from(leaf_key.serialize_der()).unwrap();
    #[allow(deprecated, reason = "test-only; same provider as lp-oidc (ADR-0041)")]
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ServerConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .unwrap()
        .with_no_client_auth()
        .with_single_cert(vec![cert.der().clone(), ca.der().clone()], key)
        .unwrap();
    (Arc::new(cfg), ca.pem())
}

impl MockIdp {
    /// Starts the provider on `127.0.0.1` (inside the current Tokio runtime).
    pub async fn start(opts: MockOptions) -> Self {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", opts.port))
            .await
            .unwrap();
        let port = listener.local_addr().unwrap().port();
        let issuer = format!("https://127.0.0.1:{port}{ISSUER_PATH}");
        let (tls, ca_pem) = tls_config();
        let shared = Arc::new(Shared {
            issuer: issuer.clone(),
            opts,
            keys: Keys::new(),
            inner: Mutex::new(Inner {
                behaviour: Behaviour::default(),
                codes: BTreeMap::new(),
                rotated: false,
                authorize_log: Vec::new(),
                jwks_fetches: 0,
                discovery_fetches: 0,
                next_code: 0,
            }),
        });
        let app = router(Arc::clone(&shared));
        let acceptor = tokio_rustls::TlsAcceptor::from(tls);
        let task = tokio::spawn(async move {
            loop {
                let Ok((tcp, _)) = listener.accept().await else {
                    continue;
                };
                let acceptor = acceptor.clone();
                let app = app.clone();
                tokio::spawn(async move {
                    let Ok(tls) = acceptor.accept(tcp).await else {
                        return;
                    };
                    let svc = hyper_util::service::TowerToHyperService::new(app);
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(hyper_util::rt::TokioIo::new(tls), svc)
                        .await;
                });
            }
        });
        Self {
            issuer,
            port,
            ca_pem,
            shared,
            task,
        }
    }

    /// Changes the behaviour.
    pub fn set(&self, f: impl FnOnce(&mut Behaviour)) {
        f(&mut self.shared.lock().behaviour);
    }

    /// Back to correct behaviour.
    pub fn reset(&self) {
        self.shared.lock().behaviour = Behaviour::default();
    }

    /// Switches the RSA signing key to `rsa-2` and publishes only that one (key rotation).
    pub fn rotate_keys(&self) {
        self.shared.lock().rotated = true;
    }

    /// Plays the browser at the authorization endpoint: checks the request in
    /// `authorization_url`, signs `subject` in, and returns the redirect URL back to the
    /// client (with `code` and `state`).
    pub fn authorize(&self, authorization_url: &str, subject: &str) -> Result<String, String> {
        let q = query_of(authorization_url);
        self.shared.lock().authorize_log.push(q.clone());
        grant(&self.shared, &q, subject)
    }

    /// The query parameters of every authorization request seen.
    pub fn authorize_log(&self) -> Vec<BTreeMap<String, String>> {
        self.shared.lock().authorize_log.clone()
    }

    /// How often the JWK set was fetched.
    pub fn jwks_fetches(&self) -> u64 {
        self.shared.lock().jwks_fetches
    }

    /// How often the discovery document was fetched.
    pub fn discovery_fetches(&self) -> u64 {
        self.shared.lock().discovery_fetches
    }
}

fn pct_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'+' => out.push(b' '),
            b'%' if i + 2 < b.len() => {
                let h = std::str::from_utf8(&b[i + 1..i + 3])
                    .ok()
                    .and_then(|h| u8::from_str_radix(h, 16).ok());
                if let Some(v) = h {
                    out.push(v);
                    i += 2;
                } else {
                    out.push(b'%');
                }
            }
            c => out.push(c),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The decoded query parameters of a URL.
pub fn query_of(url: &str) -> BTreeMap<String, String> {
    url.split_once('?')
        .map(|(_, q)| q)
        .unwrap_or("")
        .split('&')
        .filter(|kv| !kv.is_empty())
        .map(|kv| {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            (pct_decode(k), pct_decode(v))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc_keys_load_and_sign() {
        let k = Keys::new();
        let sig = Keys::rsa_sign(&k.rsa1, b"x");
        assert_eq!(sig.len(), 256);
        assert_eq!(
            query_of("https://a/b?x=1&y=a+b%2F&z"),
            BTreeMap::from([
                ("x".to_owned(), "1".to_owned()),
                ("y".to_owned(), "a b/".to_owned()),
                ("z".to_owned(), String::new()),
            ])
        );
    }
}
