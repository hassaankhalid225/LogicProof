# ADR-0056: Server hardening: SSO rate limits, link proof, job lease; trace commands in the palette

- **Status:** Accepted (lead, 2026-12-17; proposed by the server hardening agent, wave 4)
- **Date:** 2026-12-17
- **Deciders:** lead; proposed by the server hardening agent
- **Related:** ADR-0041 (single sign-on), `docs/security/OIDC_INTERNAL_REVIEW.md` (OIDC-R-02
  residual, R-08, R-09), ADR-0051 lead decision 4 (job lease), ADR-0044 (PostgreSQL store),
  ADR-0047 (OpenAPI equals the router), ADR-0049 / ADR-0052 (web UI conventions, command
  palette), `services/api/DESIGN_NOTES.md` API-23, `docs/user-guide/single-sign-on.md`,
  `docs/user-guide/postgresql-store.md`, `docs/user-guide/settings-and-shortcuts.md`

## Context

Four open items before a pilot with single sign-on or several server processes:

1. **OIDC-R-09 / R-02 residual.** `GET /api/v1/sso/login` and `GET /api/v1/sso/callback`
   need no session and had no rate limit. A script could start sign-in flows until the flow
   table (10 000 flows, 600 s each, `lp_oidc::FLOW_TTL_SECS`) was full; each further start
   then pushed out the oldest pending sign-in (`sso.state` for the person who was signing in).
2. **OIDC-R-08.** Linking a provider identity needed only a live password session, and the
   link survived a password change. Someone with a borrowed session (unlocked PC, copied
   cookie) could link their own identity and keep signing in as the victim.
3. **ADR-0051 lead decision 4.** On PostgreSQL with several processes, a job of a process that
   died stayed `queued`/`running` for the others (and counted against the queue limit) until
   that process started again.
4. **Command palette.** Typing "trace" on an analysis found nothing, although every affected
   safety function has a traceability graph page.

Constraints: no new dependency (the `deny.toml` allow-list stays as it is), deterministic
behaviour, bounded memory, no network calls, no telemetry; problem codes listed in
`services/api/openapi.json` (ADR-0047 test); EN/DE Fluent, WCAG 2.2 AA (ADR-0052).

## Decisions

### 1. Rate limits on the anonymous single sign-on routes (R-09, R-02 residual)

**Chosen:** in-process integer token buckets (`services/api/src/limit.rs`, std only).

- One bucket per client address and one for the whole process, for each of two routes:
  the anonymous start (`purpose=login`) and callbacks that **match no pending flow**. Defaults
  `{burst, per_minute}`: per address 10/10, per process 300/600 (`rate_limit` section of
  `server.json`; ranges checked at start).
- Integer arithmetic: one request costs 60 000 units, the refill is `per_minute × 1000` units
  per second, so `Retry-After` is exact and the result depends only on the inputs and the
  server clock (same sequence, same answers).
- Client address: the TCP peer (`ConnectInfo`); IPv6 counted by its /64 prefix (one
  customer's prefix is one source). `X-Forwarded-For` counts only when the peer is in
  `rate_limit.trusted_proxies` (at most 64), and then the right-most entry that is not a
  listed proxy (entries left of it can be written by the client). A malformed header falls
  back to the peer.
- Bounded memory: at most 4 096 tracked addresses. When full, buckets that are full again
  (they carry no state) are dropped; if none can be dropped, the new address shares one
  overflow bucket (it cannot evict an address that is being limited).
- Over the limit: `429 sso.rate-limited`, problem+json, `Retry-After` in seconds; a refused
  request takes nothing. Refusals are logged at most once a minute per process (count, route,
  which limit), never with the address.
- **Flow-table invariant**, checked by `Config::check`: `burst + 10 × per_minute` of the
  per-process start limit must stay below 10 000. Then, in one process, anonymous starts
  within one flow lifetime cannot fill the table, so a pending flow is never pushed out.
  Default 300 + 6 000 = 6 300.
- **Not limited:** link and re-authentication starts (they need a signed-in session, and
  `lp-oidc` already keeps sign-in flows from evicting them) and callbacks of a pending flow
  (bounded by the start limit). So a flood that uses up the global allowance cannot block an
  approver's re-authentication or a sign-in already under way. (A first version limited every
  start and every callback; review of the global bucket showed that a flood would then refuse
  re-authentication and real callbacks too. Fixed in `0963c89` with tests.)

**Per process.** Buckets and the flow table live in each process's memory. With several
processes (PostgreSQL store) each one enforces the same limits on its own; a client reaching
*n* processes gets up to *n* times the allowance, and each process's flow table is protected
by its own global bucket, so the invariant holds per process. Sharing buckets through the
database was rejected: a database write per anonymous request would turn the limiter into a
store load amplifier (R-05 removed exactly that).

**Options considered:**

| Option | For | Against |
|---|---|---|
| A. In-process token buckets (chosen) | No dependency; exact; testable with the injected clock; works without a proxy | Per process; the address is only as good as the proxy configuration |
| B. Only a reverse-proxy limit (documented) | No server code | Not enforced; installations without a proxy unprotected; the flow-table invariant not guaranteed |
| C. `tower_governor` / `governor` crates | Ready-made | New dependencies (allow-list review); keyed state without the overflow and invariant rules needed here |
| D. Buckets in PostgreSQL | One limit across processes | A write per anonymous request; nothing for the file store |

**Password login** is not limited by this change (the failed-login lockout applies, M8
F-02/F-03); a proxy limit stays recommended for it.

### 2. Linking needs fresh proof, is shown, audited, and ends with the password (R-08)

- **Proof:** `POST /api/v1/session/sso/link` with `{password}` checks the password through
  the same path as an approval's re-authentication (login lockout reservation, constant-cost
  dummy hash when the account has none, `403 reauth.failed`). It sets a proof on the session:
  single use, valid for `lp_oidc::REAUTH_MAX_AGE_SECS` (300 s), stored with the session
  (`lp_sessions` on PostgreSQL, so any process honours it). `GET /api/v1/sso/login?purpose=link`
  consumes it, or redirects to `/?sso_error=sso.link-proof#/account`.
- **Which proof:** always the password. An account without a password was created from single
  sign-on and already holds its only link (it cannot be removed, see below), so "re-auth at the
  provider for SSO-only accounts" never arises; `409 sso.link-needs-password` fails closed if
  such an account ever reaches this route (for example after an administrator removed its link:
  the administrator links it again or sets a password).
- **Shown:** the account page lists the linked identity (provider name, issuer, subject, time,
  linked by: self / administrator / just-in-time) from `GET /api/v1/session/sso`, and offers
  **Remove link** (`DELETE /api/v1/session/sso`, confirmation dialog, `sso.unlink` with
  `by: self`; other sessions end; an SSO session ends with its link). An account without a
  password cannot remove its only credential (`409 sso.unlink-last-credential`).
- **Audited:** existing actions only. `sso.link` gains `proof: password`; `sso.unlink` gains
  `by` = `self`, `password-change` or `password-reset` (administrator removal unchanged).
  No new entry in `lp_evidence::audit::ACTIONS`.
- **Password change and administrator reset remove the link** (in the same critical section
  as the password write, audited). Chosen over "suspend the link" (needs a new state field,
  a schema and canonical-hash change, and a re-activation flow) and over "keep the link and
  notify" (leaves the attacker's link working). Removing fails closed and the legitimate holder
  links again in under a minute with the new password. The web app says so before the change
  (note on the password form) and after it (success banner); the administrator's reset form
  says so too.
- Found on the way: the audit export filter (`GET /api/v1/audit/export?action=…`) refused
  every dotted action (`sso.*`) although they are in `ACTIONS`; it now accepts `.` and still
  checks the list.

### 3. Job lease (ADR-0051 lead decision 4)

- `lp_jobs` rows carry `heartbeat` (seconds; `serde(default)`, so rows written by the previous
  version read as 0 and fall back to `created`). The process running a job writes
  `heartbeat = now` every quarter of `analyzer.job_lease_secs` (default 120 s, range 2–3600)
  while the job is open.
- `expire_jobs`, run when any process reads a job or accepts an analysis, marks open jobs of
  **other** owners `failed` with error code `job.lease-expired` when
  `now − max(heartbeat, created) > lease`. Expired jobs no longer count against the queue.
- A late result is not imported (`set_job` changes only open jobs; the import is skipped when
  the job is no longer open), so an expired job never turns into a duplicate analysis.
- **Not audited:** jobs are not audited today (only the imported analysis is); the expiry is
  logged.
- The lease uses the servers' clocks. Processes on several hosts need synchronised clocks;
  the server logs a warning when `job_lease_secs < 2 × store.lock_timeout_secs` (a process
  waiting for the store lock cannot write its heartbeat).

### 4. Traceability graphs in the command palette

On an analysis the palette offers **Traceability graph of <SF> <name>** for each affected
safety function (page order) and **Traceability graph of the current safety function** (the
function card that has focus); keywords include "trace", "traceability", "graph" and in German
"Rückverfolgung". Running a command navigates to the existing trace route; nothing is sent.

## Consequences

- New config: `rate_limit` (optional, defaults above), `analyzer.job_lease_secs`.
- New routes: `GET`/`DELETE /api/v1/session/sso`, `POST /api/v1/session/sso/link`; new codes
  `sso.rate-limited` (429), `sso.link-proof` (redirect), `sso.link-needs-password`,
  `sso.already-linked` (409 on the proof route), `sso.unlink-last-credential`,
  `job.lease-expired` (job error). All in `openapi.json`.
- `main.rs` serves with `into_make_service_with_connect_info::<SocketAddr>()`.
- A person who changes their password must link the provider again.
- No change to the canonical form, state schema or audit action list; no new dependency.

## Tests

- `lp-server` `tests/sso.rs`: `anonymous_sso_routes_are_limited_per_client_address`
  (per address, IPv6 /64, forged callbacks, link/reauth starts not counted, a real callback
  from a limited address completes), `a_flood_from_many_addresses_cannot_push_out_a_pending_sign_in`
  (12 000 starts from 12 000 addresses over 500 s; negative control with the limiter disabled
  fails with `sso.state`), `forwarded_for_counts_only_from_listed_proxies`,
  `linking_needs_the_password_and_ends_with_a_password_change` (incl. audit export of
  `sso.unlink`), `the_last_credential_stays_and_an_sso_session_ends_with_its_link`;
  `src/limit.rs` 9 unit tests; `lp-auth` `link_proofs_are_single_use_and_short_lived`.
- `tests/multiprocess.rs` `a_job_of_a_killed_process_fails_after_its_lease` (two real
  processes on PostgreSQL, lease 2 s, SIGKILL; the job stays open while its process lives for
  more than twice the lease, fails with `job.lease-expired` after the kill, the queue frees,
  the restarted process shows it failed, no analysis imported; negative control with expiry
  disabled fails). Unit tests `jobs_of_another_process_expire_after_the_lease`,
  `job_rows_without_a_heartbeat_read`.
- Web (Vitest): account page (proof before leaving, wrong password, list and removal,
  password change notice, SSO-only account, German); analysis page palette (EN order, run,
  current function, German search).
- E2E (Playwright + axe): `tests/e2e/sso.spec.ts` link journey (refused start without proof,
  wrong password, link, list, remove, link again, password change removes it, audit export).

## UNVERIFIED

- Behaviour with several processes on **different hosts** (clock skew vs. lease, rate limits
  behind a load balancer): tested on one host only.
- Behaviour behind real reverse proxies (nginx, HAProxy, Traefik) and their
  `X-Forwarded-For` handling: only simulated with headers in tests.
- That 10 per minute per address is enough for large sites behind one NAT address without a
  trusted proxy; raise `sso_start_per_source` there. No field data.

## Residual risks

- A flood can still use up the per-process start allowance: new SSO sign-ins get `429` while
  it lasts (pending sign-ins, link and re-authentication unaffected). Many /64 prefixes or
  many processes widen what one attacker gets.
- `429` for a page navigation shows the raw problem JSON in the browser.
- The password login has no server rate limit (lockout only).
- No notice at the next sign-in that a link was made (R-08 suggestion 3); the account page
  and the audit log show it.
- A job whose process is alive but blocked longer than the lease is marked failed and its
  result dropped.

## Open questions

- Q-56-1: should `rate_limit` defaults differ when `trusted_proxies` is empty and the server
  binds to a non-loopback address (likely many users behind one NAT)?
- Q-56-2: should an administrator's reset keep the link when the administrator also made it?
  (Current choice: always remove.)

## Sources (accessed 2026-12-17; re-read by the lead's fetch the same day)

- RFC 6585, "Additional HTTP Status Codes", §4 "429 Too Many Requests":
  "MAY include a Retry-After header indicating how long to wait before making a new request."
  https://www.rfc-editor.org/rfc/rfc6585
- RFC 9110, "HTTP Semantics", §10.2.3 "Retry-After": "Retry-After = HTTP-date / delay-seconds";
  "A delay-seconds value is a non-negative decimal integer, representing time in seconds."
  https://www.rfc-editor.org/rfc/rfc9110
- MDN, `X-Forwarded-For`: "The X-Forwarded-For IP list is searched from the rightmost, skipping
  all addresses that are on the trusted proxy list"; "any part of the header not added by a
  trusted proxy may be spoofed". The limiter follows this rule.
  https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/X-Forwarded-For
- axum 0.8.9 `extract::ConnectInfo` and `Router::into_make_service_with_connect_info`
  (local cargo registry source; compile-checked with the pinned toolchain).
- Internal: `docs/security/OIDC_INTERNAL_REVIEW.md` (R-02, R-08, R-09), ADR-0051.

## Lead decisions (2026-12-17)

1. **Accepted.** R-02 residual, R-08 and R-09 are closed by this ADR *inside one process*; the
   per-process limits with several processes (ADR-0051) are acceptable because the allowance
   grows only linearly with the process count and the flow table check holds per process.
   SSO still stays out of pilots until the **external** lp-oidc review (ADR-0041).
2. **Q-56-1:** defaults unchanged. A pilot site behind one NAT address raises
   `rate_limit.sso_start_per_source` in `server.json` (shown in `docs/user-guide/single-sign-on.md`). A
   start-up warning for "non-loopback bind and no trusted proxy" is a small follow-up, not a
   pilot condition.
3. **Q-56-2:** keep "an administrator's reset always removes the link". It is the simpler and
   safer rule (a reset is the typical answer to a suspected takeover); the person links again
   with the new password.
4. **Residual "429 shows raw JSON on a page navigation"**: accepted for v1 (rare, the message
   is readable); a styled error page is a UI follow-up.
