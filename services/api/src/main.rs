//! `lp-server` binary entry point.
#![forbid(unsafe_code)]

use std::io::BufRead as _;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use lp_i18n::{Arg, Lang, select};

/// Language of the operator messages (help, argument errors, results of `user-add`, `reseal`,
/// `verify-store`, `store-import`; ADR-0048). The `serve` log lines stay English.
static LANG: std::sync::OnceLock<Lang> = std::sync::OnceLock::new();

/// A message of `locales/*/server.ftl` in the chosen language.
fn t(id: &str, args: &[(&str, Arg)]) -> String {
    let lang = LANG.get().copied().unwrap_or(Lang::En);
    lp_i18n::catalog().map_or_else(|e| format!("[{id}: {e}]"), |c| c.fmt(lang, id, args))
}

/// An argument error and where to find the usage.
fn usage_error(msg: &str) -> String {
    format!("{msg}\n{}", t("server-see-help", &[]))
}

/// Takes `--lang <l>` / `--lang=<l>` out of the arguments and chooses the language: the
/// option, else `LOGICPROOF_LANG`, else the locale, else English (`lp_i18n::select`). An error
/// about the choice itself is given in the language of the environment, ignoring
/// `LOGICPROOF_LANG`.
fn take_lang(args: Vec<String>) -> Result<Vec<String>, String> {
    let env = |name: &str| std::env::var_os(name).map(|v| v.to_string_lossy().into_owned());
    let fallback = || {
        let _ = LANG.set(select::fallback(&env));
    };
    let (mut rest, mut value) = (Vec::with_capacity(args.len()), None::<String>);
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        let v = if a == "--lang" {
            if let Some(v) = it.next() {
                v
            } else {
                fallback();
                return Err(usage_error(&t(
                    "server-needs-value",
                    &[("option", Arg::from("--lang"))],
                )));
            }
        } else if let Some(v) = a.strip_prefix("--lang=") {
            v.to_owned()
        } else {
            rest.push(a);
            continue;
        };
        if value.replace(v).is_some() {
            fallback();
            return Err(usage_error(&t(
                "server-given-twice",
                &[("option", Arg::from("--lang"))],
            )));
        }
    }
    match select::choose(value.as_deref(), &env) {
        Ok(c) => {
            let _ = LANG.set(c.lang);
            Ok(rest)
        }
        Err(select::ChoiceError::Option(v)) => {
            fallback();
            Err(usage_error(&t(
                "server-lang-invalid",
                &[("value", Arg::from(v))],
            )))
        }
        Err(select::ChoiceError::Variable(v)) => {
            fallback();
            Err(t(
                "server-lang-env-invalid",
                &[
                    ("variable", Arg::from(select::LANG_VAR)),
                    ("value", Arg::from(v)),
                ],
            ))
        }
    }
}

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
    let cmd = it
        .next()
        .cloned()
        .ok_or_else(|| usage_error(&t("server-no-command", &[])))?;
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
                .ok_or_else(|| usage_error(&t("server-needs-value", &[("option", Arg::from(x))])))
        };
        match x.as_str() {
            "--config" => a.config = Some(PathBuf::from(val()?)),
            "--username" => a.username = Some(val()?),
            "--display-name" => a.display_name = Some(val()?),
            "--admin" => a.admin = true,
            "--from" => a.from = Some(PathBuf::from(val()?)),
            other => {
                return Err(usage_error(&t(
                    "server-unknown-argument",
                    &[("argument", Arg::from(other))],
                )));
            }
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
    // Configuration that works but probably not as meant (ADR-0062); never refused.
    for w in state.config().start_warnings() {
        log(&w);
    }
    // The peer address is the client address of the single sign-on rate limits (ADR-0056).
    let r = axum::serve(
        listener,
        lp_server::app(Arc::clone(&state))
            .into_make_service_with_connect_info::<std::net::SocketAddr>(),
    )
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
    let required = |o: &str| t("server-required", &[("option", Arg::from(o))]);
    let username = a
        .username
        .as_deref()
        .ok_or_else(|| required("--username"))?;
    let display = a
        .display_name
        .as_deref()
        .ok_or_else(|| required("--display-name"))?;
    let mut line = zeroize::Zeroizing::new(String::new());
    std::io::stdin().lock().read_line(&mut line).map_err(|e| {
        t(
            "server-password-read-failed",
            &[("error", Arg::from(e.to_string()))],
        )
    })?;
    let pw = line.trim_end_matches(['\r', '\n']);
    let id = lp_server::add_user(
        config,
        &lp_server::SystemClock,
        username,
        display,
        pw,
        a.admin,
    )?;
    out(&t(
        "server-user-added",
        &[
            ("username", Arg::from(username)),
            ("id", Arg::from(id.clone())),
        ],
    ));
    Ok(())
}

fn verify_store(config: &lp_server::Config) -> Result<(), String> {
    let r = lp_server::verify_store(config, &lp_server::SystemClock)?;
    out(&t(
        "server-store-verified",
        &[
            ("kind", Arg::from(r.kind.to_string())),
            ("entries", Arg::from(r.audit_entries)),
            ("seq", Arg::from(r.head.0)),
            ("entry_hash", Arg::from(r.head.1.clone())),
        ],
    ));
    out(&t(
        "server-state-sha256",
        &[("sha256", Arg::from(r.state_sha256.clone()))],
    ));
    out(&t(
        "server-objects",
        &[
            ("objects", Arg::from(r.objects_referenced)),
            ("problems", Arg::from(r.problems.len())),
        ],
    ));
    out(&t(
        "server-object-store",
        &[
            ("path", Arg::from(r.cas_root.display().to_string())),
            ("objects", Arg::from(r.objects_stored)),
        ],
    ));
    for n in &r.notes {
        out(&format!("NOTE {n}"));
    }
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
    let from = a.from.as_deref().ok_or_else(|| {
        t(
            "server-required",
            &[("option", Arg::from("--from <data folder>"))],
        )
    })?;
    let r = lp_server::import_file_store(config, from, &lp_server::SystemClock)?;
    out(&t(
        "server-store-imported",
        &[
            ("entries", Arg::from(r.audit_entries)),
            ("sha256", Arg::from(r.state_sha256.clone())),
            ("objects", Arg::from(r.objects_copied)),
            ("added", Arg::from(r.audit_added)),
        ],
    ));
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match take_lang(std::env::args().skip(1).collect()) {
        Ok(a) => a,
        Err(e) => {
            log(&e);
            return ExitCode::from(2);
        }
    };
    if matches!(
        args.first().map(String::as_str),
        None | Some("--help" | "-h")
    ) {
        out(&t("server-help", &[]));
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
        log(&usage_error(&t(
            "server-required",
            &[("option", Arg::from("--config"))],
        )));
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
        "reseal" => lp_server::reseal(&config, &lp_server::SystemClock).map(|digest| {
            out(&t(
                "server-sealed",
                &[("sha256", Arg::from(digest.clone()))],
            ));
        }),
        "verify-store" => verify_store(&config),
        "store-import" => store_import(&a, &config),
        other => {
            log(&usage_error(&t(
                "server-unknown-command",
                &[("command", Arg::from(other))],
            )));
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
