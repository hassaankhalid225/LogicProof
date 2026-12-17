# ADR-0050: Impact analysis memory; per-function reuse designed and not built

- **Status:** Accepted by the lead 2026-12-17 (delegated per ADR-0021); proposed by the wave-3 memory and reuse agent
- **Date:** 2026-12-17
- **Deciders:** lead; proposed by the wave-3 memory and reuse agent
- **Related:** ADR-0046 (lead decisions 2 to 4), ADR-0042 (result cache; IN-10, IN-11),
  ADR-0045 (trace tables), ADR-0019 (incremental computation); PRD NFR-002 (one-file change
  with a cached baseline < 30 s), NFR-003 (≤ 8 GB; the brief's aim: well under 2 GB);
  `crates/lp-model/DESIGN_NOTES.md` LM-21, `crates/lp-graph/DESIGN_NOTES.md` G-22,
  `crates/lp-impact/DESIGN_NOTES.md` IM-26, `crates/lp-incr/DESIGN_NOTES.md` IN-11

## Context

ADR-0046 left three follow-ups that the lead accepted on 2026-12-16:

1. Remove the duplicate copies of the lowered units in `lp-intake` / `lp-model`, and measure
   the 2 GB aim at 2,000 POUs, not estimate it.
2. NFR-002 at 2,000 POUs. Per-function reuse in the per-function loop and the trace builder,
   keyed by content, needs its own ADR and a correctness argument before any code.
3. Two residuals: a test that separates `not_coarse` from `unmerged` (an oracle mutation
   gap), and the reference-binary comparison as a committed, opt-in script.

Rule for every part: no output byte changes (no `ANALYSIS_VERSION` bump), shown against a
reference binary built from the base commit `7b84994`.

All numbers: release build (`rust-toolchain` 1.97.0), 4-core VM with 15 GiB RAM shared with
other agents (wall time varies by up to ±25 % between runs; CPU time is the steadier
figure), `logicproof impact --json --no-cache`, user + system CPU and peak RSS from
`getrusage(RUSAGE_CHILDREN)`. Inputs: the S-03 benchmark (SYNTHETIC,
`crates/lp-pipeline/tests/bench_gen.rs`, 50 confirmed functions) at 600 modules and 2,000
POUs, the same inputs ADR-0046 measured; `new` changes one input statement of chain 0, `new1`
changes one operator in one other file (`Mod_187`, `AND NOT` → `OR NOT`).

## Where the memory went (before)

Temporary probe (removed), S-03 2,000 POUs, process RSS after each stage, before the changes
of this ADR: ingest of the old version 448 MiB, of the new version 721 MiB; diff 722 MiB;
`ci` graphs 1,018 / 1,217 MiB; `is` graphs 1,606 / 1,903 MiB; after the per-function loop
1,972 MiB; after the trace builder 2,111 MiB. A heap profile (valgrind massif, 600 modules)
showed: each version's lowered units held three times (per-file lowered artefacts, linked
units, the device of the project model) plus the alias model's own copies of every unit
interface and the type table; graph nodes of 96 bytes, of which two `Vec<String>` (widening
reasons, source lines) are empty for almost every node.

## Decision

### 1. Memory: done, byte-identical; the 2 GB aim is not met

- **Every lowered unit is held once per version** (`lp-model` LM-21). `link` moves each
  file's units into the merge instead of cloning them (one definition moves, identical
  definitions keep the first and add the others' provenance); `ProjectModel::build_owned`
  moves the linked units and tags into the device and returns the rest as `LinkInfo` (files,
  scope, passes, tasks, definitions, diagnostics). `lp-intake::Ingested` holds `link:
  LinkInfo` and reads units and tags from the model (`units()`, `tags()`). The per-file
  record keeps the SIKs of its units in source order. `ProjectModel::build(&Linked)` stays
  for callers that keep the linked project; a property test asserts that both builds give
  equal models.
- **The alias model borrows the units** (`AliasCx`): no private copy of interfaces and types.
- **Smaller graph nodes** (`lp-graph` G-22): `NodeInfo` 96 → 56 bytes; widening reasons and
  source lines move into one optional box, allocated only for a node that has either.
- **Graphs freed before the trace builder** (`lp-impact` IM-26): once the verdicts, §g.4 and
  the rule checks are done, the forward closures and a version's `ci` graph that no verdict
  of that version used are freed (`ScanDg::empty`); the trace builder reads only the graphs
  of the modes the verdicts used. Debug builds assert that a freed graph is not read.

Measured, old (reference binary from `7b84994`) and new (this branch) back to back, two
repetitions each:

| Input | Binary | CPU (s), run 1 / run 2 | Peak RSS (MiB), run 1 / run 2 | Output |
|---|---|---|---|---|
| 600 modules, `new` | old | 21.06 / 20.22 | 965 / 965 | |
| 600 modules, `new` | new | 20.58 / 20.03 | 665 / 665 | identical |
| 600 modules, `new1` (one file) | old | 20.90 / 20.27 | 966 / 965 | |
| 600 modules, `new1` (one file) | new | 20.93 / 20.23 | 665 / 666 | identical |
| 2,000 POUs, `new` | old | 83.73 / 82.17 | 3,040 / 3,040 | |
| 2,000 POUs, `new` | new | 83.86 / 82.21 | 2,076 / 2,076 | identical |
| 2,000 POUs, `new1` (one file) | old | 77.50 / 76.93 | 3,041 / 3,041 | |
| 2,000 POUs, `new1` (one file) | new | 81.30 / 81.38 | 2,079 / 2,079 | identical |

Wall time (same runs, noisy VM): 600 modules 22.8–25.4 s old, 21.3–31.8 s new; 2,000 POUs
77–118 s old, 92–107 s new. Contribution of each step at 2,000 POUs (`new`, one run each,
earlier intermediate builds): units held once 3,041 → 2,369 MiB; plus smaller nodes and the
alias model borrowing units → 2,110 MiB; plus graphs freed before the trace → 2,076 MiB.
The CPU time of the `new1` runs is ≈ 4 s higher than the old binary's in both repetitions
(≈ 5 %); `new` shows no difference. Not explained; a cost of moving instead of sharing is
possible (UNVERIFIED).

Peak memory at 2,000 POUs drops by about a third (≈ 3.0 GiB → ≈ 2.0 GiB); CPU time is equal
for `new` (see the `new1` note above). **The aim "well under 2 GB" is not met** (2,076–2,079 MiB
peak). RSS sampled every 0.5 s during one run shows the peak at the end of the per-function
loop and the unchanged-but-affected pass (≈ 48 s of 85 s CPU); after the graphs are freed, RSS
falls to 1,767 MiB and stays there through the trace builder. What is left at the peak is
mostly the four graphs (`ci` and `is` of both versions, about 1.0–1.1 M nodes and 2.1–2.4 M
edges each) and the two project models, all read by the per-function loop. Further cuts would
need the loop to work on one graph mode at a time, or graphs with a more compact location
table; neither is in this ADR. The PRD limit NFR-003 (≤ 8 GB) is met with margin.
`MALLOC_MMAP_THRESHOLD_` (glibc) settings gave no gain (2,362 vs 2,369 MiB, unit change
only).

### 2. NFR-002: per-function reuse designed, not built

**Design.** A one-file change recomputes every function. Reuse would store, per confirmed
function and version, the function's result (verdict inputs, `SideResult`, trace rows) under
a key of everything that result depends on, and skip the slice, explanation and trace work
for a function whose key is unchanged.

**Correctness argument.** The backward slice `Back_v(SF)` is closed under predecessors: any
path from a seed to a node of the slice stays inside the slice. So the tiers, chop, witness
paths, `not_coarse`, `unmerged` and the input groups of one function depend only on (a) the
subgraph induced by its slice, (b) the seeds inside it with their change records, and (c) the
criterion. A reused result equals a recomputed one if the key covers, completely:

1. the induced subgraph with the global relative order of its nodes and edges (tie-breaks
   use node indices; frame, context and location ids are interned over the whole graph);
2. every node's content (kind, frame, widened flag and reasons, source lines) and every
   edge's kind, flags (W, K, M), rule and location;
3. the seeds in the slice with their records and tags; the criterion locations;
4. the invisible and established unit sets, the renames (old version), the graph options;
5. the catalogue, the rules, `ANALYSIS_VERSION` and the executable hash (as ADR-0042).

Anything missing from the key could turn a changed result into a reused one; for safety
the failure direction matters most: a stale "not affected" where the new code reaches the
function. With the key above that cannot happen, because every input of the computation is
in the key. The approval re-run must never reuse (ADR-0042 rule), unchanged.

**Why it is not built.** Two measured facts on S-03 at 2,000 POUs, comparing `new` and
`new1` (one operator in one file):

- impact function entries identical: 1 of 50 (600 modules: 1 of 50); trace function rows
  identical: 0 of 50;
- each function's traceability graph has 2,219 of the 2,268 elements of all functions (600
  modules: 865 of 914), and all 50 contain the changed element of `Mod_187`.

On S-03 every slice contains the changed file, so a key complete enough to be sound changes
for every function: 0 of 50 reuse hits. Computing the key costs about as much as the trace
builder (it hashes each slice's induced subgraph). Cross-function results (§g.4
unchanged-but-affected, `reached_no_output` over the union of slices, the shared `trace/2`
tables) would need stored results remapped to the new graph, that is new readers of derived
customer data in the cache, which ADR-0046 decision 1 declined for a ≈ 15 % ceiling. **NFR-002
stays open at 2,000 POUs** (it is met at 600 modules by the whole-result cache with a cached
baseline, ADR-0046). The one-file run at 2,000 POUs is a full recomputation: ≈ 80 s CPU (table
above), of which ≈ 6 s reading and diffing both versions and ≈ 17 s building the four graphs
(probe). Whether real projects have slices that overlap less than S-03 is UNVERIFIED; S-03's
chains all feed one shared block, which may be atypical.

### 3. Residuals

- **`not_coarse` vs `unmerged`** (`lp-impact/src/qualifier_tests.rs`): two fixtures. COARSE:
  a change upstream of a coarse catalogue entry (`ESTOP1`) gives `affected` with `[coarse]`
  in `ci`, `ci+refine` and `is`; MERGED: two instances of one FB, a change in one gives `ci`
  `affected` with `[context-merged]`. Mutations (each reverted after the run):
  - dropping the K check in `reaches_not_coarse`: no existing lp-impact test failed; only
    the new COARSE test fails (the oracle reports `not_coarse`);
  - swapping `unmerged` and `not_coarse` in the explanation: existing proptests and both new
    tests fail;
  - swapping the qualifier mapping in `impact`: both new tests and integration tests O-21 /
    O-22 fail.
- **Reference-binary comparison** (`tools/refeq/refeq.py`, tests in `tools/refeq/tests`,
  run by `just tools-test`): `just refeq-ref <rev>` builds a reference binary from a git
  revision under `target/refeq/`, `just refeq-corpora` writes the lp-eval pairs, `just refeq
  <ref> [new] [jobs]` compares. Not part of `just ci` (it needs the corpora and two release
  builds). Per pair: `impact --json`, `impact --json --mode is --rules --revalidation`, `ci`
  text, `diff --json`; on subsets a signed record with a fixed key and time plus its HTML
  report, `slice --witness --feeders --json`, `ir` / `ir --dump` / `ir --hashes`.

## Equivalence evidence

`tools/refeq/refeq.py`, reference binary built from `7b84994`, candidate built from this
branch (the build measured above), every pair under `target/lp-eval` plus S-03 600 modules
`new1` as an extra pair: 1,646 pairs (ci 111, open 706, holdout 176, holdout2 652, extra 1),
8,849 comparisons (exit code, stdout, stderr and written files), **0 differences**. Signed
records (fixed key and time) with their JSON and HTML reports on every 4th pair, `slice
--witness --feeders --json` on every 2nd, `ir` / `ir --dump` / `ir --hashes` on every 8th. The
first run reported 412 differences, all in `record` stdout: the script gave the two binaries
different output folders and `record` prints the paths it writes (record, report and HTML
bytes were identical). The script now uses one folder for both, and its fake-binary test
prints full paths so this mistake fails the test.

S-03 outputs (`impact --json`) of the new binary are byte-identical to the reference at 600
modules and 2,000 POUs for `new` and `new1` (each run of the table). The cache differential
tests (`crates/lp-cli/tests/incr_differential.rs`) pass, including the ignored
`lp_eval_corpora` run over every lp-eval pair (release, 312 s). `ANALYSIS_VERSION` is unchanged.

## Consequences

- 964 MiB (32 %) less peak memory at 2,000 POUs on S-03 (300 MiB, 31 %, at 600 modules), same
  outputs; CPU equal for `new`, ≈ 5 % higher for `new1` (above).
- `lp-intake::Ingested.linked` is replaced by `link: LinkInfo` plus `units()` / `tags()`;
  `lp-graph::NodeInfo`'s `widen_reasons` and `source` are methods. Callers in `lp-cli`,
  `lp-analyzer` and `lp-rules` (one line) were changed accordingly.
- One-file changes at 2,000 POUs remain a full recomputation (≈ 80 s CPU on S-03).

## Open questions

1. Lead: accept that NFR-002 stays open at 2,000 POUs with per-function reuse not built
   (0 of 50 possible hits on S-03)? An alternative with payoff would be a cheaper loop and
   trace for all functions (both already ≈ 3× faster in ADR-0046), not reuse.
2. Lead: pursue the 2 GB aim further (one graph mode at a time in the loop; compact
   location table), or accept ≈ 2.0 GiB against the 8 GB requirement?
3. A real-project measurement of slice overlap would show whether per-function reuse ever
   pays; no real project is available (corpus is SYNTHETIC).

## Lead decisions (2026-12-17)

1. **Unit de-duplication, smaller graph nodes and early freeing accepted** (S-03 2,000 POUs:
   peak 3,040 → 2,076 MiB, output byte-identical). NFR-003 (≤ 8 GB) is met; the "well under
   2 GB" aim is not, and further work (one graph mode at a time in the per-function loop, a
   compact location table) waits until a pilot project shows the need.
2. **Per-function reuse is not built.** The design and its correctness argument stay in this
   ADR. On S-03 a sound key gets 0 of 50 hits after a one-file change, so it would only add
   risk and cost. Re-measure slice overlap on the first real pilot exports, locally and with
   the customer's consent, before deciding again.
3. **NFR-002 (one-file change < 30 s) stays open at 2,000 POUs** (≈ 80 s CPU, a full
   recomputation); it is met at 600 modules (≈ 20 s). The PRD target is not changed by us;
   the founder decides whether it is a pilot blocker (`docs/founder/pilot-readiness.md`).
4. Follow-up: the unexplained ≈ 5 % extra CPU in one of the two 2,000-POU cases.
5. Lead re-check after merging with the analysis-coverage work (`lp-analysis/5`): `just refeq`
   between the merge's first parent and the merge result over every eval pair, plus
   `just ci` and `just e2e` (numbers in `docs/STATUS.md`).

## UNVERIFIED / ESTIMATE

- All inputs are SYNTHETIC. Real projects may need memory and time elsewhere, and their
  slices may overlap less than S-03's.
- The stage figures come from a temporary probe that was removed; the cost of a sound reuse
  key ("about as much as the trace builder") is an ESTIMATE from that probe, not built.
- Timings are from a shared VM, not the PRD reference laptop.
