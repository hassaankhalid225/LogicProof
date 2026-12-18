# lp-report design notes

`lp-report` produces the change impact record of an analysis (PRD §8.3, FR-050, FR-060)
in three forms:

- one self-contained HTML file (EN or DE);
- canonical JSON (`logicproof.report/1`, schema `schemas/report/report-1.schema.json`);
- SARIF 2.1.0.

PDF is not available in this version (RP-09, ADR-0035). Decisions are RP-xx; the
cross-crate decision is ADR-0035. All fixtures are SYNTHETIC.

## Public API

```rust
pub const REPORT_SCHEMA = "logicproof.report/1";  VIEWS_SCHEMA = "logicproof.report-views/1";
pub const TEMPLATE_VERSION = "lp-report/2";       MAX_INPUT_BYTES = 64 MiB;
pub enum Format { Html, Json, Sarif, Pdf }        // parse(), media_type(), extension()
pub enum ReportError { Input, Inconsistent, Signature, PdfUnavailable, Internal }
pub struct ResultInput;   // parse(bytes) / from_value(): result document or bare impact report
pub struct RecordInput;   // read(bytes, Option<&PublicKey>): signed change record
pub struct ApprovalInput; // read(bytes, Option<&PublicKey>, &RecordInput)
pub struct Workflow, HistoryStep, ServerApproval; // server data (state, people, history)
pub struct RuleSetId, RuleCheck, RuleFinding, Disposition; // optional sections (RP-06, RP-12)
pub struct Diagram { unit, network, old: Option<Network>, new: Option<Network> }
pub struct Report { generator, result, record, approvals, workflow, diagrams,
                    rule_set: Option<RuleSetId>, rule_checks: Option<Vec<RuleCheck>>,
                    dispositions: Option<Vec<Disposition>>, projects_read: bool }
impl Report { new(), with_record(), add_approval(), to_value(), json_bytes(),
              report_sha256(), render(Format, Lang), views(Lang) }
```

## Decisions

**RP-01 Inputs.** The report needs no vendor files. It is built from:

- the analysis result: the document of `logicproof impact --json`, or the bare impact report
  that a change record binds;
- optionally, the signed change record (`logicproof record`) and approval statements (server);
- optionally, server workflow data (state, author, reviewer, approver, history);
- optionally, network diagrams. Only the CLI has these, because it can ingest the two project
  folders (`--old/--new`). The server does not parse vendor files (ADR-0029).

Inputs over 64 MiB are refused.

**RP-02 Every input is checked against the others before anything is rendered.**

- `ResultInput` recomputes these hashes and refuses a mismatch:
  - `impact_hash`;
  - `revalidation_hash` and `vendor_compare_hash` (when present);
  - the binding of `revalidation.impact_hash` to the impact report.
- It refuses an unknown impact schema.
- `RecordInput::read` with a trusted key runs `lp_evidence::verify_record` and refuses a
  failed check. Without a key it parses the record, recomputes the stated record hash, and
  marks the signature "not checked". The HTML and the JSON both show that state.
- `Report::with_record` refuses a record whose binding does not match this result. The
  binding fields are `impact_sha256`, `impact_hash`, the old and new `project_sem`, and
  `register_hash`.
- `ApprovalInput::read` with a key runs `verify_approval`. With or without a key, the
  approval's `record_sha256` and `record_hash` must match the record.

An inconsistent set of inputs is an error (`Inconsistent`, `Signature`); it never produces a
partial report.

**RP-03 HTML is one self-contained file.** It is a single file, with inline CSS and SVG, and
it uses no JavaScript, external resource or web font:

- A CSP meta element (`default-src 'none'; style-src 'unsafe-inline'; img-src data:`) blocks
  loads even if a viewer would try one.
- Links are internal `#` anchors only (the table of contents).
- Citations are printed as text, not hyperlinks.
- Inline SVG is written without the `xmlns` URL (`View::svg_inline`).
- Print rules: `@page` A4; the table of contents is hidden; headings do not break from
  their content; rows, figures and quotes do not break inside; and tables use
  `<thead>`, which browsers repeat on each printed page.
- `<html lang>` is the report language.

The test `html_is_self_contained_and_states_decision_support` scans every tag. It rejects
`script`, `link`, `iframe`, `object`, `embed`, `img`, `base` and `form` elements, event
handler attributes, `href`/`src` values not starting with `#`, `@import`, `url(` and
`javascript:`. The property test `html_pure_and_escaped` feeds arbitrary unit and change texts
and checks that the output stays escaped and identical across runs.

**RP-04 Language never changes a hash.**

- The JSON form has no language. It carries the analysis result verbatim, plus codes
  (verdict ids, limitation ids L1–L16, regulation quote ids).
- `report_sha256` = SHA-256 of the canonical JSON bytes (lp-canon, RFC 8785).
- HTML (EN or DE), SARIF and the web views all print that same report hash and the analysis
  hashes.

The test `language_never_changes_an_analysis_hash` renders EN and DE and checks three things:
the HTML differs, both carry the same report and impact hashes, and the result's hashes are
unchanged. A new template or renderer version changes the report hash, because
`generator.template` and `generator.render` are part of the JSON. It never changes an analysis
hash.

**RP-05 SARIF 2.1.0 uses only what the standard defines.** Source: OASIS SARIF v2.1.0, OS
edition, https://docs.oasis-open.org/sarif/sarif/v2.1.0/os/sarif-v2.1.0-os.html (accessed
2026-12-16). The output contains:

- `version` "2.1.0" (§3.13.2) and `runs` (§3.13.4);
- `tool.driver.name` and `version` (§3.14.6, §3.18.2, §3.19.8, §3.19.13);
- one result per safety function. The result `kind` (§3.27.9) is:
  - **`review`** for *affected* ("requires review by a human user");
  - **`open`** for *unknown* ("insufficient information"), so that unknown is never shown as
    passed;
  - **`pass`** for *not affected*.
- `ruleId` (§3.27.5): `impact/affected|unknown|not-affected`, `reconciliation/Rn`,
  `revalidation/suggested`, `change`;
- `message.text` (§3.27.11, §3.11.2);
- `locations` from the changes' source references, with 1-based lines (§3.27.12, §3.30.2,
  §3.30.5);
- reconciliation findings with kind `review`;
- suggested tests and changes with kind `informational`;
- LogicProof data in property bags (§3.8): verdict rule, evidence path, analysis hashes, the
  report hash and the decision-support notice.

`level` is omitted: for any kind other than `fail` it defaults to `none` (§3.27.10). There is
no `rules` array and no `$schema` (optional, §3.13.3), because §3.49 (`reportingDescriptor`)
was not checked in detail. The output is canonical JSON.

**RP-06 Optional sections, so later additions are not schema breaks.** The fields
`rule_set`, `rule_checks` (FR-041) and `dispositions` (FR-052) are `Option<…>`. They are
absent from the JSON when `None`, optional in the schema, and rendered as their own HTML
sections only when present. Additions to their items are optional members only (the schema
items set no `additionalProperties`). Producers since ADR-0038: see RP-12.

**RP-12 Rule checks and dispositions (ADR-0038).**

- `Report::new` fills `rule_set` and `rule_checks` from the result's `impact.rules`
  (`logicproof.rules/1`), one `RuleCheck` per rule in rule-report order, with its findings.
  The rule report is read leniently like the rest of the result. An unknown status is shown
  as recorded with "?", never as checked. A finding whose `blocking` is not `false` is shown
  as blocking. A finding of a rule that the rule list does not name is still listed (never
  dropped). The JSON entries reference findings by rule finding id only, because the
  findings are in the embedded result.
- `Report::add_approval` fills `dispositions` from an `approval/3` statement: the entries
  it binds, linked to the result's findings by finding id (subject and `RF-` id from
  lp-evidence `findings_of_result`). With several such approvals, the last one wins.
- HTML: per-rule table (id and name, localized title, status as glyph and text with a help
  line, finding count, reason and the "not checked" list in English). A warning line counts
  the rules that were not fully checked, so "not checked" is never hidden. Then one block
  per finding: the localized message (`rules.ftl`, rendered from rule id and parameters
  after hashing, only when every parameter is present), the engine's English text as
  hashed, ids, severity as glyph and text, blocking flag, function, location, block, source,
  evidence facts, the evidence path as an ordered list (with the "widened" warning), and the
  disposition. On a rule finding, `confirmed` reads "Accepted deviation". The dispositions
  section is a table with finding, source, disposition, person and role, time and
  justification.
- SARIF: each rule finding is a `review` result `rule/RC-nn`, with source locations and its
  disposition in the property bag. Each rule that was not fully checked is an `open` result.
- `projects_read` (set by `logicproof report --old/--new`): with the exports read, an empty
  diagram list means that no LAD/FBD network changed. The diagram section then says that
  text networks are shown as line diffs above, instead of asking for the exports again.
- Template `lp-report/2` (layout and SARIF mapping changed). The goldens were re-blessed
  deliberately. Existing goldens differ only in CSS, template version and report hash. New
  goldens `report-rules.*` cover the rule and disposition sections.

**RP-07 Regulation mapping uses verbatim, verified quotes only.** `regulation::QUOTES` holds
five quotes, with source and access date:

- MR (EU) 2023/1230 Annex III 1.1.9 ¶3 and ¶5;
- Recital (26), excerpt;
- Annex IV Part A (g);
- Siemens SIMATIC Safety V21.1 §11.10 steps 2 and 3.

They were taken from `docs/research/01-regulation.md` and `04-competition.md` [S28] (accessed
2026-12-15). Each quote comes with a role line ("where this record can serve as evidence")
and a "still required" line. Both lines are worded as support, not fulfilment. Step 1 of
§11.10 is only paraphrased in our research. Section B shows it without quotation marks,
labelled "paraphrased (the exact wording is UNVERIFIED)". The JSON lists the quote ids only.

**RP-08 Views for the web page.** `Report::views(lang)` gives `logicproof.report-views/1`. It
contains, per change, a text-diff view of the old and new element value; per drawn network, a
diagram view. Each view has its SVG (standalone, with `xmlns`), title, description, optional
note and table rows. The web page shows the SVG as an image and the rows as a table (WCAG text
alternative). Views are presentation only and are not hashed. They carry the report hash for
reference.

**RP-09 PDF is not available (ADR-0035).** `Format::Pdf` is parsed so that the CLI and the
API can answer with the documented reason (`ReportError::PdfUnavailable`: CLI exit 2, API
501 `report.pdf-unavailable`), not "unknown format". Typst 0.15.1 fails `just deny`; the
details are in ADR-0035 and `docs/legal/OPEN_QUESTIONS.md` L-46. Workaround: print the HTML
to PDF. The print CSS is written for that.

**RP-10 Unknown is never rendered as "not affected".** Verdict display maps `affected` → ▲,
`not_affected` → ○, and *everything else* (including unexpected values) → "?" unknown. Every
glyph also has a text label. SARIF maps unknown to `open`, never `pass`.

**RP-11 Wording (FR-070).** All report text comes from `locales/*/report.ftl` and, for rule
titles, statuses and messages, `locales/*/rules.ftl` (shared with the web app). The lp-i18n
wording lint (I18N-05) covers both files. The only exceptions are the PRD §8.3 H disclaimer
and section H text, and verbatim regulation quotes; all of them state what the record is not.

**RP-13 Graph size settings (2026-12-18; ADR-0060).** When the impact report has `limits`
(lp-impact IM-29), section A of the HTML report gets the row `report-field-limits` ("Graph
size settings (not the defaults)" / DE "Graph-Größeneinstellungen (nicht die Standardwerte)")
with both values, and the JSON record summary gets `limits` from the binding (EV-28). Absent
otherwise, so every golden report is unchanged. Test: `non_default_graph_limits_are_shown`.

## Tests

`src/tests.rs`: 18 tests and 1 property test (48 cases). They cover:

- input checks;
- record and approval binding;
- language-free canonical JSON;
- the language/hash proof;
- self-containment;
- determinism;
- PDF unavailable;
- SARIF kinds and locations;
- optional sections;
- rule checks and dispositions from the result and an approval/3 (EN/DE HTML, JSON, SARIF);
- an unreadable rule section is shown, not dropped;
- the diagram text when the project exports were read;
- views;
- the EN/DE message set;
- golden outputs (`tests/golden/`: HTML EN, HTML DE, JSON, SARIF, DE views; and
  `report-rules.*` with rule checks and dispositions);
- the published schema against the golden JSON.

To re-bless the golden outputs: `LP_BLESS=1 cargo test -p lp-report golden`.

## Open points

- Server reports have no LAD/FBD diagrams (ADR-0029); they show text diffs of element values.
  The fix would be for the analyzer to emit the drawn networks or views; this is a
  cross-agent follow-up.
- The report JSON itself is not signed. The change record it embeds is signed
  (`lp-evidence`), and the report hash lets a signed release manifest list it later
  (ADR-0020: renderings are hashed after rendering).
- PDF/A (NFR-051) waits on RP-09.
