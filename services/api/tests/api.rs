//! API tests of the first M7 slice, on SYNTHETIC fixtures (the lp-safety `press` project, a
//! self-authored test project, copied into a temp folder with one logic edit). Keys are
//! throwaway keys generated in the cargo temp folder; nothing is written into the source tree.
//!
//! Covered: sessions and cookie flags, CSRF, lockout, RBAC denials, the path allowlist
//! (`..`, absolute, symbolic links), four-eyes rules enforced on the server (the author cannot
//! approve, D-12), the signed record verifying with `lp-evidence`, the audit chain, staleness
//! (FR-054), analysis jobs through the real `lp-analyzer` process (`202` + polling), and the
//! stored results byte-identical to `logicproof impact --json --revalidation` (the real CLI
//! binary) and records to `logicproof record`.
//!
//! The tests build `lp-analyzer` and `logicproof` once (`cargo build`, a no-op when they are
//! fresh) into the same target folder as this test.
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
use serde_json::{Value, json};
use tower::ServiceExt as _;

const PW: &str = "correct horse battery staple";

struct FixedClock(AtomicU64);

impl lp_server::Clock for FixedClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
}

/// The verified audit chain without the store's own `store-migration` entries, which only the
/// PostgreSQL store writes (ADR-0047 F-6; `tests/store.rs` checks them), so position checks
/// hold on both stores.
fn app_entries(log: &[u8]) -> Vec<lp_evidence::audit::AuditEntry> {
    lp_evidence::audit::verify_chain(log)
        .unwrap()
        .into_iter()
        .filter(|e| e.input.action != "store-migration")
        .collect()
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

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// `lp-analyzer` and `logicproof`, built once into this test's target folder.
fn bins() -> &'static (PathBuf, PathBuf) {
    static BINS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    BINS.get_or_init(|| {
        // <target>/<profile>/deps/<this test>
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
            .args([
                "build",
                "--locked",
                "--quiet",
                "-p",
                "lp-analyzer",
                "-p",
                "lp-cli",
            ])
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
        let st = cmd.status().unwrap();
        assert!(st.success(), "building lp-analyzer and logicproof failed");
        let exe = |n: &str| profile_dir.join(format!("{n}{}", std::env::consts::EXE_SUFFIX));
        (exe("lp-analyzer"), exe("logicproof"))
    })
}

fn analyzer_bin() -> PathBuf {
    bins().0.clone()
}

fn logicproof_bin() -> PathBuf {
    bins().1.clone()
}

/// `required` where this system can enforce the analyzer sandbox (`lp-analyzer
/// sandbox-status`), else `best-effort` (Windows, or a Linux kernel without Landlock).
fn sandbox_mode() -> lp_server::config::SandboxMode {
    static MODE: OnceLock<lp_server::config::SandboxMode> = OnceLock::new();
    *MODE.get_or_init(|| {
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
    })
}

/// `logicproof impact --json --revalidation --rules` on the harness inputs (with the vendor-compare
/// list if given): the bytes the server must store (the CLI adds a newline).
fn cli_impact(root: &Path, vendor: Option<&str>) -> Vec<u8> {
    let p = |x: &str| root.join(x);
    let mut cmd = Command::new(logicproof_bin());
    cmd.args([
        "impact",
        "--json",
        "--revalidation",
        "--rules",
        "--register",
    ])
    .arg(p("press/register.json"))
    .arg("--hints")
    .arg(p("press/hints.json"));
    if let Some(v) = vendor {
        cmd.arg("--vendor-compare").arg(p(v));
    }
    let out = cmd
        .arg(p("press/old"))
        .arg(p("press/new"))
        .output()
        .unwrap();
    assert!(
        matches!(out.status.code(), Some(0 | 1)),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let mut b = out.stdout;
    assert_eq!(b.pop(), Some(b'\n'));
    b
}

/// The `record` hash of `logicproof record` on the harness inputs.
fn cli_record_hash(h: &H, vendor: Option<(&str, &str)>) -> lp_canon::Sha256Digest {
    let root = h.dir.join("inputs");
    let p = |x: &str| root.join(x);
    let n = RECORDS.fetch_add(1, Ordering::SeqCst);
    let out = h.dir.join(format!("cli-record-{n}.json"));
    let mut cmd = Command::new(logicproof_bin());
    cmd.args(["record", "--rules", "--register"])
        .arg(p("press/register.json"))
        .arg("--hints")
        .arg(p("press/hints.json"))
        .args([
            "--reviewer",
            "person-cli",
            "--decision",
            "approved",
            "--reason",
            "CLI comparison run",
            "--at",
            "2026-12-16T09:30:00Z",
            "--key",
        ])
        .arg(h.dir.join("server.key"))
        .arg("--out")
        .arg(&out);
    if let Some((v, by)) = vendor {
        cmd.arg("--vendor-compare")
            .arg(p(v))
            .args(["--vendor-compare-typed-by", by]);
    }
    let o = cmd
        .arg(p("press/old"))
        .arg(p("press/new"))
        .output()
        .unwrap();
    assert_eq!(
        o.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
    let bytes = std::fs::read(&out).unwrap();
    let (checks, rec) = lp_evidence::verify_record(&bytes, &h.key);
    assert!(checks.passed(), "{}", checks.render_text());
    rec.unwrap().binding.record_hash()
}

static RECORDS: AtomicU64 = AtomicU64::new(0);

struct H {
    app: Router,
    dir: PathBuf,
    state: Arc<lp_server::AppState>,
    key: lp_evidence::PublicKey,
}

struct Who {
    cookie: String,
    csrf: String,
}

/// A fresh server: input root with `press/old`, `press/new` (AND → OR in SF-03's network),
/// register and hints; users admin, alice (author + safety approver), bob (safety approver),
/// rita (safety reviewer), vera (viewer), olga (no project).
fn harness(name: &str, behind_tls: bool) -> H {
    harness_with(name, behind_tls, |_| {})
}

/// [`harness`] with a changed analyzer configuration (the program is the real `lp-analyzer`).
fn harness_with(
    name: &str,
    behind_tls: bool,
    analyzer: impl FnOnce(&mut lp_server::config::AnalyzerConfig),
) -> H {
    harness_config(name, |c| {
        c.behind_tls = behind_tls;
        analyzer(&mut c.analyzer);
    })
}

/// [`harness`] with a changed server configuration.
fn harness_config(name: &str, change: impl FnOnce(&mut lp_server::Config)) -> H {
    harness_users(name, change, &[])
}

/// [`harness_config`] with more accounts added offline (`lp-server user-add`): name, admin.
fn harness_users(
    name: &str,
    change: impl FnOnce(&mut lp_server::Config),
    extra: &[(&str, bool)],
) -> H {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-server-{name}"));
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
    std::fs::write(root.join("press/vc.json"), VENDOR_LIST).unwrap();
    // Throwaway key, mode 0600.
    let signer = FileSigner::from_seed(&[42; 32]);
    let key_path = dir.join("server.key");
    std::fs::write(&key_path, signer.to_pem().as_bytes()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let data_dir = dir.join("data");
    let config = lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir,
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
        sso: None,
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(analyzer_bin()),
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
        store: lp_server::testing::store_for_test(&dir),
    };
    let mut config = config;
    change(&mut config);
    let clock = Arc::new(FixedClock(AtomicU64::new(1_797_413_400)));
    for &(u, admin) in [
        ("admin", true),
        ("alice", false),
        ("bob", false),
        ("rita", false),
        ("vera", false),
        ("olga", false),
    ]
    .iter()
    .chain(extra)
    {
        lp_server::add_user(
            &config,
            clock.as_ref(),
            u,
            &format!("{u} Example"),
            PW,
            admin,
        )
        .unwrap();
    }
    let state = lp_server::AppState::open(config, clock).unwrap();
    H {
        app: lp_server::app(Arc::clone(&state)),
        dir,
        state,
        key: signer.public_key(),
    }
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
}

impl H {
    async fn call(
        &self,
        method: Method,
        path: &str,
        who: Option<&Who>,
        csrf: bool,
        body: Option<Value>,
    ) -> Res {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(w) = who {
            b = b.header(header::COOKIE, &w.cookie);
            if csrf {
                b = b.header("x-csrf-token", &w.csrf);
            }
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

    async fn login(&self, user: &str) -> Who {
        let r = self
            .call(
                Method::POST,
                "/api/v1/session",
                None,
                false,
                Some(json!({"username": user, "password": PW})),
            )
            .await;
        assert_eq!(
            r.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&r.body)
        );
        let set = r.headers[header::SET_COOKIE].to_str().unwrap().to_owned();
        let cookie = set.split(';').next().unwrap().to_owned();
        Who {
            cookie,
            csrf: r.json()["csrf_token"].as_str().unwrap().to_owned(),
        }
    }

    async fn post(&self, path: &str, who: &Who, body: Value) -> Res {
        self.call(Method::POST, path, Some(who), true, Some(body))
            .await
    }

    async fn get(&self, path: &str, who: &Who) -> Res {
        self.call(Method::GET, path, Some(who), false, None).await
    }

    /// Admin creates project P-0001 and assigns roles.
    async fn setup_project(&self) -> String {
        let admin = self.login("admin").await;
        let r = self
            .post("/api/v1/projects", &admin, json!({"name": "Press line"}))
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
        let pid = r.json()["id"].as_str().unwrap().to_owned();
        for (u, roles) in [
            ("alice", json!(["author", "safety-approver"])),
            ("bob", json!(["safety-approver"])),
            ("rita", json!(["safety-reviewer"])),
            ("vera", json!(["viewer"])),
        ] {
            let r = self
                .call(
                    Method::PUT,
                    &format!("/api/v1/projects/{pid}/members/{u}"),
                    Some(&admin),
                    true,
                    Some(json!({ "roles": roles })),
                )
                .await;
            assert_eq!(r.status, StatusCode::NO_CONTENT, "{u}");
        }
        pid
    }

    async fn create(&self, pid: &str, who: &Who, paths: [&str; 3]) -> Res {
        self.analysis(
            pid,
            who,
            json!({
                "title": "Release logic edit",
                "old_path": paths[0],
                "new_path": paths[1],
                "register_path": paths[2],
                "hints_path": "press/hints.json"
            }),
        )
        .await
    }

    /// Polls a job until it is done or failed (at most 120 s).
    async fn wait_job(&self, pid: &str, jid: &str, who: &Who) -> Value {
        for _ in 0..12_000 {
            let r = self
                .get(&format!("/api/v1/projects/{pid}/jobs/{jid}"), who)
                .await;
            assert_eq!(
                r.status,
                StatusCode::OK,
                "{}",
                String::from_utf8_lossy(&r.body)
            );
            let j = r.json();
            if j["state"] == "done" || j["state"] == "failed" {
                return j;
            }
            assert!(j["state"] == "queued" || j["state"] == "running", "{j}");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        panic!("job {jid} did not finish");
    }

    /// Starts an analysis and waits for its job. Answers as the synchronous API did: the
    /// analysis detail with `201` when done; a problem `{code, detail}` with 422 (input errors)
    /// or 500 when the job failed; any refusal before the job unchanged.
    async fn analysis(&self, pid: &str, who: &Who, body: Value) -> Res {
        let r = self
            .post(&format!("/api/v1/projects/{pid}/analyses"), who, body)
            .await;
        if r.status != StatusCode::ACCEPTED {
            return r;
        }
        let jid = r.json()["id"].as_str().unwrap().to_owned();
        assert_eq!(r.json()["state"], "queued");
        assert_eq!(
            r.headers[header::LOCATION].to_str().unwrap(),
            format!("/api/v1/projects/{pid}/jobs/{jid}")
        );
        let j = self.wait_job(pid, &jid, who).await;
        if j["state"] == "done" {
            let aid = j["analysis_id"].as_str().unwrap();
            let mut a = self
                .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), who)
                .await;
            assert_eq!(a.status, StatusCode::OK);
            a.status = StatusCode::CREATED;
            return a;
        }
        let code = j["error"]["code"].as_str().unwrap().to_owned();
        Res {
            status: if code.starts_with("input.") {
                StatusCode::UNPROCESSABLE_ENTITY
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            },
            headers: axum::http::HeaderMap::new(),
            body: serde_json::to_vec(&j["error"]).unwrap(),
        }
    }

    async fn dashboard(&self, who: &Who) -> Value {
        let r = self.get("/api/v1/dashboard", who).await;
        assert_eq!(r.status, StatusCode::OK);
        r.json()
    }

    async fn decide(&self, pid: &str, aid: &str, who: &Who, body: Value) -> Res {
        self.post(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/decisions"),
            who,
            body,
        )
        .await
    }

    async fn put(&self, path: &str, who: &Who, body: Value) -> Res {
        self.call(Method::PUT, path, Some(who), true, Some(body))
            .await
    }

    /// Records a disposition (ADR-0034).
    async fn dispose(&self, pid: &str, aid: &str, fid: &str, who: &Who, body: Value) -> Res {
        self.put(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/findings/{fid}/disposition"),
            who,
            body,
        )
        .await
    }

    /// Gives every finding without a disposition one that the finding accepts (`confirmed`
    /// where allowed, else `not-relevant`), with a one-sentence justification, as `who`.
    async fn dispose_all(&self, pid: &str, aid: &str, who: &Who) -> Value {
        let d = self
            .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), who)
            .await
            .json();
        let mut last = d.clone();
        for f in d["findings"].as_array().unwrap() {
            if !f["disposition"].is_null() {
                continue;
            }
            let allowed = f["allowed"].as_array().unwrap();
            let kind = if allowed.iter().any(|k| k == "confirmed") {
                "confirmed"
            } else {
                "not-relevant"
            };
            let r = self
                .dispose(
                    pid,
                    aid,
                    f["id"].as_str().unwrap(),
                    who,
                    json!({"kind": kind, "justification": "Checked against the evidence path during the review."}),
                )
                .await;
            assert_eq!(
                r.status,
                StatusCode::OK,
                "{}",
                String::from_utf8_lossy(&r.body)
            );
            last = r.json();
        }
        assert_eq!(last["findings_status"]["open_blocking"], json!([]));
        last
    }
}

const PRESS: [&str; 3] = ["press/old", "press/new", "press/register.json"];

/// A typed vendor-compare list (SYNTHETIC; `logicproof.vendor-compare/1`, not a vendor file).
const VENDOR_LIST: &str = r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","source":"typed from the compare editor (test)","changed":[{"name":"SafetyMain"}]}"#;

fn approve_body(reason: &str, password: &str, statement: bool) -> Value {
    json!({"action": "approve", "reason": reason, "password": password, "statement_confirmed": statement})
}

const REASON: &str = "Reviewed the path to SF-03 and the suggested re-test VT-03.";

#[tokio::test]
async fn sessions_cookies_and_csrf() {
    let h = harness("session", false);
    let pid = h.setup_project().await;
    // Wrong password, unknown user: same answer.
    for (u, p) in [("alice", "wrong password here"), ("nobody", PW)] {
        let r = h
            .call(
                Method::POST,
                "/api/v1/session",
                None,
                false,
                Some(json!({"username": u, "password": p})),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
        assert_eq!(r.code(), "auth.invalid");
    }
    // A form post (no JSON) is refused: login CSRF needs a JSON body.
    let req = Request::post("/api/v1/session")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from("username=alice&password=x"))
        .unwrap();
    let r = h.app.clone().oneshot(req).await.unwrap();
    assert_eq!(r.status(), StatusCode::UNSUPPORTED_MEDIA_TYPE);
    // Cookie flags.
    let r = h
        .call(
            Method::POST,
            "/api/v1/session",
            None,
            false,
            Some(json!({"username": "alice", "password": PW})),
        )
        .await;
    let set = r.headers[header::SET_COOKIE].to_str().unwrap();
    assert!(
        set.contains("HttpOnly") && set.contains("SameSite=Strict"),
        "{set}"
    );
    assert!(
        !set.contains("Secure"),
        "plain loopback HTTP: no Secure flag"
    );
    assert_eq!(r.headers["cache-control"], "no-store");
    assert!(r.headers.contains_key("content-security-policy"));
    let alice = h.login("alice").await;
    // No session.
    let r = h
        .call(Method::GET, "/api/v1/projects", None, false, None)
        .await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert_eq!(r.code(), "auth.required");
    // CSRF: missing, wrong, other session's token.
    let bob = h.login("bob").await;
    let path = format!("/api/v1/projects/{pid}/analyses");
    let body = json!({"title": "t", "old_path": PRESS[0], "new_path": PRESS[1], "register_path": PRESS[2]});
    let r = h
        .call(Method::POST, &path, Some(&alice), false, Some(body.clone()))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "csrf.invalid")
    );
    let forged = Who {
        cookie: alice.cookie.clone(),
        csrf: bob.csrf.clone(),
    };
    let r = h.post(&path, &forged, body.clone()).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "csrf.invalid")
    );
    let r = h.post(&path, &alice, body).await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    // Session info carries the same CSRF token; logout ends the session.
    let r = h.get("/api/v1/session", &alice).await;
    assert_eq!(r.json()["csrf_token"], alice.csrf);
    assert_eq!(r.json()["user"]["username"], "alice");
    assert_eq!(r.json()["two_admin_rule"], false);
    // ADR-0052: the drafts policy is off unless the site sets it.
    assert_eq!(r.json()["clear_drafts_on_sign_out"], false);
    let r = h
        .call(Method::DELETE, "/api/v1/session", Some(&alice), true, None)
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = h.get("/api/v1/session", &alice).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn secure_cookie_behind_tls_and_lockout() {
    let h = harness("tls", true);
    let r = h
        .call(
            Method::POST,
            "/api/v1/session",
            None,
            false,
            Some(json!({"username": "vera", "password": PW})),
        )
        .await;
    let set = r.headers[header::SET_COOKIE].to_str().unwrap().to_owned();
    assert!(set.contains("; Secure"), "{set}");
    // `__Host-` prefix behind TLS (M8 review F-14): no sub-domain can plant it.
    assert!(
        set.starts_with("__Host-lp_session=") && set.contains("Path=/"),
        "{set}"
    );
    let vera = Who {
        cookie: set.split(';').next().unwrap().to_owned(),
        csrf: r.json()["csrf_token"].as_str().unwrap().to_owned(),
    };
    assert_eq!(h.get("/api/v1/session", &vera).await.status, StatusCode::OK);
    // The plain name is not a session behind TLS; a second session cookie voids the request.
    let plain = Who {
        cookie: vera.cookie.replacen("__Host-", "", 1),
        csrf: vera.csrf.clone(),
    };
    assert_eq!(
        h.get("/api/v1/session", &plain).await.status,
        StatusCode::UNAUTHORIZED
    );
    let tossed = Who {
        cookie: format!("__Host-lp_session={}; {}", "ab".repeat(32), vera.cookie),
        csrf: vera.csrf.clone(),
    };
    assert_eq!(
        h.get("/api/v1/session", &tossed).await.status,
        StatusCode::UNAUTHORIZED
    );
    for _ in 0..lp_auth::LOCKOUT_THRESHOLD {
        let r = h
            .call(
                Method::POST,
                "/api/v1/session",
                None,
                false,
                Some(json!({"username": "vera", "password": "not the password"})),
            )
            .await;
        assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    }
    let r = h
        .call(
            Method::POST,
            "/api/v1/session",
            None,
            false,
            Some(json!({"username": "vera", "password": PW})),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "auth.locked")
    );
}

#[tokio::test]
async fn rbac_denials() {
    let h = harness("rbac", false);
    let pid = h.setup_project().await;
    let (vera, olga, admin, rita) = (
        h.login("vera").await,
        h.login("olga").await,
        h.login("admin").await,
        h.login("rita").await,
    );
    // Only admins create projects and assign roles.
    let r = h
        .post("/api/v1/projects", &vera, json!({"name": "x"}))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "rbac.admin-only")
    );
    let r = h
        .call(
            Method::PUT,
            &format!("/api/v1/projects/{pid}/members/vera"),
            Some(&vera),
            true,
            Some(json!({"roles": ["safety-approver"]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // Non-members do not see the project.
    let r = h.get(&format!("/api/v1/projects/{pid}"), &olga).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    let r = h.get("/api/v1/projects", &olga).await;
    assert_eq!(r.json(), json!([]));
    // Viewer, reviewer and admin cannot create analyses.
    for (who, code) in [
        (&vera, "rbac.role"),
        (&rita, "rbac.role"),
        (&admin, "rbac.admin"),
    ] {
        let r = h.create(&pid, who, PRESS).await;
        assert_eq!((r.status, r.code().as_str()), (StatusCode::FORBIDDEN, code));
    }
    let r = h.get(&format!("/api/v1/projects/{pid}"), &vera).await;
    assert_eq!(r.json()["can_create_analysis"], false);
    // Audit status: admin yes, viewer no.
    assert_eq!(
        h.get("/api/v1/audit/status", &admin).await.json()["intact"],
        true
    );
    assert_eq!(
        h.get("/api/v1/audit/status", &vera).await.status,
        StatusCode::FORBIDDEN
    );
    // Unknown API path.
    assert_eq!(h.get("/api/v1/nope", &vera).await.code(), "api.not-found");
}

#[tokio::test]
async fn path_allowlist() {
    let h = harness("paths", false);
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let root = h.dir.join("inputs");
    let outside = h.dir.join("outside");
    copy_dir(&root.join("press/old"), &outside);
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("link-out")).unwrap();
        std::os::unix::fs::symlink(root.join("press/old"), root.join("link-in")).unwrap();
        std::os::unix::fs::symlink(root.join("press"), root.join("dirlink")).unwrap();
        std::os::unix::fs::symlink(root.join("press/register.json"), root.join("reg-link.json"))
            .unwrap();
    }
    let abs_outside = outside.to_string_lossy().into_owned();
    let abs_inside = root.join("press/old").to_string_lossy().into_owned();
    #[cfg_attr(not(unix), allow(unused_mut, reason = "extended on Unix only"))]
    let mut cases: Vec<([&str; 3], &str)> = vec![
        (["../outside", PRESS[1], PRESS[2]], "path.invalid"),
        (["press/../press/old", PRESS[1], PRESS[2]], "path.invalid"),
        ([&abs_outside, PRESS[1], PRESS[2]], "path.invalid"),
        ([&abs_inside, PRESS[1], PRESS[2]], "path.invalid"),
        (["press\\old", PRESS[1], PRESS[2]], "path.invalid"),
        (["./press/old", PRESS[1], PRESS[2]], "path.invalid"),
        ([PRESS[0], PRESS[1], "../../etc/passwd"], "path.invalid"),
        (["press/missing", PRESS[1], PRESS[2]], "path.not-found"),
        (["press/register.json", PRESS[1], PRESS[2]], "path.kind"),
        ([PRESS[0], PRESS[1], "press/old"], "path.kind"),
    ];
    #[cfg(unix)]
    cases.extend([
        (["link-out", PRESS[1], PRESS[2]], "path.symlink"),
        (["link-in", PRESS[1], PRESS[2]], "path.symlink"),
        (["dirlink/old", PRESS[1], PRESS[2]], "path.symlink"),
        ([PRESS[0], PRESS[1], "reg-link.json"], "path.symlink"),
    ]);
    for (paths, code) in cases {
        let r = h.create(&pid, &alice, paths).await;
        assert_eq!(
            (r.status, r.code()),
            (StatusCode::UNPROCESSABLE_ENTITY, code.to_owned()),
            "{paths:?}"
        );
        // The absolute root is never echoed.
        let text = String::from_utf8_lossy(&r.body);
        assert!(!text.contains(&*root.to_string_lossy()), "{text}");
    }
    // A link inside an analysed folder is refused by lp-intake's walk (reported, not followed).
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, root.join("press/new/sneaky")).unwrap();
        let r = h.create(&pid, &alice, PRESS).await;
        assert_eq!(r.status, StatusCode::CREATED);
        assert_eq!(r.json()["inputs"]["new_blocking"], true);
        std::fs::remove_file(root.join("press/new/sneaky")).unwrap();
    }
    // Invalid register content.
    std::fs::write(root.join("bad.json"), "{\"schema\":\"nope\"}").unwrap();
    let r = h
        .create(&pid, &alice, [PRESS[0], PRESS[1], "bad.json"])
        .await;
    assert_eq!(r.code(), "input.register-invalid");
}

#[tokio::test]
async fn four_eyes_and_signed_record() {
    let h = harness("foureyes", false);
    let pid = h.setup_project().await;
    let (alice, bob, rita, vera) = (
        h.login("alice").await,
        h.login("bob").await,
        h.login("rita").await,
        h.login("vera").await,
    );
    let r = h.create(&pid, &alice, PRESS).await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    let aid = d["summary"]["id"].as_str().unwrap().to_owned();
    assert_eq!(d["summary"]["status"], "draft");
    assert_eq!(
        d["summary"]["counts"],
        json!({"affected": 1, "not_affected": 1, "unknown": 0})
    );
    let fs = d["result"]["impact"]["functions"].as_array().unwrap();
    let verdict = |id: &str| {
        fs.iter()
            .find(|f| f["id"] == id)
            .map(|f| f["verdict"].as_str().unwrap().to_owned())
    };
    assert_eq!(verdict("SF-03").as_deref(), Some("affected"));
    assert_eq!(verdict("SF-01").as_deref(), Some("not affected"));
    // ADR-0034: the affected verdict is a blocking finding; submission waits for it.
    assert_eq!(d["actions"]["submit"]["allowed"], false);
    assert_eq!(d["actions"]["submit"]["reason"], "disposition.missing");
    assert_eq!(d["actions"]["approve"]["reason"], "workflow.status");
    let open = d["findings_status"]["open_blocking"].clone();
    // ADR-0038: the safety rule checks ran; RC-03 flags the standard write of the F-DB member
    // "SafeData".release (blocking), next to the SF-03 verdict.
    assert_eq!(open.as_array().unwrap().len(), 2);
    let sf03 = d["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["subject"] == "SF-03")
        .unwrap()
        .clone();
    let rc03 = d["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["source"] == "rule")
        .unwrap()
        .clone();
    assert_eq!(rc03["kind"], "RC-03");
    assert_eq!(rc03["subject"], "\"SafeData\".release");
    assert_eq!(rc03["blocking"], true);
    assert_eq!(
        rc03["justification_required"],
        json!(["confirmed", "not-relevant", "product-defect"])
    );
    let rf = rc03["rule_finding_id"].as_str().unwrap();
    assert!(lp_evidence::rule_finding_id_ok(rf));
    assert_eq!(d["result"]["impact"]["rules"]["findings"][0]["id"], rf);
    assert_eq!(d["rule_set"]["id"], "logicproof.safety-rules");
    assert_eq!(d["rule_set"]["current"], true);
    assert_eq!(d["policy"]["approver_may_disposition"], false);
    assert_eq!(open[0], sf03["id"]);
    assert_eq!(open[1], rc03["id"]);
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "disposition.missing")
    );
    assert_eq!(r.json()["findings"], open);
    assert!(r.json()["detail"].as_str().unwrap().contains("SF-03"));

    // Approve before submission: status conflict.
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "workflow.status")
    );
    // Only the author submits.
    let d = h.dispose_all(&pid, &aid, &alice).await;
    assert_eq!(d["actions"]["submit"]["allowed"], true);
    let r = h
        .decide(&pid, &aid, &bob, json!({"action": "submit"}))
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["summary"]["status"], "in-review");

    // D-12: the author cannot approve, even holding the Safety approver role and with a
    // correct password, reason and statement. The UI mirrors this, but the server decides.
    let r = h
        .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &alice)
        .await;
    assert_eq!(r.json()["actions"]["approve"]["reason"], "four-eyes.author");
    let r = h
        .decide(&pid, &aid, &alice, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "four-eyes.author")
    );
    let r = h
        .decide(
            &pid,
            &aid,
            &alice,
            json!({"action": "reject", "reason": REASON}),
        )
        .await;
    assert_eq!(r.code(), "four-eyes.author");
    // Roles: reviewer cannot approve, viewer cannot reject.
    let r = h
        .decide(&pid, &aid, &rita, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "rbac.role")
    );
    let r = h
        .decide(
            &pid,
            &aid,
            &vera,
            json!({"action": "reject", "reason": REASON}),
        )
        .await;
    assert_eq!(r.code(), "rbac.role");
    // Approver input rules: wrong password, missing statement, short reason.
    let r = h
        .decide(
            &pid,
            &aid,
            &bob,
            approve_body(REASON, "not my password", true),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "reauth.failed")
    );
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, false))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "statement.unconfirmed")
    );
    let r = h
        .decide(&pid, &aid, &bob, approve_body("ok", PW, true))
        .await;
    assert_eq!(r.code(), "reason.too-short");
    let r = h
        .decide(
            &pid,
            &aid,
            &bob,
            json!({"action": "approve", "reason": REASON, "statement_confirmed": true}),
        )
        .await;
    assert_eq!(r.code(), "reauth.failed");
    // No record before approval.
    let rec_path = format!("/api/v1/projects/{pid}/analyses/{aid}/record");
    assert_eq!(h.get(&rec_path, &bob).await.status, StatusCode::NOT_FOUND);

    // A different user with the Safety approver role approves.
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    assert_eq!(d["summary"]["status"], "approved");
    let ap = &d["approval"];
    assert_eq!(ap["approver"]["display_name"], "bob Example");
    assert_eq!(ap["role"], "safety-approver");
    assert_eq!(ap["policy"], "lp.four-eyes.default@2");
    assert_eq!(ap["record_hash"], d["record_hash"]);
    assert_eq!(ap["key_id"], h.key.key_id());
    // Final: nothing more can be decided.
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(r.code(), "workflow.status");

    // The record verifies with the public key, binds the analysed hashes and names bob's
    // pseudonymous id as reviewer.
    let r = h.get(&rec_path, &vera).await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains(&format!("{aid}.record.json"))
    );
    let (checks, rec) = lp_evidence::verify_record(&r.body, &h.key);
    assert!(checks.passed(), "{}", checks.render_text());
    let rec = rec.unwrap();
    assert_eq!(
        rec.binding.record_hash().to_hex(),
        d["record_hash"].as_str().unwrap()
    );
    assert_eq!(rec.decision.decision, lp_evidence::DecisionKind::Approved);
    assert_eq!(rec.decision.reason, REASON);
    assert_eq!(rec.decision.at, "2026-12-16T09:30:00Z");
    let bob_id = d["approval"]["approver"]["actor_id"].as_str().unwrap();
    assert_eq!(rec.decision.reviewer, bob_id);
    assert_eq!(
        lp_canon::sha256(&r.body).to_hex(),
        ap["record_sha256"].as_str().unwrap()
    );
    // Same impact hash as the stored result.
    assert_eq!(
        rec.binding.impact_hash.to_hex(),
        d["result"]["impact_hash"].as_str().unwrap()
    );
    // The public key endpoint.
    let k = h.get("/api/v1/keys/server", &vera).await.json();
    assert_eq!(k["key_id"], h.key.key_id());
    assert_eq!(k["public_key_pem"], h.key.to_pem());

    // The audit chain verifies offline and records every step with pseudonymous actors.
    let log = h.state.audit_log_bytes().unwrap();
    let entries = app_entries(&log);
    let actions: Vec<&str> = entries.iter().map(|e| e.input.action.as_str()).collect();
    assert_eq!(
        actions,
        [
            "genesis",
            // The six accounts of the harness, added offline with `user-add`.
            "user-create",
            "user-create",
            "user-create",
            "user-create",
            "user-create",
            "user-create",
            "project-create",
            "role-change",
            "role-change",
            "role-change",
            "role-change",
            "import",
            "disposition",
            "disposition",
            "decision",
            "approval",
            "export"
        ]
    );
    let approval = &entries[16];
    assert_eq!(approval.input.actor_id, bob_id);
    assert_eq!(approval.input.object_hash, rec.binding.record_hash());
    let text = String::from_utf8(log).unwrap();
    assert!(
        !text.contains("Example"),
        "names stay out of the audit chain"
    );
    assert!(text.contains("lp.four-eyes.default@2"));
    let hist = d["history"].as_array().unwrap();
    assert_eq!(hist.len(), 3);
    assert_eq!(hist[2]["audit_seq"], approval.seq);
    assert_eq!(
        approval.input.details.get("approver_may_disposition"),
        Some(&lp_canon::Value::Bool(false))
    );
    assert_eq!(
        approval.input.details.get("approval_sha256"),
        Some(&lp_canon::Value::from(
            ap["approval_sha256"].as_str().unwrap()
        ))
    );

    // approval/v3: signed by the server key, bound to the record file and record hash, naming
    // the authenticated approver by pseudonymous id and role (no name), policy, reason, time,
    // and the disposition of every finding (ADR-0034).
    let rec_file = r.body.clone();
    let r = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/approval"),
            &vera,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert!(
        r.headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains(&format!("{aid}.approval.json"))
    );
    assert_eq!(
        lp_canon::sha256(&r.body).to_hex(),
        ap["approval_sha256"].as_str().unwrap()
    );
    let (checks, statement) = lp_evidence::verify_approval(&r.body, &h.key, &rec_file, Some(&rec));
    assert!(checks.passed(), "{}", checks.render_text());
    let st = statement.unwrap();
    assert_eq!(st.reviewer.id, bob_id);
    assert_eq!(st.version(), 3);
    assert_eq!(ap["statement_version"], 3);
    let ds = st.dispositions.clone().unwrap();
    assert_eq!(ds.len(), 2);
    let d03 = ds
        .iter()
        .find(|x| x.finding_id == sf03["id"].as_str().unwrap())
        .unwrap();
    assert_eq!(d03.finding_kind, "affected");
    assert_eq!(d03.disposition, "confirmed");
    // The rule finding's accepted deviation and its justification are signed (FR-041).
    let drule = ds.iter().find(|x| x.source == "rule").unwrap();
    assert_eq!(drule.finding_id, rc03["id"].as_str().unwrap());
    assert_eq!(drule.finding_kind, "RC-03");
    assert_eq!(drule.disposition, "confirmed");
    assert!(!drule.justification.is_empty());
    // The record binds the rule checks (record-binding/3).
    assert_eq!(rec.binding.schema(), lp_evidence::BINDING_SCHEMA_V3);
    assert_eq!(rec.binding.rules.as_ref().unwrap().findings[0].id, rf);
    assert_eq!(
        lp_evidence::dispositions_sha256(&ds).to_hex(),
        ap["dispositions_sha256"].as_str().unwrap()
    );
    assert_eq!(st.reviewer.display_name, None);
    assert!(!String::from_utf8_lossy(&r.body).contains("bob Example"));
    {
        let env = lp_evidence::Envelope::parse(&r.body).unwrap();
        let payload = String::from_utf8(env.payload).unwrap();
        assert!(payload.contains(lp_evidence::APPROVAL_SCHEMA_V3));
        assert!(!payload.contains("display_name") && !payload.contains("bob Example"));
    }
    assert_eq!(st.reviewer.role, "safety-approver");
    assert_eq!(st.policy_id, "lp.four-eyes.default");
    assert_eq!(st.policy_version, 2);
    assert_eq!(st.reauthentication, "password");
    assert_eq!(st.reason, REASON);
    assert_eq!(st.record_hash, rec.binding.record_hash());
    // The approval carries the audit-log head (F-07): the log verifies against it, and a log
    // cut below it does not.
    let anchor = st.audit_anchor.expect("audit anchor");
    let log = h.state.audit_log_bytes().unwrap();
    let mut anchored = lp_evidence::Verification::default();
    lp_evidence::audit::verify_anchor_from_approval(&log, &r.body, &h.key, &mut anchored);
    assert!(anchored.passed(), "{}", anchored.render_text());
    let lines: Vec<&[u8]> = log.split_inclusive(|b| *b == b'\n').collect();
    let keep = usize::try_from(anchor.seq).unwrap() - 1;
    let short: Vec<u8> = lines[..keep].concat();
    let mut cut = lp_evidence::Verification::default();
    lp_evidence::audit::verify_anchor_from_approval(&short, &r.body, &h.key, &mut cut);
    assert!(!cut.passed(), "{}", cut.render_text());
    // Not approved: no approval statement.
    let other = h.create(&pid, &alice, PRESS).await.json()["summary"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{other}/approval"),
            &vera,
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::NOT_FOUND, "approval.not-found")
    );
}

#[tokio::test]
async fn reviewer_who_sent_back_cannot_approve_and_rejection_is_final() {
    let h = harness("reviewer", false);
    let pid = h.setup_project().await;
    let (alice, bob) = (h.login("alice").await, h.login("bob").await);
    let aid = h.create(&pid, &alice, PRESS).await.json()["summary"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    h.dispose_all(&pid, &aid, &alice).await;
    h.decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    let r = h
        .decide(&pid, &aid, &bob, json!({"action": "needs-analysis", "reason": "Explain the timing of SafeData.release first."}))
        .await;
    assert_eq!(r.json()["summary"]["status"], "needs-analysis");
    h.dispose_all(&pid, &aid, &alice).await;
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(r.json()["summary"]["status"], "in-review");
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "four-eyes.reviewer")
    );
    let r = h
        .decide(
            &pid,
            &aid,
            &bob,
            json!({"action": "reject", "reason": "The edit is not wanted at all."}),
        )
        .await;
    assert_eq!(r.json()["summary"]["status"], "rejected");
    h.dispose_all(&pid, &aid, &alice).await;
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(r.code(), "workflow.status");
}

#[tokio::test]
async fn approval_refused_when_inputs_changed() {
    let h = harness("stale", false);
    let pid = h.setup_project().await;
    let (alice, bob) = (h.login("alice").await, h.login("bob").await);
    let aid = h.create(&pid, &alice, PRESS).await.json()["summary"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    h.dispose_all(&pid, &aid, &alice).await;
    h.decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    let f = h.dir.join("inputs/press/new/blocks/Scale.scl");
    let mut t = std::fs::read_to_string(&f).unwrap();
    t.push_str("\n// edited after the analysis\n");
    std::fs::write(&f, t).unwrap();
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "inputs.changed")
    );
    let r = h
        .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &bob)
        .await;
    assert_eq!(r.json()["summary"]["status"], "in-review");
}

#[tokio::test]
async fn stored_results_are_deterministic() {
    let h = harness("determinism", false);
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let a = h.create(&pid, &alice, PRESS).await.json();
    let b = h.create(&pid, &alice, PRESS).await.json();
    assert_ne!(a["summary"]["id"], b["summary"]["id"]);
    assert_eq!(a["result_sha256"], b["result_sha256"]);
    assert_eq!(a["record_hash"], b["record_hash"]);
    assert_eq!(a["result"], b["result"]);
    // ADR-0042: both jobs used the project's result cache; the second found the first's entry
    // (one entry, nothing left over from the atomic write).
    let objects = h
        .state
        .data_dir()
        .join("cache")
        .join(&pid)
        .join("lp-incr-1/objects");
    let names: Vec<_> = std::fs::read_dir(&objects)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names.len(), 1, "{names:?}");
    assert_eq!(names[0].len(), 64, "{names:?}");
    let aid = a["summary"]["id"].as_str().unwrap();
    let r = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/result"),
            &alice,
        )
        .await;
    assert!(lp_canon::is_canonical(&r.body).unwrap());
    assert_eq!(
        lp_canon::sha256(&r.body).to_hex(),
        a["result_sha256"].as_str().unwrap()
    );
    // Byte-identical to `logicproof impact --json --revalidation` on the same folders, and the
    // record hash is the one `logicproof record` binds.
    let root = h.dir.join("inputs");
    assert_eq!(cli_impact(&root, None), r.body);
    assert_eq!(
        cli_record_hash(&h, None).to_hex(),
        a["record_hash"].as_str().unwrap()
    );
}

/// ADR-0042: `analyzer.cache_mib = 0` switches the result cache off.
#[tokio::test]
async fn a_zero_cache_size_runs_without_a_result_cache() {
    let h = harness_config("nocache", |c| c.analyzer.cache_mib = 0);
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let a = h.create(&pid, &alice, PRESS).await.json();
    assert!(a["result_sha256"].is_string());
    assert!(!h.state.data_dir().join("cache").exists());
}

/// Q-AZ-5: the sandbox each job ran in is stored with the analysis and its approval, shown in
/// the API, and written to the `import` and `approval` audit entries, next to the server's own
/// start-up probe (the job's report is self-attested, M8 review F-17).
#[tokio::test]
async fn the_sandbox_is_stored_with_the_analysis_and_its_approval() {
    let h = harness("sandbox-record", false);
    let pid = h.setup_project().await;
    let (alice, bob) = (h.login("alice").await, h.login("bob").await);
    let aid = submitted(&h, &pid, &alice).await;
    let d = h
        .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &alice)
        .await
        .json();
    let sb = &d["sandbox"];
    let mode = match sandbox_mode() {
        lp_server::config::SandboxMode::Required => "required",
        lp_server::config::SandboxMode::BestEffort => "best-effort",
    };
    assert_eq!(sb["self_attested"], true, "{sb}");
    assert_eq!(sb["job"]["mode"], mode, "{sb}");
    assert_eq!(sb["server_probe"]["mode"], mode, "{sb}");
    assert_eq!(sb["job"]["platform"], std::env::consts::OS, "{sb}");
    assert_eq!(sb["matches_probe"], true, "{sb}");
    assert_eq!(sb["job"]["layers"], sb["server_probe"]["layers"], "{sb}");
    assert!(
        sb["server_probe_at"].as_str().unwrap().ends_with('Z'),
        "{sb}"
    );
    if cfg!(target_os = "linux") {
        assert!(
            sb["job"]["kernel"].as_str().unwrap().starts_with("Linux "),
            "{sb}"
        );
        let names: Vec<&str> = sb["job"]["layers"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["name"].as_str().unwrap())
            .collect();
        assert_eq!(
            names,
            [
                "rlimits",
                "no-new-privs",
                "landlock-fs",
                "landlock-net",
                "landlock-scope",
                "seccomp"
            ]
        );
    }
    if mode == "required" {
        assert_eq!(sb["job"]["enforced"], true, "{sb}");
        assert_eq!(sb["job"]["gaps"], json!([]), "{sb}");
    }
    // The approval carries the sandbox of its own re-run.
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    assert_eq!(d["approval"]["sandbox"]["job"], sb["job"], "{d}");
    assert_eq!(d["sandbox"], *sb);
    // Both audit entries record it (hash-chained, under the signed checkpoints).
    let log = h.state.audit_log_bytes().unwrap();
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    for action in ["import", "approval"] {
        let entry = entries
            .iter()
            .rev()
            .find(|x| x.input.action == action)
            .unwrap();
        let audit = details_json(&entry.input.details)["sandbox"].clone();
        assert_eq!(
            audit["attested_by"], "lp-analyzer (self-attested)",
            "{audit}"
        );
        assert_eq!(audit["job"]["mode"], mode, "{audit}");
        assert_eq!(audit["job"]["enforced"], sb["job"]["enforced"], "{audit}");
        assert_eq!(
            audit["server_probe"]["enforced"],
            sb["server_probe"]["enforced"]
        );
        assert_eq!(audit["matches_probe"], true, "{audit}");
        assert!(
            !audit["job"]["layers"].as_array().unwrap().is_empty(),
            "{audit}"
        );
    }
    // The record itself is unchanged: still the CLI's record hash.
    assert_eq!(
        cli_record_hash(&h, None).to_hex(),
        d["record_hash"].as_str().unwrap()
    );
}

#[tokio::test]
async fn admin_adds_users_and_creation_is_audited() {
    let h = harness("users", false);
    let pid = h.setup_project().await;
    let (admin, alice) = (h.login("admin").await, h.login("alice").await);
    let body = |u: &str, pw: &str| json!({"username": u, "display_name": format!("{u} New"), "password": pw, "admin": false});
    // Only administrators list and add accounts; CSRF is needed.
    assert_eq!(
        h.get("/api/v1/users", &alice).await.code(),
        "rbac.admin-only"
    );
    let r = h.post("/api/v1/users", &alice, body("nina", PW)).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "rbac.admin-only")
    );
    let r = h
        .call(
            Method::POST,
            "/api/v1/users",
            Some(&admin),
            false,
            Some(body("nina", PW)),
        )
        .await;
    assert_eq!(r.code(), "csrf.invalid");
    // Rules: user name, display name, password, duplicates (case-insensitive).
    for (b, code) in [
        (body("no spaces", PW), "input.username"),
        (body("nina", "short"), "input.password"),
        (body("ninaninanina", "NinaNinaNina"), "input.password"),
        (
            json!({"username": "nina", "display_name": " ", "password": PW}),
            "input.display-name",
        ),
        (body("ALICE", PW), "user.exists"),
    ] {
        let r = h.post("/api/v1/users", &admin, b).await;
        assert_eq!(r.code(), code, "{}", String::from_utf8_lossy(&r.body));
    }
    let r = h
        .post(
            "/api/v1/users",
            &admin,
            json!({"username": "x", "display_name": "x", "password": PW, "role": "admin"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    // Created: the password is never returned; the new user can sign in and get a role.
    let r = h.post("/api/v1/users", &admin, body("nina", PW)).await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let text = String::from_utf8_lossy(&r.body).into_owned();
    assert!(!text.contains(PW) && !text.contains("argon2"), "{text}");
    let nina_id = r.json()["actor_id"].as_str().unwrap().to_owned();
    let list = h.get("/api/v1/users", &admin).await;
    let lj = list.json();
    let names: Vec<&str> = lj
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["username"].as_str().unwrap())
        .collect();
    assert_eq!(
        names,
        ["admin", "alice", "bob", "nina", "olga", "rita", "vera"]
    );
    assert!(!String::from_utf8_lossy(&list.body).contains("argon2"));
    let nina = h.login("nina").await;
    let r = h
        .call(
            Method::PUT,
            &format!("/api/v1/projects/{pid}/members/nina"),
            Some(&admin),
            true,
            Some(json!({"roles": ["viewer"]})),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        h.get(&format!("/api/v1/projects/{pid}"), &nina)
            .await
            .status,
        StatusCode::OK
    );
    // The audit log has user-create for the six offline accounts (`lp-server user-add`, actor
    // the local operator), then project-create, role-change and user-create by the admin; no
    // names or passwords.
    let log = h.state.audit_log_bytes().unwrap();
    let entries = app_entries(&log);
    let actions: Vec<&str> = entries.iter().map(|e| e.input.action.as_str()).collect();
    for e in entries.get(1..7).unwrap() {
        assert_eq!(e.input.action, "user-create");
        assert_eq!(e.input.actor_id, lp_server::LOCAL_OPERATOR);
        assert_eq!(e.input.object_type, "person");
        assert_eq!(
            e.input.details.get("channel"),
            Some(&lp_canon::Value::from("offline"))
        );
    }
    let offline: Vec<&str> = entries
        .get(1..7)
        .unwrap()
        .iter()
        .map(|e| e.input.object_id.as_str())
        .collect();
    let users = h.get("/api/v1/users", &admin).await.json();
    let lj_ids: Vec<String> = users
        .as_array()
        .unwrap()
        .iter()
        .map(|u| u["actor_id"].as_str().unwrap().to_owned())
        .collect();
    let admin_id = users
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["username"] == "admin")
        .unwrap()["actor_id"]
        .as_str()
        .unwrap()
        .to_owned();
    for id in &offline {
        assert!(
            lj_ids.iter().any(|x| x == id),
            "offline account {id} logged"
        );
    }
    assert_eq!(actions[7], "project-create");
    assert_eq!(entries[7].input.object_id, pid);
    let created = entries
        .iter()
        .filter(|e| e.input.action == "user-create")
        .nth(6)
        .unwrap();
    assert_eq!(created.input.object_id, nina_id);
    assert_eq!(created.input.actor_id, admin_id);
    assert_eq!(actions.last(), Some(&"role-change"));
    let text = String::from_utf8(log).unwrap();
    assert!(!text.contains("nina") && !text.contains("New") && !text.contains(PW));
    assert!(
        !text.contains("Press line"),
        "project names stay out of the chain"
    );
}

#[tokio::test]
async fn dashboard_counts_waiting_reviews_and_flags() {
    let h = harness("dashboard", false);
    let pid = h.setup_project().await;
    let (admin, alice, bob, rita, vera, olga) = (
        h.login("admin").await,
        h.login("alice").await,
        h.login("bob").await,
        h.login("rita").await,
        h.login("vera").await,
        h.login("olga").await,
    );
    let a1 = h.create(&pid, &alice, PRESS).await.json()["summary"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let _a2 = h.create(&pid, &alice, PRESS).await;
    h.dispose_all(&pid, &a1, &alice).await;
    h.decide(&pid, &a1, &alice, json!({"action": "submit"}))
        .await;
    let dash = h.dashboard(&bob).await;
    let p = &dash["projects"][0];
    assert_eq!(p["id"], pid.as_str());
    assert_eq!(
        p["status_counts"],
        json!({"draft": 1, "in_review": 1, "approved": 0, "rejected": 0, "needs_analysis": 0})
    );
    assert_eq!(p["waiting_for_me"].as_array().unwrap().len(), 1);
    assert_eq!(p["waiting_for_me"][0]["id"], a1.as_str());
    let flags = p["recent_flags"].as_array().unwrap();
    assert_eq!(flags.len(), 2, "{flags:?}");
    assert_eq!(flags[0]["function_id"], "SF-03");
    assert_eq!(flags[0]["verdict"], "affected");
    assert_eq!(
        flags[1]["analysis"]["id"],
        a1.as_str(),
        "newest analysis first"
    );
    // The author may not decide (four-eyes); a reviewer may send back; a viewer may not.
    assert!(
        h.dashboard(&alice).await["projects"][0]["waiting_for_me"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        h.dashboard(&rita).await["projects"][0]["waiting_for_me"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let viewer = h.dashboard(&vera).await;
    assert!(
        viewer["projects"][0]["waiting_for_me"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        viewer["projects"][0]["recent_flags"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    // Admins see counts only (no project role, so no analysis content); others see nothing.
    let adm = h.dashboard(&admin).await;
    assert_eq!(adm["projects"][0]["can_read"], false);
    assert_eq!(adm["projects"][0]["status_counts"]["in_review"], 1);
    assert!(
        adm["projects"][0]["recent_flags"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert!(
        h.dashboard(&olga).await["projects"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    // After approval it is no longer waiting.
    let r = h
        .decide(&pid, &a1, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = h.dashboard(&bob).await;
    assert!(
        d["projects"][0]["waiting_for_me"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    assert_eq!(d["projects"][0]["status_counts"]["approved"], 1);
}

#[tokio::test]
async fn vendor_compare_list_is_bound_into_the_record() {
    let h = harness("vendor", false);
    let pid = h.setup_project().await;
    let (alice, bob) = (h.login("alice").await, h.login("bob").await);
    let body = |extra: Value| {
        let mut b = json!({
            "title": "Release logic edit with vendor list",
            "old_path": "press/old",
            "new_path": "press/new",
            "register_path": "press/register.json",
            "hints_path": "press/hints.json"
        });
        for (k, v) in extra.as_object().unwrap() {
            b[k] = v.clone();
        }
        b
    };
    // Who typed the list is the signed-in author: a stated name is refused (ADR-0027
    // condition 3), with or without a list.
    for extra in [
        json!({"vendor_compare_path": "press/vc.json", "vendor_compare_typed_by": "p-typist"}),
        json!({"vendor_compare_typed_by": "Erik Engineer"}),
    ] {
        let r = h.analysis(&pid, &alice, body(extra)).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                "input.vendor-compare-typed-by"
            )
        );
    }
    let r = h
        .analysis(
            &pid,
            &alice,
            body(json!({"vendor_compare_path": "../vc.json"})),
        )
        .await;
    assert_eq!(r.code(), "path.invalid");
    std::fs::write(h.dir.join("inputs/press/bad-vc.json"), "{\"schema\":\"x\"}").unwrap();
    let r = h
        .analysis(
            &pid,
            &alice,
            body(json!({"vendor_compare_path": "press/bad-vc.json"})),
        )
        .await;
    assert_eq!(r.code(), "input.vendor-compare-invalid");
    let r = h
        .analysis(
            &pid,
            &alice,
            body(json!({"vendor_compare_path": "press/vc.json"})),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    let aid = d["summary"]["id"].as_str().unwrap().to_owned();
    let alice_id = d["summary"]["author"]["actor_id"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(d["inputs"]["vendor_compare_path"], "press/vc.json");
    assert_eq!(d["inputs"]["vendor_compare_typed_by"], alice_id.as_str());
    assert_eq!(
        d["inputs"]["vendor_compare_typist"]["actor_id"],
        alice_id.as_str()
    );
    assert_eq!(
        d["inputs"]["vendor_compare_typist"]["display_name"],
        "alice Example"
    );
    assert!(d["result"]["vendor_compare"].is_object());
    assert!(d["result"]["vendor_compare_hash"].is_string());
    // The analysis page shows the file hash the record binds (WEB-09).
    assert_eq!(
        d["inputs"]["vendor_compare_sha256"],
        lp_canon::sha256(VENDOR_LIST.as_bytes()).to_hex().as_str()
    );
    // Byte-identical to `logicproof impact --json --revalidation --vendor-compare`, and the
    // record hash is the one `logicproof record --vendor-compare-typed-by <author id>` binds.
    let root = h.dir.join("inputs");
    let cli = cli_impact(&root, Some("press/vc.json"));
    assert_eq!(
        lp_canon::sha256(&cli).to_hex(),
        d["result_sha256"].as_str().unwrap()
    );
    let cli_hash = cli_record_hash(&h, Some(("press/vc.json", &alice_id)));
    assert_eq!(cli_hash.to_hex(), d["record_hash"].as_str().unwrap());
    // A different typist gives a different record hash: who typed it is bound.
    assert_ne!(
        cli_record_hash(&h, Some(("press/vc.json", "p-someone-else"))),
        cli_hash
    );
    // Approve: the signed record is binding schema 2 with the list's hashes and typist.
    h.dispose_all(&pid, &aid, &alice).await;
    h.decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let r = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/record"),
            &bob,
        )
        .await;
    let (checks, rec) = lp_evidence::verify_record(&r.body, &h.key);
    assert!(checks.passed(), "{}", checks.render_text());
    let rec = rec.unwrap();
    // With the rule checks (ADR-0038) the binding is schema 3, which keeps the list.
    assert_eq!(rec.binding.schema(), lp_evidence::BINDING_SCHEMA_V3);
    let vc = rec.binding.vendor_compare.unwrap();
    assert_eq!(vc.sha256, lp_canon::sha256(VENDOR_LIST.as_bytes()));
    assert_eq!(vc.typed_by, alice_id);
    // Changing the list after the analysis makes approval refuse (inputs changed).
    let a2 = h
        .analysis(
            &pid,
            &alice,
            body(json!({"vendor_compare_path": "press/vc.json"})),
        )
        .await
        .json()["summary"]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    h.dispose_all(&pid, &a2, &alice).await;
    h.decide(&pid, &a2, &alice, json!({"action": "submit"}))
        .await;
    std::fs::write(
        root.join("press/vc.json"),
        VENDOR_LIST.replace("f-blocks", "all"),
    )
    .unwrap();
    let r = h
        .decide(&pid, &a2, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "inputs.changed")
    );
}

#[tokio::test]
async fn offline_user_add_is_audited_and_refuses_a_broken_log() {
    let h = harness("user-add", false);
    // This test restarts or runs offline commands on the data folder while it keeps this
    // server value; the data-folder lock (ADR-0051) would rightly refuse that in production.
    h.state.release_dir_lock();
    let config = lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir: h.state.data_dir().to_owned(),
        input_root: h.dir.join("inputs"),
        input_root_label: "test inputs".to_owned(),
        signing_key: h.dir.join("server.key"),
        web_dist: None,
        behind_tls: false,
        audit_checkpoint_copy: None,
        two_admin_rule: false,
        approver_may_disposition: false,
        clear_drafts_on_sign_out: false,
        rate_limit: lp_server::limit::RateLimitConfig::default(),
        analysis: lp_server::config::AnalysisConfig::default(),
        allowed_hosts: Vec::new(),
        sso: None,
        store: h.state.config().store.clone(),
        analyzer: lp_server::config::AnalyzerConfig {
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
    };
    let clock = FixedClock(AtomicU64::new(1_797_413_500));
    let log_path = h.state.data_dir().join("audit.log");
    let before = lp_evidence::audit::verify_chain(&h.state.audit_log_bytes().unwrap())
        .unwrap()
        .len();
    let id = lp_server::add_user(&config, &clock, "otto", "Otto Example", PW, false).unwrap();
    let log = h.state.audit_log_bytes().unwrap();
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    assert_eq!(entries.len(), before + 1);
    let last = entries.last().unwrap();
    assert_eq!(last.input.action, "user-create");
    assert_eq!(last.input.object_id, id);
    assert_eq!(last.input.actor_id, lp_server::LOCAL_OPERATOR);
    let text = String::from_utf8(log.clone()).unwrap();
    assert!(!text.contains("otto") && !text.contains("Otto") && !text.contains(PW));
    // A refused account (duplicate) writes nothing.
    assert!(lp_server::add_user(&config, &clock, "OTTO", "Otto Again", PW, false).is_err());
    assert_eq!(h.state.audit_log_bytes().unwrap(), log);
    if lp_server::testing::on_postgres() {
        // A changed audit row refuses: tests/store.rs.
        return;
    }
    // A broken chain refuses the account (ADR-0010: never extend a broken log).
    let mut broken = log.clone();
    let i = broken.len() / 2;
    broken[i] ^= 0x01;
    std::fs::write(&log_path, &broken).unwrap();
    let e = lp_server::add_user(&config, &clock, "paula", "Paula Example", PW, false).unwrap_err();
    assert!(e.contains("audit"), "{e}");
    let state = std::fs::read_to_string(h.state.data_dir().join("state.json")).unwrap();
    assert!(!state.contains("paula"));
}

/// The configuration of a harness, rebuilt (for offline commands and restarts).
fn offline_config(h: &H) -> lp_server::Config {
    lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir: h.state.data_dir().to_owned(),
        input_root: h.dir.join("inputs"),
        input_root_label: "test inputs".to_owned(),
        signing_key: h.dir.join("server.key"),
        web_dist: None,
        behind_tls: false,
        audit_checkpoint_copy: None,
        two_admin_rule: false,
        approver_may_disposition: false,
        clear_drafts_on_sign_out: false,
        rate_limit: lp_server::limit::RateLimitConfig::default(),
        analysis: lp_server::config::AnalysisConfig::default(),
        allowed_hosts: Vec::new(),
        sso: None,
        store: h.state.config().store.clone(),
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(analyzer_bin()),
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
    }
}

/// M8 review F-07: the server refuses a data folder whose audit log was deleted or cut below
/// its signed checkpoint, or whose state was edited outside it; `reseal` is audited.
#[tokio::test]
async fn a_cut_or_missing_audit_log_or_an_edited_state_refuses_start_up() {
    if lp_server::testing::on_postgres() {
        // The file store's layout; the PostgreSQL equivalents are in tests/store.rs.
        return;
    }
    let h = harness("integrity", false);
    // This test restarts or runs offline commands on the data folder while it keeps this
    // server value; the data-folder lock (ADR-0051) would rightly refuse that in production.
    h.state.release_dir_lock();
    h.login("alice").await;
    h.state.checkpoint_now().unwrap();
    let dir = h.state.data_dir().to_owned();
    let log_path = dir.join("audit.log");
    let state_path = dir.join("state.json");
    let log = std::fs::read(&log_path).unwrap();
    let state = std::fs::read(&state_path).unwrap();
    let mut config = offline_config(&h);
    let clock = || Arc::new(FixedClock(AtomicU64::new(1_797_413_600)));
    let open = |c: &lp_server::Config| lp_server::AppState::open(c.clone(), clock()).map(|_| ());
    open(&config).unwrap();
    let log = {
        // The restart above appended its own start-up entry and checkpoint.
        let now = std::fs::read(&log_path).unwrap();
        assert!(now.len() >= log.len());
        now
    };

    // The last entries cut away: shorter than the checkpoint.
    let lines: Vec<&[u8]> = log.split_inclusive(|b| *b == b'\n').collect();
    std::fs::write(&log_path, lines[..lines.len() - 2].concat()).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("checkpoint"), "{e}");
    // Deleted.
    std::fs::remove_file(&log_path).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("audit.log"), "{e}");
    let e = lp_server::add_user(&config, clock().as_ref(), "otto", "Otto", PW, false).unwrap_err();
    assert!(e.contains("audit.log"), "{e}");
    std::fs::write(&log_path, &log).unwrap();
    open(&config).unwrap();

    // A copy folder: the checkpoint there catches a log and data-folder checkpoint cut together.
    let copy = h.dir.join("checkpoint-copy");
    std::fs::create_dir_all(&copy).unwrap();
    config.audit_checkpoint_copy = Some(copy.clone());
    open(&config).unwrap();
    assert!(copy.join("audit.checkpoint").exists());
    let log = std::fs::read(&log_path).unwrap();
    let cp = std::fs::read(dir.join("audit.checkpoint")).unwrap();
    let lines: Vec<&[u8]> = log.split_inclusive(|b| *b == b'\n').collect();
    std::fs::write(&log_path, lines[..lines.len() - 1].concat()).unwrap();
    std::fs::remove_file(dir.join("audit.checkpoint")).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("checkpoint-copy"), "{e}");
    std::fs::write(&log_path, &log).unwrap();
    std::fs::write(dir.join("audit.checkpoint"), &cp).unwrap();

    // state.json edited outside the server (an extra admin flag).
    let edited = String::from_utf8(state.clone()).unwrap().replacen(
        "\"admin\": false",
        "\"admin\": true",
        1,
    );
    assert_ne!(edited.as_bytes(), state.as_slice());
    let sealed = std::fs::read(&state_path).unwrap();
    std::fs::write(&state_path, edited).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("seal"), "{e}");
    std::fs::write(&state_path, &sealed).unwrap();
    open(&config).unwrap();

    // No seal (a data folder of an older server): refused until an operator reseals.
    std::fs::remove_file(dir.join("state.seal")).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("reseal"), "{e}");
    let digest = lp_server::reseal(&config, clock().as_ref()).unwrap();
    assert_eq!(digest, lp_canon::sha256(&sealed).to_hex());
    let entries = lp_evidence::audit::verify_chain(&std::fs::read(&log_path).unwrap()).unwrap();
    let last = entries.last().unwrap();
    assert_eq!(
        (last.input.action.as_str(), last.input.actor_id.as_str()),
        ("restore", lp_server::LOCAL_OPERATOR)
    );
    open(&config).unwrap();
}

/// M8 re-check N-05 (`f07_rollback.sh`, `f07_cut_after_seal.sh`): without the signing key,
/// putting back `state.json` alone or with its seal, deleting `audit.checkpoint` or deleting
/// `state.json` (with or without its seal) is refused at start-up; a stop between writing the
/// seal and the state is rolled forward; an export (no state change) re-seals, so the next
/// start is accepted.
#[tokio::test]
async fn rollbacks_and_deletions_of_the_data_folder_refuse_start_up() {
    if lp_server::testing::on_postgres() {
        // The file store's layout; the PostgreSQL equivalents are in tests/store.rs.
        return;
    }
    let h = harness("rollback", false);
    // This test restarts or runs offline commands on the data folder while it keeps this
    // server value; the data-folder lock (ADR-0051) would rightly refuse that in production.
    h.state.release_dir_lock();
    let pid = h.setup_project().await;
    let admin = h.login("admin").await;
    let dir = h.state.data_dir().to_owned();
    let config = offline_config(&h);
    let clock = || Arc::new(FixedClock(AtomicU64::new(1_797_413_700)));
    let open = |c: &lp_server::Config| lp_server::AppState::open(c.clone(), clock()).map(|_| ());
    let read = |n: &str| std::fs::read(dir.join(n)).unwrap();
    let write = |n: &str, b: &[u8]| std::fs::write(dir.join(n), b).unwrap();
    // An export changes no state but appends an entry: the start after it is accepted.
    let alice = h.login("alice").await;
    let r = h.create(&pid, &alice, PRESS).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let aid = r.json()["summary"]["id"].as_str().unwrap().to_owned();
    let r = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/result"),
            &alice,
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    open(&config).unwrap();
    // A leaver is created, then disabled.
    api_user(&h, &admin, "leaver", false).await;
    let (state1, seal1) = (read("state.json"), read("state.seal"));
    let r = put(
        &h,
        "/api/v1/users/leaver",
        &admin,
        json!({"disabled": true}),
    )
    .await;
    assert_eq!(r.status, StatusCode::OK);
    let (state2, seal2) = (read("state.json"), read("state.seal"));
    // (a) state.json alone put back one step.
    write("state.json", &state1);
    let e = open(&config).unwrap_err();
    assert!(e.contains("put back one step"), "{e}");
    // (a2) state.json and its seal put back together: the log has gone on since.
    write("state.seal", &seal1);
    let e = open(&config).unwrap_err();
    assert!(e.contains("entries after the state was last saved"), "{e}");
    assert!(e.contains("user-update"), "{e}");
    write("state.json", &state2);
    write("state.seal", &seal2);
    open(&config).unwrap();
    // A stop between the seal and the state: rolled forward from state.json.next.
    write("state.json.next", &state2);
    write("state.json", &state1);
    open(&config).unwrap();
    assert_eq!(read("state.json"), state2);
    assert!(!dir.join("state.json.next").exists());
    // (b) audit.checkpoint deleted: refused; the audited reseal repairs it.
    let cp = read("audit.checkpoint");
    std::fs::remove_file(dir.join("audit.checkpoint")).unwrap();
    let e = open(&config).unwrap_err();
    assert!(
        e.contains("audit.checkpoint") && e.contains("missing"),
        "{e}"
    );
    write("audit.checkpoint", &cp);
    // (c) state.json deleted, with or without its seal.
    std::fs::remove_file(dir.join("state.json")).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("state.json") && e.contains("missing"), "{e}");
    let e = lp_server::add_user(&config, clock().as_ref(), "otto", "Otto", PW, true).unwrap_err();
    assert!(e.contains("missing"), "{e}");
    let seal_now = read("state.seal");
    std::fs::remove_file(dir.join("state.seal")).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("beyond genesis"), "{e}");
    write("state.json", &state2);
    write("state.seal", &seal_now);
    open(&config).unwrap();
    std::fs::remove_file(dir.join("audit.checkpoint")).unwrap();
    lp_server::reseal(&config, clock().as_ref()).unwrap();
    assert!(dir.join("audit.checkpoint").exists());
    open(&config).unwrap();
}

/// M8 re-check N-02: a partial last line of the audit log (a stop during a write) is removed
/// at start-up, kept in a side file and recorded as a `restore` entry; a cut into a
/// checkpointed entry is still refused.
#[tokio::test]
async fn a_torn_audit_line_is_repaired_and_recorded() {
    if lp_server::testing::on_postgres() {
        // The file store's layout; the PostgreSQL equivalents are in tests/store.rs.
        return;
    }
    let h = harness("torn", false);
    // This test restarts or runs offline commands on the data folder while it keeps this
    // server value; the data-folder lock (ADR-0051) would rightly refuse that in production.
    h.state.release_dir_lock();
    h.login("alice").await;
    let dir = h.state.data_dir().to_owned();
    let config = offline_config(&h);
    let clock = || Arc::new(FixedClock(AtomicU64::new(1_797_413_800)));
    let open = |c: &lp_server::Config| lp_server::AppState::open(c.clone(), clock()).map(|_| ());
    let log_path = dir.join("audit.log");
    let good = std::fs::read(&log_path).unwrap();
    let mut torn = good.clone();
    torn.extend_from_slice(b"{\"action\":\"user-upd");
    std::fs::write(&log_path, &torn).unwrap();
    open(&config).unwrap();
    let now = std::fs::read(&log_path).unwrap();
    assert!(now.starts_with(&good));
    let entries = lp_evidence::audit::verify_chain(&now).unwrap();
    let last = entries.last().unwrap();
    assert_eq!(last.input.action, "restore");
    assert_eq!(details_json(&last.input.details)["what"], "audit-torn-tail");
    let kept: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_string_lossy()
                .starts_with("audit.log.torn-")
        })
        .collect();
    assert_eq!(kept.len(), 1);
    open(&config).unwrap();
    // A checkpointed entry cut part-way: refused.
    let b = std::fs::read(&log_path).unwrap();
    std::fs::write(&log_path, &b[..b.len() - 5]).unwrap();
    let e = open(&config).unwrap_err();
    assert!(e.contains("checkpoint"), "{e}");
}

/// Audit-entry details as JSON (through their canonical form).
fn details_json(d: &lp_canon::Object) -> Value {
    let v = lp_canon::Value::Object(d.clone());
    serde_json::from_str(&lp_canon::to_canonical_string(&v)).unwrap()
}

/// Logs in with a given password; the session, or the error code.
async fn login_with(h: &H, user: &str, password: &str) -> Result<Who, String> {
    let r = h
        .call(
            Method::POST,
            "/api/v1/session",
            None,
            false,
            Some(json!({"username": user, "password": password})),
        )
        .await;
    if r.status != StatusCode::OK {
        return Err(r.code());
    }
    let set = r.headers[header::SET_COOKIE].to_str().unwrap().to_owned();
    Ok(Who {
        cookie: set.split(';').next().unwrap().to_owned(),
        csrf: r.json()["csrf_token"].as_str().unwrap().to_owned(),
    })
}

async fn put(h: &H, path: &str, who: &Who, body: Value) -> Res {
    h.call(Method::PUT, path, Some(who), true, Some(body)).await
}

/// Admin creates an account through the API (the admin sets its password).
async fn api_user(h: &H, admin: &Who, name: &str, is_admin: bool) -> String {
    let r = h
        .post(
            "/api/v1/users",
            admin,
            json!({"username": name, "display_name": format!("{name} Example"), "password": PW, "admin": is_admin}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    r.json()["actor_id"].as_str().unwrap().to_owned()
}

async fn grant(h: &H, admin: &Who, pid: &str, user: &str, roles: Value) {
    let r = put(
        h,
        &format!("/api/v1/projects/{pid}/members/{user}"),
        admin,
        json!({ "roles": roles }),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT, "{user}");
}

/// Author creates and submits an analysis; returns its id.
async fn submitted(h: &H, pid: &str, author: &Who) -> String {
    let r = h.create(pid, author, PRESS).await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let aid = r.json()["summary"]["id"].as_str().unwrap().to_owned();
    h.dispose_all(pid, &aid, author).await;
    let r = h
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

/// M8 review F-05 (`poc/admin_four_eyes_bypass.sh`): one admin creates an author and an
/// approver account (so knows both passwords) and grants their roles. The approval is
/// refused (`four-eyes.same-admin`) until one of them has set their own password; the account
/// history of both is in the approval and its audit entry.
#[tokio::test]
async fn one_admin_cannot_supply_both_sides_of_the_four_eyes_rule() {
    let h = harness("same-admin", false);
    let pid = h.setup_project().await;
    let admin = h.login("admin").await;
    let admin_id = h.get("/api/v1/session", &admin).await.json()["user"]["actor_id"]
        .as_str()
        .unwrap()
        .to_owned();
    api_user(&h, &admin, "p2-author", false).await;
    let p2p = api_user(&h, &admin, "p2-approver", false).await;
    grant(&h, &admin, &pid, "p2-author", json!(["author"])).await;
    grant(&h, &admin, &pid, "p2-approver", json!(["safety-approver"])).await;
    let author = h.login("p2-author").await;
    let approver = h.login("p2-approver").await;
    let aid = submitted(&h, &pid, &author).await;
    let path = format!("/api/v1/projects/{pid}/analyses/{aid}");
    let d = h.get(&path, &approver).await.json();
    assert_eq!(d["actions"]["approve"]["allowed"], false);
    assert_eq!(d["actions"]["approve"]["reason"], "four-eyes.same-admin");
    let r = h
        .decide(&pid, &aid, &approver, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "four-eyes.same-admin")
    );
    // An approver whose password the author's creator did not set (offline account) may.
    let bob = h.login("bob").await;
    let d = h.get(&path, &bob).await.json();
    assert_eq!(d["actions"]["approve"]["allowed"], true, "{d}");
    // The approver sets their own password: the admin no longer knows both.
    let new_pw = "a different long passphrase";
    let r = put(
        &h,
        "/api/v1/session/password",
        &approver,
        json!({"current_password": PW, "new_password": new_pw}),
    )
    .await;
    assert_eq!(
        r.status,
        StatusCode::NO_CONTENT,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let r = h
        .decide(&pid, &aid, &approver, approve_body(REASON, new_pw, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let ap = &r.json()["approval"];
    assert_eq!(ap["author_account"]["created_by"]["actor_id"], admin_id);
    assert_eq!(
        ap["author_account"]["password_set_by"]["actor_id"],
        admin_id
    );
    assert_eq!(
        ap["author_account"]["roles_granted_by"]["actor_id"],
        admin_id
    );
    assert_eq!(ap["approver_account"]["created_by"]["actor_id"], admin_id);
    assert_eq!(ap["approver_account"]["password_set_by"]["actor_id"], p2p);
    let log = h.state.audit_log_bytes().unwrap();
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    let e = entries
        .iter()
        .rev()
        .find(|e| e.input.action == "approval")
        .unwrap();
    let accounts = details_json(&e.input.details)["accounts"].clone();
    assert_eq!(accounts["author"]["created_by"], admin_id.as_str());
    assert_eq!(accounts["author"]["password_set_by"], admin_id.as_str());
    assert_eq!(accounts["approver"]["password_set_by"], p2p.as_str());
    assert_eq!(accounts["rule"], "password");
}

/// The drafts policy (config `clear_drafts_on_sign_out`, ADR-0052) reaches the web app in the
/// login answer and in `GET /session`; the server stores no drafts.
#[tokio::test]
async fn the_drafts_policy_is_in_the_session_answer() {
    let h = harness_users("drafts-policy", |c| c.clear_drafts_on_sign_out = true, &[]);
    let r = h
        .call(
            Method::POST,
            "/api/v1/session",
            None,
            false,
            Some(json!({"username": "alice", "password": PW})),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["clear_drafts_on_sign_out"], true);
    let alice = h.login("alice").await;
    assert_eq!(
        h.get("/api/v1/session", &alice).await.json()["clear_drafts_on_sign_out"],
        true
    );
}

/// The two-admin rule (config `two_admin_rule`): one admin granting the roles of both the
/// author and the approver is refused, even for accounts the host operator created. A second
/// admin added offline (the root of its own chain) can grant the other side.
#[tokio::test]
async fn the_two_admin_rule_needs_a_second_admin_for_role_grants() {
    let h = harness_users(
        "two-admins",
        |c| c.two_admin_rule = true,
        &[("admin2", true)],
    );
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    // The web app reads the rule from the session to explain pending admin requests.
    assert_eq!(
        h.get("/api/v1/session", &alice).await.json()["two_admin_rule"],
        true
    );
    let aid = submitted(&h, &pid, &alice).await;
    let bob = h.login("bob").await;
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "four-eyes.same-admin")
    );
    let admin2 = h.login("admin2").await;
    grant(&h, &admin2, &pid, "bob", json!(["safety-approver"])).await;
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(
        r.json()["approval"]["approver_account"]["password_set_by"]["actor_id"],
        lp_server::LOCAL_OPERATOR
    );
}

async fn actor_of(h: &H, who: &Who) -> String {
    h.get("/api/v1/session", who).await.json()["user"]["actor_id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// M8 re-check N-04 (`n04_puppet_admin.sh`), with the two-admin rule: an admin cannot make a
/// second admin alone (the grant waits for an independent admin's confirmation, and an admin
/// whose password the first one set cannot confirm), and an admin made with a confirmation
/// still carries its creator in every chain it produces, so the four-eyes check sees one
/// administrator behind both sides.
#[tokio::test]
async fn a_puppet_admin_cannot_fake_independence_under_the_two_admin_rule() {
    let h = harness_users(
        "puppet-admin",
        |c| c.two_admin_rule = true,
        &[("admin2", true)],
    );
    let pid = h.setup_project().await;
    let admin = h.login("admin").await;
    let first_admin = actor_of(&h, &admin).await;
    // 1. admin creates "puppet" as an admin: only a request.
    let r = h
        .post(
            "/api/v1/users",
            &admin,
            json!({"username": "puppet", "display_name": "Puppet", "password": PW, "admin": true}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    assert_eq!(
        (
            r.json()["admin"].clone(),
            r.json()["admin_requested_by"].clone()
        ),
        (json!(false), json!(first_admin))
    );
    let puppet_id = r.json()["actor_id"].as_str().unwrap().to_owned();
    // Asking again does not confirm it.
    let r = put(&h, "/api/v1/users/puppet", &admin, json!({"admin": true})).await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    assert_eq!(r.json()["admin"], false);
    let puppet = h.login("puppet").await;
    let r = h
        .post(
            "/api/v1/users",
            &puppet,
            json!({"username": "x1", "display_name": "X", "password": PW, "admin": false}),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    // 2. admin resets admin2's password: admin2 is now controlled by admin and cannot confirm.
    let tmp_pw = "a temporary passphrase set by admin";
    let r = put(
        &h,
        "/api/v1/users/admin2/password",
        &admin,
        json!({"password": tmp_pw}),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let admin2 = login_with(&h, "admin2", tmp_pw).await.unwrap();
    let r = put(&h, "/api/v1/users/puppet", &admin2, json!({"admin": true})).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "user.admin-confirm-same")
    );
    // 3. admin2 takes back their own password: independent again, the confirmation works.
    let own_pw = "admin two's own long passphrase";
    let r = put(
        &h,
        "/api/v1/session/password",
        &admin2,
        json!({"current_password": tmp_pw, "new_password": own_pw}),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let admin2 = login_with(&h, "admin2", own_pw).await.unwrap();
    let second_admin = actor_of(&h, &admin2).await;
    let r = put(&h, "/api/v1/users/puppet", &admin2, json!({"admin": true})).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(r.json()["admin"], true);
    // 4. The re-check PoC: the puppet sets up the author, admin the approver.
    let puppet = h.login("puppet").await;
    api_user(&h, &puppet, "author2", false).await;
    grant(&h, &puppet, &pid, "author2", json!(["author"])).await;
    api_user(&h, &admin, "approver1", false).await;
    grant(&h, &admin, &pid, "approver1", json!(["safety-approver"])).await;
    let author2 = h.login("author2").await;
    let approver1 = h.login("approver1").await;
    let aid = submitted(&h, &pid, &author2).await;
    let path = format!("/api/v1/projects/{pid}/analyses/{aid}");
    let d = h.get(&path, &approver1).await.json();
    assert_eq!(
        d["actions"]["approve"]["reason"], "four-eyes.same-admin",
        "{d}"
    );
    let r = h
        .decide(&pid, &aid, &approver1, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "four-eyes.same-admin")
    );
    // Even after both people set their own passwords: under the rule, creation counts.
    for (who, user) in [(&author2, "author2"), (&approver1, "approver1")] {
        let r = put(
            &h,
            "/api/v1/session/password",
            who,
            json!({"current_password": PW, "new_password": format!("{user} own long passphrase")}),
        )
        .await;
        assert_eq!(r.status, StatusCode::NO_CONTENT);
    }
    let approver1 = login_with(&h, "approver1", "approver1 own long passphrase")
        .await
        .unwrap();
    let r = h
        .decide(
            &pid,
            &aid,
            &approver1,
            approve_body(REASON, "approver1 own long passphrase", true),
        )
        .await;
    assert_eq!(r.code(), "four-eyes.same-admin");
    // The approver set up by admin2 instead: independent chains, allowed; the approval shows
    // both chains to their root administrators.
    api_user(&h, &admin2, "approver2", false).await;
    grant(&h, &admin2, &pid, "approver2", json!(["safety-approver"])).await;
    let approver2 = h.login("approver2").await;
    let r = h
        .decide(&pid, &aid, &approver2, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let ap = &r.json()["approval"];
    let ids = |v: &Value| -> Vec<String> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|p| p["actor_id"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut want = vec![first_admin.clone(), puppet_id.clone()];
    want.sort();
    assert_eq!(ids(&ap["author_account"]["controlled_by"]), want);
    assert_eq!(
        ids(&ap["approver_account"]["controlled_by"]),
        vec![second_admin]
    );
    let log = h.state.audit_log_bytes().unwrap();
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    let e = entries
        .iter()
        .rev()
        .find(|e| e.input.action == "approval")
        .unwrap();
    let accounts = details_json(&e.input.details)["accounts"].clone();
    assert_eq!(accounts["author"]["controlled_by"], json!(want));
    assert_eq!(accounts["rule"], "two-admins");
}

/// N-04 without the two-admin rule (the default): the chain of password settings is
/// followed through administrators, so a puppet admin whose password its creator set still
/// counts as that creator.
#[tokio::test]
async fn a_puppet_admin_is_followed_through_its_password_chain() {
    let h = harness("puppet-chain", false);
    let pid = h.setup_project().await;
    let admin = h.login("admin").await;
    api_user(&h, &admin, "admin2", true).await;
    let admin2 = h.login("admin2").await;
    api_user(&h, &admin2, "author2", false).await;
    grant(&h, &admin2, &pid, "author2", json!(["author"])).await;
    api_user(&h, &admin, "approver1", false).await;
    grant(&h, &admin, &pid, "approver1", json!(["safety-approver"])).await;
    let author2 = h.login("author2").await;
    let approver1 = h.login("approver1").await;
    let aid = submitted(&h, &pid, &author2).await;
    let r = h
        .decide(&pid, &aid, &approver1, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "four-eyes.same-admin")
    );
}

/// M8 review F-11: disable, admin revoke, password reset and change; each audited, each
/// ending the sessions it must end.
#[tokio::test]
async fn account_lifecycle_disable_revoke_reset_and_change() {
    let h = harness("lifecycle", false);
    let admin = h.login("admin").await;
    let alice = h.login("alice").await;
    // Not for non-admins, not for oneself.
    let r = put(&h, "/api/v1/users/bob", &alice, json!({"disabled": true})).await;
    assert_eq!(r.code(), "rbac.admin-only");
    let r = put(&h, "/api/v1/users/admin", &admin, json!({"disabled": true})).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "user.self")
    );
    let r = put(&h, "/api/v1/users/nobody", &admin, json!({"admin": true})).await;
    assert_eq!(r.code(), "user.not-found");
    let r = put(&h, "/api/v1/users/bob", &admin, json!({})).await;
    assert_eq!(r.code(), "input.missing");
    // Disable: the session ends, no login; enable again.
    let r = put(&h, "/api/v1/users/alice", &admin, json!({"disabled": true})).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["disabled"], true);
    assert_eq!(
        h.get("/api/v1/session", &alice).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        login_with(&h, "alice", PW).await.err().as_deref(),
        Some("auth.invalid")
    );
    let r = put(
        &h,
        "/api/v1/users/alice",
        &admin,
        json!({"disabled": false}),
    )
    .await;
    assert_eq!(r.json()["disabled"], false);
    let alice = h.login("alice").await;
    // Admin granted and revoked; the revoked admin's session ends.
    put(&h, "/api/v1/users/bob", &admin, json!({"admin": true})).await;
    let bob = h.login("bob").await;
    assert_eq!(h.get("/api/v1/users", &bob).await.status, StatusCode::OK);
    put(&h, "/api/v1/users/bob", &admin, json!({"admin": false})).await;
    assert_eq!(
        h.get("/api/v1/users", &bob).await.status,
        StatusCode::UNAUTHORIZED
    );
    let bob = h.login("bob").await;
    assert_eq!(h.get("/api/v1/users", &bob).await.code(), "rbac.admin-only");
    // Reset by the admin: sessions end, the old password stops working.
    let reset = "reset by the admin today";
    let r = put(
        &h,
        "/api/v1/users/alice/password",
        &admin,
        json!({"password": "short"}),
    )
    .await;
    assert_eq!(r.code(), "input.password");
    let r = put(
        &h,
        "/api/v1/users/alice/password",
        &admin,
        json!({"password": reset}),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        h.get("/api/v1/session", &alice).await.status,
        StatusCode::UNAUTHORIZED
    );
    assert!(login_with(&h, "alice", PW).await.is_err());
    let alice = login_with(&h, "alice", reset).await.unwrap();
    let me = h.get("/api/v1/session", &alice).await.json();
    assert_eq!(me["user"]["password_set_by_other"], true);
    // Change by the holder: the current password is checked; other sessions end.
    let other = login_with(&h, "alice", reset).await.unwrap();
    let mine = "alice chose this one herself";
    let r = put(
        &h,
        "/api/v1/session/password",
        &alice,
        json!({"current_password": "wrong one", "new_password": mine}),
    )
    .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "reauth.failed")
    );
    let r = put(
        &h,
        "/api/v1/session/password",
        &alice,
        json!({"current_password": reset, "new_password": "alice"}),
    )
    .await;
    assert_eq!(r.code(), "input.password");
    let r = put(
        &h,
        "/api/v1/session/password",
        &alice,
        json!({"current_password": reset, "new_password": mine}),
    )
    .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert_eq!(
        h.get("/api/v1/session", &other).await.status,
        StatusCode::UNAUTHORIZED
    );
    let me = h.get("/api/v1/session", &alice).await.json();
    assert_eq!(me["user"]["password_set_by_other"], false);
    login_with(&h, "alice", mine).await.unwrap();
    // Audited (user-update), without names or passwords.
    let log = h.state.audit_log_bytes().unwrap();
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    let updates: Vec<Value> = entries
        .iter()
        .filter(|e| e.input.action == "user-update")
        .map(|e| details_json(&e.input.details))
        .collect();
    assert_eq!(updates.len(), 6, "{updates:?}");
    assert_eq!(updates[0]["disabled"], true);
    assert_eq!(updates[2]["admin"], true);
    assert_eq!(updates[4]["password"], "reset");
    assert_eq!(updates[5]["password"], "changed");
    let text = String::from_utf8(log).unwrap();
    for secret in [reset, mine, "alice Example"] {
        assert!(!text.contains(secret), "{secret}");
    }
}

/// M8 review F-08: a project with an input folder reads only beneath it.
#[tokio::test]
async fn a_project_input_folder_confines_its_analyses() {
    let h = harness("input-folder", false);
    let admin = h.login("admin").await;
    for (folder, code) in [("nope", "path.not-found"), ("../press", "path.invalid")] {
        let r = h
            .post(
                "/api/v1/projects",
                &admin,
                json!({"name": "Line", "input_folder": folder}),
            )
            .await;
        assert_eq!(r.code(), code, "{folder}");
    }
    let r = h
        .post(
            "/api/v1/projects",
            &admin,
            json!({"name": "Press", "input_folder": "press"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED);
    let pid = r.json()["id"].as_str().unwrap().to_owned();
    grant(&h, &admin, &pid, "alice", json!(["author"])).await;
    let alice = h.login("alice").await;
    let d = h
        .get(&format!("/api/v1/projects/{pid}"), &alice)
        .await
        .json();
    assert_eq!(d["input_folder"], "press");
    assert_eq!(d["input_root_label"], "test inputs / press");
    let body = |old: &str| json!({"title": "In folder", "old_path": old, "new_path": "new", "register_path": "register.json", "hints_path": "hints.json"});
    let r = h.analysis(&pid, &alice, body("old")).await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    // Root-relative paths and climbing out are refused.
    let r = h.analysis(&pid, &alice, body("press/old")).await;
    assert_eq!(r.code(), "path.not-found");
    let r = h.analysis(&pid, &alice, body("../press/old")).await;
    assert_eq!(r.code(), "path.invalid");
}

/// M8 review F-15: only the configured host names (default: loopback names) are answered.
#[tokio::test]
async fn requests_for_other_host_names_are_refused() {
    let h = harness("hosts", false);
    let get = |host: &'static str| {
        let app = h.app.clone();
        async move {
            let req = Request::builder()
                .uri("/healthz")
                .header(header::HOST, host)
                .body(Body::empty())
                .unwrap();
            app.oneshot(req).await.unwrap()
        }
    };
    for ok in [
        "localhost:8080",
        "127.0.0.1:8080",
        "[::1]:8080",
        "LOCALHOST",
    ] {
        assert_eq!(get(ok).await.status(), StatusCode::OK, "{ok}");
    }
    for bad in [
        "evil.example",
        "evil.example:8080",
        "localhost.evil.example",
    ] {
        let r = get(bad).await;
        assert_eq!(r.status(), StatusCode::MISDIRECTED_REQUEST, "{bad}");
        let body = r.into_body().collect().await.unwrap().to_bytes();
        let v: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(v["code"], "host.not-allowed");
    }
    let h = harness_config("hosts-list", |c| {
        c.allowed_hosts = vec!["LogicProof.Plant.Example".to_owned()];
    });
    let req = |host: &str| {
        Request::builder()
            .uri("/healthz")
            .header(header::HOST, host)
            .body(Body::empty())
            .unwrap()
    };
    let r = h
        .app
        .clone()
        .oneshot(req("logicproof.plant.example"))
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::OK);
    let r = h.app.clone().oneshot(req("localhost")).await.unwrap();
    assert_eq!(r.status(), StatusCode::MISDIRECTED_REQUEST);
}

/// M8 review F-16: an internal error names an error id, not a server path.
#[tokio::test]
async fn internal_errors_do_not_reveal_server_paths() {
    let h = harness("internal", false);
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let r = h.create(&pid, &alice, PRESS).await;
    let aid = r.json()["summary"]["id"].as_str().unwrap().to_owned();
    let sha = r.json()["result_sha256"].as_str().unwrap().to_owned();
    // The stored result vanished from the object store (objects/<2 hex>/<rest>[.zst], lp-cas).
    let folder = h.state.data_dir().join("objects").join(&sha[..2]);
    let mut removed = 0;
    for name in [sha[2..].to_owned(), format!("{}.zst", &sha[2..])] {
        if std::fs::remove_file(folder.join(name)).is_ok() {
            removed += 1;
        }
    }
    assert_eq!(removed, 1);
    let r = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/result"),
            &alice,
        )
        .await;
    assert_eq!(r.status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(r.code(), "server.internal");
    let text = String::from_utf8_lossy(&r.body).into_owned();
    assert!(text.contains("internal error E"), "{text}");
    assert!(
        !text.contains(&*h.dir.to_string_lossy()) && !text.contains("objects"),
        "{text}"
    );
}

/// M8 review F-18: an author can have at most four analyses waiting or running.
#[cfg(unix)]
#[tokio::test]
async fn an_author_cannot_queue_jobs_without_bound() {
    let h = harness_with("queue", false, |a| {
        a.launcher = vec![
            "/bin/sh".into(),
            "-c".into(),
            "exec sleep 30".into(),
            "sh".into(),
        ];
        a.max_parallel = 1;
        a.timeout_secs = 30;
    });
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let body = json!({
        "title": "Queued",
        "old_path": PRESS[0],
        "new_path": PRESS[1],
        "register_path": PRESS[2],
    });
    let path = format!("/api/v1/projects/{pid}/analyses");
    for i in 0..4 {
        let r = h.post(&path, &alice, body.clone()).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{i}");
    }
    let r = h.post(&path, &alice, body.clone()).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::TOO_MANY_REQUESTS, "job.limit")
    );
}

/// The spool folder holds no job folders (they are removed after every job).
fn spool_is_empty(h: &H) -> bool {
    std::fs::read_dir(h.state.data_dir().join(lp_server::analyzer::SPOOL_DIR))
        .unwrap()
        .next()
        .is_none()
}

#[tokio::test]
async fn jobs_are_visible_to_their_author_only() {
    let h = harness("jobs", false);
    let pid = h.setup_project().await;
    let (alice, bob) = (h.login("alice").await, h.login("bob").await);
    let r = h
        .post(
            &format!("/api/v1/projects/{pid}/analyses"),
            &alice,
            json!({"title": "t", "old_path": PRESS[0], "new_path": PRESS[1], "register_path": PRESS[2]}),
        )
        .await;
    assert_eq!(r.status, StatusCode::ACCEPTED);
    let job = r.json();
    let jid = job["id"].as_str().unwrap();
    assert!(jid.starts_with("job-"), "{job}");
    assert_eq!(job["project_id"], pid.as_str());
    assert!(job["analysis_id"].is_null() && job["error"].is_null());
    let done = h.wait_job(&pid, jid, &alice).await;
    assert_eq!(done["state"], "done", "{done}");
    // Another project member does not see someone else's job; unknown ids look the same.
    for (who, id) in [(&bob, jid), (&alice, "job-000000000000000000000000")] {
        let r = h
            .get(&format!("/api/v1/projects/{pid}/jobs/{id}"), who)
            .await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::NOT_FOUND, "job.not-found")
        );
    }
    // A refused input is a failed job with the analyzer's code; nothing is stored or audited.
    std::fs::write(h.dir.join("inputs/press/bad-register.json"), "{}").unwrap();
    let log = h.state.audit_log_bytes().unwrap();
    let r = h
        .create(
            &pid,
            &alice,
            ["press/old", "press/new", "press/bad-register.json"],
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "input.register-invalid")
    );
    assert_eq!(h.state.audit_log_bytes().unwrap(), log);
    assert!(spool_is_empty(&h));
}

/// Runs one analysis with a launcher script in front of the real `lp-analyzer`
/// (`$1` = program, `$2` = `run`, `$3` = job folder) and answers the failed job's error.
#[cfg(unix)]
async fn failing_job(
    name: &str,
    script: &str,
    limits: impl FnOnce(&mut lp_server::config::AnalyzerConfig),
) -> Value {
    let script = script.to_owned();
    let h = harness_with(name, false, |a| {
        a.launcher = vec!["/bin/sh".into(), "-c".into(), script, "sh".into()];
        limits(a);
    });
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let log = h.state.audit_log_bytes().unwrap();
    let r = h.create(&pid, &alice, PRESS).await;
    assert_ne!(r.status, StatusCode::CREATED);
    // Nothing was stored, nothing audited, and the spool is clean again.
    assert_eq!(h.state.audit_log_bytes().unwrap(), log);
    assert!(spool_is_empty(&h));
    let list = h
        .get(&format!("/api/v1/projects/{pid}"), &alice)
        .await
        .json();
    assert_eq!(list["analyses"].as_array().map(Vec::len), Some(0), "{list}");
    r.json()
}

#[cfg(unix)]
#[tokio::test]
async fn crashed_analyzer_is_a_failed_job_without_its_stderr() {
    let e = failing_job(
        "crash",
        "echo 'secret-host-path /srv/plant' >&2; kill -SEGV $$",
        |_| {},
    )
    .await;
    assert_eq!(e["code"], "analysis.crashed", "{e}");
    assert!(!e.to_string().contains("secret-host-path"), "{e}");
    // A non-zero exit that is not a refusal is a crash, too.
    let e = failing_job("crash-exit", "exit 101", |_| {}).await;
    assert_eq!(e["code"], "analysis.crashed", "{e}");
}

#[cfg(unix)]
#[tokio::test]
async fn slow_analyzer_is_killed_at_the_timeout() {
    let e = failing_job("timeout", "exec sleep 60", |a| a.timeout_secs = 1).await;
    assert_eq!(e["code"], "analysis.timeout", "{e}");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn memory_hungry_analyzer_is_killed() {
    // awk grows an array by about 1 KB per step, so the resident size passes the limit
    // steadily (no dependence on how a given coreutils `tail` treats /dev/zero, which hung
    // without growing on a GitHub ubuntu-latest runner on 2026-12-17).
    let e = failing_job(
        "memory",
        r#"exec awk 'BEGIN { while (1) a[n++] = sprintf("%1000d", n) }'"#,
        |a| a.memory_mib = 32,
    )
    .await;
    assert_eq!(e["code"], "analysis.memory", "{e}");
}

#[cfg(unix)]
#[tokio::test]
async fn oversized_or_tampered_output_is_refused() {
    let e = failing_job(
        "out-large",
        r#""$1" "$2" "$3" && head -c 2000000 /dev/zero >> "$3/out/result.json""#,
        |a| a.max_output_mib = 1,
    )
    .await;
    assert_eq!(e["code"], "analysis.output-too-large", "{e}");
    let e = failing_job(
        "out-invalid",
        r#""$1" "$2" "$3" && printf ' ' >> "$3/out/result.json""#,
        |_| {},
    )
    .await;
    assert_eq!(e["code"], "analysis.output-invalid", "{e}");
    // A result that claims success without writing anything.
    let e = failing_job("out-missing", "exit 0", |_| {}).await;
    assert_eq!(e["code"], "analysis.output-invalid", "{e}");
}

/// An analyzer stand-in that answers `--version` like the real one and reports a sandbox
/// without Landlock (exit 3, as `lp-analyzer sandbox-status` does in required mode).
#[cfg(unix)]
fn degraded_analyzer(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let report = r#"{"enforced":false,"layers":[{"detail":"the kernel has no Landlock","name":"landlock-fs","state":"unavailable"},{"detail":"EPERM for sockets","name":"seccomp","state":"enforced"}],"mode":"MODE","platform":"linux","schema":"logicproof.analyzer-sandbox/2"}"#;
    let script = format!(
        "#!/bin/sh\ncase \"$1\" in\n--version) echo 'lp-analyzer {}' ;;\n\
         sandbox-status) if [ \"$3\" = best-effort ]; then echo '{}'; exit 0; else echo '{}'; exit 3; fi ;;\n\
         *) exit 1 ;;\nesac\n",
        env!("CARGO_PKG_VERSION"),
        report.replace("MODE", "best-effort"),
        report.replace("MODE", "required"),
    );
    std::fs::create_dir_all(dir).unwrap();
    let p = dir.join("fake-lp-analyzer");
    std::fs::write(&p, script).unwrap();
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    p
}

#[cfg(unix)]
#[tokio::test]
async fn the_server_does_not_start_without_the_required_sandbox() {
    let h = harness("sandbox-start", false);
    // This test restarts or runs offline commands on the data folder while it keeps this
    // server value; the data-folder lock (ADR-0051) would rightly refuse that in production.
    h.state.release_dir_lock();
    let fake = degraded_analyzer(&h.dir.join("fake"));
    let config = |mode| lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir: h.state.data_dir().to_owned(),
        input_root: h.dir.join("inputs"),
        input_root_label: "test inputs".to_owned(),
        signing_key: h.dir.join("server.key"),
        web_dist: None,
        behind_tls: false,
        audit_checkpoint_copy: None,
        two_admin_rule: false,
        approver_may_disposition: false,
        clear_drafts_on_sign_out: false,
        rate_limit: lp_server::limit::RateLimitConfig::default(),
        analysis: lp_server::config::AnalysisConfig::default(),
        allowed_hosts: Vec::new(),
        sso: None,
        store: h.state.config().store.clone(),
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(fake.clone()),
            sandbox: mode,
            ..lp_server::config::AnalyzerConfig::default()
        },
    };
    let clock = || Arc::new(FixedClock(AtomicU64::new(1_797_413_600)));
    let Err(e) =
        lp_server::AppState::open(config(lp_server::config::SandboxMode::Required), clock())
    else {
        panic!("started without the required sandbox")
    };
    assert!(e.contains("sandbox") && e.contains("landlock-fs"), "{e}");
    // Best effort starts (and logs the gaps).
    assert!(
        lp_server::AppState::open(config(lp_server::config::SandboxMode::BestEffort), clock())
            .is_ok()
    );
}

/// ADR-0042: each project's result cache is a folder named by its id; ids that are not plain
/// names get no cache rather than a path.
#[test]
fn result_cache_folders_are_plain_project_ids() {
    use lp_server::analyzer::Analyzer;
    let mut a = Analyzer {
        program: PathBuf::from("lp-analyzer"),
        launcher: Vec::new(),
        timeout: std::time::Duration::from_secs(1),
        memory_bytes: None,
        max_output_bytes: 1,
        spool: PathBuf::from("spool"),
        sandbox: lp_server::config::SandboxMode::Required,
        cache: Some((PathBuf::from("/data/cache"), 64)),
    };
    assert_eq!(
        a.cache_folder("P-0001"),
        Some(PathBuf::from("/data/cache/P-0001"))
    );
    for bad in ["", "..", "P/1", "P\\1", "P 1", ".hidden", &"P".repeat(65)] {
        assert_eq!(a.cache_folder(bad), None, "{bad:?}");
    }
    a.cache = None;
    assert_eq!(a.cache_folder("P-0001"), None);
}

#[test]
fn a_degraded_job_sandbox_is_refused_in_required_mode_only() {
    use lp_server::analyzer::Analyzer;
    use lp_server::config::SandboxMode;
    use lp_spool::output::{SANDBOX_SCHEMA, SandboxLayer, SandboxReport};
    let a = |sandbox| Analyzer {
        program: PathBuf::from("lp-analyzer"),
        launcher: Vec::new(),
        timeout: std::time::Duration::from_secs(1),
        memory_bytes: None,
        max_output_bytes: 1,
        spool: PathBuf::from("spool"),
        sandbox,
        cache: None,
    };
    let report = |enforced| SandboxReport {
        schema: SANDBOX_SCHEMA.to_owned(),
        platform: "linux".to_owned(),
        mode: "best-effort".to_owned(),
        layers: vec![SandboxLayer {
            name: "landlock-fs".to_owned(),
            state: if enforced { "enforced" } else { "unavailable" }.to_owned(),
            detail: String::new(),
        }],
        enforced,
        kernel: None,
        landlock_abi: None,
    };
    assert!(
        a(SandboxMode::Required)
            .check_job_sandbox(&report(true))
            .is_ok()
    );
    assert_eq!(
        a(SandboxMode::Required)
            .check_job_sandbox(&report(false))
            .unwrap_err()
            .code(),
        "analysis.output-invalid"
    );
    assert!(
        a(SandboxMode::BestEffort)
            .check_job_sandbox(&report(false))
            .is_ok()
    );
}

#[cfg(unix)]
#[tokio::test]
async fn launcher_wraps_the_analyzer_and_jobs_run_in_parallel() {
    // A pass-through launcher (as `prlimit … --` or `unshare … --` would be) and one slot:
    // the queued second job waits and both results are the CLI's bytes.
    let h = harness_with("launcher", false, |a| {
        a.launcher = vec![
            "/bin/sh".into(),
            "-c".into(),
            "exec \"$@\"".into(),
            "sh".into(),
        ];
        a.max_parallel = 1;
    });
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let (a, b) = tokio::join!(h.create(&pid, &alice, PRESS), h.create(&pid, &alice, PRESS));
    let (a, b) = (a.json(), b.json());
    assert_ne!(a["summary"]["id"], b["summary"]["id"]);
    let cli = cli_impact(&h.dir.join("inputs"), None);
    for d in [&a, &b] {
        assert_eq!(
            d["result_sha256"].as_str().unwrap(),
            lp_canon::sha256(&cli).to_hex()
        );
    }
    assert!(spool_is_empty(&h));
}

/// M8 review F-13: a launcher that does not exec in place (its child keeps running) is killed
/// with its whole process group at the timeout.
#[cfg(target_os = "linux")]
#[tokio::test]
async fn the_timeout_kills_the_whole_process_group() {
    let h = harness_with("pgroup", false, |a| {
        // `$3` is the job folder; the grandchild's pid goes two levels up (the data folder).
        a.launcher = vec![
            "/bin/sh".into(),
            "-c".into(),
            r#"sleep 120 & echo $! > "$3/../../grandchild.pid"; wait"#.into(),
            "sh".into(),
        ];
        a.timeout_secs = 1;
    });
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let r = h.create(&pid, &alice, PRESS).await;
    assert_eq!(r.json()["code"], "analysis.timeout", "{}", r.json());
    let gc: u32 = std::fs::read_to_string(h.state.data_dir().join("grandchild.pid"))
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    // Gone, or a zombie waiting for its new parent to reap it; never still sleeping.
    let mut dead = false;
    for _ in 0..200 {
        match std::fs::read_to_string(format!("/proc/{gc}/stat")) {
            Err(_) => dead = true,
            Ok(s) => {
                dead = s
                    .rsplit(')')
                    .next()
                    .is_some_and(|r| r.trim_start().starts_with('Z'));
            }
        }
        if dead {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(dead, "grandchild {gc} survived the timeout");
}

/// M8 review F-01 (output side): an analyzer that floods its output folder with files is
/// stopped, whatever the size of each file.
#[cfg(unix)]
#[tokio::test]
async fn an_analyzer_flooding_its_output_folder_is_stopped() {
    let e = failing_job(
        "out-flood",
        r#"mkdir -p "$3/out.tmp" && i=0; while [ $i -lt 200 ]; do : > "$3/out.tmp/f$i"; i=$((i+1)); done; sleep 30"#,
        |a| a.timeout_secs = 20,
    )
    .await;
    assert_eq!(e["code"], "analysis.output-too-large", "{e}");
}

/// M8 re-check N-02: space allocated without growing the file length
/// (`fallocate --keep-size`) counts against the output cap, and so does the analyzer's
/// standard-error file. Kept tiny (8 MiB against a 4 MiB cap).
#[cfg(target_os = "linux")]
#[tokio::test]
async fn allocated_blocks_count_against_the_output_cap() {
    if !Path::new("/usr/bin/fallocate").exists() {
        return;
    }
    for (name, target) in [
        ("alloc-out", r#""$3/out.tmp/result.json""#),
        ("alloc-err", r#""$3/analyzer.stderr""#),
    ] {
        let script = format!(
            r#"mkdir -p "$3/out.tmp" && : >> {target} && /usr/bin/fallocate --keep-size -l 8MiB {target} && sleep 30"#
        );
        let e = failing_job(name, &script, |a| {
            a.timeout_secs = 20;
            a.max_output_mib = 1;
        })
        .await;
        assert_eq!(e["code"], "analysis.output-too-large", "{name}: {e}");
    }
}

/// M8 re-check N-03: a job folder tree deeper than `PATH_MAX` is still removed (the server
/// walks it by descriptor, not by path or recursion).
#[cfg(unix)]
#[tokio::test]
async fn a_deep_tree_in_the_job_folder_is_removed() {
    let e = failing_job(
        "deep-tree",
        // `cd` stops once the shell's own path gets too long; the tree is deeper by then.
        r#"cd "$3" && i=0; while [ $i -lt 5000 ] && mkdir dd && cd dd 2>/dev/null; do i=$((i+1)); done; exit 1"#,
        |a| a.timeout_secs = 60,
    )
    .await;
    assert_eq!(e["code"], "analysis.crashed", "{e}");
}

/// M8 review F-09: the server's files are private whatever the umask.
#[cfg(unix)]
#[tokio::test]
async fn data_files_are_private() {
    use std::os::unix::fs::PermissionsExt as _;
    let h = harness("private", false);
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    assert_eq!(
        h.create(&pid, &alice, PRESS).await.status,
        StatusCode::CREATED
    );
    let d = h.state.data_dir();
    let mode = |p: &Path| std::fs::metadata(p).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(d), 0o700);
    assert_eq!(mode(&d.join("objects")), 0o700);
    assert_eq!(mode(&d.join("spool")), 0o700);
    if !lp_server::testing::on_postgres() {
        assert_eq!(mode(&d.join("state.json")), 0o600);
        assert_eq!(mode(&d.join("audit.log")), 0o600);
    }
    for e in std::fs::read_dir(d.join("objects")).unwrap() {
        let sub = e.unwrap().path();
        assert_eq!(mode(&sub), 0o700, "{}", sub.display());
        for f in std::fs::read_dir(&sub).unwrap() {
            assert_eq!(mode(&f.unwrap().path()), 0o600);
        }
    }
    // A data folder that others can open is narrowed at the next start.
    std::fs::set_permissions(d, std::fs::Permissions::from_mode(0o755)).unwrap();
    lp_server::prepare_data_dir(d).unwrap();
    assert_eq!(mode(d), 0o700);
}

/// M8 review F-19: a configuration file named by a relative path gives absolute paths.
#[test]
fn a_relative_config_path_gives_absolute_paths() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("lp-server-relcfg");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("server.json"),
        r#"{"data_dir":"data","input_root":"inputs","signing_key":"server.key"}"#,
    )
    .unwrap();
    let cwd = std::env::current_dir().unwrap();
    // A relative spelling of the file, when the target folder is below the working folder's
    // ancestors (it is in this repository's layout).
    let rel = cwd
        .ancestors()
        .enumerate()
        .find_map(|(up, a)| {
            dir.strip_prefix(a).ok().map(|rest| {
                let mut p = PathBuf::new();
                for _ in 0..up {
                    p.push("..");
                }
                p.join(rest).join("server.json")
            })
        })
        .unwrap();
    assert!(rel.is_relative());
    let c = lp_server::Config::load(&rel).unwrap();
    assert!(c.data_dir.is_absolute(), "{}", c.data_dir.display());
    assert!(c.input_root.is_absolute());
    assert!(c.signing_key.is_absolute());
}

async fn raw_login(app: Router, body: Vec<u8>) -> (StatusCode, String) {
    let req = Request::builder()
        .method(Method::POST)
        .uri("/api/v1/session")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(body))
        .unwrap();
    let res = app.oneshot(req).await.unwrap();
    let status = res.status();
    let b = res.into_body().collect().await.unwrap().to_bytes();
    let code = serde_json::from_slice::<Value>(&b)
        .ok()
        .and_then(|v| v["code"].as_str().map(str::to_owned))
        .unwrap_or_default();
    (status, code)
}

/// M8 review F-02: parallel wrong passwords cannot get more than the threshold of guesses
/// checked; F-04: over-long names are refused before any work and are not tracked.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn parallel_logins_cannot_bypass_the_lockout() {
    let h = harness("lockrace", false);
    let mut set = tokio::task::JoinSet::new();
    for _ in 0..40 {
        let app = h.app.clone();
        let body =
            serde_json::to_vec(&json!({"username": "bob", "password": "wrong password!"})).unwrap();
        set.spawn(raw_login(app, body));
    }
    let (mut checked, mut locked) = (0, 0);
    while let Some(r) = set.join_next().await {
        match r.unwrap() {
            (StatusCode::UNAUTHORIZED, c) if c == "auth.invalid" => checked += 1,
            (StatusCode::TOO_MANY_REQUESTS, c) if c == "auth.locked" => locked += 1,
            other => panic!("unexpected {other:?}"),
        }
    }
    assert!(
        checked <= lp_auth::LOCKOUT_THRESHOLD,
        "{checked} guesses were checked"
    );
    assert_eq!(checked + locked, 40);
    // The right password is refused too while locked.
    let ok = serde_json::to_vec(&json!({"username": "bob", "password": PW})).unwrap();
    assert_eq!(
        raw_login(h.app.clone(), ok).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
    // Names longer than any account: refused at once, never counted (no lockout appears).
    let long = "x".repeat(lp_auth::MAX_USERNAME_BYTES + 1);
    for _ in 0..(lp_auth::LOCKOUT_THRESHOLD + 2) {
        let b = serde_json::to_vec(&json!({"username": long, "password": "pw"})).unwrap();
        assert_eq!(
            raw_login(h.app.clone(), b).await,
            (StatusCode::UNAUTHORIZED, "auth.invalid".to_owned())
        );
    }
    // A huge body is refused by size before it is parsed.
    let huge =
        serde_json::to_vec(&json!({"username": "y".repeat(2_000_000), "password": "pw"})).unwrap();
    assert_eq!(
        raw_login(h.app.clone(), huge).await.0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
}

// ---------------------------------------------------------------- dispositions (ADR-0034)

/// A typed vendor-compare list (SYNTHETIC) that names a block no version has: R1.
const VENDOR_LIST_GHOST: &str = r#"{"schema":"logicproof.vendor-compare/1","filter":"f-blocks","source":"typed from the compare editor (test)","changed":[{"name":"SafetyMain"},{"name":"FB_Ghost"}]}"#;

const SENTENCE: &str =
    "The listed block is not part of either export; checked with the vendor printout.";

fn audit_actions(h: &H) -> Vec<lp_evidence::audit::AuditEntry> {
    let log = h.state.audit_log_bytes().unwrap();
    lp_evidence::audit::verify_chain(&log).unwrap()
}

/// Alice's analysis of the press edit with the ghost list: findings R1 `FB_Ghost` and the
/// affected SF-03.
async fn ghost_analysis(h: &H, pid: &str, alice: &Who) -> (String, Value) {
    std::fs::write(h.dir.join("inputs/press/vc-ghost.json"), VENDOR_LIST_GHOST).unwrap();
    let r = h
        .analysis(
            pid,
            alice,
            json!({
                "title": "Press edit with a ghost block in the vendor list",
                "old_path": "press/old",
                "new_path": "press/new",
                "register_path": "press/register.json",
                "hints_path": "press/hints.json",
                "vendor_compare_path": "press/vc-ghost.json"
            }),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::CREATED,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    (d["summary"]["id"].as_str().unwrap().to_owned(), d)
}

fn finding_of<'a>(d: &'a Value, subject: &str) -> &'a Value {
    d["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["subject"] == subject)
        .unwrap_or_else(|| panic!("no finding {subject}: {}", d["findings"]))
}

#[tokio::test]
async fn dispositions_gate_submission_and_are_bound_into_the_approval() {
    let h = harness("dispositions", false);
    let pid = h.setup_project().await;
    let (alice, bob, rita, vera) = (
        h.login("alice").await,
        h.login("bob").await,
        h.login("rita").await,
        h.login("vera").await,
    );
    let (aid, d) = ghost_analysis(&h, &pid, &alice).await;
    // Three blocking findings: R1 for the ghost block (reconciliation), SF-03 (verdict) and
    // the RC-03 rule finding (ADR-0038).
    assert_eq!(
        d["findings"].as_array().unwrap().len(),
        3,
        "{}",
        d["findings"]
    );
    let r1 = finding_of(&d, "FB_Ghost").clone();
    let sf = finding_of(&d, "SF-03").clone();
    let rule = finding_of(&d, "\"SafeData\".release").clone();
    assert_eq!(rule["source"], "rule");
    let rule_id = rule["id"].as_str().unwrap().to_owned();
    assert_eq!(r1["source"], "reconciliation");
    assert_eq!(r1["kind"], "R1");
    assert_eq!(r1["blocking"], true);
    assert_eq!(r1["allowed"], json!(["not-relevant", "product-defect"]));
    assert_eq!(
        r1["justification_required"],
        json!(["not-relevant", "product-defect"])
    );
    assert!(!r1["candidates"].as_array().unwrap().is_empty());
    assert_eq!(sf["source"], "verdict");
    assert_eq!(sf["kind"], "affected");
    assert_eq!(
        sf["allowed"],
        json!(["confirmed", "not-relevant", "product-defect"])
    );
    assert_eq!(
        d["findings_status"],
        json!({
            "total": 3, "blocking": 3, "dispositioned": 0,
            "open_blocking": [r1["id"], sf["id"], rule["id"]],
            "dispositions_sha256": d["findings_status"]["dispositions_sha256"]
        })
    );
    // The ids are content-derived: the same inputs give the same ids in a second analysis.
    let (aid2, d2) = ghost_analysis(&h, &pid, &alice).await;
    assert_ne!(aid, aid2);
    assert_eq!(finding_of(&d2, "FB_Ghost")["id"], r1["id"]);
    assert_eq!(finding_of(&d2, "SF-03")["id"], sf["id"]);
    assert_eq!(finding_of(&d2, "\"SafeData\".release")["id"], rule["id"]);
    let r1_id = r1["id"].as_str().unwrap();
    let sf_id = sf["id"].as_str().unwrap();

    // Refusals: kind, justification, roles, CSRF, unknown finding.
    let r = h
        .dispose(
            &pid,
            &aid,
            r1_id,
            &alice,
            json!({"kind": "confirmed", "justification": SENTENCE}),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "disposition.kind")
    );
    for (body, code) in [
        (
            json!({"kind": "not-relevant", "justification": "ok"}),
            "justification.sentence",
        ),
        (json!({"kind": "not-relevant"}), "justification.missing"),
        (
            json!({"kind": "product-defect", "justification": "  "}),
            "justification.missing",
        ),
        (
            json!({"kind": "product-defect", "justification": "a\u{0}b"}),
            "justification.invalid",
        ),
    ] {
        let r = h.dispose(&pid, &aid, r1_id, &alice, body).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, code)
        );
    }
    let r = h
        .dispose(&pid, &aid, sf_id, &vera, json!({"kind": "confirmed"}))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "rbac.role")
    );
    let r = h
        .call(
            Method::PUT,
            &format!("/api/v1/projects/{pid}/analyses/{aid}/findings/{sf_id}/disposition"),
            Some(&alice),
            false,
            Some(json!({"kind": "confirmed"})),
        )
        .await;
    assert_eq!(r.code(), "csrf.invalid");
    for bad in [
        format!("f-{}", "0".repeat(64)),
        "f-x".to_owned(),
        "..".to_owned(),
    ] {
        let r = h
            .dispose(&pid, &aid, &bad, &alice, json!({"kind": "confirmed"}))
            .await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{bad}");
    }
    let r = h
        .dispose(
            &pid,
            &aid,
            sf_id,
            &alice,
            json!({"kind": "confirmed", "by": "bob"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let before = audit_actions(&h).len();
    assert!(
        audit_actions(&h)
            .iter()
            .all(|e| e.input.action != "disposition")
    );

    // R1 as a product defect (FR-040): its own audit entry, P0.
    let r = h
        .dispose(
            &pid,
            &aid,
            r1_id,
            &alice,
            json!({"kind": "product-defect", "justification": "The vendor lists FB_Ghost as changed; LogicProof does not see it."}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    assert_eq!(d["findings_status"]["dispositioned"], 1);
    assert_eq!(
        d["findings_status"]["open_blocking"],
        json!([sf_id, rule_id])
    );
    assert_eq!(d["actions"]["submit"]["reason"], "disposition.missing");
    let disp = &finding_of(&d, "FB_Ghost")["disposition"];
    assert_eq!(disp["kind"], "product-defect");
    assert_eq!(disp["role"], "author");
    assert_eq!(disp["by"]["display_name"], "alice Example");
    let entries = audit_actions(&h);
    let tail: Vec<&str> = entries[before..]
        .iter()
        .map(|e| e.input.action.as_str())
        .collect();
    assert_eq!(tail, ["disposition", "product-defect"]);
    let defect = &entries[before + 1].input;
    assert_eq!(defect.object_type, "finding");
    assert_eq!(defect.object_id, format!("{aid}/{r1_id}"));
    assert_eq!(
        defect.details.get("priority"),
        Some(&lp_canon::Value::from("P0"))
    );
    assert_eq!(
        defect.details.get("subject"),
        Some(&lp_canon::Value::from("FB_Ghost"))
    );
    // Submission still refused, naming the open finding.
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "disposition.missing")
    );
    assert_eq!(r.json()["findings"], json!([sf_id, rule_id]));
    // SF-03 confirmed by the author: no justification needed for a verdict.
    let r = h
        .dispose(&pid, &aid, sf_id, &alice, json!({"kind": "confirmed"}))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    // The rule finding still blocks submission (FR-041).
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "disposition.missing")
    );
    assert_eq!(r.json()["findings"], json!([rule_id]));
    // An accepted deviation (confirmed on a rule finding) needs a sentence.
    for (body, code) in [
        (json!({"kind": "confirmed"}), "justification.missing"),
        (
            json!({"kind": "confirmed", "justification": "ok"}),
            "justification.sentence",
        ),
    ] {
        let r = h.dispose(&pid, &aid, &rule_id, &alice, body).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, code)
        );
    }
    let r = h
        .dispose(
            &pid,
            &aid,
            &rule_id,
            &alice,
            json!({"kind": "confirmed", "justification": "Accepted: the line program sets the release on purpose."}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let last = audit_actions(&h).pop().unwrap();
    assert_eq!(
        last.input.details.get("rule_finding"),
        Some(&lp_canon::Value::from(
            rule["rule_finding_id"].as_str().unwrap()
        ))
    );
    let seen = r.json()["findings_status"]["dispositions_sha256"].clone();
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    // An approver who saw other dispositions is refused.
    let mut stale = approve_body(REASON, PW, true);
    stale["dispositions_sha256"] = json!("0".repeat(64));
    let r = h.decide(&pid, &aid, &bob, stale).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "dispositions.changed")
    );
    let mut body = approve_body(REASON, PW, true);
    body["dispositions_sha256"] = seen.clone();
    let r = h.decide(&pid, &aid, &bob, body).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    assert_eq!(d["summary"]["status"], "approved");
    assert_eq!(d["approval"]["statement_version"], 3);
    assert_eq!(d["approval"]["dispositions_sha256"], seen);

    // The signed approval binds both dispositions; they match the findings of the result,
    // and `logicproof verify` re-runs the analysis and finds them complete.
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
    let st = st.unwrap();
    let ds = st.dispositions.clone().unwrap();
    assert_eq!(ds.len(), 3);
    assert!(
        ds.iter()
            .any(|x| x.finding_id == rule_id && x.source == "rule" && x.finding_kind == "RC-03")
    );
    assert!(ds.iter().any(|x| x.finding_id == r1_id
        && x.disposition == "product-defect"
        && x.finding_kind == "R1"));
    let result_json: Value = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/result"),
            &bob,
        )
        .await
        .json();
    let mut v = lp_evidence::Verification::default();
    lp_evidence::check_dispositions(
        &mut v,
        st.dispositions.as_deref(),
        &lp_canon::Value::from_json(&result_json).unwrap(),
    );
    assert!(v.passed(), "{}", v.render_text());
    let files = h.dir.join("verify");
    std::fs::create_dir_all(&files).unwrap();
    std::fs::write(files.join("record.json"), &rec).unwrap();
    std::fs::write(files.join("approval.json"), &apf).unwrap();
    std::fs::write(files.join("server.pub"), h.key.to_pem()).unwrap();
    let inputs = h.dir.join("inputs/press");
    let out = Command::new(logicproof_bin())
        .arg("verify")
        .arg("--pubkey")
        .arg(files.join("server.pub"))
        .arg("--old")
        .arg(inputs.join("old"))
        .arg("--new")
        .arg(inputs.join("new"))
        .arg("--register")
        .arg(inputs.join("register.json"))
        .arg("--hints")
        .arg(inputs.join("hints.json"))
        .arg("--vendor-compare")
        .arg(inputs.join("vc-ghost.json"))
        .arg("--approval")
        .arg(files.join("approval.json"))
        .arg(files.join("record.json"))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(
        out.status.code(),
        Some(0),
        "{text}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(text.contains("approval.dispositions-complete"), "{text}");
    assert!(text.contains("logicproof.approval/3"), "{text}");

    // FR-054: a reviewer changes a disposition after approval: the approval is invalidated,
    // the analysis is back in review, and the log says what changed.
    let before = audit_actions(&h).len();
    let r = h
        .dispose(
            &pid,
            &aid,
            sf_id,
            &rita,
            json!({"kind": "not-relevant", "justification": "The changed release only drives the indicator lamp."}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    assert_eq!(d["summary"]["status"], "in-review");
    assert!(d["approval"].is_null());
    let sup = &d["superseded_approvals"][0];
    assert_eq!(sup["invalidated"]["change"], "disposition");
    assert_eq!(sup["invalidated"]["finding_id"], sf_id);
    assert_eq!(sup["invalidated"]["by"]["display_name"], "rita Example");
    let last = d["history"].as_array().unwrap().last().unwrap().clone();
    assert_eq!(last["action"], "invalidated");
    assert_eq!(last["status"], "in-review");
    assert_eq!(last["reason"], "affected SF-03: confirmed -> not-relevant");
    let entries = audit_actions(&h);
    let tail: Vec<&str> = entries[before..]
        .iter()
        .map(|e| e.input.action.as_str())
        .collect();
    assert_eq!(tail, ["disposition", "invalidation"]);
    let inv = &entries[before + 1].input;
    assert_eq!(
        inv.details.get("from"),
        Some(&lp_canon::Value::from("approved"))
    );
    assert_eq!(
        inv.details.get("to"),
        Some(&lp_canon::Value::from("in-review"))
    );
    assert_eq!(
        inv.details.get("from_disposition"),
        Some(&lp_canon::Value::from("confirmed"))
    );
    assert_eq!(inv.object_hash.to_hex(), d["record_hash"].as_str().unwrap());
    let prev = entries[before].input.details.get("previous").unwrap();
    assert!(matches!(prev, lp_canon::Value::Object(_)));
    assert_eq!(
        h.get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/record"),
            &bob
        )
        .await
        .status,
        StatusCode::NOT_FOUND
    );
    // The same disposition again changes nothing and logs nothing.
    let n = audit_actions(&h).len();
    let r = h
        .dispose(
            &pid,
            &aid,
            sf_id,
            &rita,
            json!({"kind": "not-relevant", "justification": "  The changed release only drives the indicator lamp. "}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(audit_actions(&h).len(), n);
    // A new approval binds the new dispositions.
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    assert_eq!(d["summary"]["status"], "approved");
    assert_ne!(d["approval"]["dispositions_sha256"], seen);
    assert_eq!(d["superseded_approvals"].as_array().unwrap().len(), 1);
    // A rejected analysis takes no disposition.
    let r = h
        .decide(
            &pid,
            &aid2,
            &bob,
            json!({"action": "reject", "reason": "The edit is not wanted at all."}),
        )
        .await;
    assert_eq!(r.code(), "workflow.status", "draft cannot be rejected");
    h.dispose_all(&pid, &aid2, &alice).await;
    h.decide(&pid, &aid2, &alice, json!({"action": "submit"}))
        .await;
    let r = h
        .decide(
            &pid,
            &aid2,
            &bob,
            json!({"action": "reject", "reason": "The edit is not wanted at all."}),
        )
        .await;
    assert_eq!(r.json()["summary"]["status"], "rejected");
    let r = h
        .dispose(
            &pid,
            &aid2,
            sf_id,
            &alice,
            json!({"kind": "not-relevant", "justification": SENTENCE}),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "workflow.status")
    );
    // The chain still verifies (every entry above is hash-chained).
    assert!(audit_actions(&h).len() > n);
}

#[tokio::test]
async fn comments_mentions_and_notifications() {
    let h = harness("comments", false);
    let pid = h.setup_project().await;
    let (alice, bob, rita, vera, olga) = (
        h.login("alice").await,
        h.login("bob").await,
        h.login("rita").await,
        h.login("vera").await,
        h.login("olga").await,
    );
    let (aid, d) = ghost_analysis(&h, &pid, &alice).await;
    let sf_id = finding_of(&d, "SF-03")["id"].as_str().unwrap().to_owned();
    assert_eq!(d["actions"]["comment"]["allowed"], true);
    let path = format!("/api/v1/projects/{pid}/analyses/{aid}/findings/{sf_id}/comments");
    // Plain text, stored verbatim; markup is not interpreted (the web app renders text).
    let text = "@Rita please check the release path. <b>not bold</b> [link](javascript:x) cc @vera, @olga and @nobody.";
    let r = h.post(&path, &alice, json!({ "text": text })).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let d = r.json();
    let c = &finding_of(&d, "SF-03")["comments"][0];
    assert_eq!(c["text"], text);
    assert_eq!(c["by"]["display_name"], "alice Example");
    // Members only: rita and vera; olga (no project role) and unknown names are not notified.
    let names: Vec<&str> = c["mentions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["display_name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 2);
    assert!(names.contains(&"rita Example") && names.contains(&"vera Example"));
    let n = h.get("/api/v1/notifications", &rita).await.json();
    assert_eq!(n["unread"], 1);
    let item = &n["items"][0];
    assert_eq!(item["kind"], "mention");
    assert_eq!(item["analysis_id"], aid.as_str());
    assert_eq!(item["finding_id"], sf_id.as_str());
    assert_eq!(item["by"]["display_name"], "alice Example");
    assert!(
        item["excerpt"]
            .as_str()
            .unwrap()
            .starts_with("@Rita please check")
    );
    assert_eq!(
        h.get("/api/v1/notifications", &olga).await.json()["unread"],
        0
    );
    assert_eq!(
        h.get("/api/v1/notifications", &alice).await.json()["unread"],
        0
    );
    // The comment is in the hash-chained log with the mentioned ids.
    let e = audit_actions(&h);
    let last = &e.last().unwrap().input;
    assert_eq!(last.action, "comment");
    assert_eq!(last.object_id, format!("{aid}/{sf_id}"));
    assert_eq!(last.details.get("text"), Some(&lp_canon::Value::from(text)));
    // Refusals: viewer, empty, control characters, too long, unknown members, no CSRF.
    let r = h.post(&path, &vera, json!({"text": "I only read."})).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "rbac.role")
    );
    // A non-member does not learn that the project exists.
    let r = h.post(&path, &olga, json!({"text": "Not a member."})).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND);
    for (t, code) in [
        ("   ".to_owned(), "comment.empty"),
        ("a\u{1b}[31mred".to_owned(), "comment.invalid"),
        ("x".repeat(2001), "comment.invalid"),
    ] {
        let r = h.post(&path, &bob, json!({ "text": t })).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, code)
        );
    }
    let r = h
        .post(&path, &bob, json!({"text": "x", "html": "<b>"}))
        .await;
    assert_eq!(r.status, StatusCode::UNPROCESSABLE_ENTITY);
    let r = h
        .call(
            Method::POST,
            &path,
            Some(&bob),
            false,
            Some(json!({"text": "x"})),
        )
        .await;
    assert_eq!(r.code(), "csrf.invalid");
    let r = h
        .post(
            &format!(
                "/api/v1/projects/{pid}/analyses/{aid}/findings/f-{}/comments",
                "1".repeat(64)
            ),
            &bob,
            json!({"text": "No such finding."}),
        )
        .await;
    assert_eq!(r.code(), "finding.not-found");
    // Read state: per user.
    let id = item["id"].as_u64().unwrap();
    let r = h
        .post("/api/v1/notifications/read", &rita, json!({ "ids": [id] }))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json()["unread"], 0);
    assert_eq!(r.json()["items"][0]["read"], true);
    assert_eq!(
        h.get("/api/v1/notifications", &vera).await.json()["unread"],
        1
    );
    let r = h
        .post("/api/v1/notifications/read", &vera, json!({ "all": true }))
        .await;
    assert_eq!(r.json()["unread"], 0);
    // A member removed from the project no longer sees its notifications.
    let r = h
        .post(&path, &bob, json!({"text": "@rita second look, please."}))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(
        h.get("/api/v1/notifications", &rita).await.json()["unread"],
        1
    );
    let admin = h.login("admin").await;
    let r = h
        .call(
            Method::PUT,
            &format!("/api/v1/projects/{pid}/members/rita"),
            Some(&admin),
            true,
            Some(json!({ "roles": [] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let n = h.get("/api/v1/notifications", &rita).await.json();
    assert_eq!(n["items"], json!([]));
    // Comments survive a restart (state file) and stay in the detail.
    let d = h
        .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &bob)
        .await
        .json();
    assert_eq!(
        finding_of(&d, "SF-03")["comments"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

/// ADR-0035: the change impact report of an analysis, for anyone who may read it; approved
/// analyses carry the verified record and approval; downloads are audited as exports.
#[tokio::test]
#[allow(
    clippy::many_single_char_names,
    reason = "h, j, v, r, s as in the other tests"
)]
async fn report_download_in_every_format_and_language() {
    let h = harness("report", false);
    let pid = h.setup_project().await;
    let (alice, bob, vera, olga) = (
        h.login("alice").await,
        h.login("bob").await,
        h.login("vera").await,
        h.login("olga").await,
    );
    let aid = submitted(&h, &pid, &alice).await;
    let base = format!("/api/v1/projects/{pid}/analyses/{aid}/report");
    // Before approval: a report without a record.
    let r = h.get(&format!("{base}?format=json"), &vera).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert!(r.json().get("record").is_none());
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let detail = r.json();
    let j = h.get(&format!("{base}?format=json&lang=de"), &vera).await;
    assert_eq!(j.status, StatusCode::OK);
    assert!(lp_canon::is_canonical(&j.body).unwrap());
    let v = j.json();
    assert_eq!(v["schema"], "logicproof.report/1");
    assert_eq!(v["record"]["signature"]["status"], "verified");
    assert_eq!(v["record"]["record_hash"], detail["record_hash"]);
    assert_eq!(v["approvals"].as_array().unwrap().len(), 1);
    assert_eq!(v["workflow"]["status"], "approved");
    assert_eq!(v["result"], detail["result"]);
    // The rule checks (from the result) and the dispositions (from approval/3) are in the
    // report (ADR-0038): the press edit's RC-03 finding with its accepted deviation.
    assert_eq!(v["rule_set"]["id"], "logicproof.safety-rules");
    let checks = v["rule_checks"].as_array().unwrap();
    assert_eq!(checks.len(), 4);
    assert!(
        checks
            .iter()
            .any(|c| c["rule"] == "RC-01" && c["result"] == "not-checked")
    );
    let rf = rule_finding(&detail);
    let ds = v["dispositions"].as_array().unwrap();
    assert_eq!(ds.len(), detail["findings"].as_array().unwrap().len());
    let d = ds.iter().find(|d| d["finding"] == rf["id"]).unwrap();
    assert_eq!(d["rule_finding"], rf["rule_finding_id"]);
    // JSON is language-free and deterministic.
    let j_en = h.get(&format!("{base}?format=json&lang=en"), &vera).await;
    assert_eq!(j.body, j_en.body);
    let report_sha = lp_canon::sha256(&j.body).to_hex();
    for lang in ["en", "de"] {
        let r = h
            .get(&format!("{base}?format=html&lang={lang}"), &vera)
            .await;
        assert_eq!(r.status, StatusCode::OK);
        assert!(
            r.headers[header::CONTENT_TYPE]
                .to_str()
                .unwrap()
                .starts_with("text/html")
        );
        assert!(
            r.headers[header::CONTENT_DISPOSITION]
                .to_str()
                .unwrap()
                .contains(&format!("{aid}.report.{lang}.html"))
        );
        let html = String::from_utf8(r.body).unwrap();
        assert!(html.contains(&report_sha));
        assert!(!html.to_lowercase().contains("<script"));
        assert!(html.contains("id=\"sec-rules\"") && html.contains("id=\"sec-disp\""));
        assert!(html.contains(if lang == "en" {
            "Not checked"
        } else {
            "Nicht geprüft"
        }));
    }
    let s = h.get(&format!("{base}?format=sarif"), &vera).await;
    assert_eq!(s.json()["version"], "2.1.0");
    let results = s.json()["runs"][0]["results"].as_array().unwrap().clone();
    assert!(
        results
            .iter()
            .any(|r| r["ruleId"] == "rule/RC-03" && r["kind"] == "review")
    );
    assert!(
        results
            .iter()
            .any(|r| r["ruleId"] == "rule/RC-01" && r["kind"] == "open")
    );
    let views = h.get(&format!("{base}?format=views&lang=de"), &vera).await;
    assert_eq!(views.status, StatusCode::OK);
    assert_eq!(views.json()["schema"], "logicproof.report-views/1");
    assert_eq!(views.json()["report_sha256"], report_sha.as_str());
    // PDF: documented as not available.
    let r = h.get(&format!("{base}?format=pdf"), &vera).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::NOT_IMPLEMENTED, "report.pdf-unavailable")
    );
    for (q, code) in [
        ("format=docx", "report.format"),
        ("lang=fr", "report.lang"),
        ("x=1", "report.query"),
    ] {
        let r = h.get(&format!("{base}?{q}"), &vera).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::BAD_REQUEST, code)
        );
    }
    // Same access as the analysis itself.
    let r = h.get(&base, &olga).await;
    assert_ne!(r.status, StatusCode::OK);
    let r = h
        .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &olga)
        .await;
    assert_ne!(r.status, StatusCode::OK);
}

// ---------------------------------------------------------------- rules in review (ADR-0038)

/// The rule finding of the press edit (RC-03 on `"SafeData".release`).
fn rule_finding(d: &Value) -> Value {
    d["findings"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["source"] == "rule")
        .unwrap_or_else(|| panic!("no rule finding in {}", d["findings"]))
        .clone()
}

/// Q-34-2: an approver who recorded (or last changed) the disposition of a blocking finding
/// cannot approve; a second approver can; the person who first recorded it stays bound even
/// after someone else changed it.
#[tokio::test]
async fn an_approver_who_dispositioned_a_blocking_finding_cannot_approve() {
    let h = harness("four-eyes-disposition", false);
    let pid = h.setup_project().await;
    let admin = h.login("admin").await;
    grant(&h, &admin, &pid, "olga", json!(["safety-approver"])).await;
    let (alice, bob, rita, olga) = (
        h.login("alice").await,
        h.login("bob").await,
        h.login("rita").await,
        h.login("olga").await,
    );
    let r = h.create(&pid, &alice, PRESS).await;
    assert_eq!(r.status, StatusCode::CREATED);
    let d = r.json();
    let aid = d["summary"]["id"].as_str().unwrap().to_owned();
    let rule = rule_finding(&d);
    let rid = rule["id"].as_str().unwrap();
    // bob (Safety approver, a reviewer role of the policy) records the rule disposition.
    let r = h
        .dispose(
            &pid,
            &aid,
            rid,
            &bob,
            json!({"kind": "not-relevant", "justification": "The release bit is also checked in the safety program."}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(
        rule_finding(&r.json())["disposition"]["role"],
        "safety-approver"
    );
    h.dispose_all(&pid, &aid, &alice).await;
    let r = h
        .decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let d = h
        .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &bob)
        .await
        .json();
    assert_eq!(d["actions"]["approve"]["allowed"], false);
    assert_eq!(d["actions"]["approve"]["reason"], "four-eyes.disposition");
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::FORBIDDEN, "four-eyes.disposition")
    );
    // rita changes the disposition: bob recorded it first and stays bound.
    let r = h
        .dispose(
            &pid,
            &aid,
            rid,
            &rita,
            json!({"kind": "confirmed", "justification": "Accepted: the line program sets the release on purpose."}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let last = audit_actions(&h).pop().unwrap();
    assert_eq!(last.input.action, "disposition");
    assert!(last.input.details.get("first_by").is_some());
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(r.code(), "four-eyes.disposition");
    // Sending back stays possible for bob; another approver may approve.
    let r = h
        .decide(&pid, &aid, &olga, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert_eq!(r.json()["approval"]["policy"], "lp.four-eyes.default@2");
}

/// Q-34-2 site switch: with `approver_may_disposition` the approver may approve their own
/// dispositions; the policy id says so in the signed statement and the audit entry. Q-34-4:
/// product-defect entries are exported by an administrator as a file (no telemetry).
#[tokio::test]
async fn the_site_switch_allows_it_and_product_defects_are_exported_by_hand() {
    let h = harness_config("approver-dispositions", |c| {
        c.approver_may_disposition = true;
    });
    let pid = h.setup_project().await;
    let (alice, bob, vera) = (
        h.login("alice").await,
        h.login("bob").await,
        h.login("vera").await,
    );
    let r = h.create(&pid, &alice, PRESS).await;
    let d = r.json();
    assert_eq!(d["policy"]["id"], "lp.four-eyes.approver-dispositions");
    assert_eq!(d["policy"]["approver_may_disposition"], true);
    let aid = d["summary"]["id"].as_str().unwrap().to_owned();
    let rid = rule_finding(&d)["id"].as_str().unwrap().to_owned();
    let r = h
        .dispose(
            &pid,
            &aid,
            &rid,
            &bob,
            json!({"kind": "product-defect", "justification": "The rule flags a member the safety program never reads."}),
        )
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    h.dispose_all(&pid, &aid, &alice).await;
    h.decide(&pid, &aid, &alice, json!({"action": "submit"}))
        .await;
    let r = h
        .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let ap = r.json()["approval"].clone();
    assert_eq!(ap["policy"], "lp.four-eyes.approver-dispositions@2");
    let apf = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/approval"),
            &bob,
        )
        .await
        .body;
    let rec = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/record"),
            &bob,
        )
        .await
        .body;
    let (checks, st) = lp_evidence::verify_approval(&apf, &h.key, &rec, None);
    assert!(checks.passed(), "{}", checks.render_text());
    assert_eq!(st.unwrap().policy_id, "lp.four-eyes.approver-dispositions");
    let approval = audit_actions(&h)
        .into_iter()
        .rfind(|e| e.input.action == "approval")
        .unwrap();
    assert_eq!(
        approval.input.details.get("approver_may_disposition"),
        Some(&lp_canon::Value::Bool(true))
    );

    // Q-34-4: the audit export with the product-defect filter.
    let admin = h.login("admin").await;
    let r = h
        .get("/api/v1/audit/export?action=product-defect", &admin)
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    assert!(
        r.headers[header::CONTENT_DISPOSITION]
            .to_str()
            .unwrap()
            .contains("logicproof-audit-product-defect.jsonl")
    );
    let text = String::from_utf8(r.body.clone()).unwrap();
    let lines: Vec<Value> = text
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert_eq!(lines[0]["action"], "product-defect");
    assert_eq!(lines[0]["details"]["source"], "rule");
    assert_eq!(lines[0]["details"]["priority"], "unrated");
    // Each exported line is the line of the log, byte for byte.
    let log = String::from_utf8(h.state.audit_log_bytes().unwrap()).unwrap();
    assert!(log.contains(text.trim_end()));
    let last = audit_actions(&h).pop().unwrap();
    assert_eq!(last.input.action, "export");
    assert_eq!(
        last.input.details.get("filter_action"),
        Some(&lp_canon::Value::from("product-defect"))
    );
    assert_eq!(last.input.object_hash, lp_canon::sha256(&r.body));
    // Everything, refusals.
    let all = h.get("/api/v1/audit/export", &admin).await;
    assert_eq!(all.status, StatusCode::OK);
    assert!(String::from_utf8_lossy(&all.body).lines().count() > 10);
    for (q, code) in [
        ("?action=telemetry", "audit.action-unknown"),
        ("?action=", "audit.query-invalid"),
        ("?who=x", "audit.query-invalid"),
        ("?action=Approval", "audit.query-invalid"),
    ] {
        let r = h.get(&format!("/api/v1/audit/export{q}"), &admin).await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::UNPROCESSABLE_ENTITY, code),
            "{q}"
        );
    }
    let r = h
        .get("/api/v1/audit/export?action=product-defect", &vera)
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
}

/// FR-054: an approval made with another rule set (a rule-set version or content change,
/// or no rule checks at all) is withdrawn when the server starts, with an audit entry; the
/// analysis can no longer be approved (`rule-set.changed`).
#[tokio::test]
async fn a_rule_set_change_withdraws_approvals_at_start_up() {
    let h = harness("rule-set-change", false);
    // This test restarts or runs offline commands on the data folder while it keeps this
    // server value; the data-folder lock (ADR-0051) would rightly refuse that in production.
    h.state.release_dir_lock();
    let pid = h.setup_project().await;
    let (alice, bob) = (h.login("alice").await, h.login("bob").await);
    let mut approved = Vec::new();
    for _ in 0..3 {
        let aid = submitted(&h, &pid, &alice).await;
        let r = h
            .decide(&pid, &aid, &bob, approve_body(REASON, PW, true))
            .await;
        assert_eq!(
            r.status,
            StatusCode::OK,
            "{}",
            String::from_utf8_lossy(&r.body)
        );
        approved.push(aid);
    }
    // Restarting with the same rule set changes nothing.
    let config = offline_config(&h);
    let clock = || Arc::new(FixedClock(AtomicU64::new(1_797_413_900)));
    let n = audit_actions(&h).len();
    drop(lp_server::AppState::open(config.clone(), clock()).unwrap());
    let entries = audit_actions(&h);
    assert!(
        entries[n..]
            .iter()
            .all(|e| e.input.action != "invalidation")
    );
    // As if the first analysis had run an older rule set and the second no rule checks.
    let mut set = Value::Null;
    lp_server::testing::tamper_state(&config, |st| {
        set = st["analyses"][&approved[0]]["rule_set"].clone();
        assert_eq!(set["id"], "logicproof.safety-rules");
        st["analyses"][&approved[0]]["rule_set"]["version"] = json!("2025.9");
        st["analyses"][&approved[0]]["rule_set"]["content_hash"] = json!("0".repeat(64));
        st["analyses"][&approved[1]]
            .as_object_mut()
            .unwrap()
            .remove("rule_set");
    })
    .unwrap();
    lp_server::reseal(&config, clock().as_ref()).unwrap();
    let state = lp_server::AppState::open(config, clock()).unwrap();
    let h2 = H {
        app: lp_server::app(Arc::clone(&state)),
        dir: h.dir.clone(),
        state,
        key: h.key,
    };
    let bob = h2.login("bob").await;
    for (i, aid) in approved.iter().enumerate() {
        let d = h2
            .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &bob)
            .await
            .json();
        if i == 2 {
            assert_eq!(d["summary"]["status"], "approved", "same rule set: kept");
            assert_eq!(d["rule_set"]["current"], true);
            continue;
        }
        assert_eq!(d["summary"]["status"], "in-review", "{aid}");
        assert!(d["approval"].is_null());
        let sup = &d["superseded_approvals"][0];
        assert_eq!(sup["invalidated"]["change"], "rule-set");
        assert_eq!(sup["invalidated"]["by"]["actor_id"], "lp-server");
        let last = d["history"].as_array().unwrap().last().unwrap().clone();
        assert_eq!(last["action"], "invalidated");
        assert!(
            last["reason"]
                .as_str()
                .unwrap()
                .starts_with("rule set changed: ")
        );
        assert_eq!(d["actions"]["approve"]["reason"], "rule-set.changed");
        let r = h2
            .decide(&pid, aid, &bob, approve_body(REASON, PW, true))
            .await;
        assert_eq!(
            (r.status, r.code().as_str()),
            (StatusCode::CONFLICT, "rule-set.changed")
        );
        if i == 0 {
            assert_eq!(d["rule_set"]["version"], "2025.9");
            assert_eq!(d["rule_set"]["current"], false);
        } else {
            assert!(d["rule_set"].is_null());
        }
    }
    let invalidations: Vec<_> = audit_actions(&h2)
        .into_iter()
        .filter(|e| e.input.action == "invalidation")
        .collect();
    assert_eq!(invalidations.len(), 2);
    let x = details_json(&invalidations[0].input.details);
    assert_eq!(invalidations[0].input.actor_id, "lp-server");
    assert_eq!(x["change"], "rule-set");
    assert_eq!(x["from_rule_set"]["version"], "2025.9");
    assert_eq!(x["to_rule_set"], set);
    assert!(details_json(&invalidations[1].input.details)["from_rule_set"].is_null());
}

/// A SYNTHETIC uncalled FC with `n` assignments (self-authored SCL, not a vendor export):
/// without a hints file it is analysed, which passes a low `analysis.max_counted_nodes`.
fn bulk_fc(n: usize) -> String {
    use std::fmt::Write as _;
    let mut t = String::from("FUNCTION \"Bulk\" : Void\nVAR_TEMP\n");
    for i in 0..8 {
        writeln!(t, "  t{i} : Bool;").unwrap();
    }
    t.push_str("END_VAR\nBEGIN\n");
    for i in 0..n {
        writeln!(
            t,
            "  #t{} := #t{} AND #t{};",
            i % 8,
            (i + 1) % 8,
            (i + 3) % 8
        )
        .unwrap();
    }
    t.push_str("END_FUNCTION\n");
    t
}

/// ADR-0060: the server-wide `analysis` settings reach the analyzer; a graph over
/// `analysis.max_counted_nodes` is a failed job with `analysis.too-large` (nothing stored or
/// audited); a run with settings other than the defaults names them in the result, the record
/// (binding schema 4) and the `import` audit entry; and an approval after the settings changed
/// is refused with `inputs.changed`.
#[tokio::test]
async fn graph_size_settings_are_recorded_and_a_too_large_graph_is_refused() {
    let h = harness_config("graph-limits", |c| {
        c.analysis.max_counted_nodes = 1_000;
        c.analysis.is_clone_budget = 2_000;
    });
    h.state.release_dir_lock();
    std::fs::write(
        h.dir.join("inputs/press/new/blocks/Bulk.scl"),
        bulk_fc(1_500),
    )
    .unwrap();
    let pid = h.setup_project().await;
    let alice = h.login("alice").await;
    let log = h.state.audit_log_bytes().unwrap();
    // Without hints the Bulk FC is in the graph: refused with its own code, naming the setting.
    let r = h
        .analysis(
            &pid,
            &alice,
            json!({"title": "Too large", "old_path": PRESS[0], "new_path": PRESS[1],
                   "register_path": PRESS[2]}),
        )
        .await;
    let e = r.json();
    assert_eq!(e["code"], "analysis.too-large", "{e}");
    let detail = e["detail"].as_str().unwrap_or_default();
    assert!(detail.contains("analysis.max_counted_nodes"), "{e}");
    assert!(detail.contains("more than 1000"), "{e}");
    assert_eq!(h.state.audit_log_bytes().unwrap(), log);
    assert!(spool_is_empty(&h));
    // With the hints file the Bulk FC is not analysed: the graph fits, and the settings are
    // named in the result, the record binding and the audit entry.
    let aid = submitted(&h, &pid, &alice).await;
    let d = h
        .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), &alice)
        .await
        .json();
    assert_eq!(
        d["result"]["impact"]["limits"],
        json!({"is_clone_budget": 2000, "max_counted_nodes": 1000}),
        "{}",
        d["result"]["impact"]
    );
    let entry = app_entries(&h.state.audit_log_bytes().unwrap())
        .into_iter()
        .rev()
        .find(|x| x.input.action == "import")
        .unwrap();
    assert_eq!(
        details_json(&entry.input.details)["limits"],
        json!({"is_clone_budget": 2000, "max_counted_nodes": 1000})
    );
    // Restarted with the default settings: the approval would sign another analysis.
    let config = offline_config(&h);
    assert_eq!(
        config.analysis,
        lp_server::config::AnalysisConfig::default()
    );
    let clock = || Arc::new(FixedClock(AtomicU64::new(1_797_413_900)));
    let state = lp_server::AppState::open(config.clone(), clock()).unwrap();
    let h2 = H {
        app: lp_server::app(Arc::clone(&state)),
        dir: h.dir.clone(),
        state,
        key: h.key,
    };
    h2.state.release_dir_lock();
    let bob2 = h2.login("bob").await;
    let r = h2
        .decide(&pid, &aid, &bob2, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "inputs.changed"),
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let detail = r.json()["detail"].as_str().unwrap_or_default().to_owned();
    assert!(
        detail.contains("analysis.max_counted_nodes 1000 then, 5000000 now"),
        "{detail}"
    );
    drop(h2);
    // Back on the settings it ran with, the approval goes through and signs schema 4.
    let mut config = config;
    config.analysis.max_counted_nodes = 1_000;
    config.analysis.is_clone_budget = 2_000;
    let state = lp_server::AppState::open(config, clock()).unwrap();
    let h3 = H {
        app: lp_server::app(Arc::clone(&state)),
        dir: h.dir.clone(),
        state,
        key: h.key,
    };
    let bob3 = h3.login("bob").await;
    let r = h3
        .decide(&pid, &aid, &bob3, approve_body(REASON, PW, true))
        .await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let r = h3
        .get(
            &format!("/api/v1/projects/{pid}/analyses/{aid}/record"),
            &bob3,
        )
        .await;
    let (checks, rec) = lp_evidence::verify_record(&r.body, &h3.key);
    assert!(checks.passed(), "{}", checks.render_text());
    let rec = rec.unwrap();
    assert_eq!(rec.binding.schema(), lp_evidence::BINDING_SCHEMA_V4);
    assert_eq!(
        rec.binding.limits,
        Some(lp_evidence::AnalysisLimits {
            max_counted_nodes: 1_000,
            is_clone_budget: 2_000,
        })
    );
}
