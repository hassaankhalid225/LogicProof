# LogicProof internal engineering policies (DRAFT)

> **DRAFT, PENDING LAWYER REVIEW.** Written 2026-12-15 by an AI assistant working for the
> founder. **The author is not a lawyer.** This is not legal advice. It sets conservative
> working rules that everyone on the team follows **until counsel has reviewed it**
> (see `LICENSE_REVIEW_BRIEF.md`). Where a rule depends on an open legal question, the question
> number from `OPEN_QUESTIONS.md` is given. When counsel answers, update the rule and the date.

**Owner:** founder (until a named licence / compliance owner exists).
**Applies to:** everyone who writes code, handles data, or writes text for LogicProof, including
contractors and AI coding assistants used on the project.
**Exceptions:** only in writing (an entry in §8), approved by the owner, and for anything marked
"needs counsel", by counsel too.

## Contents
1. [Principles](#1-principles)
2. [Open-source intake and clean room](#2-oss)
3. [Test-corpus intake](#3-corpus)
4. [Patent hygiene](#4-patents)
5. [Vendor artefacts](#5-vendor)
6. [Wording rules](#6-wording)
7. [Customer data during pilots](#7-customer-data)
8. [Exception and review log](#8-log)

---

<a id="1-principles"></a>
## 1. Principles

1. When in doubt, leave it out. Do not add code, data or text whose licence or origin is unclear.
2. Write down where things came from (URL, licence, date, commit hash).
3. Customer code never leaves customer control unless the contract says so.
4. We are decision support. We never claim to certify or guarantee anything.

---

<a id="2-oss"></a>
## 2. Open-source intake and clean room

### 2.1 Allowed licences (no approval needed)

Use the SPDX identifier when recording a dependency.

| Licence | SPDX | Notes |
|---|---|---|
| MIT | `MIT` | Keep the copyright notice |
| Apache 2.0 | `Apache-2.0` | Keep LICENSE and NOTICE files. Prefer Apache-2.0 over MIT when a project offers both (patent grant); counsel to confirm (L-10 note) |
| BSD 2-clause / 3-clause | `BSD-2-Clause`, `BSD-3-Clause` | Keep the notice; 3-clause: no use of their names for endorsement |
| ISC | `ISC` | Keep the notice |
| zlib | `Zlib` | Keep the notice; mark altered versions |
| Mozilla Public License 2.0 | `MPL-2.0` | **File-level copyleft.** Allowed only as an unmodified dependency. If we ever change an MPL file, that changed file must be published under MPL-2.0, so ask first. Counsel to confirm (L-10 note) |
| Unicode licence | `Unicode-3.0`, `Unicode-DFS-2016` | Common in Rust text-handling crates |

A dependency with two or more licences (e.g. `MIT OR Apache-2.0`) is fine if at least one
option is on this list.

### 2.2 Needs written approval (owner + counsel)

Any copyleft or unusual licence, including: `LGPL-*`, `GPL-*`, `AGPL-*`, `EPL-*`, `EUPL-*`,
`CDDL-*`, `CC-BY-SA-*`, `OSL-*`, and any custom licence. Current assumptions while counsel
reviews:
- **No LGPL or GPL code is linked into our product** (L-08).
- Copyleft tools may run **only as separate, unmodified processes in internal CI** as test
  oracles (MATIEC, RuSTy, Blark, iec-checker, Python `l5x`) (L-09). Never shipped, never invoked
  from the product.
- EPL-2.0 code (new OSCAT, PLCverif) is test data only, internal tier (L-11).

### 2.3 Not allowed

- No licence at all ("all rights reserved" by default), or a licence we cannot find.
- Non-commercial or field-of-use restrictions (e.g. `CC-BY-NC-*`, "only with product X"),
  source-available licences (e.g. `BUSL-1.1`, `SSPL-1.0`), unless counsel approves.
- Code copied from forums, blogs or Q&A sites without a clear licence.
- Vendor material: see §5.

### 2.4 Clean-room rules (L-10)

1. Write grammars and parsers from **standards** (IEC 61131-3 and -10, PLCopen specifications),
   **vendor documentation** and **permissively licensed** projects (e.g. truST, IronPLC,
   tree-sitter-iec61131-3-st, simaticml-decoder, L5Sharp; licences per
   `docs/research/05-oss-and-corpus.md`).
2. Do **not** open copyleft grammar or parser source (e.g. Blark `iec.lark`, MATIEC, RuSTy)
   while working on our parsers. Using such tools as black boxes (input in, output compared) is
   allowed under §2.2.
3. Never copy code, grammar rules, test files or comments from a source we may not use. Never
   "translate" such code into Rust or C#.
4. Record the sources you used for each parser or major algorithm in an ADR
   (`docs/decisions/`), with dates.
5. **AI coding assistants:** do not paste copyleft or vendor source into prompts. Review
   generated code for anything that looks copied (long verbatim blocks, foreign copyright lines).
   How to treat AI output is an open question for counsel (L-10).

### 2.5 Intake process

1. Before adding a dependency, check its licence file in the exact version you add (not only the
   package metadata).
2. Record it: name, version, SPDX licence, source URL, why we need it, how it is linked
   (static, dynamic, separate process, build-time only).
3. Automated checks in CI (from Phase 3): a licence allow-list check (for Rust, a tool such as
   `cargo-deny`; equivalents for npm and NuGet) that fails on anything not in §2.1.
4. Re-check the licence on every version bump; licences can change.
5. Keep third-party notices in the product and installer.
6. Generate an SBOM for every release (CycloneDX or SPDX format). This also serves the CRA
   (Annex I Part II(1); L-17).

---

<a id="3-corpus"></a>
## 3. Test-corpus intake

The test corpus lives in a **separate repository** (planned `logicproof-corpus`), never inside
the product source tree, so that test data cannot end up in the shipped product.

### 3.1 Tiers

| Tier | What | Rule | Examples (from `05-oss-and-corpus.md`) |
|---|---|---|---|
| **A: permissive** | Licence on the §2.1 list, provenance clear | May be committed to the corpus repo with its LICENSE/NOTICE next to the files | LogixLibraries (MIT), TcUnit (MIT), TcOpen (MIT) |
| **B: restricted** | Copyleft, custom or field-of-use licence, or unclear provenance | **Not committed.** Fetched at test time into an ignored folder, or stored in a separate access-controlled location. Internal use only. Never shipped, never published | OSCAT legacy and EPL-2.0 (L-11), SIMATIC AX (L-12), AutoPLC and PLCHaT pending provenance (L-15) |
| **C: prohibited** | Restrictive vendor terms, no licence, or not checked | Not downloaded into our systems for testing until counsel clears it | Siemens application examples, Rockwell Sample Code Library, Studio 5000 bundled samples (L-13); Agents4PLC, Hugging Face sets without a licence |
| **S: self-authored** | Programs we write ourselves and export from vendor tools (incl. safety programs written from PLCopen Safety Part 1 function-block definitions) | Committed to the corpus repo, **private**, internal use. **No publication** until counsel answers L-14 | Our TIA F-block projects, GuardLogix safety tasks, TwinSAFE projects |
| **X: customer** | Anything from a customer or pilot | **Never** in the corpus unless the customer agrees in writing to that specific use. See §7 | — |

### 3.2 Rules for every corpus item

1. Record in a manifest file: source URL, licence (SPDX or "custom: see file"), commit hash or
   download date, tier, who added it, who approved it, SHA-256 of the archive.
2. Keep the original licence text next to the files.
3. Do not edit third-party files in place; put changes (e.g. seeded mutations) in a separate,
   clearly marked derived folder, and record the derivation.
4. For self-authored exports: record the author, vendor tool and version, date, and that no
   vendor sample or library code was copied in (other than standard library blocks the tool
   inserts; whether those may be shared is part of L-14).
5. Do not copy text or figures from the PLCopen Safety PDF or vendor manuals into the corpus;
   write our own programs that implement the described behaviour.

---

<a id="4-patents"></a>
## 4. Patent hygiene (from `06-ip.md` §6; pending patent counsel, `FTO_BRIEF.md`)

1. Engineers do not read the claims of in-force patents in detail unless counsel asks them to.
   Send patent questions to the founder, who routes them to counsel.
2. Keep dated design notes (ADRs) for slicing, dependence graphs, diffing, hashing and signing,
   including the public and expired sources we build on.
3. Until the FTO is done, avoid: authenticating or approving safety programs with a signature
   built along safety-relevant program paths; any in-controller change interlock; ML-based
   "change affects safety" gating (see `FTO_BRIEF.md` §8).
4. No public talk, paper, blog post, demo video or trade-fair demo that shows technical details
   until counsel has advised on own filings and defensive publication (`FTO_BRIEF.md` §9).

---

<a id="5-vendor"></a>
## 5. Vendor-artefact handling

Applies to Siemens, Rockwell, CODESYS, Beckhoff, PLCopen/IEC and any other vendor.

### 5.1 Never in any of our repositories, build outputs or installers (until cleared)

| Item | Why | Open question |
|---|---|---|
| Vendor DLLs and binaries (e.g. `Siemens.Engineering.dll` and other TIA Openness assemblies, Rockwell Logix Designer SDK clients and wheels) | No redistribution right found | L-02, L-04 |
| Vendor XSD schemas (SimaticML, L5X, TwinSAFE), PLCopen TC6 XSD, IEC 61131-10 code components | Licence unclear ("All rights reserved"; IEC terms) | L-05 |
| Code generated from those XSDs, including third-party crates whose types are generated from them (e.g. `l5x`, `plcopen`), **unless counsel clears it** | Generated code may carry the XSD owner's rights | L-05 |
| Vendor manuals, help pages, PDFs, standards texts | Copyright | — |
| Vendor sample code and application examples (except MIT-licensed source from a vendor's public repo, kept with its licence and only after the field-of-use question is answered) | Restrictive terms | L-12, L-13 |
| Vendor licence keys, installers, ISO images | Licence terms | — |

### 5.2 How we use vendor tools

1. The Siemens export agent references `Siemens.Engineering.dll` **from the customer's own TIA
   Portal install** at runtime ("CopyLocal" = "False"), as the Openness manual describes. We do
   not ship it (L-02).
2. Developers build against vendor assemblies from **licensed installs we own**, on our own
   machines. Build machines that need vendor assemblies are set up by hand; the assemblies are
   never committed or cached in shared artefact stores.
3. During development, engineers may look at vendor XSDs in their own licensed install to
   understand a format. They write our parser types by hand. Whether local validation against
   the XSD is fine is part of L-05.
4. The export agent is **read-only**: it exports and reads; it never writes to a TIA project,
   never downloads to a PLC, never changes safety settings.
5. **Never** bypass, crack or try to read know-how-protected or source-protected blocks, safety
   passwords or encrypted content. Report such blocks as "opaque" in the analysis.
6. **Never** decompile, disassemble or modify vendor binaries.
7. Openness is used on engineering PCs only, **not "in productive operation"**, and never to
   produce data for F-system acceptance (L-03). Reports say so (see §6).
8. Vendor safety signatures (Siemens F-signatures, Rockwell safety signatures, TwinSAFE CRCs) are
   shown **as read**, as change-detection evidence, never as our own acceptance claim.
9. Use vendor names and product names only to describe compatibility ("reads files exported
   from TIA Portal"). Never suggest partnership, endorsement or certification by a vendor.

---

<a id="6-wording"></a>
## 6. Wording rules

Apply to: UI text, reports, evidence packs, documentation, website, sales decks, emails, social
media, investor material, and code comments that customers can see.

### 6.1 Use

"flags", "suggests", "indicates", "highlights", "evidence", "supporting evidence", "decision
support", "potentially affected", "affected according to this analysis", "helps you", "for
review by a qualified person".

### 6.2 Banned (and what to say instead)

| Do not write | Write instead |
|---|---|
| "certifies", "certified", "certification" (about our tool or output) | "produces evidence for your certification / conformity process" |
| "guarantees", "ensures", "proves" | "flags", "helps show", "provides evidence that" |
| "compliant", "compliance" as a product claim (e.g. "MR-compliant", "CRA-compliant", "EN 50742 compliant") | "supports your work on MR Annex III 1.1.9 / 1.2.1"; "maps evidence to GS-IFA-M25 test items" |
| "approves", "accepts", "validates" (as something the tool does) | "records your approval"; "lists the validation tests the analysis suggests repeating" |
| "safe", "safety verified", "no safety impact" (as a conclusion) | "no affected safety functions were found by this analysis, within the limits listed below" |
| "replaces the vendor acceptance procedure / safety printout" | "supports the impact-analysis step of the vendor's acceptance-of-changes procedure" |
| "T2-qualified", "IEC 61508 qualified", "TÜV approved" | Nothing, until such a qualification exists and counsel has approved the wording |
| "Siemens / Rockwell partner", "approved by Siemens" | "works with files exported from ..." |

Exception: a legal notice drafted or approved by counsel may use these words (e.g. a CRA Art.
4(3) notice saying pre-release software "does not comply" with the CRA).

### 6.3 Every report must contain (draft text; counsel to finalise, L-18)

> This report was produced by LogicProof, a decision-support tool. It flags program elements and
> safety functions that may be affected by a change, based on a static analysis of the exported
> files listed below. It does not certify, approve or accept any program, and it does not
> replace the acceptance procedure of the PLC vendor or the review by a qualified person. Known
> limits of this analysis are listed in section [X]. The results are reproducible with the
> tool version, rule-set version and input hashes stated in this report.

Each report must also list its own limits (e.g. know-how-protected blocks, unsupported
constructs, assumptions made).

---

<a id="7-customer-data"></a>
## 7. Customer data during pilots

Pending the pilot contract templates (L-20). Stricter customer terms always win.

### 7.1 Before we receive anything

1. A signed NDA and pilot agreement (or at least the NDA plus a written scope) must exist.
2. Where we may see personal data (names, user IDs in project files or logs), a data processing
   agreement must exist if counsel says one is needed (L-20).
3. Agree with the customer: what files, which transfer channel, where they will be stored, who
   at LogicProof has access, and the deletion date.
4. Prefer working **on the customer's premises or on a machine the customer controls**. Take
   data to our own systems only if the customer agrees in writing.

### 7.2 While we hold customer data

1. Minimum data: only the exports needed for the agreed analysis. Ask the customer to remove
   anything not needed.
2. Storage: encrypted disk, on a LogicProof-controlled device or server, in a folder per
   customer, access limited to named people. No personal cloud drives, no consumer file-sharing.
3. **No cloud services that process the content**: no cloud LLMs, online diff tools, online XML
   validators, pastebins or translation services, and no upload to any AI assistant that runs
   outside our control.
4. Customer data never enters: our product repositories, the corpus repository, bug trackers,
   chat tools, screenshots for marketing, or any model training. Bug reports describe the
   problem in our own synthetic example.
5. Never try to open know-how-protected or locked content.
6. Keep a simple access log (who opened what, when) for the pilot.
7. If something goes wrong (loss, wrong recipient, suspected breach): tell the founder the same
   day; the founder informs the customer as the contract requires and checks with counsel
   whether any legal notification duty applies.

### 7.3 Our software at the customer site

1. No telemetry, no phone-home, no automatic update checks. Network features are off by default
   and switched on only by the customer.
2. Remote support only through a channel the customer opens and controls, for a stated purpose.
3. Pilot builds carry a visible "pre-release, for testing" notice (wording per counsel, L-22).
4. Before the first pilot install, set up a vulnerability intake address and an internal
   reporting runbook (CRA Art. 14 timelines: 24 h early warning, 72 h notification; L-22).

### 7.4 At the end of the pilot

1. Return or delete all customer data, including copies and backups, by the agreed date.
2. Send written confirmation of deletion.
3. Keep only what the contract allows (e.g. the delivered report, if agreed).
4. Case studies or quotes only with written customer approval of the exact text.

---

<a id="8-log"></a>
## 8. Exception and review log

| Date | Section | Change or exception | Approved by | Counsel reviewed? |
|---|---|---|---|---|
| 2026-12-15 | all | First draft | — (draft) | No |
