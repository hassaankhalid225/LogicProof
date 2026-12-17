# ADR-0054: Analysis coverage — vendor-documented instructions, index range facts, declared writability

- **Status:** Accepted by the lead 2026-12-17 (delegated per ADR-0021); proposed by the wave-3 analysis-coverage agent
- **Date:** 2026-12-17
- **Deciders:** lead; proposed by the analysis-coverage agent
- **Related:** `docs/STATUS.md` Next steps item 2; `docs/architecture/INSTRUCTION_SEMANTICS.md`
  (§1.2, §3.3–§3.6, §4, §5); `crates/lp-catalog/README.md` CQ-9; `crates/lp-lower/DESIGN_NOTES.md`
  L-04, L-07, L-09, L-19; `crates/lp-safety/REGISTER_FORMAT.md`; `crates/lp-rules/RULES.md`
  RC-01; `docs/research/10-s7-graph-export.md`; ANALYSIS_SPEC A-07, AN-05, CR-1, CR-6;
  ADR-0025 condition 8 (analysis version)

## Context

The evaluation sets showed no recall or false-positive problem, but real projects still get
needless **unknown** results from four documented gaps (STATUS Next steps item 2):

1. IEC counters (`CTD`, `CTUD`, typed `CTU_*`), `TONR`, IEC timer/counter data blocks and the
   standard functions (`ABS`, `MIN`, `MAX`, `LIMIT`, …) were not in the catalogue, so their
   calls were unresolved (`Top`) or widened; `SR`/`RS` dominance was `unknown`. The catalogue
   had no status level for facts read on a vendor help page.
2. Every variable array index widened the access to all elements (AN-05, L-07), even where
   the code bounds the index (`FOR i := 0 TO 3`).
3. RC-01 needs HMI/communication writability, which TIA Portal exports do not contain; the
   hints file could state "writable" but not *how* (HMI, OPC UA, other communication).
4. S7-GRAPH is opaque.

## Decision

1. **Vendor-documented catalogue entries (catalogue 2026.12.4).** New status levels `E-VEN`
   and `S-VEN` and name/pin status `documented`, for facts read on a public vendor help page.
   The validator requires a `url` source on every such entry, name or pin (fail closed). Entries
   added or raised from the Siemens TIA Portal help (V20/V21 pages, accessed 2026-12-17, listed
   in INSTRUCTION_SEMANTICS §5): `CTU` (typed variants, pins), `CTD`, `CTUD`, `IEC_*COUNTER`,
   `TON`/`TOF`/`TP` instance types, `IEC_TIMER`/`IEC_LTIMER`, `TONR`, `SR` (reset-dominant),
   `RS` (set-dominant), `ABS`, `SQRT`, `MIN`, `MAX`, `LIMIT`, `SEL`. Pages are described, never
   quoted. What a page does not state (overflow, ENO, timing details, SimaticML `Part`
   spellings) stays `UNVERIFIED` in the entry notes. No IEC 61131-3 text is used.
   Lowering follow-ups: `"Db".CTU(…)` on an `IEC_COUNTER`/`IEC_TIMER` DB is the named
   instruction with the DB as instance; a pure function called with an output argument
   (`ENO => x`) becomes an unresolved call (before, the write to `x` was silently dropped — a
   soundness fix found while adding the functions).
2. **Range facts for variable indices** (lp-lower L-19). A small forward interval analysis
   over the statement list of one text network: tracked are `VAR_TEMP` integers without
   overlay or address; facts come from constants, declared constants, assignments
   (`+ - *`, checked, no wrap-around), `FOR` bounds (constant step, loop variable and bounds
   stable in the loop, no overflow of the last increment), `IF`/`ELSIF`/`WHILE` conditions
   (`AND` of comparisons with constants) and `CASE` labels. A statement removes the facts of
   everything it may write; loops keep only loop-invariant facts; a `GOTO` or label disables
   the analysis for the network. An index with a proven interval inside the declared array
   bounds and at most 16 elements becomes one guarded element access per value (reads: an
   `Ite` chain; writes: one `Assign` per element with guard `i = k`); everything else widens
   as before. Each narrowing emits an `Info` diagnostic `lower.index-range` that states the
   facts and their lines. Declared subranges are **not** used (whether runtimes enforce them
   is UNVERIFIED).
3. **Declared writability with channel** (hints schema `logicproof.model-hints/2`).
   `external_access.entries: [{ref, channel, source?}]`, `channel ∈ {hmi, opc-ua,
   communication, other}` (`other` requires `source`). Schema `/1` files load unchanged and
   may not use `entries`. RC-01 treats entries like `writable` and adds evidence keys
   `channel` and `declared-in` (EN/DE labels). JSON Schema
   `schemas/hints/logicproof.model-hints-2.schema.json`, checked against the loader by a
   property test. No HMI/OPC UA/communication project is read; nothing is guessed. The list
   feeds RC-01 only (not the slices or verdicts, as before, SB-17).
4. **S7-GRAPH stays opaque.** The public Openness manual names the GRAPH XSD and shows
   fragments, but no public readable source documents the format fully
   (`docs/research/10-s7-graph-export.md`). Legal question on reading the installed XSD logged
   there for the lead.
5. **`ANALYSIS_VERSION` = `lp-analysis/5`.** Items 1 and 2 change lowered ops, `unit.sem` and
   results for the same input files. Stored results of `/4` are re-derived, never compared.

## Consequences

- Fewer unknowns where the code uses the instructions above or bounded indices; unknown never
  becomes "not affected": every new precise fact comes from a cited vendor page or a proof in
  the code; any doubt widens (negative and property tests in `crates/lp-lower/tests/index_range.rs`
  and the catalogue tests).
- Outputs that changed (deliberate, re-pinned): `unit.sem` of units using the instructions or
  bounded indices (lp-lower goldens `calls.scl`, `catalogue_ids.scl`, `globals.st`,
  `lp-st.scl_fb_conveyor.scl`; lp-simaticml `s01_lad.xml` SR without `catalogue-default`);
  every hash that includes the analysis version or the tool versions (lp-diff and lp-impact
  determinism pins, press-trace goldens, lp-pack golden pack, lp-report goldens via record
  bindings). The catalogue content hash and version changed (a new rule-set version for
  approvals bound to 2026.12.3, FR-054).
- Evaluation (open, holdout, holdout2; commands in `crates/lp-eval/RESULTS.md` and `RESULTS_HOLDOUT2.md`): see the table
  below. Hold-out labels were not edited.
- Hints files: writers should move to schema `/2` only when they use `entries`.
- Not done: surfacing the index-range facts in slice/impact explanations (they are in the
  unit diagnostics and `logicproof ir`); facts across networks, in LAD/FBD and L5X; `MOD`,
  `/`, bit operations; negated `ELSE` conditions; feeding declared writability into the
  feeder trace (lp-graph `ExtClass` still comes from the export only); `MUX`, `SQR`; GRAPH.

## Evaluation before / after

Run 2026-12-17 with the documented commands (`LP_EVAL_BIN=target/debug/logicproof`, debug
build). "Before" is the tree at `7b84994` (`lp-analysis/4`), "after" is this change
(`lp-analysis/5`). Hold-out labels were not edited.

| Set | Metric | Before (`/4`) | After (`/5`) |
|---|---|---|---|
| open (706 mutations) | Recall Q-06 | 100 % (403 / 403) | 100 % (403 / 403) |
| | Strict recall | 100 % | 100 % |
| | Q-07 | 0.0 % (0 / 238) | 0.0 % (0 / 238) |
| | Noise | 0 / 88 | 0 / 88 |
| | Unknown, all pairs | 0.7 % (10 / 1,412) | 0.7 % (10 / 1,412) |
| | Unexpected unknown | 0.0 % (0 / 1,379) | 0.0 % (0 / 1,379) |
| | Output fingerprint | `9c2730a4…9c48d` | `5a767cea…a8641` |
| holdout (176) | Recall Q-06 | 100 % (102 / 102) | 100 % (102 / 102) |
| | Q-07 | 0.0 % (0 / 60) | 0.0 % (0 / 60) |
| | Unexpected unknown | 0.0 % (0 / 344) | 0.0 % (0 / 344) |
| | Output fingerprint | `a69d878e…8e338` | `8e8bce3d…96b48` |
| holdout2 (652) | Recall Q-06 | 100 % (547 / 547) | 100 % (547 / 547) |
| | Strict recall | 98.9 % (541 / 547) | 98.9 % (541 / 547) |
| | Q-07 | 0.0 % (0 / 144) | 0.0 % (0 / 144) |
| | Noise failures | 1 / 59 (E-1, evaluator error) | 1 / 59 |
| | Unknown, all pairs | 4.1 % (78 / 1,899) | 4.1 % (78 / 1,899) |
| | Unexpected unknown | 3.4 % (65 / 1,885) | 3.4 % (65 / 1,885) |
| | Output fingerprint | `94afed48…9a45f` | `7c973937…e8019` |

Every report line except the output fingerprint is byte-identical before and after, and
`holdout2/pairs.tsv` (one row per mutation × SF, with the verdict) is identical: **no verdict
changed in any set**. The fingerprints change only because every output carries
`analysis_version`. The reason no unknown went away: none of the three corpora uses a variable
array index, a counter, TONR, SR/RS or the standard functions added here (checked by search
over `crates/lp-eval/corpus*` and the generators; the timers used are TON/TOF, already
modelled). The remaining unknowns are protected content (PRT), the provisional SD graphical
networks and one opaque instruction (`opaque`/`top`/`other` in the holdout2 report), which this
ADR does not touch. The gain is shown by the fixtures and tests instead (lp-lower goldens,
`crates/lp-lower/tests/index_range.rs`, `catalogue_ids.scl`), not by the corpora; a corpus
that exercises these constructs is a follow-up for the evaluator (not done here, to keep the
evaluation independent).

## Lead decisions (2026-12-17)

Lead checks before accepting:
- 16 adversarial cases of its own (`crates/lp-lower/tests/index_range_lead.rs`: facts after
  `END_IF`/`END_CASE`/`END_FOR`, stepping `WHILE`/`REPEAT`/`FOR` loops, `ELSE`/`ELSIF`, `EXIT`,
  `RETURN` guards, unknown writes, a guard on another variable): every access stays widened or
  covers every index it can take. All pass.
- Re-ran all three evaluation sets: open 403/403, Q-07 0/238, unexpected unknown 0/1379;
  holdout 102/102, 0/60, 0/344; holdout2 547/547 (strict 98.9 %), 0/144, noise 1/59, unexpected
  unknown 65/1885 (3.4 %) — the same as before the change.

Decisions:
1. `lp-analysis/5` accepted.
2. The local `SW.PlcBlocks.Graph_v4.xsd` is **not read** until counsel answers L-48; S7-GRAPH
   stays opaque.
3. SF-2 "affected" when only an uncalled `F_Old` uses a known `TON_TIME` (pre-existing) is an
   over-approximation: it can cost review time but never hides a change. Recorded as analysis
   follow-up for a precision fix with its own evaluation.
4. **Upgrade note:** an analysis made before `lp-analysis/5` that is still waiting for its
   approval cannot be approved after the upgrade: the approval re-runs the analysis, the
   record hash binds the analysis version, and the server answers `409 inputs.changed`
   ("create a new change analysis"). Approved records stay valid and verifiable. Found by the
   lead in `just test-pg` (store equivalence test, fixture made with `/4`); the test now
   accepts exactly this answer on both stores and approves an analysis made in the run.
5. Follow-ups: show range facts in slice/impact explanations; feed declared writability into the
   feeder trace; an independent evaluator writes corpus cases for counters, SR/RS, TONR,
   variable indices and declared writability (the existing corpora contain none).

## Alternatives considered

- *Use E-OBS for vendor-documented facts:* rejected; "observed in an export" and "documented
  on a help page" are different evidence and the export spelling can differ.
- *Abstract interpretation over the CFG (widening operators, fixpoints):* more precise for
  loops that change the index, but larger and harder to explain; the structured,
  loop-invariant-only analysis covers the common bounded-loop and guard patterns and every
  fact has a one-line reason.
- *Narrow without an element limit:* large arrays would multiply ops; 16 keeps the IR small
  and a wider range is rarely more informative than "any element".
- *New input file for writability instead of the hints file:* the hints file already carries
  RC-01's writability (SB-17) and is bound into records by its hash; a second file would
  split one statement in two places.
