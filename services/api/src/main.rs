//! `lp-server` binary entry point.
#![forbid(unsafe_code)]

use std::io::BufRead as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

const USAGE: &str = "\
USAGE:
    lp-server serve --config <file>
    lp-server user-add --config <file> --username <name> --display-name <text> [--admin]
    lp-server reseal --config <file>
    lp-server verify-store --config <file>
    lp-server store-import --config <file> --from <data folder>

serve      Runs the server (loopback by default; see services/api/README.md).
user-add   Adds a local account to the data folder; reads the password from the first line
           of standard input. Run it while the server is stopped. The creation is written to
           the audit log (action user-create, actor lp-server.local-operator).
reseal     Seals the current state.json after you have checked it (an upgrade from a server
           without the state seal, or a restore). Run it while the server is stopped. Writes
           an audit entry (action restore, actor lp-server.local-operator). The server refuses
           to start when the state does not match its seal, the audit log is missing, or the
           log is shorter than its signed checkpoint (M8 review F-07).
verify-store
           Checks the configured store after a restore (FR-084), with every server stopped:
           the audit chain, its signed checkpoints and the state seal (as at start-up), then
           every object the state refers to against its SHA-256. Exit 0 only when all pass.
store-import
           Copies a file-store data folder (checked as at start-up) into the empty PostgreSQL
           database of the configuration (store.kind = postgres), verbatim: the same audit
           log and state, so checkpoints and approvals still verify, then appends the audit
           entries store-import and store-migration (one per database migration). Run it
           with every server stopped; see docs/user-guide/postgresql-store.md.

The configuration is a JSON file: bind, data_dir, input_root, input_root_label, signing_key,
web_dist, behind_tls, analyzer, audit_checkpoint_copy, store. The server makes no outbound network connection and sends no telemetry.";

struct Args {
    cmd: String,
    config: Option<PathBuf>,
    username: Option<String>,
    display_name: Option<String>,
    admin: bool,
    from: Option<PathBuf>,
}

fn parse(args: &[String]) -> Result<Args, String> {
    let mut it = args.iter();
    let cmd = it.next().cloned().ok_or_else(|| USAGE.to_owned())?;
    let mut a = Args {
        cmd,
        config: None,
        username: None,
        display_name: None,
        admin: false,
        from: None,
    };
    while let Some(x) = it.next() {
        let mut val = || {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{x} needs a value\n\n{USAGE}"))
        };
        match x.as_str() {
            "--config" => a.config = Some(PathBuf::from(val()?)),
            "--username" => a.username = Some(val()?),
            "--display-name" => a.display_name = Some(val()?),
            "--admin" => a.admin = true,
            "--from" => a.from = Some(PathBuf::from(val()?)),
            other => return Err(format!("unknown argument {other}\n\n{USAGE}")),
        }
    }
    Ok(a)
}

async fn ctrl_c() {
    // If the signal handler cannot be installed, run until the process is killed.
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

#[cfg(unix)]
async fn terminate() {
    use tokio::signal::unix::{SignalKind, signal};
    match signal(SignalKind::terminate()) {
        Ok(mut s) => {
            s.recv().await;
        }
        Err(_) => std::future::pending::<()>().await,
    }
}

#[cfg(not(unix))]
async fn terminate() {
    std::future::pending::<()>().await;
}

/// Ctrl-C or SIGTERM (systemd's stop): stop accepting requests, finish the open ones.
async fn shutdown_signal() {
    tokio::select! {
        () = ctrl_c() => {},
        () = terminate() => {},
    }
}

async fn serve(config: lp_server::Config) -> Result<(), String> {
    let addr = config.bind_addr()?;
    let state = lp_server::AppState::open(config, Arc::new(lp_server::SystemClock))?;
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .map_err(|e| format!("cannot bind {addr}: {e}"))?;
    log(&format!(
        "listening on http://{addr} (signing key {})",
        state.key_id()
    ));
    let r = axum::serve(listener, lp_server::app(Arc::clone(&state)))
        .with_graceful_shutdown(shutdown_signal())
        .await
        .map_err(|e| e.to_string());
    // A signed checkpoint of the audit log as this run leaves it (F-07). The log line says
    // what happened (M8 re-check N-08).
    match state.checkpoint_now() {
        Ok(()) => log("stopped; audit checkpoint written"),
        Err(e) => log(&format!(
            "stopped; the final audit checkpoint was NOT written: {e}. The last checkpoint written earlier still applies; check the data folder (disk space, permissions) before the next start"
        )),
    }
    r
}

#[allow(
    clippy::print_stderr,
    reason = "binary entry point; structured logging comes later"
)]
fn log(msg: &str) {
    eprintln!("lp-server: {msg}");
}

#[allow(clippy::print_stdout, reason = "binary entry point")]
fn out(msg: &str) {
    println!("{msg}");
}

fn user_add(a: &Args, config: &lp_server::Config) -> Result<(), String> {
    let username = a.username.as_deref().ok_or("--username is required")?;
    let display = a
        .display_name
        .as_deref()
        .ok_or("--display-name is required")?;
    let mut line = zeroize::Zeroizing::new(String::new());
    std::io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| format!("reading the password from standard input: {e}"))?;
    let pw = line.trim_end_matches(['\r', '\n']);
    let id = lp_server::add_user(
        config,
        &lp_server::SystemClock,
        username,
        display,
        pw,
        a.admin,
    )?;
    out(&format!("added {username} as {id}"));
    Ok(())
}

fn verify_store(config: &lp_server::Config) -> Result<(), String> {
    let r = lp_server::verify_store(config, &lp_server::SystemClock)?;
    out(&format!(
        "store {}: audit log {} entries, head seq {} entry_hash {}; chain, checkpoints and state seal verified",
        r.kind, r.audit_entries, r.head.0, r.head.1
    ));
    out(&format!("state sha256 {}", r.state_sha256));
    out(&format!(
        "objects referenced by the state: {}, {} problem(s)",
        r.objects_referenced,
        r.problems.len()
    ));
    for p in &r.problems {
        out(&format!("FAILED {p}"));
    }
    if r.problems.is_empty() {
        out("verify-store: ok");
        Ok(())
    } else {
        Err("verify-store: FAILED".to_owned())
    }
}

fn store_import(a: &Args, config: &lp_server::Config) -> Result<(), String> {
    let from = a
        .from
        .as_deref()
        .ok_or("--from <data folder> is required")?;
    let r = lp_server::import_file_store(config, from, &lp_server::SystemClock)?;
    out(&format!(
        "imported {} audit entries and the state (sha256 {}); {} object(s) copied; {} audit entries added (store-import, store-migration). Run `lp-server verify-store --config <file>` next.",
        r.audit_entries, r.state_sha256, r.objects_copied, r.audit_added
    ));
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if matches!(
        args.first().map(String::as_str),
        None | Some("--help" | "-h")
    ) {
        out(USAGE);
        return ExitCode::SUCCESS;
    }
    let a = match parse(&args) {
        Ok(a) => a,
        Err(e) => {
            log(&e);
            return ExitCode::from(2);
        }
    };
    let Some(cfg_path) = &a.config else {
        log(&format!("--config is required\n\n{USAGE}"));
        return ExitCode::from(2);
    };
    let config = match lp_server::Config::load(cfg_path) {
        Ok(c) => c,
        Err(e) => {
            log(&e);
            return ExitCode::from(2);
        }
    };
    let r = match a.cmd.as_str() {
        "serve" => serve(config).await,
        "user-add" => user_add(&a, &config),
        "reseal" => lp_server::reseal(&config, &lp_server::SystemClock)
            .map(|digest| out(&format!("sealed state.json (sha256 {digest})"))),
        "verify-store" => verify_store(&config),
        "store-import" => store_import(&a, &config),
        other => {
            log(&format!("unknown command {other}\n\n{USAGE}"));
            return ExitCode::from(2);
        }
    };
    match r {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            log(&e);
            ExitCode::FAILURE
        }
    }
}
