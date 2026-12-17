# INTERNAL review of single sign-on (`lp-oidc` and the server's SSO routes)

> **This is an INTERNAL review. It does not replace the external security review that the
> lead requires (ADR-0041, "Lead decisions", decision 1) before single sign-on is used in a
> pilot.** It was done by an agent of the same development team that wrote and now fixed the
> code. Its purpose is to find and fix what we can find ourselves and to hand the external
> reviewer a list of what was checked, changed and left open.

| | |
|---|---|
| **Date** | 2026-12-17 |
| **Code reviewed** | branch `claude/admiring-allen-rf1fdz` at `0634126` (before the fixes); fixes on the wave-3 worktree branch, commits `1d5b7b4`, `457421c`, `9163dec`, `57b3a7a` |
| **Reviewer** | Wave-3 security agent (Claude). Internal: same team as the authors; it also wrote the fixes below |
| **Result** | **No Critical or High finding. 4 Medium, 5 Low, 7 Info.** Fixed: OIDC-R-01 … R-07 (R-02 in part). Open: R-02 residual, R-08, R-09 and the Info items. Update 2026-12-17 (ADR-0056): R-08 fixed; R-09 fixed in the server (per process); R-02 residual reduced to refused new sign-in starts during a flood. SSO stays out of a pilot until the external review (ADR-0041). |

This review flags issues and suggests fixes. It does not certify the code as secure.

## 1. Scope

- `services/api/crates/lp-oidc`: `http.rs` (own HTTP/1.1 client on rustls), `jose.rs` (JWS,
  JWK sets, `ring` verification), `claims.rs` (ID-token claims), `client.rs` (discovery,
  flows, PKCE, code exchange, key cache, re-authentication, logout URL), `url.rs`,
  `config.rs`; `DESIGN_NOTES.md` OIDC-01..11; `tests/flow.rs`.
- `services/api/src/sso.rs` (routes `/api/v1/sso*`, `/api/v1/session/reauth`, admin
  requests and unlink), the logout route and the approval's use of the re-authentication
  (`services/api/src/api.rs` `logout`, `decide`), `lp_auth::SessionStore` re-authentication
  state.
- The four lp-oidc fuzz targets (`fuzz/fuzz_targets/oidc_*.rs`) and their 30-minute runs
  (`docs/security/FUZZING.md`).
- Not in scope: the mock provider `lp-oidc-mock` (test only), the web app's SSO screens
  (another agent's work), `lp-auth` password handling (M8 review).

Questions asked for every area (from the task): ID-token validation (`iss`, `aud`, `azp`,
`exp`/`nbf`/`iat` with skew, `nonce`, `auth_time` with `max_age=0`), algorithm confusion, key
selection by `kid`, JWK set refresh and caching, PKCE, `state`/CSRF, redirect handling, TLS
(rustls configuration, no verification bypass), HTTP response parsing limits, error messages
that leak data.

## 2. Method

- **Code reading** of every file in §1, line by line, against the specifications below
  (re-read on 2026-12-17 where a finding depends on them).
- **Tests** for each fix (unit tests in the crate, end-to-end tests against the mock provider
  over real TLS, server tests through the HTTP API); full `just ci` at the end (§7).
- **Fuzzing:** each lp-oidc target 1800 s under `nice -n 19` after the parser fixes
  (`docs/security/FUZZING.md`, "OIDC 30-minute runs, 2026-12-17").
- **Not done:** no test against a real identity provider (Entra ID, Keycloak); no network
  man-in-the-middle proof of concept (R-01 is shown with unit tests of the framing rule); no
  timing measurements.

Specifications (accessed 2026-12-17):

- OpenID Connect Core 1.0, https://openid.net/specs/openid-connect-core-1_0.html — §3.1.2.1
  (`max_age`: "When max_age is used, the ID Token returned MUST include an auth_time Claim
  Value"; "max_age=0 is equivalent to prompt=login"), §3.1.3.7 steps 6, 12, 13 (read only up
  to about a third of the page, as in ADR-0041).
- RFC 7515, https://www.rfc-editor.org/rfc/rfc7515.html — §4 (duplicate header names: reject
  or use the lexically last), §4.1.9 (`typ`: media types case-insensitive; a value without
  `/` is read as `application/<value>`).
- RFC 8725 (JWT Best Current Practices), https://www.rfc-editor.org/rfc/rfc8725.html — §2.8
  (cross-JWT confusion: "mitigations MUST be employed"), §3.1 (algorithm verification), §3.11
  (explicit typing).
- RFC 9068 (JWT access tokens), https://www.rfc-editor.org/rfc/rfc9068.html — §2.1 (`typ`
  `at+jwt`, to keep ID tokens and access tokens apart).
- RFC 9110 §8.6 (`Content-Length = 1*DIGIT`) and RFC 9112 §7.1 (`chunk-size = 1*HEXDIG`):
  **UNVERIFIED in this session** (grammar quoted from memory, not re-read on 2026-12-17); the
  fix is stricter than before either way.

## 3. Findings

Threat model as in the M8 review: an unauthenticated user on the office network; an
authenticated insider; an attacker on the network path between `lp-server` and the identity
provider (TLS protects the path; a cut connection is in reach); a malicious or compromised
identity provider is **out of scope** (it can sign in anyone by design).

| ID | Title | Severity (rationale) | Affected | Reasoning / evidence | Status |
|---|---|---|---|---|---|
| **OIDC-R-01** | A response whose body ends with the connection was accepted after a connection end **without** TLS `close_notify` | **Low.** Needs an attacker on the path who can cut the TCP connection. The cut body is a JSON document, which is then almost always invalid (the request fails); no case was found where a truncated discovery document, JWK set or token response parses into something weaker. Still a TLS truncation the client should not accept. | `http.rs` `exchange` (`UnexpectedEof` was treated as a normal end) | By reading; unit test `unclean_close_needs_complete_framing`. | **Fixed** (`457421c`): after an unclean end only a response complete by `Content-Length` or chunked framing is used; an end-delimited body needs `close_notify`. |
| **OIDC-R-02** | Anyone can fill the flow table (10 000) and push out pending flows, including an approver's re-authentication | **Medium.** Unauthenticated, cheap (one `GET /api/v1/sso/login` per flow, no provider contact while discovery is cached). Effect: sign-ins and approvals by SSO users fail with `sso.state` while the flood lasts (availability only; a pushed-out flow cannot be finished by anyone). | `client.rs` `begin` (evicted the oldest flow of any kind) | By reading; test `login_flood_does_not_evict_reauthentication` (fails on the old rule: the older re-authentication flow is evicted). | **Fixed in part** (`457421c`): sign-in flows are evicted first; link and re-authentication flows (only a signed-in person can start them) are evicted only by each other. **Open:** anonymous sign-in flows can still be pushed out (sign-in denial of service), see R-09. **Update 2026-12-17 (ADR-0056 §1):** the anonymous start is rate limited per client address and per process; the global limit (default 300 + 600/min) keeps `burst + 10 × per_minute` below the table size, so in one process anonymous starts can no longer fill the table and push out a pending flow (test `a_flood_from_many_addresses_cannot_push_out_a_pending_sign_in`: 12 000 starts from 12 000 addresses; fails with `sso.state` when the limit is disabled). **Residual:** a flood can still use up the global allowance, so new sign-in starts get `429` while it lasts (availability of new sign-ins only; pending sign-ins, link and re-authentication are not affected). |
| **OIDC-R-03** | `Content-Length` and chunk sizes accepted a leading `+` | **Low.** Lenient framing is a classic source of desynchronisation; here one request per connection and a trusted host limit the effect. | `http.rs` `parse_response`, `dechunk` (`str::parse`, `from_str_radix`) | Unit test `signed_lengths_are_refused`. | **Fixed** (`1d5b7b4`): digits only / hex digits only. |
| **OIDC-R-04** | No `typ` check: a JWT of another kind signed with the provider's key (an access token `at+jwt`, a logout token) is parsed like an ID token | **Low.** The token comes only from the token endpoint over TLS, and `aud`, `nonce` and `iss` must match, so a substitution needs a provider that issues such a token with our client id and our nonce. RFC 8725 §2.8 asks for a mitigation anyway. | `jose.rs` `parse` | Unit test `only_plain_jwt_typ_is_accepted`. | **Fixed** (`1d5b7b4`): `typ` absent, `JWT` or `application/jwt` (case-insensitive); anything else is refused (`sso.id-token`, reason `header`). A provider that types ID tokens differently would now be refused (fail closed); none known (UNVERIFIED for Entra ID and Keycloak, which were not tested live). |
| **OIDC-R-05** | Anyone could write audit entries and force a store write per request | **Medium.** Unauthenticated: start a sign-in flow (gives `state` and the binding cookie), then call the callback with `error=x` (no provider contact) or a made-up `code` (one token-endpoint request). Each refusal was an `sso.refused` audit entry and a full `save()` of the store. The comment "real round trips only, so the trail cannot be flooded" did not hold. Audit-trail flooding hides real events and costs disk and I/O. | `sso.rs` `refuse`, `callback` | Server test `anonymous_forged_callbacks_do_not_grow_the_audit_trail` (10 forged callbacks; the trail length is unchanged). | **Fixed** (`9163dec`): a *sign-in* refused before the provider vouched for an identity (provider `error`, token-endpoint refusal, provider unreachable) goes to the server log only. Still audited: ID-token failures (`sso.id-token`), refusals with a verified identity (disabled account, pending request) and every refusal of a link or re-authentication. |
| **OIDC-R-06** | Each concurrent sign-in start fetched the discovery document while it was missing or stale | **Low.** Unauthenticated fan-out of outbound requests to the provider (and blocked tasks up to `timeout_secs`) once per hour when the cache goes stale, or continuously while the first discovery keeps failing more than 10 s apart. | `client.rs` `metadata` (no single attempt; `meta_failed_at` only before the first success) | Test `concurrent_sign_in_starts_make_one_discovery_request` (32 parallel starts: one request when stale; one before the first document). | **Fixed** (`57b3a7a`): one attempt per `DISCOVERY_RETRY_SECS` (10 s); meanwhile the stale document is used, or the start is refused before the first document. |
| **OIDC-R-07** | Display hints could carry bidirectional overrides and invisible characters | **Low.** The administrator decides on sign-in requests by looking at provider hints (name, user name, e-mail). A person who can edit their own profile at the provider can make a hint read like someone else's name (`U+202E` etc.). The identity itself is `(iss, sub)`, and the list says hints are hints. | `claims.rs` `hint` | Unit test `spoofing_hints_are_dropped`. | **Fixed** (`1d5b7b4`): hints with control, bidi-control (`U+061C`, `U+200B`–`U+200F`, `U+2028`–`U+202E`, `U+2060`–`U+2069`, `U+FEFF`) characters are dropped. Confusable letters (Cyrillic "а" for Latin "a") are **not** handled. |
| **OIDC-R-08** | Linking needs only a live password session, and the link survives a password change | **Medium.** Someone who gets hold of a signed-in session for a few minutes (unlocked PC, stolen cookie) can link *their own* provider identity to the victim's account and keep signing in as the victim after the password is changed. Audited (`sso.link`) and shown on the account page, but nothing forces anyone to look. | `sso.rs` `start` (`purpose=link`), `link` | By reading. | **Open.** Suggested: ask for the password (re-authentication, like an approval) before a link starts; end the link (or ask the administrator) when a password is reset by an administrator; notify the person in the web app at the next sign-in. Needs a web UI change (not in this scope). **Fixed 2026-12-17 (ADR-0056 §2):** a link start needs the password just proved in the same session (`POST /api/v1/session/sso/link`, lockout applies, single use, 5 min; `sso.link-proof` otherwise); the link is audited with `proof: password`, listed with issuer, subject, time and who linked it on the account page, and removable there (`DELETE /api/v1/session/sso`, `sso.unlink` by `self`); a password change or administrator reset removes the link (`sso.unlink`, `password-change` / `password-reset`). Tests `linking_needs_the_password_and_ends_with_a_password_change`, `the_last_credential_stays_and_an_sso_session_ends_with_its_link`, e2e `sso.spec.ts`. **Not done:** a notice at the next sign-in that a link was made (the audit log and the account page show it). |
| **OIDC-R-09** | No rate limit on the anonymous SSO routes | **Medium.** `GET /api/v1/sso/login` and the callback need no session; together with R-02's residual a script can keep SSO sign-in unusable. The M8 review (F-02/F-03) noted the same gap for the password login. | `sso.rs` `start`, `callback`; no per-source limit in the server | By reading. | **Open.** Suggested: a per-source limit in the reverse proxy (documented in `deploy/README.md` by the platform work) or a small server-side token bucket per client address; split the flow table per source. **Fixed in the server 2026-12-17 (ADR-0056 §1):** token buckets per client address (IPv4, IPv6 /64) and per process for the anonymous start and for callbacks that match no pending flow; `429 sso.rate-limited` with `Retry-After`; `X-Forwarded-For` only from `rate_limit.trusted_proxies`; at most 4 096 addresses tracked. Tests `anonymous_sso_routes_are_limited_per_client_address`, `forwarded_for_counts_only_from_listed_proxies`. **Residual:** per process (several processes multiply the allowance); the password login is not limited by the server (lockout only); a reverse-proxy limit is still recommended. |
| **OIDC-R-10** | A key removed from the provider's set stays trusted up to 1 h, and longer while the JWK set cannot be fetched | **Info.** The cache keeps the last good set when a refresh fails (availability). A provider that rotates out a compromised key relies on our 1 h TTL. | `client.rs` `keys_for` | By reading. | Accepted for v1; an administrator can restart the server to drop the cache. Mention in the operator guide (open). |
| **OIDC-R-11** | `take_flow` removes the flow before checking the browser binding | **Info.** Whoever learns a `state` value (provider logs, a shared screen) can cancel that one sign-on. Never lets anyone finish it. | `client.rs` `take_flow` | By reading. | Accepted (single use is the safer order). |
| **OIDC-R-12** | The ID token travels in the logout URL (`id_token_hint`) | **Info.** As RP-Initiated Logout 1.0 recommends; the token (with `sub`, name hints) ends up in the browser history and the provider's logs. It is expired soon and audience-bound. | `client.rs` `logout_url` | By reading. | Accepted; the external reviewer may prefer `client_id` + `logout_hint` only. |
| **OIDC-R-13** | `email_verified` is not read | **Info.** The e-mail hint may be an unverified address the person typed at the provider. It is never used to identify or authorise. | `claims.rs` | By reading. | Open (UI could mark unverified addresses; web app scope). |
| **OIDC-R-14** | The response is re-parsed after every 8 KiB read | **Info.** Quadratic in the response size, bounded by 1 MiB + 16 KiB and the request timeout (about 128 parses of at most 1 MiB). | `http.rs` `exchange` | By reading. | Accepted. |
| **OIDC-R-15** | rustls `ring` provider (no post-quantum key exchange) | **Info.** Known (ADR-0041 decision 1). | `http.rs` `ring_provider` | — | Accepted by ADR-0041. |
| **OIDC-R-16** | Whether Entra ID returns `auth_time` for `max_age=0` | **Info.** Known UNVERIFIED (ADR-0041 decision 5). Fails closed. | — | — | Open until tested against a real tenant. |

## 4. Checked and found OK

- **Algorithms and alg confusion.** `Alg` has asymmetric algorithms only; `none` and `HS*`
  can never be configured or parsed; the token's `alg` must be in the configured allow-list;
  the key type and curve must fit (`Jwk::fits`), and a key's own `alg` must equal the token's
  (RFC 8725 §3.1). Covered by `none_and_hmac_are_refused`, `key_type_must_fit_the_algorithm`
  and the end-to-end `HS256` with the public key test.
- **Keys from the token.** `jwk`, `jku`, `x5u`, `x5c`, `crit`, `b64`, `zip`, `enc` refused.
  Keys come only from the configured JWK set (URL on an allowed host, or a local file).
- **Key selection by `kid`.** With a `kid`, exactly one fitting key with that id; without,
  exactly one fitting key; never "try them all". An unknown `kid` refetches the set at most
  once a minute (`JWKS_MIN_REFRESH_SECS`). Keys with `use` ≠ `sig`, `key_ops` without
  `verify`, private members (`d`), `oct` keys and bad sizes are skipped; at most 64 keys;
  RSA 2048–8192 bits (`ring`).
- **Duplicate JSON members** in header and claims: `serde_json` keeps the lexically last
  member, which RFC 7515 §4 allows.
- **Claims.** `iss` exact; `aud` must contain the client id and nothing else; `azp`, if
  present, the client id; `exp` in the future, `iat` not in the future and at most 600 s old,
  `nbf` passed — all with the configured skew, capped at 300 s; `nonce` constant-time equal;
  `sub` 1–255 bytes, no control characters. NumericDates may be decimals (floored); negative,
  non-finite and huge values refused.
- **Re-authentication (`max_age=0`).** The request carries `prompt=login` and `max_age=0`;
  `auth_time` must be present, not before the flow started (minus skew), not in the future
  (plus skew) and at most 5 min (plus skew) old. The server stores the provider's
  `auth_time` (not "now") on the session that asked (by session key), only when the identity
  is the one linked to that account and the account is enabled; the approval consumes it
  once (`take_reauth`). A password is not accepted for SSO sessions. Note: with the maximum
  skew of 300 s an `auth_time` up to 300 s *before* the request is accepted, i.e. a provider
  that ignores `prompt=login` passes if the person signed in there within the last 5 minutes;
  that still meets ADR-0011's "within 5 minutes".
- **PKCE.** S256 only; 48 random bytes → 64-character verifier (RFC 7636 §4.1 range);
  challenge checked against RFC 7636 Appendix B; discovery refuses a provider whose
  `code_challenge_methods_supported` lacks `S256`.
- **`state`, CSRF and login CSRF.** 32 random bytes; stored under its SHA-256; single use;
  10-minute lifetime; bound to the starting browser by a 32-byte value in an `HttpOnly`,
  `SameSite=Lax` cookie (`__Host-` and `Secure` behind TLS), compared in constant time; a
  repeated or malformed cookie is no binding. An attacker's authorization URL finished in a
  victim's browser (or the other way round) is refused. `link` and `reauth` starts need the
  `SameSite=Strict` session cookie, so a cross-site navigation cannot start them.
- **Redirects.** The HTTP client follows none (a 3xx is an error). The server's own
  redirects go to fixed local paths (`/?sso_error=<code>`, codes are constants or a filtered
  OAuth error code) or to the provider's authorization endpoint, whose host must be allowed;
  `post_logout_redirect_uri` comes from the configuration only. No open redirect parameter.
- **TLS.** rustls with safe default protocol versions (TLS 1.2/1.3), the system trust store
  or only the configured CA file, normal certificate and host name checks; no
  `dangerous()` configuration or custom verifier anywhere in `lp-oidc` or `services/api/src`
  (searched). SNI from the URL host.
- **Network reach.** Only https, only allow-listed `host:port` (issuer, static endpoints,
  `extra_hosts`), checked before connecting, also for every endpoint named by discovery.
  The discovery document's `issuer` must equal the configured issuer exactly.
- **HTTP parsing limits.** Head ≤ 16 KiB and 64 fields; body ≤ 1 MiB; one timeout for the
  whole exchange; conflicting `Content-Length`, `Content-Length` with `chunked`, other
  transfer codings and any content coding refused; chunk-size line ≤ 1 KiB and ≤ 8 hex
  digits. Request lines are built from URLs that contain only printable ASCII (no CR/LF), and
  parameters are form-encoded, so no header or request injection; the Basic credentials are
  form-encoded before Base64 (RFC 6749 §2.3.1).
- **Secrets.** Client secret from a file that must be `0600`, held in `Zeroizing`, never in
  errors; the request buffer holding it is zeroised; the ID token is kept in memory only
  (`Hidden`), for `id_token_hint`.
- **Error messages.** The browser and API clients receive stable codes only
  (`sso.unavailable`, `sso.state`, `sso.token`, `sso.id-token`, `sso.reauth-stale`, …);
  details (host names, TLS errors) go to the server log; audit entries hold the issuer, the
  SHA-256 of `issuer\nsubject` and a short reason, never a token, code, nonce or secret;
  only the sanitised OAuth `error` code of a token-endpoint refusal is kept (no
  `error_description`, no body).
- **Identity.** `(iss, sub)` only; e-mail and names never identify or authorise; no role
  comes from the token; just-in-time accounts get no roles.

## 5. Fuzzing (30 minutes per target)

See `docs/security/FUZZING.md`, section "OIDC 30-minute runs, 2026-12-17", for date,
commit, executions, corpus and coverage of each run.

| Target | Seconds | Executions | Coverage `cov` / `ft` | Result |
|---|---:|---:|---|---|
| `oidc_http_response` | 1802 | 93,011,076 | 719 / 3,400 | clean |
| `oidc_jws` | 1802 (after a first run interrupted at 1726 s by a container restart, no crash) | 45,182,847 | 1,659 / 6,214 | clean |
| `oidc_jwks` | 1801 | 31,968,072 | 1,404 / 7,316 | clean |
| `oidc_discovery` | 1801 | 69,472,677 | 2,018 / 8,842 | clean |

No crash, hang or memory blow-up was found. The targets reach the parsers (HTTP response,
compact JWS and claims, JWK set and `ring` key use, discovery document and URLs), not the
asynchronous client (`OidcClient`), the TLS layer or the server routes; those are covered by
the tests in §7 only.

## 6. Limits of this review

- Internal: the reviewer belongs to the team that wrote the code and also wrote the fixes;
  blind spots are shared. **The external review required by ADR-0041 is still needed.**
- No live identity provider; provider-specific behaviour (Entra ID `auth_time`, `typ` values
  used by Entra ID and Keycloak) is UNVERIFIED.
- OpenID Connect Core was read only up to about a third (§15 security considerations not
  read); RFC 9110/9112 grammar not re-read (§2).
- No proof of concept on the network path (TLS truncation is argued from the code and unit
  tests of the framing rule).
- Fuzzing finds crashes, panics, hangs and memory blow-ups in the parsers, not wrong
  acceptance decisions; the flow logic is covered by tests only.

## 7. Verification

New regression tests. Each asserts the behaviour the old code did not have; none was run
against the pre-fix commit, so "fails before the fix" rests on reading the old code:

| Finding | Test | Crate / file |
|---|---|---|
| R-01 | `unclean_close_needs_complete_framing` | `lp-oidc` `src/http.rs` |
| R-02 | `login_flood_does_not_evict_reauthentication` | `lp-oidc` `tests/flow.rs` (mock provider, real TLS) |
| R-03 | `signed_lengths_are_refused` | `lp-oidc` `src/http.rs` |
| R-04 | `only_plain_jwt_typ_is_accepted` | `lp-oidc` `src/jose.rs` |
| R-05 | `anonymous_forged_callbacks_do_not_grow_the_audit_trail`; expectation in `refusals_reach_the_web_app_as_codes` updated (the provider's `error` on a sign-in is no longer an audit entry) | `lp-server` `tests/sso.rs` |
| R-06 | `concurrent_sign_in_starts_make_one_discovery_request` | `lp-oidc` `tests/flow.rs` |
| R-07 | `spoofing_hints_are_dropped` | `lp-oidc` `src/claims.rs` |
| R-02 residual, R-09 (ADR-0056) | `a_flood_from_many_addresses_cannot_push_out_a_pending_sign_in` (negative control run: with the limiter disabled it fails with `sso.state`), `anonymous_sso_routes_are_limited_per_client_address`, `forwarded_for_counts_only_from_listed_proxies`; unit tests in `src/limit.rs` | `lp-server` `tests/sso.rs` |
| R-08 (ADR-0056) | `linking_needs_the_password_and_ends_with_a_password_change`, `the_last_credential_stays_and_an_sso_session_ends_with_its_link`; `lp-auth` `link_proofs_are_single_use_and_short_lived`; e2e `sso.spec.ts` (link journey with axe) | `lp-server` `tests/sso.rs`, `tests/e2e` |

`cargo test -p lp-oidc`: 30 unit tests and 11 end-to-end tests pass; `cargo test -p lp-server
--test sso`: 6 pass. `just ci` (2026-12-17, after all fixes): exit 0 — fmt, clippy
(`-D warnings`), 1,124 Rust tests, determinism vectors, `cargo deny`, gitleaks, web lint,
type check and 122 web tests, licence checks. `just e2e`: 35 passed, 5 skipped (the screenshot tour
in `screens.spec.ts`, which runs only with `LP_E2E_SCREENS` set).
