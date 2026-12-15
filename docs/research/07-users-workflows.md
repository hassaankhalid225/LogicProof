# 07 — Users and workflows (Phase 0, Part B)

Access date for all sources: 2026-12-15. Labels used: **[primary]** = standard, regulation or vendor manual; **[signal]** = forum post, vendor marketing, vendor-sponsored survey or job ad. Signals are not proof. `UNVERIFIED` = not confirmed from a page I opened.

Tool notes:
- Rockwell documentation pages (rockwellautomation.com, literature.rockwellautomation.com), PLCtalk, TÜV SÜD and several job boards returned HTTP 403. For those, I give the text shown in search-engine snippets and label it "snippet".
- The current Siemens SIMATIC Safety manual (V19, 11/2023) link returned 404, so I used the 09/2016 edition.
- The web-search budget ran out before I could search Reddit and LinkedIn directly, or do more German-language pain-point searches. A follow-up session is recommended for that.

---

> **Lead verification (2026-12-15):** The Siemens workflow statements below rest on the 09/2016 manual. The current **V21.1 manual (11/2026)** was checked for the core step. §11.10 "Acceptance of Changes": "2. From these changes, determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed. 3. Then you carry out a validation and acceptance of the safety-related project data affected by the changes." The current wording therefore still puts the impact analysis on the user. Source: see `04-competition.md` [S28].

## Summary

- **Today's workflow** has two layers, and each produces its own evidence:
  1. A **standards-driven V-model**: risk assessment, then safety requirements specification (SRS), then design and SRASW, then verification (PL calculation), then a validation plan and record (ISO 13849-1:2023 Clauses 4–10). A functional safety plan covers specification through validation *and modification* (G.5).
  2. A **vendor-tool layer** that freezes the accepted state as a signature. Siemens uses the collective F-signature plus the safety printout ("Sicherheitsausdruck"); Rockwell uses the safety signature and Safety Signature report.
- **After a change**, both vendors require an impact analysis and scoped re-test:
  - Siemens: "Abnahme von Änderungen": compare offline against the accepted program, check the changed F-blocks and F-I/O parameters, run a functional test of what changed, and *also* check "Rückwirkungsfreiheit" on unchanged parts.
  - Rockwell: "revalidate all affected elements ... as determined by the impact analysis"; "Perform functional tests of all impacted software. Document all modifications ... Document all test results" (snippet).
- **The tools show *which blocks or routines* changed. They do not show *which safety functions* are affected.** That mapping, and the side-effect check, are manual. Siemens explicitly says its F-change history must **not** be used to detect changes for acceptance.
- **Pain signals:**
  - Copia surveys (US, vendor-sponsored): "50% of downtime attributed to industrial code" and "78% say ad hoc fixes are commonplace" (2024, n=200); top-valued AI feature "AI-driven version control with change detection & anomaly alerts" (49%) (2025, n=200).
  - Practitioner blogs and forums describe field-edited laptop copies outrunning the server copy, and OEM programs "frozen" at shipment being silently modified.
  - The industry association position claims MR and CRA cyber compliance costs "more than €1 million per platform architecture".
- **Personas** seen in job ads:
  - "CE-Koordinator / Spezialist Maschinensicherheit", including "Schnittstellen zu Software, Steuerungstechnik und Cybersecurity";
  - Functional-safety and validation engineers (ISO 13849 / IEC 62061 / IEC 61508, ZMSE);
  - Heads of electrical design and automation ("Leiter Elektrokonstruktion und Automatisierung");
  - Commissioning technicians.
- **Budget owner:** weak signals only. One version-control case study at an automotive machine builder names a "Director of Control Systems & Automation". Interviews are needed.

---

## Current workflow (machine builder, safety-related PLC software)

### Step by step, and where evidence is produced

| # | Step | Basis (where checked) | Evidence produced today | Who |
|---|---|---|---|---|
| 1 | Risk assessment; identify safety functions; determine PLr / SIL | ISO 12100; ISO 13849-1:2023 Clauses 4–5, Annex A [S1][S2]; MR Annex IV A(b) [S13] | Risk assessment (often Safexpert or WEKA tools; signal [S20]); list of safety functions | CE-Koordinator / safety engineer |
| 2 | Safety requirements specification (SRS) | ISO 13849-1:2023 5.2, 5.4 "Review of the SRS", Annex M [S2] | SRS document | Safety engineer |
| 3 | Functional safety plan / management (specification → validation → **modification**) | ISO 13849-1:2023 G.5 [S1]; IEC 62061 4.x (already verified TOC) | Safety plan (often a document template) | Safety engineer / head of controls |
| 4 | Design of SRP/CS; SRASW development (V-model; simplified V-model for LVL with validated function blocks); Annex N measures | ISO 13849-1:2023 Clause 7, 7.4, Annex N [S1][S2] | Software specification, code reviews, test specs; IFA matrix method where used [S3] | PLC programmer |
| 5 | Verification of PL (e.g. SISTEMA) | ISO 13849-1:2023 Clause 8 [S2] | SISTEMA file / PL report | Safety engineer |
| 6 | Validation plan, validation by analysis and testing, validation of safety-related software, validation record | ISO 13849-1:2023 10.1.2, 10.3, 10.4, 10.6.3, 10.8 [S2] | Validation plan + record; "at least a functional test of the safety functions is required in addition to the analysis" [S1]; Siemens Safety Evaluation tool / acceptance test (signal [S6]) | Safety engineer, commissioning |
| 7 | **Acceptance ("Abnahme") of the safety program** at FAT/SAT | Siemens manual ch. 11 [S4]; Rockwell 1756-RM012 [S7] | Siemens: safety printout with collective F-signature (Gesamtsignatur), archived accepted project. Rockwell: safety signature (ID + timestamp) and Safety Signature report (.htm) "for audit" (snippet [S8]) | Commissioning / safety engineer |
| 8 | Technical file | MR Annex IV Part A (b), (g), (m) [S13] | Risk assessment, test and validation reports; source code / programming logic on request; from 20 Jan 2027 also software-identification and intervention-evidence features plus manual content on reading logs (GS-IFA-M25 T16–T22 [S14]) | CE-Koordinator |
| 9 | **Changes during commissioning or later (field, retrofit, service)** | Siemens "Abnahme von Änderungen" [S4]; Rockwell "Edit a Safety Application" (snippet [S7]); IFA MM_1/MM_2 [S5] | See detail below. Typically: compare report, partial acceptance test, updated printout and signature. Often weakly linked to safety functions | Commissioning engineer, service technician |
| 10 | Post-market: substantial modification test; 1.2.1(f) tracing log | MR Art. 3(16), Art. 18, Recital (26) [S13]; Commission guide on 1.2.1(f) [S12]; DGUV FAQ [S15] | From 2027: tracing log of safety-software versions and interventions, kept ≥5 years per the guide | Manufacturer service; the operator, if they modify |

### Change handling in vendor practice (detail)

**Siemens SIMATIC Safety, "Abnahme von Änderungen"** (manual 09/2016, A5E02714439-AE, §11.10) [S4] [primary]:
- "Grundsätzlich können Sie bei einer Abnahme von Änderungen genauso vorgehen wie bei der erstmaligen Abnahme der Anlage ... Sie müssen das komplette Sicherheitsprogramm einschließlich der HW-Konfiguration auf Änderungen prüfen."
- WARNUNG: check that the intended changes were made correctly, "Außerdem müssen Sie prüfen, ob keine unbeabsichtigten Änderungen an anderer Stelle (z. B. zusätzlich eingefügte Peripherie oder Anweisungen) eingeflossen sind. (S072)"
- Sufficient checks for an acceptance of changes:
  - "Prüfung der geänderten oder neu hinzugefügten F-Bausteine";
  - the same for instructions and F-system blocks;
  - the safety-related parameters of changed F-I/O;
  - then a "Funktionstest der geänderten bzw. neu hinzugefügten F-Bausteine/F-Peripherie".
- "Prüfen Sie die Rückwirkungsfreiheit der Änderungen auf die unveränderten Teile des Sicherheitsprogramms insbesondere bei gelöschten F-Bausteinen oder gelöschter F-Peripherie." **This side-effect analysis is manual.**
- Detecting changes: an offline-offline compare against the *accepted* program with the filter "Nur abnahmerelevante F-Bausteine vergleichen" and the comparison criterion "Safety" enabled (S069). Changes to F-I/O are detected via the compare editor or "Vergleich anhand zweier Sicherheitsausdrucke".
- Any change that can alter I/O addressing or wiring requires a wiring test (S071).
- **F-Änderungshistorie** (§10.8) logs collective F-signature, user name, compile timestamp, downloads with timestamp, and compiled F-blocks with signature. It holds a maximum of 5000 entries per F-CPU. However: "Die F-Änderungshistorie dürfen Sie nicht für das Erkennen von Änderungen im Sicherheitsprogramm ... bei der Abnahme von Änderungen verwenden."
- Note: this is the 2016 edition. The current V19 edition (11/2023) exists according to a search result, but its link returned 404, so whether the text is unchanged is `UNVERIFIED`.

**Siemens signature hierarchy** (from the S7-1200/1500 programming guideline, snippet only; the page returned 403) [S9]:
- F-block signatures change only when the block logic changes.
- The collective signature changes when any component signature changes.
- On the S7-1500F, the collective signature can be read on the display or the web server.

This is relevant to MR 1.1.9 §4 ("at all times ... easily accessible" without special engineering tools [S12]).

**Siemens Safety Evaluation slide (2022)** [S6] [primary, vendor]: "Erneuter Nachweis mit (partiellem) Abnahmetest bei Änderungen der Maschine".

**Rockwell GuardLogix 5580 Safety Reference Manual 1756-RM012** (pages returned 403; text from search snippets of the official pages) [S7][S8] [primary, snippet]:
- "When you make offline edits to the safety program, you must revalidate all affected elements of the application, as determined by the impact analysis, before you resume operation." The same applies to online edits.
- Modification impact test: "Perform functional tests of all impacted software. Document all modifications to your software specifications. Document all test results." It references IEC 61508-3, Section 7.8.
- "You must sufficiently document all program edits, which include the following: Authorization, Impact analysis ..."
- The safety signature is hierarchical (safety task, programs, routines). Its elements "help with impact analysis", and "if your validation plan does not require revalidation of unchanged elements, your certification effort can be reduced".
- The Safety Signature report shows which elements changed. Archived reports can be compared for audit (1756-RM015, snippet).

**IFA guidance on scoping revalidation** (IFA Report 1/2020e, MM_1) [S5] [primary]:
- Decide "what tests are to be repeated on what levels of the V model".
- Criteria include "Repetition only of the tests designated as being of high priority", "Limitation of the tests to certain configurations" and "Limitation of the tests to certain subsystems".
- This requires "detailed documentation of, reasoning for and evaluation of the test cases performed (for each software module)".

**Legal hooks for scoped revalidation:**
- MR Recital (26): the person carrying out a substantial modification "should not be required to repeat tests and produce new documentation in relation to machinery or related products that are part of an assembly of machinery, and that are not affected by the modification" [S13].
- DGUV FAQ: changes below the substantial-modification threshold fall under BetrSichV and the state of the art (operator side) [S15].

### Where the evidence chain breaks today (synthesis; hypotheses to test in interviews)

1. **Block-level diff, not function-level impact.** Siemens and Rockwell tell you which F-blocks or routines changed. Mapping them to the safety functions in the SRS and validation plan, and deciding which validation tests to repeat, is manual. The Siemens manual leaves "Rückwirkungsfreiheit" to the engineer [S4].
2. **The engineering log is not acceptance evidence.** Siemens forbids using the F-change history for change detection at acceptance [S4]. From 2027 the machine-side tracing log must reflect "the actual status of the safety-related software" [S12]. Reconciling project-side history with machine-side state is a gap.
3. **Field divergence.** Signals describe field-edited copies diverging from the archive and OEM programs modified at the customer (see pain-point table).
4. **Manual-content obligations** (how to read version, config and evidence; which roles may change things: GS-IFA-M25 T16–T22) are new documentation work for CE coordinators [S14].

---

## Pain points (signals table)

| # | Signal | Source type | URL |
|---|---|---|---|
| P1 | "50% of downtime attributed to industrial code"; "78% say ad hoc fixes are commonplace"; "45 hours spent debugging code on average" (time unit not stated in the extract). 200 US executive respondents, 42% C-suite. | Vendor-sponsored survey (Copia, 1st annual State of Industrial DevOps, 2024); US end-users, not EU machine builders | https://info.copia.io/hubfs/Marketing%20assets/Copia_Report_1stAnnual_r12.pdf |
| P2 | 2nd annual report (Aug 2025, 200 senior leaders): top-valued AI feature "AI-driven version control with change detection & anomaly alerts" 49%; 52% of C-suite vs 30% of managers attribute downtime to industrial code; 87% say integrating OT cybersecurity tools with industrial code management is very or extremely important; barriers: change-management resistance 43%, competing priorities 32%, budget 26% | Trade press reporting a vendor survey | https://www.automationmagazine.co.uk/new-copia-automation-report-reveals-4-29m-hour-downtime-cost-for-c-suite-exposing-critical-perception-gap-with-plant-floor/ |
| P3 | Teams split across "IT version control (44%), manual spreadsheets (40%), informal file saving on personal drives (27%)"; "53% investing to improve basic PLC management and version control" | Search-engine summary of Copia 2025 material; underlying page not opened | `UNVERIFIED` (no URL confirmed) |
| P4 | Common failure: "inability to determine which program version is currently running in the PLC"; "changes made on the plant floor not propagated to the central archive" | Content-marketing knowledge base (snippet) | https://industrialmonitordirect.com/blogs/knowledgebase/plc-software-change-management-version-control-documentation-and-best-practices |
| P5 | "A field-edited laptop copy can outrun the engineering server copy"; OEM programs "frozen" at shipment "silently modified in the field"; an off-shift technician loading an older revision from a personal laptop | Content-marketing blog posts (snippets) | https://industrialmonitordirect.com/blogs/knowledgebase/configuring-plc-program-version-control-for-oem-teams |
| P6 | Forum thread on safety logic changing without a new safety signature; suggestions to protect the signature in Run mode and to flag safety edits on the HMI; "without a signature, a safety controller is essentially a standard controller with online edits allowed" (paraphrase in snippet) | Forum (PLCtalk); page 403, snippet only | https://www.plctalk.net/threads/cyber-security-question-about-safety-plc-programs.134891/ |
| P7 | Git "can indicate when and who changed files but not how those files changed" for most industrial control projects | Trade article (snippet) | https://www.automation.com/en-us/articles/july-2022/git-based-version-control-industial-automation |
| P8 | Before version control: "inconsistent file structures, unclear versioning, staff wasting time searching for the right files and asking colleagues" (paraphrase); about 35 users trained after a 3-month test | Vendor case study (AUVESY-MDT / ELWEMA Automotive) | https://www.casestudies.com/company/auvesy-mdt/case-study/version-control-also-used-in-system-and-machine-production |
| P9 | Harmonised standards "remain very general regarding EHSR 1.2.1 f) ... manufacturers currently have no information to help them understand these expectations"; costs "more than €1 million per platform architecture"; each PDE "(often more than 100 per configuration) requires a Software Bill of Materials (SBOM), vulnerability management, and validation of secure updates" | Industry association position (CECE/CECIMO/EGMF/FEM/CEMA), Jan 2026; estimates, not audited | https://www.cema-agri.org/images/publications/News/2026-01-19-Joint_industry_Position_on_cybersecurity_provisions_in_the_Machinery_Regulation.pdf |
| P10 | "Validation evidence and traceability for software-based safety functions may not always be documented at the level expected under the Regulation" | Notified-body press material (TÜV SÜD); page 403, snippet only | https://www.tuvsud.com/en/newsroom/press-releases/2026/july/the-biggest-challenges-in-implementing-the-machinery-regulation |
| P11 | IEC 61508 impact-analysis requirements "does, however, not provide any guidance on how this analysis shall be carried out and documented ... leaves companies that are new to the trade totally in the dark" | Peer-reviewed conference paper (SINTEF, PSAM12, 2014); rail and process focus | https://www.sintef.no/globalassets/_div.-opprydding-2023/change-impact-analysis-and-safescrum_psam12.pdf |
| P12 | Siemens' own tool: F-change history "must not" be used for change detection at acceptance; side-effect check on unchanged parts is the user's job | Vendor manual [primary]; shows a structural gap, not a complaint | https://cache.industry.siemens.com/dl/files/126/54110126/att_896014/v1/ProgFAILdeDE_de-DE.pdf |

Not found, because the search budget ran out: Reddit r/PLC threads, the SIOS forum on "F-Signatur geändert", LinkedIn posts, and ARC or Interact Analysis figures. All `UNVERIFIED` / to do.

---

## Persona signals

| Persona (DE / EN) | Evidence | Responsibilities relevant to LogicProof | URL |
|---|---|---|---|
| **CE-Koordinator / Spezialist Maschinensicherheit** | Hays ad, Rosenheim: "zentrale Ansprechperson für Maschinen- und Anlagensicherheit"; "Risikobeurteilungen, Sicherheitsanalysen und die CE-Dokumentation" erstellen und koordinieren; evaluate requirements "insbesondere auch an den Schnittstellen zu Software, Steuerungstechnik und Cybersecurity" | Owns the technical file, DoC and manual content (log-reading instructions); needs evidence packs | https://www.stellenmarkt.de/anzeige26370006.html |
| CE-Beauftragter (role definition) | No legal duty to appoint one; titles CE-Beauftragter, CE-Manager and CE-Koordinator are used interchangeably; focus is technical documentation (snippet) | Same as above | https://forum-verlag.com/fachwissen/elektrosicherheit-und-elektrotechnik/ce-beauftragter/ |
| CE / safety freelancer, Sondermaschinenbau | Profile: risk assessment to DIN EN ISO 12100 with Safexpert, PL verification to DIN EN ISO 13849 with SISTEMA (snippet) | External service provider; potential channel | https://www.freelancermap.de/profil/experte-ce-konformitaet-und-mvo-ce-koordinator-und-konstrukteur-im-sondermaschinenbau-cmse |
| **Validation Engineer Software & Functional Safety** | Nordex: develop and validate safety-related control solutions for test benches; ISO 13849, IEC 61508, IEC 62061; ZMSE certification required (snippet) | Plans and executes validation and revalidation; the primary daily user | https://www.hirebase.org/company/nordex-group/jobs/testingenieur-validation-engineer-software-funktionale-sicherheit-m-w-d-61646f22 |
| Safety-PLC test engineer (vendor side) | HIMA: testing safety PLCs; IEC 61508 and IEC 62443-4-x (snippet) | Vendor-side; possible partner | https://www.arbeitsagentur.de/jobsuche/jobdetail/10001-1003670425-S |
| **Leiter Elektrokonstruktion und Automatisierung / Teamleiter SPS** | Technical lead of an electrical-design and automation team incl. personnel and schedule planning (TOMASIC); support for commissioning and customer acceptance and work on risk analyses (m.c.s ad); TIA Portal architecture (Metzner) (snippets) | Likely economic buyer or champion; owns tooling and standards for the controls team | https://www.arbeitsagentur.de/jobsuche/jobdetail/10001-1002393808-S |
| Inbetriebnahmetechniker (commissioning) | Sondermaschinenbau commissioning ads (snippet) | Makes field changes; must run partial acceptance tests | https://www.arbeitsagentur.de/jobsuche/jobdetail/10000-1207345595-S |
| Director of Control Systems & Automation | Named contact in the ELWEMA (automotive machinery) version-control case study | Budget-owner signal for controls tooling | https://www.casestudies.com/company/auvesy-mdt/case-study/version-control-also-used-in-system-and-machine-production |

### Budget ownership signals (weak)

- In the one machine-builder version-control case study found, the named contact was the controls and automation director, which suggests the head of controls owns budget for code-management tooling (signal [S16]).
- The cyber-compliance cost claims are framed at "platform architecture" level [S11]. That suggests product management / R&D budgets for MR and CRA compliance, not plant OT budgets (inference; `UNVERIFIED`).
- In Copia's 2025 survey, "budget" is a barrier for 26% (US end-users) [P2]. Not machine-builder specific.
- Quality or CE functions (the CE-Koordinator) appear as *users and influencers*. No source showed them holding a tooling budget (`UNVERIFIED`).

---

## Confidence

| Item | Confidence | Note |
|---|---|---|
| Siemens change-acceptance procedure | High for the 2016 text; medium that V19 is unchanged | Primary manual read |
| Rockwell modification requirements | Medium | Official pages, but only snippets (403) |
| ISO 13849-1:2023 workflow clauses | Medium-high | TOC plus IFA summary; normative text not read |
| Pain-point prevalence among EU machine builders | Low | Signals are US end-user surveys, content-marketing blogs, one forum thread |
| Personas | Medium | Real ads, but few and partly snippet-based |
| Budget owner | Low | One case-study signal |

## Open questions for customer interviews

1. Walk me through the last change to a safety program after FAT. Who made it, where (office, site, remote), how was it accepted, and what was filed?
2. How do you decide *which validation tests to repeat* after a safety-code change? Is there a written rule (IFA MM_1-style priorities), or is it the engineer's judgement? How long does it take?
3. Do you record the collective F-signature or safety signature per machine (serial number) at handover? Where? Can you tell today which signature is running on machine X in the field?
4. How do you currently do the Siemens "Rückwirkungsfreiheit" check (side effects of changes on unchanged parts)? Has a missed side effect ever caused a problem or a finding?
5. Is the safety function ↔ code mapping documented anywhere (SRS ↔ F-blocks ↔ validation test cases)? In what tool (Excel, Safexpert, SISTEMA, ALM)?
6. What is your plan for 1.1.9 §4/§5 and 1.2.1(f) from 20 Jan 2027: on-PLC log, HMI page, external logger, seals? Who decided? Has a notified body or DGUV Test already asked for GS-IFA-M25-style evidence?
7. How often do service technicians or customers change safety code after delivery? Do you get the changes back? Who is liable under MR Art. 18 / BetrSichV?
8. Which PLC platforms are in scope, and what share of each (Siemens F, Rockwell GuardLogix, Pilz PNOZmulti/PSS 4000, B&R SafeLOGIC, Beckhoff TwinSAFE, CODESYS Safety)?
9. Who would buy a tool like this (head of controls, R&D, quality/CE, product compliance), from which budget, and at what price anchor (e.g. per seat, per machine type)?
10. What must stay on-prem (source code, IP)? Are there constraints on air-gapped engineering PCs?
11. What do you already use for PLC version control (versiondog/octoplant, Copia, Git, TIA Multiuser, AssetCentre)? Would LogicProof need to integrate with it?

## Implications for LogicProof

1. **Wedge: "partial acceptance" assistant.** Automate the steps both vendors require but leave manual:
   - map changed F-blocks or routines to safety functions;
   - generate a revalidation scope (which validation-plan tests to repeat) with reasons;
   - support the Rückwirkungsfreiheit argument for unchanged parts;
   - output a change-acceptance record that cites the accepted baseline signature and the new signature.
2. **Anchor on vendor signatures.** Treat the Siemens collective F-signature and Rockwell safety signature as the identity of a released safety program. Store "accepted signature per machine serial" to support 1.1.9 §4 and the 1.2.1(f) tracing log (≥5 years). Do not depend on the Siemens F-change history for acceptance evidence.
3. **Primary users:** functional-safety / validation engineers and commissioning engineers. **Economic buyer hypothesis:** head of controls / automation. **Key influencer:** CE-Koordinator, who needs the evidence pack for the technical file and manual (GS-IFA-M25 T16–T22).
4. **Field-change reality.** The product must work offline, on-site, and accept "as-found" uploads from PLCs to reconcile divergence between field and archive.
5. **Do not compete head-on with version control** (Copia, octoplant). Integrate with it and position LogicProof as the safety-semantic layer above diffs. Signal P7: Git shows who and when, not what changed.
6. **Interviews must check** whether EU machine builders feel the pain (the survey evidence is US end-user-centric), and whether 20 Jan 2027 creates urgency.

## Sources (accessed 2026-12-15)

- S1. DGUV/IFA, "Fourth edition of EN ISO 13849-1 – Most important new features in 2023 at a glance": https://publikationen.dguv.de/widgets/pdf/download/article/4894
- S2. ISO 13849-1:2023 redline sample (iTeh; TOC): https://cdn.standards.iteh.ai/samples/73481/53161c0051c842dfa32a139fd0729a4c/ISO-13849-1-2023.pdf
- S3. IFA, IFA Report 2/2016 (IFA matrix method, SOFTEMA): https://dguv.de/ifa/fachinfos/arbeiten-4-0/industrie-4-0/sicherheitsbezogene-maschinensoftware/index-2.jsp
- S4. Siemens, "SIMATIC Safety – Projektieren und Programmieren", Programmier- und Bedienhandbuch 09/2016, A5E02714439-AE (§10.8, §11.10): https://cache.industry.siemens.com/dl/files/126/54110126/att_896014/v1/ProgFAILdeDE_de-DE.pdf (V19 11/2023 edition link https://cache.industry.siemens.com/dl/files/126/54110126/att_915536/v2/ProgFAILdeDE_de-DE.pdf returned 404)
- S5. IFA Report 1/2020e (Modification management MM_1/MM_2): https://publikationen.dguv.de/widgets/pdf/download/article/4343
- S6. Siemens, "Bewertung der technischen Schutzmaßnahmen mit der Safety Evaluation im TIA Selection Tool" (2022): https://assets.new.siemens.com/siemens/assets/api/uuid:73840888-9893-4f16-91b3-a04fc45ca6e0/03-bewertung-tia-safety-evaluation.pdf
- S7. Rockwell Automation, 1756-RM012 "Edit a Safety Application" (403; snippet): https://www.rockwellautomation.com/en-au/docs/technical/logix5000/_online/1756-rm012/guardlogix-5580-and-compact-guardlogix-5580-safety/safety-applications/edit-a-safety-application.html
- S8. Rockwell Automation, 1756-RM012 "Safety Signature" (403; snippet): https://www.rockwellautomation.com/en-au/docs/technical/logix5000/_online/1756-rm012/guardlogix-5580-and-compact-guardlogix-5580-safety/safety-signature.html ; 1756-RM015 "Archive Safety Signature Reports for Audit" (snippet): https://www.rockwellautomation.com/en-pl/docs/technical/logix5000/_online/1756-rm015/logix-sis-safety-reference-manual-ditamap/safety-signature/archive-safety-signature-reports-for-audit.html
- S9. Siemens, Programming guideline S7-1200/1500 (university-hosted copy; 403, snippet): https://pressbooks.nscc.ca/app/uploads/sites/405/2024/08/Siemens-s7-1200-1500-guideline-.pdf
- S10. Copia Automation, 1st Annual State of Industrial DevOps report: https://info.copia.io/hubfs/Marketing%20assets/Copia_Report_1stAnnual_r12.pdf
- S11. Joint industry position on MR cybersecurity provisions (2026-01-19): https://www.cema-agri.org/images/publications/News/2026-01-19-Joint_industry_Position_on_cybersecurity_provisions_in_the_Machinery_Regulation.pdf
- S12. Commission guide chapter on 1.1.9 / 1.2.1(a)(f), final version 18 Oct 2026 (IBF-hosted): https://www.ibf-solutions.com/fileadmin/dateidownloads/draft-mr-protection-aginst-corruption.pdf
- S13. Regulation (EU) 2023/1230, OJ L 165 (EN): http://publications.europa.eu/resource/cellar/51ed7804-1617-11ee-806b-01aa75ed71a1.0006.03/DOC_1
- S14. DGUV Test, GS-IFA-M25 (Stand 07-2026): https://www.dguv.de/medien/dguv-test-medien/_pdf_zip_doc_ppt/pruefgrundsaetze/ifa/gs-ifa-m25_e_protokoll.pdf
- S15. DGUV Test, FAQ zur EU-Maschinenverordnung: https://www.dguv.de/dguv-test/prod-pruef-zert/konform-prod/maschinen/eu-maschinenverordnung/faq-zur-eu-maschinenverordnung/index.jsp
- S16. AUVESY-MDT / ELWEMA case study: https://www.casestudies.com/company/auvesy-mdt/case-study/version-control-also-used-in-system-and-machine-production
- S17. Automation Magazine on Copia 2nd Annual report (5 Aug 2025): https://www.automationmagazine.co.uk/new-copia-automation-report-reveals-4-29m-hour-downtime-cost-for-c-suite-exposing-critical-perception-gap-with-plant-floor/
- S18. SINTEF / PSAM12 change impact analysis paper: https://www.sintef.no/globalassets/_div.-opprydding-2023/change-impact-analysis-and-safescrum_psam12.pdf
- S19. PLCtalk thread "Cyber Security question about Safety PLC programs" (403; snippet): https://www.plctalk.net/threads/cyber-security-question-about-safety-plc-programs.134891/
- S20. Job ads and role pages: https://www.stellenmarkt.de/anzeige26370006.html ; https://forum-verlag.com/fachwissen/elektrosicherheit-und-elektrotechnik/ce-beauftragter/ ; https://www.freelancermap.de/profil/experte-ce-konformitaet-und-mvo-ce-koordinator-und-konstrukteur-im-sondermaschinenbau-cmse ; https://www.hirebase.org/company/nordex-group/jobs/testingenieur-validation-engineer-software-funktionale-sicherheit-m-w-d-61646f22 ; https://www.arbeitsagentur.de/jobsuche/jobdetail/10001-1003670425-S ; https://www.arbeitsagentur.de/jobsuche/jobdetail/10001-1002393808-S ; https://www.arbeitsagentur.de/jobsuche/jobdetail/10000-1207345595-S (all except the first are snippets only)
- S21. Industrial Monitor Direct knowledge base (content marketing; snippets): https://industrialmonitordirect.com/blogs/knowledgebase/plc-software-change-management-version-control-documentation-and-best-practices ; https://industrialmonitordirect.com/blogs/knowledgebase/configuring-plc-program-version-control-for-oem-teams
- S22. Automation.com, "Git-based version control in industrial automation" (snippet): https://www.automation.com/en-us/articles/july-2022/git-based-version-control-industial-automation

---

## Update 2026-12-15 (gap-closing pass)

Scope: gap 2 (Rockwell GuardLogix modification / impact-analysis procedure) and gap 3 (pain signals: Reddit r/PLC, SPS-Forum, LinkedIn, 2025–2026 readiness surveys). All sources accessed 2026-12-15; numbered G1–G14 (this section only). Labels as above: **[primary]**, **[signal]**. Signals are not proof.

### Access status

| Source | Result |
|---|---|
| Rockwell docs (rockwellautomation.com, literature) | HTTP 403 on every fetch. **Blocked — needs manual review by the founder.** Snippets only below |
| Reddit r/PLC | Search tool refuses the domain; direct fetch refused. **Blocked — needs manual review by the founder.** No Reddit content used |
| SPS-Forum (sps-forum.de) | Search results returned thread titles and summaries; **direct thread fetch returned 403. Blocked — manual review.** Quotes below are from search-engine summaries. Attribution of each quote to a specific thread is **not verified** |
| PLCtalk | 403 (as in Phase 0); snippet only |
| LinkedIn | Search returned profile and post snippets only; not fetched (login wall). **Manual review** |

### Rockwell GuardLogix modification / impact-analysis procedure (gap 2)

These are still snippets of official Rockwell pages. The wording is consistent across several regional copies of the same page, but no page or PDF was opened. **[primary, snippet]**

- **1756-RM012 "Edit a Safety Application"** [G1]:
  - "When you make offline edits to the safety program, you must revalidate all affected elements of the application, as determined by the impact analysis, before you resume operation."
  - For online edits: "you must use an alternate protection mechanism to maintain the safety of the system".
  - "You must sufficiently document all program edits, which include the following: Authorization, Impact analysis …".
  - Modification Impact Test: "All appropriate phases of the software safety lifecycle must be conducted as indicated by the impact analysis."
- **1756-UM543, firmware upgrade guidelines for safety controllers** (snippet summary) [G2]:
  - IEC 61508 requires an impact analysis before modifying a certified safety system.
  - The safety logic compiler can change between firmware versions, so the application must be re-checked.
  - Testing can be limited to what the hazard and risk assessment identifies.
- **1756-UM900 "Requirements for System Integrity"** [G3]:
  - A safety signature is required for SIL 2/PLd and SIL 3/PLe.
  - "We recommend that you record and store the safety signature in a separate location to verify its integrity during audits or when tampering is suspected."
- **1756-RM015 safety signature** [G4]:
  - "nothing in the standard application is included in the safety signature".
  - Element timestamps change when the element's signature ID changes.
  - Copying a routine between projects with different tag scope changes its signature.
- **FactoryTalk Design Studio** [G5]: deploying safety changes to a signed controller triggers a warning that requires deleting the signature. Safety objects cannot be edited while the controller is safety-locked unless an authorised role unlocks it.
- Net change versus Phase 0:
  - Same procedure, now with firmware-upgrade and system-integrity context.
  - Both vendors (Siemens §11.10, Rockwell RM012) require an impact analysis and leave the method to the user.
  - Both keep standard-program logic **outside** the safety signature.
  - Confidence stays **medium** (snippets) until the founder reads 1756-RM012 by hand.

### Pain signals (gap 3): additions to the signals table

| # | Signal | Source type | URL |
|---|---|---|---|
| P13 | "Eine geänderte F-Signatur, aus welchem Grund auch immer, macht streng genommen eine neue Abnahme notwendig." A counter-view: write an Änderungsanzeige justifying why the signature changed without functional impact. Library/TIA upgrades change signatures; a conversion protocol is referenced as the way to avoid re-certification | **[signal]** SPS-Forum (search summary; threads 403) | Thread titles in results: "Vorrige F-Gesamtsignatur nach Hochrüstung auf V19 noch einsehbar?" https://www.sps-forum.de/threads/vorrige-f-gesamtsignatur-nach-hochr%C3%BCstung-auf-v19-noch-einsehbar.114885/ ; "Tia V16 Aktual Werte Abzug... Danach Safety Gesamtsignatur unterschiedlich" https://www.sps-forum.de/threads/tia-v16-aktual-werte-abzug-danach-safety-gesamtsignatur-unterschiedlich.113813/ ; "Falscher Zeitstempel F-Programm - Signatur passt" https://www.sps-forum.de/threads/falscher-zeitstempel-f-programm-signatur-passt.119854/ ; "Alte CRC einsehen" https://www.sps-forum.de/threads/alte-crc-einsehen.110371/ [G6] |
| P14 | On Rückwirkungsfreiheit: "Wenn du nachweist, dass deine Änderungen rückwirkungsfrei auf die Orginal-Sicherheitsfunktionen ist, dann kommt der Hersteller auch nicht raus." Also: a changed F-program CRC "ist ein Grund für neue Validierung"; "Bei Änderungen am Programm der Sicherheits-SPS verliert die Konformitätserklärung des Herstellers nach meinem Wissen ihre Gültigkeit" | **[signal]** SPS-Forum (search summary; threads 403) | "Änderung am F-Programm einer Fremdmaschine" https://www.sps-forum.de/threads/%C3%84nderung-am-f-programm-einer-fremdmaschine.111617/ ; "Validierung von Sicherheitssoftware nach Änderung" https://www.sps-forum.de/threads/validierung-von-sicherheitssoftware-nach-%C3%84nderung.97409/ ; "Entkopplung des Sicherheitsprogramms vom Standardprogramm" https://www.sps-forum.de/threads/entkopplung-des-sicherheitsprogramms-vom-standardprogramm.98332/ [G7] |
| P15 | Recurring SPS-Forum topics on acceptance records and validation of F-CPUs: "Abnahmeprotokoll Simatic S7 F-Steuerungen"; "Validierung Sicherheits-SPS (F-CPU)"; "Datenaustausch Sicherheitsprogramm mit Standardprogramm"; "1500F Änderungen übersetzen ohne F-Teil" | **[signal]** Forum thread titles (recurrence, not frequency) | https://www.sps-forum.de/threads/abnahmeprotokoll-simatic-s7-f-steuerungen.48453/ ; https://www.sps-forum.de/threads/validierung-sicherheits-sps-f-cpu.68027/ ; https://www.sps-forum.de/threads/datenaustausch-sicherheitsprogramm-mit-standardprogramm.88364/ ; https://www.sps-forum.de/threads/1500f-%C3%84nderungen-%C3%BCbersetzen-ohne-f-teil.93002/ [G7] |
| P16 | Rockwell practitioners: enable "Protect Signature in Run Mode"; a forum user says reverting changes is detectable via signature timestamps | **[signal]** PLCtalk (403; snippet) | https://www.plctalk.net/threads/cyber-security-question-about-safety-plc-programs.134891/ [G8] |
| P17 | A LinkedIn post on TIA fail-safe migrations: the F-signature must stay unchanged or costly re-validation follows; a CPU order-number change altered the signature | **[signal]** LinkedIn post (search snippet; author and URL not confirmed) | `UNVERIFIED` (no URL confirmed) [G9] |
| P18 | **No measured readiness data for MR 2027 exists.** "the most accurate thing anyone can say about industry readiness for 20 January 2027 is that it has not been measured". VDMA, TÜV SÜD and TÜV Rheinland are named as not having published a survey. The Jan 2026 industry postponement request is "a stronger readiness signal than any survey" | **[signal]** Independent blog (Physical AI Safety, M. Melchior, 3 Sep 2026) | https://physical-ai-safety.com/blog/eu-machinery-regulation-readiness-dashboard [G10] |
| P19 | PwC Product Security Survey 2026 (n=100 German industrial companies, spring 2026; **65 % machine building**): 3 % consider themselves fully CRA-compliant; about half have started active implementation; 27 % create SBOMs for most or all products; 30 % receive SBOMs from suppliers; 50 % lack a dedicated external reporting interface; 27 % have no internal process for product-security issues; 34 % of firms with < 500 employees have not started | **[signal]** Trade press reporting a consultancy survey; about **CRA, not MR** | https://line-of.biz/sicherheit/nur-3-prozent-der-deutschen-industrieunternehmen-sind-vollstaendig-auf-cra-vorbereitet/ [G11] |
| P20 | 2024 master's thesis (Donau-Universität Krems, M. Nowak): "79% der Befragten" say they are well prepared for the MVO; 58 % expect bigger challenges than first thought. Sample size and method not stated | **[signal]**, weak (unpublished thesis, reported by VDI Wissensforum, 24.09.2025) | https://www.vdi-wissensforum.de/wissen/die-maschinenverordnung-veraenderungen-fuer-die-technische-dokumentation/ [G12] |
| P21 | Interact Analysis (July 2026): robot suppliers' readiness for ISO 10218:2025 under the MR is split. Mid-sized and emerging suppliers lag, and some European mid-sized manufacturers "showed limited understanding". Robots only | **[signal]** Analyst report via trade press (search summary; not fetched) | https://www.therobotreport.com/are-suppliers-ready-for-new-robot-safety-standards/ ; https://www.automation.com/article/how-ready-suppliers-new-robot-safety-standards [G13] |
| P22 | Vendor messaging to machine builders: "Starting January 20th 2027, if a change is made to the software of a safety PLC after the machine is put on the market, that intervention must be logged and stored for five years." | **[signal]** Vendor article (ABB; search snippet). It shows how the market frames 1.2.1(f) | https://new.abb.com/news/detail/135252/what-machine-builders-need-to-know-about-the-eu-machinery-regulation [G14] |

### Interpretation (hypotheses for interviews, not findings)

1. **"Signature changed ⇒ full re-acceptance?" is the practitioner pain** (P13, P14).
   - Engineers treat any F-signature or CRC change as a trigger for new acceptance or validation.
   - They argue informally (Änderungsanzeige, Rückwirkungsfreiheit) when the change is believed harmless.
   - A tool that **documents why a signature change does or does not affect each safety function** targets this directly. Test it in interviews: how often does a "harmless" signature change (upgrade, library, scope) force a re-test today?
2. **Field and upgrade churn** (P13, P15, P17): TIA upgrades, library updates and CPU swaps change signatures, and people struggle to retrieve old signatures. This supports the "accepted signature per machine serial + reconciliation" idea.
3. **Readiness is unmeasured** (P18–P20).
   - The only quantified 2026 data is about the CRA, not the MR (P19, n=100, 65 % machine builders). It shows low maturity on SBOM and reporting processes.
   - The only MR-specific figure (P20, 79 % "well prepared") is weak and dated 2024.
   - Our own interviews would themselves be new market data. Consider publishing an anonymised mini-survey as content.

### Confidence (updates)

| Item | Previous | Now | Note |
|---|---|---|---|
| Rockwell modification requirements | Medium | Medium (unchanged) | More snippets, still no page opened |
| Pain-point prevalence among EU machine builders | Low | **Low-medium** | DACH forum recurrence (P13–P15) adds EU-practitioner signals; still no frequency data |
| MR readiness data | n/a | **None exists publicly** (medium confidence) | P18; no VDMA/TÜV survey found |

### Open questions (additions)

- Founder manual review: Reddit r/PLC searches ("safety signature", "F-signature", "safety program change", "version control", "Machinery Regulation 2027"); the SPS-Forum threads in P13–P15 (read in full, note dates and replies); LinkedIn articles by functional-safety consultants on MR 2027 and safety-software change.
- Interview question to add: "When the F-signature or safety signature changes for a reason you believe is harmless (TIA or library upgrade, tag scope, CPU swap), what do you do: full re-acceptance, partial test, or an Änderungsanzeige? Who signs it?"

### Sources (accessed 2026-12-15)

- G1. Rockwell 1756-RM012, "Edit a Safety Application" (403; snippets of several regional copies): https://www.rockwellautomation.com/en-in/docs/technical/logix5000/_online/1756-rm012/guardlogix-5580-and-compact-guardlogix-5580-safety/safety-applications/edit-a-safety-application.html ; https://www.rockwellautomation.com/en-au/docs/technical/logix5000/_online/1756-rm012/guardlogix-5580-and-compact-guardlogix-5580-safety/safety-applications/edit-a-safety-application.html
- G2. Rockwell 1756-UM543, "Firmware Upgrade Guidelines for Safety Controllers" (403; snippet): https://www.rockwellautomation.com/en-us/docs/technical/logix5000/_online/1756-um543/controllogix-5580-and-guardlogix-5580-controllers-/connect-to-the-controller/firmware-upgrade-guidelines-for-safety-controllers.html
- G3. Rockwell 1756-UM900, "Requirements for System Integrity" (403; snippet): https://www.rockwellautomation.com/en-us/docs/technical/logix5000/_online/1756-um900/controllogix-5590-controller-user-manual-ditamap/develop-secure-applications/requirements-for-system-integrity.html
- G4. Rockwell 1756-RM015, "Programmatic Changes to the Safety Application Signature" and "Safety Signature" (403; snippets): https://www.rockwellautomation.com/en-pl/docs/technical/logix5000/_online/1756-rm015/logix-sis-safety-reference-manual-ditamap/safety-signature/programmatic-changes-to-the-safety-signature.html ; https://www.rockwellautomation.com/en-be/docs/technical/logix5000/_online/1756-rm015/logix-sis-safety-reference-manual-ditamap/safety-signature.html
- G5. Rockwell FactoryTalk Design Studio, "Safety Signature with Safety Changes" / "Safety-locked with Safety Changes" (403; snippets): https://www.rockwellautomation.com/en-gb/docs/factorytalk-design-studio/current/technical-content/ftds-pm001/web_ftds-pm001-ditamap/deploy-safety-application/safety-signature-safety-changes.html ; https://www.rockwellautomation.com/en-gb/docs/factorytalk-design-studio/current/technical-content/ftds-pm001/web_ftds-pm001-ditamap/deploy-safety-application/safety-locked-safety-changes.html
- G6. SPS-Forum search results for "F-Signatur geändert Abnahme" (threads 403): URLs as in P13
- G7. SPS-Forum search results for "Rückwirkungsfreiheit Sicherheitsprogramm Änderung" (threads 403): URLs as in P14/P15
- G8. PLCtalk, "Cyber Security question about Safety PLC programs" (403; snippet): https://www.plctalk.net/threads/cyber-security-question-about-safety-plc-programs.134891/
- G9. LinkedIn search results (snippets only; no URL confirmed for the post in P17)
- G10. Physical AI Safety, "Is the industry ready for 20 January? Nobody has measured it." (3 Sep 2026): https://physical-ai-safety.com/blog/eu-machinery-regulation-readiness-dashboard
- G11. Line of Biz, "Nur 3 Prozent der deutschen Industrieunternehmen sind vollständig auf CRA vorbereitet" (27 Sep 2026; PwC Product Security Survey 2026): https://line-of.biz/sicherheit/nur-3-prozent-der-deutschen-industrieunternehmen-sind-vollstaendig-auf-cra-vorbereitet/
- G12. VDI Wissensforum, "Die Maschinenverordnung – Veränderungen für die technische Dokumentation" (24.09.2025): https://www.vdi-wissensforum.de/wissen/die-maschinenverordnung-veraenderungen-fuer-die-technische-dokumentation/
- G13. The Robot Report (11 Jul 2026) / Automation.com (6 Jul 2026) on Interact Analysis (search summary only): https://www.therobotreport.com/are-suppliers-ready-for-new-robot-safety-standards/ ; https://www.automation.com/article/how-ready-suppliers-new-robot-safety-standards
- G14. ABB, "What machine builders need to know about the EU Machinery Regulation" (search snippet only): https://new.abb.com/news/detail/135252/what-machine-builders-need-to-know-about-the-eu-machinery-regulation
