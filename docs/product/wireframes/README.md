# LogicProof wireframes (J1–J7)

| | |
|---|---|
| **File** | `docs/product/wireframes/index.html` (single static file) |
| **Date** | 2026-12-15 |
| **Status** | Draft for GATE 2 and for pilot-user sessions |
| **Design system** | `docs/product/DESIGN_SYSTEM.md` (tokens, components, patterns, a11y, wording) |
| **Requirements** | `docs/product/02-PRD.md` (journeys §4, features §5, FRs §6, NFRs §7) |

## How to open
Open `index.html` in any current browser, directly from disk. No server and no build step.

- **No network requests.** All CSS, icons (inline SVG) and the script are in the file. A Content-Security-Policy meta tag (`default-src 'none'`) blocks every external fetch. Fonts are system fonts; the product plans to self-host Inter and JetBrains Mono (both SIL OFL 1.1), but only once counsel answers L-38, because OFL is not on the POLICIES_DRAFT §2.1 allow-list (DESIGN_SYSTEM.md §3 and §12; ADR-0020).
- **Example data only.** Machine "Demo Palletizer PX-200", safety functions SF-01 to SF-05, people "A./B./C. Example", all hashes, signatures, rule IDs (R-xxx, M-xx) and test IDs (VT-xx) are invented. A striped banner says "Wireframe — example data" on every screen.
- **Toggles (top bar):** EN/DE language, light/dark theme (starts from the OS setting), keyboard-shortcut help (`?`). The tiny inline script also does screen routing (`#overview`, `#connect`, …), the "reviewed" counter on the review screen, and the validation demo in the approval dialog. Without JavaScript all screens show one below the other, in English.
- **Keyboard:** `g` then `o/c/m/r/e/a/f` switches screens; `/` focuses search; `x` toggles the graph table on the review screen; `?` opens the shortcut map, where single-key shortcuts can be turned off (WCAG 2.1.4).

## The example story
Change record **CR-0042** "Setup-mode speed limit from HMI; longer muting time" on the PX-200 safety program, against accepted baseline **R-2026.3**:

| Change | Block | Effect shown |
|---|---|---|
| C1 | `FB_SetupMode` (standard SCL): constant `250` replaced by HMI parameter `"DB_HMI_Params".SetupSpeedMax` | SF-05 **affected** through the *unchanged* F-block `F_SafeSpeed` (other-task hop); rule R-004 "HMI-writable tag on a safety path" |
| C2 | `FC_MutingLamp` NW3 (standard LAD): OR terms reordered | Behaviour unchanged, in no slice: listed, no verdict |
| C3 | `F_Muting` NW2 (F_LAD): TON preset `T#4S → T#6S`, contact `Belt_Running` added | SF-03 **affected**; rule R-012 "timer preset change on a safety path" |
| C4 | `FB_ModeSelect` (standard SCL): new write to `Cycle_Enable` | SF-04 **unknown**: input of know-how-protected `FB_TwoHand_Lib` changed |
| — | — | SF-01 and SF-02 **not affected**, each with "no path from any change to …" |

Vendor-compare reconciliation shows two matches and one blocking difference ("F-runtime group 1: max. cycle time", which LogicProof cannot see; PRD limitation L8). Field reconciliation for serial **PX200-0007** shows an unexplained as-found divergence (a bypass contact in `F_Door_Interlock`).

## Screens

| # | Screen (anchor) | Journey | Persona | FRs / features | What the screen shows |
|---|---|---|---|---|---|
| 1 | Project overview / dashboard (`#overview`) | J1–J7 entry | P1, P2, P3 | FR-050 (verdict summary), FR-065 (chain status), FR-073 | Stat tiles (open records, SF register, last release, field divergences, audit chain); change-record table with status and per-SF verdict counts; "needs your attention" list; SF register with coverage % and protected-block marker |
| 2 | Connect project (`#connect`) | J1 | P2, P1 | FR-001–FR-003, FR-008, FR-009, FR-016, FR-017; F-001–F-007, F-015, F-016 | Source choice (SimaticML, SIMATIC SD, Git, optional read-only agent); drop zone with keyboard-accessible picker; determinate parse progress; inventory with language, F-flag, namespace version, SHA-256, status (modelled / opaque / widened / parse error, never skipped); baseline marking with human-typed collective F-signature and printout hash; agent value as "first indication"; coverage gaps with their effect on safety functions |
| 3 | Safety-function mapping (`#mapping`) | J2 | P1 (author), second P1 (reviewer) | FR-020–FR-025; F-020, F-022, F-023 | Tabs: register, suggestions, validation plan, orphans. Suggestion table with 3-level confidence (text + meter), rule ID and rationale, confirm/edit/reject, who confirmed or rejected and why; orphan safety outputs; tests without functions; mapping versions (v4 draft needs review) |
| 4 | **Change review** (`#review`), main screen | J3 | P1, P2 | FR-030–FR-041, FR-050–FR-052, FR-055; F-030–F-041, F-044 | Record header with status steps, baseline → candidate hashes, author/reviewer, mapping and rule-set versions, record hash. Required-checks bar (GitHub-style). Blocking banner with links. **Left:** changed-elements tree with "viewed" boxes and the unchanged-but-affected group. **Centre:** change summary by category; evidence-path breadcrumb with hop labels; traceability graph (sensor → standard logic → safety logic → actuator) with impacted path, changed node, unchanged-but-affected F-block, HMI external write, and a table alternative; SCL unified diff with intra-line emphasis; LAD network diff as boxes (added contact, changed TON preset) plus a text list of changes; rule findings with severity and dispositions; suggested revalidation scope with a reason for every test, including tests *not* suggested and the wiring test; vendor-compare reconciliation; coverage and limitations; classification questions; disclaimer. **Right:** per-SF verdicts sorted Unknown → Affected → Not affected, each with its reason and a "reviewed" checkbox and progress ("2 of 5 reviewed") |
| 5 | Four-eyes approval (`#approval`) | J4 | P1 approver; P3 sets policy | FR-053, FR-054; F-042 | Approval dialog: what is approved (record, input hashes, mapping, rule set, policy text); live role and independence checks; mandatory reason; unchecked statement checkbox; re-authentication (password with paste/password-manager support, or SSO). Submitting with errors shows an error summary with links (try it). Blocked variant (author's view, failed checks, who can approve). Signature block after approval. Stale-approval banner |
| 6 | Release & evidence pack (`#release`) | J5 | Release manager, P4 | FR-060–FR-064, FR-067, FR-068; F-050–F-054 | Preconditions (every change has an approved record and recorded tests; signature matches printout); pack contents EP-01 … EP-15 with format and SHA-256; final collective F-signature; serial-number assignment; signatures and key; exports (signed JSON/DSSE, HTML+PDF, technical-file section, identification manifest); offline `logicproof verify` hint; pack language; disclaimer |
| 7 | Audit log (`#audit`) | J6 | P6 auditor (read-only), P4 | FR-064–FR-066; F-055, F-056 | Chain-verification banner (intact, count, last verification); search and filter chips (serial, date, SF, action, actor, release); entries with sequence, ISO time, actor and role, action, object hash, previous hash; serial timeline for PX200-0007; "chain broken" state example; logged export for a reasoned request |
| 8 | Field reconciliation (`#field`) | J7 | P5 service, P1 | FR-071–FR-074; F-060–F-062 | Released vs as-found signature (read from CPU display) and export hash; impact of the divergence (SF-02 affected, blocking rule R-007 bypass); LAD diff of the added parallel bypass contact; actions "link to existing change record" / "open new change record"; fleet view (Could, v1.x) |
| 9 | States & components (`#states`) | Reference | Designers, developers | NFR-060, NFR-040 | Verdict badges, diff marks, severity and confidence scales; first-use empty, positive empty ("nothing to do"), skeleton loading, partial failure, blocking error, permission, connection lost |

### Requirements visibly covered
- **Unknown is never shown as not affected** (FR-035, NFR-040): own glyph, hatching and dashed border; sorted first.
- **Not colour alone** (FR-051, NFR-060): every verdict and diff mark has glyph + text + pattern + colour; graph uses line weight and node shape.
- **Table alternative for the graph** (FR-055): "Show as table" under the graph.
- **Reasons for tests not suggested** (FR-038; PRD proof point 3).
- **Vendor compare is the authority**; differences block submission (FR-040).
- **Wording rule** (FR-070, NFR-081): no "certified/guaranteed/accepted by LogicProof"; disclaimers on review and release screens; the approval statement says "LogicProof suggests and does not decide".
- **EN/DE** (FR-082, NFR-070): every UI label has a German string; German layout checked at 1440 px.

### Known wireframe limitations
- LAD/FBD networks are simplified boxes; the product renders the vendor's idiom (DESIGN_SYSTEM.md §7.2).
- Tabs, filters, menus, the command palette and side-by-side diff are visual only.
- Graph pan/zoom buttons are visual only; the graph scrolls horizontally on narrow screens.
- The approval dialog is drawn in the page (not modal) so that it can be reviewed next to its blocked variant.
- Release screen assumes CR-0042 was approved and tested later (noted on screen).
- Data in PLC comments and block names is not translated (by design).

## Open UX questions for pilot users

Ask these in concierge sessions (CONCIERGE_PILOT.md) or a think-aloud test with ≥ 3 engineers (NFR-061). Record answers in `docs/validation/`.

| ID | Screen | Question | What to observe / decide |
|---|---|---|---|
| PQ-01 | Review | Can you tell within 30 seconds which safety functions you must look at and why? | Time to name SF-04 and SF-05 and their reasons; whether "Unknown" is read as more or less urgent than "Affected" |
| PQ-02 | Review | Is the three-pane layout usable on your engineering laptop? Which pane would you hide first? | Screen sizes in use (1366, 1920 px); whether the verdict panel should move to a tab |
| PQ-03 | Review | Do the hop labels "same scan / next scan / other task / via instance" match how you think about the program? | Wording alternatives (e.g. "Zyklus" vs "Scan" in German) |
| PQ-04 | Review | Would you trust "behaviour unchanged" for a refactored network without reading the diff? | Whether the semantic class needs more evidence (truth table, proof note) |
| PQ-05 | Review | Is a simplified LAD box view enough, or do you need the exact TIA Portal look? | Decision for DESIGN_SYSTEM UX-Q02 |
| PQ-06 | Review | How do you record the vendor compare today (screenshot, PDF, list)? Is typing the changed F-blocks acceptable? | Import format for FR-010 |
| PQ-07 | Review | Should "Unknown" block submission until someone dispositions it, as vendor-compare differences do? | Input to UX-Q05 / founder decision |
| PQ-08 | Review | Is the reason shown for each test *not* suggested enough to defend a reduced test scope to an assessor? | Wording and level of detail for EP-07 |
| PQ-09 | Mapping | Do confidence levels plus rule IDs help, or do you want to see the matched evidence (comment text, channel) inline? | Column design; time per confirmation |
| PQ-10 | Mapping | Who in your company would do the second review of a mapping? | Role model for FR-024 |
| PQ-11 | Approval | Is a typed reason plus re-authentication acceptable for every approval, or too heavy? What minimum reason length is sensible? | UX-Q04; frequency of approvals per week |
| PQ-12 | Approval | Does your organisation allow reviewer = approver in some cases? | Default policy options (FR-053) |
| PQ-13 | Release | Which export do you actually hand to the CE coordinator or an assessor: PDF, HTML or JSON? In German or English? | Default pack language and format |
| PQ-14 | Release | How do you assign serial numbers today (list, ranges, ERP)? | Serial input design; possible CSV import |
| PQ-15 | Audit | When an authority asks, what would you search by first: serial, date, safety function or release? | Default filter order |
| PQ-16 | Field | Can service engineers read the collective F-signature on site? From the CPU display, the web server, or only with TIA Portal? | Input sources for FR-071; offline needs |
| PQ-17 | All | Which German terms feel wrong (Unbestimmt, Nachweispfad, Bewertung, Revalidierungsumfang, Feldabgleich)? | Glossary corrections (DESIGN_SYSTEM §9.2, UX-Q08, UX-Q11) |
| PQ-18 | All | Do you use keyboard shortcuts in TIA Portal or other tools? Which keys conflict with your habits or German keyboard layout? | Shortcut map revisions (UX-Q07) |
| PQ-19 | All | Dark or light theme at your workplace (office vs shop floor)? Compact or comfortable density? | Defaults per persona (UX-Q03) |
