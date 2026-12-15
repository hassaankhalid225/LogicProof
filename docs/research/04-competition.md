# 04 — Competition deep-dive (Phase 0, LogicProof)

Research date 2026-12-15. All sources accessed 2026-12-15. Status: Phase 0 deliverable (draft for GATE 0).

> **Lead re-verification (2026-12-15):** The two load-bearing Siemens quotes were re-checked against the text extracted from the PDF of [S28] (SIMATIC Safety V21.1, 11/2026, A5E02714440-AS). They are §11.10 "Acceptance of Changes" step 2 ("determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed.") and §11.9 "Data from the standard user program" ("lists all tags of the standard user program that you are reading in the safety program"). Both match verbatim. A third passage matches too: the warning that external tools touching safety-related project data must meet "the requirements for offline support tools according to IEC 61508-3".

**How to read this document**
- `[Sn]` points to the numbered source list at the end.
- Where the page itself was fetched and read, the claim is marked **(fetched)** or just cited. Where only a search-engine snippet was available (page returned 403/JS-only, or not fetched), the claim is marked **UNVERIFIED (snippet)**.
- "Vendor claims X" = statement on the vendor's own marketing or docs, not independently tested. Nothing in this document has been hands-on tested.
- Rockwell Automation's website and literature server returned HTTP 403 to every automated fetch. So **all Rockwell statements are UNVERIFIED (snippet)**.

---

## 1. Summary

**Central question: does any product already do safety-relevance slicing, or safety-impact analysis of PLC code changes? That means telling you which safety functions a change affects, including through standard (non-safety) code.**

**Answer: no product found does this.** Across about 30 vendors and tools checked, none claims to map a code change to the *safety functions* it affects, and none traces impact through standard code into the safety program. What exists today is narrower:

1. **Change localisation inside the safety program** (vendor-native).
   - Siemens STEP 7 Safety V21.1 offers four things: collective F-signatures (SW/HW/communication), group and block signatures, an offline-offline comparison filtered to "F-blocks relevant for certification", and an F-change history log [S28].
   - Rockwell GuardLogix has a safety signature and a signature-report comparison for audits [S36, UNVERIFIED (snippet)].
   - The Siemens manual states outright that the **impact analysis is the user's job**. Step 2 of "Acceptance of Changes" reads: "From these changes, determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed." [S28, §11.10]
   - Siemens' only help for the standard-to-safety boundary is a printed list. The safety summary prints all standard-program tags read by the safety program, so that the user can check plausibility [S28, §8.2/§11.9]. There is no dependency tracing behind that list.
2. **Generic version control, backup and diff, multi-vendor**: Copia, AMDT octoplant, SDA, CodeShuttle (TIA only).
   - At most these are *aware* of safety blocks. CodeShuttle never pre-selects F-changes and checks the F-collective signature before and after sync (V21) [S16, S17]. Copia renders TIA safety blocks unless they are know-how protected [S6].
   - None claims safety-function impact.
   - The AI "diff explanations" are free-text summaries. Copia AI covers Studio 5000 [S4]. SDA's "AI Difference Explanation" claims to describe "what impact they may have on system behavior" [S48, UNVERIFIED (snippet)]. That is the nearest thing to impact analysis, but it is an LLM narrative, not a safety-function trace.
3. **CI/CD and evidence pipelines**: Comquent IndustrialFlow.
   - Vendor claims: per-release audit trail, four-eyes release "mandatory for safety CPU", CycloneDX/SPDX SBOM with VEX, a signed release package (PDF + ZIP + JSON hash manifest), on-prem with no outbound connection, and an explicit mapping to MR Annex III 1.1.9 and the CRA [S18].
   - It is the **closest positioning competitor** for the "audit-ready evidence" half of LogicProof. It does no safety-impact analysis.
4. **Static rule checkers**: CODESYS Static Analysis, Schneider EcoStruxure Control Engineering – Verification (ex-Itris PLC Checker), Beckhoff TE1200, Siemens Test Suite Style Guide.
   - These are style and quality rules. None found does safety-function dataflow.
5. **Risk-assessment and CE software**: ce-copilot, Safexpert, WEKA, Pilz MYZEL, IFA SOFTEMA.
   - These work at the document and risk level. ce-copilot states explicitly: "no review of your control software" [S21]. SOFTEMA is a spec and validation table tool, not a code parser [S41].
6. **OT security monitoring**: Nozomi, Dragos, Claroty.
   - They detect *that* a logic download or change happened on the network [S45, S46], not *what* it means for safety.

**Siemens is the most dangerous potential entrant.** In V21 it added an engineering change log, a Safety Validation Assistant (reported as "T2"-qualified, with Openness support), and Openness access to offline F-signatures [S31, third-party report]. Siemens already owns safety-function definitions (Safety Validation Assistant), F-signatures and the AI Copilot.

**Copia (USD 55M raised, air-gapped deployments announced) [S2] and Comquent are the fastest third-party movers.** Copia Actions lets third-party checks run as required checks before merge [S7, S8]. That makes it a channel as much as a threat.

**AUVESY-MDT ownership:** The siemens.com pages are **Siemens Xcelerator Marketplace / ecosystem partner listings**. The octoplant listing states: "This is a third-party offering, not a Siemens product" [S10]. The ecosystem page metadata reads `provider_is_siemens: false` [S9]. Hg's portfolio (HgCapital Trust) still lists AMDT, "partnered with Hg" since 2021, with no exit mentioned [S11]. **No evidence of a Siemens acquisition was found.**

---

## 2. Findings per player

### 2.1 Copia Automation (Copia Source Control, DeviceLink, Copia AI, Copia Actions)

- **What it does.** Git-based source control for industrial code, plus automated backup ("DeviceLink").
  - Comparison: device backup vs. master branch, merge views with conflict flagging, validation that code versions match device state [S3].
  - Vendor list on the pricing page: Rockwell, Siemens, Schneider Electric, ABB, Beckhoff, Omron, WAGO, B&R, CODESYS [S3]. "160+ integrations for OT backup & recovery" [S1, S2].
  - Omron Sysmac Studio support announced 2026-09-09 [S1].
- **Copia AI.**
  - Generates documentation, converts between ladder and structured text, summarises code, suggests fixes [S5].
  - In DeviceLink it writes human-readable summaries of changes between backups (Control.com, 2025-11-01) [S4].
  - Platform support at launch was reported as Rockwell Studio 5000 only, others "planned" [search snippet of Copia press material, see S4 context; UNVERIFIED (snippet) for the exact vendor list].
- **Copia Actions** (launched 2026-05-26). A "workflow engine purpose-built for OT".
  - Example workflows: backup verification, library version audits, code reviews, compliance reporting, automated testing [S7].
  - Workflow files live in `.copia/workflows/`. Checks can be required before merge [S8, UNVERIFIED (snippet)].
- **Deployment.**
  - DeviceLink runs on the plant network and sends backups via outbound HTTPS to Copia servers [S4].
  - The pricing page says only that self-hosted is available "contact us" [S3, via search snippet; the fetched page showed no prices].
  - The June 2026 funding release says the money will support "flexible deployments ranging from the cloud to customer-managed data centers and air-gapped environments" [S2]. So air-gapped is **announced, not verified as shipping**.
- **Pricing.** Not public on the fetched pricing page ("Request a Demo") [S3].
- **Funding and size.** USD 26M announced 2026-06-16, total USD 55M.
  - Co-led by AE Ventures and Squadra Ventures, with KAS Venture Partners.
  - Existing investors: Construct Capital, Lux Capital, Ironspring Ventures, Renegade Partners. Mix of equity and venture debt [S2].
  - Third-party trackers disagree on the round label and the total (e.g. CB Insights USD 42.4M) [search snippets, UNVERIFIED].
- **MR / CRA positioning.**
  - None found. The fetched pages mention generic "comply with the latest regulations" [S3], and press coverage cites NIS2 / ISO 27001 [S4].
  - Positioning is US critical-infrastructure cyber resilience (joined OTCC, Sept 2026) [S1].
- **Safety awareness.**
  - Renders TIA safety blocks unless they are know-how protected [S6].
  - No GuardLogix safety-task-specific feature found.
- **Safety-impact capability: No** (none found).

### 2.2 AMDT (AUVESY-MDT), octoplant

- **What it does.** Backup, versioning, change detection and recovery for OT.
  - "340+ industrial device types" [S13], with octovision for asset inventory and CVE matching [S13].
  - The Siemens marketplace listing says it verifies that running software matches the intended version, alerts on unexpected changes, and extracts asset data [S10].
  - The German brochure mentions audit-trail reports, approval ("Freigabe") workflows, KRITIS support, and graphical compare [S15].
- **Deployment.** On-prem Windows server-client architecture with agents in the OT network. Windows Server 2016 minimum and 2022 recommended. Only the server is licensed [S14, UNVERIFIED (snippet)]. No public-cloud deployment found.
- **Vendor coverage.** Multi-vendor: PLC, HMI, CNC, SCADA, robots [S13, S15].
- **Pricing.** Not public ("contact vendor") [S10].
- **Ownership (verified as far as public sources allow).**
  - Hg acquired a majority of AUVESY in April 2021 and invested in MDT Software in August 2021. The two were combined in January 2022 [S12, S56].
  - HgCapital Trust's portfolio page (fetched 2026-12-15) lists **AMDT** under Automation & Engineering, "PARTNERED WITH HG 2021", with no exit noted [S11].
  - The siemens.com octoplant pages are **Siemens Xcelerator Marketplace third-party listings**: "This is a third-party offering, not a Siemens product" [S10], `provider_is_siemens: false` [S9].
  - **No Siemens acquisition found** (searched EN/DE). Status: *not acquired by Siemens, as of the evidence found*.
  - Customer count: "more than 2,500 customers" per Hg material [S56, UNVERIFIED (snippet)].
- **MR / CRA positioning.**
  - The homepage names NIS2, IEC 62443, FDA 21 CFR Part 11, GMP and NERC CIP. **No Machinery Regulation or CRA mention** on the fetched pages [S13].
  - No MR-related claims found in EN/DE searches.
- **Safety awareness.** No F-signature or safety-signature feature found [S15; searches].
- **Safety-impact capability: No.**

### 2.3 CodeShuttle (IGRF mbH, Bremen)

- **What it does.** Git-based version control for Siemens TIA Portal via Openness.
  - Bidirectional sync of blocks (all six languages), UDTs, tag/watch tables, Software Units and WinCC (Classic + Unified) into text files.
  - Network-by-network graphical diff for LAD/FBD/STL/SCL/GRAPH, conflict detection, restore, and auto-suggested commit messages. TIA V14 SP1–V21 [S16].
- **Safety awareness.**
  - F-FB/F-FC/F-DB supported from TIA V19.
  - "F-Änderungen nie vorausgewählt" (F-changes never pre-selected).
  - From V21 the "F-Gesamtsignatur" (collective F-signature) is checked/shown before and after each run [S16, S17].
- **Deployment.** Local on the engineer's PC. Optional Git server (GitLab, GitHub, Azure DevOps, Gitea) or UNC share. No cloud [S16].
- **Pricing (public).** "Abo ab 45 € pro Nutzer und Monat", tiered from 10 users, businesses only [S16].
- **MR positioning.**
  - Has a dedicated MR page. It paraphrases Annex III 1.1.9/1.2.1: identifiable software, protection against corruption, evidence of legitimate and illegitimate interventions, tracing logs for 5 years.
  - It claims to be "vorbereitet auf die Maschinenverordnung 2027" [S17].
  - It states it "ersetzt weder Risikobeurteilung noch Konformitätsbewertung" and is not a runtime protection or logging function of the machine [S17].
  - It gives the application date as **14 January 2027**, while DGUV and Pilz give **20 January 2027** [S17 vs S42, S38]. The CodeShuttle date looks wrong.
  - The page *asks* "Welche sicherheitsrelevanten Bausteine waren betroffen?" but does not claim to answer it [S17].
- **CRA.** Not mentioned [S16].
- **Safety-impact capability: No.** It is safety-aware (F-block handling, signature check) but does not analyse impact.

### 2.4 IndustrialFlow (Comquent GmbH)

- **What it does.** Jenkins-based CI/CD platform for PLC and control-system projects [S18].
  - Fleet/station dashboard of approved vs. running release.
  - OT proxy in the DMZ (outbound-only TLS).
  - Maintenance windows, production lock via OPC UA, snapshot and rollback before deploy.
  - Test targets: PLCSIM Advanced, CODESYS Test Manager, TcUnit, FactoryTalk Logix Echo [S18].
- **Evidence features (vendor claims).**
  - "Audit-Trail je Stand"; approver, time and hash logged per deployment.
  - "Vier-Augen-Freigabe, Pflicht bei Safety-CPU" (four-eyes release, mandatory for safety CPUs).
  - CycloneDX and SPDX SBOM per build "mit VEX-Angaben", CVE check and signing.
  - Release package = PDF report + ZIP of original artifacts + JSON manifest with file hashes [S18].
  - The machine-builder page claims an "unveränderliches Audit-Log", an IEC 61508/61511 "Safety Lifecycle mit CI-getriggerten Testnachweisen" and a requirement-to-test trace matrix [S19].
- **AI.** Build-failure analysis, merge-request risk rating, pipeline generation. Runs locally via Ollama (GPU ≥24 GB VRAM) or via the Claude API, with logs sanitised before external calls [S18].
- **Deployment.** "vollständig im eigenen Netz", "ohne Verbindung nach außen funktioniert alles". Private container registry and plugin mirror [S18]. Air-gap is implied; there is no explicit tested-configuration statement.
- **Vendors.** TIA Portal, CODESYS, TwinCAT, Studio 5000. B&R Automation Studio adapters mentioned for the planned PLC tool suite [S18].
- **Pricing.** Not public. 90-day pilot at a fixed price, quoted after consultation [S18]. A separate DevOps PoC is listed at 4,900 € [S20].
- **MR / CRA positioning (explicit).** Maps features to the CRA (EU) 2024/2847 (SBOM per build, fleet-wide impact queries, support-end dates), MR Annex III 1.1.9 (audit trail, hashes and signatures, version evidence per machine), IEC 62443-4-1 and IEC 61508/61511 [S18].
- **Size.** Comquent appears to be a small Bavarian DevOps consultancy. Directories list founding in 2006 and about 5 employees [S58, **UNVERIFIED**, directory data]. No funding found.
- **Safety-impact capability: No.**
  - No F-block or safety-program analysis is mentioned beyond the four-eyes rule for safety CPUs [S18].
  - "Fleet-wide impact queries" refers to CVE/SBOM impact, not safety-function impact [S18].

### 2.5 ce-copilot (SH Engineering)

- **What it does.** Web-based CE-marking and risk-assessment software (EN ISO 12100), with AI hazard suggestions [S21].
- **§1.1.9 module.**
  - Interface inventory (10 interface types).
  - 15 threat scenarios added as hazards, based on draft prEN 50742 approach A with IEC 62443-3-3 references.
  - "Protection against corruption" box in exports, a 12-requirement test report checklist, and a cybersecurity chapter for instructions (Professional plan) [S21].
- **Explicit exclusion:** "What CE-Copilot does not do: no certification, no penetration testing, no review of your control software" [S21].
- **Pricing.** Starter from €119/month (3-month terms), or €99/month on the annual plan. Professional price not shown [S21].
- **Deployment.** Not stated. Sign-in/trial suggests SaaS (UNVERIFIED).
- **Safety-impact capability: No.** It does not touch code. It is an **adjacent** tool that could *consume* LogicProof evidence.

### 2.6 Itris Automation / Schneider Electric, PLC Checker → EcoStruxure Control Engineering – Verification

- **Acquisition.** Schneider Electric acquired Itris Automation Square (Grenoble), announced 2019-02-01 [S22, UNVERIFIED (snippet); itris-automation.com returned 503].
- **Current product.** "EcoStruxure Control Engineering – Verification (formerly PLC Checker)", a static-analysis tool for coding-rule compliance [S24, UNVERIFIED (snippet)].
  - Compatibility listing per snippet: EcoStruxure Control Expert, Machine Expert, PL7, Siemens TIA Portal, STEP 5/7, RSLogix 5/500/5000, CODESYS [S24, UNVERIFIED (snippet)].
  - Older sources cite 20 or "over 40" default rules (rule count UNVERIFIED).
- **Pricing (verified).** "EcoStruxure Control Engineering, verification and documentation license", 1-year subscription for 50 programs (CEGVADY50P): **£11,695.24** list [S23].
- **Deployment.** Desktop licence (on-prem implied, UNVERIFIED).
- **MR / CRA.** None found.
- **Safety-impact capability: No** (none found).

### 2.7 CODESYS Static Analysis / Professional Developer Edition (PDE)

- **Static Analysis 5.2.0.0.** "mehr als 100, teils parametrierbare Regeln", plus naming conventions [S25]. No safety/SIL2-specific rules mentioned [S25].
- **Bundling and pricing (verified).**
  - Static Analysis is "Teil des Tool-Bundles CODESYS Professional Developer Edition" [S25].
  - PDE 1-user 1-year licence: **US$660.00** on the US store [S26], **€550.00** on the EU store [S27].
  - 5-user network licence from US$3,300 / €2,750 [S26, S27]. The brief's "~$660/yr in a bundle" is **confirmed**.
- **Bundle contents.** Git, SVN, Test Manager, Static Analysis, Profiler, UML, Simulation Interface, File-Based Storage, and a **Development System MCP Server** (AI-agent interface) [S26, S27].
- **Deployment.** Desktop, on-prem.
- **MR / CRA.** None on these pages.
- **Safety-impact capability: No.**

### 2.8 Siemens: TIA Portal / STEP 7 Safety, Test Suite, Engineering Copilot TIA, Safety Validation Assistant

- **STEP 7 Safety V21.1** (manual 11/2026, A5E02714440-AS) [S28]. Verified from the PDF text:
  - **Signatures.** Collective F-signature, Collective F-SW-signature, Collective F-HW-signature, F-communication address signature, plus group and block signatures. Used to narrow where a change sits (SW / HW / comms) [§11.10].
  - **Comparing safety programs.** Offline-offline comparison with the "Safety" criterion. Filters: "Compare only F-blocks", "Compare only F-blocks relevant for certification", "Compare only standard blocks". The result is printable or PDF for acceptance documents [§10.5].
    - The manual notes that a block can show as changed with no visible diff because "changes of addresses in the tag table, for example, have an effect on this block. Test this block in case of doubt." [§10.5]
  - **F-change history.** Optional log per F-CPU: collective F-signature, user name, compile timestamp, download timestamp, compiled F-blocks with signature. Max 5,000 entries.
    - "You are not permitted to use the F-change history to identify changes … for acceptance of changes." [§10.8]
    - Security logging covers password changes, F-BaseID loads, PROFIsafe address assignment, safety program download and safety-mode deactivation [§10.9].
  - **Impact analysis is manual.** "Acceptance of Changes" step 2: "From these changes, determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed." [§11.10]
  - **Standard → safety data.** Reading standard tags in the safety program needs plausibility checks (warning S015). "To facilitate checks, all PLC tags from the standard user program that are evaluated in the safety program are printed out when creating the safety summary." [§8.2, §11.9]
    - This is a list only. There is **no** upstream tracing of which standard logic writes those tags.
  - **Openness for safety (important for LogicProof feasibility).** Openness supports:
    - export/import of F-blocks and F-UDTs
    - reading F-signatures and block signatures
    - hardware/software comparison
    - VCI support
    - reading the PLC online fingerprint for the safety program
    - "workflow add-ins" that run automatically before the safety program compiles. If one is integrated, "this is output in the safety summary".
  - Warning S070: external tools touching safety project data must meet the "requirements for offline support tools according to IEC 61508-3" [§1.2].
- **TIA Portal V21 (third-party summary, althera.it) [S31].** Reported additions:
  - "logging of engineering changes" (project change log on save)
  - Safety Validation Assistant with Openness for all tasks except test execution, qualified as a "T2 tool"
  - new Openness functions for offline F-signatures and F-capability activation/deactivation
  - SIMATIC SD integrated into VCI
  - Status: **third-party report, not verified against Siemens release notes** (the Siemens support page needs JavaScript).
- **Safety Validation Assistant.** Lets users "design machine safety functions" in TIA Portal and validate them "from the sensor to the actuator … including the Acceptance Test", with automatic documentation (Siemens webinar page, 2026-03-19) [S30].
  - This means **Siemens already has a safety-function object model in TIA**. That is the missing link for impact analysis.
- **TIA Portal Test Suite.** Style Guide checker (user-defined rules) and Application Test (unit tests); V18+ adds a system test [S32, UNVERIFIED (snippet)]. No safety-impact feature found.
- **Engineering Copilot TIA (Standard, Preview, managed service).**
  - Generates SCL from descriptions, creates test cases for SCL blocks, documents and explains code. LAD is "coming soon".
  - Siemens-hosted cloud ("Siemens provides the required AI services and cloud infrastructure").
  - Seat licence with up to 3 user assignments; 600 chat requests and 2,000 document pages per seat per month. No price shown. No F-block statement [S29].
- **MR / CRA.** Siemens publishes an MR cybersecurity whitepaper (not analysed here).
- **Safety-impact capability: No (partial building blocks).**
  - Localises changed F-blocks and signatures, and prints the standard tags read by the safety program.
  - Explicitly leaves impact analysis to the user [S28].

### 2.9 Rockwell Automation: FactoryTalk Design Studio + Copilot, AssetCentre, Studio 5000 / GuardLogix

All Rockwell pages returned 403, so everything in this section is **UNVERIFIED (snippet)**.

- **FactoryTalk Design Studio (cloud SaaS).**
  - Version 2.04 reportedly allows building and validating SIL2/PLd and SIL3/PLe safety systems in the cloud (GuardLogix 5380S, ControlLogix 5580S/5590) [S34].
  - Copilot generates and explains code, but per the docs "can explain, but cannot modify, safety-related PLC code and device configuration" [S33].
- **FactoryTalk AssetCentre 16.00.**
  - ControlLogix "Change Detect" polls the controller change log (≤100 entries) for v20+ controllers. Described as "not as detailed as Disaster Recovery compare report" [S35].
  - V15 added support for Siemens TIA Portal V19 controllers (snippet).
  - Archive Management-of-Change approval workflows (21 CFR Part 11 guidance) (snippet).
  - No link to the safety signature found.
- **GuardLogix safety signature.**
  - A signature is needed for SIL2/PLd and SIL3/PLe operation. Rockwell recommends storing it separately for audits [S37].
  - Comparing original vs. updated "Safety Signature reports" shows "which elements changed" for auditing [S36].
- **Safety-impact capability: No** (none found). Localisation only.

### 2.10 Functional-safety tool vendors (do any parse PLC code?)

- **Pilz.**
  - MYZEL Lifecycle Platform (Hannover Messe article, 2026-08-17): compliance dashboard; stores risk assessments, declarations and training records; "audit log … records every action in the system"; aimed at continuous MR compliance [S38]. It does **not** parse PLC code (none stated).
  - PNOZmulti Configurator 11.6 can store PNOZmulti 2 projects in the MYZEL cloud [S39, UNVERIFIED (snippet)].
  - PAS4000 failsafe comparison export includes multi-program differences [snippet, UNVERIFIED].
  - These are configuration and compare tools for Pilz's own controllers only.
- **SICK Safety Designer / Flexi Soft.** Overall, safety, standard and verification checksums, plus "Project comparison" of device vs. software configuration [S40, UNVERIFIED (snippet)]. Own hardware only. No impact analysis.
- **IFA SOFTEMA 1.5.1** (Nov 2026, freeware). Implements the IFA matrix method tables for specifying, validating and documenting safety-related application software (ISO 13849). **Does not read PLC code** [S41].
- **IFA SISTEMA.** Not re-checked in this pass. Generally known as a PL calculation tool (UNVERIFIED here).
- **IBF Safexpert.** IBF publishes on prEN 50742 and states Safexpert 9.1 supports the MR [S43, UNVERIFIED (snippet)]. No code parsing found.
- **WEKA.** The fetched page is an MR cybersecurity guide promoting e-learning and a checklist. WEKA Manager CE appears only in the footer. No code analysis [S44].
- **CE-CON.** Nothing found.
- **TÜV tools.** No code-level change-impact tool found.
- **DGUV Test GS-IFA-M25** (test principles for protection against corruption, based on EN 50742; news 2026-08-31) [S42]. This is a test procedure, not software. It is relevant as the likely evidence target.
- **Conclusion:** no functional-safety tool vendor parses PLC code for change impact.

### 2.11 Other automation and DevOps players

- **Software Defined Automation (SDA), Munich/Garching.**
  - Cloud-centric "Industrial DevOps" platform: PLC version control, backup, remote access, NIS2 [S50].
  - 2026 additions (Automate 2026): "AI Difference Explanation" (summaries of what changed, "why", and "what impact they may have on system behavior"), multi-vendor code generation, PLC firmware vulnerability management, Sinumerik backup [S48, UNVERIFIED (snippet)].
  - Funding: €10.2M / US$10M seed led by Insight Partners [S49, UNVERIFIED (snippet)].
  - On-prem: not found.
  - **Safety-impact: No.** The AI narrative is not a safety-function trace.
- **Beckhoff TE1200 TwinCAT 3 PLC Static Analysis.** Coding rules, naming conventions and metrics [S53, UNVERIFIED (snippet)]. No TwinSAFE impact feature found.
- **Phoenix Contact PLCnext Engineer, B&R.** Not researched in depth (time-boxed). No relevant feature surfaced in the searches.
- **Cybus, Litmus.** IIoT data connectivity. Not relevant to code analysis (not researched further).
- **TIA MCP (GitHub "Tomoash/tia-portal-mcp").**
  - Commercial local MCP server (V17–V21.1, about 488–524 tools) letting AI agents drive TIA via Openness.
  - Includes F-signature/safety-report tools, an "F-program review" ("An aid, not a validation"), and Safety Validation Assistant tools.
  - PRO €295 per computer per year [S52].
  - This is a signal that **low-cost AI + Openness entrants can appear quickly**.
- **Academic.** TUM AIS "CHANGE aPS" (DFG; KIT; teamtechnik) works on change tracking, regression verification and reduced re-certification effort for PLC software [S51]. This is prior art and a possible spin-off risk or partner.

### 2.12 OT security vendors (logic-change detection)

- **Nozomi Guardian.** Datasheet claims detection of "Configurations · Downloads · Controller logic changes · Edits to PLC projects" [S45, UNVERIFIED (snippet)].
- **Dragos Platform.** "Configuration change" is one of four detection types; it reads the PLC key state via CIP [S46, UNVERIFIED (snippet)].
- **Claroty xDome.** Datasheet: "streamline asset and change management". No code-diff detail found [S47, UNVERIFIED (snippet)].
- **TXOne.** Nothing found.
- **Capability:** they detect the *event* (download, mode change, logic change) at network level. No safety-function semantics. **Safety-impact: No.**

---

## 3. Feature matrix

Legend: "Yes [Sn]" = stated on the cited source (vendor claim unless noted). "No found" = searched or read the source and found no such capability. "UNVERIFIED" = snippet-only or not checkable. "Partial" = a restricted form.

| Player | Version control / backup | Multi-vendor | Semantic / graphical diff | Static rule checks | Safety-program awareness (F-blocks / safety task) | Safety-impact analysis through standard code | Audit trail / tracing log | Signed release / evidence pack | SBOM / VEX | On-prem / air-gapped | AI features |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Copia (Source Control, DeviceLink, AI, Actions) | Yes [S3] | Yes [S3] | Yes (compare/merge views) [S3] | Partial: user-defined checks via Actions [S7, S8 UNVERIFIED] | Partial: renders non-protected TIA safety blocks [S6] | No found | Partial: "auditability" claim [S3] | No found | No found | Partial: self-hosted on request; air-gapped announced [S2] | Yes: docs, diff summaries, code gen [S4, S5] |
| AMDT octoplant | Yes [S10, S13] | Yes (340+ device types) [S13] | Yes (graphical compare) [S15] | No found | No found | No found | Yes (audit-trail reports) [S15] | No found | No found (octovision does CVE matching [S13]) | Yes, on-prem server/agents [S14 UNVERIFIED] | No found (only "data foundation for AI" tagline [S13]) |
| CodeShuttle (IGRF) | Yes (Git) [S16] | No (TIA only) [S16] | Yes (network-by-network LAD/FBD/STL/SCL/GRAPH) [S16] | No found | Yes: F-blocks from V19; F-collective signature checked (V21) [S16, S17] | No found | Partial: commit history with author/time [S17] | No found | No found | Yes (local; optional self-hosted Git) [S16] | Partial: auto-suggested commit text [S16] |
| IndustrialFlow (Comquent) | Yes (Git + Jenkins) [S18, S19] | Yes (TIA, CODESYS, TwinCAT, Studio 5000) [S18] | No found | UNVERIFIED (pipeline stages; not specified) | Partial: four-eyes mandatory for safety CPU [S18] | No found | Yes [S18, S19] | Yes (PDF + ZIP + hash manifest, signing) [S18] | Yes (CycloneDX/SPDX + VEX) [S18] | Yes ("ohne Verbindung nach außen") [S18] | Yes (build analysis, MR risk rating; local Ollama or Claude API) [S18] |
| ce-copilot | No | n/a | No | No | No ("no review of your control software") [S21] | No [S21] | UNVERIFIED | Partial: §1.1.9 export box / test checklist [S21] | No found | UNVERIFIED (likely SaaS) | Yes (AI hazard suggestions) [S21] |
| Schneider ECE Verification (ex-Itris PLC Checker) | No found | Yes [S24 UNVERIFIED] | No found | Yes [S23, S24] | No found | No found | No found | No found | No found | UNVERIFIED (desktop licence) | No found |
| CODESYS Static Analysis / PDE | Yes (Git/SVN in PDE) [S26] | No (CODESYS-based only) | UNVERIFIED | Yes (>100 rules) [S25] | No found (no SIL2 rules mentioned) [S25] | No found | No found | No found | No found | Yes (desktop) [S26] | Partial: MCP Server in PDE [S26] |
| Siemens TIA Portal V21 / STEP 7 Safety V21.1 | Partial: VCI / SIMATIC SD [S28, S31] | No (Siemens only) | Yes (compare editor incl. F-blocks) [S28] | No found (in base TIA) | Yes (signatures, F-block filters, safety summary) [S28] | **No: manual "impact analysis" by user** [S28 §11.10]; lists standard tags read by safety program [S28 §8.2] | Yes (F-change history, security logging, V21 change log) [S28; S31] | Partial: printable compare result + safety summary with collective signature [S28] | No found | Yes (desktop) | See Copilot row |
| Siemens TIA Portal Test Suite | No | No | No | Yes (Style Guide) [S32 UNVERIFIED] | UNVERIFIED | No found | No found | No found | No found | Yes (desktop) | No found |
| Siemens Engineering Copilot TIA | No | No | No found | No found | No found (no F-block statement) [S29] | No found | No found | No found | No found | No (Siemens cloud managed service) [S29] | Yes (SCL gen, tests, docs) [S29] |
| Siemens Safety Validation Assistant (TIA V20/V21) | No | No | No | No | Yes (safety functions, sensor→actuator validation) [S30] | No found | Partial: test documentation [S30] | Partial: acceptance-test documentation [S30] | No found | Yes (in TIA) | No found |
| Rockwell FactoryTalk Design Studio + Copilot | UNVERIFIED | No (Logix) | UNVERIFIED | UNVERIFIED | Yes: safety projects in cloud [S34 UNVERIFIED] | No found | UNVERIFIED | No found | No found | No (cloud SaaS) [S34 UNVERIFIED] | Yes: Copilot explains but cannot modify safety code [S33 UNVERIFIED] |
| Rockwell FactoryTalk AssetCentre | Yes [S35 UNVERIFIED] | Partial: incl. TIA V19 support (snippet) | Partial: DR compare reports [S35 UNVERIFIED] | No found | No found | No found | Yes (change detect, MoC workflows) [S35 UNVERIFIED] | No found | No found | Yes (on-prem SQL Server) (snippet, UNVERIFIED) | No found |
| Rockwell Studio 5000 / GuardLogix safety signature | No | No | Partial: signature report compare [S36 UNVERIFIED] | No found | Yes (safety signature) [S36, S37 UNVERIFIED] | No found | Partial: archived signature reports [S36 UNVERIFIED] | No found | No found | Yes (desktop) | No found |
| Pilz (PAS4000, PNOZmulti, MYZEL) | Partial: project storage in MYZEL cloud [S39 UNVERIFIED] | No (Pilz) | Partial: failsafe comparison export (snippet, UNVERIFIED) | No found | Yes (own safety controllers) | No found | Yes (MYZEL audit log) [S38] | No found | No found | Partial: MYZEL is cloud [S39 UNVERIFIED] | No found |
| SICK Safety Designer | No found | No (SICK) | Partial: project comparison device vs software [S40 UNVERIFIED] | No found | Yes (safety/verification checksums) [S40 UNVERIFIED] | No found | No found | Partial: verification report [S40 UNVERIFIED] | No found | Yes (desktop) | No found |
| IFA SOFTEMA | No | n/a | No | No | Yes (spec/validation tables, matrix method) [S41] | No (does not read code) [S41] | No | Partial: generated documents [S41] | No | Yes (Windows desktop) [S41] | No |
| Safexpert / WEKA / CE-CON | No | n/a | No | No | No found | No found | UNVERIFIED | Partial: CE docs (risk level) [S43, S44] | No found | UNVERIFIED | UNVERIFIED |
| SDA | Yes [S48 UNVERIFIED, S50] | Yes [S48 UNVERIFIED] | Yes (AI Difference Explanation) [S48 UNVERIFIED] | No found | No found | No found ("impact on system behavior" is AI narrative) [S48 UNVERIFIED] | UNVERIFIED | No found | No found | No found (cloud-centric) | Yes [S48 UNVERIFIED] |
| OT security (Nozomi / Dragos / Claroty) | No | Yes (network protocols) | No | No | No found | No found | Partial: change/download events [S45, S46 UNVERIFIED] | No | No | Yes (appliances) (UNVERIFIED) | UNVERIFIED |
| TIA MCP (Tomoash) | Partial: backup/rollback of writes [S52] | No (TIA) | No found | No found | Yes (F-signature, F-program review, SVA tools) [S52] | No found ("An aid, not a validation") [S52] | Yes (writes logged) [S52] | No found | No found | Yes (local Windows) [S52] | Yes (MCP for AI agents) [S52] |

**Column "Safety-impact analysis through standard code": no "Yes" in any row.**

---

## 4. Threats: who could build this fastest

1. **Siemens (highest).**
   - Assets: native access to the safety program, all signature types, the "Compare only F-blocks relevant for certification" filter, and the safety-summary list of standard tags read by the safety program [S28].
   - Also: a safety-function model in the Safety Validation Assistant [S30], a reportedly T2-qualified tool chain and new V21 change log [S31], and an AI Copilot [S29].
   - Connecting "safety function → F-I/O → F-blocks → standard tags → upstream standard logic" is an incremental step for them.
   - Mitigation: Siemens is single-vendor, ships on a yearly TIA release cadence, and is cautious about safety claims. Its own manual puts impact analysis on the user [S28].
2. **Copia.**
   - Well funded (USD 55M total) [S2], with multi-vendor parsers and renderers already built [S3, S6].
   - Has an AI diff summariser [S4] and a check/workflow engine [S7], and is moving to customer-managed / air-gapped deployment [S2].
   - US cyber-resilience focus today, with no MR positioning found [S1].
   - Could add "safety-relevant change" tagging quickly. True cross-standard-code slicing needs dataflow semantics they have not shown.
3. **Comquent IndustrialFlow.** Already has the regulatory story (MR 1.1.9 + CRA + SBOM/VEX + four-eyes + evidence packs) and on-prem AI [S18]. It is missing the analysis engine. Small company (UNVERIFIED size), so it is more likely to be a partner or reseller than a fast builder.
4. **SDA.** AI "impact" narratives on diffs [S48 UNVERIFIED], but cloud-centric with no MR positioning.
5. **AMDT (Hg-owned).** Biggest installed base in EU manufacturing for backup and versioning (2,500+ customers claimed [S56 UNVERIFIED]). Could acquire or partner rather than build. Its product messaging is NIS2/IEC 62443, not MR [S13].
6. **Low-cost Openness/MCP tool makers** (e.g. TIA MCP, CodeShuttle). They can bolt LLM-based "F-program review" onto Openness quickly [S52, S16], but without formal slicing or tool qualification.
7. **Rockwell.** Has a Copilot and safety in cloud Design Studio [S33, S34 UNVERIFIED]. It is Logix-only, cloud-first, and its Copilot is explicitly hands-off on safety code.

---

## 5. Open questions

1. Siemens V21 release notes: confirm the "engineering change log", Safety Validation Assistant "T2" qualification and new Openness F-functions directly from Siemens (the support page requires JavaScript; current data is from a third-party blog [S31]).
2. Does the Safety Validation Assistant link safety functions to specific F-I/O channels and F-blocks, and can that model be read via Openness? If yes, it is a data source for LogicProof and a sign Siemens could build the feature itself.
3. Rockwell: verify the Design Studio Copilot safety restriction, AssetCentre features, and whether Studio 5000 exposes safety-task dependencies (all pages were 403).
4. Copia: is self-hosted / air-gapped shipping today? Which vendors does Copia AI diff-summarisation cover in late 2026? Is GuardLogix safety-task diff supported?
5. octoplant: any SmartCompare support for F-blocks or GuardLogix safety tasks? Any MR whitepaper? (The auvesy-mdt.com compliance page returned 403.)
6. SDA: does "AI Difference Explanation" mention safety routines? Is there any on-prem option?
7. Tool qualification: what classification (IEC 61508-3 T1/T2/T3, ISO 13849 / IEC 62061 equivalent) would a safety-impact analyser need? Siemens warns that external tools on safety data must meet IEC 61508-3 offline-tool requirements [S28]. Will notified bodies or DGUV (GS-IFA-M25 [S42]) accept tool output as evidence?
8. Schneider ECE Verification: current rule count and whether safety-specific rule sets exist.
9. Whether the harmonised EN 50742 (protection against corruption) will demand change-impact evidence explicitly. Status of prEN 50742 publication [S43 UNVERIFIED].
10. Pricing data points still missing: octoplant, Copia, IndustrialFlow, SDA. All are "contact sales".

---

## 6. Implications for LogicProof

1. **The core wedge is open.**
   - No product found answers "which safety functions does this change touch, including via standard code?"
   - Siemens' own manual makes the user do exactly this step ("impact analysis … can also be safety-related project data that has not been changed") [S28 §11.10].
   - Siemens also only *lists* standard tags consumed by the safety program, without upstream tracing [S28 §8.2].
   - LogicProof should quote this gap directly in sales material.
2. **Do not compete on backup or version control.** Copia, octoplant, CodeShuttle and SDA own that. Integrate instead:
   - accept their Git repos and exports as input
   - ship as a Copia Actions check [S7, S8]
   - ship as a Jenkins stage for IndustrialFlow [S18]
   - ship as a TIA workflow add-in that runs before safety compile, which Siemens prints into the safety summary [S28]
3. **The evidence and CRA half is contested.** IndustrialFlow already claims SBOM/VEX, signed packages, four-eyes release and an MR 1.1.9 mapping [S18]. LogicProof's evidence pack must be differentiated by **safety-function-level traceability** (change → affected safety functions → required re-validation tests → acceptance record), not by generic audit trails.
4. **Map to the Siemens acceptance workflow.** Use the collective F-SW/HW signatures, "F-blocks relevant for certification", the standard-tag list from the safety summary, and reference-project vs. project-to-accept [S28]. Then extend it to standard-code slicing and safety-function mapping, possibly fed from Safety Validation Assistant definitions.
5. **Plan for tool qualification early.** Siemens qualifies its SVA as "T2" (reported) [S31] and warns about IEC 61508-3 offline tool requirements [S28]. LogicProof should be positioned as a *verification support tool* (output reviewed by a human, T2-style), never as an automatic acceptance.
6. **On-prem, air-gapped and local AI is table stakes.** CodeShuttle, IndustrialFlow and octoplant are already on-prem [S16, S18, S14]. Copia is moving there [S2]. Siemens' Copilot is cloud-only [S29], which is a differentiator against Siemens for EU machine builders.
7. **Messaging.** Lead with MR Annex III §1.2.1/§1.1.9 *and* the acceptance-of-changes burden in IEC 61508/ISO 13849 practice. CodeShuttle's MR page shows that small vendors are already using the 2027 deadline [S17]. Use the correct date (20 January 2027) [S42].
8. **Partnership targets:** Comquent (evidence pipeline), AMDT (installed base, Hg-owned), CE-software vendors (ce-copilot, Safexpert) as consumers of a "§1.1.9/§1.2.1 software evidence" export, and Pilz MYZEL (compliance dashboard) [S38].

---

## 7. Sources (all accessed 2026-12-15)

- [S1] Copia blog, news & announcements tag. https://copia.io/blog/tag/news-and-announcements/. Accessed 2026-12-15 (fetched)
- [S2] Copia, "Copia Raises $26M…" (funding release). https://copia.io/?p=3450. Accessed 2026-12-15 (fetched)
- [S3] Copia pricing page. https://copia.io/pricing/. Accessed 2026-12-15 (fetched; self-hosted "contact us" line seen only in search snippet)
- [S4] Control.com, "Copia Adds Generative AI to DeviceLink…" (2025-11-01). https://control.com/news/copia-automation-adds-copia-ai-generative-ai-to-devicelink-for-code-visibility/. Accessed 2026-12-15 (fetched)
- [S5] Copia AI page. https://copia.io/copia-copilot. Accessed 2026-12-15 (fetched)
- [S6] Copia Help, "Does Copia render safety blocks in TIA Portal". https://help.copia.io/knowledge/does-copia-render-safety-blocks-in-tia-portal. Accessed 2026-12-15 (fetched)
- [S7] PR Newswire, "Copia Automation Launches Copia Actions…" (2026-05-26). https://prnewswire.com/news-releases/copia-automation-launches-copia-actions-the-first-configurable-workflow-engine-purpose-built-for-industrial-code-302780782.html. Accessed 2026-12-15 (fetched)
- [S8] Copia docs, Actions workflows. https://docs.copia.io/docs/actions/workflows. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S9] Siemens ecosystem page, AUVESY-MDT (NL). https://www.siemens.com/nl-nl/ecosystem/auvesy-mdt/. Accessed 2026-12-15 (fetched)
- [S10] Siemens Xcelerator Marketplace, AUVESY-MDT octoplant (US). https://www.siemens.com/en-us/products/auvesy-mdt-octoplant/. Accessed 2026-12-15 (fetched)
- [S11] HgCapital Trust portfolio. https://www.hgcapitaltrust.com/portfolio. Accessed 2026-12-15 (fetched)
- [S12] Industrial Production Worldwide, "Auvesy and MDT Software join forces…" (2022-01-14). https://www.industrial-production-worldwide.com/news/auvesy-and-mdt-software-join-forces-to-form-auvesy-mdt. Accessed 2026-12-15 (fetched)
- [S13] AMDT homepage. https://amdt.com/en/. Accessed 2026-12-15 (fetched)
- [S14] AMDT knowledge base, "KB-127445: About octoplant" (and server KB pages). https://infinity.auvesy-mdt.com/?p=127445. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S15] octoplant brochure (DE), via Novotek. https://novotek.com/ch/wp-content/uploads/sites/3/octoplant_broschuere_DE.pdf. Accessed 2026-12-15 (fetched; text extracted)
- [S16] CodeShuttle homepage (IGRF mbH). https://codeshuttle.de. Accessed 2026-12-15 (fetched)
- [S17] CodeShuttle, "Maschinenverordnung 2027: Ist Ihre SPS-Software bereit?". https://codeshuttle.de/maschinenverordnung. Accessed 2026-12-15 (fetched)
- [S18] Comquent, IndustrialFlow product page. https://comquent.de/produkte/industrialflow. Accessed 2026-12-15 (fetched)
- [S19] Comquent, "SPS-Tests mit PLCSim Advanced" (machine builder use case). https://comquent.de/anwendungsfaelle/maschinenbau-sps. Accessed 2026-12-15 (fetched)
- [S20] Comquent, Leistungen. https://comquent.de/leistungen. Accessed 2026-12-15 (fetched)
- [S21] CE-Copilot, "Protection Against Corruption in Machinery (1.1.9)". https://www.ce-copilot.de/en/guides/protection-against-corruption. Accessed 2026-12-15 (fetched)
- [S22] Controls Drives Automation, "Schneider acquires Itris Automation Square". https://www.controlsdrivesautomation.com/Schneider-acquires-Itris-Automation-Square. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S23] Schneider Electric UK, product CEGVADY50P (ECE verification & documentation, 1-yr, 50 programs). https://www.se.com/uk/en/product/CEGVADY50P/license-ecostruxure-control-engineering-verification-and-documentation-1-year-subscription-50-program/. Accessed 2026-12-15 (fetched)
- [S24] Schneider Electric Community, "EcoStruxure Control Engineering – Verification". https://community.se.com/t5/c-krefy84679/EcoStruxure™+Control+Engineering+-+Verification/pd-p/ecostruxure-control-engineering---verification. Accessed 2026-12-15 (403; UNVERIFIED, snippet only)
- [S25] CODESYS Store, CODESYS Static Analysis. https://store.codesys.com/codesys-static-analysis.html. Accessed 2026-12-15 (fetched)
- [S26] CODESYS US Store, Professional Developer Edition. https://us.store.codesys.com/engineering/professional-developer-edition.html. Accessed 2026-12-15 (fetched)
- [S27] CODESYS Store (EU), Professional Developer Edition. https://store.codesys.com/en/engineering/professional-developer-edition.html. Accessed 2026-12-15 (fetched)
- [S28] Siemens, "SIMATIC Safety V21.1 – Configuring and Programming", Programming and Operating Manual 11/2026, A5E02714440-AS. https://support.industry.siemens.com/dl/files/126/54110126/att_915537/v7/ProgFAILenUS_en-US.pdf. Accessed 2026-12-15 (fetched; text extracted; §§1.2, 8.2, 10.5, 10.8, 10.9, 11.9, 11.10)
- [S29] Siemens, Engineering Copilot TIA Standard (Preview). https://www.siemens.com/en-us/products/tia-portal/engineering-copilot-tia-standard-preview. Accessed 2026-12-15 (fetched)
- [S30] Siemens webinar page, "Safety Evaluation & Validation" (2026-03-19). https://resources.sw.siemens.com/en-GB/safety-evaluation-validation-webinar/. Accessed 2026-12-15 (fetched)
- [S31] Althera (third-party blog), "TIA Portal V21: verified new features…". https://althera.it/en/blog/tia-portal-v21-novita. Accessed 2026-12-15 (fetched; third-party claims)
- [S32] Siemens, TIA Portal Test Suite online help PDF. https://cache.industry.siemens.com/dl/files/229/109825229/att_1157426/v2/TestSuiteOLH_enUS_en-US.pdf. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S33] Rockwell, FactoryTalk Design Studio Copilot docs. https://www.rockwellautomation.com/en-ca/docs/factorytalk-design-studio/current/contents-ditamap/getting-started/factorytalk-design-studio-copilot.html. Accessed 2026-12-15 (403; UNVERIFIED, snippet only)
- [S34] Rockwell, FactoryTalk Design Studio product page. https://www.rockwellautomation.com/en-hu/products/software/factorytalk/design-studio.html. Accessed 2026-12-15 (403; UNVERIFIED, snippet only)
- [S35] Rockwell, FactoryTalk AssetCentre 16.00 "ControlLogix Change Detect". https://www.rockwellautomation.com/en-hu/docs/factorytalk-assetcentre/16-00-00/ftacmainen-ditamap/welcome-to-factorytalk-assetcentre/ftac-disaster-recov-capability/controllogix-change-detect.html. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S36] Rockwell, GuardLogix 5580 / Compact GuardLogix 5580 safety reference manual (1756-RM012). https://www.rockwellautomation.com/en-pl/docs/technical/logix5000/_online/1756-rm012/guardlogix-5580-and-compact-guardlogix-5580-safety.html. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S37] Rockwell, ControlLogix 5590 "Requirements for System Integrity". https://www.rockwellautomation.com/en-us/docs/technical/logix5000/_online/1756-um900/controllogix-5590-controller-user-manual-ditamap/develop-secure-applications/requirements-for-system-integrity.html. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S38] Hannover Messe news, "Compliance in Real Time at All Times" (Pilz MYZEL, 2026-08-17). https://www.hannovermesse.de/en/news/news-articles/compliance-in-real-time-at-all-times. Accessed 2026-12-15 (fetched)
- [S39] Pilz, PNOZmulti Configurator versions and updates. https://www.pilz.com/en-BE/products/small-controllers/software/pnozmulti-tools/pnozmulti-configurator-updates. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S40] SICK Flexi Compact manual (via manualshive) / Safety Designer docs. https://manualshive.com/en/manual/sick/flexi-compact/1264303?page=114. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S41] DGUV/IFA, Software-Assistent SOFTEMA. https://dguv.de/ifa/praxishilfen/praxishilfen-maschinenschutz/software-softema/index.jsp. Accessed 2026-12-15 (fetched)
- [S42] DGUV Test, "DGUV Test prüft Schutz gegen Korrumpierung nach EU-Maschinenverordnung" (2026-08-31). https://dguv.de/dguv-test;jsessionid=5unyb0z1mnt80fakw-ut8xdgvpfjdfhvdorcjghuay-23uyfaw2q!2050120188/aktuelles/2026/2026_details_710401.jsp (exact URL fetched; session-id in path). Accessed 2026-12-15 (fetched)
- [S43] IBF Solutions, "Neue Norm prEN 50742 Schutz gegen Korrumpierung". https://www.ibf-solutions.com/fachbeitraege/neue-norm-pren-50742-schutz-gegen-korrumpierung. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S44] WEKA, "Cybersecurity für Maschinen und Anlagen…". https://www.weka.de/produktsicherheit/cybersecurity-maschinen-anlagen-ot-it-sicherheit/. Accessed 2026-12-15 (fetched)
- [S45] Nozomi Networks SCADAguardian datasheet (SlideShare). https://www.slideshare.net/NozomiNetworks/nozomi-networks-scadaguardian-datasheet. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S46] Dragos, "Four types of threat detection" whitepaper. https://dragos.brightspotcdn.com/3e/f8/aefcee7f41b6b19a02b410ac5722/four-types-threat-detection-whitepaper-09-25.pdf. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S47] Claroty xDome datasheet. https://Claroty.com/resources/datasheets/claroty-xdome. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S48] Automate.org, "Software Defined Automation brings multi-vendor AI-powered engineering code analysis and integrated PLC vulnerability management to Automate 2026". https://www.automate.org/news/software-defined-automation-brings-multi-vendor-ai-powered-engineering-code-analysis-and-integrated-plc-vulnerability-management-to-automate-2026-software-defined-automation. Accessed 2026-12-15 (403; UNVERIFIED, snippet only)
- [S49] Munich Startup, "Software Defined Automation raises €10.2 million". https://www.munich-startup.de/en/news/software-defined-automation-raises-e10-2-million. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S50] SDA FAQ. https://www.softwaredefinedautomation.io/faq/. Accessed 2026-12-15 (fetched)
- [S51] TUM AIS, CHANGE aPS project. https://mec.ed.tum.de/en/ais/research/current-research-projects/change-aps. Accessed 2026-12-15 (fetched)
- [S52] GitHub, Tomoash/tia-portal-mcp. https://github.com/Tomoash/tia-portal-mcp. Accessed 2026-12-15 (fetched)
- [S53] Beckhoff, TE1200 TwinCAT 3 PLC Static Analysis. https://www.beckhoff.com/te1200. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S56] Hg, "Hg invests in MDT". https://hgcapital.com/insights/hg-invests-in-mdt. Accessed 2026-12-15 (UNVERIFIED, snippet only)
- [S58] Company directories on Comquent (village.ai / aeroleads). https://village.ai/company/comquent ; https://aeroleads.com/c/comquent. Accessed 2026-12-15 (UNVERIFIED, directory snippets)

(S54, S55, S57 intentionally unused.)

---

## Addendum (2026-12-15): open-source INTERLOCK

Found by the analysis-techniques research (see `03-analysis-techniques.md`) and confirmed by a lead fetch of https://github.com/het-P301204/interlock (accessed 2026-12-15):

- **What it is:** a "PLC Safety Logic Integrity & Impact Analyzer" under Apache-2.0. It takes a baseline Rockwell L5X, a proposed L5X and a JSON safety manifest (`plant.safety.json`) that declares safety functions. It compares the firing conditions of each declared protective output and alarm symbolically, flags new inhibit terms, and traces AOI reuse to call sites. It has a browser UI, REST API and CLI, and reads exports only.
- **Limitations stated in its README:** Rockwell L5X only (PLCopen, TIA and Schneider are "planned"). ST, FBD and SFC are parsed structurally but not interpreted. Ladder is the only language analysed semantically. Per a model-extracted summary (approximate): single-scan model, no task interleaving, synthetic fixtures only, "a review aid, not a safety verification tool".
- **Maturity:** 1 star, 22 commits. It looks like an early single-author project.
- **Implication:** It is the **first artefact found that does safety-function-level impact analysis of PLC changes**. That changes the summary above from "nobody does this" to **"no commercial product does this; one early open-source prototype (Rockwell-only) does"**. It validates the concept, shows the idea is easy to copy at prototype level, and confirms that the moat must come from multi-vendor depth (SimaticML LAD/FBD, ST semantics), scan and task modelling, evidence and workflow, and validation on real projects, not from the idea itself.

---

## Update 2026-12-15 (gap-closing pass)

Scope: gap 2 (Rockwell Design Studio Copilot and AssetCentre) and gap 5 (Siemens TIA Portal V21: Safety Validation Assistant, engineering change log, Openness F-signature API). All sources accessed 2026-12-15; numbered G1–G10 (this section only).

Key access note: **Siemens' official documentation portal `docs.tia.siemens.cloud` loads for automated fetches.** Several V21 claims that rested on the third-party althera.it summary [S31] are now confirmed from Siemens' own text. The V21 Openness API reference pages on the same portal returned **HTTP 401**, so the API-level details below come from the V20 reference. Rockwell pages still return 403, so the Rockwell items are snippets only.

### Siemens TIA Portal V21 (gap 5)

**S1. Safety Validation Assistant (SVA): Siemens-confirmed V21 capabilities.** From "What's new in V21 → Engineering options → TIA Portal Safety Validation Assistant" [G1]:
- "Openness support for all tasks in TIA Portal Safety Validation Assistant, apart from test execution."
- "Exporting and importing activation tests via the TIA user interface"; test cases can likewise be exported and imported through the UI.
- "Signals used as "Reaction" can now be tested for an initial state."
- "Tool qualification as T2 tool."
- SIRIUS 3SK2 safety relay supported as a stand-alone evaluation device.

Further sources:
- The V21 Openness readme lists a dedicated assembly, **`Siemens.Engineering.SafetyValidation.dll`** for "TIA Portal Safety Validation Assistant", which depends only on `Siemens.Engineering.Base.dll` [G2].
- The V21 "System functions" page lists "Safety Validation Assistant for Safety Activation Tests" among the highlighted Openness API innovations [G3].
- Siemens' V20 notes (in the V21 docs): SVA "supports the validation of the safety-oriented control chain from the sensor to the actuator". The earlier Startdrive "Safety Activation Test" "is now released via the new, separate product "TIA Portal Safety Validation Assistant"", with "Automatic protocol creation" [G4].

**Is the SVA safety-function model readable via Openness? Partially answered.**
- Siemens states Openness covers all SVA tasks except test execution, and ships a dedicated assembly.
- **But** the API reference (V21) returned 401, so the object model was not seen. Specifically, it is unknown whether it exposes safety function → sensor / F-I/O / actuator links, or only activation tests and test cases.
- Siemens' own label for the API is "for Safety Activation Tests". That suggests the model is organised around **activation tests (sensor stimulus → expected reaction)**, not around F-block code. `UNVERIFIED`.
- Implication: SVA could plausibly be an **input** for LogicProof's safety-function list and for "which validation test to repeat". It is unlikely to give the code-level slice. Verify with a V21 install and the Openness API reference before relying on it.

**S2. Engineering change log: Siemens-confirmed.**
- "TIA Portal V21 enables logging of engineering changes" [G1].
- From the TIA Portal V21 Readme, "Notes on logging: Tracking changes" [G5]:
  - It is enabled under Options > Settings > General > Logging, "Log changes in the project", with an optional "Include user names in logs".
  - A log is created at each project save and contains only the changes since the previous save: additions, modifications, deletions and compilation information.
  - Each entry records object name, storage path, time stamp and (optionally) user name.
  - Logs are stored in the project under "Common data > Logs", with "Go to" links to the changed object.
  - Only object types listed in the readme are logged ("Objects not listed are not documented in the change log").
- The page says **nothing** about tamper protection, retention, export, Openness access, F-blocks specifically, or use for acceptance.
- Assessment:
  - It is an **in-project, per-save, optionally attributed engineering log**. It is a useful *input* (who and when, on the engineering side).
  - It is **not** machine-side intervention evidence under MR 1.1.9 §5 / 1.2.1(f), and not an impact analysis.
  - Whether F-blocks are among the supported objects: `UNVERIFIED` (the object list was not extracted).

**S3. Openness and F-signatures.**
- STEP 7 Safety V21 Openness additions (Siemens wording) [G1]:
  - "Openness: Readability of offline F-signatures.";
  - "Openness: F-capability activation and deactivation for the F-PLC.";
  - "Openness: Bulk set attributes for FI/O module parameters."
- V20 Openness reference, `SafetySignatureProvider` [G6]:
  - Obtained per `PlcBlock` via `GetService<SafetySignatureProvider>()`.
  - Returns a `SafetySignatureComposition` of `SafetySignature` objects (`Value` integer, `Type`, e.g. `SafetySignatureType.BlockOfflineSignature`).
  - A value of 0 means no or invalidated signature. A null provider is returned for non-F-blocks.
  - Siemens: "The signatures read out give a first indication about changes to F-blocks", and acceptance is referred to the "System acceptance" section of the Safety manual.
- V20 "F-related Openness" index [G7]: `SafetyModificationsPossible`, `UsernameForFChangeHistory`, `SafetySignatureProvider`, `SafetyAdministration` (offline-program password and login, runtime groups, safety settings including "Activation of F-change history"), and **`SafetyPrintout`**. The latter is described as: "The action `Print(...)` of the service `SafetyPrintout` is used to trigger the safety printout with the given parameters", for S7-1200/1500 F-CPUs.
- **Collective F-signature via Openness in V21: still `UNVERIFIED`.** Siemens says V21 makes "offline F-signatures" readable, but does not say whether this includes the collective F-signature or which API member provides it. Only the third-party MCP changelog ([33] in 02) names `ProgramSignatures` / collective types as V21-only. The V21 API reference returned 401. Check against the V21 Openness reference or an installed V21.
- New opportunity, to be checked legally:
  - Openness can trigger the vendor's **own safety printout** (`SafetyPrintout.Print`).
  - LogicProof could attach the vendor printout (which carries the collective signature) to its evidence pack, instead of computing acceptance data itself.
  - Siemens' restriction "must not … generate data for the acceptance" ([S28] §1.2 / 02 [3][4]) still applies. Whether *triggering* the vendor printout falls under it needs the lawyer and Siemens (add to `docs/legal/OPEN_QUESTIONS.md`).

**S4. TIA Portal Test Suite Advanced V21** adds an "Edit Test Suite data" functional authorisation: users without it can only run tests and rule sets and adjust their scope [G1]. There is still no safety-impact feature.

**Siemens threat assessment (update to §4).**
- Siemens now has, officially:
  - SVA with near-full Openness and T2 qualification;
  - a per-save engineering change log;
  - offline F-signatures via Openness;
  - a scriptable safety printout.
- No Siemens source found states a **code-level "changed blocks → affected safety functions → tests to repeat"** feature. The V21.1 manual still assigns the impact analysis to the user ([S28] §11.10).
- Threat level unchanged: high. The building blocks are now officially in place. The missing link is the code ↔ safety-function trace, which is exactly LogicProof's wedge.

### Rockwell (gap 2): snippets only, pages 403

**R1. FactoryTalk Design Studio Copilot.**
- Several regional copies of the official "FactoryTalk Design Studio Copilot" doc page (snippets) state that Copilot "can explain, but cannot modify, safety-related PLC code and device configuration". A quick-start copy says Copilot cannot modify safety-related content [G8].
- A "Project Access" setting (enabled by default) governs whether Copilot and the AI Agent can access and modify a project. Turning it off prevents insights and code generation [G8].
- Status: `UNVERIFIED (snippet)`, but consistent across copies. Unchanged verdict: Copilot is an explainer for safety code, not an impact analyser.

**R2. FactoryTalk AssetCentre 16.00 Change Detect** (snippets) [G9]:
- "FactoryTalk AssetCentre can monitor a v20 or higher ControlLogix asset for any changes by continuous polling of the controllers".
- Change detect works "by FactoryTalk AssetCentre monitoring the controller's change log". After a change, it waits a user-specified period and then generates a report of all changes in that window.
- No source links Change Detect to the GuardLogix safety signature.
- Rockwell 1756-UM900 (snippet) recommends: "record and store the safety signature in a separate location to verify its integrity during audits or when tampering is suspected" [G10].
- Status: `UNVERIFIED (snippet)`. The verdict stays "localisation / change event only; no safety-impact analysis".

### Feature-matrix corrections

| Row | Column | Was | Now |
|---|---|---|---|
| Siemens Safety Validation Assistant | Integrations/Openness | (not stated) | **Openness for all tasks except test execution; T2 tool** [G1] |
| Siemens TIA Portal V21 | Audit trail | "V21 change log [S31, third-party]" | **Confirmed by Siemens** (per-save project log, optional user names) [G1][G5] |
| Siemens TIA Portal V21 | Safety-aware | signatures | + Openness "Readability of offline F-signatures" (V21) [G1]; collective via Openness `UNVERIFIED` |
| Rockwell Design Studio Copilot | AI | "explains but cannot modify safety code [S33 UNVERIFIED]" | unchanged (snippet, multiple copies) |
| Rockwell AssetCentre | Change detection | "[S35 UNVERIFIED]" | unchanged (snippet): change-log polling, v20+ ControlLogix |

### Confidence (updates)

| Item | Previous | Now |
|---|---|---|
| SVA Openness + T2 | Low (third-party) | **High** (Siemens docs) |
| V21 engineering change log | Low (third-party) | **High** (Siemens readme) |
| Offline F-signatures via Openness (V21) | Low | **High** (Siemens what's-new); collective-signature scope **UNVERIFIED** |
| SVA safety-function model readable via Openness | UNVERIFIED | **Partially**: Openness exists; object model unseen (401) |
| Rockwell Copilot / AssetCentre | UNVERIFIED (snippet) | unchanged (snippet) |

### Sources (accessed 2026-12-15)

- G1. Siemens, TIA Portal V21 "What's new → Engineering options" (STEP 7 Safety V21, TIA Portal Safety Validation Assistant, Test Suite Advanced, Tracking changes): https://docs.tia.siemens.cloud/r/en-us/v21/what-s-new-in-tia-portal/what-s-new-in-v21/engineering-options
- G2. Siemens, "Major changes for long-term stability in TIA Portal Openness V21": https://docs.tia.siemens.cloud/r/en-us/v21/readme-tia-portal-openness/major-changes-for-long-term-stability-in-tia-portal-openness-v21
- G3. Siemens, TIA Portal V21 "What's new → System functions": https://docs.tia.siemens.cloud/r/en-us/v21/what-s-new-in-tia-portal/what-s-new-in-v21/system-functions
- G4. Siemens, "What's new in TIA Portal V20 → SINAMICS Startdrive" (in V21 docs): https://docs.tia.siemens.cloud/r/en-us/v21/what-s-new-in-tia-portal/changes-in-previous-versions-of-tia-portal/what-s-new-in-tia-portal-v20/sinamics-startdrive
- G5. Siemens, TIA Portal V21 Readme, "Notes on logging: Tracking changes": https://docs.tia.siemens.cloud/r/en-us/v21/tia-portal-readme/notes-on-logging-tracking-changes
- G6. Siemens, TIA Portal Openness V20 API, "SafetySignatureProvider": https://docs.tia.siemens.cloud/r/en-us/v20/tia-portal-openness-api-for-automation-of-engineering-workflows/tia-portal-openness-api/f-related-openness/safetysignatureprovider ; V21 F-related Openness page (HTTP 401): https://docs.tia.siemens.cloud/r/en-us/v21/tia-portal-openness-api-for-automation-of-engineering-workflows/tia-portal-openness-api/f-related-openness
- G7. Siemens, TIA Portal Openness V20 API, "SafetyPrintout" (incl. F-related Openness index): https://docs.tia.siemens.cloud/r/en-us/v20/tia-portal-openness-api-for-automation-of-engineering-workflows/tia-portal-openness-api/f-related-openness/safetyprintout
- G8. Rockwell, FactoryTalk Design Studio Copilot docs (403; snippets): https://www.rockwellautomation.com/en-ca/docs/factorytalk-design-studio/current/contents-ditamap/getting-started/factorytalk-design-studio-copilot.html ; https://www.rockwellautomation.com/en-gb/docs/factorytalk-design-studio/current/technical-content/ftds-qs001/web_ftds-qs001-ditamap/factorytalk-design-studio-overview/copilot.html ; "Enable Project Access": https://www.rockwellautomation.com/en-cz/docs/factorytalk-design-studio/current/contents-ditamap/getting-started/basic-concepts/ftds-copilot-project-access.html
- G9. Rockwell, FactoryTalk AssetCentre 16.00 "ControlLogix Change Detect" and web-client "Change Detect" (403; snippets): https://www.rockwellautomation.com/en-hu/docs/factorytalk-assetcentre/16-00-00/ftacmainen-ditamap/welcome-to-factorytalk-assetcentre/ftac-disaster-recov-capability/controllogix-change-detect.html ; https://www.rockwellautomation.com/en-us/docs/factorytalk-assetcentre/16-00-00/assetcentrewebhelp-ditamap/welcome-to--ftasc--web-client/tools/tools-change-detect.html
- G10. Rockwell 1756-UM900, "Requirements for System Integrity" (403; snippet): https://www.rockwellautomation.com/en-us/docs/technical/logix5000/_online/1756-um900/controllogix-5590-controller-user-manual-ditamap/develop-secure-applications/requirements-for-system-integrity.html
