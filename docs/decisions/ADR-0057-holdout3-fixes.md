# ADR-0057: holdout3 fixes — sized system types, unplaceable changes, unknown callers, RC-01 hop text

- **Status:** Accepted (lead, 2026-12-18; proposed by the wave-4 analysis-soundness agent)
- **Date:** 2026-12-17
- **Deciders:** lead; proposed by the analysis-soundness agent
- **Related:** `crates/lp-eval/RESULTS_HOLDOUT3.md` (C-1, C-2, F-1…F-4, O-1, O-2, CNT-100);
  ADR-0054 (catalogue 2026.12.4, `lp-analysis/5`); ANALYSIS_SPEC §f.7, §g.3, AN-08;
  IR_SPEC §4.8; lp-lower L-19, L-20; lp-diff DF-26, DF-27; lp-impact IM-27; lp-model LM-22;
  lp-rules RULES.md RC-01

## Context

The third independent hold-out (`holdout3`, frozen) and the evaluator's probes found two
wrong *not affected* answers outside the frozen set (C-1, C-2), one false-positive pattern
with a misleading task class (F-4), a hop text that contradicts the RC-01 evidence (O-1), and
precision limits (F-1, F-2, F-3, O-2). The frozen labels and corpus are not edited here.

## Decision

1. **C-1: a declared system instance type keeps its name** (lp-lower L-20). One catalogue
   entry covers a family of sized types (`siemens.ctu` for `CTU_SINT` … `CTU_ULINT`,
   `siemens.ctd`, `siemens.ctud`, `siemens.iec-counter` for `IEC_SCOUNTER` …,
   `siemens.tof.iec-instance`, the `TP` and `TONR` families, `siemens.iec-timer` for
   `IEC_TIMER`/`IEC_LTIMER`), so `CTU_INT` → `CTU_SINT` gave equal `unit.sem` and **0 changes**.
   `SysInstance.catalogue_id` is now `<entry id>:<TYPE NAME>` (name in upper case, e.g.
   `siemens.ctu:CTU_INT`), the pattern pure functions already use (`siemens.convert:INT_TO_REAL`).
   `lp_ir::sys_entry_id` gives the entry back; every consumer that needs the entry (instance
   tree, call targets, `"Db".CTU(…)` methods, safety cone, SD resolution) uses it. Graph ops keep
   the bare entry id. The diff reports the type change as an `interface` edit and seeds every op
   that reads or writes the instance, so a reader such as `"q" := #c.CV > 150` is *affected*
   (V2). Every family member pair is covered by a test. Letter case alone is not a change.
2. **C-2: data-unit changes seed their storage** (lp-diff DF-27). A unit-level change of a
   global or instance DB (`lp.db.based_on` `IEC_COUNTER` → `IEC_SCOUNTER`, optimised access,
   safety class, body) seeded the DB *unit*, which has no code node, so the seed was dropped
   (`unmapped_seeds`) and the answer was *not affected*. Now: a DB → every access of the whole
   block (`Access(db, [])`); a UDT → every declaration typed with it; a tag table → nothing
   (its tags are compared one by one); other units → the unit seed as before. The precise
   answer for C-2 is *affected* (V2).
3. **C-2 rule: a change that cannot be placed is never *not affected*** (lp-impact IM-27,
   ANALYSIS_SPEC §g.3). A semantic record with a unit, entry or op seed that maps to no node,
   in a version where the unit is not listed as not called, makes every confirmed function that
   V1…V3 and `device` do not decide **unknown**, rule `unmapped`, reason "a change could not be
   placed in the analysis graph (listed under "unmapped seeds"), so its effect on the function
   is not known". Location seeds without a node are not gaps (no analysed code depends on the
   location). With item 2 no eval pair reaches this rule; it is a safety net, tested with a
   hand-built seed.
4. **CNT-100 (`CTU_INT` → `CTU_DINT`, PV 12, only `Q` used): *affected* (V2).** The change is
   now visible (`interface` edit), and its seed reaches SF-01 through the instance's ops. The
   behaviour is equal for PV 12, but proving that needs a value-range argument over the counter
   (`CV` never exceeds a value that both widths hold), which the analysis does not make; the
   frozen label accepts affected, unknown and not affected. The reviewer now sees the changed
   declaration and its path instead of "no change".
5. **F-4: possible execution through unknown code** (lp-model LM-22, lp-diff DF-26). A context
   that may call unknown code reaches every unit, so an unresolved `SQR` in a standard FB made
   the F-block "run in `Main`": the F-block was seeded as a whole (every SF *affected*, one-hop
   path) and `Main` was labelled "Safety (inferred)". Now `Context.known_reach` holds what known
   calls reach. Task class: safety only when known reach contains safety code; otherwise a task
   that may call unknown code has class **unknown** (`may-call-unknown-code`). Execution labels
   of contexts outside `known_reach` carry " (only through unknown code)"; when only such
   labels differ, the record is informational (no seeds). Soundness: the unknown call is its
   own record and its op reads and writes `Top`, so every path through it is widened (V3);
   when a unit with an unknown call newly runs somewhere through known calls, its definite
   labels change and it is seeded as before. The HST pairs become *unknown* (`V3
   incomplete-project` or `V3 widened`), not *not affected*: the unresolved instruction may
   write anything until it is catalogued.
6. **O-1: RC-01 hop text** (lp-rules). When the location is declared in the hints
   `external_access` and the export does not say, the first hop reads `Ext [l] (writable: hints
   external_access)` instead of `(writability unknown)`. Evidence and status are unchanged.
7. **Not changed, documented:**
   - **F-1** (one unprovable index write joins every element through `[*]`): a local fix is
     unsound. The `[*]` location joins elements through several routes (an entry definition of
     `Pre[*]` for element reads; `Post[*]` collecting other elements' definitions, then an NS edge
     to `Pre arr[k]`; `Fi`/`Fo` through calls; startup exit edges that go only to `Pre` of the
     defined location). Cutting one route leaves the others or drops real flows. Answers stay
     *unknown* (safe). Follow-up: a may-write model per element for `[*]` writes, with its own
     proof and evaluation.
   - **F-2** (interval hull, `BY 2`, `i * 2`): safe direction (may-definitions); a stride domain
     needs sound rules for every interval operation. Documented in L-19 and the user guide.
   - **F-3** (disjoint `CASE` labels): the structural control-dependence rule stays. An edited
     label list can overlap a later one, and what the compiler does with overlapping labels is
     UNVERIFIED.
   - **O-2**: the user guide now says `ELSIF` uses only its own condition.
8. **`ANALYSIS_VERSION` = `lp-analysis/6`.** Items 1, 2, 3 and 5 change lowered types,
   `unit.sem`, diff records and verdicts for the same input files. Stored `/5` results are
   re-derived, never compared.

## Upgrade note (pattern of ADR-0054 decision 4)

An analysis made before `lp-analysis/6` that is still waiting for its approval cannot be
approved after the upgrade: the approval re-runs the analysis, the record hash binds the
analysis version, and the server answers `409 inputs.changed` ("create a new change
analysis"). Approved records stay valid and verifiable (verification checks the record's own
bindings and signature, not the running version).

## Consequences

- Before/after repro (scratch projects of the evaluator's C-1 and C-2 shape, SYNTHETIC):
  C-1 `CTU_INT` → `CTU_SINT`: before 0 changes, SF-01 *not affected* (V5); after 1 change
  (`interface`), SF-01 *affected* (V2), path `Op Cnt n1/op1`. C-2 `IEC_COUNTER` →
  `IEC_SCOUNTER`: before `unmapped_seeds: [new version: unit Wip, old version: unit Wip]`, SF-01
  *not affected*; after seed `Access db Wip`, SF-01 *affected* (V2), path `Op Main n1/op1`, no
  unmapped seeds.
- Tests: `crates/lp-impact/tests/holdout3_findings.rs` (9: C-1 including every sized family,
  case-only spelling, CNT-100, C-2 precise and unused DB, the `unmapped` rule, F-4 and its
  counter-check that a known call of safety code still seeds the unit);
  `rc01_a_declared_writer_hop_does_not_say_writability_unknown` in `crates/lp-rules/tests/rules.rs`.
  The F-4 test fails with the DF-26 change disabled.
- Changed existing test: `holdout2_findings.rs` `f5_moving_the_feeder_program_still_affects`.
  Its fixture put two rungs in one rung text, which does not parse, and the answer was
  *affected* only through the F-4 pattern. The new fixture uses a real second rung and expects
  *affected* with 0 unresolved calls; the old fixture is kept as a check that expects
  *unknown* (`V3 incomplete-project`).
  `lp-simaticml/tests/golden.rs` `scl_and_lad_timers_share_the_catalogue_id` now expects
  `siemens.ton:TON_TIME` and `sys_entry_id == "siemens.ton"`.
- Goldens and pins updated (each checked):
  - lp-lower `.lower` (5), lp-sd `.golden` (4), lp-simaticml `.lower` (5), lp-intake
    `plant.dump`: only the `sys[…]` type spelling (e.g. `siemens.ton:TON_TIME`) and the
    resulting `unit.sem`/`project.sem` hashes; ops unchanged.
  - lp-diff and lp-impact determinism pins: recomputed; the old pins are reproduced by
    replacing `/6` with `/5` (lp-diff) and from `/5` plus the recomputed `diff_hash` (lp-impact).
  - lp-impact `press-trace.json`, `press-trace-v2.json`, `PRESS_TRACE_HASH`: only
    `analysis_version` and `impact_hash`.
  - lp-report goldens (`report*.json/html/sarif`, `views.de.json`): only the analysis version
    and the record/file hashes bound to it.
  - lp-pack `GOLDEN_PACK_ID`, `GOLDEN_OWN_SHA256`: records bind tool versions.

## Evaluation before / after

Run 2026-12-17/18, release build. "Before" is the reference binary built from `5387b9d`
(`lp-analysis/5`, `just refeq-ref 5387b9d`); "after" is this change. All lp-eval tests pass with
both. Labels were not edited.

| Set | Metric | Before (`/5`) | After (`/6`) |
|---|---|---|---|
| open (706) | Recall Q-06 / strict | 100 % (403/403) / 100 % | same |
| | Q-07 / noise | 0/238 / 0/88 | same |
| | Unknown, all / unexpected | 10/1412 / 0/1379 | same |
| holdout (176) | Recall / Q-07 / unexpected unknown | 102/102 / 0/60 / 0/344 | same |
| holdout2 (652) | Recall Q-06 / strict | 547/547 / 98.9 % (541) | same |
| | Q-07 / noise | 0/144 / 1/59 (E-1) | same |
| | Unknown, all / unexpected | 78/1899 / 65/1885 (3.4 %) | same |
| ci (111) | Recall / Q-07 / noise | 51/51 / 0/56 / 0/6 | same |
| holdout3 (381) | Recall Q-06 | 100 % (226/226) | 100 % (226/226) |
| | Strict recall | 98.2 % (222/226) | 98.2 % (222/226) |
| | Critical (raw; E-1 SRT-176) | 2 | 2 |
| | **Q-07** | 8.6 % (6/70) | **5.7 % (4/70)** |
| | **Pair-level FP** | 1.6 % (17/1043) | **0.5 % (5/1043)** |
| | Noise | 0/16 | 0/16 |
| | Unknown, all pairs | 14.0 % (205/1460) | 14.9 % (217/1460) |
| | **Unexpected unknown** | 6.5 % (87/1340) | **7.4 % (99/1340)** |
| | Equivalence pairs answered affected | 7/12 | 8/12 |
| | Affected verdicts with a path | 246/246 | 235/235 |

Every report line of open, holdout, holdout2 and ci except the output fingerprint is
byte-identical, and `holdout2/pairs.tsv` is identical. In `holdout3/pairs.tsv` exactly 13 rows
changed:
- CNT-100 SF-01: *not affected* → *affected* (V2); decision 4 (equivalence pairs 7 → 8).
- HST-053 SF-01/02, HST-054 SF-01/03, HST-055 SF-01/02/03, HST-056 SF-01/02/03, HST-057
  SF-02/03 (12 pairs, all truth *not affected*): *affected* (V2) → *unknown* (`V3
  incomplete-project`, two `V3 widened`); decision 5. These 12 move from pair-level FP to
  unexpected unknown, which explains the rise from 87 to 99. They stay unknown because `MUX`,
  `SQR` and a standard function with `ENO => …` are unresolved instructions that may write any
  location (`Top`); they become *not affected* only when the instructions are catalogued from a
  vendor page (follow-up). The target ≤ 5 % was already missed before (F-1, 82 pairs).

## Reference-binary comparison (`just refeq`)

`just refeq-ref 5387b9d` and `tools/refeq/refeq.py` over all 2,026 pairs (10,893
comparisons): exit 1 with 10,282 differences, as expected for a version bump (every output
carries `analysis_version` or hashes bound to it). To explain each difference, the same command
list (without `record`, whose signed bytes bind the version; record bytes are covered by the
lp-pack/lp-report goldens) was re-run with three maskings: `lp-analysis/5` → `/6`, hex strings
of 12 or more characters, and `siemens.x:NAME` → `siemens.x`. 9,879 comparisons, **280
differences remain, all explained**:
- 250 × `impact --mode is --rules`, every pair of holdout3 SRT (186) and HST (64): the RC-01
  hop text `(writability unknown)` → `(writable: hints external_access)` (decision 6). Checked
  line by line: no other line differs, except in HST-053…057 (below).
- holdout3 CNT-100 (4 commands): the new `interface` change and the verdict change (decision 4;
  exit 0 → 1 for `impact --json` and `--mode ci`).
- holdout3 HST-053…057 (4 commands each, plus `ir`/`ir --dump` for HST-057, the sampled one):
  task class `Safety (inferred)` → `unknown (may-call-unknown-code)`, the " (only through
  unknown code)" label, the informational record without seeds, and the verdicts above
  (decision 5).
- holdout2 DUO-115, MIX-103 (old F-FB called again with a new instance DB, 4 commands each):
  the instance DB is seeded as `Access` of the block instead of a unit seed; MIX-103 no longer
  lists `unmapped_seeds: ["new version: unit F_MixOld_DB"]` (decision 2). Verdicts unchanged.
- holdout2 PAL-119 `--mode ci` text: two change lines in another order; the lines are sorted
  by change id, which is a hash, and the set of lines is identical (checked sorted).
No difference in open, holdout or ci beyond the masked ones.

## Alternatives considered

- *One catalogue entry per sized type:* doubles entries without vendor facts per width (the
  CV width per instance name is UNVERIFIED); the name in the type id is enough for the diff.
- *Member types per width:* not filled in, because the vendor page does not tie the `CV` data
  type to the instance name in words (accessed 2026-12-17).
- *C-2 as `unknown` only (no data-unit seeds):* sound, but needlessly imprecise; the access
  seeds give the precise *affected* and *not affected* for an unused DB (tested).
- *F-4 as "not affected" for SFs off the unresolved call:* unsound while the instruction may
  write anything; catalogue the instruction instead.

## UNVERIFIED

- The `CV`/`PV` width per instance type name (vendor CTU page lists "Integers"; accessed
  2026-12-17).
- That TIA Portal accepts `#c.CV > 150` with a `SINT` `CV` (from the evaluator's C-1).
- That a PLC tag table carries no semantic unit attribute of its own (DF-27 seeds nothing for
  a table-level change; its tags are compared one by one).
- Compiler behaviour for overlapping `CASE` labels (F-3).

## Lead decisions (2026-12-18)

1. **Accepted**, including `lp-analysis/6` and the upgrade note. C-1 and C-2 were wrong
   "not affected" answers; they are fixed with the general rule that a semantic seed which
   cannot be placed gives **unknown** (`unmapped`, IM-27), not only with the two special cases.
2. **Lead adversarial check** (`crates/lp-impact/tests/holdout3_lead.rs`, written without the
   agent's fixtures): the changed declaration reaches the safety output only indirectly —
   counter value through a global memory tag into another block, a counter DB read in a
   called FC, a timer family switch (`TON_TIME` → `TOF_TIME`), a global DB switched between
   two UDTs whose member of the same name has another type. All four: affected (V2) with a
   visible change.
3. **The ≤ 5 % unexpected-unknown target stays missed on holdout3 (7.4 %)** and is reported as
   such: the increase is the sound answer for unresolved `MUX`/`SQR`/`ENO` calls (F-4), and
   most of the rest is F-1. Not hidden, not a pilot blocker (unknown is the safe direction);
   next steps, in order: catalogue `MUX`/`SQR` from vendor pages (with sources), then F-1
   with a soundness argument covering every route through `[*]`.
4. **F-2, F-3, O-2:** documented, not changed (precision only; the current answers err on the
   safe side).
