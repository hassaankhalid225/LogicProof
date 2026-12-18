# LogicProof safety rule checks: specification

Rule set `logicproof.safety-rules`, version **2026.1** (`rulesets/safety-rules.json`, schema
`logicproof.rule-set/1`). PRD F-037 / FR-041; ARCHITECTURE §5; ANALYSIS_SPEC §e.3;
ADR-0036.

The rules **flag** code patterns for a person to review. They never decide whether a safety
function is affected, never change a verdict of `lp-impact` and never say that code is
correct. A rule that lacks a fact it needs says **not checked** and why. It never guesses.

## 1. Concepts

### 1.1 Rule set and versions

- The rule-set file has an `id`, a `version` `YYYY.N` and one entry per rule: `id`,
  `version` (an integer), `name`, `title`, `severity` (`high`, `medium`, `low`), `blocking`,
  `needs` and rule parameters (RC-02 name lists). Parsing is strict: unknown or duplicate
  members, floats and unknown, missing or reordered rules are errors.
- The rules are RC-01 to RC-04, in that order. The checks are code; the file states the
  identity, the metadata and the parameters.
- **A rule version goes up** whenever the rule's specification, algorithm or parameters
  change in a way that can change its findings. **The set version goes up** with any rule
  version change, and whenever a rule is added or removed.
- `content_hash`: the `analysis` hash (lp-canon) of the canonical form of the parsed file.
  The rule report, the impact JSON and the change record carry the set id, version and
  content hash, so a record names exactly which rules ran.
- `logicproof rules list [--json]` prints the catalogue.

### 1.2 Inputs

- **Version.** The checks read the **new** version only:
  - its project model;
  - its context-insensitive ScanDG (`ci`). This over-approximates every instance-sensitive
    slice (AN-03), so the rules see every dependence the refined analysis would show. A
    path through merged contexts or widened constructs is flagged with `path.widened: true`;
  - its safety boundary (`lp-safety`, with the same hints file as the analysis);
  - for RC-04, the change set.
- **Functions.** The *safety path* of a function is the backward slice `Back(SF)` of its
  outputs, as resolved by the impact analysis (renames mapped, ANALYSIS_SPEC §g.1). Only
  **confirmed** functions are used. A function whose outputs do not resolve in the new
  version is listed under *not checked* for every path rule.
- **Facts the IR lacks.** Which locations an HMI, SCADA or communication partner can write
  comes from the hints file `external_access` member (lp-safety `REGISTER_FORMAT.md`, SB-17).
  It is a person's statement, and the hints file is bound into the record by its SHA-256.

### 1.3 Status per rule

| Status | Meaning |
|---|---|
| `checked` | checked everywhere the rule applies |
| `partial` | checked, but some parts were not; each is listed under `not_checked` (at most 50 entries, then "... and N more") |
| `not-checked` | the rule could not run; `reason` says why |

A `partial` or `not-checked` rule is a review item. It is **not** evidence that no
violation exists.

## 2. Output (`logicproof.rules/1`)

```json
{
  "schema": "logicproof.rules/1",
  "rule_set": {"id": "logicproof.safety-rules", "version": "2026.1", "content_hash": "…"},
  "rules": [{"id": "RC-01", "version": 1, "name": "…", "status": "checked",
             "reason": "", "not_checked": []}, …],
  "findings": [{
    "id": "RF-6e06c81f2d4fed1e", "source": "rule",
    "rule": "RC-01", "rule_version": 1, "severity": "high", "blocking": true,
    "function": "SF-1", "location": "\"Safe_Reset\"",
    "op": {"unit": "…", "unit_name": "…", "network": 1, "op": 0},
    "source_refs": ["RulesCell.L5X:51:1"], "change": "…",
    "path": {"hops": ["Ext [\"Safe_Reset\"] …", "  --E--> Op Main n1/op0", …],
             "widened": false},
    "evidence": {"writable": "…"}, "message": "…"}],
  "summary": {"findings": 3, "blocking": 3, "rules_not_fully_checked": 1}
}
```

- **Identity and id.** A finding's identity is: rule, rule version, function (path rules),
  location, op (unit, network, op; when the rule names one) and change record (RC-04). Its id
  is `RF-` plus the first 16 hex digits of the `analysis` hash of the canonical identity. The
  same violation gets the same id in every run. A new message, path or evidence text does
  not change it. A new rule version does, so earlier dispositions are not carried over to a
  changed rule.
- **Order.** Findings are sorted by rule, function, location, op and change. A violation
  found twice is listed once. The JSON is canonical (RFC 8785, lp-canon).
- **Severity.** The severity is the rule's, not a risk rating of the machine.
- **Findings for review.** Every finding has `source: "rule"` and `blocking: true` in v1.
  The review workflow needs a disposition for each blocking finding before approval (fixed,
  or accepted with a written justification). The workflow and its UI are outside this crate.
- **Location** is the reference text as the register would write it (`"Tag"`,
  `"Db".member`).
- **Path** is the shortest explanation path (lp-slice witness tree, ANALYSIS_SPEC §g.5) from
  the flagged node to an output of the function, as rendered hops.

## 3. Rules

Rationale. The rules are **LogicProof engineering heuristics**: patterns where a code change
deserves a second look. They are not requirements of a standard and do not test conformity
with one. Where `docs/research/` holds verified wording that gives context, it is cited as
context only:

- [MR] Regulation (EU) 2023/1230, Annex III 1.2.1, verified verbatim in
  `docs/research/01-regulation.md` §B1 [S1]: "(b) the parameters of the machinery or
  related product shall not change in an uncontrolled way, where such change could lead to
  hazardous situations; (c) modifications to the settings or rules, generated by the
  machinery or related product or by operators, including during the machinery or related
  product learning phase, shall be prevented, where such modifications could lead to
  hazardous situations;". Source:
  http://publications.europa.eu/resource/cellar/51ed7804-1617-11ee-806b-01aa75ed71a1.0006.03/DOC_1
  (accessed per `docs/research/01-regulation.md`).
- [GS-M25] DGUV Test GS-IFA-M25 (Stand 07-2026), interventions to log, include
  "parameterisation of HMIs where hazards could result" (`docs/research/01-regulation.md`
  §B3 [S15]):
  https://www.dguv.de/medien/dguv-test-medien/_pdf_zip_doc_ppt/pruefgrundsaetze/ifa/gs-ifa-m25_e_protokoll.pdf
- [SIE] Siemens SIMATIC Safety V21.1 (11/2026) §11.9 "Data from the standard user program"
  lists the standard tags the safety program reads, so that the user can check them
  (`docs/research/04-competition.md`, lead re-verified [S28]).

Nothing in `docs/research/` verifies a requirement that HMI-writable tags, bypass signals
or timer presets on a safety path be flagged. That part is LogicProof's own heuristic.

### RC-01 `external-write-on-safety-path` (v1, high, blocking)

**Statement.** A location that an HMI, SCADA or communication partner can write lies on the
safety path of a confirmed function: its external writer (`Ext` node, ANALYSIS_SPEC A-07)
is in `Back(SF)`.

**Rationale.** An external write can change the value at any time, outside the reviewed
code. It is the code-level counterpart of the [MR] (b)/(c) and [GS-M25] concern about
settings and HMI parameterisation. LogicProof heuristic.

**Writability, per location** (first that applies):

1. listed in hints `external_access.writable` or (hints schema `logicproof.model-hints/2`,
   ADR-0054) `external_access.entries` (resolved like a register reference; overlapping
   locations match): **writable**, evidence "hints external_access"; for an `entries` item
   also evidence `channel` (`hmi`, `opc-ua`, `communication`, `other`) and, if given,
   `declared-in` (its `source`). The extra evidence keys appear only for `entries`, so the
   rule version stays 1 and results for schema-1 hints are unchanged;
2. the export says writable (`Declaration.hmi.writable`; L5X `ExternalAccess="Read/Write"`,
   whose exact meaning is **UNVERIFIED**): **writable**, evidence "export attribute";
3. `external_access.complete: true`: not writable;
4. otherwise unknown: listed under `not_checked` as "… (writability unknown)".

The rendered path of a finding starts with the external-writer hop. For a location the export
does not classify but the hints declare (case 1), that hop reads `Ext [l] (writable: hints
external_access)` (`lp-analysis/6`, holdout3 O-1); before, it read `(writability unknown)`, which
contradicted the finding's evidence.

A listed location that the export calls not writable is checked from its reads.

**Status.** `not-checked` when there is no confirmed function with resolvable outputs, or
when a location on a path has unknown writability and neither the export nor the hints
state any writability at all (typical for a TIA Portal export without hints). `partial`
when some locations are unknown, a hint entry does not resolve, or a function does not
resolve.

**Identity.** Function and location (no op: the external writer is not an op).

**Examples.**
- Positive: `Safe_Reset` (`ExternalAccess="Read/Write"`) is read by the safety rung that
  drives `Run_Ok` → `SafeIO:SO.Pt00Data` (SF-1). Flagged. Fixture `tests/fixtures/rules-cell`.
- Positive (hint): `"hmi_btn"` listed as writable, read on the way to `"Q_SF1"`. Flagged.
- Negative: `Spare_Rw` is writable but read by nothing. Not flagged.
- Negative: `"e"` listed as writable, but reaches only `"lamp"`. Not flagged.
- Not checked: SCL project without hints: `RC-01 not-checked`, `"hmi_btn"`, `"a"`, … listed.

**Limits.** Writability of members inside a structure follows what the model records for
the declaration. Indirect external access (for example a communication block writing a DB)
is a code write, not an external one, and is not RC-01.

### RC-02 `bypass-written-in-standard-code` (v1, high, blocking)

**Statement.** A global location whose **name** or **declaration comment** looks like a
bypass, muting or override signal is written by an op in **standard** (non-F) code, and that
write lies on the safety path of a confirmed function.

**Name matching** (deterministic, no fuzzy matching). The text is split into tokens at
every character that is not a letter or digit, at lower→upper case changes and at
letter↔digit changes, then lower-cased. A token matches when it equals a whole token
(`bypass`, `mute`, `muted`, `override`, `overridden`) or starts with a stem (`bypass`,
`muting`, `overrid`, `ueberbr`, `überbr`). The lists are rule parameters in the rule-set
file.
- Matches: `Bypass`, `Door_Bypassed`, `MutingActive`, `"HMI".mute`, `OverrideSpeed`,
  `LC_Ueberbrueckung`, `Tür_überbrücken`.
- No match: `Mutex_Lock`, `Commute`, `Pass`, `BYP_1` (an abbreviation; a documented limit),
  `Door_Closed`, `Ride`.

**Rationale.** A bypass or muting signal that standard code can set reaches the safety
function through a path that the safety program may not control. The pattern also shows in
ANALYSIS_SPEC oracle O-16. LogicProof heuristic.

**Status.** `not-checked` without a confirmed function with resolvable outputs; `partial`
when a function does not resolve.

**Identity.** Function, location and the writing op (one finding per writing op).

**Examples.**
- Positive: `Muting_Active` is written by `MainRoutine` (standard program) and read by the
  safety rung of SF-1. Flagged, with the path `Op MainRoutine n1/op0 --X--> Op Main n2/op0`.
- Positive (SCL): `"Bypass_Door" := "hmi_btn";` in OB `Main`, read for `"Q_SF1"`.
- Negative: `Bypass_Lamp` is written in standard code but reaches no safety output.
- Negative: `Mutex_Lock` reaches the lamp only, and is not a muting name.

**Limits.** Writes that only unknown code may make (Top) are not counted; they are visible
as widened paths in the impact verdicts. A name in another language than English or German
is not matched.

### RC-03 `safety-data-written-by-standard-code` (v1, high, blocking)

**Statement.** Standard code writes safety data: a member of an F-DB, a confirmed F-I/O
channel, a safety-class tag (Rockwell `Class="Safety"`, CL-01) or a safety I/O module
connection tag (`:SI`/`:SO`, CL-02).

**Rationale.** Safety data written outside the safety program are not under its control.
ANALYSIS_SPEC §e.3 RC-03. Whether a controller rejects such writes (GuardLogix) is
**UNVERIFIED** (L-45). The rule flags the code. It does not claim the write takes effect.
LogicProof heuristic.

**Source.** The safety boundary of `lp-safety`: F-DB `standard_writes`, class findings
CL-01/CL-02, and the `standard_writes` of confirmed F-I/O channels (an access already
reported by CL-01/CL-02 is not repeated).

**Status.** `not-checked` when the version has no F-unit; `partial` when standard code may
write any location (unresolved, opaque or protected accesses, `standard_top_writers`); each
such unit is listed.

**Identity.** Location and the writing op (no function: not path-based).

**Examples.**
- Positive: `XIC(Mute_Cmd)OTE(Muting_Active);` in the standard program writes the
  safety-class tag `Muting_Active`. Flagged (CL-01).
- Negative: the safety program writes `Run_Ok`. Not flagged.
- Not checked: an SCL project without F-blocks.

### RC-04 `timer-preset-change-on-safety-path` (v1, medium, blocking)

**Statement.** A change record of category `timer-preset` (lp-diff) has a seed node of the
new version in the safety path of a confirmed function.

**Rationale.** Timing is outside the analysis model (ANALYSIS_SPEC a.9). A changed preset on
a safety path can change the response time, which the dependence analysis cannot assess. The
verdict already carries the qualifier `timing`; the rule makes it a finding that needs a
disposition. Context: [MR] (b). LogicProof heuristic.

**Status.** `not-checked` without a change set (one version); otherwise as for RC-02.

**Identity.** Function, element label of the record and change record id; the op of the
seed node when the seed is an op.

**Examples.**
- Positive: `PT := T#500ms` → `T#300ms` in the FB that drives `"Q_SF1"`. Flagged; evidence
  `old`/`new`.
- Negative: `T#2s` → `T#3s` in the FB that drives `"lamp"`. Not flagged.
- Not checked: `logicproof rules check` with one folder.

**Difference to the earlier draft.** ANALYSIS_SPEC §e.3 named RC-04 "timer preset inside a
slice coming from a non-constant source" (a static rule). v1 checks the **change** instead,
because that is the review question at hand. The static rule is renumbered RC-07 and
deferred (§5).

## 4. Tests

| Rule | Positive | Negative | Not checked / partial |
|---|---|---|---|
| RC-01 | `cell_flags_exactly_the_three_violations`, `rc01_a_person_can_state_writability_the_export_does_not`, `rc01_a_complete_list_decides_every_location` | `rc01_negative_writable_but_on_no_safety_path`, `rc01_a_complete_list_decides_every_location` (`"e"`) | `rc01_without_writability_facts_is_not_checked_and_lists_what_is_unknown`, `rc01_an_incomplete_list_keeps_the_rest_not_checked`, `rc01_an_unresolved_hint_is_listed_as_not_checked` |
| RC-02 | `cell_flags_…`, `rc02_positive_and_negative_in_scl` | `rc02_positive_and_negative_in_scl` (`Bypass_Lamp`, `Mutex_Lock`), `names::tests` | `path_rules_without_confirmed_functions_are_not_checked`, `a_function_whose_outputs_do_not_resolve_is_listed` |
| RC-03 | `cell_flags_…` | `cell_flags_…` (exactly one RC-03) | `rc03_without_a_safety_program_is_not_checked` |
| RC-04 | lp-impact `tests/rules.rs` | lp-impact `tests/rules.rs` | `cell_flags_…` (one version) |

Also: determinism and content-derived ids (`deterministic_canonical_and_content_derived_ids`),
a golden report (`tests/golden/rules-cell.json`, bless with `LP_RULES_BLESS=1`), property
tests for the tokenizer and for report order and deduplication, and strict parsing of the
rule-set file (`set::tests`).

## 5. Deferred

- RC-05 edge memory shared by two edge ops (ANALYSIS_SPEC §e.3).
- RC-06 undefined temp read in a slice (ANALYSIS_SPEC §e.3; today visible as widening W
  `undefined-temp` and verdict unknown).
- RC-07 timer preset in a slice from a non-constant source (the earlier RC-04 draft).
- Rule sets supplied by the customer (the file format allows it; v1 runs the built-in set
  only, so the checks and their parameters stay in step).
