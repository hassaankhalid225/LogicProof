//! `lp-server`: the LogicProof on-prem API server (axum).
//!
//! Serves the REST API under `/api/v1` and the web app's static files from the same origin
//! (ARCHITECTURE §13). Rules that apply from the first line of code (ADR-0006, NFR-022,
//! NFR-030):
//!
//! - The server **never parses vendor XML, ZIP, YAML, CSV or XLSX**. Uploads go to the
//!   content-addressed store and are handed to the isolated `lp-analyzer` worker.
//! - **No outbound network.** The server contains no HTTP client; `deny.toml` bans client
//!   crates. There is no telemetry.
//! - Binds to loopback by default; exposing it on the LAN is an explicit admin decision.
//!
//! Status: skeleton (Phase 3). Only `GET /healthz` exists.
#![forbid(unsafe_code)]

use axum::{Json, Router, routing::get};
use serde::Serialize;

/// Default bind address: loopback only (secure default, `SECURE_DEVELOPMENT.md` §15.1).
pub const DEFAULT_BIND: &str = "127.0.0.1:8080";

/// Body of `GET /healthz`. Deliberately reveals no version, host or configuration details.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Health {
    /// Always `"ok"` when the process can answer requests.
    pub status: &'static str,
}

async fn healthz() -> Json<Health> {
    Json(Health { status: "ok" })
}

/// Builds the application router.
pub fn app() -> Router {
    Router::new().route("/healthz", get(healthz))
}
