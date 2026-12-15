//! `lp-server` binary entry point.
#![forbid(unsafe_code)]

use std::net::SocketAddr;
use std::process::ExitCode;

/// Reads the bind address from `LP_SERVER_BIND`, defaulting to loopback.
fn bind_address() -> Result<SocketAddr, String> {
    let raw = std::env::var("LP_SERVER_BIND").unwrap_or_else(|_| lp_server::DEFAULT_BIND.into());
    raw.parse()
        .map_err(|e| format!("invalid LP_SERVER_BIND {raw:?}: {e}"))
}

async fn shutdown_signal() {
    // If the signal handler cannot be installed, run until the process is killed.
    if tokio::signal::ctrl_c().await.is_err() {
        std::future::pending::<()>().await;
    }
}

#[allow(
    clippy::print_stderr,
    reason = "binary entry point; structured logging comes later"
)]
#[tokio::main]
async fn main() -> ExitCode {
    let addr = match bind_address() {
        Ok(addr) => addr,
        Err(e) => {
            eprintln!("lp-server: {e}");
            return ExitCode::from(2);
        }
    };
    let listener = match tokio::net::TcpListener::bind(addr).await {
        Ok(listener) => listener,
        Err(e) => {
            eprintln!("lp-server: cannot bind {addr}: {e}");
            return ExitCode::FAILURE;
        }
    };
    eprintln!("lp-server: listening on http://{addr}");
    match axum::serve(listener, lp_server::app())
        .with_graceful_shutdown(shutdown_signal())
        .await
    {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("lp-server: {e}");
            ExitCode::FAILURE
        }
    }
}
