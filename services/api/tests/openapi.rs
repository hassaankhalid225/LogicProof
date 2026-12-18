//! The published OpenAPI 3.1 document (`services/api/openapi.json`, API-03, ADR-0047) against
//! the server it describes:
//!
//! 1. it parses, is OpenAPI 3.1, and every `$ref` resolves;
//! 2. its paths are exactly the routes the router registers (`testing::route_paths`), and for
//!    each path its methods are exactly those the router answers (read from the `Allow`
//!    header of a `405` to a method no route uses);
//! 3. every problem code the server sends (string literals in `problem(...)` calls, the
//!    workflow violations, the analyzer refusal codes) is in its `x-problem-codes`
//!    catalogue, every catalogued code appears in the server's sources, and every
//!    operation's codes are catalogued with a response for each of their statuses;
//! 4. real responses of a journey over the `data-file-v0.1` fixture (SYNTHETIC press project)
//!    validate against the response schemas of their operations (Python `jsonschema`, draft
//!    2020-12; skipped with a message when it is not installed, as in lp-pack).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::print_stderr,
    reason = "integration tests"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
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

fn doc() -> Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("openapi.json");
    serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap()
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

/// The fixture data folder (SYNTHETIC press project, an approved and an in-review analysis)
/// with the press inputs, on the file store or, with `LP_TEST_PG_URL`, a fresh database.
fn app(name: &str) -> Router {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-openapi-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let data = dir.join("data");
    copy_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/data-file-v0.1"),
        &data,
    );
    let inputs = dir.join("inputs");
    let press = repo().join("crates/lp-safety/tests/projects/press");
    copy_dir(&press, &inputs.join("press/old"));
    copy_dir(&press, &inputs.join("press/new"));
    let f = inputs.join("press/new/safety/SafetyMain.s7dcl");
    let t = std::fs::read_to_string(&f).unwrap();
    std::fs::write(
        &f,
        t.replace(
            "\"SafeData\".out := #Enable AND \"SafeData\".release;",
            "\"SafeData\".out := #Enable OR \"SafeData\".release;",
        ),
    )
    .unwrap();
    let sd = repo().join("crates/lp-safety/tests/data");
    std::fs::copy(
        sd.join("press-register.json"),
        inputs.join("press/register.json"),
    )
    .unwrap();
    std::fs::copy(sd.join("press-hints.json"), inputs.join("press/hints.json")).unwrap();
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
    let clock = Arc::new(FixedClock(AtomicU64::new(1_797_500_000)));
    lp_server::app(lp_server::AppState::open(config, clock).unwrap())
}

// ---------------------------------------------------------------- 1. the document

fn resolve<'a>(doc: &'a Value, pointer: &str) -> Option<&'a Value> {
    doc.pointer(pointer.strip_prefix('#')?)
}

fn refs(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::Object(m) => {
            if let Some(Value::String(r)) = m.get("$ref") {
                out.push(r.clone());
            }
            m.values().for_each(|x| refs(x, out));
        }
        Value::Array(a) => a.iter().for_each(|x| refs(x, out)),
        _ => {}
    }
}

#[test]
fn the_document_is_openapi_3_1_and_every_reference_resolves() {
    let d = doc();
    assert_eq!(d["openapi"], "3.1.0");
    assert_eq!(
        d["jsonSchemaDialect"],
        "https://json-schema.org/draft/2020-12/schema"
    );
    let mut rs = Vec::new();
    refs(&d, &mut rs);
    assert!(rs.len() > 100);
    for r in &rs {
        assert!(resolve(&d, r).is_some(), "unresolved $ref {r}");
    }
    // Every schema is used.
    let used: BTreeSet<&str> = rs
        .iter()
        .filter_map(|r| r.strip_prefix("#/components/schemas/"))
        .collect();
    for name in d["components"]["schemas"].as_object().unwrap().keys() {
        assert!(used.contains(name.as_str()), "unused schema {name}");
    }
    // Cookie session, CSRF header.
    let sec = &d["components"]["securitySchemes"];
    assert_eq!(sec["session"]["name"], lp_api_types::SESSION_COOKIE);
    assert_eq!(sec["sessionTls"]["name"], lp_api_types::SESSION_COOKIE_TLS);
    assert!(
        sec["csrf"]["name"]
            .as_str()
            .unwrap()
            .eq_ignore_ascii_case(lp_api_types::CSRF_HEADER)
    );
}

// ---------------------------------------------------------------- 2. routes and methods

const METHODS: [&str; 5] = ["get", "post", "put", "delete", "patch"];

/// The methods the router answers on `path`: the `Allow` header of a `405` to `TRACE`
/// (a method no route uses). `HEAD` (implied by `GET`) is left out.
async fn allowed(app: &Router, path: &str) -> BTreeSet<String> {
    let url = path
        .split('/')
        .map(|s| if s.starts_with('{') { "x" } else { s })
        .collect::<Vec<_>>()
        .join("/");
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::TRACE)
                .uri(&url)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::METHOD_NOT_ALLOWED, "{path}");
    res.headers()[header::ALLOW]
        .to_str()
        .unwrap()
        .split(',')
        .map(|m| m.trim().to_ascii_lowercase())
        .filter(|m| m != "head")
        .collect()
}

#[tokio::test]
async fn paths_and_methods_are_exactly_the_routes_of_the_server() {
    let d = doc();
    let documented: BTreeMap<String, BTreeSet<String>> = d["paths"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(p, item)| {
            let ms = item
                .as_object()
                .unwrap()
                .keys()
                .filter(|k| METHODS.contains(&k.as_str()))
                .cloned()
                .collect();
            (p.clone(), ms)
        })
        .collect();
    let routes = lp_server::testing::route_paths();
    assert_eq!(
        documented.keys().cloned().collect::<Vec<_>>(),
        routes,
        "documented paths vs router paths"
    );
    let app = app("routes");
    for (path, methods) in &documented {
        assert_eq!(&allowed(&app, path).await, methods, "{path}");
    }
    // An unknown path is the API's problem document, not the method check.
    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/nothing-here")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

// ---------------------------------------------------------------- 3. problem codes

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn sources(dirs: &[&str]) -> String {
    let mut files = Vec::new();
    for d in dirs {
        rust_files(&repo().join(d), &mut files);
    }
    files.sort();
    files
        .iter()
        .map(|f| std::fs::read_to_string(f).unwrap())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Codes given as string literals right after a `StatusCode::…` in `problem(` and
/// `problem_list(` calls.
fn literal_problem_codes(src: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for start in ["problem(", "problem_list("] {
        let mut rest = src;
        while let Some(i) = rest.find(start) {
            rest = &rest[i + start.len()..];
            let call = rest.trim_start();
            let Some(after) = call.strip_prefix("StatusCode::") else {
                continue;
            };
            let Some(comma) = after.find(',') else {
                continue;
            };
            let arg = after[comma + 1..].trim_start();
            if let Some(lit) = arg.strip_prefix('"') {
                out.insert(lit[..lit.find('"').unwrap()].to_owned());
            }
        }
    }
    out
}

/// The string literals after `=>` in every `fn code(…)` of a source file (the stable codes
/// of an error type).
fn code_fn_literals(src: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut rest = src;
    while let Some(i) = rest.find("fn code(") {
        rest = &rest[i..];
        let end = rest.find("\n    }\n").unwrap_or(rest.len());
        let body = &rest[..end];
        let mut b = body;
        while let Some(j) = b.find("=> \"") {
            b = &b[j + 4..];
            out.insert(b[..b.find('"').unwrap()].to_owned());
        }
        rest = &rest[end..];
    }
    out
}

#[test]
fn every_problem_code_is_catalogued_and_every_catalogued_code_exists() {
    let d = doc();
    let catalogue: BTreeMap<String, Value> = d["x-problem-codes"]
        .as_object()
        .unwrap()
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let server = sources(&["services/api/src"]);
    let literal = literal_problem_codes(&server);
    assert!(literal.len() > 50, "{literal:?}");
    let mut sent: BTreeSet<String> = literal;
    // Codes of the error types the server turns into problem documents: workflow
    // violations, input paths, new accounts, analysis jobs.
    for f in [
        "services/api/crates/lp-workflow/src/lib.rs",
        "services/api/src/paths.rs",
        "services/api/src/lib.rs",
        "services/api/src/analyzer.rs",
    ] {
        let codes = code_fn_literals(&std::fs::read_to_string(repo().join(f)).unwrap());
        assert!(!codes.is_empty(), "{f}");
        sent.extend(codes);
    }
    sent.extend(
        lp_spool::output::REFUSAL_CODES
            .iter()
            .map(|c| (*c).to_owned()),
    );
    sent.insert("host.not-allowed".to_owned());
    for c in &sent {
        assert!(catalogue.contains_key(c), "{c} is not in x-problem-codes");
    }
    // No invented code: each appears as a string literal in the server or its crates.
    let all = sources(&[
        "services/api/src",
        "services/api/crates",
        "crates/lp-spool/src",
    ]);
    for c in catalogue.keys() {
        assert!(all.contains(&format!("\"{c}\"")), "{c}: not in the sources");
    }
    // Every operation's codes are catalogued and each of their statuses has a response.
    for (path, item) in d["paths"].as_object().unwrap() {
        for (m, op) in item.as_object().unwrap() {
            for c in op["x-problem-codes"].as_array().unwrap() {
                let c = c.as_str().unwrap();
                let e = catalogue
                    .get(c)
                    .unwrap_or_else(|| panic!("{m} {path}: {c}"));
                for st in e["status"].as_array().unwrap() {
                    assert!(
                        op["responses"].get(st.to_string()).is_some(),
                        "{m} {path}: no {st} response for {c}"
                    );
                }
            }
        }
    }
}

// ---------------------------------------------------------------- 4. real responses

struct Who {
    cookie: String,
    csrf: String,
}

struct Journey {
    app: Router,
    doc: Value,
    /// (label, JSON pointer of the schema in the document, instance).
    checks: Vec<(String, String, Value)>,
}

fn escape(s: &str) -> String {
    s.replace('~', "~0").replace('/', "~1")
}

impl Journey {
    /// Calls the API and records the body for validation against the operation `template`
    /// (`METHOD /path`), at the status it answered.
    async fn call(
        &mut self,
        who: Option<&Who>,
        method: Method,
        template: &str,
        url: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value, axum::http::HeaderMap) {
        let mut b = Request::builder().method(method.clone()).uri(url);
        if let Some(w) = who {
            b = b.header(header::COOKIE, &w.cookie);
            if method != Method::GET {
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
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let m = method.as_str().to_ascii_lowercase();
        let op = &self.doc["paths"][template][&m];
        assert!(op.is_object(), "{m} {template}: not documented");
        let code = status.as_u16().to_string();
        let r = &op["responses"][&code];
        assert!(
            r.is_object(),
            "{m} {template}: status {code} not documented"
        );
        let value: Value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap_or(Value::Null)
        };
        let ctype = headers
            .get(header::CONTENT_TYPE)
            .map(|v| v.to_str().unwrap().to_owned());
        let label = format!("{m} {template} {code}");
        if r.get("$ref").is_some() {
            assert_eq!(
                ctype.as_deref(),
                Some("application/problem+json"),
                "{label}"
            );
            let c = value["code"].as_str().unwrap();
            assert!(
                op["x-problem-codes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|x| x == c),
                "{label}: code {c} not listed for the operation"
            );
            self.checks.push((
                label,
                "#/components/schemas/Problem".to_owned(),
                value.clone(),
            ));
        } else if let Some(content) = r.get("content").and_then(Value::as_object) {
            let ct = ctype.clone().unwrap_or_default();
            let key = content
                .keys()
                .find(|k| ct.starts_with(k.as_str()))
                .unwrap_or_else(|| panic!("{label}: content type {ct} not documented"))
                .clone();
            if key == "application/json"
                && content[&key]["schema"].get("contentMediaType").is_none()
            {
                self.checks.push((
                    label,
                    format!(
                        "#/paths/{}/{m}/responses/{code}/content/{}/schema",
                        escape(template),
                        escape(&key)
                    ),
                    value.clone(),
                ));
            }
        } else {
            assert!(bytes.is_empty(), "{label}: a body where none is documented");
        }
        (status, value, headers)
    }

    async fn login(&mut self, user: &str) -> Who {
        let (st, v, h) = self
            .call(
                None,
                Method::POST,
                "/api/v1/session",
                "/api/v1/session",
                Some(json!({"username": user, "password": PW})),
            )
            .await;
        assert_eq!(st, StatusCode::OK);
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
}

/// Validates every recorded body against its schema (the whole document is the schema
/// resource, so `$ref`s resolve as in the document). Prints every failure.
const VALIDATE: &str = r#"
import json, sys
from jsonschema import Draft202012Validator
from referencing import Registry, Resource
from referencing.jsonschema import DRAFT202012
data = json.load(sys.stdin)
doc = data["doc"]
for name, s in sorted(doc["components"]["schemas"].items()):
    Draft202012Validator.check_schema(s)
reg = Registry().with_resource("urn:lp:openapi", Resource.from_contents(doc, default_specification=DRAFT202012))
bad = 0
for label, pointer, instance in data["checks"]:
    v = Draft202012Validator({"$ref": "urn:lp:openapi" + pointer}, registry=reg)
    for e in sorted(v.iter_errors(instance), key=lambda e: list(e.path)):
        bad += 1
        print(label, list(e.path), e.message[:300])
print("validated", len(data["checks"]), "responses")
sys.exit(1 if bad else 0)
"#;

fn python_jsonschema() -> bool {
    Command::new("python3")
        .args(["-I", "-c", "import jsonschema, referencing"])
        .output()
        .is_ok_and(|o| o.status.success())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn real_responses_validate_against_the_document() {
    let mut j = Journey {
        app: app("responses"),
        doc: doc(),
        checks: Vec::new(),
    };
    let base = "/api/v1/projects/{pid}/analyses/{aid}";
    // Unauthenticated: health, SSO info, a problem.
    j.call(None, Method::GET, "/healthz", "/healthz", None)
        .await;
    j.call(None, Method::GET, "/api/v1/sso", "/api/v1/sso", None)
        .await;
    let (st, _, _) = j
        .call(
            None,
            Method::GET,
            "/api/v1/session",
            "/api/v1/session",
            None,
        )
        .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);
    let (st, _, _) = j
        .call(
            None,
            Method::POST,
            "/api/v1/session",
            "/api/v1/session",
            Some(json!({"username": "alice", "password": "wrong password here"})),
        )
        .await;
    assert_eq!(st, StatusCode::UNAUTHORIZED);

    let admin = j.login("admin").await;
    let alice = j.login("alice").await;
    let a = Some(&alice);
    let ad = Some(&admin);
    j.call(a, Method::GET, "/api/v1/session", "/api/v1/session", None)
        .await;
    j.call(a, Method::GET, "/api/v1/projects", "/api/v1/projects", None)
        .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/projects/{pid}",
        "/api/v1/projects/P-0001",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/dashboard",
        "/api/v1/dashboard",
        None,
    )
    .await;
    for aid in ["CA-0001", "CA-0002"] {
        j.call(
            a,
            Method::GET,
            base,
            &format!("/api/v1/projects/P-0001/analyses/{aid}"),
            None,
        )
        .await;
        for sf in ["SF-01", "SF-03", "SF-99"] {
            j.call(
                a,
                Method::GET,
                &format!("{base}/trace/{{sf}}"),
                &format!("/api/v1/projects/P-0001/analyses/{aid}/trace/{sf}"),
                None,
            )
            .await;
        }
    }
    j.call(
        a,
        Method::GET,
        &format!("{base}/report"),
        "/api/v1/projects/P-0001/analyses/CA-0001/report?format=pdf",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        &format!("{base}/record"),
        "/api/v1/projects/P-0001/analyses/CA-0002/record",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/projects/{pid}",
        "/api/v1/projects/P-0404",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/notifications",
        "/api/v1/notifications",
        None,
    )
    .await;
    j.call(
        a,
        Method::POST,
        "/api/v1/notifications/read",
        "/api/v1/notifications/read",
        Some(json!({"all": true})),
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/keys/server",
        "/api/v1/keys/server",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/session/reauth",
        "/api/v1/session/reauth",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/session/sso",
        "/api/v1/session/sso",
        None,
    )
    .await;
    let (st, _, _) = j
        .call(
            a,
            Method::DELETE,
            "/api/v1/session/sso",
            "/api/v1/session/sso",
            None,
        )
        .await;
    assert_eq!(st, StatusCode::NOT_FOUND);
    j.call(
        a,
        Method::GET,
        "/api/v1/projects/{pid}/releases",
        "/api/v1/projects/P-0001/releases",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/projects/{pid}/serials",
        "/api/v1/projects/P-0001/serials",
        None,
    )
    .await;
    j.call(
        a,
        Method::GET,
        "/api/v1/projects/{pid}/releases/{rid}",
        "/api/v1/projects/P-0001/releases/rel-9",
        None,
    )
    .await;
    // Without the CSRF header: refused.
    let (st, _, _) = j
        .call(
            Some(&Who {
                cookie: alice.cookie.clone(),
                csrf: "wrong".to_owned(),
            }),
            Method::POST,
            "/api/v1/notifications/read",
            "/api/v1/notifications/read",
            Some(json!({"all": true})),
        )
        .await;
    assert_eq!(st, StatusCode::FORBIDDEN);
    // A comment (the analysis answer after a change), a disposition refused.
    let detail = j
        .call(
            a,
            Method::GET,
            base,
            "/api/v1/projects/P-0001/analyses/CA-0002",
            None,
        )
        .await
        .1;
    if let Some(fid) = detail["findings"][0]["id"].as_str() {
        j.call(
            a,
            Method::POST,
            &format!("{base}/findings/{{fid}}/comments"),
            &format!("/api/v1/projects/P-0001/analyses/CA-0002/findings/{fid}/comments"),
            Some(json!({"text": "Checked the path to SF-03 with @bob."})),
        )
        .await;
    }
    j.call(
        a,
        Method::PUT,
        &format!("{base}/findings/{{fid}}/disposition"),
        "/api/v1/projects/P-0001/analyses/CA-0002/findings/f-none/disposition",
        Some(json!({"kind": "confirmed"})),
    )
    .await;
    // An analysis job, polled to the end.
    let (st, job, _) = j
        .call(
            a,
            Method::POST,
            "/api/v1/projects/{pid}/analyses",
            "/api/v1/projects/P-0001/analyses",
            Some(json!({
                "title": "OpenAPI check",
                "old_path": "press/old",
                "new_path": "press/new",
                "register_path": "press/register.json",
                "hints_path": "press/hints.json"
            })),
        )
        .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let jid = job["id"].as_str().unwrap().to_owned();
    for _ in 0..600 {
        let (_, v, _) = j
            .call(
                a,
                Method::GET,
                "/api/v1/projects/{pid}/jobs/{jid}",
                &format!("/api/v1/projects/P-0001/jobs/{jid}"),
                None,
            )
            .await;
        if v["state"] == "done" || v["state"] == "failed" {
            assert_eq!(v["state"], "done", "{v}");
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
    j.call(
        a,
        Method::POST,
        "/api/v1/projects/{pid}/analyses",
        "/api/v1/projects/P-0001/analyses",
        Some(json!({
            "title": "Outside",
            "old_path": "../x",
            "new_path": "press/new",
            "register_path": "press/register.json"
        })),
    )
    .await;
    // Administration.
    j.call(ad, Method::GET, "/api/v1/users", "/api/v1/users", None)
        .await;
    let (st, _, _) = j
        .call(
            ad,
            Method::POST,
            "/api/v1/users",
            "/api/v1/users",
            Some(json!({"username": "olaf", "display_name": "Olaf OpenAPI", "password": PW})),
        )
        .await;
    assert_eq!(st, StatusCode::CREATED);
    j.call(
        ad,
        Method::PUT,
        "/api/v1/users/{username}",
        "/api/v1/users/olaf",
        Some(json!({"disabled": true})),
    )
    .await;
    j.call(
        ad,
        Method::POST,
        "/api/v1/projects",
        "/api/v1/projects",
        Some(json!({"name": "OpenAPI line"})),
    )
    .await;
    j.call(
        ad,
        Method::PUT,
        "/api/v1/projects/{pid}/members/{username}",
        "/api/v1/projects/P-0001/members/vera",
        Some(json!({"roles": ["viewer", "auditor"]})),
    )
    .await;
    j.call(
        ad,
        Method::GET,
        "/api/v1/audit/status",
        "/api/v1/audit/status",
        None,
    )
    .await;
    j.call(a, Method::GET, "/api/v1/users", "/api/v1/users", None)
        .await;
    j.call(
        a,
        Method::DELETE,
        "/api/v1/session",
        "/api/v1/session",
        None,
    )
    .await;
    let checks = std::mem::take(&mut j.checks);
    assert!(checks.len() > 40, "{}", checks.len());
    if !python_jsonschema() {
        eprintln!("skipped: python3 with jsonschema is not installed");
        return;
    }
    let input = json!({
        "doc": j.doc,
        "checks": checks.iter().map(|(l, p, v)| json!([l, p, v])).collect::<Vec<_>>(),
    });
    let mut child = Command::new("python3")
        .args(["-I", "-c", VALIDATE])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&serde_json::to_vec(&input).unwrap())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success(), "{text}");
    eprintln!("{}", text.trim());
}
