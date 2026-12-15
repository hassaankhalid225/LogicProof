# LogicProof M0 concierge scripts

Throw-away helper scripts for the **M0 concierge pilots** (`docs/architecture/ARCHITECTURE.md`
§24, `docs/validation/CONCIERGE_PILOT.md`). They help the founder deliver a supporting
impact-analysis report by hand while the product (v0.5 CLI) is being built.

- **Not product code.** Nothing in `crates/`, `services/` or `apps/` imports these files.
- **Archived, not maintained,** as soon as the v0.5 CLI produces the same report
  (ARCHITECTURE §24.3). Do not add features here that belong in the product.
- **Decision support only.** The scripts flag elements and suggest a scope. They do not
  certify, approve or accept anything. They do not replace the vendor acceptance procedure
  (TIA safety printout, compare, functional tests) or the decision of the customer's
  qualified person.
- **Signatures are never computed.** The scripts do not compute, check or replace Siemens
  F-signatures or Rockwell safety signatures. The report only records values the customer
  reads in their own TIA Portal / Studio 5000.

## Requirements

- Python 3.8 or newer. Developed and tested with Python 3.13; older 3.x versions were not
  tested.
- **Standard library only.** No third-party packages, nothing to install, nothing to
  licence-check. Modules used: `argparse`, `collections`, `csv`, `difflib`, `hashlib`,
  `html`, `io`, `json`, `os`, `re`, `sys`, `xml.etree.ElementTree`; the tests also use
  `unittest`, `subprocess`, `tempfile`, `shutil`. Check it yourself:
  `grep -hE '^(import|from) ' *.py tests/*.py | sort -u`.
- **No network, no telemetry, no LLM, no cloud.** No script opens a socket, starts a
  process (except the tests, which run the scripts themselves) or writes anywhere except the
  output files you name.
- Run every script with `python3 -I` (isolated mode: ignores `PYTHON*` environment
  variables and user site-packages). Each script adds only its own folder to the import
  path, to load the shared `concierge_*.py` modules next to it.

## Files

| File | Purpose |
|---|---|
| `inventory.py` | Export folder → blocks/routines with language, safety flag (+ evidence), know-how / source-protection flag, format versions (namespace URIs, `SoftwareRevision`), SHA-256 per file, construct census, list of unknown constructs (report section A) |
| `xref.py` | Export folder → tag cross-reference CSV (writer and reader networks per tag, block calls) and an optional per-tag summary with the *standard tag read by safety code* flag |
| `trace.py` | xref CSV + safety outputs → conservative backward trace per safety function (block/network level, to a fixpoint), with a path per network, boundaries, black boxes and unknown networks |
| `diff.py` | Two export folders → changed files/blocks/networks, with a noise filter (DocumentInfo, `Created`, block-wide `ID`s, whitespace, L5X `ExportDate`) and comment-only changes kept apart |
| `impact.py` | diff + baseline and changed traces + safety-function list → *affected / not affected / unknown* per safety function, with the evidence path and a standard → safety check (report section C) |
| `report.py` | All of the above → Markdown or HTML report following CONCIERGE_PILOT §7 / PRD §8.3, with the POLICIES §6.3 disclaimer and `[TO FILL]` fields for what a person must supply |
| `census_export.py` | inventory (+ xref, trace) → **anonymised statistics only**: counts, no names, no code, no paths |
| `concierge_common.py` | Hardened file/XML loading, hashing, deterministic JSON/CSV output, tag-path notation |
| `concierge_formats.py` | Readers for SimaticML (`.xml`), SIMATIC SD (`.s7dcl`/`.s7res`), Rockwell L5X (`.L5X`) |
| `concierge_graph.py` | Cross-reference index and the backward trace |
| `tests/` | `unittest` suite and **synthetic** fixtures (hand-written; not vendor exports, not customer code, not copied from any third-party project) |

## How to run (offline, on the customer's machine)

The customer makes the exports in their own licensed tool (CONCIERGE_PILOT §5): the accepted
**baseline** and the **changed** version, each in its own folder. Then:

```sh
cd tools/concierge
B="$HOME/lp-pilot/baseline"   # customer export folders: outside any git repository
C="$HOME/lp-pilot/changed"
W="$HOME/lp-pilot/out"        # working folder on the customer machine (create it first)

# Step 2: inventory and hashes of both versions
python3 -I inventory.py "$B" --label baseline --out "$W/inv_baseline.json"
python3 -I inventory.py "$C" --label changed  --out "$W/inv_changed.json"

# Step 3: cross-reference and SF <-> code map draft
python3 -I xref.py "$B" --out "$W/xref_baseline.csv"
python3 -I xref.py "$C" --out "$W/xref_changed.csv" --by-tag "$W/xref_changed_by_tag.csv"
python3 -I trace.py --xref "$W/xref_baseline.csv" --outputs "$W/sf_outputs.csv" --out "$W/trace_baseline.json"
python3 -I trace.py --xref "$W/xref_changed.csv"  --outputs "$W/sf_outputs.csv" --out "$W/trace_changed.json" --csv "$W/trace_changed.csv"

# Step 4: change list and impact
python3 -I diff.py "$B" "$C" --out "$W/diff.json"
python3 -I impact.py --diff "$W/diff.json" --trace-old "$W/trace_baseline.json" \
    --trace-new "$W/trace_changed.json" --sf-list "$W/sf_list.csv" \
    --xref-new "$W/xref_changed.csv" --out "$W/impact.json"

# Step 5: report (fill meta.json by hand first; see report.py --help)
python3 -I report.py --inventory-old "$W/inv_baseline.json" --inventory-new "$W/inv_changed.json" \
    --diff "$W/diff.json" --impact "$W/impact.json" --trace-new "$W/trace_changed.json" \
    --meta "$W/meta.json" --out "$W/report.md"

# The only thing we may take away (after review with the customer):
python3 -I census_export.py --inventory "$W/inv_changed.json" --xref "$W/xref_changed.csv" \
    --trace "$W/trace_changed.json" --out "$W/census.json"
```

Every script has `--help`. Every script accepts `--max-bytes` (default 64 MiB per input file).
`--out -` (the default) writes to standard output; progress lines go to standard error.

### Input files written by hand

`sf_outputs.csv` (for `trace.py`): one row per safety output of a safety function, written as
in the program. `scope` defaults to `global`; for block- or program-local tags give
`scope=local` and `owner=<block or program>`.

```csv
sf_id,tag,scope,owner
SF-01,"""Q_STO_Drive1""",global,
SF-03,SafeOut1,global,
```

`sf_list.csv` (for `impact.py` and the report): the safety-function list from the customer's
risk assessment / SRS (CONCIERGE_PILOT step 1; take names and PLr exactly from the customer
documents). `tests` holds validation test IDs separated by `;`.

```csv
sf_id,name,plr,sensor,logic,actuator,tests
SF-01,Guard door open -> STO drive M1,PL d,S12,F-FB ...,STO,VT-07
```

Lines starting with `#` are ignored in both files. See `tests/fixtures/` for a complete
synthetic example.

## Outputs, determinism and reproducibility

- Every output starts with a header: script name, script version, output schema and the
  **SHA-256 of every input file** (JSON: `header`; CSV: leading `# ` lines; report: a leading
  HTML comment). File hashes are plain SHA-256 of the bytes, so the customer can recompute them
  with any standard tool.
- Same inputs → same bytes. Output is sorted, JSON keys are ordered, line ends are LF, and no
  timestamp, host name, user name or absolute path is written. The report date comes from
  `meta.json`. Input files given on the command line are recorded by file name only.
- Statuses and certainties are explicit: files are `parsed`, `parsed-with-unknowns`,
  `rejected`, `unsupported` or `reader-error`; operand directions are `catalogue`,
  `heuristic` or `conservative`.

## Handling of unknown constructs ("unknown widens")

Nothing is dropped silently. A construct the scripts do not understand (an instruction or
element not in the M0 catalogue, an unobserved namespace version, STL/GRAPH/SFC networks,
an unknown file type) is:

1. listed in the `unknown` section of the inventory (and counted in the report, section 9);
2. treated conservatively: every operand it touches is recorded as **read and written**;
3. carried into the impact result: a change the scripts cannot read or compare (protected
   block, unreadable file, tag table or data type change) makes a safety function
   **unknown**, never *not affected*.

## Input safety

Customer exports are treated as untrusted input:

- any file containing `<!DOCTYPE` or `<!ENTITY` is **refused before parsing** (the stdlib
  `xml.etree` parser would expand internal entities); TIA and Studio 5000 exports do not need
  DTDs;
- file size is capped (`--max-bytes`), XML element depth (256), element count (5 million) and
  attribute length (1 million characters) are capped;
- UTF-16/UTF-32 and binary files are refused, not guessed;
- symbolic links are not followed; they are listed as skipped;
- know-how-protected blocks and source-protected AOIs (`EncodedData`) are never decoded.

A refused file is still hashed and listed; the scripts go on with the other files.

## Data-handling rules (CONCIERGE_PILOT §5, non-negotiable)

- Mutual **NDA first**, before any project data is seen.
- **No upload, no cloud.** Project data never leaves the customer's premises or the
  customer-owned laptop: no e-mail of exports, no cloud storage, no cloud LLM, no telemetry.
- **Work location:** preferably the customer's laptop or engineering PC (on site or through
  the customer's own remote session); otherwise a founder laptop that stays on site and is
  wiped at the end, with a written deletion confirmation.
- **Tools:** only read-only tools: the customer's own TIA Portal / Studio 5000, plus these
  scripts run from source the customer can inspect. Give the customer this README (the
  dependency list) in advance.
- **Exports** are made by the customer in their licensed tool. We do not use TIA Openness to
  generate data for F-system acceptance, and we never try to open know-how-protected blocks.
- **What we take away:** only (a) the final report, which belongs to the customer (a copy
  only if the NDA allows), and (b) anonymised learnings: the `census_export.py` output and
  time measurements. **`census_export.py` writes anonymised statistics only: counts of
  constructs, languages, unit kinds, know-how-protection share and standard → safety
  dependencies. It writes no block, tag, file, program or customer names, no code, no paths
  and no hashes of export files.** Instruction names are kept only if they are on a fixed
  vendor-vocabulary allowlist (e.g. `Contact`, `TON`, `XIC`); anything else is counted as
  `(other)`. Review the census file with the customer before it leaves the premises.
- **Deletion:** at the end, delete all working files (exports, xref, trace, diff, impact,
  report drafts) from any non-customer device and sign a deletion confirmation.
- Never put customer exports or outputs into this repository (`/customer-data/` and
  `/pilot-data/` are git-ignored at the root as a safety net; work outside the repository).

## Required human check

Every script result is a draft. **Before a report is issued, a person checks the script
results against the TIA Portal cross-references (or the Studio 5000 cross-reference) for at
least 3 safety functions** (CONCIERGE_PILOT step 3): the safety outputs, the traced networks,
the standard tags read by safety code and the boundaries. Record who checked what, and the
result, in `meta.json` (`manual_check`, `map_corrections`); the report prints it in section 5.
The change list is reconciled with the vendor compare, which is the authority
(`compare_reconciliation`).

## Limitations

- Analysis at **block/network level** only: a network that writes one tag and reads another
  is treated as if every output depended on every input. Paths are over-approximations.
- Tag matching is by path prefix and case-insensitive (conservative); a variable array index
  matches every element. Indirect addressing, pointers, `ANY`/`VARIANT`, `REF_TO`,
  `PEEK`/`POKE` and length-based copies are not resolved.
- Execution order (inside a network, between networks, tasks and cycles) is not modelled.
- Tag tables, PLC data types and controller tags are compared as a whole: a change there makes
  the impact *unknown* for every safety function until a person checks it.
- Not read: STL, GRAPH, SFC logic (operands found inside are recorded read+write), PLCopen
  XML, TwinCAT, CODESYS, hardware configuration, F-I/O parameters.
- Some format details are **UNVERIFIED** (no public sample or vendor document confirmed them;
  see `docs/research/08-format-samples.md`). The scripts treat them conservatively:
  - SimaticML: endpoint order of a Coil `operand` wire (the pin table decides the direction
    either way); pin names and directions of F-system instructions (`ESTOP1`, `FDBACK`, ...);
    the `Sr`/`Rs` operand pin name; whether `Instance` wraps its `Component`s in a `Symbol`;
    nesting below SCL `Instruction`; the GRAPH namespace URI shape and layout; STL seen only
    in a synthetic file; the shape of a know-how-protected export (interface only expected);
    `Access` without `Symbol` (absolute addresses).
  - SIMATIC SD: comment syntax (`//`, `(* *)` assumed from SCL); the IEC timer call form
    `#inst.TON(...)`; the meaning of FBD `RUNG #var`; pin semantics of `S_SR` and timer coils;
    the syntax of user FB/FC calls; SCL bodies without `NETWORK`; `S7_Safety` seen only in
    third-party fixtures.
  - L5X: AOI parameter directions (recorded read+write); operand semantics of Logix safety
    instructions (`ESTOP`, `DCS`, ...; recorded read+write); case-insensitive tag names
    (applied conservatively); SFC is not analysed beyond operands.

## Tests

From the repository root:

```sh
python3 -m unittest discover -s tools/concierge/tests -v
```

The suite covers DOCTYPE/ENTITY refusal (billion laughs, XXE), depth/size/element caps, the
three readers, unknown-construct reporting and widening, protected black boxes, the full
pipeline run as `python3 -I`, byte-identical output across two runs, input hashes in headers,
report wording, and census anonymisation (no identifier from the input appears in the census).

The fixtures in `tests/fixtures/` are **synthetic**, written by hand for these tests (a
guard-door / E-stop / standard-code feeder example in SimaticML, SD and L5X). Never add vendor
files, vendor XSDs, customer code or third-party sample projects here.
