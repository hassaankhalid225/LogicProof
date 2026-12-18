# lp-graph design notes (M4, spike S-03)

`lp-graph` builds the ScanDG of `docs/architecture/ANALYSIS_SPEC.md` §b from a linked
`lp_model::ProjectModel`. This file records decisions (G-xx) with spec references, deviations
from the spec, assumptions about vendor semantics that are `UNVERIFIED`, and open questions.
Measurements are in `crates/lp-slice/SPIKE_S03.md`.

## Shape

- `frames.rs`: frames (analysed copies of unit bodies) for `ci` and `is` (§d.3), contexts
  (task OBs, F-runtime groups, `$unscheduled`), the clone budget (AN-04).
- `steps.rs`: per op, a list of *steps* (node, uses, defs, fixed in-edges). An op has one
  primary `Op`/`Br` node plus `Param` (`Ai`/`Ao` per pin) and `Link` (`Ai`/`Ao` per implicit
  global) nodes at call sites.
- `build.rs`: REF/MOD, linkage, reaching definitions per frame, control dependence, entry
  and exit values, next-scan, process image, restart, cross-task hubs, `Top` hubs, external
  writers, invariants, canonical numbering.
- `graph.rs`: node/edge/flag types, closed `W` list, interned flag sets, CSR adjacency.
- `loc.rs`: location table (global storage or frame-local), classification (I/O, persistent,
  external writability), overlaps (prefix and instance-root overlaps).
- `bitset.rs`: own fixed-size bitset (no new dependency; POLICIES_DRAFT §2.1).

## Decisions

**G-01 Folded graph, one pass per frame (§b.3, §d.2).** Reaching definitions run per frame
over the frame's segments (networks, CFG blocks of SCL/ST, partial graph networks). The graph
is folded: `Post(l) → Pre(l)` (`NS`) closes the scan loop, so plain reachability equals the
unbounded unrolled closure (§d.2 claim). No iteration over scans.

**G-02 Nodes are numbered by a canonical key, not by insertion order (§j, D-01).** After
construction, nodes are sorted by their `NodeKind` key (frame, network ordinal, op index, pin,
location id, context) and edges by `(src, dst, kind, flags, rule)`. Frame and location ids are
themselves assigned in canonical model order (SIK-sorted units, sorted locations). *Deviation:*
§d.1 says "node indices are assigned in NID order (IR-27)". The key order is a total order
derived from the same canonical inputs, so results are deterministic and file-order
independent (tested: `lp-slice` `o35_*`, property `deterministic`), but indices are not NID
ranks. `ScanDg::digest()` hashes the canonical dump.

**G-03 Edges are never dropped for missing information (§b.2, FR-014).** Opaque ops, unknown
or unverified catalogue entries, unresolved callees/symbols, direction-unknown pins, pointer
targets (`Top`), variable indices (`AnyElem`), undefined temps and unknown callers all *add*
edges with a `W(reason)` from the closed list (`WReason::ALL`, b.11-3). Widened nodes carry
their reasons.

**G-04 Must-definitions (§b.4).** A definition kills only if: the op's guard is constant TRUE,
the target is a concrete leaf (no `AnyElem`/`Whole`/`Top`), the op is ordered with respect to
the other definitions of its segment (IR-23: unordered ops in one graph network get `DO`
edges and never kill), and `GraphOptions::kills` is on. `kills = false` gives a superset
graph (property test "more edges never shrink").

**G-05 Per-context `Pre`/`Post` (§b.1, §b.7, §b.8).** *Deviation:* §b.1 has `Pre(l)`/`Post(l)`
without a context. Here they are `Pre(l, κ)`/`Post(l, κ)` per activation context (task or
F-runtime group). Reason: with global `Pre/Post`, a value written in task T1 reached a read in
T2 through `Post(l) → NS → Pre(l)`, so witnesses showed "next scan" for what is a cross-task
flow (`X`). With per-context nodes, `NS` connects only `Post(l, κ) → Pre(l, κ)`, cross-task
flow goes only through hubs (`X`), `In(l) → Pre(l, κ)` and `Init(l) → Pre(l, κ)` exist per
context, and startup exits (`R`) go to `Pre(l, κ)` of every context. Reachability is
unchanged in what it covers (every cross-task pair is still connected by AN-01 hubs); the
explanation is more accurate (oracles O-12, O-23 check one `X` hop).

**G-06 Cross-task hubs (§b.7, AN-01).** Only when the device has at least two contexts, only
for global (non-frame-local) locations, and only for ops' own steps (linkage steps are
excluded: they are copies of the callee's accesses, which have their own steps in the callee
frame's contexts). Hubs: def → `Hub(l, κ1, out)` → `Hub(l, κ2, in)` → read, for κ1 ≠ κ2,
ignoring kills (A-01). Overlapping locations connect through the overlap table.

**G-07 REF/MOD and linkage (§b.6).** REF/MOD per frame are the global locations accessed by
name, closed over callees by Tarjan SCCs (callees first; recursion handled as one SCC). At
each call site: `Link Ai(c, g)` for `g ∈ REF ∪ MOD` (inserted at the call's `link_at`
position), `Link Ao(c, g)` for `g ∈ MOD`; `P` edges `Link Ai → Fi`, `Fo → Link Ao`,
`Param Ai → Fi(formal)`, `Fo(formal) → Param Ao`. The call op controls its parameter and
linkage nodes (`C`, rule `b.5 call-en`). In `ci`, `P` edges of a callee with more than one
call site carry `M(shared-call-sites)`.

**G-08 FB parameters are instance storage.** A `Param Ai` of an FB call defines
`inst_base(callee).p`: `InstT(F).p` in `ci`, the concrete instance member in `is`. Reads of
instance outputs after the call read that storage (IR §6.7). Parameter passing per vendor and
type is `UNVERIFIED` (IR-19, IQ-6): every binding is copy-in/copy-out plus a may-alias between
formal and actual (G-09), which only adds dependences.

**G-09 IR-19 aliasing (formal ↔ actual).** A pre-pass records, per frame and formal, the
global actuals bound at each call site (`IN_OUT` of FBs and FCs; FC `VAR_INPUT`/`VAR_OUTPUT`
bound to a location). A use/def of the formal also uses/defines each such actual (plus the
formal's path suffix); with several call sites those uses/defs carry `M(shared-formal)`.
*Decision (S-03):* such alias-only globals are linked (`Link Ai/Ao`) **only at the call sites
that bind them** (copy-out `Link Ao` only where the bound formal is one the callee writes). At other sites they are merge artefacts with no real flow, and linking them
at every site made linkage quadratic in call sites (574k nodes at 200 POUs in the first scale
run). A binding caller accesses the actual by name, so the global still enters REF/MOD of
every frame above it. Oracle O-22 checks that the other site stays out of the precise tier;
cross-task hub edges of alias accesses carry `M(shared-formal)`.

**G-10 Merged instances in `ci` (§d.3).** For an FB type `F` with more than one instance (or
an array of instances), every instance member is resolved to the merged storage `InstT(F)`
in `ci`: `"Door1".ok` read in a caller and `#ok` inside `F` are the same location
(`Builder::canonical`, applied repeatedly for nested multi-instances). Rules on that storage:
- accesses from a frame that is not a frame of `F` (callers, other FBs) are *weak updates*:
  a definition kills and also uses the old value, and every data edge on it carries
  `M(merged-instances)` (except between the steps of one call);
- cross-task hub edges on it and `NS` edges on it carry `M(merged-instances)`;
- in `is` nothing is canonicalised: each clone has its concrete instance storage.

*History (S-03 scale runs):* (1) call-step definitions of `InstT(F)` were first "never a kill",
which made def→use edges quadratic in the call sites of `F` per frame; (2) concrete instance
members were first kept and overlapped `InstT(F)`, which made entry-value edges
`Pre("Inst_j".x) → Link Ai(InstT(F).x)` quadratic in (instances × call sites): 12.7M edges at
159k ops. (3) A property test (`ci` precise ops ⊆ `is` ops) then found hub edges on merged
storage and on IR-19 alias accesses without `M` flags, i.e. a "precise" `ci` path that `is`
does not have; fixed by flagging them. The current form is linear and passes 1,500 random
programs per property.

**G-11 Control dependence (§b.5).** Post-dominators over each segment's CFG (SCL/ST),
in-segment branches, zones (`Br` → every op in the zone), and the call op over its parameter
and linkage nodes. Branch nodes read their condition with `D` edges and control dependent ops
with `C` edges (oracle O-14 negative case: no control flow back from a branch body).

**G-12 Entry values (§b.4, §b.9).** Entry definitions exist for every location of the frame's
universe and are materialized lazily as nodes only when used: `Pre(l, κ)` for root-like frames
(task roots, F-runtime group main blocks, external-unknown callers) and globals; `Fi(u, l)` for
callees; `Undef(κ)` for upward-exposed temp reads unless `temps_initialized` (Siemens temp
initialisation is `UNVERIFIED`, §b.9); frames with unknown callers get `W(unknown-caller)`.
Exit values go to `Post(l, κ)` (task roots) or `Fo(u, l)` (callees).

**G-13 Process image, restart, clock, external writers (§b.8, §b.9).** `In(l) → Pre(l, κ)`,
`Post(l, κ) → Out(l)` (`IO`); immediate access (`:P`) at the op; `Init(l) → Pre(l, κ)` (`R`);
startup-task exit values → `Pre(l, κ)` of all contexts (`R`); `Clock → Op` for timed
catalogue entries; `Ext(l) → read` (`E`) for every read of a global whose external
writability is writable or unknown. *Limitation:* no HMI/communication facts are imported yet,
so every global DB member and tag is "writability unknown" (A-07). This keeps soundness and
costs nothing in precision tiers (`E` is not a precision flag), but every slice lists many
`Ext` sources.

**G-14 `Top` (§d.5).** A single pair of hubs: every write to `Top` → `TopIn` → every use step;
every def step plus `Pre`/`In`/`Ext` → `TopOut` → every read of `Top`; all such edges carry
`W(pointer-target)` (plus the op's own reason, e.g. `W(unresolved-symbol)`). This is exactly
the specified semantics and it is coarse by design: one unresolved call that reads and writes
`Top` connects every slice to almost every op at the widened tier. Measured impact in
`SPIKE_S03.md` ("missing blocks").

**G-15 Invariants (§b.11), fail-closed.** b.11-1 (op nodes have a source reference), b.11-2
(every read of a persistent location has an incoming data edge from a definition or an entry
node), b.11-3 (`W` reasons from the closed list) are checked; any violation returns
`GraphError::Invariant` with sorted messages and no graph. b.11-4 (no dependence on unordered
iteration) holds by construction: only `BTreeMap`/`BTreeSet`/sorted vectors, no hashing, no
clock (workspace clippy bans).

**G-16 Instance strategy (S-03 exit criterion).** Both strategies exist: `ci` (per-FB-type
summaries, `InstT`) and `is` (full instance/call-path expansion with clone budget). The chosen
strategy is the hybrid `ci+refine` of ADR-0021 D-08, implemented in `lp-slice`: slice in `ci`;
if any op is reached only through `M` edges, slice in `is` and check AN-03. The scale run shows
`is` is affordable at 2,000 POUs (graph sizes in `SPIKE_S03.md`). Recording this in
ANALYSIS_SPEC.md is for the lead (docs/ is outside this task).

**G-17 Performance at scale (2026-12-16, ADR-0024 condition 4).** Profiled on the
2,000-POU synthetic run (`SPIKE_S03.md` §7); no output changed (graph digests equal):
- *Linkage of alias-only globals (G-09)* tested, for each call site, every alias global of
  the callee against every actual of the site: quadratic for an FC called from many sites
  with many bound globals (most of the `ci` build time). The builder now indexes each
  callee's alias globals once by root (lazily, `BTreeMap<Root, Vec<loc>>`) and looks up only
  the roots of the site's actuals, with the same path-prefix test as before. Same edges.
- *Derived tables* on `ScanDg` (not in the dump or digest, rebuilt from the same data):
  `widened` and `hubs` bit sets, and per op node an integer slot
  `(unit rank, network, op)` with the sorted unit list (`op_slot`, `op_unit`, `op_units`).
  Slicing uses them instead of cloning and comparing SIK strings per node.

**G-18 Not-called code and group activation (ADR-0025 F-2, F-4).** Units in
`TaskModel::not_called` (lp-model LM-18) get no frames in either mode: they are not analysed as
executing. A change inside them has no node to seed; lp-impact lists it under "changed but not
called" (IM-16). In `is` mode a clone frame's contexts are the parent frame's contexts
intersected with the callee's `pou_contexts`; when the intersection is empty (the call of an
F-runtime group's main block from its OB, LM-17) the callee's own contexts are used, so the
group code runs in the group's context only and the OB's call op links to it there.

**G-19 Code no declared task reaches (holdout2 F-4, ANALYSIS_SPEC A-08b).** Every node of a frame
whose unit is in `TaskModel::not_scheduled` (lp-model LM-20) is widened with reason
`not-scheduled`: the code is analysed (in `$unscheduled`), but whether it runs is `UNVERIFIED`,
so no path through it is unwidened.

**G-20 Code entered only from unknown code (holdout2 F-6, ANALYSIS_SPEC A-08c).** Every node of
a frame with `external_unknown` (no call site, no task root; it exists only because some unknown
callee may call it) is widened with reason `unknown-caller`. lp-slice maps the reason to
`UnknownCaller`, lp-impact to `V3 incomplete-project`.

**G-21 No second index of node kinds (2026-12-16; ADR-0046).** `ScanDg` kept a
`BTreeMap<NodeKind, u32>` of every node next to the nodes, which are already sorted by kind
with each kind once. `ScanDg::find` is now a binary search over the nodes; the map is gone
(S-03, 2,000 POUs: the `ci` graph 312 → 230 MiB live heap). `GraphBuilder::finish` moves
nodes and edges into canonical order instead of cloning them, so the build peak holds one
copy (debug assertion: kinds strictly increasing). Same nodes, edges, digests and dumps; test
`find_returns_every_node_and_nothing_else`. `BitSet::from_fn` builds a set from a predicate.

**G-22 Smaller nodes; empty graph (2026-12-17; ADR-0050).** `NodeInfo` is 56 bytes instead of
96: `widen_reasons` and `source` (empty for almost every node) live in one optional box,
allocated only when either is non-empty, and are read through methods (`widen_reasons()`,
`source()`); `PartialEq` and `Debug` keep the former field order, so dumps and digests are
unchanged (test `node_info_tests`). `ScanDg::empty(mode)` is a graph with nothing in it, used
by lp-impact to free a graph it reads no more (IM-26); it is not the graph of any model.

**G-23 Pieces of a variable-index location (2026-12-18; ADR-0058, holdout3 F-1).** A location
`W = P[*]S` (one `AnyElem`, no `Whole`) overlaps every element location, so one node keyed by
`W` (the keep use of `arr[#k] := v`, `Pre[W]`, `Post[W]`, `Ai/Ao(W)`, hubs) carried the value of
`arr[4]` to readers of `arr[1]`. After extraction (`Builder::expand_pieces`), every access of
`W` also accesses each *piece* (plain location of the same frame and root with an `Elem` at
`|P|` that overlaps `W`; `loc::pieces`, at most `MAX_PIECES` = 64), as a may-definition or
use marked `piece`; the keep use of a definition of `W` is dropped (it kills nothing, so the old
value reaches later reads directly; a per-piece keep is not enough because a step node joins
all its uses to all its definitions). The graph is built over `Overlaps::without_pieces`
(no `(W, piece)` pairs); `ScanDg::overlaps()` keeps the full relation and `defs_of`/`uses_of`
only the original accesses, so seeding is unchanged. Every edge into a piece use or out of a
piece definition gets `W(variable-index)`, including hubs and linkage `Ai/Ao` of a location a
callee reaches only through pieces (`refs_strict`/`mods_strict`: REF/MOD through non-piece accesses; an
`Ao` of such a location is a may-definition). Not expanded: `W` accessed through an IR-19 alias
with several call sites (linked by the actual's path prefix), absolute and `Top` locations,
`W` with no piece or more than 64. Pieces get no `Ext`/`In`/`Out`/`Undef` edges of their own at
the access (the access of `W` keeps them). Soundness argument: ADR-0058 §2; tests:
`loc.rs` unit tests, `lp-impact/tests/variable_index_pieces.rs`. `ScanDg::pieces()` keeps the
map `W → pieces` (derived, not in the dump or digest), so lp-slice can name `W` once with its
elements instead of one incompleteness contributor per piece (lp-slice S-15, ADR-0061).

**G-24 Size limit: counted nodes (2026-12-18; ADR-0059).** Graph size is not linear in the
input: in `is` there is one frame per call path from each context root (every
`$unscheduled` unit is a root, LM-20), and every call site of a frame gets one `Link Ai` per
global of the callee's `REF ∪ MOD` and one `Link Ao` per global of its `MOD` (G-07), both closed
over the callee's whole call tree. A call chain of depth *d* whose members are all roots has
*d²/2* frames, each linking *O(d)* globals: *O(d³)* nodes (`ci`: one frame per unit, *O(d²)*).
The SYNTHETIC SimaticML p-shape (`bench/ingest/gen_simaticml.py`: one 375-deep FB chain at
1,500 files) was reported at 13.5 GB before an OOM kill in `impact --mode is` by an earlier
wave; under `ulimit -v 8000000` it aborts at about 7 GB (ADR-0059 has the tables). The clone budget
(AN-04) counts cloned ops only (25,652 at p400, far below 5,000,000), so it never stopped this.
`GraphOptions::max_counted_nodes` (default `DEFAULT_MAX_COUNTED_NODES` = 5,000,000) bounds the
*counted nodes*: the op nodes (with their parameter nodes) that exist after step 4a plus the
linkage nodes, counted per SCC while REF/MOD are closed (callees first), before any linkage
node or edge is made; over the limit `ScanDg::build` returns `GraphError::TooLarge { mode,
counted, frames, limit }` (counting stops at the first SCC that passes the limit, so `counted`
is not the full count). Alias-only globals bound at a site (G-09) and every other node kind
come on top, so the count is a lower bound of the node count (measured final/counted: 2.0 on
the p-shape, 2.5–2.7 on S-03): a graph always fits a limit of its own node count (property
test `size_limit_refuses_or_changes_nothing` in lp-slice, both modes: same digest). Below the
limit the graph is unchanged (the check only reads). A refused `is` graph of p1500 costs 1.0 GB
and 9 s (frames and op steps of 70,876 clones) instead of an abort. The count is deterministic
(D-03): no time, no memory reading.

**G-25 The size settings are inputs (2026-12-18; ADR-0060).** `max_counted_nodes` (G-24) and
`is_clone_budget` (AN-04) are set by the caller (CLI `--max-graph-nodes`, `--is-clone-budget`;
server section `analysis`). `GraphOptions::non_default_limits()` gives `Some(GraphLimits)`
only when one of them differs from `DEFAULT_MAX_COUNTED_NODES` / `DEFAULT_IS_CLONE_BUDGET`;
callers name exactly those in their output (lp-impact IM-29, lp-slice/lp-cli, lp-evidence
EV-28), so the defaults keep every byte. The bounds (1,000 to 100,000,000) are checked by the
callers (`lp_evidence::AnalysisLimits::check`), not here: lp-graph accepts any value, and
`max_counted_nodes = 0` stays a valid test value (it refuses every graph).

## Deviations from ANALYSIS_SPEC (summary)

| Spec | Here | Why |
|---|---|---|
| §b.1 `Pre(l)`, `Post(l)` | per context `Pre(l, κ)`, `Post(l, κ)` | G-05: cross-task flow explained as `X`, not `NS` |
| §b.1 leaf locations after expansion | access paths with prefix/instance-root overlaps | avoids materialising every leaf of large structs/arrays; overlaps give the same def/use pairs; `collapsed-array` not needed yet |
| §c.2 `Obs(l)` node | done at slice time in `lp-slice` (seeds = every def of an overlapping location, `Post`, `Out`) | no graph node needed; same node set |
| §d.1 NID order | canonical `NodeKind` order | G-02 |
| §b.7 hubs for all locations | only globals, only ops' own steps | linkage steps duplicate callee accesses (G-06) |
| §b.4 keep use of every may-definition | no keep use for a definition of an expanded variable-index location; its accesses also reach the element locations (pieces), with `W(variable-index)` | G-23, ADR-0058: the keep is redundant for a definition that kills nothing, and with it a step node joins every element (holdout3 F-1) |
| §k "all criteria in one pass with k-bit vectors" | one bucketed pass per criterion computing all four tiers (lp-slice S-11) | per-criterion reports and witnesses; the bucketed pass removed the 4× cost, and the scale run has 200+ s headroom (SPIKE_S03.md §7) |

## UNVERIFIED vendor semantics relied on

- Siemens temp initialisation (`Undef` edges; `temps_initialized` option) — §b.9.
- Parameter passing by value vs by reference (IR-19, IQ-6): modelled as copy plus may-alias.
- Task preemption between any two ops (A-01) — conservative.
- F-I/O status reads (`FIOStatus(m)`, §b.8) are **not modelled** yet: the IR has no F-I/O
  channel facts. Open question below.

## Open questions

1. F-I/O channel identification and passivation status (A-03): needs agent/user facts; until
   then no `FIOStatus` uses exist.
2. HMI/communication writability facts (A-07): no import yet; all globals are "unknown".
3. Canonicalising instance members in `ci` (G-10) costs `ci` precision for direct instance
   reads (`"Door1".ok` now merges `"Door2".ok` in `ci`); `ci+refine` recovers it per criterion.
   Confirm at the M4 gate that this trade is acceptable.
4. ~~SCL FC return values (`#FcName := ...`) lower to an unresolved symbol (lp-lower), i.e. a
   `Top` write.~~ Resolved 2026-12-16 in lp-lower (L-18): every spelling is `Ret_Val`; a call
   result flows `Fo Ret_Val` → `Ao Ret_Val` → reading op at the precise tier
   (`crates/lp-slice/tests/fc_return.rs`).
