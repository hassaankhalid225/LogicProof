# Safety-function register and model-hints file

Both files are UTF-8 JSON, edited by people (or produced by `logicproof safety suggest` and then
edited). Parsing is **strict and all-or-nothing**:
- unknown fields, duplicate fields, wrong types and floats are rejected;
- every error is listed;
- nothing is loaded from an invalid file.

## Safety-function register (`logicproof.sf-register/1`)

```json
{
  "schema": "logicproof.sf-register/1",
  "project": "Press line 3",
  "safety_functions": [
    {
      "id": "SF-01",
      "name": "Emergency stop closes both press valves",
      "description": "optional text",
      "plr": "PLd",
      "inputs":  [ { "ref": "\"estop_ch\"", "note": "E-stop, channel 0" } ],
      "outputs": [ { "ref": "\"valve_a\"" }, { "ref": "\"valve_b\"" } ],
      "tests":   [ { "id": "VT-01", "text": "Press E-stop while running; both valves close." } ],
      "owner": "Safety engineer",
      "status": "confirmed",
      "confirmed_by": "Safety engineer",
      "confirmed_at": "2026-12-16"
    }
  ]
}
```

| Field | Required | Meaning |
|---|---|---|
| `schema` | yes | `logicproof.sf-register/1` |
| `project` | no | label, as entered |
| `safety_functions[].id` | yes | `[A-Za-z0-9][A-Za-z0-9._-]{0,63}`, unique (ignoring case) |
| `name` | yes | non-blank text |
| `description`, `plr`, `sil`, `owner` | no | text, stored as entered (not validated) |
| `inputs`, `outputs` | no | lists of `{ "ref": <reference>, "note"?: text }`, unique per list |
| `tests` | no | lists of `{ "id": text, "text"?: text }`, ids unique per function |
| `status` | yes | `draft`, `confirmed` or `rejected` |
| `confirmed_by`, `confirmed_at` | iff `confirmed` | entered by the person who confirms; not parsed |
| `suggested_by` | no | `{ "rule", "confidence": high/medium/low, "rationale" }`, written by `suggest` |

Text has no control characters except newline and tab (names: none at all), and is at most
4096 bytes. Limits: 16 MiB per file, 10,000 functions, 1,000 inputs/outputs/tests per function.

**Status.** Only `confirmed` functions become slicing criteria. A `draft` (every suggestion
starts as one) or a `rejected` function is never used for analysis. A confirmed function whose
references do not all resolve produces no criteria and a blocking finding.

**Hash.** `logicproof safety check` prints `sf.register <sha256>`, the hash of the canonical form.
The following do **not** change it:
- field order and whitespace;
- `null` versus an absent optional text field, and an empty versus an absent list;
- the order of functions, inputs, outputs and tests;
- quoting of plain names (`estop_ch` = `"estop_ch"`).

Any change of content does change it. Record this hash with the analysis evidence.

## References

A reference names project data in SCL-like syntax, with no spaces:
- `"estop_ch"` or `estop_ch`: a PLC tag (quotes optional for plain identifiers);
- `"SafeData".out`, `"Cell".rec.speed`: a data-block member;
- `"Arr"[3]`, `"Grid"[1,2]`, `"Arr"[*]`: array elements (`*` = any element);
- `"StatusWord".%X3`: a bit.

The first name must match exactly one PLC tag or one data block (case-sensitive). If no tag or
data block has the name, or a tag and a data block share it, the check reports it; the
reference is never guessed. Members are checked against the declared type when it is known.

L5X alias tags: logic is read with aliases replaced by their base, so a reference that names
an alias tag (`"Door_Closed"`) is analysed as the alias's base (`"SafeIO:SI".Pt00Data`; chains,
program-scope and member aliases are followed, selectors written after the alias are appended,
and a path to a bit stops at the word that holds it). `check` reports each such reference as
`register.ref-is-alias` (rule CL-10, warning) with the alias chain and the base reference
analysed; naming the base directly gives the same criteria and avoids the warning. If the
alias chain does not resolve (a cycle, more than 8 steps, or a base that is not declared),
`check` reports CL-10 as **blocking** for a confirmed function, the function produces no
criteria, and `impact` reports it **unknown** (never not affected).

## Model-hints file (`logicproof.model-hints/2`, also `/1`)

The hints file states facts that the export does not contain. Pass it with `--hints <file>`.
Schema `logicproof.model-hints/2` (ADR-0054) adds `external_access.entries`; files with
`logicproof.model-hints/1` keep loading with the same meaning (they may not use `entries`).
JSON Schema: `schemas/hints/logicproof.model-hints-2.schema.json` (the loader is stricter:
unique names, no control characters, 4 MiB).

```json
{
  "schema": "logicproof.model-hints/2",
  "source": "user",
  "tasks": [ { "ob": "Cyclic", "kind": "cyclic", "priority": 7 },
             { "ob": "Startup", "kind": "startup", "restart_only": true } ],
  "runtime_groups": [ { "id": "RTG1", "main_block": "SafetyMain", "calling_ob": "Cyclic" } ],
  "f_io": [ { "tag": "estop_ch", "direction": "in", "module": "F-DI 8x24VDC", "channel": "0" } ],
  "standard_io": [ "ack_btn", "lamp" ],
  "external_access": { "writable": [ "\"Recipe\".speed_sp" ],
                       "entries": [ { "ref": "\"HMI_Reset\"", "channel": "hmi",
                                      "source": "HMI tag list exported 2026-12-01" },
                                    { "ref": "\"Line\".mode", "channel": "opc-ua" } ],
                       "complete": false,
                       "note": "HMI tag list exported 2026-12-01" }
}
```

| Field | Meaning |
|---|---|
| `source` | `user` (default) or `agent` (the export agent) |
| `tasks[]` | `ob` name; optional `kind` (`program-cycle`, `cyclic`, `event`, `startup`, `error`), integer `priority`, `restart_only` (only with `startup`); OBs unique |
| `runtime_groups[]` | F-runtime group `id`, `main_block` name, optional `calling_ob`; ids and main blocks unique. A group listed here is **confirmed**; groups LogicProof infers stay unconfirmed until listed |
| `f_io[]` | PLC `tag` that is an F-I/O channel; optional `direction` (`in`/`out`, else from the address), `module`, `channel` (text) |
| `standard_io[]` | PLC tags that are standard I/O, i.e. not F-I/O candidates; must not overlap `f_io` |
| `external_access` | Optional (SB-17). `writable[]`: references in register syntax that an HMI, SCADA or communication partner can write (unique); `complete` (default `false`): `true` states that the list names **every** externally writable location; `entries[]` (schema 2 only): `{ref, channel, source?}` with `channel` one of `hmi` (HMI or SCADA), `opc-ua` (an OPC UA client), `communication` (another partner: PLC-to-PLC, fieldbus master, web server …), `other` (needs `source` saying what writes it); `source` = where the statement comes from. A reference may appear once across `writable` and `entries`. `note`: where the list comes from. Input of the safety rule `RC-01` only (`crates/lp-rules/RULES.md`); it never changes the model, slices or verdicts |

Writability for `RC-01`, per location on a safety path: listed in `external_access.writable`
or `entries` → writable (stated by a person; for `entries` the finding's evidence also names
the `channel` and, if given, `declared-in` = `source`); else the export says writable (L5X `ExternalAccess=
"Read/Write"`, meaning UNVERIFIED) → writable; else `complete: true` → not writable; else the
location is listed under "not checked" (never guessed). Without `external_access` and without
writability in the export (most TIA Portal exports), `RC-01` is **not checked**.

Without hints, tags with an I/O address that safety code accesses are listed as F-I/O
*candidates* and inferred F-runtime groups are flagged as not confirmed. Use the hints file
to confirm or correct both.
