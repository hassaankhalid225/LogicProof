# lp-eval — `holdout2` results (second independent hold-out)

**Date:** 2026-12-16. **Evaluator:** an independent agent session that did not read the
source or design notes of lp-diff, lp-impact, lp-slice, lp-graph, lp-lower, lp-model, lp-l5x
or lp-pipeline, nor `RESULTS.md` or the first corpus's manifests and mutations. The analyser
was used only through `logicproof impact --json` (and `diff --json`, `ir`, `safety check`
for input checks and repros). Expected verdicts come from PLC semantics, labelled per element
with a rationale, before the run.

**Wording:** LogicProof flags and suggests; these numbers are evidence about the analyser on
SYNTHETIC inputs, not a certification of anything.

## What was run

| Item | Value |
|---|---|
| Corpus frozen in | commit `b216038` (*test(eval): freeze holdout2 corpus*), on top of `44c337f` |
| Run | once, at `b216038`, `logicproof 0.1.0` built from that tree (debug) |
| After rebase | rebased onto `a47940e` (commits `d46f220`, `6dfcc08`); the upstream commits touched lp-analyzer, lp-cli (bundle commands), lp-evidence, lp-spool, services/api, deploy, docs; **no analysis crate changed**, so the set was not run again |
| Generator seed | `0x4c50483220261216`, at most 2 automatic variants per (element, operator) |
| Mutations | 652 (PAL 158, MIX 129, GLX 168, DUO 140, PRT 57); 1 899 (mutation, SF) pairs |
| CLI runs | 1 314 (every pair twice, plus base vs identical copy per machine) |
| Generation fingerprint | `4fc469ba021682196d6cfc565d8e3436e34837095def68def9185be866eb765e` |
| Output fingerprint | `f64e8986f98c823be7d9913034736b756f73ae2a355645242bec2afe2ca5cf4a` |
| Raw output of this run | `crates/lp-eval/results-holdout2/report.md` (generated report) and `pairs.tsv` (one row per mutation × SF) |
| Reproduce | `cargo test -p lp-eval --test holdout2 holdout2 -- --ignored --exact --nocapture` (report: `target/lp-eval/holdout2.md`, per-pair TSV: `target/lp-eval/holdout2/pairs.tsv`) |

The frozen corpus is `crates/lp-eval/corpus-holdout2/<machine>/` (base artefacts, register,
hints, `ground-truth.json` with every element label and rationale and every mutation with its
expected verdicts and the SHA-256 of each changed artefact). `holdout2_corpus_is_committed`
fails if the generator and the frozen corpus drift apart.

## Machines (all SYNTHETIC, invented names)

| Id | Vendor / formats | Safety functions | What it exercises |
|---|---|---|---|
| PAL | Siemens: SIMATIC SD F-FBs (SCL + FBD networks), SCL FB/FC/OBs, SimaticML F-DB, tag table | conveyor STO with light-curtain muting; layer-hoist STO with layer-limit hold; discharge STO | muting multi-instance, killed temp definition, standard feeders, startup OB, uncalled F-FB and FC |
| MIX | Siemens: SimaticML LAD / F_LAD / F_FBD, SCL FC | agitator STO; dosing valve with level limit; lid lock | set/reset latch, TON acknowledge, F-FC call with standard input word, feeder from a cyclic-interrupt task |
| GLX | Rockwell L5X (GuardLogix-style) | STO A/B with stop-category-1 delay; conveyor enable; SLS select | safety task, safety AOI with two instances, standard AOI, safety aliases on module points, standard→safety feeders from a periodic and a continuous task, ST routine, uncalled routines, unscheduled program |
| DUO | Siemens mixed: SD F-FB, SimaticML F_LAD FB, SCL, F-DB | press valve (two-hand); robot STO with off-delay; robot SLS | two F-runtime groups exchanging data via an F-DB, standard data crossing Cyc100 → Main → F |
| PRT | Rockwell L5X | feeder-drive STO (door + standard run feeder); E-stop STO (safety data only) | source-protected AOI and routine (`EncodedData`, shape of the lp-l5x fixture only) |

Operators: MO-01…MO-08 automatic (seeded) on labelled elements; MO-06…MO-21 and noise
(MO-15/16) hand-written per machine. Truth rules: `EVALUATION_PLAN` §5.2 R1–R10; widened
labels (`widen_ok`) only where the spec widens a construct the evaluator knew about in advance
(protected content in PRT).

## Headline numbers (as frozen)

| Metric | Value (Wilson 95 %) | Target | Result |
|---|---|---|---|
| Recall Q-06 (affected or unknown) | **99.8 %** 546/547 [99.0, 100.0] | ≥ 95 % | pass |
| Strict recall (affected only) | 95.4 % 522/547 [93.3, 96.9] | reported | — |
| FP Q-07 (neutral non-noise mutations with any `affected`) | **9.7 %** 14/144 [5.9, 15.7] | ≤ 20 % | pass overall; **Rockwell 26.9 %** 14/52 [16.8, 40.3] fails, Siemens 0/92 |
| Pair-level FP (off-path pairs answered affected) | 1.4 % 16/1114 [0.9, 2.3] | reported | — |
| Noise failures (MO-15/16: any change or verdict ≠ not affected) | **8/59** | 0 | fail (7 PRT, 1 evaluator error, see E-1) |
| Unknown rate, all pairs | 7.2 % 136/1899 | reported | — |
| Unexpected unknown | **6.5 %** 122/1885 [5.4, 7.7] | ≤ 5 % | fail; 121 of 122 from two causes (below) |
| Determinism (each pair twice, identical bytes) | 0 of 652 differ | 0 | pass |
| CLI errors | 0 | 0 | pass |
| Affected verdicts with an explanation path | 547/547 | 100 % | pass |
| Expected `restart-only` qualifier present | 4/5 | informational | F-7 |
| Expected hop kind on the path (NS / X) | 9/20 | informational | 4 expectations were evaluator errors (E-2); NS see F-9 |
| Equivalence-keeping mutations answered affected (MO-17/18 on-path pairs) | 8/54 | reported | renames: 0 affected; 35 of 45 MO-17/18 mutations gave zero changes (renames 22 of 24) |
| Base vs identical copy | PAL, MIX, GLX, DUO: all not affected; **PRT: both SFs unknown** | not affected | F-1 |

Unexpected unknowns by cause: 65 PRT (46 `V3 content-not-visible` with source-protected
widening, 19 `V4`; F-1, F-2), 56 PAL through SD graphical networks (widening
`sd-graphical-provisional`, documented in `logicproof ir --help`: "SD LAD/FBD networks are
provisional"), 1 PAL-119 (F-6). Without PRT and the SD-graphical pairs: 1/1764 (0.1 %).

### Per vendor and machine

| Scope | Mutations | SR pairs | Q-06 | Strict | Q-07 | Noise fail | Unexpected U |
|---|---|---|---|---|---|---|---|
| Rockwell | 225 | 162 | 99.4 % | 99.4 % | 26.9 % (14/52) | 8/23 | 10.8 % (65/604) |
| Siemens | 427 | 385 | 100.0 % | 93.8 % | 0.0 % (0/92) | 0/36 | 4.4 % (57/1281) |
| PAL | 158 | 123 | 100.0 % | 80.5 % | 0/38 | 0/13 | 12.0 % (57/474) |
| MIX | 129 | 105 | 100.0 % | 100.0 % | 0/32 | 0/13 | 0.0 % |
| GLX | 168 | 127 | 99.2 % | 99.2 % | 14/52 | 1/16 | 0.0 % |
| DUO | 140 | 157 | 100.0 % | 100.0 % | 0/22 | 0/10 | 0.0 % |
| PRT | 57 | 35 | 100.0 % | 100.0 % | n/a | 7/7 | 65.0 % (65/100) |

### Per operator

| Op | Mutations | SR pairs | Q-06 | Strict | Q-07 (FP/neutral) | Noise fail | Unexpected U |
|---|---|---|---|---|---|---|---|
| MO-01 | 140 | 142 | 100.0 % | 96.5 % | 4/37 | — | 6.2 % |
| MO-02 | 107 | 115 | 100.0 % | 93.9 % | 3/22 | — | 8.1 % |
| MO-03 | 100 | 118 | 100.0 % | 95.8 % | 2/15 | — | 7.6 % |
| MO-04 | 11 | 5 | 100.0 % | 100.0 % | 0/6 | — | 0.0 % |
| MO-05 | 18 | 8 | 100.0 % | 62.5 % | 2/12 | — | 5.6 % |
| MO-06 | 12 | 16 | **93.8 %** | 93.8 % | 0/1 | — | 2.8 % |
| MO-07 | 23 | 21 | 100.0 % | 100.0 % | 0/6 | — | 4.6 % |
| MO-08 | 27 | 30 | 100.0 % | 96.7 % | 0/4 | — | 6.4 % |
| MO-09 | 19 | 20 | 100.0 % | 90.0 % | 0/4 | — | 7.0 % |
| MO-10 | 13 | 18 | 100.0 % | 100.0 % | 0/1 | — | 2.7 % |
| MO-11 | 13 | 13 | 100.0 % | 92.3 % | 0/2 | — | 7.7 % |
| MO-12 | 12 | 15 | 100.0 % | 100.0 % | 1/3 | — | 0.0 % |
| MO-13 | 12 | 14 | 100.0 % | 100.0 % | 1/1 | — | 2.9 % |
| MO-14 | 4 | 3 | 100.0 % | 100.0 % | 0/1 | — | 0.0 % |
| MO-15 | 29 | 0 | n/a | n/a | n/a | 3/29 | 7.1 % |
| MO-16 | 30 | 0 | n/a | n/a | n/a | 5/30 | 9.3 % |
| MO-17 | 24 | 0 | n/a | n/a | 0/6 | — | 8.7 % |
| MO-18 | 21 | 0 | n/a | n/a | 0/1 | — | 6.5 % |
| MO-19 | 13 | 9 | 100.0 % | 100.0 % | 0/4 | — | 0.0 % |
| MO-20 | 19 | 0 | n/a | n/a | 1/18 | — | 1.8 % |
| MO-21 | 5 | 0 | n/a | n/a | n/a | — | 4/4 (2 known-limit pairs excluded) |

## Misses (1)

- **GLX-100 / SF-01** (MO-06): `Sto_Delay` TIMER tag data `[0,500,0]` → `[0,2000,0]`; the STO-B
  rung is `TON(Sto_Delay,?,?)`, so the preset comes from the tag data. Reported zero changes,
  SF-01 not affected. See F-3.

## False positives (16 pairs; 14 of them neutral mutations, all GLX)

| Pairs | Cause | Finding |
|---|---|---|
| GLX-055…060 (6, SF-01) | edits in safety routine `DiagOld`, which no JSR calls | F-4 |
| GLX-073 (SF-03), GLX-089/090, GLX-148 (SF-03) | edits in / deletion of standard routines `SpeedCalcOld`, `Unused` without JSR | F-4 |
| GLX-091/092, GLX-130 (SF-03) | edits in program `OldProg`, scheduled in no task | F-4 |
| GLX-124 (SF-03) | `CellProg` moved into `FastTask`: the unchanged feeder program already in that task is reported changed | F-5 |
| PAL-119 / SF-02 | `TON_TIME` → `TOF_TIME` in `F_Mute`: path starts in the unchanged, uncalled `F_MainOld` | F-6 |
| DUO-119 / SF-01 | two independent statements swapped: the unchanged `press_valve` assignment is reported changed | F-8 |

## Findings (suspected bugs and spec gaps), with minimal reproductions

Repros are small SYNTHETIC folders built with the same CLI (`impact --json --register R
[--hints H] old new`); the register outputs are given per case. Only the essential lines are
shown.

**F-1 — Equal `SignatureID` does not establish unchanged protected content (V4).** PRT base vs
an identical copy: SF-01 and SF-02 `unknown` (V4 content-not-visible: "unchanged status is not
established: vendorvalve, secret"), exit 1; every comment/layout mutation of PRT (7) likewise.
ANALYSIS_SPEC V4 says unchanged status is established by equal L5X `SignatureID`. Repro: one
safety program `XIC(In_A)OTE(SafeOut:SO.Pt00Data);`, one standard program with
`JSR(Secret,0);` and `<EncodedData EncodedType="Routine" Name="Secret" Type="RLL"
SignatureID="16#0000_0001" EncryptionConfig="3">U0VDUkVU</EncodedData>`; old = new byte for
byte → SF (output `"SafeOut:SO".Pt00Data`) `unknown V4`, diff 0 changes. Effect: no L5X project
with protected content can ever get `not affected`.

**F-2 — A safety-task function depends on standard-task protected code.** Same repro: the SF
reads only the safety alias `In_A`, yet depends on `Secret` (a standard routine). PRT SF-02
(E-stop STO, reads only the safety aliases `EStop_A/B`) is `unknown` on 50 of 57 mutations (39
V3 through the protected units, 11 V4), including changes to the other function's safety rungs.
Standard code cannot write safety-class tags in a GuardLogix controller (UNVERIFIED, ADR-0028);
the opaque-body widening ignores the tag class.

**F-3 — TIMER tag preset in L5K tag data is not seen.** Safety program rungs
`XIC(In_A)TON(T1,?,?);` and `XIC(T1.DN)OTE(SafeOut:SO.Pt00Data);`, tag `T1` TIMER with
`<Data Format="L5K"><![CDATA[[0,500,0]]]></Data>` → `[0,2000,0]`: diff 0 changes, SF not
affected. A DINT tag data change (GLX-104 `Speed_Lim`) is detected, so structured L5K data
(TIMER `[ctrl,PRE,ACC]`, layout UNVERIFIED) seems not to be compared. Safety relevance: the
stop-category-1 delay of an STO channel.

**F-4 — L5X code that never executes is analysed as executing, with verdict `affected` (V2,
"path not widened").** (a) A safety program with MainRoutine `Main` and a second routine `Old`
that no JSR calls: `XIC(X)OTE(SafeOut:SO.Pt01Data);` → `XIO(X)…` gives SF(Pt01Data)
`affected V2`, path `Op Old n1/op0`, `not_called` empty. (b) A program `Old` scheduled in no
task writing a standard feeder read by the safety rung: `affected V2`, path with `--X-->`.
Siemens decoys (uncalled F-FBs and FCs in PAL, MIX, DUO) were all `not affected`, so A-08a
works with hints; for L5X the routine/JSR/ScheduledProgram structure is in the export, but the
code goes to the `$unscheduled` pseudo-task (`ir` diagnostic `model.unscheduled`). If the
inclusion is meant as conservative, the verdict should at least be `unknown` (widened), not
`affected` on an unwidened path. All 14 Rockwell neutral-mutation FPs except GLX-124 come from
this.

**F-5 — Adding a program to a task marks the task's unchanged programs as changed.** Programs
`FP` (`XIC(Btn)OTE(Feed);`, in periodic task `FT`) and `LP` (lamp, in continuous task `MT`);
move `LP` to `FT`: diff 6 changes, SF (safety rung reads `Feed`) `affected`, path
`Op Main n1/op0 --X--> Op Main n1/op0` through the unchanged `FP`. Arguable (timing of a task
changes when it gets more work), but then a `timing` qualifier rather than a plain V2 would be
expected.

**F-6 — `TOF_TIME` is unknown in SD; the resulting widening is reported as `affected` through
uncalled code.** SD F-FB `F_Main` with `t : TON_TIME; #t(IN := "a", PT := T#1S); "q1" := #t.Q;`
and an uncalled F-FB `F_Old` with `"q2" := "b";`, hints with a runtime group for `F_Main`.
`TON_TIME` → `TOF_TIME`: `ir` reports `lower.unresolved-callee 'unresolved-type:TOF_TIME'` and
`model.rtg-calls-unknown`; impact gives SF(q2) **`affected` V2** with path `Op F_Old n1/op0`
(unchanged, uncalled code). Without `F_Old`, SF(q2) is not affected. Expected: `TOF_TIME`
resolved like `TON_TIME` (IEC off-delay instance type in S7-1200/1500, UNVERIFIED for SD), and
a path that exists only through an unknown callee rated V3, not V2.

**F-7 — No `restart-only` qualifier for a change in a startup OB.** OB `Startup` (hint `kind
startup`, `restart_only true`) `"D".en := FALSE;` → `TRUE;`, OB `Main` `"q1" := "a" AND
"D".en; "D".en := "a";`: SF(q1) affected, path `Op Startup … --R--> Pre ["D".en] … --D--> Op
Main`, qualifiers `[]`. The same path from a changed start value (`en : Bool := TRUE;`) gets
`restart-only`. ANALYSIS_SPEC A-04: startup tasks write through restart edges only. (PAL-145.)

**F-8 — A moved but unchanged statement is reported as a change.** SCL FB body `"q1" := "a"
AND "b"; "q2" := NOT "q1" AND "c";` swapped: SF(q2) affected (correct, it now reads last
scan's q1) and **SF(q1) affected** with path `Op F n1/op1`, although q1's computation is
unchanged. (DUO-119.)

**F-9 — Evidence paths of reorder mutations show no `next_scan` hop.** For MO-11 the plan asks
for a `next_scan` hop on the path. In 5 mutations (MIX-104, GLX-119, GLX-120, DUO-117, DUO-118)
the path is drawn in the old version, where the dependence is same-scan (`--D-->`); the
next-scan dependence exists only in the new version. In the F-8 repro the SF(q2) path is also
`--D-->` only.

**Observation O-1 — `restart-only` on never-written parameters.** Start-value changes of DB
members or L5X tags that no code writes (PAL-118 `F_Par.mute_max`, PAL-144, MIX-121,
GLX-104 `Speed_Lim`, GLX-105) are `affected` with `restart-only`. This follows A-04 (the only
edge is Init → Pre) but may read as "only after a restart" to a reviewer, while the value is
the one used in every scan after download. For L5X, tag `Data` is the downloaded current value
(UNVERIFIED); consider a `parameter` qualifier.

**Observation O-2 — SD graphical networks dominate PAL.** 56 PAL pairs are `unknown` because
the SD FBD networks (`ESTOP1` call, discharge AND box) are one provisional opaque op
(`W(sd-graphical-provisional)`); changes in SCL networks of the same F-FB reach the other two
SFs as `unknown`. PAL strict recall is 80.5 % for this reason. Documented in `ir --help`; listed
so the effect on a realistic SD project is visible.

## Evaluator errors found after the run (labels stay frozen)

- **E-1 GLX-167** ("order of two module declarations swapped", MO-16): the `Swap` edit swapped
  only the two `<Module Name=…>` opening lines, so the module names and catalog numbers moved
  to the other module's ports/connections (DI16 ↔ DO16 now at the other slot). That is a real
  hardware-configuration change; the tool's 2 changes and SF-03 `affected` are justified.
  Without it: noise failures 7/58 (all F-1).
- **E-2** hop expectations `X` for PAL-130, PAL-131 (new writer in `FOB_RTG1`, the F-runtime
  group's own OB: same task) and DUO-124 (writer and reader in the same F-runtime group: the
  `NS` hop shown is right) were wrong. Informational metric only.
- **E-3** PRT labels assume an AOI writes only its parameters (UNVERIFIED); where the tool says
  `unknown` for those pairs it is in the acceptable set anyway.

## Limits

- Single author, no second review of labels (manifests record this). Synthetic machines are
  small (5–30 blocks); real projects have more indirection.
- No real vendor export: all files follow the self-authored fixtures in this repository
  (`lp-l5x` Cell.L5X, `lp-sd`, `lp-simaticml`, `lp-safety` press project). TIA re-export noise
  and Studio 5000 export noise are not represented.
- The run used the debug build of `logicproof` at `b216038`; the rebase did not touch analysis
  crates and the set was not re-run.
- 2 MO-21 pairs are `known_limit` (protected blob changed with equal `SignatureID`) and are
  excluded from recall.
- Operator counts are uneven (MO-01…MO-03 are 53 % of mutations); small operators (MO-14,
  MO-13, MO-10) have wide intervals.

## UNVERIFIED vendor assumptions used in the corpus

- Rockwell (ADR-0028: manuals not available): L5K TIMER data layout `[ctrl,PRE,ACC]`; rung
  text `TON(t,?,?)` takes the preset from the tag; AOI call operand order = visible required
  parameters in declaration order; a safety routine may read a standard controller tag
  directly (real projects use safety tag mapping); standard code cannot write safety tags; a
  routine without JSR and a program in no task do not execute; an AOI accesses only its
  parameters and local tags; `SignatureID` changes whenever protected content changes; local
  chassis tags are `Local:<slot>:I|O`.
- Siemens: F-blocks read standard DB members and standard inputs directly (real projects need
  F-conformant access); two F-runtime groups exchange data through one F-DB directly (real
  projects use F-runtime group communication); SD SCL networks accept multi-instance and IEC
  timer calls; `TOF_TIME` exists for SD F-FBs; an SCL source OB and `VAR RETAIN` in a source DB
  are accepted; F_LAD/F_FBD accept the parts used.

## Later re-run: `lp-analysis/5` (2026-12-17, ADR-0054)

Re-run with the reproduce command above after the analysis-coverage change (catalogue
2026.12.4, index range facts). Labels and the frozen files in `results-holdout2/` were not
touched. Before (`lp-analysis/4`) and after are equal: recall 547 / 547, strict 541 / 547,
Q-07 0 / 144, noise failures 1 / 59 (E-1), unexpected unknown 65 / 1,885 (3.4 %);
`pairs.tsv` is identical row by row. Output fingerprint after:
`7c9739373c7334ee26120d08e78cb6179b01a817f91b50be4f58095486de8019` (changes because every output
carries the analysis version). The corpus uses no variable array index and none of the newly
documented instructions, so no unknown went away here; see ADR-0054.
