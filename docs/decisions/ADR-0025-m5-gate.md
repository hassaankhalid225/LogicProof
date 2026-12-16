# ADR-0025: M5 gate (semantic diff and impact)

- **Status:** Accepted, with open conditions (1–6 and 8 closed 2026-12-16, see addendum)
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** master prompt §8 (M5: "Diff two versions; list affected safety functions with
  explanation paths. Mutation testing: ≥95% recall on seeded safety-path changes; results
  deterministic"), PRD FR-032..FR-037, ANALYSIS_SPEC §f, §g, EVALUATION_PLAN, ADR-0024,
  `crates/lp-eval/RESULTS.md`, `crates/lp-diff/DESIGN_NOTES.md`, `crates/lp-impact/DESIGN_NOTES.md`

## Evidence

The evaluation was written by an agent that did not write or read the analysis code (lp-diff,
lp-impact, lp-slice, lp-graph); it used only the `logicproof impact --json` / `diff --json` CLI.
Corpus: three synthetic machines (robot cell, two-hand packaging station, press with guard
locking) in SimaticML LAD/FBD/F_LAD/F_FBD, SCL and SIMATIC SD; 122 labelled elements; 882 seeded
mutations (MO-01..MO-20; seed `0x4c502d4d3521`), 20 % hold-out.

| Criterion | Open set (706) | Hold-out (176) |
|---|---|---|
| Recall on safety-path changes (Q-06), target ≥ 95 % | **100 %** (403/403; Wilson 95 % [99.1, 100]) | **100 %** (102/102; [96.4, 100]) |
| Deterministic (each pair run twice, identical bytes) | 706/706 | 176/176 |
| Comment/layout-only changes (must be 0 changes, not affected) | 0/88 failures | 0/18 failures |
| Affected verdicts with an explanation path | 486/486 | 122/122 |
| FP Q-07 (off-path mutation flags any SF affected), target ≤ 20 % | 26.1 % (62/238) | 25.0 % (15/60) |
| Unexpected `unknown` | 3.8 % | 3.8 % |

Lead re-ran `full_open` and `holdout` after the merge: identical numbers (output fingerprints
`94fb675f…` and `d57bd861…`). Lead reproduced finding F-2 by hand (negating an operand in the
uncalled block `F_TwoHandV2` flags SF-01 affected via a path inside that block).
Gates: 497 tests (+7 ignored), fmt, clippy `-D warnings`, cargo-deny, `just determinism`.
Performance (M5 part B, lead re-run): 2,000 POUs / 159k ops / 50 SFs in 88.8 s, 4.5 GiB.

## Decision

**M5 passes on its acceptance criteria** (recall ≥ 95 % on seeded safety-path changes, and
determinism), on an independent but synthetic corpus. The false-positive rate is above the
20 % target; it is not an M5 acceptance criterion, but it is a PRD target, and its main cause
is a real defect, so it is the first open condition. No miss was found; every defect found is on
the conservative side (more flags or more `unknown`, never fewer).

## Open conditions (must be closed before the v0.5 pilot build)

1. **F-2 (main FP source):** blocks that no task calls are analysed as if they ran (own
   `rtg:`/`task:$unscheduled` context). Without it Q-07 is 0.6 % (1/177). Fix: unreachable
   units are not executed; a change in them is reported as "not called in this version" (and
   flagged separately if the change also adds or removes a call to them).
2. **F-1:** a call-target or instance-type change inside an F-runtime group flags every SF of
   the group through a group attribute node.
3. **F-3:** a DB member read in a provisional SD FBD network collapses the whole DB to one
   location at the call boundary (all unexpected `unknown`s).
4. **F-4:** a cross-task (`X`) edge between two ops of the same F-block in two contexts ignores
   the kill (A-08).
5. **F-5:** a timer preset change also reports a spurious `[wiring]` change and loses the
   `timing` qualifier.
6. **F-6:** an OB without networks is reported as "body not exported" (UNVERIFIED how TIA
   exports an empty OB) → `unknown`.
7. Single author for all labels, no second review; several operators have < 10 pairs; MO-21
   (know-how-protected change) not testable without inventing a vendor format; no file
   re-exported from TIA (ADR-0022/0023/0024 caveats carry forward).
8. A lowering change can alter `unit.sem` (M5 part B, `#FcName`): snapshots must record an
   analysis/lowering version so stored results are rebuilt after such changes.

## Decisions on open questions from the M5 work

- A runtime-group cycle/monitoring-time change carries the `timing` tag (DF-11): accepted.
- A device-level change alone gives `unknown` (device rule), never `affected` without a path:
  accepted until the device model exists.
- The V4 attestation record (who attests that a protected block did not change) is designed in
  M6 together with the evidence record; the CLI does not expose it before then.
- θ_unit = 4/5 and θ_net = 1/2 stay until a calibration on the corpus repo (D-07).
- The `ci_subset` evaluation test runs in normal CI and fails on any new miss or new false
  positive; fixes may only remove entries from its known lists, never add.

## Addendum (2026-12-16): open conditions 1–6 and 8 closed

Fix branch merged (decisions LM-17/18, G-18, DF-19..21, SD-05a, SM-15, IM-16..18, lp-ir D-21 in the
crates' DESIGN_NOTES.md). Lead re-ran after the merge: 512 tests (+7 ignored), all gates, public
samples; `full_open` and `holdout`:

| Metric | Open before → after | Hold-out before → after |
|---|---|---|
| Recall Q-06 | 100 % → 100 % (403/403) | 100 % → 100 % (102/102) |
| Q-07 | 26.1 % → **0.0 %** (0/238) | 25.0 % → **0.0 %** (0/60) |
| Unexpected `unknown` | 3.8 % → 0.1 % | 3.8 % → 0.0 % |
| Deterministic | 706/706 | 176/176 |

Lead re-checked the F-2 reproduction: now "not affected" for both SFs, with the change listed
under "Changed but not called in this version".

- **Condition 1 (F-2):** code is "not called" only when the task model is confirmed (every OB has
  a task hint and every hinted OB/group main block exists, LM-18); otherwise it stays analysed
  in `$unscheduled`. Any unresolved or indirect call keeps all code reachable.
- **Conditions 2–6:** fixed as described in the DESIGN_NOTES; the empty-OB export shape (SM-15)
  and "TIA inserts the group main block's call into the calling OB" (LM-17) remain `UNVERIFIED`.
- **Condition 8:** `lp_ir::ANALYSIS_VERSION = "lp-analysis/1"` is part of `ToolVersions`, of
  `hashes_comparable`, and of every slice/diff/impact output. Bump it whenever lowering or
  analysis changes hashes or results.

**Still open:** condition 7 (single author of labels, small operator counts, no TIA re-export).
New: the hold-out is no longer fully blind, because the fix agent read evaluator findings that
came from two hold-out cases. The next gate that uses `lp-eval` needs a fresh hold-out written by
a new evaluator, and the eval should add more cases for operators with fewer than 10 pairs.
