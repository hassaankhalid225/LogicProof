# ADR-0020: Report rendering: self-contained HTML and PDF via Typst

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-050, F-051, F-057; FR-051, FR-060, FR-069; NFR-051 (PDF/A as candidate), NFR-060; ARCHITECTURE §12.6

## Context

Change impact records and release packs need human-readable HTML and PDF in EN or DE, readable without LogicProof for at least 10 years (NFR-051 names PDF/A as a candidate). Reports contain tables, evidence paths and rendered LAD/FBD networks. Rendering must work offline inside the analyzer (no browser download, no network). The PDF must show the same diagrams as the UI.

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. Typst (Apache-2.0), driven from Rust** | Rust-native, offline, fast; supports PDF/A (1b … 4e) and PDF/UA-1; good typography for tables; templates are text and reviewable | Embedding Typst as a library (vs CLI) and fixing document dates for byte-reproducible PDFs need confirmation (spike S-10) |
| B. Headless Chromium (HTML → PDF) | Same HTML as screen | Large browser binary in the image, larger attack surface, sandboxing complexity, version drift; PDF/A not native |
| C. Low-level PDF library | Full control | Layout engine is ours to write |
| D. LaTeX | Mature | Large toolchain; licences vary by package; slow |

## Decision

- **PDF: Typst**, invoked by `lp-report` in the analyzer. Default target **PDF/A-2b**; PDF/A-3 (embedding the signed JSON in the PDF) and PDF/UA-1 evaluated in S-10. Fonts bundled (licences checked at intake; OFL-1.1 fonts are not on the POLICIES §2.1 list, so they wait for L-38 or we choose fonts under allowed licences).
- **HTML:** one self-contained file per record: inline CSS and SVG, no JavaScript needed, no external resources.
- **Diagrams:** SVG from `lp-render` (Rust), used by HTML, PDF and the web UI.
- **Status of renderings:** PDF and HTML are hashed and listed in the signed manifest **after** rendering; they are not part of the analysis output hash. Byte-identical re-rendering is a goal (S-10), not a requirement.

## Consequences

- No browser in server images; the analyzer stays small.
- Report templates are versioned with the product; the template version is printed in each report.
- If Typst cannot be embedded cleanly, we call the Typst CLI binary as a subprocess inside the analyzer (same licence, same isolation).

## Sources (accessed 2026-12-15)
- Typst: https://github.com/typst/typst (Apache-2.0).
- Typst PDF export: https://typst.app/docs/reference/pdf/ (PDF/A-1b, 1a, 2b, 2u, 2a, 3b, 3u, 3a, 4, 4f, 4e; PDF/UA-1).
