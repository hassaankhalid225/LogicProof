//! API tests of releases (ADR-0040, PRD J5/J6, FR-061..FR-069) on SYNTHETIC fixtures: the
//! lp-safety `press` project copied into a temp folder with one logic edit (`press/new`) and
//! the edit reverted (`press/new2`, a copy of the old version). Keys are throwaway keys in the
//! cargo temp folder.
//!
//! Covered: a release refused with the list of missing items (no recorded tests); recorded
//! tests (role, completeness, audit); the release and its pack (download verifies offline with
//! `lp_evidence::pack::verify_pack`, byte-identical when downloaded twice, EP-03 of the second
//! release names the first); serial assignment with a reason required to move a serial
//! (FR-064) and the serial timeline (J6); deletion refused within and after retention
//! (FR-066); archive by an administrator only, with a reason; RBAC denials; audit entries for
//! every state change; the pack is built outside the state lock (a concurrent request is
//! served while it is built; a relevant change meanwhile gives `409 release.changed`, other
//! activity a rebuild).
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
const REASON: &str = "Reviewed the path to SF-03 and the suggested re-test VT-03.";
/// 2026-12-16T09:30:00Z.
const START: u64 = 1_797_413_400;

struct FixedClock(AtomicU64);

impl lp_server::Clock for FixedClock {
    fn now(&self) -> u64 {
        self.0.load(Ordering::SeqCst)
    }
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
    state: Arc<lp_server::AppState>,
    clock: Arc<FixedClock>,
    key: lp_evidence::PublicKey,
    data: PathBuf,
}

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

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

/// A fresh server; users admin, alice (author), bob (safety approver), rita (safety
/// reviewer), max (release manager), vera (viewer).
fn harness(name: &str) -> H {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-release-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let root = dir.join("inputs");
    let press = repo().join("crates/lp-safety/tests/projects/press");
    copy_dir(&press, &root.join("press/old"));
    copy_dir(&press, &root.join("press/new"));
    copy_dir(&press, &root.join("press/new2"));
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
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let data_dir = dir.join("data");
    let config = lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir: data_dir.clone(),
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
        sso: None,
        store: lp_server::testing::store_for_test(&dir),
        allowed_hosts: Vec::new(),
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(analyzer_bin()),
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
    };
    let clock = Arc::new(FixedClock(AtomicU64::new(START)));
    for (u, admin) in [
        ("admin", true),
        ("alice", false),
        ("bob", false),
        ("rita", false),
        ("max", false),
        ("vera", false),
    ] {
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
    let state = lp_server::AppState::open(config, Arc::clone(&clock) as _).unwrap();
    H {
        app: lp_server::app(Arc::clone(&state)),
        state,
        clock,
        key: signer.public_key(),
        data: data_dir,
    }
}

impl H {
    async fn call(
        &self,
        method: Method,
        path: &str,
        who: Option<&Who>,
        body: Option<Value>,
    ) -> Res {
        let mut b = Request::builder().method(method).uri(path);
        if let Some(w) = who {
            b = b
                .header(header::COOKIE, &w.cookie)
                .header("x-csrf-token", &w.csrf);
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
                Some(json!({"username": user, "password": PW})),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text());
        let set = r.headers[header::SET_COOKIE].to_str().unwrap().to_owned();
        Who {
            cookie: set.split(';').next().unwrap().to_owned(),
            csrf: r.json()["csrf_token"].as_str().unwrap().to_owned(),
        }
    }

    async fn post(&self, path: &str, who: &Who, body: Value) -> Res {
        self.call(Method::POST, path, Some(who), Some(body)).await
    }

    async fn put(&self, path: &str, who: &Who, body: Value) -> Res {
        self.call(Method::PUT, path, Some(who), Some(body)).await
    }

    async fn get(&self, path: &str, who: &Who) -> Res {
        self.call(Method::GET, path, Some(who), None).await
    }

    async fn setup_project(&self) -> String {
        let admin = self.login("admin").await;
        let r = self
            .post("/api/v1/projects", &admin, json!({"name": "Press line"}))
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
        let pid = r.json()["id"].as_str().unwrap().to_owned();
        for (u, roles) in [
            ("alice", json!(["author"])),
            ("bob", json!(["safety-approver"])),
            ("rita", json!(["safety-reviewer"])),
            ("max", json!(["release-manager"])),
            ("vera", json!(["viewer"])),
        ] {
            let r = self
                .put(
                    &format!("/api/v1/projects/{pid}/members/{u}"),
                    &admin,
                    json!({ "roles": roles }),
                )
                .await;
            assert_eq!(r.status, StatusCode::NO_CONTENT, "{u}");
        }
        pid
    }

    /// Runs, disposes, submits and approves an analysis from `old` to `new`; its id.
    async fn approved(&self, pid: &str, old: &str, new: &str) -> String {
        let alice = self.login("alice").await;
        let bob = self.login("bob").await;
        let r = self
            .post(
                &format!("/api/v1/projects/{pid}/analyses"),
                &alice,
                json!({
                    "title": format!("Logic edit {new}"),
                    "old_path": old,
                    "new_path": new,
                    "register_path": "press/register.json",
                    "hints_path": "press/hints.json"
                }),
            )
            .await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text());
        let jid = r.json()["id"].as_str().unwrap().to_owned();
        let mut aid = String::new();
        for _ in 0..12_000 {
            let j = self
                .get(&format!("/api/v1/projects/{pid}/jobs/{jid}"), &alice)
                .await
                .json();
            if j["state"] == "done" {
                aid = j["analysis_id"].as_str().unwrap().to_owned();
                break;
            }
            assert!(j["state"] == "queued" || j["state"] == "running", "{j}");
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert!(!aid.is_empty(), "job did not finish");
        let base = format!("/api/v1/projects/{pid}/analyses/{aid}");
        let d = self.get(&base, &alice).await.json();
        for f in d["findings"].as_array().unwrap() {
            let allowed = f["allowed"].as_array().unwrap();
            let kind = if allowed.iter().any(|k| k == "confirmed") {
                "confirmed"
            } else {
                "not-relevant"
            };
            let r = self
                .put(
                    &format!("{base}/findings/{}/disposition", f["id"].as_str().unwrap()),
                    &alice,
                    json!({"kind": kind, "justification": "Checked against the evidence path during the review."}),
                )
                .await;
            assert_eq!(r.status, StatusCode::OK, "{}", r.text());
        }
        let r = self
            .post(
                &format!("{base}/decisions"),
                &alice,
                json!({"action": "submit"}),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text());
        let r = self
            .post(
                &format!("{base}/decisions"),
                &bob,
                json!({"action": "approve", "reason": REASON, "password": PW, "statement_confirmed": true}),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text());
        assert_eq!(r.json()["summary"]["status"], "approved");
        aid
    }

    /// Actions of the audit chain, verified offline.
    fn audit_actions(&self) -> Vec<String> {
        let log = self.state.audit_log_bytes().unwrap();
        lp_evidence::audit::verify_chain(&log)
            .unwrap()
            .iter()
            .map(|e| e.input.action.clone())
            .collect()
    }
}

/// Every suggested test of a candidate, entered as passed.
fn passed_tests(candidate: &Value) -> Value {
    let tests: Vec<Value> = candidate["suggested_tests"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| {
            json!({"test_id": t["id"], "outcome": "passed", "reference": "Test report TR-2026-118, page 4"})
        })
        .collect();
    json!({"acceptance_confirmed": true, "tests": tests})
}

fn release_body(label: &str, analyses: &[&str]) -> Value {
    json!({
        "label": label,
        "manufacturer": "Example Machines GmbH (SYNTHETIC)",
        "machine_type": "Press P-100",
        "language": "en",
        "export_method": "user-export",
        "engineering_tool": "TIA Portal V19 (as entered)",
        "signatures": [{"name": "F-collective signature", "value": "0x1A2B3C4D", "source": "safety printout, page 1 (SYNTHETIC)"}],
        "identification": [{"name": "SafetyMain", "kind": "block", "version": "1.0", "file": "safety/SafetyMain.s7dcl"}],
        "analyses": analyses,
    })
}

/// The pack as files (`<pack_id>/…` stripped).
fn unpack(tar: &[u8]) -> std::collections::BTreeMap<String, Vec<u8>> {
    lp_pack::tar::read_tar(tar).unwrap().1
}

#[tokio::test]
async fn release_pack_serials_and_retention() {
    let h = harness("main");
    let pid = h.setup_project().await;
    let (admin, max, rita, bob, vera, alice) = (
        h.login("admin").await,
        h.login("max").await,
        h.login("rita").await,
        h.login("bob").await,
        h.login("vera").await,
        h.login("alice").await,
    );
    let base = format!("/api/v1/projects/{pid}");
    let a1 = h.approved(&pid, "press/old", "press/new").await;

    // Candidates: the approved analysis with its suggested tests, none recorded.
    let v = h.get(&format!("{base}/releases"), &max).await;
    assert_eq!(v.status, StatusCode::OK, "{}", v.text());
    let v = v.json();
    assert_eq!(v["can_release"], true);
    assert_eq!(v["can_record_tests"], false);
    assert_eq!(v["default_retention_years"], 10);
    let cand = v["candidates"][0].clone();
    assert_eq!(cand["analysis_id"], a1.as_str());
    assert!(cand["tests"].is_null());
    assert!(
        !cand["suggested_tests"].as_array().unwrap().is_empty(),
        "{cand}"
    );

    // FR-062: refused with the list of missing items.
    let r = h
        .post(
            &format!("{base}/releases"),
            &max,
            release_body("2.3", &[&a1]),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "release.preconditions"),
        "{}",
        r.text()
    );
    let missing = r.json()["violations"].clone();
    assert!(
        missing
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m.as_str().unwrap().contains("no recorded tests")),
        "{missing}"
    );
    // Several items listed at once (label and export method too).
    let mut bad = release_body("", &[&a1]);
    bad["export_method"] = json!("email");
    let r = h.post(&format!("{base}/releases"), &max, bad).await;
    assert!(
        r.json()["violations"].as_array().unwrap().len() >= 3,
        "{}",
        r.text()
    );

    // Recorded tests: role, completeness.
    let tests_path = format!("{base}/analyses/{a1}/tests");
    let r = h.put(&tests_path, &alice, passed_tests(&cand)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text());
    let r = h.put(&tests_path, &max, passed_tests(&cand)).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text());
    let r = h
        .put(
            &tests_path,
            &rita,
            json!({"acceptance_confirmed": true, "tests": []}),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNPROCESSABLE_ENTITY, "tests.invalid"),
        "{}",
        r.text()
    );
    let r = h.put(&tests_path, &rita, passed_tests(&cand)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    assert_eq!(r.json()["recorded_by"]["display_name"], "rita Example");

    // Viewers and authors cannot release.
    for who in [&vera, &alice, &bob] {
        let r = h
            .post(
                &format!("{base}/releases"),
                who,
                release_body("2.3", &[&a1]),
            )
            .await;
        assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text());
    }
    // Retention below the minimum is refused.
    let mut short = release_body("2.3", &[&a1]);
    short["retention_years"] = json!(3);
    let r = h.post(&format!("{base}/releases"), &max, short).await;
    assert_eq!(r.code(), "release.preconditions", "{}", r.text());

    // The release.
    let r = h
        .post(
            &format!("{base}/releases"),
            &max,
            release_body("2.3", &[&a1]),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text());
    let rel1 = r.json();
    let rid1 = rel1["id"].as_str().unwrap().to_owned();
    assert_eq!(rel1["retention_years"], 10);
    assert_eq!(rel1["retention_until"], "2036-12-16");
    assert_eq!(rel1["released_at"], "2026-12-16T09:30:00Z");
    // Tests can no longer change; the analysis cannot be released twice.
    let r = h.put(&tests_path, &rita, passed_tests(&cand)).await;
    assert_eq!(r.code(), "tests.released", "{}", r.text());
    let r = h
        .post(
            &format!("{base}/releases"),
            &max,
            release_body("2.3b", &[&a1]),
        )
        .await;
    assert!(r.text().contains("already part of release"), "{}", r.text());

    // Download: verifies offline, byte-identical twice, viewers may read.
    let p1 = h.get(&format!("{base}/releases/{rid1}/pack"), &vera).await;
    assert_eq!(p1.status, StatusCode::OK, "{}", p1.text());
    assert_eq!(
        p1.headers["x-logicproof-pack-id"].to_str().unwrap(),
        rel1["pack_id"].as_str().unwrap()
    );
    let p1b = h.get(&format!("{base}/releases/{rid1}/pack"), &vera).await;
    assert_eq!(p1.body, p1b.body, "the pack is byte-identical");
    let files = unpack(&p1.body);
    let (checks, m) = lp_evidence::pack::verify_pack(&files, &h.key);
    assert!(checks.passed(), "{}", checks.render_text());
    assert_eq!(m.unwrap().pack_id, rel1["pack_id"].as_str().unwrap());
    assert!(files.keys().any(|k| k.starts_with("logic/")), "EP-17");
    assert!(files.contains_key("elements/EP-11-sbom.cdx.json"));
    // ADR-0047: the server pack carries the LAD/FBD drawings of the final version, drawn by
    // the analyzer process, each an SVG that passes the allow-list check.
    let ep17: Value = serde_json::from_slice(&files["elements/EP-17-logic-archive.json"]).unwrap();
    assert_eq!(ep17["source"], "server-rendered");
    let svgs: Vec<&Value> = ep17["files"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["kind"] == "svg")
        .collect();
    assert!(!svgs.is_empty(), "{ep17}");
    for f in &svgs {
        let path = f["file"].as_str().unwrap();
        assert!(
            Path::new(path).extension().is_some_and(|e| e == "svg"),
            "{path}"
        );
        assert!(f["origin"].as_str().unwrap().contains(" network "), "{f}");
        let svg = std::str::from_utf8(&files[path]).unwrap();
        lp_spool::render::check_svg(svg).unwrap();
        assert!(
            svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""),
            "{path}"
        );
    }
    let ep09: Value = serde_json::from_slice(&files["elements/EP-09-coverage.json"]).unwrap();
    assert_eq!(ep09["logic_source"], "server-rendered");
    // Nothing of a drawing job is left in the spool.
    assert_eq!(
        std::fs::read_dir(h.data.join("spool")).unwrap().count(),
        0,
        "spool"
    );
    // A changed byte names its element.
    let mut t = files.clone();
    let k = t.keys().find(|k| k.contains("EP-07")).unwrap().clone();
    t.get_mut(&k).unwrap()[0] ^= 1;
    let (checks, _) = lp_evidence::pack::verify_pack(&t, &h.key);
    assert!(!checks.passed());
    assert!(checks.render_text().contains("EP-07"));
    // A release is only found under its own project; no role on a project, no access.
    let other = {
        let r = h
            .post("/api/v1/projects", &admin, json!({"name": "Other line"}))
            .await;
        r.json()["id"].as_str().unwrap().to_owned()
    };
    let r = h
        .get(&format!("/api/v1/projects/{other}/releases/{rid1}"), &max)
        .await;
    assert_eq!(r.code(), "project.not-found", "{}", r.text());
    let r = h
        .put(
            &format!("/api/v1/projects/{other}/members/max"),
            &admin,
            json!({"roles": ["release-manager"]}),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = h
        .get(&format!("/api/v1/projects/{other}/releases/{rid1}"), &max)
        .await;
    assert_eq!(r.code(), "release.not-found", "{}", r.text());

    // Serials (FR-064).
    let r = h
        .post(
            &format!("{base}/releases/{rid1}/serials"),
            &vera,
            json!({"serials": "P-0098..P-0100", "date": "2026-12-17"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);
    let r = h
        .post(
            &format!("{base}/releases/{rid1}/serials"),
            &max,
            json!({"serials": "P-0098..P-0100", "date": "17.12.2026"}),
        )
        .await;
    assert_eq!(r.code(), "serial.date");
    let r = h
        .post(
            &format!("{base}/releases/{rid1}/serials"),
            &max,
            json!({"serials": "P-0098..P-0100", "date": "2026-12-17"}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    assert_eq!(r.json()["assigned"], json!(["P-0098", "P-0099", "P-0100"]));

    // The pack now lists the serials (regenerated deterministically, still verifies).
    let p2 = h.get(&format!("{base}/releases/{rid1}/pack"), &vera).await;
    assert_ne!(p1.body, p2.body);
    let (checks, _) = lp_evidence::pack::verify_pack(&unpack(&p2.body), &h.key);
    assert!(checks.passed(), "{}", checks.render_text());

    // Second release: the revert, chained to the first.
    h.clock.0.fetch_add(86_400, Ordering::SeqCst);
    // Sessions expired with the day; log in again.
    let (admin, max, rita, bob, vera) = (
        h.login("admin").await,
        h.login("max").await,
        h.login("rita").await,
        h.login("bob").await,
        h.login("vera").await,
    );
    let a2 = h.approved(&pid, "press/new", "press/new2").await;
    let v = h.get(&format!("{base}/releases"), &rita).await.json();
    assert_eq!(v["can_record_tests"], true);
    let cand2 = v["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["analysis_id"] == a2.as_str())
        .unwrap()
        .clone();
    let r = h
        .put(
            &format!("{base}/analyses/{a2}/tests"),
            &bob,
            passed_tests(&cand2),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let r = h
        .post(
            &format!("{base}/releases"),
            &max,
            release_body("2.4", &[&a2]),
        )
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text());
    let rid2 = r.json()["id"].as_str().unwrap().to_owned();
    let p3 = h.get(&format!("{base}/releases/{rid2}/pack"), &max).await;
    let files3 = unpack(&p3.body);
    let (checks, _) = lp_evidence::pack::verify_pack(&files3, &h.key);
    assert!(checks.passed(), "{}", checks.render_text());
    let ep03 = files3
        .iter()
        .find(|(k, _)| k.starts_with("elements/EP-03") && !k.contains(".html"))
        .unwrap()
        .1;
    let ep03 = String::from_utf8_lossy(ep03);
    assert!(
        ep03.contains(&rid1),
        "EP-03 names the previous release: {ep03}"
    );
    assert!(ep03.contains(rel1["pack_id"].as_str().unwrap()));

    // Moving a serial needs a reason; the move is logged and shown in the timeline (J6).
    let r = h
        .post(
            &format!("{base}/releases/{rid2}/serials"),
            &max,
            json!({"serials": "P-0099, P-0101", "date": "2026-12-18"}),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "serial.reason-required"),
        "{}",
        r.text()
    );
    assert_eq!(r.json()["violations"], json!([format!("P-0099: {rid1}")]));
    let r = h
        .post(
            &format!("{base}/releases/{rid2}/serials"),
            &max,
            json!({"serials": "P-0099, P-0101", "date": "2026-12-18", "reason": "short"}),
        )
        .await;
    assert_eq!(r.code(), "serial.reason");
    let r = h
        .post(
            &format!("{base}/releases/{rid2}/serials"),
            &max,
            json!({"serials": "P-0099, P-0101", "date": "2026-12-18", "reason": "Machine P-0099 was updated on site to release 2.4."}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    assert_eq!(r.json()["moved"][0]["serial"], "P-0099");
    assert_eq!(r.json()["moved"][0]["release_id"], rid1.as_str());
    let t = h.get(&format!("{base}/serials/P-0099"), &vera).await;
    assert_eq!(t.status, StatusCode::OK, "{}", t.text());
    let tl = t.json()["timeline"].clone();
    assert_eq!(tl.as_array().unwrap().len(), 2, "{tl}");
    assert_eq!(tl[0]["release_id"], rid1.as_str());
    assert_eq!(tl[0]["current"], false);
    assert_eq!(tl[1]["release_id"], rid2.as_str());
    assert_eq!(tl[1]["current"], true);
    assert_eq!(tl[1]["moved_from"], rid1.as_str());
    assert!(tl[1]["reason"].as_str().unwrap().contains("on site"));
    let r = h.get(&format!("{base}/serials/P-9999"), &vera).await;
    assert_eq!(r.status, StatusCode::NOT_FOUND, "{}", r.text());
    let all = h.get(&format!("{base}/serials"), &vera).await.json();
    let at = |sn: &str| {
        all.as_array()
            .unwrap()
            .iter()
            .find(|a| a["serial"] == sn)
            .unwrap()["release_id"]
            .clone()
    };
    assert_eq!(at("P-0098"), rid1.as_str());
    assert_eq!(at("P-0099"), rid2.as_str());
    assert_eq!(at("P-0101"), rid2.as_str());

    // FR-066: never deleted through the API, even by an admin.
    let r = h
        .call(
            Method::DELETE,
            &format!("{base}/releases/{rid1}"),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "retention.active"),
        "{}",
        r.text()
    );
    assert!(r.text().contains("2036-12-16"));
    h.clock.0.fetch_add(11 * 366 * 86_400, Ordering::SeqCst);
    let (admin, max) = (h.login("admin").await, h.login("max").await);
    let r = h
        .call(
            Method::DELETE,
            &format!("{base}/releases/{rid1}"),
            Some(&admin),
            None,
        )
        .await;
    assert_eq!(r.code(), "retention.procedure", "{}", r.text());
    // Archive: admin only, with a reason; then no more serials.
    let r = h
        .post(
            &format!("{base}/releases/{rid1}/archive"),
            &max,
            json!({"reason": "Retention period over; moved to the archive."}),
        )
        .await;
    assert_eq!(r.status, StatusCode::FORBIDDEN, "{}", r.text());
    let r = h
        .post(
            &format!("{base}/releases/{rid1}/archive"),
            &admin,
            json!({"reason": "x"}),
        )
        .await;
    assert_eq!(r.code(), "retention.reason");
    let r = h
        .post(
            &format!("{base}/releases/{rid1}/archive"),
            &admin,
            json!({"reason": "Retention period over; moved to the archive."}),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    assert!(r.json()["archived_at"].is_string());
    let archived = h.data.join(format!(
        "archive/{rid1}/{}.tar",
        rel1["pack_id"].as_str().unwrap()
    ));
    let tar = std::fs::read(&archived).unwrap();
    let (checks, _) = lp_evidence::pack::verify_pack(&unpack(&tar), &h.key);
    assert!(checks.passed(), "{}", checks.render_text());
    let r = h
        .post(
            &format!("{base}/releases/{rid1}/serials"),
            &max,
            json!({"serials": "P-0200", "date": "2037-12-18"}),
        )
        .await;
    assert_eq!(r.code(), "release.archived");

    // Every state change is in the audit log.
    let actions = h.audit_actions();
    let count = |a: &str| actions.iter().filter(|x| x.as_str() == a).count();
    assert_eq!(count("test-record"), 2, "{actions:?}");
    assert_eq!(count("release"), 2, "{actions:?}");
    assert_eq!(count("serial-assign"), 2, "{actions:?}");
    assert_eq!(count("retention"), 3, "{actions:?}");
    assert!(count("export") >= 4, "{actions:?}");
}

/// A test hook that holds the worker thread at a point until the test lets it go.
struct Gate {
    /// Hold at the next hook call.
    hold: std::sync::atomic::AtomicBool,
    /// Hook calls by point.
    calls: std::sync::Mutex<Vec<String>>,
    reached: tokio::sync::mpsc::UnboundedSender<String>,
    go: std::sync::Mutex<std::sync::mpsc::Receiver<()>>,
}

impl Gate {
    fn install(
        h: &H,
    ) -> (
        Arc<Self>,
        tokio::sync::mpsc::UnboundedReceiver<String>,
        std::sync::mpsc::Sender<()>,
    ) {
        let (reached, reached_rx) = tokio::sync::mpsc::unbounded_channel();
        let (go_tx, go) = std::sync::mpsc::channel();
        let g = Arc::new(Self {
            hold: std::sync::atomic::AtomicBool::new(false),
            calls: std::sync::Mutex::new(Vec::new()),
            reached,
            go: std::sync::Mutex::new(go),
        });
        let g2 = Arc::clone(&g);
        h.state.set_test_hook(Arc::new(move |point: &str| {
            g2.calls.lock().unwrap().push(point.to_owned());
            if g2.hold.swap(false, Ordering::SeqCst) {
                g2.reached.send(point.to_owned()).unwrap();
                g2.go
                    .lock()
                    .unwrap()
                    .recv_timeout(std::time::Duration::from_mins(2))
                    .unwrap();
            }
        }));
        (g, reached_rx, go_tx)
    }

    fn calls(&self) -> Vec<String> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

async fn reached(rx: &mut tokio::sync::mpsc::UnboundedReceiver<String>) -> String {
    tokio::time::timeout(std::time::Duration::from_mins(2), rx.recv())
        .await
        .expect("the build did not reach the hook outside the state lock")
        .unwrap()
}

#[tokio::test]
async fn pack_is_built_outside_the_state_lock() {
    let h = Arc::new(harness("concurrent"));
    let pid = h.setup_project().await;
    let (admin, max, rita, vera) = (
        h.login("admin").await,
        h.login("max").await,
        h.login("rita").await,
        h.login("vera").await,
    );
    let base = format!("/api/v1/projects/{pid}");
    let a1 = h.approved(&pid, "press/old", "press/new").await;
    let cand = h.get(&format!("{base}/releases"), &max).await.json()["candidates"][0].clone();
    let tests_path = format!("{base}/analyses/{a1}/tests");
    let r = h.put(&tests_path, &rita, passed_tests(&cand)).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    let (gate, mut rx, go) = Gate::install(&h);
    let start_release = |h: &Arc<H>, who: &Who| {
        let h = Arc::clone(h);
        let who = Who {
            cookie: who.cookie.clone(),
            csrf: who.csrf.clone(),
        };
        let path = format!("{base}/releases");
        let a1 = a1.clone();
        tokio::spawn(async move { h.post(&path, &who, release_body("2.3", &[&a1])).await })
    };

    // 1. While the pack is built, other requests are served (the state lock is free); a
    //    relevant change meanwhile (the tests are recorded again) refuses the release with a
    //    retryable 409 and records nothing.
    gate.hold.store(true, Ordering::SeqCst);
    let audit_before = h.audit_actions().len();
    let task = start_release(&h, &max);
    assert_eq!(reached(&mut rx).await, "release-built");
    let v = h.get(&format!("{base}/releases"), &vera).await;
    assert_eq!(v.status, StatusCode::OK, "{}", v.text());
    assert!(v.json()["releases"].as_array().unwrap().is_empty());
    let mut changed = passed_tests(&cand);
    changed["tests"][0]["reference"] = json!("Test report TR-2026-119, page 2");
    let r = h.put(&tests_path, &rita, changed).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text());
    go.send(()).unwrap();
    let r = task.await.unwrap();
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::CONFLICT, "release.changed"),
        "{}",
        r.text()
    );
    assert_eq!(gate.calls(), ["release-built"]);
    // Only the test record was audited; no release entry, no release.
    let actions = h.audit_actions();
    assert_eq!(actions[audit_before..], ["test-record"]);
    let v = h.get(&format!("{base}/releases"), &vera).await.json();
    assert!(v["releases"].as_array().unwrap().is_empty(), "{v}");

    // 2. Other activity that moves the audit log on (a project is created) makes the server
    //    rebuild the pack with the new log anchor; the release is recorded once.
    gate.hold.store(true, Ordering::SeqCst);
    let task = start_release(&h, &max);
    assert_eq!(reached(&mut rx).await, "release-built");
    let r = h
        .post("/api/v1/projects", &admin, json!({"name": "Other line"}))
        .await;
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text());
    go.send(()).unwrap();
    let r = task.await.unwrap();
    assert_eq!(r.status, StatusCode::CREATED, "{}", r.text());
    assert_eq!(gate.calls(), ["release-built", "release-built"]);
    let rid = r.json()["id"].as_str().unwrap().to_owned();
    let log = h.state.audit_log_bytes().unwrap();
    let chain = lp_evidence::audit::verify_chain(&log).unwrap();
    let last = chain.last().unwrap();
    assert_eq!(
        (last.input.action.as_str(), last.input.object_id.as_str()),
        ("release", rid.as_str())
    );
    assert_eq!(chain[chain.len() - 2].input.action, "project-create");
    // The pack's anchor (EP-15) is that entry, and the pack verifies.
    gate.hold.store(true, Ordering::SeqCst);
    let pack_path = format!("{base}/releases/{rid}/pack");
    let dl = {
        let h = Arc::clone(&h);
        let who = Who {
            cookie: vera.cookie.clone(),
            csrf: vera.csrf.clone(),
        };
        tokio::spawn(async move { h.get(&pack_path, &who).await })
    };
    // 3. A download is built outside the lock too.
    assert_eq!(reached(&mut rx).await, "pack-built");
    let v = h.get(&format!("{base}/releases/{rid}"), &max).await;
    assert_eq!(v.status, StatusCode::OK, "{}", v.text());
    go.send(()).unwrap();
    let p = dl.await.unwrap();
    assert_eq!(p.status, StatusCode::OK, "{}", p.text());
    let files = unpack(&p.body);
    let (ver, _) = lp_evidence::pack::verify_pack(&files, &h.key);
    assert!(ver.passed(), "{}", ver.render_text());
    let anchor: Value = serde_json::from_slice(&files["elements/EP-15-anchor.json"]).unwrap();
    assert!(
        anchor.to_string().contains(&last.entry_hash.to_hex()),
        "{anchor}"
    );
    assert_eq!(gate.calls(), ["pack-built"]);
}
