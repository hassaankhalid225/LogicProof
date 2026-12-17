//! End-to-end tests of the relying party against the mock provider (`lp-oidc-mock`) on
//! 127.0.0.1 with TLS and throwaway keys: the happy path for each algorithm family and every
//! refusal named in ADR-0041 (wrong signature, `aud`, `iss`, expired, replayed `state`, wrong
//! `nonce`, missing or wrong PKCE verifier, algorithm confusion, unknown `kid`, stale
//! `auth_time`), plus discovery, TLS trust and key rotation.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::many_single_char_names,
    clippy::type_complexity,
    reason = "integration tests"
)]

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use lp_oidc::{OidcClient, Purpose, SsoConfig};
use lp_oidc_mock::{AuthTime, MockAlg, MockIdp, MockOptions, Signing};

const CB: &str = "/api/v1/sso/callback";
const REDIRECT: &str = "https://logicproof.example/api/v1/sso/callback";
const SECRET: &str = "mock client secret";
const T0: u64 = 1_800_000_000;

struct Env {
    idp: MockIdp,
    clock: Arc<AtomicU64>,
    dir: PathBuf,
}

impl Env {
    fn now(&self) -> u64 {
        self.clock.load(Ordering::SeqCst)
    }

    fn advance(&self, s: u64) {
        self.clock.fetch_add(s, Ordering::SeqCst);
    }

    fn config(&self) -> SsoConfig {
        serde_json::from_value(serde_json::json!({
            "display_name": "Mock IdP",
            "issuer": self.idp.issuer,
            "client_id": "logicproof",
            "client_secret_file": self.dir.join("secret"),
            "redirect_uri": REDIRECT,
            "ca_file": self.dir.join("ca.pem"),
            "algorithms": ["RS256", "ES256", "EdDSA"],
        }))
        .unwrap()
    }

    fn client(&self) -> OidcClient {
        OidcClient::new(self.config(), CB).unwrap()
    }
}

impl Drop for Env {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

async fn env() -> Env {
    static N: AtomicU64 = AtomicU64::new(0);
    let clock = Arc::new(AtomicU64::new(T0));
    let c = Arc::clone(&clock);
    let idp = MockIdp::start(MockOptions {
        client_id: "logicproof".to_owned(),
        client_secret: Some(SECRET.to_owned()),
        redirect_uri: REDIRECT.to_owned(),
        port: 0,
        clock: Arc::new(move || c.load(Ordering::SeqCst)),
    })
    .await;
    let dir = std::env::temp_dir().join(format!(
        "lp-oidc-flow-{}-{}",
        std::process::id(),
        N.fetch_add(1, Ordering::SeqCst)
    ));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("ca.pem"), &idp.ca_pem).unwrap();
    std::fs::write(dir.join("secret"), format!("{SECRET}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(dir.join("secret"), std::fs::Permissions::from_mode(0o600))
            .unwrap();
    }
    Env { idp, clock, dir }
}

/// Runs a whole sign-on for `subject` and returns the result of `finish`.
async fn sign_on(
    e: &Env,
    c: &OidcClient,
    purpose: Purpose,
    subject: &str,
) -> Result<lp_oidc::Identity, lp_oidc::OidcError> {
    let now = e.now();
    let b = c.begin(purpose, now).await?;
    let back = e.idp.authorize(&b.authorization_url, subject).unwrap();
    let q = lp_oidc_mock::query_of(&back);
    let flow = c.take_flow(&q["state"], Some(&b.binding), e.now())?;
    c.finish(&flow, &q["code"], e.now()).await
}

#[tokio::test]
async fn happy_path_each_algorithm() {
    let e = env().await;
    let c = e.client();
    for alg in [MockAlg::Rs256, MockAlg::Es256, MockAlg::EdDsa] {
        e.idp.set(|b| b.alg = alg);
        let id = sign_on(&e, &c, Purpose::Login, "ada").await.unwrap();
        assert_eq!(id.issuer, e.idp.issuer);
        assert_eq!(id.subject, "ada");
        assert_eq!(id.preferred_username.as_deref(), Some("ada"));
        assert_eq!(id.auth_time, Some(T0));
    }
    // The authorization request: code flow, PKCE S256, state, nonce, openid scope.
    let q = e.idp.authorize_log().pop().unwrap();
    assert_eq!(q["response_type"], "code");
    assert_eq!(q["code_challenge_method"], "S256");
    assert_eq!(q["code_challenge"].len(), 43);
    assert!(q["state"].len() >= 43 && q["nonce"].len() >= 43);
    assert_eq!(q["scope"], "openid profile");
    assert!(!q.contains_key("prompt"));
    // Discovery and the JWK set were fetched once and cached.
    assert_eq!(e.idp.discovery_fetches(), 1);
    assert_eq!(e.idp.jwks_fetches(), 1);
    assert_eq!(c.flows_in_progress(), 0);
    // RP-initiated logout from the discovered end_session_endpoint.
    let l = c.logout_url(Some("tok")).unwrap();
    assert!(
        l.starts_with(&format!(
            "{}/logout?client_id=logicproof&id_token_hint=tok",
            e.idp.issuer
        )),
        "{l}"
    );
}

async fn refused(e: &Env, set: impl FnOnce(&mut lp_oidc_mock::Behaviour)) -> lp_oidc::OidcError {
    e.idp.reset();
    e.idp.set(set);
    let c = e.client();
    sign_on(e, &c, Purpose::Login, "ada").await.unwrap_err()
}

#[tokio::test]
async fn token_refusals() {
    let e = env().await;
    let cases: Vec<(&str, &str, Box<dyn FnOnce(&mut lp_oidc_mock::Behaviour)>)> = vec![
        (
            "wrong signature",
            "signature",
            Box::new(|b| b.signing = Signing::WrongKey),
        ),
        (
            "unknown kid",
            "kid",
            Box::new(|b| b.signing = Signing::UnknownKid),
        ),
        (
            "HS256 with the public key",
            "alg",
            Box::new(|b| b.signing = Signing::Hs256WithPublicKey),
        ),
        (
            "alg none",
            "alg",
            Box::new(|b| b.signing = Signing::NoneAlg),
        ),
        (
            "wrong aud",
            "aud",
            Box::new(|b| b.aud = Some(serde_json::json!("someone-else"))),
        ),
        (
            "extra aud",
            "aud",
            Box::new(|b| b.aud = Some(serde_json::json!(["logicproof", "other"]))),
        ),
        (
            "wrong azp",
            "azp",
            Box::new(|b| b.azp = Some("other".to_owned())),
        ),
        (
            "wrong iss",
            "iss",
            Box::new(|b| b.iss = Some("https://evil.example/idp".to_owned())),
        ),
        ("expired", "exp", Box::new(|b| b.exp_offset = -120)),
        (
            "issued in the future",
            "iat",
            Box::new(|b| b.iat_offset = 3600),
        ),
        (
            "wrong nonce",
            "nonce",
            Box::new(|b| b.nonce = Some("not-the-nonce".to_owned())),
        ),
    ];
    for (name, reason, set) in cases {
        let err = refused(&e, set).await;
        assert_eq!(err.code, "sso.id-token", "{name}: {err}");
        assert_eq!(err.reason, reason, "{name}: {err}");
        assert!(
            !err.detail.contains("eyJ"),
            "{name}: no token in the detail"
        );
    }
    // An algorithm the site did not allow (EdDSA off).
    e.idp.reset();
    e.idp.set(|b| b.alg = MockAlg::EdDsa);
    let mut cfg = e.config();
    cfg.algorithms = vec!["RS256".to_owned()];
    let c = OidcClient::new(cfg, CB).unwrap();
    assert_eq!(
        sign_on(&e, &c, Purpose::Login, "ada")
            .await
            .unwrap_err()
            .reason,
        "alg"
    );
}

#[tokio::test]
async fn state_is_single_use_and_bound_to_the_browser() {
    let e = env().await;
    let c = e.client();
    let b = c.begin(Purpose::Login, e.now()).await.unwrap();
    let back = e.idp.authorize(&b.authorization_url, "ada").unwrap();
    let q = lp_oidc_mock::query_of(&back);
    // Another browser (no or another binding cookie): refused, and the state is spent.
    assert_eq!(
        c.take_flow(&q["state"], None, e.now()).unwrap_err().reason,
        "binding"
    );
    assert_eq!(
        c.take_flow(&q["state"], Some(&b.binding), e.now())
            .unwrap_err()
            .reason,
        "state"
    );
    // Replay: the first callback works, the second is refused.
    let b = c.begin(Purpose::Login, e.now()).await.unwrap();
    let q = lp_oidc_mock::query_of(&e.idp.authorize(&b.authorization_url, "ada").unwrap());
    let flow = c.take_flow(&q["state"], Some(&b.binding), e.now()).unwrap();
    c.finish(&flow, &q["code"], e.now()).await.unwrap();
    let again = c
        .take_flow(&q["state"], Some(&b.binding), e.now())
        .unwrap_err();
    assert_eq!((again.code, again.reason.as_str()), ("sso.state", "state"));
    // The code is single use at the provider too.
    assert_eq!(
        c.finish(&flow, &q["code"], e.now()).await.unwrap_err().code,
        "sso.token"
    );
    // A flow older than 10 minutes.
    let b = c.begin(Purpose::Login, e.now()).await.unwrap();
    let q = lp_oidc_mock::query_of(&e.idp.authorize(&b.authorization_url, "ada").unwrap());
    e.advance(lp_oidc::FLOW_TTL_SECS);
    assert_eq!(
        c.take_flow(&q["state"], Some(&b.binding), e.now())
            .unwrap_err()
            .reason,
        "expired"
    );
    assert_eq!(
        c.take_flow("", Some("x"), e.now()).unwrap_err().code,
        "sso.state"
    );
}

#[tokio::test]
async fn pkce_verifier_must_match() {
    let e = env().await;
    let c = e.client();
    // Code issued for flow A's challenge, redeemed with flow B's verifier.
    let a = c.begin(Purpose::Login, e.now()).await.unwrap();
    let b = c.begin(Purpose::Login, e.now()).await.unwrap();
    let qa = lp_oidc_mock::query_of(&e.idp.authorize(&a.authorization_url, "ada").unwrap());
    let qb = lp_oidc_mock::query_of(&b.authorization_url);
    let flow_b = c
        .take_flow(&qb["state"], Some(&b.binding), e.now())
        .unwrap();
    let err = c.finish(&flow_b, &qa["code"], e.now()).await.unwrap_err();
    assert_eq!(
        (err.code, err.reason.as_str()),
        ("sso.token", "token-endpoint:invalid_grant")
    );
    // A token request without any verifier is refused by the provider (missing PKCE verifier).
    let a = c.begin(Purpose::Login, e.now()).await.unwrap();
    let qa = lp_oidc_mock::query_of(&e.idp.authorize(&a.authorization_url, "ada").unwrap());
    let http = lp_oidc::http::HttpClient::new(
        &lp_oidc::http::Trust::Only(lp_oidc::pem_certificates(e.idp.ca_pem.as_bytes()).unwrap()),
        std::time::Duration::from_secs(5),
        65_536,
        vec![format!("127.0.0.1:{}", e.idp.port)],
    )
    .unwrap();
    let body = lp_oidc::url::form_body(&[
        ("grant_type", "authorization_code"),
        ("code", &qa["code"]),
        ("redirect_uri", REDIRECT),
        ("client_id", "logicproof"),
        ("client_secret", SECRET),
    ]);
    let url = lp_oidc::url::Url::https(&format!("{}/token", e.idp.issuer)).unwrap();
    let r = http.post_form(&url, &[], &body).await.unwrap();
    assert_eq!(r.status, 400);
    assert!(String::from_utf8_lossy(&r.body).contains("invalid_grant"));
    // The client refuses to talk to a host it was not configured for.
    let other = lp_oidc::url::Url::https("https://127.0.0.1:1/token").unwrap();
    assert!(
        http.post_form(&other, &[], "")
            .await
            .unwrap_err()
            .0
            .contains("not the configured")
    );
}

#[tokio::test]
async fn client_secret_post_and_wrong_secret() {
    let e = env().await;
    let mut cfg = e.config();
    cfg.client_auth = lp_oidc::ClientAuth::ClientSecretPost;
    let c = OidcClient::new(cfg, CB).unwrap();
    sign_on(&e, &c, Purpose::Login, "ada").await.unwrap();
    std::fs::write(e.dir.join("secret"), "wrong\n").unwrap();
    let c = e.client();
    let err = sign_on(&e, &c, Purpose::Login, "ada").await.unwrap_err();
    assert_eq!(
        (err.code, err.reason.as_str()),
        ("sso.token", "token-endpoint:invalid_client")
    );
    assert!(
        !err.detail.contains("wrong"),
        "the secret is never in the message"
    );
}

#[tokio::test]
async fn reauthentication_needs_a_fresh_auth_time() {
    let e = env().await;
    let c = e.client();
    let reauth = || Purpose::Reauth {
        actor_id: "person-1".to_owned(),
        session_key: "k".to_owned(),
    };
    let id = sign_on(&e, &c, reauth(), "ada").await.unwrap();
    assert_eq!(id.auth_time, Some(T0));
    let q = e.idp.authorize_log().pop().unwrap();
    assert_eq!(
        (q["prompt"].as_str(), q["max_age"].as_str()),
        ("login", "0")
    );
    // The provider ignored prompt=login and reports the old login.
    e.idp.set(|b| b.auth_time = AuthTime::Offset(-3600));
    let err = sign_on(&e, &c, reauth(), "ada").await.unwrap_err();
    assert_eq!(
        (err.code, err.reason.as_str()),
        ("sso.reauth-stale", "auth_time-before-request")
    );
    // No auth_time at all.
    e.idp.set(|b| b.auth_time = AuthTime::Omit);
    let err = sign_on(&e, &c, reauth(), "ada").await.unwrap_err();
    assert_eq!(err.reason, "no-auth_time");
    // A plain login does not need auth_time.
    sign_on(&e, &c, Purpose::Login, "ada").await.unwrap();
}

#[tokio::test]
async fn key_rotation_is_followed_at_most_once_a_minute() {
    let e = env().await;
    let c = e.client();
    sign_on(&e, &c, Purpose::Login, "ada").await.unwrap();
    assert_eq!(e.idp.jwks_fetches(), 1);
    e.idp.rotate_keys();
    // The new kid is unknown; the cached set was fetched less than a minute ago: no refetch.
    let err = sign_on(&e, &c, Purpose::Login, "ada").await.unwrap_err();
    assert_eq!(err.reason, "kid");
    assert_eq!(e.idp.jwks_fetches(), 1);
    e.advance(lp_oidc::JWKS_MIN_REFRESH_SECS);
    sign_on(&e, &c, Purpose::Login, "ada").await.unwrap();
    assert_eq!(e.idp.jwks_fetches(), 2);
    // Forged kids do not make the client fetch again within the minute.
    e.idp.set(|b| b.signing = Signing::UnknownKid);
    for _ in 0..3 {
        assert_eq!(
            sign_on(&e, &c, Purpose::Login, "ada")
                .await
                .unwrap_err()
                .reason,
            "kid"
        );
    }
    assert_eq!(e.idp.jwks_fetches(), 2);
}

#[tokio::test]
async fn discovery_rules_and_tls_trust() {
    let e = env().await;
    // The document names another issuer (OIDC Discovery §4.3).
    e.idp
        .set(|b| b.discovery_issuer = Some("https://evil.example/idp".to_owned()));
    let err = e.client().begin(Purpose::Login, e.now()).await.unwrap_err();
    assert_eq!(err.code, "sso.unavailable");
    assert!(err.detail.contains("issuer"), "{err}");
    // PKCE S256 not offered.
    e.idp.reset();
    e.idp.set(|b| b.no_s256 = true);
    let err = e.client().begin(Purpose::Login, e.now()).await.unwrap_err();
    assert!(err.detail.contains("S256"), "{err}");
    // A failed discovery is not retried for 10 s.
    let c = e.client();
    assert!(c.begin(Purpose::Login, e.now()).await.is_err());
    e.idp.reset();
    let fetches = e.idp.discovery_fetches();
    assert!(c.begin(Purpose::Login, e.now()).await.is_err());
    assert_eq!(e.idp.discovery_fetches(), fetches);
    e.advance(11);
    c.begin(Purpose::Login, e.now()).await.unwrap();
    // The provider's certificate is not trusted without its CA: TLS fails.
    let other = MockIdp::start(MockOptions {
        client_id: "logicproof".to_owned(),
        client_secret: None,
        redirect_uri: REDIRECT.to_owned(),
        port: 0,
        clock: Arc::new(|| T0),
    })
    .await;
    std::fs::write(e.dir.join("other-ca.pem"), &other.ca_pem).unwrap();
    let mut cfg = e.config();
    cfg.ca_file = Some(e.dir.join("other-ca.pem"));
    let err = OidcClient::new(cfg, CB)
        .unwrap()
        .begin(Purpose::Login, e.now())
        .await
        .unwrap_err();
    assert!(err.detail.contains("TLS"), "{err}");
}

#[tokio::test]
async fn static_endpoints_and_jwks_file() {
    let e = env().await;
    // Fetch the JWK set once to put it in a file, as an operator would.
    let http = lp_oidc::http::HttpClient::new(
        &lp_oidc::http::Trust::Only(lp_oidc::pem_certificates(e.idp.ca_pem.as_bytes()).unwrap()),
        std::time::Duration::from_secs(5),
        65_536,
        vec![format!("127.0.0.1:{}", e.idp.port)],
    )
    .unwrap();
    let jwks = http
        .get(&lp_oidc::url::Url::https(&format!("{}/jwks", e.idp.issuer)).unwrap())
        .await
        .unwrap();
    std::fs::write(e.dir.join("jwks.json"), &jwks.body).unwrap();
    let mut cfg = e.config();
    cfg.endpoints = Some(lp_oidc::StaticEndpoints {
        authorization_endpoint: format!("{}/authorize", e.idp.issuer),
        token_endpoint: format!("{}/token", e.idp.issuer),
        jwks_uri: None,
        end_session_endpoint: None,
    });
    cfg.jwks_file = Some(e.dir.join("jwks.json"));
    let c = OidcClient::new(cfg, CB).unwrap();
    let before = (e.idp.discovery_fetches(), e.idp.jwks_fetches());
    sign_on(&e, &c, Purpose::Login, "ada").await.unwrap();
    assert_eq!(
        (e.idp.discovery_fetches(), e.idp.jwks_fetches()),
        before,
        "no discovery, no JWKS fetch"
    );
    assert!(c.logout_url(None).is_none());
}

/// Internal review OIDC-R-02: anyone can start sign-in flows; a flood of them evicts sign-in
/// flows only, never a signed-in approver's pending re-authentication.
#[tokio::test]
async fn login_flood_does_not_evict_reauthentication() {
    let e = env().await;
    let c = e.client();
    let now = e.now();
    let state_of = |url: &str| lp_oidc_mock::query_of(url)["state"].clone();
    let reauth = c
        .begin(
            Purpose::Reauth {
                actor_id: "p-1".to_owned(),
                session_key: "k".to_owned(),
            },
            now,
        )
        .await
        .unwrap();
    let first_login = c.begin(Purpose::Login, now).await.unwrap();
    for _ in 0..lp_oidc::MAX_FLOWS {
        c.begin(Purpose::Login, now + 1).await.unwrap();
    }
    assert_eq!(c.flows_in_progress(), lp_oidc::MAX_FLOWS);
    // The oldest sign-in flow went; the older re-authentication flow stayed.
    assert_eq!(
        c.take_flow(
            &state_of(&first_login.authorization_url),
            Some(&first_login.binding),
            now + 2
        )
        .unwrap_err()
        .code,
        "sso.state"
    );
    let flow = c
        .take_flow(
            &state_of(&reauth.authorization_url),
            Some(&reauth.binding),
            now + 2,
        )
        .unwrap();
    assert_eq!(flow.purpose.as_str(), "reauth");
}

/// Internal review OIDC-R-06: many sign-in starts at once (anyone can send them) make one
/// discovery request, not one each — before the first document and when it is stale.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_sign_in_starts_make_one_discovery_request() {
    let e = env().await;
    let c = Arc::new(e.client());
    let burst = |now: u64| {
        let tasks: Vec<_> = (0..32)
            .map(|_| {
                let c = Arc::clone(&c);
                tokio::spawn(async move { c.begin(Purpose::Login, now).await.is_ok() })
            })
            .collect();
        async move {
            let mut ok = 0;
            for t in tasks {
                ok += usize::from(t.await.unwrap());
            }
            ok
        }
    };
    // No document yet: one request; the starts that came while it ran are refused.
    let ok = burst(e.now()).await;
    assert!(ok >= 1, "the start that fetched the document succeeds");
    assert_eq!(e.idp.discovery_fetches(), 1);
    // Stale after an hour: one refresh; everyone else gets the stale document meanwhile.
    e.advance(lp_oidc::CACHE_TTL_SECS + 1);
    assert_eq!(burst(e.now()).await, 32);
    assert_eq!(e.idp.discovery_fetches(), 2);
    // Fresh again: no request.
    assert_eq!(burst(e.now()).await, 32);
    assert_eq!(e.idp.discovery_fetches(), 2);
}
