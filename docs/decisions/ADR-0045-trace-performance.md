# ADR-0045: Traceability graphs as shared tables (`logicproof.trace/2`) and a visible display cap

- **Status:** Proposed (trace performance agent, 2026-12-16; lead to accept)
- **Date:** 2026-12-16
- **Deciders:** lead; proposed by the trace performance agent
- **Related:** ADR-0039 (traceability graph), ADR-0029 (the server reads stored results only),
  ADR-0042 (result cache), ADR-0040 (release pack); PRD FR-055, NFR-001 (< 5 min for 2,000
  POUs), NFR-003 (≤ 8 GB); `crates/lp-impact/DESIGN_NOTES.md` IM-23, IM-24;
  `crates/lp-pipeline/DESIGN_NOTES.md`; `services/api/DESIGN_NOTES.md` API-18;
  `apps/web/DESIGN_NOTES.md` WEB-15; `schemas/trace/logicproof.trace-{1,2}.schema.json`

## Context

The S-03 benchmark (SYNTHETIC, `crates/lp-pipeline/tests/bench_gen.rs`: 50 confirmed safety
functions, one input statement of chain 0 changed, `LP_BENCH_REPS=4`) showed that
`logicproof impact --json` spends almost all of its time and output on the `trace` member
(ADR-0039). Reproduced on 2026-12-16 (release build, `rust-toolchain` 1.97.0, 4-core
Intel Xeon VM shared with other agents, load ≈ 5; wall time, CPU time and peak RSS from
`wait4` rusage):

| S-03, 600 modules, `logicproof.trace/1` | value |
|---|---|
| wall / CPU | 263.9 s / 261.9 s |
| peak RSS | 4,725 MiB |
| `impact --json` output | 247.6 MB, of which `trace` 99.3 % (impact report 1.7 MB) |
| graphs | 50 functions; ~865 elements and ~11,300 connections each, 43,250 / 563,950 in all |
| distinct elements / connections over all functions | 914 / 11,377 (≈ 50× repetition) |

Profiling (temporary timers, removed) put ~198 s of the 247 s in the trace builder: for every
function it built strings (ids, labels, keys) for every node of the slice and contracted the
slice with string-keyed maps, 3.5–4 s per function. The 49 unknown functions of the benchmark
reach almost the whole program through widened paths, so their graphs are almost the same.
At the default 2,000 POUs the incremental-analysis agent reported > 6 CPU-min and ~11 GB
(`crates/lp-incr/DESIGN_NOTES.md`); not re-measured with `/1` here.

## Requirements

1. Same safety-relevance information per function: impact affected / unknown / none with its
   basis, path steps, collapsed chains, members, notes. The change path is never collapsed
   (ADR-0039) and an unknown never becomes "not affected".
2. Verdicts V1–V5 and the rest of the result document byte-identical; only `trace` may change.
3. Bounded output; any cap deterministic and visible, never silent.
4. Readers for stored `logicproof.trace/1` results keep working.

## Options

| Option | What | Numbers (S-03) | Assessment |
|---|---|---|---|
| A. Status quo (`/1`) | One self-contained graph per function | 600 modules: 263.9 s, 4,725 MiB, 247.6 MB. 2,000 POUs: > 6 CPU-min, ~11 GB (reported, not re-measured); output ≈ 840 MB (ESTIMATE: 1,788,900 connections × ~470 bytes per connection measured at 600 modules) | Fails NFR-001 on CPU time at 2,000 POUs, and the estimated output exceeds the analyzer's default `max_output_mib` (512), so a server job would likely fail (ESTIMATE, not run) |
| **B. Shared tables (`/2`) + interned builder + display cap in the server (chosen)** | Every distinct element and connection stored once; a function lists runs of rows; the builder works on integers; the server shows at most 250 elements / 1,000 connections and says what it left out | 600 modules: 52.3 s, 1,066 MiB (after the memory fix), 6.05 MB (`trace` 4.8 MB). 2,000 POUs: 230.9 s, 3,337 MiB, 18.9 MB (`trace` 15.2 MB) | Lossless: every function expands to the byte-identical `/1` graph (property tests with the first builder as oracle). No information is dropped from the stored evidence |
| C. Cap stored per function | Keep `/1`, store at most N elements / M connections per function (evidence first) | ESTIMATE, not built: 50 × 1,000 connections × ~470 bytes ≈ 24 MB at any size; builder time unchanged unless the builder is capped too | Lossy in the stored evidence (the release pack and the JSON download would hold a cut graph); the cut depends on the cap values, so changing them changes stored results; repetition across functions stays |
| D. Lazy per function in the server | Store slices, or start an analyzer job per graph request | not built | The server must not parse or analyse programs (ADR-0029); per-request jobs make the page slow and need new store data (overlaps ADR-0044); the CLI/server identity of the result document would end |

## Decision

**B.**

1. **Format `logicproof.trace/2`** (`schemas/trace/logicproof.trace-2.schema.json`):
   - `ids`: the sorted element ids.
   - `nodes`, `edges`: every distinct `/1` element and connection once; ids replaced by
     indices into `ids`.
   - `functions[]`: the per-function members of `/1` plus `node_count`, `edge_count`, and
     `nodes` / `edges` as runs `[first, count]` into the tables.
   - Expanding the runs gives exactly the `/1` function, in `/1` order. Rows are sorted
     globally by the `/1` order key, so a function's rows form few runs.
2. **Builder** (`crates/lp-impact/src/trace/build.rs`): per (version, slice mode) one table of
   node → element and key; interned strings and descriptions; the contraction BFS on integer
   ids with generation-stamped "seen" arrays. Every map that `/1` iterated in string order is
   iterated in the same order (sorted by the strings), so contraction results (max–min level,
   kinds, via) are unchanged.
3. **Memory:** after a function's graph is built, the impact analysis drops its backward-op
   set and inputs, and the witness tree when no change reaches the function (it is read only
   for unchanged-affected paths). 600 modules: 3,565 → 1,066 MiB, identical output.
4. **Display cap in the server** (`services/api/src/trace.rs`; constants `NODE_LIMIT` 250,
   `EDGE_LIMIT` 1,000): evidence elements (affected, on the path, unchanged-affected,
   declared, changed, path steps) are always shown, even above the cap; then unknown, then
   not-impacted elements in stored order. Connections need both ends shown and are ranked
   on-path, affected, unknown, none. The response gets a `truncated` member with the totals,
   the shown counts and the hidden elements and connections per impact (affected / unknown /
   none; an unexpected value counts as unknown). The page shows a warning with these numbers
   in EN and DE and points to the JSON download, which holds the whole graph. No cap is
   applied to the stored result, the CLI output or the release pack.
5. **Versions:**
   - `TRACE_SCHEMA` becomes `logicproof.trace/2`. The server reads `/1` and `/2`; other
     values are refused (500, as before).
   - **No `ANALYSIS_VERSION` bump:** the impact report, `impact_hash`, `report_bytes()`, the
     binding and every record are byte-identical (checked on the press goldens, the
     determinism suite and the S-03 output); `trace` is not part of the impact hash.
   - `trace_hash` changes, because the `trace` document changes.
   - Result cache (ADR-0042): the key already includes `trace_schema`
     (`crates/lp-pipeline/src/incr.rs`), so cache entries written with `/1` are not found and
     are recomputed once. No manual cache clearing is needed.
   - Release packs embed the stored result bytes; new packs are smaller. Packs built from
     results stored with `/1` keep `/1`.

## Measurements (2026-12-16)

Release build, 4-core shared VM (load ≈ 5, so wall times vary by ±15 % between runs),
`logicproof impact --json` on `bench_gen` output, rusage from `wait4`.

| S-03 | `/1` (before) | `/2` | `/2` + memory fix |
|---|---|---|---|
| 600 modules, wall / CPU | 263.9 s / 261.9 s | 52.3 s | 61.6 s (load noise; same work) |
| 600 modules, peak RSS | 4,725 MiB | 3,565 MiB | 1,066 MiB |
| 600 modules, output | 247.6 MB | 6.05 MB | 6.05 MB (byte-identical) |
| 600 modules, `trace` share | 99.3 % | 80 % (4.8 MB) | 80 % |
| 600 modules, tables | — | 930 elements / 11,406 connections | same |
| 2,000 POUs (REPS=4), wall / CPU | not re-measured (> 6 CPU-min reported) | 230.4 s / 198.4 s | 230.9 s / 228.3 s |
| 2,000 POUs, peak RSS | ~11 GB reported | 11,302 MiB | 3,337 MiB |
| 2,000 POUs, output | ≈ 840 MB (ESTIMATE) | 18.9 MB | 18.9 MB (byte-identical) |
| 2,000 POUs, tables / expanded | — | 2,284 / 35,905 vs 110,950 / 1,788,900 | same |

- Time split at 600 modules (`/2`, temporary timers): reading both versions 1.8 s, the
  per-function impact loop 37.8 s, the trace builder 8.8 s. The same run without the trace
  member: 42.5 s, 3,550 MiB, 1.6 MB.
- At 2,000 POUs: versions 6.7 s, impact loop 178 s, trace builder 29.5 s (13 % of the run).
- `cmp_trace` check (scratch script): every `/2` function expands to the `/1` function of the
  first builder, and every other member of the result document is byte-identical.
- NFR-001 (< 5 min at 2,000 POUs): met with 231 s on this machine. NFR-003 (≤ 8 GB): met
  with 3.3 GB. The brief's aim "well under 2 GB" is **not** met at 2,000 POUs: the trace
  builder adds little (at 600 modules the run without `trace` had the same peak), the rest is
  the impact analysis itself (both versions' graphs, per-function slices and witness trees of
  affected functions). Not attributed further here.

## Consequences

- The stored result keeps the whole graph of every function; nothing about safety relevance
  is dropped or summarised. A reader must expand runs (the server does, so the page and the
  API answer are unchanged in shape).
- The API answer can now be a cut graph; the `truncated` member and the page warning say so.
  Evidence is never cut.
- Worst case for sharing: if functions see the same block with different impact states or
  path marks, the rows differ and are stored once per state. The size is then still bounded
  by the `/1` size and is usually far below it.
- The first builder stays in the crate as a test-only oracle (`trace/legacy.rs`,
  `#[cfg(test)]`).

## Tests

- `crates/lp-impact/src/trace/oracle_tests.rs`: press fixture in three slice modes; property
  tests over random SCL programs (missing blocks, declared inputs, unchanged functions),
  chains with collapses and protected blocks, and random S-03 projects; every function equal
  byte-for-byte to the first builder's graph, through the typed expansion and an independent
  JSON reader. Ignored scale test at S-03 600 modules (646 POUs): all 50 functions equal to
  the oracle; `trace/2` 4,440,875 bytes against 245,951,575 bytes of `/1` functions; impact
  61.3 s without the oracle and 233.2 s with it (the first builder ≈ 172 s of it).
- `crates/lp-impact/tests/trace.rs`: `/2` against its schema, expansion against the `/1`
  schema, the press golden `press-trace-v2.json`, and its expansion equal to the unchanged
  `/1` golden `press-trace.json`.
- `services/api`: `/1` and `/2` readers, damaged `/2` refused, cap keeps the evidence and
  counts what it hides; integration test with the press project; CLI ≡ server.
- `apps/web`: the truncation note in EN and DE.

## Open questions

1. Cap values (250 / 1,000) are chosen for the page's SVG and table, not measured with
   users. A reviewer of a large unknown function sees the evidence and the counts, and must
   use the JSON download for the rest.
2. Memory at 2,000 POUs (3.3 GB) is within NFR-003 and the analyzer default
   (`memory_mib` 8,192) but above the 2 GB aim; reducing it needs work in the impact
   analysis, not the trace.
3. `/1` was not re-measured at 2,000 POUs (it would take > 6 CPU-min and ~11 GB on a shared
   machine); the figures are those reported by the incremental-analysis agent.

## UNVERIFIED

- The `/1` output size at 2,000 POUs (≈ 840 MB) and that it would exceed the analyzer's
  `max_output_mib` are estimates from the per-connection size at 600 modules.
- Option C sizes are estimates; option C was not built.
- All inputs are SYNTHETIC (S-03 generator, press fixture). Real projects may share less.
