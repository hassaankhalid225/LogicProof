//! API tests of the traceability-graph endpoint (FR-055, ADR-0039, `DESIGN_NOTES.md` API-18)
//! on the SYNTHETIC lp-safety `press` project (self-authored, copied into a temp folder with
//! the AND → OR edit in SF-03's network). The analysis runs through the real `lp-analyzer`
//! process; the graph is read from the stored result, never computed in the server.
//!
//! Covered: authentication, RBAC (the same answer as reading the analysis for every account;
//! the viewer may read, a user without a project role gets 404), another project's analysis, unknown analysis and unknown function (404), the graph equal to the
//! function of the stored `logicproof.trace/2` member expanded by this test (and the member
//! equal to `logicproof impact --json`), its bindings
//! (`impact_hash`, `trace_hash`, `result_sha256`), and the change path of SF-03 marked.
//! Results stored before the graphs existed (`404 trace.not-available`) are covered by the
//! unit tests of `src/trace.rs`.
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
use lp_evidence::FileSigner;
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

/// `lp-analyzer` and `logicproof`, built once into this test's target folder.
fn bins() -> &'static (PathBuf, PathBuf) {
    static BINS: OnceLock<(PathBuf, PathBuf)> = OnceLock::new();
    BINS.get_or_init(|| {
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
        assert!(
            cmd.status().unwrap().success(),
            "building the binaries failed"
        );
        let exe = |n: &str| profile_dir.join(format!("{n}{}", std::env::consts::EXE_SUFFIX));
        (exe("lp-analyzer"), exe("logicproof"))
    })
}

fn sandbox_mode() -> lp_server::config::SandboxMode {
    let ok = Command::new(&bins().0)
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
    root: PathBuf,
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

struct Who {
    cookie: String,
    csrf: String,
}

/// A fresh server with the press inputs; users admin, alice, vera, olga.
fn harness(name: &str) -> H {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-server-trace-{name}"));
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
    let signer = FileSigner::from_seed(&[7; 32]);
    let key_path = dir.join("server.key");
    std::fs::write(&key_path, signer.to_pem().as_bytes()).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&key_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let config = lp_server::Config {
        bind: lp_server::DEFAULT_BIND.to_owned(),
        data_dir: dir.join("data"),
        input_root: root.clone(),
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
        store: lp_server::testing::store_for_test(&dir),
        analyzer: lp_server::config::AnalyzerConfig {
            program: Some(bins().0.clone()),
            sandbox: sandbox_mode(),
            ..lp_server::config::AnalyzerConfig::default()
        },
    };
    let clock = Arc::new(FixedClock(AtomicU64::new(1_797_413_400)));
    for (u, admin) in [
        ("admin", true),
        ("alice", false),
        ("vera", false),
        ("olga", false),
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
    let state = lp_server::AppState::open(config, clock).unwrap();
    H {
        app: lp_server::app(state),
        root,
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
        assert_eq!(r.status, StatusCode::OK);
        let set = r.headers[header::SET_COOKIE].to_str().unwrap();
        Who {
            cookie: set.split(';').next().unwrap().to_owned(),
            csrf: r.json()["csrf_token"].as_str().unwrap().to_owned(),
        }
    }

    async fn get(&self, path: &str, who: Option<&Who>) -> Res {
        self.call(Method::GET, path, who, None).await
    }

    async fn send(&self, method: Method, path: &str, who: &Who, body: Value) -> Res {
        self.call(method, path, Some(who), Some(body)).await
    }

    /// Admin creates a project, alice (author) and vera (viewer) join, alice runs the press
    /// analysis; returns (project, analysis, stored result).
    async fn analysed(&self) -> (String, String, Value) {
        let admin = self.login("admin").await;
        let r = self
            .send(
                Method::POST,
                "/api/v1/projects",
                &admin,
                json!({"name": "Press line"}),
            )
            .await;
        assert_eq!(r.status, StatusCode::CREATED);
        let pid = r.json()["id"].as_str().unwrap().to_owned();
        for (u, roles) in [("alice", json!(["author"])), ("vera", json!(["viewer"]))] {
            let r = self
                .send(
                    Method::PUT,
                    &format!("/api/v1/projects/{pid}/members/{u}"),
                    &admin,
                    json!({ "roles": roles }),
                )
                .await;
            assert_eq!(r.status, StatusCode::NO_CONTENT, "{u}");
        }
        let alice = self.login("alice").await;
        let r = self
            .send(
                Method::POST,
                &format!("/api/v1/projects/{pid}/analyses"),
                &alice,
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
        let mut job = Value::Null;
        for _ in 0..12_000 {
            job = self
                .get(&format!("/api/v1/projects/{pid}/jobs/{jid}"), Some(&alice))
                .await
                .json();
            if job["state"] == "done" || job["state"] == "failed" {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(10)).await;
        }
        assert_eq!(job["state"], "done", "{job}");
        let aid = job["analysis_id"].as_str().unwrap().to_owned();
        let r = self
            .get(
                &format!("/api/v1/projects/{pid}/analyses/{aid}/result"),
                Some(&alice),
            )
            .await;
        assert_eq!(r.status, StatusCode::OK);
        let result: Value = serde_json::from_slice(&r.body).unwrap();
        (pid, aid, result)
    }
}

/// The SHA-256 (hex) of bytes, as the server names stored objects.
fn sha256_hex(b: &[u8]) -> String {
    lp_canon::sha256(b).to_hex()
}

#[tokio::test(flavor = "multi_thread")]
async fn the_graph_of_a_function_is_served_from_the_stored_result() {
    let h = harness("serve");
    let (pid, aid, result) = h.analysed().await;
    let vera = h.login("vera").await;
    let base = format!("/api/v1/projects/{pid}/analyses/{aid}/trace");

    let r = h.get(&format!("{base}/SF-03"), Some(&vera)).await;
    assert_eq!(
        r.status,
        StatusCode::OK,
        "{}",
        String::from_utf8_lossy(&r.body)
    );
    let t = r.json();
    assert_eq!(t["schema"], "logicproof.trace/2");
    assert_eq!(t["analysis_id"], aid.as_str());
    assert_eq!(t["impact_hash"], result["impact_hash"]);
    assert_eq!(t["trace_hash"], result["trace_hash"]);
    assert_eq!(t["analysis_version"], result["trace"]["analysis_version"]);
    // A small graph is shown whole.
    assert!(t.get("truncated").is_none(), "{t}");
    let stored = to_canonical(&result);
    assert_eq!(t["result_sha256"], sha256_hex(&stored).as_str());
    let f = &t["function"];
    assert_eq!(f, &expand(&result["trace"], "SF-03"));
    // SF-03 is affected; its change path runs through SafetyMain to the register output.
    assert_eq!(f["verdict"], "affected");
    let steps: Vec<&str> = f["path"]["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["node"].as_str().unwrap())
        .collect();
    assert!(steps.len() >= 2, "{steps:?}");
    let node = |id: &str| {
        f["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .find(|n| n["id"] == id)
            .unwrap()
            .clone()
    };
    assert_eq!(node(steps[0])["label"], "SafetyMain");
    assert_eq!(node(steps[0])["impact"], "affected");
    assert_eq!(node(steps[steps.len() - 1])["kind"], "actuator");
    for s in &steps {
        assert_eq!(node(s)["on_path"], true);
    }

    // A not-affected function has a graph with nothing impacted.
    let r = h.get(&format!("{base}/SF-01"), Some(&vera)).await;
    assert_eq!(r.status, StatusCode::OK);
    let f = &r.json()["function"];
    assert_eq!(f["verdict"], "not affected");
    assert!(
        f["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|n| n["impact"] == "none")
    );
    assert!(
        f["edges"]
            .as_array()
            .unwrap()
            .iter()
            .all(|e| e["impact"] == "none")
    );

    // Same graphs as the CLI.
    let cli = Command::new(&bins().1)
        .args([
            "impact",
            "--json",
            "--revalidation",
            "--rules",
            "--register",
        ])
        .arg(h.root.join("press/register.json"))
        .arg("--hints")
        .arg(h.root.join("press/hints.json"))
        .arg(h.root.join("press/old"))
        .arg(h.root.join("press/new"))
        .output()
        .unwrap();
    let cli: Value = serde_json::from_slice(&cli.stdout).unwrap();
    assert_eq!(cli["trace"], result["trace"]);
    assert_eq!(cli["trace_hash"], result["trace_hash"]);
}

/// Function `sf` of a stored `logicproof.trace/2` member, expanded here independently of the
/// server: rows named by the runs, element ids from the `ids` table, without the counts.
fn expand(trace: &Value, sf: &str) -> Value {
    let f = trace["functions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["id"] == sf)
        .unwrap();
    let ids = trace["ids"].as_array().unwrap();
    let id = |v: &Value| ids[usize::try_from(v.as_u64().unwrap()).unwrap()].clone();
    let rows = |table: &str, runs: &Value| -> Vec<Value> {
        let t = trace[table].as_array().unwrap();
        runs.as_array()
            .unwrap()
            .iter()
            .flat_map(|r| {
                let (a, n) = (r[0].as_u64().unwrap(), r[1].as_u64().unwrap());
                (a..a + n).map(|i| t[usize::try_from(i).unwrap()].clone())
            })
            .collect()
    };
    let mut o = f.as_object().unwrap().clone();
    let nodes: Vec<Value> = rows("nodes", &f["nodes"])
        .into_iter()
        .map(|mut n| {
            n["id"] = id(&n["id"]);
            n
        })
        .collect();
    let edges: Vec<Value> = rows("edges", &f["edges"])
        .into_iter()
        .map(|mut e| {
            e["from"] = id(&e["from"]);
            e["to"] = id(&e["to"]);
            e
        })
        .collect();
    assert_eq!(o.remove("node_count").unwrap(), json!(nodes.len()));
    assert_eq!(o.remove("edge_count").unwrap(), json!(edges.len()));
    o.insert("nodes".into(), Value::Array(nodes));
    o.insert("edges".into(), Value::Array(edges));
    Value::Object(o)
}

fn to_canonical(v: &Value) -> Vec<u8> {
    lp_canon::to_canonical_bytes(&lp_canon::to_value(v).unwrap())
}

#[tokio::test(flavor = "multi_thread")]
async fn the_graph_needs_a_session_a_project_role_and_existing_ids() {
    let h = harness("access");
    let (pid, aid, _) = h.analysed().await;
    let base = format!("/api/v1/projects/{pid}/analyses/{aid}/trace");

    let r = h.get(&format!("{base}/SF-03"), None).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::UNAUTHORIZED, "auth.required")
    );

    // Same access as reading the analysis, for every account: a user without a role on
    // the project gets `404 project.not-found` (no existence leak), the viewer may read.
    let mut seen = Vec::new();
    for u in ["admin", "alice", "vera", "olga"] {
        let w = h.login(u).await;
        let a = h
            .get(&format!("/api/v1/projects/{pid}/analyses/{aid}"), Some(&w))
            .await;
        let t = h.get(&format!("{base}/SF-03"), Some(&w)).await;
        assert_eq!((t.status, t.code()), (a.status, a.code()), "{u}");
        seen.push((u, t.status, t.code()));
    }
    assert_eq!(seen[2], ("vera", StatusCode::OK, String::new()));
    assert_eq!(
        seen[3],
        (
            "olga",
            StatusCode::NOT_FOUND,
            "project.not-found".to_owned()
        )
    );
    let admin = h.login("admin").await;

    let vera = h.login("vera").await;
    let r = h.get(&format!("{base}/SF-99"), Some(&vera)).await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::NOT_FOUND, "trace.function-not-found")
    );
    let r = h
        .get(
            &format!("/api/v1/projects/{pid}/analyses/A-9999/trace/SF-03"),
            Some(&vera),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::NOT_FOUND, "analysis.not-found")
    );
    // The analysis belongs to another project: not found there (no existence leak).
    let r = h
        .send(
            Method::POST,
            "/api/v1/projects",
            &admin,
            json!({"name": "Other"}),
        )
        .await;
    let other = r.json()["id"].as_str().unwrap().to_owned();
    let r = h
        .send(
            Method::PUT,
            &format!("/api/v1/projects/{other}/members/vera"),
            &admin,
            json!({"roles": ["viewer"]}),
        )
        .await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    let r = h
        .get(
            &format!("/api/v1/projects/{other}/analyses/{aid}/trace/SF-03"),
            Some(&vera),
        )
        .await;
    assert_eq!(
        (r.status, r.code().as_str()),
        (StatusCode::NOT_FOUND, "analysis.not-found")
    );
    // Read-only: other methods are not routed.
    let r = h
        .call(
            Method::POST,
            &format!("{base}/SF-03"),
            Some(&vera),
            Some(json!({})),
        )
        .await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
}
