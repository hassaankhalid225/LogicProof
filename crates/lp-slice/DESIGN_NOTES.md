# lp-slice design notes (M4, spike S-03)

`lp-slice` slices the ScanDG of `lp-graph` (`docs/architecture/ANALYSIS_SPEC.md` §c, §d, §e,
§g.5). Decisions are S-xx with spec references; deviations and open questions at the end. The
S-03 verdict and measurements are in `SPIKE_S03.md` (kept here because `docs/` was outside
this task).

## Public API (stable for lp-safety, lp-cli and later M5)

```rust
pub struct Criterion { pub id: String, pub locations: Vec<Location> /* sorted, dedup */, pub kind: CriterionKind }
pub enum CriterionKind { SafetyOutput, SafetyInput, StandardTagReadBySafety, SafetyDomainOutput }
pub enum SliceMode { Ci, Is, CiRefine /* default, ADR-0021 D-08 */ }
impl Slicer<'_> {
    pub fn new(model, catalog, mode, &GraphOptions, criteria: &[Criterion]) -> Self;
    pub fn graph(&mut self, Mode) -> Result<&ScanDg, GraphError>;   // built once, lazily
    pub fn slice(&mut self, &Criterion) -> Result<SliceReport, GraphError>;
}
pub fn seeds(&ScanDg, &Criterion) -> Seeds;  pub fn direction(CriterionKind) -> Direction;
pub fn op_tiers(&ScanDg, &Criterion) -> BTreeMap<OpRef, Tier>;
pub mod feeder { pub fn trace(&ScanDg) -> FeederTrace;
    impl Feeders { pub fn new(&ScanDg) -> Self; pub fn incomplete(&self) -> &[String];  // S-14
        pub fn len(&self) -> usize; pub fn entries(&self, &ScanDg) -> impl Iterator<Item = FeederEntry>; }
    pub fn render_text_head(usize, &[String]) -> String;  // FeederEntry::{to_value, render_text}
}
impl WitnessTree { pub fn new(..) -> Self; pub fn new_for(.., targets: &BTreeSet<u32>) -> Self; }
// S-10, for M5 reports (lp-diff / lp-impact):
pub struct Incompleteness { pub top: bool, pub contributors: Vec<Contributor> /* sorted */ }
impl Incompleteness {
    pub fn of_graph(&ScanDg) -> Self;               // the whole project (graph)
    pub fn of_nodes(&ScanDg, &BitSet) -> Self;      // a slice: SliceReport::incompleteness
    pub fn w_edges(&ScanDg) -> Vec<u32>;            // S-12: the `W` edges, once per graph
    pub fn of_nodes_in(&ScanDg, &BitSet, &[u32]) -> Self; // = of_nodes with w_edges given
    pub fn is_complete(&self) -> bool;  pub fn of_kind(&self, ContributorKind) -> impl Iterator;
    pub fn counts(&self) -> Vec<(ContributorKind, usize)>;  pub fn headline(&self) -> String;
    pub fn to_value(&self) -> Value;  pub fn render_text(&self, indent: &str) -> String;
}
pub struct Contributor { pub kind: ContributorKind, pub reason: String, pub op: OpRef,
    pub location: String, pub unit_name: String, pub source: Vec<String>, pub writes_top: bool,
    pub elements: Vec<String> /* S-15 */ }
impl Contributor { pub fn render_line(&self) -> String; }   // one text line (slice, impact)
pub enum ContributorKind { UnresolvedCall, VariableIndex, Opaque, UnknownTarget,
    UndefinedTemp, UnknownCaller, Other }   // as_str(): "unresolved-call", "variable-index", …
```

`SliceReport` holds: direction, seeds, unmatched criterion locations, node counts per tier,
ops with their best tier and source references, flag counts on edges inside the slice (`W`,
`M`, `K` reasons), widened nodes with reasons, value sources (inputs, external writers split
by writability, undefined temps, `Top`, clock, outputs), witness paths, the `ci+refine`
outcome, the incompleteness summary (S-10), and the node set (`node_set()`, `ops_at(tier)`). `to_value()` is canonical JSON
(`lp-canon`); `render_text()` is the CLI text form.

## Decisions

**S-01 Criterion ownership.** `lp-slice` owns `Criterion`/`CriterionKind` with exactly the
shape `lp-safety` defined (id, sorted/dedup `lp_ir::Location`s, kind incl.
`SafetyDomainOutput`). `lp-safety` re-exports them (`pub use lp_slice::{Criterion,
CriterionKind}`); `lp-slice` does not depend on `lp-safety`. Kind spellings
(`safety-output`, `safety-input`, `standard-tag-read-by-safety`, `safety-domain-output`) and
`Criterion::to_value()` are part of the canonical output.

**S-02 Seeds per kind (§c.2).**
- `SafetyOutput` (K1) and `SafetyDomainOutput` (K2): every definition of an overlapping
  location — also killed ones, which is the `Obs(l)` rule of §c.2 without an extra node —
  plus `Post(l, κ)` of every context and `Out(l)` for process-image outputs. Backward.
- `SafetyInput`: `In(l)`, `Ext(l)`, `Pre(l, κ)` of every context and every read of an
  overlapping location. Forward (what a safety input can influence). Witnesses go to outputs.
- `StandardTagReadBySafety` (K4): see S-06. Backward.
- Seeds through an overlap with an `M` flag start at the `unwidened` tier, with a `W` flag at
  `all` (e.g. a criterion on `"Door1".ok` in `ci` overlaps `InstT(Door).ok`).

**S-03 Slices and tiers (§d.1, §d.2, §g.2).** A slice is worklist reachability over all edge
kinds (FR-030) on the folded graph, i.e. the closure over unboundedly many scans (§d.2).
Each node also gets the best *tier* on which it is reached: `fine` (no flags, no widened node),
`unmerged` (`K` allowed), `unwidened` (`K`, `M` allowed), `all` (anything). Tiers are computed in one bucketed pass (S-11), equal to four filtered
reachability runs (`reach(…, tier)`, a property test); nesting
`fine ⊆ unmerged ⊆ unwidened ⊆ all` is a property test. In M5
terms (§g.3): an element reached on `unwidened` or better is "affected"; reached only on
`all` it is "unknown" (missing information). The report never drops an `all`-tier node.

**S-04 Interprocedural modes (§d.3, ADR-0021 D-08).** `ci` and `is` slice their own graph.
`ci+refine` (default) slices `ci`; if any op is reached only at the `unwidened` tier (its
membership depends on an `M` edge), it slices `is`, checks AN-03 (`π(ops_is) ⊆ ops_ci`) and
returns the `is` report; if AN-03 fails (an internal error) it keeps the larger `ci` report and
says so (`refine.projection_ok = false`). The decision uses op tiers only; seeds and tiers of
the `ci` and `is` slices are computed once and reused for the report (S-11), and the full
report (witness tree, sources) is built once, for the graph whose slice is returned. Graphs are built once per `Slicer` and reused for all
criteria. Refinement is per criterion, as §d.3 says ("for each function whose ci verdict
depends on an M edge").

**S-05 Witness paths (§g.5, D-11).** Multi-source Dijkstra from all seeds with cost vector
`(w, x, ns, m, k, ext, hops)` per §g.5 (`ns` also for `DO`, `ext` for `E`/`R`), priority
`(cost, node index)`, ties to the smaller node index, so paths are unique. One run per
criterion gives a path to every reached node. Hub-to-hub hops cost nothing extra so a hub path
counts and renders as one `X` hop. Targets in the report: backward → inputs, *writable*
external writers, widened nodes; forward → outputs, widened nodes. Writability-unknown
external writers are listed without a path: without HMI facts every global is one, and a
rendered path per source cost gigabytes at scale (SPIKE_S03.md); `WitnessTree::path` gives a
path to any node on demand. The report's tree stops once every target is settled
(`WitnessTree::new_for`); paths and costs to the targets equal those of the full search
(Dijkstra settles in cost order; property test). *Deviation:* node index instead of NID for
ties (lp-graph G-02); only one graph version (the two-version search of §g.5 is M5).

**S-06 Feeder trace seeds at the value, not the op (§e).** §e defines
`Feed(b) = Back(G, K4(b))` with `K4(b)` the F-unit read ops of `b`. Seeding at the read op
pulls in the op's *other* operands (e.g. for `"Q" := "b" AND "x"`, `x` would be a feeder of
`b`). We seed at the sources of the in-edges that carry `b` (or an overlapping location, or
`Top`) into the F-unit read (`value_sources_at_reads`), and append the read op to each witness
(`--read--> op`). This is a refinement of the letter of §e that matches its intent ("tags
evaluated in the safety program" and their writers); the K4 criterion kind uses the same
seeding. Writers are ops (and `Param` defs) outside F-units that define a location in the
feeder; the seeds themselves are not reported as writers.

**S-07 Caller-local actuals (open question from lp-safety; decision).** Standard data can
reach an F-unit as the actual of a call parameter from a standard unit, and the actual may be
caller-local (a temp, an FC formal) with no global location. Decision: criteria stay
frame-free (`lp_ir::Location` only; no frame-qualified location form). The feeder trace adds
one *parameter boundary* entry per `Ai(c, p)` of a standard frame calling an F-unit frame,
seeded at that `Ai` node. Rationale: §c.3 defines `B` over leaf locations read by F-unit ops,
and §d slices from node sets; a parameter node is exactly the node set, and a frame-qualified
location would leak frame numbering (not stable across versions, §j) into the criterion
interface. `lp-safety`'s K4 set can keep excluding caller-local actuals; the feeder trace
covers them.

**S-08 AN-02.** If any F-unit node reads `Top`, the feeder trace is marked incomplete with
the reason (`FeederTrace::incomplete`).

**S-09 Determinism (§j).** Node sets are bitsets over the canonically ordered graph; every
list is sorted; reports serialise through `lp-canon`. Tested: same project twice, reversed
file order (`o35_*`), random programs (`deterministic`), CLI text and JSON twice.

**S-10 Incompleteness summary (ADR-0024 condition 3a, slice side).** A flooded slice must say
*why* once, not mark every element "unknown" without a reason. `Incompleteness::of_nodes`
lists, for a node set, one `Contributor` per op, reason and location (elements of one
variable-index access grouped, S-15), from:
- widened code nodes (their widen reasons): calls of missing blocks / non-code units →
  `unresolved-call`; `opaque:pointer-target` → `unknown-target`; other opaque ops, bodies and
  unverified instructions → `opaque` (`top` and `undefined-temp` widenings are the hubs
  themselves and are not listed);
- `W` edges inside the set that do not touch the `Top`/`Undef` hubs, attributed to their code
  end (source first): `variable-index` and `unknown-address` overlaps carry the overlapping
  location; pointer and unresolved-symbol accesses, undefined temps, unknown callers and the
  rest of the closed `W` list map to their kind (`Other` for the remainder).
Edges at the `Top` hubs are not listed one by one (every read would be a contributor):
`top = true` says the hubs are in the set, and a contributor that writes `Top` is marked
`writes_top`. Contributors are keyed by op (frame-free), so `ci`, `is` and `ci+refine` list
the same ops for the same elements; sorted by `(kind, reason, op, location)`; the output is
canonical JSON (`"incompleteness"` in `SliceReport::to_value`) or text (printed only when
the slice is incomplete). `of_graph` is the project-level summary (`logicproof slice` prints
its headline once). The summary explains; it removes nothing from a slice and changes no
tier. Tests: `tests/incomplete.rs` (missing block and variable index listed once with
source lines; clean slice complete; project summary deterministic and mode-independent).

**S-11 Performance at scale (2026-12-16, ADR-0024 condition 4).** Profiled on the 2,000-POU
synthetic run (numbers in `SPIKE_S03.md` §7). Changes, all output-preserving (report, graph
and feeder digests equal before/after on three generated projects in all modes):
- tiers in one pass: per level (`fine` … `all`) a bucket of nodes; a node is expanded once
  at its best tier, an edge/node pushes the successor to `min(level, edge tier, node tier)`.
  Equal to the four filtered runs (property test `tiers_equal_nested_reach_and_…`).
- `ci+refine` reuses the `ci` and `is` seeds and tiers for the report instead of slicing
  again; op tiers are keyed by integer op slots (`ScanDg::op_slot`) and the AN-03 check
  merges sorted slot lists instead of building `OpRef` sets.
- edge-flag tiers and witness costs are computed once per interned flag set, widened/hub
  tests use bit sets on the graph; witness search stops at the last target (S-05).
- No parallelism: output order and hashes never depend on scheduling.

**S-12 `W` edges once per graph (2026-12-16; ADR-0046).** `Incompleteness::of_nodes` scanned
every edge of the graph per call; lp-impact calls it per function and version (V3 summary).
`w_edges(g)` lists the `W` edges once and `of_nodes_in(g, nodes, &w)` scans only those;
`of_nodes` is `of_nodes_in` with `w_edges` computed in place. Unit test
`of_nodes_in_equals_the_scan_of_every_edge` compares it with the all-edges loop on 64 node
sets per mode of a SYNTHETIC program.

**S-13 `ci+refine` with an `is` graph over the size limit (2026-12-18; ADR-0059).** The
`Slicer` remembers a refused `is` graph (`GraphError::TooLarge`) and does not build it again.
A criterion that needs refinement then keeps its `ci` slice, with `refine.triggered = true`,
`is_ops = 0` and `refine.is_refused = true` (JSON key `is_refused` written only when true, so
outputs below the limit are unchanged; text "is graph over the size limit
(analysis.max_counted_nodes), ci slice kept"); `logicproof slice` counts it as a finding (exit
1), like an AN-03 fallback. `is` mode returns the error. Tests: `tests/size_limit.rs`, property
`size_limit_refuses_or_changes_nothing` (the limited `ci+refine` result is the refined one or
exactly the `ci` slice).

Since ADR-0060 the limit (and the AN-04 clone budget) is set by the caller; `logicproof
slice` names values other than the defaults in its output (lp-cli CLI-09). The slicer itself
is unchanged.

**S-14 Feeder trace written entry by entry (2026-12-18; ADR-0061).** `slice --feeders`
built the whole `FeederTrace` (every upstream writer of every boundary location with its
witness path), then its `Value` tree, then one output string: about six times the output in
memory. The trace grows with the project (SYNTHETIC S-03 `LP_BENCH_REPS=4`: 105 entries,
5.5 GB of JSON), so the command aborted at 7.7 GB under an 8 GB limit (ADR-0059 lead decision
7). `Feeders::new(g)` now computes only the AN-02 reasons and the boundary list;
`Feeders::entries(g)` yields the entries in trace order, each computed when asked, and
`lp-cli` writes each one (canonical JSON of `FeederEntry::to_value`, or its text) and drops it
before the next. `trace(g)` is `Feeders::new(g)` collected, so the trace, its JSON and its text
are unchanged; the streamed CLI output is byte-equal to the collected document
(`streamed_json_equals_the_collected_document`, `streamed_feeder_text_equals_the_collected_trace`
in lp-cli) and to the binary before the change on the inputs where that one completes
(ADR-0061 table). Peak memory is the graph plus the largest entry. The size of the output
itself is not changed (open question 4).

**S-15 Elements of a variable-index access, one contributor (2026-12-18; ADR-0061,
`lp-analysis/8`).** Since lp-graph G-23 an access of a variable-index location `W` also
accesses each element location (*piece*) of `W` the program uses, and every edge of a piece
carries `W(variable-index)` with the piece as its location. S-10 then listed one contributor
per piece and op: on SYNTHETIC S-03 (`LP_BENCH_REPS=4`) 43,904 variable-index contributors in
the impact JSON, which grew 18.9 → 24.7 MB with unchanged verdicts and counts (ADR-0058 lead
decision 4). Now a contributor whose location is a piece `C` is listed under `W` when the
edge's end at the op accesses `W` on the same side: for an op, branch or parameter node, the
node defines `W` (`ScanDg::defs_of(W)`) when it is the edge's source, or uses `W`
(`uses_of(W)`) when it is the edge's target (the expansion added the piece access to that
step); for a linkage node `Ai/Ao(C)` of a call, a linkage node of `W` at the same call and
direction. The contributor
then has `location = W` and `elements` = every such piece whose flagged edge is in the set,
in location order (`Location` order, frame-free, so `a[2]` before `a[10]`; then display form).
A piece belongs to several `W` only for nested selectors (`a[*]` and `a[*].x` both own
`a[3].x`); the owner is the first `W` the node accesses in display order. A piece the op
accesses by itself on that side keeps its own location and no elements: `"ARR".a[2] := …`,
whose edge into another op's piece use is flagged and attributed to its source, and likewise
the write of `"ARR".a[5] := "ARR".a[#k]` (the step uses `W` but does not define it). Contributors stay keyed by `(kind, reason, op,
location, unit, source, writes_top)`, so `counts` (distinct ops per kind), `headline`, `top`
and the verdicts are unchanged; JSON `elements` is written only when non-empty, so every other
contributor keeps its bytes. Text: `[kind] unit nN/opM reason W (n elements: C1, C2) …`
(`Contributor::render_line`, also used by lp-impact's `why widened` block). Measured on S-03:
47,824 → 11,956 contributors, impact JSON 24.7 → 18.1 MB (ADR-0061). Tests: unit property
`grouping_elements_loses_nothing` (64 node sets per mode on a SYNTHETIC program with block,
callee, linkage and struct-array accesses: every per-element contributor is in the grouped
list as itself, as a group's `W` or as one of its elements, and every element comes from a
per-element contributor; counts, `top` and headline equal; at least two locations grouped),
`tests/incomplete.rs` `elements_of_a_variable_index_access_are_one_contributor` (block write,
callee write, the call's linkage, a plain element write, a reader with plain and
variable-index reads of the same array; ci, is and ci+refine give the same
text; a step with a variable-index read and a plain element write has two contributors).
Mutations caught: grouping off (property: nothing grouped), owner check removed (the plain
write is grouped).

## Deviations (summary)

| Spec | Here | Why |
|---|---|---|
| §c.2 `Obs(l)` node | seeds = all defs of overlapping locations | same node set, no extra node |
| §d.1 / §k one pass with k-bit vectors for all criteria | one bucketed pass per criterion for all four tiers (S-11) | per-criterion reports and witnesses; 200+ s headroom at scale (SPIKE_S03.md §7) |
| §e `K4(b)` = read ops | value sources at the read ops (S-06) | avoids other operands as false feeders |
| §g.5 NID ties, two versions | node index ties, one version | lp-graph G-02; diff is M5 |
| §e.3 RC-01…RC-06 | not here | rule checks belong to `lp-rules` |

## Not in scope here (later milestones)

Verdicts (§g.3), diff and change seeds (§f), unchanged-but-affected (§g.4), revalidation
scope (§h), vendor reconciliation (§i). The S-03 evaluation therefore uses the proxy
"the labelled statement has an op in `Slice(SF)`" for "flagged" (see SPIKE_S03.md).

## Open questions

1. Should forward slices (`SafetyInput`) be part of the M5 verdict, or only an exploration
   aid? §c.2 defines only backward criteria (K1–K4).
2. Tier semantics for `K`: is a `K`-only path "affected" or its own class? Today `K` is
   allowed from the `unmerged` tier up, so it counts as affected.
3. The flood from one unresolved call (`Top` read + write, lp-graph G-14) makes every
   neutral element "unknown" in the generated projects. Mitigation needs facts (user- or
   agent-confirmed interface-only behaviour of a missing/opaque block, S-04); not decided here.
   Reports now name the cause once (S-10); the flood itself is unchanged (sound by design).
4. The feeder trace gives a full witness path per upstream writer, so its size is about
   entries × writers × path length (S-03 `LP_BENCH_REPS=4`: 5.5 GB of JSON, 105 entries of
   about 50 MB). S-14 bounds the memory, not the output. A bounded form (for example one
   witness per writer unit, or witnesses only on request) changes results and needs its own
   decision (ADR-0061 open question).
