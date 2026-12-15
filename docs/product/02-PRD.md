# 02 — Product Requirements Document (PRD): LogicProof v1

| | |
|---|---|
| **Status** | Draft for GATE 1 |
| **Date** | 2026-12-15 |
| **Owner** | Product lead (Claude), for the founder |
| **Inputs** | `docs/product/01-concept-exploration.md`; `docs/research/00`–`07`; `LOGICPROOF_MASTER_PROMPT.md` §5, §9–§14, §16 |
| **Decides at** | GATE 1 (product shape and v1 scope) |

**Conventions.**
- Research citations look like "(research/04 §2.4)". The research files hold all URLs and access dates.
- **H:** = hypothesis to validate. `UNVERIFIED` = fact not confirmed in research.
- IDs are stable. Never re-use a retired ID. Features: `F-xxx`. Functional requirements: `FR-xxx`. Non-functional requirements: `NFR-xxx`. Evidence-pack elements: `EP-xx`. Journeys: `J1`–`J7`. Risks: `R-xx`. Open questions: `Q-xx`.
- Wording rule: LogicProof *flags*, *suggests* and *produces evidence*. It never *certifies*, *guarantees* or *accepts*. Acceptance is the engineer's act under the vendor procedure.

---

## Contents
1. Vision, positioning, value proposition, non-goals
2. Problem and evidence
3. Personas and jobs to be done
4. Core user journeys
5. Feature list (MoSCoW)
6. Functional requirements
7. Non-functional requirements
8. Evidence-pack specification
9. Analysis scope and known limitations (v1)
10. Success metrics
11. Pricing and packaging hypotheses
12. Release plan and milestones
13. Risks and mitigations
14. Open questions
15. Glossary (EN / DE)
- Appendix A: Traceability, research insight → feature

---

## 1. Vision, positioning, value proposition, non-goals

### 1.1 Vision
Every change to machine safety software is understood, scoped and documented in hours instead of days, and no safety-relevant side effect stays hidden in standard code.

### 1.2 Positioning statement
> **For** functional-safety and controls engineers at EU machine builders who must accept changes to safety PLC programs,
> **LogicProof is** an on-premises change-impact assistant for safety acceptance
> **that** shows which safety functions a change touches, including through standard (non-safety) code and through unchanged blocks, explains why, suggests which validation tests to repeat, and produces a reviewable record that follows the vendor's acceptance-of-changes steps.
> **Unlike** version-control and CI tools (Copia, octoplant, CodeShuttle, IndustrialFlow), which show *that* something changed, and vendor tools, which show *which F-blocks* changed,
> **LogicProof** traces each change to the *safety functions and tests* it affects, with an evidence path for every finding, and leaves the decision with a named engineer.

Basis: no commercial product found does safety-function-level impact analysis through standard code (research/04 §1, §3); Siemens leaves the impact analysis to the user (research/04 §2.8, Siemens V21.1 §11.10).

### 1.3 Unique value proposition
**From "which blocks changed" to "which safety functions and tests are affected, and why", in minutes, on your premises.**

Three proof points we must be able to show in every demo:
1. A change in a *standard* block that feeds a safety function, flagged with the path to the safety output (research/00 new idea 7).
2. An *unchanged* F-block whose behaviour is affected by a change elsewhere (Siemens: "This can also be safety-related project data that has not been changed", research/04 §2.8).
3. A suggested revalidation scope with a written reason for each test that is *not* suggested (MR Recital (26), research/01 §B1; IFA MM_1, research/07).

### 1.4 Non-goals (v1)
| # | Non-goal | Why |
|---|---|---|
| NG-1 | Accepting, approving or certifying safety programs | Siemens forbids Openness for acceptance data (research/01 A-7); master prompt §2.7 |
| NG-2 | Replacing the vendor compare, safety printout, function test or wiring test | These stay the authority (research/07 "Change handling") |
| NG-3 | Writing to PLC projects or PLCs; code generation; importing into TIA/Studio 5000 | Keeps LogicProof a T2-style tool (concept §3.3); master prompt §14 |
| NG-4 | Online PLC access, live monitoring | Master prompt §14 |
| NG-5 | Version control, backup, CI/CD platform | Copia, octoplant, CodeShuttle, IndustrialFlow own it (research/04 §6) |
| NG-6 | Being the machine's own identification display or intervention log | The legal duty is on the machine (research/01 "Implications" 1) |
| NG-7 | Cloud SaaS, telemetry, cloud LLM calls | Ground rule 4 |
| NG-8 | ML/LLM deciding safety relevance | Ground rule 5; patent EP3647943 (research/06 §4) |
| NG-9 | Formal verification; CODESYS/TwinCAT/B&R/Pilz support | Master prompt §14; research/03 §7 |
| NG-10 | Risk-assessment authoring | Safexpert, ce-copilot etc. (research/04 §2.5, §2.10) |
| NG-11 | Whole-machine CRA SBOM/VEX management | IndustrialFlow, octoplant (research/04 §2.2, §2.4) |
| NG-12 | Signature-based "authentication" of programs over safety paths | Pending patent FTO on EP2495625 (research/06 §6) |

---

## 2. Problem and evidence

| Problem | Evidence |
|---|---|
| Every safety-program change needs an impact analysis and scoped re-validation, but no method or tool exists | Siemens §11.10 step 2; Rockwell 1756-RM012 (snippet); IEC 61508-3 7.8; ISO 13849-1 measures 1.7/2.9 and IFA MM_1/MM_2; IEC 62061 8.3.8/8.4.10; SINTEF: "no guidance on how this analysis shall be carried out" (research/01 §B5; research/07) |
| Tools show changed blocks, not affected safety functions | research/07 "Where the evidence chain breaks" 1; research/04 §3 matrix (no "Yes" in the safety-impact column) |
| Safety leaks through standard code; Siemens only *lists* standard tags read by the safety program | research/04 §2.8 (§8.2, §11.9) |
| Side effects on unchanged parts ("Rückwirkungsfreiheit") are checked by hand | research/07 "Change handling" (Siemens 2016 manual) |
| From 20 Jan 2027 the machine must identify its safety software and keep a tracing log; assessors use GS-IFA-M25 | research/01 A-1, §B1, §B3, §B4 |
| Field copies drift from the archive | research/07 P4, P5 (signals, not proof) |

---

## 3. Personas and jobs to be done

Persona evidence is from job ads and practitioner sources (research/07 "Persona signals"; confidence medium). Budget ownership is a weak signal (research/07 "Budget ownership"; confidence low).

### P1 — Functional-safety / validation engineer ("Validation Engineer Software & Funktionale Sicherheit") — *primary user*
| | |
|---|---|
| Context | Plans and runs validation and revalidation; ISO 13849 / IEC 62061 / IEC 61508; often ZMSE or similar certification (research/07) |
| Main JTBD | *When* a safety program has changed after acceptance, *I want to* know which safety functions are affected and which tests to repeat, *so that* I can sign the acceptance with confidence and without re-testing everything. |
| Other jobs | Check "Rückwirkungsfreiheit" for unchanged parts; document the impact analysis for the file; defend the scope to an assessor |
| Pains | Manual tracing through LAD/FBD; standard-code feeders invisible; no written reason for skipped tests (*H*) |
| Needs from LogicProof | Evidence path per finding; coverage statement; suggested scope with reasons; exportable record |
| Success | Fewer hours per change; zero surprises at FAT/SAT or audit (*H*) |

### P2 — Controls engineer / PLC programmer — *change author*
| | |
|---|---|
| Context | Writes and changes PLC code in TIA Portal / Studio 5000; often under time pressure at commissioning (research/07 workflow step 9) |
| Main JTBD | *When* I change code near safety logic, *I want to* see before handover whether I touched a safety function, *so that* I do not get surprised in review or cause a hidden side effect. |
| Pains | Does not know which standard tags feed the safety program; review comes late (*H*) |
| Needs | Fast pre-check (CLI or upload); clear list of affected functions; ability to state reason and ticket |
| Success | Changes pass review first time (*H*) |

### P3 — Head of controls ("Leiter Elektrokonstruktion und Automatisierung") — *economic buyer (hypothesis)*
| | |
|---|---|
| Context | Leads electrical design and automation team; owns tooling, standards, schedules; supports customer acceptance (research/07). One case study names a "Director of Control Systems & Automation" as contact (research/07 S16) |
| Main JTBD | *When* my team must deliver machines under the new MR with the same headcount, *I want* a repeatable, fast way to handle safety changes, *so that* commissioning time and audit risk go down. |
| Pains | Senior safety engineers are a bottleneck; inconsistent documentation; field changes not coming back (*H*) |
| Needs | Measurable time savings; low IT effort (on-prem, simple install); fits existing tools (Git, octoplant, Copia) |
| Success | Hours per safety change; audit findings; on-time FAT/SAT (*H*) |

### P4 — CE-Koordinator / Spezialist Maschinensicherheit — *evidence consumer and influencer*
| | |
|---|---|
| Context | Owns risk assessment coordination, technical file, DoC, operating-manual content; works "an den Schnittstellen zu Software, Steuerungstechnik und Cybersecurity" (research/07) |
| Main JTBD | *When* a machine is released or changed, *I want* a complete, consistent evidence set for the safety software, *so that* the technical file and manual are correct and I can answer an assessor or authority. |
| Pains | New MR content duties (identification, logs, manual text, GS-IFA-M25 T16–T22) (research/07 "Where the evidence chain breaks" 4) |
| Needs | Release record per serial; identification manifest; SBOM-style list; text blocks for the manual; 10-year archive |
| Success | No missing documents at audit (*H*) |

### P5 — Commissioning / service engineer ("Inbetriebnahmetechniker") — *field changes*
| | |
|---|---|
| Context | Makes changes on site; must run partial acceptance tests (research/07) |
| Main JTBD | *When* I must change safety-related code on site, *I want to* know quickly what to re-test and record it properly, *so that* the machine restarts safely and the office archive stays correct. |
| Pains | Offline, on-site; field copy diverges from archive (research/07 P4, P5) |
| Needs | Offline-capable analysis; as-found vs released comparison; simple record |
| Success | Field changes reconciled with the baseline (*H*) |

### P6 — External assessor / notified body / market-surveillance authority — *consumer of evidence, not a buyer*
| | |
|---|---|
| Context | DGUV Test uses GS-IFA-M25 as a partial test in MR type-examination (research/01 §B3); authorities may request source code or programming logic and the tracing log on reasoned request (research/01 §B1) |
| Main JTBD | *When* I assess a machine or answer a reasoned request, *I want* structured, verifiable evidence of software identity, interventions and change handling, *so that* I can judge conformity quickly. |
| Needs | Readable without LogicProof (PDF/HTML/JSON); verifiable hashes; clear limits of the tool; mapping to GS-IFA-M25 items |
| Success | Fewer follow-up questions (*H*) |

---

## 4. Core user journeys

Statuses of a change record: `Draft → In review → Impact approved → Tests recorded → Released`. Any input change after approval returns it to `In review` (FR-054).

### J1 — Connect project (target: first analysis within minutes of upload)
| # | Actor | Action | System response |
|---|---|---|---|
| 1 | Admin | Creates project "Machine type / safety program", selects vendor (Siemens) | Creates project; offers export options: upload SimaticML zip, upload SIMATIC SD folder, Git repo, optional export agent |
| 2 | Controls engineer | Uploads baseline exports (or runs the read-only agent on the engineering PC) | Hashes every file (SHA-256); parses; shows inventory: blocks per language, F-blocks, F-runtime groups, OBs/tasks, know-how-protected blocks, parse errors (never silently skipped) |
| 3 | Safety engineer | Marks snapshot as **accepted baseline**; enters collective F-signature from the safety printout; attaches printout PDF | Stores printout hash; compares entered signature with agent-read value if present; flags any mismatch |
| 4 | System | — | Runs first analysis: detects safety boundary (F-blocks, F-I/O, standard tags read by the safety program); builds dependence graph; shows coverage report |
| 5 | Safety engineer | Reviews coverage gaps (opaque blocks, widened constructs) | Lists each gap with location and effect ("widens slice of SF-…") |

### J2 — Map safety functions
| # | Actor | Action | System response |
|---|---|---|---|
| 1 | Safety engineer | Imports safety-function list (CSV/XLSX template: ID, name, PLr/SIL, sensors, actuators, related I/O) | Validates; shows row-level errors; creates register |
| 2 | System | — | Suggests I/O → safety-function links (naming, comments, addresses, F-I/O channels), each with confidence and a written rationale |
| 3 | Safety engineer | Confirms, edits or rejects each suggestion | Records who confirmed what; flags safety outputs mapped to no function ("orphan safety outputs") |
| 4 | Safety engineer | Imports validation plan (test ID, title, linked safety functions) | Flags functions without tests and tests without functions |
| 5 | Second safety engineer | Reviews and approves the mapping | Locks mapping version, hashes it; later edits create a new version that needs review |

### J3 — Review a change (pull-request style)
| # | Actor | Action | System response |
|---|---|---|---|
| 1 | Controls engineer | Uploads changed version (or CLI / Git commit) and selects the baseline | Parses; computes noise-free diff (layout and ID changes ignored) |
| 2 | Controls engineer | Imports or enters the Siemens compare result (changed F-blocks) | Reconciles vendor list with LogicProof's list; any difference becomes a blocking finding |
| 3 | System | — | Shows summary: changes by category; safety functions *affected / not affected / unknown*; unchanged-but-affected blocks; parameter and timing changes; coverage gaps |
| 4 | Safety engineer | Opens an affected function | Shows evidence path (change → … → safety output) with hop labels (same scan / next scan / other task / via instance) and source links; rendered LAD/FBD or SCL diff; semantic class (behaviour unchanged / stricter / looser / mixed) |
| 5 | Safety engineer | Dispositions each finding: *Agree*, *Not relevant (reason)*, *Needs analysis* | Records disposition, person, time |
| 6 | Safety engineer | Reviews suggested revalidation scope; adds/removes tests with reasons | Stores final scope; every test not suggested shows the reason (no path from any change) |
| 7 | Controls engineer | Enters change reason, requester, ticket; answers classification questions (incl. "risk assessment update needed?", "possible substantial modification?") | Stores answers in the record |
| 8 | Controls engineer | Submits for review | Blocks submission while findings are undisposed or vendor-compare differences are unexplained |

### J4 — Four-eyes approval
| # | Actor | Action | System response |
|---|---|---|---|
| 1 | Reviewer (safety) | Opens record | Shows exactly the evidence the author saw, plus dispositions; per-function "reviewed" checkboxes |
| 2 | Reviewer | Comments or requests changes | Returns record to author; notifies |
| 3 | Approver (safety, different person) | Re-authenticates; gives reason; approves the *impact analysis* | Checks role and independence rules; creates signed approval statement bound to the record hash; status `Impact approved` |
| 4 | Anyone | Changes input, mapping or rule set after approval | Invalidates approvals; status back to `In review`; logs why |
| 5 | Safety engineer | After running tests (outside LogicProof), attaches test-result references and confirms vendor acceptance steps were done | Status `Tests recorded`; record states LogicProof did not run or judge the tests |

### J5 — Release and evidence
| # | Actor | Action | System response |
|---|---|---|---|
| 1 | Release manager | Selects final version and the approved change records since the last release; enters final collective signature from the safety printout | Checks that every change since the last release has an approved record and recorded tests; checks signature consistency |
| 2 | System | — | Generates release evidence pack (signed JSON + HTML + PDF) including identification manifest and SBOM-style list (Section 8) |
| 3 | Release manager | Assigns machine serial numbers (list or range) and upload/commissioning dates | Stores release ↔ serial mapping in the audit log |
| 4 | CE-Koordinator | Exports technical-file section and manual text blocks | Export logged; files carry pack ID and hashes |

### J6 — Audit view
| # | Actor | Action | System response |
|---|---|---|---|
| 1 | Auditor (read-only role) | Logs in | Shows search by serial, date, safety function, signature, release |
| 2 | Auditor | Opens a serial number | Timeline: releases, change records, field reconciliations; each with verification status (hash chain intact / broken) |
| 3 | Auditor | Exports selection for a reasoned request | Generates PDF/JSON bundle; logs the export (who, what, when) |
| 4 | External party | Runs `logicproof verify <pack>` offline | Reports pass/fail per element; any modified byte fails with the element named |

### J7 — Field-change reconciliation
| # | Actor | Action | System response |
|---|---|---|---|
| 1 | Service engineer | For serial S, imports as-found data: program export taken from the machine's project, and/or collective signature read from the CPU display or web server, and/or machine log extract | Hashes and stores as-found snapshot with source and time |
| 2 | System | — | Compares with the release assigned to S (signature; full diff if an export exists) |
| 3a | System | If equal | Records "as-found matches release R" for S |
| 3b | System | If different | Flags divergence; runs impact analysis on the difference; opens a reconciliation record marked *unexplained* |
| 4 | Safety engineer | Links the divergence to an existing change record, or opens a new change record (J3) | Record closed as *explained*, or stays open and visible on the serial's timeline |

---

## 5. Feature list (MoSCoW for v1)

Release column: **v0** concierge, **v0.5** pilot build, **v1** general availability (Section 12).

### 5.1 Ingestion
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-001 | Import SimaticML exports (zip/folder), TIA V19–V21, incl. F_LAD/F_FBD | **Must** | v0.5 | P2 |
| F-002 | Import SIMATIC SD (`.s7dcl`/`.s7res`) from VCI workspace or Git | **Must** | v0.5 | P2 |
| F-003 | Siemens export agent: Windows, Openness, **read-only**, reads block F-signatures as "first indication" | **Must**, conditional on legal review L-02/L-03; fallback F-001/F-002 | v1 | P2 |
| F-004 | Import Rockwell L5X (full project and l5xplode layout) | **Must** (sequenced last; may slip to v1.1 by founder decision) | v1 | P2 |
| F-005 | Import from a Git repository (two commits or tags) | Should | v1 | P2 |
| F-006 | Content-addressed snapshot store (SHA-256 per artefact) | **Must** | v0.5 | all |
| F-007 | Capture vendor evidence: collective signature from safety printout (human-entered, confirmed), printout file, vendor compare result | **Must** | v0.5 | P1 |

### 5.2 Parsing and model
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-010 | SCL/ST parser with exact source locations | **Must** | v0.5 | — |
| F-011 | SimaticML LAD/FBD (incl. F_LAD/F_FBD) folded into IR with provenance (UId) | **Must** | v0.5 | — |
| F-012 | STL: conservative handling (opaque with declared interface; widens) | **Must** | v0.5 | — |
| F-013 | GRAPH: conservative handling; full semantics Won't v1 | **Must** (conservative) | v0.5 | — |
| F-014 | Versioned instruction catalogue (TON/TOF/TP, R_TRIG/F_TRIG, SR/RS, CTU/CTD, Siemens F-system blocks such as ESTOP1, SFDOOR, ACK_GL, FDBACK) | **Must** | v0.5 | — |
| F-015 | Know-how-protected blocks as opaque with interface; listed | **Must** | v0.5 | P1 |
| F-016 | Coverage report (modelled vs widened, per block and per safety function) | **Must** | v0.5 | P1 |
| F-017 | Rockwell RLL + ST into IR; GuardLogix safety task/program/tag marking; FBD/SFC conservative | **Must** (with F-004) | v1 | — |
| F-018 | Task/OB model incl. priorities and F-runtime groups | **Must** | v0.5 | — |

### 5.3 Safety model
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-020 | Safety-function register import (CSV/XLSX template) | **Must** | v0.5 | P1 |
| F-021 | Auto-detect safety boundary: F-blocks, F-I/O, F-runtime groups, standard tags read by the safety program | **Must** | v0.5 | P1 |
| F-022 | Guided I/O → safety-function mapping with deterministic suggestions, confidence, rationale, human confirmation, versioning | **Must** | v0.5 | P1 |
| F-023 | Validation-plan import; test ↔ safety-function links | **Must** | v0.5 | P1 |
| F-024 | Read Siemens Safety Validation Assistant model, if accessible | Could | v1.x | P1 |
| F-025 | ReqIF import | Won't (v1) | — | — |

### 5.4 Analysis
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-030 | Safety-relevance slicing over a scan dependence graph (intra-scan, next-scan, cross-task, I/O edges) | **Must** | v0.5 | — |
| F-031 | Standard-code feeder trace: upstream writers of every standard tag read by the safety program, incl. externally writable (HMI) tags | **Must** | v0.5 | P1, P2 |
| F-032 | Structural diff on normalised IR (layout/ID noise removed) | **Must** | v0.5 | P2 |
| F-033 | Semantic classification of Boolean changes (BDD/SAT): behaviour unchanged / stricter / looser / mixed | Should | v1 | P1 |
| F-034 | Impact analysis: affected / not affected / unknown per safety function, evidence paths, unchanged-but-affected elements | **Must** | v0.5 | P1 |
| F-035 | Revalidation-scope suggestions with reasons (and reasons for tests not suggested); wiring-test hint | **Must** | v0.5 | P1 |
| F-036 | Change classification: categories (logic, parameter/limit, timing preset, I/O address, configuration, HMI-writable path) and structured questions incl. substantial-modification prompt | Should | v1 | P1, P4 |
| F-037 | Safety rule checks (e.g. HMI-writable tag on a safety path; bypass/muting signal written in standard code; safety output written outside the safety program; timer preset change on a safety path) | Should | v1 | P1 |
| F-038 | Vendor-compare reconciliation (LogicProof change set vs Siemens compare; mismatches block approval) | **Must** | v0.5 | P1 |
| F-039 | Deterministic analysis manifest (tool version, rule-set version, input hashes, output hash) | **Must** | v0.5 | P6 |

### 5.5 Review and approval
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-040 | Pull-request-style change review UI: changes, rendered LAD/FBD and SCL diffs, affected functions, evidence paths, gaps | **Must** | v1 (v0.5: static HTML report) | P1, P2 |
| F-041 | Per-finding disposition with justification | **Must** | v0.5 (in report), v1 (UI) | P1 |
| F-042 | Four-eyes approval: roles, independence rules, re-authentication, reason, stale-approval invalidation | **Must** | v1 | P1, P3 |
| F-043 | Comments and mentions on findings | Should | v1 | P1, P2 |
| F-044 | Safety-function traceability graph (sensor → logic → actuator; impacted paths highlighted; accessible table alternative) | Should | v1 | P1 |
| F-045 | Safety-function owners (approval required from the owner of an affected function) | Could | v1.x | P3 |

### 5.6 Evidence
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-050 | Change impact record (HTML/PDF + signed JSON), structured along Siemens §11.10 steps | **Must** | v0.5 (HTML + JSON) | P1, P4 |
| F-051 | Release evidence pack (Section 8) with in-toto-style signed statements | **Must** | v1 | P4, P6 |
| F-052 | Safety-software identification manifest per release (content for machine display or export file) | Should | v1 | P4 |
| F-053 | SBOM-style list of safety-relevant software components (CycloneDX) | Should | v1 | P4 |
| F-054 | Machine serial number ↔ release mapping | **Must** | v1 | P4, P5 |
| F-055 | Append-only, hash-chained audit log; retention ≥ 5 years (default 10) | **Must** | v1 | P4, P6 |
| F-056 | Offline verification (`logicproof verify`) | **Must** | v0.5 | P6 |
| F-057 | Programming-logic archive per release (human-readable, 10-year retention) | Should | v1 | P4 |
| F-058 | Operating-manual text building blocks (how to read version/configuration; roles allowed to change) | Could | v1.x | P4 |

### 5.7 Field reconciliation
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-060 | As-found import (export, signature reading, machine log extract) and comparison with the released baseline | Should | v1 | P5 |
| F-061 | Reconciliation record (explained / unexplained) linked to change records | Should | v1 | P1, P5 |
| F-062 | Fleet view per machine type (status per serial) | Could | v1.x | P3, P5 |

### 5.8 Platform and integrations
| ID | Feature | MoSCoW v1 | Release | Persona |
|---|---|---|---|---|
| F-070 | On-prem single-node install; offline installer bundle | **Must** | v1 (v0.5: CLI binary) | P3 |
| F-071 | Local accounts + OIDC SSO; RBAC (SAML: Should) | **Must** | v1 | P3 |
| F-072 | CLI for CI and power users (analyse, diff, report, verify; JSON and SARIF output; exit codes) | **Must** | v0.5 | P2 |
| F-073 | Integration recipes: Copia Actions, Jenkins/IndustrialFlow | Could | v1.x | P2 |
| F-074 | English and German UI and reports | **Must** | v0.5 (reports), v1 (UI) | all |
| F-075 | Backup and restore with integrity check | **Must** | v1 | P3 |
| F-076 | Local LLM plain-language explanations | Won't (v1) | — | — |
| F-077 | Formal verification (regression proofs) | Won't (v1) | — | — |
| F-078 | CODESYS / TwinCAT / PLCopen XML | Won't (v1) | — | — |
| F-079 | TIA workflow Add-In (runs before safety compile) | Could | v1.x | P2 |

**v1 Must-have summary:** F-001, F-002, F-003 (conditional), F-004, F-006, F-007, F-010–F-018, F-020–F-023, F-030–F-032, F-034, F-035, F-038, F-039, F-040–F-042, F-050, F-051, F-054–F-056, F-070–F-072, F-074, F-075.

---

## 6. Functional requirements

Format: **Given / When / Then** acceptance criteria. Each FR links to features. "Reference corpus" = the seeded synthetic corpus plus pilot exports (master prompt §12).

### 6.1 Ingestion
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-001 | F-001 | Import SimaticML exports from TIA V19–V21 | **Given** a zip of SimaticML files incl. F_LAD and F_FBD blocks from TIA V19, V20 or V21, **when** the user imports it, **then** every file is listed with block name, type, language, F-flag, `Engineering version` and namespace versions, **and** each file has a SHA-256, **and** any file that cannot be parsed is listed with a reason (none is skipped silently). |
| FR-002 | F-001 | Key parsers on namespace URI, not TIA version | **Given** two files with the same TIA version but different `FlgNet` namespace versions (v4, v5), **when** imported, **then** each is parsed by the matching schema handler, **and** an unknown namespace version produces a clear "unsupported version" error. |
| FR-003 | F-002 | Import SIMATIC SD | **Given** a VCI workspace with `.s7dcl` and `.s7res` files, **when** imported, **then** LAD, FBD and SCL blocks, DBs, UDTs, F-DBs and F-UDTs are parsed with locations, **and** user texts from `.s7res` (YAML) are attached to their blocks. |
| FR-004 | F-003 | Read-only export agent | **Given** a TIA project on an engineering PC with Openness installed, **when** the agent runs, **then** it exports blocks, PLC data types and tag tables and reads per-block F-signatures, **and** writes a manifest (TIA version, agent version, export time, export method), **and** an automated test shows that the agent calls only read/export APIs from an allowlist. |
| FR-005 | F-003 | Signature labelling | **Given** an F-signature read via Openness, **when** it is displayed or stored, **then** it is labelled "first indication (read via Openness)" and never used as the only proof of identity in a record. |
| FR-006 | F-004 | Import L5X | **Given** an L5X full-project export (or l5xplode directory), **when** imported, **then** tasks, programs, routines (RLL, ST, FBD, SFC), tags and AOIs are listed, **and** elements with `Class="Safety"` are marked safety, **and** `SafetyInfo` attributes are stored as provenance. |
| FR-007 | F-005 | Import from Git | **Given** a Git repository URL reachable on the local network and two refs, **when** imported, **then** both snapshots are created with the commit IDs recorded as provenance, **and** no network host outside the configured repository is contacted. |
| FR-008 | F-006 | Content-addressed snapshots | **Given** the same input files imported twice, **when** the snapshots are created, **then** they have the same snapshot ID; **given** any single byte changed, **then** the snapshot ID differs. |
| FR-009 | F-007 | Capture vendor evidence | **Given** a safety printout PDF and a collective F-signature typed by the user, **when** saved, **then** the PDF hash and the signature are stored with the user and time, **and** if an agent-read signature exists and differs, a blocking finding "signature mismatch" is created. |
| FR-010 | F-007 | Capture vendor compare result | **Given** the Siemens compare result (as a list of changed F-blocks entered manually, imported from CSV, or attached as PDF with a typed list), **when** saved, **then** it is stored and used by FR-040. |

### 6.2 Parsing and model
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-011 | F-010 | SCL/ST parsing | **Given** the ST/SCL files of the reference corpus, **when** parsed, **then** ≥ 95% parse without error (M1), **and** every IR node maps back to file, line and column. |
| FR-012 | F-011 | LAD/FBD folding | **Given** ≥ 30 hand-verified SimaticML networks covering contacts, coils, S/R coils, P/N edges, timers, counters, boxes with EN/ENO and negated pins, **when** folded into IR, **then** each matches its hand-written expected guarded assignments, **and** each IR node keeps the source `UId`. |
| FR-013 | F-012, F-013 | Conservative STL/GRAPH | **Given** an STL or GRAPH block, **when** analysed, **then** all its outputs depend on all its inputs plus hidden state, **and** the coverage report lists it as "widened (STL/GRAPH)". |
| FR-014 | F-014 | Unknown instructions widen | **Given** an instruction not in the catalogue, **when** analysed, **then** all outputs depend on all inputs plus opaque state, **and** a coverage gap is reported with location; it is never treated as no-op or identity. |
| FR-015 | F-014 | Versioned catalogue | **Given** any analysis output, **when** inspected, **then** it names the instruction-catalogue version used; a catalogue change creates a new rule-set version. |
| FR-016 | F-015 | Protected blocks | **Given** a know-how-protected block exported with interface only, **when** analysed, **then** it is treated as opaque (outputs depend on inputs plus state), listed in the coverage report, and shown with a lock icon and text label in the UI. |
| FR-017 | F-016 | Coverage report | **Given** any analysis, **when** completed, **then** the report states per block and per safety function: % of statements modelled precisely, list of widened constructs, opaque blocks, and their effect on results. |
| FR-018 | F-018 | Task model | **Given** a project with cyclic OBs of different priorities and an F-runtime group, **when** analysed, **then** each POU is assigned to its task(s), **and** every variable written in one task and read in another gets a cross-task dependence edge. |
| FR-019 | F-017 | Rockwell RLL/ST | **Given** the L5X files of the reference corpus, **when** parsed, **then** ≥ 90% parse without error (M3), **and** RLL rungs and ST lines map to IR with rung number or line as location. |

### 6.3 Safety model
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-020 | F-020 | Register import | **Given** a CSV/XLSX file in the LogicProof template, **when** imported, **then** valid rows create safety functions, **and** invalid rows are listed with column and reason, **and** nothing is imported partially without the user confirming. |
| FR-021 | F-021 | Safety boundary detection | **Given** a Siemens project, **when** analysed, **then** F-blocks, F-I/O, F-runtime groups and the set of standard tags read by the safety program are listed, **and** on pilot projects this tag set equals the list in the Siemens safety summary (§11.9) or every difference is explained. |
| FR-022 | F-022 | Mapping suggestions | **Given** a register and a project, **when** suggestions are generated, **then** each suggestion shows confidence (high/medium/low) and the rule that produced it, **and** the same inputs always give the same suggestions in the same order, **and** no suggestion is used in analysis until a person confirms it. |
| FR-023 | F-022 | Orphans | **Given** a confirmed mapping, **when** displayed, **then** safety outputs linked to no safety function and safety functions linked to no output are flagged. |
| FR-024 | F-022 | Mapping versioning | **Given** an approved mapping, **when** someone edits it, **then** a new mapping version is created, needs review (J2 step 5), and invalidates approvals that used the old version (FR-054). |
| FR-025 | F-023 | Validation plan | **Given** a validation-plan file with test IDs and linked safety functions, **when** imported, **then** tests are linked, **and** functions without tests and tests without functions are flagged. |

### 6.4 Analysis
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-030 | F-030 | Backward slice | **Given** a mapped safety function, **when** analysed, **then** its slice contains every IR node with a dependence path (intra-scan, next-scan, cross-task, I/O) to its safety outputs, computed to a fixpoint. **On the seeded corpus**, recall on known safety paths ≥ 95% and false-positive rate ≤ 20%, both reported (M4). |
| FR-031 | F-031 | Standard-code feeders | **Given** a standard tag read by the safety program, **when** analysed, **then** all upstream writers in standard code are listed with paths, **and** tags marked externally writable (vendor attribute where present in the export, `UNVERIFIED` per format, or a user-provided list) are flagged as "external write path". |
| FR-032 | F-032 | Noise-free diff | **Given** two exports that differ only in layout, coordinates, UId numbering or wire order, **when** diffed, **then** zero changes are reported. |
| FR-033 | F-032 | Change localisation | **Given** a seeded change (mutation) in a network, statement, tag declaration, initial value or parameter, **when** diffed, **then** the change is reported at the correct element with old and new values. |
| FR-034 | F-033 | Semantic class | **Given** a changed Boolean assignment, **when** classified, **then** it is one of: behaviour unchanged, stricter, looser, mixed; **given** a pure refactoring (e.g. reordered OR terms), **then** the class is "behaviour unchanged"; **given** arithmetic or timer changes, **then** the class is "changed (not classified)". |
| FR-035 | F-034 | Impact verdicts | **Given** a diff and a mapping, **when** impact is computed, **then** each safety function is *affected* (a change seed lies in its slice in the old or new version), *not affected*, or *unknown* (slice includes a widened construct whose inputs changed). **Unknown is never shown as not affected.** On the mutation suite, recall on seeded safety-path changes ≥ 95% (M5). |
| FR-036 | F-034 | Evidence path | **Given** an affected safety function, **when** displayed, **then** at least one shortest path from change to safety output is shown, each hop labelled (same scan / next scan / other task / via instance X) with a clickable source location. |
| FR-037 | F-034 | Unchanged-but-affected | **Given** a change outside the F-blocks that reaches an F-block input, **when** analysed, **then** the unchanged F-block is listed as "unchanged but affected" with the path. |
| FR-038 | F-035 | Revalidation scope | **Given** a validation plan and impact results, **when** the scope is suggested, **then** every test linked to an affected or unknown function is suggested, **and** every other test shows the reason it was not suggested, **and** changed I/O addresses trigger a "wiring test suggested" item, **and** the engineer's final scope with any added/removed tests and justifications is stored. |
| FR-039 | F-036 | Change classification | **Given** a change set, **when** classified, **then** each change has categories (logic, parameter/limit, timing preset, I/O address, configuration, HMI-writable path), **and** the record asks the fixed questions (risk assessment update needed? possible substantial modification? manual update needed?), each with a stored answer and name. |
| FR-040 | F-038 | Vendor-compare reconciliation | **Given** the vendor's list of changed F-blocks and LogicProof's list, **when** they differ in any element, **then** a blocking finding is created per difference, **and** the record cannot be submitted until each is dispositioned with a reason. Any vendor-listed change LogicProof missed is logged as a product defect (P0). |
| FR-041 | F-037 | Safety rule checks | **Given** the v1 rule set, **when** analysed, **then** each rule violation shows rule ID, severity, location and path, **and** accepted deviations need a justification that appears in the record. Each rule has a written specification with positive and negative tests (master prompt §9). |
| FR-042 | F-039 | Determinism | **Given** the same inputs, tool version and rule set, **when** the analysis runs 100 times, on Linux and on Windows, **then** the analysis output hash is identical every time. |

### 6.5 Review and approval
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-050 | F-040 | Review view | **Given** an analysed change, **when** opened, **then** the user sees: change summary by category; safety functions affected / not affected / unknown; unchanged-but-affected blocks; parameter/timing changes; vendor-compare reconciliation; coverage gaps, all on one screen with keyboard navigation. |
| FR-051 | F-040 | Rendered diffs | **Given** a changed LAD/FBD network, **when** opened, **then** old and new networks are rendered side by side with changed elements marked by shape and text label (not colour alone); **given** SCL, **then** a line diff with intra-line highlights is shown. |
| FR-052 | F-041 | Dispositions | **Given** an open record, **when** the author submits, **then** submission is refused while any finding lacks a disposition; "Not relevant" requires a justification of at least one sentence. |
| FR-053 | F-042 | Four-eyes | **Given** the default policy, **when** someone approves, **then** the approver must hold the "Safety approver" role, must not be the author, must not be the reviewer, the reviewer must not be the author (ADR-0021 D-12), must re-authenticate, and must enter a reason; **then** a signed approval statement binds the approver, time, reason and record hash. Policy (e.g. reviewer = approver allowed) is configurable by Admin and the active policy is printed in every record. |
| FR-054 | F-042 | Stale approvals | **Given** an approved record, **when** any input snapshot, mapping version, validation plan version, rule-set version or disposition changes, **then** all approvals are invalidated, status returns to `In review`, and the log states what changed. |
| FR-055 | F-044 | Traceability graph | **Given** a safety function, **when** the graph is opened, **then** sensors, logic elements and actuators are shown with impacted paths highlighted, **and** an equivalent table view is available for keyboard and screen-reader users. |
| FR-056 | F-043 | Comments | **Given** a finding, **when** a user comments or mentions a colleague, **then** the comment is stored in the record history and the colleague is notified in-app (no e-mail unless an on-prem mail server is configured). |

### 6.6 Evidence
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-060 | F-050 | Change impact record | **Given** a record in `Impact approved` or later, **when** generated, **then** HTML, PDF and signed JSON are produced with the structure in Section 8.3 (Siemens §11.10 steps), in the language chosen (EN or DE). |
| FR-061 | F-051 | Release pack | **Given** a release (J5), **when** generated, **then** the pack contains EP-01 to EP-15 (Section 8.2), each element listed in a manifest with SHA-256, **and** signed statements cover every element. |
| FR-062 | F-051 | Release preconditions | **Given** a release candidate, **when** any change since the last release lacks an approved record or recorded tests, **then** generation is refused with the list of missing items. |
| FR-063 | F-056 | Offline verify | **Given** a pack, **when** any byte of any element or the manifest is changed, **then** `logicproof verify` fails and names the element; **given** an untouched pack and the public key, **then** it passes without network access. |
| FR-064 | F-054 | Serial mapping | **Given** a release, **when** serial numbers (list or range) and dates are assigned, **then** each serial shows its current and past releases on the J6 timeline, **and** re-assignment needs a reason and is logged. |
| FR-065 | F-055 | Audit log | **Given** any state change (import, mapping, disposition, approval, release, export, reconciliation, user/role change), **when** it happens, **then** an entry with actor, time, action, object hash and previous-entry hash is appended; **given** any edit or deletion of a past entry, **then** chain verification fails and names the first broken entry. |
| FR-066 | F-055 | Retention | **Given** retention settings, **when** a user tries to delete records younger than the retention period (minimum 5 years; default 10 years), **then** deletion is refused; a log reset or archive move is only possible through a documented admin procedure that is itself logged (analogue of GS-IFA-M25 T43/T44). |
| FR-067 | F-052 | Identification manifest | **Given** a release, **when** generated, **then** the manifest lists safety-relevant programs/blocks with version labels, vendor signatures (human-confirmed) and SHA-256 of exports, in a human-readable format (text/HTML) and a machine-readable format (JSON), for the customer to place on the machine display or as an exportable file. |
| FR-068 | F-053 | SBOM-style list | **Given** a release, **when** generated, **then** a CycloneDX document lists the safety-relevant software components known to LogicProof (programs, libraries, firmware versions if entered) with versions and hashes, **and** clearly states its scope (safety-relevant software in this project only). |
| FR-069 | F-057 | Programming-logic archive | **Given** a release, **when** archived, **then** human-readable programming logic (SCL text, rendered LAD/FBD as PDF/SVG) is stored with hashes and retained for the configured period (default 10 years). |
| FR-070 | F-050, F-051 | Wording lint | **Given** any generated report or UI string, **when** built, **then** an automated check rejects prohibited claims ("certif*", "guarantee*", "compliant", "zertifiz*", "garantier*", "konform") outside quoted regulation text and the disclaimer. |

### 6.7 Field reconciliation
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-071 | F-060 | As-found import | **Given** a serial with an assigned release, **when** the user imports an as-found export and/or a signature reading with source and time, **then** it is stored as an as-found snapshot linked to the serial. |
| FR-072 | F-060 | Comparison | **Given** an as-found snapshot, **when** compared, **then** signature equality is checked, **and** if an export exists, a full diff and impact analysis against the released version are produced. |
| FR-073 | F-061 | Reconciliation record | **Given** a divergence, **when** detected, **then** a reconciliation record marked *unexplained* appears on the serial timeline until a person links it to a change record or explains it. |
| FR-074 | F-062 | Fleet view | **Given** a machine type, **when** opened, **then** each serial shows release, last as-found check date and reconciliation status. |

### 6.8 Platform
| ID | Feature | Requirement | Acceptance criteria |
|---|---|---|---|
| FR-080 | F-072 | CLI | **Given** two snapshots and a mapping, **when** `logicproof diff --impact` runs, **then** it writes JSON and SARIF, **and** exits 0 if no safety function is affected or unknown, 1 if any is, 2 on analysis error. |
| FR-081 | F-071 | Authentication and roles | **Given** an air-gapped site, **when** installed, **then** local accounts work without any external identity provider; **given** an OIDC provider, **then** SSO works; roles: Viewer, Author, Safety reviewer, Safety approver, Release manager, Auditor, Admin. |
| FR-082 | F-074 | Languages | **Given** the UI language set to DE or EN, **when** any screen or report is shown, **then** all labels are in that language and use the glossary terms (Section 15); record language can differ from UI language. |
| FR-083 | F-070 | Offline install | **Given** a clean supported Linux host with no internet, **when** the offline bundle is installed by following the guide, **then** the system runs in < 30 minutes (M8). |
| FR-084 | F-075 | Backup/restore | **Given** a backup, **when** restored to a new host, **then** all snapshots, records and the audit log are present, and audit-chain verification passes. |

---

## 7. Non-functional requirements

| ID | Area | Requirement | How measured |
|---|---|---|---|
| NFR-001 | Performance | A project with 2,000 POUs is fully analysed (parse, graph, slices for all mapped safety functions) in **< 5 minutes** on the reference laptop (*H* definition: 4 physical cores, 16 GB RAM, SSD, no GPU; fixed in Phase 2) | Benchmark in CI on reference hardware; recorded in `docs/STATUS.md` |
| NFR-002 | Performance | Diff + impact for a change touching ≤ 10 blocks, with a cached baseline: **< 30 s** (*H*) | Benchmark |
| NFR-003 | Performance | Peak memory ≤ 8 GB for 2,000 POUs (*H*) | Benchmark |
| NFR-004 | Performance | UI navigation p95 < 300 ms on the reference server (*H*) | E2E timing |
| NFR-010 | Determinism | Same inputs + tool version + rule-set version → byte-identical analysis output (canonical JSON, stable ordering, no wall-clock or host data inside hashed content) | FR-042 test; cross-OS CI job |
| NFR-011 | Reproducibility | Any archived record can be re-run with the archived tool version and gives the same output hash; old tool versions are kept available offline for the retention period | Reproduce test on records ≥ 1 year old (once available) |
| NFR-012 | Determinism | No randomness, no network, no ML in analysis paths | Code review rule; dependency check |
| NFR-020 | Security | XML and archive hardening: DTDs and external entities disabled; limits on file size, element depth, attribute count, entity expansion; zip limits on ratio, entry count and path traversal; inputs hashed before parsing | Fuzz tests (≥ 0.5 h crash-free per parser); malicious-file test set (XXE, billion laughs, zip bomb) |
| NFR-021 | Security | Threat model (STRIDE) for server, agent, CLI and evidence packs in `docs/architecture/THREAT_MODEL.md` before M7 | Document exists and is reviewed at GATE 2 |
| NFR-022 | Security | Parsers run in a separate worker process with no network access and read-only access to the input | Integration test |
| NFR-023 | Security | Export agent is read-only, signed, and documents exactly which APIs it calls | API allowlist test (FR-004); code signing |
| NFR-024 | Security | Passwords stored with a modern adaptive hash; sessions expire; re-authentication for approvals; TLS for all non-loopback traffic; secrets never in logs | Security review (M8: no critical findings) |
| NFR-025 | Security | Signing keys: customer-managed (file or customer PKI; HSM optional later); key rotation keeps old signatures verifiable | Key-rotation test |
| NFR-026 | Security | Signed releases and offline updates; update packages verified before install | Release pipeline check |
| NFR-030 | Privacy | **No telemetry** and **no outbound network connections** by default; any optional connection (e.g. Git server, OIDC) is configured by the customer to hosts they name | Egress-blocked test environment in CI: full journey passes |
| NFR-031 | Privacy | Runs fully air-gapped; data-flow diagram shows customer code never leaves the host | Air-gap install test; diagram in architecture doc |
| NFR-040 | Reliability | Partial results are never shown as complete: any parse or analysis failure marks affected functions "unknown" | Fault-injection tests |
| NFR-041 | Reliability | Crash-safe storage: interrupted import or analysis leaves no half-written record | Kill-during-write tests |
| NFR-042 | Reliability | Backup/restore with RPO ≤ 24 h by default (*H*) | FR-084 |
| NFR-050 | Auditability | Append-only hash-chained audit log; tamper detection; retention ≥ 5 years for intervention and release records (guide: "at least five years", research/01 §B4); default 10 years to match technical-documentation retention (Art. 10(3), research/01 §B1) | FR-065, FR-066 |
| NFR-051 | Auditability | Evidence readable without LogicProof: JSON with published schema, HTML, PDF (PDF/A as candidate, Phase 2) | Open a pack on a machine without LogicProof |
| NFR-052 | Auditability | Trusted time: server time source documented; each log entry has a sequence number and timestamp (analogue of GS-IFA-M25 T45) | Config review |
| NFR-060 | Accessibility | WCAG 2.2 AA for the web UI: keyboard operation, focus visible, contrast, no colour-only meaning (impact states use icon + text), table alternative for graphs | Automated checks + manual audit (M7) |
| NFR-061 | Usability | Dense, calm, keyboard-friendly UI with dark and light themes (master prompt §10) | Design review; usability test with ≥ 3 pilot engineers |
| NFR-070 | i18n | English and German for UI, reports, errors and docs; glossary maintained (Section 15); ISO 8601 dates; locale number formats | String coverage check = 100% in both languages |
| NFR-080 | Tool-qualification readiness | **Assumption pending expert review:** LogicProof is positioned as an IEC 61508-3 **T2**-style offline support tool (supports verification; errors can fail to reveal a defect but cannot introduce one into executable code; research/04 §2.8 S070; concept §3.3). Required: (a) no output flows into executable code or engineering projects; (b) tool safety manual with intended use, known limitations and required independent measures (vendor compare, function test, human review); (c) validation report from the seeded-mutation suite per release; (d) versioned rule sets with written specifications; (e) defect process that notifies customers of analysis defects | Dossier draft at M8; review by an FS expert (Q-E03) |
| NFR-081 | Liability wording | UI and documents use "flags", "suggests", "evidence"; never "certifies", "guarantees", "compliant" (FR-070) | Wording lint in CI |
| NFR-090 | CRA (LogicProof itself) | LogicProof is a product with digital elements (research/01 A-5). From design: SBOM (CycloneDX) per release (CRA Annex I Part II(1), research/01 A-3); documented vulnerability-handling process and coordinated disclosure policy with a `security.txt` (RFC 9116) contact; Art. 14 reporting procedure (early warning 24 h, notification 72 h, final report via ENISA's Single Reporting Platform; research/01 A-2) live before first paid customer; security updates for a stated support period; secure defaults. Classification (default vs "important") open: L-17 | Process docs at M8; SBOM in release pipeline |
| NFR-091 | Supply chain | Dependency licence check (no GPL/LGPL linked into the product, research/05 §5) and vulnerability scan in CI | CI gates |
| NFR-100 | Deployability | Server: single Linux host with container runtime; agent: Windows engineering PC; fresh install < 30 min (FR-083) | M8 test |
| NFR-101 | Maintainability | Parsers keyed on schema namespace and software revision (research/02 "Implications" 4); every rule and instruction model has a spec and tests | Code review checklist |

---

## 8. Evidence-pack specification

Refines master prompt §11. Two artefacts:
- **Change impact record** (per change; J3–J4): the impact analysis for acceptance.
- **Release evidence pack** (per release; J5): everything about one released version, including all change records since the previous release.

### 8.1 Principles
1. **Supports, never satisfies.** Each element *supports* a requirement; the machine and the manufacturer still have their own duties (research/01 "Implications" 1).
2. **Readable without LogicProof.** JSON (published schema, canonical form), HTML and PDF.
3. **Signed and hash-bound.** Every element has a SHA-256 in the manifest. Signed statements follow the in-toto statement layout (subject digests + typed predicate) in a DSSE envelope, signed with a customer-managed key (concept §3.7).
4. **Verified wording only** in the regulatory annex. Clause text we have not read is cited by number only, marked `UNVERIFIED`.

### 8.2 Release evidence pack: elements

| ID | Element | Content | Format |
|---|---|---|---|
| EP-01 | Header and identifiers | Pack ID, schema version, manufacturer, machine type, project, release label, serial numbers/range, language | JSON + cover page |
| EP-02 | Input inventory | SHA-256 of every analysed artefact; export method (user export / agent / Git commit); TIA or Logix version; namespace versions; vendor signatures (human-confirmed from safety printout; API values labelled "first indication"); hash of safety printout file | JSON + table |
| EP-03 | Baseline reference | Previous released pack ID and hash; previous signatures | JSON |
| EP-04 | Safety-function register snapshot | Functions with PLr/SIL, sensors, actuators, mapped code elements; mapping version, who confirmed | JSON + table |
| EP-05 | Change set | Structural diff summary; change categories; vendor-compare reconciliation result | JSON + HTML |
| EP-06 | Impact analysis | Per function: affected / not affected / unknown; evidence paths; standard-code feeders; unchanged-but-affected elements; semantic classes | JSON + HTML |
| EP-07 | Revalidation scope and test references | Suggested tests with reasons; tests not suggested with reasons; final scope and justifications; references to the customer's test results (LogicProof does not run tests) | JSON + table |
| EP-08 | Rule checks and deviations | Violations, severities, accepted deviations with justification | JSON + table |
| EP-09 | Coverage and limitations | Opaque blocks, widened constructs, modelling assumptions (scan, tasks, timers) | JSON + text |
| EP-10 | Dispositions, reviews, approvals | Names, roles, policy in force, timestamps, reasons, signed approval statements | JSON + table |
| EP-11 | Identification manifest + SBOM-style list | Content for the machine's identification display/export; CycloneDX list of safety-relevant software components | JSON, CycloneDX, text |
| EP-12 | Serial assignment | Release ↔ serial numbers, dates, who assigned | JSON + table |
| EP-13 | Reproducibility block | Tool version, rule-set and catalogue versions, configuration hash, analysis output hash | JSON |
| EP-14 | Regulatory cross-reference annex | Mapping table (Section 8.4) with verified wording only, and the decision-support disclaimer | HTML/PDF |
| EP-15 | Signatures and log anchor | Manifest of all element hashes; signed statements; hash of the audit-log entry that records the release | DSSE/JSON |
| EP-16 | Field reconciliation records (if any) | As-found snapshots, comparisons, explanations per serial | JSON + table |
| EP-17 | Programming-logic archive reference (Should) | Hashes and location of the human-readable logic archive | JSON |
| EP-18 | Manual text building blocks (Could) | Draft text: how to read software version/configuration; roles allowed to make changes | Text (EN/DE) |

### 8.3 Change impact record: structure (mapped to the Siemens acceptance-of-changes procedure)

Siemens V21.1 §11.10, steps 2 and 3, are quoted from the lead-verified manual (research/04, research/07). The wording of step 1 is not quoted in research and is paraphrased here (`UNVERIFIED` exact text).

| Record section | Siemens §11.10 step | Content | Who decides |
|---|---|---|---|
| A. Identification | — | Baseline and new version: hashes, confirmed signatures, printouts (EP-02, EP-03) | Engineer confirms signatures |
| B. Changes | Step 1 (paraphrase: determine the changes) | Vendor compare result (**authority**) + LogicProof diff + reconciliation (FR-040) | Engineer |
| C. Impact analysis | Step 2: "determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed." | Affected / not affected / unknown functions; paths; unchanged-but-affected; feeders; parameter/timing changes; dispositions | Engineer, using LogicProof suggestions |
| D. Revalidation scope | Step 3: "carry out a validation and acceptance of the safety-related project data affected by the changes" | Suggested and final test scope; wiring-test item; test-result references | Engineer runs tests outside LogicProof |
| E. Classification | — | Change reason, requester, categories; answers to fixed questions (risk assessment update, substantial modification, manual update) | Engineer / CE-Koordinator |
| F. Coverage and limits | — | EP-09 for this change | — |
| G. Approvals | — | Four-eyes record, policy in force | Reviewer, approver |
| H. Disclaimer | — | "This record supports the acceptance procedure of the PLC vendor. It does not replace the vendor compare, the safety printout or the functional tests, and it is not an acceptance or a certification." | — |

### 8.4 Mapping to GS-IFA-M25 and the MR guide

Sources: GS-IFA-M25 (Stand 07-2026) test items as summarised in research/01 §B3; MR text in research/01 §B1; guide chapter on 1.1.9/1.2.1(a)(f) (MEG-endorsed 5 Nov 2026) in research/01 §B4. The guide's paragraph numbering may still change (research/01 §B4), so we cite guide *topics*, not numbers. GS-IFA-M25 items T16–T22 are operating-manual items; only the content of T20 is confirmed in research, so the others are cited as a range.

**Column "LogicProof role"** says what we contribute. **Column "Still required"** says what the machine or manufacturer must still do. LogicProof never meets a requirement by itself.

| EP | Element | GS-IFA-M25 item | MR text / guide topic | Other anchors | LogicProof role | Still required (machine / manufacturer) |
|---|---|---|---|---|---|---|
| EP-02, EP-11 | Hash-based identification of safety software | **T03** "Software wird über einen Hash eindeutig und dauerhaft gekennzeichnet registriert" | 1.1.9 ¶3 software "identified as such"; guide on ¶3 countermeasures: "hashes, checksums", "signature verification" | Siemens collective F-signature (research/07) | Records engineering-side hashes and human-confirmed vendor signatures per release | Register/identify on the product itself |
| EP-11 | Identification manifest (version + configuration, human-readable) | **T46** version and configuration provided on request (itself or external aid); **T47** human-readable; §2 operating instructions: "wie die eindeutige Software-Version und Konfiguration für sicherheitsrelevante Teile ermittelt werden kann" | 1.1.9 ¶4 "identify the software installed … provide that information at all times in an easily accessible form"; guide: "e.g., on the machine's display or as an exportable file", "should not require special engineering tools", "maintained at correct version" | — | Generates the manifest *content* per release and serial | Machine must display/export it without engineering tools. Whether LogicProof could count as T46 "external aid" is open (Q-E05); assume **no** |
| EP-11 | SBOM-style list of safety-relevant software | §2: "Auflistung aller Softwarekomponenten mit Versionsständen als SBOM" | — | CRA Annex I Part II(1) SBOM; Annex VII 2(b) (research/01 A-3) | Lists safety-relevant software in the project (programs, libraries, entered firmware versions) | Whole-machine SBOM (all components) |
| EP-04 | Safety-function documentation snapshot | §2: "Dokumentation der Sicherheitsfunktionen" | Annex IV Part A (b)(ii) description of protective measures | ISO 13849-1:2023 Clause 5 SRS (research/07) | Snapshot of the customer's list plus confirmed code mapping | Customer owns SRS and risk assessment |
| EP-05 | Change set with intervention categories | "Protokollierung" intervention types: safety-relevant parameterisation/configuration (CRC etc.); update/modification of SRASW (CRC, version number); HMI parameterisation where hazards could result | 1.1.9 ¶5 "evidence of a legitimate or illegitimate intervention in the software or a modification of the software … or its configuration"; guide examples: "changes to safety program sequences or algorithms", firmware update, "process parameters, minimum and maximum values" | Siemens §10.5 compare (research/04 §2.8) | Classifies each engineering-side change into these categories (F-036) | Machine must collect intervention evidence automatically (T35) and protected (T36, T42) |
| EP-06, EP-07 | Impact analysis and revalidation scope | — (GS-IFA-M25 covers corruption protection, not change validation; EN 50742 excludes functional safety of control systems, research/01 A-8) | Recital (26): no re-testing of parts "not affected by the modification"; Annex IV Part A (g) reports of tests and examinations | Siemens §11.10 steps 2–3; Rockwell 1756-RM012 "as determined by the impact analysis" (snippet); IEC 61508-3 7.8 (wording `UNVERIFIED`); ISO 13849-1:2015 measures 1.7/2.9 via IFA MM_1/MM_2; IEC 62061 8.3.8/8.4.10 (TOC only) (research/01 §B5) | Suggests affected functions and test scope with evidence paths | Engineer decides, runs tests, signs vendor acceptance |
| EP-10 | Roles, reviews, approvals | **T20**: manual states "unter welchen Rollen Änderungen durchgeführt werden dürfen" | Guide on ¶5: "all changes and safety-related interventions (authorised or unauthorised) can be traced and recorded" | IEC 62061:2021 independence of SW verification (research/01 A-6, TOC level) | Records who changed, reviewed and approved, under which role policy; feeds manual text (EP-18) | Organisation defines roles; manual states them |
| EP-12, EP-15 | Release ↔ serial record; signed, hash-chained log | Principles of **T39** (≥ 5 years), **T42** (protection against manipulation), **T43/T44** (reset only via documented process, reset logged), **T45** (type + timestamp/sequence) — these items test the *machine's* log; we apply the same principles to our engineering-side record | 1.2.1(f) tracing log of "versions of safety software uploaded after … placed on the market"; guide: "at least five years", "reliable storage location" | Art. 10(3): technical documentation ≥ 10 years | Engineering-side ledger of which release went to which serial, with tamper evidence | Machine-side log (T31–T45), activated at commissioning (T40) |
| EP-16 | Field reconciliation | **T37** storage location documented; **T45** entry type + correlating means (when a machine log extract is imported) | Guide on 1.2.1(f): "It is irrelevant who made the change", log must reflect "the actual status of the safety-related software" | — | Compares as-found with released baseline; flags unexplained divergence | Machine log is the primary evidence |
| EP-17 | Programming-logic archive | — | Art. 10(3) and Annex IV Part A (m): source code or programming logic on reasoned request (research/01 §B1) | — | Keeps human-readable logic per release for the retention period | Manufacturer provides it to the authority |
| EP-18 | Manual text building blocks | §2 operating instructions: "Dokumentation zum Auslesen und Interpretieren der Logdaten"; T16–T22 range (manual content; only T20 confirmed) | — | — | Drafts text from release data and role policy | CE-Koordinator edits and owns the manual |
| EP-13 | Reproducibility | — | — | Master prompt §9 determinism | Re-run gives the same output hash | — |
| EP-09 | Coverage and limitations | — | — | T2-style tool manual (NFR-080, assumption) | States what the analysis could not see | Engineer considers gaps in the decision |

**Not mapped on purpose:** EN 50742 clauses (final text not read; not OJ-cited; research/01 §B2) and prEN 50742 Weg A/B statements (a manufacturer decision; research/01 §B3).

---

## 9. Analysis scope and known limitations (v1)

### 9.1 In scope
| Area | v1 scope |
|---|---|
| Siemens CPUs | S7-1500/S7-1200 with F-functionality as exported by TIA V19–V21 (exact CPU list fixed in Phase 2) |
| Siemens formats | SimaticML (namespaces observed: Interface v4/v5, FlgNet v4/v5, StructuredText v4; research/02 §1.1); SIMATIC SD |
| Siemens languages | SCL, LAD, FBD, F_LAD, F_FBD: modelled. STL, GRAPH: conservative (widened) |
| Siemens objects | OBs/tasks with priorities, FBs/FCs/DBs/instance DBs, UDTs, tag tables, F-runtime groups, F-DBs, F-UDTs |
| Rockwell (last in v1) | L5X: RLL and ST modelled; FBD, SFC conservative; tasks/programs; `Class="Safety"` elements; `SafetyInfo` and signature attributes stored as provenance |
| Analysis | Cross-scan and cross-task dependence slicing; structural diff; Boolean semantic classification; impact with paths; scope suggestion |

### 9.2 Known limitations (shown in the product and in every record)
| # | Limitation | Effect | Handling |
|---|---|---|---|
| L1 | **Know-how-protected / source-protected blocks are opaque** (only the interface exports; SIMATIC SD excludes them; research/02 §1.6) | Their internals cannot be analysed | Outputs depend on all inputs plus hidden state; listed; functions behind them may become *unknown* |
| L2 | **Scan model assumption**: inputs read at scan start, outputs written at scan end; peripheral/immediate I/O access (`:P`, Rockwell immediate instructions) breaks this (research/03 §1) | Possible extra dependences | Immediate access is treated as both read and write at any point (widening) |
| L3 | **Task model assumption**: preemption is assumed possible between any tasks unless the vendor model proves otherwise; vendor task semantics `UNVERIFIED` (research/03 §1, open question 1) | Over-approximation via cross-task edges | Documented; no timing claims |
| L4 | **No timing analysis**: no cycle time, process safety time, WCET or timer arithmetic | Timer effects are dependence-only | Preset changes flagged as "timing change" |
| L5 | **Indirect addressing** (pointers, ANY/VARIANT, `DB[x].DW[y]`, variable array index, Rockwell indirect and alias chains) | Exact target unknown | Region-level "may write" (widening) |
| L6 | **Unsupported or unknown instructions** | Semantics unknown | Widening + coverage gap (FR-014) |
| L7 | **F-signatures are not in export files** (research/02 §1.4); API values are "a first indication" only | Identity relies on human confirmation | Human enters/confirms signature from the safety printout |
| L8 | **Hardware configuration and F-I/O parameters** are only seen if present in exports (SIMATIC SD for HW config in V21.1 is `UNVERIFIED`, research/02 §1.1) | F-I/O parameter changes may be invisible to us | Vendor compare stays the authority; reconciliation (FR-040); user can enter changes |
| L9 | **HMI and OPC UA projects are not parsed** | External write paths only known from tag attributes (if exported; `UNVERIFIED`) or a user list | Flag "external write path" where known; state the gap |
| L10 | **Multi-CPU and safety communication** (PROFIsafe, F-CPU to F-CPU) | No cross-CPU slicing | Communication tags treated as I/O boundaries |
| L11 | **Drive-integrated safety functions** (parameters in drives) | Out of scope | Stated in coverage |
| L12 | **Retentive data and restart** | Behaviour on cold/warm start not proven | Changes to initial values or retain flags flagged "restart-only impact" |
| L13 | **Semantic diff only for Boolean logic** | Arithmetic/timer changes not classified | Reported as "changed (not classified)" |
| L14 | **Rockwell facts partly unverified** (manuals blocked; routine-level signature semantics `UNVERIFIED`; encoded content changes on each export; research/02 §2) | Lower confidence for Rockwell | Manual verification of Rockwell docs before M3 (research/00 recommendation 4) |
| L15 | **Correctness depends on the safety-function mapping**, which the customer confirms | Wrong mapping → wrong verdicts | Mapping review (J2) and orphan detection (FR-023) |
| L16 | **Not a substitute** for the vendor compare, safety printout, functional test or wiring test | — | Disclaimer in every record (Section 8.3 H) |

**Core rule:** anything LogicProof cannot model **widens** the slice and is reported. It is never dropped (research/03 "Soundness rule").

---

## 10. Success metrics

### 10.1 Product quality (tracked in `docs/STATUS.md`)
| Metric | Definition | Target | When |
|---|---|---|---|
| Slice recall | Share of known safety paths found, seeded corpus | ≥ 95% | M4, every release |
| Slice false-positive rate | Share of slice elements not on a true safety path, seeded corpus | ≤ 20% (documented) | M4 |
| Impact recall | Share of seeded safety-path mutations flagged | ≥ 95% | M5, every release |
| Known misses in pilots | Affected functions found by the customer but not by LogicProof | **0** | Each pilot |
| Vendor-compare agreement | Vendor-listed changed F-blocks also found by LogicProof | 100% (any miss = P0 defect) | Each analysis |
| Precise modelling share | Share of networks/statements modelled without widening, pilot projects | ≥ 90% (*H*) | v0.5, v1 |
| Parse coverage | ST/SCL ≥ 95%; ≥ 30 hand-verified LAD/FBD networks; L5X ≥ 90% | As stated | M1, M2, M3 |
| Determinism | Identical output hash over 100 runs and two OSs | 100% | Every CI run |
| Analysis time | 2,000 POUs | < 5 min | Every release |
| Fuzzing | Crash-free fuzzing per parser | ≥ 0.5 h, then growing | Every release |

### 10.2 Product usage and customer outcome
| Metric | Definition | Target | Source |
|---|---|---|---|
| Time to first analysis | From export available to first impact view | < 30 min (*H*) | Pilot logs |
| Finding usefulness | Share of "affected" findings dispositioned *Agree* | ≥ 80% (*H*; matches ≤ 20% FP) | Dispositions |
| Impact-analysis + documentation time per change | Before vs after, same customer | ≥ 50% reduction (*H*; "10×" is the aspiration, not a target until a baseline exists) | Concierge and pilot measurement |
| Revalidation tests per change | Tests in final scope vs full validation plan | Tracked; target after baseline | Records |
| Evidence-pack preparation time | From last approval to pack generated | < 15 min (*H*) | Logs |
| Side effects found | Findings the customer says they would have missed | Count + qualitative stories | Pilot reviews |
| Active reviewers | Users with ≥ 1 disposition per month per customer | ≥ 2 (*H*) | Logs (on-prem; reported by customer, no telemetry) |

### 10.3 Business
| Metric | Target | Source |
|---|---|---|
| Customer interviews | ≥ 20 (master prompt §13) | Validation workstream |
| Paid pilots or LOIs at ≥ €1k/month | ≥ 3 (master prompt §13) | Sales |
| Pilots confirming measurable value | ≥ 2 (master prompt §16) | Pilot reports |
| Pilot → paid conversion | ≥ 50% (*H*) | Sales |
| Sales cycle (first meeting → signed pilot) | Measured; *H*: ≤ 3 months | CRM |
| Year-1 logo retention | ≥ 90% (*H*) | Sales |

Note: there is **no telemetry**. Usage metrics come from customer-run reports they choose to share.

---

## 11. Pricing and packaging hypotheses

**All prices here are hypotheses to test in interviews and pilots.** We do not know willingness to pay (research/00 risk 1).

### 11.1 Price anchors from research
| Anchor | Price | What it tells us | Source |
|---|---|---|---|
| CODESYS Professional Developer Edition (incl. Static Analysis, Git) | €550 per user per year | Developer tooling is cheap per seat | research/04 §2.7 |
| CodeShuttle (Git for TIA, F-block-aware) | from €45 per user per month, tiers from 10 users | Siemens VC tooling per seat | research/04 §2.3 |
| TIA MCP PRO | €295 per computer per year | Low-cost Openness tooling exists | research/04 §2.11 |
| ce-copilot (CE/risk software) | €99–119 per month (starter) | CE tools are cheap SaaS | research/04 §2.5 |
| Schneider ECE Verification & documentation | £11,695.24 per year for 50 programs | **Verification** tooling priced per program, in five figures | research/04 §2.6 |
| IndustrialFlow DevOps PoC | €4,900 | Fixed-price PoC is accepted in this market | research/04 §2.4 |
| Industry association claim | "more than €1 million per platform architecture" for MR/CRA cyber compliance (estimate, not audited) | Compliance budgets exist at platform level | research/01 §B6 |
| Master prompt §3.5 | Pilot €3–6k / 8 weeks; team €1–2k/month; enterprise €30–60k/year | Founder's starting hypotheses | — |

### 11.2 Reasoning
1. **Do not price per seat.** Few safety engineers per customer; per-seat anchors (€45/month, €550/year) would pull us into the "developer tool" band.
2. **Price per safety project** (one safety program lineage, usually one machine type), with unlimited reviewers and viewers. Value scales with the number of machine types and changes, not with heads. The Schneider per-program anchor shows that per-program verification pricing exists.
3. **Value equation (to fill from interviews):**
   `annual value ≈ changes per year × (hours saved in impact analysis + hours of re-test avoided + documentation hours saved) × loaded hourly rate`, plus reduced risk of a missed side effect (not quantified).
   *Illustration only:* at €18,000 per year and an **assumed** loaded rate of €100/hour, break-even is 180 engineer-hours per year. Whether customers save that is unknown (research/00 unknown 1).
4. **Anchor the pilot at €4,900**, next to the IndustrialFlow PoC price, inside the brief's €3–6k range.

### 11.3 Packages (hypotheses)
| Package | Price hypothesis | Includes | For |
|---|---|---|---|
| **Concierge pilot (v0)** | €4,900 fixed, 8 weeks; 100% credited to year 1 if converted | 1 machine type, up to 3 changes analysed by us, impact records, scope suggestions, release-record draft | First customers |
| **Pilot licence (v0.5)** | €1,000–1,500 per month, 3–6 months | CLI + HTML reports on customer hardware; up to 2 safety projects; weekly support | Design partners |
| **Team (v1)** | €12,000–24,000 per year (≈ €1–2k/month) | Up to 5 safety projects, 1 site, Siemens, web review/approval, evidence packs, unlimited reviewers | Mid-size machine builders |
| **Enterprise (v1)** | €36,000–60,000 per year | Unlimited safety projects per business unit, Siemens + Rockwell, SAML, field reconciliation, tool-qualification support documents, priority support | Larger builders, multi-site |
| Add-on (later) | Per machine per year (*H*, price unknown) | Fleet reconciliation at scale | Service organisations |

### 11.4 How we test it
- Interview price ladder at **€1k / €2k / €4k per month** (master prompt §13), asked per safety project and per site.
- Ask who signs and from which budget (head of controls vs R&D/compliance).
- Track pilot conversion at the stated Team price; adjust after 3 conversions or 3 refusals.

---

## 12. Release plan and milestones

Timing is **indicative** and depends on team size, which is not decided (open question Q-F04).

### 12.1 Releases
| Release | Goal | Scope (features) | Milestones | Exit criteria | Indicative timing |
|---|---|---|---|---|---|
| **v0 Concierge** | Learn and earn: deliver impact analyses by hand with scripts | Prototype SimaticML/SD reader, cross-reference, diff scripts; record template (Section 8.3) | M0 (new) | ≥ 2 concierge pilots done; time data captured; ≥ 1 customer willing to continue paid | Weeks 1–10 after GATE 1 |
| **v0.5 Pilot build** | Customer runs the analysis on their own hardware | F-001, F-002, F-006, F-007, F-010–F-016, F-018, F-020–F-023, F-030–F-032, F-034, F-035, F-038, F-039, F-041 (in report), F-050 (HTML+JSON), F-056, F-072, F-074 (reports) | M1, M2, M4, M5, M6-lite | Recall targets met on seeded suite; 0 known misses in ≥ 2 pilots; ≥ 3 paid pilots/LOIs | ≈ months 3–6 |
| **v1 GA** | Commercially usable on-prem product | All v1 Musts; Shoulds as capacity allows | M6, M7, M3, M8 | Master prompt §16 definition of done | ≈ months 7–12 |

### 12.2 Milestone mapping and proposed re-ordering
The research supports **Siemens before Rockwell** (research/00 recommendation 1; research/02 "Implications" 1). We therefore move M3 (Rockwell) after the web app, and add M0.

| Order | Milestone | Original goal (master prompt §8) | Changes proposed | Release |
|---|---|---|---|---|
| 0 | **M0 – Concierge tooling (new)** | — | Throw-away scripts and record template; not production code | v0 |
| 1 | **M1 – IR + ST/SCL parser** | Parse ST/SCL into IR with locations | IR must already carry task model, provenance and safety flags | v0.5 |
| 2 | **M2 – Siemens SimaticML LAD/FBD** | Networks into IR dataflow | **Add**: SIMATIC SD reader; F_LAD/F_FBD; Siemens F-system instruction catalogue; namespace-keyed parsing | v0.5 |
| 3 | **M4 – Safety-relevance slicing** | Slices from safety I/O | **Add**: standard-code feeder trace; acceptance check that the feeder tag set equals the Siemens §11.9 list on pilot projects | v0.5 |
| 4 | **M5 – Semantic diff + impact** | Affected functions with paths | **Add**: vendor-compare reconciliation; revalidation scope; unknown verdict | v0.5 |
| 5 | **M6 – Evidence pack** | Signed manifest, audit log, exports, serials | Split: M6-lite (record + verify) in v0.5; full pack in v1. **Add**: GS-IFA-M25 mapping review by an FS advisor | v0.5 / v1 |
| 6 | **M7 – Web app** | Review & approval, SSO/RBAC | **Add**: stale-approval tests; field reconciliation (Should) | v1 |
| 7 | **M3 – Rockwell L5X** | Ladder + ST into IR; safety task marking | **Moved later**. Precondition: manual check of Rockwell manuals (research/00 recommendation 4) | v1 |
| 8 | **M8 – Pilot-ready release** | Installer, docs, hardening | **Add**: CRA process (SBOM, disclosure policy, Art. 14 procedure); tool safety manual draft (NFR-080) | v1 |

Gate per milestone stays as in the master prompt.

---

## 13. Risks and mitigations

| ID | Risk | Likelihood | Impact | Mitigation | Early warning |
|---|---|---|---|---|---|
| R-01 | Low willingness to pay / unclear buyer (research/00 risk 1) | High | High | Concierge pilots before heavy build; per-project pricing; ROI measurement | < 3 paid pilots after 20 interviews |
| R-02 | Siemens ships native impact analysis (research/04 §4) | Medium | High | Concept §5.5: complementary positioning, standard-code depth, multi-vendor, field reconciliation; quarterly watch | TIA release notes mention impact analysis or SVA ↔ code links |
| R-03 | A missed impact contributes to harm; liability (research/00 risk 3) | Low–medium | Very high | Over-approximation; unknown ≠ not affected; vendor reconciliation; disclaimers; published limitations; insurance; legal review L-18 | Any known miss in a pilot = stop-the-line |
| R-04 | Assessors or customers reject the T2/TD1 argument | Medium | High | FS advisor early; tool safety manual; validation reports; position as supporting analysis | Assessor feedback in pilots |
| R-05 | Openness use restricted (licence, "productive operation", acceptance data) (L-02, L-03) | Medium | High | User-made exports as default; agent optional, read-only, engineering PCs only; legal review | Lawyer opinion; Siemens statement |
| R-06 | F code blocks cannot be exported without Openness; or SD lacks F code | Medium | Medium | SimaticML via agent where allowed; manual export instructions; check in M2 | M2 spike result |
| R-07 | Patent conflict (EP2495625 et al.) (research/06) | Low–medium | High | Professional FTO before pilot sales; avoid signature-based authentication; design notes | Attorney opinion |
| R-08 | LAD/FBD semantics and dialects take too long (research/00 risk 6) | High | Medium | Siemens-first; SIMATIC SD text path; conservative widening; real exports from pilots | M2 slips > 50% |
| R-09 | Many safety-relevant blocks are know-how protected → low coverage | Medium | Medium | Coverage report; ask customers for passwords on their own blocks; measure share in concierge | Precise modelling share < 70% |
| R-10 | Mapping effort too high | Medium | Medium | Deterministic suggestions; templates; mapping done once; concierge measures effort | Mapping > 1 day per machine type (*H*) |
| R-11 | Customers lack validation plans linked to functions → scope feature weak | Medium | Medium | Offer a validation-plan template; scope by function even without tests | Concierge finding |
| R-12 | Too many false alarms → users ignore the tool | Medium | High | Semantic classification; noise-free diff; FP target ≤ 20%; feedback loop | Usefulness < 80% |
| R-13 | Copia or IndustrialFlow add "safety impact" | Medium | Medium | Partner first; depth; real-project validation | Release notes, partner talks |
| R-14 | Founder lacks FS credibility (research/00 risk 8) | High | High | FS advisor/consultancy partner; co-authored content | Prospects ask "who validated this?" |
| R-15 | No access to real exports (IP fear) | Medium | High | On-prem concierge; NDA; customer hardware | < 2 projects by end of v0 |
| R-16 | MR postponement weakens urgency (research/01 §B6) | Low–medium | Medium | Lead with standards-based need (research/00 insight 7) | OJ publication |
| R-17 | CRA obligations for LogicProof itself underestimated | Medium | Medium | NFR-090 from Phase 3; classification review L-17 | Legal review |
| R-18 | Rockwell facts wrong (docs blocked) | Medium | Low–medium | Manual check before M3 | Discrepancies in pilot files |

---

## 14. Open questions

### 14.1 For customer interviews (feed `docs/validation/INTERVIEW_GUIDE.md`)
| ID | Question |
|---|---|
| Q-C01 | Walk me through the last change to a safety program after acceptance. Who, where, how long for impact analysis, re-test and documentation? |
| Q-C02 | How do you decide which validation tests to repeat? Written rule or judgement? |
| Q-C03 | Is the safety function ↔ code ↔ test mapping written down anywhere? In which tool? |
| Q-C04 | How do you check side effects on unchanged parts ("Rückwirkungsfreiheit") today? Ever missed one? |
| Q-C05 | How much safety-relevant logic sits in standard code (interlocks, mode selection, muting, HMI parameters)? |
| Q-C06 | Share of know-how-protected blocks in your safety programs? Whose? |
| Q-C07 | Do you record the collective signature per machine serial? Can you tell which version runs on machine X today? |
| Q-C08 | How often do field changes happen, and do they come back to the archive? |
| Q-C09 | What is your plan for MR 1.1.9 ¶4/¶5 and 1.2.1(f) on 20 Jan 2027? Has DGUV Test or another body asked for GS-IFA-M25-style evidence? |
| Q-C10 | Platform mix (Siemens F, GuardLogix, others) and TIA versions in use? |
| Q-C11 | Which version-control or backup tools are in place (octoplant, Copia, Git, CodeShuttle)? Must we integrate? |
| Q-C12 | Who would buy this, from which budget? Reaction to €1k / €2k / €4k per month per safety project? |
| Q-C13 | Must everything stay on-prem or air-gapped? Would you share exports under NDA on your own hardware? |
| Q-C14 | Would you rely on our record in your technical file? What would make your assessor trust it? |
| Q-C15 | Would a read-only export agent on an engineering PC be allowed by your IT? |

### 14.2 For the founder (decisions)
| ID | Question |
|---|---|
| Q-F01 | Approve the reframe (concept §1.3) and the wording "impact analysis for acceptance" (not "acceptance tool")? |
| Q-F02 | Approve the milestone re-order (Siemens through web app before Rockwell) and Rockwell possibly slipping to v1.1? |
| Q-F03 | Approve pricing hypotheses for testing (€4,900 concierge; per-safety-project Team €12–24k/year)? |
| Q-F04 | Team plan: who builds v0.5 (founder + agents, first hire, contractor)? This sets the timing. |
| Q-F05 | Budget and timing for: patent FTO, licence review, FS advisor, purchase of ISO 13849-1:2023 / IEC 61508-3 / EN 50742. |
| Q-F06 | Can you recruit a functional-safety advisor before the first concierge pilot? |

### 14.3 For legal and functional-safety experts
| ID | Question | Link |
|---|---|---|
| Q-E01 | Does Siemens' Openness restriction cover a human-reviewed impact analysis reconciled with the vendor compare? | L-02, L-03 |
| Q-E02 | Liability position and contract wording for use of our records in a technical file | L-18 |
| Q-E03 | Is the T2 / TD1-style qualification argument (NFR-080) acceptable to assessors? What dossier is expected? | L-03 |
| Q-E04 | FTO on EP2495625, US8910131, EP2942683/US9703277, EP3647943/US12073316, US9032376 | L-16 |
| Q-E05 | Could an engineering-side manifest ever count as a GS-IFA-M25 T46 "external aid"? | — |
| Q-E06 | CRA classification of LogicProof | L-17 |

---

## 15. Glossary (EN / DE)

German terms are taken from the research sources where marked; others are working translations to be checked by a native-speaking safety engineer.

| English | German | Note |
|---|---|---|
| Acceptance (of the safety program) | Abnahme | Siemens manual (research/07) |
| Acceptance of changes | Abnahme von Änderungen | Siemens manual (research/07) |
| Impact analysis | Auswirkungsanalyse | Working translation; check against Siemens DE manual wording |
| Impact analysis for acceptance | Auswirkungsanalyse zur Abnahmevorbereitung | Product wording (concept §0) |
| Freedom from side effects (on unchanged parts) | Rückwirkungsfreiheit | Siemens manual (research/07) |
| Safety printout | Sicherheitsausdruck | Siemens manual (research/07) |
| Collective F-signature | F-Gesamtsignatur | research/04 §2.3, research/07 |
| F-change history | F-Änderungshistorie | Siemens manual (research/07) |
| Tracing log | Rückverfolgungsprotokoll | MR DE text 1.2.1(f) (research/01 §B1) |
| Intervention | Eingreifen / Eingriff | MR DE text 1.1.9 ¶5 (research/01 §B1) |
| Substantial modification | wesentliche Veränderung | Working translation; verify against MR DE text |
| Safety function | Sicherheitsfunktion | — |
| Validation plan | Validierungsplan | — |
| Evidence path | Nachweispfad | Working translation |
| Flags / suggests | markiert / schlägt vor | Wording rule |

---

## Appendix A — Traceability: research insight → feature

| Research insight | Source | Features / requirements |
|---|---|---|
| Impact analysis is required for every safety change but no method exists | research/00 insight 1; research/01 §B5 | F-030, F-034, F-035; FR-030–FR-038 |
| No commercial product does safety-function-level impact; INTERLOCK prototype exists | research/00 insight 2; research/04 addendum | F-031, F-033, F-038 (depth as moat); §9 limitations honesty |
| MR dates hold (20 Jan 2027); CRA dates | research/00 insight 3; research/01 A-1, A-2 | F-052, F-054, F-055; NFR-090 |
| Legal duty sits on the machine, not on the tool | research/00 insight 4; research/01 "Implications" 1 | NG-6; F-052 (content only); F-060/F-061 reconciliation; §8.4 "Still required" column |
| GS-IFA-M25 and MEG guide give a de-facto checklist | research/00 insight 5; research/01 §B3, §B4 | F-051, F-053, F-036 (intervention categories); §8.4 mapping |
| EN 50742 not OJ-cited; excludes functional safety | research/00 insight 6; research/01 §B2, A-8 | §8.4 "not mapped on purpose"; FR-070 wording lint |
| Standards already require impact analysis; MR is urgency, not the only reason | research/00 insight 7 | Value message (concept §1.3); F-035 |
| Siemens is the main threat and a data source | research/00 insight 8; research/04 §4 | F-007, F-021 (§11.9 list), F-024, F-038; concept §5.5 |
| Evidence pack alone is not differentiated (IndustrialFlow) | research/00 insight 9; research/04 §2.4 | Evidence as by-product; F-050 structured on impact, not just hashes; F-073 partner recipes |
| Openness not for acceptance / productive operation; S070 offline-tool rule | research/00 insight 10; research/02 §1.4; research/04 §2.8 | F-003 read-only + conditional; FR-005; NG-1, NG-3; NFR-080 |
| F-signature not in exports; API value "first indication" | research/02 §1.4 | F-007; FR-005, FR-009; L7 |
| SIMATIC SD text format eases parsing | research/02 §1.3 | F-002; FR-003 |
| Parsers must key on namespace versions | research/02 §1.1 | FR-002; NFR-101 |
| Know-how-protected blocks export interface only | research/02 §1.6 | F-015; FR-016; L1 |
| Rockwell L5X marks safety explicitly; Rockwell docs unverified | research/00 insight 11; research/02 §2 | F-004, F-017; FR-006, FR-019; L14; M3 precondition |
| Reuse permissive Rust ST tooling; build SimaticML ourselves; no public safety corpus | research/00 insight 12; research/05 §5 | F-010, F-011; NFR-091; concierge for real exports (R-15) |
| Conservative static approach; cross-scan/cross-task edges; widening; shortest path | research/00 insight 13; research/03 "Recommended approach" | F-030, F-018, F-012–F-014; FR-013, FR-014, FR-018, FR-036; §9 |
| Two-level diff; BDD/SAT classification | research/03 §D | F-032, F-033; FR-032–FR-034 |
| Patent risk (EP2495625; ML-based safety decision EP3647943) | research/00 insight 14; research/06 §4 | NG-8, NG-12; Q-E04; F-076 Won't |
| LogicProof is itself a CRA product | research/00 insight 15; research/01 A-5 | NFR-090, NFR-091 |
| Users want a partial-acceptance assistant; anchor on vendor signatures | research/07 "Implications" 1–2 | F-034, F-035, F-007, F-054 |
| Primary users, buyer hypothesis, CE-Koordinator as influencer | research/07 "Implications" 3 | §3 personas; F-052, F-058 for P4 |
| Field changes diverge; must work offline on site | research/07 "Implications" 4; P4, P5 | F-060–F-062; NFR-031 |
| Do not compete with version control; integrate | research/07 "Implications" 5; research/04 §6 | NG-5; F-005, F-072, F-073, F-079 |
| Retention "at least five years"; tamper evidence; reset logged | research/01 "Implications" 4 | F-055; FR-065, FR-066; NFR-050 |
| Source code / programming logic on request; 10-year documentation | research/01 "Implications" 5 | F-057; FR-069; NFR-050 |
| On-prem, air-gap and local AI are table stakes; Siemens Copilot is cloud-only | research/04 §6.6 | NFR-030, NFR-031; F-070 |
| Mixed CPU and vendor price anchors | research/04 §2.3–2.7 | §11 pricing |

---

*End of PRD. Decision requested at GATE 1: approve product shape (concept §1.3), v1 Must list (§5), release plan (§12) and pricing hypotheses for testing (§11).*
