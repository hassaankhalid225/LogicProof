# LogicProof analysis specification

| | |
|---|---|
| **Status** | Draft for GATE 2 |
| **Date** | 2026-12-15 |
| **Owner** | Program-analysis lead (agent B) |
| **Inputs** | `docs/product/02-PRD.md` (F-030–F-039, FR-021, FR-030–FR-042, NFR-001–NFR-012, NFR-040, §9); `docs/research/03-analysis-techniques.md` ("Recommended technical approach" B–D, "Unsolved problems"); `docs/research/08-format-samples.md`; `docs/research/04-competition.md` [S28] §8.2, §10.5, §11.9, §11.10 |
| **Depends on** | `IR_SPEC.md` (LPIR; rules `IR-nn`), `INSTRUCTION_SEMANTICS.md` (catalogue) |

---

## 0. Conventions and overview

- Rule IDs: `AN-nn` (analysis rules), `A-nn` (execution-model assumptions), `D-nn` (determinism), `O-nn` (test oracles). `IR-nn` refers to `IR_SPEC.md`.
- `UNVERIFIED` marks vendor behaviour not confirmed in research. **Every analysis rule that rests on an `UNVERIFIED` vendor behaviour either does not depend on it for soundness, or treats it conservatively; each rule says which.**
- Wording: LogicProof *flags*, *suggests*, *produces evidence*. A verdict is a statement about LogicProof's model, not about the machine (§l).

**Pipeline.**

```
snapshot_old ─► LPIR_old ─► ScanDG_old ─► slices_old ─┐
                                                       ├─► impact (§g) ─► scope (§h) ─► record
snapshot_new ─► LPIR_new ─► ScanDG_new ─► slices_new ─┤        ▲
          └──────── semantic diff (§f) ─► change seeds ────────┘
vendor compare list ───────────────────────────► reconciliation (§i) ─► blocking findings
```

---

## (a) Execution model assumptions

The model abstracts one PLC (device) as a set of tasks that repeatedly execute their root bodies. Each assumption has an ID, the rules that use it, and what happens if it is false.

### a.1 Cyclic scan
A **task activation** reads its inputs, executes its root body (with calls), and makes its outputs available. A **scan** is one activation of a task. Persistent locations (IR §5) keep their values between activations.

### a.2 Task priorities and preemption
- **A-01 (any interleaving).** Any task may preempt any other task between any two ops. Priorities are recorded (IR §4.5) but v1 never uses them to remove a dependence. Vendor preemption rules are `UNVERIFIED` (research/03 §1.2, open question 1). This assumption is the most conservative choice: it can only add dependences.
- **A-02 (op atomicity).** A single op reads its inputs and writes its outputs without interleaving inside it. For dependence (reachability), this assumption is not needed: cross-task edges (§b.7) are flow-insensitive and connect every write of one task to every read of another. It matters only for the order labels in explanations.

### a.3 F-runtime groups
- **A-03.** Each F-runtime group (Siemens) or safety task (Rockwell) is modelled as **its own task**, even if it is called from a standard OB. This is a sound superset: the flow-insensitive cross-task edges between the group and its calling OB contain every dependence that sequential execution inside that OB could create, minus no kills.
- How a group copies or freezes standard data at its start is `UNVERIFIED`; A-03 does not depend on it.
- F-I/O reads may return substitute values when the F-I/O is passivated. This is modelled by a pseudo-input `FIOStatus(module)` read by every F-I/O read of that module and written by acknowledgement instructions (e.g. `ACK_GL`, see `INSTRUCTION_SEMANTICS.md` §3.9). The passivation semantics is `UNVERIFIED`; the pseudo-input only adds dependences.

### a.4 Retentive state and restart
- **A-04.** On a restart, every persistent location takes either its retained value (retentive) or its start value (non-retentive). Both are modelled: a restart edge `Init(l) → Pre(l)` for every persistent `l`, and the next-scan edge for retained values. Startup tasks (IR §4.5 `restart_only`) write through restart edges only.
- Changes to start values or retain flags therefore reach slices through `Init(l)` and are labelled **restart-only** (PRD L12).
- **A-04a (holdout2 F-7, lp-diff DF-23).** A change in code that, in every version where it exists, only startup tasks (`restart_only`) execute is tagged `restart-only` as well, so a startup-OB change and the equivalent start-value change get the same qualifier.
- **A-04b (holdout2 O-1).** `restart-only` means "takes effect when start values are loaded", not "only after a power cycle": whether a download loads start values (and so changes the value of a location no code writes, which then holds in every scan) is vendor-specific and `UNVERIFIED` (L5X tag `Data` may be the downloaded current value). The qualifier text says this; a separate `parameter` qualifier is future work.
- **Start values of structured data (holdout2 F-3).** Start values of every data type are part of the model: L5X tag `Data` (Format `Decorated` preferred, else the `L5K` text) is kept as one raw start value of the whole tag (no member is excluded, `ACC` included; lp-l5x L5-19); SimaticML start values below a member of a PLC data type, FB or system instance type and of array elements (`Subelement`) are one raw start value of the member (lp-simaticml); a changed SCL/SD `DATA_BLOCK` `BEGIN` assignment seeds the start value of the member it names, or of every member when it names none (lp-diff DF-25). A change therefore reaches the readers of any member (e.g. `T1.DN`). Member-precise decoding is future work.

### a.5 I/O process image
- **A-05.** Inputs in the process image are read at activation start; outputs are written at activation end (PRD L2). Each input location `l` has a source node `In(l)` with edge `In(l) → Pre(l)`; each output location has a sink `Out(l)` with edge `Post(l) → Out(l)`.
- Immediate or peripheral access (Siemens `:P`, encoding `UNVERIFIED`; Rockwell immediate instructions, `UNVERIFIED`) is modelled as a read directly from `In(l)` and a write directly to `Out(l)`, at the op. This widens the model; it never narrows it.
- Process-image partitions per task are `UNVERIFIED`; they do not affect reachability under A-01.

### a.6 Cross-scan state
- **A-06.** Every persistent location `l` has two nodes: `Pre(l)` (value at activation start) and `Post(l)` (value at activation end). Edge `Post(l) → Pre(l)` (kind NS) carries values to the next scan. Edge memories, latches, timer and counter instances, FB statics, globals and retentive data are all persistent (research/03 §B(c)).
- Temps are not persistent. A temp read before any write in its body is an **undefined read** (§b.9).

### a.7 External writers (HMI, communication)
- **A-07.** A location whose HMI/communication writability is `true` or `unknown` (IR §4.7 *hmi_exposure*) gets a source node `Ext(l)` with edges to every read of `l` (kind E). An external write may happen at any time.
- `Ext` nodes are **sources**. They never create a path from a code change to a safety output, so they never change a verdict by themselves. They are reported in feeder traces (§e) and rule checks (F-037). A change of the writability attribute itself is a change seed at `Ext(l)` (§f.7).
- HMI and OPC UA projects are not parsed (PRD L9). Writability comes from export attributes (`UNVERIFIED` semantics) or a user list (FR-031).

### a.8 Execution order inside a POU
- **A-08 (A-ORD).** Networks of a graph body run in network order, changed only by jumps and returns. Statements of a text body run in statement order. Order between networks is assumed, not verified (`UNVERIFIED` in research). It is used only to apply **kills** in reaching definitions (§b.4). Setting `analysis.kills = off` removes this dependence at some cost in precision.
- Inside one graph network, order follows wire paths only (IR-23). Unordered ops never kill each other, and a read/write pair of the same location gets an "same or next scan" edge.

- **A-08a (M5 fixes, ADR-0025).** A call to an F-runtime group's main block is the group's activation: OB task reach stops at group main blocks, so the group's code runs in the group's context only (lp-model LM-17; `UNVERIFIED` that TIA inserts that call into the calling OB). When the task model is confirmed (every OB has a task hint and every hinted OB and group main block exists, LM-18), code reached by no OB or group is **not called**: it gets no frames in the ScanDG, and a change in it is reported under "changed but not called"; a change that adds or removes a call to it seeds it normally (lp-diff DF-19). Without a confirmed task model, or with any unresolved or indirect call, such code stays analysed in `$unscheduled`.
- **A-08b (holdout2 F-4).** An L5X export declares its tasks (lp-model LM-19), so code that no declared task reaches (a routine no static `JSR` calls, a program scheduled in no task) is in `$unscheduled` **and** marked *not scheduled* (lp-model LM-20). Whether such code runs is `UNVERIFIED` (no Rockwell manual could be read; 2026-12-16, HTTP 403), so it is neither dropped nor trusted: every graph node in it is widened (lp-graph G-19, reason `not-scheduled`), and a path through it gives **unknown** (rule `V3 not-scheduled`), never *affected* on an unwidened path. Code that may run without a `JSR` counts as reached: a program's main routine, its fault routine, AOI logic and its `Prescan`/`Postscan`/`EnableInFalse` routines, and programs a `Controller` attribute names as handler (any attribute ending in `Program`, e.g. `MajorFaultProgram`, `PowerLossProgram`; attribute names `UNVERIFIED`), which become pseudo-tasks `$handler-<attribute>` (lp-l5x L5-20). A `JSR` with a non-static target makes the program's routines reachable (`may_call_unknown`).
- **A-08c (holdout2 F-6).** Code entered only from unknown code (a frame with no call site and no task root, `external_unknown`) runs only if that unknown code calls it: its nodes are widened (lp-graph G-20, reason `unknown-caller`), so a path through it gives `V3 incomplete-project`, never V2.

### a.9 Out of the model
Not modelled (see §l): timing (cycle time, watchdogs, F-monitoring time, process safety time), online edits, forcing, memory corruption, firmware faults, multi-CPU and drive-internal safety, HMI/OPC UA project contents, hardware configuration not present in exports (PRD L4, L8–L11).

### a.10 Summary table

| ID | Assumption | Used by | If false |
|---|---|---|---|
| A-01 | Any task may preempt any other | §b.7 | Already the weakest assumption; extra edges only |
| A-03 | F-runtime group = own task | §b.7 | Superset; sound |
| A-04 | Restart: retained or start value | §b.9 | Restart behaviour beyond this (e.g. vendor-specific initialisation of temps) not seen |
| A-05 | Process image at activation boundaries | §b.9 | Immediate access is modelled at the op; partitions irrelevant under A-01 |
| A-06 | Persistent locations keep values | §b.6 | Fundamental; matches IEC semantics (research/03 §1.1) |
| A-07 | External writes at any time | §b.9, §e | Sources only; no verdict effect |
| A-08 | Network/statement order | §b.4 kills | Turn kills off |
| A-09 | Export completeness: every executed code element is in the export or is opaque | all | Hidden code is invisible; vendor reconciliation (§i) is the safeguard |
| A-10 | Catalogue entries marked `verified`/`research` are correct | §b.3 | Precision entries could hide a dependence; mitigated because v1 uses all-to-all for every stateful entry (`INSTRUCTION_SEMANTICS.md` §1.3) |
| A-11 | Safety-function map is correct | §c, §g | Wrong verdicts; mapping review and orphan checks (FR-023) |
| A-12 | Indirect accesses stay inside the modelled memory (`Top` covers them) | §d.5 | Writes outside the PLC memory model (e.g. firmware areas) not seen |

---

## (b) The dependence graph (ScanDG)

### b.1 Nodes

| Node | Meaning |
|---|---|
| `Op(o, κ)` | L3 op `o` (IR §6.2) in context `κ` (`ε` in context-insensitive mode; an instance/call path in instance-sensitive mode, §d.3) |
| `Br(o, κ)` | branch condition of a jump, return, zone, IF/CASE/loop |
| `Pre(l)`, `Post(l)` | value of persistent leaf location `l` at activation start / end |
| `In(l)`, `Out(l)` | process-image input source / output sink |
| `Ext(l)` | external writer source (A-07) |
| `Init(l)` | start value / retained value at restart (A-04) |
| `Obs(l)` | observation sink for a criterion location that is not a process-image output (§c.2) |
| `Ai(c, p)`, `Ao(c, p)` | actual-in / actual-out of call site `c` for parameter or implicit global `p` |
| `Fi(u, p)`, `Fo(u, p)` | formal-in / formal-out of unit `u` (context-insensitive mode) |
| `Hub(l, t, dir)` | cross-task hub for location `l`, task `t` (an implementation device, §b.7) |
| `Undef(t)` | undefined temp value in task `t` (§b.9) |
| `Clock` | environment time (read by timers) |

**Leaf locations.** Analysis works on leaf locations: scalar members after expanding structs and arrays (IR §5). Arrays with more than `analysis.array_expand_limit` elements (default 65,536) are represented by one summary element; edges through it carry the widening flag `collapsed-array`.

### b.2 Edges

Each edge is `(src, dst, kind, flags, provenance)`.

| Kind | Meaning | Explanation label (EN) |
|---|---|---|
| `D` | data dependence, same activation | "same scan" |
| `DO` | data dependence between unordered ops in one network (IR-23) | "same or next scan (order not known)" |
| `C` | control dependence (guard, branch, EN, zone) | "same scan (controls)" |
| `P` | parameter passing / call linkage | "via call to U" / "via instance X" |
| `NS` | `Post(l) → Pre(l)` | "next scan" |
| `X` | cross-task | "other task (T1 → T2)" |
| `E` | external writer | "external write (HMI/communication)" |
| `IO` | process image | "input" / "output" |
| `R` | restart | "on restart" |

**Flags.**
- `W(reason)`: the edge exists only because of an over-approximation caused by **missing information** (opaque all-to-all, unknown or known-name-unverified instruction, direction-unknown pin, `AnyElem`, `Top`, unresolved alias, collapsed array, undefined temp, provisional SD semantics — SD LAD/FBD networks outside the documented subset, lp-sd SD-19). Reasons are from a closed list (IR §6.10 plus the ones above).
- `M(reason)`: the edge merges contexts in context-insensitive mode (shared FB storage, shared formal parameters). It is a precision limit, not missing information.
- `K(entry)` (coarse): the edge comes from the all-to-all dependence of a **recognised** catalogue entry whose per-pin semantics is `UNVERIFIED` (`INSTRUCTION_SEMANTICS.md` CR-6). It is a precision limit, not missing information.

A node can also be **widened**: an *Opaque* op node (IR §6.10). A path that passes through or starts at a widened node counts as widened (§g.2).

### b.3 Construction steps

For each version `v`:
1. **Tasks and roots** from IR §4.4–4.5; F-runtime groups become tasks (A-03).
2. **Call graph** from *Call* ops; compute, per unit, `REF(u)` and `MOD(u)`: the leaf locations it (transitively) reads and writes, including instance members and globals. Opaque units contribute their *reads*/*writes* sets (IR-21).
3. **Contexts:** context-insensitive (default) or instance-sensitive (§d.3).
4. **Per body:** build the CFG (IR §6.9, §6.12), compute control dependence (§b.5) and reaching definitions (§b.4), and emit `D`, `DO`, `C` edges.
5. **Interprocedural linkage** (§b.6): `P` edges.
6. **State edges** (§b.8): `NS`, `IO`, `R`.
7. **Cross-task edges** (§b.7): `X`.
8. **External and undefined sources** (§b.9): `E`, `Undef`.
9. **Criteria nodes** (§c): `Out`, `Obs`.
10. **Validate invariants** (§b.10).

### b.4 Reaching definitions and data edges

Per body CFG, with ops in A-08 order:
- **Definition sites.** Each op `o` defines leaf locations `defs(o)`, each marked *must* or *may* (IR §6.2). Must-definitions require: guard ≡ TRUE, concrete leaf target (no `AnyElem`/`Top`), op ordered with respect to the other definitions (IR-23), and `analysis.kills = on`.
- **Kills.** Only a must-definition kills earlier definitions of the same leaf on that path.
- **Upward-exposed reads.** A read of persistent `l` that is reached from body entry without an intervening must-definition gets an edge from the body's **entry value** of `l`: `Pre(l)` for a task root; `Fi(u, l)` (CI mode) or the caller's reaching definitions (IS mode) for a callee.
- **Data edges.** For each op `o` and each `l ∈ uses(o)`: an edge from each reaching definition of `l` to `Op(o)`. The kind is `D`, or `DO` when the definition and the use are unordered ops in one network. Reads that come from the guard expression get kind `C`.
- **Keep semantics.** A may-definition of `l` also uses the previous value of `l` (IR §6.2). It therefore gets data edges from the definitions of `l` that reach it.
- **Exit values.** Each definition of persistent `l` that reaches the body exit gets an edge to `Post(l)` (task root) or `Fo(u, l)` (callee, CI mode).

### b.5 Control dependence

- **Structured and unstructured control** (IF/CASE/loops/GOTO in text bodies; `Jump`/`JmpList`/`Return` across networks): standard post-dominator-based control dependence (Ferrante, Ottenstein, Warren). `Br(o)` gets `D` edges from the definitions of its condition, and `C` edges to every op that is control-dependent on it.
- **Power-flow guards** inside a network are part of the op's guard expression (IR §6.3); their reads get `C` edges directly.
- **EN:** the `en` power is part of the op guard (IR-20). The call op `Op(c)` gets a `C` edge to each `Ai(c, ·)` and `Ao(c, ·)`, because the call happens only if `en` is true.
- **Zones** (`MCR`/`AFI`/`TND`-like, IR §6.9): `Br(zone)` gets `C` edges to every op in the zone.

### b.6 Calls and parameters

Context-insensitive mode (CI, default):
- For each call op `c` to unit `u` and each parameter or implicit global `p ∈ params(u) ∪ REF(u) ∪ MOD(u)`:
  - `Ai(c, p)` gets data edges from the reaching definitions of the actual (or of global `p`) at `c`, and `Ai(c, p) → Fi(u, p)` (kind `P`).
  - `Fo(u, p) → Ao(c, p)` (kind `P`); `Ao(c, p)` is a **may**-definition of the actual target (or of global `p`) at `c`.
- **IR-19 aliasing:** a definition of formal `p` inside `u` is also a may-definition of every actual bound to `p` at any call site; a read of `p` also reads them. These edges carry `M(shared-formal)` when `u` has more than one call site.
- `P` edges into or out of a unit with more than one call site carry `M(shared-call-sites)`. The explanation shows them as "via U (call sites merged)".
- **FB storage:** in CI mode, all instances of FB type `F` share storage `InstT(F)` (IR §5). A data or `NS` edge whose two endpoints are bound to different **syntactic** instances (for example `#door1` vs `#door2` at the call sites) carries `M(merged-instances)`.
- Catalogue (system) instructions are **not** merged: their storage is the concrete instance operand (`#t1`, `"Timer_DB"`), in both modes.

Instance-sensitive mode (IS): bodies are cloned per instance path and per FC call path (§d.3); formals are substituted by actuals; no `M` flags.

### b.7 Cross-task edges

- **AN-01.** For every leaf location `l` and every pair of distinct tasks `t1 ≠ t2`: every definition of `l` (or of an overlapping location) in `t1` has an `X` edge to every read of `l` in `t2`. These edges ignore kills (A-01).
- **Implementation.** Direct edges are quadratic. They are replaced by hubs: definitions of `l` in `t1` → `Hub(l, t1, out)` → `Hub(l, t2, in)` for every `t2 ≠ t1` → reads of `l` in `t2`. Paths through hubs are exactly the `X` relation, so reachability is unchanged. Explanations show a hub path as one `X` hop.
- **Same-task re-entry** (the same unit called from two tasks) is covered because each call is analysed in its own task context.

### b.8 State, process image and restart edges

| Edge | Rule |
|---|---|
| `Post(l) → Pre(l)` | `NS`, for every persistent leaf `l` (A-06) |
| `In(l) → Pre(l)` | `IO`, for process-image inputs |
| `Post(l) → Out(l)` | `IO`, for process-image outputs |
| `In(l) → Op(o)` / `Op(o) → Out(l)` | `IO`, for immediate access at the op (A-05) |
| `Init(l) → Pre(l)` | `R`, for every persistent leaf `l` |
| definition in a startup task reaching its exit `→ Pre(l)` | `R` |
| `Clock → Op(o)` | `D`, for timed catalogue ops |
| F-I/O read of module `m` | extra use of `FIOStatus(m)` (A-03) |

### b.9 External writers and undefined temps

- `Ext(l) → Op(o)` (kind `E`) for every read of `l`, when `l` is writable or of unknown writability (A-07). Unknown-writability `Ext` nodes carry the label "writability unknown".
- **Undefined temps.** Whether Siemens initialises temps is `UNVERIFIED`. A temp read that is upward-exposed at body entry reads `Undef(t)`. Every temp definition in task `t` has an edge to `Undef(t)`, flagged `W(undefined-temp)`, because a stale stack value could come from any earlier temp write in that task. Each such read is also a rule finding. If vendor documentation later confirms initialisation, the catalogue flag `temps_initialized` removes these edges.

### b.10 Per-op construction rules

`uses` and `defs` are leaf-location sets after IR §5 resolution. "→ op" means edges from reaching definitions to the op node.

| IR op | Node(s) | Incoming edges | Defines | Notes |
|---|---|---|---|---|
| *Assign*(t, e, g) | `Op` | reads(e): `D`; reads(g): `C`; if may: reads(t): `D` (keep) | t: must if conditions in §b.4 hold, else may | coil = `Assign(t, power, TRUE)` |
| *SetReset*(t, s, r, dom) | `Op` | reads(s), reads(r): `D`; t: `D` | t: must (concrete), the value depends on the old t | dominance irrelevant here |
| *Edge*(k, in, mem, out) | `Op` | reads(in): `D`; mem: `D` | mem: must/may (per guard); out (wire location or target) | memory carries `NS` self-dependence through `Pre/Post(mem)` |
| *Stateful*(cat, inst, ins, outs) | `Op` | reads of every bound input: `D`; every member of inst: `D`; `Clock` if timed; `en`: `C` | every member of inst (may); bound output targets (may if `en` wired) | all-to-all inside the instance (catalogue CR-1); outgoing edges carry `K(entry)` when the entry's semantics is `UNVERIFIED` |
| *Call*(u, inst, binds, en) | `Op`, `Ai`, `Ao` | `en`: `C`; actuals → `Ai`: `D` | via `Ao` (may) | §b.6 |
| *Jump/JumpList/Return* | `Br` | condition reads: `D` | — | `C` edges to control-dependent ops (§b.5) |
| *Zone* | `Br` | condition reads: `D` | — | `C` edges to all ops in the zone |
| *Opaque*(reads, writes, state) | `Op` (widened node) | every `r ∈ reads`: `D`; state: `D` | every `w ∈ writes` (may), state | every outgoing data edge carries `W(reason)` |
| unknown catalogue entry | as *Opaque* with reads = inputs ∪ instance, writes = outputs ∪ instance | | | `W(unknown-instruction)` (FR-014) |

### b.11 Graph invariants (checked after construction)

1. Every op node has a SourceRef; every edge records the IR elements that justified it.
2. Every read of a persistent location has at least one incoming data edge (from a definition or from `Pre`/`Fi`).
3. Every `W`-flagged edge has a reason from the closed list.
4. No edge's existence depends on unordered iteration (D-01).

---

## (c) Safety seeds and slicing criteria

### c.1 Safety domain
- **F-units:** units with `safety_class = safety` (IR §4.6): SimaticML `F_LAD`/`F_FBD`, SD `S7_Safety := "TRUE"`, L5X `Class="Safety"` programs/routines/AOIs, and members of an F-runtime group or safety task (computed from the call graph).
- **Safety locations:** declarations with `safety_class = safety`: members of F-DBs, locals of F-units, L5X `Tag Class="Safety"`, and F-I/O channels (user/agent provided; F-I/O identification in Siemens exports is `UNVERIFIED`).

### c.2 Criteria (slicing seeds)

| ID | Criterion | Source | Node set |
|---|---|---|---|
| K1 | Outputs of each confirmed safety function `SF` | safety-function map (FR-020–FR-024) | `Out(l)` if `l` is a process-image output; otherwise `Obs(l)`, which receives an edge from **every** definition of `l` (also killed ones), so that a value seen by an external reader mid-scan is covered |
| K2 | All F-I/O outputs and all locations written by F-units that leave the safety domain or reach an output | safety domain | as K1, for orphan detection (FR-023) |
| K3 | Rockwell: `Class="Safety"` output tags and safety-module output points | L5X [08 §3] (module identification `UNVERIFIED`) | as K1 |
| K4 | Standard-to-safety boundary set `B` (§c.3) | computed | every read op of `b ∈ B` inside an F-unit |

The **safety-relevance set** is `SR = Back(K1 ∪ K2 ∪ K3)`. A per-function slice is `Slice(SF) = Back(K1(SF))`.

- **K1 through L5X aliases (`lp-analysis/4`).** Logic is read with alias tags replaced by their base (lp-l5x L5-13), so a register reference that names an alias is rewritten to the alias's ultimate base (program scope, member aliases, module connection tags, at most 8 steps; the path stops before a bit number, so the whole word is the criterion) before it becomes a criterion location (lp-safety SB-15, check rule `CL-10` as a warning). An alias whose chain does not resolve (cycle, longer than 8 steps, undeclared base) gives no criterion: the check blocks the confirmed function and the impact verdict is **unknown** (V1), never *not affected*.

### c.3 Standard tags read by the safety program (Siemens §11.9)

Siemens prints "all PLC tags from the standard user program that are evaluated in the safety program" in the safety summary (research/04 [S28] §8.2, §11.9). LogicProof computes the same boundary by dependence:

```
B = { l | l is a leaf location, safety_class(l) ≠ safety,
          ∃ op o in an F-unit (any context) with l ∈ uses(o) }
```

- `B_tags` ⊆ `B` restricts to PLC tag-table tags; `B_db` to standard DB members. Whether the Siemens list contains DB members is `UNVERIFIED`. Both sets are reported.
- **AN-02.** If any F-unit contains a read of `Top` (an opaque or indirect read), `B` is marked **incomplete** and the reason is listed.
- FR-021 acceptance: `B_tags` (or `B`) is compared with the list the user copies from the safety summary. Each difference is listed with a candidate explanation (DB member vs tag; read only through `Top`; read in an F-unit that is not called), and the user confirms or rejects it.

---

## (d) Slicing algorithms

### d.1 Backward and forward slice

```
Back(G, S):  worklist over reversed edges starting at node set S; result = all nodes reached (S included)
Fwd(G, S):   worklist over edges starting at S
Chop(G, S, T) = Fwd(G, S) ∩ Back(G, T)
```

- Edge kinds are not filtered: all kinds (`D`, `DO`, `C`, `P`, `NS`, `X`, `E`, `IO`, `R`) are followed (FR-030).
- The visited set is a bitset over dense node indices. Node indices are assigned in NID order (IR-27), so iteration order never changes results (D-01).

### d.2 Fixpoint over unboundedly many scans

**Claim.** `Back` on the folded ScanDG equals the union, over all scan counts `n`, of backward reachability in the unrolled graph of `n` scans.

*Unrolled graph* `G^n`: copy every node once per scan `k = 1..n`. Intra-activation edges (`D`, `DO`, `C`, `P`, `IO`, `E`) stay inside copy `k`. `NS` edges go from `Post(l)_k` to `Pre(l)_{k+1}`. `X` edges go from copy `k` to copies `k` and `k+1`. `DO` edges also go from `k` to `k+1`.

*Projection:* mapping each copy to its original node maps every path of `G^n` to a path of `G` with the same edge kinds. *Lifting:* a path in `G` that contains `m` edges of kinds `NS`, `X` or `DO` lifts to a path in `G^n` for every `n ≥ m + 1`, by assigning scan indices backwards from the criterion. Because a machine runs for an unbounded number of scans, every path of `G` is realised for some `n`. Therefore plain reachability on `G` is the exact closure, computed in `O(#N + #E)`.

VetPLC limited itself to one previous scan and noted it "may miss some dependencies" (research/03 §3). The folded graph has no such limit and costs no more (oracle O-36).

### d.3 Interprocedural modes

| Mode | Bodies | FB storage | Parameters | Flags | Default |
|---|---|---|---|---|---|
| `ci` (context-insensitive) | one copy per unit | merged per FB type (`InstT`) | shared formals; may-alias to all actuals | `M` on merging edges | base of `ci+refine` |
| `is` (instance-sensitive) | one clone per instance path (FB) and per call path (FC), from each task root | per instance (`Inst(path)`) | substitution | none | option |
| `ci+refine` | `ci` first; then `is`, for each function whose `ci` verdict depends on an `M` edge | — | — | — | **default** (ADR-0021 D-08; confirmed by S-03, ADR-0024) |

- **Implementation of `ci+refine` (M4, ADR-0024).** In `ci`, every member of an FB type with more than one instance is resolved to the merged storage `InstT(F)`; accesses from frames other than `F` are weak updates, and data, cross-task hub and `NS` edges on it carry `M(merged-instances)` (`crates/lp-graph/DESIGN_NOTES.md` G-10). Each criterion is sliced in `ci`; if any op is reached only through `M` edges, it is sliced again in `is`, AN-03 is checked, and one report is built from per-op tiers (`crates/lp-slice/DESIGN_NOTES.md`). Criteria are frame-free; caller-local actuals are reached through parameter boundary entries (S-07). The canonical merged storage costs `ci` precision for direct instance accesses; `ci+refine` recovers it.

- **AN-03. Monotonicity.** Every `is` path projects onto a `ci` path with the same `W` flags. Hence `π(Slice_is(SF)) ⊆ Slice_ci(SF)`, and every `is` verdict is at least as precise as the `ci` verdict (oracles O-21, O-22).
- **AN-04. Clone budget.** `is` stops cloning when the total cloned op count would exceed `analysis.is_clone_budget` (default 5,000,000). The remaining subtrees fall back to `ci`; the fallback is listed in the coverage report. The budget is a count, never a time (D-03). Settable (ADR-0060): see AN-04a.
- **AN-04a. Graph size limit (ADR-0059).** A graph (either mode) is refused when its *counted nodes* (op and parameter nodes after cloning plus call-linkage nodes, counted per call-graph SCC before linkage is built; a lower bound of the node count) would exceed `analysis.max_counted_nodes` (default 5,000,000). In `ci+refine` a refused `is` graph keeps the `ci` results of the functions that needed it, with a note (sound by AN-03); `is` mode and a refused `ci` graph stop with a message. Below the limit nothing changes. A count, never a time or memory reading (D-03).
  - **Settable (ADR-0060).** Both `analysis.max_counted_nodes` and `analysis.is_clone_budget` are settings: CLI `--max-graph-nodes` / `--is-clone-budget` on every graph-building command (`impact`, `record`, `slice`, `rules check`), server configuration section `analysis` (server-wide). Allowed values 1,000 to 100,000,000 (whole numbers); anything else is refused before analysis. A value other than the default is part of the analysis input: it is named in the impact report (`limits`), the `slice` and `rules check` output, the record binding (`logicproof.record-binding/4`, `options.max_counted_nodes` and `options.is_clone_budget`), the analyzer job (`logicproof.analyzer-job/2`) and the result cache keys; `verify` and the server's approval re-run use the recorded values, and a server whose settings changed refuses the approval of an older analysis (`409 inputs.changed`). With the default values every output is byte-identical to a run without the settings. The server refuses a graph over `analysis.max_counted_nodes` with the job code `analysis.too-large`. `analysis.max_counted_nodes` never changes a result it lets through (it only reads); `analysis.is_clone_budget` can (AN-04), which is why both are recorded.
- Recursion (IR-11): the strongly connected component is analysed in `ci` mode inside `is`.

### d.4 Arrays and structures
- Field-sensitive structs; constant index → one element; variable index → all elements, flagged `W(variable-index)` (IR-17, PRD L5).
- **AN-05.** A write with a variable index is a may-definition of every element (no kill). A read with a variable index reads every element.
- Whole-struct assignments define and use every leaf member.

### d.5 Indirect addressing, pointers, ANY, VARIANT
- Non-constant pointer, `ANY`, `VARIANT`, `REF_TO` targets, and unresolved absolute addresses resolve to `Top` (IR-17). A write to `Top` is a may-definition of every leaf location in the device; a read of `Top` reads every leaf. Implementation: a single `Top` hub with edges flagged `W(pointer-target)`.
- Peripheral/absolute accesses whose address is known resolve by bit-range overlap (IR-16).
- Every `Top` access is listed in the coverage report with the functions whose slices it reaches (FR-017).

### d.6 Opaque blocks
- **Visible content** (STL, GRAPH, SFC, L5X FBD in v1, provisional SD graphical, i.e. outside the documented subset of lp-sd SD-19): reads and writes = interface ∪ operand set (IR-21). Changes inside are detectable through `unit.sem`.
- **Invisible content** (know-how-protected, source-protected, parse failure): reads and writes = interface ∪ `Top`, unless the safety engineer confirms the **interface-only assumption** for that unit. The confirmation is recorded with name, time, reason and unit hash, appears in the evidence (EP-09), and is invalidated when the unit's interface hash changes.
- An opaque unit's internal state is one fresh persistent pseudo-location with an `NS` self-loop.

---

## (e) Standard-to-safety feeder trace (F-031, FR-031)

For each `b ∈ B` (§c.3):

1. `Feed(b) = Back(G, K4(b))`, where `K4(b)` are the F-unit read ops of `b`.
2. Report, sorted by NID:
   - **upstream writers**: ops in standard units inside `Feed(b)` that define a location in `Feed(b)`, each with task and unit;
   - **external write paths**: `Ext` nodes in `Feed(b)`, split into writable and writability-unknown;
   - **physical inputs**: `In` nodes;
   - **opaque contributors**: widened nodes, with reasons;
   - for each writer and each external path, the shortest explanation path to the F-unit read (§g.5).
3. **Rule checks** (F-037, v1 set; each has its own specification and tests, FR-041). Implemented in `lp-rules` as rule set `logicproof.safety-rules` 2026.1 (`rulesets/safety-rules.json`; specification `crates/lp-rules/RULES.md`; ADR-0036) for RC-01..RC-04; RC-05..RC-07 are deferred:
   - `RC-01` external write path (writable) into any `Slice(SF)`; writability from the export or from the hints file `external_access` (SB-17), otherwise "not checked";
   - `RC-02` location named or commented as bypass/muting/override (pattern list, deterministic) written in a standard unit and inside any `Slice(SF)`;
   - `RC-03` safety location written outside the safety domain. For Rockwell this includes standard code writing a `Class="Safety"` tag or a safety module's connection tag (`:SI`/`:SO`), with aliases classified by their ultimate base; lp-safety implements it, with related class-isolation flags, as rules `CL-01`..`CL-10` (`crates/lp-safety/DESIGN_NOTES.md` SB-13..SB-15). The vendor behaviour (GuardLogix rejecting such writes) is `UNVERIFIED` (L-45) and is never a verdict input (AL-11);
   - `RC-04` timer-preset **change** (§f, category `timer-preset`) seeded inside any `Slice(SF)` of the new version (v1, 2026-12-16; the verdict already carries the `timing` qualifier, the rule makes it a finding that needs a disposition);
   - `RC-05` edge memory shared by two edge ops (deferred);
   - `RC-06` undefined temp read inside any `Slice(SF)` (deferred);
   - `RC-07` timer preset inside any `Slice(SF)` coming from a non-constant source (deferred; this was the RC-04 draft before 2026-12-16).
   Rule findings never change verdicts. They are findings that need a disposition. A rule that lacks a fact it needs reports "not checked" with the reason; it never guesses.

---

## (f) Semantic diff

### f.1 Preconditions
Both snapshots are built with the same tool, `canon` and catalogue versions (IR-35). If not, both are rebuilt from their raw artefacts with the current tool.

### f.2 Noise suppression (FR-032)
The following never produce a change, because they are outside the semantic form (IR-32) or normalised (IR-29, IR-30): layout and coordinates; comments, titles and texts; `UId`/`ID` renumbering; wire UIds and wire order; `Parts` document order when no order-sensitive pair exists (§f.5); operand order of commutative inputs (`A`/`O` inputs, `Nary`); literal spelling and radix; whitespace and `Blank`/`NewLine`; `DocumentInfo`, `ExportDate`, `ExportOptions`; L5X `Use="Context"` objects; encoded AOI bodies, which mutate on every export (research/02 §2.2; `SignatureID` is compared instead). The SHA-256 of the encoded text (whitespace removed) is recorded as a presentation attribute `l5x.encoded-sha256`; it is never part of `unit.sem` and is used only to establish the unchanged status of a protected unit (§g.3).

### f.3 Two-level matching (plus element level)

**Level 1: units and declarations.**
1. Match by SIK (IR §9.1).
2. Unmatched units of the same kind with equal `unit.sem` → **renamed**.
3. Remaining unmatched pairs of the same kind with similarity `sim ≥ θ_unit` (default 4/5) → **renamed and modified**, chosen greedily by (similarity descending, old SIK, new SIK). `sim` is the Dice coefficient over the multisets of op hashes, kept as an exact fraction (D-02).
4. Declarations: the same procedure inside matched containers, with type + start value + attributes as the hash.

**Level 2: networks / statements inside matched units.**
1. Align the sequences of `network.sem` hashes with a longest-common-subsequence diff (Myers). Aligned equal hashes are **unchanged**.
2. Unaligned networks with equal hashes elsewhere → **moved**. A move is reported, but it is a semantic change only if the order relative to other networks that touch overlapping locations changed (otherwise informational).
3. Remaining pairs inside the same gap of the alignment with `sim ≥ θ_net` (default 1/2) → **modified**, greedy as above; the rest are **added**/**removed**.

**Level 3: ops inside matched networks** (for localisation and categories):
1. Pair ops by (kind, target SIK); then by op hash; then by UId as a hint, if kinds agree.
2. For paired ops with different hashes, a GumTree-style matching on the expression trees (top-down by subtree hash, then bottom-up by descendant overlap; research/03 §5) gives the edit script: which operand, constant, pin or sub-expression changed, with old and new values (FR-033).
3. SCL/ST: the same steps on the AST, statement by statement.

### f.4 Change record
`{ id, categories, element_old, element_new, value_old, value_new, source_old, source_new, seeds_old, seeds_new }`. `id` is the hash of the canonical record without `id`.

### f.5 Change categories

| Category | Detected when | PRD mapping (F-036) |
|---|---|---|
| `logic` | op kind, operator or expression structure changed | logic |
| `parameter` | only literal constants changed (not at a timer `PT`) | parameter/limit |
| `timer-preset` | only the `PT`/preset input of a timer changed | timing preset |
| `wiring` | an operand location, actual parameter or pin connection changed, the instruction stayed the same | logic |
| `io-address` | a declaration's `io_binding` or `address` changed | I/O address |
| `interface` | a unit's interface changed (member added/removed/retyped, default changed) | configuration |
| `call-target` | the callee of a call changed | logic |
| `control-flow` | the control-dependence parent set of an otherwise unchanged op changed (jump, label, return, zone) | logic |
| `order` | `Parts` order changed **and** the network contains an order-sensitive pair: two unordered ops writing overlapping locations, or an unordered write/read pair of overlapping locations (IR-23) | logic |
| `attribute` | a `semantic` or `unknown` attribute changed (IR-08), incl. retain flag, start value, safety class, protection, `DisabledENO` | configuration |
| `hmi-access` | *hmi_exposure* changed | HMI-writable path |
| `added` / `removed` | element only in one version | logic / configuration |

A change can carry several categories.

### f.6 Restart-only and timing tags
Start-value and retain-flag changes, and changes in code that only startup tasks execute (A-04a), are tagged `restart-only`. Timer-preset changes are tagged `timing` (PRD L4, L12).

- **Task moves (holdout2 F-5, lp-diff DF-22).** When only the program list of a declared task changes, only the moved programs are seeded (their execution context changed). The programs that stay in the task get one informational (non-semantic) record tagged `timing`: their task now runs more or less work, which can change its timing, but timing is not modelled (§a.9).
- **Moved statements (holdout2 F-8, lp-diff DF-24).** In a straight-line text network (all statements assignments, set/reset, edge or stateful instructions; pairs unique by content), a statement that only moved is one `moved` record. It seeds only statements whose input changed through the move (a reader that now reads the previous scan's value, or the reverse) and both writers of a location written twice; a move with no such conflict is informational. Other networks keep the conservative removal plus addition.

### f.7 From changes to seeds
- **AN-06.** Every change produces seeds in both graphs:
  - modified or removed elements → their nodes in `G_old`;
  - modified or added elements → their nodes in `G_new`.
- Declaration-level changes seed the location's nodes: start value / retain → `Init(l)`; HMI access → `Ext(l)`; I/O binding → `In(l)`/`Out(l)`; type change → every op that reads or writes `l`.
- Interface changes of unit `u` seed every call op of `u` and `Fi`/`Fo` (CI) or the clones (IS).
- Unit-level changes of a data unit (`lp-analysis/6`, holdout3 C-2, lp-diff DF-27): a global or instance DB seeds every access of the whole block (`Access(db, [])`: its locations' reads, writes, `Init`, `Ext`, `In`, `Out`); a UDT seeds every declaration typed with it; a tag table seeds nothing of its own (its tags are compared one by one). A declared system instance type is compared by its name (`siemens.ctu:CTU_INT` ≠ `siemens.ctu:CTU_SINT`, IR_SPEC §4.8), so a width change is a type change of the instance.
- Execution-context changes (lp-diff DF-26, `lp-analysis/6`): a context that reaches a unit only because it may call unknown code is labelled "(only through unknown code)"; when only such labels differ, the record has no seeds (the unknown call op is its own change and reaches `Top`, so paths through it are widened).
- `control-flow` changes seed the affected ops (catches an unchanged network that a moved label now skips; O-19).
- Changes of an invisible-content opaque unit cannot be seen (only its interface and attributes, e.g. `SignatureID`). See §g.3.

### f.8 Optional equivalence check (F-033, FR-034)

Scope: each changed **persistent target** `l` of a modified network or statement block.

1. **Eligibility.** Every op involved must have a catalogue entry with `equiv: yes`, which requires verified or research-backed Boolean semantics (`INSTRUCTION_SEMANTICS.md` §1.2). The function must be pure Boolean: no arithmetic, timers, counters, calls, opaque ops, or unordered writes to `l`. Otherwise the class is **changed (not classified)**.
2. **Transfer function.** Symbolic execution of the network/block in order gives `f_v(l) = Ite(guard, value, Pre(l))` over Boolean variables: the `Pre` values of the locations read and the inputs. Temps and wire locations are inlined. Variables are identified by SIK; renamed declarations use the Level 1 match.
3. **Decision.** Reduced ordered BDDs with a fixed variable order (sorted by SIK, D-01) and a node limit `analysis.bdd_node_limit` (default 1,000,000); over the limit → **not classified (limit)**. A SAT-based check (Tseitin encoding, solver with fixed deterministic settings) MAY replace BDDs for large functions; both MUST give identical classes on the test suite.
4. **Classes:**
   - `f_old ≡ f_new` → **behaviour unchanged**;
   - `f_new ⇒ f_old` valid and not equivalent → **stricter** (true in fewer situations);
   - `f_old ⇒ f_new` valid and not equivalent → **looser** (true in more situations);
   - otherwise → **mixed**.
   The class does not say whether a change is safer: that depends on the signal's polarity (energise-to-trip or not), which LogicProof does not judge.
5. **AN-07. Advisory only.** In v1, the equivalence class never changes a verdict. A "behaviour unchanged" change still makes the function *affected*, because the code changed and the vendor procedure still applies. The class is evidence for the engineer's scope decision. Revisit with the functional-safety advisor (PRD Q-E03).

---

## (g) Impact computation

### g.1 Inputs
`G_old`, `G_new`, seeds `Δ_old`, `Δ_new` (§f.7), the confirmed mapping, criteria `Crit_v(SF)` (§c.2). Criterion locations are mapped between versions by SIK and Level 1 renames.

### g.2 Paths
`Paths_v(SF)` = paths in `G_v` from a node in `Δ_v` to a node in `Crit_v(SF)`. A path is **widened** if any edge has a `W` flag or it starts at or passes through a widened node. It is **merged** if any edge has an `M` flag.

### g.3 Verdict rules

Applied in order; the first that matches decides.

| # | Rule | Verdict |
|---|---|---|
| V1 | A criterion location of `SF` cannot be resolved in one version (deleted, or renamed without a match) | **unknown** (mapping) |
| V2 | ∃ `v`, ∃ a path in `Paths_v(SF)` that is not widened | **affected** |
| V3 | ∃ `v`, ∃ a widened path in `Paths_v(SF)` | **unknown** (widened construct reached by a change) |
| V4 | `Back_v(SF)` (either version) contains a node of an invisible-content opaque unit whose unchanged status is not established | **unknown** (content not visible) |
| V5 | otherwise | **not affected** |

- **Unchanged status of an invisible unit** (V4) is established only by one of: equal L5X `SignatureID` **and** equal encoded content (SHA-256 of the `EncodedData` text, `l5x.encoded-sha256`) **and** equal `unit.sem` of the same SIK (holdout2 F-1, lp-impact IM-19; stricter than a `SignatureID` alone, because what the signature covers is `UNVERIFIED`); the vendor compare list not naming the unit **and** the unit being within the scope of that compare; or a recorded user attestation. Each source is shown in the evidence. A changed or missing `SignatureID`, or changed encoded bytes, keep **unknown**. An established unit's opaque-body call edges are not counted as unresolved calls.
- **V3 sub-rules** (shown as the rule name): `V3 content-not-visible` (the path passes an invisible-content unit; the reason names the unit, its kind, program and class, holdout2 F-2), `V3 not-scheduled` (A-08b), `V3 incomplete-project` (the path passes unknown code or code only unknown code may call, A-08c), `V3 widened` (any other widening).
- **AN-08. Unknown is never shown as not affected** (FR-035). A parse failure makes the unit opaque with invisible content (IR-40), so V4 covers NFR-040.
- **Rule `unmapped` (`lp-analysis/6`, holdout3 C-2, lp-impact IM-27).** After V1–V3 and the device rule, before V4: a semantic change with a unit, entry or op seed that maps to no node of the graph, in a version where the unit is not listed as not called, makes the function **unknown** (rule `unmapped`, the change listed under `unmapped_seeds`). A change that cannot be placed is never *not affected* (AN-08). Location seeds without a node are not gaps: no analysed code reads or writes the location.
- **Undeclared L5X names (`lp-analysis/4`).** In an L5X controller export an operand name that no tag, parameter or module tag declares is an enumeration constant only as a non-output operand of an instruction whose catalogue entry declares enumerated configuration arguments (the GuardLogix safety instructions, lp-l5x L5-14). Any other undeclared name, and any name reached through an alias, is an unresolved access (`W(unresolved-symbol)`, resolved as `Top`): a write through it may write every location and a read may read any write, so a change that reaches it gives V3 (*unknown*), never *not affected* (before, such a write was dropped; lp-l5x L5-21).
- **V1 and alias references.** A criterion location that names an alias whose base cannot be resolved is a V1 failure in that version and is not mapped from the other version (§c.2).
- **Qualifiers** on *affected*: `restart-only` if every non-widened path starts at an `Init` seed; `timing` if every non-widened path starts at a timer-preset seed; `context-merged` if every non-widened path is merged (CI mode; `is` or `ci+refine` resolves it); `coarse` if every non-widened path contains a `K` edge (the dependence goes through a recognised instruction whose pin-level semantics is `UNVERIFIED`). The semantic class (§f.8) is attached when computed.
- **Monotonicity:** adding seeds can only move a verdict from *not affected* to *unknown* or *affected*.

### g.4 Unchanged-but-affected (FR-037)

For every unit `U` with equal `unit.sem` in both versions:
- **AN-09.** If `Op(o) ∈ Chop_v(Δ_v, Crit_v(SF))` for some op `o` of `U`, some `SF` and some `v`, then `U` is listed as **unchanged but affected**, with `SF` and the explanation path through `U`. F-units are listed first. This implements Siemens §11.10 step 2, "This can also be safety-related project data that has not been changed" (research/04 [S28]).
- F-units that intersect `Fwd_v(Δ_v)` but reach no mapped criterion are listed separately as **reached, no mapped output** (possible mapping gap, FR-023).

### g.5 Explanation path selection (FR-036)

- **Cost** of an edge `e` is the vector `(w, x, ns, m, k, ext, 1)`: `w = 1` if `e` has a `W` flag or enters a widened node; `x = 1` for kind `X`; `ns = 1` for kinds `NS` and `DO`; `m = 1` for an `M` flag; `k = 1` for a `K` flag; `ext = 1` for kinds `E`/`R`. The last component counts hops. Path cost is the component-wise sum, compared lexicographically.
- **Algorithm.** Multi-source Dijkstra from all seeds (cost 0) in `G_v`. The priority queue is ordered by (cost, NID). When two predecessors give equal cost, the one with the smaller NID is kept. The path returned is the one to the criterion node with the smallest (cost, NID). This defines the path uniquely (D-11).
- Both versions are searched. The path shown is the cheaper one; on a tie, the path in `G_new`.
- **Hop rendering:** each hop shows its label (§b.2), the unit, network, op, and a clickable SourceRef; `P` hops show "via instance X" or "via U"; hub paths collapse to one `X` hop.

### g.6 Dependency-set changes
For each `SF`, compare `Inputs_v(SF)` = the `In`, `Ext` and `Init` nodes in `Back_v(SF)`, matched by SIK. Report added and removed inputs, for example "new input `"HMI".bypass` (external write)" or "input `"Door_locked"` no longer reaches SF-3" (research/03 §D.4).

---

## (h) Revalidation-scope suggestion (F-035, FR-038)

**Inputs:** the validation plan (tests with ID, title, linked functions `SF(t)`, optional linked code elements `Code(t)` by SIK, optional tags such as `wiring`, `timing`, `restart`); verdicts; change records.

Rules, applied to every test `t` in test-ID order:

| # | Condition | Outcome | Reason text (template) |
|---|---|---|---|
| S1 | ∃ `sf ∈ SF(t)` affected | suggest | "SF-x affected: <first hop> … <last hop> (<n> hops)" |
| S2 | ∃ `sf ∈ SF(t)` unknown | suggest | "SF-x unknown: <reason>" |
| S3 | `Code(t)` contains a changed element | suggest | "test exercises changed element <SIK>" |
| S4 | `SF(t) = ∅` and `Code(t) = ∅` | suggest, flag | "test not linked to any safety function; it cannot be excluded" |
| S5 | none of the above | **not suggested** | "no dependence path from any of the <k> change seeds to the outputs of SF-y (slice: <n> nodes; analysis <hash>)", one clause per linked function |

Additional items (not tests):
- **S6 wiring:** every `io-address` change, or I/O binding change of a location in any slice or of any F-I/O channel → item "wiring test suggested for <channel>" (FR-038). Tests tagged `wiring` for affected functions are suggested.
- **S7 timing:** a `timing`-qualified affected function → item "check response/reaction time for SF-x"; tests tagged `timing` for that function are suggested.
- **S8 restart:** a `restart-only`-qualified affected function → item "restart behaviour test for SF-x"; tests tagged `restart` are suggested.
- **Flags:** an affected or unknown function with no linked test → finding "SF-x needs revalidation but has no test in the plan".

The engineer's final scope (additions and removals, each with a justification) is stored next to the suggestion. Both appear in EP-07.

---

## (i) Reconciliation with the vendor compare (F-038, FR-040)

**Inputs:** `V` = the set of changed F-blocks from the Siemens compare (typed, CSV or PDF + typed list, FR-010), with the filter used (e.g. "Compare only F-blocks relevant for certification", research/04 [S28] §10.5). Optionally the old and new collective F-signatures (human-entered).

**LogicProof set:** `L = L_body ∪ L_dep ∪ L_invisible`:
- `L_body`: F-units added, removed, or with a different `unit.sem`;
- `L_dep`: F-units that read or write a declaration whose `address`, type or `io_binding` changed. This mirrors the Siemens note that a block can show as changed because "changes of addresses in the tag table … have an effect on this block" ([S28] §10.5);
- `L_invisible`: F-units with invisible content whose unchanged status is not established (§g.3).

**Matching:** by block name; the block number is a secondary check; a name that matches several units is ambiguous.

| Mismatch | Meaning | Handling |
|---|---|---|
| R1 `V \ L` | vendor reports a change LogicProof does not see | **blocking**; candidate explanations are offered but never applied automatically (system-generated F-blocks not in the export, tag-table changes outside the export, invisible content). A confirmed LogicProof miss is logged as a P0 product defect (FR-040) |
| R2 `L \ V` | LogicProof reports a change the vendor does not | **blocking**; candidates: change outside the vendor filter, an `unknown` attribute change (IR-08), a non-F unit misclassified |
| R3 ambiguous name | — | **blocking** |
| R4 signatures | old ≠ new collective F-signature but `L = ∅`; or old = new but `L ≠ ∅` | **blocking** (signatures are human-entered from the printout; research/02 §1.4) |

- **AN-10.** The change record cannot be submitted, and the impact cannot be approved, while any R1–R4 finding lacks a disposition with a reason (FR-040, J3 step 8).
- Reconciliation does not change verdicts. It tests the completeness assumption A-09.

---

## (j) Determinism rules (FR-042, NFR-010–NFR-012)

Every slice, diff and impact output carries `analysis_version` (`lp_ir::ANALYSIS_VERSION`, part of `ToolVersions`). It is bumped whenever lowering or analysis changes hashes or results; results with different analysis versions are not compared (ADR-0025 condition 8).

| ID | Rule |
|---|---|
| D-01 | Every output collection is sorted by a total canonical order (SIK, NID, IR-27). No result depends on hash-map iteration order. Dense node indices are assigned in NID order |
| D-02 | No floating point in any decision. Similarities and thresholds are exact fractions compared by cross-multiplication |
| D-03 | All limits are counts (BDD nodes, clone budget, GumTree tree size, array expansion), never wall-clock time. Hitting a limit gives a defined, reported result |
| D-04 | Parallel computation is allowed only for independent units of work whose results are merged in canonical order |
| D-05 | No randomness. Solvers run with fixed, documented deterministic settings |
| D-06 | Input order independence: artefacts are processed in sorted path order; archive entry order is irrelevant; duplicate paths, or paths that differ only in case, are blocking |
| D-07 | Platform independence: `/` path separators; line endings and BOMs do not affect semantic forms; no use of OS locale (case folding uses a pinned Unicode version) |
| D-08 | Canonical JSON output (IR-28). The analysis hash covers results only; timestamps, host names and durations live in an unhashed envelope |
| D-09 | The analysis manifest (F-039) lists tool version, `lpir_schema`, `canon`, catalogue version, rule-set version, configuration hash (mode, limits, thresholds, `kills`, user assumptions) and all input hashes |
| D-10 | User assumptions (interface-only, attestations, writability lists) are inputs with hashes; changing one changes the analysis hash and invalidates approvals (FR-054) |
| D-11 | Every tie-break is specified: matching (§f.3), path selection (§g.5), suggestion order (§h) |
| D-12 | Cross-OS CI job: 100 runs on Linux and Windows give the same analysis hash (FR-042) |

---

## (k) Complexity and performance targets

Let `S` = input size, `n` = number of ops, `L` = persistent leaf locations, `T` = tasks, `k` = mapped safety functions, `#N`, `#E` = numbers of graph nodes and edges.

| Phase | Complexity | Notes |
|---|---|---|
| Parse + fold | `O(S)` | streaming XML with size, depth and attribute limits (NFR-020) |
| Symbol resolution | `O(accesses × path length)` | indexed symbol tables; output order canonical |
| Reaching definitions | `O(b · d)` per body per iteration (bit vectors), few iterations | bodies are small |
| Graph | `#N = O(n + call-site params + L)`; `#E = O(Σ uses × reaching defs + T² · L)` | hubs keep cross-task and `Top` edges linear in defs + uses |
| `is` cloning | `O(Σ body sizes over the instance/call tree)` | capped by AN-04 |
| Slices | `O(#N + #E)` per criterion; all criteria in one pass with `k`-bit vectors over the SCC condensation: `O((#N + #E) · ⌈k/64⌉)` | |
| Diff | Myers `O((a + b) · D)` per unit; GumTree `O(m²)` per changed network, `m` capped | |
| Equivalence | worst case exponential; capped by BDD node limit | not classified when over the limit |
| Explanation | Dijkstra `O(#E log #N)` per verdict | |

**Targets** (from PRD NFR-001–NFR-003; reference project size is an assumption to validate in pilots: 2,000 POUs, about 150,000 ops, about 1,000,000 edges):

| Target | Budget split (hypothesis) |
|---|---|
| Full analysis < 5 min (NFR-001) | parse + fold ≤ 90 s; graph ≤ 60 s; all slices ≤ 30 s; reserve for `is` refinement and I/O |
| Diff + impact < 30 s, ≤ 10 changed blocks, cached baseline (NFR-002) | per-unit IR cache keyed by artefact hash + tool versions; only changed units re-folded; graph patched or rebuilt for affected tasks |
| Peak memory ≤ 8 GB (NFR-003) | dense integer node IDs, compressed adjacency (CSR), bitsets |

---

## (l) Known limitations and soundness statement

### l.1 What "not affected" means

**Statement.** A verdict *not affected* for safety function `SF` means: in LogicProof's model of both versions, built under assumptions A-01 to A-12 and the analysis mode recorded in the manifest, **no change seed has a dependence path to an output of `SF`**, no widened construct on any such path, and no invisible-content unit in `SF`'s slice whose unchanged status is not established.

**Why this supports the conclusion "the change cannot influence SF's outputs".** If no seed lies in `Slice_old(SF) ∪ Slice_new(SF)`, every element of both slices is unchanged. A removed or added definition that would kill or create a dependence is itself a seed on a path, so the two slices are made of the same elements with the same dependence edges. By the standard slicing property (Weiser; Horwitz, Reps, Binkley; research/03 §3), a slice computes the same values at its criterion as the full program for the same inputs and initial state. With the same environment inputs (`In`, `Ext`, `Clock`), the same initial state of slice locations, and any interleaving allowed by A-01, the outputs of `SF` therefore take the same values in both versions. This argument holds **in the model**. It is not a proof about the machine.

**Conditions under which the statement can be wrong.**
1. A parser or folding defect (IR does not match the export). Mitigation: hand-verified networks, differential tests, fuzzing (FR-011, FR-012).
2. The export does not contain everything the CPU executes (A-09): hardware configuration, F-I/O parameters, system-generated blocks, PROFIsafe settings (PRD L8). Mitigation: vendor reconciliation (§i).
3. A catalogue entry is wrong (A-10). Mitigation: all-to-all dependence for every stateful entry in v1.
4. Timing interference: a standard-code change that lengthens the cycle can affect watchdogs or F-monitoring times without any dataflow path. **Not modelled** (PRD L4). The engineer must consider it.
5. The safety-function map is wrong or incomplete (A-11, PRD L15).
6. Behaviour outside the PLC program: HMI/OPC UA projects, drives, other CPUs (PRD L9–L11).
7. Online changes, forcing, memory or firmware faults.

### l.2 Limitations table (adds analysis detail to PRD §9.2)

| # | Limitation | Effect | Handling |
|---|---|---|---|
| AL-1 | FlgNet in-network evaluation order `UNVERIFIED` (IR-23) | fewer kills; "same or next scan" labels | precision only; reachability unaffected |
| AL-2 | Network order assumed (A-08) | kills may be wrong if false | `analysis.kills = off` |
| AL-3 | `ci` merges FB instances and call sites | false positives, labelled `context-merged` | `is` or `ci+refine` |
| AL-4 | Variable indices, pointers, `Top` | widened → unknown verdicts | coverage report; code review |
| AL-5 | Invisible-content units | unknown unless unchanged status is established | vendor compare, `SignatureID` with equal encoded content, attestation |
| AL-6 | Equivalence is advisory and Boolean only | no verdict reduction | AN-07 |
| AL-7 | Unknown HMI writability | feeder traces list many "unknown" paths | user writability list |
| AL-8 | Undefined temp model `UNVERIFIED` | extra widened edges | catalogue flag after verification |
| AL-9 | No timing, no cross-CPU | §l.1 items 4 and 6 | stated in every record |
| AL-10 | Explanation path of an order change (holdout2 F-9) | the path of a reordered pair starts at the reader whose input changed and may be drawn in the old version (same-scan `D` hop); the next-scan dependence is named only in the `moved`/order record's edit text | read the change record next to the path; drawing the new-version `NS` hop would require seeding the unchanged writer (F-8 noise) |
| AL-11 | GuardLogix standard code and safety tags (holdout2 F-2) | a safety function whose backward slice reaches opaque or protected **standard** code stays unknown, although the controller may prevent standard code from writing safety-class tags (`UNVERIFIED`, ADR-0028, L-45) | the V3/V4 reason names the opaque unit (kind, program, class); lp-safety flags standard code that writes, or may write, safety-class tags (`CL-01`..`CL-03`, RC-03) for the reviewer, without changing the verdict; see future work below |

**Future work (design note, holdout2 F-2).** A register or hints option `class_write_barrier: confirmed` per controller could let the user attest that standard-class code cannot write safety-class tags (with the source the user relies on). With it, edges from a standard-class opaque unit into safety-class locations would be dropped instead of widened, and the attestation would be listed in the evidence like any other user attestation. Not implemented: no vendor source has been read (L-45), and the option must never be on by default.

---

## (m) Test oracles

### m.1 Notation (LogicProof test notation, not a vendor syntax)

```
LAD:  NWn:  --[a]--          normally open contact on a          (Contact)
            --[/a]--         normally closed contact             (Contact, Negated operand)
            --[P a | m]--    rising-edge contact, memory m       (PContact)
            --[N a | m]--    falling-edge contact, memory m      (NContact)
            { x | y }        parallel branches                   (O)
            --( q )          coil                                (Coil)
            --(S q) --(R q)  set / reset coil                    (SCoil / RCoil)
            [BOX inst: PIN=v, …] -> PIN=>target                  instruction box with instance
SCL:  Siemens-style SCL (#local, "Global".member)
Tasks: OB_Main (program cycle), OB_Cyc (cyclic interrupt), RTG1 (F-runtime group, main block FB_Safe)
Unless stated: mode ci, analysis.kills = on, one device, SF-1 output = "Q_SF1" (process-image output).
Slices are listed as location sets (projected from nodes) plus key ops.
```

Every oracle is a golden test: the expected values are part of the test, and any difference fails CI.

### m.2 Oracles

**O-01 Series logic** (AN-06, §b.4, §g.3 V2, §f.8)
- Old: `NW1: --[a]--[b]--( "Q_SF1" )`. New: `--[a]--[/b]--( "Q_SF1" )`.
- Slice(SF-1) = {a, b, Q_SF1}. Change: `logic` (negation added) at NW1.
- Verdict: **affected**. Path: `Op(NW1 coil)` → `Post(Q_SF1)` → `Out(Q_SF1)`, labels "same scan", "output".
- Equivalence: `a∧b` vs `a∧¬b` → **mixed**.

**O-02 Unrelated change (negative)** (§g.3 V5)
- As O-01 plus `NW2: --[c]--( lamp )`; change `c` to `d` in NW2.
- Slice(SF-1) = {a, b, Q_SF1}; seed in NW2 not in the slice; no widened nodes. Verdict: **not affected**. Scope: tests of SF-1 not suggested, with reason S5.

**O-03 Seal-in latch, same scan** (§b.4 keep, A-06)
- `#run := ("start" OR #run) AND NOT "stop"; "Q_SF1" := #run;`
- Slice = {start, stop, run, Q_SF1}; `run` has `Post(run) → Pre(run)` (NS).
- Change `"stop"` to `"stop2"`: `wiring`; **affected**; path is same-scan (no NS hop).

**O-04 Latch observed only in the next scan** (§d.2, §g.5)
- `NW1: --[run]--( "Q_SF1" )`; `NW2: --[start]--(S run)`.
- Change `start` to `start2` in NW2. **Affected**. The shortest path contains exactly one `NS` hop: `Op(NW2)` → `Post(run)` → `Pre(run)` → `Op(NW1)` → `Out`.

**O-05 Set/reset coils on one operand, order unknown** (IR-23, §b.4 `DO`)
- Research/08 Excerpt A network (NBox → RCoil `#faults_clear`; PBox → SCoil `#faults_clear`; `A(run, #faults_clear)` → Coil `"DataFromSafety".running` → Coil `"interlock"`). SF-1 output = `"interlock"`.
- Slice = {estop_clear, last_estop_clear, reset, last_reset, faults_clear, "DataToSafety".run, "DataFromSafety".running, interlock}.
- Edges from RCoil/SCoil ops to the `A` read are `DO`. Neither coil kills the other.
- Change `"reset"` to `"reset2"` → **affected**; the path contains one `DO` hop, labelled "same or next scan (order not known)".

**O-06 Parts order swap** (§f.5 `order`, §f.2)
- O-06a: in O-05, swap the document order of RCoil and SCoil only. Category `order` (order-sensitive pair on `#faults_clear`). **Affected**; equivalence **not classified**.
- O-06b (negative): swap the document order of two coils writing different, unread locations. **Zero changes**; `network.sem` equal (FR-032).

**O-07 Flip-flop type change** (IR §6.4, §f.8 eligibility)
- `Sr(s=a, r1=b)` → `Rs(r=b, s1=a)` driving `"Q_SF1"`. Category `logic`. **Affected**. Equivalence: **not classified** (dominance `UNVERIFIED`, `equiv: no`).

**O-08 Timer preset** (§f.5 `timer-preset`, §g.3 qualifier, §h S7)
- `[TON #t1: IN=door_closed, PT=T#500ms] -> Q => "Q_SF1"`; change PT to `T#300ms`.
- Category `timer-preset`, tag `timing`. **Affected (timing)**. Class: **changed (not classified)**. Scope: item S7 plus tests tagged `timing` for SF-1.
- O-08b (negative): the same change on a timer that drives only `lamp`. **Not affected**.

**O-09 Timer output read later via the instance** (§b.10 *Stateful*)
- `NW1: [TON #t1: IN=x, PT=T#2s]` (Q not wired); `NW2: --[#t1.Q]--( "Q_SF1" )`.
- Slice includes x, all `#t1` members, `Clock`. Change `x` → `x2`: **affected**; path `Op(NW1)` → `#t1.Q` → `Op(NW2)`.

**O-10 Shared edge memory** (§b.10 *Edge*, RC-05)
- `NW1: --[P a | m]--( "Q_SF1" )`; `NW2: --[P c | m]--( lamp )` (same memory `m`).
- Slice(SF-1) contains `c` (via `m`). Change `c` → `c2`: **affected (coarse)**, because `PContact` pin semantics is `UNVERIFIED` (`INSTRUCTION_SEMANTICS.md` §3.2); rule RC-05 fires.
- O-10b (negative): NW2 uses memory `m2`. Same change → **not affected**.

**O-11 System-instruction instances are never merged** (§b.6)
- `#e1(CLK := a)` and `#e2(CLK := c)` (both `R_TRIG`); `"Q_SF1" := #e1.Q`. Change `c` → `c2`.
- **Not affected**, in both `ci` and `is` modes.

**O-12 Standard → safety transfer across tasks** (§b.7, §c.3, AN-09)
- `OB_Main` (standard): `"DataToSafety".run := "Start_PB" AND NOT "Fault";`
- `RTG1`, `FB_Safe` (F_LAD): `--["DataToSafety".run]--[ "Estop_OK" ]--( "Q_SF1" )`.
- `B ⊇ {"DataToSafety".run}`. Change in OB_Main: `"Fault"` → `"Fault2"`.
- **Affected**; path: `Op(OB_Main stmt)` →X→ `Op(FB_Safe coil)` → `Out`; labels "other task (OB_Main → RTG1)".
- `FB_Safe` is listed as **unchanged but affected**.

**O-13 §11.9 boundary set** (§c.3, FR-021)
- `FB_Safe` reads tags `"Std_A"`, `"Std_B"` and DB member `"StdDB".c`. The user enters the summary list {`"Std_A"`}.
- `B_tags` = {Std_A, Std_B}; `B_db` = {StdDB.c}. Differences: `"Std_B"` (blocking until explained); `"StdDB".c` (candidate explanation: DB member, list scope `UNVERIFIED`).

**O-14 Mode selection: control dependence precision** (§b.5)
```
CASE "Mode" OF
  2: "SLS_Limit" := 250;      // SF-1 uses SLS_Limit
  3: "Lamp" := TRUE;
END_CASE;
```
- Slice(SF-1) = {Mode, SLS_Limit, …}; `Br(CASE)` → `Op(SLS_Limit := 250)` (C).
- O-14a: change `"Lamp" := TRUE` to `FALSE` → **not affected** (Lamp is not in the slice; control dependence does not flow from the branch body back).
- O-14b: change `250` to `300` → `parameter`, **affected**.

**O-15 Mode written by the HMI** (A-07, §e, RC-01)
- O-14 with `"Mode"` marked HMI-writable. No code change.
- Feeder trace for SF-1 lists `Ext("Mode")` (writable). RC-01 fires. No verdict (no seeds).

**O-16 Muting/bypass from the HMI** (§f.8, RC-01, RC-02)
- Standard: `"DataToSafety".muting := "HMI".bypass_req AND "KeySwitch";`. F: `"Q_SF1" := ("LC_OK" OR "DataToSafety".muting) AND …`.
- New: `"DataToSafety".muting := "HMI".bypass_req;` (key switch removed).
- **Affected**; categories `logic`; class **looser**; RC-01 and RC-02 fire; the dependency-set change (§g.6) reports "input `"KeySwitch"` no longer reaches SF-1".

**O-17 HMI access flag change** (§f.7, `hmi-access`)
- `"SpeedLimit"` (in Slice(SF-1)) changes writability from false to true. **Affected**; seed `Ext("SpeedLimit")`.
- O-17b (negative): the same change on `"Lamp"` → **not affected**.

**O-18 Jump over a network** (§b.5)
- `NW1: --["Maint"]--(JMP L1)`; `NW2: --[a]--( "Q_SF1" )`; `NW3: L1: …`.
- Slice includes `Maint` (C via `Br(NW1)`). Change `"Maint"` → `"Maint2"`: **affected**.

**O-19 Label moved** (§f.5 `control-flow`)
- O-18 with label `L1` moved from NW3 to NW2, so NW2 is now skipped when `Maint` is true. NW2 itself is unchanged.
- NW2's control-parent set changes → seed `Op(NW2)` (`control-flow`). **Affected**.

**O-20 Jump, unrelated change (negative)**
- O-18 plus `NW4: --[c]--( lamp )` after the label; change `c` → `d`. **Not affected**.

**O-21 Multi-instance user FB** (§b.6 `M`, §d.3, AN-03)
- `FB_Door` (body: `#ok := #closed AND #locked;`); instances `#door1`, `#door2`; `"Q_SF1" := #door1.ok`. Change the actual `closed` of `#door2` from `"D2_closed"` to `"D2_closed_new"`.
- `ci`: **affected (context-merged)**; the path contains an `M(merged-instances)` hop.
- `is`: **not affected**. Check: `π(Slice_is) ⊆ Slice_ci`.

**O-22 Shared FC call sites** (§b.6 `M(shared-call-sites)`)
- `FC_And(x, y) → r`, called twice: `r1 := FC_And("a", "b")` feeds SF-1; `r2 := FC_And("c", "d")` feeds a lamp. Change `"d"` → `"e"`.
- `ci`: **affected (context-merged)**. `is`: **not affected**.

**O-23 Task preemption defeats a kill** (A-01, AN-01)
- `OB_Main`: `"Cmd" := FALSE; … "Q_SF1" := "Cmd" AND "Ready";`. `OB_Cyc`: `"Cmd" := "Remote_Req";`.
- Within OB_Main, `"Cmd" := FALSE` kills earlier definitions. Under preemption, OB_Cyc can write between the two statements. Change `"Remote_Req"` → `"Remote_Req2"`: **affected**, with an "other task" hop.
- O-23b (negative): OB_Cyc writes only `"Diag"`, which is not read by OB_Main. **Not affected**.

**O-24 Undefined temp** (§b.9, RC-06)
- `FC_A` (in Slice(SF-1)) reads `#tmp` before writing it; `FC_B`, in the same task, writes its own temps. Change in `FC_B`.
- `FC_B`'s temp writes reach `Undef(t)` → `FC_A` → `Q_SF1` with `W(undefined-temp)`. Verdict: **unknown**; RC-06 fires.

**O-25 Arrays** (§d.4)
- O-25a: `#arr[#i] := "x";` and `"Q_SF1" := #arr[3];`. Change `"x"` → `"x2"`: **unknown** (`W(variable-index)`).
- O-25b (negative): `#arr[2] := "x";` and `"Q_SF1" := #arr[3];`. Same change: **not affected**.

**O-26 Unknown instruction** (IR-36, FR-014)
- `Part Name="FOO_BAR"` (not in the catalogue) with input `a` and output wired to `"Q_SF1"`. Change `a` → `a2`.
- **Unknown**; coverage gap "unknown instruction FOO_BAR at <SourceRef>".

**O-27 Know-how-protected FB** (§d.6, §g.3 V4)
- `FB_Lib` (KHP, interface only) is in Slice(SF-1). No visible change anywhere in the slice.
- No evidence → **unknown** (content not visible).
- With the vendor compare in scope and not naming `FB_Lib` → **not affected**, and the evidence shows "unchanged status: vendor compare".

**O-28 EN/ENO** (IR-20)
- `[MOVE en=c: in=5 → out1 => "SpeedLim"]`; `"SpeedLim"` in Slice(SF-1). Change `c` → `c2`: **affected** (C edge).
- O-28b (negative): a box whose ENO drives nothing, with an unrelated input change. **Not affected**.

**O-29 Call target and actual parameter** (§f.5)
- O-29a: `"FC_Check_v1"("In1" := a)` → `"FC_Check_v2"(…)` on a path to SF-1: `call-target`, **affected**.
- O-29b: actual `a` → `b`: `wiring`, **affected**.

**O-30 Start value of a retentive member** (A-04, §g.3 qualifier)
- `#count` (`Remanence` retentive, start value 0 → 5) in Slice(SF-1). **Affected (restart-only)**; path `Init(#count)` →R→ `Pre(#count)` → … ; scope item S8.

**O-31 Noise only** (FR-032)
- Re-export with renumbered UIds and `ID`s, changed comments and titles, reordered wires, and swapped inputs of an `A` box.
- **Zero changes**; all `unit.sem` equal; all verdicts **not affected**.

**O-32 Equivalence classes** (§f.8, AN-07)
- O-32a: `q := NOT(NOT a AND NOT b)` → `q := a OR b`: change `logic`; class **behaviour unchanged**; verdict still **affected**; the reason text includes the class.
- O-32b: `"Enable" := "Door_closed"` → `"Enable" := "Door_closed" AND "Locked"`: class **stricter**.

**O-33 Reached, no mapped output** (§g.4)
- A changed standard FC writes a value read by unchanged F-block `FB_X`, whose outputs are not mapped to any function.
- `FB_X` is listed under **reached, no mapped output**. Orphan finding (FR-023).

**O-34 Vendor reconciliation** (§i)
- O-34a: a tag-table address of `"Std_A"` (read by `FB_Safe`) changes. The vendor compare lists `FB_Safe`. LogicProof: `FB_Safe ∈ L_dep`. **No mismatch**.
- O-34b: the vendor list contains `FB_Other`, which LogicProof finds unchanged. **R1 blocking finding**; submission refused until dispositioned.
- O-34c: collective signature equal, but LogicProof finds an F-unit change. **R4 blocking finding**.

**O-35 Determinism** (D-01–D-12)
- Analyse the same inputs (a) twice, (b) with archive entries in reverse order, (c) on Linux and Windows. Identical analysis hash in all runs.

**O-36 Multi-scan chain** (§d.2)
- `NW1: "Q_SF1" := #s3;` `NW2: #s3 := #s2;` `NW3: #s2 := #s1;` `NW4: #s1 := "In_X";` (each stage takes one scan).
- `"In_X" ∈ Slice(SF-1)`; the shortest path has 3 `NS` hops. Change `"In_X"` → `"In_Y"`: **affected**. A one-previous-scan analysis would miss this dependence (research/03 §3, VetPLC).

**O-37 F-system instruction: coarse vs widened** (`INSTRUCTION_SEMANTICS.md` CR-6, §g.3)
- O-37a: `FB_Safe` (F_LAD) contains `Part Name="ESTOP1"` (instance `#estop1`); its output member is wired to `"Q_SF1"`; the emergency-stop input is wired from `"ES_Button_1"`. Change the input to `"ES_Button_2"`.
- **Affected (coarse)**: the path crosses the `ESTOP1` instance through a `K(ESTOP1)` edge; category `wiring`.
- O-37b: the same network with `Part Name="SFDOOR"` (known-name-unverified) instead of `ESTOP1`. The same kind of change gives **unknown** (`W(unverified-semantics)`), and the coverage report lists `SFDOOR` in the verification backlog.

### m.3 Coverage of the required themes

| Theme | Oracles |
|---|---|
| set/reset | O-05, O-06, O-07 |
| timers | O-08, O-09 |
| edges | O-05, O-10, O-11 |
| interlocks | O-12, O-32b |
| mode selection | O-14, O-15 |
| muting/bypass from HMI | O-15, O-16, O-17 |
| standard → safety transfer | O-12, O-13, O-34a |
| jumps | O-18, O-19, O-20 |
| multi-instance FBs | O-11, O-21, O-22 |
| cross-scan latch | O-03, O-04, O-36 |
| task preemption | O-12, O-23 |
| widening / unknown | O-24, O-25, O-26, O-27, O-37b |
| F-system instructions | O-37 |
| noise, determinism | O-06b, O-31, O-35 |

---

## Sources

All research files were read 2026-12-15; their primary sources and access dates are listed in them.
- `docs/research/03-analysis-techniques.md`: ScanDG design (§B), cross-scan treatment and VetPLC limitation (§1, §3), diff approach (§D), GumTree and matching strategies (§5), Weiser and Horwitz/Reps/Binkley slicing (§3, refs [35], [36]).
- `docs/research/04-competition.md` [S28]: Siemens STEP 7 Safety V21.1 §8.2/§11.9 (standard tags read by the safety program), §10.5 (compare and tag-table address note), §11.10 (impact analysis step 2).
- `docs/research/08-format-samples.md`: Excerpt A (used in O-05), order question (§1.8), observed instruction names.
- `docs/research/02-plc-formats.md`: signatures only via Openness / printout (§1.4); encoded AOI mutation (§2.2).
- Control dependence: Ferrante, Ottenstein, Warren, "The program dependence graph and its use in optimization", ACM TOPLAS 9(3), 1987. Cited from general knowledge; not re-read in this research (verify the citation before external publication).
