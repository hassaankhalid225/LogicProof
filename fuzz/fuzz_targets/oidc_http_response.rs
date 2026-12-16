//! Fuzz target: lp-oidc's HTTP/1.1 response parser (status line, headers, Content-Length and
//! chunked bodies). Its input comes from the network (the identity provider, or anyone between
//! it and lp-server when TLS is misconfigured), so it must never panic, never return a body over
//! the limit, also when the bytes arrive in pieces.
//!
//! Input: byte 0 chooses `eof` (bit 0) and the body limit (bits 1-2); the rest is the response.
#![no_main]

use libfuzzer_sys::fuzz_target;
use lp_oidc::http::parse_response;

// The last value is lp-oidc's MAX_RESPONSE_BYTES (1 MiB; not re-exported by the crate).
const LIMITS: [usize; 4] = [0, 16, 4096, 1024 * 1024];

fuzz_target!(|data: &[u8]| {
    let Some((&sel, buf)) = data.split_first() else {
        return;
    };
    let eof = sel & 1 == 1;
    let max_body = LIMITS[usize::from((sel >> 1) & 3)];
    let full = parse_response(buf, max_body, eof);
    if let Ok(Some(r)) = &full {
        assert!(r.body.len() <= max_body, "body over the limit");
        let _ = r.is_json();
    }
    // The client calls the parser again after every read, so prefixes (not at EOF) are parsed
    // too; they must not panic either.
    for cut in [buf.len() / 3, buf.len() / 2, buf.len().saturating_sub(1)] {
        let _ = parse_response(buf.get(..cut).unwrap_or_default(), max_body, false);
    }
});
