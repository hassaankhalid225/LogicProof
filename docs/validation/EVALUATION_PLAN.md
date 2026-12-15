# Evaluation plan: analysis quality, synthetic safety corpus and seeded mutations

**Date:** 2026-12-15 · **Phase:** 2 (architecture) · **Owner:** verification and evaluation lead
**Status:** draft for GATE 2. Targets marked *H* are hypotheses, as in the PRD.
**Related:** `LOGICPROOF_MASTER_PROMPT.md` §8 and §12; `docs/product/02-PRD.md` (§6 FRs, §7 NFRs, §9 limitations, §10 metrics, §12 milestones); `docs/research/03`, `05`, `08`; `docs/legal/POLICIES_DRAFT.md` §3 and §7; `docs/architecture/ANALYSIS_SPEC.md` (written in parallel; it defines the analysis semantics this plan measures against).
**Machine-readable parts:** `corpus/schema/ground-truth.schema.json`; `corpus/README.md`; `corpus/LICENSES.md`.

Verdict vocabulary (PRD FR-035): **affected**, **not affected**, **unknown**. In files: `affected`, `not_affected`, `unknown`. Unknown is never shown or counted as not affected.

## Contents
0. [Summary](#0-summary)
1. [Principles for honest evaluation](#1-principles)
2. [(a) Objectives and metrics](#2-metrics)
3. [(b) Ground-truth format](#3-ground-truth)
4. [(c) Synthetic safety corpus catalogue](#4-corpus)
5. [(d) Seeded mutation operators](#5-mutations)
6. [(e) Test harness, CI and regression gates](#6-harness)
7. [(f) Real-project validation in pilots](#7-pilots)
8. [(g) Tool-confidence argument outline (assumption)](#8-tool-confidence)
9. [(h) Acceptance criteria per milestone](#9-acceptance)
10. [Limits of this plan, open questions](#10-open)
11. [Sources](#11-sources)

---

<a id="0-summary"></a>
## 0. Summary

- We measure the analysis against **hand-written ground truth** for a **self-authored synthetic safety corpus** (15 programs, Siemens first), plus permissive public samples for parse coverage only. Public, committable safety code is too thin to do anything else (research/08 "Net result"; research/05 §1).
- The headline numbers are the ones in the master prompt and PRD §10.1: **slice recall ≥ 95%**, **impact recall ≥ 95%**, **false-positive rate documented, target ≤ 20%**, **zero diff noise**, **100% determinism**, **2,000 POUs in < 5 min**, **≥ 0.5 h crash-free fuzzing per parser per release**.
- Every metric has an exact formula, a denominator, exclusions and a statistics rule (Section 2). We report a 95% confidence interval next to every recall number, and we require enough samples for the number to mean something.
- Ground truth is a **YAML/JSON manifest per corpus project**, validated by a JSON Schema (draft 2020-12). It lists safety functions, labelled elements, expected slice membership with a witness path and a rationale, expected feeders, and seeded mutations with expected verdicts (Section 3).
- **21 mutation operators** (MO-01 … MO-21), each with on-path and off-path rules (Section 5). Comment and layout changes must give **zero changes and not affected**.
- A **corpus runner** produces a deterministic JSON report; CI fails the build on any recall drop below the gate, any new miss, any diff noise, any hash mismatch, or a performance regression (Section 6).
- Pilots add **blind, hand-checked review by a functional-safety engineer on customer premises**. Customer code never leaves the premises; only aggregate numbers and anonymised findings do, with written consent (Section 7).
- The tool-confidence outline (IEC 61508-3 T2-style offline support tool) is an **assumption pending review by a functional-safety expert** (Section 8).

---

<a id="1-principles"></a>
## 1. Principles for honest evaluation

1. **Truth before tool.** Ground truth for a construct is written and reviewed before the analyser handles that construct. Golden files are hand-written, never produced by "accepting tool output" without line-by-line review (Section 6.6).
2. **Separation of roles.** The person (or agent session) who labels a project is not the person who implements the analysis rule being measured. A second reviewer signs every manifest. The FS advisor reviews at least a 20% sample before M5 (*H*).
3. **Frozen truth.** A reviewed manifest is frozen by the SHA-256 of its canonical JSON. A change needs a new review entry with a reason. "The tool disagrees" is not a reason; the reason must show that the truth was wrong under the reference semantics in `ANALYSIS_SPEC.md`.
4. **Hold-out set.** About 20% of mutations and two complete programs are kept in a separate, access-controlled location. Only the evaluation lead runs them, only at milestone gates. Anything used for debugging moves to the open set and is replaced.
5. **Report everything.** Misses, false positives, unknowns and their root causes are listed in every report. Nothing is filtered out silently. A miss is never "accepted"; it becomes a defect, a known limitation (PRD §9.2) or a truth correction with review.
6. **Determinism of the evaluation itself.** Mutant generation, sampling and the scale generator use fixed, recorded seeds. The report is canonical JSON with a hash.
7. **Never fabricate.** Instruction pins and semantics that research has not confirmed are marked `UNVERIFIED` in the catalogue and in manifests (Section 4.2). We do not author corpus programs that depend on them until they are checked in the vendor manual.
8. **Wording.** Reports say "flags", "suggests", "evidence". The evaluation report is a validation record for our own tool, not a claim about any machine (POLICIES_DRAFT §6).

---

<a id="2-metrics"></a>
## 2. (a) Objectives and metrics

### 2.1 Objectives
1. Show that the slicer finds the safety-relevant code (recall), without burying engineers in noise (false-positive rate).
2. Show that change impact flags every seeded safety-relevant change for the right safety function, and does not flag neutral changes.
3. Show that the diff ignores export noise, and that results are byte-identical across runs, operating systems and thread counts.
4. Show parse coverage per format and language, performance at scale, and robustness under fuzzing.
5. Produce a per-release **validation report** that can later support a tool-confidence argument (Section 8; PRD NFR-080).

### 2.2 Terms
| Term | Meaning |
|---|---|
| **Safety function (SF)** | An entry of the project's safety-function register. Its **outputs** are the slice criteria (for example the STO select bit of a drive, a contactor output). |
| **Element** | A labelled, source-anchored unit of a program. The **counting unit** for slice metrics is the *assignment*: one written target in one LAD/FBD network, or one SCL/ST statement that writes a target. Key: (unit qualified name, network ordinal or statement line range, target variable path). Variables are a secondary counting unit. |
| **Truth label** | Per (SF, element): `in` (on a true dependence path to an SF output under the reference semantics), `out` (no such path), `widen_ok` (no true path, but `ANALYSIS_SPEC.md` requires conservative inclusion, for example a write with a variable array index or through an opaque block). |
| **Reference semantics** | The exact (non-widened) dependence semantics in `ANALYSIS_SPEC.md`: intra-scan, next-scan, cross-task, I/O, call and instance edges (research/03 §B). |
| **Mutation** | One seeded change from a base version to a mutant version (Section 5). |
| **Pair** | (mutation, SF). Impact metrics count pairs. |
| **Mutation class** | `safety_relevant`, `equivalent_on_path`, `neutral_off_path`, `neutral_noise`, `widening_induced`, `known_limit` (schema `$defs/mutationClass`). |
| **Predicted** | What LogicProof outputs: a slice (set of IR nodes with source anchors) or a verdict per SF. The harness maps IR nodes to element keys through their source anchors (PRD FR-036 requires these anchors). |

### 2.3 Metric overview
| ID | Metric | Target | Gate from | PRD link |
|---|---|---|---|---|
| Q-01 | Parse coverage per format and language | ST/SCL ≥ 95% files (M1); SimaticML LAD/FBD/F_* ≥ 95% files (*H*) and ≥ 30 hand-verified networks (M2); L5X ≥ 90% (M3) | M1 | FR-011, FR-012, FR-019 |
| Q-02 | Precise-modelling share | ≥ 90% on pilots (*H*); reported on corpus | v0.5 | §10.1 |
| Q-03 | Slice recall | ≥ 95% | M4 | FR-030 |
| Q-04 | Slice precision and slice false-positive rate | FP rate documented, ≤ 20% target | M4 | FR-030 |
| Q-05 | Feeder recall (standard tags read by safety, and their writers) | 100% on corpus | M4 | FR-021, FR-031 |
| Q-06 | Impact recall | ≥ 95% | M5 | FR-035 |
| Q-07 | Impact false-positive rate | ≤ 20% target; noise class 0% | M5 | §10.1, R-12 |
| Q-08 | Unknown rate | Expected unknowns match; unexpected unknowns ≤ 5% (*H*) | M5 | FR-035, NFR-040 |
| Q-09 | Diff noise rate | 0 | M2 (IR hash), M5 (diff) | FR-032 |
| Q-10 | Evidence-path validity | 100% of affected verdicts | M5 | FR-036 |
| Q-11 | Determinism | 100% identical hashes | M1 | FR-042, NFR-010 |
| Q-12 | Performance | 2,000 POUs < 5 min; diff+impact < 30 s; ≤ 8 GB | M4 | NFR-001…003 |
| Q-13 | Fuzzing hours | ≥ 0.5 h crash-free per parser per release; 30 min clean at M1 | M1 | NFR-020 |
| Q-14 | Vendor-compare reconciliation | Every mismatch raises a blocking finding | M5 | FR-040 |

### 2.4 Exact definitions

#### Q-01 Parse coverage (per format and language)
- **Eval set** `F(fmt, lang)`: all corpus files of that format and language in the open set, tiers S and A, excluding files in `synthetic/_security/` (malformed on purpose).
- **Parsed** = the parser returns an IR with no fatal error, every element of the file is either modelled or listed as widened/opaque with a location, and no element is dropped silently (PRD FR-001, FR-014).
- `Q-01 = |parsed files| / |F(fmt, lang)|`, reported per (format × language × namespace version), for example SimaticML × F_LAD × FlgNet/v5.
- Also reported per unit (block/routine) and per network, because one file can hold many units.
- **Hand-verified networks (M2):** a network counts if its folded equations match hand-written expected equations exactly (after canonical ordering of commutative operands) and every IR node keeps its `UId` (FR-012).

#### Q-02 Precise-modelling share
- `Q-02 = networks and statements modelled without widening / all networks and statements`, per project and per SF slice (FR-017).

#### Q-03 Slice recall, Q-04 slice precision and false-positive rate
For each project and SF, with `T_in` = elements labelled `in`, `T_w` = labelled `widen_ok`, `P` = predicted slice elements (assignment keys):
- **Slice recall** `= |P ∩ T_in| / |T_in|`.
- **Slice precision (strict)** `= |P ∩ T_in| / |P|`.
- **Slice false-positive rate, strict** `FP_strict = |P \ T_in| / |P| = 1 − precision`. This is the PRD §10.1 definition ("share of slice elements not on a true safety path"). The ≤ 20% target applies to `FP_strict`.
- **Slice false-positive rate, spec** `FP_spec = |P \ (T_in ∪ T_w)| / |P|`. Elements the spec does not ask for. Any value above 0 is a precision defect against the spec; it is listed, not gated, until M5.
- **Aggregation:** micro-average over all (project, SF) pairs in the open set (gated) and in the hold-out set (reported at gates). Also report the macro-average and the **minimum per-SF recall**.
- Variables are reported as a secondary metric with the same formulas.
- Not counted: IR temporaries with no source anchor.

#### Q-05 Feeder recall
- `T_feed` = set of (standard tag, writer element) pairs in `feeder_truth`; `P_feed` = pairs the tool lists (FR-031).
- Report recall, precision, and **external-path flag accuracy** (tags marked external in truth and flagged "external write path" by the tool).
- Also check that the set of standard tags read by the safety program equals the truth set (FR-021).

#### Q-06 Impact recall
- Denominator: all pairs with class `safety_relevant` (the seed lies on an `in` path of that SF in the base or the mutant version).
- **Hit:** the tool's verdict for that SF is `affected` or `unknown`.
- `Q-06 = hits / |safety_relevant pairs|`. This is "the share of seeded safety-relevant mutations flagged as affected or unknown for the right safety function". A flag on another SF does not count as a hit.
- Also reported: **strict impact recall** (hits with `affected` only), per operator, per program, per vendor format, and on the hold-out set.
- `known_limit` pairs (change not visible in exports by design) are excluded from Q-06 and reported separately with the reconciliation result (Q-14).

#### Q-07 Impact false-positive rate
- **Neutral mutation:** a mutation whose expected verdict is `not_affected` for every SF of its project (classes `neutral_off_path` or `neutral_noise` for all pairs).
- **Headline** `Q-07 = neutral mutations with at least one SF verdict "affected" / all neutral mutations`. This is "mutations with no safety effect flagged as affected". Target ≤ 20%.
- **Noise class** `Q-07n` = same formula restricted to `neutral_noise` mutations (MO-15, MO-16). **Target 0%; hard gate.**
- **Pair-level FP** = pairs with expected `not_affected` and tool verdict `affected` / all such pairs (secondary).
- **Equivalence flag rate** (reported, not in Q-07): `equivalent_on_path` pairs flagged `affected` / all such pairs. Under PRD FR-035 a change inside a slice is `affected` even if behaviour is the same. The Boolean semantic classification (F-033) attaches "behaviour unchanged" as advisory evidence but never lowers the verdict in v1 (ANALYSIS_SPEC AN-07). We report this number separately so the headline FP rate is not hidden and not inflated. A target is set at v1.
- Pairs with class `widening_induced` are in neither Q-06 nor Q-07; they are counted in Q-08.

#### Q-08 Unknown rate
- `U_all = pairs with verdict unknown / all pairs`.
- `U_expected` = unknown where truth verdict is `unknown` (spec-mandated, for example opaque blocks in SYN-13). Must equal truth (100%).
- `U_unexpected = unknown where truth is affected or not_affected / all pairs whose truth is not unknown`. Target ≤ 5% (*H*) on programs without opaque or widened constructs.
- Every unknown must state its reason as defined in ANALYSIS_SPEC §g.3: `mapping` (V1), `widened` with the widened construct (V3), or `content not visible` with the opaque unit (V4) (FR-035, FR-017).

#### Q-09 Diff noise rate
- **Neutral version pairs:** (a) versions in the same `equivalence_group` (TIA re-export without edits; SimaticML vs SIMATIC SD of the same block; `ExportSetting` `None` vs `WithDefaults`); (b) MO-16 layout mutants (Section 5).
- `Q-09 = neutral pairs for which the semantic diff reports ≥ 1 change / all neutral pairs`. Target 0 (FR-032). Also report the total count of spurious changes.
- Before the diff exists (M2), the same pairs must give an identical canonical IR hash.

#### Q-10 Evidence-path validity
For every pair with tool verdict `affected` and class `safety_relevant`:
- the path starts at a changed element and ends at an output of that SF;
- every hop maps to an element labelled `in` or `widen_ok` for that SF;
- every hop carries a label from the edge-kind list in ANALYSIS_SPEC §b.2 (FR-036 names the four main ones: same scan / next scan / other task / via instance);
- if the manifest gives `evidence_must_include` or `evidence_hop_kinds`, they appear.

`Q-10 = valid paths / affected safety_relevant pairs`. Target 100%.

#### Q-11 Determinism
- **Output hash:** SHA-256 of the canonical analysis output defined in `ANALYSIS_SPEC.md` / NFR-010 (no wall-clock, host name, path or thread data inside hashed content).
- **Matrix per corpus project and mutation pair:** 100 runs on Linux and 100 runs on Windows (PRD FR-042; ADR-0014); thread counts 1, 2 and the maximum; runs with input files given in shuffled order and from a different absolute path; different locale and time-zone settings.
- `Q-11 = (project, configuration) cells in which all hashes are identical / all cells`. Target 100%. One mismatch fails the build.

#### Q-12 Performance
- **Reference machine:** the reference laptop in ARCHITECTURE §2.3 (x86-64, 4 physical cores, 16 GB RAM, NVMe SSD; still an ASSUMPTION to confirm with pilots). CI uses the CI benchmark runner defined there.
- **Measures:** wall time of full analysis (parse, graph, slices for all mapped SFs) for the synthetic scale project at 500, 1,000, **2,000** and 4,000 POUs; per-phase time; peak resident memory; diff + impact time for a change touching ≤ 10 blocks with a cached baseline.
- **Targets:** 2,000 POUs < 5 min (NFR-001); diff + impact < 30 s (NFR-002); peak memory ≤ 8 GB (NFR-003). Median of 5 runs after one warm-up run.
- **Synthetic scale project generator** (`tools/corpus-gen`, ARCHITECTURE §18 and §21; a test tool, never shipped):
  1. Input: a config file (POU count, seed, mix parameters) and the catalogue templates SYN-01 … SYN-12.
  2. It builds a machine of N "stations". Each station instantiates some safety patterns (E-stop zone, guard doors, light curtain with muting, drives with STO) and standard code: sequencers, conveyors, HMI handling, alarm handling, recipe/parameter DBs, communication blocks.
  3. Default mix (*H*, to be replaced by aggregate statistics measured in pilots with consent): about 10% F-blocks; languages LAD 40%, FBD 15%, SCL 35%, F_LAD/F_FBD 10%; call depth up to 6; multi-instances in 30% of FBs; 5 to 40 networks per LAD/FBD block; one F-runtime group, one cyclic main OB, two cyclic interrupt OBs.
  4. Output: SimaticML (FlgNet/v5, Interface/v5, StructuredText/v4) and SIMATIC SD text, plus a ground-truth manifest whose slices the generator knows by construction.
  5. Same config and seed → byte-identical output; the output hash is recorded in the report.
  6. Generated files are labelled `generated`, not native. Before M4, a sample of 20 generated blocks is imported into a licensed TIA Portal we own to confirm they are accepted (if it is not accepted, we fix the generator and record it).

#### Q-13 Fuzzing hours
- **Parsers fuzzed separately:** SimaticML document and FlgNet, SimaticML StructuredText token stream, SCL/ST text, SIMATIC SD `.s7dcl`, SIMATIC SD `.s7res`, L5X (from M3), archive intake (zip).
- **Crash:** panic, abort, sanitizer report, input taking > 10 s (*H*), memory above the configured limit, or a limit (size, depth, entity) not enforced.
- `Q-13` = cumulative crash-free CPU hours per parser on the release-candidate commit, with the seed corpus taken from the open corpus. Target ≥ 0.5 h per parser per release (PRD §10.1), 30 min clean at M1, growing later.
- Every crash input is minimised and added to `synthetic/_security/` as a regression test.
- Separate deterministic tests (not fuzzing): XXE, billion-laughs, deep nesting, huge attribute, zip bomb, path traversal (NFR-020).

#### Q-14 Vendor-compare reconciliation
- For mutations with `vendor_compare_expected`, the harness feeds that hand-authored list as the "vendor compare result" (FR-010). Each difference to LogicProof's changed-F-block list must create exactly one blocking finding (FR-040). Target 100%.
- How the real Siemens compare lists changes is only partly known (research/04 §2.8). The authored lists are our expectation, and pilots check them against real compare output.

### 2.5 Statistics and sample sizes
- Every recall is reported with a **95% Wilson score interval**.
- Gates use the **point estimate** (as the master prompt states targets), but a gate is only valid with **≥ 400 safety-relevant pairs** in the open set. With 400 pairs, an observed 95% has a lower bound of about 92.4%; an observed 98% has a lower bound of about 96.1% (computed for this plan).
- Per-operator recall is reported when an operator has ≥ 10 safety-relevant pairs. At M5, no operator may be below 90% (*H*); any lower value is a finding with a root cause.
- Each program has at least one on-path and one off-path mutation per applicable operator.

---

<a id="3-ground-truth"></a>
## 3. (b) Ground-truth format

### 3.1 Files
- One manifest per corpus project: `corpus/synthetic/<project-id>/ground-truth.yaml` (or `.json`).
- Schema: `corpus/schema/ground-truth.schema.json`, JSON Schema draft 2020-12, `$id` `urn:logicproof:corpus:ground-truth:1.0.0`. The schema file is the normative definition; it is not repeated here field by field.
- YAML rules: YAML 1.2, safe load, no anchors, aliases or custom tags; quote any value that YAML 1.1 could read as a Boolean (`yes`, `no`, `on`, `off`). The harness converts YAML to JSON and validates the JSON.
- The frozen hash is the SHA-256 of the canonical JSON (sorted keys, UTF-8, no insignificant whitespace) without the `reviews` array.

### 3.2 Top-level fields
| Field | Content |
|---|---|
| `schema_version` | `1.0.0` |
| `project` | id, title, tier (S or A), vendor, `catalogue_ref` (SYN-NN), `holdout`, provenance (authors, date, method `native_export`/`generated`/`hand_written`/`public`, tool and version, a statement that no vendor code was copied), licence |
| `versions` | base versions with artefacts (path, SHA-256, format, language, namespace versions) and an optional `equivalence_group` |
| `tasks` | expected unit → task / OB / F-runtime-group mapping (FR-018) |
| `safety_functions` | id, name, inputs, **outputs (slice criteria)**, optional required level and stop category (informational) |
| `elements` | the labelled elements: id, kind, locator, `decoy` flag |
| `slice_truth` | per SF and version: label per element (`in` / `out` / `widen_ok`), witness path and hop kinds for `in`, rationale for every label; default label `out` |
| `feeder_truth` | standard tags read by safety, the reads, and every writer with an `external` flag |
| `expected_coverage` | constructs that must be opaque, widened or treated as a boundary |
| `mutations` | id, operator, variant, base version, placement, method, generator seed, artefacts, seed elements, `detectable`, `expect_zero_changes`, expected changes (kind, categories, old/new), **expected verdict per SF with acceptable set, class and rationale**, optional evidence checks, optional vendor-compare list |
| `reviews` | who, role, date, scope, result, reason for change, manifest hash |

### 3.3 Locators and authoring markers
- SimaticML `UId`s are assigned by TIA at export and are network-local (research/08 §1.7). We cannot know them when we write the truth. So the corpus uses **authoring markers**: the network title contains `LP:<id>` (LAD/FBD), or a line comment `// LP:<id>` sits directly above an SCL statement.
- The harness **binder** reads the export and maps each marker to vendor keys (compile-unit ordinal, `UId`s of the coils/boxes, SCL line). It is a small, separate tool, not part of the analyser.
- **The analyser must never use markers.** A *marker-blind check* strips all `LP:` text from titles and comments and re-runs the analysis: verdicts and slices must be identical (otherwise the build fails).
- Comment-only mutations (MO-15) keep markers unchanged.
- Variable paths are lists of components, never split on dots (names such as `Safety.DataFromStandard` contain dots; research/08 §1.2).

### 3.4 Labelling rules
1. Label by the reference semantics, not by intuition about "safety". A read of a safety output for an HMI lamp is `out` (forward only).
2. Every `in` label has a witness path, and every label has a rationale of at least one sentence.
3. `widen_ok` only where `ANALYSIS_SPEC.md` names the widening rule; the rationale cites the rule ID.
4. List all decoy elements explicitly as `out` with a rationale, so the default does not hide them.
5. Where research marks an instruction's pins or semantics `UNVERIFIED`, the manifest says so in the rationale, and the project cannot enter the gated set until it is verified (Section 4.2).

### 3.5 Checks the harness adds beyond the schema
- Every referenced id exists; ids are unique; `acceptable` contains `verdict`.
- Every SF of the project has exactly one expected verdict per mutation.
- Artefact hashes match the files.
- Each marker binds to exactly one network or statement.
- The `in` labels are closed under the witness paths (every element on a witness path is `in`).
- A mutation with `placement: on_path` has at least one seed element labelled `in` (base) or a new element on an `in` path (mutant); `off_path` has none.

### 3.6 Example (shortened; the full version, with real hashes and all elements, was validated against the schema)
```yaml
schema_version: "1.0.0"
project:
  id: SYN-02-GUARD-DOOR
  title: "Guard door with interlock and guard locking"
  tier: S
  vendor: siemens
  catalogue_ref: SYN-02
  holdout: false
  provenance:
    authors: ["corpus author A"]
    created: "2027-01-10"
    method: native_export
    tool: "TIA Portal V20 + STEP 7 Safety V20"
    no_vendor_code_statement: "Written from scratch. No vendor sample, library block or manual text copied."
  licence: LicenseRef-LogicProof-Internal
versions:
  - id: BASE
    equivalence_group: G1
    artefacts:
      - {path: siemens/simaticml/F_GuardDoor.xml, sha256: "<64 hex>", format: simaticml,
         language: F_LAD, namespace_versions: ["FlgNet/v5", "Interface/v5"]}
safety_functions:
  - {id: SF-01, name: "Guard door open -> STO axis M1", inputs: [E-DOOR-SW1], outputs: [E-STO-M1]}
elements:
  - id: E-DOOR-OK
    kind: assignment
    locator: {unit: "F_GuardDoor", network: {tag: "LP:GD-N02"},
              target: {scope: local, unit: "F_GuardDoor", path: ["doorClosed"]}}
  - id: E-LAMP
    kind: assignment
    decoy: true
    locator: {unit: "Main", network: {tag: "LP:GD-N20"}, target: {scope: global, path: ["HMI", "DoorLamp"]}}
  # ... E-DOOR-SW1, E-STO-M1
slice_truth:
  - sf: SF-01
    version: BASE
    default_label: out
    members:
      - {element: E-DOOR-OK, label: in, witness_path: [E-DOOR-OK, E-STO-M1], hop_kinds: [intra_scan],
         rationale: "Direct operand of the STO release network."}
      - {element: E-LAMP, label: out, rationale: "Display only; no path to E-STO-M1."}
mutations:
  - id: M-0001
    operator: MO-01
    variant: a
    base_version: BASE
    placement: on_path
    method: file_patch
    generator: {name: lp-mutate, version: "0.1.0", seed: 1}
    artefacts: [{path: mutations/M-0001/F_GuardDoor.xml, sha256: "<64 hex>", format: simaticml, language: F_LAD}]
    seed_elements: [E-DOOR-OK]
    detectable: true
    expect_zero_changes: false
    expected_changes: [{element: E-DOOR-OK, change_kind: modified, categories: [logic]}]
    expected:
      - {sf: SF-01, verdict: affected, acceptable: [affected, unknown], class: safety_relevant,
         evidence_must_include: [E-DOOR-OK, E-STO-M1],
         rationale: "Negation inverts the door-closed condition that releases STO."}
reviews:
  - {by: "corpus author A", role: author, date: "2027-01-10", scope: full, result: approved}
  - {by: "reviewer B", role: second_reviewer, date: "2027-01-12", scope: full, result: approved}
```

---

<a id="4-corpus"></a>
## 4. (c) Synthetic safety corpus catalogue

### 4.1 Authoring rules
1. **Tier S, self-authored** (POLICIES_DRAFT §3.1). Programs are written from scratch by us in licensed TIA Portal installs we own (V19, V20, V21 where available) with STEP 7 Safety. Rockwell versions follow at M3 in Studio 5000.
2. **No vendor code.** We do not copy Siemens application examples, Siemens code snippets, LSafe or other library blocks, Rockwell sample code, or text from vendor manuals or the PLCopen Safety PDF (POLICIES_DRAFT §3.2 rules 4–5, §5.1). The public files studied in research/08 are format references only; we do not copy their logic either. We use the behaviour described in PLCopen Safety Part 1 and in vendor manuals as *requirements*, and write our own logic. F-system instructions are inserted from the TIA instruction catalogue as a user would; whether exported files containing them may be shared outside the company is legal question L-14, so the corpus stays private.
3. **Native export first.** Each program is exported as SimaticML and, where the TIA version supports it, as SIMATIC SD. Whether F_LAD/F_FBD code blocks can be exported to SD is `UNVERIFIED` (research/02 §1.3; research/08 shows one third-party fixture) and is tested on our own install. Export via Openness on our own engineering PC is for building our corpus, not for "productive operation"; L-02/L-03 still apply and are noted. VCI export is the fallback.
4. **Markers** `LP:<id>` in network titles and SCL comments (Section 3.3).
5. **Two authors** for the gated set: at least four programs are written by a second author, and the hold-out programs by someone who did not write the analyser rules.
6. **Provenance file** per program: author, tool and version, date, method, the "no vendor code" statement, and an authoring log of any F-instruction used with the manual section that confirms its pins.
7. **Sizes:** 3 to 15 blocks per program, 5 to 60 networks; small enough to label by hand, large enough to have decoys and feeders.

### 4.2 What research supports about F-instructions
Only these facts are confirmed by our research. Everything else is `UNVERIFIED` and must be checked in the SIMATIC Safety V21.1 manual (research/02 lead verification) or the STEP 7 Safety help before a program uses it.

| Instruction / object | What we know | Source | Status for authoring |
|---|---|---|---|
| `ESTOP1` | Appears as a SimaticML `Part` with `Instance` and `Version="1.6"`; also in an SD fixture with `f_user_card`/`f_image_card` template values | research/08 §1.2, §2 | Name and encoding: confirmed. **Pins and stop-category behaviour: UNVERIFIED** |
| `FDBACK` | `Part` with `Version="1.5"`, `Instance` (multi-instance); output `ERROR` read as `#instContactor.ERROR` | research/08 §1.2, §1.5 | Name, encoding, `ERROR` output: confirmed. Other pins: UNVERIFIED |
| `ACK_GL`, `ACK_OP` | Appear as `Part` names | research/08 §1.2 | Names confirmed. **Pins and semantics: UNVERIFIED** |
| `TWO_H_EN` | Appears as a `Part` name | research/08 §1.2 | Name confirmed. **Pins and semantics: UNVERIFIED** |
| `SFDOOR` | Listed in the PRD instruction catalogue; recognised by simaticml-decoder | PRD F-014; research/03 §2 | Not observed in any sample. **UNVERIFIED** |
| Muting, enabling-switch, F-communication and other F-instructions | Not found in our research | — | **UNVERIFIED**. Do not use until verified. Author own logic instead |
| `ACK_NEC` | Seen as an actual parameter name in an SD fixture | research/08 edge case 19 | Name only. F-I/O DB contents: **UNVERIFIED** |
| F-block marking | `ProgrammingLanguage` `F_LAD`/`F_FBD` on block and compile unit; no F-signature in exports | research/08 §1.4 | Confirmed |
| F-runtime groups | Exist; Openness can list them; which OB calls the group and its priority: not researched | research/02 | Group: confirmed. **OB numbers and priorities: UNVERIFIED** |
| Timers in F_LAD/F_FBD | Not researched | — | **UNVERIFIED** which timer instructions F-blocks allow |
| Rockwell `ESTOP`, `DCS`, `LC`, `RIN`, `ROUT`, `CROUT` | Observed as mnemonics in L5X rungs | research/08 §3 | Mnemonics confirmed. **Operands and semantics: UNVERIFIED** (Rockwell manuals blocked, research/09) |
| Rockwell safety marking | `Class="Safety"` on Task, Program, Tag, AOI | research/08 §3 | Confirmed. `SafetyTagMap` seen only in a synthetic file: **UNVERIFIED** |

**Fallback rule:** if a vendor F-instruction is not verified in time, the program implements the behaviour in our own F_LAD/F_FBD logic from basic instructions (contacts, coils, S/R, edges, comparisons). This still tests the analysis; it only tests less of the instruction catalogue.

### 4.3 Catalogue overview
| ID | Program | Main safety functions | Main languages | Key analysis features tested |
|---|---|---|---|---|
| SYN-01 | E-stop, stop category 0 and 1 | SF: E-stop → STO (cat 0); E-stop → controlled stop then STO (cat 1) | F_LAD, F_FBD, LAD | latch and reset, timer preset, next-scan edges, two outputs per SF |
| SYN-02 | Guard door with interlock and guard locking | door open → STO; lock released only at standstill | F_LAD, LAD, SCL | dual channel, lock request from standard code, standstill feeder |
| SYN-03 | Light curtain with muting via sensors | interruption → stop, unless muting is valid | F_FBD, LAD, SCL | muting timer, muting enable from standard code, muting operator |
| SYN-04 | Two-hand control | press cycle only with both hands, simultaneity | F_LAD | `TWO_H_EN` or own logic; edge and time window |
| SYN-05 | Operating mode selection with safe reduced speed in setup | mode switch → speed limit select; auto only with guards closed | F_LAD, LAD, SCL | HMI mode request feeder, 1-of-n selector, comm boundary to drive |
| SYN-06 | Enabling device | motion in setup only with enabling switch in middle position | F_LAD | mode × enabling AND, decoy enable lamp |
| SYN-07 | Safe torque off via drive + contactor feedback | STO drive 1/2; contactor feedback monitoring | F_LAD, F_FBD | user FB with multi-instances, `FDBACK`, struct outputs |
| SYN-08 | Acknowledgement and reintegration | reset after E-stop needs acknowledgement; F-I/O reintegration | F_LAD, LAD | HMI acknowledgement feeder, edge on reset, `ACK_GL`/`ACK_OP` (if verified) |
| SYN-09 | Standard-code feeders A: HMI and parameters | timer preset and limits from HMI / parameter DB feed SFs | LAD, SCL, DB, F_LAD | HMI-writable path, parameter DB start values, preset feeders |
| SYN-10 | Standard-code feeders B: interlocks and other CPU | standard interlock feeds a safety input; data from another CPU | LAD, FBD, SCL, F_FBD | comm boundary, cross-task write, FR-031 feeder list |
| SYN-11 | Decoy logic | none new (reuses SYN-02 SF) | LAD, FBD, SCL | look-alike names, forward-only reads, dead code, uncalled block |
| SYN-12 | Tasks and scans | SF fed through a cyclic interrupt OB and a latch | LAD, SCL, F_LAD | cross-task edges, next-scan latch, OB reassignment |
| SYN-13 | Opaque and widened constructs | SF through a protected block, STL, indirect addressing | SCL, STL, LAD | unknown verdict, coverage report, `widen_ok` labels |
| SYN-14 | Combined cell (hold-out) | 6 SFs from SYN-01/02/03/05/07/08 sharing logic | all | integration, shared stop logic, overlapping slices |
| SYN-15 | Format and language equivalence | same SF in LAD, FBD and SCL; SimaticML and SD; two TIA versions | LAD, FBD, SCL | cross-format consistency, diff noise, equivalence groups |

### 4.4 Program descriptions

Names below are our own. "On-path seeds" and "off-path seeds" are the element locations where mutations are placed (Section 5.1). The expected slice is listed as `in` / `out` / `widen_ok` highlights; the manifest lists every element.

#### SYN-01 E-stop with stop category 0 and 1
- **Purpose:** the most common pattern; latch, reset and a timed second output. Stop categories 0 and 1 are used as defined in IEC 60204-1 (standard not read for this plan; definitions from domain knowledge, `UNVERIFIED` wording).
- **Siemens structure:**
  - `F_EStopZone1` (F_LAD): dual-channel E-stop input from F-DI (`EStop_S1_ch1`, `EStop_S1_ch2`); E-stop evaluation with `ESTOP1` if its pins are verified, otherwise own logic: latch `estopLatched` set by loss of input, reset by an acknowledged reset edge; output `stoSelect_cat0` immediately; output `stoSelect_cat1` after a delay `T_Cat1Delay` (timer instruction per Section 4.2).
  - `F_Outputs` (F_FBD): writes the STO bits of drives M1 and M2 and a contactor output.
  - `Main` (LAD, standard): HMI lamp from `estopLatched` (decoy), reset push-button read from standard I/O, written to `DataToSafety.resetReq`.
- **Safety functions:** SF-01 "E-stop → STO M1 (cat 0)"; SF-02 "E-stop → controlled stop, then STO M2 after delay (cat 1)".
- **Slice criteria:** `F_DriveData.sto_M1`, `F_DriveData.sto_M2`, `Contactor_K1`.
- **Expected slice:** `in`: both E-stop channels, latch networks, reset edge, `DataToSafety.resetReq` and its standard writer (reset button network), delay timer and its preset (SF-02 only). `out`: HMI lamp, E-stop counter in `Main`.
- **On-path seeds:** channel contacts, latch S/R coils, reset edge, timer preset, output coils. **Off-path seeds:** lamp network, counter.
- **Rockwell equivalent (M3):** safety task routine with `ESTOP`-type instruction (mnemonic observed, semantics `UNVERIFIED`) or own RLL (`XIC/XIO/OTL/OTU/TON`); outputs via `ROUT`/`CROUT` if verified; standard routine for the reset button.

#### SYN-02 Guard door with interlock and guard locking
- **Siemens structure:**
  - `F_GuardDoor` (F_LAD): dual-channel door switch (`Door_S1_ch1/ch2`) with discrepancy check (own logic, or `SFDOOR` if verified); lock feedback `Door_Lock_FB`; `doorClosedLocked := doorClosed AND lockFeedback`; STO release only if `doorClosedLocked`.
  - `FB_DoorLockRequest` (SCL, standard): requests unlocking when the operator presses "open door" on the HMI **and** the standard standstill signal `Axis.standstill` is true. Writes `DataToSafety.unlockReq`.
  - `F_LockControl` (F_LAD): drives the locking solenoid output from `unlockReq` and a safe standstill condition (own logic).
- **SFs:** SF-01 "door open → STO M1"; SF-02 "guard locking: door stays locked while motion possible".
- **Criteria:** `F_DriveData.sto_M1`; `LockSolenoid_Q`.
- **Expected slice:** SF-02 `in` includes `FB_DoorLockRequest` statements writing `unlockReq`, the HMI tag `HMI.OpenDoorReq` (external writer) and `Axis.standstill` (standard feeder). SF-01 `in` does not include the HMI request (no path to `sto_M1` unless the lock feedback depends on it: the manifest decides by the authored wiring).
- **On-path seeds:** door channel contacts, lock feedback contact, `unlockReq` SCL condition, standstill comparison constant. **Off-path seeds:** door lamp (`HMI.DoorLamp`), door-open counter.
- **Rockwell:** `DCS` for the dual-channel switch (semantics `UNVERIFIED`), own RLL for locking.

#### SYN-03 Light curtain with muting via sensors
- **Siemens structure:**
  - `F_LightCurtain` (F_FBD): OSSD channels from F-DI; muting with two muting sensors `MS1`, `MS2` (own logic, because no muting instruction is verified): muting starts when both sensors activate within a window `T_MuteWindow`, lasts at most `T_MuteMax`, and needs `DataToSafety.mutingEnable`.
  - `Conveyor` (LAD, standard): `mutingEnable := ConveyorRunning AND NOT ConveyorFault`.
  - `FB_ParamLoad` (SCL, standard): copies `T_MuteMax_HMI` from the HMI into the parameter DB (feeder for SYN-09-style preset path).
- **SF:** SF-01 "light curtain interrupted and not validly muted → stop conveyor and STO".
- **Criteria:** `F_DriveData.sto_Conv`.
- **Expected slice:** `in`: OSSD channels, both muting sensors, window and max timers with presets, `mutingEnable` and the conveyor networks writing it, `ConveyorRunning` feeders. `out`: muting lamp, conveyor speed display.
- **On-path seeds:** muting AND terms (MO-14), timer presets, OSSD contacts. **Off-path seeds:** muting lamp blink logic, conveyor speed scaling.
- **Rockwell:** `LC` mnemonic (observed; semantics `UNVERIFIED`) plus own RLL muting.

#### SYN-04 Two-hand control
- **Siemens structure:** `F_TwoHand` (F_LAD): two dual-contact push-buttons; press release `pressEnable` only if both are pressed within a simultaneity window and released in between cycles. Use `TWO_H_EN` if its pins are verified; else own logic (edges, timer). Standard `Main` shows the cycle count (decoy).
- **SF:** SF-01 "press stroke only with two-hand actuation".
- **Criteria:** `PressValve_Q`.
- **Expected slice:** `in`: all four contacts, window timer and preset, edge memories (next-scan), release latch. `out`: cycle counter, HMI messages.
- **Seeds:** on-path: contact negations, window preset, set/reset of the release latch; off-path: counter.
- **Rockwell:** no two-hand instruction verified → own RLL.

#### SYN-05 Operating mode selection with safe reduced speed in setup
- **Siemens structure:**
  - `F_ModeSelect` (F_LAD): key switch with three positions on F-DI (`Mode_Auto`, `Mode_Setup`, `Mode_Service`), 1-of-n plausibility (own logic). In setup: `selectSafeSpeed := TRUE` written to the drive's safety telegram data, modelled as a communication boundary (PRD §9.2 L10; drive-integrated safety itself is out of scope, L11).
  - `ModeManager` (SCL, standard): HMI mode request `HMI.ModeReq`, validated against the key switch for display and for the **standard** sequence; it writes `DataToSafety.autoAllowed` (standard feeder read by `F_ModeSelect` for auto mode release).
  - `F_AutoRelease` (F_LAD): auto mode motion allowed only if `Mode_Auto AND guardsClosed AND DataToSafety.autoAllowed`.
- **SFs:** SF-01 "setup mode → safe reduced speed selected"; SF-02 "auto mode motion only with guards closed".
- **Criteria:** `F_DriveTelegram.selectSLS`; `F_DriveData.sto_M1`.
- **Expected slice:** SF-02 `in` includes `ModeManager` statements writing `autoAllowed` and `HMI.ModeReq` (external). SF-01 `in`: key-switch channels, plausibility logic. `out`: mode text for HMI, mode change log.
- **Seeds:** on-path: plausibility comparisons, `autoAllowed` condition (MO-08 bypass from HMI), key-switch rewire (MO-09). Off-path: mode text, log.
- **Rockwell:** own RLL in the safety task; standard program writes a tag read by the safety task (mapping mechanism `UNVERIFIED`).

#### SYN-06 Enabling device
- **Siemens structure:** `F_Enabling` (F_LAD): three-position enabling switch (dual channel; behaviour from domain knowledge) AND `Mode_Setup` (from SYN-05 pattern) → `jogAllowed`; standard `JogControl` (LAD) uses `jogAllowed` and HMI jog buttons to command motion; decoy `EnableLamp` and a standard tag `EnablingActive_HMI` with a look-alike name.
- **SF:** SF-01 "motion in setup only with enabling switch held".
- **Criteria:** `F_DriveData.sto_M1` (released only with `jogAllowed` in setup).
- **Expected slice:** `in`: enabling channels, mode inputs, `jogAllowed`. `out`: `JogControl` (it reads the safety result, forward only), `EnablingActive_HMI`, lamp.
- **Seeds:** on-path: channel negation, AND term removal (MO-03); off-path and decoy: lamp, look-alike tag.
- **Rockwell:** own RLL; `ENPEN`-style instruction not researched → `UNVERIFIED`, not used.

#### SYN-07 Safe torque off via drive, with contactor feedback
- **Siemens structure:**
  - `F_DriveSTO` (F_FBD, user FB, own design): inputs `stopRequest`, `ack`; outputs `stoSelect`, `fault`; used as two multi-instances `instDrive1`, `instDrive2` inside `F_Machine`. It writes the STO bit into a safety data structure for the drive telegram (comm boundary; telegram layout not modelled).
  - Contactor `K1` monitored with `FDBACK` (instance `instK1`); `#instK1.ERROR` contributes to a fault stop.
  - `F_Machine` (F_LAD): `machineFault` is the OR of the contactor feedback error and both drive faults (a generic pattern, designed and written by us).
- **SFs:** SF-01 "stop request → STO drive 1"; SF-02 "stop request → STO drive 2"; SF-03 "contactor welded → fault stop".
- **Criteria:** `F_DriveTelegram1.sto`, `F_DriveTelegram2.sto`, `Contactor_K1`.
- **Expected slice:** instance-sensitive: a change inside `instDrive1`'s actual parameters is `in` for SF-01 only; a change inside the FB type is `in` for both SF-01 and SF-02.
- **Seeds:** on-path: instance swap (MO-10), FB body change, feedback time preset; off-path: drive diagnostics text block.
- **Rockwell:** AOI in the safety task with two instances; `ROUT`/`CROUT` for outputs if verified.

#### SYN-08 Acknowledgement and reintegration
- **Siemens structure:**
  - `F_Ack` (F_LAD): user acknowledgement from `DataToSafety.ackReq` (written by standard code from an HMI button), edge-detected; reset of E-stop latch (SYN-01 pattern) and of the door fault latch (SYN-02 pattern). If verified, `ACK_OP` for the HMI acknowledgement and `ACK_GL` for F-I/O reintegration; otherwise own logic, and F-I/O reintegration is left out of the gated set (F-I/O DB variables `UNVERIFIED`).
  - `HmiHandling` (SCL, standard): `ackReq := HMI.AckButton AND NOT HMI.AckButton_old` (an edge written in standard code; next-scan memory).
- **SFs:** SF-01 "no restart after E-stop without acknowledgement"; SF-02 "no restart after door fault without acknowledgement".
- **Criteria:** the reset of the latches that gate `sto_M1`.
- **Expected slice:** `in`: `HmiHandling` statements, `HMI.AckButton` (external writer), edge memories (`next_scan` hops). `out`: acknowledgement counter, message texts.
- **Seeds:** on-path: edge type (P→N), set/reset swap, bypass that sets `ackReq` permanently (MO-08); off-path: message buffer.
- **Rockwell:** `RIN` (reset input, mnemonic observed, semantics `UNVERIFIED`) or own RLL.

#### SYN-09 Standard-code feeders A: HMI-written mode and parameters, parameter DB, timer preset from HMI
- **Siemens structure:**
  - `ParamDB` (global DB, standard): `T_Cat1Delay`, `T_MuteMax`, `SpeedLimitSetup`, with start values.
  - `HmiParams` (SCL, standard): copies HMI values into `ParamDB` after a range check (`IF HMI.T_Cat1Delay >= T#500ms AND HMI.T_Cat1Delay <= T#5s THEN …`).
  - `F_Delay` (F_LAD): reads `DataToSafety.T_Cat1Delay` (copied from `ParamDB` by standard code `CopyToSafety`) as the timer preset of the cat-1 stop.
  - `ModeFromHmi` (LAD, standard): `HMI.ModeReq` → `DataToSafety.modeReq`.
- **SF:** SF-01 "cat-1 stop timing"; SF-02 "auto mode release" (as SYN-05).
- **Criteria:** `F_DriveData.sto_M2`; `F_DriveData.sto_M1`.
- **Expected slice:** `in`: range-check statements, `ParamDB` start values (`parameter` elements), `CopyToSafety`, HMI tags (external), the timer preset. `out`: `SpeedLimitSetup` (read only by the standard speed controller in this program).
- **Feeder truth:** every `DataToSafety.*` member with all its writers, `external: true` for HMI paths.
- **Seeds:** on-path: range-check constants and operators (MO-04/05), DB start value (MO-19), HMI bypass of the range check (MO-08); off-path: `SpeedLimitSetup`.
- **Rockwell:** standard program writes tags that the safety task reads (mechanism `UNVERIFIED`).

#### SYN-10 Standard-code feeders B: standard interlock feeding a safety input, data from another CPU, cross-task writer
- **Siemens structure:**
  - `InterlockLogic` (FBD, standard): `processInterlockOK := PressureOK AND NOT ToolChangeActive AND RemoteCellReady`.
  - `RemoteCellReady` comes from a communication area filled by data from another CPU (modelled as a comm boundary element; we do not model the other CPU, PRD L10).
  - `F_ProcessStop` (F_FBD): stops the axis when `DataToSafety.processInterlockOK` is false.
  - `Diagnostics` (SCL, standard, in a cyclic interrupt OB): also writes `DataToSafety.processInterlockOK := FALSE` on a sensor timeout (cross-task writer).
- **SF:** SF-01 "process interlock lost → stop axis".
- **Criteria:** `F_DriveData.sto_M3`.
- **Expected slice:** `in`: `InterlockLogic`, the comm boundary element, `Diagnostics` write (`cross_task` hop). `out`: diagnostics counters.
- **Seeds:** on-path: new write from another task (MO-13), rewire of `PressureOK` (MO-09), comm area offset change (MO-09 variant); off-path: counters.
- **Rockwell:** periodic standard task writes a tag read by the safety task.

#### SYN-11 Decoy logic
- **Purpose:** measure false positives against code that looks related but is not.
- **Siemens structure (added to a copy of SYN-02):**
  - D1 `HmiStatus` (LAD): copies safety outputs and latches into HMI tags (forward only).
  - D2 `EStop_OK_HMI` written in standard code; the safety program reads `EStop_OK` (look-alike name, different tag).
  - D3 `SafetyStatistics` (SCL): counts E-stops and door openings.
  - D4 `F_Helper_Unused` (standard FC, F-like name, never called).
  - D5 a standard network skipped by an unconditional jump that writes `DataToSafety.unlockReq` (label `widen_ok` if `ANALYSIS_SPEC.md` does not use constant jump conditions; otherwise `out`).
  - D6 `Safety_Timer_Display` (TON with "Safety" in the name) for an HMI blink.
  - D7 a copy of safety status into a send buffer to another CPU (forward only).
- **SF:** reuses SYN-02 SF-01 and SF-02.
- **Expected slice:** all decoys `out` (D5 per spec rule), each listed with a rationale.
- **Seeds:** decoy placement for every applicable operator; all expected `not_affected`.
- **Rockwell:** same decoys in standard routines; a standard tag with a name like a safety tag.

#### SYN-12 Tasks and scans
- **Siemens structure:**
  - `Main` (OB, cyclic main): `ConveyorLogic` (LAD) sets `zoneClear` with a latch (S/R) from a sensor edge; the latch is read one network **before** it is written, so the safety-relevant value arrives in the next scan.
  - `FastTask` (cyclic interrupt OB): `PositionMonitor` (SCL) writes `DataToSafety.axisInZone`.
  - F-runtime group: `F_ZoneGuard` (F_LAD) reads `zoneClear` and `axisInZone`.
- **SF:** SF-01 "axis in forbidden zone while zone not clear → STO".
- **Criteria:** `F_DriveData.sto_M4`.
- **Expected slice:** `in` with `next_scan` hop for the latch and `cross_task` hop for `axisInZone`. Task truth lists the unit → task mapping.
- **Seeds:** on-path: move a block from `Main` to `FastTask` (MO-12), move logic across scans (MO-11), add a writer from another task (MO-13); off-path: blink generator in `FastTask`.
- **Rockwell:** continuous task + periodic task + safety task.

#### SYN-13 Opaque and widened constructs
- **Siemens structure:**
  - `FB_Vendorish` (standard FB we write ourselves and protect with know-how protection in our own project; no third-party block) on the path to a safety feeder. Exported interface only (expected per research/02; no native KHP sample observed, research/08 "Not observed": the export shape is checked on our install).
  - `STL_Legacy` (STL block we write) computing a feeder.
  - `ArrayFeeder` (SCL): writes `Feeders[idx]` with a variable `idx`; the safety program reads `Feeders[3]`.
  - A `VARIANT`/`ANY` parameter path, if the TIA version supports it in our block design.
- **SF:** SF-01 "feeder-dependent stop".
- **Expected:** `expected_coverage` lists each construct; slice labels `widen_ok` where the spec widens; mutations upstream of opaque blocks expect `unknown` (class `widening_induced`); a change inside the protected block is `detectable: false`, class `known_limit`, with a `vendor_compare_expected` list if the block were an F-block (here it is standard, so reconciliation is not applicable and the miss is reported as a limitation, PRD L1).
- **Rockwell:** source-protected AOI (our own, protected by us), indirect array index.

#### SYN-14 Combined cell (hold-out)
- **Purpose:** integration test and realism; shared stop logic, overlapping slices, 6 SFs. Written by a second author; kept in the hold-out set.
- **Structure:** SYN-01, 02, 03, 05, 07 and 08 patterns combined in one CPU with one F-runtime group, shared `F_Outputs`, shared acknowledgement, and standard code for two stations.
- **Expected slice:** overlapping `in` sets; mutations in shared logic expect `affected` for every SF whose slice contains them.

#### SYN-15 Format and language equivalence
- **Structure:** one safety feeder function written three times: LAD, FBD and SCL (same truth table), each exported as SimaticML and SIMATIC SD, from two TIA versions where available (for example V19 and V21: FlgNet/v5 in both per research/08 §1.1).
- **Expected:** all versions in one `equivalence_group`: identical slice results (after mapping to element keys) and zero semantic changes when diffed (Q-09). Refactor mutations (LAD → SCL rewrite of the same logic, MO-18) expect behaviour unchanged.

### 4.5 Public tier-A items
Public items marked "may commit" in research/08 (listed in `corpus/LICENSES.md`) are used for **parse coverage, golden IR tests and diff-noise tests**, not for safety recall, because they have no independent safety-function register. The jmeyer F_FBD files (V16, Apache-2.0) may get small ground-truth manifests for slicing, labelled `PUB-…`, after licence intake. No file is added by this plan.

---

<a id="5-mutations"></a>
## 5. (d) Seeded mutation operators

### 5.1 Placement
- **on_path:** the seed element is labelled `in` for at least one SF in the base version, or the mutation creates an element that lies on an `in` path in the mutant version (for example a new bypass branch).
- **off_path:** the seed element is `out` for every SF in both versions.
- **decoy:** off-path, inside SYN-11 decoys or decoy elements of other programs.
- **widened:** the seed reaches an SF only through a construct the spec widens.
- **none:** whole-file or project-level changes (comment, layout, re-export).
- Seed locations are chosen deterministically (fixed seed) by stratified sampling over the labelled elements of each program, so each operator gets on-path and off-path placements in each program where it applies.

### 5.2 Expected-verdict rules
These rules turn a placement into expected verdicts. `ANALYSIS_SPEC.md` is the authority; if it differs, the rules here are updated, not the other way round.

| Rule | Situation | Expected verdict per SF | Acceptable | Class |
|---|---|---|---|---|
| R1 | Behaviour-changing seed on an `in` path of the SF (base or mutant) | affected | affected, unknown | safety_relevant |
| R2 | Seed not on any path of the SF in either version | not affected | not affected | neutral_off_path (if no SF is affected) |
| R3 | Seed reaches the SF only through a `widen_ok` construct | unknown (or affected if the spec widens to affected) | unknown, affected | widening_induced |
| R4 | Comment-only or layout-only change, or neutral re-export | not affected, **and zero semantic changes** | not affected | neutral_noise |
| R5 | Consistent rename on a path (same identity, same addresses and types) | not affected; the diff reports a rename, not delete + add | not affected, affected | equivalent_on_path |
| R6 | Equivalence-keeping refactor on a path | affected under the structural rule (FR-035); semantic class "behaviour unchanged" attached as advisory evidence, never lowering the verdict in v1 (ANALYSIS_SPEC AN-07) | affected, unknown | equivalent_on_path |
| R7 | New dependence added (bypass, new writer, new task writer) | affected (seed in the **mutant** slice) | affected, unknown | safety_relevant |
| R8 | Dependence removed (contact deleted, writer deleted) | affected (seed in the **base** slice) | affected, unknown | safety_relevant |
| R9 | Initial value or retain flag change on a path | affected, category `restart_only` (PRD L12) | affected, unknown | safety_relevant |
| R10 | Change not visible in exports (inside a protected block) | per what is visible; the pair is excluded from recall | any | known_limit |

Additional rules:
- If a mutation is `safety_relevant` for one SF and off-path for another, each pair follows its own rule. Impact recall counts the first; the pair-level FP counts the second.
- For R1, R7, R8 and R9, the evidence path must pass Q-10.
- Each mutation also lists expected changes with change categories (FR-039), checked for localisation (FR-033).

### 5.3 Operator catalogue
Forms: **S** = SimaticML LAD/FBD (FlgNet), **C** = SCL (SimaticML StructuredText or SD), **D** = SIMATIC SD rungs, **R** = Rockwell L5X (from M3).

| ID | Operator | Forms (examples) | On-path rule | Off-path rule | Category |
|---|---|---|---|---|---|
| MO-01 | Flip a contact or negation | S: add/remove `Negated Name="operand"` or `Negated` on a box pin; D: `Contact` ↔ `I_Contact`; C: add/remove `NOT`; R: `XIC` ↔ `XIO` | R1 | R2 | logic |
| MO-02 | Replace a contact operand with another existing tag of the same type | S/D/C/R: operand swap | R1 (old or new operand on path) | R2 | logic |
| MO-03 | Remove or insert a series contact / AND term | S: drop an `A` input or contact; C: drop `AND x`; R: remove an `XIC` | R8 / R7 | R2 | logic |
| MO-04 | Change a comparison operator | S: `Gt` → `Ge`, `Eq` → `Ne`; C: `>` → `>=`; R: `GRT` → `GEQ` | R1 | R2 | parameter_limit |
| MO-05 | Change a constant (limit, literal, comparison value) | S: `ConstantValue`; C: literal; R: rung literal | R1 | R2 | parameter_limit |
| MO-06 | Change a timer preset (literal, or swap TON ↔ TOF) | S: `PT` operand value; D: `pt :=`; C: `PT :=`; R: `TON(t,pre,acc)` preset | R1 | R2 | timing_preset |
| MO-07 | Swap set and reset | S: `SCoil` ↔ `RCoil`, `Sr` ↔ `Rs` (dominance reading `UNVERIFIED`, research/08); R: `OTL` ↔ `OTU` | R1 | R2 | logic |
| MO-08 | Add a bypass OR term from an HMI-writable tag | S: new parallel branch / `O` input with `HMI.*` tag; C: `OR HMI.Bypass`; R: branch `[… ,XIC(HMI_Bypass)]` | R7; FR-037 rule "HMI-writable tag on a safety path" also expected (v1) | R2 (bypass on a decoy) | hmi_writable_path, logic |
| MO-09 | Rewire an input | Tag-table address change; swap two channel operands; change comm-area offset | R1 | R2 | io_address |
| MO-10 | Change a call target or instance | S: `CallInfo Name` to a same-interface FB; instance DB or multi-instance swap; R: AOI instance swap | R1 | R2 | logic |
| MO-11 | Move logic across scans (introduce or remove a latch; move a write after its read) | S/D: reorder networks; S: replace coil with `SCoil`/`RCoil` pair; C: move statement | R1; evidence path must contain `next_scan` | R2 | logic |
| MO-12 | Change task / OB assignment | Move a block call from the main OB to a cyclic interrupt OB or back; R: move routine to another task | R1; evidence path must contain `cross_task` where a cross-task edge results | R2 | configuration |
| MO-13 | Add a write to a safety-read standard tag from another task | New network or statement in another task writing a `DataToSafety.*` member | R7 with `cross_task` hop | not applicable (by definition on path) | logic |
| MO-14 | Change a muting condition | Add/remove a muting-sensor term; change `T_MuteMax`; change muting-enable source | R1 / R7 / R8 | R2 (muting lamp) | logic, timing_preset |
| MO-15 | Comment-only change | Block/network comment or title (markers kept), SCL line comment, member comment, multilingual text in another culture | R4 | R4 | comment_only |
| MO-16 | Layout-only change | TIA re-export without edits; consistent `UId` renumbering; reorder `Wire` sinks (driver stays first); whitespace and indentation; BOM; `DocumentInfo`/`Created`; `ID` renumbering; `ExportSetting` change; SD `.s7res` re-layout | R4 | R4 | layout_only |
| MO-17 | Rename with the same semantics | Rename a tag, member, instance or block, with all references updated | R5 | R5 (not affected) | rename |
| MO-18 | Equivalence-keeping refactor | Reorder OR/AND terms; De Morgan; double negation; split a network with a temp variable; extract to an FC; rewrite LAD logic as SCL (SYN-15) | R6 | R2 | logic |
| MO-19 | Change a parameter DB start value, initial value or retain flag | DB `StartValue`; `Remanence`; SD `VAR RETAIN` | R1 (DB value read at runtime) or R9 (initial/retain) | R2 | parameter_limit or restart_only |
| MO-20 | Add or delete dead code | Add a network writing an unused variable; delete a network whose target is never read | R2 (unless the target is read on a path: then R7/R8) | R2 | logic |
| MO-21 | Change inside a know-how-protected or source-protected block | Edit our own protected block body | R10 | R10 | — |

Notes:
- **Parts order** inside a FlgNet network is not used as a layout mutation, because whether TIA evaluates in `Parts` order is `UNVERIFIED` (research/08 §1.8, open question 1). Wire **sink** order is treated as layout because the first child is the driver and the others are sinks (research/08 §1.2); this is an inference and is confirmed by a TIA re-export test before MO-16 enters the gated set.
- **Method:** every operator has a `file_patch` implementation (fast, many mutants) and, for the gated set, at least 20% of mutants per operator are made in TIA and re-exported (`tia_edit_reexport`), so the real export noise is in the test. A sample of `file_patch` mutants is imported into TIA to confirm they are valid.
- **Suite size at M5:** about 40 mutations per program × 15 programs ≈ 600 mutations; at least 400 safety-relevant pairs in the open set (Section 2.5); at least 60 noise mutations (MO-15/16) and 30 renames/refactors.

---

<a id="6-harness"></a>
## 6. (e) Test harness, CI and regression gates

### 6.1 Components (test tools; never shipped in the product)
Where `lp-corpus-check`, `lp-bind`, `lp-mutate` and `lp-eval` live is not yet fixed: ARCHITECTURE §21 has no slot for them (candidates: `tools/` in this repository, or the corpus repository). Open decision D-07 in `docs/architecture/CONSISTENCY_REVIEW.md`.

| Tool | Job |
|---|---|
| `lp-corpus-check` | Validates manifests against the schema, runs the checks in Section 3.5, verifies artefact hashes, checks licence files for public items |
| `lp-bind` | Binds `LP:` markers to vendor keys; separate from the analyser |
| `lp-mutate` | Applies operators as deterministic file patches from a seed; writes mutant artefacts and their manifest entries |
| `tools/corpus-gen` | Synthetic scale project generator (Q-12; name and location per ARCHITECTURE §21) |
| `lp-eval` | Corpus runner: calls the product CLI, maps outputs to elements, computes metrics, writes the report |
| reference simulator (Should) | Independent scan-cycle simulator for the truth cross-check (Section 6.7) |

All are written in our own code, deterministic, and run offline.

### 6.2 Run flow of `lp-eval`
1. Load the corpus at a pinned commit; run `lp-corpus-check`; stop on any error.
2. For each project version: run `logicproof analyse` (PRD FR-080 CLI) with the confirmed mapping derived from the manifest's SFs; capture canonical JSON output and its hash.
3. For each mutation: run `logicproof diff --impact` base → mutant; capture JSON (and SARIF).
4. Map IR nodes to element keys through source anchors and the binder's table; unknown keys count as `out`.
5. Compute Q-01 … Q-14; compare with the committed baseline (`eval/baseline.json`).
6. Write `eval-report.json`, `eval-report.md` (and HTML later), and JUnit XML for CI.
7. Run the marker-blind check on a fixed 10% sample of projects and mutations.

### 6.3 Report format (`eval-report.json`)
- `meta`: tool version, rule-set version, instruction-catalogue version, corpus commit, manifest hashes, harness version, reference-machine id; `timestamps` kept in a separate block that is excluded from the report hash.
- `metrics`: each Q-id with value, numerator, denominator, 95% interval where relevant, target, pass/fail.
- `breakdowns`: per program, per SF, per operator, per format/language/namespace version, per class.
- `misses`: every safety-relevant pair not flagged, with seed, SF, expected witness path and the tool's output.
- `false_positives`, `unexpected_unknowns`, `noise_changes`, `invalid_paths`: full lists.
- `determinism`: hash per configuration cell.
- `performance`: per size and phase.
- `delta`: change against baseline per metric; list of newly failing and newly passing items.
- The report text follows the wording rules (FR-070 lint runs on it).

### 6.4 CI integration
| Stage | When | Content | Time budget (*H*) |
|---|---|---|---|
| PR fast | every pull request | schema and corpus checks; golden tests; noise suite (all MO-15/16); a fixed 50-mutation sample; malicious-file tests; plus the ADR-0014 determinism gate (synthetic corpus, 100 runs on Linux and on Windows, shuffled input order and thread counts) as a separate job | < 10 min (determinism job budget set in Phase 3) |
| Nightly | every night on main | full open suite; determinism 100 runs Linux + 100 runs Windows × thread matrix on the full corpus; fuzzing 1 h rotating over parsers; scale benchmark on the reference runner | < 4 h |
| Release | release candidate | nightly content + **hold-out set** + ≥ 0.5 h fuzzing per parser on the RC commit + full performance series; produces the per-release validation report (Section 8) | as needed |

The corpus lives in a separate private repository (POLICIES_DRAFT §3) and is pulled at a pinned commit. CI runners for the corpus have no internet egress (NFR-030).

### 6.5 Regression thresholds that fail the build
| Check | Fails when |
|---|---|
| Impact recall Q-06 | point estimate < 95%, **or any previously flagged safety-relevant pair is now missed** (ratchet) |
| Slice recall Q-03 | < 95%, or any previously found `in` element is now missing |
| Noise Q-07n / Q-09 | any change reported or any `affected` verdict on a noise mutation or neutral re-export |
| Impact FP Q-07 | > 20%, or + 2 percentage points against baseline (*H*) |
| Slice FP_strict Q-04 | > 20% from M4, or + 2 points against baseline (*H*) |
| Unexpected unknowns Q-08 | + 2 points against baseline (*H*) |
| Evidence paths Q-10 | any invalid path |
| Determinism Q-11 | any hash mismatch |
| Marker-blind check | any difference |
| Parse coverage Q-01 | below the milestone gate, or any file that parsed before now fails |
| Golden tests | any mismatch not approved in the same pull request |
| Performance Q-12 | > 10% slower or > 10% more memory than baseline on the reference runner (*H*), or above NFR targets |
| Fuzzing Q-13 | any crash (the input is added as a regression test) |
| Corpus integrity | schema error, hash mismatch, missing licence file |
| Wording lint | prohibited claim in report text (FR-070) |

The baseline file changes only through a pull request that states why, reviewed by the evaluation lead.

### 6.6 Golden and snapshot tests
- **Parser goldens:** input file → canonical IR JSON. Includes all public tier-A items once committed, and every edge case in research/08 "Parser edge cases".
- **Network equation goldens (M2):** ≥ 30 networks with **hand-written** expected equations, covering contacts, coils, S/R coils, P/N edges, timers, counters, EN/ENO, negated pins, `Sr`/`Rs`, coil chaining, fan-out wires, `OpenCon`, F-system `Part`s, `Call`s and multi-instances (FR-012).
- **Slice and impact snapshots:** per project and mutation, the canonical JSON output.
- **Provenance flag on each golden:** `hand_written` or `tool_accepted`. M2 networks must be `hand_written`. A `tool_accepted` golden needs a line-by-line review note.
- **Update rule:** a snapshot update must be in its own commit with a reason and reviewer approval; the reviewer checks that the new snapshot is correct, not just different.

### 6.7 Cross-checking the ground truth (Should, before M5)
- An **independent reference simulator** (different author from the analyser) executes base and mutant versions of synthetic programs scan by scan with random input sequences (fixed seeds), timers modelled in scan counts.
- If SF outputs ever differ between base and mutant, the pair must be labelled `safety_relevant`; otherwise the truth is flagged for review.
- No difference observed does **not** prove neutrality; it is informational.
- Only instructions with verified semantics are simulated (Section 4.2); others make the program ineligible for this check.
- This follows research/03 §E (differential testing against an independent oracle).

---

<a id="7-pilots"></a>
## 7. (f) Real-project validation in pilots

### 7.1 Goal
Find out whether LogicProof misses anything on real code, and how noisy it is there. The synthetic corpus cannot show this alone.

### 7.2 Preconditions (POLICIES_DRAFT §7)
- Signed NDA and pilot agreement; data processing agreement if counsel requires it (L-20).
- LogicProof installed offline **on a machine on customer premises or controlled by the customer**.
- A named functional-safety (FS) engineer: the customer's, or our FS advisor working on site under the NDA.
- The customer has a safety-function register (or we build one with them in the mapping journey J2) and has historic changes with vendor compare results and test records.

### 7.3 Protocol
1. **Select changes:** 3 to 10 real, already accepted changes per pilot, chosen by the customer before seeing any tool output. Record why each was chosen.
2. **Blind manual analysis first:** the FS engineer does the impact analysis the usual way (Siemens §11.10 step 2 or the customer's procedure) and writes down, per change: affected SFs, affected elements, tests to repeat. They do not see LogicProof output yet.
3. **Tool run:** LogicProof analyses the same baseline and changed versions with the confirmed mapping.
4. **Reconciliation:** for every difference, the FS engineer and the controls engineer decide together:
   - **tool miss** (SF affected, tool said not affected) → P0 defect, stop-the-line (PRD R-03);
   - **human miss** (tool found an affected SF the manual analysis missed) → counted as "side effect found" (PRD §10.2);
   - **tool false positive** (tool said affected; adjudicated no effect) → with reason;
   - **mapping error** (wrong or missing SF mapping, PRD L15);
   - **out of scope** (a known limitation, PRD §9.2, for example drive parameters).
5. **Vendor compare check:** LogicProof's changed F-blocks vs the vendor compare list (FR-040); any vendor-listed change we missed is a P0 defect.
6. **Optional on-site seeded mutations:** with written consent, `lp-mutate` runs on a copy of the customer project on the customer machine. Labels are produced by the FS engineer for a sample (for example 30 mutants) by hand. Only aggregate numbers leave the site.
7. **Measure:** known misses (target 0), impact FP rate on real changes, unknown rate, precise-modelling share (Q-02), vendor-compare agreement (100%), time per change before and after, mapping effort.
8. **Feedback loop:** every miss, FP pattern or parse failure is reproduced in a **new synthetic program or mutation written by us** (never with customer code) and added to the corpus with a ground-truth entry.

### 7.4 Privacy rules
- Customer code, exports, screenshots and logs never leave the customer premises or customer-controlled machine.
- No cloud services touch customer data: no cloud LLMs, online diff or XML tools, pastebins or translation services (POLICIES_DRAFT §7.2).
- What may leave, only after the customer approves the exact text in writing: aggregate metrics, anonymised defect descriptions in our own words, timing data.
- No customer data in our repositories, the corpus, bug trackers, chat tools, or any model training.
- An access log is kept for the pilot; all copies are deleted at the end with written confirmation (POLICIES_DRAFT §7.4).
- LogicProof runs with no telemetry and no network (NFR-030).

### 7.5 Pilot validation record
One record per pilot, stored at the customer: changes analysed, manual results, tool results, reconciliation table with decisions and names, metrics, limitations hit, defects raised. A summary with aggregate numbers only goes into `docs/validation/` after approval.

---

<a id="8-tool-confidence"></a>
## 8. (g) Tool-confidence argument outline

> **ASSUMPTION PENDING REVIEW BY A FUNCTIONAL-SAFETY EXPERT.** This is an outline, not a qualification. The IEC 61508-3 text was not read (the clause number usually given for offline tool classes, 7.4.4, is `UNVERIFIED`; research/01 §B5, concept §3.3). No claim of qualification may be made in any customer-facing text (POLICIES_DRAFT §6.2).

### 8.1 Claim (proposed)
LogicProof, used as described in its tool safety manual, is an offline **support tool** whose errors can **fail to reveal** a safety-relevant change but cannot **introduce** an error into executable code. This matches the T2 class as described in our research (concept §3.3; PRD NFR-080). Siemens points external tools that handle safety-related project data to the IEC 61508-3 offline-tool requirements (research/04 §2.8, warning S070, lead-verified).

### 8.2 Argument structure
| # | Sub-claim | Argument | Evidence (from this plan and the PRD) |
|---|---|---|---|
| A1 | No path into executable code | Read-only; no write-back to TIA, Studio 5000 or PLCs; no code generation | Architecture (ARCHITECTURE.md); agent API allowlist test (FR-004); PRD non-goals |
| A2 | The tool's intended use and limits are defined | Tool safety manual: inputs, outputs, use cases, known limitations, required independent measures | PRD §9.2; NFR-080 (b) |
| A3 | Errors of the tool are unlikely | Specified semantics; rule-based, deterministic; widening instead of guessing; unknown never shown as not affected | ANALYSIS_SPEC; Q-08; Q-11; NFR-012 |
| A4 | The error rate is measured | Seeded mutation suite with independent ground truth, hold-out set, confidence intervals, per-release validation report | Sections 2, 3, 5, 6; Q-06 with Wilson interval |
| A5 | Remaining tool errors are likely detected by independent measures | Vendor-compare reconciliation (blocking); mandatory functional test of changed safety parts; human review of every finding; four-eyes approval | FR-040; Q-14; PRD J3–J4; research/07 (functional test in vendor procedure) |
| A6 | The tool is under configuration control | Versioned tool, rule set and instruction catalogue; reproducible outputs; archived versions | FR-015, FR-042, NFR-011 |
| A7 | Field experience is collected and acted on | Pilot protocol; defect process that informs customers of analysis defects; corpus grows from every defect | Section 7; NFR-080 (e) |

### 8.3 Related frameworks (analogies only)
- ISO 26262-8 tool confidence (TI/TD/TCL): LogicProof would be TI2; a TD1 argument rests on A5 (concept §3.2; exact table text `UNVERIFIED`).
- DO-330: a tool that can only fail to detect an error is in the lowest-rigour group (concept §3.1; `UNVERIFIED`).

### 8.4 What the FS expert must decide
1. Is T2 the right class, given that engineers may *narrow* the revalidation scope based on our output?
2. Which evidence and validation-report content does an assessor expect for a T2 tool?
3. Is the seeded-mutation recall, with its confidence interval, acceptable evidence, and at what level?
4. Does Siemens' Openness restriction (L-03) affect the argument when the optional export agent is used?

---

<a id="9-acceptance"></a>
## 9. (h) Acceptance criteria per milestone

Milestone order follows PRD §12.2 and ADR-0001 (M0 → M1 → M2 → M4 → M5 → M6-lite → M7 → M3 → M8; full M6 is part of v1). Each gate gets the `lp-eval` report for its scope.

| Milestone | Acceptance criteria (all must pass) |
|---|---|
| **M1 – IR + ST/SCL parser** | Q-01 ≥ 95% of corpus ST/SCL files parse (SCL from SimaticML StructuredText rebuilt to text, SD SCL bodies, and tier-A public SCL once committed), reported per namespace version · every IR node maps to file, line and column (checked on all goldens) · parser goldens pass · fuzzing 30 min clean per new parser (Q-13) · malicious-file set rejected safely · determinism of IR output: 100 runs Linux + Windows, thread matrix (Q-11) · ground-truth manifests for SYN-01, 02, 09 and 15 reviewed and frozen (truth before tool) · harness `lp-corpus-check` and `lp-eval` skeleton running in CI |
| **M2 – SimaticML LAD/FBD (+ SD, F_LAD/F_FBD)** | ≥ 30 **hand-written** network goldens pass, covering the list in Section 6.6, both FlgNet/v4 and v5 · Q-01 for SimaticML LAD/FBD/F_LAD/F_FBD ≥ 95% of corpus files (*H*) and SD LAD/FBD reported · unknown instructions widen and appear in the coverage report (FR-014) · neutral variants (equivalence groups, MO-16) give identical canonical IR hashes · known gaps documented in the limitations page · fuzzing 30 min clean for FlgNet and SD parsers · all 15 manifests drafted; at least 10 reviewed and frozen |
| **M4 – Safety-relevance slicing** | Q-03 slice recall ≥ 95% (micro, open set) with interval and min per-SF recall reported; hold-out reported · Q-04 FP_strict documented, ≤ 20% target, FP_spec listed · Q-05 feeder recall 100% on SYN-09/10 with correct external flags · task assignment matches `tasks` truth (FR-018) · `widen_ok` and coverage expectations met for SYN-13 · Q-12: 2,000-POU scale project < 5 min, ≤ 8 GB · marker-blind check passes · determinism matrix passes |
| **M5 – Semantic diff + impact** | Q-06 impact recall ≥ 95% on ≥ 400 safety-relevant pairs (open set), Wilson interval reported, no operator < 90% (*H*); hold-out reported and within 3 points of open set (*H*) · Q-07 headline ≤ 20% target (documented if missed, with causes) · Q-07n = 0 and Q-09 = 0 (hard) · renames reported as renames (MO-17) · equivalence flag rate reported · Q-08 expected unknowns 100%, unexpected ≤ 5% (*H*) · Q-10 evidence-path validity 100% · Q-14 reconciliation creates a blocking finding for every mismatch · NFR-002 diff + impact < 30 s · determinism matrix passes on all mutation pairs · FS advisor reviewed ≥ 20% of manifests (*H*) · first per-release validation report produced |
| **M6 – Evidence pack** (M6-lite in v0.5: record + verify) | **Tamper test:** for every element of a generated pack and its manifest, deterministic single-byte flips at 20 positions (*H*), truncation, element reorder, element removal, signature removal and key substitution → `logicproof verify` fails 100% and names the element (FR-063) · untouched pack verifies with egress blocked · re-running from archived inputs reproduces the output hash recorded in the pack (NFR-011) · pack carries tool, rule-set and catalogue versions, input hashes, output hash and the id of the validation report for that tool version · wording lint passes (FR-070) · export reviewed against the MR Annex III §1.1.9 / §1.2.1 checklist by the FS advisor (human review, recorded) |
| **M7 – Web app** | Journeys J1–J6 pass end to end with egress blocked (NFR-030) · four-eyes rules of FR-053 enforced (approver ≠ author, ≠ reviewer unless the policy allows it; re-authentication; reason) · stale-approval tests: every FR-054 invalidator (input snapshot, mapping, validation plan, rule set, disposition) returns the record to `In review` · Unknown never shown as not affected in UI (FR-035, NFR-040) · accessibility checks of DESIGN_SYSTEM §10 pass · determinism matrix still passes |
| **M3 – Rockwell L5X** | Q-01 L5X ≥ 90% of corpus files parse · Rockwell ground-truth manifests (safety task routines, R-form mutants of Section 5.3) reviewed and frozen · Q-03 and Q-06 reported on the Rockwell subset against the same targets as Siemens (*H*) · fuzzing 30 min clean for the L5X parser · precondition from PRD §12.2 recorded: Rockwell manuals checked by hand |
| **M8 – Pilot-ready release** | Full release-stage run (Section 6.4) incl. hold-out set and ≥ 0.5 h fuzzing per parser · per-release validation report published (Section 8) · offline air-gap install and full journey pass (FR-083, NFR-031) · all M1–M7 and M3 gates still pass on the release candidate |

---

<a id="10-open"></a>
## 10. Limits of this plan, open questions

**Limits.**
1. Synthetic programs are written by people who know the analysis. Real code is messier. Pilots (Section 7) are the check; the hold-out set and second authors reduce the bias.
2. Recall on seeded mutations measures what our operators can express. Real changes can combine operators; SYN-14 and pilots cover some of this.
3. Several F-instructions are `UNVERIFIED` (Section 4.2). Until checked, programs use own logic, so the instruction catalogue is less tested.
4. Rockwell rows are plans only; Rockwell facts are partly unverified (PRD L14).
5. "True dependence path" is defined by our reference semantics. If the semantics are wrong (for example FlgNet evaluation order), truth and tool can be wrong together. Mitigation: TIA re-export experiments for open semantic questions, and the reference simulator.

**Open questions.**
| # | Question | Owner |
|---|---|---|
| E-01 | Pins and semantics of `ESTOP1`, `ACK_GL`, `ACK_OP`, `TWO_H_EN`, `FDBACK`, `SFDOOR`; which muting and enabling instructions exist; which timers are allowed in F-blocks | Lead (V21.1 manual on a licensed install) |
| E-02 | Can F_LAD/F_FBD code blocks be exported to SIMATIC SD in V20/V21? | Lead (hands-on test) |
| E-03 | Does TIA evaluate a FlgNet network in `Parts` order? Is wire sink order really free? | Lead (re-export experiment) |
| E-04 | Do the TIA / Studio 5000 EULAs restrict storing our own exported XML in a private corpus (L-14)? | Counsel |
| E-05 | Should the corpus be a separate repository now, or a folder until Phase 3? (`corpus/README.md`) | **Answered by ADR-0013**: separate private repository `logicproof-corpus` |
| E-06 | Reference hardware and the CI runner calibration | **Answered by ARCHITECTURE §2.3** (reference laptop and CI benchmark runner; values still an ASSUMPTION to confirm with pilots) |
| E-07 | Acceptable evidence level for a T2-style argument (Section 8.4) | FS advisor |
| E-08 | How does the Siemens offline compare report changed F-blocks, exactly, for the reconciliation test? | Pilot 1 |
| E-09 | Real distributions (POUs, languages, F-share) for the scale generator | Pilots (aggregate only, with consent) |

---

<a id="11-sources"></a>
## 11. Sources

Internal (all in this repository, read 2026-12-15):
- `LOGICPROOF_MASTER_PROMPT.md` §8, §9, §12, §16.
- `docs/product/02-PRD.md` §5–§7, §9, §10, §12, §13.
- `docs/product/01-concept-exploration.md` §3.1–§3.3, §5.3.
- `docs/research/02-plc-formats.md` (SIMATIC SD scope; Openness; Safety V21.1 manual lead verification).
- `docs/research/03-analysis-techniques.md` §1, §3, §B–§E.
- `docs/research/04-competition.md` §2.8 (Siemens safety manual §11.9, §11.10, warning S070).
- `docs/research/05-oss-and-corpus.md` §1, §4, §5.
- `docs/research/08-format-samples.md` (encodings, F-instructions observed, edge cases, corpus manifest).
- `docs/research/09-gap-closing-log.md` (Rockwell sources blocked).
- `docs/legal/POLICIES_DRAFT.md` §3, §5, §6, §7; `docs/legal/OPEN_QUESTIONS.md` (L-02, L-03, L-05, L-14, L-20).
- `docs/decisions/ADR-0001-gate1-product-scope.md`.

External (as cited in the research files above; access date 2026-12-15 as recorded there):
- SIMATIC Safety V21.1 programming and operating manual (11/2026, A5E02714440-AS): https://support.industry.siemens.com/dl/files/126/54110126/att_915537/v7/ProgFAILenUS_en-US.pdf
- PLCopen Safety Part 1 v2.10: https://plcopen.org/system/files/downloads/plcopen_safety_part_1_version_2.10.pdf (used only as a behaviour reference; no text copied).
- Public sample repositories: see `docs/research/08-format-samples.md` "Sources" and `corpus/LICENSES.md`.

Computed for this plan: Wilson score interval values in Section 2.5 (standard binomial formula, z = 1.96).
