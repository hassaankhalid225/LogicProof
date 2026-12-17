# lp-oidc — design notes

`OpenID` Connect relying party for `lp-server` (ADR-0041; ADR-0011 option A; PRD F-071,
FR-081; ARCHITECTURE §14). The server routes, account linking, sign-in requests and the
approval re-authentication live in `services/api/src/sso.rs` (API-19 in
`services/api/DESIGN_NOTES.md`). The test-only mock provider is `lp-oidc-mock` (OIDC-11).

Specifications read for this crate (accessed 2026-12-16): OpenID Connect Core 1.0
(https://openid.net/specs/openid-connect-core-1_0.html, §2, §3.1.2.1, §3.1.3.7; the page was
read up to about a third, so §15.1 was **not** read), Discovery 1.0
(https://openid.net/specs/openid-connect-discovery-1_0.html, §4), RP-Initiated Logout 1.0
(https://openid.net/specs/openid-connect-rpinitiated-1_0.html), RFC 7636 PKCE
(https://www.rfc-editor.org/rfc/rfc7636.html), RFC 6749 §2.3.1
(https://www.rfc-editor.org/rfc/rfc6749.html), RFC 7515 Appendix A.2 and RFC 7517 Appendix
A.2 (https://www.rfc-editor.org/rfc/rfc7515.txt, https://www.rfc-editor.org/rfc/rfc7517.txt; the
published RSA example keys used as test vectors).

## OIDC-01 Scope and the one outbound path

- The crate is the only code in LogicProof that opens a network connection (NFR-030 keeps
  everything else local). It connects only when an administrator configures `sso`, and only
  to the issuer's `host:port`, the static endpoints' hosts and `extra_hosts` (OIDC-04).
- `deny.toml` bans HTTP client crates (`reqwest`, `hyper-rustls`, hyper's `client` feature,
  …). The crate therefore speaks HTTP/1.1 itself on `rustls` + `tokio-rustls` + `httparse`
  (all Apache-2.0/MIT/ISC, `cargo deny check` clean). The `openidconnect` crate that ADR-0011
  named does not pass `just deny` (ADR-0041 decision 1, with the evidence).
- The crate reads no clock: every call takes `now` (seconds since the Unix epoch), so tests
  drive time and the server's `Clock` is the one source.

## OIDC-02 Flow (authorization code + PKCE S256, `state`, `nonce`)

- `begin(purpose, now)` draws 32 random bytes for `state`, 32 for `nonce` and 48 for the PKCE
  verifier (64 base64url characters, inside RFC 7636 §4.1's 43–128), plus a 32-byte browser
  binding. The request carries `response_type=code`, `client_id`, `redirect_uri`,
  `scope=openid` + `extra_scopes`, `state`, `nonce`, `code_challenge` (S256 of the verifier,
  checked against RFC 7636 Appendix B) and `code_challenge_method=S256`. Re-authentication
  adds `prompt=login` and `max_age=0` (OIDC-08).
- Flows are kept in memory, keyed by SHA-256 of `state`, at most `MAX_FLOWS` (10 000), for
  `FLOW_TTL_SECS` (600 s). When the table is full the oldest *sign-in* flow is dropped first;
  link and re-authentication flows (only a signed-in person can start them) go only when no
  sign-in flow is left, so an anonymous flood of sign-in starts cannot cancel an approver's
  re-authentication (internal review OIDC-R-02, 2026-12-17). `take_flow` removes the flow before any
  check, so a `state` is single use even when the rest fails; it then requires the browser
  binding (the `lp_sso` cookie) to match, in constant time.
- `finish` redeems the code at the token endpoint with the verifier (client authentication
  `client_secret_basic` with form-encoded id and secret per RFC 6749 §2.3.1, or
  `client_secret_post`, or `none`), verifies the ID token (OIDC-05, OIDC-06) and, for
  re-authentication, `auth_time` (OIDC-08). Only the OAuth `error` code of a token-endpoint
  refusal is kept; `error_description` and bodies are never logged.
- The access token is not used and not kept. The ID token is kept in the server session
  (`Hidden`, zeroised on drop, `Debug` prints `<hidden>`) only as `id_token_hint` for logout.

## OIDC-03 URLs

`url.rs` accepts `https://` only; `http://` only for `localhost` and loopback addresses (the
redirect URI of a site without TLS, and tests). User info (`user:pass@`), fragments, non-ASCII
hosts and bad ports are refused. Query strings are built with `application/x-www-form-urlencoded`
encoding (RFC 6749 Appendix B).

## OIDC-04 HTTP client

- One request per connection (`Connection: close`), whole exchange under one timeout
  (`timeout_secs`, default 10 s, 1–60), response at most 1 MiB, head at most 16 KiB and 64
  header fields. `Content-Length` conflicts, `Transfer-Encoding` other than `chunked` and any
  `Content-Encoding` other than `identity` are refused; `Content-Length` must be digits only
  and a chunk size hex digits only (no sign; OIDC-R-03). A connection end without TLS
  `close_notify` is accepted only when the response is already complete by its
  `Content-Length` or chunked framing; a body delimited by the connection end must end with
  `close_notify`, so an attacker on the path cannot cut it short (OIDC-R-01). No redirects,
  no proxy, no compression, no cookies.
- Trust: the system store (`rustls-native-certs`) or, when `ca_file` is set, only the
  certificates in that PEM file. Certificates and host names are always checked; there is no
  switch to turn the checks off.
- Host allow-list: a URL whose `host:port` is not allowed is refused before connecting —
  including endpoints named by the discovery document.
- `rustls` 0.23.48 deprecates `crypto::ring::default_provider()` (it lacks post-quantum key
  exchange); `aws-lc-rs`, the alternative, is not on the licence allow-list. `http::ring_provider()`
  wraps the call with a documented `allow(deprecated)` (ADR-0041 decision 1, residual risk).

## OIDC-05 JOSE (`jose.rs`)

- Algorithms: an allow-list from the configuration (default `RS256`, `PS256`, `ES256`,
  `EdDSA`; also `RS384`, `RS512`, `PS384`, `PS512`, `ES384`). `none` and every `HS*` are
  refused at parse time whatever the configuration says: the client never uses a symmetric
  key, so a token "signed" with the public key as HMAC secret cannot verify (algorithm
  confusion test in `tests/flow.rs`).
- Header parameters `crit`, `jku`, `jwk`, `x5u`, `x5c`, `b64`, `zip`, `enc` are refused (no key
  from the token itself, no unencoded payloads, no encryption). `typ`, when present, must be
  `JWT` or `application/jwt` (case-insensitive): a token typed as an access token (`at+jwt`,
  RFC 9068 §2.1), a logout token or anything else is refused (explicit typing, RFC 8725 §2.8,
  §3.11; OIDC-R-04). Compact JWS at most 16 KiB.
- Keys: RSA (2048–8192 bits, `ring`'s `*_2048_8192_*` verifiers), EC P-256/P-384 (fixed-size
  signatures), Ed25519. A key must fit the algorithm (`kty`, `crv`, JWK `alg` if present);
  keys with `use` other than `sig`, `key_ops` without `verify`, private members (`d`), `oct`
  keys and malformed sizes are skipped. At most 64 keys.
- With a `kid`: exactly the key with that id must fit. Without `kid`: exactly one fitting key
  must exist; several candidates are refused rather than tried in turn.

## OIDC-06 ID-token claims (`claims.rs`, OpenID Connect Core §3.1.3.7)

- `iss` equals the configured issuer exactly; `aud` contains `client_id` and no other
  audience; `azp`, if present, equals `client_id`; `exp` in the future and `iat` not in the
  future, both with the configured skew (`clock_skew_secs`, default 60, at most 300);
  `iat` at most 600 s + skew old; `nbf` respected; `nonce` equals the flow's nonce (constant
  time). `sub` non-empty, at most 255 bytes, no control characters.
- Display hints (`name`, `preferred_username`, `email`) are dropped when they hold control,
  bidirectional-override or invisible characters (OIDC-R-07); they are never used to identify
  anyone. `email_verified` is not read: an e-mail hint may be one the person typed at the
  provider (the administrator's list says the values are hints only).
- NumericDate values may be JSON integers or decimals (floored).
- Refusal reasons are short codes (`iss`, `aud`, `azp`, `exp`, `iat`, `nonce`, `alg`, `kid`,
  `signature`, …) that go into the audit entry `sso.refused`; never token content.

## OIDC-07 Discovery and key caching

- Discovery: `<issuer>/.well-known/openid-configuration`; the document's `issuer` must equal
  the configured issuer exactly (Discovery §4). Every endpoint must be HTTPS and on an
  allowed host. A provider whose `code_challenge_methods_supported` lists methods without
  `S256` is refused. The document is cached `CACHE_TTL_SECS` (1 h); when a refresh fails the
  last good document is reused. At most one discovery request starts per
  `DISCOVERY_RETRY_SECS` (10 s), however many sign-ins start at once; meanwhile the stale
  document is used, or, before the first one, the sign-in is refused (`sso.unavailable`;
  internal review OIDC-R-06).
- `endpoints` in the configuration skips discovery entirely (air-gapped providers);
  `jwks_file` replaces the JWK set fetch with a local file.
- The JWK set is cached for 1 h. A token with an unknown `kid` triggers one refetch, at most
  once per `JWKS_MIN_REFRESH_SECS` (60 s) — so key rotation is followed without letting
  forged `kid`s hammer the provider (test `key_rotation_is_followed_at_most_once_a_minute`).

## OIDC-08 Re-authentication for approvals

ADR-0011 asks for re-authentication within 5 minutes before an approval. For single sign-on
sessions it happens at the provider: the request carries `prompt=login` and `max_age=0`
(Core §3.1.2.1: "max_age=0 is equivalent to prompt=login"; with `max_age`, `auth_time` is
REQUIRED in the ID token). `check_reauth` then requires `auth_time` to be present, not before
the flow started (minus skew), not in the future (plus skew) and at most
`REAUTH_MAX_AGE_SECS` (300 s) old. A provider that ignores `prompt=login` returns an old
`auth_time` and is refused (`sso.reauth-stale`). The server binds the result to the session
that asked and to the linked `(iss, sub)` (API-19).

## OIDC-09 Configuration and the client secret

`SsoConfig` (`deny_unknown_fields`) is the `sso` section of the server configuration; see
`deploy/README.md` for the fields. The client secret is read from `client_secret_file`: on
Unix the file must not be readable or writable by group or others (`chmod 600`), at most
4 KiB, first line only; the value is held in `Zeroizing` memory and never printed (errors name
the file, not its content). `redirect_uri` must end in the server's callback path
`/api/v1/sso/callback`.

## OIDC-10 RP-initiated logout

When the discovery document (or `endpoints`) names an `end_session_endpoint`, `logout_url`
builds `<end_session_endpoint>?client_id=…&id_token_hint=…[&post_logout_redirect_uri=…]`
(RP-Initiated Logout 1.0; `id_token_hint` RECOMMENDED). The server ends its own session first
and hands the URL to the browser; without the endpoint, logout is local only.

## OIDC-11 Tests

- Unit tests per module (URL rules, HTTP parsing with chunked bodies and limits, JOSE
  parsing, every claim rule, configuration and secret-file checks, PKCE known answer from
  RFC 7636 Appendix B, RFC 7515 A.2 RS256 known-answer signature) and property tests
  (`proptest`: arbitrary bytes never panic the HTTP response parser or the JWS parser; an
  expired token or a foreign audience is always refused).
- `tests/flow.rs`: the client against `lp-oidc-mock` over real TLS on 127.0.0.1 — the happy
  path for RS256, ES256 and EdDSA; wrong signature, unknown `kid`, `HS256` with the public
  key, `none`, wrong/extra `aud`, `azp`, `iss`, expired, `iat` in the future, wrong `nonce`,
  a disallowed algorithm; replayed `state` and a foreign browser binding; wrong and missing
  PKCE verifier (the mock refuses with `invalid_grant`); `client_secret_post` and a wrong
  secret; stale and missing `auth_time` for re-authentication; key rotation; discovery
  issuer mismatch, no S256, an untrusted CA; static endpoints with a local JWK set.
- `lp-oidc-mock` is **test only** (`publish = false` like every workspace crate; the offline
  bundle does not ship it; only `lp-server`'s dev-dependencies and the E2E setup use it): RSA keys are the
  RFC 7515/7517 published examples (never secret), EC/Ed25519 keys and the TLS CA are
  generated per run, it listens on 127.0.0.1 only.

## OIDC-12 Internal review (2026-12-17)

`docs/security/OIDC_INTERNAL_REVIEW.md` reviews this crate and the server routes (findings
OIDC-R-01..). It is an internal review and does not replace the external review ADR-0041
requires before single sign-on is used in a pilot.
