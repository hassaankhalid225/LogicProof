# ADR-0022: M1 gate (IR + ST/SCL parser)

- **Status:** Accepted
- **Date:** 2026-12-15
- **Deciders:** lead engineer, under the founder's delegation of gate decisions
- **Related:** RISK_REDUCTION_PLAN §6 (M1 criteria), EVALUATION_PLAN, ADR-0003, ADR-0021

## Evidence against the M1 criteria

| Criterion | Result | Evidence |
|---|---|---|
| ST/SCL parsed into the IR with source locations | Met | `lp-st` (lossless CST + AST), `lp-lower` (provenance = artefact SHA-256 + byte span → line:col on every op), `logicproof ir` |
| ≥ 95% of corpus ST/SCL files parse | Met for the parse step on public code: 470/470 in-scope files (97.9% when 12 files judged invalid count as failures) | `crates/lp-st/COVERAGE.md` |
| Golden tests | Met | `lp-st` (20 fixtures), `lp-ir` (hashes checked by an independent Python script), `lp-lower` (25 snapshots) |
| Fuzzing clean ≥ 30 min | Met for `st_parser`: 3,638,681 runs in 1,811 s, no crash (lead run). `st_lower`: 631 s clean after one fixed crash | fuzz logs (local); `fuzz/fuzz_targets/` |
| Quality gates | Met: 207 tests, clippy pedantic `-D warnings`, fmt, cargo-deny | lead re-run after each merge |

## Caveats (not hidden by the "met" verdicts)
1. No native TIA safety-program export has been parsed yet. The SCL set is 134 public files, mostly hobby or tool-test code. The scope boundary was set during triage.
2. Several SCL grammar and vendor-semantics facts are `UNVERIFIED` (`crates/lp-st/SPIKE_S02.md`, `crates/lp-lower/DESIGN_NOTES.md`). They must be checked against the Siemens SCL reference and pilot exports before M4 acceptance.
3. The IR task model and safety flags exist as types, but no frontend fills them yet (that needs SimaticML/SD, M2).
4. GitHub Actions CI has not been observed running yet; all gates were run locally.

## Decision
M1 passes. Proceed to M2 (SimaticML LAD/FBD with spike S-01, SIMATIC SD reader, F-system instruction catalogue), keeping caveats 1–2 as open acceptance conditions for M4.

## Options considered
- **A. Pass and start M2 (chosen):** the remaining risk is real-export variance, which M2 work and concierge pilots reduce faster than polishing ST alone.
- B. Hold M1 until a pilot supplies native exports: blocks engineering on sales timing.
- C. Extend ST to CODESYS OOP/CONFIGURATION first: not on the Siemens-first path (ADR-0001).
