# 09 — Gap-closing log (2026-12-15)

**Date:** 2026-12-15 · **Phase:** 0 (follow-up research pass) · **Inputs:** open questions and `UNVERIFIED` items in `00-SYNTHESIS.md`, `01-regulation.md`, `02-plc-formats.md`, `07-users-workflows.md`

All sources were accessed 2026-12-15. The detailed findings and numbered sources (G-prefix) are in the "Update 2026-12-15 (gap-closing pass)" sections appended to:
- `01-regulation.md`: gaps 1 and 4;
- `02-plc-formats.md`: gap 2, formats and SDK;
- `04-competition.md`: gap 2 (Copilot, AssetCentre) and gap 5;
- `07-users-workflows.md`: gap 2 (procedure) and gap 3.

Rules applied:
- No fabrication; anything unconfirmed is marked `UNVERIFIED`.
- Forum and social posts are labelled as signals.
- Sites that blocked automated access (403/401/refused) were **not** worked around with mirrors, caches or copies. They are listed as "blocked — needs manual review by the founder".

## Summary table

| # | Gap | Result | Reason / evidence | File |
|---|---|---|---|---|
| 1a | Commission Implementing Decision citing harmonised standards under (EU) 2023/1230 published? Which standards? | **Closed (answer: not published as of 15 Dec 2026)**. Which standards: **still open** | Commission page still "being prepared"; CELLAR list of all decisions adopted 15 Nov–15 Dec 2026 has none for machinery; secondary sources (IBF, KAN, machineryregulation.net, GlobalNorm) agree. Caveat: an adopted-but-unpublished act would not show | 01 U1 |
| 1b | Amendment postponing Annex III 1.1.9 / 1.2.1 adopted? | **Closed (answer: no)** | Consolidated text 27.7.2026 (M1 2024/2748, M2 2026/1744): Art. 54 still 20 Jan 2027. Omnibus IV final text (EP 24 Nov 2026; Council I/A note 4 Dec 2026) amends only digital/contact provisions; its "30 months" is for those provisions. New European Product Act proposal (COM(2026) 1184, 10 Dec 2026): no change to 1.1.9/1.2.1 found (keyword check) | 01 U2 |
| 1c | EN 50742:2026 in CENELEC catalogue, with dates? | **Closed** | CENELEC project 77624: "EN 50742:2026", Published, DOR 2026-11-13, DAV 2026-11-20, DOA 2027-05-31 (est.), DOP 2027-11-30, DOW 2029-11-30 (est.), "Citation expected for Directive 2023/1230". KAN confirms the final vote | 01 U3 |
| 1d | Corrigendum aligning DE 1.2.1(f) "bis zu fünf Jahre" with EN "for five years"? | **Closed (answer: no)** | All six corrigenda in CELLAR checked. The DE corrigendum of 1.4.2025 fixes 1.1.9 and 1.2.1 para 4(c), not (f). The DE corrigendum of 18.11.2026 touches Annex V only. The consolidated DE text still says "bis zu fünf Jahre". Side finding: the DE 1.1.9 text quoted in Phase 0 is pre-corrigendum | 01 U4 |
| 2a | Rockwell L5X safety markers | **Partially closed** | Exploded-L5X layout now verified from Rockwell's own MIT source code. Safety attributes still only "observed in public samples". Runtime Safety-object attributes (SafetySignatureExists, SafetyLockedState, SafetySignatureIDLong) from snippets. Rockwell docs 403: **blocked — manual review** | 02 R2–R3 |
| 2b | Export of safety-locked projects | **Still open** | No openly accessible source either way. Rockwell 1756-RM014 and Logix Designer help are 403: **blocked — manual review**. Hands-on export test recommended | 02 R4 |
| 2c | GuardLogix safety signature and modification / impact-analysis procedure | **Partially closed** | Consistent snippets across regional copies of 1756-RM012/RM015/UM543/UM900 ("revalidate all affected elements … as determined by the impact analysis"; signature excludes standard application; store signature separately for audits). Pages 403: **blocked — manual review** | 07 (Rockwell), 02 R5 |
| 2d | Logix Designer SDK licensing | **Partially closed** | Third-party Copia KB: Studio 5000 Professional/Service Edition (SDK included from v35), SDK ≥ 2.01, support contract, CodeMeter activation. Rockwell SCSA page and LDSDK-GR001 are 403: **blocked — manual review**. Redistribution and third-party invocation terms remain a legal question | 02 R6 |
| 2e | Design Studio Copilot safety-code restrictions | **Partially closed** (snippet-level, consistent) | Multiple regional snippets: Copilot "can explain, but cannot modify, safety-related PLC code and device configuration"; Project Access setting. Pages 403: **blocked — manual review** | 04 R1 |
| 2f | AssetCentre change detection | **Partially closed** (snippet-level) | Snippets: polls the controller change log of v20+ ControlLogix; report per user-defined window; no link to the safety signature found. Pages 403: **blocked — manual review** | 04 R2 |
| 3a | Reddit r/PLC threads | **Still open — blocked** | Search tool refuses reddit.com; direct fetch refused. **Blocked — manual review by the founder** | 07 |
| 3b | SPS-Forum ("F-Signatur geändert", "Abnahme Änderung Sicherheitsprogramm", "Rückwirkungsfreiheit") | **Partially closed** | Relevant thread titles and search-summary quotes found (signals P13–P15). Thread pages return 403: **blocked — manual review** (read in full, note dates) | 07 P13–P15 |
| 3c | Public LinkedIn articles | **Still open** | Only profile and post snippets (one F-signature migration signal, no URL confirmed). LinkedIn not fetchable: **manual review** | 07 P17 |
| 3d | 2025–2026 surveys on machine-builder readiness for MR 2027 | **Closed (answer: no MR-specific readiness survey found)** | Physical AI Safety (Sep 2026) states it "has not been measured". Nearest data: PwC Product Security Survey 2026 (CRA, n=100, 65 % machine building, 3 % fully compliant). Weak 2024 thesis figure (79 % "well prepared"). Interact Analysis (robots, ISO 10218) | 07 P18–P21 |
| 4a | ISO 13849-1:2023 7.4, 10.6.3, 10.9, modification | **Partially closed** | IBF mapping table (4.6.3 → 7.4; old clause 8 → clause 10; old clause 9 → clause 11). iTeh TOC page numbers. IFA Report 2/2017e §6.3.9 quotes on modification (2015 basis). Inference (`UNVERIFIED`): 10.9 is probably "validation of maintenance requirements" from ISO 13849-2, not a modification rule. Normative text not read; ANSI preview 403: **blocked**; buy the standard | 01 U5 |
| 4b | IEC 61508-3:2010 7.8.2 (impact analysis) | **Partially closed** | exida public assessment report lists 7.8.2.1, .5, .6 a–d, .7, .8 a–e, .9, .10 with near-verbatim headings, including 7.8.2.8(b) impact-analysis documentation and 7.8.2.10. 7.8.2.2–.4 not listed. ANSI-hosted IEC commented version 403: **blocked**; buy the standard | 01 U6 |
| 5a | Siemens V21 Safety Validation Assistant: capabilities; safety-function model readable via Openness? | **Mostly closed** | Siemens docs: "Openness support for all tasks … apart from test execution", "Tool qualification as T2 tool", activation-test/test-case export/import via UI, dedicated `Siemens.Engineering.SafetyValidation.dll`. Object model **not seen**: V21 Openness API reference returned 401. Whether it exposes SF ↔ F-I/O/code links is `UNVERIFIED` | 04 S1 |
| 5b | Siemens V21 "engineering change log" | **Closed** | Siemens readme: opt-in "Log changes in the project", per-save log of additions/modifications/deletions/compiles, optional user names, stored in project, only listed object types. Nothing on tamper protection, retention or acceptance use | 04 S2 |
| 5c | Openness collective F-signature API | **Partially closed** | Siemens V21: "Openness: Readability of offline F-signatures." V20 `SafetySignatureProvider` is per-block (`BlockOfflineSignature`). Whether V21 includes the **collective** signature (and the member name) is `UNVERIFIED` (V21 API page 401). New: Openness `SafetyPrintout.Print(...)` (V20) can trigger the vendor safety printout | 04 S3 |

**Tally (19 rows):**
- Closed: 6 (1a status, 1b, 1c, 1d, 3d, 5b).
- Mostly closed: 1 (5a).
- Partially closed: 9 (2a, 2c, 2d, 2e, 2f, 3b, 4a, 4b, 5c).
- Still open: 3 (2b, 3a, 3c), plus the "which standards" part of 1a.

## Blocked — needs manual review by the founder

| Item | URL(s) | What to look for |
|---|---|---|
| Rockwell manuals and help (all 403) | literature.rockwellautomation.com (1756-RM012, 1756-RM014, 1756-RM015, LDSDK-GR001); rockwellautomation.com/…/docs/… (Logix Designer v38 help, Design Studio, AssetCentre 16) | L5X `SafetyInfo` attributes; export behaviour when safety-locked/signed; SDK licence text; RM012 "Edit a Safety Application" full text; Copilot safety restrictions; Change Detect vs. safety signature |
| Rockwell Software and Cloud Services Agreement (403) | https://www.rockwellautomation.com/en-hu/company/about-us/legal-notices/software-cloud-services-agreement.html | Third-party automation, SDK use, reverse-engineering clauses (for the lawyer) |
| Reddit r/PLC (refused) | https://www.reddit.com/r/PLC/ | Threads on safety program changes, F-signature/safety signature, field changes, version-control pain, MR 2027 |
| SPS-Forum threads (403) | Thread URLs in `07` P13–P15 | Full text, dates, number of replies; confirm the quoted statements and their authors' roles |
| LinkedIn (login wall) | n/a | Functional-safety consultants' articles on MR 2027 and safety-software change management |
| PLCtalk (403) | https://www.plctalk.net/threads/cyber-security-question-about-safety-plc-programs.134891/ | Full thread |
| ISO 13849-1:2023 ANSI preview (403) | https://webstore.ansi.org/preview-pages/ISO/preview_ISO+13849-1-2023.pdf | Not needed if the standard is bought |
| IEC 61508 Commented Version (ANSI-hosted, 403) | https://share.ansi.org/Shared%20Documents/News%20and%20Publications/Other%20Documents/IEC%2061508%20Commented%20Version.pdf | Not needed if the standard is bought |
| Siemens V21 Openness API reference (401) | https://docs.tia.siemens.cloud/r/en-us/v21/tia-portal-openness-api-for-automation-of-engineering-workflows/tia-portal-openness-api/f-related-openness | Collective F-signature member; SafetyValidation object model (safety functions?) — or check on an installed V21 |
| EUR-Lex HTML (empty 202) | https://eur-lex.europa.eu/eli/reg/2023/1230 | Optional spot-check of the CELLAR-based results; weekly OJ check for the MR standards decision |

## Changes to Phase 0 conclusions

1. **Synthesis insight 3** ("no postponement adopted; medium confidence") → **high confidence**. The Omnibus IV "30 months" does not touch 1.1.9/1.2.1.
2. **Synthesis insight 6** ("EN 50742 most likely ratified") → **confirmed published** (CENELEC: DOR 13.11.2026, DAV 20.11.2026). Still **not OJ-cited**; no MR harmonised-standards decision exists yet.
3. **"What changed" table, 1.2.1(f)** → the DE "bis zu fünf Jahre" divergence is **confirmed still in force** (no corrigendum). Note also that the DE 1.1.9 quote in 01 is pre-corrigendum.
4. **Synthesis insight 8 / new idea 6 (Siemens SVA as input)** → SVA Openness support and T2 qualification are **Siemens-confirmed**. The SVA object model appears organised around activation tests; reading SF ↔ code links from it is still unverified. The V21 change log is confirmed but is an in-project engineering log, not machine-side evidence.
5. **Risk 10 (research blind spots)** → partly reduced (OJ check done; IEC 61508-3 7.8.2 structure known). Rockwell manuals, Reddit/LinkedIn and the ISO/IEC normative texts remain blind spots.
6. **New, for the evidence pack:** use IEC 61508-3 7.8.2.8 (a)–(e) / 7.8.2.9 as a record schema, alongside the GS-IFA-M25 T-IDs.
7. **New legal question:** may LogicProof trigger the vendor safety printout via Openness (`SafetyPrintout.Print`), given Siemens' "no acceptance data via Openness" restriction? Add to `docs/legal/OPEN_QUESTIONS.md`.

## Recommended next steps

1. Founder: one hour of manual review of the Rockwell items in the blocked table (RM012, RM014, SDK licence).
2. Recheck the OJ for the MR harmonised-standards decision weekly until GATE 1. The decision is expected but not yet published.
3. Buy ISO 13849-1:2023 and IEC 61508-3:2010 (or the 61508 commented version) to close 4a/4b.
4. On a V21 install: inspect `Siemens.Engineering.SafetyValidation` and the V21 F-signature Openness members (collective signature).
5. Add the "harmless signature change" question to the interview guide (see `07` update).
