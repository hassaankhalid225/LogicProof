# LogicProof test corpus

**Date:** 2026-12-15 · **Status:** layout and rules only. **No sample files are in this folder yet.** The lead decides which public items to add, and when (see `LICENSES.md`).
**Rules come from:** `docs/legal/POLICIES_DRAFT.md` §3 (corpus intake) and §5 (vendor artefacts), pending lawyer review. Where this file and the policy differ, the policy wins.
**How the corpus is used:** `docs/validation/EVALUATION_PLAN.md`.

> **Where the corpus lives.** POLICIES_DRAFT §3 says the corpus lives in a **separate private repository** (planned name `logicproof-corpus`), never inside the product source tree, so test data cannot end up in a shipped product. This folder holds only the README, the licence register and the ground-truth schema until that repository exists. ADR-0013 decided this (evaluation plan E-05): the corpus is the separate private repository `logicproof-corpus`. ARCHITECTURE §21 has no `corpus/` folder in the product repository, so this folder is temporary: its files move to `logicproof-corpus` when that repository is created in Phase 3. Everything below describes the layout of that corpus repository.

## 1. Layout

```
corpus/
  README.md                 this file
  LICENSES.md               licence register: one entry per public item, notice format
  schema/
    ground-truth.schema.json  JSON Schema (draft 2020-12) for ground-truth manifests
  synthetic/                tier S: programs we write ourselves (private, internal use)
    SYN-01-ESTOP/
      ground-truth.yaml     manifest (validated against the schema)
      PROVENANCE.md         author, tool + version, date, method, "no vendor code copied" statement,
                            F-instructions used and the manual section that confirms their pins
      siemens/
        simaticml/          native SimaticML exports (one file per block, as exported)
        sd/                 native SIMATIC SD exports (.s7dcl + .s7res)
      rockwell/
        l5x/                Studio 5000 exports (from M3)
    SYN-02-GUARD-DOOR/
    ...
    _security/              self-authored malformed and hostile inputs (XXE, billion laughs,
                            deep nesting, zip bomb, path traversal) and minimised fuzz crashes
  public/                   tier A only: permissive public items marked "may commit"
    <short-name>/           e.g. jmeyer-block_diagram_z3
      SOURCE.yaml           provenance record (format in section 4)
      LICENSE               upstream licence text, verbatim
      NOTICE                upstream NOTICE file, verbatim, if the upstream has one
      files/                upstream files, unmodified, original relative paths kept
      ground-truth.yaml     optional (PUB-… manifest), only for items used in slicing tests
  mutations/                derived files only; never edits of originals
    <project-id>/
      M-0001/               mutant artefacts for one mutation (changed files only, or full copy)
      ...
      MUTATIONS.lock        generator name, version and seed per mutation, and SHA-256 per file
```

Not committed:
- **Scale projects** (`tools/corpus-gen` output, ARCHITECTURE §18; evaluation plan Q-12). Only the generator config and the expected output hash are committed; the files are rebuilt in CI.
- **Hold-out set.** Stored in a separate access-controlled location; only the evaluation lead has access (evaluation plan §1).
- **Tier B (restricted)** items: fetched at test time into an ignored folder, never committed (POLICIES_DRAFT §3.1).
- **Tier C (prohibited)** and **tier X (customer)** items: never here.

## 2. Tiers (from POLICIES_DRAFT §3.1)

| Tier | What | Allowed here? |
|---|---|---|
| A: permissive | Licence on the POLICIES_DRAFT §2.1 list, provenance clear | Yes, in `public/`, with LICENSE/NOTICE next to the files |
| B: restricted | Copyleft, custom or field-of-use licence, or unclear provenance | **No.** Fetched at test time into an ignored folder; internal use only |
| C: prohibited | Restrictive vendor terms, no licence, or not checked | **No.** Not downloaded for testing until counsel clears it |
| S: self-authored | Programs we write and export from vendor tools | Yes, in `synthetic/`; **private, no publication** until counsel answers L-14 |
| X: customer | Anything from a customer or pilot | **Never**, unless the customer agrees in writing to that specific use (POLICIES_DRAFT §7) |

## 3. Intake rules

### 3.1 Every item
1. One manifest record per item: source URL, licence (SPDX or "custom: see file"), commit hash or download date, tier, who added it, who approved it, SHA-256 of the archive and of each file (POLICIES_DRAFT §3.2 rule 1). For public items this is `SOURCE.yaml`; for synthetic items it is `PROVENANCE.md` plus the manifest.
2. Keep the original licence text next to the files (rule 2).
3. Never edit third-party files in place. Mutations and fixes go to `mutations/` or a clearly marked derived folder, with the derivation recorded (rule 3).
4. Re-check the licence file **at the exact commit** being added. Licences can change; the research reading from 2026-12-15 is not enough on its own.
5. Run `lp-corpus-check` (schema, hashes, licence files) before the commit. A failing check blocks the commit.
6. Store files with their original bytes (BOM, line endings, indentation). Configure Git so it does not rewrite them (for example `* -text` in a `.gitattributes` for `public/` and `synthetic/`).

### 3.2 Public items (tier A)
1. Only items marked "may commit" in `docs/research/08-format-samples.md` "Corpus manifest proposal", and only after the lead approves them (see `LICENSES.md`).
2. Items marked "Yes, after …" (provenance check, labelling) need that condition met and recorded first.
3. Label each item `native`, `generated`, `synthetic` or `mixed provenance`, as research/08 classified it. Generated and synthetic files are never counted as native exports in metrics.
4. **Do not commit** vendor library content even inside a permissive repository (for example the LSafe `lsafe-estop.s7dcl`, research/08), vendor XSDs, vendor DLLs, vendor manuals, or vendor sample code (POLICIES_DRAFT §5.1).
5. Do not copy logic from public files into our synthetic programs. Public files are format references only.

### 3.3 Synthetic items (tier S)
1. Written from scratch by us in licensed vendor tools we own (TIA Portal with STEP 7 Safety; Studio 5000 from M3).
2. `PROVENANCE.md` states: author, tool and version, date, method (`native_export`, `generated`, `hand_written`), and that no vendor sample, application example, library block or manual text was copied, other than F-system instructions the tool inserts from its instruction catalogue (whether those may be shared outside the company is part of L-14).
3. Do not copy text or figures from the PLCopen Safety PDF or vendor manuals (POLICIES_DRAFT §3.2 rule 5). Use them as behaviour requirements only.
4. Network titles carry `LP:<id>` markers and SCL statements carry `// LP:<id>` comments for the ground truth (evaluation plan §3.3). The analyser must never read them.
5. Every program has a `ground-truth.yaml` reviewed by a second person before it enters the gated set; the reviewed manifest is frozen by hash.
6. F-instructions whose pins or semantics are `UNVERIFIED` (evaluation plan §4.2) are not used until checked in the vendor manual.

### 3.4 Mutations
1. Produced by `lp-mutate` (deterministic file patch from a recorded seed) or by editing in the vendor tool and re-exporting. The method is recorded per mutation.
2. A mutation folder holds only derived files. The base files stay untouched.
3. Each mutation has an entry in the project's `ground-truth.yaml` with expected verdicts (evaluation plan §5).

## 4. Licence-notice format for public items

Each `public/<short-name>/SOURCE.yaml`:

```yaml
name: jmeyer-block_diagram_z3            # short name used in LICENSES.md
repository: https://github.com/Jmeyer1292/block_diagram_z3
commit: b7180d2dedc33ccb86aa3c58c898dd7adb9653fe   # pinned, full SHA
paths:                                   # upstream paths taken, relative to the repo root
  - testdata/**
licence_spdx: Apache-2.0
licence_file: LICENSE                    # verbatim copy next to this file
notice_file: NOTICE                      # verbatim copy if upstream has one; otherwise "none upstream"
copyright_lines:                         # copied exactly from the upstream LICENSE/NOTICE
  - "<as in upstream file>"
label: native                            # native | generated | synthetic | mixed provenance
tier: A
research_ref: docs/research/08-format-samples.md (corpus manifest row)
downloaded: "YYYY-MM-DD"
added_by: "<name>"
approved_by: "<name>"
archive_sha256: "<64 hex>"
files:                                   # one line per file
  - path: files/testdata/...             # path inside this folder
    sha256: "<64 hex>"
modifications: none                      # always "none"; derived files live in mutations/
```

The same facts appear as one row in `LICENSES.md`. The product never ships corpus files, so no third-party notices for corpus items are needed in the product installer; they are needed in the corpus repository.

## 5. Validation

```
python3 -I -c "import json; json.load(open('corpus/schema/ground-truth.schema.json'))"
```
checks that the schema is valid JSON. The full check (schema meta-validation, manifest validation, cross-references, hashes) is `lp-corpus-check` (evaluation plan §6.1), built in Phase 3.
