# lp-catalog: versioned instruction catalogue

The instruction catalogue is **data, not code** (ARCHITECTURE §5, §21). It transcribes
`docs/architecture/INSTRUCTION_SEMANTICS.md` §3 (catalogue `2026.12.1-draft`) into JSON files
that this crate loads, validates, hashes and serves to lowering and analysis.

**No entry is verified against a vendor instruction manual** (INSTRUCTION_SEMANTICS §1). Every
status level below is the spec's, never upgraded. The catalogue is decision-support input; where
semantics are not known it adds dependences (widens), it never removes them.

## Files

| File | Content |
|---|---|
| `data/catalogue.json` | Manifest: `schema` (`lp-catalogue/1`), `version`, `spec`, `temps_initialized`, `files`, `notes` |
| `data/fallback.json` | `unknown` and `known-name-unverified` (§3.12) |
| `data/siemens.json` | Siemens §3.1–§3.8 (SimaticML, SIMATIC SD, SCL built-ins, system types) |
| `data/siemens-fsystem.json` | Siemens F-system instructions (§3.9) |
| `data/st-operators.json` | SCL / IEC ST operators and statements (§3.11) |
| `data/rockwell.json` | Rockwell L5X §3.1–§3.8 and safety instructions (§3.10); M3 priority |

The files are embedded at build time (`Catalogue::builtin()`); `Catalogue::from_json` loads other
data (tests, a future customer-supplied catalogue). Only serde/serde_json (already allow-listed)
are used; no new dependency.

## Entry format (INSTRUCTION_SEMANTICS §1.1)

Each data file is `{"schema": "lp-catalogue-file/1", "vendor": ..., "entries": [...]}`. An entry:

| Field | Meaning |
|---|---|
| `id` | Catalogue id, dot-separated `[a-z0-9_-]` segments (`siemens.contact`) |
| `title`, `spec_ref` | Spec row name and section (`§3.1`) |
| `vendor`, `class` | `siemens`/`rockwell`/`generic`; `instruction`, `modifier`, `attribute`, `control`, `call-form`, `operator`, `fallback`, `known-name-unverified` |
| `names` | `{dialect, name \| pattern, negated?, status}`; dialects `simaticml-part`, `simaticml-element`, `simaticml-template`, `scl-instruction`, `system-type`, `sd`, `l5x`, `st`; status `observed`/`documented`/`third-party`/`unverified` (`documented` = on a vendor help page, needs a `url` source) |
| `versions` | `{applies?, observed?}`: `applies` absent = every vendor `Version` |
| `pins` | `{name, dir, status, type?, aliases?, variadic?}`; `dir` = `in`, `out`, `inout`, `power-in`, `power-out`, `unknown`; `status: unverified` = spec `name?`; `documented` = named on a vendor help page |
| `state` | `{name, kind, status}`; `internal` (instance, edge memory) or `operand` (a written pin that keeps its value) |
| `timed`, `side_effects` | Reads `Clock`; pseudo-locations written (`fio-status-runtime-group`) |
| `dependence` | `"all-to-all"` or `{"exact": [{"out", "from": [...]}]}`; `from` names input pins, state or `$clock` |
| `semantics` | `{"formulas": [{target, guard?, value}]}` in the closed expression language, or `{"named": {kind, description}}` |
| `lowers_to` | IR construct: `expression`, `assign`, `box`, `set-reset`, `edge`, `stateful`, `pure-call`, `jump`, `jump-list`, `return`, `label`, `zone`, `call`, `no-op`, `modifier`, `attribute`, `operator`, `statement`, `opaque` |
| `edge`, `dominance` | Required exactly for `edge` / `set-reset` (`Sr` reset, `Rs` set since 2026.12.4, VB-2 partly closed; otherwise `unknown`) |
| `equiv`, `safety_op` | Usable by the equivalence check (CR-4); safety instruction (§3.9, §3.10) |
| `encoding_status`, `semantics_status` | §1.2 levels (`E-OBS`, `E-VEN`, `E-3P`, `E-UNV`; `S-VEN`, `S-RES`, `S-UNV`); absent where the spec states none. `E-VEN`/`S-VEN` and any `documented` name or pin need a `url` source (validation error otherwise, ADR-0054) |
| `treatment` | CR-6: `precise`, `coarse` (`K(entry)` flag), `widened` (`W(...)` flag) |
| `sources` | `{doc, section}` or `{url, accessed: YYYY-MM-DD}`; at least one |
| `notes` | Every `UNVERIFIED` caveat of the spec row, and transcription decisions |

**Expression language** (closed): `pin`, `prev` (the spec's `x⁻`), `group` (all `name1..nameN`
of a variadic pin, only directly inside an n-ary operator), `bool`, `not`, `and`, `or`, `xor`,
`add`, `mul`, `sub`, `div`, `cmp {op, lhs, rhs}`, `apply {fn: sin | convert, args}`.

**Named semantics kinds** (closed): see `SemanticsKind` in `src/model.rs`.

## Validation (fail closed)

Loading fails on any of:
- syntax errors, trailing data, files > 1 MiB, unknown fields or enum values, duplicate fields,
  wrong `schema`, a version that is not `YYYY.M.PATCH`, manifest/file-set mismatch;
- duplicate ids; the same name (after case folding for `scl-instruction`, `system-type`, `st`)
  in two entries; a dialect that does not belong to the entry's vendor;
- missing `unknown` / `known-name-unverified`, or either one not opaque, widened, all-to-all,
  nameless and with fresh internal state (CR-3);
- dependence or formula references to undeclared pins/state; `$clock` in an untimed entry; a
  formula that reads more than its dependence row admits;
- **CR-1**: internal state with an exact matrix;
- **CR-4**: `equiv` without S-RES Boolean formulas and E-OBS encoding (operators and the
  pin-negation modifier have no formula pins and are exempt from that part);
- **CR-6**: an S-UNV entry marked `precise`; an `unknown`/`known-name-unverified` entry not
  widened; an instruction whose encoding is E-3P/E-UNV not widened; an instruction without
  names that is not widened;
- formulas on a non-S-RES entry; safety instructions that are not timed, all-to-all and
  non-precise (§3.9, §3.10); sources without section or access date.

## Lookup and the semantics interface

- `Catalogue::lookup(&Query { dialect, name, negated, version })` never fails. Exact names (with
  the element's negated pins, then without) win over patterns. No match → the `unknown` entry
  (`Resolution::Unknown`; IR-36, FR-014). A match whose `versions.applies` does not cover the
  element's `Version` → `known-name-unverified` (`Resolution::VersionNotCovered`).
- `Entry::dependence_of(pin)` returns `DepSet::All` for any output without an exact row,
  including pins not listed (CR-2: their direction comes from the callee interface, the system
  type or wiring). `Entry::catalogue_dir(pin)` returns a direction only for observed pins
  (IR_SPEC §7.1 step 2a). `Entry::edge_flag()` gives `K(entry)` / `W(reason)`.
- `InstructionSemantics` (in `src/semantics.rs`) is the interface for `lp-lower`: `stamp`,
  `resolve`, `entry_by_id`, `system_type`, `pure_function`. `lp-lower::builtins` resolves SCL/ST
  system types and standard functions only through this interface (M2), so SCL, LAD/FBD and
  SD use the same ids (`TON`/`TON_TIME` → `siemens.ton`, `INT_TO_REAL` →
  `siemens.convert:INT_TO_REAL`). Names the spec does not list (e.g. `TOF_TIME`, `CTUD`,
  `IEC_TIMER`, `ABS`, `LIMIT`, `SQRT`) are `unknown` there and stay unresolved until the spec
  adds them with sources.

## Version and hash (FR-015, IR-35)

- `Catalogue::version()` (`2026.12.5`) and `Catalogue::content_hash()` form the
  `CatalogueStamp` every output names (`{"hash": ..., "version": ...}`).
- The hash is `HashKind::Catalogue` (`"catalogue"`, added to `lp-canon` as a proposal; not yet in
  IR_SPEC §11) over the canonical JSON of `{schema, version, spec, temps_initialized, entries}`
  with entries sorted by id. File layout, entry order and formatting do not change it; any
  content change does.
- `tests/builtin.rs` pins (version, hash): a data change without a version bump fails the test.

## How to add or change an entry

1. Change the spec first (`INSTRUCTION_SEMANTICS.md`), or record why the catalogue deviates.
2. Edit the JSON entry. Keep the spec's status levels; never set a higher level than the spec.
   Unknown facts stay `UNVERIFIED` in `notes`, with conservative pins (`status: unverified`,
   no exact rows).
3. Bump `version` in `data/catalogue.json` (`YYYY.M.PATCH`). A catalogue change is a new
   catalogue version **and a new rule-set version** (IR-35, FR-015); it invalidates approvals
   bound to the old one (FR-054).
4. Update `PINNED_VERSION`/`PINNED_HASH` in `tests/builtin.rs` and, if a status, `equiv` or the
   entry list changed, the `SPEC` table in `tests/status_levels.rs` (from the spec text).
5. Add a regression test for the changed behaviour; record the change in `CHANGELOG.md`.

Closing a verification-backlog item (INSTRUCTION_SEMANTICS §4, VB-1..VB-9), or adding an
entry from a vendor help page, sets `E-VEN`/`S-VEN` (added in 2026.12.4, ADR-0054) with the
page's `url` and access date; names and pins named on the page get status `documented`. Never
quote the page; describe only what the entry uses. Facts the page does not state stay in
`notes` as `UNVERIFIED`.

## Transcription decisions and open questions

- CQ-1: §3.4 L5X timers (`E-OBS / S-RES (IEC-like) / Logix specifics S-UNV`) and L5X `RET`
  (in the Return row as S-RES and in the subroutine row as S-UNV) are recorded as **S-UNV**.
- CQ-2: Set/reset coils (§3.1) list State `operand` with Dep `exact`, and Sr/Rs (§3.3) list a
  memory operand with Dep `exact`; CR-1 requires all-to-all for "internal state". Read here as
  operand state (a location, not internal state): exact rows kept. The `out?` pin of S/R coils
  has no dependence in the spec; a conservative row `out ← in, operand` was added.
- CQ-3: CR-4 requires "E-OBS pins" for `equiv: yes`, but the spec marks `equiv: yes` on entries
  with unverified pins (`Not`, SD `A`, `SCoil`/`RCoil` `out?`) and on SCL operators with E-UNV
  encoding. Kept as in the spec; the loader checks the entry-level encoding instead.
- CQ-4 (closed in `2026.12.1`): `F_TRIG` was E-UNV / S-RES and **widened** (CR-6). Its Part,
  pins `CLK`/`Q` and system type are now observed in one public native FBD V21 export
  (`crates/lp-simaticml/M2_VERIFICATION.md` P24); the spec row is E-OBS / S-RES, so the entry is
  **precise** like `R_TRIG`. The memory member name and the role of the observed `Stat_Bit`
  stay `UNVERIFIED`; it keeps its IEC formula.
- CQ-5: F-system template values (`f_user_card`, `f_image_card`, `codedbool_type`) have no
  table row; statuses E-OBS / S-UNV are read from the §3.9 introduction.
- CQ-6: Pin directions not given in a spec row were read from the row's formula or dependence
  statement (noted per entry). Placeholder pin names (compare boxes `in1`/`in2`, `JmpList`
  index `k`, SD timer coil arguments) are `unverified`.
- CQ-7: ARCHITECTURE §19 names catalogue versions `catalog/<vendor>/YYYY.N`; IR_SPEC IR-35 and
  `lp-ir::ToolVersions` use one `catalogue` string (`2026.12.0`). This crate follows IR-35.
- CQ-8: The SD instruction name for `ESTOP1` (`lsafe-estop` fixtures) and the `ACK_NEC`
  parameter are not stated; neither is in the catalogue.
- CQ-9 (2026.12.4, ADR-0054): vendor-documented entries `siemens.ctd`, `siemens.ctud`,
  `siemens.iec-counter`, `siemens.iec-timer`, `siemens.tonr`, `siemens.abs`/`sqrt`/`min`/`max`/
  `limit`/`sel`; `siemens.ctu` typed variants and pins, `siemens.{ton,tof,tp}.iec-instance`
  names, `Sr`/`Rs` dominance from the vendor pages (INSTRUCTION_SEMANTICS §5 `[VEN-*]`). The old
  combined entry `siemens.ctd-ctud` (E-UNV) is gone. Still `unknown` (in 2026.12.4): `MUX`, `SQR`, typed
  spellings the pages do not list (`CTU_BOOL`, `TONR_DINT`). UNVERIFIED: the SimaticML `Part`
  names of `CTD`/`CTUD`/`TONR` (only the SCL/system-type spellings are documented), the LAD
  `SR` page and SD `S_SR` (assumed to be the same instruction as the FBD box), ENO behaviour.
  The file schema stays `lp-catalogue-file/1`: the new enum values are additive, and older
  catalogue data still loads.
- CQ-10 (2026.12.5, ADR-0058): `siemens.sqr` and `siemens.mux` (E-VEN/S-VEN, SCL and LAD
  pages), and documented `EN`/`ENO` pins plus an `ENO` dependence row on `siemens.abs`/`sqrt`/
  `min`/`max`/`limit`/`sel` (LAD pages). `MUX` is pure in `lp-lower` only with a selector that
  cannot be negative (the page says a negative `K` changes an input tag). `DEMUX` was read and is
  not catalogued. UNVERIFIED: SCL acceptance of `ENO => x` on these functions, the exact ENO
  value, which tag a negative `K` changes.
