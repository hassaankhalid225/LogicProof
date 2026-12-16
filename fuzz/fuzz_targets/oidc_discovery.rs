//! Fuzz target: the OpenID Provider discovery path of lp-oidc as far as its public API reaches.
//! `OidcClient::discover` itself is private and async (it fetches the document over TLS), so
//! this target runs the same steps on untrusted bytes: HTTP response parse
//! (`http::parse_response`), the JSON object check, then every endpoint string through
//! `Url::https` (the parser discovery uses) and `Url::https_or_loopback_http`, plus the
//! query builder used for the authorization URL. Must never panic.
//!
//! Input: an HTTP response; if it does not parse, the bytes are tried as the JSON document.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_oidc::http::parse_response;
use lp_oidc::url::Url;
use serde_json::Value;

/// lp-oidc's MAX_RESPONSE_BYTES (1 MiB; not re-exported by the crate).
const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

const ENDPOINTS: [&str; 5] = [
    "issuer",
    "authorization_endpoint",
    "token_endpoint",
    "jwks_uri",
    "end_session_endpoint",
];

fn check_url(s: &str) {
    for parsed in [Url::https(s), Url::https_or_loopback_http(s)] {
        if let Ok(u) = parsed {
            assert!(u.path_query().starts_with('/'), "path without leading slash");
            let _ = (u.authority(), u.ip(), u.is_tls(), u.port(), u.host());
            let q = u.with_query(&[("state", "s t&ate"), ("nonce", "ñ")]);
            assert!(q.starts_with(u.as_str()), "query builder changed the URL");
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let body = match parse_response(data, MAX_RESPONSE_BYTES, true) {
        Ok(Some(r)) => {
            let _ = r.is_json();
            r.body
        }
        _ => data.to_vec(),
    };
    let Ok(doc) = serde_json::from_slice::<Value>(&body) else {
        // Not JSON: still exercise the URL parser on the text.
        if let Ok(s) = std::str::from_utf8(data) {
            check_url(s);
        }
        return;
    };
    for name in ENDPOINTS {
        if let Some(s) = doc.get(name).and_then(Value::as_str) {
            check_url(s);
        }
    }
    if let Some(m) = doc
        .get("code_challenge_methods_supported")
        .and_then(Value::as_array)
    {
        let _ = m.iter().any(|x| x.as_str() == Some("S256"));
    }
});
