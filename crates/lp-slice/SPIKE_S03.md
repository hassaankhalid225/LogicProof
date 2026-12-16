# Spike S-03: cross-scan, cross-task slicing at scale — result

Spike definition: `docs/architecture/RISK_REDUCTION_PLAN.md` §4 S-03. This file lives in
`crates/lp-slice/` because `docs/` was outside the M4 task; the lead may move it.
Date of the runs: 2026-12-16. Everything below is measured on **synthetic projects written
by the same author as the analysis**; that bias is the first limitation (§6).

## 1. Verdict

| Exit criterion (RISK_REDUCTION_PLAN S-03) | Result | Status |
|---|---|---|
| 2,000-POU project: parse → slices for 50 SFs in < 5 min and ≤ 8 GB, with ≥ 2 min headroom | 2,000 POUs / 65k ops: **64 s, 1.9 GB** (26 s without the `Top` flood). 2,000 POUs / 159k ops (the §k reference op count): **204 s, 4.7 GB** — inside both limits, but headroom 96 s instead of ≥ 120 s | met at 65k ops; at 159k ops headroom short by 24 s → plan in §5 |
| recall ≥ 95 % on seeded paths | **100 %** (505/505 SF–element pairs at scale; 122/122 in each small variant) | met (synthetic, §6) |
| FP rate measured and ≤ 20 %, or main FP sources identified with a sound mitigation | "affected" (Q-07 definition): `ci` 71.4 %, `is` and `ci+refine` **0 %**. "unknown": 0–100 % depending on widening sources; sources identified (§4) | met for `ci+refine`; unknown-tier flood open (§4) |
| chosen instance strategy recorded in ANALYSIS_SPEC.md | `ci+refine` (ADR-0021 D-08) with canonical merged storage in `ci`; recorded in `crates/lp-graph/DESIGN_NOTES.md` G-10/G-16 and here | recorded here; **ANALYSIS_SPEC.md update left to the lead** (docs/ off-limits) |
| shortest evidence path < 1 s per finding | worst Dijkstra tree per SF 0.31 s (65k ops) / 0.81 s (159k ops); one path extraction ≤ 5 ms | met (0.81 s is close to the limit at 159k ops) |

**Update 2026-12-16 (M5 part B, §7):** after profiling and fixes the 159k-op run takes
**96.5 s** (headroom 203.5 s ≥ 120 s), peak 4.7 GB; 65k ops 34.6 s. Recall and FP unchanged.

**Recommendation:** pass S-03 for the 65k-op scale with the stated limits, and treat the
159k-op numbers (204 s, 4.7 GB: inside 5 min and 8 GB, headroom 96 s instead of 120 s) as
the input for the M5 performance work in §5.

## 2. Method

- **Generator** (`tests/synth/mod.rs`, in-repo stand-in for `tools/corpus-gen` v0): `modules`
  FCs called from three cyclic OBs (`Main`, `Cyc1`, `Cyc2`), 40 shared FB types (latch + TON)
  with 4–10 instances per module, one shared FC with one call per module, one F-runtime group
  (OB `CycF` → F-FB `F_Main` in SIMATIC SD text) that writes `Q_SF_i` from standard data,
  50 seeded safety chains (input → module in `Main` → FB instance in `Cyc1` → shared FC and a
  seal-in latch in `Cyc2` → F-FB → output; every tenth chain also through a constant array
  index), decoy logic in every module (shares FB types, the FC, OBs and DBs with the chains;
  no true dependence on any SF), variable-index writes into the chains' array (index starts
  out of range and is never written: closed-world ground truth) and calls of a missing block.
  "POU" counts code blocks (OBs, FBs, FCs; DBs excluded). All tags are plain tag-table tags.
- **Ground truth** is by construction (element classes `on_path`, `neutral`,
  `widening_induced`, EVALUATION_PLAN.md mutation classes). `on_path` pairs: chain
  statements, the FB type bodies a chain instantiates, the shared FC body, the F network.
- **Proxy for "flagged":** a labelled statement is flagged for an SF when one of its ops is in
  the SF's slice: "affected" if reached on the `unwidened` tier or better, "unknown" if only
  on the `all` tier (DESIGN_NOTES S-03). This approximates the M5 verdict for a one-statement
  mutation of that element; diff and verdict rules (§f, §g) are not implemented yet.
- **Runs:** `cargo test -p lp-slice --release --test eval -- --ignored --nocapture`
  (`scale_*`), single-threaded, in-memory sources (no disk I/O), on a 4-core Intel Xeon
  container with 16 GB RAM — **not** the (undefined) reference laptop. Timing via
  `Instant` in the test harness only; peak memory = `VmHWM` of the test process. The small
  evaluation (`seeded_paths_recall_and_false_positives_small`) runs in normal CI.

## 3. Performance

| Project | ops | ci graph nodes / edges | is graph nodes / edges | ingest | ci graph | 50 slices (`ci+refine`) | total | peak RSS |
|---|---|---|---|---|---|---|---|---|
| 200 POUs (180 modules) | 6.3k | 94k / 208k | 110k / 210k | 0.7 s | 0.25 s | 3.9 s | 4.9 s | 0.33 GB |
| 2,000 POUs, 4 decoy blocks/module | 65k | 1.01M / 2.41M | 1.10M / 2.11M | 6.5 s | 9.4 s | 48.2 s | **64.1 s** | **1.9 GB** |
| same, no missing-block calls | 65k | 0.87M / 1.65M | 1.10M / 1.70M | 6.5 s | 9.1 s | 10.7 s | **26.3 s** | 1.9 GB |
| 2,000 POUs, 10 decoy blocks/module | 159k | 2.49M / 5.96M | 2.72M / 5.21M | 27.1 s | 45.1 s | 131.9 s | **204.0 s** | **4.7 GB** |

Witness paths: one multi-source Dijkstra per SF gives the shortest path (§g.5) to every
reached node. Worst tree: 0.31 s (65k ops), 0.81 s (159k ops); one path extraction ≤ 5 ms.
A finding needs one tree (shared by all findings of that SF) and one extraction.

Observations:
- The slice phase dominates when one unresolved call floods every slice through `Top`
  (§4): each of the 50 slices then covers the whole graph, twice (`ci` tiers, then `is`).
- Ingest (parse + lower + link, outside lp-graph/lp-slice) grows faster than linearly
  (6.5 s → 27.1 s for 2.4× ops; ci graph 9.4 s → 45.1 s, also superlinear). Reported to the lead; not analysed here.
- Fixes found by the scale runs (all keep soundness, see lp-graph DESIGN_NOTES G-09, G-10):
  IR-19 alias globals linked at every call site (574k nodes at 200 POUs), merged instance
  storage never killed (quadratic def→use), concrete instance members overlapping `InstT(F)`
  (12.7M edges at 159k ops before canonicalisation), witnesses rendered for every
  writability-unknown source (7.4 GB peak), `ci+refine` building two full reports. Before
  these fixes the 159k-op run took 298 s and 7.9 GB.

## 4. Recall and false positives

Small project (70 POUs, 60 modules, 12 SFs, 122 on-path pairs, 420 neutral elements), per
widening variant and mode:

| Variant | mode | recall | neutral "affected" | neutral "any" (incl. unknown) | widening-induced flagged |
|---|---|---|---|---|---|
| no widening | ci | 100 % | 71.4 % | 71.4 % | – |
| no widening | is / ci+refine | 100 % | **0 %** | **0 %** | – |
| variable index (4 writes) | ci+refine | 100 % | 0 % | 24.8 % | 4/4 |
| missing blocks (3 calls) | ci+refine | 100 % | 0 % | 100 % | 3/3 |
| both | ci+refine | 100 % | 0 % | 100 % | 7/7 |

At 2,000 POUs / 65k ops (`ci+refine`): recall 505/505; neutral "affected" 0/54,712; "any"
100 % with ~20 missing-block calls, 1.9 % (1,014/54,712) without them.

**FP sources (S-03 method step 5):**
1. **Context merging in `ci`** (shared FC call sites, FB types with many instances): 71 % of
   neutral elements "affected" in plain `ci`. `ci+refine` removes all of it here; refinement
   triggered for 50/50 SFs; AN-03 held in every run (0 failures).
2. **`Top` from an unresolved call** (missing block): one such call reads and writes `Top`,
   so every slice reaches every op on the `all` tier → every neutral element "unknown". Sound
   by §d.5/§d.6; mitigation needs facts (an agent- or user-confirmed interface-only contract
   for missing/opaque blocks, S-04) or an "incomplete project" stop before slicing (A-09).
3. **Variable-index writes** (AN-05): every element may be written, so the writer and its
   upstream closure become "unknown" for every SF that reads the array (24.8 % small, 1.9 %
   at scale). Mitigation: range facts for index variables; not in M4.
4. **Cross-task preemption edges (A-01):** not separately measured — the decoys never read
   chain data, so X edges add no false positive in this generator. Needs a generator
   variant with shared non-safety data read across tasks.

`unknown` is never counted as a false positive in Q-07 (EVALUATION_PLAN.md: "flagged as
affected"); it is still a usability cost, and source 2 is the one to watch in pilots.

## 5. Plan for the 159k-op headroom (M5)

1. One pass for all criteria with `k`-bit vectors over the condensation (ANALYSIS_SPEC §k)
   instead of 4 tier BFS runs per criterion and mode; compute tiers with one bucketed pass.
2. Short-circuit flooded slices: when the `Top` hubs are reached on the `all` tier, report
   "unknown (Top)" for the remainder instead of walking the whole graph per criterion.
3. Refine per criterion only on the sub-graph reachable in `ci` (the `is` graph is now built
   whole once).
4. Ingest: profile lp-intake/lp-lower/lp-model link (superlinear above).
5. Graph build: profile the superlinear part (45 s at 159k ops vs 9.4 s at 65k).
6. Memory: the two graphs dominate; keep reports streaming (the evaluation keeps only line
   sets per SF; `logicproof slice` still collects all reports before printing).

## 6. Limits of these numbers

- Same author for generator, ground truth and analysis: the generator only exercises what
  the author thought of. EVALUATION_PLAN.md's independent corpus and hold-out set are the
  real test.
- SCL and SIMATIC SD text only: no LAD/FBD (SimaticML), no STL, no Rockwell.
- One device, three cyclic OBs and one F-runtime group; no interrupts, no startup logic in
  the generated projects (startup and restart edges are covered by oracle tests only).
- No HMI/communication facts: every global is "writability unknown" (`Ext` everywhere); no
  F-I/O channel facts.
- Closed-world ground truth for variable indices (§2).
- The "flagged" proxy is slice membership, not the M5 verdict.
- One run per configuration on a shared container; no repeat statistics. The 200-POU row was
  measured one optimisation earlier (`ci+refine` then built two reports per SF).

## 7. M5 part B: profile, fixes and new numbers (2026-12-16)

ADR-0024 condition 4 (≥ 120 s headroom at 159k ops). Same container and method as §2
(4-core Intel Xeon, 15 GB RAM visible, release build, single-threaded, in-memory sources,
`VmHWM` of the test process). **Each number is a single run** on a shared container; no
repeat statistics. Command: `cargo test -p lp-slice --release --test eval -- --ignored
--nocapture <test>`.

**Profile.** No `perf` in the container; stack samples were taken with `gdb` attached to the
running test (poor man's profiler, a few dozen samples per phase). Findings:
- *ci graph:* almost all samples in the IR-19 alias linkage (lp-graph G-09): for every call
  site of the shared FC, every alias global of the callee was tested against every actual
  (quadratic in call sites × bound globals).
- *ingest:* linear scans of the global scope by SIK (`Scopes::by_sik`), and copying the
  member list of a global DB into a struct type on every member access.
- *slices:* four tier runs per criterion and mode, `ci+refine` slicing `ci` and `is` again for
  the report, a full Dijkstra per SF, and `OpRef`/SIK clones and string compares per node.

**Fixes** (all keep outputs byte-identical: ingest, `ci`/`is` graph, feeder and report digests
of three generated variants compared before/after each commit, in all three modes; the
reports differ only by the new `incompleteness` member, S-10):

| Step (commit subject) | ingest | ci graph | 50 slices | total |
|---|---|---|---|---|
| baseline today (HEAD `58c868f`) | 27.17 s | 45.80 s | 134.00 s | 206.97 s |
| `perf(graph)`: alias linkage through a per-callee root index | — | 7.66 s | — | — |
| `perf(lower)`: SIK index for global symbols, borrowed members | 20.8 s | — | — | — |
| `perf(lower)`: plain global DBs typed by SIK | 6.75 s | — | — | — |
| `perf(slice)`: one-pass tiers, targeted witness search, no repeated slicing | 6.95 s | 8.34 s | 90.78 s | 106.07 s |
| `perf(slice)`: integer op keys, graph-side widened/hub bit sets | 6.75 s | 7.72 s | 80.91 s | 95.38 s |
| final (adds the incompleteness summary per slice) | **6.80 s** | **7.55 s** | **82.16 s** | **96.50 s** |

("—": phase not re-measured at that step; the intermediate ingest and graph numbers come from
a timing-only test that was not committed.)

**Final numbers:**

| Project | ops | ingest | ci graph | 50 slices (`ci+refine`) | total | before (§3) | peak RSS |
|---|---|---|---|---|---|---|---|
| 2,000 POUs, 4 decoy blocks/module | 65k | 2.80 s | 2.92 s | 28.88 s | **34.6 s** | 64.1 s | 1.9 GB |
| 2,000 POUs, 10 decoy blocks/module | 159k | 6.80 s | 7.55 s | 82.16 s | **96.5 s** | 204.0 s (206.97 s today) | **4.7 GB** (4,711,812 KiB) |

Headroom at 159k ops: 300 − 96.5 = **203.5 s** (target ≥ 120 s). Graph sizes are unchanged
(ci 2,486,313 nodes / 5,963,552 edges; is 2,718,394 / 5,213,349). Witnesses (harness,
159k): 50 trees + 45.3M op paths 82.4 s; worst tree 0.72 s; worst single path 4.7 ms.

**Recall / FP unchanged:** 159k ops `ci+refine`: recall 505/505, neutral "affected"
0/136,780, "any" 136,780/136,780 (missing-block flood, §4), widening-induced 59/59,
refinement triggered 50, AN-03 failures 0. 65k ops: 505/505, 0/54,712, 54,712/54,712, 59/59.
The small evaluation gives exactly the §4 table (recall 122/122 in every variant and mode).

**Memory** did not go down: the peak is the two graphs (3.46 GB `VmHWM` after ingest and
the `ci` build, then `is`) plus the evaluation harness. Under the 8 GB bound; not worked on.

**§5 plan, status:** (1) bucketed one-pass tiers done; the all-criteria `k`-bit pass not
done (not needed for the bound, and it would complicate per-criterion witnesses). (2)
short-circuiting flooded slices not done: the report lists every element, and the flood is
now explained once per slice and per project (lp-slice S-10) instead. (3) not done. (4), (5)
done (above). (6) `logicproof slice` now streams reports; the graphs still dominate memory.

**Remaining slice cost** is the flood: with the missing-block calls each of the 50 slices
still covers both graphs (≈ 1.6 s per SF). Without facts about missing blocks (§4 source 2)
this is the sound cost.
