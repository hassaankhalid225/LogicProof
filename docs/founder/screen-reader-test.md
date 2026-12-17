# Screen-reader test: scripted protocol for the web app

**What it is for:** the scripted WCAG 2.2 AA pass (axe, keyboard walks, ARIA snapshots) found
0 remaining failures, but it never used a screen reader
(`docs/user-guide/ACCESSIBILITY_REVIEW.md`, "What still needs a human"). This protocol is
that human pass. It closes **ADR-0027 condition 1** and the accessibility part of
**ADR-0030 condition 5** when the pass rules in §6 hold.

**Who:** someone who uses a screen reader every day, or an accessibility tester who knows
NVDA and VoiceOver well. No LogicProof knowledge needed; §2 explains the product in four
lines. A pilot customer's engineer is *not* needed.

**Time (ESTIMATE):** 30 min setup, then 3–4 h per screen reader and browser pair for the
English run, plus about 1 h for the German spot check (§5.10). Two pairs are required, a
third is welcome:

| Pair | Required | Platform |
|---|---|---|
| NVDA + Firefox | yes | Windows 10/11 |
| VoiceOver + Safari | yes | macOS |
| NVDA + Chrome | if time allows | Windows |

(JAWS + Chrome is listed in `ACCESSIBILITY_REVIEW.md`; it needs a licence, so it is optional
here and can be added as a fourth column.)

## 1. Setup (lead engineer prepares; 30 min)

1. **A test server**, not the public demo. The lead starts `lp-server` from the build that
   will go to the pilot, with SYNTHETIC data only (the press fixture,
   `crates/lp-safety/tests/projects/press/`), and gives the tester the URL plus:
   - an **author** account and an **approver** account (usernames and passwords by a second
     channel);
   - analysis **A** in review, with open blocking findings (no dispositions yet);
   - analysis **B** approved (signed change record available);
   - a project page with at least 30 analyses or members (table with sorting and paging);
   - `two_admin_rule` **on**, with one pending administrator request (so the pending list
     and the duplicate "Confirm administrator" buttons can be heard);
   - a traceability graph page for one safety function.
   The VM from the [VM install session](vm-install-session.md) can host this server.
   The static demo (https://logicproof-demo.vercel.app) is a fallback for read-only pages
   only: it simulates writes and cannot show a wrong-password error.
2. **Screen readers** in their default settings, current release. Record the versions.
   - NVDA: turn on **Speech Viewer** (NVDA menu → Tools → Speech Viewer) so you can copy
     what was spoken. Source: NVDA 2026.3.2 User Guide,
     https://download.nvaccess.org/documentation/userGuide.html (read 2026-12-17).
   - VoiceOver: turn on with **Command-F5**; show the **caption panel**, which "shows what
     VoiceOver is speaking" (VO-Fn-Command-F10, or VoiceOver Utility → Visuals → Panels and
     Menus → "Show caption panel"). Sources: Apple, "VoiceOver User Guide for Mac"
     (macOS 27), https://support.apple.com/guide/voiceover/turn-voiceover-on-or-off-vo2682/mac
     and https://support.apple.com/guide/voiceover/use-the-braille-and-caption-panel-unac078/mac
     (read 2026-12-17).
3. **Browser** at 100 % zoom, default settings, no extensions except the screen reader's.
4. **LogicProof settings:** leave the defaults (single-key shortcuts **on**). Step J8 turns
   them off and on again.
5. **Letter shortcuts and NVDA:** in NVDA browse mode many single letters are NVDA's own
   quick keys (the User Guide lists, among others, `h`, `k`, `d`, `f`, `t`, `l`, `b`, `e`,
   `r`), so NVDA, not LogicProof, receives them. Test LogicProof's letter shortcuts (`j`,
   `k`, `[`, `]`, `r`, `x`, `/`, `?`, `g` then a letter) in **focus mode** (`NVDA+Space`)
   and write down what happens in browse mode. That is information, not a failure: every
   action also has a normal control.

**Keys used below** (verified on the pages cited above, 2026-12-17):

| Action | NVDA (browse mode) | VoiceOver (VO = Control-Option, or Caps Lock) |
|---|---|---|
| Next heading / landmark / form field | `H` / `D` / `F` | VO-Command-H / rotor "Landmarks" / VO-Command-J |
| Next button / edit field / radio button | `B` / `E` / `R` | rotor "Form controls" |
| Next table / list | `T` / `L` | VO-Command-T / rotor "Tables" |
| Elements list / rotor | `NVDA+F7` | `VO-U` (rotor menus) |
| Table cells | `Ctrl+Alt+Arrow` | VO-Arrow inside the table |
| Toggle browse / focus mode | `NVDA+Space` | (not needed) |
| Stop speech | `Ctrl` | `Control` |

The VoiceOver single-key equivalents marked "VO-Command-…" are from general VoiceOver use and
are **UNVERIFIED** against Apple's command list (only the rotor keys VO-U and
VO-Command-Left/Right Arrow were read); use the rotor if they differ.

## 2. The product in four lines (for the tester)

LogicProof shows which safety functions of a machine a PLC code change may affect. An
**author** runs an analysis and records a **disposition** for every finding. A second person,
the **approver**, approves it with a reason and their password; the server then signs a
change record. Words like "Affected", "Unknown", "Not affected" are verdicts with a glyph,
a text and a colour.

## 3. How to record results

For each step write in the results table (§7): **P** (pass), **F** (fail), **I** (issue: it
works but is hard, slow or confusing), or **n/a**, plus what was spoken when it differs from
"Expected". Copy the Speech Viewer or caption text when in doubt. Expected wording below is
the English UI text (`locales/en/*.ftl`); the order and extra words ("button", "clickable",
"edit text") differ between screen readers and are fine.

A step **fails** when: information that a sighted user sees is not announced or is wrong;
focus is lost (jumps to the top or to nothing); you cannot complete the step with the
keyboard and screen reader alone; or a state (pressed, selected, invalid, expanded) is not
announced.

## 4. Must-pass steps

Steps marked **M** must pass on both required pairs (§6). Steps marked **S** should pass;
a failure there goes on the defect list but does not block the pilot on its own.

## 5. Journeys

### J1 Sign in (M)

| # | Do | Expected |
|---|---|---|
| 1.1 | Open the server URL | Page title "Sign in · LogicProof"; first Tab stop is the skip link "Skip to main content"; heading level 1 "Sign in" |
| 1.2 | Press Sign in with both fields empty | An error is announced at once ("Enter your username and password." or "Fill in the required fields: …"); the empty fields are announced as invalid when focused |
| 1.3 | Wrong password, Sign in | "Username or password is not correct." announced without moving focus away from the form |
| 1.4 | Correct author credentials | Focus lands on the main content; the new page title ("Dashboard · LogicProof") or the main heading is announced; no announcement of the old login form |

### J2 Dashboard (M)

| # | Do | Expected |
|---|---|---|
| 2.1 | Headings list (`NVDA+F7` / rotor) | One level-1 heading "Dashboard"; section headings such as "Waiting for your decision", "Recently flagged safety functions", "Your projects" below it, no skipped levels |
| 2.2 | Landmarks | banner, navigation "Main", main, contentinfo; no content outside them |
| 2.3 | Read the "Analyses by status" tiles | Each number is read with its label (a description list); the number is not read without context |
| 2.4 | Move to a flagged safety function | The verdict is spoken as text ("Affected" / "Unknown"), not only a symbol |
| 2.5 | Current page in the navigation | "Dashboard" link announced as current page |

### J3 Analysis review with dispositions (author; analysis A) (M)

| # | Do | Expected |
|---|---|---|
| 3.1 | Open analysis A | Title "… · Change analysis · LogicProof"; level-1 heading with the analysis id |
| 3.2 | Jump to "Findings and dispositions" (`H`) | Heading announced; progress "0 of N findings dispositioned" readable |
| 3.3 | Press `j` (next finding), `k` (previous) outside a text field (NVDA: focus mode, setup item 5) | Focus moves to the next/previous finding and its heading or name is announced |
| 3.4 | On a finding: read the safety-function card and evidence path | The evidence path is a named group (one per safety function), not a landmark; each step is readable in order |
| 3.5 | Disposition radio group | Group name "Disposition for <subject>"; three options "Change confirmed" / "Not relevant" / "Product defect" (rule findings: "Accepted deviation"), each with its help text; arrow keys move between options and the selection is announced |
| 3.6 | Choose "Not relevant", leave Justification empty, "Record disposition" | An error is announced; the Justification field is announced as invalid with its message; focus goes to the error or the field |
| 3.7 | Type a full sentence, "Record disposition" | Polite message "Disposition recorded for <subject>." without focus moving to it |
| 3.8 | If candidate explanations are shown: "Copy into the justification" | Button name includes the candidate number and subject; after pressing, the justification contains the text and this is perceivable |
| 3.9 | Reload the page while a justification is half typed | "Restored the text you had not sent yet …" is announced or easy to find next to the field; "Discard the restored text" works and the toast "Restored text discarded." offers "Undo" |
| 3.10 | Notifications disclosure (bell or "Notifications") | Expanded/collapsed state announced; list readable |
| 3.11 | When every finding has a disposition: "Send to review" | Confirmation or status "Sent to review." announced |

### J4 Approval with password (approver; analysis A after J3) (M)

| # | Do | Expected |
|---|---|---|
| 4.1 | Sign out (J1 focus rule: focus on main), sign in as approver, open A | Review panel "Review" reachable by heading |
| 4.2 | Read "Approve <id>" section | Record hash text, "Reason" with help "At least N characters.", the statement checkbox with its full text, "Your password" with its help |
| 4.3 | Leave everything empty, "Approve impact analysis" | Error summary "The action was not carried out" takes focus and is read; each error is a link; activating a link moves focus to that field |
| 4.4 | Fill reason and statement, wrong password, approve, confirm | Error announced; **reason and statement still filled**, only the password cleared |
| 4.5 | Correct password, "Approve impact analysis" | A modal dialog "Approve <id>?" opens; focus starts on **Cancel**; the body text is readable; Tab stays inside the dialog |
| 4.6 | Escape | Dialog closes, focus returns to the button that opened it, nothing approved |
| 4.7 | Approve again, "Approve and sign" | Focus moves to the confirmation; "Approved. The signed change record was created." (or similar) announced once |
| 4.8 | "Signed change record" section | Download links named ("Download change record", "Download approval statement", "Download public key") |

### J5 Trace view, table alternative (S, but 5.3 is M)

| # | Do | Expected |
|---|---|---|
| 5.1 | Open the traceability graph of one safety function | Heading "Traceability graph: <SF> <name>"; the graph has a text name with counts |
| 5.2 | "View" group: "Graph" / "Table" buttons | Pressed state announced |
| 5.3 | Choose "Table" (or press `x`) | Two tables "Elements of <SF>" and "Connections of <SF>" with captions and column headers; `Ctrl+Alt+Arrow` (NVDA) reads header + cell |
| 5.4 | In graph view, move between nodes with the keyboard | Each node's name and verdict announced; details panel updates are announced politely |

### J6 Data table: sort, filter, page (S)

| # | Do | Expected |
|---|---|---|
| 6.1 | On the project page press `/` | Focus in the filter/search field, its label announced |
| 6.2 | Type a filter | Result count or "no results" perceivable without moving focus |
| 6.3 | Sort a column | Sort state ("ascending"/"descending") announced on the header |
| 6.4 | Next page | New page content reachable; position known |

### J7 Settings (M)

| # | Do | Expected |
|---|---|---|
| 7.1 | Open Settings (`g` then `s`, or the menu) | Title "Settings · LogicProof"; groups "Language", "Appearance", "Work", "Keyboard", "This device" as headings or named groups |
| 7.2 | Change "Colour scheme", "Table and list spacing", "Times" | Each control has its label; the new value is announced |
| 7.3 | "Reset settings to defaults" | Toast "Settings reset to defaults." announced (politely) with an "Undo" button that can be reached and used |
| 7.4 | "Delete unsent texts" | A confirmation or the toast with the count is announced; "Undo" works |
| 7.5 | Change "Language of the interface" to Deutsch and back | The page switches; the screen reader switches voice/pronunciation (page `lang="de"`) |

### J8 Keyboard shortcuts dialog (M)

| # | Do | Expected |
|---|---|---|
| 8.1 | Press `?` outside a text field | Modal dialog "Keyboard shortcuts" opens and is announced; focus inside |
| 8.2 | Read the list | Each key with its action ("Show this list of shortcuts", "Next finding", …) and "Shortcuts never send, approve or delete anything …" |
| 8.3 | Escape | Dialog closes; focus returns to where it was |
| 8.4 | Settings → Keyboard → turn "Single-key shortcuts on" off, then press `?` and `j` on a page | Nothing happens; Tab/Enter/Escape still work; turn it back on |
| 8.5 | With NVDA in browse mode press `?` | Note whether NVDA or the page gets the key (record, do not fail) |

### J9 Confirm dialogs (other) and administrator actions (M)

| # | Do | Expected |
|---|---|---|
| 9.1 | As approver on another analysis: "Reject" | Dialog "Reject <id>?"; focus on Cancel; consequence text read; Escape cancels |
| 9.2 | "Send back for more analysis" | Dialog "Send <id> back to the author?", same behaviour |
| 9.3 | Admin: Users page, "Disable" on a test account | Dialog "Disable the account <name>?"; button names include the account ("Disable: <name>") |
| 9.4 | Pending administrator request (two-admin rule) | The pending list is a section with a heading; both "Confirm administrator: <name>" buttons are understandable as the same action (record if confusing) |

### J10 Toasts, idle warning, German spot check (M for 10.1–10.2)

| # | Do | Expected |
|---|---|---|
| 10.1 | Any success toast (J3.7, J7.3) | Announced once, politely, without taking focus; "Dismiss: <text>" button reachable in the "Messages" region |
| 10.2 | Leave the session idle for about 28 minutes (server idle limit 30 min) | `role=alert` warning "Your session ends in about N minutes …" announced; "Stay signed in" works |
| 10.3 | Error toast (e.g. stop the server and save a setting, or ask the lead for a way) | Announced assertively and stays until dismissed |
| 10.4 | German: repeat J1, J3.5–3.7 and J4.5–4.7 with the interface in Deutsch | German voice for German text; English engine text (verdict reasons, evidence paths) read with English pronunciation (`lang="en"`); note any German label that sounds wrong to the German reviewer list |

If the build includes a command palette or shortcut remapping (wave 3, ADR-0052), add a row
for each in J8 and test them the same way.

## 6. Pass rules

The test **passes** when, on **both** required pairs (NVDA + Firefox, VoiceOver + Safari):

1. every **M** step is P or I (no F);
2. no step leaves focus lost or trapped;
3. J4 can be completed end to end without sighted help;
4. every I and every F in an S step is on the defect list with what was spoken.

It **fails** if any M step is F on a required pair. The lead fixes, re-runs the scripted
checks (`just e2e`), and the tester repeats only the failed steps.

WCAG 2.2 criteria these steps exercise (titles as in the W3C Recommendation of
12 December 2024, https://www.w3.org/TR/WCAG22/, read 2026-12-17): 1.3.1 Info and
Relationships; 1.3.2 Meaningful Sequence; 2.1.1 Keyboard; 2.1.2 No Keyboard Trap; 2.1.4
Character Key Shortcuts; 2.2.1 Timing Adjustable; 2.4.2 Page Titled; 2.4.3 Focus Order; 2.4.6
Headings and Labels; 2.4.11 Focus Not Obscured (Minimum); 3.1.1 Language of Page; 3.1.2
Language of Parts; 3.2.2 On Input; 3.3.1 Error Identification; 3.3.2 Labels or Instructions;
3.3.3 Error Suggestion; 3.3.4 Error Prevention (Legal, Financial, Data); 3.3.7 Redundant
Entry; 3.3.8 Accessible Authentication (Minimum); 4.1.2 Name, Role, Value; 4.1.3 Status
Messages. This test is evidence for those criteria with these tools; it is not a conformance
claim.

## 7. Results table (copy per pair)

Pair: ______________________ Screen reader version: ________ Browser version: ________
OS version: ________ LogicProof build (footer or `logicproof --version`): ________ Date: ______

| Step | M/S | Result (P/F/I/n/a) | What was spoken (if different) | Notes |
|---|---|---|---|---|
| 1.1 | M | | | |
| 1.2 | M | | | |
| 1.3 | M | | | |
| 1.4 | M | | | |
| 2.1–2.5 | M | | | |
| 3.1–3.11 | M | | | |
| 4.1–4.8 | M | | | |
| 5.1, 5.2, 5.4 | S | | | |
| 5.3 | M | | | |
| 6.1–6.4 | S | | | |
| 7.1–7.5 | M | | | |
| 8.1–8.4 | M | | | |
| 8.5 | S | | | |
| 9.1–9.4 | M | | | |
| 10.1–10.2 | M | | | |
| 10.3–10.4 | S | | | |

Use one line per step number if a group has mixed results.

## 8. What to send back

- The filled results table per pair (Markdown, spreadsheet or a photo of paper is fine).
- Speech Viewer / caption text for every F and I.
- A short list of the three things that were hardest, in your own words.
- Anything the German spot check found about German labels (goes to the
  [German review](german-review/README.md)).

The lead files defects, fixes them, and records the pass in
`docs/user-guide/ACCESSIBILITY_REVIEW.md`, ADR-0027 and STATUS.
