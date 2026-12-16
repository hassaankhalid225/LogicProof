# ADR-0046: Impact analysis at scale first; per-file incremental stages deferred

- **Status:** Accepted by the lead 2026-12-16 (delegated per ADR-0021); proposed by the incremental analysis wave-2 agent
- **Date:** 2026-12-16
- **Deciders:** lead; proposed by the incremental analysis wave-2 agent
- **Related:** ADR-0019 (incremental computation), ADR-0042 (result cache; IN-10, IN-11),
  ADR-0045 (trace tables), ADR-0006 / ADR-0029 (analyzer and sandbox; lp-analyzer AZ-11);
  PRD NFR-001 (< 5 min at 2,000 POUs), NFR-002 (≤ 10 changed blocks with a cached baseline:
  < 30 s), NFR-003 (≤ 8 GB); `crates/lp-impact/DESIGN_NOTES.md` IM-25,
  `crates/lp-graph/DESIGN_NOTES.md` G-21, `crates/lp-slice/DESIGN_NOTES.md` S-12,
  `crates/lp-incr/DESIGN_NOTES.md` IN-10, IN-11

## Context

After ADR-0045, `logicproof impact --json` on the S-03 benchmark (SYNTHETIC,
`crates/lp-pipeline/tests/bench_gen.rs`, 50 confirmed functions, one input statement of chain
0 changed) took 240 s and 3.3 GB at 2,000 POUs. ADR-0042 IN-11 listed three per-file stages
for one-file changes (per-file parse/IR cache; lowering keyed by the scope slice; baseline
graph reuse). The brief for this work: measure first; reduce time and peak memory of the impact
analysis without changing any output byte; then build the per-file stages that can be shown
to be equivalent, or stop and say why.

All numbers: release build (`rust-toolchain` 1.97.0), 4-core VM shared with other agents
(wall times vary by ±15 % between runs), `logicproof impact --json --no-cache` unless stated,
wall time, user + system CPU and peak RSS from `getrusage(RUSAGE_CHILDREN)`. "Before" is the
lead branch at 6bdd2bf.

## Where the time and memory went (before)

S-03, 2,000 POUs (`LP_BENCH_REPS=4`; `ci` graph ~1.01 M nodes / 2.41 M edges, `is` graph
~1.10 M nodes / 2.11 M edges), temporary timers (removed):

| Part | Time | Note |
|---|---|---|
| read, lower, link both versions + diff | 6 s | 3 link passes per version |
| per-function loop | 153 s | tiers 16 s, witness trees 49 s, per-node input and op sets 56.6 s, `is` graphs 8 s, V3 summary 6.3 s |
| trace builder | 35 s | contraction searches with copied location lists |

Live heap (temporary probe, removed), per version: ingest result 567 MiB (per-file lowered
units 162, linked units 146, task model 241 incl. a copy of the device units, scope 14);
`ci` graph 312 MiB, `is` graph 376 MiB. Of the `ci` graph, ~82 MiB was a second index of every
node kind (`BTreeMap<NodeKind, u32>`) next to the already sorted nodes.

## Options

| Option | What | Assessment |
|---|---|---|
| **A. Make the impact analysis itself cheaper, output byte-identical (chosen first)** | Two-phase per-function analysis, per-graph tables, no second graph index, cheaper trace contraction | Largest share of the time; pure refactoring with a test oracle that runs the first version next to the new code |
| B. Per-file parse/IR cache (IN-11 stage 1) | Cache lowered IR per file hash | Needs a reader for IR (lp-ir, ~5.4k lines, has canonical writers but no readers) with round-trip tests; payoff ≤ ingest share (below) |
| C. Lowering keyed by the scope slice (IN-11 stage 2) | Re-lower only units whose referenced scope changed | Needs B plus the link pass to report scope dependencies; same payoff bound as B |
| D. Baseline graph reuse (IN-11 stage 3) | Store the old version's ScanDG, patch per changed unit | Needs a ScanDG reader and a proof that patching equals a rebuild; the old version's graphs are ≈ 10 % of the run after A, and a stored graph is hundreds of MiB per version and mode (live heap above) |

## Decision

1. **A** (done; `crates/lp-impact` IM-25, `crates/lp-graph` G-21, `crates/lp-slice` S-12):
   - Phase 1 (`assess`) for every candidate result: tiers, reached seeds, not-coarse test
     with early exit, backward sets. Phase 2 (`explain`) only for kept results: the whole
     witness tree only for affected functions; for unknown functions the search stops at the
     widened seeds (`WitnessTree::new_for`, exact for its targets, S-05).
   - Register inputs, invisible units and dense op ids tabled once per graph and mode; §g.6
     and AN-03 compare those (the is→ci op map is built once).
   - Forward closure and `W` edges of the V3 summary once per version and mode.
   - `ScanDg::find` by binary search over the sorted nodes; the kind index is removed;
     `finish` moves nodes and edges instead of cloning them.
   - Trace contraction: persistent location lists, hits merged per target element, dense
     display cache; interning order unchanged.
2. **B, C and D are not built in this step.** After A, ingest + lowering of both versions is
   ≈ 5 s and the old version's two graph builds ≈ 8–9 s of ≈ 82 s at 2,000 POUs; the
   per-function loop (≈ 25 s) and the trace builder (≈ 28 s) dominate, and they depend on the
   graphs of both versions as a whole. B–D together could save at most ≈ 15 % of a one-file
   change (ESTIMATE from the timers), and each needs new readers for derived customer data
   in the cache (IR, ScanDG), a new correctness argument and, for D, large entries. Per the
   brief we stop at the previous provably equivalent stage: the whole-result cache of
   ADR-0042 (stage 0) plus A.
3. **No `ANALYSIS_VERSION` bump.** The impact report, `impact_hash`, `trace`, `trace_hash`,
   records and text outputs are byte-identical (below). The result-cache key holds the SHA-256
   of the running executable (ADR-0042), so entries of the old build miss once.
4. **Unchanged:** the CLI cache stays opt-in (`--cache` or `LOGICPROOF_CACHE`, Q-IN-1); the
   server cache stays per project; the approval re-run never uses a cache
   (`services/api/src/api.rs`). `lp-analyzer` is not changed: no new Landlock rule, no new
   system call (AZ-11 holds as before).

## Measurements (2026-12-16)

Same machine, one heavy run at a time; outputs compared with `cmp`.

| S-03 `impact --json --no-cache` | Before (6bdd2bf) | After | Output |
|---|---|---|---|
| 600 modules, wall / CPU | 51.2 s / 51.2 s | 19.5 s (22.5 s in a later run) | 6,047,624 B, identical |
| 600 modules, peak RSS | 1,066 MiB | 967–969 MiB | |
| 2,000 POUs, wall / CPU | 240.0 s / 224.1 s | 82.5 s / 80.7 s | 18,906,272 B, identical |
| 2,000 POUs, peak RSS | 3,341 MiB | 3,043 MiB | |
| 600 modules, `--mode is --rules --revalidation` | 44.6 s, 1,068 MiB | 21.5 s, 994 MiB | 6,057,656 B, identical |
| 600 modules, `record` (signed, `--report-out`) | 54.8 s, 1,066 MiB | 19.1 s, 967 MiB | record 196,180 B and report 1,605,674 B identical |

One file changed (`Mod_187.scl`, one `AND NOT` → `OR NOT` in the new version), with
`--cache` primed by the unchanged pair:

| S-03 | Binary | Cold run, cache written | Warm (hit) | One file changed (miss) | Hit after the change |
|---|---|---|---|---|---|
| 600 modules | before | 54.9 s, 1,066 MiB | 0.05 s, 26 MiB | 64.5 s, 1,066 MiB | 0.05 s |
| 600 modules | after | 22.5 s, 967 MiB | 0.05 s, 26 MiB | 20.1 s, 967 MiB | 0.05 s |
| 2,000 POUs | before | 219.1 s, 3,341 MiB | 0.12 s, 62 MiB | 240.1 s, 3,342 MiB | 0.14 s |
| 2,000 POUs | after | 87.2 s, 3,041 MiB | 0.13 s, 62 MiB | 82.8 s, 3,042 MiB | 0.14 s |

All before/after outputs of this table are byte-identical.

Time split after A at 2,000 POUs (temporary timers): ingest 2.5 s per version, diff 1 s,
four graph builds ≈ 17 s, per-function loop ≈ 25 s (tiers 10 s, not-coarse and backward sets
≈ 5 s, witness 2.8 s, V3 1.6 s), trace ≈ 28 s (contraction 15.5 s, rows 5.8 s).

- **NFR-001** (< 5 min at 2,000 POUs): 82.5 s on this machine (was 240 s).
- **NFR-003** (≤ 8 GB): 3.0 GB. The brief's aim "well under 2 GB" is **not met**: the two
  ingested versions hold ≈ 1.1 GB live heap (three copies of the lowered units per version:
  per file, linked, and in the task model's device), and allocator overhead adds ≈ 0.8 GB
  (difference between RSS and live heap at the peak, measured with the temporary probe).
  Removing the unit copies needs API changes in `lp-intake` / `lp-model` (outside this
  task); ESTIMATE ≈ 0.6 GB live heap.
- **NFR-002** (< 30 s for ≤ 10 changed blocks with a cached baseline): met at 600 modules
  (20 s); **not met** at 2,000 POUs (82.8 s on this machine) because the whole-result cache
  does not reuse a baseline (IN-11).

## Equivalence evidence

- **Test oracle in every test build** (`crates/lp-impact/src/analyse_oracle.rs`): the first
  version of the per-function analysis runs next to the new one in every `analyse_both` call
  and panics on any difference (all members of the per-side result, notes, AN-03 in both
  directions, §g.6 lists). Covered by every lp-impact test: press fixture in three modes,
  random SCL programs, chains, generated S-03 projects (`trace/oracle_tests.rs`). Mutations
  (a dropped input group; a wrong AN-03 subset) were caught.
- **Reference binary against new binary** (scratch script; exit code, stdout and stderr byte
  for byte): every lp-eval mutation pair under `target/lp-eval` (ci 111, holdout 176,
  holdout2 652, open 706 = 1,645 pairs), each with `impact --json`, `impact --json --mode is
  --rules --revalidation`, `impact --mode ci --no-kills` (text) and `diff --json`; a signed
  `record` with fixed key, time and `--report-out` for every 4th pair (record and report
  bytes compared); `slice --witness --feeders --json` of the new version for every 2nd pair:
  **7,815 comparisons, 0 differences**. Press fixture and S-03 180 modules: three modes ×
  kills on/off × JSON (`--rules --revalidation`) and text, swapped versions, without hints,
  `slice` in ci and is: **32 comparisons, 0 differences**. S-03 600 and 2,000: see the
  tables (0 differences).
- **Ignored S-03 scale test** (`cargo test -p lp-impact --release --lib scale -- --ignored`,
  646 POUs, 50 functions): passes with the analysis oracle above active in every
  `analyse_both` call and the trace oracle of ADR-0045 (357 s).
- **Cache differential** (`crates/lp-cli/tests/incr_differential.rs`, release, 2026-12-16):
  random edit sequences 104 cached runs, 0 differences; `lp_eval_corpora` 1,645 pairs,
  6,580 cached runs compared with cold runs, 0 differences; damage and concurrency tests pass.
- New unit tests: `lp-graph` `find_returns_every_node_and_nothing_else`; `lp-slice`
  `of_nodes_in_equals_the_scan_of_every_edge`; `BitSet::from_fn`.

## Consequences

- Same results, ~2.5–3× faster impact analysis on S-03; the trace builder is now the largest
  single part (~1/3 of the run).
- Test builds of lp-impact are slower (the oracle runs next to the new code); release builds
  do not contain the oracle.
- One-file changes at 2,000 POUs remain a full recomputation; a future step should target
  the per-function loop and the trace (per-function reuse keyed by the content of the
  function's slices), not parsing.

## Open questions

1. Lead: accept stopping the IN-11 stages (B–D) at stage 0, given their measured payoff?
2. Lead: remove the duplicate unit copies in `lp-intake` / `lp-model` (≈ 0.6 GB at 2,000
   POUs, ESTIMATE) to approach the 2 GB aim? Needs an API change in those crates.
3. NFR-002 at 2,000 POUs needs reuse inside the per-function loop and the trace builder;
   design not started.

### Lead decisions (2026-12-16)

Lead re-check before accepting: own reference binary built from `6bdd2bf`; S-03 600 modules
`impact --json --no-cache` 51.1 s / 1,065 MiB → 19.2 s / 968 MiB, output SHA-256 identical;
own comparison script over every open, holdout and holdout2 pair in three modes (JSON,
`is` + rules + revalidation, `ci` text): 4,602 comparisons, 0 differences in exit code,
stdout and stderr. `just ci` 1110 Rust + 122 web, `just e2e` 35/35.

1. **Accepted:** IN-11 stops at stage 0. The measured ceiling (≈ 15 %, ESTIMATE) does not
   justify new readers of derived customer data in the cache.
2. **Yes, as a follow-up work item:** remove the duplicate unit copies in `lp-intake` /
   `lp-model`, with the same byte-identical evidence (reference binary over every eval pair)
   and the 2 GB aim measured, not estimated.
3. **NFR-002 stays open at 2,000 POUs** (met at 600 modules). Per-function reuse keyed by
   slice content needs its own ADR before any code; correctness argument first.
4. Residuals to close in the follow-up: a test case that separates `not_coarse` from
   `unmerged` (oracle mutation gap), and the reference-binary comparison as a committed,
   opt-in script instead of a scratch file.

## UNVERIFIED / ESTIMATE

- All inputs are SYNTHETIC (S-03 generator, press fixture, lp-eval mutation corpora). Real
  projects may spend their time elsewhere.
- The ≈ 15 % bound for stages B–D and the ≈ 0.6 GB saving of removing unit copies are
  estimates from temporary timers and a heap probe, not built.
- Timings are from a shared VM, not the PRD reference laptop.
