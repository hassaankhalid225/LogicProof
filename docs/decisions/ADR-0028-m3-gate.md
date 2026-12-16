# ADR-0028: M3 gate (Rockwell Studio 5000 L5X)

- **Status:** Accepted, with open conditions
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation of gate decisions (ADR-0021)
- **Related:** master prompt §8 (M3), PRD (L5X parse coverage ≥ 90 %), research/02 (L5X), ADR-0022/0023
  (Siemens counterparts), `crates/lp-l5x/DESIGN_NOTES.md` (L5-01..L5-18), `crates/lp-l5x/M3_VERIFICATION.md`,
  `crates/lp-model/DESIGN_NOTES.md` (LM-19), INSTRUCTION_SEMANTICS §3.6, OPEN_QUESTIONS L-43..L-45

## Evidence

| Criterion | Result |
|---|---|
| L5X read into LPIR | `lp-l5x` with the hardened lp-xml reader (no DOCTYPE/entities): controller, UDTs, AOIs, controller/program tags (aliases, `Class`, constants, external access), module tags, programs, routines, tasks; RLL rungs folded into the same graph equations as LAD; ST through an lp-st adapter; FBD/SFC opaque with digest; source-protected (`EncodedData`) content opaque and never decoded (ground rule 6). Content-based detection in lp-intake; `.L5K` → unsupported-format diagnostic. |
| **Parse coverage ≥ 90 %** | **98.9 %**: 562 of 568 in-scope public files (42 MIT/Apache/BSD repositories, 582 files pinned by commit + SHA-256, not committed; 14 hostile files rejected as expected). 9,961 rungs (9 opaque), 239 ST routines (0 blocking). **Lead re-ran** the ignored coverage test on the downloaded samples: identical numbers. Remaining 6: 5 deliberately broken/`BST/NXB/BND` rungs, 1 invalid UTF-8. |
| Semantics checked | 15 public rungs (V01–V15) + 9 synthetic (S01–S09) asserted exactly. Not independent predictions (dump first, then checked by hand). **Lead hand-checked** V03, V05, V06, V09, V11, V13, V14 against the rung text: branches = OR, series = AND, OTL/OTU = latch/unlatch with hold, alias rewrite to the module tag, ONS/OSR as edge with storage bit, arithmetic as dependence-only opaque — all consistent. |
| End to end | `inventory`, `ir`, `safety boundary`, `slice`, `impact` on the synthetic GuardLogix-style fixture: a safety-routine rung change → SF-1 affected; an AOI logic change → SF-2 affected via the AOI instance tag. |
| Robustness | Fuzz `l5x_reader`: found missing provenance on program-body calls and AOI summary ops (fixed, regression test); then 631 s / 126k runs clean; added to CI fuzz smoke. |
| Quality gates (lead) | `just ci` after merge: 647 Rust tests (+8 ignored), fmt, clippy `-D warnings`, determinism, cargo-deny, web checks. |

## Decision

**M3 passes.** Coverage is well above target and the semantics checked so far are consistent.
As for M2, the evidence is public samples plus synthetic fixtures, not our own vendor exports.

## Open conditions and decisions

1. **No Rockwell manual could be fetched** (1756-RM003 etc.: HTTP 403). Instruction semantics
   beyond what public samples show stay `UNVERIFIED`; the founder obtains the manuals manually
   (L-45) before Rockwell pilots.
2. **GuardLogix isolation** (standard code must not write safety tags): lp-safety must flag
   such writes the same way it flags standard writes to Siemens F-DBs (RC-03) — follow-up
   before Rockwell pilots. Alias targets must be used by lp-safety.
3. `BST/NXB/BND` branch syntax is not read (no cited source); safety-instruction operand
   directions (ESTOP, DCS, ROUT) are conservative read+write; parallel-leg scan order, OSR/ONS
   details, MCR as jump and the unit of `Rate` are `UNVERIFIED`.
4. Exploded/multi-file L5X layouts produce duplicate diagnostics for the same tag.
5. No Studio 5000 licence for our own exports (analogous to L-42).
6. Licence questions on three sample sources: L-43..L-45.
7. INSTRUCTION_SEMANTICS §3.6 gains the catalogue 2026.12.2 rows (done with this ADR).
