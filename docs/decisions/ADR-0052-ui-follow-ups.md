# ADR-0052: UI follow-ups (stacked diff, page-sticky table headers, command palette, key remapping, sign-in and trace review, drafts policy)

- **Status:** Accepted by the lead 2026-12-17 (delegated per ADR-0021); proposed by the UI agent, wave 3
- **Date:** 2026-12-17
- **Deciders:** lead; proposed by the UI agent
- **Related:** ADR-0049 (audit items A-23 … A-26, lead decision on Q-3),
  `docs/product/DESIGN_SYSTEM.md` §8 (shortcuts map), ADR-0035 (rendered changes),
  ADR-0039/0045 (traceability graph), ADR-0011 (sessions), `apps/web/DESIGN_NOTES.md` WEB-17,
  `docs/user-guide/settings-and-shortcuts.md`, `docs/user-guide/ACCESSIBILITY_REVIEW.md`

## Context

ADR-0049 left four UI audit items open (A-23 … A-26) and one lead decision as a follow-up
(Q-3: a site policy that clears unsent texts on sign-out for shared workstations). A-27
("Send for review" without confirmation) was decided by the lead and is not changed here.

The screenshot tour (`tests/e2e/screens.spec.ts`, 1440 and 390 CSS px, light/dark, EN/DE,
152 images) was run before and after this work. Before, at 390 px the rendered-changes page
cut off the new version in the drawing and its one four-column table scrolled sideways; the
change selector was an unstyled native control; the trace page put the intro and legend
before the graph and the "back" link at the very end; the sign-in page had no field-level
errors, no help, and its footer "Help" link did nothing while signed out.

## Constraints kept

- No new runtime dependency, no web font, no CDN, no telemetry; strict CSP unchanged
  (`style-src 'self'`: the measured header height is set through CSSOM, which CSP allows).
- Preferences and key overrides stay in this browser (`logicproof.prefs/1`); nothing about
  them is sent to the server.
- No shortcut approves, rejects, sends, releases or signs. `1`/`2`/`3` only select a
  disposition option; the person still saves it.
- Wording: flags, suggests, evidence. EN and DE through Fluent; DE remains a draft for the
  native review (ADR-0049 Q-4; "Unbekannt", "Änderungsnachweis" unchanged).
- Server change limited to one config field and one session-response field (below).

## Decisions

### 1. A-23 — Rendered changes: stacked layout, per-side element tables

- The table under each drawing is split into one table per side ("Old version",
  "New version"), each in a labelled `section` with an `h4` that carries a sign (− / +) and
  the words, and a left rule that differs in **style** (dashed for old, solid for new), not
  only colour. Each table has four columns (element, kind, content, mark) and uses the card
  layout below 40 rem, so it never scrolls sideways. The mark keeps its text ("changed",
  "removed", "added") and its glyph.
- Layout: **Settings → Work → Rendered changes** (`auto` default, `side`, `stacked`) and a
  "Layout" switch on the page (`aria-pressed`, key `d`). Below 40 rem the sides are always
  stacked and the switch is hidden.
- The drawing itself is produced by the server renderer (old and new side by side in one
  SVG). It is fitted to the width by default; **Drawing at full size** (`aria-pressed`) shows
  it at natural size in a scrollable, focusable region (two-dimensional content, 1.4.10
  exception). Restacking the drawing would need a renderer change and was out of scope.
- The change selector is a styled `select` with "Change n of N" (polite) and
  Previous/Next buttons when there is more than one change; keys `n`/`p` step and wrap.
- The "Back to the analysis" link moved from the bottom into the page header.

### 2. A-24 — Table headers that stay visible, without hiding focus (2.4.11)

ADR-0049 kept header rows sticky only inside a scrolling wrapper because a page-sticky
header "conflicted with the sticky top bar". Checked in the code: the top bar is **not**
sticky (`.lp-topbar` has no `position: sticky`), so the conflict was only with focus
visibility. Decision:

- When a table **fits** its wrapper (`TableWrap` measures; `data-scrolls="false"`), the
  wrapper no longer clips (`overflow: visible`) and the header cells stick to the top of
  the window. A table that scrolls sideways keeps its header inside the wrapper as before.
- `TableWrap` publishes the tallest sticky header height as `--lp-sticky-head` on `<html>`;
  `html:has(...)` sets `scroll-padding-top` to it, so a control that receives focus by Tab
  is scrolled below the header row, not under it (2.4.11 focus not obscured, minimum).
- Only at ≥ 40.01 rem wide **and** ≥ 30 rem high. Narrow windows use cards (no header row);
  very short windows (e.g. 400 % zoom) would lose too much height.
- Verified in `tests/e2e/ui-followups.spec.ts`: at 1440 × 600 Tab through the 22 key fields on
  Settings; each focused field is below the header row and inside the viewport; the header
  row was stuck at the top while doing so.

### 3. A-25 — Remaining DESIGN_SYSTEM §8 shortcuts, command palette, remapping

- **Command palette** (`Ctrl+K`, `⌘K` on Mac; also a "Commands" button in the top bar
  with `aria-keyshortcuts`): a modal dialog with an ARIA combobox and listbox
  (`aria-activedescendant`, APG pattern), grouped options ("On this page", "Go to",
  "Display and keyboard"), accent-insensitive search, live result count, an empty message;
  arrows, PageUp/PageDown, Enter, Escape; focus returns to the opener. It works even when
  single-key shortcuts are off (2.1.4 concerns single keys; `Ctrl/⌘+K` is the §8 exception).
  It offers page commands registered by the current page (`usePageCommands`), navigation,
  and preferences (language, colour scheme, shortcuts on/off). It never offers a signing or
  sending action.
- **New page keys** (§8 "Change review"): analysis `n`/`p` next/previous finding, `]`/`[`
  next/previous safety function, `e` evidence path of the current function, `c` comment on
  the current finding, `1`/`2`/`3` choose the first/second/third disposition option of the
  current finding (selection only, no save); rendered changes `n`/`p`/`d`; trace `x` now
  goes through the same handler (honours remapping and the off switch). `j`/`k`/`r` stay.
  **Change from ADR-0049:** `]`/`[` were aliases of `j`/`k`; they now move between safety
  functions as §8 specifies.
- **Not implemented from §8:** `v` (mark function reviewed: there is no per-function
  "reviewed" state in the model), `u` (expand unchanged lines: the server renders whole
  elements), `Ctrl/⌘+Enter` submit for review and in dialogs (A-27 keeps "Send for review"
  a plain button; adding a key for it was not asked), graph `+`/`−`/`f` zoom (the graph has
  no zoom), list `Home`/`End` row keys. The §8 "go to" targets (Overview, Connect, Mapping …)
  name screens that do not exist; the existing `g d/p/s/h` stay.
- **Layout independence:** keys are matched on `KeyboardEvent.key` (the character typed),
  never `code`. On a German layout `[`/`]`/`/`/`?` need AltGr or Shift; AltGr arrives as
  `Ctrl+Alt` on Windows, as `AltGraph` modifier on Linux and as Option on macOS. The handler
  accepts those modifiers **only** for non-alphanumeric characters, and never `Ctrl` alone,
  so `Ctrl+N`/`Ctrl+P` and screen-reader keys stay with the browser and assistive
  technology. Tested with synthetic DE-layout events (Vitest and Playwright).
- **Never while typing:** inputs, text areas, selects, `contenteditable`, an open modal
  dialog, IME composition and events already handled (`defaultPrevented`) are ignored.
- **Remapping:** **Settings → Keyboard → Shortcut keys** lists every action with where it
  applies, a one-character field and the default. Typing applies at once. A key already used
  by an action that can compete (same page scope, or global vs. any page; the second key of
  "go to" only competes with other second keys) is shown as an error (`aria-invalid`,
  `aria-errormessage`) and **not saved**. Per-row "Back to …" and "Reset shortcut keys"
  (with Undo). Overrides are stored in `prefs.keys` and re-validated on load (invalid or
  conflicting overrides are dropped). The shortcuts dialog and the palette show the
  effective keys. `Ctrl/⌘+K` and `Esc` are fixed.

### 4. A-26 — Structural review of sign-in and trace

Sign-in (`LoginPage.tsx`):
- Card with `h2`, one-line intro; a "Trouble signing in?" aside (password reset only by an
  administrator; lock after 5 failed attempts for 5 minutes; session ends after 30 minutes
  idle and 12 hours at most, unsent texts kept; the SSO line when configured; cookies
  needed). Numbers taken from `lp-auth` constants in this repository.
- Errors: the existing banner ("Enter your username and password.", live) now lists links
  to the invalid fields; each field has its own message (`aria-invalid`,
  `aria-errormessage`), focus goes to the first invalid field; a wrong password clears the
  password field and focuses it.
- "Show password" toggle (`aria-pressed`, text button, so the field's label stays
  "Password"); a polite Caps Lock note.
- Help is reachable while signed out: `#/help` shows the help page with "Back to sign-in"
  and the same sign-in help.

Trace (`TracePage.tsx`):
- "Back to the analysis" is the first action in the page header (it was the last link).
- A summary strip under the intro: which rule decided, the engine reason (`lang="en"`), the
  change path length as a button that moves focus to "Change path", and the shown counts.
- The truncation note moved above the view switch; the view switch's key hint shows the
  effective key or the off-state text.
- In the graph view the element details and the **legend** sit in a side column beside the
  graph (stacked below it on narrow screens). The table view is unchanged and remains the
  full alternative.
- Error state: header action back, retry, and a hint that the evidence paths on the
  analysis page hold the same chain in words.
- Palette commands: switch graph/table, go to the change path, back.

### 5. Drafts policy (ADR-0049 Q-3 follow-up)

- New server config field `clear_drafts_on_sign_out` (bool, default **false**,
  `#[serde(default)]`), returned as `clear_drafts_on_sign_out` in `SessionInfo` (login and
  `GET /session`). When true, the web app deletes **all** unsent texts in this browser
  (`logicproof.draft/1:*`) on an explicit sign-out. Preferences stay.
- Settings → This device says which policy applies. A session that times out keeps drafts
  (that is what drafts are for); the policy targets shared workstations where people sign
  out.
- Server files changed (minimal): `services/api/src/config.rs`,
  `services/api/crates/lp-api-types/src/lib.rs`, `services/api/src/api.rs`,
  `services/api/openapi.json`, struct literals in `services/api/tests/*.rs`, a new test in
  `services/api/tests/api.rs`, one row each in `services/api/README.md` and
  `deploy/README.md`. `deploy/bundle/server.json` is unchanged (default off).

## Consequences

- One new style sheet (`apps/web/src/styles/followups.css`) after `ui.css`; two new modules
  (`commands.ts`, `components/CommandPalette.tsx`); `shortcuts.ts` rewritten around an
  action table with scopes.
- `prefs` gains `diff` and `keys`; old stored preferences load unchanged (new fields default).
- The top bar has a "Commands" button (second row, right).
- Existing e2e selectors kept: `getByLabel("Password")`, "Enter your username and password.",
  "Back to the analysis", "Table view" (now "Table view: Old version" / "… New version").

## Tests

- Vitest: `src/followups.test.tsx` (21: DE-layout key events, AltGr, Ctrl+letter ignored,
  remapping and conflicts, `keyMap`/`parsePrefs`, go-sequence remap, off switch, palette
  combobox/filter/accent folding/keys, sign-in errors/links/focus/show password/Caps Lock,
  drafts policy on sign-out true/false/absent, Settings key table in EN and DE); updated
  `ChangesPage.test.tsx` (per-side tables, layout toggle, stepping, full size, `rowsOf`),
  `trace.test.tsx`, `ui.test.tsx`. Whole web suite: 146 tests.
- Playwright + axe (`tests/e2e/ui-followups.spec.ts`, 8 journeys): palette; analysis keys
  including a synthetic DE AltGr `]`; remap + conflict + reset; sticky header 2.4.11 walk;
  rendered changes at 1440 and 390 (no page or table sideways scroll, stacked, axe light and
  dark); sign-in errors/show password/wrong password/help while signed out/390; trace
  summary, back first, legend, `x`, palette; drafts policy with a second lp-server started
  with `clear_drafts_on_sign_out: true`.
- Rust: `services/api/tests/api.rs::the_drafts_policy_is_in_the_session_answer`, OpenAPI
  document test.

## UNVERIFIED

- Real German (and other) hardware keyboards, macOS Option behaviour and Linux `AltGraph`
  reporting in browsers other than Chromium: only synthetic events in Chromium/jsdom.
- Screen-reader announcement of the palette (combobox + `aria-activedescendant`), the
  "Change n of N" live note and the sign-in field errors (NVDA, JAWS, VoiceOver not run).
- `html:has()` support: Chromium checked; Firefox ≥ 121 and Safari ≥ 15.4 support `:has()`
  per their release notes (not re-read on 2026-12-17). Without `:has()` the header still
  sticks but focus could be scrolled under it.
- WCAG 2.2 success-criterion titles and numbers taken from the existing
  `ACCESSIBILITY_REVIEW.md` (https://www.w3.org/TR/WCAG22/, not re-read on 2026-12-17).

## Residual risks

- Drafts are kept when a session times out even with the policy on; a shared workstation
  left signed in keeps them until the next person signs out or 30 days pass.
- On a US Windows layout `Ctrl+Alt+]` also triggers "next safety function" (indistinguishable
  from AltGr). Harmless (moves focus only).
- At narrow width `d` does nothing visible (always stacked); the server drawing is fitted
  small at 390 px; the per-side tables carry the same content.
- The legend is shown in the graph view only (the table view needs none).
- Remapping cannot assign modifier combinations; this is deliberate (no new browser/AT
  conflicts).

## Open questions

- **Q-1** Should `v` (§8 "mark function reviewed") become a per-function checklist state? It
  would need a model decision; proposed: no until a pilot asks.
- **Q-2** Should the drafts policy also clear drafts when the session expires? Proposed: no
  (it would lose typed justifications on a timeout).

## Lead decisions (2026-12-17)

- **Q-1** No `v` ("reviewed") shortcut: there is no per-function reviewed state in the model,
  and adding one is a workflow change that needs its own decision.
- **Q-2** The drafts policy clears texts on an explicit sign-out only. A draft is keyed to its
  owner and is never shown to another signed-in user; keeping it after a time-out is the reason
  drafts exist. The Settings text and the operator guide say so.
- The `]`/`[` behaviour change (safety functions instead of aliases of `j`/`k`) is accepted; it
  follows DESIGN_SYSTEM §8 and is in the shortcuts dialog.
- Lead re-ran after merging: `just ci`, `just e2e` (43 passed, 5 opt-in skipped).
