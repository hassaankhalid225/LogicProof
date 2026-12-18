# ADR-0061: One incompleteness contributor per variable-index access; feeder trace written entry by entry

- **Status:** Accepted with lead decisions (2026-12-18; see the end)
- **Date:** 2026-12-18
- **Deciders:** lead; proposed by the ADR-0061 agent
- **Related:** ADR-0058 (F-1 element expansion, lead decision 4: impact JSON 18.9 → 24.7 MB);
  ADR-0059 (lead decision 7: `slice --witness --feeders --json` aborts on S-03); ADR-0024
  condition 3a (say once why a result is unknown); `crates/lp-slice/DESIGN_NOTES.md` S-10,
  S-14, S-15; `crates/lp-graph/DESIGN_NOTES.md` G-23; `crates/lp-impact/DESIGN_NOTES.md`
  IM-17, IM-22, IM-30; `crates/lp-cli/DESIGN_NOTES.md` CLI-10; user guides
  `analysis-coverage.md`, `large-projects.md`

## Context

1. **Contributors per element.** ADR-0058 expands every access of a variable-index location
   `W = arr[*]` to the element locations (*pieces*) the program uses, and flags every edge of a
   piece `W(variable-index)` with the piece as the edge's location (lp-graph G-23). The
   incompleteness summary (lp-slice S-10) lists one contributor per op, reason and location,
   so an op that writes `arr[#k]` became one contributor for `arr[*]` plus one per element.
   On the SYNTHETIC S-03 benchmark (2,000 POUs, `LP_BENCH_REPS=4`) the impact JSON grew from
   18.9 to 24.7 MB with unchanged verdicts and counts: 43,904 of its 47,824 contributors are
   variable-index entries, 6,664 groups of six (`a[*]`, `a[0]` … `a[4]`) at one op of one
   function and version.
2. **Feeder trace memory.** `slice --witness --feeders --json` on S-03 (reps 4) aborted at
   7.7 GB under `ulimit -v 8000000` in both the old and the new binary of ADR-0059.
3. **Comment mismatch.** lp-model comments cite "LM-23" for "every lowered unit held once";
   the design note is LM-21 (there is no LM-23).

Constraints: verdicts, counts and every reason a reviewer reads stay; output deterministic and
canonical; an analysis-output change bumps `ANALYSIS_VERSION`; results of commands that do not
change stay byte-identical.

## Decision

### 1. Elements grouped under their variable-index location (`lp-analysis/8`)

`ScanDg::pieces()` keeps the `W → pieces` map lp-graph already computes (derived, not in the
dump or digest). In `Incompleteness` (lp-slice S-15), a `W(variable-index)` edge whose location
is a piece `C`, attributed to node `at`, is listed under `W` when `at` itself accesses `W` on
the edge's side:

- an op, branch or parameter node: `at` is in `defs_of(W)` when it is the edge's source, or in
  `uses_of(W)` when it is the edge's target (the expansion added the piece access to that
  same step node);
- a linkage node `Ai/Ao(C)` of a call: the linkage node of `W` exists at the same call and in
  the same direction.

The contributor then has `location = W` and a new member `elements`: every such piece whose
flagged edge is in the node set, in location order (frame-free `Location` order, so `a[2]`
comes before `a[10]`; ties by display form). A piece owned by several `W` (nested selectors:
`a[*]` and `a[*].x` both own `a[3].x`) goes to the first owner the node accesses in display
order. A piece the op accesses by itself on that side keeps its own location and no elements:
`"ARR".a[2] := …` (its edge into another op's piece use is flagged and attributed to its
source), and the write of `"ARR".a[5] := "ARR".a[#k]` (that step uses `W` but does not define
it, so it gets a group for its read and a contributor `"ARR".a[5]` for its write).

- **What stays.** Contributors are still keyed by kind, reason, op, location, unit, source and
  `writes_top`; `counts` (distinct ops per kind), `top`, the headline, every verdict, rule,
  qualifier and path are unchanged. Every element that was listed is still listed, either as
  a contributor or inside one (property test, refeq classification below). JSON `elements` is
  written only on grouped contributors, so every other contributor keeps its bytes.
- **Where it shows.** Impact JSON `incompleteness` (IM-17), slice JSON (project summary and per
  slice), the text line `[variable-index] Main n1/op0 variable-index "ARR".a[*] (2 elements:
  "ARR".a[3], "ARR".a[10]) @main.scl:3:3` (`Contributor::render_line`, used by `slice` and the
  impact `why widened` block; the 20-line cap of IM-22 now covers more ops), and the web app's
  "Incomplete evidence" box: the location, then a disclosure "2 elements reached" / "2 Elemente
  erreicht" listing the elements (native `details`/`summary`, keyboard operable, no colour
  meaning). The report HTML and lp-report renderers do not show contributors (unchanged).
- **Per-element detail.** Kept in full in `elements`; no option is needed. The traceability
  graph (IM-23) does not use contributors and is unchanged apart from its embedded hashes.
- **Version.** `ANALYSIS_VERSION = lp-analysis/8`: the hashed impact and slice JSON change for
  the same inputs.

### 2. Feeder trace written entry by entry (no result change)

Cause, measured with `getrusage` (old binary, `slice --feeders --json`, reps 1, fewer modules):

| modules | output | peak RSS | CPU |
|---:|---:|---:|---:|
| 200 | 159 MB | 1,036 MiB | 3.3 s |
| 500 | 342 MB | 2,226 MiB | 6.9 s |
| 1,000 | 643 MB | 4,185 MiB | 13.2 s |
| 1,954 (S-03 reps 1) | — | abort at 7,285 MiB | 20.8 s |
| 1,954 (S-03 reps 2) | — | abort at 7,751 MiB | 34.0 s |

Linear growth, about 6.5 × the output: the CLI held the whole `FeederTrace` (105 boundary
entries, each with every upstream writer and its full witness path), then its `Value` tree,
then the output string. Slices without `--feeders` need 55–184 MiB on the same inputs. It is an
inefficiency, not inherent: lp-slice `Feeders::new(g)` computes only the AN-02 reasons and the
boundary list; `Feeders::entries(g)` yields each entry on demand in trace order; lp-cli writes
it (canonical JSON of `FeederEntry::to_value`, or its text) and drops it (S-14, CLI-10).
`trace(g)` is `Feeders` collected, so the trace is unchanged.

The output size itself is inherent to the trace's form (one witness path per writer): S-03 reps
4 gives **5.5 GB** of JSON. Bounding it would change results; see open question 1.

### 3. LM-23 → LM-21

The comments in lp-model (`model.rs`, `alias.rs`, `link.rs`) and lp-intake (`ingest.rs`,
two tests) now cite LM-21. Comments only.

## Upgrade note (pattern of ADR-0054 decision 4)

An analysis made before `lp-analysis/8` that is still waiting for its approval cannot be
approved after the upgrade: the approval re-runs the analysis, the record hash binds the
analysis version, and the server answers `409 inputs.changed` ("create a new change
analysis"). Approved records stay valid and verifiable (verification checks the record's own
bindings and signature, not the running version). The result cache keys include the analysis
version (lp-pipeline), so cached `/7` results are not reused.

## Tests

- lp-slice unit property `grouping_elements_loses_nothing`: 64 node sets per mode (`ci`, `is`)
  of a SYNTHETIC program with block, callee and call-linkage accesses, a plain element write
  and a struct array; the grouped summary against the per-element one (the collector with
  grouping off): every per-element contributor is present as itself, as a group's `W` or as
  an element, every element comes from a per-element contributor of the same op and reason,
  `top`/counts/headline equal, output sorted and unique, at least two locations grouped.
- lp-slice `tests/incomplete.rs` `elements_of_a_variable_index_access_are_one_contributor`:
  exact contributors for a block write, a callee write, the call's linkage, a plain element
  write, a step with a variable-index read and a plain element write (two contributors), and
  a reader with plain and variable-index reads of one array (one group); element order
  `a[2], a[3], a[5], a[10]`; `elements` only on the five groups in JSON; the
  same text in `ci`, `is` and `ci+refine`.
- Mutations (reverted): grouping off fails the property; the owner check removed (every piece
  grouped) fails the integration test (the plain write is grouped).
- lp-cli `streamed_feeder_text_equals_the_collected_trace` (new) and
  `streamed_json_equals_the_collected_document` (existing): streamed bytes equal the collected
  trace's JSON and text.
- Web: `AnalysisPage.test.tsx` "lists a variable-index contributor once, with the elements it
  reaches" in EN and DE.
- Version pins re-blessed: lp-diff and lp-impact determinism, press trace (hash and both
  golden files), lp-pack golden pack, lp-report goldens. Each old pin still held with
  `ANALYSIS_VERSION` set back to `lp-analysis/7` (checked before re-pinning), so only the
  version string and the hashes over it differ there.
- `tools/refeq/groupeq.py` with unit tests `tools/refeq/tests/test_groupeq.py` (below).

## Evidence

Base `69c77f4` (`lp-analysis/7`). "Old" = `just refeq-ref 69c77f4`, "new" = this change, release
builds, run back to back under `ulimit -v 8000000`; the machine was shared with two other
agents, so CPU times are noisy.

**S-03 impact** (`impact --json --no-cache --rules --revalidation`, twice each):

| | old | new |
|---|---:|---:|
| JSON bytes | 24,701,179 | 18,055,015 |
| contributors (all functions, both versions) | 47,824 | 11,956 |
| variable-index contributors | 43,904 | 8,036 |
| `incompleteness` members, bytes | 9,714,550 | 3,068,386 |
| CPU (user+sys) | 87.7 / 79.3 s | 83.3 / 82.7 s |
| peak RSS | 2,163 / 2,164 MiB | 2,171 / 2,171 MiB |
| verdicts | 49 unknown, 1 affected | identical (50 functions compared one by one) |

The pre-ADR-0058 size was 18.9 MB (ADR-0058 lead decision 4, measured on the build before
that merge); the new output is 0.8 MB below it. Why it is smaller and not equal was not
investigated (ADR-0058 also changed graph edges, so the contributor sets of the two builds
differ in more than the grouping). `impact --json` without rules: 24,690,053 → 18,043,889 bytes.
`impact --mode ci --no-kills` (text): same size (3,444,040 bytes), differences only in the
version line and two hashes (the `why widened` lines are identical).
`diff --json`: version and hash only. Peak RSS +7 MiB (the `W → pieces` map and the owner map).

**S-03 slice** (`slice --register … --witness --feeders --json`): old aborts (ADR-0059: reps 4
at 7,720 MiB; here reps 1 and 2 at 7,285 / 7,751 MiB); new completes on reps 4 in 160.9 s CPU
at **1,168 MiB** peak, 5,534,321,248 bytes, canonical, sha256 `9e84c58a…7360` (built before the
version bump, so with `lp-analysis/7` in it). Byte-identical old/new where the old binary
completes (streaming build without the version bump, JSON and text): 200 modules JSON
186,499,497 B (1,036 → 55 MiB) and text 171,535,376 B (574 → 55 MiB); 1,000 modules JSON
747,782,543 B (4,185 → 184 MiB, 17.6 / 17.3 s) and text 687,918,284 B (2,289 → 184 MiB).

**lp-eval pairs** (`tools/refeq/groupeq.py`, the `refeq` command list: 2,026 pairs, every pair
`impact --json`, `impact --json --mode is --rules --revalidation`, `impact --mode ci
--no-kills`, `diff --json`; every 4th `record` + `report --format html`; every 2nd `slice
--witness --feeders --json`; every 8th `ir`, `ir --dump`, `ir --hashes`), 22,293 outputs:

| output | class | count |
|---|---|---:|
| every stderr (all commands) | identical | 10,386 |
| `ir --dump`, `ir --hashes` stdout | identical | 508 |
| `ir` stdout | version string only | 254 |
| `report.html` | identical | 507 |
| `diff --json` | version + diff hash | 2,026 |
| `impact --json` | version + hashes | 1,953 |
| `impact --json` | version + hashes + grouping | 73 |
| `impact --json --mode is --rules --revalidation` | version + hashes | 1,953 |
| `impact --json --mode is --rules --revalidation` | version + hashes + grouping | 73 |
| `impact --mode ci --no-kills` text | version + hashes | 1,942 |
| `impact --mode ci --no-kills` text | version + hashes + `why widened` lines | 84 |
| `record.json` (DSSE payload decoded) | version + hashes | 507 |
| `report.json` | version + hashes | 486 |
| `report.json` | version + hashes + grouping | 21 |
| `record` stdout | version + hashes | 507 |
| `slice` JSON | version | 756 |
| `slice` JSON | version + grouping | 257 |
| unexplained | — | **0** |

Class names follow `groupeq.py` (`version+hashes+grouping` is written "version + hashes +
grouping"; for `slice` JSON, which has no hash members, "version + grouping"). "grouping" means:
the reference's contributors, regrouped with the grouping the candidate
declares, equal the candidate's exactly (nothing lost or added; `top`, `counts` and every other
member equal). Verdict, rule, qualifiers, path and per-version `top`/counts of all 10,690
safety-function results compared one by one: 0 differences. The `why widened` text check
requires each block's headline line to be equal. lp-eval's own tests pass with the new binary
(`just refeq-corpora`). The plain `just refeq` over the same pairs reports
10,893 comparisons, 9,878 differences (exit 1, as expected after a version bump): every
comparison whose output carries the analysis version or a hash over it differs; the 1,015
without a difference are `ir --dump` and `ir --hashes` (508) and the second half of the 507
`record`/`report` comparisons (refeq counts two per record and reports one difference). The
classification above covers every one of them.

## Consequences

- Reports are shorter where code uses variable array indices; a reviewer sees each
  variable-index write or read once with the elements it reaches.
- The JSON `incompleteness` contributor gets an optional member `elements` (schema names
  unchanged: `logicproof.impact/1`, the slice output has no schema id). Readers that ignore
  unknown members are unaffected; the web app shows it.
- `slice --feeders` no longer needs memory in proportion to its output; its output on large
  projects is still very large.
- Pending `/7` analyses must be re-run before approval (upgrade note).

## Open questions

1. **Feeder trace size.** 5.5 GB of JSON for S-03 is not usable by a person. Options: one
   witness per writer *unit* (or per boundary), witnesses only with `--witness` in JSON too,
   or a cap with a count of the omitted paths. Each changes results (and should be versioned);
   not done here.
2. **Attribution in two corner cases.** (a) A piece owned by two expanded locations that the
   same step accesses (for example `a[i].x := a[j].y` with a plain `a[3]` elsewhere) is listed
   under the first owner in display order only. (b) A flagged edge into a step that reads `arr[3]`
   both plainly and through `arr[#j]` (piece `arr[3]`) is grouped under `W`, because that step
   uses `W`, even where the same value also reaches the plain read. In both cases nothing is lost (the element is listed at the same op), but the
   attribution is a choice.
3. **German strings.** `sf-incomplete-elements` (DE "… Element erreicht" / "… Elemente
   erreicht") is a draft for the native-speaker review (ADR-0048); the review workbook CSV is
   not regenerated here (another agent works on it).

## Not done

- No bound on the feeder trace output (open question 1).
- No `just e2e-pg` / `just test-pg` run (server code is unchanged).

## Lead decisions (2026-12-18)

1. **Accepted, including `lp-analysis/8`.** The lead reviewed the grouping in lp-slice
   (`owner_at`: an element is listed under `W` only where the same node accesses `W` on the same
   side; plain element accesses keep their own entry) and the oracle property test against the
   per-element collector. Grouping changes how contributors are listed, never a verdict, count,
   rule or path.
2. **Q1 (feeder trace size): not now.** The streaming fix removes the abort without changing
   results. Bounding the output changes results; it needs its own versioned decision once a
   pilot reviewer actually uses `--feeders` on a large project.
3. **Q2 (attribution corner cases): accepted as specified.** Nothing is lost (the element is
   listed at the same op); the rule is deterministic and documented in S-15.
4. **Q3:** the German review CSV was regenerated by the lead after the merge (1,797 rows; the
   new `sf-incomplete-elements` row is a draft for the native-speaker review).
5. **Lead verification at merge (`897726d`)** with a reference binary the lead built from
   `c18b959` (`lp-analysis/7`): `tools/refeq/groupeq.py` over 2,026 pairs and 22,293 outputs,
   **0 unexplained differences**; every difference is the version string, derived hashes,
   contributor grouping (73 `impact --json`, 73 `impact --mode is`, 21 `report.json`, 257
   slice outputs) or the matching `why widened` text lines (84); 10,690 safety-function results
   compared one by one, **0 with a verdict or count difference**. `just ci` 1312 Rust (+16
   ignored) + 155 web; `just test-pg` 134/134; `just e2e` 45 (+5 skipped); `just e2e-pg` 45
   (+5 skipped).
