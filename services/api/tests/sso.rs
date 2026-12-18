//! Single sign-on through the server (ADR-0041, FR-081) against the test-only mock provider
//! (`lp-oidc-mock`, 127.0.0.1, TLS with a throwaway CA, RFC 7515/7517 example keys). The
//! browser is played by hand: `GET /api/v1/sso/login` → the provider's authorization URL →
//! the mock signs the subject in → `GET /api/v1/sso/callback` with the flow cookie.
//!
//! Covered: the admin-approval path (request, account created by an administrator, sign-in),
//! just-in-time accounts without roles, self-linking from a password session, refusals
//! (replayed `state`, missing flow cookie, bad signature, disabled account, unlinked
//! subject), re-authentication for approval (fresh, stale `auth_time`, older than 5 minutes,
//! another subject, a password instead), the signed approval naming `oidc`, four-eyes with an
//! account an administrator created, RP-initiated logout and unlinking, and that the audit
//! trail holds no token, code or raw subject.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    reason = "integration tests"
)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use http_body_util::BodyExt as _;
use lp_evidence::{FileSigner, Signer as _};
use lp_oidc_mock::{AuthTime, MockIdp, MockOptions, Signing};
use serde_json::{Value, json};
use tower::ServiceExt as _;

const PW: &str = "correct horse battery staple";
const SECRET: &str = "mock client secret for the server tests";
const REDIRECT: &str = "http://127.0.0.1:8080/api/v1/sso/callback";
const T0: u64 = 1_797_413_400;
const REASON: &str = "Reviewed the path to SF-03 and the suggested re-test VT-03.";

struct SharedClock(Arc<AtomicU64>);

impl lp_server::Clock for SharedClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), t).unwrap();
        }
    }
}

/// `lp-analyzer`, built once into this test's target folder.
fn analyzer_bin() -> PathBuf {
    static BIN: OnceLock<PathBuf> = OnceLock::new();
    BIN.get_or_init(|| {
        let exe = std::env::current_exe().unwrap();
        let profile_dir = exe.parent().unwrap().parent().unwrap().to_owned();
        let target = profile_dir.parent().unwrap().to_owned();
        let profile = profile_dir
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_owned();
        let mut cmd = Command::new(env!("CARGO"));
        cmd.current_dir(repo())
            .args(["build", "--locked", "--quiet", "-p", "lp-analyzer"])
            .arg("--target-dir")
            .arg(&target);
        match profile.as_str() {
            "debug" => {}
            "release" => {
                cmd.arg("--release");
            }
            other => {
                cmd.args(["--profile", other]);
            }
        }
        assert!(
            cmd.status().unwrap().success(),
            "building lp-analyzer failed"
        );
        profile_dir.join(format!("lp-analyzer{}", std::env::consts::EXE_SUFFIX))
    })
    .clone()
}

fn sandbox_mode() -> lp_server::config::SandboxMode {
    let ok = Command::new(analyzer_bin())
        .arg("sandbox-status")
        .env_clear()
        .output()
        .unwrap()
        .status
        .success();
    if ok {
        lp_server::config::SandboxMode::Required
    } else {
        lp_server::config::SandboxMode::BestEffort
    }
}

struct H {
    app: Router,
    dir: PathBuf,
    state: Arc<lp_server::AppState>,
    key: lp_evidence::PublicKey,
    idp: MockIdp,
    clock: Arc<AtomicU64>,
}

#[derive(Clone)]
struct Who {
    cookie: String,
    csrf: String,
}

struct Res {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    body: Vec<u8>,
}

impl Res {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }

    fn code(&self) -> String {
        self.json()["code"].as_str().unwrap_or("").to_owned()
    }

    fn location(&self) -> String {
        self.headers[header::LOCATION].to_str().unwrap().to_owned()
    }

    /// `name=value` of every `Set-Cookie`.
    fn cookies(&self) -> Vec<String> {
        self.headers
            .get_all(header::SET_COOKIE)
            .iter()
            .map(|v| v.to_str().unwrap().split(';').next().unwrap().to_owned())
            .collect()
    }
}

/// A server with the press fixture, users admin, alice (author + safety approver), bob (safety
/// approver), and single sign-on against a fresh mock provider.
async fn harness(name: &str, provisioning: &str) -> H {
    harness_with(name, provisioning, |_| {}).await
}

/// [`harness`] with a change to the server configuration.
async fn harness_with(
    name: &str,
    provisioning: &str,
    change: impl FnOnce(&mut lp_server::Config),
) -> H {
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
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-server-sso-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.join("inputs");
    let press = repo().join("crates/lp-safety/tests/projects/press");
    copy_dir(&press, &root.join("press/old"));
    copy_dir(&press, &root.join("press/new"));
    let f = root.join("press/new/safety/SafetyMain.s7dcl");
    let t = std::fs::read_to_string(&f).unwrap();
    let edited = t.replace(
        "\"SafeData\".out := #Enable AND \"SafeData\".release;",
        "\"SafeData\".out := #Enable OR \"SafeData\".release;",
    );
    assert_ne!(t, edited);
    std::fs::write(&f, edited).unwrap();
    let data = repo().join("crates/lp-safety/tests/data");
    std::fs::copy(
        data.join("press-register.json"),
        root.join("press/register.json"),
    )
    .unwrap();
    std::fs::copy(data.join("press-hints.json"), root.join("press/hints.json")).unwrap();
    let signer = FileSigner::from_seed(&[42; 32]);
    let key_path = dir.join("server.key");
    std::fs::write(&key_path, signer.to_pem().as_bytes()).unwrap();
    std::fs::write(dir.join("idp-ca.pem"), &idp.ca_pem).unwrap();
    std::fs::write(dir.join("client-secret"), format!("{SECRET}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        for f in ["server.key", "client-secret"] {
            std::fs::set_permissions(dir.join(f), std::fs::Permissions::from_mode(0o600)).unwrap();
        }
    }
    let sso: lp_oidc::SsoConfig = serde_json::from_value(json!({
        "display_name": "Mock IdP",
        "issuer": idp.issuer,
        "client_id": "logicproof",
        "client_secret_file": dir.join("client-secret"),
        "redirect_uri": REDIRECT,
        "ca_file": dir.join("idp-ca.pem"),
        "provisioning": provisioning,
    }))
    .unwrap();
    let config = lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir: dir.join("data"),
        input_root: root,
        input_root_label: "test inputs".to_owned(),
        signing_key: key_path,
        web_dist: None,
        behind_tls: false,
        audit_checkpoint_copy: None,
        two_admin_rule: false,
        approver_may_disposition: false,
        clear_drafts_on_sign_out: false,
        rate_limit: lp_server::limit::RateLimitConfig::default(),
        analysis: lp_server::config::AnalysisConfig::default(),
        allowed_hosts: Vec::new(),
        sso: Some(sso),
        store: lp_server::testing::store_for_test(&dir),
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(analyzer_bin()),
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
    };
    let mut config = config;
    change(&mut config);
    let server_clock = SharedClock(Arc::clone(&clock));
    for (u, admin) in [("admin", true), ("alice", false), ("bob", false)] {
        lp_server::add_user(
            &config,
            &server_clock,
            u,
            &format!("{u} Example"),
            PW,
            admin,
        )
        .unwrap();
    }
    let state = lp_server::AppState::open(config, Arc::new(server_clock)).unwrap();
    H {
        app: lp_server::app(Arc::clone(&state)),
        dir,
        state,
        key: signer.public_key(),
        idp,
        clock,
    }
}

impl H {
    fn advance(&self, secs: u64) {
        self.clock.fetch_add(secs, Ordering::SeqCst);
    }

    async fn raw(
        &self,
        method: Method,
        path: &str,
        cookies: &[&str],
        csrf: Option<&str>,
        body: Option<Value>,
    ) -> Res {
        let mut b = Request::builder().method(method).uri(path);
        if !cookies.is_empty() {
            b = b.header(header::COOKIE, cookies.join("; "));
        }
        if let Some(t) = csrf {
            b = b.header("x-csrf-token", t);
        }
        let req = match body {
            Some(v) => b
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(serde_json::to_vec(&v).unwrap()))
                .unwrap(),
            None => b.body(Body::empty()).unwrap(),
        };
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        Res {
            status,
            headers,
            body,
        }
    }

    /// An anonymous `GET` as it arrives from the client address `peer` (the server reads the
    /// peer from the connection, ADR-0056), with optional extra headers.
    async fn from(&self, peer: &str, path: &str, cookies: &[&str], extra: &[(&str, &str)]) -> Res {
        let mut b = Request::builder().method(Method::GET).uri(path);
        if !cookies.is_empty() {
            b = b.header(header::COOKIE, cookies.join("; "));
        }
        for (k, v) in extra {
            b = b.header(*k, *v);
        }
        let mut req = b.body(Body::empty()).unwrap();
        let addr = std::net::SocketAddr::new(peer.parse().unwrap(), 40000);
        req.extensions_mut()
            .insert(axum::extract::ConnectInfo(addr));
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
        Res {
            status,
            headers,
            body,
        }
    }

    async fn get(&self, path: &str, who: &Who) -> Res {
        self.raw(Method::GET, path, &[&who.cookie], None, None)
            .await
    }

    async fn post(&self, path: &str, who: &Who, body: Value) -> Res {
        self.raw(
            Method::POST,
            path,
            &[&who.cookie],
            Some(&who.csrf),
            Some(body),
        )
        .await
    }

    async fn call(&self, method: Method, path: &str, who: &Who, body: Option<Value>) -> Res {
        self.raw(method, path, &[&who.cookie], Some(&who.csrf), body)
            .await
    }

    async fn login(&self, user: &str) -> Who {
        let r = self
            .raw(
                Method::POST,
                "/api/v1/session",
                &[],
                None,
                Some(json!({"username": user, "password": PW})),
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&r.body)
        );
        Who {
            cookie: r.cookies()[0].clone(),
            csrf: r.json()["csrf_token"].as_str().unwrap().to_owned(),
        }
    }

    /// The account holder's password proof before a link (ADR-0056 §2).
    async fn link_proof(&self, who: &Who, password: &str) -> Res {
        self.post(
            "/api/v1/session/sso/link",
            who,
            json!({ "password": password }),
        )
        .await
    }

    /// `GET /api/v1/sso/login?purpose=link` from `who`'s session, without a proof of its own.
    async fn link_start(&self, who: &Who) -> Res {
        self.raw(
            Method::GET,
            "/api/v1/sso/login?purpose=link",
            &[&who.cookie],
            None,
            None,
        )
        .await
    }

    /// Starts a sign-on; returns the provider's authorization URL and the flow cookie. A link
    /// is preceded by the password proof.
    async fn start(&self, purpose: &str, session: Option<&Who>) -> (String, String) {
        if let (Some(w), "link") = (session, purpose) {
            let r = self.link_proof(w, PW).await;
            assert_eq!(
                r.status,
                StatusCode::NO_CONTENT,
                "{}",
                String::from_utf8_lossy(&r.body)
            );
        }
        let cookies: Vec<&str> = session.map(|w| w.cookie.as_str()).into_iter().collect();
        let r = self
            .raw(
                Method::GET,
                &format!("/api/v1/sso/login?purpose={purpose}"),
                &cookies,
                None,
                None,
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::SEE_OTHER,
            "{}",
            String::from_utf8_lossy(&r.body)
        );
        let flow = r
            .cookies()
            .into_iter()
            .find(|c| c.starts_with("lp_sso="))
            .expect("flow cookie");
        let set = r.headers[header::SET_COOKIE].to_str().unwrap();
        assert!(
            set.contains("HttpOnly") && set.contains("SameSite=Lax"),
            "{set}"
        );
        (r.location(), flow)
    }

    /// The callback request the browser makes after the provider redirects back.
    async fn back(&self, redirect: &str, cookies: &[&str]) -> Res {
        let path = redirect.strip_prefix("http://127.0.0.1:8080").unwrap();
        self.raw(Method::GET, path, cookies, None, None).await
    }

    /// A whole sign-on of `subject` for `purpose`: the callback's answer.
    async fn sso(&self, purpose: &str, session: Option<&Who>, subject: &str) -> Res {
        let (url, flow) = self.start(purpose, session).await;
        let redirect = self.idp.authorize(&url, subject).unwrap();
        let mut cookies = vec![flow.as_str()];
        if let Some(w) = session {
            cookies.push(&w.cookie);
        }
        self.back(&redirect, &cookies).await
    }

    /// Signs `subject` in; the new session.
    async fn sso_login(&self, subject: &str) -> Who {
        let r = self.sso("login", None, subject).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
        assert_eq!(r.location(), "/", "{:?}", r.headers);
        let cookie = r
            .cookies()
            .into_iter()
            .find(|c| c.starts_with("lp_session="))
            .expect("session cookie");
        let s = self
            .raw(Method::GET, "/api/v1/session", &[&cookie], None, None)
            .await;
        assert_eq!(s.status, StatusCode::OK);
        assert_eq!(s.json()["auth_method"], "sso");
        Who {
            cookie,
            csrf: s.json()["csrf_token"].as_str().unwrap().to_owned(),
        }
    }

    fn audit(&self) -> (Vec<lp_evidence::audit::AuditEntry>, String) {
        let log = self.state.audit_log_bytes().unwrap();
        let entries = lp_evidence::audit::verify_chain(&log).unwrap();
        (entries, String::from_utf8(log).unwrap())
    }

    fn actions(&self) -> Vec<String> {
        self.audit()
            .0
            .iter()
            .map(|e| e.input.action.clone())
            .collect()
    }

    /// Admin creates the project; alice author + safety approver, bob safety approver.
    async fn project(&self, admin: &Who) -> String {
        let r = self
            .post("/api/v1/projects", admin, json!({"name": "Press line"}))
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
        let pid = r.json()["id"].as_str().unwrap().to_owned();
        for (u, roles) in [
            ("alice", json!(["author", "safety-approver"])),
            ("bob", json!(["safety-approver"])),
        ] {
            self.grant(admin, &pid, u, roles).await;
        }
        pid
    }

    async fn grant(&self, admin: &Who, pid: &str, user: &str, roles: Value) {
        let r = self
            .call(
                Method::PUT,
                &format!("/api/v1/projects/{pid}/members/{user}"),
                admin,
                Some(json!({ "roles": roles })),
            )
            .await;
        assert_eq!(r.status, StatusCode::NO_CONTENT, "{user}");
    }

    /// The author creates, dispositions and submits an analysis; its id.
    async fn submitted(&self, pid: &str, author: &Who) -> String {
        let r = self
            .post(
                &format!("/api/v1/projects/{pid}/analyses"),
                author,
                json!({
                    "title": "Release logic edit",
                    "old_path": "press/old",
                    "new_path": "press/new",
                    "register_path": "press/register.json",
                    "hints_path": "press/hints.json"
                }),
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::ACCEPTED,
            "{}",
            String::from_utf8_lossy(&r.body)
        );
        let jid = r.json()["id"].as_str().unwrap().to_owned();
        let mut aid = None;
        for _ in 0..12_000 {
            let j = self
                .get(&format!("/api/v1/projects/{pid}/jobs/{jid}"), author)
                .await
                .json();
            if j["state"] == "done" {
                aid = Some(j["analysis_id"].as_str().unwrap().to_owned());
                break;
            }
            assert_ne!(j["state"], "failed", "{j}");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        let aid = aid.expect("job finished");
        let d = self
            .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), author)
            .await
            .json();
        for f in d["findings"].as_array().unwrap() {
            let allowed = f["allowed"].as_array().unwrap();
            let kind = if allowed.iter().any(|k| k == "confirmed") {
                "confirmed"
            } else {
                "not-relevant"
            };
            let r = self
                .call(
                    Method::PUT,
                    &format!(
                        "/api/v1/projects/{pid}/analyses/{aid}/findings/{}/disposition",
                        f["id"].as_str().unwrap()
                    ),
                    author,
                    Some(json!({"kind": kind, "justification": "Checked against the evidence path during the review."})),
                )
                .await;
            assert_eq!(
                r.status,
                StatusCode::OK,
                "{}",
                String::from_utf8_lossy(&r.body)
            );
        }
        let r = self
            .decide(pid, &aid, author, json!({"action": "submit"}))
            .await;
        assert_eq!(
            r.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&r.body)
        );
        aid
    }

    async fn decide(&self, pid: &str, aid: &str, who: &Who, body: Value) -> Res {
        self.post(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/decisions"),
            who,
            body,
        )
        .await
    }

    async fn approve(&self, pid: &str, aid: &str, who: &Who, password: Option<&str>) -> Res {
        let mut body = json!({"action": "approve", "reason": REASON, "statement_confirmed": true});
        if let Some(p) = password {
            body["password"] = json!(p);
        }
        self.decide(pid, aid, who, body).await
    }

    async fn fresh(&self, who: &Who) -> bool {
        let r = self.get("/api/v1/session/reauth", who).await;
        assert_eq!(r.status, StatusCode::OK);
        r.json()["fresh"].as_bool().unwrap()
    }
}

impl Drop for H {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The audit trail of single sign-on holds the issuer and the SHA-256 of the subject; never a
/// raw subject, an authorization code, a token or the client secret.
fn assert_no_secrets(text: &str, subjects: &[&str]) {
    for s in subjects {
        assert!(
            !text.contains(&format!("\"{s}\"")),
            "raw subject {s} in the audit trail"
        );
    }
    for bad in ["code-", "eyJ", SECRET, "id_token"] {
        assert!(!text.contains(bad), "{bad} in the audit trail");
    }
}

#[tokio::test]
async fn admin_approves_a_sign_in_request_then_the_person_signs_in() {
    let h = harness("approval", "admin-approval").await;
    let r = h.raw(Method::GET, "/api/v1/sso", &[], None, None).await;
    assert_eq!(
        r.json(),
        json!({"enabled": true, "display_name": "Mock IdP"})
    );

    // An unlinked subject gets no session; a request is recorded (audited once).
    for _ in 0..2 {
        let r = h.sso("login", None, "carol-idp").await;
        assert_eq!(r.location(), "/?sso_error=sso.pending");
        assert!(r.cookies().iter().all(|c| !c.starts_with("lp_session=")));
    }
    let admin = h.login("admin").await;
    let reqs = h.get("/api/v1/sso/requests", &admin).await.json();
    assert_eq!(reqs.as_array().unwrap().len(), 1, "{reqs}");
    assert_eq!(reqs[0]["subject"], "carol-idp");
    assert_eq!(reqs[0]["username_hint"], "carol-idp");
    assert_eq!(reqs[0]["attempts"], 2);
    assert_eq!(reqs[0]["issuer"], h.idp.issuer.as_str());
    let rid = reqs[0]["id"].as_str().unwrap().to_owned();
    // Not for others.
    let alice = h.login("alice").await;
    assert_eq!(
        h.get("/api/v1/sso/requests", &alice).await.code(),
        "rbac.admin-only"
    );
    let r = h
        .post(
            &format!("/api/v1/sso/requests/{rid}/account"),
            &alice,
            json!({"username": "carol", "display_name": "Carol Example"}),
        )
        .await;
    assert_eq!(r.code(), "rbac.admin-only");
    // Invalid names are refused like local accounts.
    let r = h
        .post(
            &format!("/api/v1/sso/requests/{rid}/account"),
            &admin,
            json!({"username": "carol smith", "display_name": "Carol Example"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = h
        .post(
            &format!("/api/v1/sso/requests/{rid}/account"),
            &admin,
            json!({"username": "carol", "display_name": "Carol Example"}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(r.json()["sso_linked"], true);
    assert_eq!(r.json()["has_password"], false);
    assert_eq!(r.json()["admin"], false);
    assert_eq!(
        h.get("/api/v1/sso/requests", &admin).await.json(),
        json!([])
    );

    // The account has no password: a password login is refused like an unknown name.
    for pw in [PW, ""] {
        let r = h
            .raw(
                Method::POST,
                "/api/v1/session",
                &[],
                None,
                Some(json!({"username": "carol", "password": pw})),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{pw}");
    }

    // Single sign-on works now.
    let carol = h.sso_login("carol-idp").await;
    let s = h.get("/api/v1/session", &carol).await.json();
    assert_eq!(s["user"]["username"], "carol");
    assert_eq!(s["user"]["sso_linked"], true);
    // No roles came with the sign-in.
    assert_eq!(h.get("/api/v1/projects", &carol).await.json(), json!([]));
    // A password session cannot ask for SSO re-authentication.
    let r = h
        .raw(
            Method::GET,
            "/api/v1/sso/login?purpose=reauth",
            &[&admin.cookie],
            None,
            None,
        )
        .await;
    assert_eq!(r.code(), "sso.reauth-not-sso");

    // Logout: RP-initiated logout URL for the SSO session (id_token_hint, client_id), 204 for
    // a password session.
    let r = h
        .call(Method::DELETE, "/api/v1/session", &carol, None)
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let url = r.json()["idp_logout_url"].as_str().unwrap().to_owned();
    assert!(
        url.starts_with(&format!(
            "{}/logout?client_id=logicproof&id_token_hint=eyJ",
            h.idp.issuer
        )),
        "{url}"
    );
    assert_eq!(
        h.get("/api/v1/session", &carol).await.status,
        StatusCode::UNAUTHORIZED
    );
    let r = h
        .call(Method::DELETE, "/api/v1/session", &alice, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);

    // Unlinking ends the person's SSO sessions; the next sign-in is a request again.
    let carol = h.sso_login("carol-idp").await;
    let r = h
        .call(Method::DELETE, "/api/v1/users/carol/sso", &admin, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        h.get("/api/v1/session", &carol).await.status,
        StatusCode::UNAUTHORIZED
    );
    let r = h
        .call(Method::DELETE, "/api/v1/users/carol/sso", &admin, None)
        .await;
    assert_eq!(r.code(), "sso.not-linked");
    assert_eq!(
        h.sso("login", None, "carol-idp").await.location(),
        "/?sso_error=sso.pending"
    );
    // Dismissing a request is audited.
    let rid = h.get("/api/v1/sso/requests", &admin).await.json()[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = h
        .call(
            Method::DELETE,
            &format!("/api/v1/sso/requests/{rid}"),
            &admin,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = h
        .call(
            Method::DELETE,
            &format!("/api/v1/sso/requests/{rid}"),
            &admin,
            None,
        )
        .await;
    assert_eq!(r.code(), "sso.request-not-found");

    let actions = h.actions();
    let sso: Vec<&str> = actions
        .iter()
        .map(String::as_str)
        .filter(|a| a.starts_with("sso.") || *a == "user-create")
        .skip(3) // the three offline accounts
        .collect();
    assert_eq!(
        sso,
        [
            "sso.request",
            "user-create",
            "sso.login",
            "sso.login",
            "sso.unlink",
            "sso.request",
            "sso.request-dismiss"
        ]
    );
    let (entries, text) = h.audit();
    let login = entries
        .iter()
        .find(|e| e.input.action == "sso.login")
        .unwrap();
    assert_eq!(login.input.object_type, "sso-identity");
    let want = lp_canon::sha256(format!("{}\ncarol-idp", h.idp.issuer).as_bytes()).to_hex();
    assert_eq!(login.input.object_id, want);
    assert_no_secrets(&text, &["carol-idp"]);
}

#[tokio::test]
async fn just_in_time_accounts_get_no_roles() {
    let h = harness("jit", "just-in-time").await;
    let dave = h.sso_login("dave").await;
    let s = h.get("/api/v1/session", &dave).await.json();
    assert_eq!(s["user"]["username"], "dave");
    assert_eq!(s["user"]["display_name"], "dave (mock)");
    assert_eq!(s["user"]["admin"], false);
    assert_eq!(s["user"]["has_password"], false);
    assert_eq!(h.get("/api/v1/projects", &dave).await.json(), json!([]));
    // A name already taken gets a suffix; the same subject reuses its account.
    let admin = h.login("admin").await;
    let r = h
        .call(Method::DELETE, "/api/v1/users/dave/sso", &admin, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let again = h.sso_login("dave").await;
    let s = h.get("/api/v1/session", &again).await.json();
    assert_eq!(s["user"]["username"], "dave-2");
    let third = h.sso_login("dave").await;
    assert_eq!(
        h.get("/api/v1/session", &third).await.json()["user"]["username"],
        "dave-2"
    );
    let (entries, text) = h.audit();
    let created: Vec<_> = entries
        .iter()
        .filter(|e| e.input.action == "user-create")
        .skip(3)
        .collect();
    assert_eq!(created.len(), 2);
    assert!(
        created
            .iter()
            .all(|e| e.input.actor_id == lp_server::SSO_ACTOR)
    );
    assert_no_secrets(&text, &["dave"]);
}

#[tokio::test]
async fn refusals_reach_the_web_app_as_codes() {
    let h = harness("refusals", "admin-approval").await;
    let admin = h.login("admin").await;
    // Link bob's account from his password session.
    let bob_pw = h.login("bob").await;
    let r = h.sso("link", Some(&bob_pw), "bob-idp").await;
    assert_eq!(r.location(), "/?sso=linked#/account");
    let s = h.get("/api/v1/session", &bob_pw).await.json();
    assert_eq!(s["user"]["sso_linked"], true);
    assert_eq!(s["auth_method"], "password");
    // Linking again, or another account to the same identity, is refused.
    let r = h
        .raw(
            Method::GET,
            "/api/v1/sso/login?purpose=link",
            &[&bob_pw.cookie],
            None,
            None,
        )
        .await;
    assert_eq!(r.location(), "/?sso_error=sso.already-linked#/account");
    let alice = h.login("alice").await;
    let r = h.sso("link", Some(&alice), "bob-idp").await;
    assert_eq!(r.location(), "/?sso_error=sso.link-taken#/account");
    // Link needs a session.
    let r = h
        .raw(
            Method::GET,
            "/api/v1/sso/login?purpose=link",
            &[],
            None,
            None,
        )
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);

    // Replayed state: the second use of the same redirect is refused.
    let (url, flow) = h.start("login", None).await;
    let redirect = h.idp.authorize(&url, "bob-idp").unwrap();
    let first = h.back(&redirect, &[&flow]).await;
    assert_eq!(first.location(), "/");
    let second = h.back(&redirect, &[&flow]).await;
    assert_eq!(second.location(), "/?sso_error=sso.state");
    assert!(
        second
            .cookies()
            .iter()
            .all(|c| !c.starts_with("lp_session="))
    );
    // The flow cookie of another browser (or none) does not fit.
    let (url, _) = h.start("login", None).await;
    let redirect = h.idp.authorize(&url, "bob-idp").unwrap();
    let (_, other) = h.start("login", None).await;
    assert_eq!(
        h.back(&redirect, &[&other]).await.location(),
        "/?sso_error=sso.state"
    );
    let (url, _) = h.start("login", None).await;
    let redirect = h.idp.authorize(&url, "bob-idp").unwrap();
    assert_eq!(
        h.back(&redirect, &[]).await.location(),
        "/?sso_error=sso.state"
    );
    // An expired flow (10 minutes).
    let (url, flow) = h.start("login", None).await;
    let redirect = h.idp.authorize(&url, "bob-idp").unwrap();
    h.advance(lp_oidc::FLOW_TTL_SECS + 1);
    assert_eq!(
        h.back(&redirect, &[&flow]).await.location(),
        "/?sso_error=sso.state"
    );

    // Token problems: refused and audited with the reason.
    for (set, code) in [
        (Signing::WrongKey, "sso.id-token"),
        (Signing::Hs256WithPublicKey, "sso.id-token"),
        (Signing::NoneAlg, "sso.id-token"),
        (Signing::UnknownKid, "sso.id-token"),
    ] {
        h.idp.set(|b| b.signing = set);
        let r = h.sso("login", None, "bob-idp").await;
        assert_eq!(r.location(), format!("/?sso_error={code}"), "{set:?}");
        assert!(r.cookies().iter().all(|c| !c.starts_with("lp_session=")));
    }
    h.idp.reset();
    h.idp.set(|b| b.aud = Some(json!("someone-else")));
    assert_eq!(
        h.sso("login", None, "bob-idp").await.location(),
        "/?sso_error=sso.id-token"
    );
    h.idp.reset();
    h.idp.set(|b| b.exp_offset = -400);
    assert_eq!(
        h.sso("login", None, "bob-idp").await.location(),
        "/?sso_error=sso.id-token"
    );
    h.idp.reset();
    h.idp.set(|b| b.nonce = Some("another nonce".to_owned()));
    assert_eq!(
        h.sso("login", None, "bob-idp").await.location(),
        "/?sso_error=sso.id-token"
    );
    h.idp.reset();
    // The provider reports an error (the person cancelled).
    let (url, flow) = h.start("login", None).await;
    let state = lp_oidc_mock::query_of(&url)["state"].clone();
    let r = h
        .back(
            &format!("{REDIRECT}?error=access_denied&state={state}"),
            &[&flow],
        )
        .await;
    assert_eq!(r.location(), "/?sso_error=sso.denied");

    // A disabled account cannot sign in with its identity either.
    let r = h
        .call(
            Method::PUT,
            "/api/v1/users/bob",
            &admin,
            Some(json!({"disabled": true})),
        )
        .await;
    assert!(
        r.status.is_success(),
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(
        h.sso("login", None, "bob-idp").await.location(),
        "/?sso_error=sso.refused"
    );

    let (entries, text) = h.audit();
    let reasons: Vec<String> = entries
        .iter()
        .filter(|e| e.input.action == "sso.refused")
        .map(|e| {
            let d = lp_canon::Value::Object(e.input.details.clone());
            let v: Value = serde_json::from_str(&lp_canon::to_canonical_string(&d)).unwrap();
            format!(
                "{}/{}",
                v["code"].as_str().unwrap(),
                v["reason"].as_str().unwrap()
            )
        })
        .collect();
    assert_eq!(
        reasons,
        [
            "sso.link-taken/taken",
            "sso.id-token/signature",
            "sso.id-token/alg",
            "sso.id-token/alg",
            "sso.id-token/kid",
            "sso.id-token/aud",
            "sso.id-token/exp",
            "sso.id-token/nonce",
            // The provider's `error` on a sign-in is only logged: anyone can send it with a
            // flow they started (internal review OIDC-R-05).
            "sso.refused/disabled",
        ]
    );
    assert_no_secrets(&text, &["bob-idp"]);
}

#[tokio::test]
async fn approval_needs_a_fresh_sign_in_at_the_provider() {
    let h = harness("reauth", "admin-approval").await;
    let admin = h.login("admin").await;
    let pid = h.project(&admin).await;
    let alice = h.login("alice").await;
    let bob_pw = h.login("bob").await;
    assert_eq!(
        h.sso("link", Some(&bob_pw), "bob-idp").await.location(),
        "/?sso=linked#/account"
    );
    let aid = h.submitted(&pid, &alice).await;
    let bob = h.sso_login("bob-idp").await;
    assert_eq!(
        h.get("/api/v1/session", &bob).await.json()["user"]["has_password"],
        true
    );

    // No re-authentication yet; a password does not stand in for the provider.
    assert!(!h.fresh(&bob).await);
    for pw in [None, Some(PW)] {
        let r = h.approve(&pid, &aid, &bob, pw).await;
        assert_eq!(
            r.status,
            StatusCode::FORBIDDEN,
            "{}",
            String::from_utf8_lossy(&r.body)
        );
        assert_eq!(r.code(), "reauth.failed");
    }

    // The re-authentication request forces a fresh sign-in.
    let (url, flow) = h.start("reauth", Some(&bob)).await;
    let q = lp_oidc_mock::query_of(&url);
    assert_eq!(q["prompt"], "login");
    assert_eq!(q["max_age"], "0");
    // A provider that ignores it (old auth_time) is refused.
    h.idp.set(|b| b.auth_time = AuthTime::Offset(-3600));
    let redirect = h.idp.authorize(&url, "bob-idp").unwrap();
    let r = h.back(&redirect, &[&flow, &bob.cookie]).await;
    assert_eq!(
        r.location(),
        "/?sso_error=sso.reauth-stale&sso_purpose=reauth"
    );
    h.idp.set(|b| b.auth_time = AuthTime::Omit);
    let r = h.sso("reauth", Some(&bob), "bob-idp").await;
    assert_eq!(
        r.location(),
        "/?sso_error=sso.reauth-stale&sso_purpose=reauth"
    );
    h.idp.reset();
    // Someone else signing in at the provider does not re-authenticate bob.
    let r = h.sso("reauth", Some(&bob), "alice-idp").await;
    assert_eq!(
        r.location(),
        "/?sso_error=sso.reauth-other-user&sso_purpose=reauth"
    );
    assert!(!h.fresh(&bob).await);

    // A fresh sign-in counts for 5 minutes and one approval attempt.
    let r = h.sso("reauth", Some(&bob), "bob-idp").await;
    assert_eq!(r.location(), "/?sso=reauth-ok");
    assert!(h.fresh(&bob).await);
    h.advance(lp_oidc::REAUTH_MAX_AGE_SECS + 1);
    assert!(!h.fresh(&bob).await);
    let r = h.approve(&pid, &aid, &bob, None).await;
    assert_eq!(r.code(), "reauth.failed");
    // The re-authentication is bound to the session that asked: bob's password session
    // gains nothing from it.
    let r = h.sso("reauth", Some(&bob), "bob-idp").await;
    assert_eq!(r.location(), "/?sso=reauth-ok");
    assert!(!h.fresh(&bob_pw).await);
    let r = h.approve(&pid, &aid, &bob, None).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(r.json()["summary"]["status"], "approved");
    assert!(!h.fresh(&bob).await, "the re-authentication was used up");

    // The signed approval names the method.
    let rec = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/record"),
            &bob,
        )
        .await
        .body;
    let apf = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/approval"),
            &bob,
        )
        .await
        .body;
    let (checks, st) = lp_evidence::verify_approval(&apf, &h.key, &rec, None);
    assert!(checks.passed(), "{}", checks.render_text());
    assert_eq!(st.unwrap().reauthentication, "oidc");

    let (entries, text) = h.audit();
    let approval = entries
        .iter()
        .find(|e| e.input.action == "approval")
        .unwrap();
    let d = lp_canon::Value::Object(approval.input.details.clone());
    let v: Value = serde_json::from_str(&lp_canon::to_canonical_string(&d)).unwrap();
    assert_eq!(v["reauthentication"], "oidc");
    assert_eq!(
        entries
            .iter()
            .filter(|e| e.input.action == "sso.reauth")
            .count(),
        2
    );
    assert_no_secrets(&text, &["bob-idp", "alice-idp"]);
}

/// M8 review F-05 with single sign-on: an administrator who created an SSO account (and so
/// chose which identity signs in as it) controls that account, like setting its password.
#[tokio::test]
async fn an_admin_created_sso_account_counts_for_four_eyes() {
    let h = harness("four-eyes", "admin-approval").await;
    let admin = h.login("admin").await;
    let pid = h.project(&admin).await;
    // The administrator creates an author with a password they know…
    let r = h
        .post(
            "/api/v1/users",
            &admin,
            json!({"username": "p2-author", "display_name": "P2 Author", "password": PW, "admin": false}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    h.grant(&admin, &pid, "p2-author", json!(["author"])).await;
    // …and an approver account from a sign-in request.
    assert_eq!(
        h.sso("login", None, "erin-idp").await.location(),
        "/?sso_error=sso.pending"
    );
    let rid = h.get("/api/v1/sso/requests", &admin).await.json()[0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = h
        .post(
            &format!("/api/v1/sso/requests/{rid}/account"),
            &admin,
            json!({"username": "erin", "display_name": "Erin Example"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    h.grant(&admin, &pid, "erin", json!(["safety-approver"]))
        .await;
    let author = h.login("p2-author").await;
    let aid = h.submitted(&pid, &author).await;
    let erin = h.sso_login("erin-idp").await;
    assert_eq!(
        h.sso("reauth", Some(&erin), "erin-idp").await.location(),
        "/?sso=reauth-ok"
    );
    let r = h.approve(&pid, &aid, &erin, None).await;
    assert_eq!(
        r.status,
        StatusCode::FORBIDDEN,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert!(
        String::from_utf8_lossy(&r.body).contains("four-eyes.same-admin"),
        "{}",
        String::from_utf8_lossy(&r.body)
    );
}

/// Internal review OIDC-R-05: anyone can start a sign-in flow and send its callback with a
/// made-up provider error or code. Those refusals reach the web app as codes but do not grow
/// the audit trail (and so force no store write).
#[tokio::test]
async fn anonymous_forged_callbacks_do_not_grow_the_audit_trail() {
    let h = harness("flood", "admin-approval").await;
    let before = h.audit().0.len();
    for i in 0..10 {
        let (url, flow) = h.start("login", None).await;
        let state = lp_oidc_mock::query_of(&url)["state"].clone();
        let (query, code) = if i % 2 == 0 {
            (format!("error=access_denied&state={state}"), "sso.denied")
        } else {
            (format!("code=made-up-{i}&state={state}"), "sso.token")
        };
        let r = h.back(&format!("{REDIRECT}?{query}"), &[&flow]).await;
        assert_eq!(r.location(), format!("/?sso_error={code}"));
    }
    assert_eq!(h.audit().0.len(), before);
}

/// A `429 sso.rate-limited` problem with a `Retry-After` of `secs`; the detail names the scope.
fn assert_limited(r: &Res, secs: u64, scope: &str) {
    assert_eq!(
        r.status,
        StatusCode::TOO_MANY_REQUESTS,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(r.code(), "sso.rate-limited");
    assert_eq!(
        r.headers[header::CONTENT_TYPE].to_str().unwrap(),
        "application/problem+json"
    );
    assert_eq!(
        r.headers[header::RETRY_AFTER].to_str().unwrap(),
        secs.to_string()
    );
    let detail = r.json()["detail"].as_str().unwrap().to_owned();
    assert!(detail.contains(scope), "{detail}");
    assert!(
        detail.contains(&format!("try again in {secs} seconds")),
        "{detail}"
    );
}

/// ADR-0056 §1 (internal review OIDC-R-09): sign-in starts and callbacks are limited per client
/// address; another address is not affected; a refused request takes nothing; the limit
/// refills with time. IPv6 addresses of one /64 count together.
#[tokio::test]
async fn anonymous_sso_routes_are_limited_per_client_address() {
    let h = harness("limit-source", "admin-approval").await;
    let login = "/api/v1/sso/login?purpose=login";
    for _ in 0..10 {
        assert_eq!(
            h.from("198.51.100.7", login, &[], &[]).await.status,
            StatusCode::SEE_OTHER
        );
    }
    // 10 per minute: the next one in 6 seconds.
    assert_limited(
        &h.from("198.51.100.7", login, &[], &[]).await,
        6,
        "from your address",
    );
    h.advance(2);
    assert_limited(
        &h.from("198.51.100.7", login, &[], &[]).await,
        4,
        "from your address",
    );
    // Another address still signs in.
    assert_eq!(
        h.from("198.51.100.8", login, &[], &[]).await.status,
        StatusCode::SEE_OTHER
    );
    h.advance(4);
    assert_eq!(
        h.from("198.51.100.7", login, &[], &[]).await.status,
        StatusCode::SEE_OTHER
    );

    // IPv6: one /64 is one source.
    for i in 0..10 {
        let ip = format!("2001:db8:5:6::{i:x}");
        let r = h.from(&ip, login, &[], &[]).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
    }
    assert_limited(
        &h.from("2001:db8:5:6:ffff::1", login, &[], &[]).await,
        6,
        "from your address",
    );
    assert_eq!(
        h.from("2001:db8:5:7::1", login, &[], &[]).await.status,
        StatusCode::SEE_OTHER
    );

    // Forged callbacks: bounded per address too (each would be a log line).
    for i in 0..10 {
        let r = h
            .from(
                "203.0.113.9",
                &format!("/api/v1/sso/callback?state=forged-{i}&code=x"),
                &[],
                &[],
            )
            .await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
        assert_eq!(r.location(), "/?sso_error=sso.state");
    }
    assert_limited(
        &h.from(
            "203.0.113.9",
            "/api/v1/sso/callback?state=forged-x&code=x",
            &[],
            &[],
        )
        .await,
        6,
        "from your address",
    );
    // Link and re-authentication starts need a session and are not counted: the limited
    // address gets the session check, not 429.
    for purpose in ["link", "reauth"] {
        let r = h
            .from(
                "198.51.100.7",
                &format!("/api/v1/sso/login?purpose={purpose}"),
                &[],
                &[],
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{purpose}");
    }
    // A real sign-in completes meanwhile, even from the address whose forged callbacks are
    // refused: only callbacks that match no pending flow count.
    let (url, flow) = {
        let r = h.from("192.0.2.1", login, &[], &[]).await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
        let flow = r
            .cookies()
            .into_iter()
            .find(|c| c.starts_with("lp_sso="))
            .unwrap();
        (r.location(), flow)
    };
    let redirect = h.idp.authorize(&url, "erin-idp").unwrap();
    let path = redirect.strip_prefix("http://127.0.0.1:8080").unwrap();
    let r = h.from("203.0.113.9", path, &[&flow], &[]).await;
    assert_eq!(r.location(), "/?sso_error=sso.pending");
}

/// ADR-0056 §1 and the residual of OIDC-R-02: a flood of sign-in starts from many addresses
/// cannot push out a pending sign-in. Twelve thousand starts from twelve thousand addresses
/// over 500 seconds (without the limit they overflow the flow table of 10 000 and push out the
/// oldest flows, the pending one first) are cut by the global bucket to at most its burst plus
/// refill, so the sign-in started before the flood still completes; the refused ones get
/// `429` naming the server-wide limit.
#[tokio::test]
async fn a_flood_from_many_addresses_cannot_push_out_a_pending_sign_in() {
    let h = harness("limit-global", "admin-approval").await;
    let login = "/api/v1/sso/login?purpose=login";
    let r = h.from("192.0.2.1", login, &[], &[]).await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    let flow = r
        .cookies()
        .into_iter()
        .find(|c| c.starts_with("lp_sso="))
        .unwrap();
    let url = r.location();
    let (mut allowed, mut refused) = (0u64, 0u64);
    let mut global_refusal = None;
    for i in 0u32..12_000 {
        if i % 24 == 23 {
            h.advance(1);
        }
        let ip = std::net::Ipv4Addr::from(0x0a00_0000 + i).to_string();
        let r = h.from(&ip, login, &[], &[]).await;
        if r.status == StatusCode::SEE_OTHER {
            allowed += 1;
        } else {
            refused += 1;
            if global_refusal.is_none() {
                global_refusal = Some(r);
            }
        }
    }
    // The sign-in started before the flood is still pending and completes.
    let redirect = h.idp.authorize(&url, "pat-idp").unwrap();
    let path = redirect.strip_prefix("http://127.0.0.1:8080").unwrap();
    let r = h.from("192.0.2.1", path, &[&flow], &[]).await;
    assert_eq!(r.location(), "/?sso_error=sso.pending");
    // 300 at once and 10 per second over 500 seconds at most.
    let most = 300 + 10 * 500;
    assert!(allowed <= most, "{allowed}");
    assert!(allowed >= 1000, "{allowed}");
    assert_eq!(allowed + refused, 12_000);
    assert_limited(&global_refusal.unwrap(), 1, "on this server");
}

/// ADR-0056 §1: behind a listed reverse proxy the client address is the right-most
/// `X-Forwarded-For` entry that is not a proxy; from anyone else the header is ignored, so a
/// client cannot pick a fresh address per request.
#[tokio::test]
async fn forwarded_for_counts_only_from_listed_proxies() {
    let h = harness_with("limit-proxy", "admin-approval", |c| {
        c.rate_limit.trusted_proxies = vec!["127.0.0.1".parse().unwrap()];
    })
    .await;
    let login = "/api/v1/sso/login?purpose=login";
    for _ in 0..10 {
        let r = h
            .from(
                "127.0.0.1",
                login,
                &[],
                &[("x-forwarded-for", "203.0.113.1")],
            )
            .await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
    }
    let spoofed = [("x-forwarded-for", "198.51.100.99, 203.0.113.1")];
    assert_limited(
        &h.from("127.0.0.1", login, &[], &spoofed).await,
        6,
        "from your address",
    );
    // Another client behind the same proxy is its own source.
    let other = [("x-forwarded-for", "203.0.113.2")];
    assert_eq!(
        h.from("127.0.0.1", login, &[], &other).await.status,
        StatusCode::SEE_OTHER
    );
    // Not a listed proxy: a made-up header does not give a fresh bucket.
    for i in 0..10 {
        let xff = format!("192.0.2.{i}");
        let r = h
            .from("198.51.100.5", login, &[], &[("x-forwarded-for", &xff)])
            .await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
    }
    let r = h
        .from(
            "198.51.100.5",
            login,
            &[],
            &[("x-forwarded-for", "192.0.2.200")],
        )
        .await;
    assert_limited(&r, 6, "from your address");
}

/// The `details` of an audit entry as JSON.
fn details(e: &lp_evidence::audit::AuditEntry) -> Value {
    let d = lp_canon::Value::Object(e.input.details.clone());
    serde_json::from_str(&lp_canon::to_canonical_string(&d)).unwrap()
}

/// ADR-0056 §2 (internal review OIDC-R-08): a link needs the account holder's password just
/// before it starts (single use, 5 minutes, bound to the session), is listed for the holder,
/// can be removed by the holder, and ends when the password is changed or reset. Every link
/// and unlink is audited with who and why.
/// The browser form of `429 sso.rate-limited` (ADR-0062): a navigation gets a small HTML page
/// in the language of `Accept-Language`, with the page's own strict CSP; API clients and
/// `fetch()` keep the problem JSON. Same status and `Retry-After` either way; `Vary` names the
/// fields that chose the form.
fn assert_page(r: &Res, secs: u64, lang: &str, must: &[&str]) {
    assert_eq!(r.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(
        r.headers[header::CONTENT_TYPE].to_str().unwrap(),
        "text/html; charset=utf-8"
    );
    assert_eq!(r.headers[header::CONTENT_LANGUAGE].to_str().unwrap(), lang);
    assert_eq!(
        r.headers[header::RETRY_AFTER].to_str().unwrap(),
        secs.to_string()
    );
    assert_eq!(
        r.headers[header::VARY].to_str().unwrap(),
        "Accept, Accept-Language, Sec-Fetch-Mode"
    );
    assert_eq!(
        r.headers[header::CACHE_CONTROL].to_str().unwrap(),
        "no-store"
    );
    assert_eq!(
        r.headers["x-content-type-options"].to_str().unwrap(),
        "nosniff"
    );
    assert_eq!(r.headers[header::X_FRAME_OPTIONS].to_str().unwrap(), "DENY");
    let csp = r.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap();
    assert!(
        csp.starts_with("default-src 'none'; style-src 'sha256-")
            && csp.ends_with("; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"),
        "{csp}"
    );
    assert!(
        !csp.contains("unsafe") && !csp.contains("script-src"),
        "{csp}"
    );
    let body = String::from_utf8(r.body.clone()).unwrap();
    assert!(body.contains(&format!("<html lang=\"{lang}\">")), "{body}");
    assert!(body.contains("<a href=\"/\">"), "{body}");
    for m in must {
        assert!(body.contains(m), "{m} missing: {body}");
    }
    // The only style is the block the CSP hash allows.
    let style = body
        .split_once("<style>")
        .and_then(|(_, rest)| rest.split_once("</style>"))
        .map(|(s, _)| s)
        .unwrap();
    let hash = <base64ct::Base64 as base64ct::Encoding>::encode_string(
        lp_canon::sha256(style.as_bytes()).as_bytes(),
    );
    assert!(csp.contains(&format!("'sha256-{hash}'")), "{csp}");
    assert!(!body.contains("<script"), "{body}");
}

#[tokio::test]
async fn a_browser_gets_a_page_and_an_api_client_the_problem_json() {
    let h = harness_with("limit-page", "admin-approval", |c| {
        c.rate_limit.sso_start_global = lp_server::limit::Rate {
            burst: 10,
            per_minute: 60,
        };
    })
    .await;
    let login = "/api/v1/sso/login?purpose=login";
    let nav_en: &[(&str, &str)] = &[
        ("sec-fetch-mode", "navigate"),
        ("accept", "text/html,application/xhtml+xml,*/*;q=0.8"),
        ("accept-language", "en-GB,en;q=0.9"),
    ];
    let nav_de: &[(&str, &str)] = &[
        ("sec-fetch-mode", "navigate"),
        ("accept", "text/html,application/xhtml+xml,*/*;q=0.8"),
        ("accept-language", "de-DE,de;q=0.9,en;q=0.8"),
    ];
    for _ in 0..10 {
        assert_eq!(
            h.from("198.51.100.7", login, &[], nav_en).await.status,
            StatusCode::SEE_OTHER
        );
    }
    // Over the per-address limit: the page, English and German.
    assert_page(
        &h.from("198.51.100.7", login, &[], nav_en).await,
        6,
        "en",
        &[
            "<h1>Too many sign-in attempts</h1>",
            "from your network address",
            "Try again in 6 seconds.",
            "Back to sign-in",
            "sso.rate-limited",
        ],
    );
    assert_page(
        &h.from("198.51.100.7", login, &[], nav_de).await,
        6,
        "de",
        &[
            "<h1>Zu viele Anmeldeversuche</h1>",
            "Von Ihrer Netzwerkadresse",
            "Versuchen Sie es in 6 Sekunden erneut.",
            "Zurück zur Anmeldung",
        ],
    );
    // An older browser without fetch metadata: Accept decides.
    assert_page(
        &h.from(
            "198.51.100.7",
            login,
            &[],
            &[
                ("accept", "text/html, */*;q=0.1"),
                ("accept-language", "de"),
            ],
        )
        .await,
        6,
        "de",
        &[],
    );
    // API clients keep the JSON: no Accept, */*, application/json, and fetch() from a page
    // even when it asks for text/html (Sec-Fetch-Mode: cors).
    for extra in [
        &[][..],
        &[("accept", "*/*")][..],
        &[("accept", "application/json"), ("accept-language", "de")][..],
        &[("sec-fetch-mode", "cors"), ("accept", "text/html")][..],
    ] {
        let r = h.from("198.51.100.7", login, &[], extra).await;
        assert_limited(&r, 6, "from your address");
        assert_eq!(
            r.headers[header::VARY].to_str().unwrap(),
            "Accept, Accept-Language, Sec-Fetch-Mode"
        );
        assert_eq!(
            r.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap(),
            lp_server::testing::APP_CSP
        );
    }
    // A forged callback from a browser over its limit gets the page too.
    for i in 0..10 {
        let r = h
            .from(
                "203.0.113.9",
                &format!("/api/v1/sso/callback?state=forged-{i}&code=x"),
                &[],
                nav_en,
            )
            .await;
        assert_eq!(r.status, StatusCode::SEE_OTHER);
    }
    assert_page(
        &h.from(
            "203.0.113.9",
            "/api/v1/sso/callback?state=forged-x&code=x",
            &[],
            nav_en,
        )
        .await,
        6,
        "en",
        &["Too many sign-in attempts"],
    );
    // The limit of all addresses together (10 at once, used up by the first address): the
    // page says so.
    let r = h.from("192.0.2.50", login, &[], nav_en).await;
    assert_page(
        &r,
        1,
        "en",
        &["This server received too many", "Try again in 1 second."],
    );
    // Other pages and API answers keep the app policy.
    let r = h.raw(Method::GET, "/api/v1/sso", &[], None, None).await;
    assert_eq!(
        r.headers[header::CONTENT_SECURITY_POLICY].to_str().unwrap(),
        lp_server::testing::APP_CSP
    );
}

#[tokio::test]
async fn linking_needs_the_password_and_ends_with_a_password_change() {
    let h = harness_with("link-proof", "admin-approval", |c| {
        // Many sign-ons from one (test) address in this test.
        c.rate_limit.sso_start_per_source = lp_server::limit::Rate {
            burst: 1000,
            per_minute: 6000,
        };
    })
    .await;
    let admin = h.login("admin").await;
    let bob = h.login("bob").await;
    let mine = h.get("/api/v1/session/sso", &bob).await;
    assert_eq!(mine.status, StatusCode::OK);
    assert_eq!(mine.json(), json!({"identities": [], "has_password": true}));

    // A session alone cannot start a link.
    let r = h.link_start(&bob).await;
    assert_eq!(r.location(), "/?sso_error=sso.link-proof#/account");
    // A wrong password is refused like a login attempt.
    let r = h.link_proof(&bob, "not the password at all").await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "reauth.failed")
    );
    assert_eq!(
        h.link_start(&bob).await.location(),
        "/?sso_error=sso.link-proof#/account"
    );
    // The proof belongs to the session that gave it.
    let bob2 = h.login("bob").await;
    assert_eq!(h.link_proof(&bob2, PW).await.status, StatusCode::NO_CONTENT);
    assert_eq!(
        h.link_start(&bob).await.location(),
        "/?sso_error=sso.link-proof#/account"
    );
    // It lasts 5 minutes.
    h.advance(lp_oidc::REAUTH_MAX_AGE_SECS + 1);
    assert_eq!(
        h.link_start(&bob2).await.location(),
        "/?sso_error=sso.link-proof#/account"
    );
    // And serves one start.
    assert_eq!(h.link_proof(&bob, PW).await.status, StatusCode::NO_CONTENT);
    let first = h.link_start(&bob).await;
    assert!(
        first.location().starts_with(&h.idp.issuer),
        "{}",
        first.location()
    );
    assert_eq!(
        h.link_start(&bob).await.location(),
        "/?sso_error=sso.link-proof#/account"
    );
    // The proof needs CSRF and a session.
    let r = h
        .raw(
            Method::POST,
            "/api/v1/session/sso/link",
            &[&bob.cookie],
            None,
            Some(json!({"password": PW})),
        )
        .await;
    assert_eq!(r.code(), "csrf.invalid");

    // With the proof the link completes and is listed.
    assert_eq!(
        h.sso("link", Some(&bob), "bob-idp").await.location(),
        "/?sso=linked#/account"
    );
    let mine = h.get("/api/v1/session/sso", &bob).await.json();
    assert_eq!(mine["has_password"], true);
    let ids = mine["identities"].as_array().unwrap();
    assert_eq!(ids.len(), 1);
    assert_eq!(ids[0]["issuer"], json!(h.idp.issuer));
    assert_eq!(ids[0]["subject"], "bob-idp");
    assert_eq!(ids[0]["provider"], "Mock IdP");
    assert_eq!(ids[0]["linked_by"], "self");
    // A second proof is refused while linked.
    let r = h.link_proof(&bob, PW).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "sso.already-linked")
    );

    // The holder unlinks; the identity no longer signs in as bob (it becomes a request).
    let r = h
        .call(Method::DELETE, "/api/v1/session/sso", &bob, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(r.cookies().is_empty(), "a password session stays");
    assert_eq!(h.get("/api/v1/session", &bob).await.status, StatusCode::OK);
    // The other session of bob ended.
    assert_eq!(
        h.get("/api/v1/session", &bob2).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        h.get("/api/v1/session/sso", &bob).await.json()["identities"],
        json!([])
    );
    let r = h
        .call(Method::DELETE, "/api/v1/session/sso", &bob, None)
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::NOT_FOUND, "sso.not-linked")
    );
    assert_eq!(
        h.sso("login", None, "bob-idp").await.location(),
        "/?sso_error=sso.pending"
    );

    // Linked again, then the holder changes the password: the link ends.
    assert_eq!(
        h.sso("link", Some(&bob), "bob-idp").await.location(),
        "/?sso=linked#/account"
    );
    let new_pw = "another long passphrase 42";
    let r = h
        .call(
            Method::PUT,
            "/api/v1/session/password",
            &bob,
            Some(json!({"current_password": PW, "new_password": new_pw})),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(
        h.get("/api/v1/session/sso", &bob).await.json()["identities"],
        json!([])
    );
    assert_eq!(
        h.get("/api/v1/session", &bob).await.json()["user"]["sso_linked"],
        false
    );
    assert_eq!(
        h.sso("login", None, "bob-idp").await.location(),
        "/?sso_error=sso.pending"
    );

    // Linked again (with the new password), then an administrator resets the password: the
    // link ends as well.
    assert_eq!(
        h.link_proof(&bob, new_pw).await.status,
        StatusCode::NO_CONTENT
    );
    let (url, flow) = {
        let r = h.link_start(&bob).await;
        let flow = r
            .cookies()
            .into_iter()
            .find(|c| c.starts_with("lp_sso="))
            .unwrap();
        (r.location(), flow)
    };
    let redirect = h.idp.authorize(&url, "bob-idp").unwrap();
    assert_eq!(
        h.back(&redirect, &[&flow, &bob.cookie]).await.location(),
        "/?sso=linked#/account"
    );
    let r = h
        .call(
            Method::PUT,
            "/api/v1/users/bob/password",
            &admin,
            Some(json!({"password": "an administrator's reset 77"})),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let users = h.get("/api/v1/users", &admin).await.json();
    let row = users
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "bob")
        .unwrap();
    assert_eq!(row["sso_linked"], false);

    // The audit trail: every link with its proof, every unlink with who and why.
    let (entries, text) = h.audit();
    let bob_id = row["actor_id"].as_str().unwrap();
    let admin_id = h.get("/api/v1/session", &admin).await.json()["user"]["actor_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let links: Vec<(String, Value)> = entries
        .iter()
        .filter(|e| e.input.action == "sso.link" || e.input.action == "sso.unlink")
        .map(|e| (e.input.action.clone(), details(e)))
        .collect();
    let summary: Vec<(String, String, String)> = links
        .iter()
        .map(|(a, d)| {
            (
                a.clone(),
                d["by"].as_str().unwrap_or("").to_owned(),
                d["proof"].as_str().unwrap_or("-").to_owned(),
            )
        })
        .collect();
    let s = |a: &str, b: &str, c: &str| (a.to_owned(), b.to_owned(), c.to_owned());
    assert_eq!(
        summary,
        [
            s("sso.link", "self", "password"),
            s("sso.unlink", "self", "-"),
            s("sso.link", "self", "password"),
            s("sso.unlink", "password-change", "-"),
            s("sso.link", "self", "password"),
            s("sso.unlink", "password-reset", "-"),
        ]
    );
    for (_, d) in &links {
        assert_eq!(d["person"], bob_id);
    }
    let reset = entries
        .iter()
        .rfind(|e| e.input.action == "sso.unlink")
        .unwrap();
    assert_eq!(reset.input.actor_id, admin_id);
    assert_no_secrets(&text, &["bob-idp"]);
    // The audit export selects the dotted `sso.*` actions too.
    let export = h
        .get("/api/v1/audit/export?action=sso.unlink", &admin)
        .await;
    let exported = String::from_utf8_lossy(&export.body).into_owned();
    assert_eq!(export.status, StatusCode::OK, "{exported}");
    let reasons: Vec<String> = exported
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap()["details"]["by"].to_string())
        .collect();
    assert_eq!(
        reasons,
        ["\"self\"", "\"password-change\"", "\"password-reset\""]
    );
}

/// ADR-0056 §2: an account created from single sign-on has no password, so its link is its
/// only credential: the holder cannot remove it, and linking another identity is refused. A
/// password account signed in through its identity ends that session when it unlinks.
#[tokio::test]
async fn the_last_credential_stays_and_an_sso_session_ends_with_its_link() {
    let h = harness("link-last", "just-in-time").await;
    let carol = h.sso_login("carol-idp").await;
    let mine = h.get("/api/v1/session/sso", &carol).await.json();
    assert_eq!(mine["has_password"], false);
    assert_eq!(mine["identities"][0]["linked_by"], "just-in-time");
    let r = h
        .call(Method::DELETE, "/api/v1/session/sso", &carol, None)
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "sso.unlink-last-credential")
    );
    let r = h.link_proof(&carol, PW).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "sso.already-linked")
    );

    // bob (password) links, signs in through the identity, and unlinks from that session.
    let bob_pw = h.login("bob").await;
    assert_eq!(
        h.sso("link", Some(&bob_pw), "bob-idp").await.location(),
        "/?sso=linked#/account"
    );
    let bob = h.sso_login("bob-idp").await;
    let r = h
        .call(Method::DELETE, "/api/v1/session/sso", &bob, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(
        r.cookies().iter().any(|c| c == "lp_session="),
        "{:?}",
        r.cookies()
    );
    for who in [&bob, &bob_pw] {
        assert_eq!(
            h.get("/api/v1/session", who).await.status,
            StatusCode::UNAUTHORIZED
        );
    }
    // bob still signs in with the password.
    let again = h.login("bob").await;
    assert_eq!(
        h.get("/api/v1/session/sso", &again).await.json()["identities"],
        json!([])
    );
    // Wrong proofs count towards the sign-in lockout.
    for _ in 0..lp_auth::LOCKOUT_THRESHOLD {
        assert_eq!(
            h.link_proof(&again, "wrong password, wrong").await.code(),
            "reauth.failed"
        );
    }
    let r = h.link_proof(&again, PW).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "auth.locked")
    );
}
