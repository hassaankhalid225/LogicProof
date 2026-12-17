# lp-eval: independent M5 evaluation results

Decision-support evaluation of `logicproof diff` / `logicproof impact`. This report gives
evidence about the analysis on a SYNTHETIC corpus; it does not certify the tool or any machine.

| Item | Value |
|---|---|
| Date | 2026-12-16 |
| Analysis under test | `origin/claude/admiring-allen-rf1fdz` at `1f9550d` (after the M5 part B merge). Re-run of the same corpus against the earlier `193660e` gave byte-identical outputs (same output fingerprints, below). |
| Evaluation code | `crates/lp-eval` (this crate), commit `feat(lp-eval): independent M5 evaluation corpus, mutation generator and harness` |
| Generator seed | `0x4c502d4d3521`; at most 3 variants per (element, operator); hold-out = `fnv(seed, "holdout:" + id) % 5 == 0` |
| Corpus | 3 SYNTHETIC projects, 6 safety functions, 122 labelled elements; 882 mutations (706 open, 176 hold-out) |
| CLI calls | every (v1, v2) pair run twice: 1,418 runs (open), 358 runs (hold-out), plus 2 sanity runs per project |
| Open-set fingerprints | set `3a1792f2…5a002dc446`, output `94fb675f…68593bbd6cf92abbfc4778cea256a612` |
| Hold-out fingerprints | set `260f86a7…ae419428f3`, output `d57bd861…5f6f919ce012abdb5db1e1b2be4e` |

Reproduce (from the workspace root; no network):

```
cargo test -p lp-eval --test eval                        # CI subset + generator checks
cargo test -p lp-eval --test eval full_open -- --ignored # open set   -> target/lp-eval/open.md
cargo test -p lp-eval --test eval holdout -- --ignored   # hold-out   -> target/lp-eval/holdout.md
```

Each run writes the full report (every miss, false positive and deviation with its rationale)
to `target/lp-eval/<set>.md` and the mutation index to `target/lp-eval/<set>/mutations.tsv`.
`LP_EVAL_BIN=<path>` runs a prebuilt binary instead of building `lp-cli`.

## 1. Method

**Independence.** The corpus, the element labels and every expected verdict were written from
PLC semantics, `ANALYSIS_SPEC` §a/§c/§g.3/§l, `ADR-0024`, `REGISTER_FORMAT.md` and
`EVALUATION_PLAN.md`, without reading the source code or design notes of `lp-diff`,
`lp-impact`, `lp-slice` or `lp-graph`. The harness only reads `logicproof impact --json`.
No analysis code was changed. Where the tool disagrees, this report records a finding.

**Corpus** (`src/corpus/`, rendered files committed under `corpus/<project>/`, golden-tested):

| Project | Machine | Formats | Safety functions (outputs) | Elements |
|---|---|---|---|---|
| RC | robot cell: light curtain with muting, E-stop cat 0/1, guard door F-FC | SimaticML F_LAD FB, F_FBD FC, LAD OBs/FCs; SCL sources; SCL instance DBs | SF-01 robot STO (`sto_robot`); SF-02 conveyor STO after TOF delay (`sto_conv`) | 47 |
| PK | packaging station: two-hand control (own logic: NO/NC per hand, 500 ms window, re-arm), infeed conveyor STO | SIMATIC SD `.s7dcl` (F-FBs with SCL networks, provisional LAD/FBD networks, SD DBs with an array), `.s7res` | SF-01 stamp valve (`stamp_valve`); SF-02 infeed STO (`infeed_sto`) | 40 |
| PR | hydraulic press: guard locking, standstill delay with preset from a standard DB, F-DB latches | SimaticML F_FBD FB, global F-DB, standard DBs with start values/retain, LAD OBs; SCL sources | SF-01 stroke valve (`valve_down`); SF-02 unlock solenoid (`unlock_sol`) | 35 |

Every project has: standard-to-safety feeders written in another task, a cyclic interrupt OB,
an F-runtime group declared in the hints, look-alike names, dead writes, forward-only reads of
safety outputs and one uncalled block (decoy, EVALUATION_PLAN SYN-11). PK adds provisional SD
graphical networks (IR-39) and a variable-index array write (§d.4). Each element carries a
label per SF (`in`, `out`, `widen_ok` as `win`/`wout`) and a one-line rationale
(`corpus/<project>/ground-truth.json`).

**Expected verdicts** (per SF, from the labels of the mutated element):

| Element label / operator kind | Expected | Accepted | Class |
|---|---|---|---|
| `in`, behaviour change | affected | affected, unknown | safety_relevant |
| `widen_ok` and truly on path (`win`) | unknown | unknown, affected | widening_induced |
| `widen_ok`, no true path (`wout`) | not affected | not affected, unknown | widening_induced |
| `out`, behaviour change | not affected | not affected | neutral_off_path |
| `in`, MO-17 rename | not affected | any | equivalent_on_path |
| `in`, MO-18 refactoring | affected | any | equivalent_on_path (flag rate reported) |
| MO-15/16 noise | zero changes, not affected | — | neutral_noise |

Hand-written mutations (MO-09, MO-10, MO-11 order, MO-12, MO-13, MO-17, MO-19, MO-20 and
graphical-network edits) state their expected labels directly with a rationale.

**Metrics.** Recall Q-06 = safety_relevant pairs answered `affected` or `unknown` / all
safety_relevant pairs (Wilson 95 % interval). Q-07 = neutral mutations with any `affected`.
Pair-level FP = `affected` where `not affected` is expected. Unknown rates follow Q-08.
Determinism: both runs of a pair must give the same exit code and identical stdout bytes (so
identical `impact_hash`, `old/new_project_sem`, `register_hash`). Base sanity: base against
an identical copy must give exit 0, zero changes and `not affected` for every SF.

**Hold-out hygiene.** The hold-out set was run once, after the corpus was frozen (commit
above), and was not used to change labels or code. Two labels were revised after the
first open run, before any hold-out run, both from the spec and not from tool internals:
- `PK-X03` SF-02 `out` → `wout`: `laneFree[0]` and `laneFree[2]` share an array that X02
  writes with a variable index; §d.4 makes that write W(variable-index), so `unknown` is a
  spec-conformant answer.
- `PK-G02` SF-01 `out` → `wout`: `guardOk` is an operand of the provisional SD FBD network G04,
  whose writes may include its operand `estopOk` (IR-39), and `estopOk` enables the two-hand
  FB.

## 2. Results

### 2.1 Headline

| Metric | Open (706 mutations) | Hold-out (176 mutations) | Target (EVALUATION_PLAN §9, M5) |
|---|---|---|---|
| Impact recall Q-06 (affected or unknown) | **100.0 %** (403 / 403; Wilson 95 % [99.1 %, 100.0 %]) | **100.0 %** (102 / 102; Wilson 95 % [96.4 %, 100.0 %]) | ≥ 95 % on ≥ 400 pairs; hold-out within 3 points |
| Strict recall (affected only) | 100.0 % | 100.0 % | reported |
| Misses | 0 | 0 | — |
| Q-07 neutral mutations with any `affected` | 26.1 % (62 / 238) | 25.0 % (15 / 60) | ≤ 20 % (target; causes documented) |
| Pair-level FP | 7.0 % (64 / 918) | 6.6 % (15 / 226) | reported |
| Noise Q-07n / Q-09 (MO-15/16) | 0 / 88 | 0 / 18 | 0 (hard) |
| Unknown rate, all pairs | 5.9 % (84 / 1,412) | 6.0 % (21 / 352) | reported |
| Unexpected unknown (truth known, not widening-induced) | 3.8 % (53 / 1,379) | 3.8 % (13 / 344) | ≤ 5 % on programs without widened constructs |
| Widening-induced pairs answered `unknown` | 31 / 33 | 8 / 8 | reported |
| Equivalence flag rate (MO-17/18 pairs answered `affected`) | 32.8 % (19 / 58) | 31.2 % (5 / 16) | reported |
| Determinism (2 runs per pair, identical bytes) | 706 / 706 | 176 / 176 | all |
| CLI errors | 0 | 0 | 0 |
| Base sanity (RC, PK, PR) | ok | ok | — |
| `affected` verdicts with an explanation path | 486 / 486 | 122 / 122 | Q-10 (partly measured, §4) |

All 53 open and 12 of 13 hold-out unexpected unknowns are in PK (finding F-3); the remaining
hold-out one is finding F-6. RC and PR, which have no widened constructs, have 0 unexpected
unknowns in the open set. 61 of the 62 Q-07 open mutations (and all 15 hold-out ones) are edits
inside the two uncalled blocks (finding F-2); without them Q-07 is 1 / 177 (0.6 %).

### 2.2 Per operator (open set)

Recall per operator is meaningful only from 10 safety-relevant pairs (EVALUATION_PLAN §2.5);
MO-04, -05, -06, -07, -09, -10, -12, -13, -14 and -19 stay below that in this corpus.

| Operator | Mutations | On-path pairs | Hits | Recall | Off-path pairs | FP | Noise (fail) | Equiv. pairs (affected) | Widened pairs (unknown) |
|---|---|---|---|---|---|---|---|---|---|
| MO-01 negate | 128 | 94 | 94 | 100 % | 150 | 15 | — | — | 12 (12) |
| MO-02 swap operand | 105 | 85 | 85 | 100 % | 122 | 12 | — | — | 3 (3) |
| MO-03 drop/insert term | 119 | 98 | 98 | 100 % | 133 | 14 | — | — | 7 (7) |
| MO-04 comparison | 5 | 2 | 2 | 100 % | 8 | 0 | — | — | — |
| MO-05 constant | 5 | 2 | 2 | 100 % | 8 | 1 | — | — | — |
| MO-06 timer preset/kind | 3 | 2 | 2 | 100 % | 4 | 1 | — | — | — |
| MO-07 set/reset swap | 9 | 9 | 9 | 100 % | 9 | 2 | — | — | — |
| MO-08 bypass OR | 63 | 46 | 46 | 100 % | 77 | 8 | — | — | 3 (3) |
| MO-09 rewire I/O address | 7 | 7 | 7 | 100 % | 7 | 0 | — | — | — |
| MO-10 call target | 3 | 3 | 3 | 100 % | 3 | 2 | — | — | — |
| MO-11 order / latch | 54 | 38 | 38 | 100 % | 67 | 4 | — | — | 3 (3) |
| MO-12 task move | 4 | 2 | 2 | 100 % | 6 | 0 | — | — | — |
| MO-13 new writer, other task | 4 | 3 | 3 | 100 % | 5 | 0 | — | — | — |
| MO-14 muting | 7 | 6 | 6 | 100 % | 8 | 0 | — | — | — |
| MO-15 comments/texts | 39 | — | — | — | — | — | 39 (0) | — | — |
| MO-16 layout/UId/ws | 49 | — | — | — | — | — | 49 (0) | — | — |
| MO-17 rename | 10 | — | — | — | 14 | 0 | — | 6 (0) | — |
| MO-18 equivalent refactoring | 73 | — | — | — | 90 | 4 | — | 52 (19) | 4 (2) |
| MO-19 start value/retain | 11 | 6 | 6 | 100 % | 16 | 0 | — | — | — |
| MO-20 dead code | 8 | — | — | — | 15 | 1 | — | — | 1 (1) |
| MO-21 | not implemented (§5) | | | | | | | | |

Hold-out per operator: MO-01 30/30, MO-02 21/21, MO-03 18/18, MO-06 2/2, MO-08 9/9,
MO-11 11/11, MO-12 3/3, MO-13 4/4, MO-14 3/3, MO-19 1/1; noise 0/18 failures.

Per project (open): RC 133/133, PK 96/96, PR 174/174 safety-relevant pairs found; FP pairs
RC 2, PK 58, PR 4. Hold-out: RC 26/26, PK 26/26, PR 50/50; FP pairs RC 0, PK 13, PR 2.

Included scenario types: restart-only (MO-19 on `ToSafety.muteEnable`, `ToSafety.resetReq`,
`ToSafetyB.jamFree`, `F_TwoHand.rearmed`, `F_PressData.faultLatch`: all flagged, with
`restart-only` where expected), timing (MO-06/MO-14 presets: flagged; qualifier see F-5),
cross-task (MO-12, MO-13: all flagged with an `X` hop), standard-to-safety feeders (RC
Conveyor, PK Station/Fast, PR PressCtl/PosMon: all flagged), never-written parameter start
value used as a timer preset (`ToSafetyP.lockDelay`: flagged `affected`, no qualifier, as
expected because it is effective in every scan, not only after a restart).

### 2.3 Misses

None in the open set and none in the hold-out set.

## 3. Findings (expected vs actual)

None of these changes a safety-relevant verdict to `not affected`; all are on the
conservative side (false positives or extra `unknown`). They are listed for the analysis
owners; no analysis code was changed here.

**F-1. A changed call inside an F-runtime group flags every SF of the group (FP).**
`RC-MO10-N07-target` (F_Cell N07 calls `F_DoorAlt` instead of `F_Door`, same interface) and
`PK-MO10-F02-type` (instance `th` of F_Main becomes `F_TwoHandV2`). Expected: SF-02 not
affected in both (RC SF-02 depends only on `estopOk` → TOF → `sto_conv`; PK SF-02 does not
read anything F_TwoHand writes). Actual: SF-02 `affected` (V2) via change
`F-runtime group dev:cpu0/rtg:RTG1 [attribute]` (RC path `Op F_Cell n11/op1`; PK path
`Ao FSafe n1/op0 ["infeed_sto"] --D--> Post`). Repro: `corpus/RC/base` vs the same with the
`F_Door` call in `safety/F_Cell.xml` network 7 renamed to `F_DoorAlt`.

**F-2. Uncalled blocks are analysed as if they ran (61 open + 15 hold-out FP pairs).**
Edits inside `F_TwoHandV2` (PK, F-FB with no instance) and `PosMonAlt` (PR, standard FC never
called) flag SF-01 / SF-02 `affected` (V2), e.g. `PK-MO01-V01-neg2`, path
`Op F_TwoHandV2 n1/op0 --D--> … --D--> Op F_TwoHandV2 n8/op0` (writes `"stamp_valve"`), and
`PR-MO01-R01-negrhs`, path `Op PosMonAlt n1/op0 --X--> Op F_Press n6/op0 --D--> Op F_Press n7/op0`.
Expected: not affected (code that is never called never executes; EVALUATION_PLAN SYN-11 lists
the uncalled block as a decoy). `logicproof ir <folder>` shows the mechanism from outside:
every F-block without an F-caller becomes its own context `rtg:<block>`, and uncalled
standard blocks run in `task:$unscheduled`. IR_SPEC §4.4 allows candidate roots only when the
group's main block is unknown; here the hints name it. Decoys in RC (`F_DoorAlt`,
`LampsAlt`) write only their own outputs/lamps, so RC shows no such FP.
Also, `PK-MO10-F02-type` lists `F-runtime group …rtg:F_TwoHandV2 [removed]` and
`…rtg:F_TwoHand [added]` as changes.

**F-3. A DB member read in a provisional SD graphical network makes the whole DB one location
at the call boundary (52 open + 12 hold-out unexpected `unknown`).**
PK `Station` reads `"HmiB".lampTest` in the SD FBD network S06. Every write to any other
`HmiB` member then reaches every reader of any `HmiB` member in `Station`, e.g. for
`PK-MO06-T04-pt` (two-hand window preset) SF-02:
`… --D--> Post ["HmiB".statusWord] --NS--> Pre ["HmiB".statusWord] --D--> Ai Main n1/op0 ["HmiB"] --P--> Fi Station ["HmiB"] --D--> Op Station n1/op0 --D--> Op Station n2/op0 --X W(sd-graphical-provisional) W(unclassified-widening)--> Op F_Guard n3/op0`.
Expected: SF-02 not affected (`statusWord`/`cycles` are not operands of any opaque network;
the coarse hops carry no W marker). Black-box check: replacing `"HmiB".lampTest` in S06 by
a plain tag turns the verdict into `not affected` (V5). Affects every F_TwoHand mutation
(via `strokes` → `HmiB.cycles`), `PK-MO12-X04-task`, `PK-MO19-B-cycles-start`,
`PK-MO19-B-rearmed-start`, `PK-MO02-F02-param` (hold-out).

**F-4. A killed write inside the F-program is not killed (1 FP).**
`RC-MO20-N15-kill`: a new last network of F_Cell writes `lcPass := spare_in AND spare_in2`;
N06 must-defines `lcPass` at the start of the next scan before N08–N10 read it (A-08), and no
other unit reads `F_Cell_DB.lcPass`. Expected SF-01 not affected; actual `affected` with path
`Op F_Cell n14/op0 --X--> Op F_Cell n10/op0`: a cross-task edge between two ops of the same
F-block in the same F-runtime group, so the kill is ignored. Same with `--no-kills` and with
`FOB_RTG1` removed from the hint tasks. `logicproof ir corpus/RC/base` lists F_Cell in two
contexts (`rtg:F_Cell` and `task:FOB_RTG1`), which would explain the self-X edge.

**F-5. A timer preset change also reports a spurious `wiring` change and loses `timing`.**
Changing only `T#4s` → `T#5s` in `corpus/RC/base/safety/F_Cell.xml` (F_LAD TON, network 4)
gives two changes: `op 0 (stateful) [timer-preset] (timing)` and `op 1 (assign) [wiring]`
with `value: result.Q -> result.Q` (identical on both sides). The impact verdict then has no
`timing` qualifier (`RC-MO14-N04-pt`; hold-out `RC-MO06-N11-pt` on the TOF, same pattern).
The SCL timer call in PK (`PK-MO06-T04-pt`) gets `timing` correctly.

**F-6. A SimaticML OB whose only network was moved away is treated as "body not exported".**
Hold-out `PR-MO12-Y01-task` moves the only network of `Cyc_Pos` to `Main`. The tool reports
`Incomplete project: … Cyc_Pos (body): opaque-body:body-not-exported` and SF-01 `unknown`
(V3 content-not-visible). Expected: SF-01 not affected (PosMon feeds only SF-02). Whether
TIA Portal exports an OB without networks in this shape is UNVERIFIED (our renderer writes an
`ObjectList` without compile units); treating it as opaque is conservative.

**Observations (no finding).**
- MO-18: commutative operand swaps are never reported as changes (45/45, spec §f.2);
  double negation `NOT (NOT x)` is always reported (28/28) and then flagged like a behaviour
  change, which gives the 32.8 % equivalence flag rate.
- MO-17: consistent renames give 0 semantic changes and 1–2 informational entries (9/10). The
  rename of `pe_jam`, which is an operand of a provisional SD FBD network, is reported as a
  change and gives SF-02 `unknown` (accepted: equivalent_on_path).
- MO-15/16 (comments, titles, second culture, `.s7res` texts, UId/ID renumbering, wire order,
  indentation, blank lines, trailing whitespace): 0 changes, 0 failures in 106 noise mutants.
- Explanation paths are sometimes given on the old version (e.g. `RC-MO11-N05-order`); for
  order changes the shortest path does not always show the `NS` hop (informational only).

## 4. Coverage, limits and threats to validity

- **Size.** Open set has 403 safety-relevant pairs (≥ 400 needed for a valid M5 gate), but
  several operators have fewer than 10 pairs (§2.2), so per-operator recall for them is weak
  evidence.
- **Coverage gaps (EVALUATION_PLAN §2.5)** over open + hold-out: no off-path MO-10 in PK and
  PR; no off-path timer (MO-06) or set/reset (MO-07) construct exists in RC and PR; MO-20 is
  off-path by definition. The per-set gap lists are in the reports.
- **Q-10** is only partly measured: every `affected` verdict has a non-empty path, but hops are
  not yet checked against the element labels.
- **Not measured here:** slice metrics Q-03/Q-04, feeder recall Q-05, Q-12 performance (the
  full open run of 1,418 CLI calls takes about 45 s on this machine), Q-14.
- **Single author.** Labels and expectations were written by one person-equivalent (this
  agent) without the second review the plan asks for (FS advisor ≥ 20 % of manifests).
- **Synthetic shapes.** All files were hand-written to the shapes of the self-authored fixtures
  of `lp-simaticml`, `lp-sd`, `lp-intake` and `lp-safety`; none was imported into or exported
  from TIA Portal, so the plan's `tia_edit_reexport` share (≥ 20 %) is 0 %.

## 5. MO-21 (know-how protection) not implemented

Changes inside a know-how-protected block are not visible in exports, so a (v1, v2) pair
cannot carry the seeded change in a form the tool could read; the SimaticML/SD shape of a
protected block in a real export is not verified in this repository's research, and writing
one would mean inventing a vendor format. The expected behaviour (V4 `unknown`,
`content not visible`) needs real exports or vendor documentation; it is left to the
`known_limit` / Q-14 track of EVALUATION_PLAN.

## 6. Vendor-behaviour assumptions in the corpus (UNVERIFIED)

The programs are meant to be plausible PLC code; these assumptions were not checked against
vendor documentation or a TIA Portal installation:

1. SimaticML shapes (FlgNet v5 parts and wires, `Interface` v5 members with `Remanence` and
   `StartValue`, `GlobalDB` with `ProgrammingLanguage` `F_DB`, PLC tag tables, `Engineering
   version`) follow the repository's self-authored fixtures, not real exports.
2. F_LAD/F_FBD F-blocks use plain `TON`/`TOF` boxes with `TemplateValue time_type`
   (Siemens safety programs normally use F-timers; whether TON/TOF are allowed there is
   UNVERIFIED).
3. SIMATIC SD: F-blocks (`S7_Safety := "TRUE"`) containing SCL networks, SD LAD/FBD rung
   syntax, unquoted `DATA_BLOCK` names with `Array[0..3] of Bool`, and `.s7res`
   `MultiLingualTexts` follow the `lp-sd` fixtures.
4. Standard code writing a standard DB that the F-program reads (feeders) is modelled as
   allowed; standard code writing an F-DB was deliberately not used.
5. An F-runtime group is declared only through the model hints (group RTG1, main block,
   calling OB); its export representation is not modelled.
6. Global DB start values apply after a restart; `Retain` members keep their value; a member
   that no code writes keeps its start value in every scan (used for `ToSafetyP.lockDelay`).
7. An OB without networks is exported as a block without compile units (F-6).

## 7. Later re-run: `lp-analysis/5` (2026-12-17, ADR-0054)

Open and hold-out re-run with the commands above after the analysis-coverage change
(catalogue 2026.12.4, index range facts). Numbers before (`lp-analysis/4`) and after are equal:
open recall 403 / 403, Q-07 0 / 238, unexpected unknown 0 / 1,379; hold-out recall 102 / 102,
Q-07 0 / 60, unexpected unknown 0 / 344. Only the output fingerprints changed (every output
carries the analysis version): open `5a767cea82d9dbefcec00631463b75d6048a25c8c317e893d282c32bceda8641`,
hold-out `8e8bce3db7a732a3d19d73cb72391bef766ebc56a29f0041136cf70fe8a96b48`. The tables in §2
above are the original M5 run and stay as recorded; see ADR-0054 for the before/after table.
