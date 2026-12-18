# ADR-0060: Settable graph size limit and its own server refusal code

- **Status:** Accepted with lead decisions (2026-12-18; see the end)
- **Date:** 2026-12-18
- **Deciders:** lead; proposed by the ADR-0060 agent
- **Related:** ADR-0059 (counted-node limit; lead decisions 3 and 4 reserve this ADR);
  ANALYSIS_SPEC AN-04 (clone budget), AN-04a (graph size limit); ADR-0029 (analyzer
  worker), ADR-0034 (approval re-run, `inputs.changed`), ADR-0042 (result cache);
  `crates/lp-graph/DESIGN_NOTES.md` G-25, `crates/lp-impact/DESIGN_NOTES.md` IM-29,
  `crates/lp-evidence/DESIGN_NOTES.md` EV-28, `crates/lp-analyzer/DESIGN_NOTES.md` AZ-13,
  `crates/lp-cli/DESIGN_NOTES.md` CLI-09, `crates/lp-report/DESIGN_NOTES.md` RP-13,
  `services/api/DESIGN_NOTES.md` API-24; user guide `docs/user-guide/large-projects.md`;
  operator guide `deploy/README.md` § Graph size settings

## Context

ADR-0059 bounds every graph by `analysis.max_counted_nodes` (default 5,000,000) and keeps the
AN-04 clone budget `analysis.is_clone_budget` (default 5,000,000). Both were fixed in the
code. A `ci` graph over the limit gives no result at all, and real-project call depths are
UNVERIFIED (ADR-0059 Q4). The lead decided that the limit must become settable before pilots,
with the value recorded in the evidence whenever it is not the default, and that the server
gets its own refusal code `analysis.too-large` instead of `analysis.internal` (ADR-0059 lead
decisions 3 and 4).

Constraints: same inputs and settings give the same bytes (D-03); default runs must stay
byte-identical (no `ANALYSIS_VERSION` bump, shown with `just refeq`); every signed or hashed
schema that changes is versioned and old verifiers keep working.

## Decision

1. **Two settings, one type.** `lp_evidence::AnalysisLimits { max_counted_nodes,
   is_clone_budget }` (re-exported by lp-pipeline) with `DEFAULT_*` = 5,000,000 each and the
   allowed range **1,000 to 100,000,000** (`MIN`, `MAX`, `check()`). `lp_pipeline::Options`
   carries it; `graph_options(kills, limits)` is the one place graph options are made, for
   the CLI and the analyzer alike.
2. **Command line.** `--max-graph-nodes <n>` and `--is-clone-budget <n>` on every command that
   builds a graph: `impact`, `record`, `slice`, `rules check`. `verify` re-runs with the values
   recorded in the record. Values are digits only (no sign, separators or exponent); 0,
   values outside the range and an option given twice are usage errors (exit 2) with an EN/DE
   message that names the option, the value and the range. Help texts (EN/DE) list both
   options with default and range; the graph-too-large messages end with "the limit can be
   raised with --max-graph-nodes".
3. **Server.** Config section `analysis` (`max_counted_nodes`, `is_clone_budget`;
   `deny_unknown_fields`, defaults as above). The server refuses to start with a value outside
   the range, naming the key. **Server-wide only.** A per-project override would fit the data
   model (projects are JSON documents) but needs an admin route, an audit action, a web form,
   and rules for queued jobs, cached results and pending approvals when it changes; deferred
   (open question 1).
4. **Evidence.** A value other than the default is part of the analysis input and is named
   wherever the result is used as evidence; with the defaults nothing changes:

   | Where | Form with other values | With the defaults |
   |---|---|---|
   | Impact report (JSON) | member `limits {is_clone_budget, max_counted_nodes}`; schema stays `logicproof.impact/1` (optional member, as `rules` and `unchanged_status`) | absent |
   | Impact report (text, HTML) | line "Graph size settings (not the defaults): …"; HTML section A row `report-field-limits` | absent |
   | `slice`, `rules check` output | JSON member `limits`, text line "graph limits …" | absent |
   | Signed record | **`logicproof.record-binding/4`**: schema 3 with `rules` optional, plus required `options.max_counted_nodes` and `options.is_clone_budget`; `verify` adds a `limits` check | schema 1, 2 or 3 byte for byte |
   | Analyzer job | **`logicproof.analyzer-job/2`** with member `limits` | `analyzer-job/1` byte for byte |
   | Result cache keys | extra `limits` input (CLI `cli.impact/1`, analyzer `analyzer.job/1`) | unchanged keys |
   | Server audit `import` entry | detail `limits` | absent |
   | Release pack EP-06 summary | `limits` | absent |

   A binding with `limits` equal to the defaults is refused (`check()`): one value, one form.
   Parsing does not range-check, so a record signed by a later build with a wider range still
   verifies. Old verifiers refuse binding schema 4 and job schema 2 as unknown instead of
   misreading them; records 1–3 and jobs /1 verify and run as before.
5. **Approval.** The server's approval re-runs the analysis with the current settings. Before
   the re-run, `settings_unchanged` compares the settings stored with the analysis
   (`impact.limits`, default when absent) with the current ones; a difference is
   **`409 inputs.changed`** with a detail naming both values ("the analysis settings changed
   after the analysis was run …; create a new change analysis"). The re-run would give
   another record hash anyway; the check names the reason. Approvals already given are not
   withdrawn (their signed record names the settings they ran with).
6. **Refusal code.** A graph over `analysis.max_counted_nodes` in the analyzer
   (`PipelineError::too_large`) ends the job with exit 3 and the refusal code
   **`analysis.too-large`** (lp-spool `REFUSAL_CODES`), detail = the CLI message text.
   lp-server treats it as an input-class error (422: the project, not the server). The web
   app shows it as an alert (EN/DE) that names `analysis.max_counted_nodes` and the two ways
   on: a smaller folder, or an administrator raising the setting if the server has the
   memory. `inputs.changed` now also mentions changed analysis settings. OpenAPI catalogue
   updated.
7. **No `ANALYSIS_VERSION` bump.** Default results are unchanged (refeq below). A non-default
   `max_counted_nodes` never changes a result it lets through (the check only reads); a
   non-default `is_clone_budget` can (AN-04 fallback), which is why both are recorded rather
   than only the one that refuses.

### Why these bounds

- **Minimum 1,000.** The SYNTHETIC press project of the server tests, with its hints file,
  counts 227 nodes; without hints and with a SYNTHETIC 1,500-statement FC added, about 1,530
  (measured while writing the tests). Below 1,000 even small test projects are refused, so a
  smaller value is taken to be a typing error (for example a missing `000`). 0 would refuse
  every graph.
- **Maximum 100,000,000** = 20 × the default. At the 1.1 to 5 KiB per counted node that
  ADR-0059 measured on SYNTHETIC shapes, 100 M counted nodes need about 110 GB to 500 GB
  (ESTIMATE, linear extrapolation, not run), against NFR-003's 8 GB. A larger value would not
  be a real setting, only a way to switch the limit off; the out-of-memory abort it replaced
  would come back.
- **Digits only.** `1e6`, `5_000_000`, `-5`, `+5` are refused so that what the user typed is
  exactly the value recorded.

### Options considered

| Option | For | Against |
|---|---|---|
| A. Settings always recorded (every record schema 4) | one form | every default record changes bytes; breaks byte identity with earlier records and the refeq evidence |
| **B. Recorded only when not the default (chosen)** | default bytes unchanged; non-default runs visible | two forms per schema family (1–3 and 4) |
| C. Bump `impact/1` to `impact/2` for `limits` | explicit | lp-report, lp-pack and the server read `impact/1`; every reader changes for an optional member; precedent (`rules`, `unchanged_status`) is an optional member |
| D. Per-project server setting now | finer control | admin route, audit action, web form and change semantics; not needed to unblock pilots |
| E. A memory-based limit | matches the real constraint | non-deterministic (ADR-0059 option C) |

## Tests

- lp-evidence `tests/tamper.rs`: schema 4 round trip, every signed field of a schema 4 record
  tamper-evident, schema 4 members refused in schemas 1–3 and a single limit member refused.
- lp-impact `size_limit_tests::only_settings_other_than_the_defaults_are_named_in_the_report`.
- lp-report `non_default_graph_limits_are_shown` (golden reports unchanged).
- lp-spool `limits_need_schema_2_and_valid_values`.
- lp-analyzer `tests/spool.rs`
  `graph_limits_travel_in_the_job_and_a_too_large_graph_has_its_own_code`: SYNTHETIC press
  project plus an uncalled FC with 1,500 assignments, no hints: refused at 1,000 with
  `analysis.too-large` (exit 3), passing at 6,000,000 with job /2 and binding /4, a mismatched
  job refused by `read_output`, 0 refused as `job.invalid`.
- lp-cli `limits::tests` (parsing and bounds, EN/DE messages) and `tests/evidence_cli.rs`
  `graph_size_settings_are_bound_and_a_too_large_graph_is_refused`: the same SYNTHETIC FC;
  `record`, `slice` and `rules check` refused at 1,000 (exit 2, message names the option);
  `record` with the defaults given explicitly gives the same record and report bytes as
  without; at 6,000,000 / 4,000,000 schema 4, `limits` in the report, same verdicts, `verify`
  passes and names the values; `impact`, `slice` and `rules check` JSON with and without.
  Help golden files re-blessed (EN/DE) for the new options.
- lp-server `config::tests::analysis_section`; `tests/api.rs`
  `graph_size_settings_are_recorded_and_a_too_large_graph_is_refused` (file store): refused
  without hints with `analysis.too-large`, nothing stored or audited; with hints the result,
  the `import` audit entry and (after approval) the schema 4 record name the settings;
  after a restart with the defaults the approval is `409 inputs.changed`, after a restart with
  the original values it succeeds. `tests/openapi.rs` checks the catalogue.
- Web: `admin.test.tsx` "names the graph size setting when the project is too large"
  (alert role, names the setting), `App.test.tsx` code list.

## Equivalence evidence

Reference binary: `just refeq-ref ebe91e8` (the base commit of this work). Candidate: this
branch, release build (`just refeq-corpora`; the lp-eval harnesses passed and wrote the pairs).
`just refeq target/refeq/logicproof-ebe91e8 target/release/logicproof 2` under
`ulimit -v 8000000`: ci 111 pairs (598 comparisons), open 706 (3,798), holdout 176 (946),
holdout2 652 (3,503), holdout3 381 (2,048): **2,026 pairs, 10,893 comparisons,
0 differences** (exit code, stdout, stderr and written files, including `record` on a share
of the pairs). The refeq commands use no graph size option, so this shows the default path
only; the non-default path is covered by the tests above.

## Consequences

- A project over the limit can be analysed on a machine with the memory for it, by a setting
  that appears in its evidence.
- A reviewer sees from the record and report alone whether an analysis ran with other graph
  size settings.
- Server administrators who raise `max_counted_nodes` also need to raise
  `analyzer.memory_mib` and the unit's `MemoryMax=`; otherwise a large analysis is killed for
  its memory (`analysis.memory`) instead of refused for its size. The operator guide says so.
- Changing the server settings blocks the approval of pending analyses made before the
  change (409); authors re-run them.

## Open questions

1. Per-project override (option D): wanted for pilots, or is server-wide enough?
2. Should a server-wide settings change withdraw pending approvals at start-up, as a rule-set
   change does (FR-054), rather than only refusing them at approval time? Today pending
   analyses are refused at approval; approved ones stay approved.
3. Memory per counted node on real projects is UNVERIFIED (ADR-0059 Q4); the bounds rest on
   SYNTHETIC measurements.

## Lead decisions (2026-12-18)

1. **Accepted.** The lead reviewed the approval check (`limits_of`: the stored `impact.limits`
   against the server's `analysis` section before approval, `409 inputs.changed` naming both
   values), `record-binding/4` (a binding that states the defaults is refused, so the default
   path keeps schema 3 bytes) and the refusal path (`analysis.too-large`, 422, EN/DE alert
   naming `analysis.max_counted_nodes`).
2. **Server-wide setting is enough for pilots** (Q1). A concierge pilot runs one installation
   for one customer; a per-project override needs an admin route, an audit action, a web form
   and rules for running jobs. It is built only if a pilot asks for it.
3. **No withdrawal at start-up** (Q2). Refusing at approval with `409 inputs.changed` is the
   same pattern as an analysis-version upgrade: the reviewer re-runs the analysis and sees the
   new result before approving. Approved records stay valid and verifiable with their recorded
   settings.
4. **Q3 stays UNVERIFIED** until pilot projects are measured; the bounds (1,000 to
   100,000,000) are a typing-error guard, not a memory guarantee. The operator guide says to
   raise `analyzer.memory_mib` and `MemoryMax=` together with the limit.
5. **Lead verification at merge (`6331d39`)** with a reference binary the lead built from
   `ebe91e8`: `just refeq` 2,026 pairs, 10,893 comparisons, **0 differences** (default
   settings only: refeq passes no size options); `just ci` 1298 Rust (+16 ignored) + 154 web;
   `just test-pg` 123/123; `just e2e` 44/44; `just e2e-pg` 44/44.
