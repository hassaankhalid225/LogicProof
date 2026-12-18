//! Several real `lp-server serve` processes (ADR-0051; ADR-0044 follow-ups F-2 and F-3).
//!
//! With `LP_TEST_PG_URL` (`just test-pg`): two server processes, each with its own data
//! folder, on one PostgreSQL database and one shared object store (`store.cas_dir`). A session
//! opened on one works on the other and a logout on one ends it on both; interleaved writes
//! from both stay one linear audit chain; failed logins count towards one lockout across both;
//! an analysis started on one is followed and read on the other; four-eyes holds across them;
//! a third process on a data folder in use is refused. After both stop, `lp-server
//! verify-store` passes for each and the audit log verifies against the signed checkpoint.
//!
//! Without it: the file store stays one process per data folder; a second server and an
//! offline command are refused while the first runs.
//!
//! Also with one real process (ADR-0062): the start-up warnings about `rate_limit.trusted_proxies`
//! in the server log, and the browser page of `429 sso.rate-limited` over a real connection.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::too_many_lines,
    clippy::many_single_char_names,
    clippy::needless_pass_by_value,
    reason = "integration tests"
)]

use std::fmt::Write as _;
use std::io::{Read as _, Write as _};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use lp_evidence::{FileSigner, Signer as _};
use serde_json::{Value, json};

const PW: &str = "correct horse battery staple";
const REASON: &str = "Reviewed the path to SF-03 and the suggested re-test VT-03.";

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn server_bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_lp-server"))
}

/// `lp-analyzer`, built into this test's target folder.
fn analyzer_bin() -> PathBuf {
    let exe = std::env::current_exe().unwrap();
    let profile_dir = exe.parent().unwrap().parent().unwrap().to_owned();
    let target = profile_dir.parent().unwrap().to_owned();
    let mut cmd = Command::new(env!("CARGO"));
    cmd.current_dir(repo())
        .args(["build", "--locked", "--quiet", "-p", "lp-analyzer"])
        .arg("--target-dir")
        .arg(&target);
    match profile_dir.file_name().unwrap().to_str().unwrap() {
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
}

fn sandbox_mode(analyzer: &Path) -> &'static str {
    let ok = Command::new(analyzer)
        .arg("sandbox-status")
        .env_clear()
        .output()
        .unwrap()
        .status
        .success();
    // lp-server refuses `required` on Windows (no network layer there), whatever the probe says.
    if ok && !cfg!(windows) {
        "required"
    } else {
        "best-effort"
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

/// Input folder (the press fixture, old and new with one changed operator), a throwaway
/// signing key; returns (input root, key file).
fn inputs(dir: &Path) -> (PathBuf, PathBuf) {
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
    let key = dir.join("server.key");
    let mut o = lp_server::store::private_file();
    o.write(true).create(true).truncate(true);
    o.open(&key)
        .unwrap()
        .write_all(FileSigner::from_seed(&[42; 32]).to_pem().as_bytes())
        .unwrap();
    (root, key)
}

fn free_port() -> u16 {
    std::net::TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

/// A running `lp-server serve`, stopped with SIGTERM when dropped.
struct Server {
    child: Child,
    port: u16,
    log: PathBuf,
}

impl Server {
    fn start(config: &Path, log: &Path) -> Self {
        let c: Value = serde_json::from_slice(&std::fs::read(config).unwrap()).unwrap();
        let port = c["bind"]
            .as_str()
            .unwrap()
            .rsplit_once(':')
            .unwrap()
            .1
            .parse()
            .unwrap();
        let out = std::fs::File::create(log).unwrap();
        let child = Command::new(server_bin())
            .args(["serve", "--config"])
            .arg(config)
            .stdin(Stdio::null())
            .stdout(out.try_clone().unwrap())
            .stderr(out)
            .spawn()
            .unwrap();
        let mut s = Self {
            child,
            port,
            log: log.to_owned(),
        };
        let until = Instant::now() + Duration::from_mins(1);
        loop {
            if let Some(st) = s.child.try_wait().unwrap() {
                panic!("lp-server exited ({st}): {}", s.log_text());
            }
            if s.try_call("GET", "/healthz", None, None)
                .is_some_and(|r| r.status == 200)
            {
                return s;
            }
            assert!(Instant::now() < until, "not healthy: {}", s.log_text());
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// SIGKILL: the process dies without any clean-up (ADR-0056 §3). Used by the Unix-only
    /// lease test.
    #[cfg(unix)]
    fn kill(mut self) {
        self.child.kill().unwrap();
        self.child.wait().unwrap();
        std::mem::forget(self);
    }

    fn log_text(&self) -> String {
        std::fs::read_to_string(&self.log).unwrap_or_default()
    }

    /// SIGTERM (systemd's stop) and wait for the graceful exit.
    fn stop(mut self) -> std::process::ExitStatus {
        let st = self.terminate();
        std::mem::forget(self);
        st
    }

    fn terminate(&mut self) -> std::process::ExitStatus {
        #[cfg(unix)]
        let _ = rustix::process::kill_process(
            rustix::process::Pid::from_child(&self.child),
            rustix::process::Signal::TERM,
        );
        #[cfg(not(unix))]
        let _ = self.child.kill();
        let until = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(st) = self.child.try_wait().unwrap() {
                return st;
            }
            if Instant::now() > until {
                let _ = self.child.kill();
                return self.child.wait().unwrap();
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    fn try_call(
        &self,
        method: &str,
        path: &str,
        who: Option<&Who>,
        body: Option<&Value>,
    ) -> Option<Res> {
        self.try_call_with(method, path, who, body, &[])
    }

    /// [`Server::try_call`] with extra request headers.
    fn try_call_with(
        &self,
        method: &str,
        path: &str,
        who: Option<&Who>,
        body: Option<&Value>,
        extra: &[(&str, &str)],
    ) -> Option<Res> {
        let mut s = TcpStream::connect(("127.0.0.1", self.port)).ok()?;
        s.set_read_timeout(Some(Duration::from_mins(2))).ok()?;
        let body = body.map(|v| serde_json::to_vec(v).unwrap());
        let mut req = format!(
            "{method} {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n",
            self.port
        );
        if let Some(w) = who {
            let _ = write!(req, "Cookie: {}\r\nX-CSRF-Token: {}\r\n", w.cookie, w.csrf);
        }
        for (k, v) in extra {
            let _ = write!(req, "{k}: {v}\r\n");
        }
        if let Some(b) = &body {
            let _ = write!(
                req,
                "Content-Type: application/json\r\nContent-Length: {}\r\n",
                b.len()
            );
        }
        req.push_str("\r\n");
        s.write_all(req.as_bytes()).ok()?;
        if let Some(b) = &body {
            s.write_all(b).ok()?;
        }
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).ok()?;
        let split = raw.windows(4).position(|w| w == b"\r\n\r\n")?;
        let head = String::from_utf8_lossy(&raw[..split]).into_owned();
        let mut lines = head.split("\r\n");
        let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
        let headers: Vec<(String, String)> = lines
            .filter_map(|l| l.split_once(':'))
            .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_owned()))
            .collect();
        let mut body = raw[split + 4..].to_vec();
        if headers
            .iter()
            .any(|(k, v)| k == "transfer-encoding" && v.contains("chunked"))
        {
            body = unchunk(&body);
        }
        Some(Res {
            status,
            headers,
            body,
        })
    }

    fn call(&self, method: &str, path: &str, who: Option<&Who>, body: Option<Value>) -> Res {
        self.try_call(method, path, who, body.as_ref())
            .unwrap_or_else(|| panic!("{method} {path}: no answer: {}", self.log_text()))
    }

    fn login_as(&self, user: &str, password: &str) -> Res {
        self.call(
            "POST",
            "/api/v1/session",
            None,
            Some(json!({"username": user, "password": password})),
        )
    }

    fn login(&self, user: &str) -> Who {
        let r = self.login_as(user, PW);
        assert_eq!(r.status, 200, "{}", r.text());
        let set = r.header("set-cookie").unwrap();
        Who {
            cookie: set.split(';').next().unwrap().to_owned(),
            csrf: r.json()["csrf_token"].as_str().unwrap().to_owned(),
        }
    }

    fn ok(&self, method: &str, path: &str, who: &Who, body: Option<Value>, want: u16) -> Value {
        let r = self.call(method, path, Some(who), body);
        assert_eq!(r.status, want, "{method} {path}: {}", r.text());
        r.json()
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.terminate();
    }
}

fn unchunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let Some(i) = b.windows(2).position(|w| w == b"\r\n") else {
            return out;
        };
        let n = usize::from_str_radix(
            String::from_utf8_lossy(&b[..i])
                .split(';')
                .next()
                .unwrap()
                .trim(),
            16,
        )
        .unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&b[i + 2..i + 2 + n]);
        b = &b[i + 2 + n + 2..];
    }
}

struct Who {
    cookie: String,
    csrf: String,
}

struct Res {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Res {
    fn json(&self) -> Value {
        serde_json::from_slice(&self.body).unwrap_or(Value::Null)
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
    fn code(&self) -> String {
        self.json()["code"].as_str().unwrap_or("").to_owned()
    }
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }
}

fn write_config(path: &Path, v: &Value) {
    std::fs::write(path, serde_json::to_vec_pretty(v).unwrap()).unwrap();
}

fn add_users(config: &Path) {
    let c = lp_server::Config::load(config).unwrap();
    for (u, admin) in [
        ("admin", true),
        ("alice", false),
        ("bob", false),
        ("vera", false),
    ] {
        lp_server::add_user(
            &c,
            &lp_server::SystemClock,
            u,
            &format!("{u} Example"),
            PW,
            admin,
        )
        .unwrap();
    }
}

/// `lp-server <cmd> --config <config>`: (success, stdout + stderr).
fn run(cmd: &str, config: &Path) -> (bool, String) {
    let o = Command::new(server_bin())
        .arg(cmd)
        .arg("--config")
        .arg(config)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        o.status.success(),
        format!(
            "{}{}",
            String::from_utf8_lossy(&o.stdout),
            String::from_utf8_lossy(&o.stderr)
        ),
    )
}

fn fresh(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("lp-mp-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// The file store: one process per data folder. A second server and an offline command on a
/// data folder in use are refused with a message that says what to do; after the first stops
/// both work.
#[test]
fn the_file_store_refuses_a_second_process() {
    let dir = fresh("file");
    let (root, key) = inputs(&dir);
    let config = |port: u16| {
        let mut c = json!({
            "bind": format!("127.0.0.1:{port}"),
            "data_dir": dir.join("data"),
            "input_root": root,
            "signing_key": key,
        });
        // lp-server refuses the default `required` sandbox on Windows at start-up.
        if cfg!(windows) {
            c["analyzer"] = json!({"sandbox": "best-effort"});
        }
        c
    };
    let first = dir.join("first.json");
    write_config(&first, &config(free_port()));
    add_users(&first);
    let a = Server::start(&first, &dir.join("first.log"));
    assert_eq!(a.call("GET", "/healthz", None, None).status, 200);
    let second = dir.join("second.json");
    write_config(&second, &config(free_port()));
    let (ok, out) = run("serve", &second);
    assert!(!ok);
    assert!(
        out.contains("another lp-server process") && out.contains("PostgreSQL store"),
        "{out}"
    );
    let (ok, out) = run("verify-store", &first);
    assert!(!ok);
    assert!(out.contains("another lp-server process"), "{out}");
    // The first server is unaffected.
    let admin = a.login("admin");
    a.ok(
        "POST",
        "/api/v1/projects",
        &admin,
        Some(json!({"name": "Press line"})),
        201,
    );
    // A graceful exit needs SIGTERM; on Windows the test can only kill the process (the
    // operating system still releases the data-folder lock).
    let st = a.stop();
    assert!(cfg!(windows) || st.success(), "{st}");
    let (ok, out) = run("verify-store", &second);
    assert!(ok, "{out}");
}

/// ADR-0062 (ADR-0056 Q-56-1): with single sign-on behind a reverse proxy, the server log
/// says at start-up when `rate_limit.trusted_proxies` is empty (every client would share the
/// proxy's bucket) or lists an address that cannot connect; the documented set-up (nginx on
/// the same host, `127.0.0.1` listed) starts without a warning. The server starts in every
/// case. Over a real connection a browser navigation over the limit gets the HTML page.
#[test]
fn start_up_warns_about_proxy_addresses_and_429_is_a_page_for_browsers() {
    let dir = fresh("proxy-warning");
    let (root, key) = inputs(&dir);
    let port = free_port();
    let config = |proxies: Value| {
        let mut c = json!({
            "bind": format!("127.0.0.1:{port}"),
            "behind_tls": true,
            "data_dir": dir.join("data"),
            "input_root": root,
            "signing_key": key,
            "rate_limit": {"trusted_proxies": proxies},
            // Static endpoints: a sign-in start needs no network call.
            "sso": {
                "display_name": "Example IdP",
                "issuer": "https://idp.example.invalid",
                "client_id": "logicproof",
                "client_auth": "none",
                "redirect_uri": "https://logicproof.example.invalid/api/v1/sso/callback",
                "endpoints": {
                    "authorization_endpoint": "https://idp.example.invalid/authorize",
                    "token_endpoint": "https://idp.example.invalid/token",
                    "jwks_uri": "https://idp.example.invalid/jwks"
                }
            },
        });
        if cfg!(windows) {
            c["analyzer"] = json!({"sandbox": "best-effort"});
        }
        c
    };
    let path = dir.join("server.json");
    let warned = |proxies: Value, name: &str| {
        write_config(&path, &config(proxies));
        let s = Server::start(&path, &dir.join(format!("{name}.log")));
        let log = s.log_text();
        let st = s.stop();
        assert!(cfg!(windows) || st.success(), "{st}");
        log.lines()
            .filter(|l| l.contains("warning: rate_limit."))
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let w = warned(json!([]), "empty");
    assert_eq!(w.len(), 1, "{w:?}");
    for key in [
        "rate_limit.trusted_proxies is empty",
        "behind_tls: true",
        "rate_limit.sso_start_per_source",
        &format!("bind 127.0.0.1:{port}"),
    ] {
        assert!(w[0].contains(key), "{key} missing: {}", w[0]);
    }
    assert!(warned(json!(["127.0.0.1"]), "listed").is_empty());
    let w = warned(json!(["127.0.0.1", "192.0.2.10"]), "unreachable");
    assert_eq!(w.len(), 1, "{w:?}");
    assert!(
        w[0].contains("rate_limit.trusted_proxies lists 192.0.2.10 that cannot connect"),
        "{}",
        w[0]
    );

    // The page over a real connection (the peer address comes from the socket).
    write_config(&path, &config(json!([])));
    let s = Server::start(&path, &dir.join("page.log"));
    let nav = [
        ("Sec-Fetch-Mode", "navigate"),
        ("Accept", "text/html,application/xhtml+xml,*/*;q=0.8"),
        ("Accept-Language", "de-DE,de;q=0.9,en;q=0.8"),
    ];
    let get = |extra: &[(&str, &str)]| {
        s.try_call_with("GET", "/api/v1/sso/login", None, None, extra)
            .unwrap()
    };
    for _ in 0..10 {
        let r = get(&nav);
        assert_eq!(r.status, 303, "{}", r.text());
    }
    let r = get(&nav);
    assert_eq!(r.status, 429, "{}", r.text());
    assert_eq!(r.header("content-type"), Some("text/html; charset=utf-8"));
    assert_eq!(r.header("content-language"), Some("de"));
    let retry: u64 = r.header("retry-after").unwrap().parse().unwrap();
    assert!((1..=6).contains(&retry), "{retry}");
    assert!(
        r.header("content-security-policy")
            .unwrap()
            .starts_with("default-src 'none'; style-src 'sha256-")
    );
    assert!(
        r.text().contains("<h1>Zu viele Anmeldeversuche</h1>"),
        "{}",
        r.text()
    );
    let r = get(&[]);
    assert_eq!(r.status, 429);
    assert_eq!(r.header("content-type"), Some("application/problem+json"));
    assert_eq!(r.code(), "sso.rate-limited");
    assert_eq!(r.header("retry-after").map(str::len), Some(1));
    drop(s);
}

/// ADR-0051 F-3: two server processes on one PostgreSQL store.
#[test]
fn two_server_processes_on_one_postgresql_store() {
    let Some(url) = std::env::var("LP_TEST_PG_URL")
        .ok()
        .filter(|u| !u.is_empty())
    else {
        return;
    };
    let dir = fresh("pg");
    let (root, key) = inputs(&dir);
    let pg = lp_server::testing::test_store(&url, "lp-mp-two", &dir.join("pg")).unwrap();
    let cas = dir.join("cas");
    std::fs::create_dir_all(&cas).unwrap();
    let analyzer = analyzer_bin();
    let config = |data: &str, port: u16| {
        json!({
            "bind": format!("127.0.0.1:{port}"),
            "data_dir": dir.join(data),
            "input_root": root,
            "signing_key": key,
            "analyzer": {"program": analyzer, "sandbox": sandbox_mode(&analyzer)},
            "store": {
                "kind": "postgres",
                "url_file": pg.url_file,
                "migration_url_file": pg.migration_url_file,
                "app_role": pg.app_role,
                "cas_dir": cas,
            },
        })
    };
    let (cfg_a, cfg_b) = (dir.join("a.json"), dir.join("b.json"));
    write_config(&cfg_a, &config("a", free_port()));
    write_config(&cfg_b, &config("b", free_port()));
    add_users(&cfg_a);
    let srv_a = Server::start(&cfg_a, &dir.join("a.log"));
    let srv_b = Server::start(&cfg_b, &dir.join("b.log"));

    // A third process on a data folder in use is refused (one data folder per process).
    let cfg_a2 = dir.join("a2.json");
    write_config(&cfg_a2, &config("a", free_port()));
    let (ok, out) = run("serve", &cfg_a2);
    assert!(!ok);
    assert!(out.contains("another lp-server process"), "{out}");

    // A session opened on A works on B; a logout on B ends it on A.
    let admin = srv_a.login("admin");
    assert_eq!(
        srv_b
            .call("GET", "/api/v1/session", Some(&admin), None)
            .status,
        200
    );
    let vera = srv_b.login("vera");
    assert_eq!(
        srv_a
            .call("GET", "/api/v1/session", Some(&vera), None)
            .status,
        200
    );
    assert_eq!(
        srv_b
            .call("DELETE", "/api/v1/session", Some(&vera), None)
            .status,
        204
    );
    assert_eq!(
        srv_a
            .call("GET", "/api/v1/session", Some(&vera), None)
            .status,
        401
    );

    // Project and roles: created on B, roles set on A.
    let pid = srv_b.ok(
        "POST",
        "/api/v1/projects",
        &admin,
        Some(json!({"name": "Press line"})),
        201,
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    for (u, roles) in [
        ("alice", json!(["author", "safety-approver"])),
        ("bob", json!(["safety-approver"])),
    ] {
        let r = srv_a.call(
            "PUT",
            &format!("/api/v1/projects/{pid}/members/{u}"),
            Some(&admin),
            Some(json!({ "roles": roles })),
        );
        assert_eq!(r.status, 204, "{}", r.text());
    }

    // Interleaved writes from both processes at the same time: unique ids, one chain.
    std::thread::scope(|sc| {
        for t in 0..4 {
            let (srv_a, srv_b, admin) = (&srv_a, &srv_b, &admin);
            sc.spawn(move || {
                for i in 0..5 {
                    let s = if (t + i) % 2 == 0 { srv_a } else { srv_b };
                    s.ok(
                        "POST",
                        "/api/v1/projects",
                        admin,
                        Some(json!({ "name": format!("Line {t}-{i}") })),
                        201,
                    );
                }
            });
        }
    });
    let list_a = srv_a.ok("GET", "/api/v1/projects", &admin, None, 200);
    let list_b = srv_b.ok("GET", "/api/v1/projects", &admin, None, 200);
    assert_eq!(list_a, list_b);
    let mut ids: Vec<_> = list_a
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), 21, "{ids:?}");

    // Failed logins on both processes count towards one lockout.
    for i in 0..lp_auth::LOCKOUT_THRESHOLD {
        let s = if i % 2 == 0 { &srv_a } else { &srv_b };
        assert_eq!(s.login_as("vera", "not the password").status, 401);
    }
    for s in [&srv_a, &srv_b] {
        let r = s.login_as("vera", PW);
        assert_eq!((r.status, r.code().as_str()), (429, "auth.locked"));
    }

    // An analysis started on A: its job followed on B, its result read on B (shared objects).
    let alice = srv_a.login("alice");
    let r = srv_a.call(
        "POST",
        &format!("/api/v1/projects/{pid}/analyses"),
        Some(&alice),
        Some(json!({
            "title": "Release logic edit",
            "old_path": "press/old",
            "new_path": "press/new",
            "register_path": "press/register.json",
            "hints_path": "press/hints.json"
        })),
    );
    assert_eq!(r.status, 202, "{}", r.text());
    let jid = r.json()["id"].as_str().unwrap().to_owned();
    let until = Instant::now() + Duration::from_mins(2);
    let job = loop {
        let j = srv_b.ok(
            "GET",
            &format!("/api/v1/projects/{pid}/jobs/{jid}"),
            &alice,
            None,
            200,
        );
        if j["state"] == "done" || j["state"] == "failed" {
            break j;
        }
        assert!(Instant::now() < until, "job did not finish: {j}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(job["state"], "done", "{job}");
    let aid = job["analysis_id"].as_str().unwrap().to_owned();
    let path = format!("/api/v1/projects/{pid}/analyses/{aid}");
    let d = srv_b.ok("GET", &path, &alice, None, 200);
    assert_eq!(
        d["summary"]["counts"],
        json!({"affected": 1, "not_affected": 1, "unknown": 0})
    );

    // Four-eyes across processes: dispositions on B, submitted on A; the author cannot
    // approve on B; another approver approves on A.
    for f in d["findings"].as_array().unwrap() {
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
        srv_b.ok(
            "PUT",
            &format!("{path}/findings/{}/disposition", f["id"].as_str().unwrap()),
            &alice,
            Some(json!({"kind": kind, "justification": "Checked against the evidence path during the review."})),
            200,
        );
    }
    let decide = format!("{path}/decisions");
    srv_a.ok(
        "POST",
        &decide,
        &alice,
        Some(json!({"action": "submit"})),
        200,
    );
    let approve =
        json!({"action": "approve", "reason": REASON, "password": PW, "statement_confirmed": true});
    let r = srv_b.call("POST", &decide, Some(&alice), Some(approve.clone()));
    assert_eq!((r.status, r.code().as_str()), (403, "four-eyes.author"));
    let bob = srv_b.login("bob");
    let d = srv_a.ok("POST", &decide, &bob, Some(approve), 200);
    assert_eq!(d["summary"]["status"], "approved", "{d}");
    let rec = srv_b.call("GET", &format!("{path}/record"), Some(&bob), None);
    assert_eq!(rec.status, 200);

    // Both stop on SIGTERM; nothing secret in their logs.
    let (log_a, log_b) = (srv_a.log.clone(), srv_b.log.clone());
    assert!(srv_a.stop().success());
    assert!(srv_b.stop().success());
    for l in [&log_a, &log_b] {
        let t = std::fs::read_to_string(l).unwrap();
        assert!(!t.contains(PW) && !t.contains("postgres://"), "{t}");
        assert!(
            !t.contains(&admin.csrf) && !t.contains(&alice.cookie),
            "{t}"
        );
    }

    // Each process's configuration passes verify-store; the audit log is one chain that the
    // signed checkpoint in the shared folder covers.
    for c in [&cfg_a, &cfg_b] {
        let (ok, out) = run("verify-store", c);
        assert!(ok, "{out}");
        assert!(out.contains("object store"), "{out}");
    }
    let c = lp_server::Config::load(&cfg_a).unwrap();
    let s = lp_server::AppState::open(c, std::sync::Arc::new(lp_server::SystemClock)).unwrap();
    let log = s.audit_log_bytes().unwrap();
    drop(s);
    let cp = std::fs::read(cas.join(lp_server::integrity::CHECKPOINT_FILE)).unwrap();
    let key = FileSigner::from_seed(&[42; 32]).public_key();
    let v = lp_evidence::audit::verify_log(&log, Some((&cp, &key)));
    assert!(v.passed(), "{}", v.render_text());
    // The shared checkpoint names the last entry (no process put an older head over it).
    let cut = log[..log.len() - 1]
        .iter()
        .rposition(|b| *b == b'\n')
        .map(|i| &log[..=i])
        .unwrap();
    assert!(!lp_evidence::audit::verify_log(cut, Some((&cp, &key))).passed());
    let entries = lp_evidence::audit::verify_chain(&log).unwrap();
    let count = |a: &str| entries.iter().filter(|e| e.input.action == a).count();
    assert_eq!(count("project-create"), 21);
    assert_eq!(count("approval"), 1);
    assert!(
        !dir.join("a")
            .join(lp_server::integrity::CHECKPOINT_FILE)
            .exists()
    );
}

/// ADR-0056 §3 (ADR-0051 lead decision 4): a job owned by a process that died does not stay
/// open for the others. Two processes on one PostgreSQL store with a 2-second job lease and an
/// analyzer launcher that only sleeps, so the job stays running. While A lives, B sees the job
/// open well past the lease (A renews it); after A is killed with SIGKILL, B reports the job
/// failed with `job.lease-expired` once the lease ran out, counts it no longer against the
/// queue, and A, started again, shows the same failed job.
#[cfg(unix)]
#[test]
fn a_job_of_a_killed_process_fails_after_its_lease() {
    const LEASE: u64 = 2;
    let Some(url) = std::env::var("LP_TEST_PG_URL")
        .ok()
        .filter(|u| !u.is_empty())
    else {
        return;
    };
    let dir = fresh("lease");
    let (root, key) = inputs(&dir);
    let pg = lp_server::testing::test_store(&url, "lp-mp-lease", &dir.join("pg")).unwrap();
    let cas = dir.join("cas");
    std::fs::create_dir_all(&cas).unwrap();
    let analyzer = analyzer_bin();
    let config = |data: &str, port: u16| {
        json!({
            "bind": format!("127.0.0.1:{port}"),
            "data_dir": dir.join(data),
            "input_root": root,
            "signing_key": key,
            "analyzer": {
                "program": analyzer,
                "sandbox": sandbox_mode(&analyzer),
                // The analysis never starts: the launcher sleeps in its place.
                "launcher": ["/bin/sh", "-c", "exec sleep 20"],
                "job_lease_secs": LEASE,
            },
            "store": {
                "kind": "postgres",
                "url_file": pg.url_file,
                "migration_url_file": pg.migration_url_file,
                "app_role": pg.app_role,
                "cas_dir": cas,
            },
        })
    };
    let (cfg_a, cfg_b) = (dir.join("a.json"), dir.join("b.json"));
    write_config(&cfg_a, &config("a", free_port()));
    write_config(&cfg_b, &config("b", free_port()));
    add_users(&cfg_a);
    let srv_a = Server::start(&cfg_a, &dir.join("a.log"));
    let srv_b = Server::start(&cfg_b, &dir.join("b.log"));
    // The configuration warns that the lease is shorter than twice the lock timeout.
    assert!(
        srv_a.log_text().contains("job_lease_secs (2)"),
        "{}",
        srv_a.log_text()
    );

    let admin = srv_a.login("admin");
    let pid = srv_a.ok(
        "POST",
        "/api/v1/projects",
        &admin,
        Some(json!({"name": "Press line"})),
        201,
    )["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let r = srv_a.call(
        "PUT",
        &format!("/api/v1/projects/{pid}/members/alice"),
        Some(&admin),
        Some(json!({ "roles": ["author"] })),
    );
    assert_eq!(r.status, 204, "{}", r.text());
    let alice = srv_a.login("alice");
    let start = json!({
        "title": "Release logic edit",
        "old_path": "press/old",
        "new_path": "press/new",
        "register_path": "press/register.json",
        "hints_path": "press/hints.json"
    });
    let r = srv_a.call(
        "POST",
        &format!("/api/v1/projects/{pid}/analyses"),
        Some(&alice),
        Some(start.clone()),
    );
    assert_eq!(r.status, 202, "{}", r.text());
    let jid = r.json()["id"].as_str().unwrap().to_owned();
    let job = format!("/api/v1/projects/{pid}/jobs/{jid}");

    // A is alive: B sees the job open for more than twice the lease.
    let alive_until = Instant::now() + Duration::from_secs(2 * LEASE + 2);
    let mut seen = std::collections::BTreeSet::new();
    while Instant::now() < alive_until {
        let j = srv_b.ok("GET", &job, &alice, None, 200);
        let state = j["state"].as_str().unwrap().to_owned();
        assert!(state == "queued" || state == "running", "{j}");
        seen.insert(state);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert!(seen.contains("running"), "{seen:?}");

    // A dies without clean-up.
    srv_a.kill();
    let killed = Instant::now();
    let failed = loop {
        let j = srv_b.ok("GET", &job, &alice, None, 200);
        if j["state"] != "queued" && j["state"] != "running" {
            break j;
        }
        assert!(
            killed.elapsed() < Duration::from_secs(LEASE + 15),
            "still open {:?} after SIGKILL: {j}",
            killed.elapsed()
        );
        std::thread::sleep(Duration::from_millis(100));
    };
    let waited = killed.elapsed();
    assert_eq!(failed["state"], "failed", "{failed}");
    assert_eq!(failed["error"]["code"], "job.lease-expired", "{failed}");
    assert!(
        failed["error"]["detail"]
            .as_str()
            .unwrap()
            .contains("start the analysis again"),
        "{failed}"
    );
    assert!(failed["analysis_id"].is_null(), "{failed}");
    // Not before the lease could have run out (the last renewal was at most a quarter of the
    // lease before the kill; times are whole seconds).
    assert!(waited >= Duration::from_secs(LEASE - 1), "{waited:?}");
    assert!(
        srv_b
            .log_text()
            .contains("lease of 2 s expired (job.lease-expired)"),
        "{}",
        srv_b.log_text()
    );
    // The failed job no longer counts against the author's open jobs: four more are accepted
    // on B (the limit is four open jobs per author).
    let mut more = Vec::new();
    for _ in 0..4 {
        let r = srv_b.call(
            "POST",
            &format!("/api/v1/projects/{pid}/analyses"),
            Some(&alice),
            Some(start.clone()),
        );
        assert_eq!(r.status, 202, "{}", r.text());
        more.push(r.json()["id"].as_str().unwrap().to_owned());
    }
    let r = srv_b.call(
        "POST",
        &format!("/api/v1/projects/{pid}/analyses"),
        Some(&alice),
        Some(start),
    );
    assert_eq!((r.status, r.code().as_str()), (429, "job.limit"));

    // A starts again: the job stays failed there too; B's own jobs are not touched by A.
    let srv_a = Server::start(&cfg_a, &dir.join("a2.log"));
    let j = srv_a.ok("GET", &job, &alice, None, 200);
    assert_eq!(j["error"]["code"], "job.lease-expired", "{j}");
    for id in &more {
        let j = srv_a.ok(
            "GET",
            &format!("/api/v1/projects/{pid}/jobs/{id}"),
            &alice,
            None,
            200,
        );
        assert!(j["state"] == "queued" || j["state"] == "running", "{j}");
    }
    // Nothing was imported and nothing about jobs was audited.
    let d = srv_a.ok("GET", &format!("/api/v1/projects/{pid}"), &alice, None, 200);
    assert_eq!(d["analyses"], json!([]), "{d}");
    drop(srv_a);
    drop(srv_b);
}
