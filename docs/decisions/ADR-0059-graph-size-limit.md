# ADR-0059: Graph size limit (counted nodes) instead of an out-of-memory abort; faster SD ingest

- **Status:** Accepted with lead decisions (2026-12-18; see the end)
- **Date:** 2026-12-18
- **Deciders:** lead; proposed by the wave-4 performance agent
- **Related:** ADR-0050 (impact memory), ADR-0046 (per-file analysis), ADR-0024 (`ci+refine`);
  ANALYSIS_SPEC AN-03, AN-04 (clone budget), new AN-04a; PRD NFR-003 (≤ 8 GB);
  `crates/lp-graph/DESIGN_NOTES.md` G-24, `crates/lp-impact/DESIGN_NOTES.md` IM-28,
  `crates/lp-slice/DESIGN_NOTES.md` S-13, `crates/lp-model/DESIGN_NOTES.md` LM-25, LM-26,
  `crates/lp-sd/DESIGN_NOTES.md` SD-20, `crates/lp-lower/DESIGN_NOTES.md` L-21;
  user guide `docs/user-guide/large-projects.md`

## Context

An earlier wave reported that `logicproof impact --mode is --rules --revalidation` on the
SYNTHETIC SimaticML p-shape (`bench/ingest/gen_simaticml.py <dir> 1500`) grew to 13.5 GB
and was killed by the kernel (not re-measured here without a limit: the machine is shared).
Two smaller findings from the same wave: SD (`.s7dcl`) ingest was quadratic in the number of
files (`lp-sd` `global_scope()`), and the namespace clash set (`lp-lower` `NamespacedScope`)
was quadratic in the number of namespaced units.

Rule for every part: no output byte changes below the limit (no `ANALYSIS_VERSION` bump),
shown against a reference binary built from the base commit `8e8c056`.

All numbers: release build (`rust-toolchain` 1.97.0), shared 4-core VM, user + system CPU and
peak RSS from `bench/ingest/rusage.py` (`getrusage(RUSAGE_CHILDREN)`), every large run under
`ulimit -v 8000000` (about 7.6 GiB of address space). Each row was run twice; the two runs
agree to 0.1 s CPU and 1 MiB unless a range is shown. Inputs are SYNTHETIC: the p-shape pair
`pN` / `pNm` (`gen_simaticml.py`, then `F_2`: `Tag_3` → `Tag_4`; register with one safety
function on `"Tag_7"`), the SD project `gen_sd.py` (new, this ADR) and the S-03 benchmark
(`crates/lp-pipeline/tests/bench_gen.rs`).

## Part 1: graph size

### Cause

The p-shape is one FB chain: `G_b` calls `G_{b-4}`, about N/4 deep at N files. No task calls
the chain, so every unit is `$unscheduled`, and in `is` mode every `$unscheduled` unit is a
context root (lp-model LM-20). `is` clones one frame per call path from each root: a chain of
depth *d* gives *d²/2* frames. Each call site of a frame gets one `Link Ai` node per global in
the callee's `REF ∪ MOD` and one `Link Ao` per global in its `MOD` (lp-graph G-07), closed over
the callee's whole call tree, so *O(d)* nodes per site: *O(d³)* nodes in `is`. In `ci` there is
one frame per unit, so *O(d²)*. The AN-04 clone budget counts cloned ops only (25,652 at p400,
far below its 5,000,000), so it never stopped the growth.

Graph sizes (temporary example binary, not committed; "counted" is the measure of the new
limit, below):

| Input | Mode | Frames | Counted nodes | Graph nodes |
|---|---|---|---|---|
| p100 | is | 351 | 71,849 | 141,692 |
| p200 | is | 1,326 | 546,597 | 1,080,660 |
| p300 | is | 2,926 | 1,768,738 | 3,506,030 |
| p400 | is | 5,151 | 4,044,588 | 8,030,649 |
| p450 | is | 6,554 | 5,743,015 | 11,410,198 |
| p200 | ci | | 31,733 | 66,417 |
| p400 | ci | | 116,079 | 237,091 |
| p1500 | ci | | | 2,810,846 |
| S-03, `LP_BENCH_REPS=4` (65k ops) | ci / is | | 370,125 / 433,102 | 1,009,324 / 1,100,590 |
| S-03, `LP_BENCH_REPS=10` (159k ops) | ci / is | | 909,285 / 1,066,174 | 2,486,260 / 2,718,406 |

### Is it specific to the shape?

- **Mode.** Only `is` graphs grow cubically. The default `ci+refine` builds `is` graphs only
  for a function whose `ci` verdict depends on a merged-instance edge (ADR-0024); the p-shape
  never needs that, so `ci+refine` stays at the quadratic `ci` size (p1500: 1.8 GB, 13.7 s).
  `--mode ci` is the same graph. `--rules` and `--revalidation` read the built graphs and do
  not change their size.
- **Shape.** The growth needs long call chains whose members are themselves roots (or many
  roots above a deep tree) and many globals read or written below each call. S-03, built to
  resemble the PRD's reference project (2,000 POUs, about 150,000 ops), has `is` only 1.1×
  its `ci` size. Every lp-eval pair (ci, open, holdout, holdout2, holdout3) runs below the
  limit with output identical to the reference binary (equivalence evidence below). Whether
  real projects have unscheduled call chains hundreds of calls deep is UNVERIFIED; it is the
  general risk: a deep library of FBs that no OB calls in the exported folder (a partial
  export) is the plausible case.
- **Memory per counted node is shape-dependent.** Whole `impact` runs (both versions, all
  graphs the mode builds, verdicts and trace): p-shape `is` p400 4,538 MiB at 4.04 M counted
  nodes (≈ 1.1 KiB per counted node); p-shape `ci` p3000 6,431 MiB at ≈ 5.0 M (≈ 1.3 KiB);
  S-03 `LP_BENCH_REPS=10` `is` and `ci+refine` 5,283–5,285 MiB at 1.07 M (≈ 5 KiB; old and
  new binary equal, 191–216 s CPU). So the limit is not a memory limit: an S-03-like project
  about twice the size of `LP_BENCH_REPS=10` would pass it and still need more than 8 GB
  (ESTIMATE from the linear growth ADR-0050 measured, not run).

### Decision

1. **`analysis.max_counted_nodes`** (`GraphOptions::max_counted_nodes`, default
   `DEFAULT_MAX_COUNTED_NODES` = 5,000,000, 4.7× S-03's largest count). The *counted nodes*
   are the op nodes (with their parameter nodes) after the frames are cloned plus the linkage
   nodes, counted per call-graph SCC while REF/MOD are closed (callees first), before any
   linkage node or edge is built. Over the limit `ScanDg::build` stops and returns
   `GraphError::TooLarge { mode, counted, frames, limit }`. The count is a lower bound of the
   final node count (measured ratio 2.0 on the p-shape, 2.5–2.7 on S-03), so a graph always
   fits a limit equal to its own node count, and below the limit the graph is unchanged (the
   check only reads). It is a count, never a time or a memory reading (D-03): the same input
   is refused on every machine. Spec text: ANALYSIS_SPEC AN-04a.
2. **`ci+refine` (the default) keeps the `ci` results** when an `is` graph it needs is
   refused, with a note ("old version: instance-sensitive refinement not done: …; the ci
   results are kept"; `lp-slice`: `refine.is_refused = true`, JSON key written only when
   true). Sound for the same reason as the AN-03 fallback: the `ci` slice contains the
   projection of the `is` slice, so the verdict is never lower than the refined one.
3. **`--mode is`, and a refused `ci` graph in any mode**, stop with a clear message instead of
   an abort: CLI Fluent messages (EN/DE), exit 2, naming the mode, the limit, the count and
   the number of analysed block copies: `cli-graph-too-large` for an `is` graph (suggests
   `ci+refine` or a smaller folder), `cli-graph-too-large-ci` for a `ci` graph (suggests a
   smaller folder only, since every mode needs the `ci` graph). `lp-pipeline::PipelineError` keeps the cause apart (`too_large`).
4. The server (`lp-analyzer`) gets the same message text; its refusal code stays
   `analysis.internal` (a new code would change the job protocol; open question 2). The
   server's default mode is `ci+refine`, which falls back instead of refusing.

### Options considered

| Option | For | Against |
|---|---|---|
| A. Count linkage nodes in the AN-04 clone budget, so `is` falls back to `ci` per subtree | graceful, no refusal | changes `is` results on inputs that pass today (AN-04 fallback is visible in reports): needs `ANALYSIS_VERSION`; the budget would no longer mean "cloned ops" |
| B. Only minimal `$unscheduled` units (not called by another unscheduled unit) are roots | removes the *d²* frames at the source; p-shape `is` would be quadratic | changes results (a unit called from the chain is no longer analysed as its own root, so a context that a partial export hides is lost); needs `ANALYSIS_VERSION`, a soundness argument and eval runs; not in scope here |
| C. A memory reading (RSS) as the limit | matches the real constraint | non-deterministic (D-03): the same project passes or fails by machine and load |
| **D. Counted-node limit, refusal or `ci` fallback (chosen)** | deterministic; no change below the limit; turns a kill into a clear message; `ci+refine` keeps working | a lower bound, not a memory bound; a project between the limit and the memory of the machine is refused although it might fit |

### Measured, old (`8e8c056`) and new

`impact --json --mode <m> --no-cache --rules --revalidation --register reg.json pN pNm`:

| Input | Mode | Old: CPU, peak RSS | New: CPU, peak RSS | Output |
|---|---|---|---|---|
| p100 | is | 0.8 s, 122 MiB | 0.8 s, 123 MiB | identical |
| p200 | is | 4.0 s, 674 MiB | 3.9–4.0 s, 674 MiB | identical |
| p300 | is | 12.6 s, 2,032 MiB | 12.6 s, 2,032 MiB | identical |
| p400 | is | 29.6 s, 4,538 MiB | 29.6 s, 4,538 MiB | identical |
| p500 | is | aborted (allocation failed at the `ulimit`), 49.5–50.8 s, ≈ 6.7 GB | refused, exit 2, 2.8 s, 317 MiB | message |
| p1500 | is | aborted, 33 s, ≈ 7.2 GB | refused, exit 2, 19.0 s, 1,855 MiB | message |
| p100 | ci+refine | 0.4 s, 42 MiB | 0.4 s, 43 MiB | identical |
| p200 | ci+refine | 0.6 s, 84 MiB | 0.6 s, 84 MiB | identical |
| p300 | ci+refine | 1.0 s, 141 MiB | 1.0 s, 141 MiB | identical |
| p400 | ci+refine | 1.5 s, 208 MiB | 1.5 s, 208 MiB | identical |
| p500 | ci+refine | 2.0–2.1 s, 290 MiB | 2.1 s, 291 MiB | identical |
| p1500 | ci+refine | 13.6–13.8 s, 1,803 MiB | 13.6–13.8 s, 1,803 MiB | identical |
| p300, without `--rules --revalidation` | is / ci+refine | 12.6 s, 2,031 MiB / 1.0 s, 140 MiB | 12.6 s, 2,032 MiB / 1.0 s, 141 MiB | (one run) |
| **p450** | is | **completed**, 41.6 s, 6,401 MiB | **refused**, exit 2, 2.4 s, 281 MiB | message (one run) |
| **p3000** | ci, ci+refine | ci+refine **completed**, 49.3 s, 6,431 MiB | **refused** (`ci` graph, ≈ 5.0 M counted), exit 2, 4.9 s, 490 MiB | message (one run) |
| p3500 | ci+refine | aborted, 54.0 s, 7,238 MiB | refused, exit 2, 5.7 s, 568 MiB | message (one run) |

"Identical": stdout, stderr and exit code byte for byte. The refused p1500 run still clones
70,876 frames and closes REF/MOD up to the SCC that passes the limit; that is the 1.9 GB.

**The cost of the limit (bold rows).** An input whose count is between the limit and what
fits in memory is refused although the old binary completed it: p450 `is` and p3000
`ci+refine` both completed at about 6.4 GB, under NFR-003's 8 GB. On these two shapes the
old binary fails between ≈ 5.7 M and ≈ 7–8 M counted nodes (p500 `is`, p3500 `ci`). A limit of
6,000,000 would let p450 and p3000 through and still refuse p500 and p3500, with about 1 GB
of headroom under 8 GB on these shapes only. 5,000,000 is proposed because it leaves room
for the slower shapes and for other processes; the lead may prefer 6,000,000 (open
question 1).

## Part 2: SD ingest and namespaces (performance only)

- **SD-20.** Each `.s7dcl` file's scope was the file's own symbols plus a full copy of the
  project's table: O(files × project). It is now a private front layer over the shared
  project table (`NameTable::layered`, lp-model LM-25) with the same lookup answers in the
  same shadowing order (the file's own blocks first). Property tests compare the layered
  table with the flat one and the new per-file scope with a verbatim copy of the old
  function.
- **L-21.** The namespace clash test read every entry of every table once per
  `NamespacedScope` (one per SD file and per namespaced unit). It now reads only the entries
  of the one folded name (per-layer index, lp-model LM-26); a property test compares it with
  the old set.

`logicproof ir <dir> --hashes`, `bench/ingest/gen_sd.py <dir> <N> [1]` (`1`: every block in
a namespace):

| Input (SYNTHETIC) | Old: CPU, peak RSS (run 1 / run 2) | New: CPU, peak RSS (run 1 / run 2) |
|---|---|---|
| 500 blocks | 0.9 / 0.9 s, 31 MiB | 0.2 / 0.2 s, 30 MiB |
| 1,500 blocks | 7.9 / 7.8 s, 77 MiB | 0.5 / 0.5 s, 75 MiB |
| 3,000 blocks | 33.7 / 34.0 s, 146 MiB | 1.0 / 1.0 s, 142 MiB |
| 6,000 blocks | 148.8 / 149.9 s, 285 MiB | 2.1 / 2.1 s, 277 MiB |
| 1,500 blocks, all namespaced | 5.1 / 5.2 s, 81 MiB | 0.4 / 0.4 s, 79 / 78 MiB |
| 3,000 blocks, all namespaced | 22.2 / 22.3 s, 153 / 154 MiB | 0.9 / 0.9 s, 149 MiB |
| 6,000 blocks, all namespaced | 98.4 / 100.0 s, 300 MiB | 1.8 / 1.8 s, 291 / 290 MiB |

Old time grows about 4.3× per doubling (quadratic), new time 2.0–2.1× (near-linear). With a
whole analysis (`impact --json --no-cache`, one operator changed in one block, register on one
global DB member): 500 blocks 2.3 s → 0.8 s, 1,500 blocks 20.2–20.3 s → 5.4–5.5 s, peak RSS
equal (107 MiB; 624 / 625 MiB), output byte-identical.

## Equivalence evidence

Reference binary: `just refeq-ref 8e8c056` (byte-identical to the reference binary the
benchmarks above used). Candidate: this branch, `just refeq-corpora` (release build; the lp-eval
harnesses passed and wrote the pairs).

- **`just refeq target/refeq/logicproof-8e8c056 target/release/logicproof`**, every lp-eval
  pair: ci 111 pairs (598 comparisons), open 706 (3,798), holdout 176 (946), holdout2 652
  (3,503), holdout3 381 (2,048): **2,026 pairs, 10,893 comparisons, 0 differences** (exit
  code, stdout, stderr and written files of `impact --json`, `impact --json --mode is --rules
  --revalidation`, `impact --mode ci --no-kills`, `diff --json`, and on a share of the pairs
  `record`, `slice --witness --feeders --json`, `ir`, `ir --dump`, `ir --hashes`). No pair
  reaches the limit; `ANALYSIS_VERSION` is unchanged.
- **Extra pairs** (`--pair`, `ulimit -v 8000000`, one job, `--slice-every 0`): p200, p1500,
  SD 500 and SD 1,500 blocks (one operator changed), S-03 `LP_BENCH_REPS=4`: 27 comparisons,
  identical except the two intended ones: `impact --mode is` on p1500 and on SD 1,500 blocks
  (`gen_sd.py` is also a call chain: FB *b* calls FB *b−4*), where the old binary aborts
  ("memory allocation … failed", exit −6) and the new one refuses (exit 2). In a first run with
  three jobs and a larger `ulimit`, the memory cgroup killed the old binary on those two
  inputs at 13.8 GB, and killed `slice --witness --feeders --json` of S-03
  `LP_BENCH_REPS=4` too; that slice run aborts identically in both binaries under
  `ulimit -v 8000000` (45.9 / 46.6 s, 7,720 MiB peak each), so it is an existing limit of
  `slice --witness --feeders`, not a change (not investigated further here).
- **`ir --dump` and `ir --hashes`**, old vs new, stdout, stderr and exit code byte-identical:
  SD 3,000 blocks (2,285,851 / 334,293 bytes), SD 6,000 (4,585,401 / 669,728), SD 3,000 all
  namespaced (3,243,522 / 353,603), SD 6,000 all namespaced (6,504,284 / 708,353), p1500
  (2,428,950 / 133,850).
- `impact --json` on SD 500 and 1,500 blocks: byte-identical (Part 2 table).
- Unit and property tests: lp-graph, lp-slice (`tests/size_limit.rs`, property
  `size_limit_refuses_or_changes_nothing`), lp-impact (`size_limit_tests.rs`), lp-model
  (`a_front_layer_answers_like_one`, `with_folded_key` against brute force), lp-sd
  (`scope_tests`), lp-lower (`clash_test_equals_the_old_clash_set`), lp-cli (EN/DE messages).
  Deliberate mutations caught (and reverted): four in the front layer, a stale folded index,
  swapped layer order in lp-sd, a clash test forced to `false`.

## Consequences

- An input whose `is` graph would pass 5,000,000 counted nodes no longer kills the process:
  `ci+refine` (default) keeps `ci` results with a note; `--mode is` stops with a message.
  Inputs below the limit give byte-identical output.
- A `ci` graph over the limit is refused in every mode. S-03 at the PRD's reference size
  counts 0.9 M in `ci`; the p-shape reaches the limit in `ci` at 3,000 files (measured above),
  where the old binary still completed at 6.4 GB.
- Some inputs that completed before (between 5 M counted nodes and the memory ceiling) are
  refused now (p450 `is`, p3000 `ci`); their results do not change, they are not produced.
- The limit bounds a count, not memory (≈ 1.1 to ≈ 5 KiB per counted node measured): a
  machine with less memory than NFR-003's 8 GB, or a shape like S-03 at about twice
  `LP_BENCH_REPS=10`, can still run out below the limit.
- SD projects of 6,000 blocks ingest in about 2 s instead of about 2.5 minutes.

## Open questions

1. The default: 5,000,000 (proposed) or 6,000,000 (lets p450 `is` and p3000 `ci` complete,
   less headroom)? And should `analysis.max_counted_nodes` (and `analysis.is_clone_budget`)
   be settable by the user (CLI flag or project configuration)? Today both are fixed
   defaults in the code.
2. Should the server get its own refusal code (`analysis.too_large`) instead of
   `analysis.internal`? That is a job-protocol change (lp-spool) and a web UI string.
3. Option B (fewer `is` roots) would remove the cause on chain shapes; it changes results and
   needs a soundness argument and eval runs. Worth a separate ADR if real projects show deep
   unscheduled chains.
4. Real-project call depths and the memory per counted node on real projects are UNVERIFIED.

## Lead decisions (2026-12-18)

1. **Accepted.** The limit replaces an out-of-memory abort with a deterministic refusal, and
   in `ci+refine` (the default and the server's mode) a refused `is` graph keeps the `ci`
   results, which over-approximate the `is` slice (AN-03): nothing becomes "not affected"
   through the limit. The lead reviewed `Builder::check_size`, the `is_refused` path in
   lp-impact and `NameTable::layered` in lp-sd, and noted the per-file scope test against a
   verbatim copy of the old function. The agent's G-23 note was renumbered **G-24** at merge
   (G-23 is the ADR-0058 element expansion).
2. **Default stays 5,000,000** (Q1). 6,000,000 would admit two SYNTHETIC shapes that need
   about 6.4 GB, with less headroom under NFR-003 (8 GB). The count is not a memory bound
   (1.1 to 5 KiB per counted node measured), so a higher default buys little certainty.
3. **The limit must become settable before pilots** (Q1, second part). A `ci` graph over the
   limit gives no result at all, and real-project call depths are UNVERIFIED (Q4). A follow-up
   (ADR-0060 reserved) adds a CLI option and a server setting. The value is recorded in
   the evidence whenever it is not the default, so the same inputs and settings still give the
   same result. `is_clone_budget` goes the same way.
4. **The server gets its own refusal code** (Q2), `analysis.too-large`, with an EN/DE message in
   the web app that names the setting; in the same follow-up.
5. **Option B is not built** (Q3). It changes results; it needs its own ADR if pilot projects
   show deep unscheduled chains.
6. **Lead verification at merge (`f052bb6`)** against the pre-merge tip `6e04a9d` (which
   already has `lp-analysis/7`): `just refeq` over all lp-eval pairs, 2,026 pairs and 10,893
   comparisons, **0 differences**; `just ci`, `just test-pg`, `just e2e` and `just e2e-pg`
   results are in `docs/STATUS.md`.
7. **Not investigated:** `slice --witness --feeders --json` on S-03 (reps 4) aborts at
   7.7 GB under an 8 GB limit in both the old and the new binary. Recorded as a follow-up.
