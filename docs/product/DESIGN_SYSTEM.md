# LogicProof Design System (v0.1)

| | |
|---|---|
| **Status** | Draft for GATE 2 |
| **Date** | 2026-12-15 |
| **Owner** | Product design (Claude), for the founder |
| **Inputs** | `LOGICPROOF_MASTER_PROMPT.md` §10; `docs/product/02-PRD.md` (personas P1–P6, journeys J1–J7, FR-050–FR-056, FR-070, FR-082, NFR-060, NFR-061, NFR-070, NFR-081, glossary §15); `docs/product/01-concept-exploration.md` §2.3, §3.6 |
| **Implementation target** | React + Tailwind CSS + Radix UI primitives, composed shadcn/ui-style (components copied into our repo, not a runtime dependency) |
| **Companion** | Wireframes: `docs/product/wireframes/index.html`; screen notes: `docs/product/wireframes/README.md` |

**Conventions.** `UNVERIFIED` marks a claim we did not check against a primary source. *H* marks a design hypothesis to test with pilot users. All URLs were accessed on 2026-12-15.

---

## Contents
1. Design principles
2. Design tokens: colour (light and dark themes, contrast ratios, semantic palette)
3. Typography
4. Spacing, radii, elevation, motion
5. Tokens as CSS custom properties (and the Tailwind mapping)
6. Component inventory with states
7. Pattern specs: data-dense tables, diff viewer, graph view, verdict badges, evidence-path breadcrumbs, approval dialog, empty/loading/error states
8. Keyboard shortcuts map
9. Internationalisation (EN/DE)
10. Accessibility checklist (WCAG 2.2 AA)
11. Wording and tone guide
12. Third-party licences (fonts, libraries)
13. Open design questions
- Appendix A: contrast and colour-vision check script

---

## 1. Design principles

LogicProof users are experts: functional-safety engineers (P1), controls engineers (P2), CE coordinators (P4), service engineers (P5) and assessors (P6). They read ladder logic and SCL all day. They will spend long, focused sessions in one change review. The UI must help them **decide**, not entertain them.

| # | Principle | What it means in practice | Anti-pattern |
|---|---|---|---|
| D1 | **Evidence first, verdict second** | Every verdict, finding or suggestion has a "why" one click (or one key) away: evidence path, rule ID, source location, confidence. The verdict badge always links to its evidence. | A red badge with no explanation. |
| D2 | **Unknown is loud, never quiet** | *Unknown* gets its own glyph, pattern and position in sort order (above *not affected*). It is never merged with, collapsed into, or styled more quietly than *not affected* (FR-035, NFR-040). | Grey "n/a" for things we could not analyse. |
| D3 | **Dense but calm** | High information density (tables, 28–32 px rows, monospace data) with low visual noise: one accent colour, neutral surfaces, colour reserved for meaning, no decorative gradients, no animation that does not carry information. | Dashboards full of coloured charts that mean nothing. |
| D4 | **Keyboard-first, mouse-complete** | Every action reachable by keyboard; frequent review actions have shortcuts; all shortcuts are discoverable (`?`) and can be turned off (WCAG 2.1.4). Every drag interaction has a click alternative (WCAG 2.5.7). | Graph panning that only works with a mouse. |
| D5 | **The human decides, the UI shows who did** | Suggestions look like suggestions (dashed outlines, "Suggested" label, confidence). Confirmed facts look confirmed (solid, with a name and a time). Approvals are deliberate: no one-key approve, mandatory reason, re-authentication. | Pre-ticked confirmation boxes; "Approve all" buttons. |
| D6 | **Bound to hashes, visibly** | Records, approvals and packs show the short hash they are bound to; a stale approval is shown as stale, with what changed (FR-054). | Silent re-computation that keeps old approvals. |
| D7 | **Say what we did not see** | Coverage gaps and limitations appear on the same screen as the verdicts they affect, not in a separate report. | A green summary with gaps hidden in a footnote. |
| D8 | **Familiar shapes** | Borrow the review grammar engineers already know: GitHub pull requests (changed-files tree, per-file "Viewed", required checks, stale-approval dismissal; concept §3.6) and the vendor compare editor. Render LAD/FBD in the vendor's visual idiom so engineers recognise their own networks. | Inventing new metaphors for diffs. |
| D9 | **Deterministic presentation** | The same analysis renders the same way: stable sort orders, stable graph layout for the same input, stable IDs in URLs. Screenshots in an audit should match what the reviewer saw. | Force-directed graph layouts that move on every load. |
| D10 | **Bilingual by construction** | Every string comes from the catalogue; layouts are designed for German length; terms come from the glossary (§9). | Hard-coded English labels; truncated German buttons. |
| D11 | **Offline and private by construction** | No web fonts from CDNs, no analytics scripts, no external images, no remote error reporting (NFR-030). Everything the UI needs ships in the installer. | "Powered by" widgets; Google Fonts links. |

---

## 2. Colour tokens

### 2.1 Approach
- Two themes, **light** and **dark**, with identical semantic token names. Dark is not an inversion: surfaces are lifted with lighter greys and borders instead of shadows.
- **One accent** (indigo) for interaction: primary buttons, links, focus, selection. Accent is never used to mean a state.
- **Semantic colours** carry meaning only together with a glyph and a text label. Colour is the third channel, never the only one (WCAG 1.4.1).
- Every token has three roles where relevant: `fg` (text and icons, ≥ 4.5:1), `solid` (borders, graph strokes, bars; ≥ 3:1 against the surface, WCAG 1.4.11) and `bg` (tinted background; text on it ≥ 4.5:1).

### 2.2 Neutral and accent tokens

Contrast ratios are computed with the WCAG 2.x relative-luminance formula (script in Appendix A), rounded to two decimals. "Surface" = `--lp-bg-surface`; "canvas" = `--lp-bg-canvas`.

| Token | Light | Dark | Use | Light ratio | Dark ratio |
|---|---|---|---|---|---|
| `bg-canvas` | `#F6F7F9` | `#0E1116` | App background | — | — |
| `bg-surface` | `#FFFFFF` | `#151A21` | Cards, tables, panels | — | — |
| `bg-subtle` | `#F0F2F5` | `#1B212A` | Table header, hover row, code gutter | — | — |
| `bg-muted` | `#E6E9EE` | `#242B36` | Selected row, pressed state | — | — |
| `border` | `#DADFE6` | `#2C3440` | **Decorative** dividers only | 1.34 (decorative, exempt) | 1.39 (decorative, exempt) |
| `border-strong` | `#7D8695` | `#6B7585` | Input borders, checkbox outlines, control boundaries | **3.67** on surface, ≥ 3.02 on every background token (was `#8A93A1`, 2.89 on canvas; changed by the WCAG 2.2 review, `docs/user-guide/ACCESSIBILITY_REVIEW.md`) | **3.75** on surface, ≥ 3.06 on every background token |
| `text` | `#141922` | `#E7EAF0` | Body text, data | **17.62** surface / 16.44 canvas | **14.50** surface / 15.69 canvas |
| `text-muted` | `#465061` | `#B0B8C5` | Secondary text, column headers | **8.14** / 7.59 | **8.75** / 9.46 |
| `text-subtle` | `#5E6878` | `#939DAC` | Metadata, timestamps, placeholders | **5.63** / 5.26 | **6.37** / 6.90 |
| `accent` | `#3A4FD0` | `#8C9BFF` | Links, primary button fill, selection | **6.54** / 6.10 | **6.86** / 7.43 |
| `accent-fg` | `#FFFFFF` | `#0E1116` | Text on accent fill | **6.54** on accent | **7.43** on accent |
| `accent-bg` | `#ECEFFD` | `#1F2547` | Selected nav item; accent text on it | **5.71** (accent on accent-bg) | **5.83** |
| `focus` | `#3A4FD0` | `#8C9BFF` | 2 px focus ring + 2 px offset | **6.54** / 6.10 | **6.86** / 7.43 |
| `danger-fg` | `#B42318` | `#FF8A80` | Errors, blocking findings, broken hash chain | **6.57** / 6.13; white on it 6.57 | **7.66** / 8.28 |
| `success-fg` | `#0A6A4C` | `#5DD6A6` | Chain intact, check passed | **6.61** / 6.16 | **9.68** / 10.48 |
| `warning-fg` | `#8A5300` | `#FFB561` | Non-blocking warnings | **6.33** / 5.90 | **10.02** / 10.84 |

Additional pairs (light / dark): `text` on `bg-muted` 14.48 / 11.82; `text-muted` on `bg-subtle` 7.26 / 8.10; `text-subtle` on `bg-subtle` 5.02 / 5.90; `accent` on `bg-subtle` 5.83 / 6.36; status `fg` on its own `bg`: danger 5.75 / 7.09, success 5.84 / 8.29, warning 5.69 / 8.67; dark overlay `#1F2630` (popovers, dialogs): `text` 12.64, `text-muted` 7.62, `text-subtle` 5.56.

`border` (1.34:1) is deliberately below 3:1. It may only separate regions that are also separated by spacing or by a background change. Any border that identifies a control (input, checkbox, toggle, table cell that is editable) uses `border-strong`.

### 2.3 Semantic palette: verdicts and diff marks

Two groups that appear together on the review screen:
- **Verdict group** (per safety function): *affected*, *not affected*, *unknown*.
- **Diff group** (per code element): *added*, *removed*, *changed*.

Hues are based on the colour-universal-design approach of Okabe & Ito (orange, vermilion, reddish purple, bluish green, blue; https://jfly.uni-koeln.de/color/), then adjusted for contrast in both themes. Each state has **four redundant channels**: glyph, text label, pattern/line style and colour.

| State | Glyph (custom SVG) | Text EN / DE | Pattern / line style | Light `fg` / `solid` / `bg` | Dark `fg` / `solid` / `bg` |
|---|---|---|---|---|---|
| **Affected** | Triangle (tinted fill) with "!" ▲ | Affected / Betroffen | Solid tinted fill + solid 1 px border; graph edge: thick solid line | `#9A4A00` / `#C76A00` / `#FFF1DE` | `#FFB561` / `#E08A2E` / `#33230F` |
| **Not affected** | Hollow circle with a bar ○ | Not affected / Nicht betroffen | No fill, outline border only | `#3E5670` / `#7D90A6` / `#EEF2F6` | `#AFC0D4` / `#677A91` / `#1C2430` |
| **Unknown** | Diamond with "?" ◇ | Unknown / Unbekannt | Diagonal hatch fill (135°) + dashed border; graph edge: dashed line | `#8A2C72` / `#8E2F74` / `#F9EAF4` | `#F0A0D8` / `#F29AD2` / `#33172B` |
| **Added** | Square with "+" | Added / Hinzugefügt | Solid 3 px left bar; `+` gutter sign | `#0A6A4C` / `#1A9A70` / `#E3F5EE` | `#5DD6A6` / `#45CF98` / `#0F2C22` |
| **Removed** | Square with "−" | Removed / Entfernt | Dashed 3 px left bar; `−` gutter sign; strike-through on removed tokens in LAD/FBD (not in SCL text, which stays readable) | `#B0262F` / `#A8232D` / `#FCE8E9` | `#FF9AA0` / `#C8434D` / `#3A1518` |
| **Changed** | Square with "~" | Changed / Geändert | Dotted 2 px outline around the changed element; `~` gutter sign | `#1C5FB8` / `#2F74D0` / `#E8F0FC` | `#8DB8FF` / `#4C8DEB` / `#132440` |

Intra-line diff highlights (stronger tint, used behind changed tokens): light `added-emph #BFE8D6`, `removed-emph #F6C9CC`, `changed-emph #CFE0FA`; dark `#17533D`, `#5E1F26`, `#1E3F70`.

**Computed contrast (light theme):**

| Pair | Ratio | Needed |
|---|---|---|
| affected `fg` on surface / on affected `bg` | 6.26 / 5.63 | 4.5 |
| not-affected `fg` on surface / on its `bg` | 7.58 / 6.74 | 4.5 |
| unknown `fg` on surface / on its `bg` / on hatch stripe `#F1D3E7` | 7.82 / 6.75 / 5.67 | 4.5 |
| added `fg` on surface / on its `bg` | 6.61 / 5.84 | 4.5 |
| removed `fg` on surface / on its `bg` | 6.64 / 5.64 | 4.5 |
| changed `fg` on surface / on its `bg` | 6.22 / 5.42 | 4.5 |
| `solid` on surface: affected / not affected / unknown / added / removed / changed | 3.83 / 3.28 / 7.48 / 3.56 / 7.13 / 4.64 | 3.0 |
| body `text` on tints: affected / not aff. / unknown / added / removed / changed `bg` | 15.85 / 15.66 / 15.19 / 15.57 / 14.98 / 15.35 | 4.5 |
| body `text` on emph: added / removed / changed | 13.20 / 11.87 / 13.17 | 4.5 |

**Computed contrast (dark theme):**

| Pair | Ratio | Needed |
|---|---|---|
| affected `fg` on surface / on its `bg` | 10.02 / 8.67 | 4.5 |
| not-affected `fg` on surface / on its `bg` | 9.42 / 8.42 | 4.5 |
| unknown `fg` on surface / on its `bg` / on hatch stripe `#4A2140` | 8.93 / 8.26 / 6.78 | 4.5 |
| added `fg` on surface / on its `bg` | 9.68 / 8.29 | 4.5 |
| removed `fg` on surface / on its `bg` | 8.64 / 7.98 | 4.5 |
| changed `fg` on surface / on its `bg` | 8.68 / 7.70 | 4.5 |
| `solid` on surface: affected / not affected / unknown / added / removed / changed | 6.53 / 3.97 / 8.60 / 8.85 / 3.63 / 5.26 | 3.0 |
| body `text` on tints: affected / not aff. / unknown / added / removed / changed `bg` | 12.55 / 12.96 / 13.42 / 12.41 / 13.40 / 12.87 | 4.5 |
| body `text` on emph: added / removed / changed | 7.44 / 10.25 / 8.71 | 4.5 |

### 2.4 Colour-vision deficiency (CVD) check

We simulated protanopia, deuteranopia and tritanopia with the Machado, Oliveira & Fernandes (2009) model at severity 1.0 (matrices from https://www.inf.ufrgs.br/~oliveira/pubs_files/CVD_Simulation/CVD_Simulation.html; paper: IEEE TVCG 15(6), 1291–1298) and measured the distance between `solid` colours inside each group as CIE76 ΔE in CIELAB. As a design rule of thumb (our own threshold, not a standard), we want ΔE ≥ 15 inside a group for every simulated vision type, so that colour helps even when it is not the only cue.

| Pair (solid) | Normal | Protan. | Deutan. | Tritan. |
|---|---|---|---|---|
| Light: affected – not affected | 83.3 | 69.1 | 76.8 | 71.3 |
| Light: affected – unknown | 84.9 | 84.6 | 79.0 | 26.6 |
| Light: not affected – unknown | 54.7 | 31.5 | 19.9 | 61.5 |
| Light: added – removed | 99.5 | 29.6 | 27.7 | 108.7 |
| Light: added – changed | 86.1 | 70.2 | 67.6 | 17.3 |
| Light: removed – changed | 93.3 | 71.4 | 91.5 | 103.6 |
| Dark: affected – not affected | 80.5 | 72.9 | 78.1 | 68.1 |
| Dark: affected – unknown | 76.3 | 80.6 | 72.2 | 21.7 |
| Dark: not affected – unknown | 48.1 | 20.9 | 26.4 | 56.9 |
| Dark: added – removed | 106.8 | 38.6 | 26.6 | 121.2 |
| Dark: added – changed | 93.2 | 76.4 | 72.0 | 24.3 |
| Dark: removed – changed | 89.7 | 66.8 | 86.7 | 108.8 |

Design decisions taken from this check:
- The first draft had *changed* = yellow and *not affected* = blue. Under deuteranopia *changed* collapsed onto *removed* (ΔE 8.4) and onto *affected* (ΔE 2.2). We moved *changed* to blue (also the VS Code gutter convention) and *not affected* to a calm slate.
- *Added* vs *removed* is weakest for protan/deutan viewers (the classic red/green pair). We separate them by **lightness** (removed is dark, added is light in the light theme, and the reverse in the dark theme) and always by glyph and gutter sign.
- Across groups, *affected* (orange) and *removed* (dark red) are close in hue. They never share a shape: verdicts are pill badges with ▲/○/◇; diff marks are square glyphs and gutter signs.
- Requirement for implementation: a CI test recomputes these numbers from the token file (Appendix A) and fails if any contrast falls below its target.

### 2.5 Other semantic scales
| Scale | Values | Encoding |
|---|---|---|
| **Severity** (rule findings) | Blocking · High · Medium · Low · Info | Text label + bar count (4/3/2/1/0 filled bars) + `danger-fg` for Blocking only; others neutral text. Severity never uses the verdict colours. |
| **Confidence** (mapping suggestions, FR-022) | High · Medium · Low | Text label + 3-segment meter (3/2/1 filled). Neutral colour; confidence is not safety state. Always next to the rule that produced it. |
| **Record status** (`Draft → In review → Impact approved → Tests recorded → Released`) | 5 steps | Step indicator with numbered steps; current step = accent; completed = check glyph; **stale** = `warning-fg` + "Stale: approvals invalidated" text. |
| **Hash-chain status** (FR-065) | Intact · Broken · Not yet verified | Shield-check glyph + "Chain intact (n entries)" in `success-fg`; broken = shield-x + `danger-fg` + "first broken entry #n"; not verified = shield outline + neutral. |
| **Reconciliation** (FR-040, FR-073) | Matched · Difference (unexplained) · Difference (explained) | ✓ / ≠ / ≠ with note glyph + label; unexplained is Blocking. |

---

## 3. Typography

### 3.1 Typefaces (free, self-hosted)

| Role | Font | Licence (verified 2026-12-15) | Source |
|---|---|---|---|
| UI text | **Inter** (variable, upright and italic) | SIL Open Font License 1.1 ("Copyright (c) 2016 The Inter Project Authors") | Licence: https://github.com/rsms/inter/blob/master/LICENSE.txt · Project: https://rsms.me/inter/ |
| Code, hashes, tag names, addresses | **JetBrains Mono** | SIL Open Font License 1.1 ("Copyright 2020 The JetBrains Mono Project Authors") | Licence: https://github.com/JetBrains/JetBrainsMono/blob/master/OFL.txt · Project: https://www.jetbrains.com/lp/mono/ |

Why these two:
- Inter offers tabular figures (`tnum`), a slashed zero (`zero`) and German glyphs including ß (the Inter site lists "cv07 Alternate German double s" and the sharp-s glyph; https://rsms.me/inter/). Tabular figures keep timestamps, hashes and counts aligned in tables.
- JetBrains Mono distinguishes `0/O`, `1/l/I`, which matters for tag names, addresses (`%I0.3`, `%Q4.1`) and hashes. We **disable its code ligatures** (`font-variant-ligatures: none; font-feature-settings: "calt" 0, "liga" 0`) so `<=`, `>=`, `<>` and `:=` in SCL appear exactly as typed.

**Licence gate:** OFL 1.1 is not on the POLICIES_DRAFT §2.1 allow-list, so bundling these fonts waits for counsel's answer to L-38 (ADR-0020). Until then the product uses the system fallback stacks below, and the wireframes already do.

Licence obligations (OFL 1.1, once L-38 allows it): the fonts may be bundled with our software; every distribution must include the copyright notice and the licence text (we ship them in `THIRD_PARTY_NOTICES` and in the About dialog). The fonts may not be sold on their own. If we subset or otherwise modify the font files, we must check the Reserved Font Name clause of each licence first (open item; preferred: ship upstream WOFF2 files unmodified).

Self-hosting rule: fonts are served from the LogicProof server (`/assets/fonts/*.woff2`) with `font-display: swap`. No CDN (NFR-030). Fallback stacks: `Inter, ui-sans-serif, system-ui, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif` and `"JetBrains Mono", ui-monospace, "Cascadia Mono", Consolas, "DejaVu Sans Mono", monospace`.

### 3.2 Type scale (dense UI, 14 px base)

| Token | Size / line height | Weight | Use |
|---|---|---|---|
| `text-2xs` | 11 / 16 | 500 | Only for keyboard hints and graph-edge labels; never for essential content |
| `text-xs` | 12 / 16 | 400–500 | Metadata, badges, table meta columns |
| `text-sm` | 13 / 20 | 400 | Table cells (compact density), code in diffs |
| `text-base` | 14 / 20 | 400 | Default UI text |
| `text-md` | 16 / 24 | 500 | Card titles, dialog body |
| `text-lg` | 18 / 26 | 600 | Section headings |
| `text-xl` | 22 / 30 | 600 | Page titles |
| `text-2xl` | 28 / 36 | 600 | Dashboard numbers (stat tiles) |

Rules:
- Sizes in `rem`, so browser zoom and user font settings work (WCAG 1.4.4). Text spacing overrides must not break layouts (WCAG 1.4.12): no fixed-height text containers.
- Numbers in tables: `font-variant-numeric: tabular-nums`. Hashes: monospace, `zero` feature, shown as the first 12 hex characters with a copy button; the full value is in the tooltip, in the accessible name and in exports.
- Maximum measure for prose (help text, record narrative): 72 characters.
- Weight carries hierarchy; we do not use colour for headings.

---

## 4. Spacing, radii, elevation, motion

### 4.1 Spacing (4 px base)
`0, 2, 4, 6, 8, 12, 16, 20, 24, 32, 40, 48, 64` px → tokens `--lp-space-0 … --lp-space-12`.
- Density modes: **compact** (table row 28 px, control height 28 px) and **comfortable** (row 36 px, control height 32 px). User setting; default compact for P1/P2, comfortable for P6 auditors (*H*).
- Interactive targets are at least 24 × 24 CSS px, or spaced so a 24 px circle around them does not overlap another target (WCAG 2.5.8). Icon buttons in compact mode are 28 × 28.

### 4.2 Radii
| Token | Value | Use |
|---|---|---|
| `--lp-radius-xs` | 2 px | Diff highlights, inline code |
| `--lp-radius-sm` | 4 px | Badges, inputs, buttons |
| `--lp-radius-md` | 6 px | Cards, menus, popovers |
| `--lp-radius-lg` | 10 px | Dialogs, drawers |
| `--lp-radius-full` | 999 px | Verdict pills, avatars |

### 4.3 Elevation
Calm UIs use few levels. Light theme uses shadows; dark theme uses lighter surfaces plus a border (shadows are near-invisible on dark backgrounds).

| Level | Use | Light | Dark |
|---|---|---|---|
| 0 | Page, cards in flow | none, `border` | none, `border` |
| 1 | Sticky headers, toolbars on scroll | `0 1px 0 rgba(16,24,40,.06)` | `border` bottom only |
| 2 | Popovers, menus, tooltips, command palette | `0 4px 12px rgba(16,24,40,.12)` | surface `#1F2630` + `border-strong` |
| 3 | Dialogs, drawers | `0 12px 32px rgba(16,24,40,.18)` + scrim `rgba(14,17,22,.45)` | surface `#1F2630` + scrim `rgba(0,0,0,.6)` |

### 4.4 Motion
| Token | Value | Use |
|---|---|---|
| `--lp-dur-instant` | 0 ms | Selection, focus |
| `--lp-dur-fast` | 100 ms | Hover, press |
| `--lp-dur-base` | 160 ms | Popover, tooltip, collapsible |
| `--lp-dur-slow` | 240 ms | Dialog, drawer |
| `--lp-ease` | `cubic-bezier(.2,0,0,1)` | All |

Rules:
- Motion only explains spatial change (a drawer comes from the right). No motion on verdicts, counts or badges: a verdict that animates draws attention it may not deserve.
- `@media (prefers-reduced-motion: reduce)`: all durations become 0 ms; graph "fit to view" jumps instead of animating; spinners are replaced by a static "Working…" label with a determinate progress bar where progress is known.
- Nothing flashes more than three times per second (WCAG 2.3.1).
- Loading skeletons do not shimmer in reduced-motion mode.

---

## 5. Tokens as CSS custom properties

The token file is the single source of truth. Tailwind reads it via `theme.extend` (`colors: { surface: 'var(--lp-bg-surface)', … }`), so utility classes such as `bg-surface text-fg border-strong` map to these variables. Radix primitives are unstyled; we style them with these tokens via Tailwind classes and `data-state` attributes (`data-[state=open]:…`).

```css
/* tokens.css — LogicProof design tokens v0.1 (2026-12-15) */
:root,
[data-theme="light"] {
  color-scheme: light;
  /* neutrals */
  --lp-bg-canvas: #F6F7F9;
  --lp-bg-surface: #FFFFFF;
  --lp-bg-subtle: #F0F2F5;
  --lp-bg-muted: #E6E9EE;
  --lp-bg-overlay: #FFFFFF;
  --lp-border: #DADFE6;          /* decorative only (1.34:1) */
  --lp-border-strong: #7D8695;   /* control boundaries (3.67:1) */
  --lp-text: #141922;            /* 17.62:1 */
  --lp-text-muted: #465061;      /* 8.14:1 */
  --lp-text-subtle: #5E6878;     /* 5.63:1 */
  /* accent / interaction */
  --lp-accent: #3A4FD0;          /* 6.54:1 */
  --lp-accent-fg: #FFFFFF;
  --lp-accent-bg: #ECEFFD;
  --lp-focus: #3A4FD0;
  /* status */
  --lp-danger-fg: #B42318;  --lp-danger-bg: #FDECEA;
  --lp-success-fg: #0A6A4C; --lp-success-bg: #E3F5EE;
  --lp-warning-fg: #8A5300; --lp-warning-bg: #FFF1DE;
  /* verdicts */
  --lp-affected-fg: #9A4A00;  --lp-affected-solid: #C76A00;  --lp-affected-bg: #FFF1DE;
  --lp-notaff-fg: #3E5670;    --lp-notaff-solid: #7D90A6;    --lp-notaff-bg: #EEF2F6;
  --lp-unknown-fg: #8A2C72;   --lp-unknown-solid: #8E2F74;   --lp-unknown-bg: #F9EAF4;
  --lp-unknown-stripe: #F1D3E7;
  /* diff marks */
  --lp-added-fg: #0A6A4C;   --lp-added-solid: #1A9A70;   --lp-added-bg: #E3F5EE;   --lp-added-emph: #BFE8D6;
  --lp-removed-fg: #B0262F; --lp-removed-solid: #A8232D; --lp-removed-bg: #FCE8E9; --lp-removed-emph: #F6C9CC;
  --lp-changed-fg: #1C5FB8; --lp-changed-solid: #2F74D0; --lp-changed-bg: #E8F0FC; --lp-changed-emph: #CFE0FA;
  /* elevation */
  --lp-shadow-1: 0 1px 0 rgba(16,24,40,.06);
  --lp-shadow-2: 0 4px 12px rgba(16,24,40,.12);
  --lp-shadow-3: 0 12px 32px rgba(16,24,40,.18);
  --lp-scrim: rgba(14,17,22,.45);
}

[data-theme="dark"] {
  color-scheme: dark;
  --lp-bg-canvas: #0E1116;
  --lp-bg-surface: #151A21;
  --lp-bg-subtle: #1B212A;
  --lp-bg-muted: #242B36;
  --lp-bg-overlay: #1F2630;
  --lp-border: #2C3440;          /* decorative only (1.39:1) */
  --lp-border-strong: #6B7585;   /* 3.75:1 */
  --lp-text: #E7EAF0;            /* 14.50:1 */
  --lp-text-muted: #B0B8C5;      /* 8.75:1 */
  --lp-text-subtle: #939DAC;     /* 6.37:1 */
  --lp-accent: #8C9BFF;          /* 6.86:1 */
  --lp-accent-fg: #0E1116;
  --lp-accent-bg: #1F2547;
  --lp-focus: #8C9BFF;
  --lp-danger-fg: #FF8A80;  --lp-danger-bg: #3A1513;
  --lp-success-fg: #5DD6A6; --lp-success-bg: #0F2C22;
  --lp-warning-fg: #FFB561; --lp-warning-bg: #33230F;
  --lp-affected-fg: #FFB561;  --lp-affected-solid: #E08A2E;  --lp-affected-bg: #33230F;
  --lp-notaff-fg: #AFC0D4;    --lp-notaff-solid: #677A91;    --lp-notaff-bg: #1C2430;
  --lp-unknown-fg: #F0A0D8;   --lp-unknown-solid: #F29AD2;   --lp-unknown-bg: #33172B;
  --lp-unknown-stripe: #4A2140;
  --lp-added-fg: #5DD6A6;   --lp-added-solid: #45CF98;   --lp-added-bg: #0F2C22;   --lp-added-emph: #17533D;
  --lp-removed-fg: #FF9AA0; --lp-removed-solid: #C8434D; --lp-removed-bg: #3A1518; --lp-removed-emph: #5E1F26;
  --lp-changed-fg: #8DB8FF; --lp-changed-solid: #4C8DEB; --lp-changed-bg: #132440; --lp-changed-emph: #1E3F70;
  --lp-shadow-1: none;
  --lp-shadow-2: 0 0 0 1px #6B7585;
  --lp-shadow-3: 0 0 0 1px #6B7585;
  --lp-scrim: rgba(0,0,0,.6);
}

:root {
  /* typography */
  --lp-font-sans: Inter, ui-sans-serif, system-ui, "Segoe UI", Roboto, "Helvetica Neue", Arial, sans-serif;
  --lp-font-mono: "JetBrains Mono", ui-monospace, "Cascadia Mono", Consolas, "DejaVu Sans Mono", monospace;
  --lp-text-2xs: 0.6875rem; --lp-text-xs: 0.75rem; --lp-text-sm: 0.8125rem; --lp-text-base: 0.875rem;
  --lp-text-md: 1rem; --lp-text-lg: 1.125rem; --lp-text-xl: 1.375rem; --lp-text-2xl: 1.75rem;
  /* spacing (4 px base) */
  --lp-space-0: 0; --lp-space-1: 2px; --lp-space-2: 4px; --lp-space-3: 6px; --lp-space-4: 8px;
  --lp-space-5: 12px; --lp-space-6: 16px; --lp-space-7: 20px; --lp-space-8: 24px; --lp-space-9: 32px;
  --lp-space-10: 40px; --lp-space-11: 48px; --lp-space-12: 64px;
  /* sizes */
  --lp-row-compact: 28px; --lp-row-comfortable: 36px; --lp-target-min: 24px;
  /* radii */
  --lp-radius-xs: 2px; --lp-radius-sm: 4px; --lp-radius-md: 6px; --lp-radius-lg: 10px; --lp-radius-full: 999px;
  /* motion */
  --lp-dur-fast: 100ms; --lp-dur-base: 160ms; --lp-dur-slow: 240ms;
  --lp-ease: cubic-bezier(.2,0,0,1);
  /* focus ring */
  --lp-focus-ring: 0 0 0 2px var(--lp-bg-surface), 0 0 0 4px var(--lp-focus);
}

@media (prefers-reduced-motion: reduce) {
  :root { --lp-dur-fast: 0ms; --lp-dur-base: 0ms; --lp-dur-slow: 0ms; }
}

/* pattern helpers (non-colour channels) */
.lp-pattern-unknown {
  background-image: repeating-linear-gradient(135deg,
    var(--lp-unknown-stripe) 0 4px, var(--lp-unknown-bg) 4px 8px);
}
.lp-code { font-family: var(--lp-font-mono); font-variant-ligatures: none;
  font-feature-settings: "calt" 0, "liga" 0, "zero" 1; }
.lp-num { font-variant-numeric: tabular-nums; }
```

Theme selection: `data-theme` on `<html>`; default follows `prefers-color-scheme`; the user's choice is stored per user on the server (not in a third-party store). Windows High Contrast / `forced-colors: active`: badges keep their glyphs and text; borders use `CanvasText`; we do not override system colours.

---

## 6. Component inventory with states

All components: **default, hover, focus-visible, active/pressed, disabled** unless noted. Focus-visible is always the 2 px `--lp-focus` ring with 2 px offset (≥ 3:1 against both the component and the background). Disabled controls keep 4.5:1 text where they carry information, and we prefer *enabled + explained validation* over disabled buttons (a disabled button cannot tell you why).

| Component | Built on | Variants | Extra states | Notes |
|---|---|---|---|---|
| Button | native `<button>` | primary (accent fill), secondary (surface + `border-strong`), ghost, danger (outline; fill only in confirm dialogs) | loading (label stays, spinner/“Working…” added, `aria-busy`) | Label = verb + object ("Submit for review", not "OK"). |
| IconButton | `<button>` + Radix Tooltip | ghost, secondary | toggled (`aria-pressed`) | Always has `aria-label`; tooltip shows label + shortcut. Min 28 × 28. |
| Input, Textarea | native | default, with prefix/suffix, monospace (tags, hashes) | invalid (`aria-invalid`, `danger-fg` border + message below linked by `aria-describedby`), read-only (no border, `bg-subtle`) | Paste always allowed. Character counter for mandatory reasons. |
| Select / Combobox | Radix Select / listbox pattern | single, multi (chips) | open, empty result, loading options | Type-ahead in both languages. |
| Checkbox, Radio, Switch | Radix Checkbox / RadioGroup / Switch | — | indeterminate (checkbox) | Never pre-checked for confirmations. |
| Segmented control | Radix ToggleGroup | text, icon + text | — | Diff mode: Side by side / Unified. |
| Tabs | Radix Tabs | line tabs | with count badge | Arrow keys move; `Ctrl+PgUp/PgDn` alternative (*H*). |
| Verdict badge | custom | affected, not affected, unknown; sizes sm/md | "suggested" (dashed outline + "Suggested"), "stale" | See §7.4. |
| Diff mark | custom | added, removed, changed | — | Square glyph + label. |
| Status badge | custom | record status, chain status, reconciliation | — | §2.5. |
| Severity / Confidence indicator | custom | 5 / 3 levels | — | Text always visible. |
| Hash | custom | short (12 hex), full | copied (inline "Copied" for 2 s, `aria-live=polite`) | Monospace; copy button. |
| User chip | custom | name + role | "you" marker | Role shown wherever an action is attributed (D5). |
| Tooltip | Radix Tooltip | — | — | Supplementary only; never the only place for essential info; dismissible with Esc, hoverable (WCAG 1.4.13). |
| Popover / Hover card | Radix Popover | — | — | Evidence quick-look on a verdict. |
| Dropdown menu | Radix DropdownMenu | — | checked items | Shows shortcuts on the right. |
| Dialog / AlertDialog | Radix Dialog / AlertDialog | standard, confirm, approval (§7.6) | submitting, error | Focus trapped; Esc closes unless a submit is in flight; returns focus to trigger. |
| Drawer (sheet) | Radix Dialog (side) | right, 480–640 px | — | Finding details, comments. |
| Toast | Radix Toast | info, success | — | Only for confirmations of the user's own action. Never for errors that need action, never for safety information. `aria-live=polite`. |
| Banner (inline alert) | custom | info, warning, danger, success | dismissible only if non-blocking | Blocking conditions (e.g. "Submission blocked: 2 findings without disposition") are banners with a link to each item. |
| Table / Data grid | native `<table>`, grid pattern only where cells are editable | compact, comfortable | sortable, selected rows, loading rows, empty, error | §7.1. |
| Tree (changed elements) | ARIA tree pattern | — | expanded, selected, "viewed" | GitHub-style file tree (concept §3.6). |
| Breadcrumb (evidence path) | `<nav aria-label>` + `<ol>` | — | hop types | §7.5. |
| Diff viewer (SCL) | custom | side by side, unified | collapsed unchanged regions, intra-line emphasis | §7.2. |
| Network diff (LAD/FBD) | custom SVG | side by side, overlay | element-level marks | §7.2. |
| Graph view | custom SVG (layout engine chosen in ADR; must be deterministic) | function graph, path-only | focus node, impacted path, table alternative | §7.3. |
| Step indicator | `<ol>` | record status | stale | — |
| Timeline | `<ol>` | serial timeline, audit | broken-chain marker | J6, J7. |
| File dropzone | `<input type=file>` + label | file, folder (`webkitdirectory`) | drag-over, parsing, done, error per file | Keyboard: the button opens the native picker; drag is optional (WCAG 2.5.7). |
| Command palette | Radix Dialog + listbox | — | empty, no results | `Ctrl/⌘+K`. |
| Kbd | `<kbd>` | — | — | Shows platform-specific modifier. |
| Empty / Loading / Error states | custom | §7.7 | — | — |
| Skeleton | custom | row, card | — | Static in reduced-motion. |

---

## 7. Pattern specifications

### 7.1 Data-dense tables
- Semantic `<table>` with `<caption>` (visible or visually hidden), `<th scope>`; sortable headers are buttons with `aria-sort`.
- Row height 28 px (compact) / 36 px (comfortable); cell padding 8 px horizontal. Numbers right-aligned with tabular figures; IDs and hashes monospace; text left-aligned.
- Zebra striping: no. Hover row: `bg-subtle`. Selected row: `bg-muted` + 2 px accent bar at the left + checkbox state (not colour alone).
- Sticky header (elevation 1) and sticky first column for wide tables. Horizontal scroll is allowed for data tables (WCAG 1.4.10 exception for content that needs two-dimensional layout); the page itself never scrolls horizontally at 320 CSS px.
- Column chooser and saved views per user. Default sort is deterministic and documented (e.g. verdicts: Unknown, Affected, Not affected; then SF ID).
- Long lists (audit log, file inventory) are virtualised and paginated by cursor; the total count is shown ("1,284 entries").
- Keyboard: `↑/↓` or `j/k` move the row cursor, `Enter` opens, `Space` selects, `Home/End` first/last, `/` filters.
- Truncation: middle-ellipsis for paths and hashes (`F_SafeSpeed…/NW2`), full value in tooltip and accessible name. Never truncate verdicts or statuses.

### 7.2 Diff viewer
**SCL / ST (text):**
- Unified (default for narrow screens) and side-by-side (default ≥ 1280 px). Toggle: segmented control and `d`.
- Gutter: old line number, new line number, sign column (`+`, `−`, `~` for lines that are paired as modified). Sign column is real text (screen readers read "added line 42").
- Intra-line emphasis on changed tokens with `*-emph` backgrounds **and** an underline (2 px) so the change survives greyscale printing.
- Unchanged regions collapse with "Show 37 unchanged lines" buttons. Context: 3 lines.
- Every line has a stable anchor (`#FB_SetupMode:L42`) used by evidence paths.
- Layout-only and ID-only differences are not shown (FR-032); a muted note states "Formatting and ID differences hidden (n)", expandable for auditors.

**LAD / FBD (networks):**
- Render old and new networks side by side in the vendor's idiom (rails, contacts, coils, boxes with EN/ENO, negated pins). Wireframes use simplified boxes.
- Element marks: added = solid outline + `+` glyph; removed = dashed outline + strike-through label + `−` glyph; changed = dotted outline + `~` glyph and an inline label "PT: T#4S → T#6S".
- Hover/focus on an element in one side highlights its partner in the other side (matched by IR identity, not UId).
- A text summary under the network lists every change ("Changed: TON `T_MutingMax`.PT from T#4S to T#6S"), so the diff is accessible without the drawing (FR-051).
- Semantic class chip next to the network header: Behaviour unchanged · Stricter · Looser · Mixed · Changed (not classified) (FR-034) · Not classified (limit) (ANALYSIS_SPEC §f.8, when the BDD node limit is hit). "Behaviour unchanged" never hides the diff; it only explains it, and it never changes a verdict in v1 (ANALYSIS_SPEC AN-07).

### 7.3 Graph view conventions (traceability: sensor → logic → actuator)
- **Direction:** left to right: Sensors / inputs → standard logic → safety logic (F-blocks) → actuators / outputs. Layered layout with fixed column order; deterministic for the same input (D9).
- **Node shapes (shape carries type, not colour):**
  - Sensor / input: rounded pill with input glyph; label = tag name + address.
  - Standard block: rectangle.
  - F-block: rectangle with double border + "F" tag.
  - Know-how-protected / opaque: rectangle with lock glyph + hatched fill ("opaque").
  - Data block / tag: small rectangle with folded corner.
  - Actuator / output: rectangle with a notch on the right (arrow-shaped) + output glyph.
  - HMI / external write: dashed-outline rectangle with a "external write" label.
- **Node state marks:** changed = dotted blue outline + `~`; unchanged-but-affected = orange solid outline + ▲ + "unchanged · affected" label (FR-037).
- **Edges:** default thin `border-strong`; impacted path thick (3 px) `affected-solid` with arrowheads; path through an opaque/widened construct dashed `unknown-solid`. Hop label on each impacted edge: "same scan", "next scan", "other task", "via instance X" (FR-036), plus the further labels of ANALYSIS_SPEC §b.2 ("same or next scan (order not known)", "same scan (controls)", "via call to U", "external write (HMI/communication)", "input" / "output", "on restart"). ANALYSIS_SPEC §b.2 is the source list.
- **Interaction:** click or `Enter` on a node opens its source; `←/→` follow edges, `↑/↓` move within a column; `f` fits to view; `+/−` zoom; panning by drag **and** by arrow keys with `Shift` and by scrollbars (WCAG 2.5.7).
- **Table alternative** (FR-055): a toggle (`x`) shows the same graph as a table of paths (hop, from, to, hop type, source). The table is the accessible primary view for screen readers; the SVG has `role="img"` with a summary label.
- Graph is limited to the selected safety function by default; "Show whole program" is opt-in.

### 7.4 Verdict badges
- Pill shape, glyph + text, `text-xs` 500 weight. Never icon-only, even in compact tables (a 12 px glyph alone is not enough).
- Sizes: sm (20 px high, tables), md (24 px, headers).
- Variants: Affected (solid tint), Not affected (outline only), Unknown (hatched + dashed border).
- Modifiers: **Suggested** (when shown before human disposition, a small "Suggested" prefix in `text-subtle`), **Stale** (strike-through hash + "stale"), **Behaviour unchanged** (secondary chip next to Affected; it never replaces Affected). Qualifier chips on Affected, from ANALYSIS_SPEC §g.3: **restart-only**, **timing**, **context-merged**, **coarse**; each is text plus tooltip, never a separate verdict and never a colour change.
- Accessible name: "SF-05 Safe speed in setup mode: affected, 1 evidence path". Tooltip/popover gives the first hop and a link to the evidence.
- Sort order in lists: Unknown → Affected → Not affected (D2).

### 7.5 Evidence-path breadcrumbs
- A horizontal `<ol>` inside `<nav aria-label="Evidence path for SF-05">`: `Change C1 › FB_SetupMode L42 › DB_Setup.SpeedLimit › F_SafeSpeed.IN_Limit › Q_Drive_SS1`.
- Each hop is a link to the source location (monospace label) with a small hop-type chip between hops: `same scan`, `next scan`, `other task (OB1 → F-runtime group 1)`, `via instance DB_x`.
- The first hop carries the diff mark of the change; the last hop carries the actuator/output glyph; an F-block hop carries the "F" tag; an unchanged-but-affected hop carries ▲.
- Wraps onto multiple lines (never truncates hops). Long paths (> 6 hops) collapse middle hops into "… 4 more hops" (button expands).
- When several paths exist: "Path 1 of 3 (shortest)" with previous/next buttons; shortest path first (FR-036).

### 7.6 Approval dialog (four-eyes, FR-053)
- **Trigger:** "Approve impact analysis…" button in the record header, visible only to users who could approve; others see a disabled-looking but focusable button whose tooltip and description explain why ("Only a Safety approver who is neither author nor reviewer can approve").
- **No keyboard shortcut** for approval and no "approve all". The dialog does not close on outside click (to protect the typed reason); Esc closes with a "discard reason?" confirmation if text was entered.
- **Content (top to bottom):**
  1. Title: "Approve impact analysis for CR-0042".
  2. What you approve: record ID, record hash (short + copy), input snapshot hashes, mapping version, validation-plan version, rule-set and catalogue versions, active four-eyes policy (printed, FR-053); the full record-hash composition is in ADR-0011.
  3. **Role and independence checks** (live, each with pass ✓ / fail ✕ glyph + text): holds "Safety approver" role; is not the author; is not the reviewer; all findings have dispositions; no unexplained vendor-compare differences; approvals not stale. Any failure blocks and says who can resolve it.
  4. **Reason** (mandatory textarea; label "Reason for approval"; help text "At least one sentence. This text appears in the signed approval statement and in the evidence pack."; counter; validated on submit: error "Enter a reason (at least 15 characters)" (threshold configurable, *H*)).
  5. **Statement checkbox** (unchecked by default): "I have reviewed the evidence for every affected and unknown safety function. I understand that LogicProof suggests and does not decide, and that vendor acceptance and functional tests remain required."
  6. **Re-authentication**: password field (`autocomplete="current-password"`, paste allowed, password managers supported; WCAG 3.3.8) or "Re-authenticate with SSO" (OIDC `prompt=login` / `max_age=0`), or a security key where configured.
  7. Buttons: secondary "Cancel" (left), primary "Approve impact analysis" (right). The primary button stays enabled; on submit with errors, an error summary at the top lists each problem as a link to its field and receives focus.
- **After approval:** dialog closes; record status → `Impact approved`; a success toast ("Impact analysis approved. Signed statement added to the record.") and an audit-log entry; the signature block on the record shows name, role, time (ISO 8601 with time zone), reason and statement hash.
- **Request changes / reject** uses the same dialog shape with a mandatory comment, no re-authentication.

### 7.7 Empty, loading and error states
| State | Pattern | Example copy (EN) |
|---|---|---|
| **First-use empty** | Illustration-free: title, one sentence, one primary action, one link to docs | "No projects yet. Connect a project by uploading a SimaticML or SIMATIC SD export." [Connect project] |
| **Filtered empty** | Keeps filters visible; offers "Clear filters" | "No audit entries match 'PX200-0099' in the last 30 days." |
| **Nothing to do** (positive empty) | Neutral, never celebratory; states the evidence | "No safety function is affected or unknown in this change. 5 of 5 functions: no path from any change. Review the coverage gaps below before you approve." |
| **Loading (short, < 1 s)** | No indicator (avoid flicker) | — |
| **Loading (known steps)** | Determinate progress with step names; page stays usable | "Parsing 214 of 312 files · Building dependence graph · Computing slices (3 of 5 safety functions)" |
| **Loading (unknown)** | Skeleton rows matching final layout; `aria-busy` on the region; live region announces completion | "Analysis finished: 2 affected, 1 unknown, 2 not affected." |
| **Partial failure** | Results shown with failures **marked Unknown**, never hidden (NFR-040); banner lists failed items | "3 files could not be parsed. Safety functions that depend on them are marked Unknown." |
| **Blocking error** | Inline banner with cause, effect and next step; error ID for support; no stack traces | "Import stopped: the archive contains a path outside its root (`../`). No files were stored. Check the export and try again. Error ID LP-IMP-012." |
| **Integrity error** | Danger banner + shield-x; names the first broken item | "Hash chain broken at entry #1,207 (2026-11-03 14:22 CET). Entries after it cannot be verified. Contact your administrator; see the audit procedure." |
| **Permission** | Explains the role needed and who has it | "You need the Release manager role to assign serial numbers. Release managers: M. Example." |
| **Offline/server unreachable** | Persistent banner; preserves unsaved input | "Connection to the LogicProof server lost. Your reason text is kept. Retrying…" |

---

## 8. Keyboard shortcuts map

Rules:
- Single-character shortcuts work only when focus is not in a text field, and can be turned off or remapped in user settings (WCAG 2.1.4).
- Shortcuts never trigger irreversible or signing actions (approve, release, delete, export of a signed pack).
- `?` always shows the map for the current screen. Menus and tooltips show each action's shortcut.
- Avoid browser and screen-reader conflicts: no bare `Ctrl+` letter combinations except `Ctrl/⌘+K` and `Ctrl/⌘+Enter` in forms.

| Scope | Keys | Action |
|---|---|---|
| Global | `?` | Show keyboard shortcuts |
| Global | `Ctrl/⌘ + K` | Command palette (navigate, search records, switch theme/language) |
| Global | `/` | Focus search on current screen |
| Global | `g` then `o` / `c` / `m` / `r` / `e` / `a` / `f` | Go to Overview / Connect / Mapping / Reviews / Releases & evidence / Audit log / Field reconciliation |
| Global | `Esc` | Close popover/drawer/dialog; clear selection |
| Lists & tables | `j` / `k` or `↓` / `↑` | Next / previous row |
| Lists & tables | `Enter` / `Space` | Open / select |
| Lists & tables | `Home` / `End` | First / last row |
| Change review | `n` / `p` | Next / previous changed element |
| Change review | `]` / `[` | Next / previous safety function |
| Change review | `v` | Mark current safety function as reviewed (toggle) |
| Change review | `e` | Show evidence path for current function |
| Change review | `d` | Toggle diff mode (side by side / unified) |
| Change review | `x` | Toggle graph ↔ table view |
| Change review | `c` | Comment on current finding |
| Change review | `1` / `2` / `3` | Disposition: Agree / Not relevant (opens reason) / Needs analysis |
| Change review | `Ctrl/⌘ + Enter` | Submit for review (opens confirmation; blocked if findings are open) |
| Diff | `u` | Expand unchanged lines around cursor |
| Graph | `←` `→` `↑` `↓` | Move between connected nodes |
| Graph | `Shift + arrows` | Pan |
| Graph | `+` / `−` / `f` | Zoom in / out / fit |
| Dialogs | `Ctrl/⌘ + Enter` | Submit dialog form (approval dialog: submits only after all checks; still needs re-authentication) |

---

## 9. Internationalisation (EN/DE)

### 9.1 Rules
1. **All strings in a catalogue** (ICU MessageFormat), keyed by stable IDs, never concatenated. Plurals and gender via ICU (`{count, plural, one {# function} other {# functions}}`).
2. **German length budget.** Design every label for German. Working budget (our rule of thumb, *H*, to be replaced by measurements from our own catalogue): short labels (≤ 10 chars EN) may be up to 2× longer in German; sentences up to +35%. Pseudo-localisation build (`[!! Ŝàƒéţý ƒûñçţîöñ !!]`, +40%) in CI catches clipping.
3. **No fixed-width text containers.** Buttons grow; table headers wrap to two lines (never truncate headers); navigation labels may wrap.
4. **Compound words.** German compounds (`Revalidierungsumfang`, `Sicherheitsfunktionszuordnung`) need `hyphens: auto` with `lang="de"` and soft hyphens (`&shy;`) in the catalogue for known long terms.
5. **Dates and numbers.** ISO 8601 for dates in records and exports (`2026-12-15 14:05 CET`); UI may show localised short dates but always with the ISO value in the tooltip. Numbers use locale separators in prose (DE `1.284`, EN `1,284`), never in hashes, addresses, versions or tag names.
6. **Record language ≠ UI language** (FR-082): the record language selector is separate from the UI language and shown in the record header.
7. **Code is never translated**: tag names, block names, comments from the PLC project, rule IDs, hashes.
8. **Sorting** uses locale collation (ä after a in DE).
9. **Keyboard shortcuts** are bound to physical-key-independent characters where possible; on German keyboards `/`, `?`, `[`, `]` need modifiers, so each has an alternative in the command palette and can be remapped (*H*: verify with German-layout testers).
10. **Terminology** follows the glossary below and PRD §15. Wording lint (FR-070) runs on both languages.

### 9.2 Terminology glossary (EN / DE)

"Source" column: **PRD** = PRD §15 (with its sources); **WT** = working translation, to be checked by a native-speaking safety engineer (open question UX-Q11).

| English (UI) | German (UI) | Source | Note |
|---|---|---|---|
| Safety function | Sicherheitsfunktion | PRD | Abbrev. SF / SF (keep "SF" in both) |
| Acceptance | Abnahme | PRD | The engineer's act under the vendor procedure; LogicProof never "performs" it |
| Acceptance of changes | Abnahme von Änderungen | PRD | |
| Change | Änderung | PRD (Siemens wording "Abnahme von Änderungen") | |
| Change record | Änderungsnachweis | WT | Lead decision 2026-12-16 (ADR-0049); replaces "Änderungsdatensatz" in the UI |
| Impact analysis | Auswirkungsanalyse | PRD (WT there) | |
| Impact analysis for acceptance | Auswirkungsanalyse zur Abnahmevorbereitung | PRD | Product wording |
| Freedom from side effects (on unchanged parts) | Rückwirkungsfreiheit | PRD | Keep German term in EN UI tooltips for recognition |
| Affected | Betroffen | WT | |
| Not affected | Nicht betroffen | WT | |
| Unknown | Unbekannt | WT | Lead decision 2026-12-16 (ADR-0049): matches the CLI and reports; native review still open (UX-Q08) |
| Evidence path | Nachweispfad | PRD (WT) | |
| Evidence pack | Nachweispaket | WT | |
| Finding | Befund | WT | |
| Rule finding | Regelbefund | WT | |
| Disposition (of a finding) | Bewertung | WT | Values: Zustimmen / Nicht relevant / Analyse erforderlich |
| Revalidation scope | Revalidierungsumfang | WT | |
| Validation plan | Validierungsplan | PRD | |
| Wiring test | Verdrahtungstest | WT | Check Siemens DE manual term |
| Baseline (accepted) | Abgenommener Referenzstand | WT | |
| Snapshot | Stand | WT | |
| Safety printout | Sicherheitsausdruck | PRD | |
| Collective F-signature | F-Gesamtsignatur | PRD | |
| Vendor compare | Herstellervergleich | WT | Check Siemens DE UI term for the compare editor (`UNVERIFIED`) |
| Reconciliation | Abgleich | WT | |
| Field reconciliation | Feldabgleich | WT | |
| As-found | Vorgefundener Stand | WT | |
| Reviewer | Prüfer/in | WT | |
| Approver | Freigebende/r | WT | |
| Approve (impact analysis) | Freigeben (Auswirkungsanalyse) | WT | |
| Four-eyes principle | Vier-Augen-Prinzip | WT | |
| Release | Release (Softwarestand) | WT | "Freigabe" is reserved for approval to avoid ambiguity (UX-Q11) |
| Serial number | Seriennummer | — | |
| Audit log | Audit-Protokoll | WT | |
| Tracing log (MR 1.2.1(f)) | Rückverfolgungsprotokoll | PRD | Only when quoting the MR |
| Intervention | Eingriff | PRD | |
| Substantial modification | Wesentliche Veränderung | PRD (WT there) | |
| Hash chain intact / broken | Hash-Kette intakt / unterbrochen | WT | |
| Know-how protection | Know-how-Schutz | WT | |
| Coverage gap | Abdeckungslücke | WT | |
| Widened (conservative) | Konservativ erweitert | WT | |
| Flags | Markiert | PRD | |
| Suggests | Schlägt vor | PRD | |
| Evidence | Nachweis | WT | |

---

## 10. Accessibility checklist (WCAG 2.2 AA)

Basis: WCAG 2.2, W3C Recommendation (first published 5 October 2023; current edition dated 12 December 2024): https://www.w3.org/TR/WCAG22/ ; new criteria: https://www.w3.org/WAI/standards-guidelines/wcag/new-in-22/ . Level AA requires all A and AA criteria. 4.1.1 Parsing is removed in 2.2. This checklist is the design-level view; the M7 audit (NFR-060) tests every criterion.

| SC | Level | LogicProof design rule | Check |
|---|---|---|---|
| 1.1.1 Non-text content | A | Glyphs next to text are `aria-hidden`; standalone icons have labels; graph SVG has `role="img"` + summary; LAD/FBD drawings have the text summary of changes | Automated + manual |
| 1.3.1 Info and relationships | A | Real tables, headings, lists, `<nav>` landmarks; tree uses ARIA tree; form fields have labels | Automated + SR test |
| 1.3.2 Meaningful sequence | A | DOM order = reading order in three-pane layout (tree → main → verdict panel) | Manual |
| 1.3.3 Sensory characteristics | A | Instructions never say "the orange badge" or "on the right" alone | Copy review |
| 1.3.4 Orientation | AA | No orientation lock | Manual |
| 1.3.5 Identify input purpose | AA | `autocomplete` on login/re-auth fields | Automated |
| 1.4.1 Use of colour | A | Four channels per state (§2.3) | Greyscale screenshot review |
| 1.4.3 Contrast (minimum) | AA | ≥ 4.5:1 text, ≥ 3:1 large text (§2) | Token CI test (Appendix A) |
| 1.4.4 Resize text | AA | rem units; 200% zoom without loss | Manual |
| 1.4.10 Reflow | AA | 320 CSS px without horizontal page scroll; data tables, diffs and graph may scroll in 2D (exception) | Manual |
| 1.4.11 Non-text contrast | AA | Control borders `border-strong` ≥ 3:1; graph strokes `solid` ≥ 3:1; focus ring ≥ 3:1 | Token CI test |
| 1.4.12 Text spacing | AA | No fixed heights on text containers | Bookmarklet test |
| 1.4.13 Content on hover or focus | AA | Tooltips dismissible (Esc), hoverable, persistent | Manual |
| 2.1.1 Keyboard | A | Everything, incl. graph and LAD diff elements | Manual |
| 2.1.2 No keyboard trap | A | Dialogs trap focus intentionally and release on close | Manual |
| 2.1.4 Character key shortcuts | A | Single-key shortcuts can be turned off/remapped; inactive in text fields | Manual |
| 2.2.1 Timing adjustable | A | Session expiry warns ≥ 2 min before and allows extension; typed reasons are preserved | Manual |
| 2.3.1 Three flashes | A | No flashing | Design review |
| 2.4.1 Bypass blocks | A | "Skip to main content"; landmarks | Automated |
| 2.4.2 Page titled | A | `CR-0042 · Change review · LogicProof` | Automated |
| 2.4.3 Focus order | A | Logical; dialogs return focus to trigger | Manual |
| 2.4.4 Link purpose | A | Hop links have full accessible names ("Open FB_SetupMode line 42") | SR test |
| 2.4.5 Multiple ways | AA | Navigation + search + command palette | Design review |
| 2.4.6 Headings and labels | AA | Descriptive headings per panel | Copy review |
| 2.4.7 Focus visible | AA | 2 px ring + 2 px offset, never removed | Automated + manual |
| **2.4.11 Focus not obscured (minimum)** | AA (new) | Sticky headers/footers and the verdict panel never fully cover the focused element; `scroll-padding` equals sticky header height | Manual |
| **2.5.7 Dragging movements** | AA (new) | Graph pan/zoom, file drop and column resize have non-drag alternatives (buttons, arrow keys, file picker) | Manual |
| **2.5.8 Target size (minimum)** | AA (new) | ≥ 24 × 24 CSS px or spacing exception | Automated (axe) + manual |
| 2.5.1–2.5.4 Pointer gestures, cancellation, label in name, motion actuation | A | No path gestures; actions on up-event; visible label is part of accessible name | Manual |
| 3.1.1 / 3.1.2 Language of page / parts | A / AA | `lang` on `<html>`; `lang` on embedded other-language content (e.g. German PLC comments in EN UI) | Automated |
| 3.2.1 / 3.2.2 On focus / on input | A | No context change on focus; filters apply without moving focus | Manual |
| 3.2.3 / 3.2.4 Consistent navigation / identification | AA | Same nav order; same glyph = same meaning everywhere | Design review |
| **3.2.6 Consistent help** | A (new) | Help link and "Keyboard shortcuts" in the same place (top bar) on every screen | Design review |
| 3.3.1 / 3.3.3 Error identification / suggestion | A / AA | Inline error + error summary; message says how to fix | Copy review |
| 3.3.2 Labels or instructions | A | Every field labelled; mandatory marked with text "(required)" | Automated |
| 3.3.4 Error prevention (legal, financial, data) | AA | Approvals, releases and serial re-assignments are reviewable before submit, confirmed, and reversible by a new record (never silently) | Design review |
| **3.3.7 Redundant entry** | A (new) | Change reason, ticket and requester entered once and reused in the record, release and pack | Design review |
| **3.3.8 Accessible authentication (minimum)** | AA (new) | Re-auth for approval allows paste and password managers; SSO and security-key options; no puzzles or character-position prompts | Manual |
| 4.1.2 Name, role, value | A | Radix primitives + custom widgets follow ARIA APG patterns | SR test (NVDA + Firefox, JAWS + Chrome, VoiceOver + Safari) |
| 4.1.3 Status messages | AA | Analysis progress/completion, copy confirmations, save confirmations via live regions | SR test |

Additional product rules (beyond AA): screen-reader-first table view for the graph (FR-055); greyscale print of evidence packs remains understandable; `forced-colors` mode supported.

---

## 11. Wording and tone guide

### 11.1 Voice
Plain, precise, calm, respectful of expertise. Like a careful colleague writing in a review: short sentences, concrete nouns, no marketing, no exclamation marks, no emojis, no blame.

### 11.2 Claims we never make (FR-070, NFR-081)
LogicProof **flags**, **suggests**, **shows evidence**, **records**. It never certifies, guarantees, accepts, approves, validates or declares compliance. Acceptance and approval are acts of named people.

| Never (EN) | Never (DE) | Use instead (EN) | Use instead (DE) |
|---|---|---|---|
| certified, certifies | zertifiziert | "evidence for your acceptance procedure" | "Nachweis für Ihr Abnahmeverfahren" |
| guaranteed, ensures, proves safe | garantiert, stellt sicher | "flags", "no path found from any change" | "markiert", "kein Pfad von einer Änderung gefunden" |
| accepted by LogicProof / LogicProof accepts | von LogicProof abgenommen | "approved by M. Example (Safety approver)" | "freigegeben von M. Example (Freigebende/r)" |
| compliant, conformity confirmed | konform, Konformität bestätigt | "supports Annex III §1.1.9 documentation (see mapping)" | "unterstützt die Dokumentation zu Anhang III Nr. 1.1.9" |
| safe / unsafe change | sichere / unsichere Änderung | "affects SF-03" / "no path to SF-01" | "betrifft SF-03" / "kein Pfad zu SF-01" |
| validated (about our analysis output) | validiert | "analysed", "checked against rule set 2026.4" | "analysiert", "gegen Regelsatz 2026.4 geprüft" |
| no impact | keine Auswirkung | "not affected: no dependence path from any change" | "nicht betroffen: kein Abhängigkeitspfad von einer Änderung" |
| AI found | KI hat erkannt | "rule R-012 flags" | "Regel R-012 markiert" |

Exceptions: quoted regulation text and the fixed disclaimer, as in FR-070.

### 11.3 Patterns
- **Verdict sentences** state the verdict, the reason and the evidence: "SF-05 is affected: change C1 reaches output Q_Drive_SS1 through 4 hops."
- **Not affected** always carries its reason: "Not affected: no path from any change to the outputs of SF-01." (Recital (26) rationale; PRD proof point 3.)
- **Unknown** always says what blocked the analysis and what the engineer can do: "Unknown: the slice passes through know-how-protected block FB_TwoHand_Lib, whose input changed. Review manually or provide an unprotected export."
- **Suggestions** are labelled as such: "Suggested test", "Suggested mapping (confidence: medium, rule M-03 name match)".
- **Buttons**: verb + object, sentence case ("Mark as reviewed", "Export evidence pack"). No "OK", "Yes/No" in confirms.
- **Errors**: what happened, what it means, what to do next. No "Oops", no "invalid input".
- **Numbers**: "2 of 5 safety functions reviewed", not "40%".
- **People**: always name + role ("A. Example, Safety approver").
- **Time**: absolute ISO 8601 with time zone in records; relative times ("3 h ago") only as secondary text in lists.
- **Disclaimer** (fixed, PRD §8.3 H) appears on the review screen footer, the approval dialog (short form) and every export.

---

## 12. Third-party licences (verified 2026-12-15)

| Item | Licence | Copyright line (as published) | URL |
|---|---|---|---|
| Inter (font) | SIL OFL 1.1 | "Copyright (c) 2016 The Inter Project Authors" | https://github.com/rsms/inter/blob/master/LICENSE.txt |
| JetBrains Mono (font) | SIL OFL 1.1 | "Copyright 2020 The JetBrains Mono Project Authors" | https://github.com/JetBrains/JetBrainsMono/blob/master/OFL.txt |
| React | MIT | "Copyright (c) Meta Platforms, Inc. and affiliates." | https://github.com/facebook/react/blob/main/LICENSE |
| Tailwind CSS | MIT | "Copyright (c) Tailwind Labs, Inc." | https://github.com/tailwindlabs/tailwindcss/blob/main/LICENSE |
| Radix UI Primitives | MIT | "Copyright (c) 2022 WorkOS" | https://github.com/radix-ui/primitives/blob/main/LICENSE |
| shadcn/ui (pattern source; code copied into repo) | MIT | "Copyright (c) 2023 shadcn" | https://github.com/shadcn-ui/ui/blob/main/LICENSE.md |
| Lucide (generic UI icons, optional) | ISC; icons derived from Feather are MIT | "Copyright (c) 2026 Lucide Icons and Contributors"; Feather part "Copyright (c) 2013-present Cole Bemis" | https://github.com/lucide-icons/lucide/blob/main/LICENSE |

React, Tailwind CSS, Radix UI, shadcn/ui and Lucide are on the POLICIES_DRAFT §2.1 allow-list ("permissive-only dependencies", ADR-0001 §4; NFR-091). The two OFL 1.1 fonts are **not** on that list and wait for L-38 (§3.1). MIT/ISC require the copyright and permission notice in copies; shadcn/ui-style copied components keep the MIT notice in a header comment. The verdict and diff glyphs are LogicProof's own SVGs (not from an icon set) so their shapes stay under our control. The graph layout library is chosen in ADR-0008 (React Flow + dagre, MIT; elkjs only if L-37 allows it). The table virtualisation library is not chosen yet and needs a licence check at intake.

---

## 13. Open design questions
| ID | Question | How to resolve |
|---|---|---|
| UX-Q01 | Is the three-pane review layout (tree · content · verdict panel) workable on typical engineering laptops (1366–1920 px)? | Pilot usability test (NFR-061, ≥ 3 engineers) |
| UX-Q02 | Do engineers want the LAD/FBD diff in the vendor's exact visual idiom or a simplified one? | Show both in concierge sessions |
| UX-Q03 | Compact density as default for P1/P2? | Pilot preference |
| UX-Q04 | Minimum reason length for approval (15 characters proposed) | Pilot + FS advisor |
| UX-Q05 | Should "Unknown" block submission until dispositioned (like vendor-compare differences)? | FS advisor; founder |
| UX-Q06 | Are the hop labels ("same scan / next scan / other task") understood without training? | Think-aloud test |
| UX-Q07 | German shortcut keys on DE keyboard layouts | Testers with DE layouts |
| UX-Q08 | Is "Unbekannt" (lead decision; was "Unbestimmt") the right DE term for *unknown*? | Native safety engineer |
| UX-Q09 | Print/PDF styling of evidence packs (greyscale, PDF/A) | Phase 2 evidence-pack spec |
| UX-Q10 | Per-safety-function owners (F-045, Could): how to show required approvers per SF | After v1 |
| UX-Q11 | "Freigabe" ambiguity (approval vs release) and the DE glossary terms marked WT | Native safety engineer review |

---

## Appendix A — Contrast and colour-vision check script

Run with `python3 -I check_tokens.py`. It reproduces the ratios in §2 and the ΔE values in §2.4. Phase 3 should turn it into a CI test that reads the token file directly.

```python
import math, itertools
def hx(h): h = h.lstrip('#'); return [int(h[i:i+2], 16) / 255 for i in (0, 2, 4)]
def lin(c): return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
def lum(h): r, g, b = (lin(c) for c in hx(h)); return 0.2126*r + 0.7152*g + 0.0722*b
def ratio(a, b):
    la, lb = sorted((lum(a), lum(b)), reverse=True); return (la + 0.05) / (lb + 0.05)
# Machado, Oliveira & Fernandes (2009), severity 1.0, applied in linear RGB
M = {'prot': [[0.152286, 1.052583, -0.204868], [0.114503, 0.786281, 0.099216], [-0.003882, -0.048116, 1.051998]],
     'deut': [[0.367322, 0.860646, -0.227968], [0.280085, 0.672501, 0.047413], [-0.011820, 0.042940, 0.968881]],
     'trit': [[1.255528, -0.076749, -0.178779], [-0.078411, 0.930809, 0.147602], [0.004733, 0.691367, 0.303900]]}
def sim(h, k):
    v = [lin(c) for c in hx(h)]
    return v if k == 'none' else [min(1, max(0, sum(M[k][i][j] * v[j] for j in range(3)))) for i in range(3)]
def lab(v):  # linear sRGB -> CIELAB (D65)
    r, g, b = v
    X = (0.4124*r + 0.3576*g + 0.1805*b) / 0.95047; Y = 0.2126*r + 0.7152*g + 0.0722*b
    Z = (0.0193*r + 0.1192*g + 0.9505*b) / 1.08883
    f = lambda t: t ** (1/3) if t > 0.008856 else 7.787*t + 16/116
    return (116*f(Y) - 16, 500*(f(X) - f(Y)), 200*(f(Y) - f(Z)))
def dE(a, b, k): return math.dist(lab(sim(a, k)), lab(sim(b, k)))

light = {'affected': '#C76A00', 'notaff': '#7D90A6', 'unknown': '#8E2F74',
         'added': '#1A9A70', 'removed': '#A8232D', 'changed': '#2F74D0'}
print('affected fg on surface', round(ratio('#9A4A00', '#FFFFFF'), 2))
for grp in (['affected', 'notaff', 'unknown'], ['added', 'removed', 'changed']):
    for a, b in itertools.combinations(grp, 2):
        print(a, b, {k: round(dE(light[a], light[b], k), 1) for k in ('none', 'prot', 'deut', 'trit')})
```
