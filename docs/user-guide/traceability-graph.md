# Traceability graph of a safety function

The traceability graph shows how one safety function is built in the PLC program:

- which sensors and other value sources feed it,
- which program blocks compute it,
- which actuators it drives.

It also shows where a change of the analysed version reaches it. LogicProof flags these paths
as evidence for your review; it is decision support, and a qualified person decides.

Background: ADR-0039 (`docs/decisions/ADR-0039-traceability-graph.md`).

## Open it

1. Open a change analysis.
2. Under **Safety functions**, each function has a **Traceability graph** link.
3. The graph page shows:
   - the function's verdict and the rule that gave it,
   - a legend,
   - the graph,
   - the change path, element by element,
   - unchanged blocks that lie on a change path.

## How to read it

The graph is read left to right:

| Column | What | Shape |
|---|---|---|
| Sensors and sources | Sensors and inputs from the safety-function register or that the function reads | Rounded |
| | External writes (HMI, communication), start values at restart, clock, values never written | Dashed |
| Program blocks | Standard blocks | Rectangle |
| | F-blocks | Double border and **F** |
| | Protected blocks (content not visible) and code that was not analysed | Hatched with a lock |
| | Several unaffected blocks in a row | Stacked, collapsed into one "n elements" node; the members are listed in the details |
| Actuators | Outputs of the function | Pointed |

Marks on the elements and connections:

| Mark | Meaning |
|---|---|
| ▲ **Affected**, thick solid line | A change reaches the function's outputs through it on a path that is not widened. |
| ? **Unknown**, dashed line and hatching | Only a widened (over-approximated) path connects it to a change, or the block's content is not visible. The analysis cannot rule it out. Treat it like *Affected* until you have checked it. |
| Thin line, no mark | Not on a change path. |
| Number in a circle | Step of the change path (the same steps as the evidence path on the analysis page). |
| Dotted outline and **~** | The element was changed. |
| **unchanged · affected** | The block was not edited but lies on a change path; it can need re-testing too. |
| **call** on a connection | The block calls the other block. |

Changes in the *old* and *new* versions are shown in one graph. The details of an element list
the versions it exists in.

## Keyboard and screen readers

- **Tab** moves into the graph. Each element is one button; the graph is one tab stop.
- **Arrow keys** move between elements:
  - left and right go to the neighbouring column, preferring a connected element,
  - up and down move within a column,
  - **Home** and **End** go to the first and last element.
- **Enter** or **Space** shows the element's details next to the graph: kind, impact and its
  reason, marks, changes, members and connections.
- **X** (or the **Table** button) switches to the table view. It lists every element and every
  connection with the same words as the graph. Press **X** again for the graph.
- Every element's name states its kind, impact, path step and marks, so nothing depends on
  colour. The page works in light and dark themes, in English and German.

## Limits

- The graph is derived from the impact report of the analysis and names it by its hash (shown
  at the bottom of the page). It is not part of the signed record. The record binds the
  impact report and its evidence paths.
- Analyses stored before the graph existed show "This analysis has no traceability graphs".
  Run the analysis again.
- Large functions give large graphs. There is no zoom yet; use the table view or scroll the
  graph region.
- Very large graphs are cut for display: the page shows at most 250 elements and 1,000
  connections. A warning then says how many elements and connections are shown, and how many
  affected, unknown and not-impacted ones are hidden. Elements that are evidence (affected,
  steps of the change path, changed, unchanged but affected, declared in the register) are
  always shown, even above the limit. Hidden unknown elements still need your review: download
  the analysis result (JSON), which holds every graph whole (ADR-0045).
