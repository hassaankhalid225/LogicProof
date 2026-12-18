# lp-pipeline design notes (M7, EV-08)

One implementation of the analysis pipeline for every front end: `lp-cli` (`impact`,
`record`, the re-run in `verify`) and `lp-server` (and later `lp-analyzer`). Before this crate
the same steps existed three times; any drift would have made `logicproof verify` disagree
with a server record.

## Steps

`ingest(source, hints)` (lp-intake + lp-safety model) → `Pair::new(old, new)` (lp-diff
change set) → `analyse(pair, register, vendor, options)`: optional vendor-compare
reconciliation (lp-impact `reconcile`, run first; its established-unchanged set feeds impact
as before), impact (lp-impact + lp-slice, options `ci+refine` and kills by default),
revalidation scope → `Analysis`. `Analysis::result_value(scope)` is the canonical JSON of
`impact --json [--revalidation]` (member order and content unchanged), `report_bytes()` the
impact report bound by a record, `binding(&BoundFiles)` the `lp_evidence::Binding` (schema 1,
or schema 2 with a vendor-compare list, lp-evidence EV-17) after `Binding::check`.

## Byte identity (checked when the crate was introduced)

Before/after comparison on the press fixture (scratch, not committed): `diff` (text, JSON),
`impact` text and JSON plain, `--revalidation`, `--vendor-compare` (two lists),
`--mode ci --no-kills`, exit codes, the signed record from `record` (same key, inputs and
time) and its report, and `verify` output were byte-identical. The only intended difference:
`impact --vendor-compare` text now ends with a note that the reconciliation is not bound as
evidence. The server result equals `impact --json --revalidation` (without the trailing
newline). Pinned hashes, the lp-eval `ci_subset`, the CLI≡server test and the record
determinism tests pass unchanged.

## Traceability graphs in the result document (2026-12-16, FR-055, ADR-0039)

`result_value` always adds `trace` (lp-impact IM-23, IM-24; schema `logicproof.trace/2` since
ADR-0045, `logicproof.trace/1` before; bound to `impact_hash`) and `trace_hash`. This is additive: the impact report, `impact_hash`,
`report_bytes()`, the binding and every record are unchanged (no `ANALYSIS_VERSION` bump), and
`verify` does not compare result documents. The CLI≡server identity still holds because both
call `result_value`. lp-server serves one function's graph from the stored result
(`GET …/analyses/{aid}/trace/{sf}`); a result stored before this change has no `trace` member
and the endpoint answers 404 `trace.not-available` (re-run the analysis).
With `/2` (ADR-0045) the S-03 output at 600 modules fell from 247.6 MB to 6.05 MB; the
result-cache key holds `trace_schema`, so entries written with `/1` are recomputed once.

## Result cache keys (2026-12-16, ADR-0042)

`ingest` is now `walk` (read the folder into an `Inventory`, once) followed by
`ingest_inventory`; a test checks that the two give the same project. Callers that cache
(`logicproof diff`/`impact`, `lp-analyzer`) walk first, hash the canonical inventory into the
cache key, and analyse that same inventory, so the key covers exactly the bytes analysed.
`incr::key` lists every version that shapes a result (including the executable's SHA-256);
see `crates/lp-incr/DESIGN_NOTES.md` IN-02. Output is unchanged.

## Graph size settings (2026-12-18, ADR-0060)

`Options::limits` (`AnalysisLimits`, re-exported from lp-evidence) feeds
`GraphOptions::max_counted_nodes` and `is_clone_budget` through `Options::graph()` /
`graph_options(kills, limits)`, the one place every caller (CLI, analyzer) builds its graph
options. The binding records `limits.non_default()`, so a default run is byte-identical.
`PipelineError::too_large` keeps a size refusal apart from internal errors (ADR-0059); the
analyzer maps it to `analysis.too-large`.

## Not here

Analysis behaviour itself (lp-diff, lp-impact, lp-slice, lp-graph, lp-lower, lp-model):
this crate only wires those crates together and must not change their results.
