# Reports

LogicProof writes the **change impact record** of an analysis as a report. The report
supports your acceptance procedure: it flags which safety functions a change may affect,
shows the evidence for each verdict, and suggests what to retest. It does not replace the
vendor compare, the safety printout or the functional tests, and it is not an acceptance or a
certification. A qualified person decides.

## What a report contains

| Section | Content |
|---|---|
| Notice | LogicProof is decision support. |
| A. Identification | Project and version hashes, and the analysis version. With a change record, also the LogicProof version that ran the analysis, the catalogue version, and the input files and snapshots. The rule set (id, version and content hash) when the safety rule checks ran, otherwise "none". |
| B. Changes | Every change by category, with old and new value as a line diff. With `--old/--new` (CLI), drawings of changed LAD/FBD networks are added. Changes in text networks (such as SCL) are shown as line diffs only; the report says so. |
| C. Impact analysis | Per safety function: **affected (▲)**, **unknown (?)** or **not affected (○)**. Each verdict has the rule that produced it and the evidence path. Vendor-compare reconciliation findings are listed when present. |
| D. Revalidation scope | Suggested tests, if the analysis was run with a validation plan (`--revalidation`). |
| E. Classification | Not recorded by LogicProof in this version; the section says what to record in your change process. |
| F. Coverage and limits | What the analysis could not see, and the known limitations L1–L16. |
| G. Decision and approvals | Signed change record, approvals, reviewer and approver, history (when available). |
| Rule checks | When the safety rule checks ran: every rule with its status (✓ checked, ◐ partly checked, ✗ not checked) and reason, a count of the rules not fully checked, and each rule finding with its message (in the report language), the analysis's English text, severity, location, block, source, facts, evidence path and disposition. See [Safety rule checks](safety-rule-checks.md). |
| Dispositions | When an approval (`approval/3`) binds dispositions: each finding with its source, the disposition (on a rule finding, `confirmed` reads *Accepted deviation*), who recorded it in which role, when, and the justification. See [Findings, dispositions and comments](FINDINGS_AND_COMMENTS.md). |
| H. Disclaimer | What the record is not. |
| Annex 1 | Where the record can serve as evidence: verbatim, verified quotes from Regulation (EU) 2023/1230 and the Siemens acceptance procedure. For each quote, the annex also lists what is still required from you. |
| Annex 2 | Report hash, report template and renderer versions, and report language: what you need to reproduce the report. |

"Unknown" is never shown as "not affected". Treat an unknown verdict as needing review.

## Formats

| Format | File | Use |
|---|---|---|
| `html` | one `.html` file | For people. Self-contained: no scripts, no external resources, no links out. It opens offline in any browser and prints on A4. EN or DE. |
| `json` | `.json` | For archives and tools. Canonical JSON (schema `logicproof.report/1`, `schemas/report/report-1.schema.json`). It has no language. |
| `sarif` | `.sarif` | For code-review and CI tools that read SARIF 2.1.0. Affected functions are `review` results, unknown ones `open`, not-affected ones `pass`. |
| `pdf` | — | **Not available in this version.** The PDF libraries we evaluated do not pass our licence and security checks (ADR-0035). Open the HTML report and print it to PDF instead. |

Every form shows the same **report hash**: the SHA-256 of the report JSON. The language does
not change it. Two reports with the same report hash were made from the same analysis
result, record and template version. The language does not change the analysis hashes
either.

## Command line

```sh
# Analyse, then write the report
logicproof impact --json --revalidation --register register.json old/ new/ > result.json
logicproof report --format html --lang de --out change-record.de.html result.json
logicproof report --format json --out change-record.json result.json
logicproof report --format sarif --out change-record.sarif result.json

# With LAD/FBD drawings of the changed networks (the analysed folders)
logicproof report --old old/ --new new/ --out change-record.html result.json

# With the signed change record and approvals, checked against your trusted key
logicproof report --record record.json --approval approval.json --pubkey release.pub \
    --out change-record.html result.json
```

What the command checks and how it behaves:

- **Inputs must belong together.** The command refuses, with exit status 2 and nothing
  written, in these cases:
  - a record binds a different impact report;
  - an approval belongs to a different record;
  - `--old/--new` are not the analysed versions;
  - a signature check fails.
- **Signatures.** Without `--pubkey`, the record and approvals are read but marked
  "signature not checked".
- **Existing files.** An existing `--out` file is never overwritten.
- **Determinism.** The same inputs give byte-identical files.

Example output:

```text
$ logicproof report --format html --lang de --out r.de.html res.json
wrote r.de.html (html, de): report JSON SHA-256 01723d8d…0b83, impact hash 3fa346e0…b089
$ logicproof report --format pdf --out r.pdf res.json
logicproof report: PDF output is not available in this version: … Use --format html and print
it to PDF, or use json or sarif.
```

### Drawing a network

```sh
logicproof render old/ new/                                  # list changed networks
logicproof render --unit Main --network 1 old/ new/ --out main-1.svg
logicproof render --unit Main --network 1 old/ new/ --table  # text alternative
logicproof render --unit Main --network 1 new/ --out main-1.svg     # one version
```

The drawing shows the old and new version side by side. The marks look like this:

| Mark | Frame | Badge |
|---|---|---|
| **changed** | dashed frame | diamond |
| **added** | solid frame | plus |
| **removed** | dotted frame | cross |

Each mark is also written as a word next to the element, and colour is only an extra cue.
SCL/ST is shown as a line diff:

- `-` and `+` in front of removed and added lines;
- `[-…-]` and `{+…+}` around the changed part of a line.

The drawing is LogicProof's own layout for review; it is not the vendor editor's view. The
analysis change list is authoritative.

## Server and web app

On an analysis page, **Show rendered changes** opens the page **Rendered changes**. For each
changed element it shows the old and new value side by side, with a table that gives the same
content (keyboard and screen-reader friendly). It also offers report downloads: HTML (EN or
DE), JSON and SARIF.

The API endpoint is:

```
GET /api/v1/projects/{pid}/analyses/{aid}/report?format=html|json|sarif&lang=en|de
```

- **Who may download.** Anyone who may read the analysis may download its report.
- **Approved analyses.** For an approved analysis, the server checks the signed record and
  approval with its key before it includes them. If the check fails, the request is refused
  and no report is produced.
- **Audit.** Each download is recorded in the audit log as an export.
- **Errors.**
  - `format=pdf` answers `501` (`report.pdf-unavailable`).
  - Unknown parameters answer `400`.

Server reports include the rule checks and the dispositions of the stored approval. In SARIF,
each rule finding is a `review` result with rule id `rule/RC-nn` and its disposition in the
properties, and each rule that was not fully checked is an `open` result.

The server does not read vendor files. Reports downloaded from the server therefore show
changes as text diffs, without LAD/FBD drawings. For drawings, run `logicproof report --old
--new` on the analysed folders.

## Limits

- PDF output is not available (see above).
- Server reports have no LAD/FBD drawings.
- STL/AWL and SFC networks are not drawn. They are listed as text or with a note.
- Reports are in English or German only.
