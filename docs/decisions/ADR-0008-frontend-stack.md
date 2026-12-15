# ADR-0008: Frontend stack

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-040, F-044; FR-050, FR-051, FR-055, FR-082; NFR-004, NFR-030, NFR-060, NFR-061, NFR-070; ARCHITECTURE §13.2; `docs/product/DESIGN_SYSTEM.md`

## Context

The web app is a data-dense review tool for expert engineers: change summaries, rendered LAD/FBD diffs, SCL diffs, evidence paths, traceability graphs, approval flows, audit views (master prompt §10). Constraints:
- served by `lp-server` on-prem; **no CDN, no external fonts or scripts** (NFR-030; strict CSP);
- WCAG 2.2 AA: keyboard operation, no colour-only meaning, table alternatives for graphs (NFR-060, FR-055);
- English and German (NFR-070);
- permissive licences only (POLICIES §2.1).

## Options

### Application framework
| Option | Pros | Cons |
|---|---|---|
| **React + Vite SPA** (both MIT) | Static files served by the Rust server; no Node.js at runtime; simple CSP; large ecosystem | Client-side routing and data fetching must be chosen (TanStack Router/Query, MIT) |
| **Meta-framework (Next.js, TanStack Start, Remix)** | SSR, file routing | Needs a Node.js server process at runtime or a static export that loses most benefits; SSR brings little for an authenticated LAN app; more moving parts in an air-gapped install |

### Component system
| Option | Pros | Cons |
|---|---|---|
| **shadcn/ui** (MIT) on **Base UI** primitives (MIT) + Tailwind | Components copied into our repo (we own and can audit them); accessible primitives; Base UI is shadcn/ui's default for new projects since July 2026, Radix "still fully supported" | Upstream fixes do not flow automatically into copied components |
| shadcn/ui on Radix | Same as above; very widespread | Community reports slower Radix maintenance (signal, not proof); new shadcn/ui work defaults to Base UI |
| A full design-system library (MUI, Mantine, …) | Fast start | Harder to make dense and calm to our design tokens; larger bundles |

### Graph visualisation
| Option | Licence | Notes |
|---|---|---|
| **React Flow (`@xyflow/react`) + dagre** | MIT + MIT | React Flow shows a small attribution link by default; removing it is "a support expectation rather than a legal requirement" per the README. dagre: only the `@dagrejs` package is receiving updates |
| React Flow + ELK (`elkjs`) | MIT + **EPL-2.0** | Better layered layout for large graphs, but EPL-2.0 needs owner + counsel approval (POLICIES §2.2) → new question **L-37** |
| Own SVG renderer in Rust (`lp-render`) | ours | Used for LAD/FBD networks anyway (ladder/FBD layout is a grid, not a general graph) |

### Code and diff viewer
| Option | Licence | Notes |
|---|---|---|
| **CodeMirror 6** + `@codemirror/merge` (split and unified merge views) | MIT | Website states it "works well with screen readers and keyboard-only users"; modular; small. Development is hosted at code.haverbeke.berlin; the GitHub `codemirror/dev` repo is archived and points there |
| Monaco editor | MIT | Rich diff editor, but README: not supported in mobile browsers; language services need web workers; heavier bundle |

## Decision

- **React + TypeScript (strict) + Vite SPA**, built at release time and embedded in / served by `lp-server`.
- **TanStack Router** (MIT) and **TanStack Query**; API client generated from the committed OpenAPI document.
- **shadcn/ui with Base UI primitives + Tailwind**, themed with tokens from `DESIGN_SYSTEM.md`; dark and light themes.
- **React Flow + dagre** for the safety-function traceability graph and evidence-path views; ELK only if L-37 is answered positively. Every graph has an equivalent table view (FR-055).
- **LAD/FBD rendering and diffs: SVG from `lp-render`** (Rust), the same SVG used in PDF/HTML reports, with interactive overlays in React. Changed elements are marked by shape + text label (FR-051).
- **CodeMirror 6** with `@codemirror/merge` for SCL/ST diffs (read-only).
- **Fluent** for UI strings (`@fluent/react`; ADR-0017).
- Biome (MIT/Apache-2.0) for lint/format; Vitest and Playwright for tests (licences re-checked at intake).
- All fonts and icons are bundled; CSP `default-src 'self'`.

## Consequences

- No Node.js in production images; the SPA is static files.
- We own the component code (copied shadcn/ui), so accessibility fixes are in our hands; a quarterly upstream diff is a maintenance task.
- One renderer for LAD/FBD in UI and reports avoids "the PDF shows something else than the screen".
- dagre layouts can be weaker for very large graphs; the UI therefore shows per-SF subgraphs and evidence paths, not the whole project graph.
- React Flow attribution: keep it, or remove it and consider a Pro subscription (founder choice; not a licence issue).

## Sources (accessed 2026-12-15)
- Vite: https://github.com/vitejs/vite (MIT). TanStack Router: https://github.com/TanStack/router (MIT).
- shadcn/ui: https://github.com/shadcn-ui/ui (MIT); https://ui.shadcn.com/docs/changelog/2026-07-base-ui-default ("New projects now use Base UI by default. Radix is still fully supported."). Base UI: https://github.com/mui/base-ui (MIT).
- React Flow: https://github.com/xyflow/xyflow (MIT; attribution note). dagre: https://github.com/dagrejs/dagre (MIT). elkjs licence: https://raw.githubusercontent.com/kieler/elkjs/master/LICENSE.md (EPL-2.0).
- CodeMirror: https://codemirror.net/ (MIT; accessibility statement; development on code.haverbeke.berlin); https://github.com/codemirror/dev (archived, moved); `@codemirror/merge` MIT: https://www.npmjs.com/package/@codemirror/merge.
- Monaco: https://github.com/microsoft/monaco-editor (MIT; mobile not supported; web workers).
- Biome: https://github.com/biomejs/biome (MIT/Apache-2.0).
