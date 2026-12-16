//! Store tests (ADR-0044): a data folder written by lp-server before the store seam
//! (`tests/fixtures/data-file-v0.1`, produced by the M8/v1 code with the API test harness:
//! SYNTHETIC `press` project, six offline accounts, one approved and one submitted analysis)
//! still opens byte for byte with the file store, its objects read through `lp-cas`, and its
//! audit chain verifies.
//!
//! The fixture was signed with the throwaway test key `FileSigner::from_seed(&[42; 32])`,
//! regenerated here; no key is committed.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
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

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data-file-v0.1")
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

/// A config over a copy of the fixture data folder in `CARGO_TARGET_TMPDIR`.
fn fixture_config(name: &str) -> (lp_server::Config, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-store-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    copy_dir(&fixture(), &data);
    let inputs = dir.join("inputs");
    std::fs::create_dir_all(&inputs).unwrap();
    let signer = FileSigner::from_seed(&[42; 32]);
    let key_path = dir.join("server.key");
    std::fs::write(&key_path, signer.to_pem().as_bytes()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let config = lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir: data,
        input_root: inputs,
        input_root_label: "test inputs".to_owned(),
        signing_key: key_path,
        web_dist: None,
        behind_tls: false,
        audit_checkpoint_copy: None,
        two_admin_rule: false,
        approver_may_disposition: false,
        allowed_hosts: Vec::new(),
        sso: None,
        store: lp_server::config::StoreConfig::File,
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(analyzer_bin()),
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
    };
    (config, dir)
}

async fn call(
    app: &Router,
    method: Method,
    path: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>, axum::http::HeaderMap) {
    let mut b = Request::builder().method(method).uri(path);
    if let Some(c) = cookie {
        b = b.header(header::COOKIE, c);
    }
    let req = match body {
        Some(v) => b
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(serde_json::to_vec(&v).unwrap()))
            .unwrap(),
        None => b.body(Body::empty()).unwrap(),
    };
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, body, headers)
}

async fn login(app: &Router, user: &str) -> String {
    let (st, body, h) = call(
        app,
        Method::POST,
        "/api/v1/session",
        None,
        Some(json!({"username": user, "password": PW})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    h[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_owned()
}

/// A data folder written before the store seam opens unchanged: the state re-serialises to
/// the same bytes, the seal and the audit chain verify, every object reads back with its
/// hash, and the signed record downloads byte for byte.
#[tokio::test]
async fn a_data_folder_of_the_previous_server_opens_byte_for_byte() {
    let (config, _dir) = fixture_config("compat");
    let state_before = std::fs::read(fixture().join("state.json")).unwrap();
    let log_before = std::fs::read(fixture().join("audit.log")).unwrap();
    // The state file round-trips through the current types byte for byte.
    let parsed = lp_server::store::State::parse(&state_before, Path::new("state.json")).unwrap();
    assert_eq!(parsed.to_bytes().unwrap(), state_before);
    let clock = Arc::new(FixedClock(AtomicU64::new(1_797_500_000)));
    let state = lp_server::AppState::open(config.clone(), clock).unwrap();
    // Opening does not rewrite the state (no rule-set change, no torn tail).
    assert_eq!(
        std::fs::read(config.data_dir.join("state.json")).unwrap(),
        state_before
    );
    let app = lp_server::app(Arc::clone(&state));
    let admin = login(&app, "admin").await;
    let (st, body, _) = call(
        &app,
        Method::GET,
        "/api/v1/audit/status",
        Some(&admin),
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let status: Value = serde_json::from_slice(&body).unwrap();
    assert_eq!(status["intact"], true);
    // The log only grew (the login), its first part unchanged.
    let log_now = std::fs::read(config.data_dir.join("audit.log")).unwrap();
    assert!(log_now.starts_with(&log_before));
    // Objects: every analysis's result, record and approval statement read back intact.
    let st_json: Value = serde_json::from_slice(&state_before).unwrap();
    let analyses = st_json["analyses"].as_object().unwrap();
    assert_eq!(analyses.len(), 2);
    let alice = login(&app, "alice").await;
    let mut approved = 0;
    for (aid, a) in analyses {
        let pid = a["project_id"].as_str().unwrap();
        let (st, body, _) = call(
            &app,
            Method::GET,
            &format!("/api/v1/projects/{pid}/analyses/{aid}/result"),
            Some(&alice),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
        assert_eq!(
            lp_canon::sha256(&body).to_hex(),
            a["result_sha256"].as_str().unwrap()
        );
        if let Some(ap) = a["approval"].as_object() {
            approved += 1;
            let (st, body, _) = call(
                &app,
                Method::GET,
                &format!("/api/v1/projects/{pid}/analyses/{aid}/record"),
                Some(&alice),
                None,
            )
            .await;
            assert_eq!(st, StatusCode::OK);
            assert_eq!(
                lp_canon::sha256(&body).to_hex(),
                ap["record_sha256"].as_str().unwrap()
            );
            let (checks, _) =
                lp_evidence::verify_record(&body, &FileSigner::from_seed(&[42; 32]).public_key());
            assert!(checks.passed(), "{}", checks.render_text());
        }
    }
    assert_eq!(approved, 1);
}
