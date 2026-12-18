# Changelog

All notable changes to LogicProof are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Analysis coverage (ADR-0054, analysis version `lp-analysis/5`, catalogue `2026.12.4`):
  vendor-documented IEC counters (`CTU`/`CTD`/`CTUD` and typed instances), `TONR`, IEC
  timer/counter data blocks called as `"Db".CTU(…)`, set/reset-dominant `SR`/`RS`, and the
  standard functions `ABS`, `SQRT`, `MIN`, `MAX`, `LIMIT`, `SEL` (status levels `E-VEN`/`S-VEN`,
  every entry with its vendor URL); range facts for variable array indices (provable ranges
  become guarded element accesses, explained by `lower.index-range`; anything unproven widens
  as before); hints schema `logicproof.model-hints/2` with `external_access.entries`
  (channel `hmi`/`opc-ua`/`communication`/`other` and source; shown as RC-01 evidence; schema
  `/1` still accepted; JSON Schema in `schemas/hints/`); research note on the S7-GRAPH export
  format (`docs/research/10-s7-graph-export.md`; GRAPH stays opaque).
- Cargo workspace with every planned crate as a documented skeleton (ARCHITECTURE §21),
  pinned toolchain (Rust 1.97.0), workspace lints (clippy pedantic, panic-freedom and
  determinism bans), rustfmt and `deny.toml` (licence allow-list, advisories, bans, sources).
- `lp-xml`: hardened streaming XML reader on quick-xml (ADR-0004): DOCTYPE rejected,
  predefined entities only, size/depth/element/attribute/text limits, UTF-8 only, corrupted
  namespace detection, byte offsets and line/column index; malicious-input and property tests.
- `lp-canon`: RFC 8785 canonical JSON without floats, plain SHA-256 and domain-separated
  semantic hashes for all IR_SPEC §11 kinds (incl. `record`, `audit.entry`); known-answer,
  RFC-vector and property tests; determinism vectors with a committed golden file.
- `lp-ir`: LPIR types (SIK/NID identity, explicit unknown facts, provenance, task model,
  safety flags, opaque markers), semantic and presentation canonical forms, and IR_SPEC §11
  semantic hashes; golden hashes cross-checked by an independent Python script; property tests.
- `lp-st`: ST/SCL lexer (logos) and lossless parser (rowan) with typed AST, error recovery,
  stable diagnostic codes and tighten-only resource limits; golden, pathological and
  round-trip property tests; `st_parser` fuzz target (S-02 decision in ADR-0003).
- `lp-lower` / `lp-model`: ST/SCL AST → LPIR lowering (units, declarations, CFG bodies, calls with
  pin bindings, def/use with conservative widening, provenance on every op, opaque ops for
  unsupported or broken input); minimal per-file symbol scope; `st_lower` fuzz target.
- `logicproof ir <file>` CLI: canonical semantic JSON, dump or unit hashes; deterministic, offline.
- `lp-st`: parse-coverage tool (`examples/coverage.rs`) and `COVERAGE.md`; SCL compound
  assignments and other coverage fixes.
- `tools/concierge/`: M0 throw-away, stdlib-only Python scripts for concierge pilots.
- `lp-server`: axum skeleton with `GET /healthz`, loopback default bind, no outbound network.
- `apps/web`: React + TypeScript + Vite SPA with design tokens, Fluent EN/DE i18n, Biome,
  strict typecheck and Vitest; npm licence check.
- `justfile` task runner, pre-commit hook, cargo-fuzz targets (`xml_reader`, `canon_json`, `st_parser`),
  GitHub Actions CI (Linux + Windows, determinism, cargo-deny, web, fuzz smoke).
- Placeholder proprietary `LICENSE` (pending legal review, L-01).
- SCL / SIMATIC SD `NAMESPACE` blocks (single level): parsed by `lp-st`, lowered with
  namespaced unit and type keys and a conservative lookup (`lp-lower` L-17), read by `lp-sd`
  (SD-18). Ambiguous names stay unresolved with a `lower.ambiguous-namespace` warning.
- Fuzz smoke CI also runs `st_lower` and `sd_reader`.
- `lp-incr` result cache (ADR-0042): `logicproof diff`/`impact` answer an exact repeat from
  a persistent, content-addressed cache (`--cache <dir>`, `--no-cache`, `--cache-max-mib`;
  `logicproof cache stats|verify|clear`); lp-server keeps one per project
  (`analyzer.cache_mib`, default 2048 MiB) inside the analyzer sandbox. Output byte-identical
  to a cold run (differential tests); the approval re-run, `record` and `verify` never use it.

### Changed
- Smaller analysis output (ADR-0061, analysis version `lp-analysis/8`): the "why unknown" list
  (`incompleteness` in the impact and slice JSON, the web app's "Incomplete evidence" box and
  the text `why widened` block) names a write or read with a variable array index once, with
  the array elements its paths reach (`"D".arr[*] (2 elements: "D".arr[1], "D".arr[4])`, JSON
  member `elements`), instead of one entry per element. Verdicts and counts are unchanged; the
  synthetic 2,000-block impact JSON shrinks from 24.7 to 18.1 MB. Analyses made before `/8`
  and still waiting for approval answer `409 inputs.changed`. `slice --feeders` writes the
  feeder trace entry by entry: the same bytes with memory for one entry instead of about six
  times the whole trace (the synthetic 2,000-block benchmark completes at 1.2 GB instead of
  aborting at 7.7 GB; its output is 5.5 GB).
- Analysis coverage part 2 (ADR-0058, analysis version `lp-analysis/7`, catalogue
  `2026.12.5`): `SQR` and `MUX` from the vendor help pages (`MUX` precise only when its
  selector cannot be negative: the vendor help says a negative `K` changes an input tag), and
  documented `EN`/`ENO` pins of the standard functions; `ENO => x` on such a function is now
  the function value plus a write of `x` that depends on every argument and the old `x`
  (before: an unresolved call, so every reader was *unknown*). `DEMUX` stays unknown. One
  write with an unprovable array index (`"D".arr[#k]`) no longer joins every element of the
  array (holdout3 F-1): a change of a writer of `arr[4]` no longer makes a reader of `arr[1]`
  *unknown*; the unprovable write itself still reaches every element (widened, *unknown*).
  Analyses made before `/7` and still waiting for approval answer `409 inputs.changed`.
- holdout3 fixes (ADR-0057, analysis version `lp-analysis/6`): a changed width of a declared
  IEC counter/timer instance type (`CTU_INT` -> `CTU_SINT`) or counter/timer data block type
  (`IEC_COUNTER` -> `IEC_SCOUNTER`) is now a change that reaches the functions reading the
  instance or block (before: no change, or an unmapped seed, and *not affected*); a semantic
  change that cannot be placed in the graph gives *unknown* (rule `unmapped`), never *not
  affected*; code that may run only through an unresolved call is no longer seeded as a whole
  and no longer makes the task "Safety (inferred)" (class *unknown*, `may-call-unknown-code`);
  the RC-01 hop text for a tag declared in the hints says `(writable: hints external_access)`.
  Analyses made before `/6` and still waiting for approval answer `409 inputs.changed`.
- A standard function called with an output argument (`MAX(…, ENO => x)`) is lowered as an
  unresolved call (widened) instead of a pure call that dropped the write to `x` (ADR-0054).
- `lp-catalog` 2026.12.1: `F_TRIG` is E-OBS / S-RES and precise (Part, pins `CLK`/`Q` and system
  type observed in one public native FBD V21 export; INSTRUCTION_SEMANTICS §3.2, §4.1). Catalogue
  hash and the `catalogue_ids` lowering golden change accordingly.
