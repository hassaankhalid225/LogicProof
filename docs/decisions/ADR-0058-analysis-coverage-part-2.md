# ADR-0058: analysis coverage part 2 — SQR, MUX and ENO from vendor pages; one unprovable index write (F-1)

- **Status:** Accepted with one change (lead, 2026-12-18; proposed by the wave-4 analysis-coverage agent)
- **Date:** 2026-12-18
- **Deciders:** lead; proposed by the analysis-coverage agent
- **Related:** ADR-0054 (catalogue 2026.12.4, `lp-analysis/5`); ADR-0057 (holdout3 fixes,
  `lp-analysis/6`); `crates/lp-eval/RESULTS_HOLDOUT3.md` (F-1, HST-053…057);
  INSTRUCTION_SEMANTICS §3.6, §5; lp-lower L-09, L-19; lp-graph G-*; ANALYSIS_SPEC §b.4, §b.6

## Context

After ADR-0057 the holdout3 unexpected-unknown rate was 7.4 % (99/1340 pairs) against a
target of ≤ 5 %. Two causes were named: unresolved `MUX`/`SQR`/`ENO => …` calls (the HST
family, HST-053…057, 12 pairs) and F-1 (one write `arr[#k]` with an unprovable index joins
every element of `arr` through `arr[*]`). The frozen labels and corpus are not edited here.

## Decision

### 1. Catalogue 2026.12.5: `SQR`, `MUX` and the `EN`/`ENO` pins (from vendor pages)

All pages accessed 2026-12-18 (URLs in the catalogue entries and INSTRUCTION_SEMANTICS §5
[VEN-SQR], [VEN-MUX], [VEN-LAD-ENO], [VEN-DEMUX]).

- **`siemens.sqr`** (E-VEN / S-VEN): the SCL page gives one floating-point input and the
  square as function value; the LAD page lists `EN`/`ENO`. Pure call, result ← input.
- **`siemens.mux`** (E-VEN / S-VEN): pins `K`, `IN0`… (variadic), `INELSE`, function value,
  `EN`/`ENO`; result ← `K`, every `IN`, `INELSE`. The SCL page (EN and DE text) also says:
  "If a tag with a valid data type is specified at the input parameters and the K parameter
  has a negative integer, the value of the tag is changed." / "Wenn Sie an den
  Eingangsparametern eine Variable mit gültigem Datentyp angeben und der Parameter K eine
  negative Ganzzahl hat, dann wird der Wert der Variable verändert." The page does not say
  which tag or what value. A pure call cannot express that write, so `lp-lower` lowers `MUX`
  as a pure call **only** when `K` cannot be negative: an integer literal ≥ 0, or a plain
  resolved operand (names and members, no index, no widening) of type `USInt`/`UInt`/
  `UDInt`/`ULInt`. Anything else (a signed `Int`, an expression, an unknown name, no `K`)
  stays an unresolved call (Top) with an Info diagnostic `lower.pure-call-unresolved` that
  says why. For the index-range facts (L-19) `MUX` arguments always count as written.
- **`EN`/`ENO` pins** on `siemens.abs`, `sqrt`, `sqr`, `min`, `max`, `limit`, `sel`, `mux`
  (status `documented`): each LAD page lists `EN` (Input, BOOL) and `ENO` (Output, BOOL) and the
  conditions for ENO 0. A dependence row `ENO ← EN + every input` is added. The exact ENO value
  is not modelled.
- **`ENO => x` lowering** (L-09): on a pure function whose entry has a documented `ENO` output
  pin, `ENO => x` is lowered as the pure value plus one `Assign` of `x` before the statement
  that uses the value. The `Assign`'s value is `Opaque{eno:<catalogue id>}` over every argument
  and `Read(x)`; the `Read(x)` covers "x keeps its value". So a change of any argument reaches
  readers of `x`, and a change of `x`'s old value too. Any other output argument, or `ENO` on a
  function without a documented `ENO` pin (the conversions, `INT_TO_REAL(…, ENO => x)`), stays
  an unresolved call.
- **`DEMUX` is not catalogued.** Its SCL page was read: it writes outputs (`OUT0 …`,
  `OUTELSE`), and a note says implicit conversion can change outputs that are not selected.
  That is not precise enough for exact dependence rows, so `DEMUX` stays unknown.

UNVERIFIED (no public page found): that SCL accepts `ENO => x` on these standard functions
(no SCL page on the EN/ENO mechanism for S7-1200/1500 was found); the exact ENO value; which
tag a negative `K` changes. These do not affect soundness: the lowering is a dependence
over-approximation and keeps the old value.

### 2. F-1: one unprovable index write no longer joins every element (lp-graph G-23)

**Problem.** `"D".arr[#k] := "b"` with an unprovable `#k` is lowered as a may-definition of
the location `W = "D".arr[*]` (L-19). The graph keeps one node per location and connects
overlapping locations (IR-16), so `W` overlaps every element location `"D".arr[1]`,
`"D".arr[4]`, … (flag `W(variable-index)`). A value of `arr[4]` then reaches readers of
`arr[1]` through any node keyed by `W`: the keep use of the may-definition (§b.4: the old
value of `W`, i.e. of every element, flows into the new value of `W`), the entry node
`Pre[W]`/`Fi[W]` (a read of `arr[1]` sees the entry value of every overlapping location, and
`Post[arr[4]] --NS--> Pre[W]`), the exit nodes `Post[W]`/`Fo[W]`, linkage `Ai/Ao(W)` and the
cross-task hubs. Semantically, after `arr[k] := b` the cell `arr[1]` holds `b` or its own old
value; the old `arr[4]` never reaches `arr[1]`. Every such path is flagged
`W(variable-index)`, so the answer is *unknown*: sound, but 82 of the 87 holdout3 unexpected
unknowns.

**Construction.** Let a *group* be the locations with one frame and one root (`loc.rs`
`GroupKey::Root`; absolute and `Top` locations are not touched). A location `W = P[*]S` is
*expandable* if its path has exactly one `AnyElem` (at position `|P|`) and no `Whole`, and
no step accesses `W` through an IR-19 alias with several call sites (`alias_merged`; such
accesses are linked only at the sites that bind them, by path prefix, which a piece of `W`
does not have). Its *pieces* are the plain (wildcard-free) locations `C` of the same group
whose path starts with `P`, has an `Elem` at position `|P|`, and overlaps `W` (`paths_overlap`
is `Some`). The *rest* of `W` is `W` itself. If `W` has no piece or more than 64 pieces it is
not expanded (the old construction, which is conservative).

1. After step extraction and the interning of extra locations, and before REF/MOD, linkage
   and overlap computation, every use of an expanded `W` in every step of every frame gets
   one extra use of each piece `C` (same `ctrl`), and every definition of `W` one extra
   may-definition of each piece (never `must`). Both are marked `piece`. The access of `W`
   itself stays (the rest). The keep use (§b.4) of a may-definition of `W` is **dropped**,
   and no keep use is added for the pieces (Lemma 0). A per-piece keep is not enough: the
   graph has one node per step, and every use of a step feeds every definition of that step,
   so a kept old `arr[4]` would leave the step through the piece definition of `arr[1]`. The
   first implementation kept per-piece keeps; holdout3 SRT stayed at 87 unexpected unknowns,
   with paths `Fi X_Stat ["Lane".clear[4]] --D W--> Op X_Stat … --X W--> Op F_Sort` (keep of
   `clear[4]` into the step, piece definition of another element out).
2. The overlap relation used to build edges drops exactly the pairs `(W, C)` with `C` a piece
   of an expanded `W` (both directions). Every other pair stays, including pairs between `W`
   and containers (`"D".arr`, `"D"`), other wildcard locations, and every cross-group pair
   from `InstT` expansion. `ScanDg::overlaps()` keeps the **full** relation, and
   `defs_of`/`uses_of` list only the original (non-piece) accesses, so seeding (lp-slice
   `seeds`, `value_sources_at_reads`, lp-impact seed mapping, lp-rules) is unchanged: a
   criterion or seed on `C` still finds the steps that access `W`, at tier `All`.
3. Every edge whose value goes into a piece use or out of a piece definition gets the flag
   `W(variable-index)`: reaching-definition edges, entry edges, exit edges to `Post`/`Fo`/
   startup `Pre`, and the writer→hub and hub→reader edges of cross-task hubs. A path through
   an unprovable write therefore stays widened (*unknown*, V3), as before; only paths that
   carried one element's value into another element disappear.
4. Pieces get no `Ext`, `In`, `Out` or `Undef` edges of their own at the accessing step: the
   access of `W` keeps its own edges, as before. `Pre[C]` gets `In(C)`/`Init(C)` like any
   entry node.
5. A linkage definition `Ao(C)` at a call is a must-definition only if `C` is precise, the
   call is sure, **and** `C` is in the callee's MOD set through a non-piece definition. A
   location that the callee only writes through pieces is a may-definition at the call, so
   the caller's kills of `C` are exactly those of the old construction. Linkage accesses
   `Ai(C)`/`Ao(C)` of a location the callee reaches only through pieces are marked `piece`
   too, so their edges carry `W(variable-index)` like the old `Ai(W)`/`Ao(W)`. (Without this,
   deleting the call of a writer, holdout3 SRT-169, answered *affected* V2 on the path
   `Ao Main ["Lane".clear[5]] --D--> Ai … --P--> Fi X_Nest …`: the seed is the call, so the
   path starts after the flagged edge in the callee.)

**Soundness argument.** Write `cells(X)` for the storage cells a location covers. The old
graph is sound (ANALYSIS_SPEC §b); we show that every dependence path of the old graph that
corresponds to a real flow of one cell `c` has a counterpart in the new graph with at least
the same flags, and that kills are unchanged.

- *Lemma 0 (keep).* Dropping the keep use of a definition that kills nothing removes no
  real flow. A real flow of cell `c` through a keep is: a definition `d0` of `c` reaches the
  step `S`, `S` leaves `c` unchanged, and a later read `U` of `c` sees it. `S`'s definition is
  a may-definition, so it kills nothing; the def-clear path for `c` from `d0` through `S` to
  `U` is a def-clear path for `d0`'s location in the graph (Lemma 2), so `d0 → U` (or
  `d0 → Post/Fo`, for a flow that leaves the frame) is a direct edge already. Every edge on
  that direct path is an edge the old graph had too, so no flag is lost. The other keep
  use, the weak update of merged `InstT(F)` storage in `flow` (which may kill), is not
  touched.
- *Representatives.* For an expanded `W` and `c ∈ cells(W)` let `rep_W(c)` be a piece of `W`
  containing `c` if one exists, else `W`. For any other location `rep_X(c) = X`.
- *Lemma 1 (overlap).* If `X` and `Y` overlap in the old relation and `c ∈ cells(X) ∩
  cells(Y)`, then `rep_X(c)` and `rep_Y(c)` overlap in the reduced relation. Removed pairs
  are only `(W, C)`, `C` a piece of `W`. Cases: two plain locations containing `c` in one
  group are prefix-related and never removed; a piece `C` and a container or a non-expanded
  wildcard location are never a removed pair; `rep_X(c) = C` (piece of `X`) and `rep_Y(c) =
  Y` (rest of expanded `Y`) would be a removed pair only if `C` were a piece of `Y`, but then
  `C ∋ c` would make `rep_Y(c)` a piece, a contradiction; rest–rest pairs are wildcard pairs,
  never removed; cross-group pairs are never removed, and two cross-group locations that both
  contain `c` overlap through the same instance root (`InstT` expansion is structural).
- *Lemma 2 (kills).* No new must-definition is introduced (pieces are may-definitions, item 5
  keeps linkage kills as before). A definition of `rep_X(c)` is killed only by a
  must-definition of a location `q` with `rep_X(c)` in `covers(q)`, i.e. `q`'s path is a
  prefix of it, so `q ⊇ rep_X(c) ∋ c`: that must-definition writes `c`, so the real flow of
  `c` is cut there too. Hence along a def-clear path for `c` the representative's definition
  reaches wherever the old definition did.
- *Lemma 3 (universe and entry/exit).* Every frame whose steps accessed `W` now accesses all
  its pieces, so the frame's universe contains `rep_W(c)`, it has an entry definition, and it
  is in the frame's defined set when `W` was. `entry_sources`, `exit_targets`, NS, `Init`/`In`
  and startup `R` edges are created per location and connect overlapping locations (reduced
  relation, Lemma 1).
- *Routes.* A real flow of `c` from a write to a read is a chain of the old graph's edges:
  reaching definitions inside a frame; entry (`Pre`, `Fi`, `Undef`) and exit (`Post`, `Fo`,
  startup `Pre` via `R`); next scan (`Post → Pre`, NS); linkage (`Ai`/`Ao`, REF/MOD computed
  after expansion, so they contain the pieces) and parameter edges (`P`, by formal name for
  every formal location, pieces included); cross-task hubs (writer and reader lists contain
  the pieces; hub pairs by the reduced overlap, Lemma 1); IR-19 aliases (an alias access of
  a wildcard location with several sites excludes it from expansion; others are ordinary
  accesses and are expanded); merged-instance weak updates (the extra keep use in `flow` is
  made for every definition of merged storage, pieces included, and inherits `piece`);
  `Ext`/`In`/`Out` (unchanged at the original access); `Top` (node-level, unchanged).
  Replacing every location `X` in the chain by `rep_X(c)` gives a chain of new edges by
  Lemmas 1–3. Each new edge has the old edge's flags or more: the only flag the old edge got
  from the removed pair is `W(variable-index)`, and item 3 adds it to every edge into a piece
  use and out of a piece definition, which are exactly the accesses that replaced `W`.
- *What disappears.* A path that entered a node keyed by `W` with the value of one piece and
  left it towards another piece: the keep use of `W` is now per piece, `Pre[W]`/`Post[W]`
  only carry the rest, and no edge connects `W` with its pieces. That is the F-1 join.
- *Not covered (unchanged, still sound, still imprecise):* joins through a container
  (`"D".arr` written whole), through wildcard locations with two `AnyElem` or a `Whole`,
  through `InstT` and other cross-group overlaps, and through `W` with more than 64 pieces.

The argument relies on the reaching-definitions engine treating a may-definition as no kill
and on overlap being the only way a use finds definitions of other locations (`flow`,
`build.rs`); both are checked by the adversarial tests
(`crates/lp-impact/tests/variable_index_pieces.rs`, one test per route: the write reaching
every element and its index, a variable-index read, next scan, caller/callee in both
directions and the old value passing a call, an FB instance and the deleted call, a
cross-task hub, the startup task, an IN_OUT alias with two call sites, a kill of one element,
unprovable writes in two blocks, a whole-array copy; SF-07 seeds an array element as output).
Mutation check: with the expansion disabled the two precision tests fail; with the flag
removed 8 tests fail (answers turn V2); with the piece definitions removed 8 soundness tests
fail (answers turn *not affected*).

### 3. `ANALYSIS_VERSION` = `lp-analysis/7`

Items 1 and 2 change lowered ops, `unit.sem`, graph edges, diff records and verdicts for the same
input files.
Stored `/6` results are re-derived, never compared.

## Upgrade note (pattern of ADR-0054 decision 4)

An analysis made before `lp-analysis/7` that is still waiting for its approval cannot be
approved after the upgrade: the approval re-runs the analysis, the record hash binds the
analysis version, and the server answers `409 inputs.changed` ("create a new change
analysis"). Approved records stay valid and verifiable (verification checks the record's own
bindings and signature, not the running version).

## Evidence

Base `5b97f82` (`lp-analysis/6`, catalogue 2026.12.4). "Before" = reference binary
`just refeq-ref 5b97f82`; "after" = this change (release build). All lp-eval tests pass before
and after (`LP_EVAL_BIN=… cargo test --release -p lp-eval -- --include-ignored`).

| Set | Recall | Unknown, all pairs | Widening-induced pairs answered unknown | Other metrics |
|---|---|---|---|---|
| open | 403/403 = | 10 → 5 / 1412 | 10 → 5 / 33 | unchanged |
| holdout | 102/102 = | 3 → 1 / 352 | 3 → 1 / 8 | unchanged |
| holdout2 | 547/547 = | = | = | output identical |
| ci | 51/51 = | 2 → 1 / 222 | 2 → 1 / 8 | unchanged |
| holdout3 | 226/226 = (strict 98.2 % =) | 217 → 125 / 1460 (14.9 → 8.6 %) | 118/120 in acceptable set = | unexpected unknown **99 → 7 / 1340 (7.4 → 0.5 %, target ≤ 5 %)**; critical 2 = (E-1 SRT-176, known); Q-07 5.7 % =; pair FP 5/1043 =; noise 0/16 =; equivalence 8 → 7 / 12; affected with path 235/235 → 234/234; RC-01 expectations 20/21 → 21/21 |

Verdict transitions (all 2,026 pairs, `impact --json` of both binaries): holdout3 SRT 82 ×
unknown (V3 widened) → not affected (truth not affected; F-1); HST 10 × unknown → not affected
(truth not affected; HST-054…057, item 1; HST-053 SF-01/02 stay unknown: `K` is the signed
`"Cfg".v_mode`); HST-057 SF-01 affected → not affected (class `equivalent_on_path`, in its acceptable
set); PK (ci 1, open 5, holdout 2) unknown → not affected
(element PK-X03, label `not_affected:widening_induced`). No other verdict changed; no pair left
its acceptable set; no new *not affected* where the truth is affected.

`just refeq target/refeq/logicproof-5b97f82` exits 1, as expected for a version bump (every
output carries `analysis_version` or hashes bound to it). Re-run as in ADR-0057 with maskings
(`lp-analysis/6` → `/7`, `2026.12.4` → `2026.12.5`, hex strings of 12 or more characters;
`record` left out, its bytes are covered by the lp-pack/lp-report goldens): 9,879
comparisons, **1,477 differences, all in machines with a variable-index array write or in
HST-053…057**: PK (ci 100, open 590, holdout 158), holdout3 SRT 609, holdout3 HST 20 (the
four commands of HST-053…057, plus `diff-json` and `ir` of the new lowering). holdout2, CNT,
PR and RC: no difference. Kinds of difference: the verdicts above; trace `via` lists that no
longer name an element only reached through the join (ci PK-MO01-G01: `"ToSafetyB".laneFree[*]`
and `"spare_pk"` leave the inputs of `F_Guard`, which reads `laneFree[2]`; `spare_pk` is
written only to `laneFree[0]`); node numbers in traces (the `Pre`/`Post` nodes of `arr[*]`
that only the dropped keep uses needed are gone); slice node sets; RC-01 findings on F-1
paths (SRT base `SF-02 "Hmi".mode` is no longer reported, the evaluator's deviation).


## Lead decisions (2026-12-18)

1. **Accepted**, including `lp-analysis/7`, catalogue 2026.12.5 and the F-1 change (G-23).
   The vendor facts were re-read from the pages by the lead's fetch on 2026-12-18: the MUX
   SCL parameter list (`K`, `IN0`, `IN1`, `INn`, `INELSE`, function value; at most 32 inputs),
   the negative-`K` sentence verbatim, the SQR parameters, and the `EN`/`ENO` rows on the LAD
   page. The SCL MUX page has no `EN`/`ENO` rows; the LAD page names the else input `ELSE`
   and the result `OUT`. The two pages are not interchangeable.
2. **Change: `MUX` without `INELSE` stays an unresolved call.** The SCL page says: "If the
   input at the K parameter is located outside the available inputs and the INELSE input is
   not used, the function value is invalid." It does not say what the target then holds. A
   pure value kills the target's old value, so a change to an earlier write of the target
   could be missed. The lowering now refuses the pure form without a named `INELSE`
   (`lower.pure-call-unresolved` says why). Tests, the `catalogue_ids` golden (fixture now
   passes `INELSE`), INSTRUCTION_SEMANTICS §5, L-09 notes and the user guide are updated. No
   eval pair uses `MUX` without `INELSE` with a provable selector (holdout3's `MUX` has a
   signed `K` and was already unresolved).
3. **Lead adversarial tests for F-1** (`crates/lp-impact/tests/variable_index_lead.rs`,
   written without reading the agent's route tests): a precise kill followed by an unprovable
   write, the reverse order, a changed index computation, an unprovable read of a precise
   write, 2-D arrays with one and two unprovable indices, an array-of-struct member, a loop
   with an unknown bound, an element passed to an FC parameter, an `IN_OUT` callee writing
   with an unprovable index, an FB static array with two instances, and one precision case.
   All 12 pass: no "not affected" where some index value lets the change reach the output.
4. **Performance (S-03, 2,000 POUs, `impact --json --no-cache --rules --revalidation`, twice
   each):** pre-merge 77.5 / 76.4 s CPU, 2,201 MiB; merged 75.7 / 79.9 s, 2,170 MiB. Verdicts
   identical (49 unknown, 1 affected). **The JSON grows 18.9 → 24.7 MB**: the
   `incompleteness.contributors` list now has one entry per expanded element (`"ARR".a[0]`,
   `a[1]`, …) of the same unprovable write instead of one `a[*]` entry (counts unchanged).
   Follow-up: collapse those entries per op in the report; not a soundness issue.
5. **Not done, as proposed:** `DEMUX`, F-2, F-3, MUX using the index-range facts for an `Int`
   selector.
