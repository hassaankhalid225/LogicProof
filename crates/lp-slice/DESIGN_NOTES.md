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
pub mod feeder { pub fn trace(&ScanDg) -> FeederTrace; }
```

`SliceReport` holds: direction, seeds, unmatched criterion locations, node counts per tier,
ops with their best tier and source references, flag counts on edges inside the slice (`W`,
`M`, `K` reasons), widened nodes with reasons, value sources (inputs, external writers split
by writability, undefined temps, `Top`, clock, outputs), witness paths, the `ci+refine`
outcome, and the node set (`node_set()`, `ops_at(tier)`). `to_value()` is canonical JSON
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
`unmerged` (`K` allowed), `unwidened` (`K`, `M` allowed), `all` (anything). Tiers are four
filtered BFS runs; nesting `fine ⊆ unmerged ⊆ unwidened ⊆ all` is a property test. In M5
terms (§g.3): an element reached on `unwidened` or better is "affected"; reached only on
`all` it is "unknown" (missing information). The report never drops an `all`-tier node.

**S-04 Interprocedural modes (§d.3, ADR-0021 D-08).** `ci` and `is` slice their own graph.
`ci+refine` (default) slices `ci`; if any op is reached only at the `unwidened` tier (its
membership depends on an `M` edge), it slices `is`, checks AN-03 (`π(ops_is) ⊆ ops_ci`) and
returns the `is` report; if AN-03 fails (an internal error) it keeps the larger `ci` report and
says so (`refine.projection_ok = false`). The decision uses op tiers only (`op_tiers`); the
full report (witness tree, sources) is built once, for the graph whose slice is returned. Graphs are built once per `Slicer` and reused for all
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
path to any node on demand. *Deviation:* node index instead of NID for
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

## Deviations (summary)

| Spec | Here | Why |
|---|---|---|
| §c.2 `Obs(l)` node | seeds = all defs of overlapping locations | same node set, no extra node |
| §d.1 / §k one pass with k-bit vectors for all criteria | one BFS per criterion and tier | simple; time measured in SPIKE_S03.md |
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
