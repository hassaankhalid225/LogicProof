# Accessibility review of the web app (WCAG 2.2 AA), scripted pass

Status: scripted and code-review pass done on 2026-12-16 (ADR-0027 condition 1, ADR-0030).
**A human pass with real screen readers is still needed. This scripted pass does not replace
it** (see [What still needs a human](#what-still-needs-a-human)).

Scope: `apps/web` as served by `lp-server`. That means every page and state a pilot user
reaches: sign-in, dashboard, projects, project (analysis list and members), the analysis
review page (with long evidence paths and the vendor reconciliation), the approval form with
re-authentication, the users page, password change, the error pages, the session idle
warning. Each is checked in English and German, in the light and dark themes, at 320 px wide,
at 200 % and 400 % zoom, with 200 % text, with text spacing, in forced colours (Windows high
contrast) and with reduced motion.

Not in scope: the downloaded JSON files (change record, approval statement), the
`logicproof` CLI, and the operator guide.

## Method

1. **Automated rules.** axe-core 4.14.1 (`@axe-core/playwright`) with the tags `wcag2a`,
   `wcag2aa`, `wcag21a`, `wcag21aa` and `wcag22aa`. It runs on every page and state above,
   including at 200 % and 400 % zoom.
2. **Scripted checks.** `tests/e2e/wcag22.spec.ts` runs with Playwright 1.63.0 in Chrome for
   Testing 158 against a real `lp-server`. It creates its own accounts, a project, two
   analyses (one with a typed vendor-compare list, one without) and a long evidence path.
   Per page it checks:
   - **Keyboard walk:** Tab from the top of the document through every stop. For each
     stop it checks:
     - a visible focus indicator. Normally that is an outline or a ring. In forced colours
       it must be an outline, because box shadows are removed there.
     - the focused element is in the viewport and not covered by another element;
     - the stops reach every tabbable element (no trap);
     - the first stop is the skip link.

     The walk runs at 1440 px, at 640 px (200 %) and at 320 px (400 %), and in forced
     colours.
   - **Accessibility tree:** an ARIA snapshot of the page. Every button, link, textbox,
     checkbox, combobox and radio must have a name. The snapshots are saved as evidence.
   - **Structure:** one `h1` and one `h2` per page, no skipped heading levels, `main`,
     `banner` and `contentinfo` landmarks, no content outside a landmark, a page title, and
     `lang` on `html`.
   - **Target size (2.5.8):** every target is at least 24 × 24 px, or a 24 px circle
     around it does not touch another target. Inline links in text are exempt.
   - **Reflow, zoom and spacing:** no horizontal scrolling of the document and no clipped
     content. This is checked at 320 px, with 200 % text, and with the W3C text-spacing
     values at 1440 px and 320 px.
   - **Forced colours and reduced motion:** pressed toggles look different from unpressed
     ones in forced colours. With reduced motion there are no transitions and no smooth
     scrolling.
   - **Sign-in, approval, users and password forms:**
     - paste into password fields is not cancelled;
     - autocomplete tokens are set;
     - a missing field is named and marked `aria-invalid`;
     - the error summary takes focus and links to its fields;
     - a wrong password keeps the typed reason;
     - focus lands on the confirmation after a decision, on `main` after sign-in and
       sign-out, and on the reconciliation when its banner button is used.
   - **German:** `lang="de"` on the page, and engine text marked `lang="en"`.
3. **Contrast.** Each colour token pair in both themes is computed with the WCAG relative
   luminance formula. The script is in the evidence folder; the results are under
   [Contrast](#contrast-of-the-design-tokens).
4. **Code review.** Every page component in `apps/web/src` was read against the success
   criteria that cannot be scripted: live regions, timing, consistent help, redundant entry,
   status messages and the meaning of states.

To measure the state before the fixes, the same spec ran once on the unchanged web app with
`LP_E2E_A11Y_REPORT_ONLY=1`. To reproduce:

```
LP_E2E_CHROMIUM=/usr/bin/google-chrome LP_E2E_A11Y_OUT=<folder> \
  pnpm --filter @logicproof/e2e exec playwright test wcag22.spec.ts
```

This writes `report.json` (findings, page structure, tab orders), `aria/*.yaml`
(accessibility-tree snapshots) and screenshots. `just e2e` runs the spec as a regression
test, without the evidence folder.

## Results in short

| | Before | After |
|---|---|---|
| axe violations (all pages, both themes, 1440/640/320 px) | 2 (`scrollable-region-focusable` at 400 %) | 0 |
| Scripted findings in total | 138 | 0 |
| Focus not visible in forced colours | 125 focus stops on the 8 pages measured in that run | 0 |
| Focus lost to `body` (sign-in, sign-out, approval decision) | 3 | 0 |
| Fields with errors not named or not marked | 3 forms (sign-in, users, approval); the password and new-analysis forms were found by code review | 0 |
| Target size, reflow, text spacing, unnamed controls, obscured focus | 0 | 0 |

## Checklist per success criterion (WCAG 2.2, levels A and AA)

Pass = no failure found by the method named. n.a. = the page has no content of that kind.
WCAG 2.2 removes 4.1.1 Parsing, so it is not listed.

| SC | Title | Before | After | Evidence and notes |
|---|---|---|---|---|
| 1.1.1 | Non-text content | Pass | Pass | No images. Status glyphs (`✓ ≠ = ? – !`) are `aria-hidden` next to text. axe `image-alt` and `svg-img-alt` find nothing. |
| 1.2.1–1.2.5 | Time-based media | n.a. | n.a. | No audio or video. |
| 1.3.1 | Info and relationships | Pass, with a defect | Pass | Headings and landmarks are scripted (`structure`). Tables have captions and header scopes. The evidence path was a `nav` landmark although it is not navigation. It is now `role="group"` with a name, so screen readers no longer list one landmark per safety function. Each reconciliation status group is a region named by its heading. |
| 1.3.2 | Meaningful sequence | Pass | Pass | The DOM order is the visual order. Tab orders are recorded in `report.json`. |
| 1.3.3 | Sensory characteristics | Pass | Pass | Instructions do not depend on shape or position (code review of `locales/*/web.ftl`). |
| 1.3.4 | Orientation | Pass | Pass | No orientation lock. Reflow is checked at 320 × 256. |
| 1.3.5 | Identify input purpose | Pass | Pass | `username`, `current-password` and `new-password` on sign-in, password change and re-authentication. The admin forms ask about another person, so 1.3.5 does not apply (`autocomplete="off"` / `new-password`). |
| 1.4.1 | Use of colour | **Fail** (forced colours) | Pass | Verdicts, statuses and reconciliation statuses use a glyph plus text plus colour. In forced colours the pressed language and theme buttons looked the same as the unpressed ones. Fixed: system colours `Highlight` / `HighlightText`. |
| 1.4.2 | Audio control | n.a. | n.a. | |
| 1.4.3 | Contrast (minimum) | Pass | Pass | Every text token is at least 4.5:1 on every background token in both themes; see [Contrast](#contrast-of-the-design-tokens). axe `color-contrast` passes on every page and theme. |
| 1.4.4 | Resize text | Pass | Pass | 200 % text-only zoom: no clipping, no horizontal scrolling (`text 200%` on every page). |
| 1.4.5 | Images of text | n.a. | n.a. | |
| 1.4.10 | Reflow | Pass, with a defect | Pass | 320 px: no horizontal scrolling of the document. Data tables may scroll inside their wrapper, which the 1.4.10 exception for data tables allows. At 400 % those wrappers could not be reached by keyboard; that defect is listed under 2.1.1. |
| 1.4.11 | Non-text contrast | Pass, with a defect | Pass | The focus ring is 5.83:1 or more. The control border `border-strong` was 3.10:1 on white, but 2.89:1 on the page background and 2.79:1 on the warning banner, where buttons also appear. Changed from `#8A93A1` to `#7D8695`, which is at least 3.02:1 on every background token (`docs/product/DESIGN_SYSTEM.md` §5 updated). |
| 1.4.12 | Text spacing | Pass | Pass | W3C test values at 1440 px and 320 px: no clipped content, no overlap that would cause clipping. The CSP (`style-src 'self'`) blocks text-spacing *bookmarklets*. User style sheets and extensions still work; see the residuals. |
| 1.4.13 | Content on hover or focus | Pass | Pass | No custom tooltips or popovers. The `title` on shortened hashes is a browser tooltip, which is out of scope for 1.4.13, and the full hash is also in visually hidden text. |
| 2.1.1 | Keyboard | **Fail** | Pass | At 400 % the scrolling table wrappers on the project page (analysis list) and the members page were not focusable (axe `scrollable-region-focusable`). Fixed with `TableWrap`: while a table scrolls, its wrapper is a named, focusable region with an inset focus ring. The keyboard approval journey is scripted end to end. |
| 2.1.2 | No keyboard trap | Pass | Pass | Every walk goes round to the document. |
| 2.1.4 | Character key shortcuts | n.a. | n.a. | No single-key shortcuts. The idle renewal listens to any key press but does nothing visible. |
| 2.2.1 | Timing adjustable | **Fail** (review) | Pass, with residual | The server ends a session after 30 min without a request. There was no warning, and a long reason being typed could be lost. Fixed: typing or clicking renews the session once half the idle time has passed. Two minutes before the end a `role=alert` warning offers "Stay signed in". After an expiry, the sign-in page says so. Residual: the absolute limit of 12 h cannot be extended. That is a security decision (ADR-0011); the warning does not cover it. |
| 2.2.2 | Pause, stop, hide | Pass | Pass | No moving content. The job state updates (queued, running) are status messages that change at most twice and stop when the job ends. |
| 2.3.1 | Three flashes | Pass | Pass | Nothing flashes. |
| 2.4.1 | Bypass blocks | Pass | Pass | The first Tab stop is the skip link on every page (scripted). |
| 2.4.2 | Page titled | Pass | Pass | One title per page, e.g. "CA-0001 · Change analysis · LogicProof" (`structure`). |
| 2.4.3 | Focus order | **Fail** | Pass | After sign-in, after sign-out and after an approval decision, focus fell to `body` (the form was gone). Fixed: focus moves to `main` after sign-in and sign-out, and to the confirmation after a decision. A server error moves focus to the error summary, after the busy state ends. The reconciliation banner button moves focus to the reconciliation heading. |
| 2.4.4 | Link purpose (in context) | Pass | Pass | Downloads and per-row actions carry the object in the name, e.g. "Disable: rita" or "Confirm administrator: rita". |
| 2.4.5 | Multiple ways | Pass | Pass | Main navigation, breadcrumbs, and links from the dashboard. |
| 2.4.6 | Headings and labels | Pass | Pass | Headings by page and section; every form control has a visible label. |
| 2.4.7 | Focus visible | **Fail** (forced colours) | Pass | The focus ring was a `box-shadow` with `outline: none`. Forced colours remove box shadows, which left every focus stop without an indicator (125 stops on the 8 pages measured before the fix). Fixed: a transparent 2 px outline that forced colours paint, plus a `Highlight` outline in `forced-colors: active`. |
| 2.4.11 | Focus not obscured (minimum) | Pass | Pass | No focused element is covered (scripted at 1440, 640 and 320 px). The new sticky idle warning reserves scroll padding while it shows. |
| 2.5.1 | Pointer gestures | n.a. | n.a. | No path or multipoint gestures. |
| 2.5.2 | Pointer cancellation | Pass | Pass | Native buttons and links only; they act on the up event. |
| 2.5.3 | Label in name | Pass | Pass | Names start with the visible label, e.g. visible "Disable", name "Disable: rita". |
| 2.5.4 | Motion actuation | n.a. | n.a. | |
| 2.5.7 | Dragging movements | n.a. | n.a. | No dragging. |
| 2.5.8 | Target size (minimum) | Pass | Pass | Scripted on every page. Controls are at least 24 px high (`--lp-target-min`); inline links are exempt. |
| 3.1.1 | Language of page | Pass | Pass | `html lang` follows the chosen language (`en` or `de`, scripted). |
| 3.1.2 | Language of parts | Pass | Pass | On German pages the engine texts (verdict reasons, evidence paths, reconciliation texts) carry `lang="en"` (scripted). The language buttons carry their own `lang`. |
| 3.2.1 | On focus | Pass | Pass | No change of context on focus. |
| 3.2.2 | On input | Pass | Pass | Choosing a person on the members page sets the role boxes; nothing submits or navigates on input. |
| 3.2.3 | Consistent navigation | Pass | Pass | The same header, navigation and footer on every page (tab orders in `report.json`). |
| 3.2.4 | Consistent identification | Pass | Pass | The same labels for the same functions (e.g. "Download change record"). |
| 3.2.6 | Consistent help | n.a. | n.a. | The app has no help mechanism (contact, chat or help link), so 3.2.6 does not apply. If a help link is added, put it in the header or footer on every page. |
| 3.3.1 | Error identification | **Fail** | Pass | Sign-in did not mark the empty field. The users page said only "Fill in all required fields". The approval and password fields were not marked. Fixed: the missing fields are named in the message ("Fill in: Username, Display name") and marked `aria-invalid` with `aria-errormessage`, with a 2 px danger border (dashed in forced colours). |
| 3.3.2 | Labels or instructions | Pass | Pass | Visible labels, help texts (`aria-describedby`), and a required-field note. |
| 3.3.3 | Error suggestion | Pass, with a defect | Pass | The messages say what to do. The approval error summary did not link to the fields; each error is now a link that moves focus to its field. |
| 3.3.4 | Error prevention (legal, financial, data) | Pass | Pass | Approval is a commitment. It needs a reason, a confirmed statement and re-authentication, and the server refuses it if the inputs changed (409 `inputs.changed`). Disabling an account can be undone. |
| 3.3.7 | Redundant entry | Pass | Pass | A failed approval keeps the reason and the statement and clears only the password, as the security exception allows (scripted: a wrong password keeps the reason). The approval form carries the signed-in username, so it need not be typed again. |
| 3.3.8 | Accessible authentication (minimum) | Pass, with a gap | Pass | No cognitive test. Paste is allowed in every password field (scripted), and the fields use `autocomplete`. The re-authentication form had no username field, so password managers could not match the password. A hidden, read-only `username` field now carries it. |
| 4.1.2 | Name, role, value | Pass, with a defect | Pass | No unnamed controls (ARIA snapshots). Toggles use `aria-pressed`; navigation uses `aria-current`. The success confirmation was rendered only after the decision, so some screen readers would not announce it (code review, UNVERIFIED with a real screen reader). The `role=status` container is now in the DOM from the start. |
| 4.1.3 | Status messages | Pass | Pass | Saves, job states and confirmations go in polite live regions that exist from the start. Errors and the idle warning use `role=alert`. |

## Fixes made

- `apps/web/src/styles/base.css`:
  - forced-colours focus outline;
  - pressed toggles in system colours;
  - underline for `aria-current`;
  - a double border for the current workflow step;
  - a dashed border on invalid inputs;
  - an inset focus ring on scrolling table regions;
  - scroll padding while the idle warning shows.
- `apps/web/src/styles/tokens.css`, `docs/product/DESIGN_SYSTEM.md` §5: `border-strong`
  (light) changed from `#8A93A1` to `#7D8695`.
- `apps/web/src/components/TableWrap.tsx` (new): a table wrapper that becomes a named,
  focusable region only while it scrolls. It is used for every data table.
- `apps/web/src/components/EvidencePath.tsx`: the `nav` landmark became a named group.
- `apps/web/src/components/ReviewPanel.tsx`:
  - the error summary takes focus after the render, and links to its fields;
  - `aria-invalid` on reason, statement, password and the send-back reason;
  - a persistent status region; focus on the confirmation after a decision;
  - a hidden `username` field for password managers.
- `apps/web/src/App.tsx`:
  - focus moves to `main` after sign-in and sign-out;
  - idle renewal on activity, and the `role=alert` warning with "Stay signed in";
  - the expiry notice on the sign-in page.
- `apps/web/src/pages/{LoginPage,AdminUsersPage,AccountPage,ProjectPage}.tsx`:
  - missing fields named (`error-fields-missing`);
  - `aria-invalid` and `aria-errormessage` on the fields.
- Regression tests:
  - `tests/e2e/wcag22.spec.ts`: keyboard approval, focus return, zoom, text spacing, forced
    colours, reduced motion and axe on every page;
  - `apps/web/src/pages/prepilot.test.tsx`: error summary links, idle warning,
    reconciliation;
  - `tests/e2e/journey.spec.ts`: the evidence path is now a group.

## Contrast of the design tokens

Computed with the WCAG 2.x relative-luminance formula from `apps/web/src/styles/tokens.css`.
"Min" is the lowest ratio over the neutral backgrounds `canvas`, `surface`, `subtle`, `muted`
and `overlay`.

| Pair | Light | Dark | Needed |
|---|---|---|---|
| `text` on neutral backgrounds (min) | 14.48 | 11.82 | 4.5 |
| `text-muted` (min) | 6.69 | 7.13 | 4.5 |
| `text-subtle` (min) | 4.63 | 5.20 | 4.5 |
| `accent` (links) (min) | 5.38 | 5.60 | 4.5 |
| `accent-fg` on `accent` (primary button) | 6.54 | 7.43 | 4.5 |
| Status, verdict and diff `*-fg` on their own `*-bg`, on `surface` and on `subtle` (lowest of all) | 5.42 (`changed`) | 7.09 (`danger`) | 4.5 |
| `focus` ring (min) | 5.38 | 5.60 | 3 |
| `border-strong`, control boundaries (min, after the fix) | 3.02 (was 2.55) | 3.06 | 3 |
| `affected-solid` card edge on `surface` | 3.83 | 6.53 | 3 (decorative; the verdict is also text) |
| `unknown-solid` card edge on `surface` | 7.48 | 8.60 | 3 (as above) |

The tokens `notaff-solid`, `added-solid` (light) and `removed-solid` (dark) are below 3:1 on
`muted`. No style uses them today. Check them before they are used for a non-text
indicator.

## WEB-09 and ADR-0032 additions, checked the same way

The reconciliation section on the analysis page (WEB-09) has:
- a heading;
- one named region per status, each with a glyph, text and colour;
- a binding region;
- engine text marked `lang="en"`.

At the top of the page a warning banner names the number of blocking differences. Its button
moves focus to the section. The administrator-chain line on the approval card is plain text
inside the existing `dl`.

The scripted checks cover all of this (the WEB-09 test and the approval test in
`tests/e2e/wcag22.spec.ts`). The e2e server runs without the two-admin rule, so the
pending-administrator list on the users page was not covered by the e2e run. Vitest covers
it (`apps/web/src/pages/prepilot.test.tsx`), and its markup was reviewed: a section with a
heading, a list, and confirm buttons whose names include the account. Run the screen-reader
pass on a server with the two-admin rule on, so that this list is covered.

## ADR-0049 additions (2026-12-16), checked the same way

Settings page, Help page, keyboard shortcuts dialog, confirmation dialogs, toasts, drafts,
data tables and the narrow-screen menu (ADR-0049, WEB-16):

- Confirmation dialogs are modal `dialog` elements with a heading, focus on Cancel, Escape
  cancels and focus returns to the opener (axe run on the open approval and disable
  dialogs in `journey.spec.ts` and `wcag22.spec.ts`).
- Toasts use `aria-live` regions inside a labelled `aside`; they never take focus; error
  toasts stay until dismissed (2.2.1, 4.1.3).
- Single-key shortcuts can be turned off in Settings (2.1.4) and never act in text fields.
- The menu button has `aria-expanded` and `aria-controls`; at 390 px the content starts
  below a single bar (1.4.10).
- Tables keep `caption`, `th scope` and `aria-sort`; below 40 rem rows show their column
  labels as text.
- `tests/e2e/ui.spec.ts` runs axe on the settings page, the shortcuts dialog, the analysis
  page in light and dark, and the 390 px menu; the existing reflow, 200 % text and
  text-spacing checks in `wcag22.spec.ts` pass with the new layout.

Still for a human: screen-reader announcement of toasts and dialogs (NVDA, JAWS,
VoiceOver), and `?`, `/`, `[`, `]` on non-US keyboard layouts.

## ADR-0052 additions (2026-12-17), checked the same way

Command palette, page shortcuts and remapping, rendered changes at 390 px, page-sticky
table headers, sign-in and trace structure, drafts policy (ADR-0052, WEB-17):

- **2.1.4 Character key shortcuts.** Every single-key shortcut can be turned off and
  remapped (Settings → Keyboard → Shortcut keys; conflicts are shown and not saved) and acts
  only when focus is not in a field or dialog. The palette key `Ctrl/⌘+K` is a modified key
  and stays on.
- **2.4.11 Focus not obscured (minimum).** Header rows of tables that fit the page stick to
  the top of the window; `scroll-padding-top` equals the measured header height. Scripted:
  Tab through the 22 key fields at 1440 × 600; every focused field lies below the header row
  and inside the viewport while the header is stuck.
- **1.4.10 Reflow / 1.4.1 Use of colour.** Rendered changes at 390 px: no horizontal
  scrolling of the page or of the element tables (one table per side, card layout); old and
  new are stacked, each with a heading in words, a − / + sign and a dashed or solid rule.
  The server drawing is fitted; at full size it scrolls in a focusable named region
  (two-dimensional content).
- **4.1.2 / 1.3.1.** The palette is a modal dialog with a combobox and a listbox
  (`aria-activedescendant`, grouped options with visible group labels, live result count);
  focus returns to the opener. Layout and view switches use `aria-pressed`.
- **3.3.1 / 3.3.3 Error identification and suggestion (sign-in).** The banner links to each
  invalid field; each field has its own message via `aria-errormessage`; focus moves to the
  first invalid field. "Show password" is a toggle button; the Caps Lock note is polite.
- **2.4.3 Focus order (trace).** "Back to the analysis" comes before the graph; the change
  path length is a button that moves focus to the "Change path" heading.
- `tests/e2e/ui-followups.spec.ts` runs axe on the palette (light and dark), the analysis after
  shortcuts, the key table with a conflict (light and dark), Settings with the sticky header,
  rendered changes at 1440 and 390 (light and dark), sign-in (empty, errors, 390), Help while
  signed out, the trace graph (light and dark) and table, and Settings with the drafts policy
  on.

Still for a human: screen-reader behaviour of the palette and of the sign-in field errors,
and the shortcuts on real German and other hardware layouts (only synthetic key events in
Chromium were used).

## What still needs a human

This pass used a browser automation tool and axe. It did not use a screen reader, real
Windows high contrast or real browser zoom. **It is not a substitute for a manual review with
assistive technology.** Before the pilot, a person should do the following:

1. **Screen readers.** Use NVDA with Firefox, JAWS with Chrome, and VoiceOver with Safari,
   in English and German. Check:
   - the analysis page:
     - the safety-function cards and their evidence paths (groups);
     - the reconciliation regions and the binding list (`dl`);
     - the warning banner and its focus move;
   - the approval form:
     - the error summary is announced when it takes focus;
     - the error links work;
     - the confirmation is announced after a decision;
   - the idle warning (`role=alert`) and "Stay signed in";
   - the users page:
     - "Confirm administrator" in the table and in the pending list (two buttons with the
       same name for the same action);
     - the live notice after a request;
   - the dashboard stat tiles (`dl`, number shown above the label);
   - the members role checkboxes after a person is chosen.

   Screen-reader behaviour stated in this document is UNVERIFIED until this step is done.
2. **Real Windows high contrast**, e.g. the "Night sky" and "Desert" themes, in Edge and
   Firefox. This pass only emulated `forced-colors: active` in Chromium.
3. **Real browser zoom** to 400 % and real text spacing in Firefox and Edge. This pass
   emulated them by viewport size and an injected style sheet.
4. **Speech input** (Dragon or Voice Control). Check that names match visible labels,
   e.g. "click Confirm administrator".
5. **The German strings** with a native safety engineer (UX-Q11). The new strings are
   marked in `locales/de/web.ftl`.

## Known residuals

- **12-hour absolute session limit (2.2.1).** It cannot be extended (security, ADR-0011).
  The idle warning does not cover it. A pilot user who is signed in all day signs in again
  after 12 h.
- **Text-spacing bookmarklets are blocked by the strict CSP (1.4.12).** Browser extensions
  and user style sheets work. Tell pilot users who rely on a bookmarklet to use an
  extension instead.
- **Language buttons named "EN" and "DE".** Each carries `lang`, so screen readers say the
  code in that language. The fieldset legend "Language" gives the context. A full name such
  as "English" would be clearer; this is left for the human review.
- **Duplicate confirm buttons.** Under the two-admin rule, a pending request offers
  "Confirm administrator: <user>" both in the users table and in the pending list. They are
  the same action. Check that this is not confusing (screen-reader step above).
- **Per-finding dispositions, comments and notifications (ADR-0034) were added after this
  pass.** The scripted checks now cover them (axe on the findings section, the disposition
  error state, the notifications panel and the withdrawn approval, in EN and DE; a
  keyboard-only disposition with Tab and the arrow keys in `tests/e2e/journey.spec.ts`; a
  radio group counts as one tab stop in the keyboard walk). The human screen-reader pass still
  needs to check them: how the radio group, its error text and "Copy into the justification"
  are announced, and the notifications disclosure.

## Evidence

- `tests/e2e/wcag22.spec.ts`: the scripted checks. They run in `just e2e`, need a local
  Chromium, and are not part of CI.
- Evidence folders of this pass: `report.json`, `aria/*.yaml` and screenshots from before
  and after the fixes. They are kept outside the repository by the person who ran the pass;
  rerun the command under [Method](#method) to produce them again.

Reference: Web Content Accessibility Guidelines (WCAG) 2.2, W3C Recommendation,
https://www.w3.org/TR/WCAG22/. The success-criterion list above is from that Recommendation.
It was not fetched again in this session (UNVERIFIED against later errata).
