# Brief for patent counsel: freedom-to-operate (FTO) search for LogicProof

**Status:** draft for sending to a patent attorney (EP / DE / US). **Date:** 2026-12-15.
**Prepared by:** an AI assistant working for the LogicProof founder. **The author is not a lawyer.**
This brief gives facts and questions only. It contains no legal opinion. Nothing here says that any
patent is or is not valid, in force, or infringed. Every patent status below comes from public
databases (mostly Google Patents) and must be confirmed by counsel in the official registers.

Related files: `docs/research/06-ip.md` (preliminary patent scan, source of most facts below),
`docs/research/00-SYNTHESIS.md`, `docs/legal/OPEN_QUESTIONS.md` (row L-16 and L-21),
`docs/legal/LICENSE_REVIEW_BRIEF.md` (licensing and liability, separate lawyer).

---

## Contents
1. [What we ask for, in one paragraph](#1-what-we-ask-for)
2. [Product description (technical)](#2-product-description)
3. [Target markets](#3-target-markets)
4. [Timeline](#4-timeline)
5. [Known references](#5-known-references)
6. [Questions for counsel](#6-questions-for-counsel)
7. [Requested deliverables and classification codes](#7-requested-deliverables)
8. [Design-around topics to discuss](#8-design-around-topics)
9. [Defensive publication and own-patent strategy](#9-defensive-publication-and-own-patents)
10. [Budget / RFQ template](#10-budget-rfq-template)
11. [Sources](#11-sources)

---

<a id="1-what-we-ask-for"></a>
## 1. What we ask for

LogicProof is a planned, proprietary, on-premises software tool. It reads PLC (programmable logic
controller) programs exported from vendor engineering tools, finds the code that can influence
safety functions, and shows which safety functions a code change may affect. It also produces
signed evidence files for machine builders under the EU Machinery Regulation (EU) 2023/1230 and the
Cyber Resilience Act (EU) 2024/2847. It is **decision support**, not certification.

We ask counsel to:
- run a professional FTO search for the technical elements in section 2, in the markets in
  section 3, before the first paid pilot or public demo (section 4);
- review the references we already found (section 5);
- advise on design-arounds (section 8) and on our own patent / defensive-publication strategy
  (section 9).

An engineer's preliminary scan exists (`docs/research/06-ip.md`). It is **not** an FTO. It had
clear gaps: no classification search, no assignee sweep, no German/Chinese/Japanese full-text
search, no EPO Register check, and claims read only at claim-1 level.

---

<a id="2-product-description"></a>
## 2. Product description (technical level)

### 2.1 Architecture in brief

| Part | Planned technology | Where it runs |
|---|---|---|
| Analysis core | Rust | Customer's own server or PC (on-prem, can be air-gapped) |
| Siemens export agent | C# / .NET on Windows. Uses Siemens **TIA Portal Openness**, loading `Siemens.Engineering.dll` from the customer's own licensed TIA Portal install. We do not ship the DLL | Customer's engineering PC |
| Web UI and API | TypeScript web UI, versioned API, CLI for CI pipelines | Customer premises |
| Storage | Database plus content-addressed file store (SHA-256) | Customer premises |

Inputs: Siemens SimaticML XML and SIMATIC SD text files (TIA Portal V20/V21+), Rockwell L5X XML
(Studio 5000 Logix Designer), later PLCopen XML (IEC 61131-10 / TC6) and Beckhoff TwinCAT files.
The tool reads exported files. It does **not** run inside a PLC, does **not** download code to a
PLC, does **not** put any machine into a safe state, and does **not** block or interlock PLC
instructions.

Default posture: no telemetry, no cloud calls, no LLM calls. Safety-relevance decisions are
rule-based, deterministic and explainable. Machine learning or LLMs, if added later, may only
suggest or explain (see E13).

### 2.2 Technical elements (numbered for claim charting)

Counsel may use these numbers when comparing claims. "Status" says whether the element is core v1,
planned, or an idea not yet decided.

| # | Element | What it does (technical) | What it does NOT do | Status |
|---|---|---|---|---|
| **E1** | Export / ingestion | Accepts user-exported files, or exports them through Openness on the customer's TIA install. Reads per-block **F-signatures** (vendor safety checksums) through the Openness API and stores them as provenance. Accepts Git / VCI folders | Does not write to the TIA project, does not unlock know-how-protected blocks, does not talk to a PLC | Core v1 |
| **E2** | Parsing to IR | Parses each vendor format (text and graphical languages: ST/SCL, LAD/FBD networks, ladder rungs) into one vendor-neutral **intermediate representation (IR)**: project, tasks, program units, networks/statements, variables, I/O addresses, safety flags. Keeps source locations. IR is versioned, serialised and content-addressed (hash) | — | Core v1 |
| **E3** | Dependence graph and slicing from safety I/O | Builds call graph, instance tree, control-flow and data-dependence graph, with edges inside one PLC scan, across scans (next-scan), and across tasks. Computes **backward and forward program slices** starting at safety inputs/outputs and at the boundary of the vendor safety program (e.g. Siemens F-blocks, Rockwell safety task). Unknown constructs make the slice bigger (conservative), and are reported | Does not compute an authentication signature from the slice | Core v1 |
| **E4** | Semantic diff | Compares two versions of a program at IR level, not text level. Two steps: structural matching of elements, then a semantic check of matched elements | — | Core v1 |
| **E5** | Safety-function impact mapping | Imports a list of safety functions (SF-01...SF-n, from the customer's risk assessment, e.g. CSV/Excel/ReqIF). User maps safety I/O to each safety function, with suggestions. Computes: changed elements (E4) ∩ safety slices (E3) → **affected safety functions** → validation tests to repeat | Does not decide that a change is acceptable | Core v1 |
| **E6** | Explanation paths | For each finding, shows the shortest dependence path from the changed element to the safety output / safety function ("why is this affected?") | — | Core v1 |
| **E7** | Rule checks | Rule engine with safety rules, e.g. safety outputs written from standard code, HMI writes into bypass or muting logic, changed timers in safety paths | — | Planned v1 |
| **E8** | Signed evidence manifests | Per release: SHA-256 of every analysed file, vendor signatures read in E1, list of safety functions and mapped code, diff summary, affected safety functions, rule results, reviewer/approver identities, tool and rule-set version, hash of the analysis output. Signed (offline signing or customer PKI; in-toto / Sigstore-style formats under evaluation). Exported as signed JSON plus PDF/HTML | Does not issue certificates; does not certify the program | Core v1 |
| **E9** | Intervention log | Append-only log of changes and reviews (who, what, when, why), kept 5+ years, to help the machine builder answer EU Machinery Regulation Annex III 1.2.1(f) questions | Off-machine record; it is not the machine's own on-board log | Planned v1 |
| **E10** | Signature / manifest per machine serial | Maps machine serial numbers ↔ released software version ↔ vendor safety signatures ↔ evidence manifest. Can generate an identification manifest the machine builder can put on the machine (MR Annex III 1.1.9) | Does not run on the machine | Planned v1 |
| **E11** | Field reconciliation | Compares "as-found" uploads and signatures from machines in the field with the released baseline (E10). Flags unexplained differences | Offline comparison of files supplied by the user. No live query of a controller in v1. No safe-state reaction | Idea, likely v1.x |
| **E12** | Four-eyes review | Records human review and sign-off (reason, role, time) on a change report | The record is a human decision. The tool does not gate or block the PLC | Planned v1 |
| **E13** | Optional later features | Local (on-prem) LLM explanations of findings; formal-verification bridge (external model checkers); possibly ML-based *suggestions* of which I/O belong to which safety function | No ML-based "change affects safety" gating or approval threshold (see reference R10) | v2+, undecided |

---

<a id="3-target-markets"></a>
## 3. Target markets

| Market | Why | Priority |
|---|---|---|
| Germany, Austria, Switzerland (DACH) | First customers: EU machine builders with 50-1,000 staff and 3-30 controls engineers, using Siemens and/or Rockwell PLCs | First (pilots 2027) |
| Italy, Nordic countries | Next expansion per the founding brief | Second |
| Rest of EU / EEA | The Machinery Regulation and CRA apply EU-wide | Later |
| United States | Rockwell installed base; possible OEM customers selling into the US; most of the listed US patents | Counsel to advise whether US FTO is needed before first EU pilots |
| Switzerland, UK | Not EU, but customers export there; check EP validations | Counsel to advise |

Source: `LOGICPROOF_MASTER_PROMPT.md` §3 ("start DACH, then Italy and Nordics").

**Where the software is "made, used, sold":** development in the EU (exact country to confirm with
the founder); installed and run on customer premises in the target countries. No hosted service.

---

<a id="4-timeline"></a>
## 4. Timeline

| Date | Event | Source |
|---|---|---|
| 2026-12-15 | Research done (Phase 0). Product definition (Phase 1) in progress. No production code yet | `docs/STATUS.md` |
| 2027 (months TBD) | Concierge pilots: we analyse a customer's exported project by hand plus early scripts, under NDA | `LOGICPROOF_MASTER_PROMPT.md` §13 |
| 2027 (months TBD) | First paid pilots with pilot-ready software installed at customer sites | master prompt §8 (milestone M8) |
| 2027-01-20 | EU Machinery Regulation (EU) 2023/1230 applies | `01-regulation.md` |
| 2027-12-11 | CRA (EU) 2024/2847 fully applies (Art. 14 reporting already since 2026-09-11) | `01-regulation.md`; CRA Art. 71(2) |
| Possible | Public demos, talks, whitepapers, trade-fair presence. **No date set. We will not disclose publicly before counsel advises** (section 9) | — |

**We need FTO results before the first paid pilot or any public demo**, as recommended in
`06-ip.md` §6. Please tell us what you can deliver in what time (section 10).

---

<a id="5-known-references"></a>
## 5. Known references

All bibliographic and status data: Google Patents, accessed 2026-12-15, unless noted. Google
itself says its legal status is "an assumption, not a legal conclusion". **Please confirm status
in the EPO Register and national registers.**

**About the EPO Register links.** The European Patent Register deep link uses the **application
number** (not the publication number), in the form
`https://register.epo.org/application?number=EP` + 8 digits (check digit left out). This form
matches an EPO example link and third-party documentation found on 2026-12-15. The Register
itself blocked automated access on 2026-12-15 (HTTP 403 / 429), so **we could not open these
links to confirm them**. If a link fails, search the publication number in the Register's Smart
search at https://register.epo.org (the EPO Register user manual says Smart search accepts
application, publication and priority numbers). Application numbers below come from the Google
Patents page of each patent.

### 5.1 Highest priority (please analyse claims in detail)

| Ref | Number(s) | Owner (per Google Patents) | Title (short) | Status (Google Patents) | EPO Register | Why it matters (elements) |
|---|---|---|---|---|---|---|
| **R1** | **EP2495625 B1** (A1) | Siemens AG | Authentication of a safety program of an automation device | "Active", anticipated expiry 2031-03-04, **but** legal events show lapses in several states, incl. GB ceased (non-payment) from 2021-03-04. Priority 2011-03-04; B1 published 2020-06-17 | [EP11156919](https://register.epo.org/application?number=EP11156919) (appl. EP11156919.0) | Closest to our core. Starts from safety-relevant (output) interface variables, traces **program paths**, builds path signatures and an overall signature; the description says changed actuators/machine parts can be identified. Overlaps **E3, E4, E5, E6**, and **E8/E10/E11** if we sign or compare anything per path. Please check status in DE, AT, FR, IT, NL, Nordics, CH, and any divisionals or national rights |
| **R2** | **US8910131 B2** (pub. US20120096428A1) | Pilz GmbH & Co KG | Generating an application program for a safety-related control unit | Active; anticipated expiry 2030-04-20 | n/a (US). Status: USPTO Patent Center | Checksum computed only over safety control instructions (diagnosis code excluded), so non-safety changes need no new approval. Overlaps **E8, E10, E11** if we compute a "safety-subset fingerprint", and **E12** if tied to approval. Also ask about EP/DE family members |
| **R3** | **EP2942683 B1**; **US9703277 B2** (pub. US20150323914A1) | Rockwell Automation Technologies Inc | Tracking changes in an industrial controller | EP "Active", anticipated expiry 2035-05-06 | [EP15166604](https://register.epo.org/application?number=EP15166604) (appl. EP15166604.7) | Logs project changes with user/device ID and time; sets a tag and an interlock in the controller until the change is verified. Overlaps **E9, E12**, and **E11** (change verification workflow). Our design is offline and has no interlocks |
| **R4** | **EP3647943 B1**; **US12073316 B2** (pub. US20200134457A1) | Siemens AG (EP also Siemens Corp) | Determining a characteristic of a change | EP "Active" (anticipated 2038-10-30) but lapses in GB (from 2024-10-30), CH, IE. US Active, adjusted expiry 2041-09-17 | [EP18203385](https://register.epo.org/application?number=EP18203385) (appl. EP18203385.2) | EP claim 1: ML decides whether a software change affects safety, computes a probability-type value, approves above a threshold. US claim 1 framed on autonomous vehicles. Relevant only to **E13** if we add ML classification; low for rule-based E3-E5 |
| **R5** | **US9032376 B2** | Synopsys Inc (original); Black Duck Software Inc (current, per Google Patents, which warns the list may be wrong) | Static analysis of code to determine impact of a change on a dependent component | Active; anticipated (adjusted) expiry 2033-10-04. Priority 2012-09-28; granted 2015-05-12. *Fetched 2026-12-15; this updates the `UNVERIFIED` row in 06-ip.md. Claims not read* | n/a (US). Ask about EP family | Generic change-impact via dependency graph and propagated "property evaluations". Overlaps **E3, E4, E5** in general software terms. Claims need reading |

### 5.2 Second priority (please check status and claims briefly)

| Ref | Number(s) | Owner | Topic | Status (Google Patents) | EPO Register | Why it matters |
|---|---|---|---|---|---|---|
| R6 | EP2447843 B1 | Siemens AG | Verifying the program of a fail-safe PLC: signature stored in the controller and in an external component (e.g. engineering system), compared after load; safe state on mismatch | Active; anticipated expiry 2030-10-06 | [EP10186727](https://register.epo.org/application?number=EP10186727) | **E10, E11**: comparing a released signature with a controller's signature. We are offline and do not trigger a safe state |
| R7 | EP2538288 B1; US8726091 B2 | Rockwell Automation Technologies Inc | Troubleshooting: step through recorded data to where an instruction output changed, following rung dependencies | Active | [EP12173389](https://register.epo.org/application?number=EP12173389) | **E6** (dependency paths), but on recorded runtime data, not static analysis |
| R8 | US8046588 B2 | Rockwell Automation Technologies Inc | Audit trail in a safety instrumented system via biometric signature | Active; adjusted expiry 2028-12-08. Claims not read | n/a (US) | **E9, E12** (audit log of approved changes) |
| R9 | US8799880 B2 (pub. US20120260239A1) | Siemens AG | Parallelising PLC programs using data dependencies across scan cycles | Active; adjusted expiry 2032-08-03 | n/a (US) | **E3** (cross-scan dependence edges), different purpose |
| R10 | US20160306337A1 | `UNVERIFIED` (snippet only) | Query a controller for running code and compare a digest with a trusted baseline | `UNVERIFIED` | n/a | **E11** field reconciliation. Please pull and check |
| R11 | WO2021146649A1 / US20230050691A1; US20200202008A1 (WO2018217191A1) | `UNVERIFIED` | Detecting malicious PLC code by comparison; PLC forensic data incl. changed function-block signatures | `UNVERIFIED` | n/a | **E4, E11**. Snippets only |

### 5.3 Likely prior art (expired, revoked or withdrawn per Google Patents)

These are listed because they may help show what was known before, and may limit the scope of
later patents. Counsel to judge.

| Ref | Number(s) | Owner | Topic | Status (Google Patents) | EPO Register |
|---|---|---|---|---|---|
| P1 | EP1043660 B1 (DE19916044 priority) | Siemens AG | Fail-safe system: F-modules with IDs and signature setpoint; runtime signature check | Expired - Lifetime (2020-04-07) | [EP00107593](https://register.epo.org/application?number=EP00107593) |
| P2 | EP1043640 A2 | Siemens (snippet) | Running signature per F-FB compared with stored target | "Withdrawn" per snippet. **`UNVERIFIED`** (page not fetched; application number unknown) | Use Smart search: EP1043640 |
| P3 | US8296733 B2 | Siemens AG | Log of edits to a PLC block; compare versions via last common log entry | Expired - Fee Related | n/a |
| P4 | US5161216 A | Wisconsin Alumni Research Foundation | Interprocedural slicing with system dependence graphs | Expired - Lifetime | n/a |
| P5 | EP2399174 B1 | Pilz GmbH & Co KG | Marking code where non-safety data flows into safety variables | **Revoked** | [EP10708907](https://register.epo.org/application?number=EP10708907) |
| P6 | WO2002067065 A2; EP1362269 B1; US7139622 B2; DE10108962 A1 | Pilz GmbH & Co KG | Grouping safety program modules into input / logic / output | WO "Ceased"; **EP1362269 B1 "Revoked"** (Google Patents, fetched 2026-12-15; new vs 06-ip.md). US/DE status not checked | [EP02716730](https://register.epo.org/application?number=EP02716730) |
| P7 | DE102004018857 A1; EP1738233 B1/B2; US8335573 B2 | Beckhoff Automation GmbH & Co KG | Safety control via small safety modules over a safety protocol | DE "Withdrawn"; **EP1738233 "Expired - Lifetime"**, B2 published 2014-10-29 (Google Patents, fetched 2026-12-15). US status not checked | [EP05733921](https://register.epo.org/application?number=EP05733921) |
| P8 | US6941261 B1 | General Electric Co | Cause-and-effect logic for safety applications | Expired - Lifetime | n/a |
| P9 | EP0323707 A2 | `UNVERIFIED` | Nuclear software V&V: find code affected by a change | `UNVERIFIED` (1980s by number) | Use Smart search: EP0323707 |

Non-patent prior art we know of (not compiled for patent use): classic program-slicing literature
(Weiser; Horwitz, Reps and Binkley), SDG-based change-impact analysis for IEC 61131-3 (JKU, SANER
2016), regression verification for PLC software (KIT/TUM, ETFA 2015), CERN PLCverif, iec-checker,
and an open-source Apache-2.0 prototype called INTERLOCK (Rockwell L5X). See
`docs/research/03-analysis-techniques.md`, `04-competition.md`.

---

<a id="6-questions-for-counsel"></a>
## 6. Questions for counsel

**Scope and status**
1. For R1-R5: what is the current legal status per country in our target markets (section 3)?
   Are there divisionals, continuations, national rights or pending family members we have not
   seen?
2. For the EP patents (R1, R3, R4, R6, R7): are they under the jurisdiction of the Unified Patent
   Court (UPC) for participating states, or opted out? How does that change our risk?
3. Which assignees and classes should the full search cover beyond section 7? Are there recent
   (2023-2026) applications on PLC version control, "industrial DevOps", or AI/LLM for PLC code
   that we should watch?

**Per element**
4. Do any claims read on **E3 + E5** (slicing from safety I/O and mapping to safety functions)
   when no signature is formed? Is the path-signature idea in R1 essential to its claims?
5. Do any claims read on **E8 / E10 / E11** (hashes and signatures per release and per machine
   serial; comparison of field uploads with a baseline)? Does it matter whether we hash only
   safety-relevant code (R2) or all files?
6. Does **E9 + E12** (audit log plus human four-eyes sign-off, no controller interlock) come close
   to R3 or R8?
7. Does reading vendor F-signatures (E1) and showing them in reports raise any patent issue, as
   opposed to computing our own?
8. Is the planned E13 (ML suggestions only, no approval threshold) clear of R4? Where is the line?

**Risk handling**
9. How should engineers deal with patents from now on? (`06-ip.md` recommends that engineers do
   not read in-force claims in detail without counsel, because of US wilful-infringement risk.)
   Please give us a simple written rule.
10. What should we record now (dated design notes, ADRs) to support independent development and
    any prior-use position later?
11. Should the FTO cover the Windows export agent separately, given it drives the vendor's own
    tool (Openness) on the customer's PC?
12. Would customers expect an IP indemnity in pilot and v1 contracts? What scope is realistic for
    a start-up, given the FTO result?

---

<a id="7-requested-deliverables"></a>
## 7. Requested deliverables

### 7.1 FTO opinion scope

Please quote for the following, and tell us if you suggest a different scope.

| # | Deliverable | Detail |
|---|---|---|
| D1 | Search report | Classification sweep (7.2), assignee sweep (7.3), keyword search in EN and **DE** (e.g. "sicherheitsrelevant", "Sicherheitsprogramm", "Programmänderung", "Signatur", "Auswirkungsanalyse"), plus JP/CN if you advise it. Pending applications included. Hit list with relevance per element E1-E13 |
| D2 | Status check | Legal status per country for R1-R11 and any new high-relevance hits, from the EPO Register and national registers (DE DPMA, plus others in section 3) and USPTO |
| D3 | Claim charts | For the top hits (we expect R1-R5 plus new ones): independent claims vs elements E1-E13 |
| D4 | FTO opinion | Written opinion for jurisdictions EP (validated states in section 3), DE, US. Covers v1 elements E1-E12; separate short note on E13 |
| D5 | Design-around memo | Concrete options for any element with material risk (see section 8) |
| D6 | Patent hygiene rules | One-page rule for engineers (question 9) and for public communications (section 9) |
| D7 | Watch | Proposal for a patent watch (assignees + classes + keywords), quarterly |
| D8 | Own-IP advice | Short memo on own filings vs defensive publication (section 9) |

### 7.2 Classification codes to sweep

Titles below were read from the USPTO copy of the CPC scheme (version 2026.08) on 2026-12-15,
through a summarising fetch tool. **Counsel should confirm codes and titles** in the official CPC
scheme and add or drop codes as they see fit.

| CPC code | Title (as read) | Why relevant | Checked |
|---|---|---|---|
| **G05B 19/05** | "Programmable logic controllers, e.g. simulating logic interconnections of signals according to ladder diagrams or function charts" | Core: PLC programs | Title confirmed |
| **G05B 19/042** | (under G05B 19/04 "Program control other than numerical control, i.e. in sequence controllers or logic controllers") "using digital processors" | Control programs on digital processors; a search result notes G05B 19/05 takes precedence | Title confirmed |
| G05B 19/0428 | "Safety, monitoring" | Safety aspects of such control | Title confirmed |
| G05B 19/048 | "Monitoring; Safety" | Safety and monitoring of sequence/logic control | Title confirmed |
| **G05B 9/02** | (under G05B 9/00 "Safety arrangements") "electric" | Electric safety arrangements of control systems. Likely lower relevance (often hardware-level), but sweep for completeness | Title confirmed; relevance for counsel |
| G05B 23/02 | "Electric testing or monitoring" | Testing/monitoring of control systems | Title confirmed |
| **G06F 8/71** | "Version control (security arrangements therefor [G06F 21/57]); Configuration management" | E4, E8, E10: versions and releases | Title confirmed |
| **G06F 8/75** | "Structural analysis for program understanding" | E3, E6 | Title confirmed |
| G06F 8/433 | "Dependency analysis; Data or control flow analysis" (under G06F 8/43 "Checking; Contextual analysis", G06F 8/41 "Compilation") | E3 slicing | Title confirmed |
| G06F 8/70 | "Software maintenance or management" | Change management in general | Title confirmed |
| G06F 11/3604 | "Analysis of software for verifying properties of programs" (marked 2025-01) | E3, E7, static analysis | Title confirmed |
| G06F 11/3608 | "using formal methods, e.g. model checking, abstract interpretation" (marked 2025-01) | E13 formal verification bridge | Title confirmed |
| G05B 2219/13 | "Plc programming" (indexing scheme) | PLC programming aspects | Title confirmed |
| G05B 2219/14 | "Plc safety" (indexing scheme) | PLC safety aspects | Title confirmed |
| G05B 2219/13152 | "Modification of program" | Program changes | Title confirmed |
| G05B 2219/13153 | "Modification, change of program in real time" | Online changes (likely lower relevance) | Title confirmed |
| G05B 2219/24042 | "Signature analysis, compare recorded with current data, if error then alarm" | E10, E11 | Title confirmed |
| G05B 2219/24169 | "Identification of last person who changed program" | E9, E12 | Title confirmed |
| G05B 2219/24008 | "Safety integrity level, safety integrated systems SIL SIS" | Safety context | Seen in one fetch; a second fetch gave a different code for a similar title. **`UNVERIFIED`** |
| G06F 21/64 | Data integrity (checksums, signatures) | E8 signing | **`UNVERIFIED`** (title not seen) |
| G06F 21/57 | Referenced in the G06F 8/71 title as "security arrangements therefor" | E8, E10 | Reference only; title not read |

### 7.3 Assignees to sweep (from `06-ip.md` §5)

Siemens, Rockwell Automation, Pilz, Phoenix Contact, Beckhoff, B&R / ABB, Schneider Electric, Sick,
HIMA, Honeywell, Emerson, Yokogawa, Mitsubishi Electric, Omron, Keyence, CODESYS GmbH, plus PLC
version-control / DevOps vendors (e.g. Copia Automation, AUVESY-MDT (octoplant), Comquent; names
from `04-competition.md`), plus Synopsys / Black Duck (R5).

---

<a id="8-design-around-topics"></a>
## 8. Design-around topics to discuss

These are engineering ideas for counsel to test against claims. We do not know yet whether any of
them is needed or would work legally.

| Topic | Elements | Idea to discuss | Linked refs |
|---|---|---|---|
| No path signatures | E3, E5, E6, E8 | Report slices, diffs and explanation paths as **lists and graphs**, not as a signature built from identifiers along program paths. Hash whole files or whole elements, not paths | R1 |
| No "safety-subset checksum" tied to approval | E8, E10, E12 | Use per-element hashes or full-file hashes, and diff results, instead of one checksum over safety instructions only. Keep the human approval record separate from any checksum | R2 |
| Offline only, no interlocks | E9, E11, E12 | No tags or interlocks in the controller; no action on the PLC; the tool only reports. Sign-off is a record, not a gate | R3, R6, R8 |
| Vendor signatures as read-only evidence | E1, E10, E11 | Show the vendor's own F-signature or safety signature as found; do not compute our own signature over the safety program to "authenticate" it | R1, R6 |
| Field reconciliation by file comparison | E11 | Compare files the user supplies (uploads, exports). No live querying of controllers in v1 | R6, R10 |
| No ML gating | E13 | Rule-based safety relevance in v1. If ML is added, it only suggests (e.g. I/O-to-safety-function mapping); no probability threshold that approves a change | R4 |
| Use expired prior art | E3, E4 | Build on documented expired techniques (SDG slicing P4, block version comparison P3, safety program signatures P1) and keep the design record | P1, P3, P4 |

---

<a id="9-defensive-publication-and-own-patents"></a>
## 9. Defensive publication and own-patent strategy

Background from `06-ip.md` §6: we may want to (a) file our own applications on genuinely new core
methods, or (b) publish some techniques defensively so nobody else can patent them. Publication
destroys novelty for our own filings, and `06-ip.md` notes that the EPO has no general grace
period. We will not publish technical details until counsel advises.

Questions for counsel:
1. Which of E2-E11 look new enough to be worth a filing? Candidates we see (engineering view
   only): cross-vendor normalisation of SimaticML / L5X into one IR for slicing (E2+E3); slicing
   across scan cycles and tasks with conservative widening for unknown constructs (E3); mapping
   changed IR elements to safety functions and to the validation tests to repeat (E5); per-serial
   evidence manifests with field reconciliation (E10+E11).
2. Are such methods patentable at the EPO as computer-implemented inventions, and in the US? What
   is a sensible budget for 1-2 priority filings?
3. File first, then publish? Or publish defensively (technical disclosure, whitepaper,
   conference paper)? What is the right order and timing relative to pilots, trade fairs and
   sales material?
4. Do pilot presentations under NDA count as public disclosure? How should pilot NDAs be worded
   to protect novelty?
5. What is the US grace-period position, and should it change our plan? (We have not checked US
   law; counsel to advise.)
6. Who owns inventions made with pilot customers' engineers during pilots? What should the pilot
   contract say (see `LICENSE_REVIEW_BRIEF.md` L-20)?
7. Are dated ADRs in our Git repository enough as evidence of independent development, or do we
   need something else (e.g. notarised or time-stamped records)?
8. Should we keep some methods as trade secrets instead (the product runs on-prem, so customers
   receive binaries)?

---

<a id="10-budget-rfq-template"></a>
## 10. Budget / RFQ template

Please fill in and return. We have no budget figure yet; we want fixed or capped fees per phase
where possible.

```
REQUEST FOR QUOTE: Freedom-to-operate search and opinion, LogicProof
Date sent: ____________      Reply requested by: ____________

1. Firm and team
   Firm: ______________________   Lead attorney (EP / DE / US qualifications): ___________
   Technical background of the team (software, industrial automation): _______________
   Languages for search and reporting (EN, DE): ___________

2. Conflict check
   Do you act for any of: Siemens, Rockwell Automation, Pilz, Synopsys / Black Duck, Beckhoff,
   or competitors listed in section 7.3?  [ ] No  [ ] Yes, details: ______________

3. Confidentiality
   NDA in place before technical details are shared: [ ] yes, signed on ________

4. Scope and price (per deliverable in section 7.1)
   | Deliverable | Included? | Fee type (fixed / cap / hourly) | Amount (EUR, excl. VAT) | Time to deliver |
   | D1 Search report               |   |   |   |   |
   | D2 Status check (R1-R11 + hits)|   |   |   |   |
   | D3 Claim charts (n = __)       |   |   |   |   |
   | D4 FTO opinion EP/DE           |   |   |   |   |
   | D4 FTO opinion US              |   |   |   |   |
   | D5 Design-around memo          |   |   |   |   |
   | D6 Patent hygiene rules        |   |   |   |   |
   | D7 Patent watch (per year)     |   |   |   |   |
   | D8 Own-IP / defensive pub memo |   |   |   |   |
   Hourly rates (partner / associate / searcher): ____ / ____ / ____
   Expenses (database fees, translations): ____________

5. Assumptions and exclusions
   Jurisdictions covered: ____________   Number of references charted: ____
   Elements covered: E1-E12 [ ]   E13 [ ]
   What is NOT included: ______________________

6. Timing
   Earliest start: ________   Preliminary findings (top risks) by: ________
   Final opinion by: ________ (we need this before first paid pilot / public demo, 2027)

7. Inputs you need from us
   [ ] this brief   [ ] docs/research/06-ip.md   [ ] architecture doc (when ready)
   [ ] call with founder (__ hours)   [ ] other: ______________

8. Payment terms: ______________
```

---

<a id="11-sources"></a>
## 11. Sources

All accessed 2026-12-15.

- Preliminary scan and all patent pages listed there: `docs/research/06-ip.md` §7.
- Google Patents pages fetched for application numbers and status:
  https://patents.google.com/patent/EP2495625B1/en ;
  https://patents.google.com/patent/EP2942683B1/en ;
  https://patents.google.com/patent/EP3647943B1/en ;
  https://patents.google.com/patent/EP2447843B1/en ;
  https://patents.google.com/patent/EP2538288B1/en ;
  https://patents.google.com/patent/EP2399174B1/en ;
  https://patents.google.com/patent/EP1043660B1/en ;
  https://patents.google.com/patent/EP1362269B1/en ;
  https://patents.google.com/patent/EP1738233A1/en ;
  https://patents.google.com/patent/US9032376B2/en
- EPO Register: https://register.epo.org (automated access blocked: HTTP 403 / 429). Deep-link
  format from search results citing an EPO example link and the Wikiversity "EPO Register"
  template documentation: https://en.wikiversity.org/wiki/Template:EPO_Register/doc (seen in search
  results only). EPO Register user manual (Smart search by application, publication or priority
  number): https://link.epo.org/web/legal/register/en-european-patent-register-user-manual.pdf
- CPC scheme (USPTO copy, version 2026.08):
  https://www.uspto.gov/web/patents/classification/cpc/html/cpc-G05B.html ;
  https://www.uspto.gov/web/patents/classification/cpc/html/cpc-G06F.html
- Product features: `LOGICPROOF_MASTER_PROMPT.md` §6.1, §11; `docs/research/00-SYNTHESIS.md`
  (insights 4, 10, 13; new ideas 3-4).
