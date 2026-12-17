# ADR-0049: Professional web UI and user control (settings, shortcuts, confirmations, drafts)

- **Status:** Proposed (UI/UX agent, 2026-12-16; lead to accept)
- **Date:** 2026-12-16
- **Deciders:** lead; proposed by the UI/UX agent
- **Related:** `docs/product/DESIGN_SYSTEM.md` (tokens, §8 shortcuts map, §9 glossary),
  ADR-0011 (sessions), ADR-0032 (four-eyes approval), ADR-0040 (release pack),
  ADR-0039/0045 (traceability graph), ADR-0048 (CLI localisation, German terms);
  `apps/web/DESIGN_NOTES.md` WEB-16; `docs/user-guide/settings-and-shortcuts.md`;
  `docs/user-guide/ACCESSIBILITY_REVIEW.md`; legal L-38 (no web fonts)

## Context

The founder asked (2026-12-16, translated): "Make its UI fully professional and fully
user-friendly, and make it so the user is in control."

The web app (WEB-01 … WEB-15) was functionally complete for v1 and passed axe and the
scripted WCAG 2.2 AA checks. A screenshot tour of every page (`tests/e2e/screens.spec.ts`,
opt-in with `LP_E2E_SCREENS`; 1440 px and 390 px, light and dark, EN and DE; 136 images
before, 152 after with the two new pages) and a heuristic review showed that it still felt
like an engineering prototype: chrome took a quarter of a phone screen, consequential
actions ran on one click, typed justifications could be lost, the dashboard did not answer
"what needs me", tables could not be filtered or sorted and broke apart at 390 px, and the
person had no place to set how the app behaves.

Review method: Nielsen's ten usability heuristics (names used as a checklist; exact
wording UNVERIFIED, not re-read in this session: https://www.nngroup.com/articles/ten-usability-heuristics/)
and WCAG 2.2 AA (https://www.w3.org/TR/WCAG22/; success-criterion numbers from the
existing `ACCESSIBILITY_REVIEW.md`, not re-read on 2026-12-16, UNVERIFIED for this ADR).
Each page was reviewed on the BEFORE screenshots and in the code.

## Constraints kept

- No API contract, record, hash or analysis-output change. No new server endpoint.
- No new runtime dependency, no web font or font file (L-38), no CDN; strict CSP
  (`script-src 'self'; style-src 'self'`, no inline style or script) still holds; the
  static demo journey passes under its CSP.
- No telemetry, no analytics. Preferences and drafts live in this browser's
  `localStorage` only.
- Wording: the app flags and suggests; a person decides. No "certifies", "guarantees",
  "safe", "compliant".
- Every new string in EN and DE (`locales/{en,de}/web.ftl`, block "Professional UI and
  user control (ADR-0049)"); DE is a draft for native review.

## Audit findings

Severity: **H** = can cause a wrong or unintended consequential action or blocks a task on
a supported device; **M** = slows a core task or hides information; **L** = polish.

| # | Sev | Page | Issue (before) | Fix (after) | State |
|---|---|---|---|---|---|
| A-01 | H | Analysis (review) | Approve, reject and send back ran on one click after the form was filled; the consequence (server signs a change record in your name, audit entry) was not restated at the moment of action (heuristics: error prevention). | Confirmation dialog naming the analysis, the impact hash (first 12 hex characters) and what happens; "Approve and sign" / "Reject" (danger) / "Send back"; Escape and Cancel cancel; focus starts on Cancel and returns to the opener. Local validation runs before the dialog. | Fixed |
| A-02 | H | Analysis (findings) | Changing a disposition after approval withdraws the approval (FR-054) without warning. | Confirmation "Change and withdraw the approval" when the analysis is approved. | Fixed |
| A-03 | H | Releases | A release cannot be deleted (server refuses DELETE), yet "Create release" ran on one click. | Confirmation naming label and included changes and stating that a release is permanent; only shown when the form is complete, so the server's own refusal path is unchanged. | Fixed |
| A-04 | H | Users (admin) | Disable account, grant and revoke administrator, unlink single sign-on ran on one click. | Confirmation per action stating the consequence (e.g. sessions end). Enabling an account is not confirmed (it restores access and is reversible). | Fixed |
| A-05 | H | All, 390 px | Brand, two nav links, language and theme toggles, user name, notifications, password and sign-out stacked above the content: about a quarter of the first screen before the page title; no way to collapse. | Two-row top bar; at ≤ 64 rem a "Menu" button (`aria-expanded`, `aria-controls`) shows and hides the navigation and account controls; Escape closes it and focus returns to the button; the language and theme toggles stay in the menu and are also in Settings (with "same as system"). | Fixed |
| A-06 | M | Analysis, comments, review | Justifications, reasons and comments were lost on reload, navigation or session timeout. | Drafts autosaved per user, project, analysis and finding in `localStorage` (prefix `logicproof.draft/1:`, 30 days), restored with a "restored draft" note and "Discard" (with undo), cleared on successful submit; never auto-submitted. | Fixed |
| A-07 | M | Analysis | The 15-character / 3-word sentence rule (`is_sentence`) was only reported after submit; the counter counted characters only. | Live counter "n characters, n words; at least 15 and 3 words" with an "ok" state, wired with `aria-describedby`; reasons count characters only (server rule `min_reason_chars`). | Fixed |
| A-08 | M | Dashboard | Per-project status counts; an author had no list of own open analyses; a reviewer had to read tables to see what needed a decision. | Work queue: "Needs your action" tiles (reviews waiting for you, your open analyses, unread mentions), then "Waiting for your decision", "Your open analyses", "Unread mentions", "Recently flagged safety functions", then projects. | Fixed |
| A-09 | M | Projects, project, releases, users, dashboard | Tables had no filter or sort; at 390 px columns were squeezed until words broke per letter (e.g. release table). | Shared `DataTable`: caption, visible row count, filter field (when more than a few rows), sortable columns (`aria-sort`, buttons), rows per page, empty state; below 40 rem rows become labelled cards. | Fixed |
| A-10 | M | All | Times shown as raw ISO (`2026-12-16T17:14:08Z`). | "2026-12-16 17:14:08 UTC" by default, or local time per setting; the stored ISO value in the `title` and `<time datetime>`. | Fixed |
| A-11 | M | All | No settings page: language and theme toggles only in the header, no "same as system" theme, no density, motion, time zone or start page choice. | Settings page (see Decision 3), reset to defaults with undo. | Fixed |
| A-12 | M | All | No keyboard shortcuts and no list of them; long pages needed many Tab presses. | Shortcuts (Decision 4) with a `?` dialog and an off switch for single-key shortcuts (WCAG 2.1.4). | Fixed |
| A-13 | M | Releases, changes, serial timeline | Breadcrumb showed the project id (`P-0001`) where other pages showed the name. | Breadcrumb shows the project name (falls back to the id). | Fixed |
| A-14 | M | Several | Loading showed plain text; a failed load showed an error without a way to retry. | Skeleton placeholders (no animation under reduced motion) and an error block with "Try again" on dashboard, projects, project, analysis, changes, trace, serial timeline, releases and users. | Fixed |
| A-15 | M | Several | Success of an action was shown only as text somewhere on the page, sometimes off screen. | Toasts in a labelled `aside` with `aria-live` (polite; errors assertive and not auto-hidden), dismissible, no focus move; actions with undo offer it there. | Fixed |
| A-16 | M | Analysis | "Affected / Unknown / Not affected" were not explained where they are shown. | "What do the verdicts mean?" disclosure in the summary strip; full glossary on the new Help page. | Fixed |
| A-17 | M | Analysis | Long page; the review panel was far below the findings, especially at 390 px. | Header actions "Go to review", "Print"; in-page contents links; `j`/`k` move between findings, `r` goes to review. | Fixed |
| A-18 | L | Analysis (findings) | No way to see only what still blocks submission. | "Show: all / open" filter (open = blocking without disposition) with an empty state. | Fixed |
| A-19 | L | Analysis | Printing included navigation, forms and buttons. | Print stylesheet: chrome, forms and actions hidden; findings, evidence paths and hashes kept. | Fixed |
| A-20 | L | Unknown route | Bare "not found" text. | Page header with a way back to the dashboard. | Fixed |
| A-21 | L | Header | The button "Password" led to an account page with more than the password. | Renamed "Account" ("Konto"); the page has an intro line. | Fixed |
| A-22 | L | All | No route to help from every page. | Footer links: Help, Keyboard shortcuts, Settings. | Fixed |
| A-23 | M | Changes (rendered) | Side-by-side element tables still scroll horizontally at 390 px. | — (needs a stacked diff layout; changes page owned by ADR-0039/WEB-14 work). Follow-up: per-side tables, stacked layout and layout setting (ADR-0052 §1). | Done in ADR-0052 |
| A-24 | L | All tables | Header rows stick only inside a scrolling table wrapper, not to the page. | — (page-sticky headers conflicted with the sticky top bar and WCAG 2.4.11 "not obscured" checks). Follow-up: headers of fitting tables stick to the page with `scroll-padding-top` (ADR-0052 §2). | Done in ADR-0052 |
| A-25 | L | Analysis | DESIGN_SYSTEM §8 lists more shortcuts (command palette `Ctrl/⌘+K`, `n`/`p`, `v`, `e`, `d`, `c`, `1`/`2`/`3`, remapping). | Only the subset in Decision 4; turning off is offered, remapping is not. Follow-up: palette, `n`/`p`, `]`/`[`, `e`, `c`, `1`–`3`, `d`, remapping (ADR-0052 §3; `v`, `u`, `Ctrl/⌘+Enter` not done, reasons there). | Mostly done in ADR-0052 |
| A-26 | L | Trace, login | Pages restyled through shared tokens only; no structural review beyond the `x` shortcut now honouring the off switch. | — Follow-up: structural review of both pages (ADR-0052 §4). | Done in ADR-0052 |
| A-27 | L | Analysis | "Send for review" has no confirmation (the author can still change dispositions while in review). | — open question Q-1. | Left |

## Decision

1. **One design layer on top of the existing tokens.** `apps/web/src/styles/ui.css`
   (imported after `base.css`) adds patterns only: page header, cards, empty states,
   skeletons, data tables (card layout below 40 rem), dashboard queue, toasts, dialogs,
   settings, help, glossary, footer, top bar, forced-colours and print rules. Colours,
   spacing and type come from the existing custom properties; density and motion are two
   more properties set from preferences on `<html>`. System font stack only. Verdicts and
   statuses keep glyph + text + colour (never colour alone).
2. **Shared components** (`apps/web/src/components/`): `PageHeader` (crumbs, title,
   intro, actions), `Skeleton`, `LoadError` (retry), `DataTable`, `Time`, `Toasts`,
   `ConfirmDialog` (`useConfirm`), `ShortcutsDialog`; `drafts.ts` (`useDraft`, `textStats`).
3. **Settings, per device, no server state** (`prefs.ts`, key `logicproof.prefs/1`,
   validated on load, unknown values fall back to defaults):
   language (same as browser / English / Deutsch), colour scheme (same as system / light /
   dark), table and list spacing (comfortable / compact, targets stay ≥ 24 px), motion
   (same as system / always reduce), times (UTC / local, ISO on hover), start page after
   sign-in (dashboard / projects), rows per table page (10 / 25 / 50 / 100), single-key
   shortcuts (on / off), delete unsent texts (drafts), reset to defaults (with undo). If
   the browser refuses storage the page says that settings last only until the page closes.
4. **Keyboard shortcuts** (`shortcuts.ts`): `?` this list; `/` focus the page's filter or
   search field; `g d` / `g p` / `g s` / `g h` go to dashboard / projects / settings / help;
   `Esc` closes a dialog or the menu; on the analysis page `j` or `]` next finding, `k` or
   `[` previous finding, `r` go to review; on the trace page `x` graph ↔ table. Rules: no key
   acts while focus is in a text field or a modifier is held; while a dialog is open only
   its own keys act; single-key shortcuts can be turned off; no shortcut approves, rejects,
   releases, signs or sends anything.
5. **Confirmations** for consequential server actions (A-01 … A-04): the dialog states the
   consequence, focuses Cancel, Escape cancels, focus returns to the opener. No server
   action is undoable from the UI (records are signed and append-only), so undo is offered
   only for local actions: reset settings, discard a draft.
6. **Drafts never act on their own.** They are restored into the field and marked; sending
   is always a person's click.
7. **Evidence stays visible.** Evidence paths, hashes, the vendor-compare reconciliation
   and downloads are not hidden behind filters or collapsed by default; the findings filter
   only narrows the list and says so.

## Core task step counts (SYNTHETIC tour data set, one blocking finding)

Counted as page visits and deliberate actions; scrolling not counted.

| Task | Before | After | Note |
|---|---|---|---|
| Author: find own open analyses | Dashboard → Projects → project → read analyses table (3 pages) | Dashboard "Your open analyses" (1 page) | |
| Author: reach the review panel after dispositions | scroll the whole page | "Go to review" or `r` (1 action) | |
| Reviewer: find what needs me | Dashboard "Waiting for your decision" (1 page) | same, plus count tile | unchanged count |
| Reviewer: approve | reason, password, checkbox, Approve (4) | same + "Approve and sign" in dialog (5) | one deliberate extra step |
| Release manager: create release | Dashboard → Projects → project → Releases → form → Create | same, "New release" jumps to the form, + confirm | one deliberate extra step |
| Admin: disable an account | Users → scan table → Disable (1 click) | Users → filter → Disable → confirm | one deliberate extra step |

## Consequences

- Three new front-end-only concepts (preferences, drafts, toasts) and one new dependency on
  `localStorage`; all degrade to defaults when storage is unavailable.
- Drafts hold unsent text on the device for up to 30 days. On shared workstations the
  person can delete them (Settings → This device); signing out does not delete them
  (Q-3).
- Breadcrumbs on releases, changes and serial pages make one extra `GET /projects/{pid}`.
- Two e2e journeys now pass through confirmation dialogs; their meaning is unchanged.
- The static demo test (`tools/static-demo/test-demo.cjs`) was adapted to the dialog,
  the menu and the project-name breadcrumb (out-of-scope file, minimal edit).

## Tests

- Vitest `apps/web/src/ui.test.tsx` (13): preferences parse/save/load, time format, text
  stats, drafts per user / restore / clear, DataTable sort / filter / pages / empty,
  shortcut guards, ConfirmDialog Escape and focus return, settings reset with undo.
  `findings.test.tsx` and `components.test.tsx` adjusted for the new time format and
  German term.
- E2E `tests/e2e/ui.spec.ts`: settings persist across reload, reset + undo (German UI);
  shortcuts dialog (`?`, Escape, focus return), `g p`, `/`, typing `?` in a field does
  nothing, off switch, footer button; analysis `j`/`k`/`r` and "Go to review" with axe in
  both themes; 390 px menu. `journey`, `release`, `sso`, `wcag22` journeys updated for the
  dialogs and the "Account" label. `screens.spec.ts`: opt-in screenshot tour.

## Open questions

- **Q-1** Should "Send for review" ask for confirmation? Proposed: no (reversible while in
  review), but the founder may prefer symmetry.
- **Q-2** Toasts are written in the language active when the action happened; after
  switching language an open toast keeps the old language.
- **Q-3** Should sign-out delete drafts? Proposed: no (the point is to survive a session
  timeout); a site policy option could be added later.
- **Q-4** German strings of this ADR are drafts for native review (UX-Q08 terminology
  applied per the lead's decision: "Unbekannt", "Änderungsnachweis").

### Lead decisions (2026-12-16, delegated per ADR-0021)

- **Q-1** No confirmation for "Send for review": it is reversible while in review and the
  four-eyes approval that follows is the real gate. A-27 stays "Left"; revisit if pilot
  users send by mistake.
- **Q-2** Accepted: a toast keeps the language it was written in; toasts close by themselves
  and the next action uses the new language. No change.
- **Q-3** Sign-out keeps drafts (they are per user, local only, dropped after 30 days, and
  "Delete unsent texts" is in Settings). A site policy "clear drafts on sign-out" is a
  follow-up for shared workstations, to be asked of the pilot.
  *Follow-up (2026-12-17):* the site option `clear_drafts_on_sign_out` (default off) exists
  now; see ADR-0052 §5.
- **Q-4** German strings stay drafts until the native review (founder item);
  `DESIGN_SYSTEM.md` glossary updated to "Unbekannt" / "Änderungsnachweis".

## UNVERIFIED

- Exact wording of Nielsen's heuristics and WCAG 2.2 success-criterion titles (not
  re-read in this session; URLs above, access attempted: none on 2026-12-16).
- Screen-reader behaviour of the `aria-live` toasts and of the confirmation dialog with
  NVDA, JAWS and VoiceOver: only Chromium + axe were run.
- `?`, `/`, `[` and `]` on German and other non-US keyboard layouts: tested with
  synthetic key events in Chromium only; `j`/`k` are offered as layout-independent keys.
- Behaviour of `display: contents` on the menu container in older browsers (accessibility
  tree): Chromium checked only.
