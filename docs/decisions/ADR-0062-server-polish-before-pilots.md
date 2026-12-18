# ADR-0062: Server polish before pilots: a page for 429 on sign-in, proxy start-up warnings, German review export

- **Status:** Accepted with lead decisions (2026-12-18; see the end)
- **Date:** 2026-12-18
- **Deciders:** lead; proposed by the server polish agent
- **Related:** ADR-0056 (SSO rate limits; lead decision 2 on Q-56-1 and lead decision 4 on
  the raw-JSON 429 page), ADR-0047 (OpenAPI equals the router), ADR-0048 (server messages
  EN/DE), ADR-0052 (WCAG 2.2 AA), ADR-0027 / ADR-0030 condition 5 (German review);
  `services/api/DESIGN_NOTES.md` API-25, `deploy/README.md` § Single sign-on,
  `docs/user-guide/single-sign-on.md`, `docs/founder/german-review/README.md`

## Context

Three small items left open before pilots:

1. ADR-0056 residual: a person who clicks "Sign in with <provider>" while the anonymous
   single sign-on routes are over their rate limit sees the raw problem JSON
   (`429 sso.rate-limited`). Accepted for v1 by the lead, "a styled error page is a UI
   follow-up".
2. ADR-0056 Q-56-1: defaults unchanged; "a start-up warning for non-loopback bind and no
   trusted proxy is a small follow-up".
3. The German native-review workbook (`docs/founder/german-review/german-review.csv`) was
   stale (`export.py --check` failed).

Constraints: no new dependency outside the lock file, no network, strict CSP, EN/DE through
Fluent, WCAG 2.2 AA, problem codes and responses in `openapi.json` (ADR-0047).

## Decisions

### 1. A server-rendered page for `429 sso.rate-limited` on a browser navigation

**Who gets the page.** `Sec-Fetch-Mode: navigate` decides when the header is present; any
other value (`cors`, `no-cors`, `same-origin`, `websocket`) gets the JSON. Without the header
(browsers older than the fetch-metadata baseline), an `Accept` entry `text/html` with a weight
above 0 decides. `*/*` alone does not, so curl, scripts and the web app's `fetch()` keep the
problem JSON.

*Why this signal.* `Sec-Fetch-Mode` is a forbidden request header (scripts cannot set it),
and "navigate" means "the request is initiated by navigation between HTML documents" (MDN,
source below), which is exactly the "Sign in with …" click. `Accept` alone would misjudge a
`fetch()` that asks for `text/html`; `Sec-Fetch-Mode` alone would give JSON to old browsers.
The combination keeps every API client on JSON.

| Option | For | Against |
|---|---|---|
| A. `Sec-Fetch-Mode`, `Accept` fallback (chosen) | Precise for current browsers; old browsers covered; API clients unchanged | Two headers to reason about (tested) |
| B. `Accept: text/html` only | One header | A script's `fetch()` with `Accept: text/html` gets HTML |
| C. Redirect to the web app (`/?sso_error=sso.rate-limited`) | Reuses the web app's notice | A redirect is not a 429: `Retry-After` and the status are lost for the browser; the web app must load (more requests) while the server is under a flood |
| D. Keep the JSON (v1 status) | Nothing to do | A person sees JSON |

**Same answer otherwise.** Same status, same `Retry-After`; both forms carry
`Vary: Accept, Accept-Language, Sec-Fetch-Mode` (RFC 9110 §12.5.5) and the API's
`Cache-Control: no-store`. OpenAPI `components/responses/RateLimited` now lists `text/html`
next to `application/problem+json` and the `Vary` header.

**Language.** `Accept-Language`: the highest-weighted range whose primary subtag is `en` or
`de` (RFC 9110 §12.4.2 weights, parsed as integers in thousandths; on a tie the earlier one);
otherwise English. `Content-Language` names the choice. Texts: `locales/{en,de}/server.ftl`
`server-page-*` (German marked ENTWURF like the rest of the file), HTML-escaped.

**Content.** Product name, `h1` "Too many sign-in attempts", whose limit was reached (your
address / this server), "Try again in N seconds." (Fluent plural), a link **Back to sign-in**
(`/`), a hint that local-password sign-in is not affected, and the error code. No automatic
refresh (WCAG 2.2.1 / 3.2.5: the person decides when; a refresh during a flood would only add
load).

**CSP.** The page is self-contained: one inline `<style>` block, no script, image, font or
external reference. Its own policy is `default-src 'none'; style-src 'sha256-<hash>';
base-uri 'none'; form-action 'none'; frame-ancestors 'none'`: every directive the same as or
narrower than the app policy (`web::CSP`), and the only allowance is that one block by its
SHA-256 (CSP hash source; MDN, source below), never `'unsafe-inline'`. The handler marks the
response with an extension (`page::OwnCsp`); the security-header middleware sets that policy
instead of the app policy, so no handler can widen the policy by writing the header itself.
The other security headers are unchanged.

*Why not the app CSP unchanged:* it allows `style-src 'self'` only, which would need a
stylesheet route (a new API path and OpenAPI entry for a page shown only under a flood) or an
unstyled page. *Why not `'unsafe-inline'`:* never.

**Accessibility (WCAG 2.2 AA).** `lang` on the root, one `h1`, plain paragraphs, a real link
with a 3 px focus outline, colours from `apps/web/src/styles/tokens.css` (text 17.62:1,
muted 8.14:1, accent 6.54:1 in light; the dark tokens via `prefers-color-scheme`), reflow at
320 px (no fixed widths beyond `max-width`), no colour-only meaning. The e2e journey scans
the page with axe-core (WCAG 2.0/2.1/2.2 A and AA tags) in English and German, light scheme;
the dark scheme is not scanned (UNVERIFIED beyond the token contrast values).

### 2. Start-up warnings for the rate-limit client address (Q-56-1)

`lp-server serve` writes, after "listening on", one line per warning (English, like every
`serve` log line), and starts anyway:

1. `warning: rate_limit.trusted_proxies is empty although a reverse proxy is in front
   (behind_tls: …, bind …): … every client behind the proxy shares one bucket
   (rate_limit.sso_start_per_source: …) …` when `trusted_proxies` is empty and **either
   `behind_tls` is true or `bind` is not loopback**.
2. `warning: rate_limit.trusted_proxies lists <addresses> that cannot connect to bind …`
   for entries that can never be the connecting peer: a loopback bind accepts only loopback
   peers of its family (`127.0.0.0/8` or `::1`); a bind on one other address never sees a
   loopback peer; an IPv4 wildcard sees only IPv4; an IPv6 wildcard (dual stack) anything.

Both only when `sso` is configured.

*Why `behind_tls` and not only "non-loopback bind" (the brief's wording):* the bundle's
documented set-up is a loopback bind with nginx on the same host (`deploy/README.md` § TLS
reverse proxy). There every request comes from `127.0.0.1`, so with an empty list the whole
site shares one per-address allowance: the case Q-56-1 is about. `Config::check` already
refuses a non-loopback bind without `behind_tls`, so condition 1 covers the brief's case and
the common one.

*Why only with `sso`:* nothing else uses the client address (password sign-in has no server
rate limit). ADR-0056 lead decision 1 keeps single sign-on out of pilots until the external
review, so a warning on every pilot start would be noise that teaches operators to ignore
warnings.

*The inverse question ("trusted_proxies set but the bind is loopback-only with no proxy"):*
not warned as such. The server cannot see whether a proxy is in front; `127.0.0.1` listed
with a loopback bind is exactly the documented nginx-on-the-same-host set-up. What the
configuration alone proves wrong is an entry that cannot connect (warning 2), so that is
what is warned about.

*Not detectable at start-up:* whether the proxy actually sends `X-Forwarded-For`. The
tested nginx example (`deploy/proxy/nginx/logicproof.conf`) sets only `Host`; the operator
guide now names the line to add for single sign-on
(`proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;`), marked UNVERIFIED end to
end (not run through `tls-proxy-test.sh`). The example file itself is unchanged, because it
is the tested one.

**Found on the way:** with `bind` `[::]:…` a dual-stack listener reports an IPv4 proxy as
`::ffff:127.0.0.1`, which did not match a listed `127.0.0.1`. `limit::client_address` now
compares canonical addresses (`IpAddr::to_canonical`); `Source::of` already did.

### 3. German review workbook regenerated

`python3 -I tools/i18n-review/export.py --out docs/founder/german-review/german-review.csv`
(the `just german-review-export` recipe). Compared with the committed copy (key
`file` + `message_id`): 1,756 → 1,796 rows; **40 new, 7 changed, 0 removed**. New: `sso.ftl`
23 (account page, link proof, rate limit; ADR-0056), `server.ftl` 8 (this ADR's page),
`web.ftl` 4 (palette trace commands, `error-analysis-too-large`), `cli.ftl` 4 and
`report.ftl` 1 (graph size settings, ADR-0059/0060). Changed (English and German both):
`cli-help.ftl` 5 (`impact`, `record`, `rules`, `slice`, `verify`), `sso.ftl`
`account-sso-not-linked`, `web.ftl` `error-inputs-changed`. An independent check (own
parser, not `ftl_review.py`) found every message id and attribute of `locales/{en,de}/*.ftl`
exactly once in the CSV, the same keys in both languages, no empty source or draft. No text
was translated for the export; the German drafts stay marked as drafts in the files. The
README's counts were updated (1,796 texts).

## Consequences

- No new crate in the lock file: `base64ct` (already a workspace dependency of `lp-oidc`) is
  now also a direct dependency of `lp-server`, for the CSP hash.
- No change to the canonical form, state schema, audit actions, analysis output or
  `ANALYSIS_VERSION`; no new route or problem code. OpenAPI: one more content type and one
  header on `RateLimited`.
- Operators with single sign-on behind a proxy and no `trusted_proxies` see a warning at
  every start until they list the proxy.
- The CSV goes stale again whenever a `.ftl` file changes (for example the parallel
  ADR-0061 work on `report.ftl`): regenerate right before sending, as the README says.

## Tests

- `services/api/src/page.rs` (6): navigation vs API clients (incl. `fetch()` with
  `Accept: text/html`, `q=0`, malformed weights), `Accept-Language` choice (weights, ties,
  regions, wildcard, other languages), RFC 9110 weights, page EN/DE content and singular
  forms, no script/external reference/inline style attribute, the CSP hash equals the block
  in the page, escaping.
- `services/api/src/limit.rs` (+3): mapped IPv4 peers and entries; warning 1 for the bind and
  `behind_tls` combinations (one line, key names), none without `sso` or on a plain loopback
  workstation; warning 2 for unreachable entries and none for the documented set-ups.
- `tests/sso.rs` `a_browser_gets_a_page_and_an_api_client_the_problem_json`: EN and DE
  pages with status, `Retry-After`, `Content-Language`, `Vary`, `no-store`, `nosniff`,
  `DENY`, the page CSP and its hash; the `Accept` fallback; four API-client forms keep the
  JSON and the app CSP; a forged callback over the limit; the server-wide limit's wording.
- `tests/multiprocess.rs` `start_up_warns_about_proxy_addresses_and_429_is_a_page_for_browsers`:
  a real `lp-server serve` process, log captured from stderr: the warning with empty
  `trusted_proxies`, none with `127.0.0.1`, the unreachable-entry warning; then 11 sign-in
  starts over a real TCP connection: the 11th gets the German page, a client without
  headers gets the JSON.
- `tests/openapi.rs` unchanged and passing (the JSON form still validates).
- E2E `tests/e2e/sso.spec.ts` "too many sign-in starts show a page with the wait time and a
  way back": Chromium, the sign-in page's link over the limit, headers, EN and DE page, axe
  scan of both, Tab to **Back to sign-in** and Enter back to the sign-in page, a `fetch()`
  keeps the JSON.

## UNVERIFIED

- Rendering in browsers other than Chromium, and the dark scheme under axe.
- `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;` in the tested nginx
  configuration (documented, not run through `tls-proxy-test.sh`).
- Behaviour of IIS ARR, HAProxy and Apache with `X-Forwarded-For` (as in ADR-0056).

## Open questions

- Q-62-1: should the bundled nginx example add the `X-Forwarded-For` line by default (then
  re-run `just tls-proxy-test`), so that listing `127.0.0.1` is the only step with single
  sign-on?
- Q-62-2: should the server log once when a listed proxy sends no `X-Forwarded-For` (a
  run-time check that start-up cannot make)?

## Sources (accessed 2026-12-18)

- MDN, `Sec-Fetch-Mode`: values `cors`, `navigate`, `no-cors`, `same-origin`, `websocket`;
  "navigate": "The request is initiated by navigation between HTML documents"; forbidden
  request header (`Sec-` prefix); Baseline "available across browsers since March 2023".
  https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Sec-Fetch-Mode
- MDN, CSP `style-src`: hash sources for inline style blocks ("CSP supports sha256, sha384
  and sha512. The binary form of the hash has to be encoded with base64"; "don't include the
  `<style>` tags and note that capitalization and whitespace matter").
  https://developer.mozilla.org/en-US/docs/Web/HTTP/Reference/Headers/Content-Security-Policy/style-src
- RFC 9110 §12.4.2 (quality values: `qvalue = ( "0" [ "." 0*3DIGIT ] ) / ( "1" [ "."
  0*3("0") ] )`, "a value of 0 means 'not acceptable'", default weight 1), §12.5.4
  (Accept-Language; order is not a reliable priority), §12.5.5 (Vary).
  https://www.rfc-editor.org/rfc/rfc9110
- nginx `ngx_http_proxy_module`, `$proxy_add_x_forwarded_for`: "the “X-Forwarded-For”
  client request header field with the `$remote_addr` variable appended to it, separated by
  a comma". https://nginx.org/en/docs/http/ngx_http_proxy_module.html
- RFC 6585 §4 and RFC 9110 §10.2.3 (429, `Retry-After`): as cited in ADR-0056.

## Lead decisions (2026-12-18)

1. **Accepted.** The lead reviewed the CSP override: `page::OwnCsp` is `pub(crate)` and set only
   by pages lp-server renders itself, so no other response can carry a policy other than the app
   CSP; the page policy is narrower in every directive (no `'unsafe-inline'`). The page choice
   by `Sec-Fetch-Mode: navigate` (or an HTML `Accept` without that header) keeps API clients and
   `fetch()` on JSON, with the same status and `Retry-After`. The wider warning condition
   (`behind_tls` or a non-loopback bind) is right: the bundle's own nginx set-up is a loopback
   bind. The `::ffff:` mapped-address fix is a real bug fix.
2. **Q-62-1: yes, but together with a proxy test run.** The bundled nginx example will send
   `proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;` once `just tls-proxy-test` can
   be re-run (it needs a running Docker daemon, which the lead's machine does not have, and it
   is not part of GitHub CI). The line is harmless while `trusted_proxies` is empty (the server
   ignores the header from untrusted peers), and it only matters with single sign-on, which stays
   out of pilots until the external lp-oidc review. The tested file stays unchanged until then;
   the operator guide names the line.
3. **Q-62-2: not now.** A run-time "listed proxy sent no `X-Forwarded-For`" log would fire on
   every health check from the proxy host; revisit with single sign-on in a pilot.
4. **Lead verification at merge (`39775bf`):** `just ci` 1309 Rust (+16 ignored) + 154 web;
   `just test-pg` 134/134; `just e2e` 45 passed, 5 skipped (screenshot journeys, need an
   environment variable); `just e2e-pg` 45 passed, 5 skipped.
