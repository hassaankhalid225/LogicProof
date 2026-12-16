# ADR-0036: Safety rule checks (lp-rules), record binding 3 and analysis-core fixes

- **Status:** Proposed (needs the lead's review; no gate is passed by this ADR)
- **Date:** 2026-12-16
- **Deciders:** rule engine / analysis core work package, for review by the lead engineer
- **Related:** PRD F-037 / FR-041; ARCHITECTURE §5; ANALYSIS_SPEC §e.3, §g.4 (V3);
  IR_SPEC IR-35; `crates/lp-rules/RULES.md` and `DESIGN_NOTES.md` (RU-01..RU-12);
  `crates/lp-impact/DESIGN_NOTES.md` IM-21, IM-22; `crates/lp-evidence/DESIGN_NOTES.md` EV-24;
  `crates/lp-safety/DESIGN_NOTES.md` SB-16, SB-17; ADR-0009 (signed records), ADR-0033
  (GuardLogix flags only)

## Context

FR-041 asks for rule checks that flag risky patterns on safety paths: each violation with
rule id, severity, location and evidence path, in a deterministic order, as canonical JSON.
`lp-rules` was a skeleton. The review workflow needs the findings in a form it can attach
dispositions to. The same work package had to fix three analysis-core gaps: a false
`register.input-not-read-by-safety` diagnostic for safety inputs read as AOI-call actuals,
snapshot metadata without the analysis version, and V3 unknowns that did not say where
the missing information is.

## Decisions

1. **A versioned, built-in rule set; rules flag, never decide.** `rulesets/safety-rules.json`
   (`logicproof.rule-set/1`, id `logicproof.safety-rules`, version `2026.1`) holds RC-01..RC-04
   with id, integer version, severity, `blocking` and parameters; the checks are code in
   `lp-rules`. The set's `content_hash` is the canonical `analysis` hash. The rule report is a
   separate section that no verdict reads (RU-01). Rules are LogicProof's own heuristics;
   regulation and vendor texts verified in `docs/research/` are cited as context only, never
   as a requirement the rule tests (RULES.md §3).
2. **The four v1 rules.** RC-01 externally writable location on a safety path; RC-02 bypass,
   muting or override signal written in standard code on a safety path; RC-03 safety data
   written outside the safety program; RC-04 **change** of a timer preset on a safety path.
   The earlier static RC-04 draft (preset from a non-constant source) becomes RC-07,
   deferred together with RC-05 and RC-06 (ANALYSIS_SPEC §e.3 updated).
3. **Facts the IR lacks come from a person, never from a guess.** HMI and communication
   writability comes from an optional `external_access {writable, complete, note}` member of
   the existing hints file (SB-17), or from the export's attribute, whose meaning is
   UNVERIFIED and labelled so. Without either, RC-01 is `not-checked` and lists the unknown
   locations. Every rule reports `checked`, `partial` or `not-checked`; a not fully checked
   rule is a review item and makes `logicproof rules check` exit 1 (RU-05).
4. **Findings for dispositions.** Every finding has `source: "rule"`, `blocking` (true for
   all v1 rules) and an id `RF-<16 hex>` derived from its canonical identity (rule, rule
   version, function, location, op, change), so the same violation keeps its id across runs
   and wording changes, and a new rule version gets new ids (RU-10).
   `Analysis::rule_findings()` in `lp-pipeline` returns them for the review workflow.
5. **Optional section in impact; no analysis version change.** `logicproof impact --rules`
   and `lp_pipeline::analyse_with_rules` add `impact.rules`. Without it the impact JSON and
   hash are byte-identical to before. `ANALYSIS_VERSION` stays `lp-analysis/4`: the eval
   output fingerprints of the open, hold-out and holdout2 sets are identical before and
   after this work.
6. **Record binding schema 3.** A record made with rule checks
   (`logicproof record --rules`) uses `logicproof.record-binding/3`: it binds the rule-set id,
   version and content hash, the count of not fully checked rules, and the finding ids with
   their `blocking` flag. Records without rules keep schema 1 or 2 byte for byte; verifiers
   accept 1, 2 and 3 and refuse a relabelled schema (EV-24). `verify` re-runs the rules only
   when the tool's rule set has the recorded content hash; otherwise it says the results are
   not comparable and names the recorded set.
7. **Safety-class reads and writes count for the register check (SB-16).** A safety-class
   tag read or written by safety code (e.g. as an AOI-call actual) is now evidence that the
   safety program uses it, which removes the false `register.input-not-read-by-safety`. The
   boundary JSON gains members only when non-empty.
8. **Snapshot metadata carries the analysis version.** `lp_pipeline::snapshot::SnapshotMeta`
   (`logicproof.snapshot-meta/1`) records the snapshot id, `project.sem` and every tool
   version including `analysis`; `reuse` says *rebuild*, with reasons, when any differs.
   No component persists derived snapshots yet (server stores ids; the analyzer re-derives
   per job); a future store (`lp-cas`, `lp-incr`) must call this check (IR-35 updated).
9. **V3 explanations name the missing information (IM-22).** The text "why widened" block
   lists each `lp-slice` incompleteness contributor with its source reference, capped at 20
   per block; JSON and hashes are unchanged. lp-eval reports show the short form per V3
   deviation.

## Alternatives considered

- **Rules as verdict inputs** (a finding turns *not affected* into *affected*): rejected;
  it would mix heuristics into the sound verdict rules and change every hash.
- **Customer-editable rule sets now:** deferred; v1 keeps the parameters and the code in one
  version (RU-02). The file format already allows a later extension.
- **Fuzzy name matching for RC-02:** rejected for v1; not explainable and not stable.
  Token and stem matching is deterministic; abbreviations are a documented limit.
- **Putting the full rule report into the binding:** rejected; it is already inside the
  bound impact report. The binding lists the ids so a signature visibly covers them.

## Consequences

- The server (`services/api`) and `lp-analyzer` still call `lp_pipeline::analyse` (rules
  off). Switching them to `analyse_with_rules` and adding dispositions for
  `Analysis::rule_findings()` is work for the review-workflow owner; the web app shows no
  rule findings yet.
- Rule titles and messages are English only (CLI). EN/DE Fluent strings are needed when the
  web app shows findings.
- UNVERIFIED and open: the L5X `ExternalAccess` semantics; GuardLogix behaviour for safety
  tags written by standard code (L-45); RC-02 misses abbreviated names (`BYP_1`).
- holdout2 unexpected unknowns stay at 3.4 % (65 / 1885). With the new explanations the
  report shows where they come from: 46 are on PRT, the L5X cell with source-protected
  content (opaque routines that may write anything, which are unknown by design and must stay
  so), 13 on GLX and 6 on PAL. Reducing the rest is separate analysis work.
