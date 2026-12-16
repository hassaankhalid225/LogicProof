# lp-impact design notes (M5 part A)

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
```

`lp-slice` is used through its public API only: `seeds`, `tiers`, `reach`, `WitnessTree`,
`render`, `Criterion`, `SliceMode`, `Tier`, `Cost`. No additions to `lp-slice` were needed.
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
equal L5X `SignatureID`, the vendor compare list, or a recorded user attestation. M5 part A
has no L5X frontend and no vendor compare (§i), so only attestation exists:
`ImpactOptions::attested_unchanged` (unit SIK or name). The CLI does not expose it yet; it
must come with a recorded attestation (who, when) in the evidence workflow (M6+).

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

## Deviations from the specification

| Spec | Deviation | Reason |
|---|---|---|
| §g.3 | Rule `device` between V3 and V4 (IM-09) | §f.7 has no node for device-level changes; unknown is the only safe verdict |
| §g.3 V3 | Split into three rule texts (IM-04) | Explains why the path is widened |
| §g.3 V4 | Only attestation establishes unchanged status (IM-07) | No L5X `SignatureID` or vendor compare yet |
| §m O-27 | "With the vendor compare → not affected" only reachable for V4 via attestation; a code change elsewhere gives V3 (IM-08) | The protected body reads `Top` |
| §g.3 qualifiers | `restart-only`/`timing` from record tags, not from path start nodes (IM-06) | Same result for `Init` seeds; also covers timer-preset op seeds |
| §g.4 | Unchanged units include `renamed` (equal `unit.sem`) | §g.4 is defined on equal `unit.sem` |
| §g.3 | §f.8 class not attached (lp-diff DF-14) | Out of scope for M5 part A |

## Oracle coverage (tests/oracles.rs, §m.2)

Covered: O-01, O-02, O-03, O-04, O-08/O-08b, O-09, O-11, O-12, O-14a/b, O-16, O-17/O-17b,
O-18, O-19, O-20, O-21, O-22, O-23/O-23b, O-24, O-25a/b, O-27 (V3 and V4 + attestation),
O-29a/b, O-30, O-31, O-33; O-06a/b and further diff scenarios in `lp-diff/tests/diff.rs`;
O-35 (a, b) in both crates' `tests/determinism.rs`.
Not covered here: O-05, O-10, O-26, O-28 (need LAD/FBD fixtures with `PContact`, unknown parts,
EN/ENO wiring), O-07 and O-32 (§f.8), O-13 and O-15 (slice/boundary level, no seeds), O-34
(§i), O-35c (cross-platform; CI matrix).

## Open questions

1. `UNVERIFIED`: what a know-how-protected block's code can access. lp-graph models it as
   `Top`; whether TIA exports expose any operand information for KHP blocks is not confirmed.
2. `UNVERIFIED`: pin-level semantics behind `K` flags (e.g. `PContact`), which decide the
   `coarse` qualifier (INSTRUCTION_SEMANTICS.md §3.2).
3. Should *affected* via a device-level change be possible (e.g. a process-image model change
   on an output's address)? Currently such changes give *unknown* (IM-09).
4. Attestation record format and who may attest (IM-07): founder / safety advisor.
