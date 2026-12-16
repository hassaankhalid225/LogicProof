# Web app — design notes (M7 first slice)

Decisions for the first M7 screens. The lead moves accepted items into `docs/`.

## WEB-01 Hash routes, no router dependency

`#/projects`, `#/projects/{pid}`, `#/projects/{pid}/analyses/{aid}` (`src/router.ts`, ~50
lines). The server needs no per-route fallback and no new dependency enters the bundle.
After navigation focus moves to `<main>` and `document.title` changes (WCAG 2.4.2, 2.4.3).

## WEB-02 API client and errors

`src/api/client.ts`: same-origin `fetch`, JSON only, `X-CSRF-Token` on every non-GET request
(token from the session response, kept in memory only). A `401` fires `lp:unauthorized` and
the shell returns to the sign-in page. Errors carry the server's stable `code`; the UI shows
the Fluent message `error-<code>` (dots become hyphens) and falls back to `error-generic`
with the code. A Vitest test lists every server and client code and checks a message exists.
Types are mirrored by hand from `lp-api-types` (services/api API-03).

## WEB-03 The server decides, the UI explains

The analysis response carries `actions.{submit,approve,reject,needs_analysis}` with
`allowed` and a violation `reason`. The review panel only shows the forms the server allows;
when approval is refused for a reason other than status (for example `four-eyes.author`) it
says why in a banner instead of hiding silently. Client-side checks on the approval form
(reason length, statement, password) only save a round trip; the server checks the same
rules and its violations are listed in an error summary that receives focus.

## WEB-04 Approval form

Reason (counter shows the policy minimum), an unchecked statement checkbox, the password
(`autocomplete="current-password"`, cleared after every attempt), and a button named
"Approve impact analysis", not "OK". The form states the record hash being approved. Send
back / reject share one reason field and are visually secondary; reject uses the danger style
and the text "Reject" (never colour alone).

## WEB-05 Verdict display

Verdict badges use glyph + text + colour, plus a stripe pattern for Unknown (DESIGN_SYSTEM
§7.4). Any verdict string the UI does not know is shown as Unknown, never as Not affected.
Cards are sorted Unknown → Affected → Not affected, then by id. The engine's reason strings
and rule labels from the result are English; they are marked `lang="en"` and accompanied by a
localised one-line rule description (V1–V5). Evidence paths render as ordered lists with
hop-kind chips (`edge-*` messages). Hashes show 12 characters with the full value available
to screen readers and as a tooltip.

## WEB-06 Fluent without bidi isolation

Bundles are created with `useIsolating: false`: both locales are left-to-right, and the
invisible U+2068/U+2069 marks would otherwise end up in copied ids, paths, hashes and the
verify command.

## WEB-07 Wording guard

The locale test fails on "certif", "guarantee", "ensur…", "prove(s)", "compliant",
"compliance" (EN) and "zertifizi", "garantier", "gewährleist", "Konformität", "konform",
"stellt sicher", "beweist" (DE). The approval statement says LogicProof is decision support
and the decision belongs to the person approving. German follows the glossary (Betroffen,
Nicht betroffen, Unbestimmt, Nachweispfad, Freigeben, Prüfer, Revalidierungsumfang,
Audit-Protokoll); it is a working translation pending native safety-engineer review (UX-Q11).

## WEB-08 Accessibility checks

Automated: axe-core in `tests/e2e` for WCAG 2.0/2.1/2.2 A and AA tags on every screen, EN and
DE, before and after approval. Built in: skip link, landmarks, one `h1` (product) and an `h2`
per page, labelled form controls, visible focus ring from the tokens, tables with captions
and header scopes, the verify command wraps instead of scrolling. Not yet done: manual
screen-reader pass, 400 % zoom review, dark-theme axe run.

## WEB-09 Not in this slice

Member and role management UI (API only), analysis comparison across versions, dashboards,
pagination, SSO sign-in button (the stub reports "not configured"), live progress for long
analyses.
