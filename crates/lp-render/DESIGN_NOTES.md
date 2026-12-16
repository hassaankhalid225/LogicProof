# lp-render design notes

`lp-render` draws LAD/FBD networks from the L2 graph of `lp-ir` as SVG. It also draws the old
and new version of a network side by side, and SCL/ST text as a line diff. The same SVG is
used by the HTML report (`lp-report`), `logicproof render` and the web diff page (through
`lp-report` views). Requirements: FR-051 (rendered diffs, marks not by colour alone), FR-069
(human-readable logic) and NFR-060 (WCAG 2.2 AA). Decisions are RD-xx; the cross-crate
decision is ADR-0035. Every fixture is SYNTHETIC (self-authored SimaticML, SIMATIC SD and
L5X files from this repository's tests), not a customer export.

## Public API

```rust
pub const RENDER_VERSION: &str = "lp-render/1";
pub enum Side { Old, New }
pub enum Mark { Unchanged, Changed, Added, Removed }        // as_str(), label_id()
pub struct Row { side: Option<Side>, element, kind, detail, mark }
pub struct View { title, desc, svg, rows: Vec<Row>, note: Option<String> }  // svg_inline()
pub fn render_network(&Network, unit, Lang, id) -> Result<View, RenderError>;
pub fn render_network_diff(Option<&Network>, Option<&Network>, unit, net_no, Lang, id)
    -> Result<View, RenderError>;
pub fn render_text_diff(old: &str, new: &str, name, Lang, id) -> Result<View, RenderError>;
pub mod text { TextDiff, LineRow, Seg, intra(), MAX_EDITS }
pub mod graph { Model, Layout, layout(), marks() }
pub mod svg { escape(), clip(), Svg }
```

## Decisions

**RD-01 Presentation only.** Nothing this crate produces is hashed into an analysis result.
The marks are a *presentation* diff of what is drawn (RD-06). They are not the semantic diff
of `lp-diff`, and they do not decide whether a change is safety-relevant. When both versions
exist but the drawing shows no difference, `View.note` says so
(`render-diff-no-visual`). This happens, for example, when the analysis names a network as
changed but only something that is not drawn changed. Callers show that note next to the
view. The SVG is a review aid and is not the vendor editor's view. Element positions follow our own
layout, not the editor's.

**RD-02 Deterministic bytes.** The SVG writer (`svg.rs`) works as follows:

- integer coordinates only;
- attributes in the order given;
- text escaped (`& < > " '`; control characters other than tab, newline and carriage return
  become U+FFFD);
- no clock, environment, randomness or hash-map iteration.

Element ids are derived from the caller's id, reduced to ASCII letters, digits and `-`.
Fonts are named (`DejaVu Sans Mono, Consolas, monospace`) and never embedded or fetched. The
bytes are therefore identical everywhere, though glyph shapes depend on the viewer. The
golden tests (`tests/golden.rs`) compare the bytes. The property test
`rendering_is_a_pure_function_of_its_input` renders arbitrary graphs twice and checks that
the bytes are equal.

**RD-03 Element model.** `graph::Model::of_network` reads `GraphL2` (nodes with named pins,
hyperedge wires). It produces elements with a shape, a title, an instance, input/output pins
(operands, rail, negation, peer elements) and wires. SimaticML `FlgNet`, SIMATIC SD rungs and
L5X RLL rungs all arrive as L2, so one drawing code covers all three. The shapes:

- In LAD, contacts are drawn with `P`/`N` for edges and a slash for normally closed (negated
  operand or `XIO`). Coils carry `S`/`R`/`L`/`U`. Other instructions are boxes.
- In FBD every instruction is a box.
- Calls of user blocks and jump labels have their own shapes.
- Vendor node keys are kept for identity but never shown.

**RD-04 Layout.** Layering uses the longest path from the rail or from elements without
inputs (relaxation, at most n rounds, so a cycle cannot loop). Within each column, elements
are ordered by the barycentre of their predecessors' ranks. The barycentre is compared as an
exact fraction, with no floating point. Elements without predecessors come first, and ties
are broken by document order. Element height grows with the number of pins. Inputs are drawn first and outputs below
them, so long operand texts never overlap. Texts are clipped with `…` at fixed widths
(`LABEL_CHARS`, `TITLE_CHARS`); the table alternative holds the full text.

**RD-05 Marks by shape and text, not colour alone (FR-051).** Every marked element gets
three cues:

- a frame style;
- a badge shape;
- a text label from Fluent (`render-mark-*`).

Each mark looks like this:

| Mark | Frame | Badge | Label |
|---|---|---|---|
| changed | dashed `7 4`, 3 px | diamond | "changed" / "geändert" |
| added | solid, 3 px | circle with plus | "added" / "hinzugefügt" |
| removed | dotted `2 3`, 3 px | circle with cross | "removed" / "entfernt" |

Colour (amber, green, red) is an extra cue only. A legend with the same badges is drawn under
every diff.

**RD-06 Presentation diff.** `graph::marks` compares two element models in three passes:

1. Elements with equal *signatures* are unchanged. The signature covers shape, title,
   instance, and every pin's name, rail, negation, operands and peer titles; it contains no
   vendor keys. Matching is in document order.
2. Remaining elements of the same *class* (shape family and title) are paired in document
   order as "changed".
3. All other elements are "removed" (old) or "added" (new).

This is a greedy, deterministic pairing. It can pair a different instance of the same
instruction than a person would. The analysis verdicts never depend on it.

**RD-07 Accessibility.** Each SVG has `role="img"`, `aria-labelledby` pointing at its `<title>`
and `<desc>`, and a localised title and description. Every view also carries `rows`: one per
element (element number, kind, operands and connections, mark) or one per text line (line
number, the text with markers). Callers show these as a table, which is the WCAG text
alternative. HTML reports place it under each diagram, and the web diff page shows it as
"Table view". No information is only in the picture.

**RD-08 SCL/ST line diff.** `text::TextDiff` works as follows:

- It uses Myers' O((N+M)D) shortest edit script (Myers 1986). A fixed tie rule puts deletion
  before insertion.
- Above `MAX_EDITS` = 1000 edits, the differing middle is shown as one replaced block, so
  time and memory stay bounded.
  `View.note` then says so (`render-text-coarse`).
- Within a replaced block, the k-th removed line is paired with the k-th added line for
  intra-line highlighting (RD-09).

Line numbers start at 1. Each row is unchanged, changed (pair), removed or added.
`text_diff_is_pure_and_complete` checks the result: every old and every new line appears
exactly once, in order.

**RD-09 Intra-line highlights with text markers.** `text::intra` splits lines into tokens:
identifier-like runs, whitespace runs and single other characters. It compares the tokens
with a longest common subsequence, capped at 400 tokens per line pair; above the cap the
whole line is marked. Changed runs are marked three ways, so that the marks are readable
without colour:

- in SVG, by an underline and a background;
- in plain text (`TextDiff::to_marked_text`, the table alternative and HTML `<pre>`), by
  `[-…-]` and `{+…+}`;
- by `-`/`+` line prefixes.

## Tests

- 17 tests in `src/` (`tests.rs`, `text.rs`, `svg.rs`, `access.rs`), 2 of them property tests.
- 3 golden tests (`tests/golden.rs`, 8 golden SVGs: SimaticML LAD/FBD, SIMATIC SD LAD,
  L5X RLL, an EN and a DE side-by-side diff).
- To re-bless after a deliberate drawing change: `LP_BLESS=1 cargo test -p lp-render --test
  golden`. Bump `RENDER_VERSION` when the drawing changes.

## Open points

- STL/AWL and SFC networks are not drawn. They are shown as a short message ("no drawing for
  this content") and stay listed in the table.
- The layout is not the editor's layout. Very wide networks give wide SVGs; the HTML report
  and the web page scroll them horizontally.
- PDF output (ADR-0020) would reuse these SVGs; it is blocked (ADR-0035, L-46).
