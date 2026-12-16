//! **TEST ONLY.** Runs the mock OpenID Connect provider for the E2E journeys.
//!
//! `lp-oidc-mock --redirect-uri <uri> --ca-out <file> --info-out <file> [--client-id <id>]
//! [--client-secret <s>] [--port <n>]`: writes the throwaway CA (PEM) and `{"issuer": …}` to
//! the given files once listening, then serves until stopped (SIGTERM or Ctrl-C).
#![forbid(unsafe_code)]

use std::sync::Arc;

#[allow(clippy::print_stderr, reason = "command-line tool")]
fn usage(msg: &str) -> ! {
    eprintln!("lp-oidc-mock: {msg}");
    std::process::exit(2);
}

#[tokio::main(flavor = "multi_thread", worker_threads = 2)]
async fn main() {
    let mut client_id = "logicproof".to_owned();
    let mut client_secret = None;
    let mut redirect_uri = None;
    let mut ca_out = None;
    let mut info_out = None;
    let mut port = 0u16;
    let mut args = std::env::args().skip(1);
    while let Some(a) = args.next() {
        let mut v = || {
            args.next()
                .unwrap_or_else(|| usage(&format!("{a} needs a value")))
        };
        match a.as_str() {
            "--client-id" => client_id = v(),
            "--client-secret" => client_secret = Some(v()),
            "--redirect-uri" => redirect_uri = Some(v()),
            "--ca-out" => ca_out = Some(v()),
            "--info-out" => info_out = Some(v()),
            "--port" => port = v().parse().unwrap_or_else(|_| usage("bad --port")),
            other => usage(&format!("unknown argument {other}")),
        }
    }
    let redirect_uri = redirect_uri.unwrap_or_else(|| usage("--redirect-uri is required"));
    let clock: lp_oidc_mock::Clock = Arc::new(|| {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    });
    let idp = lp_oidc_mock::MockIdp::start(lp_oidc_mock::MockOptions {
        client_id,
        client_secret,
        redirect_uri,
        port,
        clock,
    })
    .await;
    if let Some(p) = ca_out {
        std::fs::write(&p, &idp.ca_pem).unwrap_or_else(|e| usage(&format!("{p}: {e}")));
    }
    if let Some(p) = info_out {
        let info = serde_json::json!({ "issuer": idp.issuer, "port": idp.port });
        std::fs::write(&p, info.to_string()).unwrap_or_else(|e| usage(&format!("{p}: {e}")));
    }
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .unwrap_or_else(|e| usage(&e.to_string()));
        tokio::select! {
            _ = term.recv() => {}
            _ = tokio::signal::ctrl_c() => {}
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
    drop(idp);
}
