# ADR-0035: Reports and rendering (lp-i18n, lp-render, lp-report); PDF deferred

- **Status:** Accepted (v1 build-out, reports and rendering work package)
- **Date:** 2026-12-16
- **Deciders:** reports-and-rendering agent, under the founder's delegation of v1 build-out
  decisions (ADR-0021). Item 5 (PDF) needs the founder's or counsel's answer to L-46 before
  it can change.
- **Related:** ADR-0017 (Fluent i18n), ADR-0020 (HTML and PDF via Typst), ADR-0029
  (analyzer boundary: the server parses no vendor files), PRD §8.3 and §9.2, FR-041,
  FR-050–FR-056, FR-060, FR-069, FR-070, NFR-051, NFR-060; design notes
  `crates/lp-i18n/DESIGN_NOTES.md` (I18N-xx), `crates/lp-render/DESIGN_NOTES.md` (RD-xx),
  `crates/lp-report/DESIGN_NOTES.md` (RP-xx); user guide `docs/user-guide/reports.md`.

## Context

The change impact record (PRD §8.3) must be readable by people who do not run LogicProof, in
EN or DE, and must be reproducible from its inputs. Rendered LAD/FBD diffs (FR-051) are needed
in the UI and in the report. ADR-0020 chose self-contained HTML plus PDF via Typst. That
choice was conditional on spike S-10 confirming that Typst can be embedded and that PDFs are
reproducible. The three crates were documented skeletons until now.

## Decisions

1. **One message source.** `lp-i18n` embeds the shared `locales/{en,de}/*.ftl` files (the web
   app reads the same files) with `fluent-bundle` 0.16 and `unic-langid` 0.9; both pass
   `just deny`. Results carry message ids and arguments, never sentences. The crate reads no
   host locale, clock or environment, and uses no bidi isolation marks (I18N-01..05).
2. **Rendering happens after hashing.** The analysis output hashes are computed first. The
   report JSON (`logicproof.report/1`) has no language. Its SHA-256 is the *report hash*,
   which every rendering (HTML EN/DE, SARIF, web views) prints. A language choice or a
   translation fix therefore changes neither an analysis hash nor the report hash. A test
   proves this (RP-04). The report hash does change with the template or renderer version;
   both are recorded in the JSON. `ANALYSIS_VERSION` is unchanged: no analysis output changed.
3. **SVG from the IR, marked by shape and text.** `lp-render` draws the L2 graph of all three
   front ends (SimaticML, SIMATIC SD, L5X) with integer coordinates and in a stable order. The
   output is byte-identical, which golden tests and a property test check. Changed, added and
   removed elements each get a frame style, a badge shape and a text label; colour is an extra
   cue only (FR-051). SCL/ST text gets a Myers line diff with intra-line highlights, `-`/`+`
   prefixes and `[-…-]`/`{+…+}` markers. Every view comes with table rows as the text
   alternative (WCAG 2.2 AA). The marks are a presentation diff. The analysis change list
   stays authoritative (RD-01, RD-06).
4. **Report forms.**
   - **HTML:** one file, with inline CSS and SVG. It contains no script, no external
     resources and no hyperlinks out, and a CSP meta element blocks loads. It is
     print-friendly (A4). It states on the first screen that LogicProof is decision support.
   - **JSON:** canonical (RFC 8785 via `lp-canon`), with a published schema at
     `schemas/report/report-1.schema.json`. `rule_checks` (FR-041) and `dispositions`
     (FR-052) are optional fields now, so producers can be added later without a schema
     break.
   - **SARIF 2.1.0:** only fields checked in the OASIS standard. Verdict kinds are `review`
     (affected), `open` (unknown, never `pass`) and `pass` (not affected). There is no
     `level`, and no `rules` array until §3.49 is checked (RP-05).
   - **Regulation mapping:** five verbatim quotes that were verified in our research. A role
     line and a "still required" line go with each quote. The Siemens §11.10 step 1 text is
     shown as a paraphrase marked UNVERIFIED (RP-07).
5. **PDF is not available in v1 (deferred; ADR-0020's PDF part is suspended, not reversed).**
   `--format pdf` and `?format=pdf` give a documented "not available" error (CLI exit 2, API
   501 `report.pdf-unavailable`). The documented workaround is to print the HTML to PDF. The
   evaluation:
   - `typst` 0.15.1 and `typst-pdf` 0.15.1 were checked with `cargo deny check` against the
     repository's `deny.toml`, in a scratch project (2026-12-16).
   - **Licences rejected:**
     - `psm` 0.1.32 (`Apache-2.0 WITH LLVM-exception`; via `stacker` ← `typst-eval`);
     - `biblatex` 0.12.0 (`0BSD OR CC0-1.0`; via `hayagriva`).
   - **Advisories:**
     - RUSTSEC-2024-0320 (`yaml-rust`, unmaintained);
     - RUSTSEC-2024-0436 (`paste`, unmaintained);
     - RUSTSEC-2024-0449 (`unsafe-libyaml`);
     - RUSTSEC-2025-0141 (`bincode`, unmaintained);
     - RUSTSEC-2026-0192 (`ttf-parser`);
     - RUSTSEC-2026-0206 (`rustybuzz`);
     - RUSTSEC-2026-0194 and RUSTSEC-2026-0195, two vulnerabilities in `quick-xml` 0.38.4
       (via `citationberg` 0.7.0 ← `hayagriva`).
   - **Fonts:** Typst needs bundled fonts. OFL fonts wait on L-38. The licence of the Go
     fonts (BSD-3-Clause, as commonly stated) is `UNVERIFIED`.
   - **Not measured:** binary size, and PDF byte-reproducibility (fixed document dates).
   - Per the project rule, `deny.toml` is **not** widened. The question is recorded as
     **L-46** in `docs/legal/OPEN_QUESTIONS.md`.
   - Two other routes were not taken:
     - calling a Typst CLI binary as a subprocess (ADR-0020's fallback) would ship the same
       dependency tree, so the licence and advisory findings stay the same;
     - headless Chromium was rejected in ADR-0020.
6. **Where diagrams come from.** The CLI (`logicproof report --old --new`, `logicproof
   render`) can ingest the project folders, so CLI reports contain the LAD/FBD diagrams. The
   server parses no vendor files (ADR-0029). Its report endpoint
   (`GET …/analyses/{aid}/report`) and the web page "Rendered changes" therefore show text
   diffs of the changed element values, with a table alternative. The endpoint uses the same
   role check as reading the analysis. Before use, it verifies the stored record and approval
   with the server key, and it audits downloads as `export`.

## Consequences

- Reports, CLI output and web views share one renderer and one message set. EN and DE are
  checked for the same message ids.
- No new network access, telemetry, scripts or fonts are loaded, in any form.
- Until L-46 is answered, auditors receive HTML (printable to PDF by the customer), JSON and
  SARIF. NFR-051's PDF/A candidate is open.
- Server-side diagrams need a follow-up: the analyzer would emit drawn networks or views
  with the result (a schema change to the job output, owned by the analyzer work package).

## Alternatives considered

- **Building PDF directly with a low-level PDF crate** (ADR-0020 option C): we would have to
  write the layout engine ourselves, and the candidate crates were not evaluated against
  `just deny`. Not pursued in this package.
- **Colour-only diff marks:** rejected by FR-051 and WCAG 1.4.1.
- **Embedding the SVG in the web page as inline markup:** this needs
  `dangerouslySetInnerHTML`, which the web lint forbids. The page uses an `<img>` with a
  `data:` URL and a table alternative instead.

## Sources

- OASIS, *Static Analysis Results Interchange Format (SARIF) Version 2.1.0*, OASIS Standard,
  https://docs.oasis-open.org/sarif/sarif/v2.1.0/os/sarif-v2.1.0-os.html (accessed
  2026-12-16): §3.8, §3.11.2, §3.13.2–§3.13.4, §3.14.6, §3.18.2, §3.19.8, §3.19.13, §3.27.5,
  §3.27.9–§3.27.12, §3.30.2, §3.30.5.
- E. W. Myers, "An O(ND) Difference Algorithm and Its Variations", *Algorithmica* 1 (1986)
  251–266 (algorithm as commonly described; the paper was not re-read for this ADR).
- Typst: https://github.com/typst/typst (Apache-2.0; accessed 2026-12-15 for ADR-0020).
  Dependency findings come from `cargo deny check` output on 2026-12-16 (RustSec advisory
  database as fetched by cargo-deny that day).
