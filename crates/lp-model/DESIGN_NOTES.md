# lp-model design notes (project linking and model, M4 preparation)

Decisions taken while implementing multi-file linking and the project model (`lp-model`) and the
folder intake that feeds it (`lp-intake`), against `docs/architecture/IR_SPEC.md` (LPIR v1),
`ANALYSIS_SPEC.md`, ARCHITECTURE §5/§8/§9/§21 and PRD FR-001..FR-020. Vendor facts marked
**UNVERIFIED** come from public sample files or general knowledge, not from Siemens
documentation. Where something is not known, the model widens (more tasks, more callees, more
aliases), never narrows. It produces evidence and flags for review; it does not decide safety.

Entry points: `lp_model::link` (generic linker), `lp_model::ProjectModel::build`,
`lp_intake::{walk, ingest}`. CLI: `logicproof ir <folder>`, `logicproof inventory <folder>`.

## LM-01 Who lowers: a generic linker with a lowering closure
`lp-lower`, `lp-simaticml` and `lp-sd` depend on `lp-model` (they use `GlobalScope`), so
`lp-model` cannot call them. `lp_model::link(files, options, lower)` takes a closure
`lower(index, &GlobalScope) -> LoweredArtefact`; `lp-intake` (which depends on every frontend)
supplies it (`ingest::link_entries`). The closure must be deterministic. **Open question:** the
analyzer will need the same dispatch; for now it lives in `lp-intake`.

## LM-02 Passes to a fixpoint (two-pass build generalised)
Pass 1 lowers every file with an empty scope; pass *k*+1 lowers every file with the scope
merged from pass *k*. The build stops when the merged scope is unchanged (a DB member typed with
a UDT from a third file can need pass 3; the plant fixture needs 3) or after
`LinkOptions::max_passes` (default 4, clamped to 2..=8 = `MAX_PASSES`), with warning
`link.scope-not-converged`. The pass limit is a count, never a time (D-03). Files are lowered
in the order given; `lp-intake` sorts by normalised path bytes (D-06). All public samples
converged in 2-3 passes.

## LM-03 Merging per SIK; duplicates and conflicts fail closed
Units and tags are merged by SIK (IR-25):
- one definition → kept (`single`);
- several with equal `unit.sem` (tags: equal canonical semantic form) → the first in path order
  is kept, provenance of all is appended, **blocking** `link.duplicate-unit` /
  `link.duplicate-tag` (`duplicate-identical`). The analysis can still run, but the result is
  flagged.
- several that differ → the unit is replaced by an opaque stand-in: body
  `Opaque{reason: Other("conflicting-definitions"), Invisible, digest}` where the digest is
  over the sorted `unit.sem` hashes of all definitions (order-independent), attributes
  `lp.link.conflict` and `lp.link.kinds` (semantic), interface kept only if all definitions
  agree; a conflicting tag gets `Type::Opaque("conflicting-definitions:<digest>")` and an
  unknown address. **Blocking** `link.conflicting-definitions`. Callers of it get an *unknown*
  call edge (LM-06), so nothing is silently picked.
- names equal after ASCII case folding but different SIKs → warning `link.case-clash` (IR-05:
  Siemens matching is case-sensitive; a reference with another spelling stays ambiguous, L-03).
  Namespaced units compare by qualified name (LM-16).
- `link.sik-collision` (a unit and a tag with one SIK) cannot happen with today's SIK prefixes;
  it is reported rather than lost.

## LM-04 Global symbol table
`Linked::scope` is the scope of the last pass: blocks, types and tags of all files, first
definition (path order) wins for lookup, exact-then-folded lookup of `NameTable` (IR-05, as in
`lp-lower` L-03). `Linked::definitions` lists every SIK with its defining files and status.

## LM-05 Types across files
`TypeTable` indexes UDTs (from unit interfaces; `lp.type.def` attribute) and FB/AOI
interfaces. `member_type` follows `UserType`, `FbInstance`, struct fields and array elements
across files (alias depth ≤ `MAX_TYPE_DEPTH` = 64). A missing or conflicting type stays opaque
with a reason. UDTs that contain themselves are found by `recursive_udts` → **blocking**
`model.recursive-type` (the layout is unknown).

## LM-06 Call graph (IR-11, CR-3)
Edges from L3 `Call` ops with `Callee::Unit`. Everything that may call code we cannot see is an
edge to *unknown* (`Top`): unresolved callees, opaque bodies (know-how protection, STL, GRAPH,
unsupported versions, parse failures, conflicting definitions), missing bodies, and opaque ops
other than plain instructions (`UnknownInstruction`, `PointerTarget`, discarded results and
`unverified-semantics` are not calls). For SD graphical networks (IR-39) and graph networks made
opaque by a parse failure, the L2 `Call` nodes are resolved by name or through their instance
(instance DB → its FB; local multi-instance → the member's FB type), `CallVia::Graph`.
Recursion: iterative Tarjan SCCs; each cycle gives warning `model.recursion` (IR-11, analysed
context-insensitively). `reach(roots)` returns the reachable set and whether unknown code may
be called.

## LM-07 Instance tree
Roots: every instance DB (FB from `lp.db.based_on`, looked up from the DB's namespace) and every
instance-typed member of a global DB. FB statics/in-outs of FB or system-FB type expand
transitively (array members as `name[*]`), iteratively, with budget `MAX_NODES` = 200,000
(`model.instance-budget`) and depth `MAX_DEPTH` = 32 / type cycles (`model.instance-cycle`).
Call sites are attached from `Call` and `Stateful` ops (`Db` root → the DB node; `Local` in an
FB static → that member under **every** node of the FB type, CI) and from L2 `Call` nodes of
provisional graph networks. Instances passed as parameters (`InOut`/`Input` of FB type) are
recorded as unmatched `parameter-instance` and widen the contexts of every node of that type.
Contexts: a root runs in the contexts of its calling units; a child in parent ∩ callers, or all
of the parent's contexts when it has no matched call site (data-only access, or a call hidden
in an opaque network); plus every context that may call unknown code.

## LM-08 Tasks from OBs
Every OB is a task rooted at the OB (IR §4.4). Kind: user/agent hint, else the exported
`SecondaryType` (attribute name **verified** in public SimaticML exports, e.g. marzetouna MIT
sample: values `ProgramCycle`, `CyclicInterrupt`, `Startup` observed), mapped by a table whose
other entries (`TimeOfDay`, `TimeDelay`, `HardwareInterrupt`, error OBs ...) are general
knowledge, **UNVERIFIED** → `FactSource::Inferred`. Unknown → `Fact::Unknown` + info
`model.task-kind-unknown` (treated as a cyclic task that may preempt and be preempted, A-01).
SIMATIC SD and SCL sources carry no OB kind (UNVERIFIED that they never do) → unknown. Priority
only from a hint or an exported `PriorityNumber` (attribute name **UNVERIFIED**, not seen in any
sample) → mostly unknown; priorities are never used to prune interleavings (A-01). Period
always unknown. `restart_only` (startup OBs) only from a hint: treating a startup OB as cyclic
only adds interleavings. No OB at all → warning `model.no-tasks`.

## LM-09 F-runtime groups (A-03, IR §4.4)
F-runtime groups (main safety block, calling OB, cycle time) are not part of block exports
(research/08 §1.4; **UNVERIFIED** that no Openness export carries them). Hence:
- from `ModelHints::runtime_groups` (user/agent; source `User` by default) when given;
- otherwise **inferred**: every F-code block (unit safety class Safety, code, not an OB) that no
  other F-block calls is the main block of its own group (the IR §4.4 rule for an unknown main
  block). Warning `model.rtg-inferred` asks the user to confirm. Over-inference (e.g. an F-FC
  only called from standard code) adds groups, i.e. more interleavings, never fewer.
- calling task: the single OB task that reaches the main block (`Inferred`); none or several →
  unknown with the reason.
- members: everything the main block reaches. Warnings: `model.rtg-calls-unknown`,
  `model.rtg-reaches-non-f-code`, `model.rtg-duplicate-id`; an F-block also called from
  standard code → `model.f-block-called-from-standard`.
Each group is its own context (A-03), in addition to the calling OB's task.

## LM-10 Which tasks can execute a POU (FR-018)
`TaskModel::pou_contexts`: for each code unit, every context (task, F-runtime group,
`$unscheduled`) whose reach contains it. A context that may call unknown code may execute
every non-OB code unit. Code that no OB or group reaches is put in the pseudo-task
`$unscheduled` (warning `model.unscheduled`; an OB may be missing from the export, A-09), so it
still gets cross-task edges. Task class: Safety if the reach contains F-code, unknown if it may
call unknown code, else Standard (Inferred).

## LM-11 Op access summaries
`access::op_access` gives reads/writes of one op (expressions walked iteratively). Unresolved
callees read and write `Top`; opaque ops contribute their declared reads/writes/state. Used for
model-level summaries only; the analysis (M4) has its own transfer functions.

## LM-12 Parameter passing and aliases (IR-19), context-insensitive
Siemens by-value/by-reference rules are **UNVERIFIED** (IQ-6), so every binding is copy-in/out
**plus** may-alias. `AliasModel::resolve(unit, loc)`: FB own-instance members → `InstT(fb)` +
path (through multi-instances to the innermost FB type); instance-DB members → the DB location
and `InstT(fb)` (merged instances, §b.6); FC formals and FB in-outs → own copy plus every actual
at every call site, resolved in the caller's frame, transitively (`MAX_ALIAS_DEPTH` = 16, then
`Top`). Undeclared locals and parameter instances widen. Being context-insensitive, an FC
called from two tasks with different actuals is reported as writing both actuals in both
tasks (over-approximation; visible in the plant fixture: `Scale` from the cyclic OB is listed
as writing `Motor`'s instance storage).

## LM-13 Model output, global access and safety-data writes
`ProjectModel::to_value` (canonical JSON) and `dump`: definitions, link passes, call graph,
tasks, groups, POU contexts, instances, bindings, global roots with writers/readers, and
`cross_task` (roots written in one context and read in another; root-level,
field-insensitive). `model.standard-writes-safety-data` (warning): a DB whose safety class is
Safety (e.g. `ProgrammingLanguage F_DB`, SD `S7_Safety`) may be written by code not classed as
safety code. Writes through `Top` are not listed per DB (they are in `cross_task` under `top`).

## LM-14 `project.sem` and the snapshot id
`project.sem` is `lp_ir::Project::sem_hash` over the one device `cpu0` (units by SIK →
`unit.sem`, tags, tasks, groups); it does not contain paths, so order-preserving renames and
file order leave it unchanged (property-tested). The snapshot id is `lp_ir::snapshot_id` over
(path, SHA-256) of **every file read**, whatever its format, so any changed byte in the folder
changes it (FR-008). Files not read (limits, links, collisions) are listed in the inventory with
a blocking reason instead. **Spec gap:** `lp_ir::Snapshot` requires an `ArtefactFormat` per file
and there is none for unrecognised files, so `lp-intake` emits its own document (inventory +
`snapshot_id` + tool versions) rather than a `Snapshot`. Tool versions: catalogue from
`LpCatalog::builtin()`, attribute table `"unversioned"`.

## LM-15 Intake: folders only, no ZIP
`zip` 9.x (`default-features = false`, `deflate-flate2`) passes `cargo deny`, but pulls in
getrandom, libc, zeroize, indexmap and typed-path, contains ~100 `unsafe` blocks and several
hundred unwrap/expect/panic sites, and flate2 needs a backend feature. Writing a bounded
inflate ourselves is out of scope. Decision: **folders only**. ZIP files (magic or `.zip`) and
TIA project archives (`.zapNN`, `.apNN`, extension-based, UNVERIFIED beyond a `.zap17` seen in a
sample) are listed as `not-supported` with a warning telling the user to unpack/export. To be
revisited with ADR-level review (ARCHITECTURE §9.3 assumed ZIP support).

Walk rules (ARCHITECTURE §9.3, SECURE_DEVELOPMENT CR-2):
- `symlink_metadata` only; links (file, dir, relative) are never followed and are **blocking**;
  a root that is a link is refused. Between listing and reading, the opened file's dev/inode
  must equal the listed one (Unix), else blocking `changed-while-reading`.
- names that are not UTF-8, empty, `.`/`..`, or contain `/`, `\` or NUL are blocking;
  paths are normalised with `ArtefactPath::new` (IR-07a); paths equal after NFC + case folding
  (`ArtefactPath::collision_key`, now public) reject **all** members of the group (D-06).
- hidden directories are skipped (info for `.git`/`.svn`/`.hg`/`.bzr`, warning otherwise).
- limits (`IntakeLimits`, tighten-only, defaults are ceilings): 100,000 entries, 256 MiB per
  file, 4 GiB total, depth 64, 4,096-byte paths, 100,000 entries per directory. Directories are
  listed depth-first with entries sorted by name; files are read in normalised-path order, so
  where a limit cuts is deterministic.
- detection by content (ARCHITECTURE §8.2): XML root `Document`/`SW.*` → SimaticML,
  `RSLogix5000Content` → L5X (not supported, M3); `.s7dcl`/`.s7res` (text) → SD; `.scl` →
  SCL; `.db`/`.udt` → SCL only if they contain `DATA_BLOCK`/`TYPE` (TIA's use of these
  extensions UNVERIFIED); `.st` → IEC ST; `.awl`/`.stl` → not supported; everything else
  `unrecognised` (info). Every file not read has a reason.
- `.s7res` texts are applied to the `.s7dcl` with the same path stem; unpaired → info.

## LM-16 Namespaces across files
Units in a `NAMESPACE` are registered in the merged scope under `N.X`
(`link::register_unit`, the same rule as `lp_lower::namespace::register_unit`, L-17; parity
tested in `lp-intake`). Model-side lookups by name (instance-DB `based_on`, graph calls,
instance DB FBs in the alias model) go through `GlobalScope::block_in(namespace, name)`: a
plain name inside `N` means `N.R` or root `R`; both present → unresolved (never merged). The FB
of a DB reached through a qualified symbol is looked up from that symbol's namespace prefix
(imprecise for root names that contain a dot; they then stay unresolved or resolve as
written).

## LM-17 F-runtime group activation (ADR-0025 F-4)
A call of an F-runtime group's main block from an OB is the group's *activation*, not an
execution inside the OB's task: A-03 makes the group its own task "even if it is called from a
standard OB". After task classes are assigned (on the full reach, so a standard OB that calls
a main block keeps its class), each OB task's reach is recomputed with every group main block
as a stop node (`CallGraph::reach_until`). A task that may call unknown code still reaches
everything (LM-10). The group code then runs in exactly one context (the group), so lp-graph
builds no cross-task edges between two ops of the same F-block (which ignored kills inside the
block, A-08). The OB's call op still links to the main block in the group's context
(parameters, implicit globals; lp-graph G-18), and OB task and group still get cross-task
edges for every shared global (A-01). Info diagnostic `model.rtg-activation` lists each cut.
The F_Cell example had two contexts (the group and the calling OB's task) for this reason.

## LM-18 Confirmed task model and not-called code (ADR-0025 F-2)
`TaskModel::confirmed` is `Ok` only when the hints confirm the task model: the export has at
least one OB, every OB has a task hint, every hinted OB exists, and every hinted F-runtime
group resolves (main block present; calling OB, if given, present). Then code that no OB task
or group reaches (after LM-17, with unknown calls widening to all code) is *not called in this
version*: it goes to `TaskModel::not_called` (dump `pou X : not called`, JSON `not_called`),
Info diagnostic `model.not-called`, and gets no `$unscheduled` context. Otherwise the old rule
stays: unreached code runs in `$unscheduled` (it may be called by an OB missing from the export,
A-09). Sound by construction: the only narrowing needs a user/agent statement that the export
holds every OB, and any unresolved or indirect call keeps everything reachable.

Group inference with hints: when the hints name F-runtime groups and every named main block
exists, an F-block that no OB task reaches is not inferred as an extra group main (IR §4.4
candidate roots stand in for an *unknown* main block). It is uncalled code (LM-18 above, or
`$unscheduled` without confirmation). An F-block an OB reaches stays a candidate. UNVERIFIED:
that TIA inserts the main block's call into the calling OB (general knowledge, not checked
against an export).

## LM-19 Declared tasks (L5X, M3)
Formats that export their tasks (L5X `Tasks/Task`, read by `lp-l5x`) hand them over as
`LoweredArtefact::tasks` / `Linked::tasks` (keyed by task SIK). `link` merges them in input
order: the first declaration of a SIK is kept, and a different later one gives Warning
`link.task-conflict`. `tasks::build_with_declared` then roots one task at each scheduled program
that is present, with the exported kind, priority, rate and class (`Fact::exported`, or
`inferred` where `lp-l5x` derives it, e.g. the rate unit). A scheduled program missing from the
input gives `model.task-program-missing`. A task with no known roots runs every program and
gives `model.task-roots-unknown` (conservative). Exported task classes are kept. A Standard
task that reaches safety-class code gives Warning `model.standard-task-runs-safety-code` (a
flag for review, not a verdict). F-runtime groups are a Siemens concept: program, routine and
AOI units are never inferred as group main blocks. The project vendor is Rockwell when any
input is L5X. Siemens inputs keep LM-08..LM-18 unchanged. Not modelled: Logix event-task
triggers and the GuardLogix rule that standard code cannot write safety tags (open question in
`lp-l5x` DESIGN_NOTES).

## LM-20 Code no declared task reaches (L5X, holdout2 F-4)
When the input declares its tasks (LM-19), no task is missing from the export, so the code units
left in `$unscheduled` (a routine no static `JSR` calls, a program in no task) are recorded in
`TaskModel::not_scheduled` with Warning `model.not-scheduled`. They stay in `$unscheduled`
(never dropped; whether Logix runs them is `UNVERIFIED`, Rockwell manuals unreadable on
2026-12-16), and lp-graph widens them (G-19). Handler programs named by `Controller` attributes
are tasks (lp-l5x L5-20), so they are reached. The model JSON lists `not_scheduled` when it is
non-empty; the dump prints `pou X : not scheduled (widened)`.

## LM-21 Every lowered unit held once (2026-12-17; ADR-0050)
`link` moves each file's lowered units into the merge (one definition moves; identical
definitions keep the first and add the others' file paths; conflicting ones build the conflict
unit as before) and keeps per file only `LinkedArtefact` (the SIKs of its units in source
order, tags, diagnostics, format keys, engineering version, tasks). `ProjectModel::build_owned`
moves the linked units and tags into the device and returns the rest as `LinkInfo` (files,
scope, passes, converged, tasks, definitions, diagnostics); `to_value` and `dump` read
`LinkInfo`. `ProjectModel::build(&Linked)` stays (clones) for callers that keep `Linked`; the
lp-intake property test asserts both give equal models. The alias model keeps no copy of unit
interfaces or the type table: `AliasCx` borrows the model, the units and the types for
`instance_storage`, `resolve` and `local`. Same model JSON, dumps and hashes; S-03 2,000 POUs
peak RSS 3,041 → 2,369 MiB with this entry alone (ADR-0050).

## LM-22 Known reach and task classes (holdout3 F-4, ADR-0057)
A context that may call unknown code reaches every code unit (LM-10), so `reach` alone cannot
say whether a unit runs there through known calls or only if some unknown callee calls it.
`Context::known_reach` keeps the units reached through known calls (roots included; computed
with the same call graph and the same group-entry cut as `reach`). Task classes (§4.5) use it:
a task whose known reach contains safety-class code is a safety task; otherwise a task that may
call unknown code has class unknown (`may-call-unknown-code`), never "Safety (inferred)" from a
possibility (before: an unresolved `SQR` in standard code made `Main` a safety task). lp-diff
DF-26 uses `known_reach` to tell definite from possible execution contexts. `reach`, the
contexts and the graph are unchanged.

## LM-24 Name tables with a shared base layer (2026-12-17; lp-simaticml SM-17)
`NameTable` (and so `GlobalScope`) stores its one logical entry sequence in two layers: a
read-only base behind an `Arc` and a private top. `clone` shares the base and copies the top
only. `insert` writes into the base while the table owns it alone (moving a non-empty top
into it first, order kept) and into the top otherwise. So a scope built by inserts (`link`'s
`scope_of`, `GlobalScope::new` + `add_*`) is one layer and a copy of it costs O(1); a reader's
per-file copy (`lp-simaticml` read) adds the file's own symbols on top without copying the
project's.

**Invariant (what every caller relies on):** every answer is that of the flat sequence
`base ++ top`, exactly as the single-layer table before LM-24 gave it: `insert`'s outcome
(`New`, `FoldedClash`, `Duplicate`), `lookup` (exact spelling first, the earliest entry of that
spelling; else the one entry whose spelling is equal after ASCII folding; several such
spellings are `Ambiguous`; a duplicate spelling never counts twice), `by_sik` (earliest entry
with that SIK), `iter` (insertion order, duplicates included), `len`, `is_empty`, `==` (equal
entry sequences; `link`'s convergence test `next == scope` relies on it) and `Debug` (the same
text as the derived `Debug` of the old struct). The split into layers is never observable.
This holds because both layers index positions of the whole sequence, an exact spelling or a
SIK is recorded in at most one layer (the top records only what the base lacks), and the
folded candidates of a key are the base's followed by the top's.

Tests: `tests/name_table.rs` runs random inserts, clones and drops on the new table and, in
lock step, on a verbatim copy of the old single-layer table and a brute-force reading of the
rule (512 cases; three deliberate mutations of the layered rules were caught), plus fixed
shadowing, clash, duplicate and namespace (`block_in`) cases over a copy.

## LM-25 A private front layer (2026-12-18; lp-sd SD-20)
`NameTable::layered(front, &back)` gives the table whose entry sequence is `front ++ back`
without copying `back`'s shared base: the result has a third, private layer in front
(`front`'s entries, then `back`'s own front if it had one, flattened into one layer), shares
`back`'s base `Arc` and copies `back`'s top. An empty result is `back.clone()`. `lp-sd` uses it
for each `.s7dcl` file's scope (the file's own blocks first, then the whole project's), which
before was a full copy of the project table per file, O(files x project) in total.

**Invariant:** every answer is that of the flat table built by inserting `front`'s entries and
then `back`'s, in that order (LM-24 invariant over the sequence `front ++ base ++ top`):
`lookup` checks the front's exact spellings first, then the base's and top's; the folded
candidates of a key are the front's, then the base's and top's whose spelling is not an exact
spelling of the front (a spelling the front has shadows the later one, as the flat table's
"earliest entry of that spelling" does); `by_sik`, `get`, `iter`, `len`, `==` and `Debug` read
the three layers in order with the base and top indices shifted by the front's length.
`insert` into a table with a non-empty front rebuilds it flat first (copy on write; no caller
inserts into a layered table today, the rule only keeps the invariant simple).

Tests: `tests/name_table.rs` proptest `a_front_layer_answers_like_one` (512 cases: random
fronts over random layered backs, nested fronts, later inserts and clones; every answer and
`Debug` compared with the flat table). Four deliberate mutations of the front rules were
caught and reverted.

## LM-26 Folded-key index per layer (2026-12-18; lp-lower L-21)
`NameTable::with_folded_key(key)` yields every entry whose spelling folds to `key`
(`lp_model::fold_key`), in sequence order, duplicates included. Each layer builds a
`BTreeMap<folded key, positions>` of all its entries on first use (`OnceLock`, reset by
`insert`/`absorb`), so a query is O(log n + answer) after one O(n log n) build. It exists for
the namespace clash test (lp-lower L-21), which before scanned every entry of every table to
build a clash set. Tests: `tests/name_table.rs` `check()` compares it with a brute-force filter
of `iter()` after every step of the random runs; a stale-cache mutation (no reset on insert)
was caught.

## UNVERIFIED vendor facts used
- `SecondaryType` values beyond `ProgramCycle`/`CyclicInterrupt`/`Startup` and their mapping.
- `PriorityNumber` as the exported priority attribute.
- F-runtime groups absent from block exports; `F_DB` as the language of F-DBs; `F_LAD`/`F_FBD`
  marking F-blocks (from `lp-simaticml`).
- `.db`/`.udt` as SCL source extensions; `.zapNN`/`.apNN` as TIA project (archive) extensions.
- SD/SCL sources never carrying an OB kind.
- The calling OB of an F-runtime group contains the call of the group's main block (LM-17,
  LM-18).

## Open questions
1. Where should frontend dispatch live for `lp-analyzer` (LM-01)?
2. `ArtefactFormat` has no variant for unrecognised files; should `Snapshot` accept them
   (LM-14)?
3. Folders with several CPUs, projects or block variants (seen in public repos: hundreds of
   conflicts) all go into `cpu0`; device assignment needs agent metadata or a user mapping.
4. Startup OB `restart_only` and priorities only via hints: who supplies `ModelHints` (agent,
   UI)? No CLI flag yet.
5. ZIP support (LM-15) needs a decision on a bounded inflate implementation.
6. Should identical duplicates (same `unit.sem` in two files) stay blocking, or become a
   warning once the user confirms the copies are the same block?
7. LM-18 needs a task hint for *every* OB before code may be called "not called". Is that the
   right bar, or should the export agent's OB list (once it exists, L-02) confirm it alone?

## Local measurement on public samples (not committed)
Fetched with `crates/lp-simaticml/tests/fetch_public_samples.py` (hashes checked), release
build, 2026-12-16: every folder ran deterministically (`--hashes` twice identical), all link
builds converged in 2-3 passes; e.g. marzetouna (TIA project export, 48 units, 4 OB tasks with
kinds from `SecondaryType`, 0.09 s), sparkz (503 units, 6.4 s; the repository holds many variants of the same blocks,
e.g. `collision/` and `changes/` copies, so hundreds of `link.conflicting-definitions`, LM-03 /
open question 3). Unresolved
built-ins (`SIN`, `EXP`, `PEEK`, `POKE`, `TP_TIME`) give unknown call edges (`Top`) as
intended.

## Lead decisions (2026-12-16, merge)
1. Frontend dispatch stays in `lp-intake`; `lp-analyzer` will call `lp-intake`.
2. Unrecognised files: keep intake's own snapshot document for now; add an `ArtefactFormat` variant for them in lp-ir with the next schema change (before the first pilot release).
3. One device (`cpu0`) per run. Folders holding several CPUs, projects or variants produce blocking conflicts (checked on the public `wayan` sample: `native-readback/` copies), which is the intended fail-closed behaviour; the message should tell the user to select one project folder. Device mapping comes with the export agent / user mapping (M7).
4. `ModelHints` (OB kinds, priorities, F-runtime groups) get a CLI file input in M4: inferred F-runtime groups must be confirmable by the user before verdicts are shown as final.
5. ZIP: folders only in v0.5; the user unpacks. Revisit with a bounded, safe inflater that passes POLICIES and has no `unsafe`-heavy dependency tree.
6. Identical duplicates stay blocking: in practice they signal mixed project variants (see 3), and the deployed copy is ambiguous.
