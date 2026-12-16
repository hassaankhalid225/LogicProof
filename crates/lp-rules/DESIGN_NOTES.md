# lp-rules design notes

`lp-rules` runs the versioned safety rule set (`rulesets/safety-rules.json`) on a project
model and its dependence graph, and reports **flags** for a person to review (PRD F-037 /
FR-041; ARCHITECTURE §5; ANALYSIS_SPEC §e.3; ADR-0036). The rule specification is
`RULES.md`; these notes record the design decisions (RU-xx). The decisions about the
integration (impact, record binding, CLI, snapshot metadata) are in ADR-0036 and in
the design notes of those crates (lp-impact IM-21/IM-22, lp-evidence EV-24, lp-safety
SB-16/SB-17). All fixtures are SYNTHETIC.

## Public API

```rust
pub struct RuleSet { id, version, content_hash, rules: Vec<RuleDef> }   // RuleSet::builtin(), parse(&str)
pub struct RuleDef { id, version, name, title, severity, blocking, needs, name_stems, name_tokens }
pub fn check(&RuleSet, Input) -> RuleReport;
pub fn check_version(&RuleSet, &ProjectModel, &Catalogue, &Register, &Hints, &GraphOptions) -> RuleReport;
pub fn functions_from_register(&ProjectModel, &Register) -> Vec<FunctionInput>;
pub struct Input<'a> { model, graph, boundary, functions, external, timer_changes: Option<&[TimerChange]> }
pub struct RuleReport { rule_set, rules: Vec<RuleResult>, findings: Vec<Finding> }
impl RuleReport { new, blocking, needs_review, to_value, to_json, hash, render_text }
pub struct Finding { id, rule, rule_version, severity, blocking, function, location, op, source_refs, change, path, path_widened, evidence, message }
```

## Decisions

**RU-01 Rules flag; they never decide.** The rule report is a separate section. It is not an
input of `lp-impact` verdicts, of `not_analysed`, of the revalidation scope or of any
hash other than its own. `lp-impact` tests assert that the impact report with and without
`--rules` is identical apart from the `rules` member (lp-impact IM-21). Severity is the
rule's own label, not a risk rating of the machine. Texts say "flags", "may", "looks like";
never "unsafe", "violation of <standard>" or "compliant".

**RU-02 Built-in rule set only (v1).** The file is parsed strictly (no unknown, duplicate or
missing members, rules in order RC-01..RC-04, no floats) and compiled in with
`include_str!`. The check code and the parameters live in one repository version, so a
customer cannot load a file whose parameters do not match the code. Customer rule sets are
deferred (RULES.md §5). `content_hash` is the `analysis` hash of the canonical parsed file;
the report, the impact JSON and record-binding/3 carry id, version and hash.

**RU-03 One version, the CI graph.** The checks read the new version's context-insensitive
ScanDG. It over-approximates every instance-sensitive slice (AN-03), so a dependence the
refined impact analysis would show is never missed by a rule. The price is possible
extra flags through merged contexts; those findings carry `path.widened: true`.
`check_version` builds the graph with the function outputs as extra seeds, exactly as
the impact analysis does, so both use the same nodes.

**RU-04 Safety path = backward slice of the function outputs.** Only confirmed functions
are used (as in `lp-impact`). A function whose outputs do not resolve is listed under
`not_checked` of every path rule with the resolver message; it is never silently skipped.

**RU-05 Unknown is never "no finding".** Each rule reports `checked`, `partial` or
`not-checked` with a reason, and lists what it could not check (at most 50, then a count).
The CLI exit code is 1 for any finding *and* for any rule that was not fully checked, so a
script cannot read "not checked" as "clean".

**RU-06 RC-01 writability has an explicit source order.** (1) The hints file
`external_access.writable` (a person's statement), (2) a writable class from the export
(`ExtClass::Writable`, e.g. L5X `ExternalAccess="Read/Write"`; its exact meaning is
UNVERIFIED and the evidence says so), (3) if the class is unknown and the hints list is not
marked `complete`, the location is listed as not checked. A location is never guessed
writable or read-only. The explanation path starts at the external writer node when the
graph has one (ANALYSIS_SPEC A-07), else at the reads.

**RU-07 RC-02 is token matching, not fuzzy matching.** Names and declaration comments are
split into tokens (separators, lower→upper case and letter↔digit changes) and compared
with whole-token entries and stems from the rule-set file. Deterministic and explainable
("matched: name token "muting" (entry muting*)"). Known limit: abbreviations (`BYP_1`) and
misspellings do not match. The rule is a prompt to look, not a search for every bypass.

**RU-08 RC-03 reuses the safety boundary.** The rule restates the lp-safety boundary data
(safety-class tags written by standard code, CL-01/CL-02; F-DB and confirmed F-I/O
standard writes) as findings with ids and paths, so the review workflow can track a
disposition per write. A write to unresolved storage (`standard_top_writers`) makes the
rule `partial`; a project without a safety program makes it `not-checked`. The boundary
diagnostics themselves are unchanged.

**RU-09 RC-04 needs a change set.** The draft rule "timer preset from a non-constant source"
(static) became deferred RC-07; RC-04 now flags a **change** of a timer preset whose
changed nodes lie in a function's slice (`Category::TimerPreset` change records). With one
version the rule is `not-checked` and says it needs two folders.

**RU-10 Finding ids come from the identity only.** Identity = rule, rule version, function,
location, op and change. Id = `RF-` + 16 hex digits of its canonical `analysis` hash.
Messages, paths, evidence and source line numbers are not part of it, so wording changes
or an edit elsewhere in the file keep the id, and a review disposition stays attached. A
new rule version changes the id on purpose. 64 bits make an accidental collision within one
report negligible; `RuleReport::new` also deduplicates and sorts, which a property test
checks.

**RU-11 Deterministic output.** BTree collections, sorted findings, canonical JSON
(lp-canon). No time, host or path data in the report. The golden test
(`tests/golden/rules-cell.json`) pins the full output on the cell fixture.

**RU-12 No analysis version change.** The rules are an optional output section; the impact
JSON without rules and every eval output fingerprint are unchanged (open, hold-out and
holdout2 output fingerprints identical before and after this work).

## Deviations and open questions

- The meaning of the L5X `ExternalAccess` attribute (whether `Read/Write` means writable by
  every HMI or communication partner) is UNVERIFIED (vendor documentation not in
  `docs/research/`; accessed 2026-12-16). The evidence text says so.
- GuardLogix handling of safety tags written by standard code remains UNVERIFIED (L-45);
  RC-03 flags only.
- The rules do not use the instance-sensitive refinement; a finding through merged
  contexts is marked `widened` but not removed.
- RC-05, RC-06, RC-07 and customer rule sets are deferred (RULES.md §5).
- The CLI text is English only, like the other CLI commands. EN/DE strings for rule titles
  will be needed when the web UI shows findings (owned by the review-workflow work).
