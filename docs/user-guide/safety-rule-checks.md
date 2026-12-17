# Safety rule checks

LogicProof can run a small set of **rule checks** next to the impact analysis. A rule check
flags a code pattern on a safety path that deserves a second look by a qualified person, for
example a tag an HMI can write that reaches a safety output. Rule findings are review items.
They never change whether a safety function is reported as affected, not affected or
unknown, and they do not state that code is correct or meets a standard.

The rules and their exact behaviour are specified in `crates/lp-rules/RULES.md`. Design
decisions: `docs/decisions/ADR-0036-safety-rule-checks.md`.

## The rule set

```text
$ logicproof rules list
rule set logicproof.safety-rules 2026.1 (a9d3febc…0613a)
RC-01 v1 external-write-on-safety-path severity=high blocking
  HMI- or communication-writable location on a safety path
RC-02 v1 bypass-written-in-standard-code severity=high blocking
  Bypass, muting or override signal written in standard code on a safety path
RC-03 v1 safety-data-written-by-standard-code severity=high blocking
  Safety output or safety data written outside the safety program
RC-04 v1 timer-preset-change-on-safety-path severity=medium blocking
  Timer preset change on a safety path
```

(Output shortened.) `--json` prints the same as canonical JSON. The set has a version
(`2026.1`) and a content hash; every report and change record names both, so you can tell
exactly which rules ran. A *safety path* is everything the outputs of a **confirmed** safety
function in your register depend on.

*Severity* is the rule's own label, not a risk rating of your machine. *Blocking* means the
review workflow asks for a disposition of each finding before approval (see
[Findings, dispositions and comments](FINDINGS_AND_COMMENTS.md)).

## Running the checks

On one version (RC-04 needs two versions and is then "not checked"):

```text
$ logicproof rules check --register register.json cell/
# safety rule checks (rule set logicproof.safety-rules 2026.1; flags for review, never a verdict)
RC-01 v1 external-write-on-safety-path: checked
RC-02 v1 bypass-written-in-standard-code: checked
RC-03 v1 safety-data-written-by-standard-code: checked
RC-04 v1 timer-preset-change-on-safety-path: not-checked (needs two versions (a change set); run with an old and a new folder)
RF-6e06c81f2d4fed1e RC-01 high blocking [SF-1]: "Safe_Reset" can be written from outside the PLC (HMI, SCADA or a communication partner) and reaches an output of SF-1 (ANALYSIS_SPEC A-07: an external write may happen at any time)
  writable: export attribute (e.g. L5X ExternalAccess="Read/Write"; its meaning is UNVERIFIED)
  path:
    Ext ["Safe_Reset"] (writability writable)
      --E--> Op Main n1/op0
      --D--> Op Main n2/op0
RF-89777681c8f3d9ca RC-02 high blocking [SF-1]: "Muting_Active" looks like a bypass, muting or override signal (its name matches muting*) and is written in standard code (MainRoutine), on a path to an output of SF-1
  at MainRoutine network 1 op 0 @RulesCell.L5X:51:1
  matched: name token "muting" (entry muting*)
...
```

On two versions (the same as the rule section of `logicproof impact --rules`):

```text
$ logicproof rules check --register register.json old/ new/
$ logicproof impact --rules --register register.json old/ new/
```

Each finding shows its id (`RF-…`), the rule and its version, severity, the safety function,
the location, where it is in the source, and an explanation path to the function's output.
The id stays the same in later runs as long as the rule version and the flagged location are
the same, so a decision recorded for a finding can be found again.

Exit codes of `rules check`: **0** every rule was checked and nothing was flagged;
**1** something was flagged, *or* a rule was not fully checked, or a version has blocking
project diagnostics; **2** usage, file or internal error. A rule that was not fully checked is
not a clean result.

## "Not checked" and "partial"

A rule that lacks a fact it needs says so and lists what it could not check. It never guesses.
The most common case is RC-01 on TIA Portal exports: the export does not say which tags an
HMI or a communication partner can write, so RC-01 is **not checked** until you state it.

## Telling LogicProof which locations are externally writable

Add `external_access` to your hints file (format: `crates/lp-safety/REGISTER_FORMAT.md`):

```json
{
  "schema": "logicproof.model-hints/2",
  "external_access": {
    "writable": ["\"Recipe\".speed_sp"],
    "entries": [
      { "ref": "\"HMI_Reset\"", "channel": "hmi",
        "source": "HMI tag list exported 2026-12-01" },
      { "ref": "\"Line\".mode", "channel": "opc-ua",
        "source": "OPC UA server configuration, 2026-11-30" }
    ],
    "complete": false,
    "note": "HMI tag list and OPC UA configuration"
  }
}
```

- `writable`: references, written as in the register, that an HMI, SCADA system or
  communication partner can write.
- `complete: true` states that the list names **every** externally writable location; then
  everything else counts as not writable. With `false` (the default), locations neither in
  the list nor marked writable by the export stay "not checked".
- `entries` (hints schema `logicproof.model-hints/2`): the same statement with **how** the
  location is written: `channel` is `hmi` (HMI or SCADA), `opc-ua` (an OPC UA client),
  `communication` (another partner such as a second PLC, a fieldbus master or a web server)
  or `other` (then `source` must say what writes it). `source` says where you took the
  statement from. An RC-01 finding on such a location shows two more evidence lines,
  "Written through (declared)" and "Declared in" (German: "Geschrieben über (angegeben)",
  "Angegeben in"). A reference may be listed only once, in `writable` or in `entries`.
- `note`: where the list comes from (for the reviewer).

Files with `"schema": "logicproof.model-hints/1"` keep working unchanged; to use `entries`,
change the schema line to `logicproof.model-hints/2`. A schema file for editors and checks is
`schemas/hints/logicproof.model-hints-2.schema.json`. LogicProof does not read HMI, OPC UA or
communication projects and does not guess their formats: the list is your statement.

Pass the file with `--hints`. The list is your statement; LogicProof does not check it against
the HMI project. It only feeds RC-01 and never changes the analysis or the verdicts. The
hints file is bound into change records by its SHA-256.

For Studio 5000 exports, a tag with `ExternalAccess="Read/Write"` also counts as writable.
What exactly that attribute allows is not yet verified (UNVERIFIED), and the finding says so.

## Change records

`logicproof record --rules …` runs the rule checks and binds the rule set (id, version,
content hash), the number of rules not fully checked and the finding ids into the signed
record (binding schema 3). The full rule report is part of the bound impact report.
`logicproof verify` prints a `rules` line for such records. With `--old`, `--new` and
`--register` it re-runs the rules too, if this LogicProof has the same rule set; otherwise it
says that the results are not comparable and which rule set the record used. Records made
without `--rules` are unchanged, and older records still verify.

## In the server, the web app and the report

The server runs the rule checks for **every** analysis, with the project's hints file. Give
the hints file with `external_access` so that RC-01 can be checked. The change record then
has binding schema 3.

- **Findings section.** **Safety rule checks** lists every rule with its status (glyph and
  text: ✓ *Checked*, ◐ *Partly checked*, ✗ *Not checked*), the reason, and what was not
  checked. Each rule finding is a card among the other findings. It shows the rule title,
  a message in your language, severity, location, block, source line, the facts found, the
  evidence path, and the analysis's English text (the text the analysis hashed).
- **Dispositions.** *Accepted deviation*, *Not relevant* or *Product defect*. Each needs a
  justification; the first two need at least one sentence. The approval binds them, and
  `logicproof verify --approval` checks them against the re-run.
- **Rule-set change.** When a new server version brings another rule set, approvals made
  with the old one are withdrawn at the first start. These analyses cannot be approved
  again: analyse the change again (FR-054).
- **Report.** The report (HTML, JSON, SARIF) has a **Rule checks** section: the rule set, the
  status of each rule, and each finding with its evidence and disposition. In SARIF a rule
  finding is a `review` result `rule/RC-nn`, and a rule that was not fully checked is an
  `open` result. See [Reports](reports.md).

Rule titles and messages are rendered in English or German from the rule id and the
finding's facts, after hashing. The hashes do not depend on the language.

## Known limits

- RC-02 matches whole words and word stems in names and comments (`Bypass_Req`, `MutingOn`,
  `Überbrückung`). Abbreviations such as `BYP_1` are not matched.
- The checks use the context-insensitive dependence graph, so a path through merged
  instances can be flagged; such paths are marked `widened`.
- RC-03 on GuardLogix flags standard-code writes to safety-class tags; how the controller
  treats them is not yet verified (UNVERIFIED).
- The CLI output (`logicproof rules`, `verify`) is in English only. The web app and the report
  are in English and German.
- A rule that was not checked does not block approval. It is shown, never hidden.
