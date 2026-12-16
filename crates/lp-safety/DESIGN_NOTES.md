# lp-safety: design notes

`lp-safety` computes the **safety boundary** of a linked project, reads and checks the
**safety-function (SF) register** and the **model-hints file**, makes **rule-based mapping
suggestions** and turns **confirmed** safety functions into **slicing criteria** (M4 part B).
It is decision support. It flags, lists and suggests, and gives evidence for a qualified person
to review. It does not decide that anything is safe.

References: `docs/architecture/ANALYSIS_SPEC.md` (§a.3, §c.1-§c.3, §e), `IR_SPEC.md`,
`docs/product/02-PRD.md` (J2, F-020..F-025, FR-020..FR-025, EP-04),
`docs/research/04-*.md` [S28] (SIMATIC Safety V21.1 manual, accessed 2026-12-15).

## Decisions

**SB-01 Boundary input = linked `ProjectModel` + hints.** The boundary is a pure function of
the `lp-model` project model and the hints file. Ordered collections only (`BTreeMap`/
`BTreeSet`), no clock, no environment, no network. Same inputs give the same text and canonical
JSON. Hints change the model (`project.sem` changes), and the CLI also prints the SHA-256 of the
raw hints file.

**SB-02 F-units (§c.1).** A code unit is an F-unit if its safety class is `safety` (from the
frontends: SimaticML `F_LAD`/`F_FBD`, SIMATIC SD `S7_Safety` pragma), or if it is a member of an
F-runtime group (reason `rtg-member:<id>`). A group that may call unknown code adds no members
and marks the boundary incomplete (`rtg-calls-unknown`). It fails closed and does not guess.

**SB-03 F-DBs.** These are data units whose safety class is `safety` (`F_DB`), plus the instance
DBs of F-blocks (reason `instance-of-f-block`, marked *inferred*: UNVERIFIED that STEP 7 treats
them as F-DBs in every case). Standard code that writes an F-DB is flagged
`boundary.standard-writes-safety-data` (RC-03). Standard code that writes `Top` is flagged
`boundary.standard-may-write-safety-data`.

**SB-04 F-I/O, conservative (§c.2 K2).** Siemens block exports carry no F-I/O identification
(UNVERIFIED, IR §4.7). The sources, in this order:
1. export facts (`is_f_io`);
2. hints `f_io` (status `user`/`agent`);
3. *candidates*: tags with an `I`/`Q` address that safety code accesses and that hints do not
   list as `standard_io`.

Candidates are shown as F-I/O, so they are over- rather than under-approximated, with
`boundary.f-io-candidate` (info) until a person confirms them. A hint that names an unknown tag
gives `boundary.hint-unknown-tag`. A `standard_io` hint that contradicts an export F-I/O fact
gives `boundary.hint-contradicts-export`, and the export fact wins.

**SB-05 F-runtime groups (§a.3 A-03).** Groups come from `lp-model`. A group inferred by the
model (source `inferred`) is **not confirmed** and gives `boundary.rtg-unconfirmed` (warning)
with a ready-to-paste hints snippet. A group named in the hints file (source `user`/`agent`)
is confirmed. Results that depend on an unconfirmed group are provisional.

**SB-06 `B`, standard data read by the safety program (§c.3, Siemens §11.9).** `B` contains:
- every location outside the safety domain that an op of an F-unit reads;
- actuals that standard code passes to F-block `Input`/`InOut` parameters (via
  `parameter <formal>`), because the F-block reads them;
- standard reads of F-block instance DBs (listed under the F-DB).

Each entry is classified `tag` (`B_tags`), `db-member` (`B_db`), `absolute` or `caller-local`.
`maybe-f-io` marks F-I/O candidates. `B` is marked **incomplete** (AN-02) when safety code reads
`Top`, a reference does not resolve, or a body is missing. Opaque bodies (e.g. a provisional
SIMATIC SD graphical network) contribute their whole operand set as reads *and* writes, which
is conservative. This is why `estop_ch` shows as "written (opaque)" in the press golden output.
Safety code writing standard data (`safety_writes_to_standard`, including `Output`/`InOut`
actuals) is listed separately (K2 input).

**SB-07 Cone (suggestions only).** `cone.rs` builds a syntactic, flow-insensitive backward cone
over F-unit ops, with parameter passing at call edges into F-units. It is used **only** to
group outputs and propose inputs for suggestions. It is not the slice; `lp-slice` computes the
slice. Safety ops are recognised from catalogue ids (`lp-catalog` `safety_op`), including
instances read by opaque networks. Provisional ops lower confidence.

**SB-08 Suggestions (PRD F-022/FR-022, no ML).** The rules:
- `SG-01`: one candidate per safety output not listed by any existing function;
- `SG-02`: outputs with identical input cones form one candidate;
- `SG-03`: the candidate's inputs are the F-I/O inputs plus the `B` elements in the cone;
- `SG-04`: name from an F-system instruction table (`siemens.fsys.estop1` → "Emergency stop",
  `fdback`, `muting`, `sfdoor`, `two_h_en`);
- `SG-05`: name from a token-aware tag-name keyword table (EN/DE: estop, notaus, zweihand,
  lichtgitter, tuer, …).

Confidence:
- `low`: the cone is incomplete or has no F-input;
- `high`: all F-I/O in the candidate are confirmed and no op is provisional;
- `medium`: otherwise.

Each suggestion is a **draft** SF (`SF-DRAFT-NNN`) and carries `suggested_by` notes (rule,
confidence, rationale). Output order is deterministic. Feeding the result back with
`--register` adds nothing.

**SB-09 Check (FR-021..FR-025).** `check` compares a register with the project:
- unresolvable references (blocking if the SF is confirmed, otherwise a warning);
- outputs outside the safety domain;
- an output that is an input;
- inputs not read by safety code;
- orphan safety outputs (FR-023);
- confirmed SFs without outputs;
- SFs without tests (FR-025) or without an owner;
- drafts (info);
- unconfirmed groups and incomplete `B`.

Findings are sorted and deduplicated. The report carries the register hash (`sf.register`).
Exit code 1 means there is something to review, not that something is wrong.

**SB-10 Criteria (§c.2; interface with `lp-slice`).** The shape is
`Criterion { id: String, locations: Vec<Location>, kind: CriterionKind }`, with locations sorted
and deduplicated. It is defined here because `lp-slice` had no such type yet; the lead
reconciles.
- `from_register` gives K1. Only **confirmed** SFs produce criteria. A confirmed SF with any
  unresolvable reference produces none and gives blocking `criteria.unresolved-ref`, which
  fails closed (a missing location would silently shrink the slice).
- `from_boundary` (id `$boundary`) gives:
  - K2 `safety-domain-output`: F-I/O outputs plus safety writes to standard data;
    `SafetyDomainOutput` is a proposed addition to the kind list;
  - K4 `standard-tag-read-by-safety`: `B` without caller locals.
- K3 (Rockwell) is out of scope.

**SB-11 Register and hints are strict JSON.** Both files are strict:
- unknown fields, duplicate fields, wrong types and floats are rejected;
- ids are validated (`[A-Za-z0-9][A-Za-z0-9._-]{0,63}`, unique ignoring ASCII case);
- text has no control characters and size limits apply;
- `confirmed` ⇔ `confirmed_by` + `confirmed_at`.

Loading is all-or-nothing, and every error is listed (FR-020). The register's identity is
`hash_value(HashKind::SfRegister, canonical form)`: SFs are sorted by id, signals are normalised
(`estop_ch` ≡ `"estop_ch"`) and sorted, and absent, `null` and empty fields are omitted. Layout and order
do not change the hash; content does. `HashKind::SfRegister` (`"sf.register"`) is an additive
`lp-canon` change with a known-answer test, and `tests/determinism/canon-vectors.txt` gained one
column.

**SB-12 References.** References use SCL-like text: `"Tag"`, `"Db".member[3].%X0`, `[*]`.
- The base resolves to exactly one PLC tag or one DB (qualified name). Both or neither is an
  error, never a guess. Names are case-sensitive (IR-05).
- Members are checked against the DB / UDT / FB-instance interface when the type is known.
- Overlap uses prefix semantics; `Top` overlaps everything.

## Vendor facts

| Fact | Status |
|---|---|
| Safety summary lists "all tags of the standard user program that you are reading in the safety program" (§11.9; §8.2 "PLC tags") | VERIFIED [S28] |
| Whether that list includes DB members and parameter actuals (our `B_db`, `parameter` entries) | UNVERIFIED |
| F-I/O identification is in Siemens block / tag exports | UNVERIFIED (assumed absent; candidates + hints) |
| F-runtime group definitions are in block exports | UNVERIFIED (assumed absent; inferred + hints) |
| `F_DB` / `F_LAD` / `F_FBD` ProgrammingLanguage markers, SD `S7_Safety` pragma mean safety code | UNVERIFIED (frontend assumption, `lp-frontend-*`) |
| Instance DBs of F-FBs are F-DBs | UNVERIFIED (marked inferred) |
| The main safety block of a group is called from the calling OB; parameter passing at that call | UNVERIFIED |
| Semantics of F-system instructions (ESTOP1 etc.) beyond catalogue entries | UNVERIFIED (only names used, SG-04) |

## Wording check

Outputs, usage text and docs use "flags", "suggests", "lists", "evidence", "needs review".
No output says "certifies", "guarantees", "ensures" or "proves". The lp-cli test
`usage_uses_decision_support_wording` checks the `safety` usage text.

## Open questions

1. Is the register format JSON acceptable for FR-020, which names CSV/XLSX import? A CSV/XLSX
   importer could map onto the same model later.
2. `HashKind::SfRegister` needs an entry in IR_SPEC §11 (the hash-kind registry).
3. `SafetyDomainOutput` criterion kind, and the `Criterion` type itself, need reconciling
   with `lp-slice`.
4. Caller-local actuals are excluded from K4 (they have no global identity). Should `lp-slice`
   get them as frame-qualified locations?
5. The hints file is identified only by its raw SHA-256 (plus its effect on `project.sem`).
   Should it get a canonical hash kind too?
6. Does §11.9 include DB members and parameters? This decides whether `B_db` is compared with
   the safety summary list or reported separately.
7. Opaque provisional networks give read+write over their operand set. Is that over-approximation
   acceptable until the SD graphical frontend is complete?

## Lead decisions (2026-12-16, merge)
1. Register is JSON in v0.5; a CSV/XLSX importer that produces the same JSON (and the same `sf.register` hash) follows with the web app (M7). FR-020 is met in substance (strict, all-or-nothing load); the import format is a later convenience.
2. `sf.register` adopted in IR_SPEC §11.
3. `Criterion` types move to `lp-slice` (owner); `lp-safety` re-uses them (the slicing agent was asked to do this when rebasing).
4. Caller-local actuals: decided by the slicing work per ANALYSIS_SPEC §c/§d (frame-qualified only if the slice needs it).
5. Hints file: raw SHA-256 of the file is enough for now (customers can recompute it with standard tools); a canonical hash kind only if hints become part of the record hash composition (ADR-0011).
6. §11.9 scope (DB members, parameter actuals): keep the conservative superset (include them); `UNVERIFIED` until checked against the Siemens safety summary on a real project.
7. Provisional opaque SD networks as read+write of all operands: accepted until the IR-39 differential test lifts the provisional status.
