//! Store tests (ADR-0044): a data folder written by lp-server before the store seam
//! (`tests/fixtures/data-file-v0.1`, produced by the M8/v1 code with the API test harness:
//! SYNTHETIC `press` project, six offline accounts, one approved and one submitted analysis)
//! still opens byte for byte with the file store, its objects read through `lp-cas`, and its
//! audit chain verifies.
//!
//! The fixture was signed with the throwaway test key `FileSigner::from_seed(&[42; 32])`,
//! regenerated here; no key is committed.
//!
//! With `LP_TEST_PG_URL` (a superuser connection string to a throwaway cluster; `just
//! test-pg`) the PostgreSQL tests run too, each in a fresh database: the fixture imported into
//! PostgreSQL and the same actions on both stores give byte-identical state, audit log,
//! records and objects; the audit table refuses UPDATE, DELETE and TRUNCATE (role privileges
//! and trigger); a state row or audit row changed outside the server refuses the start; two
//! server processes on one database serialise their changes; an unreachable or locked
//! database answers `503 store.unavailable`. Without it they return at once (CI has no
//! database). The fixture's results carry `logicproof.trace/1` graphs: they are still served
//! from both stores (ADR-0045 follow-up, ADR-0047).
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

/// The inputs the fixture's analyses ran on (as the API test harness writes them): the
/// SYNTHETIC `press` project before and after the AND → OR edit, its register and hints.
fn press_inputs(root: &Path) {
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
}

/// A config over a copy of the fixture data folder in `CARGO_TARGET_TMPDIR`.
fn fixture_config(name: &str) -> (lp_server::Config, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-store-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    copy_dir(&fixture(), &data);
    let inputs = dir.join("inputs");
    press_inputs(&inputs);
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
        clear_drafts_on_sign_out: false,
        rate_limit: lp_server::limit::RateLimitConfig::default(),
        analysis: lp_server::config::AnalysisConfig::default(),
        allowed_hosts: Vec::new(),
        sso: None,
        store: lp_server::config::StoreConfig::file(),
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(analyzer_bin()),
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
    };
    (config, dir)
}

struct Who {
    cookie: String,
    csrf: String,
}

async fn call(
    app: &Router,
    method: Method,
    path: &str,
    who: Option<&Who>,
    body: Option<Value>,
) -> (StatusCode, Vec<u8>, axum::http::HeaderMap) {
    let mutating = method != Method::GET;
    let mut b = Request::builder().method(method).uri(path);
    if let Some(w) = who {
        b = b.header(header::COOKIE, &w.cookie);
        if mutating {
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
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes().to_vec();
    (status, body, headers)
}

async fn json_ok(
    app: &Router,
    method: Method,
    path: &str,
    who: &Who,
    body: Option<Value>,
) -> Value {
    let (st, b, _) = call(app, method, path, Some(who), body).await;
    assert!(
        st.is_success(),
        "{path}: {st} {}",
        String::from_utf8_lossy(&b)
    );
    serde_json::from_slice(&b).unwrap_or(Value::Null)
}

async fn login(app: &Router, user: &str) -> Who {
    let (st, body, h) = call(
        app,
        Method::POST,
        "/api/v1/session",
        None,
        Some(json!({"username": user, "password": PW})),
    )
    .await;
    assert_eq!(st, StatusCode::OK, "{}", String::from_utf8_lossy(&body));
    let v: Value = serde_json::from_slice(&body).unwrap();
    Who {
        cookie: h[header::SET_COOKIE]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned(),
        csrf: v["csrf_token"].as_str().unwrap().to_owned(),
    }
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
    // The log only grew (the login), its first part unchanged; the file store owes no
    // `store-*` entry (ADR-0047: it has no migrations).
    let log_now = std::fs::read(config.data_dir.join("audit.log")).unwrap();
    assert!(log_now.starts_with(&log_before));
    assert!(
        lp_evidence::audit::verify_chain(&log_now)
            .unwrap()
            .iter()
            .all(|e| !e.input.action.starts_with("store-"))
    );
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

/// ADR-0045 follow-up: results stored with `logicproof.trace/1` (the fixture predates
/// `trace/2`) still show their traces: every function of every stored trace is served as
/// stored, with the stored schema and bindings, no display cap; an unknown function is
/// `404 trace.function-not-found`.
async fn stored_v1_traces_are_served(app: &Router) {
    let st: Value =
        serde_json::from_slice(&std::fs::read(fixture().join("state.json")).unwrap()).unwrap();
    let alice = login(app, "alice").await;
    let mut served = 0;
    for (aid, a) in st["analyses"].as_object().unwrap() {
        let pid = a["project_id"].as_str().unwrap();
        let key = a["result_sha256"].as_str().unwrap();
        let (st, body, _) = call(
            app,
            Method::GET,
            &format!("/api/v1/projects/{pid}/analyses/{aid}/result"),
            Some(&alice),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(lp_canon::sha256(&body).to_hex(), key);
        let result: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(result["trace"]["schema"], "logicproof.trace/1", "{aid}");
        let functions = result["trace"]["functions"].as_array().unwrap();
        assert!(!functions.is_empty());
        for f in functions {
            let sf = f["id"].as_str().unwrap();
            let t = json_ok(
                app,
                Method::GET,
                &format!("/api/v1/projects/{pid}/analyses/{aid}/trace/{sf}"),
                &alice,
                None,
            )
            .await;
            assert_eq!(t["schema"], "logicproof.trace/1");
            assert_eq!(t["analysis_id"], aid.as_str());
            assert_eq!(t["result_sha256"], key);
            assert_eq!(t["impact_hash"], result["impact_hash"]);
            assert_eq!(t["trace_hash"], result["trace_hash"]);
            assert_eq!(t["analysis_version"], result["trace"]["analysis_version"]);
            assert_eq!(&t["function"], f, "{aid} {sf}");
            assert!(t.get("truncated").is_none());
            served += 1;
        }
        let (st, body, _) = call(
            app,
            Method::GET,
            &format!("/api/v1/projects/{pid}/analyses/{aid}/trace/SF-99"),
            Some(&alice),
            None,
        )
        .await;
        assert_eq!(st, StatusCode::NOT_FOUND);
        let p: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(p["code"], "trace.function-not-found");
    }
    // Two analyses with the press project's functions.
    assert!(served >= 4, "{served}");
}

#[tokio::test]
async fn stored_v1_traces_are_still_served_from_the_file_store() {
    let (config, _dir) = fixture_config("trace-v1");
    let state = lp_server::AppState::open(config, clock()).unwrap();
    stored_v1_traces_are_served(&lp_server::app(state)).await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stored_v1_traces_are_still_served_from_postgres() {
    if pg_url().is_none() {
        return;
    }
    let (config, _dir) = pg_fixture("trace-v1-pg");
    let state = lp_server::AppState::open(config, clock()).unwrap();
    stored_v1_traces_are_served(&lp_server::app(state)).await;
}

// ---------------------------------------------------------------- PostgreSQL (LP_TEST_PG_URL)

const REASON: &str = "Reviewed the path to SF-03 and the suggested re-test VT-03.";
const SENTENCE: &str = "Checked against the evidence path during the review.";
/// The advisory lock of a critical section (`backend/postgres.rs`, `STATE_LOCK`).
const STATE_LOCK: i64 = 0x4C50_5354_4154_4501;

fn pg_url() -> Option<String> {
    std::env::var("LP_TEST_PG_URL")
        .ok()
        .filter(|u| !u.is_empty())
}

fn clock() -> Arc<FixedClock> {
    Arc::new(FixedClock(AtomicU64::new(1_797_500_000)))
}

/// The fixture on PostgreSQL: a fresh database, the fixture data folder imported with
/// `store-import`, objects and checkpoint copied into a new data folder `pgdata`.
fn pg_fixture(name: &str) -> (lp_server::Config, PathBuf) {
    let url = pg_url().unwrap();
    let (mut config, dir) = fixture_config(name);
    let src = dir.join("data");
    let pg =
        lp_server::testing::test_store(&url, &format!("lp-store-{name}"), &dir.join("pg")).unwrap();
    config.store = lp_server::config::StoreConfig::Postgres(pg);
    config.data_dir = dir.join("pgdata");
    let r = lp_server::import_file_store(&config, &src, clock().as_ref()).unwrap();
    assert_eq!(r.objects_copied, 3);
    // ADR-0047: `store-import` and one `store-migration` per migration follow the copy
    // (migration 2 since ADR-0051).
    assert_eq!(r.audit_added, 3);
    assert_eq!(
        r.state_sha256,
        lp_canon::sha256(&std::fs::read(fixture().join("state.json")).unwrap()).to_hex()
    );
    (config, dir)
}

fn pg_of(config: &lp_server::Config) -> &lp_server::config::PgConfig {
    match &config.store {
        lp_server::config::StoreConfig::Postgres(pg) => pg,
        lp_server::config::StoreConfig::File(_) => panic!("postgres expected"),
    }
}

async fn connect(file: &Path) -> sqlx::PgConnection {
    use sqlx::Connection as _;
    let url = std::fs::read_to_string(file).unwrap();
    sqlx::PgConnection::connect(url.trim()).await.unwrap()
}

/// The analysis of the fixture that waits for its approval.
fn in_review() -> (String, String) {
    let st: Value =
        serde_json::from_slice(&std::fs::read(fixture().join("state.json")).unwrap()).unwrap();
    let (aid, a) = st["analyses"]
        .as_object()
        .unwrap()
        .iter()
        .find(|(_, a)| a["status"] == "in-review")
        .unwrap();
    (a["project_id"].as_str().unwrap().to_owned(), aid.clone())
}

/// The same review work on a server: try to approve the fixture's waiting analysis, run a new
/// one through the analyzer, disposition its findings, comment, submit, approve it, create a
/// project, export the audit log. Returns every document downloaded on the way.
async fn same_work(app: &Router) -> Vec<(String, Vec<u8>)> {
    let (admin, alice, bob) = (
        login(app, "admin").await,
        login(app, "alice").await,
        login(app, "bob").await,
    );
    let (pid, aid) = in_review();
    let base = format!("/api/v1/projects/{pid}/analyses");
    // The fixture's waiting analysis was made by an earlier analysis version: its approval
    // re-run must answer the same on both stores. That is a success while the version is the
    // same, and `409 inputs.changed` once `ANALYSIS_VERSION` moved on (the record hash binds
    // the version; ADR-0054 upgrade note). Anything else is a failure.
    let (st, fixture_approval, _) = call(
        app,
        Method::POST,
        &format!("{base}/{aid}/decisions"),
        Some(&bob),
        Some(json!({"action": "approve", "reason": REASON, "password": PW, "statement_confirmed": true})),
    )
    .await;
    let refused_as_changed = st == StatusCode::CONFLICT
        && serde_json::from_slice::<Value>(&fixture_approval).unwrap()["code"] == "inputs.changed";
    assert!(
        st.is_success() || refused_as_changed,
        "fixture approval: {st} {}",
        String::from_utf8_lossy(&fixture_approval)
    );
    let job = json_ok(
        app,
        Method::POST,
        &base,
        &alice,
        Some(
            json!({"title": "Second edit", "old_path": "press/old", "new_path": "press/new",
            "register_path": "press/register.json", "hints_path": "press/hints.json"}),
        ),
    )
    .await;
    let jid = job["id"].as_str().unwrap().to_owned();
    let mut new = String::new();
    for _ in 0..12_000 {
        let j = json_ok(
            app,
            Method::GET,
            &format!("/api/v1/projects/{pid}/jobs/{jid}"),
            &alice,
            None,
        )
        .await;
        if j["state"] == "done" {
            new = j["analysis_id"].as_str().unwrap().to_owned();
            break;
        }
        assert!(j["state"] == "queued" || j["state"] == "running", "{j}");
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    assert!(!new.is_empty(), "the job did not finish");
    let d = json_ok(app, Method::GET, &format!("{base}/{new}"), &alice, None).await;
    let findings = d["findings"].as_array().unwrap().clone();
    for f in &findings {
        let kind = if f["allowed"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "confirmed")
        {
            "confirmed"
        } else {
            "not-relevant"
        };
        json_ok(
            app,
            Method::PUT,
            &format!(
                "{base}/{new}/findings/{}/disposition",
                f["id"].as_str().unwrap()
            ),
            &alice,
            Some(json!({"kind": kind, "justification": SENTENCE})),
        )
        .await;
    }
    json_ok(
        app,
        Method::POST,
        &format!(
            "{base}/{new}/findings/{}/comments",
            findings[0]["id"].as_str().unwrap()
        ),
        &alice,
        Some(json!({"text": "Re-test planned with the machine stopped."})),
    )
    .await;
    json_ok(
        app,
        Method::POST,
        &format!("{base}/{new}/decisions"),
        &alice,
        Some(json!({"action": "submit"})),
    )
    .await;
    // The analysis made in this run is approved by the second person (four-eyes).
    json_ok(
        app,
        Method::POST,
        &format!("{base}/{new}/decisions"),
        &bob,
        Some(json!({"action": "approve", "reason": REASON, "password": PW, "statement_confirmed": true})),
    )
    .await;
    json_ok(
        app,
        Method::POST,
        "/api/v1/projects",
        &admin,
        Some(json!({"name": "Second line"})),
    )
    .await;
    let mut out = Vec::new();
    for (what, path) in [
        ("record", format!("{base}/{new}/record")),
        ("approval", format!("{base}/{new}/approval")),
        ("result", format!("{base}/{new}/result")),
        ("detail-fixture", format!("{base}/{aid}")),
        ("detail-new", format!("{base}/{new}")),
        ("dashboard", "/api/v1/dashboard".to_owned()),
        ("export", "/api/v1/audit/export".to_owned()),
    ] {
        let who = if what == "export" { &admin } else { &alice };
        let (st, body, _) = call(app, Method::GET, &path, Some(who), None).await;
        assert_eq!(
            st,
            StatusCode::OK,
            "{what}: {}",
            String::from_utf8_lossy(&body)
        );
        out.push((what.to_owned(), body));
    }
    out.push(("approve-fixture".to_owned(), fixture_approval));
    out
}

fn object_keys(data: &Path) -> Vec<String> {
    let mut v: Vec<String> = lp_cas::Store::open(data)
        .unwrap()
        .list()
        .unwrap()
        .iter()
        .map(lp_canon::Sha256Digest::to_hex)
        .collect();
    v.sort();
    v
}

/// ADR-0044: identical results whichever store is used. The fixture is opened on the file
/// store and imported into PostgreSQL; the same actions on both give the same state bytes,
/// the same audit log (so the same entry hashes and checkpoints), the same signed records and
/// statements and the same objects; `verify-store` passes on both.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_same_actions_give_the_same_bytes_in_both_stores() {
    if pg_url().is_none() {
        return;
    }
    let (file_cfg, _d1) = fixture_config("same-file");
    let (pg_cfg, _d2) = pg_fixture("same-pg");
    // The import appended `store-import` and `store-migration` after the copied lines
    // (ADR-0047); up to there both logs are the same bytes. The same two entries are
    // replayed onto the file store, so everything after them can be compared byte for byte.
    let fixture_log = std::fs::read(fixture().join("audit.log")).unwrap();
    let p = lp_server::AppState::open(pg_cfg.clone(), clock()).unwrap();
    let pg_log = p.audit_log_bytes().unwrap();
    drop(p);
    assert!(pg_log.starts_with(&fixture_log));
    let added = &pg_log[fixture_log.len()..];
    assert_eq!(
        lp_server::testing::replay_audit_lines(&file_cfg, clock().as_ref(), added).unwrap(),
        3
    );
    let f = lp_server::AppState::open(file_cfg.clone(), clock()).unwrap();
    let p = lp_server::AppState::open(pg_cfg.clone(), clock()).unwrap();
    assert_eq!((f.store_kind(), p.store_kind()), ("file", "postgres"));
    assert_eq!(f.state_bytes().unwrap(), p.state_bytes().unwrap());
    assert_eq!(f.audit_log_bytes().unwrap(), p.audit_log_bytes().unwrap());
    assert_eq!(f.audit_log_bytes().unwrap(), pg_log);
    let from_file = same_work(&lp_server::app(Arc::clone(&f))).await;
    let from_pg = same_work(&lp_server::app(Arc::clone(&p))).await;
    for ((what, a), (_, b)) in from_file.iter().zip(&from_pg) {
        assert!(a == b, "{what} differs between the stores");
    }
    let state = f.state_bytes().unwrap();
    assert_eq!(state, p.state_bytes().unwrap());
    assert_eq!(
        state,
        std::fs::read(file_cfg.data_dir.join("state.json")).unwrap()
    );
    let log = f.audit_log_bytes().unwrap();
    assert_eq!(log, p.audit_log_bytes().unwrap());
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    assert!(entries.len() > 30, "{}", entries.len());
    assert_eq!(
        object_keys(&file_cfg.data_dir),
        object_keys(&pg_cfg.data_dir)
    );
    // New objects are compressed at rest in both; the record verifies.
    let (_, record) = &from_pg[0];
    let (checks, _) =
        lp_evidence::verify_record(record, &FileSigner::from_seed(&[42; 32]).public_key());
    assert!(checks.passed(), "{}", checks.render_text());
    drop((f, p));
    let rf = lp_server::verify_store(&file_cfg, clock().as_ref()).unwrap();
    let rp = lp_server::verify_store(&pg_cfg, clock().as_ref()).unwrap();
    assert!(
        rf.problems.is_empty() && rp.problems.is_empty(),
        "{rf:?} {rp:?}"
    );
    assert_eq!((rf.kind, rp.kind), ("file", "postgres"));
    assert_eq!(rf.head, rp.head);
    assert_eq!(rf.state_sha256, rp.state_sha256);
    assert_eq!(rf.objects_referenced, rp.objects_referenced);
}

/// The actions and object ids of the entries in `log` from `seq` on.
fn actions_from(log: &[u8], seq: u64) -> Vec<(String, String, String)> {
    lp_evidence::audit::verify_chain(log)
        .unwrap()
        .into_iter()
        .filter(|e| e.seq >= seq)
        .map(|e| (e.input.action, e.input.actor_id, e.input.object_id))
        .collect()
}

/// ADR-0047 (ADR-0044 F-6): `store-import` leaves an audit entry after the verbatim copy,
/// and every migration of the database a `store-migration` entry; the copy itself stays the
/// file store's bytes, a signed checkpoint covers the new entries, and later starts add
/// nothing. The entries' details hold no host path and no connection string.
#[tokio::test]
async fn the_import_and_the_migrations_are_audited() {
    if pg_url().is_none() {
        return;
    }
    let (cfg, dir) = pg_fixture("audited-import");
    // The checkpoint the import itself wrote (before any server start).
    let cp = std::fs::read(cfg.data_dir.join(lp_server::integrity::CHECKPOINT_FILE)).unwrap();
    let fixture_log = std::fs::read(fixture().join("audit.log")).unwrap();
    let n = lp_evidence::audit::verify_chain(&fixture_log)
        .unwrap()
        .len() as u64;
    for _ in 0..2 {
        let s = lp_server::AppState::open(cfg.clone(), clock()).unwrap();
        let log = s.audit_log_bytes().unwrap();
        drop(s);
        assert!(log.starts_with(&fixture_log));
        assert_eq!(
            actions_from(&log, n),
            vec![
                (
                    "store-import".to_owned(),
                    "lp-server.local-operator".to_owned(),
                    "postgres".to_owned()
                ),
                (
                    "store-migration".to_owned(),
                    "lp-server".to_owned(),
                    "postgres/1".to_owned()
                ),
                (
                    "store-migration".to_owned(),
                    "lp-server".to_owned(),
                    "postgres/2".to_owned()
                ),
            ]
        );
        let entries = lp_evidence::audit::verify_chain(&log).unwrap();
        let import = &entries[usize::try_from(n).unwrap()];
        let d = &import.input.details;
        assert_eq!(import.input.object_hash, lp_canon::sha256(&fixture_log));
        assert_eq!(
            d.get("entries"),
            Some(&lp_canon::Value::from(u32::try_from(n).unwrap()))
        );
        assert_eq!(
            d.get("source_head_hash"),
            Some(&lp_canon::Value::from(
                entries[usize::try_from(n).unwrap() - 1].entry_hash.to_hex()
            ))
        );
        let migration = &entries[usize::try_from(n).unwrap() + 1];
        let sql = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/backend/migrations/0001_init.sql"),
        )
        .unwrap();
        assert_eq!(migration.input.object_hash, lp_canon::sha256(&sql));
        assert_eq!(
            migration.input.details.get("name"),
            Some(&lp_canon::Value::from("init"))
        );
        let runtime = &entries[usize::try_from(n).unwrap() + 2];
        let sql = std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/backend/migrations/0002_runtime.sql"),
        )
        .unwrap();
        assert_eq!(runtime.input.object_hash, lp_canon::sha256(&sql));
        assert_eq!(
            runtime.input.details.get("name"),
            Some(&lp_canon::Value::from("runtime"))
        );
        let text = String::from_utf8_lossy(&log[fixture_log.len()..]).into_owned();
        assert!(
            !text.contains(&dir.to_string_lossy().into_owned()),
            "{text}"
        );
        assert!(!text.contains("postgres://"), "{text}");
    }
    // The checkpoint written by the import covers the new entries: the whole log passes, the
    // log without its last entry (the migration) is refused as cut.
    let s = lp_server::AppState::open(cfg.clone(), clock()).unwrap();
    let log = s.audit_log_bytes().unwrap();
    drop(s);
    let key = FileSigner::from_seed(&[42; 32]).public_key();
    let v = lp_evidence::audit::verify_log(&log, Some((&cp, &key)));
    assert!(v.passed(), "{}", v.render_text());
    let cut = log[..log.len() - 1]
        .iter()
        .rposition(|b| *b == b'\n')
        .map(|i| &log[..=i])
        .unwrap();
    assert!(!lp_evidence::audit::verify_log(cut, Some((&cp, &key))).passed());
    assert!(
        lp_server::verify_store(&cfg, clock().as_ref())
            .unwrap()
            .problems
            .is_empty()
    );
}

/// ADR-0047: a fresh PostgreSQL store records its migrations right after the genesis entry,
/// whether the server or an offline command (`user-add`) opens it first; a second start adds
/// nothing. The file store owes no such entry (its layout has no migrations).
#[tokio::test]
async fn a_fresh_database_records_its_migrations_once() {
    if pg_url().is_none() {
        return;
    }
    for first in ["server", "user-add"] {
        let name = format!("fresh-{first}");
        let (mut cfg, dir) = fixture_config(&name);
        cfg.store = lp_server::config::StoreConfig::Postgres(
            lp_server::testing::test_store(
                &pg_url().unwrap(),
                &format!("lp-store-{name}"),
                &dir.join("pg"),
            )
            .unwrap(),
        );
        cfg.data_dir = dir.join("fresh");
        if first == "user-add" {
            lp_server::add_user(&cfg, clock().as_ref(), "otto", "Otto Admin", PW, true).unwrap();
        }
        for _ in 0..2 {
            let s = lp_server::AppState::open(cfg.clone(), clock()).unwrap();
            let log = s.audit_log_bytes().unwrap();
            drop(s);
            let mut want = vec![
                ("genesis".to_owned(), "lp-server".to_owned()),
                ("store-migration".to_owned(), "lp-server".to_owned()),
                ("store-migration".to_owned(), "lp-server".to_owned()),
            ];
            if first == "user-add" {
                want.push((
                    "user-create".to_owned(),
                    "lp-server.local-operator".to_owned(),
                ));
            }
            let got: Vec<(String, String)> = actions_from(&log, 0)
                .into_iter()
                .map(|(a, b, _)| (a, b))
                .collect();
            assert_eq!(got, want, "{first}");
        }
    }
}

/// ADR-0010 decision 3 at the database level: the server's role may only read and append;
/// even the owner (here a superuser) is refused by the trigger. Nothing changed afterwards.
#[tokio::test]
async fn the_audit_table_refuses_update_delete_and_truncate() {
    if pg_url().is_none() {
        return;
    }
    let (cfg, _dir) = pg_fixture("append-only");
    let pg = pg_of(&cfg);
    let before = lp_server::verify_store(&cfg, clock().as_ref()).unwrap();
    let mut app = connect(pg.url_file.as_deref().unwrap()).await;
    let mut owner = connect(pg.migration_url_file.as_deref().unwrap()).await;
    for sql in [
        "UPDATE lp_audit_log SET ts = ts WHERE seq = 1",
        "DELETE FROM lp_audit_log WHERE seq = (SELECT max(seq) FROM lp_audit_log)",
        "TRUNCATE lp_audit_log",
    ] {
        let e = sqlx::query(sql).execute(&mut app).await.unwrap_err();
        let d = e.as_database_error().unwrap();
        assert_eq!(d.code().as_deref(), Some("42501"), "{sql}: {d}");
        assert!(d.message().contains("permission denied"), "{sql}: {d}");
        let e = sqlx::query(sql).execute(&mut owner).await.unwrap_err();
        let d = e.as_database_error().unwrap();
        assert!(d.message().contains("append-only"), "{sql}: {d}");
    }
    // The server's role can still read and append (what the server needs), not more.
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM lp_audit_log")
        .fetch_one(&mut app)
        .await
        .unwrap();
    assert_eq!(u64::try_from(n).unwrap(), before.audit_entries);
    let after = lp_server::verify_store(&cfg, clock().as_ref()).unwrap();
    assert_eq!(before, after);
}

/// M8 review F-07 on PostgreSQL: a state row changed outside the server, an audit row
/// removed or changed by someone who disabled the trigger, or an emptied audit table refuse
/// the start; the audited `reseal` accepts a checked state.
#[tokio::test]
async fn changes_outside_the_server_refuse_the_start() {
    if pg_url().is_none() {
        return;
    }
    let (cfg, _dir) = pg_fixture("tamper");
    let open = |c: &lp_server::Config| lp_server::AppState::open(c.clone(), clock()).map(|_| ());
    open(&cfg).unwrap();
    // (a) An extra admin flag in a user row.
    lp_server::testing::tamper_state(&cfg, |st| {
        for u in st["users"].as_object_mut().unwrap().values_mut() {
            if u["username"] == "vera" {
                u["admin"] = json!(true);
            }
        }
    })
    .unwrap();
    let e = open(&cfg).unwrap_err();
    assert!(e.contains("changed outside the server"), "{e}");
    assert!(lp_server::add_user(&cfg, clock().as_ref(), "otto", "Otto", PW, false).is_err());
    // Checked by the operator: the audited reseal accepts it.
    lp_server::reseal(&cfg, clock().as_ref()).unwrap();
    open(&cfg).unwrap();
    let s = lp_server::AppState::open(cfg.clone(), clock()).unwrap();
    let log = s.audit_log_bytes().unwrap();
    drop(s);
    let last = lp_evidence::audit::verify_chain(&log)
        .unwrap()
        .pop()
        .unwrap();
    assert_eq!(last.input.action, "restore");
    let pg = pg_of(&cfg);
    let mut owner = connect(pg.migration_url_file.as_deref().unwrap()).await;
    // (b) The last entry removed with the trigger switched off: the signed checkpoint and
    // the seal no longer match.
    sqlx::raw_sql(
        "ALTER TABLE lp_audit_log DISABLE TRIGGER ALL; \
         DELETE FROM lp_audit_log WHERE seq = (SELECT max(seq) FROM lp_audit_log); \
         ALTER TABLE lp_audit_log ENABLE TRIGGER ALL",
    )
    .execute(&mut owner)
    .await
    .unwrap();
    let e = open(&cfg).unwrap_err();
    assert!(
        e.contains("lp_audit_log") && e.contains("checkpoint"),
        "{e}"
    );
    // (c) An entry rewritten: the chain names the first broken entry.
    sqlx::raw_sql(
        "ALTER TABLE lp_audit_log DISABLE TRIGGER ALL; \
         UPDATE lp_audit_log SET line = replace(line, 'offline', 'onlin_') WHERE seq = 2; \
         ALTER TABLE lp_audit_log ENABLE TRIGGER ALL",
    )
    .execute(&mut owner)
    .await
    .unwrap();
    let e = open(&cfg).unwrap_err();
    assert!(e.contains("first broken entry: line 3 (seq 2)"), "{e}");
    // (d) The whole trail gone: never a new genesis.
    sqlx::raw_sql(
        "ALTER TABLE lp_audit_log DISABLE TRIGGER ALL; TRUNCATE lp_audit_log; \
         ALTER TABLE lp_audit_log ENABLE TRIGGER ALL",
    )
    .execute(&mut owner)
    .await
    .unwrap();
    let e = open(&cfg).unwrap_err();
    assert!(e.contains("empty although"), "{e}");
    let n: i64 = sqlx::query_scalar("SELECT count(*) FROM lp_audit_log")
        .fetch_one(&mut owner)
        .await
        .unwrap();
    assert_eq!(n, 0);
}

/// Several server processes on one database (ADR-0044): their changes are serialised by the
/// advisory lock, each sees the other's (re-read on a new generation), ids stay unique and
/// the audit chain stays linear.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_server_processes_share_one_database() {
    if pg_url().is_none() {
        return;
    }
    // ADR-0051: each process has its own data folder (job folder, cache, checkpoint) and the
    // object store is shared (`store.cas_dir`); a second process on the same data folder is
    // refused.
    let (mut cfg, dir) = pg_fixture("two");
    if let lp_server::config::StoreConfig::Postgres(pg) = &mut cfg.store {
        pg.cas_dir = Some(cfg.data_dir.clone());
    }
    let a = lp_server::AppState::open(cfg.clone(), clock()).unwrap();
    let e = lp_server::AppState::open(cfg.clone(), clock()).unwrap_err();
    assert!(e.contains("another lp-server process"), "{e}");
    let mut cfg_b = cfg.clone();
    cfg_b.data_dir = dir.join("pgdata-b");
    let b = lp_server::AppState::open(cfg_b.clone(), clock()).unwrap();
    let (app_a, app_b) = (
        lp_server::app(Arc::clone(&a)),
        lp_server::app(Arc::clone(&b)),
    );
    let (admin_a, admin_b) = (login(&app_a, "admin").await, login(&app_b, "admin").await);
    let admin_a = Arc::new(admin_a);
    let admin_b = Arc::new(admin_b);
    let mut tasks = Vec::new();
    for i in 0..10 {
        for (app, who, side) in [
            (app_a.clone(), Arc::clone(&admin_a), "A"),
            (app_b.clone(), Arc::clone(&admin_b), "B"),
        ] {
            tasks.push(tokio::spawn(async move {
                let (st, body, _) = call(
                    &app,
                    Method::POST,
                    "/api/v1/projects",
                    Some(&who),
                    Some(json!({ "name": format!("Line {side}{i}") })),
                )
                .await;
                assert_eq!(
                    st,
                    StatusCode::CREATED,
                    "{}",
                    String::from_utf8_lossy(&body)
                );
                serde_json::from_slice::<Value>(&body).unwrap()["id"]
                    .as_str()
                    .unwrap()
                    .to_owned()
            }));
        }
    }
    let mut ids = Vec::new();
    for t in tasks {
        ids.push(t.await.unwrap());
    }
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 20, "{ids:?}");
    assert_eq!(a.state_bytes().unwrap(), b.state_bytes().unwrap());
    let log = a.audit_log_bytes().unwrap();
    assert_eq!(log, b.audit_log_bytes().unwrap());
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    assert_eq!(
        entries
            .iter()
            .filter(|e| e.input.action == "project-create")
            .count(),
        21
    );
    let listed = json_ok(&app_b, Method::GET, "/api/v1/projects", &admin_b, None).await;
    assert_eq!(listed.as_array().unwrap().len(), 21);
    drop((a, b));
    assert!(
        lp_server::verify_store(&cfg, clock().as_ref())
            .unwrap()
            .problems
            .is_empty()
    );
}

/// A database that another server process holds longer than `lock_timeout_secs`, or that
/// cannot be reached, answers `503 store.unavailable` (no connection details); the server
/// recovers by itself once the database is back.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_busy_or_unreachable_database_answers_503_and_recovers() {
    if pg_url().is_none() {
        return;
    }
    let (mut cfg, _dir) = pg_fixture("down");
    if let lp_server::config::StoreConfig::Postgres(pg) = &mut cfg.store {
        pg.lock_timeout_secs = 1;
    }
    let s = lp_server::AppState::open(cfg.clone(), clock()).unwrap();
    let app = lp_server::app(Arc::clone(&s));
    let admin = login(&app, "admin").await;
    let pg = pg_of(&cfg).clone();
    let mut owner = connect(pg.migration_url_file.as_deref().unwrap()).await;
    let get = |app: Router, who: Arc<Who>| async move {
        call(&app, Method::GET, "/api/v1/projects", Some(&who), None).await
    };
    let admin = Arc::new(admin);
    let unavailable = |r: &(StatusCode, Vec<u8>, axum::http::HeaderMap)| {
        let text = String::from_utf8_lossy(&r.1).into_owned();
        assert!(
            !text.contains("postgres") && !text.contains("127.0.0.1"),
            "{text}"
        );
        r.0 == StatusCode::SERVICE_UNAVAILABLE && text.contains("store.unavailable")
    };
    // Busy: another process holds the critical section.
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(STATE_LOCK)
        .execute(&mut owner)
        .await
        .unwrap();
    let r = get(app.clone(), Arc::clone(&admin)).await;
    assert!(unavailable(&r), "{:?}", r.0);
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(STATE_LOCK)
        .execute(&mut owner)
        .await
        .unwrap();
    assert_eq!(get(app.clone(), Arc::clone(&admin)).await.0, StatusCode::OK);
    // Unreachable: the server's connection ended and new ones refused.
    let db: String = sqlx::query_scalar("SELECT current_database()")
        .fetch_one(&mut owner)
        .await
        .unwrap();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "ALTER DATABASE \"{db}\" CONNECTION LIMIT 0"
    )))
    .execute(&mut owner)
    .await
    .unwrap();
    sqlx::query(
        "SELECT pg_terminate_backend(pid) FROM pg_stat_activity \
         WHERE datname = current_database() AND usename = 'lp_test_app'",
    )
    .execute(&mut owner)
    .await
    .unwrap();
    for _ in 0..2 {
        let r = get(app.clone(), Arc::clone(&admin)).await;
        assert!(unavailable(&r), "{:?}", r.0);
    }
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "ALTER DATABASE \"{db}\" CONNECTION LIMIT -1"
    )))
    .execute(&mut owner)
    .await
    .unwrap();
    // Back: the session (in memory) is still valid, the state re-read.
    assert_eq!(get(app.clone(), Arc::clone(&admin)).await.0, StatusCode::OK);
    let (st, _, _) = call(
        &app,
        Method::POST,
        "/api/v1/projects",
        Some(&admin),
        Some(json!({"name": "After the outage"})),
    )
    .await;
    assert_eq!(st, StatusCode::CREATED);
    drop(s);
    assert!(
        lp_server::verify_store(&cfg, clock().as_ref())
            .unwrap()
            .problems
            .is_empty()
    );
}
