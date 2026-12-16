# Vendor-compare list (`logicproof.vendor-compare/1`)

**This is not a vendor format.** It is a small LogicProof file that a person types from the
result of the vendor's own compare (for Siemens: the TIA Portal compare editor, or its printout
or PDF). The research cites no documented, exported machine-readable form of that result;
`docs/research/04-competition.md` summarises the STEP 7 Safety manual as: the result "is
printable or PDF for acceptance documents" ([S28] §10.5). Any other export form (columns,
status symbols, file formats) is `UNVERIFIED` and is not modelled. PRD FR-010 accepts the result "entered
manually, imported from CSV, or attached as PDF with a typed list"; this file is the typed
list. CSV import and PDF attachments are not read by this tool.

Use it with `logicproof impact --vendor-compare <file> …` (reconciliation, `ANALYSIS_SPEC.md`
§i). The vendor compare stays the authority (PRD §8.3, record section B); LogicProof flags every
difference as a blocking finding for a person to disposition.

```json
{
  "schema": "logicproof.vendor-compare/1",
  "source": "TIA compare editor, offline/offline, typed by the safety engineer",
  "filter": "f-blocks",
  "changed": [
    { "name": "FB_Safe", "number": 3 },
    { "name": "F_Main_RTG1", "note": "shown as different" }
  ],
  "collective_signature_old": "16#1A2B_3C4D",
  "collective_signature_new": "16#5E6F_7081"
}
```

| Field | Required | Meaning |
|---|---|---|
| `schema` | yes | `logicproof.vendor-compare/1` |
| `source` | no | who typed it, from which compare (free text, stored as entered) |
| `filter` | yes | the compare filter used: `f-blocks` ("Compare only F-blocks"), `f-blocks-relevant-for-certification` ("Compare only F-blocks relevant for certification"), `standard-blocks` ("Compare only standard blocks"), or `all` (no filter: the person states that every block was compared). Filter names from [S28] §10.5 |
| `changed[]` | yes (may be empty) | the blocks the compare shows as changed |
| `changed[].name` | yes | block name as shown; matched exactly (case-sensitive) to unit names; unique in the list |
| `changed[].number` | no | block number; a secondary check (a mismatch is a finding) |
| `changed[].note` | no | free text |
| `collective_signature_old`, `collective_signature_new` | both or neither | collective F-signatures as typed from the printouts (research/02 §1.4: not in the export files). Compared after removing whitespace and `_` and ignoring letter case |

Parsing is strict and all-or-nothing: unknown fields, duplicate fields or names, wrong types,
floats, blank text and control characters are rejected and every error is listed. Limits:
16 MiB per file, 100,000 entries, 4096 bytes per text.

**Hash.** The reconciliation output carries the hash of the canonical form of the list
(`analysis` kind; entry order and whitespace do not change it). A changed list changes the
reconciliation hash and, when it establishes an unchanged status (below), the impact hash.

## What the list is used for

- **Reconciliation (§i, FR-040).** R1: a listed block LogicProof does not see as changed within
  the compare scope. R2: a block LogicProof sees as changed (body, a tag-table address/type it
  uses, or invisible content) that the list does not name. R3: a name that matches several
  blocks, different blocks in the two versions, or a different block number. R4: collective
  signatures that disagree with LogicProof's F-unit changes. Every finding is blocking and comes
  with candidate explanations that are never applied automatically.
- **Unchanged status of invisible blocks (§g.3 V4).** A know-how-protected block within the
  compare scope that the list does not name counts as unchanged for rule V4, and the impact
  report names this source. This happens only when every listed name resolves to exactly one
  block, the filter's scope is known (not `f-blocks-relevant-for-certification`, whose scope is
  `UNVERIFIED`), and LogicProof sees no other change in the block. A block the list names is
  never counted as unchanged. Typing errors in the list therefore cost an unknown verdict, never
  a "not affected".
