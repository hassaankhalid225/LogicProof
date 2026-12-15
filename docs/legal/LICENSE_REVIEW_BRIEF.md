# Brief for software / IT counsel: licensing, CRA, liability and customer terms for LogicProof

**Status:** draft for sending to a software / IT lawyer. **Date:** 2026-12-15.
**Prepared by:** an AI assistant working for the LogicProof founder. **The author is not a lawyer.**
This brief restates what our research files found and frames questions. It contains no legal
conclusions. Where it states "our current assumption", that is an engineering working assumption
that we ask you to confirm or correct. Items not checked against a primary source are marked
`UNVERIFIED`.

Related files: `docs/legal/OPEN_QUESTIONS.md` (master list, with priorities),
`docs/legal/FTO_BRIEF.md` (patents, separate patent attorney), `docs/legal/POLICIES_DRAFT.md`
(internal rules we follow until you advise), `docs/research/01-regulation.md`,
`02-plc-formats.md`, `05-oss-and-corpus.md`, `06-ip.md`, `00-SYNTHESIS.md`.

---

## Contents
1. [LogicProof in one page](#1-logicproof-in-one-page)
2. [Priority order](#2-priority-order)
3. [Group A: vendor tool licensing](#group-a) (L-02, L-03, L-04, L-06, L-07)
4. [Group B: standards and XSD licensing](#group-b) (L-05)
5. [Group C: open-source licensing and clean room](#group-c) (L-08, L-09, L-10)
6. [Group D: test-corpus licensing](#group-d) (L-11 to L-15)
7. [Group E: CRA obligations for LogicProof itself](#group-e) (L-17, L-22)
8. [Group F: product liability, regulatory status and wording](#group-f) (L-18, L-19, L-23)
9. [Group G: customer contract terms](#group-g) (L-20)
10. [What we would like back from you](#deliverables)
11. [Sources](#sources)

---

<a id="1-logicproof-in-one-page"></a>
## 1. LogicProof in one page

- **What it is.** Planned proprietary, on-premises software for EU machine builders. It reads PLC
  programs exported from vendor tools (Siemens TIA Portal: SimaticML XML and SIMATIC SD text;
  Rockwell Studio 5000: L5X XML; later PLCopen XML and Beckhoff TwinCAT files). It finds the code
  that can influence safety functions, shows which safety functions a change may affect and
  why, and produces signed evidence files (manifests, reports) that the machine builder may put
  in its technical file under the EU Machinery Regulation (EU) 2023/1230 ("MR") and the Cyber
  Resilience Act (EU) 2024/2847 ("CRA").
- **What it is not.** Not a certifier. It does not approve, accept or validate a safety program.
  The human safety engineer and the vendor's own acceptance procedure remain in charge.
- **Parts.** Rust analysis core and web UI on the customer's server; a C#/.NET Windows "export
  agent" that drives the customer's own licensed TIA Portal through Siemens' **Openness** API
  (loading `Siemens.Engineering.dll` from the customer's install; we do not ship it).
- **Data posture.** Customer code stays on customer premises. No telemetry, no cloud calls, no
  cloud LLM calls by default.
- **Business.** EU start-up; first customers in Germany, Austria, Switzerland, then Italy and the
  Nordics. Concierge pilots and paid pilots in **2027**; v1 sale after that. MR applies from
  **20 Jan 2027**; CRA Art. 14 reporting applies since **11 Sep 2026**, the rest of the CRA from
  **11 Dec 2027** (CRA Art. 71(2); `01-regulation.md`).

---

<a id="2-priority-order"></a>
## 2. Priority order

**P0** = blocks pilots (concierge or paid, 2027). **P1** = blocks the v1 sale. **P2** = later.

| Priority | Item | Short reason |
|---|---|---|
| **P0** | [L-20](#l-20) Pilot contract: NDA, data handling, IP in customer code, no telemetry, liability cap | We receive customer code in the first pilot |
| **P0** | [L-18](#l-18) Wording and liability of our output in customers' technical files | Our first pilot report goes to a customer |
| **P0** | [L-03](#l-03) Siemens: Openness "not in productive operation", not for F-acceptance, IEC 61508-3 offline-tool warning | Defines how we may position Siemens analyses in pilots |
| **P0** | [L-02](#l-02) Siemens: loading `Siemens.Engineering.dll` from the customer's install; TIA EULA | Our Siemens export agent depends on it. (A pilot could avoid it by using only files the customer exports, but then we cannot read F-signatures through the API) |
| **P0** | [L-22](#l-22) CRA status of pilot software (making available on the market; Art. 14 reporting; Art. 4(3) testing exemption) | Art. 14 already applies; we need to know if pilots trigger it |
| **P0** | [L-10](#l-10) Clean-room policy | Governs engineers from the first line of code, before pilots |
| **P0** | [L-14](#l-14) EULAs and XML exported from projects *we* author (internal storage and use) | Our safety test corpus is built this way, before pilots |
| P1 | [L-04](#l-04) Rockwell Logix Designer SDK | Pilots can use L5X files the customer exports |
| P1 | [L-05](#l-05) Vendor / standards XSDs and generated code | Avoidable in pilots by not shipping XSD-derived code; **P0 if a pilot build contains XSD-derived types** |
| P1 | [L-08](#l-08) LGPL Rust crates in a closed binary | Our assumption is "do not", so it does not block |
| P1 | [L-09](#l-09) GPL / LGPL tools as separate processes in CI | Internal CI only at first |
| P1 | [L-11](#l-11), [L-12](#l-12), [L-13](#l-13), [L-15](#l-15) Corpus licences (OSCAT, EPL, SIMATIC AX, vendor samples, dataset provenance) | Kept out of the product repo until cleared |
| P1 | [L-17](#l-17) CRA classification and conformity route | Full CRA obligations from 11 Dec 2027 |
| P1 | [L-19](#l-19) New Product Liability Directive (EU) 2024/2853 | Applies to products placed on the market after 9 Dec 2026; matters for v1 terms |
| P1 | [L-23](#l-23) Could LogicProof be a "safety component" or otherwise regulated under the MR? | Our assumption is no |
| P2 | [L-06](#l-06) CODESYS | Not in the first platform set |
| P2 | [L-07](#l-07) Beckhoff TwinSAFE XML | Not in the first platform set |

Out of scope here: L-01 (repository licence, founder decision), L-16 and L-21 (patents, see
`FTO_BRIEF.md`).

---

<a id="group-a"></a>
## 3. Group A: vendor tool licensing

<a id="l-02"></a>
### L-02 Siemens: Openness DLL, TIA Portal EULA, Add-In signing — **P0**

- **Context.** Siemens TIA Portal Openness is a .NET API that comes with TIA Portal. Our export
  agent would run on the customer's engineering PC and call it to export program blocks
  (SimaticML, SIMATIC SD) and to read per-block F-signatures. The V19 Openness manual says a TIA
  product (e.g. STEP 7 Professional) and the "TIA Portal Openness" option must be installed, and
  the user must be in the Windows group "Siemens TIA Openness". It tells developers to reference
  `Siemens.Engineering.dll` from the install folder with "CopyLocal" = "False" and resolve it at
  runtime. We found **no explicit redistribution clause** for the DLL and **no statement** on
  whether a separate Openness licence is needed (`UNVERIFIED`). For safety data, "Reading values
  is possible without a license" (a Safety licence is needed for actions and writes). Add-Ins
  built for V20 and earlier "no longer work in V21". Siemens' royalty-free sample-code licence
  says the software "shall only be used for the development and test of software which can be
  used with Siemens products" (source code itself under MIT). Source: `02-plc-formats.md` §1.5.
- **Why it matters.** Siemens is our first platform. Without the agent, customers must export
  files by hand, and we cannot read F-signatures through the API.
- **Our current assumption.** A third-party commercial tool may load the DLL from the customer's
  own licensed install at runtime (CopyLocal=False), as long as we never ship, copy, decompile
  or modify it, and the customer holds the TIA licences. This is an inference from the manual,
  not a licence statement.
- **Decision we need.**
  1. Is this assumption sound under the TIA Portal EULA / Siemens software licence terms? Please
     review the EULA text (we will supply it from an install, together with `Readme_OSS`).
  2. Do those terms restrict automated access, or the use of exported data, by third-party tools?
  3. Do we need a Siemens partner agreement, or any Openness-specific licence or signing (e.g. for
     V21 Add-Ins)?
  4. Our build machines need the DLL at compile time. Is it acceptable to compile against a
     licensed install that we own, without committing the DLL anywhere?

<a id="l-03"></a>
### L-03 Siemens: "not in productive operation", not for F-acceptance, IEC 61508-3 tool warning — **P0**

- **Context.** The SIMATIC Safety V21.1 manual (11/2026) states: "The use of Openness in
  productive operation is not permitted." It also says external tools that touch safety-related
  project data must meet "the requirements for offline support tools according to IEC 61508-3".
  The V16 Openness manual says Openness must not be used "to execute checks or generate data for
  the acceptance/approval of a fail-safe system". The V19 manual says F-signatures read via
  Openness "give a first indication about changes to F-blocks" and that plant acceptance must
  follow Siemens' "System acceptance" procedure. Siemens' own manual also requires the user to
  do an impact analysis when accepting changes (V21.1 §11.10). Sources: `02-plc-formats.md`,
  `01-regulation.md` A-7, `04-competition.md`.
- **Why it matters.** Our whole value is change-impact analysis that supports the user's
  acceptance step. We must stay on the right side of these vendor statements, both contractually
  (EULA) and in liability terms.
- **Our current assumption.** LogicProof is a *verification-support* tool whose output a human
  reviews, used on engineering PCs only, never in "productive operation" (we read this as: not on
  running plant / not as part of machine operation, but this meaning is `UNVERIFIED`). Our
  reports are supporting analysis; the vendor's acceptance procedure (safety printout, signature
  check, function tests) stays the acceptance record. Later we may offer a tool-qualification
  kit (IEC 61508-3 "T2-style"); we make no qualification claim now.
- **Decision we need.**
  1. Are these statements contractual restrictions (part of the licence) or only technical
     warnings? What exactly might "productive operation" mean here?
  2. What may we say about Siemens F-signatures in our reports?
  3. What liability position and disclaimers fit this situation (link to L-18)?

<a id="l-04"></a>
### L-04 Rockwell: Logix Designer SDK — **P1**

- **Context.** Rockwell's Logix Designer SDK automates Studio 5000 (e.g. ACD → L5X). Rockwell
  publishes an MIT-licensed Git tool (`ra-logix-designer-vcs-custom-tools`) that needs Logix
  Designer V38+ and SDK 2.2+. A third-party wrapper author says the Python wheel "ships with your
  own licensed Studio 5000 v36+ install" and that the C# client cannot be redistributed. SDK
  licence terms sit in Rockwell's Software and Cloud Services Agreement, which we have **not
  read**. Rockwell documentation pages returned HTTP 403 to our tools, so Rockwell facts are
  mostly `UNVERIFIED`. Source: `02-plc-formats.md` §2.3.
- **Why it matters.** Rockwell is our second platform. Without the SDK, users export L5X by hand
  (works, but more friction).
- **Our current assumption.** v1 accepts user-exported L5X only. We do not redistribute any SDK
  client or wheel. SDK integration waits for this review.
- **Decision we need.** May a third-party tool invoke the customer's own SDK install? Any
  redistribution of SDK clients? Any restrictions on use of exported L5X by third-party tools?

<a id="l-06"></a>
### L-06 CODESYS: reading FBS / Git files; PDE licences for CI — **P2**

- **Context.** CODESYS Git and File-Based Storage (FBS) write projects as text/JSON files. Both
  need a Professional Developer Edition (PDE) subscription (store price seen: €550 per user per
  year). PLCopen XML export is in the base IDE. Source: `02-plc-formats.md` §3.
- **Why it matters.** CODESYS is a later platform.
- **Our current assumption.** Reading files that the customer produced with their own licence,
  using our own parser, does not conflict with CODESYS terms (probably, not checked).
- **Decision we need.** Confirm; and say whether CI agents that trigger CODESYS exports need their
  own PDE licences.

<a id="l-07"></a>
### L-07 Beckhoff: TwinSAFE XML export "T3 tool" interface — **P2**

- **Context.** Beckhoff's TwinSAFE XML import/export document (v1.2.0, 2025-12-16) calls the
  interface a **T3 tool per IEC 61508**, says importing external XML disables "essential safety
  measures", and states: "Due to the legal situation, it is not possible to maintain the
  interface in its current form." Source: `02-plc-formats.md` §4.
- **Why it matters.** Later platform; the interface may change or be restricted.
- **Our current assumption.** We only *read* exports and never import into TwinSAFE, so our tool
  would be more like a T1/T2 tool (engineering view, `UNVERIFIED`).
- **Decision we need.** What obligations apply when we only read the export? Any licence terms on
  the XSD or export format?

---

<a id="group-b"></a>
## 4. Group B: standards and XSD licensing

<a id="l-05"></a>
### L-05 Vendor and standards XSDs, and code generated from them — **P1** (P0 if a pilot build contains XSD-derived code)

- **Context.**
  - **SimaticML XSDs** ship with TIA Portal under `PublicAPI\V*\Schemas` (not public online,
    `UNVERIFIED`).
  - **Rockwell L5X:** no official public XSD found; a third-party repo (`benmusson/l5x-schema`,
    MIT) offers XSDs of undocumented provenance. The MIT Rust crate `l5x` has types generated
    from an L5X XSD.
  - **PLCopen TC6 XML v2.01:** XSD downloadable without registration; the technical paper says
    "Copyright © 2003 - 2009 by PLCopen. All rights reserved."; the XSD file has no licence
    header. The MIT crate `plcopen` has types generated from it.
  - **IEC 61131-10:** paid standard (CHF 475); "code components" XSD downloadable from PLCopen;
    IEC code components usually carry IEC licence terms (`UNVERIFIED`).
  - **Beckhoff TwinSAFE XSD** (XML ≥ 0.31): location not seen.
  Sources: `02-plc-formats.md` §1, §2, §5; `05-oss-and-corpus.md` §3.
- **Why it matters.** Parsers are often generated from XSDs. If we cannot ship XSDs or generated
  types, we write parsers by hand from the documentation and samples.
- **Our current assumption.** No vendor or standards XSD, and no code generated from one, goes
  into our repository or product until cleared (see `POLICIES_DRAFT.md` §5). This includes MIT
  crates whose generated types come from vendor XSDs, because the MIT licence of the crate may
  not cover the XSD owner's rights.
- **Decision we need.**
  1. May we embed or redistribute each XSD, or code generated from it, in a commercial product?
  2. May engineers use a locally installed XSD (from their own licensed TIA install) to validate
     files during development, without committing it?
  3. Do MIT crates with XSD-derived types (`l5x`, `plcopen`) carry hidden third-party rights?

---

<a id="group-c"></a>
## 5. Group C: open-source licensing and clean room

<a id="l-08"></a>
### L-08 LGPL-3.0 Rust crates in a closed, statically linked binary — **P1**

- **Context.** Several useful PLC compilers are copyleft. RuSTy (Rust) declares `LGPL-3.0` in
  `Cargo.toml` and also ships GPL-3.0 `COPYING`. Rust links crates statically by default, which
  makes LGPL relinking obligations hard to meet. Source: `05-oss-and-corpus.md` §2, §6.
- **Why it matters.** Using RuSTy's parser would save effort; we have chosen not to.
- **Our current assumption.** No LGPL code is linked into our product. RuSTy may be used only as
  an external reference or test oracle (see L-09).
- **Decision we need.** Confirm the assumption, or tell us under which conditions LGPL crates
  could be used (e.g. dynamic linking, object-file delivery).

<a id="l-09"></a>
### L-09 GPL / LGPL tools as separate processes (CI oracles; optional customer-side mode) — **P1**

- **Context.** We would like to run unmodified copyleft tools as separate processes to compare
  results: MATIEC (GPL-3.0), Blark (GPL-2.0), iec-checker (LGPL-3.0), Python `l5x` (GPLv3+),
  RuSTy (LGPL-3.0). Source: `05-oss-and-corpus.md` §5-6.
- **Why it matters.** Test oracles improve parser quality. A customer-side "comparison mode"
  might ship or invoke these tools.
- **Our current assumption.** Internal CI use of unmodified tools as separate processes is fine.
  Shipping or invoking them from the product needs your approval first.
- **Decision we need.** Confirm internal CI use. Tell us whether a customer-side mode that invokes
  a separately installed GPL tool changes anything, and whether bundling would.

<a id="l-10"></a>
### L-10 Clean-room policy for copyleft grammars and code — **P0**

- **Context.** Copyleft projects contain grammars that describe the same languages we must parse
  (e.g. Blark's `iec.lark`, GPL-2.0; MATIEC, GPL-3.0). Permissive projects exist too (truST
  MIT/Apache-2.0, IronPLC MIT, tree-sitter ST grammar MIT, simaticml-decoder MIT). Source:
  `05-oss-and-corpus.md` §2, §6.
- **Why it matters.** If engineers read a GPL grammar and then write ours, could ours be a
  derivative work? We also use AI coding assistants, which may reproduce code they have seen.
- **Our current assumption** (draft rule, `POLICIES_DRAFT.md` §2.4). Engineers write grammars
  from standards, vendor documentation and permissively licensed references only. They do not
  open copyleft grammar or parser source while working on our parsers. Copyleft tools may be run
  as black-box oracles (L-09). Sources used are recorded in ADRs.
- **Decision we need.** Is this rule enough? Is it too strict? How should we treat AI-assisted
  code with respect to copyleft contamination? Is there a simple record-keeping practice you
  recommend?

Also please answer: **for MIT-only dependencies (no explicit patent grant), should we prefer an
Apache-2.0 option where one exists** (e.g. truST is MIT OR Apache-2.0)? (`05-oss-and-corpus.md`
§6 q.11.) And is **MPL-2.0** (file-level copyleft) acceptable on our allowed list as long as we
do not modify MPL files, or publish modified MPL files?

---

<a id="group-d"></a>
## 6. Group D: test-corpus licensing

Plan from `05-oss-and-corpus.md` §5: (a) permissive sets in a separate corpus repo with licence
files; (b) restricted sets internal-only pending your advice; (c) our own safety programs written
from the PLCopen Safety specification and exported from vendor tools; (d) pilot-customer projects
under NDA. **There is no public corpus of fail-safe PLC programs**, so (c) and (d) matter most.

<a id="l-11"></a>
### L-11 OSCAT legacy licence; EPL-2.0 code (new OSCAT, PLCverif) as private test data — **P1**

- **Context.** OSCAT moved to the Eclipse Foundation. New OSCAT work is EPL-2.0. The legacy
  OSCAT BASIC/NETWORK/BUILDING archive keeps its custom licence (2013 text): use "is free of
  charge and it can be utilized for private or business purposes. Distribution ... has to be free
  of charge and contain a reference to ... WWW.OSCAT.DE"; also "commercial use of the
  description, or excerpts of it, is not permitted". PLCverif (CERN) is EPL-2.0 per papers
  (licence file not seen). Source: `05-oss-and-corpus.md` §4.
- **Why it matters.** OSCAT is the largest public PLC library and a good parser test set.
- **Our current assumption.** Internal test use only; fetched at test time, not stored in our
  repos; never shipped.
- **Decision we need.** Is internal test use of legacy OSCAT and EPL-2.0 code (never
  redistributed) allowed for a commercial product? May we store copies in a private repo? What
  does "commercial use of the description" cover?

<a id="l-12"></a>
### L-12 SIMATIC AX Royalty-Free Software License v1.4 — **P1**

- **Context.** Siemens' `simatic-ax` GitHub organisation has ~70 repositories of ST code. The one
  checked (lpmlv2022) uses the "Royalty-Free Software License v1.4": source code under MIT (s.2.2),
  but s.1.1 says the material "shall only be used for the development and test of software"
  that works with Siemens products. Source: `05-oss-and-corpus.md` §4.
- **Why it matters.** Very good Siemens-dialect ST test data. LogicProof is multi-vendor but
  does work with Siemens products.
- **Our current assumption.** Restricted, internal-only until you advise.
- **Decision we need.** Does the field-of-use clause allow use as a test corpus for a
  multi-vendor analyser? Does the MIT grant in s.2.2 override s.1.1?

<a id="l-13"></a>
### L-13 Siemens application examples; Rockwell sample code — **P1**

- **Context.** Siemens application-example terms (seen only in a secondary copy): sharing or
  copying "is permitted only in combination with your own products"; non-exclusive,
  non-transferable right of use (official wording `UNVERIFIED`). Rockwell's Sample Code Library
  has no sample-code licence we could find; access terms (snippet; page 403) limit downloads to
  customers who bought Rockwell products and forbid mirroring. Source: `05-oss-and-corpus.md` §4.
- **Why it matters.** These include real safety examples, which are otherwise scarce.
- **Our current assumption.** Not used and not committed. Customers may of course run LogicProof
  on their own copies.
- **Decision we need.** May we use them internally for testing? Should we ask Siemens / Rockwell
  for written permission (Rockwell lists RASampleCode@ra.rockwell.com on its help page)?

<a id="l-14"></a>
### L-14 EULAs and XML exported from projects we author ourselves — **P0** (internal use) / P2 (publication)

- **Context.** Our best safety corpus is projects we write ourselves in TIA Portal, Studio 5000,
  TwinCAT and CODESYS, then export. We have not reviewed the EULAs for clauses about exported
  files. Source: `05-oss-and-corpus.md` §4, §6 q.9.
- **Why it matters.** We need this corpus before pilots. Later we may want to publish parts of
  it (e.g. as a public benchmark).
- **Our current assumption.** We own the copyright in programs we write. Storing and using our
  exports internally is fine; publishing waits for your advice.
- **Decision we need.** Do the TIA / Studio 5000 (and later TwinCAT / CODESYS) EULAs restrict
  storing, using or publishing XML exported from projects we author? Do exports include vendor
  library content (e.g. standard safety blocks) that we may not redistribute?

<a id="l-15"></a>
### L-15 Dataset provenance: AutoPLC (MIT), PLCHaT (Apache-2.0) — **P1**

- **Context.** AutoPLC's repository is MIT, but its benchmark subsets derive from OSCAT, a
  competition and Agents4PLC. PLCHaT-dataset is Apache-2.0; its tasks come from a 2024 Siemens
  Cup competition (per search summary). Source: `05-oss-and-corpus.md` §4.
- **Why it matters.** PLCHaT's 318 mutants with patch diffs are directly useful for testing
  change-impact analysis.
- **Our current assumption.** Usable internally; not committed until provenance is cleared.
- **Decision we need.** Do the repository licences validly cover the derived content? What
  checks should we do per subset?

---

<a id="group-e"></a>
## 7. Group E: CRA obligations for LogicProof itself

Facts below are from the CRA text (Official Journal, read 2026-12-15) unless marked.

- **Scope (Art. 2(1)):** the CRA applies to "products with digital elements made available on
  the market, the intended purpose or reasonably foreseeable use of which includes a direct or
  indirect logical or physical data connection to a device or network". `01-regulation.md` A-5
  treats LogicProof as such a product (lead inference, not separately verified).
- **"Making available on the market" (Art. 3(22)):** "the supply of a product with digital
  elements for distribution or use on the Union market in the course of a commercial activity,
  whether in return for payment or free of charge".
- **Dates (Art. 71(2)):** applies from 11 Dec 2027; Art. 14 from 11 Sep 2026.
- **Support period (Art. 13(8)):** set by the manufacturer to reflect expected use; "the support
  period shall be at least five years" (shorter only if the product is expected to be in use for
  less than five years).
- **Third-party components (Art. 13(5)):** "due diligence when integrating components sourced
  from third parties", including free and open-source components.
- **SBOM (Annex I Part II(1)):** "a software bill of materials in a commonly used and
  machine-readable format covering at the very least the top-level dependencies"; part of the
  technical documentation (Annex VII point 2(b)) (`01-regulation.md` A-3).
- **Art. 14 reporting:** actively exploited vulnerabilities and severe incidents go to the CSIRT
  coordinator and ENISA via the single reporting platform: early warning within 24 hours,
  notification within 72 hours, final report no later than 14 days after a corrective or
  mitigating measure is available (for vulnerabilities).
- **Conformity routes (Art. 32):** default products may use internal control (module A).
  Important class I products may use module A only if harmonised standards, common
  specifications or a certification scheme (at least "substantial") were applied in full;
  otherwise EU-type examination (module B + C) or full quality assurance (module H). Class II:
  B + C, H, or a certification scheme.
- **Important products (Annex III).** Class I lists, among others: identity management and
  privileged access management; browsers; password managers; anti-malware; VPN; network
  management systems; SIEM; boot managers; "public key infrastructure and digital certificate
  issuance software"; network interfaces; operating systems; routers/modems/switches; security
  microprocessors/microcontrollers/ASICs/FPGAs; and some smart-home and consumer items. Class II:
  hypervisors and container runtimes; firewalls and IDS/IPS; tamper-resistant microprocessors and
  microcontrollers. Annex IV (critical): hardware devices with security boxes, smart meter
  gateways, smartcards / secure elements. "Industrial engineering software" or "PLC analysis
  software" is not named.
- **Implementing Regulation (EU) 2025/2392** gives technical descriptions of these categories.
  Secondary sources say classification turns on the product's **core functionality**, and that
  embedding a component that fits a category does not automatically reclassify the whole product
  (search results 2026-12-15; Official Journal text **not read**, `UNVERIFIED`).

<a id="l-17"></a>
### L-17 CRA classification of LogicProof and conformity route — **P1**

- **Context.** See facts above. LogicProof includes features that touch listed categories at the
  edges: it signs evidence manifests (may use a customer PKI or our own signing keys), it has user
  accounts, SSO and role-based access, and it keeps an append-only audit log.
- **Why it matters.** A default classification allows self-assessment (module A); an "important"
  classification could require a notified body unless harmonised standards are fully applied.
  This affects cost and timing of the v1 launch (CRA fully applies 11 Dec 2027).
- **Our current assumption.** LogicProof is a **default** (non-important) product, because its
  core functionality is PLC program analysis, not identity management, PKI or SIEM. We will
  design signing so that LogicProof does not *issue certificates* (we use existing keys or the
  customer's PKI). Module A internal control.
- **Decision we need.**
  1. Confirm or correct the classification, with reference to Implementing Regulation 2025/2392.
  2. Which design choices (e.g. a built-in certificate authority, log-analysis features) would
     move us into a listed category?
  3. What support period should we declare (minimum five years per Art. 13(8)), and how should we
     word it in contracts?
  4. What must the SBOM and vulnerability-handling process cover for an on-prem product with a
     Windows agent and a web UI?

<a id="l-22"></a>
### L-22 CRA status of pilot software in 2027 — **P0**

- **Context.** Art. 14 reporting already applies (since 11 Sep 2026) to products made available
  on the market. A paid or free pilot install could be "making available on the market" (Art.
  3(22) covers supply "free of charge" in the course of a commercial activity). Art. 4(3) says
  Member States shall not prevent making available "unfinished software which does not comply
  with this Regulation, provided that the software is made available only for a limited period
  required for testing purposes with a visible sign clearly indicating that it does not comply
  with this Regulation and that it will not be available on the market for purposes other than
  testing". Art. 4(4) says paragraph 3 "does not apply to safety components as referred to in
  Union harmonisation legislation other than this Regulation" (see L-23). Art. 4(2) covers
  presentation at trade fairs and demonstrations with a visible non-compliance sign.
- **Why it matters.** If pilots count as making available on the market, we need a working
  vulnerability-reporting process (24 h / 72 h) from the first pilot.
- **Our current assumption.** We act as if Art. 14 applies from the first pilot install: we set
  up a vulnerability intake address and an internal reporting runbook before pilots. Pilot
  software is labelled as pre-release, for testing only.
- **Decision we need.** Does a 2027 pilot (concierge analysis by us; or software installed at the
  customer) count as making available on the market? Does Art. 4(3) help, and is it relevant
  before 11 Dec 2027? What wording should the "visible sign" use?

---

<a id="group-f"></a>
## 8. Group F: product liability, regulatory status and wording

<a id="l-18"></a>
### L-18 Wording and liability: use of LogicProof output in a customer's MR technical file — **P0**

- **Context.**
  - The legal duties in MR Annex III 1.1.9 and 1.2.1(f) sit on the **machine** (and its
    manufacturer), not on an engineering tool (`00-SYNTHESIS.md` insight 4).
  - MR Art. 10(3) and Annex IV Part A(m): the source code or programming logic of safety-related
    software must be made available to authorities on reasoned request; technical documentation
    is kept for at least 10 years (`01-regulation.md`).
  - Siemens forbids using Openness to generate data for F-system acceptance and calls
    F-signatures "a first indication" (L-03).
  - Notified bodies use DGUV Test GS-IFA-M25 (07/2026) as a checklist; whether they will accept
    tool output as evidence is unknown (`04-competition.md` open question 7).
  - A missed impact could contribute to harm (`00-SYNTHESIS.md` risk 3).
- **Why it matters.** Customers will put our reports in their technical files. If they rely on a
  report that missed an affected safety function, who carries what risk?
- **Our current assumption.**
  - We describe LogicProof as decision support: it "flags", "suggests" and produces "evidence";
    it never "certifies", "guarantees" or makes anything "compliant" (`POLICIES_DRAFT.md` §6).
  - The analysis is conservative (unknown constructs widen the result) and lists its own
    limits in every report (e.g. know-how-protected blocks are opaque).
  - Every report states that a qualified person must review it and that the vendor's acceptance
    procedure remains the acceptance record.
  - Reports are reproducible: same inputs give the same results and hashes, with tool and
    rule-set versions recorded.
- **Decision we need.**
  1. Standard disclaimer text for reports, UI and contracts (EN and DE).
  2. Is it acceptable for customers to include our reports in their technical file, and how
     should the report describe its own role?
  3. What contractual limitation of liability is realistic in B2B pilot and licence contracts
     under German law (and other target markets)?
  4. Do we need professional liability / product liability insurance before pilots, and what
     should we tell the insurer?
  5. Should we pursue tool qualification (IEC 61508-3) later, and how do we talk about it before
     we have it?

<a id="l-19"></a>
### L-19 New EU Product Liability Directive (EU) 2024/2853 — **P1**

- **Verified facts** (Official Journal text, read 2026-12-15):
  - Directive (EU) 2024/2853 of 23 October 2024, OJ L of 18.11.2024. It replaces Directive
    85/374/EEC for new products.
  - Art. 4(1): "'product' means all movables ... it includes electricity, digital manufacturing
    files, raw materials and software".
  - Art. 2(1): applies "to products placed on the market or put into service after 9 December
    2026". Art. 22: Member States must transpose by 9 December 2026. (A search result says the
    consolidated EUR-Lex text and one law-firm article read "after 8 December 2026" and mention a
    corrigendum of 7.5.2026; **not checked**, `UNVERIFIED`.)
  - Art. 2(2): does not apply to free and open-source software "developed or supplied outside
    the course of a commercial activity".
  - Art. 5: compensation for **natural persons**. Art. 6(1): damage means death or personal
    injury (incl. medically recognised psychological harm); damage to property, **except** the
    defective product itself and "property used exclusively for professional purposes"; and
    destruction or corruption of data "not used for professional purposes".
  - Art. 15: liability towards the injured person may not be "limited or excluded by a
    contractual provision or by national law".
  - Art. 16(1): three-year limitation period from awareness.
  - National transposition status: one law-firm source says 10 of 27 Member States had laws in
    force at the deadline (`UNVERIFIED`, single source).
- **Why it matters.** LogicProof is software placed on the market after 9 Dec 2026. If a
  LogicProof report misses an affected safety function, a machine might injure a person. We need
  to understand whether, and how, the new regime could reach us (as a tool used in the design of
  another product, not as a component of the machine), and how this interacts with contract
  terms with our B2B customers.
- **Our current assumption.** None yet. We assume contract terms cannot limit liability towards
  injured persons under this Directive (Art. 15), and that B2B contract liability is a separate
  question under national law.
- **Decision we need.** Could LogicProof be a "product" whose "defect" causes damage within the
  Directive, given it does not run on the machine? Does German transposition change anything?
  What does this mean for our wording, documentation of limits, update policy (Art. 4(5)
  "manufacturer's control" includes the ability to supply software updates) and insurance?

<a id="l-23"></a>
### L-23 Could LogicProof be a "safety component" or otherwise regulated under the MR? — **P1**

- **Context.** MR Art. 3(3) (OJ text): "'safety component' means a physical or digital component,
  including software, of a product within the scope of this Regulation, which is designed or
  intended to fulfil a safety function and which is independently placed on the market, the
  failure or malfunction of which endanger the safety of persons, but which is not necessary in
  order for that product to function or for which normal components may be substituted in order
  for that product to function". CRA Art. 4(4) excludes such safety components from the CRA
  testing exemption (L-22).
- **Why it matters.** If LogicProof were a safety component, an entirely different conformity
  regime would apply.
- **Our current assumption.** No. LogicProof runs on engineering PCs/servers, not on the
  machine, and fulfils no safety function on the machine. It helps engineers analyse programs.
- **Decision we need.** Confirm, and tell us which features or claims could change this (e.g.
  field reconciliation that reacts to machine state, or any on-machine component).

---

<a id="group-g"></a>
## 9. Group G: customer contract terms

<a id="l-20"></a>
### L-20 Pilot and licence contract: NDA, data protection, on-prem, no telemetry, IP in customer code — **P0**

- **Context.**
  - Customer PLC code is crown-jewel IP. Our product rule: nothing leaves customer premises by
    default; no telemetry, no cloud LLM calls, no runtime network calls unless the customer
    enables them (`CLAUDE.md` ground rule 4).
  - **Concierge pilots** (2027): before the product exists, we analyse a customer's exported
    project with early scripts and deliver a manual report. This means *we* may hold customer
    code for a while, unless we work on the customer's site or machines.
  - **Paid pilots**: software installed on customer premises; we may need remote or on-site
    support access.
  - Project files and logs can contain **personal data**: engineer names or user IDs in project
    metadata, change logs, F-change history, and our own intervention log (E9 in
    `FTO_BRIEF.md`) and four-eyes sign-off records (names, roles, timestamps).
  - The MR guide chapter notes that 1.1.9 "does not cover the confidentiality of data or
    intellectual property" (`01-regulation.md`), so IP protection is a contract matter.
- **Why it matters.** No customer will share safety code without a clear contract. Data
  protection law applies if we touch personal data.
- **Our current assumption.**
  - Customer keeps all rights in its code, exports and analysis results about its code.
  - We get a limited right to process the code only to deliver the pilot.
  - No use of customer code in our test corpus, in training any model, or in marketing, without
    separate written consent.
  - Return or deletion at the end of the pilot, with written confirmation.
  - Where we process personal data on the customer's behalf (concierge pilot, support access),
    we sign a data processing agreement (GDPR Art. 28 processor terms; applicability for
    counsel to confirm). Where everything stays on-prem and we have no access, the customer is
    the only party handling the data (`UNVERIFIED` legal characterisation).
  - Our improvements to LogicProof (including rules learned in general form) stay ours; nothing
    identifying the customer's code goes into them.
- **Decision we need.**
  1. Templates: mutual NDA (EN/DE), pilot agreement, software licence (on-prem, perpetual or
     subscription), data processing agreement.
  2. Clauses on: ownership of customer code and results; our feedback/improvement rights;
     inventions made jointly during pilots (link to `FTO_BRIEF.md` §9 q.6); confidentiality term
     (trade-secret protection; e.g. German GeschGehG, not checked); security measures for data we
     hold; deletion; audit rights; no-telemetry commitment; how optional network features are
     switched on.
  3. Liability cap, warranty disclaimer and the decision-support statement (L-18), and how these
     interact with L-19.
  4. IP indemnity (patents, see `FTO_BRIEF.md` q.12) and third-party licences (customers must
     hold their own TIA / Studio 5000 licences, L-02, L-04).
  5. Whether a concierge pilot report is a "service" with different liability from the software.

---

<a id="deliverables"></a>
## 10. What we would like back from you

1. A short written answer per question above (confirm / correct our assumption, decision, any
   action we must take), starting with the **P0** items.
2. Templates: NDA, pilot agreement, DPA, on-prem licence (EN, and DE where advisable).
3. A reviewed version of `POLICIES_DRAFT.md` (OSS intake, clean room, corpus, vendor artefacts,
   pilot data, wording).
4. Standard disclaimer and "decision support" wording for reports, UI and marketing (EN/DE).
5. A list of anything we should ask Siemens, Rockwell, PLCopen, CODESYS or Beckhoff in writing.
6. A quote: fixed fee for the P0 set, estimate for P1. Please include a conflict check (do you
   act for Siemens, Rockwell, Pilz, Beckhoff, CODESYS GmbH or competitors such as Copia, AMDT
   (octoplant) or Comquent?).

---

<a id="sources"></a>
## 11. Sources

All accessed 2026-12-15. Research files hold the full source lists.

- CRA, Regulation (EU) 2024/2847, Official Journal text via Publications Office:
  http://publications.europa.eu/resource/celex/32024R2847 (also
  https://eur-lex.europa.eu/eli/reg/2024/2847/oj/eng). Read: Art. 2(1), 3(21)-(22), 4, 13(5),
  13(8), 14(1)-(2), 32, 71(2), Annex III, Annex IV.
- Commission Implementing Regulation (EU) 2025/2392 (not read; search results only):
  https://eur-lex.europa.eu/eli/reg_impl/2025/2392/oj/eng ;
  https://www.hsfkramer.com/it/notes/cybersecurity/2026-posts/cyber-resilience-act-commission-clarifies-important-and-critical-product-categories ;
  https://tuv.com/ae-en/market-access-services/regulations-and-standards/eu-commission-implementing-regulation-eu-2025-2392-on-the-technical-description-19957
- Product Liability Directive (EU) 2024/2853, Official Journal text via Publications Office:
  http://publications.europa.eu/resource/celex/32024L2853 (also
  https://eur-lex.europa.eu/eli/dir/2024/2853/eng). Read: Art. 2, 4, 5, 6, 11, 12, 15, 16, 22.
  Date discrepancy and transposition count (search results, not verified):
  https://www.dwt.com/insights/2026/12/eu-revised-product-liability-directive-software-ai ;
  https://www.americanbar.org/groups/litigation/resources/newsletters/mass-torts/europe-rewrites-product-liability-playbook-global-manufacturers-directive-2024-2853/
- Machinery Regulation (EU) 2023/1230, Official Journal EN text (Art. 3(3) "safety component"):
  http://publications.europa.eu/resource/cellar/51ed7804-1617-11ee-806b-01aa75ed71a1.0006.03/DOC_1
  (see `01-regulation.md` S1).
- GDPR, Regulation (EU) 2016/679 (Art. 28 reference not re-read this session):
  https://eur-lex.europa.eu/eli/reg/2016/679/oj
- Siemens, Openness V19 System Manual:
  https://cache.industry.siemens.com/dl/files/886/109826886/att_1163875/v1/TIAPortalOpenness_enUS_en-US.pdf ;
  Openness V16 manual:
  https://cache.industry.siemens.com/dl/files/802/109773802/att_1007204/v1/TIAPortalOpenness_en-US.pdf ;
  SIMATIC Safety V21.1 manual:
  https://support.industry.siemens.com/dl/files/126/54110126/att_915537/v7/ProgFAILenUS_en-US.pdf ;
  Siemens royalty-free licence:
  https://raw.githubusercontent.com/siemens/tia-portal-openness-code-snippets/HEAD/LICENSE.md
- Rockwell: https://github.com/RockwellAutomation/ra-logix-designer-vcs-custom-tools ;
  https://pypi.org/project/pyldsdk/ ; Sample Code Library
  https://www.rockwellautomation.com/en-be/support/product/product-downloads/sample-code-library.html
- Beckhoff TwinSAFE XML import/export:
  https://download.beckhoff.com/download/Document/automation/twinsafe/twincat3-safety-editor_xml-import_export_en.pdf
- CODESYS: https://us.store.codesys.com/codesys-git.html ;
  https://store.codesys.com/en/codesys-file-based-storage.html
- PLCopen downloads (TC6 XSD, IEC 61131-10 code components): https://plcopen.org/downloads ;
  IEC 61131-10: https://webstore.iec.ch/en/publication/33034
- OSS and corpus licences: `docs/research/05-oss-and-corpus.md` §7 (OSCAT licence PDF:
  https://us.store.codesys.com/media/n98_media_assets/files/604300-F/0/License%20Agreement.pdf ;
  SIMATIC AX licence: https://github.com/simatic-ax/lpmlv2022/blob/main/LICENSE.md).
