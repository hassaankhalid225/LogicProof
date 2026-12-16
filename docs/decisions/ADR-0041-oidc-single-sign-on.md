# ADR-0041: Single sign-on with OpenID Connect (own minimal relying party)

- **Status:** Accepted (single-sign-on engineer, v1 build-out); decisions 1, 5 and 8 are
  flagged for the founder (see "Open for the founder")
- **Date:** 2026-12-16
- **Deciders:** single-sign-on engineer, under the founder's delegation of gate decisions
  (ADR-0021)
- **Related:** ADR-0011 (identity option A), ADR-0010 (audit actions), ADR-0009 (approval
  statements), ADR-0031/ADR-0032 (M8 security fixes: lockout, CSRF, four-eyes chain); PRD
  F-071, FR-081, FR-053; master prompt §16; ARCHITECTURE §14; THREAT_MODEL;
  `docs/security/M8_SECURITY_REVIEW.md`; `services/api/crates/lp-oidc/DESIGN_NOTES.md`
  (OIDC-01..11); `services/api/DESIGN_NOTES.md` API-19; `deploy/README.md` § Single sign-on;
  `docs/user-guide/single-sign-on.md`

## Context

ADR-0011 chose local accounts always plus native OpenID Connect, with SAML only through the
customer's OIDC broker. M7 shipped a stub (`lp_auth::OidcStub`) that always answered "not
configured". Connected sites need sign-in with their identity provider; approvals still need
a fresh re-authentication within 5 minutes (ADR-0011, FR-053) and the M8 controls (Argon2id,
lockout, CSRF, sessions, RBAC, four-eyes, re-authentication) must stay intact. LogicProof
otherwise makes no outbound connection (NFR-030, CLAUDE.md rule 4).

## Decisions

1. **Own minimal relying party, no OIDC or HTTP client crate.** ADR-0011 named the
   `openidconnect` crate. Checked on 2026-12-16 against this repository's `deny.toml` in a
   scratch project:
   - `openidconnect` 4.1.0 with default features pulls `oauth2` 5.0.0 → `reqwest` 0.12.28,
     `hyper-rustls` and hyper's `client` feature, all banned in `deny.toml` (`cargo deny
     check bans` fails);
   - with `default-features = false` it still pulls `rsa` 0.9.10 (RUSTSEC-2023-0071, Marvin
     attack) and `chrono` (RUSTSEC-2026-0543, unmaintained), so `cargo deny check advisories`
     fails.

   Widening `deny.toml` is not ours to do (agent rules). So `lp-oidc` implements the subset
   LogicProof needs on vetted crates already allowed: `rustls` 0.23 (ring provider), `tokio-rustls`,
   `rustls-native-certs`, `httparse`, `ring` (JWS verification), `base64ct`. It speaks HTTP/1.1
   itself, one request per connection, with timeouts, size limits, no redirects and no proxy
   (OIDC-04). `cargo deny check` is clean. Trade-off: more own code to secure (about 3 500
   lines including tests) against a dependency tree we could not accept. `rustls` 0.23.48 marks
   `crypto::ring::default_provider()` deprecated (no post-quantum key exchange); the
   alternative provider `aws-lc-rs` carries a licence not on the allow-list, so the call is
   wrapped with a documented `allow(deprecated)`.
2. **Flow and checks.** Authorization-code flow with PKCE S256 (RFC 7636), `state` (single
   use, bound to the starting browser by a `SameSite=Lax` cookie) and `nonce`. Discovery with
   an exact issuer match, or fully static endpoints and a local JWK set for air-gapped
   providers. ID-token checks per OpenID Connect Core §3.1.3.7: signature with an asymmetric
   algorithm from an allow-list (`none` and `HS*` always refused; the key type must fit; no
   keys from the token header), `iss`, `aud` (must contain the client id and no other),
   `azp`, `exp`/`iat`/`nbf` with bounded skew (default 60 s, at most 300 s), `nonce`. JWK
   set cached 1 h and refetched for an unknown `kid` at most once a minute (rotation).
3. **Identity and provisioning.** The identity is `(iss, sub)`, never an e-mail address or a
   name. Default `admin-approval`: an unlinked identity becomes a sign-in request that an
   administrator turns into an account (no password, no roles) or dismisses; people with a
   local account link it themselves after signing in with their password. Optional
   `just-in-time` creates an account without roles at first sign-in. An administrator who
   creates an account from a request counts as controlling it in the four-eyes chain, like
   one who set its password (M8 F-05).
4. **Roles stay in LogicProof; no group-to-role mapping in v1.** Safe mapping needs the
   provider's group claim to be complete and stable. Microsoft documents that above 200 groups
   a JWT carries an overage reference to Microsoft Graph instead of the groups
   (https://learn.microsoft.com/en-us/entra/identity-platform/id-token-claims-reference,
   accessed 2026-12-16) — a second host and API we would have to call. A silently missing
   group would remove a safety approver; an unexpected one would add one. Deferred; roles
   are granted per project in LogicProof as before.
5. **Approval re-authentication for SSO sessions at the provider.** The approval form opens
   `prompt=login` + `max_age=0` (Core §3.1.2.1: `max_age=0` is equivalent to `prompt=login`;
   with `max_age`, `auth_time` is REQUIRED). The callback requires `auth_time` after the
   request and at most 5 minutes old, the identity linked to the same enabled account, and
   binds the result to the session that asked; it serves one approval attempt. A password is
   not accepted for an SSO session (the session's authentication is the provider's). A
   provider that omits `auth_time` or ignores `prompt=login` makes SSO approvals impossible
   (fail closed, `sso.reauth-stale`); such approvers can be given a local password.
   **UNVERIFIED:** whether Microsoft Entra ID returns `auth_time` for `max_age=0` — its ID-token
   claims reference (link above) does not list `auth_time`.
6. **Logout.** The LogicProof session always ends; if the provider publishes
   `end_session_endpoint`, the browser continues there with `client_id` and `id_token_hint`
   (RP-Initiated Logout 1.0). The ID token is kept in server memory only for this hint.
7. **Audit.** New action codes (codes are only ever added, ADR-0010): `sso.login`, `sso.link`,
   `sso.unlink`, `sso.reauth`, `sso.refused`, `sso.request`, `sso.request-dismiss`. Entries
   carry the issuer and the SHA-256 of the subject; never tokens, codes, secrets or the raw
   subject. Callbacks with an invalid `state` are only logged (anyone can send them).
8. **Approval statement value `oidc` without a new schema version.** `approval` statements
   (v1–v3) now accept `reauthentication: "oidc"`. Shape and meaning of the field are
   unchanged and older statements verify as before; a verifier built before this change
   refuses an `oidc` statement with a clear error. A version bump would not make new
   statements readable by old verifiers either. Flagged: if the founder reads the agent rule
   "version every signed schema change" strictly, this becomes `approval/4`.
9. **Configuration.** An `sso` section in the server configuration (`deny_unknown_fields`);
   the client secret only from a file that must be mode `600` on Unix, never logged.
   Outbound HTTPS only to the issuer's host (plus listed extra hosts), normal certificate
   validation with the system store or a configured CA file, no proxy support.

## Consequences

- Sites can sign in with Entra ID, Keycloak or another OIDC provider; air-gapped sites are
  unchanged (no `sso`, no outbound connection).
- The hardened systemd unit blocks non-loopback addresses (`IPAddressAllow=localhost`); a
  site enabling SSO adds the provider's addresses with a drop-in (`deploy/README.md`). Its
  comment "it makes no outbound connections" is out of date once `sso` is set (unit owned by
  the platform work; flagged to the lead).
- More security-relevant own code (HTTP parsing, JOSE). Mitigations: small surface (one
  host, one request per connection, size limits, allow-lists), unit and property tests,
  RFC known-answer vectors, an end-to-end mock provider over real TLS. A fuzz target for the
  HTTP response parser and the JWS parser is a follow-up (not added here: `fuzz/` belongs to
  the platform work).

## Options considered

| Option | Pros | Cons |
|---|---|---|
| **A. Own minimal RP on rustls + ring (chosen)** | Passes `just deny`; small dependency tree; full control of network behaviour | Own HTTP/JOSE code to maintain and review |
| B. `openidconnect` crate | Mature, broad feature set | Fails `cargo deny` (bans with default features; advisories without) |
| C. Allow-list exceptions in `deny.toml` for B | Less own code | Not ours to change; advisory exceptions for crypto in an auth path |
| D. Run an external auth proxy (oauth2-proxy, Keycloak gatekeeper) in front | No OIDC code in LogicProof | Another service in every install; approval re-authentication with `auth_time` binding becomes hard to enforce in LogicProof |

## Open for the founder

- Decision 1: accept own HTTP/JOSE code (with a later external review) instead of the crate
  ADR-0011 named.
- Decision 5: confirm "SSO approvers re-authenticate at the provider; password not accepted
  instead" and the fail-closed behaviour for providers without `auth_time`.
- Decision 8: `oidc` in approval v1–v3 versus a new `approval/4`.

## Lead decisions on the open points (2026-12-16, founder's delegation, ADR-0021)

- **Decision 1 accepted** for a Linux concierge pilot **without SSO**. SSO in a pilot needs an
  external security review of `lp-oidc` (own HTTP/1.1 client and JOSE checks) first, plus fuzz
  targets for the HTTP response parser and the JWS/JWK parsers (assigned to the platform
  work). Until then a pilot site uses local accounts.
- **Decision 5 confirmed:** SSO approvers re-authenticate at the provider (`prompt=login`,
  `max_age=0`, `auth_time` ≤ 5 min); a password is not accepted instead. A provider that does
  not return `auth_time` fails closed (`sso.reauth-stale`); such sites keep approvers on local
  accounts. Whether Entra ID returns `auth_time` for `max_age=0` stays UNVERIFIED until tested
  against a real tenant.
- **Decision 8 accepted without `approval/4`:** `oidc` widens the allowed values of an existing
  field without changing its shape or meaning; older verifiers refuse it with a named error
  (fail closed), never misread it. The common rule "version every signed schema change" is read
  as: version when a field is added, removed or its meaning changes.
- **systemd unit:** the comment "makes no outbound connections" is corrected; with SSO the
  server connects to the configured provider only, and the site adds the provider's addresses
  with a drop-in (`deploy/README.md`).

## Sources (accessed 2026-12-16)

- OpenID Connect Core 1.0, https://openid.net/specs/openid-connect-core-1_0.html (§2, §3.1.2.1,
  §3.1.3.7 read; §15.1 not read).
- OpenID Connect Discovery 1.0, https://openid.net/specs/openid-connect-discovery-1_0.html (§4).
- OpenID Connect RP-Initiated Logout 1.0,
  https://openid.net/specs/openid-connect-rpinitiated-1_0.html.
- RFC 7636 (PKCE), https://www.rfc-editor.org/rfc/rfc7636.html; RFC 6749 §2.3.1,
  https://www.rfc-editor.org/rfc/rfc6749.html; RFC 7515 and RFC 7517 Appendix A.2 example
  keys, https://www.rfc-editor.org/rfc/rfc7515.txt, https://www.rfc-editor.org/rfc/rfc7517.txt.
- Microsoft Entra: https://learn.microsoft.com/en-us/entra/identity-platform/v2-protocols-oidc,
  https://learn.microsoft.com/en-us/entra/identity-platform/id-token-claims-reference.
- Keycloak: https://www.keycloak.org/securing-apps/oidc-layers (endpoint paths). The Server
  Administration Guide (https://www.keycloak.org/docs/latest/server_admin/index.html) could
  not be read in full; no Keycloak console steps are given.
- RustSec: https://rustsec.org/advisories/RUSTSEC-2023-0071,
  https://rustsec.org/advisories/RUSTSEC-2026-0543 (as reported by `cargo deny`).
