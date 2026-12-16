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

**SB-13 Class isolation (ADR-0028 condition 2, ADR-0030; RC-03 for Rockwell).** `class.rs`
flags accesses across the safety/standard class boundary of tags (L5X `Class="Safety"` /
`"Standard"`, module connection tags of safety modules). "Safety code" is an F-unit (SB-02);
every other code unit is "standard code" (unknown class included, as for RC-03). The rules:

| ID | Code | Severity | Fires when |
|---|---|---|---|
| CL-01 | `boundary.standard-writes-safety-tag` | warning | an op of standard code writes a tag whose class (by its ultimate base, SB-14) is safety (RC-03 counterpart of `boundary.standard-writes-safety-data`) |
| CL-02 | `boundary.standard-writes-safety-io` | warning | as CL-01, the base being a safety module connection tag (`Mod:SI`, `Mod:SO`) |
| CL-03 | `boundary.standard-may-write-safety-tag` | warning | standard code may write any location (unresolved write, opaque or source-protected body, no body) and the project has safety-class tags; **one summary finding per project** (subject `N units not flagged as safety code`): the text names at most 10 units sorted by display name (`Program/Routine`, reason, class) plus a count of the rest, the JSON (`units`) lists every unit with SIK, class and reason (`content-not-visible`, `opaque:<reason>`, `no-body`, `unresolved-or-opaque-write`) |
| CL-04 | `boundary.safety-writes-standard-tag` | warning | an op of safety code writes a tag of class standard |
| CL-05 | `boundary.safety-reads-standard-tag` | info | an op of safety code reads a tag of class standard directly (safety tag mapping is not modelled, so every such read is listed; actuals passed by standard code to an F-block are not safety reads) |
| CL-06 | `boundary.safety-aoi-in-standard-code` | warning | standard code calls an Add-On Instruction of class safety (with its instance tag and class) |
| CL-07 | `boundary.standard-uses-safety-alias` | info | a standard routine names an alias whose base is a safety-class tag, and no CL-01/CL-02 finding of that network already cites the chain |
| CL-08 | `boundary.alias-class-mismatch` | warning | an alias's declared class (explicit, or inherited from its program) and its base's class are both known and differ |
| CL-09 | `boundary.alias-unresolved` | warning | an alias's chain has a cycle, is longer than 8 steps, or ends at an undeclared name: for the declaration, for each write to it by standard code, and for each standard network that names it |
| CL-10 | `register.ref-is-alias` | warning; blocking for a confirmed function only when the alias cannot be resolved (`check` only) | a register reference names an alias tag: it is rewritten to the alias's base (SB-15); the finding gives the chain and the base reference analysed |

Each finding carries its evidence: unit, op (NID and how it was found), `rung <Number>` or ST
`line <Number>` (from provenance), the class of the unit and of the tag, the alias chain as
written, and detail (instance, classes of alias and base, why a base is unresolved). The
boundary lists them in `class_isolation.findings` and adds one diagnostic per (rule, subject)
with every position; `check` lists one finding per op with `rule` set. Codes, ids and messages
are English; lp-safety messages are not localised (no `.ftl` entries).

Every vendor statement in a message is marked `UNVERIFIED` ("GuardLogix is expected to reject or
not permit this (UNVERIFIED: check in Studio 5000)"): no Rockwell manual could be read (L-45).
**The findings are flags only.** They are never an input to criteria, slices or verdicts
(test `class_findings_are_deterministic_and_never_criteria`): an opaque standard unit stays a
possible writer of safety tags, so holdout2 F-2 stays `unknown` (ANALYSIS_SPEC AL-11; the
`class_write_barrier` design note is not implemented). Siemens projects have no alias tags
and no tag of explicit class standard or safety (F-DBs are units), so they get no CL finding;
their outputs changed only by the empty section (`safety-boundary/2`).

**SB-14 Aliases are classified by their ultimate base.** The L5X reader rewrites aliases to
their target before resolution (lp-l5x L5-13), so ops already access the base. `AliasTable`
resolves each alias declaration (attribute `l5x.AliasFor`) the same way: names fold ASCII
case; a program-scope alias looks in its program's tags first, then controller tags; member
paths of chained targets are concatenated (`Alias.Member`, `Mod:SI.Pt00Data`, `Local:1:I.Data.0`
→ module tag `Local:1:I`); at most 8 steps. A cycle, a longer chain or an undeclared base gives
`AliasBase::Cycle`/`TooLong`/`NotFound`, class `unknown`, and CL-09: treated as possibly
safety for flagging. Which aliases a routine names comes from the reader's presentation
attribute `l5x.alias-uses` (`<network>:<alias>` pairs, L5-21); the chain of a CL-01/CL-02
finding is that of an alias named in the same network whose base and member path match the
written location. When the reader could not rewrite an alias (cycle), the op accesses the
alias declaration itself and the finding carries that alias's chain.

**SB-15 Register references to aliases (CL-10; `lp-analysis/4`, open question 8).** The
logic is read with aliases replaced by their base (lp-l5x L5-13), so a criterion on the alias
declaration would be empty and `impact` could say "not affected" when the base changes (shown
by lp-cli test `a_register_alias_is_analysed_on_its_base`: `not affected` before, `affected`
after). `Resolver` therefore rewrites a reference whose name is an alias tag to the alias's
ultimate base with the same `AliasTable` as SB-14 (program-scope chains, member aliases,
module connection tags, at most 8 steps), then appends the selectors written after the alias
(`"Deep".Run` with `Deep → Safe_Cmd` gives `"Safe_Cmd".Run`). The base path keeps the target's
fields as written, constant indices as elements and other indices as `[*]`; it **stops before
the first bit number**, because the RLL reader spells `Data.0` as a member `0` while ST and
references use a bit selector, and the whole word overlaps both (a larger location only widens
the slice). The member path is then checked against the base's type as for any reference.
`Resolution::alias_chain` records the rewrite, and `check` gives CL-10 as a **warning** with
the chain and the base reference analysed.

An alias whose chain does not resolve (cycle, longer than 8 steps, undeclared base) gives
`RefError::AliasUnresolved` (code `alias-unresolved`): `check` gives CL-10 **blocking** for a
confirmed function (warning for a draft) and `criteria.unresolved-ref`; `criteria::
from_register` produces no criteria for the function (fail closed); `lp-impact` reports the
function **unknown** with rule `V1 mapping` and the reason (chain, why it does not resolve),
and does not map such an output from the other version (lp-cli test
`a_register_alias_without_a_base_is_unknown`; `not affected` before). The rewrite changes
criteria, slices and verdicts for registers that name aliases, hence `lp-analysis/4`
(lp-ir D-21). Registers that name base tags are unchanged.

**SB-16 Safety-class tags read or written by safety code (2026-12-16).** Reads and writes
of safety-class tags (L5X `Class="Safety"`, safety module connection tags) by F-unit ops,
including the actuals of an F-block or safety AOI call, were dropped before they were
recorded (they are not standard data, so not in `B`). `check` therefore flagged every such
register input as `register.input-not-read-by-safety` (seen first for an input read only as
an AOI-call actual) and every such output as `register.output-outside-safety-domain`. They are
now recorded: a confirmed F-I/O channel lists them under `read_by`/`written_by`, any other
safety-class tag under `safety_class_reads`/`safety_class_writes` (JSON members present only
when non-empty, so Siemens outputs are unchanged; text sections "safety-class tags read by /
written by the safety program"). `check` counts them. `B`, criteria, slices and verdicts do
not use these maps, so the analysis output is unchanged (no `ANALYSIS_VERSION` bump). Tests:
`tests/safety_class_reads.rs` on the SYNTHETIC fixture `lp-l5x/tests/fixtures/aoi-actuals`
(positive: AOI actual read and written; negative: a tag never read, a tag read only by
standard code); the isolation golden lost its false `"Door_Closed"` flag.

**SB-17 External-access hints (2026-12-16, ADR-0036).** The hints file gains an optional
`external_access {writable[], complete, note}`: which locations an HMI, SCADA or
communication partner can write, as stated by a person. The IR holds writability only where
an export states it (`Declaration.hmi`; L5X `ExternalAccess`, semantics UNVERIFIED); TIA
Portal exports mostly do not, so the safety rule `RC-01` (`lp-rules`) needs a user-supplied
fact and says "not checked" without one. The member is not a model hint
(`Hints::model_hints` ignores it), so intake, the model, `B`, slices and verdicts are
unchanged and A-07 still adds an external writer for every location of unknown writability.
A hints file with the member still changes `hints_sha256` in a record (the file is bound as
bytes). Validation: names checked like other hint names, no duplicates, note text checked;
unknown members rejected. Tests: `hints.rs` (`external_access_is_optional_and_not_a_model_hint`,
four `strict_schema` cases).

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
| GuardLogix rejects or does not permit standard code writing safety tags, safety code writing standard tags, safety AOIs in standard code (CL-01, CL-02, CL-04, CL-06) | UNVERIFIED (Rockwell manuals HTTP 403, L-45); flagged, never used to drop dependences (AL-11) |
| Safety code reads standard data only through safety tag mapping (CL-05) | UNVERIFIED; mapping not modelled, every direct read listed as info |
| An alias has the class of its base (CL-08) | UNVERIFIED; LogicProof classifies by the base and flags a different declared class |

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

## Open questions (class isolation, 2026-12-16)

8. Should `Resolver` rewrite alias references to their base (SB-15)? **Answered
   (2026-12-16, `lp-analysis/4`):** yes; unresolvable aliases give unknown, never not affected,
   and CL-10 is a warning except where the alias cannot be resolved.
9. GuardLogix safety tag mapping (standard → safety tags) is not read from L5X (element names
   `UNVERIFIED`); with it, CL-05 could tell mapped reads from direct ones.
10. CL-03 fires for every opaque or protected standard unit of a project with safety tags
    (FBD and SFC routines are opaque, lp-l5x L5-04). Is a warning per unit the right level, or
    one summary finding? **Answered (2026-12-16):** one summary finding per project (sorted list
    capped at 10 units in the text, with a count; every unit in the JSON), SB-13.
