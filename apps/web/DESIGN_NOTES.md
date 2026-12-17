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
Nicht betroffen, Unbekannt, Nachweispfad, Freigeben, Prüfer, Revalidierungsumfang,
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

**Scripted WCAG 2.2 AA pass (2026-12-16):** `tests/e2e/wcag22.spec.ts` adds the following on
every page:

- a keyboard walk at 1440, 640 and 320 px and in forced colours: visible focus, focus not
  obscured, no trap, skip link first;
- ARIA snapshots: every control has a name;
- headings and landmarks;
- target size (2.5.8);
- 200 % text and W3C text spacing;
- reduced motion;
- language of parts.

It also checks focus after sign-in, sign-out and an approval decision, the approval error
summary, paste into password fields, and the administrator chain on the approval card.

The method, the per-criterion checklist (before and after), the fixes, the token contrast
ratios and what still needs a person with NVDA, JAWS or VoiceOver are in
`docs/user-guide/ACCESSIBILITY_REVIEW.md`. That pass does not replace the manual pass with
assistive technology.

## WEB-09 Not in this slice

Still out of scope:

- analysis comparison across versions;
- pagination;
- an SSO sign-in button (the stub reports "not configured");
- a progress percentage for long analyses (the job only reports its state, WEB-13);
- deleting accounts;
- a recorded decision per reconciliation difference (AN-10; the page says so).

These were listed here before and are now done:

- the vendor-compare reconciliation on the analysis page (WEB-14);
- disabling accounts and password change (WEB-11, M8 F-11).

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

## WEB-14 Vendor reconciliation, administrator chain, session timing (pre-pilot)

**Reconciliation (ADR-0027 condition 6).** The analysis page shows the reconciliation of
LogicProof's result with the typed vendor-compare list (`result.vendor_compare`,
`logicproof.reconciliation/1`). It appears after the safety functions and has these parts:

- **The list.** Who typed it: the signed-in author, as bound by the server; for older
  analyses, the stored text marked "stated, not authenticated". Also the compare filter,
  the number of listed blocks, the source and the collective F-signatures.
- **Statuses.** Each block gets one status. Each status is a named region with a glyph,
  text and colour, and a paragraph on what it means for the reviewer:
  - only in the vendor list (R1);
  - only in LogicProof (R2);
  - no one-to-one match (R3);
  - collective F-signature differs (R4);
  - matched;
  - out of scope.
- **Out of scope** is derived on the page. These are units with a semantic change in the
  diff that the reconciliation neither matched nor flagged.
- **Engine text** stays English (`lang="en"`).
- **Binding (record-binding/2).** How the change record binds the list: the list file and
  its SHA-256 (`inputs.vendor_compare_sha256`, new in the API; absent for older analyses),
  the content hash (`input_hash`), the typist's actor id and the reconciliation hash.
- **Warning banner.** When there are differences, a banner at the top of the page names how
  many. Its button moves focus to the section.
- **No per-difference decision.** The server does not record a decision per difference
  yet (AN-10), so the page asks the reviewer to say in the reason how each was resolved.

**Administrator chain (ADR-0032).**

- The approval card lists the administrators in control of the author's and of the
  approver's account (`controlled_by`), or "none recorded".
- With the two-admin rule (`SessionInfo.two_admin_rule`, new in the API), the users page
  says that the rule is on. A grant then answers `202` and becomes a request
  (`admin_requested_by`).
- Pending requests are listed with the requester. Another administrator confirms with the
  same `PUT {admin: true}`. The requester sees "You asked; another administrator must
  confirm" instead of a button.

**Session timing (WCAG 2.2.1).**

- A key press or click renews the session (`GET /session`) once half the idle time has
  passed since the last request. Two minutes before the idle timeout, a sticky
  `role=alert` warning offers "Stay signed in".
- After a timeout the sign-in page says that the session ended.
- The absolute 12 h limit is not extended (ADR-0011).

## WEB-15 Traceability graph page (FR-055, NFR-060; ADR-0039)

Route `#/projects/{pid}/analyses/{aid}/trace/{sf}` (SF id `[A-Za-z0-9][A-Za-z0-9._-]{0,63}`).
One "Traceability graph" link per safety function on the analysis page. Data from
`GET …/trace/{sf}` (`src/api/trace.ts`; `request` in `client.ts` is exported for it).

- **Layout** (`components/trace/layout.ts`):
  - Columns: sources, longest-path layers of the program blocks over data edges (DFS back
    edges ignored), actuators. Rows by one barycentre sweep, ties in server order.
  - Pure function of the graph; tested on every press graph and a synthetic one.
  - No layout library (ADR-0039 decision 6).
  - **Fit to the frame** (2026-12-16 follow-up; the actuator column was cut off at the right
    edge of the frame at 1440 px): the SVG is `width: 100%; height: auto` with its viewBox,
    `max-width` = natural width (never enlarged) and `min-width` = `MIN_SCALE` (0.8) × natural
    width (below that the frame scrolls rather than shrink 11 px text under about 9 px). The
    details column is `minmax(15rem, 20rem)`. Sizes are set through React's CSSOM `style`
    (allowed by `style-src 'self'`; the e2e run under the server's CSP shows them applied).
    Vitest: every node with its decorations (step badge, focus ring, stacked shape) lies
    inside the viewBox, for every press graph, the synthetic one and a wide stress graph.
    E2E (`trace.spec.ts`): at 1280 and 1440 px every node box is inside the visible frame
    and the SVG, and the frame does not scroll horizontally. Residual: graphs with more than
    about four columns are drawn at 0.8 and scroll horizontally at these widths.
- **Graph** (`TraceGraph.tsx`):
  - SVG `role=group` with a count. Each node is `role=button`, `aria-pressed`, with a roving
    tab stop: arrows and Home/End move, Enter or Space selects.
  - The node text and the F / step badges are drawn in an `aria-hidden`, `pointer-events:
    none` overlay. The button's name starts with the same lines, so axe
    `label-content-name-mismatch` (2.5.3) holds even when a label is clipped to 22 characters.
  - Edges are decorative. The table and the details panel list them.
- **Not colour alone:**
  - Affected: thick solid line, ▲ and "Affected".
  - Unknown: dashed line, hatched fill, ? and "Unknown".
  - Changed: dotted outline and "~".
  - Step on the path: numbered circle.
  - Shapes per DESIGN_SYSTEM §7.3: pill sensor, notched actuator, double-border F-block,
    hatched + lock protected, dashed sources, stacked collapsed chain. A legend in words is
    always shown.
- **Table view** (`TraceTable.tsx`; button or `X`):
  - Every node and every edge, with the same wording helpers (`text.ts`).
  - Vitest and `tests/e2e/trace.spec.ts` compare the ids of SVG and table.
- **Styles:** `styles/trace.css`, tokens only, light and dark. axe passes in EN/DE ×
  light/dark for graph, graph with details, and table.
- **Strings:** `locales/{en,de}/trace.ftl` (added to `FTL_SOURCES`), including
  `error-trace-not-available` and `error-trace-function-not-found`.
- **Cut graphs (ADR-0045):** when the answer has `truncated` (services/api API-18), a warning
  banner above the graph and table (`data-testid="trace-truncated"`) states how many elements
  and connections are shown of how many, the hidden ones per impact, that evidence is never
  hidden, and points to the JSON download. Numbers are formatted by Fluent per locale.
  Test: `components/trace/truncated.test.tsx` (EN, DE, no note for a whole graph).

## WEB-16 Professional UI and user control (ADR-0049)

Audit, findings table and decisions: `docs/decisions/ADR-0049-professional-ui-and-user-control.md`.

- **Layer:** `styles/ui.css` after `base.css`; patterns only, colours and spacing from the
  existing tokens. `--lp-density-*` and motion set on `<html>` from preferences. System font
  stack (L-38). Biome's descending-specificity rule shapes the order: the top-bar section is
  last. No `!important` (also not in print).
- **Shell (`App.tsx`):** `h1` brand, page `h2`; two-row top bar; at ≤ 64 rem (signed in) a
  "Menu" button (`aria-expanded`, `aria-controls="lp-menu"`) toggles `data-open` on the menu;
  Escape closes it and focuses the button; route changes close it. Wide screens use
  `display: contents` on the menu wrapper. Footer: Help, Keyboard shortcuts, Settings. The
  start-page preference redirects `#/` after sign-in.
- **Components:** `PageHeader` (crumbs, title, intro, actions), `Skeleton`, `LoadError`
  (retry), `DataTable` (caption, row count, filter above a row threshold, sort buttons with
  `aria-sort`, pages per `rows` preference, empty state, card layout < 40 rem with
  `data-label`), `TableWrap` (scrolls on either overflow), `Time` / `useFormatTime`
  (UTC "YYYY-MM-DD HH:mm:ss UTC" or local; ISO in `title`), `useProjectName` (breadcrumb name;
  one extra `GET /projects/{pid}`).
- **Toasts (`Toasts.tsx`):** `<aside aria-label="Messages">` with two `aria-live` regions
  (polite, assertive), not `role=status`/`alert`, so page-level `getByRole("status")` stays
  unique. No focus move; dismiss button; errors stay until dismissed; optional undo action.
  Text is rendered in the language active at the time of the action.
- **Confirmations (`ConfirmDialog.tsx`):** `useConfirm()` returns a promise; the default
  context (no provider, unit tests) resolves `true`. Modal `dialog`, focus on Cancel, Escape
  resolves `false`, focus returns to the opener. Used for approve, reject, send back,
  disposition change after approval, create release (only when the form is complete), and
  admin disable / grant / revoke / unlink.
- **Drafts (`drafts.ts`):** `useDraft(parts, initial)`; key `logicproof.draft/1:` + user +
  parts; 30-day expiry; owner from `DraftOwnerContext` (no owner → not stored). `DraftNote`
  shows "restored" with Discard (+ undo toast); `SentenceCount` mirrors the server rules
  (`is_sentence`: ≥ 15 chars and ≥ 3 words; reasons: chars only). Cleared after a
  successful submit.
- **Preferences (`prefs.ts`):** key `logicproof.prefs/1`; every field validated on load.
  Settings page `#/settings`, Help page `#/help` (verdict glossary, terms, how-to).
- **Shortcuts (`shortcuts.ts`, `ShortcutsDialog.tsx`):** list in `SHORTCUTS`; `isTyping`
  and `isShortcutEvent` guard every handler; with `prefs.shortcuts === false` only Escape
  and modified keys act. `[data-nav-item]` marks findings for `j`/`k`.
- **Analysis page:** summary strip with "What do the verdicts mean?", contents links
  (static, not sticky: a sticky list covered 24 px targets in axe), "Go to review", "Print",
  findings filter all / open.
- **Tests:** `src/ui.test.tsx`; `src/test/setup.ts` clears `localStorage` around each test;
  e2e `tests/e2e/ui.spec.ts`; screenshot tour `tests/e2e/screens.spec.ts`
  (`LP_E2E_SCREENS=<dir>`).

## WEB-17 — UI follow-ups (ADR-0052)

- **Layer:** `styles/followups.css` after `ui.css` (imported in `main.tsx`); tokens only.
- **Shortcuts (`shortcuts.ts`):** `ACTIONS` table (id, default key, scope `global` /
  `analysis` / `changes` / `trace`, `seq` for the second key of "go to"). `keyMap(prefs.keys)`
  gives the effective keys (invalid or conflicting overrides dropped); `conflictFor` and
  `overlaps` define what competes. `shortcutKey(e)` returns the typed character or null
  (typing, dialog open, IME, `defaultPrevented`, meta, Ctrl alone, modifiers with letters or
  digits). `useGlobalShortcuts` handles the palette key, global actions and the "go to"
  sequence, then asks the current page's commands for an action bound to the key.
- **Page commands (`commands.ts`):** `usePageCommands(cmds)` registers the current page's
  commands (label, keywords, optional `action`); the palette lists them and the shortcut
  handler runs the one whose `action` matches. `matchCommands` folds accents and case.
- **Palette (`components/CommandPalette.tsx`):** modal `dialog`; combobox input with
  `aria-activedescendant` over a listbox of grouped options; the result runs after the
  dialog closes and focus is back on the opener.
- **Settings:** "Rendered changes" layout radio (`prefs.diff`), `KeyRemap` table (one input
  per action, per-row reset, reset all with undo), drafts policy text from the session.
- **TableWrap:** fitting tables (`data-scrolls="false"`) get page-sticky headers on wide,
  tall windows; the tallest sticky header height is published as `--lp-sticky-head` for
  `scroll-padding-top`.
- **Changes page:** `SideTable` per side, `RenderedViewFigure` with fit / full size, layout
  `data-layout` on `.lp-diffsides`; `rowsOf` splits view rows by side.
- **Sign-in / Help / Trace:** see ADR-0052 §4. `SignInHelp` is shared by the sign-in aside
  and the signed-out Help page.
- **Session:** `SessionInfo.clear_drafts_on_sign_out` (optional in the client type for old
  servers); the shell clears `logicproof.draft/1:*` on explicit sign-out when true.
- **Tests:** `src/followups.test.tsx`; e2e `tests/e2e/ui-followups.spec.ts`.
