# lp-impact design notes (M5)

`lp-impact` turns a change set (`lp-diff`) into verdicts per confirmed safety function:
*affected*, *not affected* or *unknown* (`docs/architecture/ANALYSIS_SPEC.md` §g.1–§g.6;
FR-035..FR-037). LogicProof is decision support: the report flags and explains, and a person
reviews the evidence. Decisions are IM-xx with spec references; deviations and open questions
are at the end. All fixtures under `tests/` are SYNTHETIC (self-authored SCL and SimaticML),
not vendor exports.

## Public API

```rust
pub fn impact(old: &ProjectModel, new: &ProjectModel, &ChangeSet, &Register, &Catalogue, &ImpactOptions)
    -> Result<ImpactReport, ImpactError>;
pub struct ImpactOptions { mode: SliceMode /* CiRefine */, graph: GraphOptions, attested_unchanged: BTreeSet<String> }
pub enum Verdict { Affected, Unknown, NotAffected }
pub enum Qualifier { RestartOnly, Timing, ContextMerged, Coarse }
pub struct FunctionImpact { id, name, verdict, qualifiers, rule, reason, changes, path, modes, inputs_added, inputs_removed, notes }
pub struct ImpactReport { mode, changes, functions, not_analysed, unchanged_affected, reached_no_output, incomplete, unmapped_seeds }
impl ImpactReport { unresolved_calls(), function(id), to_value(), to_json(), hash(), render_text() }
// ImpactOptions also has unchanged_evidence: BTreeMap<String, String> (RC-07);
// ImpactReport also has unchanged_status: Vec<UnchangedStatus> (JSON member only when non-empty).

// §h (module scope)
pub struct ValidationPlan { source, tests: BTreeMap<String, PlanTest> }   // ValidationPlan::from_register(&Register)
pub struct PlanTest { id, title, functions, code, tags: BTreeSet<TestTag> }
pub fn suggest(&ImpactReport, &ValidationPlan) -> RevalidationScope;
pub fn suggest_from(&[FunctionImpact], not_analysed: &[String], &ChangeSet, &ValidationPlan, impact_hash) -> RevalidationScope;
pub struct RevalidationScope { plan, impact_hash, tests: Vec<TestSuggestion>, items: Vec<Item>, flags: Vec<Flag> }

// §i (module reconcile)
pub struct VendorCompare { source, filter: Filter, changed: Vec<VendorEntry>, signatures }   // VendorCompare::parse(&str)
pub fn reconcile(old, new, &ChangeSet, &VendorCompare, attested: &BTreeSet<String>) -> Reconciliation;
pub struct Reconciliation { input_hash, input, matched, invisible_named, established, findings: Vec<Finding>, notes }

// traceability graph (module trace, IM-23, IM-24; ImpactReport::trace, ImpactReport::trace_value())
pub struct TraceSet { functions: Vec<FunctionTrace> /* report order */ }   // to_value(impact_hash), hash(impact_hash), function(id)
pub struct FunctionTrace { id, name, verdict, rule, reason, modes, nodes, edges, path, unchanged_paths, notes }
pub struct TraceNode { id, kind: ElementKind, label, detail, versions, changes, impact: Impact, basis, on_path, unchanged_affected, declared, widened, members }
pub struct TraceEdge { from, to, kinds, via, call, versions, impact, basis, on_path }
pub enum ElementKind { Sensor, ExternalWrite, StartValues, Clock, UndefinedValues, FBlock, StandardBlock, OpaqueBlock, UnknownCode, Collapsed, Actuator }
pub enum Impact { None, Unknown, Affected }   pub enum Basis { ChangePath, WidenedChangePath, ContentNotVisible }
pub fn line_nodes(&ScanDg, start, &[Hop]) -> Vec<u32>;   // graph node of every evidence-path line
```

`lp-slice` is used through its public API only: `seeds`, `tiers`, `reach`, `WitnessTree`,
`render`, `Criterion`, `SliceMode`, `Tier`, `Cost`, `Incompleteness` (`w_edges` and
`of_nodes_in` were added for IM-25, lp-slice S-12).
`lp-graph` is used through `ScanDg` accessors (`node`, `op_ref`, `frame_of`, `frames`, `locs`,
`global_loc`, `overlaps`, `defs_of`, `uses_of`, `find`, `in_edges`, `edge`, `flags`) and
`BitSet`.

## Decisions

**IM-01 Functions and criteria (§g.1, §c.2).** Only `confirmed` functions are analysed; others
are listed under "not analysed" with their status. The criterion of a function is its outputs
(kind `SafetyOutput`, backward), resolved per version with `lp_safety::refs::Resolver`. Inputs
of the register are not used as criteria: an input change shows up through the backward slice
of the outputs, and §g.6 reports input-set changes.

**IM-02 Criterion mapping (§g.1, V1).** An output that does not resolve in one version is
mapped from the other version through the matched renames of `lp-diff` (old → new, or the
inverse) if the mapped root exists in that model. If it still does not resolve, the function
is *unknown* with rule `V1 mapping` (e.g. the output tag was deleted).

**IM-03 Seed mapping (§f.7).** `SeedRef`s map to ScanDG nodes per graph (`map.rs`):
`Op` → every node of the op in every frame (`op_ref`); `Unit` → code nodes plus `Fi`/`Fo` of
the unit's frames; `Entry` → `Fi`/`Fo`; `Init`/`Ext`/`Io` → the location's `Init`/`Ext`/
`In`/`Out` nodes; `Access` → definitions and uses of the location plus its location nodes.
A global seed location also covers interned locations below it and its overlaps (`overlaps()`);
a unit-local location covers the local in every frame of the unit and the context-insensitive
FB storage `InstT(FB).name` (lp-graph G-10). The global seed locations are passed to
`ScanDg::build` as `extra`, so they are interned even when no code reads them. Seeds that map to
no node are listed under "unmapped seeds" (expected for elements that exist in one version
only); they never reduce a verdict.

**IM-04 Rules V1..V5 (§g.3), applied in order.**
- V1: an output does not resolve in a version (IM-02).
- V2 *affected*: some seed is reached by the backward slice of the outputs at tier
  `unwidened` or better (lp-slice S-03: no `W` flag, no widened node), in either version.
- V3 *unknown*: some seed is reached only at tier `all` (widened). The rule text says why:
  `V3 content-not-visible` when the cheapest widened path passes a unit with invisible
  content, `V3 incomplete-project` when it passes `Top` (unknown code), else `V3 widened`.
- `device` *unknown*: a device-level change (`SeedRef::Device`) exists and V2/V3 did not
  decide. It cannot be localised, so it never gives *not affected* (IM-09).
- V4 *unknown*: the backward slice (any tier, either version) contains a unit with invisible
  content whose unchanged status is not established (IM-07).
- V5 *not affected*: none of the above.
AN-08 holds by construction: V5 is the only rule that yields *not affected*, and it is
reached only when no seed is reached at any tier, no device change exists and no invisible
unit is in the slice.

**IM-05 Graph mode, both versions alike (§d.3, ADR-0021 D-08).** Both versions of a function
are always analysed in the same mode, so their inputs and paths are comparable (§g.6).
`ci`: ci graphs only. `is`: is graphs only. `ci+refine` (default): ci first; the is graphs of
both versions are built (lazily, once) when either ci result reaches a seed only through `M`
flags (`merged_any`) or reaches seeds only on widened paths. The is results are used if AN-03
holds for both versions (is ops ⊆ ci ops); otherwise the ci results are kept with a note. The
mode used per version is in the report (`modes`). Without "both alike", an old ci and a new is
result gave spurious input-set changes.

**IM-06 Qualifiers (§g.3).** On *affected* only.
- `restart-only` / `timing`: every change record whose seed is reached on a non-widened path
  carries the `restart-only` / `timing` tag of `lp-diff` (tags come from the records, not from
  node kinds: an `Init` seed is restart-only by construction, a timer-preset op seed is not an
  `Init` node).
- `context-merged`: no version reaches a seed at tier `unmerged` or better (every
  non-widened path has an `M` flag).
- `coarse`: no version reaches a seed over a path without `W` and `K` flags
  (`reach_not_coarse`, a BFS that skips `W`/`K` edges and widened nodes; lp-slice has no
  `K`-free tier).

**IM-07 V4 unchanged status and the attestation hook.** §g.3 accepts three sources:
equal L5X `SignatureID`, the vendor compare list, or a recorded user attestation. There is no
L5X frontend yet. Attestation: `ImpactOptions::attested_unchanged` (unit SIK or name); the CLI
does not expose it yet; it must come with a recorded attestation (who, when) in the evidence
workflow (M6+). Vendor compare list (M5 part D): RC-07, `ImpactOptions::unchanged_evidence`.
Both sources are named in the report under `unchanged_status`.

**IM-08 Invisible content reached by a change.** A know-how-protected body is modelled by
lp-graph as reading and writing `Top` (operand set unknown). Any change that writes a location
then reaches it on a widened path, so O-27 ("no visible change anywhere in the slice") gives
`V3 content-not-visible` when there is any code change, naming the unit, and
`V4 content-not-visible` when there is no change at all. Attestation (IM-07) clears V4 only;
it does not remove the widened `Top` edges of V3 (the body still has unknown operands).

**IM-09 Device-level changes.** A `Device` seed (processor type, safety level, safety info,
process-image model; lp-diff DF-16) is not localisable. Every confirmed function not already
*affected* or *unknown* by V2/V3 is *unknown* with rule `device`.

**IM-10 Explanation path (§g.5).** Paths use lp-slice's `WitnessTree` from the criterion seeds
(backward, multi-source, cost vector and NID tie-break of D-11) and `render`. The path shown is
the cheapest reached seed in the cheaper version; on a tie, the new version. For a seed that is
itself a criterion node the path is that node alone. For an unchanged-but-affected unit the
path is the forward witness path from a seed to the unit's cheapest chop node, joined with the
backward witness path from there to the output.

**IM-11 Unchanged-but-affected and reached-no-output (§g.4, AN-09).** Units with status
`unchanged` or `renamed` in the diff (equal `unit.sem`) are listed when one of their code nodes
is in the chop `Fwd_v(Δ_v) ∩ Back_v(SF)`, both at tier `unwidened` or better, for an *affected*
function. F-units are listed first, then by name. "Reached, no mapped output": F-unit frames of
the ci graph that the forward closure of the seeds reaches but that are not in the backward
slice of any confirmed function (union over functions, ci graph).

**IM-12 Report form and hash.** `ImpactReport::to_value` is canonical JSON with schema
`logicproof.impact/1`, including the full change set and its hash. `hash()` uses the existing
`HashKind::Analysis`; no hash kind is added. `tests/determinism.rs` pins the hash of a fixed
fixture; update it only together with an intended change of the report form.

**IM-13 Dependency-set changes (§g.6).** `Inputs_v(SF)` = the `In`, `Ext` and `Init` nodes of the
backward slice (any tier). Global locations are keyed by their canonical form, the old
version's mapped through the renames; unit-local ones by their display label. Added / removed
inputs are listed per function with their kinds (input, external write, start value). The
display does not yet say "external write" vs "HMI-writable" by writability class (lp-slice's
feeder trace does; reuse in M6).

**IM-14 Incomplete project, reported once (ADR-0024 condition 3a).** Every call edge with
`Target::Unknown` in either model is listed once at report level under "incomplete project"
(call site, reason, call kind, versions). Function verdicts that depend on it say so in the
rule (`V3 incomplete-project`) without repeating the list.

**IM-15 Fail closed.** A graph that cannot be built is an error (`ImpactError::Graph`); no
partial report is produced. The CLI exits 2 in that case.

**IM-16 Changed but not called (ADR-0025 F-2).** A seed inside a unit that lp-model marks as
not called in that version (LM-18; no task or F-runtime group executes it, with a confirmed
task model) has no graph node (lp-graph G-18). Such seeds are not "unmapped" (which would make
every function unknown); the record is listed once under "Changed but not called in this
version", with the unit names per version (JSON `not_called`, always present). The record's
other seeds keep their normal effect. When v2 adds a call to the unit, the unit executes in v2,
gets an execution record (lp-diff DF-19) and its body counts as usual. Unknown callers
(unresolved or indirect calls) and unconfirmed task models never produce this list: the unit
then runs in some context (`$unscheduled` or all tasks).

**IM-17 Why a verdict is unknown (ADR-0025).** For V3, the missing information on the paths
from the changes to the function is named per version: lp-slice `Incompleteness::of_nodes` of
the chop `Fwd_all(Δ_v) ∩ Back_all(SF)` (widened seeds, tier `all`). JSON `incompleteness`
per version (only on V3 verdicts); text `why widened (<version>)`, one block when both
versions agree. Unresolved calls are only counted there, since IM-14 lists them once.

**IM-18 Analysis version (ADR-0025 condition 8).** The impact and diff JSON carry
`analysis_version` (`lp_ir::ANALYSIS_VERSION`), so a stored report says which analysis
semantics produced it; the text headers print it too. It is part of the hashed content.

**IM-19 Unchanged status from SignatureID and encoded content (holdout2 F-1, §g.3).** An
invisible-content unit is established as unchanged when it has the same SIK in both versions,
both sides are invisible, `l5x.SignatureID` is non-empty and equal, `l5x.encoded-sha256` (SHA-256
of the `EncodedData` text, lp-l5x) is equal, and `unit.sem` is equal. This is stricter than the
spec's former "equal SignatureID", because what the signature covers is `UNVERIFIED`. The source
text is "equal L5X SignatureID ... and equal encoded content (SHA-256)". Opaque-body call edges
inside an established unit are not counted as unresolved calls (the project is complete for
it). A changed or missing `SignatureID`, or changed bytes, stay V4 unknown.

**IM-20 V3 sub-rules (holdout2 F-4, F-6, F-2).** A widened path through a node widened with
reason `not-scheduled` (lp-graph G-19) gives rule `V3 not-scheduled`; a path through unknown
code or through a node widened with `unknown-caller` (G-20) gives `V3 incomplete-project`. The
V3 content-not-visible and V4 reasons name the opaque unit with kind, program and class
(`unit_label`), so a reviewer sees e.g. that a safety function depends on a protected standard
routine (F-2; verdicts unchanged, L-45).

**IM-21 Safety rule checks next to the verdicts (ADR-0036, lp-rules `RULES.md`).** With
`ImpactOptions.rules = Some(RuleOptions { hints })` the report gets `rules`: the rule set
`logicproof.safety-rules` run on the **new** version, with the `ci` graph the verdicts used
(an over-approximation of the refined slices, AN-03), the outputs as resolved for the verdicts
(renames mapped, §g.1), the safety boundary computed with the analysis hints, and the
timer-preset change records with their seed nodes (RC-04). The checks run after the verdicts
and read nothing the verdicts produce; no verdict, path, list or summary changes
(`tests/rules.rs` `rule_checks_change_no_verdict_and_are_absent_unless_requested`). Without
the option there is no `rules` member, so the JSON and hash of existing reports are
unchanged; with it the impact hash covers the rule report. The text adds the rule section at
the end. A rule set that fails to load is an internal error (`ImpactError::Rules`).

**IM-22 V3 explanations name where the information is missing (2026-12-16).** The
`why widened` text block of a V3 verdict (IM-17) now gives every contributor's source
reference (`@path:line:col`) next to unit, network, op, reason and location, and lists at most
20 contributors per block ("... and N more"; the JSON lists all). Unresolved calls stay
counted in the headline and named once under "incomplete project" (IM-14). The JSON
`incompleteness` member, the `reason` text and every hash are unchanged, so there is no
`ANALYSIS_VERSION` bump. The V3 `reason` deliberately keeps its fixed sentence per sub-rule:
the specifics are in `incompleteness` (hashed, shown by the web app), and repeating them in
`reason` would change every V3 hash without adding information. lp-eval adds the
per-version counts to each deviation line ("why widened: new: top, variable-index 2") so
unexpected unknowns can be read from the report.

**IM-23 Traceability graph per safety function (2026-12-16; FR-055, F-044, ADR-0039).**
Module `trace` condenses the slice of every analysed function into a sensor → logic →
actuator graph (`schemas/trace/logicproof.trace-1.schema.json`). It is built inside
`impact()`, where graphs, slices and the chosen evidence paths are alive, and stored on
`ImpactReport::trace`. It is **not** part of `ImpactReport::to_value()` or `hash()`: the impact
report, its hash, the binding and every signed record are unchanged, so there is no
`ANALYSIS_VERSION` bump. `trace_value()` gives the canonical JSON (schema
`logicproof.trace/1`, bound to the impact hash); `lp-pipeline` adds it and its hash to the
result document. Since ADR-0045 the stored form is `logicproof.trace/2` (IM-24); the graph of
each function described here is unchanged and is what `/2` expands to.
- *Granularity:* one element per POU (block), per register input (sensor) and per register
  output (actuator); not per op, which makes graphs of hundreds of nodes. Call glue
  (parameter/link nodes and resolved call ops) is transparent for data edges and credited to
  the calling block; a caller→callee edge with `call: true` keeps the call visible. Pre/Post
  and hub nodes are transparent except where they carry a register signal. Start values are one
  `start-values` element; external writes of unknown writability (A-07) are one
  `external-writes-unknown` element; declared-writable externals, the clock, undefined values
  and unknown code (top) are elements of their own, so widening stays visible.
- *Impact:* per node, 2 = affected (node in the unwidened forward slice of the change *and* the
  unwidened backward slice of the function, basis `change-path`), 1 = unknown (in both widened
  slices, basis `widened-change-path`; V4 invisible units: `content-not-visible`), 0 = none.
  An element takes the maximum of its nodes; an edge takes the maximum over the underlying
  graph paths between its two elements, each path the minimum of its nodes (a path is only as
  impacted as its least impacted node). A not-affected function has no impacted element; an unknown never shows as none.
- *Paths:* every line of the report's evidence path (and of every unchanged-affected path) is
  mapped to the element of its graph node (`Path::line_nodes`), consecutive duplicates merged,
  the actuator appended if the last line is the defining op. The steps and the edges between
  them are marked `on_path`. A test checks this for every function of every fixture.
- *Collapse:* maximal chains of at least `COLLAPSE_MIN` (3) plain blocks of one kind and one
  version set, each with one predecessor and one successor, become a `collapsed` element that
  lists its members ("n elements"). Chains with a change, an impact or an on-path step are not
  collapsed, so the change path stays visible element by element.
- *Ids:* `unit:<SIK>`, `in:<loc>`, `out:<loc>`, `ext:<loc>`; old-version keys go through
  `changes.renames`, so one element shows both versions (`versions`).
- *Order:* nodes by (role, kind, label, id), edges by (from, to); all sets are `BTreeSet`; the
  output is independent of file order (property test).

**IM-24 Traceability graphs as shared tables (2026-12-16; ADR-0045).** `trace_value()` now
writes `logicproof.trace/2` (`schemas/trace/logicproof.trace-2.schema.json`): `ids` (sorted
element ids), `nodes` and `edges` (each distinct IM-23 element and connection once, ids as
indices into `ids`) and per function the IM-23 members plus `node_count`, `edge_count` and
`nodes` / `edges` as runs `[first, count]`. Expanding the runs gives exactly the IM-23 (`/1`)
function; `TraceSet::function()` / `functions()` return that expansion and
`TraceSet::expanded_value()` the whole `/1` document. Rows are sorted globally by the IM-23
order key and then by their canonical JSON, so a function's rows form few runs.
- *Builder* (`trace/build.rs`): per (version, slice mode) one base table node → element, key,
  caller/callee, member; declared register signals override it per function. Strings and
  descriptions are interned; the contraction BFS works on integer ids with generation-stamped
  seen arrays. Wherever IM-23 iterated a string-keyed map, the builder iterates in the same
  string order, so levels, kinds and `via` are unchanged.
- *Oracle:* the first builder is kept as `trace/legacy.rs` (`#[cfg(test)]`) and records its
  graphs while a test runs; `trace/oracle_tests.rs` compares every function byte for byte
  (typed expansion and an independent JSON reader) on the press fixture, three property
  tests and an ignored S-03 scale test.
- *Memory:* after a function's graph is built, `traceability()` drops the function's
  backward-op set and inputs, and its witness tree when no change reaches it (`tree` is
  `Option`; only unchanged-affected paths read it later).
- *Versions:* no `ANALYSIS_VERSION` bump (the impact report and its hash are unchanged);
  `trace_hash` changes; the result-cache key holds `trace_schema`, so `/1` entries miss.
- *Numbers* (S-03, 600 modules, release): 263.9 s → 52–62 s, 4,725 → 1,066 MiB, output 247.6 →
  6.05 MB; 2,000 POUs: 231 s, 3,337 MiB, 18.9 MB (ADR-0045 §Measurements).

**IM-25 Two-phase function analysis (2026-12-16; ADR-0046).** Performance only: the impact
report, `impact_hash`, `trace` and every record are byte-identical (no `ANALYSIS_VERSION`
bump). The per-function analysis of `analyse_both` is split:
- *Phase 1, `analyse::assess`* (every candidate result: both modes, both versions): tiers,
  reached seeds, the not-coarse test (`reaches_not_coarse` stops at the first affected seed
  and uses a per-flag-set table), and the backward sets (`BitSet::from_fn`). No witness search.
- *Phase 2, `analyse::explain`* (only for the results that are kept after the `ci+refine`
  choice): the whole witness tree only when a change reaches the function (affected), else
  `WitnessTree::new_for` stops at the widened seeds and the tree is dropped; no tree when
  nothing is reached. Inputs and invisible units come from per-graph tables.
- *Per-graph tables, `analyse::Prepared`* (once per graph and mode, kept on `Version`): the
  register inputs grouped by input id with label and kind bits, the invisible-unit nodes, and a
  dense op id per op node. §g.6 (inputs added/removed) compares the groups
  (`Prepared::inputs_not_in`); AN-03 (`is` ops ⊆ `ci` ops) compares dense op ids through the
  is→ci map built once in `ensure_is` (`ops_subset`), not `OpRef` sets per function.
- *V3 summary:* the forward closure of all changes and the `W` edges
  (`lp_slice::Incompleteness::w_edges` / `of_nodes_in`) once per (version, mode).
- *Trace builder:* location lists (`via`) are a persistent list (no copy per extension), hits
  are merged per target element before they enter the graph, the display string of a node is
  cached in a dense vector. Strings are still interned in the first order, so ids and output
  are unchanged.
- *Oracle:* `analyse_oracle.rs` (`#[cfg(test)]`) keeps the first version of the per-function
  analysis. In test builds every `analyse_both` call also runs it and panics on any
  difference (affected, widened, unmerged, not-coarse, path, back sets, invisible units,
  unmatched, inputs, AN-03 in both directions, notes, §g.6 lists), so every lib, integration
  and property test (press fixture, random programs, chains, generated S-03) compares the two.
  Mutations of the new code (a dropped input group, a wrong AN-03 subset) were caught.
- *Numbers* (S-03, release, shared 4-core VM, noisy): 600 modules 51.2 s → 19.5 s, 1,066 →
  969 MiB; 2,000 POUs 240.0 s → 82.5 s, 3,341 → 3,043 MiB; outputs byte-identical (ADR-0046).

**IM-26 Memory and qualifier tests (2026-12-17; ADR-0050).** Performance only, outputs
byte-identical (no `ANALYSIS_VERSION` bump). Before the trace builder, `impact` frees the
forward closures of §g.4 and, per version, the `ci` graph and its tables if no verdict of that
version used them (`Version::release_ci_unless`, `ScanDg::empty`): the trace builder reads only
the graphs of the modes the verdicts used; `reached_no_output` and the rule checks, which read
the `ci` graph, run before. Debug builds assert that a freed graph is never read
(`Version::graph` / `prepared`). `qualifier_tests.rs` separates the two qualifiers that the
oracle compares: a change upstream of a coarse catalogue entry gives `[coarse]` (all modes), a
change in one of two instances of one FB gives `ci` `[context-merged]`. Dropping the K check in
`reaches_not_coarse` escaped every other lp-impact test and is caught by the coarse test.

**IM-27 A change that cannot be placed is never *not affected* (holdout3 C-2, ADR-0057).** A
semantic record with a unit, entry or op seed that maps to no node of the `ci` graph, in a
version where lp-model does not list the unit as not called (IM-16), is a mapping gap: the
change is real, but no path can be computed. Every confirmed function that V1..V3 and the
device rule do not already decide is then *unknown* with rule `unmapped` ("a change could not
be placed in the analysis graph"), and the record is listed among its changes; the seeds stay
listed under `unmapped_seeds`. Location seeds (`Access`, `Init`, `Ext`, `Io`) without a node
are not gaps: the graph interns every location that analysed code reads or writes (and the
seed locations themselves, `seed_locations`), so no node means no analysed code depends on the
location. With DF-27 the diff no longer emits unit seeds for data blocks; the rule is the
safety net for any other unit seed that has no frame. Placed between `device` and V4 (the same
reasoning as IM-09).

**IM-28 An `is` graph over the size limit (2026-12-18; ADR-0059).** `Version::ensure_is`
remembers a `GraphError::TooLarge` refusal (`is_refused`) and never builds that graph again.
In `ci+refine`, when a function needs refinement and the old version's or (then) the new
version's `is` graph is refused, the function keeps its `ci` results for both versions and gets
the note "`<side>` version: instance-sensitive refinement not done: <error>; the ci results are
kept" (the new version's graph is not built once the old one is refused). This is sound for the
same reason as the AN-03 fallback: the `ci` slice contains the projection of the `is` slice, so
the `ci` verdict is never less than the refined one. The analysis oracle (`analyse_oracle.rs`)
mirrors the rule (`Side::refused`). In `is` mode, and for a refused `ci` graph in any mode, the
error is returned (`ImpactError::Graph`); `lp-pipeline` keeps it apart from internal errors
(`PipelineError::too_large`) and the CLI prints `cli-graph-too-large` (EN/DE) instead of
"internal error". Below the limit nothing changes. Tests: `size_limit_tests.rs` (refined
verdict below the limit, `ci` verdict plus note over it, `is` refused, `ci` refused in every
mode).

## Revalidation-scope suggestion (§h; F-035, FR-038), module `scope`

**RV-01 The plan comes from the register.** `ValidationPlan::from_register` collects every
`tests[]` entry of every function, whatever its status: `SF(t)` = the functions that list the
test id; the title is the first non-empty text in function-id order. The register format has no
code links and no tags (`lp-safety/REGISTER_FORMAT.md`), so `Code(t)` and the tags are empty;
S3, S4 and the tag clauses of S6..S8 are implemented on `ValidationPlan`/`PlanTest` and reachable
through the API until a validation-plan file exists (M6+). From the register alone S4 cannot
occur (every test is listed under a function).

**RV-02 Rules S1..S5, first match decides; every clause is kept.** Per test (test-id order):
S1 one clause per affected linked function, S2 per unknown one, S3 per changed linked element
(record element SIK = unit or tag SIK). The deciding rule is the first of S1, S2, S3 with a
clause; else S4 (no links: suggested, cannot be excluded); else S5 (not suggested), one clause
per linked function. S1 text: `SF-x affected (<qualifier notes>): <first hop> … <last hop>
(<version> version, <n> hops)`; each qualifier (restart-only, timing, context-merged, coarse)
adds a note that says what it means for the reviewer. S2 text: `SF-x unknown: rule <rule>:
<reason>`. S5 text: `no dependence path from any of the <k> change seeds to the outputs of
SF-y (rule V5; impact <hash12>)`, k = distinct seeds of the semantic records.

**RV-03 A function without a verdict counts as unknown.** A linked function that is not a
confirmed function of the analysed register (draft, rejected) has no verdict; its tests are
suggested with an S2 clause "has no verdict: not analysed (status draft); LogicProof cannot
exclude the test".

**RV-04 Unknown suggests at least what affected would (monotonicity).** S1 and S2 both
suggest; S7/S8 items and the `no-test` flag use the same condition for affected and unknown
functions (RV-06). Hence changing any verdict to *unknown*, or adding an unknown function,
never removes a suggested test, item or flag. Property test
`tests/scope.rs::adding_unknowns_never_reduces_the_suggestion` (256 cases) and the oracle
`unknown_suggests_at_least_what_affected_would`.

**RV-05 S6 wiring.** One item per semantic change record with category `io-address` (address
or I/O binding of a tag or member), naming the element and the old → new values, with the
functions whose decisive changes include it. Tests tagged `wiring` that are linked to an
affected or unknown function get an S6 clause.

**RV-06 S7 timing and S8 restart.** An item per affected or unknown function whose decisive
changes (`FunctionImpact::changes`) include a record tagged `timing` (timer preset, F-runtime
group cycle/monitoring time; lp-diff DF-11, DF-15) or `restart-only`, or whose verdict carries
the qualifier. Tests tagged `timing` / `restart` linked to that function get an S7 / S8 clause.

**RV-07 Flags.** An affected or unknown function that no plan test is linked to gives a flag
`no-test`: "SF-x is <verdict> and needs revalidation, but the plan has no test linked to it".

**RV-08 Output and hash.** `logicproof.revalidation/1`: `analysis_version`, `plan` (source,
e.g. `sf-register <hash>`), `impact_hash`, `tests[]` (id, title, functions, suggested, rule,
reasons), `items[]`, `flags[]`, `summary`. Tests by id, items and flags sorted by (rule,
subject, …). `hash()` uses `HashKind::Analysis`; no hash kind is added. The engineer's final
scope (additions and removals with justifications) belongs to the M6 evidence record and is not
stored here.

**RV-09 Wording.** The text says "suggested for re-run" and "not suggested; the reason is shown
for review", and that a qualified person decides the final scope. It never says that a test may
be skipped or that leaving it out is safe (test `wording_suggests_and_never_says_skip`; CLI
test `revalidation_and_vendor_compare_extend_the_output_only_when_asked`).

## Reconciliation with the vendor compare (§i; F-038, FR-040, FR-010), module `reconcile`

**RC-01 Input: a LogicProof-defined, user-typed list, not a vendor format.** The research cites
no documented, exported machine-readable form of the TIA Portal compare result: research/04
summarises [S28] §10.5 as "printable or PDF for acceptance documents", and research/02 names no
compare-result format. FR-010 accepts a list typed by a person. The input is therefore
`logicproof.vendor-compare/1` (JSON; `VENDOR_COMPARE_FORMAT.md`): source text, the filter
used, the changed block names (optional number and note) and optional collective
F-signatures. Strict, all-or-nothing parsing like the register (unknown or duplicate fields,
duplicate names, floats, control characters rejected). CSV import and PDF attachments are not
read. Compare-editor columns, status symbols and any export form are `UNVERIFIED` and not
modelled.

**RC-02 Matching (§i: "by block name; the block number is a secondary check").** A listed name
is matched exactly (case-sensitive) against unit names of each version and taken to the unit
pair of the lp-diff unit match. More than one unit with the name in a version, or a name that
points to different unit pairs in the two versions, gives R3. A typed number that differs from
the exported number(s) gives R3. A name with no unit gives R1 with the candidates "not in the
export (system-generated F-block)", "export incomplete (A-09)" and, if any, units whose name
differs only in letter case.

**RC-03 The set L.** Per unit pair: `L_body` if the diff status is modified, renamed-modified,
added or removed (`unit.sem` differs); `L_dep` if an op of the unit (syntactic accesses,
`lp_model::access::op_access`) reads or writes a global location that overlaps a location
seeded (`Io`/`Access`, global) by a semantic record with an edit at `address`, `io` or `type`
(overlap: same root, no differing field, constant index or bit); `L_invisible` if the content is
invisible in either version and its unchanged status is not established (attestation, RC-07).
`Top` accesses (unresolved calls), opaque bodies and absolute addresses are not inspected for
`L_dep`.

**RC-04 Compare scope per filter.** F-unit = safety class `Safety`, or member, root or reach of
an F-runtime group, in either version (as lp-graph and lp-safety). `f-blocks` and
`f-blocks-relevant-for-certification` cover F-units, `standard-blocks` the other units, `all`
every unit. Which F-blocks "relevant for certification" includes is `UNVERIFIED`: R2 findings
name it as a candidate, and that filter establishes no unchanged status (RC-07).

**RC-05 Findings R1..R4 are always blocking** and carry candidate explanations that are offered,
never applied (AN-10). R1 (listed, not in `L` within the scope) candidates: equal semantics with
byte-identical export files, or with differing files (noise per FR-032, or other blocks in the
same file; from the units' provenance hashes); informational records only (renamed, moved); a
LogicProof change outside the scope (possible misclassification); the tag-table note of [S28]
§10.5; content outside the export (A-09); and "log as a P0 product defect if confirmed"
(FR-040). R2 (in `L` within the scope, not listed) candidates: outside the filter, an attribute
LogicProof counts as semantic (noise-rule gap, IR-08), only a declaration the block accesses
changed, invisible content, an incomplete typed list, an F-unit misclassification.
Dispositions (who, reason) belong to the M6 record; the CLI exits 1 while any finding exists.

**RC-06 R4.** Signatures are compared after removing whitespace and `_` and ignoring ASCII case
(typed from printouts). `L_F` = F-units in `L` (any filter, after RC-07). Different signatures
with `L_F = ∅`, or equal signatures with `L_F ≠ ∅`, give R4.

**RC-07 V4 source (§g.3: "the vendor compare list not naming the unit and the unit being within
the scope of that compare").** `Reconciliation::established` lists an invisible-content unit
(both SIKs) only if every listed name resolved to exactly one unit pair (no R1 "no unit", no
R3), the filter's scope is known (not `f-blocks-relevant-for-certification`), the unit is in
scope and not listed, and LogicProof sees no other change in it (status unchanged or renamed,
no `L_dep`). The CLI passes this map as `ImpactOptions::unchanged_evidence`; the impact report
names the source under `unchanged_status` (text section and JSON member only when non-empty,
so reports without it keep their bytes and the pinned hash). A unit the list names is never
established and is listed under `invisible_named` ("functions whose slice contains them stay
unknown"). This clears V4 only; a change that reaches the protected body still gives V3
(IM-08). The user attestation of IM-07 is still not exposed in the CLI (ADR-0025).

**RC-08 Reconciliation does not change verdicts otherwise.** The CLI runs it before the impact
only to provide RC-07; its findings test the completeness assumption A-09.

**RC-09 Output and hash.** `logicproof.reconciliation/1`: `analysis_version`, the canonical
input and its hash (`HashKind::Analysis`; a user input, D-10), `matched` (name → LogicProof
reasons), `invisible_named`, `established_unchanged`, `findings[]` (kind, subject, text,
candidates, `blocking: true`), `notes`. Entry order in the input does not change any output.

**IM-29 Graph size settings in the report (2026-12-18; ADR-0060).** `ImpactReport::limits`
is `opts.graph.non_default_limits()` (lp-graph G-25): `None` with the defaults, so the JSON
has no `limits` member and the text no extra line, byte-identical to earlier builds. With
another value the JSON gets `"limits": {"is_clone_budget", "max_counted_nodes"}` (after
`incomplete`, sorted) and the text a line "Graph size settings (not the defaults): …" after
the mode line. The schema stays `logicproof.impact/1`: like `rules` and `unchanged_status`,
the member is optional and absent in every report made with the defaults, and lp-report reads
`impact/1` only. `max_counted_nodes` never changes a verdict it lets through (the size check
only reads); `is_clone_budget` can (AN-04 fallback), so both are named. Test:
`size_limit_tests::only_settings_other_than_the_defaults_are_named_in_the_report`.

**IM-30 One contributor per variable-index access (2026-12-18; ADR-0061, `lp-analysis/8`).**
The IM-17 `incompleteness` member comes from lp-slice `Incompleteness::of_nodes_in`, which now
lists the element locations an op reaches through its own variable-index access as one
contributor for that location with an `elements` list (lp-slice S-15) instead of one
contributor per element. Verdicts, rules, paths, `top` and `counts` are unchanged; the text
`why widened` block prints each contributor with `Contributor::render_line` (the same line as
before, plus `(n elements: …)` on grouped ones), so the 20-line cap (IM-22) now covers more
ops. SYNTHETIC S-03 (`LP_BENCH_REPS=4`, `--rules --revalidation`): 47,824 → 11,956
contributors, JSON 24.7 → 18.1 MB, verdicts equal (49 unknown, 1 affected).

## Deviations from the specification

| Spec | Deviation | Reason |
|---|---|---|
| §g.3 | Rule `device` between V3 and V4 (IM-09) | §f.7 has no node for device-level changes; unknown is the only safe verdict |
| §g.3 | Rule `unmapped` after `device` (IM-27) | A semantic change whose unit/op seed has no node cannot be traced; unknown is the only safe verdict (AN-08) |
| §g.3 V3 | Split into three rule texts (IM-04) | Explains why the path is widened |
| §g.3 V4 | Attestation (API only) and the vendor compare list (RC-07, only under its conditions) establish unchanged status; no L5X `SignatureID` | No L5X frontend; fail closed when the list or its scope is in doubt |
| §m O-27 | "With the vendor compare → not affected" reachable when no change reaches the protected body; a change that reaches it gives V3 (IM-08) | The protected body reads `Top` |
| §g.3 qualifiers | `restart-only`/`timing` from record tags, not from path start nodes (IM-06) | Same result for `Init` seeds; also covers timer-preset op seeds |
| §g.4 | Unchanged units include `renamed` (equal `unit.sem`) | §g.4 is defined on equal `unit.sem` |
| §g.3 | §f.8 class not attached (lp-diff DF-14) | Out of scope for M5 part A |
| §h inputs | Plan from the register: `Code(t)` and tags empty (RV-01) | The register has no such fields; the API supports them |
| §h S5 | Reason cites k distinct change seeds and the impact hash, not the slice size (RV-02) | The report keeps no slice sizes; adding them would change the pinned report form |
| §h S6 | Every `io-address` record gives an item, not only locations in a slice or F-I/O channels (RV-05) | Superset; FR-038 asks for every changed I/O address |
| §h S7/S8 | Also for unknown functions, and whenever a tagged record is among the function's decisive changes, not only with the qualifier (RV-06) | RV-04: unknown suggests at least what affected would |
| §h | Tests of functions without a verdict are suggested (S2, RV-03) | They cannot be excluded |
| §h | Rule id `no-test` for the flag (RV-07) | §h names the flag but gives it no id |
| §h | The engineer's final scope is not stored (RV-08) | M6 evidence record |
| §i inputs | Typed JSON list only; no CSV, no PDF (RC-01) | No documented vendor export format; PDF stays an attachment in M6 |
| §i matching | Exact, case-sensitive names; case variants offered as candidates (RC-02) | TIA name case rules `UNVERIFIED` |
| §i R1 | Also for listed units LogicProof sees changed outside the compare scope (RC-05) | §i's `L` excludes them; the misclassification candidate explains it |
| §i R3 | A block-number mismatch is R3 (RC-02) | §i names the number as a secondary check without a rule |
| §i `L_dep` | Syntactic op accesses; `Top`, opaque bodies and absolute addresses not inspected (RC-03) | Same coarse view as lp-model's task summaries |
| §i | Dispositions are not recorded here (RC-05) | M6 record (AN-10); the CLI exits 1 while findings exist |

## Oracle coverage (§m.2)

`tests/oracles.rs` covers O-01, O-02, O-03, O-04, O-08/O-08b, O-09, O-11, O-12, O-14a/b, O-16,
O-17/O-17b, O-18, O-19, O-20, O-21, O-22, O-23/O-23b, O-24, O-25a/b, O-27 (V3 and V4 +
attestation), O-29a/b, O-30, O-31, O-33; O-06a/b and further diff scenarios are in
`lp-diff/tests/diff.rs`; O-35 (a, b) in both crates' `tests/determinism.rs`.

§h, `tests/scope.rs`: O-02 scope (tests of SF-1 not suggested, S5), O-08 (S7 item and
`timing`-tagged tests), O-30 (S8 item), S6 on an I/O-address change, S1 with path, S2 (V3
unknown, and a draft function), S3/S4 on an API plan, the `no-test` flag, determinism, wording,
and the RV-04 property.

§i, `tests/reconcile.rs`: O-34a (tag-table address read by `FB_Safe` → `L_dep`, no mismatch;
without the entry → R2), O-34b (R1), O-34c (R4, both directions), R1 noise and unknown-name
cases, R3 (block number), filter scopes, O-27 with the vendor list (not named → established →
not affected; named → V4 unknown; uncertain scope or an unresolved name → nothing established),
strict input, determinism and entry-order independence. O-34 uses the typed list of RC-01, not
a vendor file.

Not covered: O-05, O-10, O-26, O-28 (need LAD/FBD fixtures with `PContact`, unknown parts,
EN/ENO wiring), O-07 and O-32 (§f.8), O-13 and O-15 (slice/boundary level, no seeds), O-35c
(cross-platform; CI matrix).

## Open questions

1. `UNVERIFIED`: what a know-how-protected block's code can access. lp-graph models it as
   `Top`; whether TIA exports expose any operand information for KHP blocks is not confirmed.
2. `UNVERIFIED`: pin-level semantics behind `K` flags (e.g. `PContact`), which decide the
   `coarse` qualifier (INSTRUCTION_SEMANTICS.md §3.2).
3. Should *affected* via a device-level change be possible (e.g. a process-image model change
   on an output's address)? Currently such changes give *unknown* (IM-09).
4. Attestation record format and who may attest (IM-07): founder / safety advisor.
5. `UNVERIFIED`: which F-blocks the TIA filter "Compare only F-blocks relevant for
   certification" includes; whether the compare lists blocks that only use a changed tag
   address ([S28] §10.5 suggests it may); whether block names compare case-sensitively. A pilot
   export pair with its compare printout would settle RC-02..RC-04.
6. Should a typed vendor list establish unchanged status (RC-07) before the M6 record captures
   who typed it? Today it does, under the RC-07 conditions, and the report names the source.
   Founder / safety advisor to confirm.
7. A validation-plan file with `Code(t)` and tags (RV-01): format and owner (with the M6
   evidence record, or an extension of the register).
