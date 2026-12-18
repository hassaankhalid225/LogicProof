# ADR-0058: analysis coverage part 2 — SQR, MUX and ENO from vendor pages; one unprovable index write (F-1)

- **Status:** Proposed (wave-4 analysis-coverage agent, 2026-12-18; for the lead)
- **Date:** 2026-12-18
- **Deciders:** lead; proposed by the analysis-coverage agent
- **Related:** ADR-0054 (catalogue 2026.12.4, `lp-analysis/5`); ADR-0057 (holdout3 fixes,
  `lp-analysis/6`); `crates/lp-eval/RESULTS_HOLDOUT3.md` (F-1, HST-053…057);
  INSTRUCTION_SEMANTICS §3.6, §5; lp-lower L-09, L-19; lp-graph G-*; ANALYSIS_SPEC §b.4, §b.6

## Context

After ADR-0057 the holdout3 unexpected-unknown rate was 7.4 % (99/1340 pairs) against a
target of ≤ 5 %. Two causes were named: unresolved `MUX`/`SQR`/`ENO => …` calls (the HST
family, HST-053…057, 12 pairs) and F-1 (one write `arr[#k]` with an unprovable index joins
every element of `arr` through `arr[*]`). The frozen labels and corpus are not edited here.

## Decision

### 1. Catalogue 2026.12.5: `SQR`, `MUX` and the `EN`/`ENO` pins (from vendor pages)

All pages accessed 2026-12-18 (URLs in the catalogue entries and INSTRUCTION_SEMANTICS §5
[VEN-SQR], [VEN-MUX], [VEN-LAD-ENO], [VEN-DEMUX]).

- **`siemens.sqr`** (E-VEN / S-VEN): the SCL page gives one floating-point input and the
  square as function value; the LAD page lists `EN`/`ENO`. Pure call, result ← input.
- **`siemens.mux`** (E-VEN / S-VEN): pins `K`, `IN0`… (variadic), `INELSE`, function value,
  `EN`/`ENO`; result ← `K`, every `IN`, `INELSE`. The SCL page (EN and DE text) also says:
  "If a tag with a valid data type is specified at the input parameters and the K parameter
  has a negative integer, the value of the tag is changed." / "Wenn Sie an den
  Eingangsparametern eine Variable mit gültigem Datentyp angeben und der Parameter K eine
  negative Ganzzahl hat, dann wird der Wert der Variable verändert." The page does not say
  which tag or what value. A pure call cannot express that write, so `lp-lower` lowers `MUX`
  as a pure call **only** when `K` cannot be negative: an integer literal ≥ 0, or a plain
  resolved operand (names and members, no index, no widening) of type `USInt`/`UInt`/
  `UDInt`/`ULInt`. Anything else (a signed `Int`, an expression, an unknown name, no `K`)
  stays an unresolved call (Top) with an Info diagnostic `lower.pure-call-unresolved` that
  says why. For the index-range facts (L-19) `MUX` arguments always count as written.
- **`EN`/`ENO` pins** on `siemens.abs`, `sqrt`, `sqr`, `min`, `max`, `limit`, `sel`, `mux`
  (status `documented`): each LAD page lists `EN` (Input, BOOL) and `ENO` (Output, BOOL) and the
  conditions for ENO 0. A dependence row `ENO ← EN + every input` is added. The exact ENO value
  is not modelled.
- **`ENO => x` lowering** (L-09): on a pure function whose entry has a documented `ENO` output
  pin, `ENO => x` is lowered as the pure value plus one `Assign` of `x` before the statement
  that uses the value. The `Assign`'s value is `Opaque{eno:<catalogue id>}` over every argument
  and `Read(x)`; the `Read(x)` covers "x keeps its value". So a change of any argument reaches
  readers of `x`, and a change of `x`'s old value too. Any other output argument, or `ENO` on a
  function without a documented `ENO` pin (the conversions, `INT_TO_REAL(…, ENO => x)`), stays
  an unresolved call.
- **`DEMUX` is not catalogued.** Its SCL page was read: it writes outputs (`OUT0 …`,
  `OUTELSE`), and a note says implicit conversion can change outputs that are not selected.
  That is not precise enough for exact dependence rows, so `DEMUX` stays unknown.

UNVERIFIED (no public page found): that SCL accepts `ENO => x` on these standard functions
(no SCL page on the EN/ENO mechanism for S7-1200/1500 was found); the exact ENO value; which
tag a negative `K` changes. These do not affect soundness: the lowering is a dependence
over-approximation and keeps the old value.

### 2. `ANALYSIS_VERSION` = `lp-analysis/7`

Item 1 changes lowered ops, `unit.sem`, diff records and verdicts for the same input files.
Stored `/6` results are re-derived, never compared.

## Upgrade note (pattern of ADR-0054 decision 4)

An analysis made before `lp-analysis/7` that is still waiting for its approval cannot be
approved after the upgrade: the approval re-runs the analysis, the record hash binds the
analysis version, and the server answers `409 inputs.changed` ("create a new change
analysis"). Approved records stay valid and verifiable (verification checks the record's own
bindings and signature, not the running version).
