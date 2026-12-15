# ADR-0023: M2 gate (Siemens SimaticML LAD/FBD, SIMATIC SD, instruction catalogue)

- **Status:** Accepted
- **Date:** 2026-12-15
- **Deciders:** lead engineer, under the founder's delegation of gate decisions
- **Related:** master prompt §8 (M2: "hand-verified semantics on ≥ 30 representative networks; known gaps documented"), RISK_REDUCTION_PLAN S-01/S-02, ADR-0022, `crates/lp-simaticml/M2_VERIFICATION.md`

## Evidence

| Criterion | Result |
|---|---|
| Networks converted into IR dataflow | `lp-simaticml` + `lp-lower/src/graph` (S-01 folding via `lp-catalog`); `lp-sd` reads SD into `GraphL2` (L3 provisional per IR-39) |
| ≥ 30 hand-verified networks | **49 SimaticML networks**: 31 public native exports (4 repositories, Apache-2.0/MIT, pinned commits, SHA-256 per file, not committed) + 18 self-authored synthetic. Versions V15.1–V21; LAD, FBD, F_FBD, F_LAD (synthetic only). 3 SD networks checked for structure only (no semantics claimed). |
| Reproducible | `crates/lp-simaticml/tests/public_samples.json` + `fetch_public_samples.py` + ignored test. Lead re-fetched into a fresh directory: hashes match, test passes. Lead independently re-derived one public network (marzetouna `RAMP` network 2, LAD V17) from the XML: matches. |
| Known gaps documented | `M2_VERIFICATION.md`, `SPIKE_S01.md`, `lp-sd/DESIGN_NOTES.md`, INSTRUCTION_SEMANTICS §4.1 |
| Quality gates | 322 tests (+1 ignored public-sample test), clippy pedantic, fmt, cargo-deny, determinism; fuzz `simaticml_reader` 3.46M runs / 311 s, `st_lower` 472k / 311 s, `sd_reader` 63.7k / 661 s, all clean |

## Caveats (open conditions, carried forward)
1. **No vendor runtime confirmation.** Expected equations come from reading the format (research/08) and public exports; none from our own TIA exports (no licence; L-42).
2. V18–V20, F_LAD and JmpList are covered only by synthetic fixtures.
3. Open semantics questions Q-S01-1..7 (e.g. order of unwired ops, ENO behaviour, S/R on the same operand) stay UNVERIFIED and are handled conservatively.
4. SD graphical networks remain provisional opaque ops (IR-39) until a differential test against SimaticML exports of the same blocks.
5. `CTUD`/`CTD`/`TONR` and IEC standard functions (`ABS`, `LIMIT`, `MAX`, …) are not in the catalogue yet, so they widen (more "unknown" verdicts, never fewer flags).

## Decisions on open questions from the M2 work
- `TON` and `TON_TIME` share the catalogue id `siemens.ton` (same instruction; the instance-type spelling is presentation). Accepted; the equivalence is `UNVERIFIED` until checked against the STEP 7 help.
- Known-name-unverified types are Stateful + `unverified-semantics` in SCL and opaque ops in graphs. Both widen; aligning the op kind is a later clean-up.
- `F_TRIG` encoding: the V21 public export is evidence for E-OBS. Update INSTRUCTION_SEMANTICS and the catalogue (version bump) in a follow-up with the source cited.
- SD `NAMESPACE` (222 public `.s7dcl` files blocked, fail-closed) becomes a follow-up task.

## Decision
M2 passes with the caveats above. Next: M4 (safety-relevance slicing, spike S-03), starting with project linking in `lp-model` (multi-file symbol table, instance tree, call graph, task model).
