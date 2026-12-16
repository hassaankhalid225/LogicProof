# ADR-0024: M4 gate (safety-relevance slicing)

- **Status:** Accepted, with open conditions
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** master prompt §8 (M4: "On seeded corpus: recall ≥95% on known safety paths;
  false-positive rate documented and ≤20% target"), PRD FR-030 and §12.2 row 3 (feeder trace;
  acceptance against the Siemens §11.9 list on pilot projects), RISK_REDUCTION_PLAN S-03,
  ANALYSIS_SPEC §b–§e, `crates/lp-slice/SPIKE_S03.md`, `crates/lp-graph/DESIGN_NOTES.md`,
  `crates/lp-slice/DESIGN_NOTES.md`, `crates/lp-safety/DESIGN_NOTES.md`

## Evidence

| Criterion | Result |
|---|---|
| Safety-relevance sets from safety I/O and safety programs | `lp-safety` (boundary K1–K5, register, suggestions SG-01..05, criteria) + `lp-graph` (ScanDG, ANALYSIS_SPEC §b) + `lp-slice` (backward/forward slices to a fixpoint, modes `ci` / `ci+refine` / `is`, tiers precise ⊆ unmerged ⊆ unwidened ⊆ all, witness paths, feeder trace §e). CLI: `logicproof safety …`, `logicproof slice …` |
| Recall ≥ 95 % on known safety paths (seeded) | **100 %**: 505/505 SF–element pairs at 2,000 POUs; 122/122 in each small variant |
| FP rate documented, ≤ 20 % target | "affected" tier, default `ci+refine`: **0 %** of neutral elements (0/54,712 at scale). Plain `ci`: 71.4 % (context merging) — the reason `ci+refine` is the default. "unknown" tier: 24.8 % with variable-index writes; up to **100 %** when the project has calls to missing blocks (sound `Top` widening). Documented in SPIKE_S03 §4 |
| Performance (NFR-001, S-03) | 2,000 POUs / 65k ops / 50 SFs: 64 s, 1.9 GB. 159k ops: 204 s, 4.7 GB (inside 5 min and 8 GB; headroom 96 s, not the ≥ 120 s S-03 asked) |
| Standard-code feeder trace | implemented (§e); on the plant fixture it reports the standard writer of the parameter the F-program reads, with a witness path |
| Quality gates (lead re-run after merge) | 425 tests passed, 0 failed, 5 ignored (scale runs + public samples); fmt, clippy `-D warnings`, cargo-deny, `just determinism`; public-sample ignored test passes on a fresh fetch; AN-03 property (`ci` precise ⊆ `is`) passed 1,500 random programs |

## Decision

**M4 passes with the open conditions below.** Recall and the "affected"-tier FP target are met
on the seeded suite in the default mode. The result is weaker than it looks for one reason:
the ground truth, the generator and the analysis have the same author (SPIKE_S03 §6), so the
numbers show the analysis does what was designed, not that the design matches real projects.

## Open conditions (carried forward)

1. **No independent corpus.** EVALUATION_PLAN's independent seeded corpus and hold-out set do
   not exist yet (corpus repo, D-07). Re-measure recall/FP there before v0.5.
2. **Feeder trace vs Siemens §11.9 list** (PRD §12.2 acceptance) needs a pilot project with a
   TIA-generated safety summary; not checkable now (L-42; ADR-0022/0023 caveats carry forward).
3. **Unknown-tier flood.** One call to a missing block makes every element "unknown" for every
   SF. This is sound but unusable at scale. M5 must (a) report it once as "incomplete project:
   N unresolved calls, verdicts limited to unknown" with the list of calls, and (b) offer the
   S-04 interface-only contract route as a confirmed fact. Variable-index writes need range
   facts (later).
4. **Performance headroom at 159k ops** (96 s vs 120 s): M5 performance plan, SPIKE_S03 §5.
5. **SD graphical networks** stay provisional and widen (IR-39); slices through F-blocks
   written in SD graphical form are "widened", not "precise", until the differential test.
6. **FC return values** are lowered to `Top` in lp-lower (more widening, never fewer flags);
   follow-up in lp-lower.
7. **No HMI/communication writability facts**: every global is "writability unknown" (`Ext`).

## Decisions on open questions from the M4 work

- **Instance strategy:** `ci+refine` with canonical merged instance storage `InstT(F)` in `ci`
  (G-10, G-16) is accepted and recorded in ANALYSIS_SPEC §d.3.
- **Criteria are frame-free (S-07).** No frame-qualified locations; caller-local actuals are
  reached through parameter boundary entries. Accepted.
- **Graph deviations** (per-context `Pre`/`Post`, IR-19 alias globals linked only at binding
  call sites, slice-time `Obs`): accepted as recorded in `lp-graph/DESIGN_NOTES.md`.
- **"unknown" is not counted as a false positive** for the Q-07 metric, but its rate is reported
  next to it in every evaluation (usability cost).
- **Forward slices in M5:** used for "what can this changed input influence"; the M5 verdict is
  built on backward slices of mapped SFs plus the diff.
- **The `K` (coarse) tier** is shown to users as the `coarse` qualifier of ANALYSIS_SPEC §g, not
  as its own verdict.
- `logicproof slice` keeping all reports in memory is acceptable until M5 streaming work.
- SPIKE_S03.md stays in `crates/lp-slice/` next to the code it measures.
