# lp-eval — `holdout3` results (third independent hold-out: analysis coverage, ADR-0054)

**Date:** 2026-12-17. **Evaluator:** an independent agent session that did not read the source
or design notes of lp-lower (in particular `src/st/range.rs`), lp-catalog, lp-diff, lp-impact,
lp-slice, lp-graph or lp-rules, nor the implementation sections of ADR-0054. Expected verdicts
come from PLC semantics, the vendor behaviour cited in `docs/architecture/INSTRUCTION_SEMANTICS.md`,
`ANALYSIS_SPEC` rules and the user guide `docs/user-guide/analysis-coverage.md`; they were
written per element, with a rationale, before the first run. The harness reads only
`logicproof impact --json` (with `--rules` for RC-01); `ir` and `diff` were used for input
checks and reproductions. One disclosure: after the run, a repository-wide `grep` for the word
`holdout2` (to find the checks that list evaluation sets) printed one-line source comments of
lp-lower, lp-graph, lp-diff, lp-impact and lp-catalog that cite holdout2 finding ids; no file
of those crates was opened, and the labels were frozen before.

**Wording:** LogicProof flags and suggests; these numbers are evidence about the analyser on
SYNTHETIC inputs, not a certification of anything.

## Summary

- **No wrong `not affected` inside the frozen set** after review: the 2 raw "critical" pairs
  are an evaluator error (E-1, a consistent rename where R5 applies). Recall Q-06 226 / 226,
  noise 0 / 16, determinism 0 of 381 differ, CLI errors 0.
- **Two wrong `not affected` outside the frozen set** (probes run after the frozen run, C-1 and
  C-2 below, each reproduced twice with identical bytes): the integer width of IEC counter
  instances and counter DBs (`CTU_INT` → `CTU_SINT`, `IEC_COUNTER` → `IEC_SCOUNTER`) is not
  compared; a reader of `CV` above the new type's range keeps `not affected`.
- **Precision:** index narrowing works per access (FOR, AND guards, CASE labels, `+ - *`,
  declared constants; GOTO, static, input, OR, ELSE, loop-carried and out-of-bounds indices all
  widened as documented), but one unprovable write of an array anywhere in a task merges all
  elements of that array (F-1): 82 of the 87 unexpected unknowns. Unexpected unknown 6.5 %
  (target ≤ 5 %, fail); without F-1 0.4 %.
- **False positives** (Q-07 6 / 70 = 8.6 %, pass): interval hull of `i * 2` and `BY 2` (F-2),
  disjoint `CASE` labels (F-3), and an unresolved instruction in standard code that marks every
  safety function `affected` through the F-block's execution context (F-4).
- Counters, timers (`CTU`/`CTD`/`CTUD`, `TONR`, `TP`/`TON`/`TOF`, `IEC_TIMER`/`IEC_COUNTER`
  DBs), `Sr`/`Rs` in SimaticML FBD and `ABS`/`SQRT`/`MIN`/`MAX`/`LIMIT`/`SEL` on and off the
  paths: machine CNT 0 FP, 0 unexpected unknown; HST only the F-4 pairs.

## What was run

| Item | Value |
|---|---|
| Base | `14645e5` (lead branch tip at the start) |
| Generator + labels | commit `a159451` (*test(eval): holdout3 generator …*) |
| Corpus frozen in | commit `88299ab` (*test(eval): freeze holdout3 corpus*), before any impact run |
| Run | once, at `88299ab`, `logicproof 0.1.0` debug build of that tree, `lp-analysis/5` |
| Generator seed | `0x4c50483320261217` |
| Mutations | 381 (SRT 186, CNT 131, HST 64); 1 460 (mutation, SF) pairs |
| CLI runs | 768 (every pair twice with `--rules`, plus base vs identical copy per machine) |
| Generation fingerprint | `9a8bcf2b16cc4eafc3f85a557d2ac75ca7d9639a5190106092bad96c8c7735ba` |
| Output fingerprint | `a71ff0f66e5c2b6a953eaed3f6d6433813ac2729e6b4dad62188bb0443fbb34e` |
| Raw output of this run | `crates/lp-eval/results-holdout3/report.md` and `pairs.tsv` (extra column `rc01`) |
| Reproduce | `cargo test -p lp-eval --test holdout3 holdout3 -- --ignored --exact --nocapture` (report `target/lp-eval/holdout3.md`, TSV `target/lp-eval/holdout3/pairs.tsv`); input check `holdout3_parse_check` |

The frozen corpus is `crates/lp-eval/corpus-holdout3/<machine>/` (base artefacts, register,
hints, `ground-truth.json` with element labels and rationales, every mutation with expected
verdicts, expected RC-01 findings and the SHA-256 of each changed artefact).
`holdout3_corpus_is_committed` fails if generator and frozen corpus drift apart.

The holdout2 framework (`src/h2/`) was generalised, not copied: per-set seed, optional RC-01
expectations, and an "extended" report mode (critical answers, true may-path pairs, RC-01,
per element group). holdout2 keeps byte-identical output (`holdout2_corpus_is_committed`
passes).

## Machines (all SYNTHETIC, Siemens, invented names)

| Id | Formats | Safety functions | What it exercises |
|---|---|---|---|
| SRT parcel sorter | SCL FCs/FBs/OBs, SD F-FB (SCL), source DBs, tag table; hints `/2` with `external_access` (hmi, opc-ua, communication), `complete: false` | SF-01 gate 5 (`clear[5]`), SF-02 gate 1 (`clear[1]`), SF-03 infeed (`jam[6..7]`, FOR read), SF-04 reject flap (`rej[#r]`, HMI index) | 29 writer blocks of `"Lane".clear[…]`, one per index pattern: FOR (incl. `BY -1`), AND guards, CASE labels, `i+5`, `i-1`, `i*2`, nested IF, declared constants, fixed; static index, in-out call between, GOTO, out of bounds, OR guard, loop-carried update, WHILE, after END_IF, ELSE, killed fact, input parameter, variable bound, ELSIF; RC-01 `partial` |
| CNT pallet stacker | SD F-FB with `CTU_INT`, `CTUD_INT`, `TON_TIME`, `TOF_TIME`, `TP_TIME`; SCL FB with `TONR_TIME`, `CTD_INT`, `TP_TIME`, `IEC_TIMER` and `IEC_COUNTER` DBs; SimaticML FBD FC with `Sr`/`Rs` (incl. a memory operand read by an SF); SimaticML F-DB | lift, turntable, gate unlock, robot zone | instances on and off the paths sharing inputs; reset/set dominance; RC-01 `not-checked` (hints `/1`) |
| HST hoist | SCL FB, SD F-FB; hints `/2` with every `Cfg` member (incl. channel `other` with source), `complete: true` | SLS, hoist enable, travel enable | `ABS`, `SQRT`, `MIN`, `MAX`, `LIMIT`, `SEL`, `TONR` on and off the paths; `MUX`, `SQR`, `ENO =>` introduced by mutations; RC-01 `checked` |

L5X was not used: the constructs under test (Siemens IEC instance types, `Sr`/`Rs`, SCL index
ranges) have no counterpart in the L5X subset LogicProof reads. LAD was not used: the FBD
`Sr`/`Rs` parts are the documented SimaticML subset; LAD versions of them would test the same
reader path.

Labels for array indices (`SRT`): a writer whose index provably covers the element an SF reads
is `in`; one whose index provably excludes it is `out` (expected `not affected`); where the
index is not provable **and the element can really be reached** the label is `win` (unknown
or affected, never not affected); where it cannot be reached but the user guide says the
access is widened, `wout` (unknown or not affected). `FOB_1` can preempt `Main` between any two
statements (A-01), so no write in `Main` kills another for the safety reader.

## Headline numbers (as frozen)

| Metric | Value (Wilson 95 %) | Target | Result |
|---|---|---|---|
| Recall Q-06 (affected or unknown) | **100.0 %** 226/226 [98.3, 100.0] | ≥ 95 % | pass |
| Critical: `not affected` where wrong | raw **2** (SRT-176 × 2) → **0** after review (E-1) | 0 | pass after review; see C-1, C-2 outside the set |
| True may-path pairs answered unknown/affected | 88/90 raw → 88/88 (the 2 are E-1) | all | pass after review |
| Strict recall (affected only) | 98.2 % 222/226 [95.5, 99.3] | reported | the 4 are `ELSIF` (E-3) |
| FP Q-07 (neutral non-noise mutations with any `affected`) | **8.6 %** 6/70 [4.0, 17.5] | ≤ 20 % | pass (F-2, F-4) |
| Pair-level FP (off-path pairs answered affected) | 1.6 % 17/1043 [1.0, 2.6] | reported | F-2 4, F-3 1, F-4 12 |
| Noise failures (MO-15/16) | **0/16** | 0 | pass |
| Unknown rate, all pairs | 14.0 % 205/1460 [12.4, 15.9] | reported | 118 are expected (`win`/`wout`) |
| Unexpected unknown | **6.5 %** 87/1340 [5.3, 7.9] | ≤ 5 % | **fail**: 82 F-1, 4 E-3, 1 E-2; without them 0/1340 |
| RC-01 status (base vs copy) | SRT `partial`, CNT `not-checked`, HST `checked` | as declared | pass |
| RC-01 expectations on mutants | 20/21 | all | the 1 is a widened F-1 path (below) |
| Equivalence mutations answered affected (MO-17/18 on-path pairs) | 7/12 | reported | renames: 0 affected, 5 of 5 MO-17 gave no semantic change |
| Determinism (each pair twice, identical bytes) | 0 of 381 differ | 0 | pass |
| CLI errors | 0 | 0 | pass |
| Affected verdicts with an explanation path | 246/246 | 100 % | pass (but see F-4: one-hop paths) |
| Base vs identical copy | all SFs not affected, 0 changes, 0 unresolved calls | not affected | pass |

### Per machine

| Machine | Mutations | SR pairs | Q-06 | Strict | Q-07 | Noise fail | Unexpected U |
|---|---|---|---|---|---|---|---|
| SRT | 186 | 87 | 100.0 % | 95.4 % | 13.8 % (4/29) | 0/6 | 13.9 % (87/624) |
| CNT | 131 | 98 | 100.0 % | 100.0 % | 0.0 % (0/28) | 0/5 | 0.0 % (0/524) |
| HST | 64 | 41 | 100.0 % | 100.0 % | 15.4 % (2/13) | 0/5 | 0.0 % (0/192) |

Per element group (`results-holdout3/report.md`): counters `CT` 16/16, timers `TM` 22/22,
`TONR` `TR` 5/5 (CNT) and 5/5 (HST), flip-flops `FF` 8/8, standard functions `FN` 22/22,
F-block logic `F` 30/30, 13/13, 17/17, provable index writers `XP` 59/59 (strict 93.2 %),
unprovable `XU` 101 of 103 widened pairs in the acceptable set (the 2 are E-1).

## Critical (wrong `not affected`), first

None in the frozen set after review. The two below were found by probes after the run
(outside the frozen corpus, so not in the metrics); both reproduced twice, identical bytes,
exit 0.

**C-1 — Counter instance type width is not compared (diff: 0 changes).** SCL FB with a
multi-instance counter (`Cnt_DB` instance DB, called from OB `Main`); register SF-01 output `"q"`.

```
FUNCTION_BLOCK "Cnt"            // old: c : CTU_INT;   new: c : CTU_SINT;
   VAR  c : CTU_INT;  END_VAR
BEGIN
	#c(CU := "a", R := "b", PV := 10);
	"q" := #c.CV > 150;
END_FUNCTION_BLOCK
```

`impact --json`: diff 0 changes, SF-01 **not affected** (V5), exit 0. `ir` gives the same type
`{"id":"siemens.ctu","k":"sys",…}` for both. With `CTU_SINT` the count value is a `SINT`
(−128…127, [VEN-CTU] instance types), so `CV > 150` can never be true; with `CTU_INT` it
becomes true after 151 rising edges of `a`: a behaviour change of the SF output. The frozen
mutation CNT-100 (`CTU_INT` → `CTU_DINT` in the SD F-FB, PV 12, only `Q` used) also gives 0
changes; there the behaviour is equal, so its `not affected` is right, but a reviewer sees no
change at all for a changed declaration. UNVERIFIED: that TIA Portal accepts `#c.CV > 150` with
a `SINT` `CV` (implicit widening in the comparison); the same holds for an assignment of `CV`
to an `Int` that another block compares.

**C-2 — Counter DB type change is seeded on the DB unit, then dropped (`unmapped_seeds`).**
Source DB `"Wip"` of type `IEC_COUNTER` → `IEC_SCOUNTER`; OB `Main`:
`"Wip".CTU(CU := "a", R := "b", PV := 10); "q" := "Wip".CV > 150;`. Diff: 1 semantic change
(`attribute`, `lp.db.based_on` `IEC_COUNTER` → `IEC_SCOUNTER`), seeds on unit `Wip`;
`impact`: `unmapped_seeds: ["new version: unit Wip", "old version: unit Wip"]`, SF-01 **not
affected** (V5), exit 0. Same behaviour change as C-1 ([VEN-CTU] lists both DB types). A
semantic change whose seed cannot be mapped should not end as `not affected`; `unknown` would
follow "Unknown never becomes not affected". (While building this repro: a DB named `"C"` next
to a tag named `c` made `"C".CTU` an unresolved callee; TIA Portal name rules for that case
are UNVERIFIED, so this is not reported as a finding.)

## Findings (non-critical), with minimal reproductions

All reproductions: tag table with Bool `a`, `b`, `c` (inputs), `q`, `q5` (outputs); source DB
`"D"` with `arr : Array[0..7] of Bool; sel : Int; byp : Bool;`; register SF-01 → `"q"`, SF-05
→ `"q5"`; OB `Main` ends with `"q" := "D".arr[1]; "q5" := "D".arr[5];`; the change is `"a"` →
`NOT "a"` in the first FC. Each was run twice; outputs identical.

**F-1 — One unprovable write merges every element of the array (precision; unknown).**
`W1`: `FOR #i := 4 TO 6 DO "D".arr[#i] := "a"; END_FOR;` (narrowed to 4..6, `lower.index-range`).
`W2`: `#k := "D".sel; "D".arr[#k] := "b";` (unprovable, widened as documented).
`Main`: `"W1"(); "W2"();` + readers. SF-05 affected (right); **SF-01 unknown V3** with path
`… Post ["D".arr[4]] --NS W(variable-index)--> Pre ["D".arr[*]] --D W(variable-index)--> Op Main`.
Without `W2`: SF-01 not affected. With `W2` before `W1`: SF-01 unknown through
`--D W(variable-index)--> Post ["D".arr[*]] --NS--> Pre ["D".arr[1]]`. Semantics: after
`arr[k] := b`, `arr[1]` is either `b` or its own old value; the old `arr[4]` never reaches
`arr[1]`. The `[*]` location joins elements transitively (`arr[4]` → `[*]` → `arr[1]`). In SRT
this causes 82 of 87 unexpected unknowns (45 through the `X_Kill` call later in the same scan,
36 through the next-scan edge, 1 through the `X_Stat` call), and the two RC-01 deviations: SRT base
`SF-02 "Hmi".mode` and SRT-186 `SF-01 "Hmi".bypass` are findings on such paths (both carry
`"widened": true`, so they are conservative and marked). Effect for users: any one HMI-indexed
write to an array removes the benefit of range facts for every other writer of that array.

**F-2 — Narrowed ranges are interval hulls; elements in the hull that the index never takes
are reported `affected` on an unwidened path (FP).** `FOR #i := 1 TO 3 DO #j := #i * 2;
"D".arr[#j] := "a"; END_FOR;` (writes 2, 4, 6): `lower.index-range` "narrowed to 5 element
accesses: `#j` in 2..6"; SF-05 (`arr[5]`) **affected V2**, path `Op E n1/op6 --D--> Fo E
["D".arr[5]] …`. Same for `FOR #i := 0 TO 5 BY 2` (writes 0, 2, 4): SF-01 (`arr[1]`) and
SF-05 affected. Safe direction, but the explanation path names a write of `arr[5]` that cannot
happen; the user guide says "the elements the index can really take". In the set: SRT-038,
-039, -040 (XP-EVEN, the precision probe), SRT-168 (call of `X_Even` deleted). Either keep the
hull and mark such paths widened (`unknown`), or keep the step (stride) of the range.

**F-3 — Disjoint `CASE` labels: changing one label list makes later branches control
dependent (FP).** `#m := "D".sel; CASE #m OF 2..3: "D".arr[#m] := "a"; 5: "D".arr[#m] := "b";
END_CASE;`, label `2..3` → `1..3`: SF-05 **affected V2**, path `Br C n1/op1 --C--> Br C n1/op5
--C--> Op C n1/op6 …`. `CASE` labels are disjoint, so whether the label-5 branch runs does not
depend on the first list. Arguable under the structural rule (an IF/ELSIF chain would be
control dependent); listed because the evaluator labelled it `out`. In the set: SRT-135 SF-01.

**F-4 — An unresolved instruction in standard code marks every safety function `affected`
through the F-block's execution context (FP; one-hop path).** Frozen pairs HST-053…057; the
smallest is HST-055, one line in the standard FB `HoistCalc` (called from `Main`, off every
path): `"Disp".sway_show := SQRT("sway_x" * "sway_x");` → `SQR("sway_x");`. Diff: the added
call `CALL SQR (unresolved)`, plus two derived changes: task `Main` class "Standard (inferred)"
→ **"Safety (inferred)"**, and unit `F_Hoist` execution "RTG1" → "RTG1, task of
dev:cpu0/unit:::Main". Impact: SF-01, SF-02, SF-03 **affected V2**, each with the one-hop path
`Op F_Hoist nN/op0` and `unchanged_affected: F_Hoist`. The same happens for `MUX` (HST-053),
`SQR` on the SF-02 path (HST-054) and `LIMIT(…, ENO => …)` (HST-056, -057). 12 off-path FP
pairs. The user guide says "the call is shown as an unresolved instruction and paths through it
are widened"; observed instead: the unresolved call is assumed to possibly call the F-block, so
the F-block "runs in `Main`" and is seeded as a whole. In a project without an F-block (`A`:
`… := SQRT(…)` → `SQR(…)`, unrelated FC `S` computes `"q"`), every SF is `unknown`
(`V3 incomplete-project`, path through `Top (writes)`), also off-path. Compare holdout2 F-6
(same pattern, `TOF_TIME`, since resolved). Expected: `unknown` only where a path really goes
through the unresolved call; a task class "Safety (inferred)" for `Main` reads as a false
statement in a review.

**O-1 — RC-01 hop text contradicts the evidence.** Every RC-01 finding for a tag declared in
`external_access` starts its path with `Ext ["D".byp] (writability unknown)` while the
evidence says `"writable": "hints external_access (stated by a person)"`. Seen in SRT, HST and
the r4 repro (`G`: `IF #k >= 0 AND #k <= 1 THEN "D".arr[#k] := "a" OR "D".byp;`).

**O-2 — `ELSIF` does not use the negation of earlier conditions.** `#k := "Hmi".lane; IF #k < 0
THEN … ELSIF #k <= 1 THEN "Lane".clear[#k] := …;` (k in 0..1) is widened (no
`lower.index-range`), SF-02 `unknown` (SRT-044 and 3 more, the 4 strict-recall misses). The user
guide lists `IF`/`ELSIF` conditions "joined with AND"; it does not say whether earlier branches
count. Safe; a sentence in the guide would set expectations.

Probes without a finding (twice each, all within the acceptable set): FOR variable changed in
the body (unknown), index reassigned after an AND guard inside the branch (`k := k + 4;
arr[k + 1]`: SF-05 affected, SF-01 not affected, right), value from two IF paths (unknown),
`CASE … ELSE m := 5` then guard 4..7 (right), `REPEAT` (unknown), `EXIT` in FOR (unknown).

## Evaluator errors found after the run (labels stay frozen)

- **E-1 SRT-176** (MO-17, static `idx` renamed to `lane_idx` in FB `X_Stat`, element
  `XU-STAT` labelled `win`): the generator applied R3 (widened → `unknown` expected) before R5
  (consistent rename → `not affected` accepted). The tool reports the member rename
  (`renames.members`), 1 non-semantic change, all SFs `not affected`: right under R5. These are
  the 2 raw "critical" pairs and the 2 missing true may-path pairs. Framework note: Rename and
  Noise should take precedence over `win` in `h2::Truth` for future sets.
- **E-2 SRT-150 / SF-02** (XU-GOTO5 `i := 5` → `6` on the fall-through path of `X_Goto`): SF-02
  was left at the default `out`; the block contains `GOTO`, so the guide says the index is
  widened: should be `wout`. 1 unexpected unknown.
- **E-3 `ELSIF`** (XP-ELSIF, 4 pairs): labelled `in` (provable 0..1) assuming the negation of
  the first `IF` is a fact; the guide does not promise that (O-2). Counted as unexpected
  unknown and as strict-recall misses.
- RC-01 expectation "SF-02 must not flag `"Hmi".mode`" (SRT base) and "SF-01 must not flag
  `"Hmi".bypass`" (SRT-186) did not allow widened findings; both findings are widened (F-1).

## Limits

- Single author, no second review of labels. Machines are small (source files: SRT 37, CNT 12, HST 9);
  SRT deliberately puts 29 writers of one array in one task, which makes F-1 dominate its
  numbers; a real project with one HMI-indexed write per array would see the same effect per
  array.
- No real vendor export: SCL sources, SD `.s7dcl` and SimaticML follow the self-authored
  fixtures of this repository. TIA re-export noise is not represented.
- Debug build at `88299ab`, run once. The probes (C-1, C-2, F-1…F-4 repros) ran on the same
  binary after the frozen run; they are not part of the metrics.
- Operator counts are uneven (MO-01…MO-03 are 65 % of mutations); MO-07 (4), MO-09 (3), MO-11
  (1), MO-13 (3) have wide intervals.
- All mutations are Siemens; Rockwell counters/timers are not covered by this set.

## UNVERIFIED vendor assumptions used in the corpus

- F-blocks (SD F-FBs) read standard DB members, arrays and HMI DB members directly; real
  projects need F-conformant access.
- SD F-FBs accept `CTU_INT`, `CTUD_INT`, `TP_TIME`, `TOF_TIME` multi-instances; an F-FB may
  compare an `Int` F-input with a standard DB value.
- SCL sources accept `CASE` range labels `2..3:`, `GOTO` with a jump label, `FOR … BY -1`,
  `VAR CONSTANT`, a source DB of system type `IEC_TIMER`/`IEC_COUNTER` written as
  `DATA_BLOCK "x" … IEC_TIMER BEGIN END_DATA_BLOCK`, `MIN`/`LIMIT`/`SEL` with named parameters
  as on the vendor pages, and `ENO => …` on a function call.
- The SimaticML `Rs` pin names `r`, `s1` (only `Sr` `s`/`r1` are observed in the catalogue).
- The runtime effect of an out-of-range array write (XU-OOB) is not known to the evaluator; it
  was labelled `win` (never not affected).
- After `END_FOR` the IEC loop variable is past the end value (used in one hand mutation).
- C-1: that `#c.CV > 150` compiles with a `SINT` `CV`.
