# ADR-0039: Safety-function traceability graph (model, placement, own SVG layout)

- **Status:** Accepted (traceability-graph engineer, v1 build-out); decision 6 deviates from
  ADR-0008 and is flagged for the founder (see "Open for the founder")
- **Date:** 2026-12-16
- **Deciders:** traceability-graph engineer, under the founder's delegation of gate decisions
  (ADR-0021)
- **Related:** PRD FR-055, F-044, NFR-060, NFR-070; master prompt §10 ("visual safety-function
  traceability graph (sensor → logic → actuator) with highlighted impacted paths");
  DESIGN_SYSTEM.md §7.3–§7.5; ADR-0008 (web stack), ADR-0029 (no vendor parsing in the
  server); `crates/lp-impact/DESIGN_NOTES.md` IM-23; `crates/lp-pipeline/DESIGN_NOTES.md`;
  `services/api/DESIGN_NOTES.md` API-18; `apps/web/DESIGN_NOTES.md` WEB-15;
  `schemas/trace/logicproof.trace-1.schema.json`

## Context

The analysis page shows a verdict per safety function and one evidence path as text. FR-055
asks for a graph from sensors through logic to actuators with the impacted paths highlighted,
and NFR-060 asks for an equivalent table, keyboard use and no meaning carried by colour alone.
The dependence graph (`lp-graph` ScanDg) has one node per operation, parameter, link, pre/post
and hub. A press-sized project already has hundreds of nodes per function slice, which no
reviewer can read.

## Decisions

1. **Granularity: one element per block (POU), per register input and per register output.**
   - Data edges between elements are found by contracting the slice through the nodes that
     are not elements.
   - Call glue (parameter/link nodes, resolved call ops) is credited to the calling block, and
     a caller→callee edge with `call: true` keeps the call visible.
   - Start values, external writes of unknown writability (A-07), the clock, undefined values
     and unknown code (top) are elements of their own. Widening therefore stays visible and is
     never hidden in a block.
   - Old-version ids go through `changes.renames`, so one element shows both versions.
2. **Collapse.** At least 3 plain blocks in a row become one "n elements" node that lists its
   members. Plain means: same kind and versions, one predecessor and one successor, no impact,
   no change, not on a path, not declared, not widened. The change path is never collapsed.
3. **Impact.**
   - *Affected*: in the unwidened forward slice of the change *and* the unwidened backward
     slice of the function.
   - *Unknown*: in both widened slices, or an invisible unit under V4.
   - *None*: everything else.
   - Every impacted element and edge carries its basis. A not-affected function has no
     impacted element, and unknown is never shown as none.
   - Every line of the report's evidence path (and of every unchanged-affected path) is mapped
     to an element and marked `on_path`. A test checks this for every function.
4. **Placement: computed in `lp_impact::impact()`, outside the impact report.**
   - The graphs are built where slices and paths exist, and stored on `ImpactReport::trace`.
   - They are not part of `to_value()` or `hash()`, so the impact hash, binding, records and
     approvals are unchanged. There is **no `ANALYSIS_VERSION` bump**.
   - `lp-pipeline` adds `trace` and `trace_hash` to the result document. These members are
     additive; `verify` does not compare result documents.
   - The analyzer job therefore computes the graphs, and lp-server only reads JSON from the
     stored result (ADR-0029).
   - Results stored before this change have no `trace` member, and the endpoint answers
     `404 trace.not-available`.
5. **Endpoint.** `GET /api/v1/projects/{pid}/analyses/{aid}/trace/{sf}` gives the access of
   reading the analysis and is not audited (as that read is not). It answers the function's
   graph with `schema`, `analysis_version`, `impact_hash`, `trace_hash` and `result_sha256`.
6. **Own deterministic SVG layout instead of React Flow + dagre (deviation from ADR-0008).**
   - Columns: sources, longest-path layers of the blocks over data edges (cycles broken by a
     DFS in server order), actuators.
   - Rows are ordered by one barycentre sweep, with ties in server order.
   - About 300 lines of TypeScript, no new dependency, nothing to pass through `just deny` /
     `just web-licenses`, and no attribution link.
   - The positions are a pure function of the graph (Vitest).
   - The trade-off: no zoom, pan or edge routing around nodes. Edges are curves, and
     right-to-left edges (next scan) are loops below the nodes.
   - Per-function graphs are small after decision 1. If pilots show graphs that are too large
     to read, React Flow + dagre (MIT) remains the fallback, as ADR-0008 planned.
7. **Accessibility (NFR-060).**
   - Every node is a button with a name that starts with its visible lines (WCAG 2.5.3) and
     states kind, impact, path step and marks.
   - The graph has one tab stop, arrow keys move between nodes, Enter or Space shows details
     in a live region, and the focus ring uses `--lp-focus`.
   - Impact is shown by line style + glyph + text: affected is a thick solid line with ▲,
     unknown is dashed and hatched with ?.
   - A table view (button or `X`) lists every node and edge with the same words. Vitest and
     Playwright check that the table and the SVG hold the same ids.
   - axe (WCAG 2.2 AA tags) finds no violations in EN/DE × light/dark, in graph and table
     view.

## Consequences

- Result documents grow. For the press example, `trace` is 13.7 KB of canonical JSON, and the
  result document grows from about 4.8 KB to 18.5 KB. A cap on the size of graphs is not
  set; see "Residual risks".
- `trace` is not signed and not bound in a record. The record binds the impact report, which
  the graph is derived from (and names by `impact_hash`). A reviewer who needs bound evidence
  uses the evidence path of the record. The graph is a view of it.
- Node ids contain canonical location JSON (`out:{"root":…}`). The web app never puts them
  into DOM ids or URLs; it uses positional DOM ids.

## Residual risks

- Very large slices (hundreds of blocks in one function) give wide or tall SVGs. There is no
  zoom or limit yet. Not measured on the 159k-op scale project (UNVERIFIED how large its
  per-function graphs are).
- No pass with a real screen reader yet (as for the rest of the app,
  `docs/user-guide/ACCESSIBILITY_REVIEW.md`).

## Open for the founder

- Accept the deviation from ADR-0008 (own layout, no React Flow) for v1, or ask for React
  Flow + dagre now.
- Whether the graph should become bound evidence (part of the record) later. That needs a
  record schema version and verifier support.
