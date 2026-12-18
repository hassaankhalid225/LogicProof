//! Static web app (same origin, ADR-0008) and security headers on every response.

use std::path::PathBuf;

use axum::body::Body;
use axum::extract::Request;
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

/// Content-Security-Policy of the app: same-origin only, no inline script or style, no
/// framing (the same policy as `apps/web/index.html`, plus `frame-ancestors`).
pub(crate) const CSP: &str = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; font-src 'self'; connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'self'; frame-ancestors 'none'";

/// Adds security headers; API responses are never cached.
/// The host name of a `Host` header value (port and IPv6 brackets removed, lower case).
fn host_name(v: &str) -> String {
    let v = v.trim();
    let name = if let Some(rest) = v.strip_prefix('[') {
        rest.split(']').next().unwrap_or("")
    } else {
        v.rsplit_once(':')
            .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
            .map_or(v, |(h, _)| h)
    };
    name.to_ascii_lowercase()
}

/// Refuses requests for another host name (`421 host.not-allowed`; M8 review F-15: a DNS
/// rebinding page cannot talk to the server under its own name). Requests without a host
/// (HTTP/1.0) pass.
pub(crate) async fn host_check(
    axum::extract::State(allowed): axum::extract::State<std::sync::Arc<Vec<String>>>,
    req: Request,
    next: Next,
) -> Response {
    let host = req
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(str::to_owned)
        .or_else(|| req.uri().authority().map(|a| a.as_str().to_owned()));
    if let Some(h) = host
        && !allowed.contains(&host_name(&h))
    {
        let body = lp_api_types::Problem {
            kind: "https://logicproof.invalid/problems/host.not-allowed".to_owned(),
            title: "Misdirected Request".to_owned(),
            status: 421,
            code: "host.not-allowed".to_owned(),
            detail: "this server does not answer to that host name (allowed_hosts)".to_owned(),
            violations: Vec::new(),
            findings: Vec::new(),
        };
        let mut res = (StatusCode::MISDIRECTED_REQUEST, axum::Json(body)).into_response();
        res.headers_mut().insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static("application/problem+json"),
        );
        return res;
    }
    next.run(req).await
}

pub(crate) async fn security_headers(req: Request, next: Next) -> Response {
    let is_api = req.uri().path().starts_with("/api/");
    let mut res = next.run(req).await;
    // A page that lp-server renders itself brings a narrower policy of its own (ADR-0062,
    // `page.rs`); every other response gets the app policy.
    let own = res.extensions().get::<crate::page::OwnCsp>().cloned();
    let h = res.headers_mut();
    let set = |h: &mut axum::http::HeaderMap, k: header::HeaderName, v: &'static str| {
        h.insert(k, HeaderValue::from_static(v));
    };
    match own {
        Some(crate::page::OwnCsp(v)) => {
            h.insert(header::CONTENT_SECURITY_POLICY, v);
        }
        None => set(h, header::CONTENT_SECURITY_POLICY, CSP),
    }
    set(h, header::X_CONTENT_TYPE_OPTIONS, "nosniff");
    set(h, header::X_FRAME_OPTIONS, "DENY");
    set(h, header::REFERRER_POLICY, "no-referrer");
    set(
        h,
        header::HeaderName::from_static("cross-origin-opener-policy"),
        "same-origin",
    );
    set(
        h,
        header::HeaderName::from_static("cross-origin-resource-policy"),
        "same-origin",
    );
    if is_api {
        set(h, header::CACHE_CONTROL, "no-store");
    }
    res
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "html" => "text/html; charset=utf-8",
        "js" | "mjs" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "svg" => "image/svg+xml",
        "json" => "application/json",
        "png" => "image/png",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        "txt" => "text/plain; charset=utf-8",
        _ => "application/octet-stream",
    }
}

/// Serves a file of the built web app; unknown paths that are not API paths get
/// `index.html` (client-side routes). Paths are checked like analysis paths: no `..`, no
/// links.
pub(crate) async fn serve(dist: PathBuf, uri: Uri) -> Response {
    let path = uri.path();
    if path.starts_with("/api/") || path == "/api" {
        return StatusCode::NOT_FOUND.into_response();
    }
    let rel = path.trim_start_matches('/');
    let Ok(root) = dist.canonicalize() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let file = if rel.is_empty() {
        None
    } else {
        crate::paths::resolve(&root, rel, crate::paths::Kind::File).ok()
    };
    let (target, name) = match file {
        Some(p) => (p, rel.to_owned()),
        None => (root.join("index.html"), "index.html".to_owned()),
    };
    match tokio::fs::read(&target).await {
        Ok(bytes) => {
            let cache = if name.starts_with("assets/") {
                "public, max-age=31536000, immutable"
            } else {
                "no-cache"
            };
            (
                [
                    (header::CONTENT_TYPE, content_type(&name)),
                    (header::CACHE_CONTROL, cache),
                ],
                Body::from(bytes),
            )
                .into_response()
        }
        Err(_) => StatusCode::NOT_FOUND.into_response(),
    }
}
