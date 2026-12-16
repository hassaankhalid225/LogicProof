# Web app — design notes (M7 first and second slice)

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

Automated (`tests/e2e`): axe-core for WCAG 2.0/2.1/2.2 A and AA tags on every screen in the
light **and** the dark theme (switched with the theme buttons), EN and DE where shown; a
reflow check at 320 CSS px (400 % zoom of 1280 px: no horizontal scrolling of the document or
the main region; data tables may scroll inside their wrapper, a WCAG 1.4.10 exception) on
login, dashboard, projects, project (reviewer and admin), analysis (light and dark) and
users; a keyboard-only journey (Tab/Enter/Space only: sign in, open the waiting review from
the dashboard, reason, statement, password, approve, both downloads), which also checks that
each reached control shows a focus indicator and that focus moves to `#main` after
navigation. Built in: skip link, landmarks, one `h1` (product) and an `h2` per page, main
navigation with `aria-current`, labelled form controls, role checkboxes in a fieldset with a
legend, success messages in a polite live region, errors as `role=alert`, tables with
captions or `aria-labelledby` and header scopes, the verify command wraps.

**Still needs a manual pass (not automatable here):** screen reader (NVDA + Firefox, JAWS +
Chrome, VoiceOver + Safari) on the dashboard stat tiles (`dl` read as term/value pairs),
the live announcements "Account … added" and "Roles of … saved", the role checkboxes after a
person is chosen (states are pre-set from the current roles), the approval form and its
error summary, and the German pages; real 400 % browser zoom and text-spacing (WCAG 1.4.12)
on Windows; Windows high-contrast / forced-colors mode; focus order review of the analysis
page side panel at narrow widths.

## WEB-09 Not in this slice

Analysis comparison across versions, pagination, SSO sign-in button (the stub reports "not
configured"), a progress percentage for long analyses (the job only reports its state,
WEB-13), display of the vendor-compare reconciliation
inside the analysis page (it is in the downloadable result), disabling or deleting accounts,
password change.

## WEB-10 Dashboard (second slice)

Home page (`#/`, `#/dashboard`). Per project: analyses by status as stat tiles (a plain `dl`,
number above its label visually, label first in reading order; no chart library: nothing
here needs one), reviews waiting for my decision and recently flagged (affected/unknown)
safety functions, both as tables. The server decides what is "waiting for me" (API-13).

## WEB-11 Accounts and roles (administrators)

`#/admin/users` (main navigation shows "Users" to administrators only; other users get "Page
not found"). The initial password is typed twice in `type=password autocomplete=new-password`
fields, compared locally (`input.password-mismatch`), removed from component state before the
request is sent and cleared after every attempt; it is never rendered, and the server never
returns it. Roles: project page → Members; administrators choose a person (administrators are
not offered) and tick roles; saving none removes the person. Every change is audited by the
server.

## WEB-12 Approval statement download

Next to the change record the approval card offers "Download approval statement"
(`<aid>.approval.json`) when the server stored one; the verify command then adds
`--approval <aid>.approval.json` (and `--vendor-compare <path>` when the analysis bound a
list).

## WEB-13 Analysis jobs and the vendor-list typist (M8 part A)

"Run analysis" starts a job (`202`, services/api API-05). The page polls
`GET …/jobs/{jid}` every 500 ms (`JOB_POLL_MS`), shows the state in a polite live region that
is in the DOM from the start ("queued … starts when an analysis slot is free", "running …
opens the result when it is ready"), opens the analysis when the job is done and shows the
failure by its code otherwise (`error-analysis-timeout`, `-memory`, `-crashed`,
`-output-too-large`, `-output-invalid`, `error-input-too-large`, `error-job-*`). The button
stays focusable while busy and a second submit is ignored. Polling stops when the page is
left. There is no "Typed by" field any more: the server binds the signed-in author as the
person who typed the vendor-compare list (ADR-0027 condition 3), and the analysis page shows
that person's display name (`inputs.vendor_compare_typist`), falling back to the stored text
for analyses made before.
