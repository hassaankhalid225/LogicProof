# lp-diff design notes (M5 part A)

`lp-diff` computes the semantic diff of two LPIR project models
(`docs/architecture/ANALYSIS_SPEC.md` §f.1–§f.7; FR-030..FR-034). It needs no graph: seeds are
graph-independent references that `lp-impact` maps to ScanDG nodes. Decisions are DF-xx with
spec references; deviations and open questions are at the end. All fixtures under `tests/`
are SYNTHETIC (self-authored SCL and SimaticML), not vendor exports.

## Public API

```rust
pub fn diff(old: &ProjectModel, new: &ProjectModel, &Catalogue, &DiffOptions) -> Result<ChangeSet, DiffError>;
pub fn diff_devices((&Sik, &Device), (&Sik, &Device), &Catalogue, &DiffOptions) -> Result<ChangeSet, DiffError>;
pub struct DiffOptions { theta_unit: Frac /* 4/5 */, theta_net: Frac /* 1/2 */, lcs_cell_limit: u64 /* 4_000_000 */ }
pub struct ChangeSet { records: Vec<ChangeRecord>, units: Vec<UnitMatch>, renames: Renames, notes: BTreeSet<String> }
impl ChangeSet { semantic(), is_empty(), unchanged_units(), to_value(), to_json(), hash(), render_text() }
pub struct ChangeRecord { id, categories, tags, semantic, element_old, element_new, value_old,
                          value_new, edits: Vec<Edit>, source_old, source_new, seeds_old, seeds_new, note }
pub enum SeedRef { Op{unit,net,op}, Unit{unit}, Entry{unit}, Init(LocRef), Ext(LocRef), Io(LocRef), Access(LocRef), Device }
pub fn vendor_cross_check(&ChangeSet) -> Option<Vec<String>>;   // §f.8 hook, DF-14
```

## Decisions

**DF-01 Scope and preconditions (§f.1).** `diff` compares the model's device of each version
(`ProjectModel::device`); `diff_devices` takes any pair. §f.1 (same tool, `canon` and
catalogue) holds by construction in the CLI: both folders are ingested by the same binary in
one run. A stored snapshot from another tool version is not accepted by any API here, so no
rebuild logic is needed yet; when snapshots are persisted (M6+), the caller must check the
tool/canon/catalogue versions before calling `diff`.

**DF-02 Level 1: units (§f.3 L1 steps 1–3).** (1) Same SIK → pair. (2) Unmatched units grouped
by (kind, `unit.sem`); within a group, old and new SIKs are zipped in SIK order → *renamed*.
(3) Remaining pairs of the same kind with Dice ≥ `θ_unit` → *renamed and modified*, greedy by
(similarity desc, old SIK, new SIK). The Dice multiset is the op hashes of the body
(`NetworkOps::op_hashes`); for a unit without a body (DB, UDT, opaque) it is the semantic
hashes of its interface declarations. Similarities are exact fractions (`Frac`, D-02). Two
units that are both empty are never paired by similarity.

**DF-03 Declarations (§f.3 L1 step 4).** Members of matched units are matched by name. Unmatched
members are grouped by their canonical form without name (type, start value, attributes...);
a group with exactly one old and one new member is a rename. Ambiguous groups stay
removed + added (reports more, never less).

**DF-04 Tags.** Global tags are matched by SIK, then like members (DF-03): unique
(type, address, attributes) pairs are renames; ambiguous groups stay removed + added.

**DF-05 Rename-aware normalisation.** Before comparing, the old version's ops and expressions are
rewritten through the matched renames (units, tags, members; `norm.rs`), so an op that differs
only by a renamed callee, tag, DB or member compares equal: renaming `"Door1"` to `"DoorA"` gives
one informational `renamed` record and no change in its readers. Normalised values mirror the
`op` hash input of `lp-ir` (commutative operands sorted by canonical bytes, literals by value).
They are compared, never hashed or emitted, so no canonical form of `lp-ir`/`lp-canon` changes.

**DF-06 Level 2: networks (§f.3 L2).** Network keys are the per-network op-hash sequences after
DF-05. (1) LCS alignment (DF-17) → *unchanged*. (2) Unaligned networks with an equal key
elsewhere → *moved*; semantic only if a network with a conflicting access (overlapping
write/write or write/read, `access.rs`) changed its relative order, else informational.
(3) Inside each gap, pairs with Dice ≥ `θ_net` → *modified* (greedy). **Addition:** when the
same number of networks is left on both sides of one gap, they are paired in order as
*modified* instead of reported as removed + added. Without this, a one-network edit that
changes most of the op hashes (e.g. a new call target) became "network removed, network
added", which loses the localisation of FR-033. Seeds are the same either way, so impact is
unaffected.

**DF-07 Level 3: ops and edits (§f.3 L3, FR-033).** Ops of a matched network pair are paired by:
equal normalised value → (kind, target) → `UId` hint (kinds agree) → remaining ops of the
same kind when both sides have equally many. For a pair with different values, a simplified
GumTree-style walk (`walk.rs`) localises the edit: equal subtrees are skipped top-down;
commutative operand lists compare as multisets; leaves give an `Edit {at, category, old, new}`:
literal → `parameter` (`timer-preset` at a timer preset pin, DF-15); location, pin, instance,
or a location replaced by a literal → `wiring`; callee → `call-target`; operator, op kind or
tree shape → `logic`. Unpaired ops give their own `added`/`removed` op records.
Rendered values show normalised operand order, so `"b" AND "a"` renders as `"a" AND "b"`.

**DF-08 Order (§f.5 `order`, O-06).** `unit.sem` excludes document order (IR-32), so a unit with
equal `unit.sem` can still have an order swap of graph ops. For such units the network pass
runs anyway when the document order differs (`doc_order_differs`); an `order` record is made
only if two unordered ops with a conflicting access (IR-23) swapped their document order.
Otherwise the unit stays *unchanged* (O-06b: zero changes). Seeds: both ops of the pair.
When a matched network has no op change but its `OpOrder::Partial` relation (transitive
closure, over op keys) differs, one conservative `order` record seeds the network's ops.

**DF-09 Attributes and HMI access (§f.5 `attribute`, `hmi-access`).** Declaration attributes are
compared one by one (`attributes.<name>`). An attribute whose name starts with `External`
(`ExternalAccessible`, `ExternalVisible`, `ExternalWritable`) gives category `hmi-access` and an
`Ext(l)` seed; other attributes give `attribute` and an `Access(l)` seed. `Declaration.hmi`
(not set by the current parsers) gives `hmi-access` too. The meaning of these attributes for
HMI/OPC UA/web-server write access is taken from the SimaticML attribute names only and is
`UNVERIFIED` against vendor documentation (see open questions).

**DF-10 Control flow (§f.5 `control-flow`, O-19).** `control.rs` recomputes control-dependence
parents of every op from the IR alone (segments, fall-through, jumps to labels, returns,
post-dominators with a virtual exit; same construction as `lp-graph` G-11). A matched,
otherwise unchanged op whose parent set (mapped through the op pairing) changed gives a
`control-flow` record seeding the op. Zones (L5X MCR) are not modelled: no Rockwell parser
exists yet; revisit with the L5X frontend.

**DF-11 Tasks and F-runtime groups.** Tasks are compared by SIK: kind, priority, period,
roots (after DF-05 renames), class and the restart-only flag (category `attribute`; a task
only in one version is `added`/`removed`). The `$unscheduled` pseudo-task of `lp-model`
(uncalled units) is skipped: it is derived from the call graph, and every change to it is
already a change of a call. A task renamed together with its OB is not reported separately
(the unit record carries it). A task whose only change is its class is informational: the
class is derived from the call graph and the call changes are records themselves (DF-19;
ADR-0025). Runtime groups: a change of only cycle/monitoring times gets the
`timing` tag; a change of only the group signature and/or the member list is informational
(evidence, not code): members are derived from the call graph, and seeding the main block for
them flagged every function of the group (ADR-0025 F-1; the moved units get DF-19 records).
Seeds: the roots of the task (`Unit`), or `Device` when roots are unknown; for a group, its
main block (or all members when the main block is unknown). Whether a monitoring-time change
should be `timing` rather than plain `attribute` is a product choice, see open questions.

**DF-12 Hashes and canonical form.** Change ids and the change-set hash use the existing
`HashKind::Analysis`; no hash kind is added and no existing canonical vector changes.
The id is the Analysis hash of `{"schema":"logicproof.diff-change/1","change":<record
without id>}`, which separates record ids from other Analysis-kind hashes. The change-set JSON
is `{"schema":"logicproof.diff/1", changes, units, renames, notes, summary}`; records are
sorted by (element_old, element_new, id), all sets are BTree. `tests/determinism.rs` pins the
change-set hash of a fixed fixture; changing the form needs a deliberate update there.

**DF-13 Seeds (§f.7, AN-06).** Seeds are graph-independent (`SeedRef`), one set per version:
modified/removed elements seed the old version, modified/added elements the new one.
- op change → `Op` (all its nodes in every frame); added/removed network or unit → its ops or
  `Unit`;
- start value / retain → `Init(l)` (tag `restart-only`); HMI access → `Ext(l)`;
  address / I/O binding → `Io(l)` + `Access(l)`; type and other declaration changes →
  `Access(l)` (every reader and writer of `l`, plus its `Init`/`Ext`/`In`/`Out`);
- interface change of `U` → `Entry(U)` (`Fi`/`Fo`), every call op of `U`, and every
  declaration typed with `U` (instance DBs, multi-instances);
- control-flow / order → the affected ops; device-level change → `Device` (DF-16).
Informational records (rename without content change, non-semantic move) carry no seeds.

**DF-14 §f.8 hook.** The equivalence check (BDD classes) is out of scope for M5 part A.
`vendor_cross_check(&ChangeSet) -> Option<Vec<String>>` is the documented extension point for
the later §f.8/§i work and returns `None`. Change records do not yet have a `class` field;
adding it later is additive (new optional member) and changes record ids, so the pinned hash
in `tests/determinism.rs` must then be updated deliberately.

**DF-15 Timer presets (§f.5 `timer-preset`, §f.6 `timing`).** A literal edit is `timer-preset`
only at an input pin named `PT`, `PRE` or `PRESET` (case-insensitive) of a stateful op whose
catalogue entry has `timed: true`. All other literal edits are `parameter`. Which pin is the
preset is therefore decided by the catalogue entry plus this name list; vendor instructions
with other preset pin names fall back to `parameter` (reports the change, without the
`timing` tag).

**DF-16 Device-level changes.** Processor type, safety level, safety info and process-image
model are compared; a difference gives one `attribute` record with a `Device` seed, which
`lp-impact` turns into *unknown* for every function (no localisation). Device signatures are
informational: they are evidence that something changed, the code changes are listed
separately.

**DF-17 LCS alignment (§f.3 L2 step 1, D-03, D-11).** Common prefix and suffix are aligned first;
the middle uses a dynamic program bounded by `lcs_cell_limit` cells (a count, never time).
Over the limit the middle stays unaligned and a note is added: more networks go to similarity
pairing, never fewer changes. Backtracking prefers a diagonal step, then an old-side step, so
the alignment is unique. This is a plain LCS, not Myers' algorithm; the results are the same
length-optimal alignments, with the tie-break fixed by D-11.

**DF-18 Opaque bodies.** Two opaque bodies compare equal when the whole `OpaqueBody` is equal
(reason, content status, digest). A body that changes between networks / opaque / none
gives one `logic` record with a `Unit` seed. An invisible-content body that did not change
gives no record; the content behind it is handled by rule V4 in `lp-impact`.

**DF-19 Execution-context changes (ADR-0025 F-2).** For every matched code unit that is not an
OB, the contexts that execute it are compared as version-independent labels: a task by its OB
(old OB SIKs mapped through the renames), an F-runtime group by its SIK, `$unscheduled` by
name, and "not called" (lp-model LM-18). On a difference one `attribute` record (element
`Unit`, edit `at: "execution"`, old/new text) seeds the whole unit (`Unit`) in every version in
which it executes. Why: the call op's own record does not reach callee ops that read nothing
from the call site, and the callee's cross-task edges start at its own ops (lp-graph G-06), so
a unit that starts or stops running in a task needs its own seed. A unit that becomes called
in v2 is therefore a normal change and its body counts; one that stops being called is seeded
in v1. Moves between `$unscheduled` and a task (task model not confirmed) also give a record:
more seeds, never fewer (sound; may add false positives, measured by lp-eval).

**DF-20 Seeds of local declaration changes (ADR-0025 F-1).** A changed declaration seeds the
unit's entry nodes and every call op of the unit only when it is a parameter
(`Input`/`Output`/`InOut`/`Return`) or an interface member that is not `Static`/`Temp`/
`Constant`. A static, temp or constant is not passed at a call: its users inside the unit and,
for statics, the instance storage of every declaration typed with the unit (`Access` seeds,
unchanged) carry the change. Seeding the call ops seeded every implicit global of the call
(`Link` nodes), i.e. every output the unit writes.

**DF-21 Result references compare by pairing (ADR-0025 F-5).** Normalised op values refer to
another op's result by that op's content key (`{"k":"result","op":K}`), so a change of a
producer (e.g. a timer's preset) also changed every consumer's key (the coil reading `Q`) and
gave a spurious `wiring` record. Within a network pair, old keys of paired ops are mapped to
their partners' keys (keys shared by ops whose partners differ are ambiguous and not mapped);
a paired op that is equal after mapping is unchanged, otherwise its edits are computed from the
mapped value. The producer keeps its own record (`timer-preset`, tag `timing`) and the graph
carries its effect to the consumer.

**DF-22 Program moved between tasks (holdout2 F-5).** When only the program list (roots) of a
declared task changes, the task record seeds only the moved programs (in the old list only, or
in the new list only): their execution context changed. The programs that stay get one
informational record (edit `roots.timing`, tag `timing`, not semantic): their task runs more or
less work, which can change its timing, and timing is not modelled (ANALYSIS_SPEC §a.9). Every
other task edit (kind, priority, period, class) still seeds the task's whole code.

**DF-23 Startup code is restart-only (holdout2 F-7, ANALYSIS_SPEC A-04a).** After the
execution-context step, a record whose element lies in a code unit that, in every version where
it exists, only `restart_only` tasks execute gets tag `RestartOnly` and is resealed. Units with
no context (not called, `$unscheduled`) are not tagged.

**DF-24 Moved statements (holdout2 F-8).** In a straight-line text network (`OpOrder::Sequential`,
or one CFG block whose ops are in list order) where every op is an assignment, set/reset, edge
or stateful instruction, an op that is only removed at one place and added at another with
equal normalised content (unique on both sides) is one `moved` record. Seeds: only readers whose
input changed by the move (a same-scan read became a previous-scan read or the reverse), and
both writers when two writers of a location swapped. The edit `order/op<i>` names the old and
new dependence ("... reads what op0 writes in the previous scan (next-scan dependence)"). A move
with no such conflict is not semantic. Calls, jumps and other ops keep the conservative removal
plus addition (calls may access globals that `op_access` does not list). The explanation path
still starts at the reader (ANALYSIS_SPEC AL-10, holdout2 F-9).

**DF-25 Data-block start values of a `BEGIN` section (holdout2 F-3).** lp-lower keeps them as
unit attributes `init:<canonical location>` (L-14). They are compared apart from the other unit
attributes: changed keys give one `restart-only` record whose seeds are `Init` of the members
the keys name (key prefix `init:{"root":{"k":"local","name":<member>}`), or of every member of
the unit when a key names none (unparsed text). Before, such a change seeded only
`Unit { db }`, which has no graph node, so the change was lost (not affected).

**DF-26 Contexts that reach a unit only through unknown code (holdout3 F-4, ADR-0057).** lp-model
gives every context that may call unknown code every code unit in `reach` (LM-10); `known_reach`
holds what known calls reach (LM-22). The execution labels of a unit mark a context outside
`known_reach` with " (only through unknown code)". When only such labels differ between the
versions (an unknown call was added or removed in their reach), the record is informational
(no seeds): the unknown call is its own record, its op reads and writes `Top`, so every path
through it is widened (V3), never one-hop *affected*. Before, the F-block that an unresolved
`SQR` in a standard FB "might call" was seeded as a whole, and every safety function became
*affected* through its own unchanged code. Soundness: if a context newly may call unknown code,
either an unknown call op changed (seeded itself) or a unit containing one newly runs there
through known calls (its definite labels changed: seeded as a whole, its unknown call op
included); either seed reaches `Top`.

**DF-27 Unit-level changes of data units (holdout3 C-2, ADR-0057).** A unit seed maps to the
code and entry nodes of the unit's frames; a data block has none, so a change of its unit
attributes (`lp.db.based_on` `IEC_COUNTER` -> `IEC_SCOUNTER`, the optimised-access flag, the
safety class, protection) or of its body was lost (`unmapped_seeds`, then *not affected*).
`unit_seeds` now seeds what such a change can alter: a global or instance DB -> every access of
the whole block (`Access(db, [])`, which maps to every interned location under the block, its
`Init`, `Ext`, `In` and `Out` nodes, §f.7 "type change -> every op that reads or writes l"); a
UDT -> every declaration typed with it; a tag table -> nothing (its tags are compared one by
one in `tags()`, the table has no storage of its own); any other unit -> the unit seed as
before. Added and removed units use the same seeds plus their former ones. lp-impact answers at
least *unknown* for a unit seed it cannot place (IM-27).

## Deviations from the specification

| Spec | Deviation | Reason |
|---|---|---|
| §f.3 L2 step 3 | Equal-count leftovers in a gap are paired as *modified* (DF-06) | Keeps FR-033 localisation for one-network edits; seeds unchanged |
| §f.3 L2 step 1 | DP-based LCS with count limit, not Myers (DF-17) | Simpler; deterministic tie-break; same optimum |
| §f.3 L3 step 2 | Simplified GumTree-style walk, no bottom-up recovery (DF-07) | Ops are small trees; edits still name operand, constant, pin or sub-expression |
| §f.4 | Record has `edits` (list) besides `value_old`/`value_new`, plus `semantic`, `tags`, `note` | FR-033 needs several localised edits per record; informational records must be kept apart |
| §f.5 `control-flow` | Zones (MCR) not modelled (DF-10) | No L5X frontend yet |
| §f.5 `hmi-access` | Derived from `External*` attributes (DF-09) | `Declaration.hmi` is not populated by the parsers |
| §f.2 | L5X `Use="Context"`, encoded AOI bodies, `SignatureID` not handled | No L5X frontend yet |
| §f.8 | Not implemented; hook only (DF-14) | Out of scope for M5 part A |

## Not in scope here

§f.8 equivalence classes; vendor reconciliation (§i); L5X specifics; persisted snapshots.

## Open questions

1. `UNVERIFIED`: evaluation order of unordered graph ops in TIA Portal LAD/FBD networks (IR-23).
   `order` treats document order as the only observable order; whether TIA executes in
   `Parts` order is not confirmed.
2. `UNVERIFIED`: semantics of `ExternalAccessible` / `ExternalVisible` / `ExternalWritable` for
   HMI, OPC UA and web-server write access (DF-09). Only the attribute names are used.
3. `UNVERIFIED`: preset pin names of vendor timer instructions beyond `PT`/`PRE`/`PRESET`
   (DF-15).
4. Should an F-runtime-group cycle/monitoring-time change carry the `timing` tag (DF-11)?
   The spec's `timing` tag names timer presets only; the tag is applied as the nearest
   meaning. Founder / safety advisor to confirm.
5. Thresholds `θ_unit = 4/5` and `θ_net = 1/2` are the spec defaults; no corpus measurement
   yet (M5 acceptance suite and corpus work).
