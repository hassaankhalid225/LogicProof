# 00 — Phase 0 research synthesis

**Date:** 2026-12-15 · **Phase:** 0 (research) · **Next:** GATE 0 founder review

This synthesis draws on seven topic files. Every statement below is traceable to them, and they hold the sources, access dates and confidence levels.

| File | Topic |
|---|---|
| `01-regulation.md` | MR / CRA / EN 50742 / GS-IFA-M25 / ISO 13849 / IEC 62061 / IEC 61508-3 |
| `02-plc-formats.md` | Siemens (SimaticML, SIMATIC SD, AX), Rockwell L5X, CODESYS, TwinCAT, PLCopen |
| `03-analysis-techniques.md` | IEC 61131-3 semantics, research tools, slicing, diffing, formal methods |
| `04-competition.md` | ~30 products checked, feature matrix, threats |
| `05-oss-and-corpus.md` | Reusable parsers and licences, test-corpus candidates |
| `06-ip.md` | Preliminary patent scan (not legal advice) |
| `07-users-workflows.md` | Today's change/acceptance workflow, pain signals, personas |

How the research was done:
- A multi-agent workflow searched, then put each claim to 3-vote adversarial verification (23 claims confirmed, 2 refuted).
- Five focused research passes (~650 tool calls in total) followed.
- The lead researcher re-checked load-bearing facts against primary text:
  - the Official Journal EN + DE text of Annex III 1.1.9 / 1.2.1(f);
  - the Siemens SIMATIC Safety V21.1 manual (11/2026) §1.2, §11.9 and §11.10;
  - GitHub repos, the EP2495625 patent page, arXiv and the IEC webstore.

---

## Top 15 insights

1. **The core pain is real, required by the standards, and unserved.**
   - Siemens' current safety manual says that when accepting a change you must "determine the safety-related project data affected by them (impact analysis). This can also be safety-related project data that has not been changed" (V21.1, §11.10, lead-verified).
   - IEC 61508-3 (7.8; impact-analysis "shall" clauses), ISO 13849-1 measures 1.7/2.9, IFA MM_1/MM_2 and IEC 62061 (4.5, 8.3.8/8.4.10) all require identifying impacted modules and scoping re-verification.
   - None of these sources gives a method; SINTEF says so explicitly. Vendors show *which blocks changed*, not *which safety functions are affected*. (01, 04, 07)

2. **No commercial product does safety-function-level change-impact analysis.** About 30 products were checked: Copia, octoplant, CodeShuttle, IndustrialFlow, SDA, CODESYS SA, Schneider ECE Verification, Siemens Test Suite/Copilot/SVA, Rockwell AssetCentre/Copilot, Pilz, Sick, SISTEMA/SOFTEMA, Safexpert, OT-security vendors. **One open-source prototype, INTERLOCK** (Apache-2.0, Rockwell L5X only, ladder only, single-scan, 1 star), does it in principle. The idea is therefore validated, and also easy to copy at prototype depth. The moat must come from depth and trust, not the idea. (04, 03)

3. **The Machinery Regulation dates hold.**
   - It applies from **20 Jan 2027** (corrigendum confirmed).
   - **No postponement** of 1.1.9/1.2.1 has been adopted, although industry asked to move them to 11 Dec 2027 (medium confidence; no December OJ check).
   - CRA: Art. 14 reporting from 11 Sep 2026; full application 11 Dec 2027; SBOM is in the technical documentation. (01)

4. **The legal duty in 1.1.9 §4/§5 and 1.2.1(f) sits on the *machine*, not on an engineering tool.** The machine itself must identify its safety software (the guide says "without special engineering tools") and collect evidence of interventions. LogicProof can generate the identification manifest and reconcile on-machine evidence with the engineering baseline. It cannot "be" the compliance by itself. This reshapes the evidence-pack story. (01)

5. **The practical auditor checklist now exists: DGUV Test GS-IFA-M25 (07/2026, 66 test items).** Notified bodies use it inside MR type-examinations. It asks for:
   - an SBOM with versions;
   - hash-based software identification;
   - automatic, tamper-protected logs with intervention type plus timestamp or counter, kept ≥5 years;
   - operating-manual instructions for reading the logs.

   The Commission guide chapter on 1.1.9/1.2.1 was endorsed by the Machinery Expert Group on 5 Nov 2026. It treats parameter and min/max changes as interventions and says "It is irrelevant who made the change". **The evidence pack should map item-by-item to GS-IFA-M25 T-IDs and the guide paragraphs.** (01)

6. **EN 50742 (protection against corruption) is most likely ratified (13 Nov 2026) but not yet cited in the OJEU.** There is no presumption of conformity yet. It explicitly excludes functional safety of control systems, so ISO 13849 / IEC 62061 remain the frame for *validating changes*. Do not claim "EN 50742 compliant". (01)

7. **MR is the urgency driver, not the only reason to buy.** Every modification of a safety program already requires an impact analysis and partial re-validation under the functional-safety standards and vendor manuals. MR Recital (26) also gives a legal basis for *not* re-testing unaffected parts. Positioning on "faster, defensible acceptance of changes" survives even if MR enforcement slips. (01, 07)

8. **Siemens is the most dangerous potential entrant and also a data source.**
   - TIA V21 / STEP 7 Safety V21.1 has signatures, a comparison filtered to "F-blocks relevant for certification", an F-change history, a Safety Validation Assistant that models safety functions, a new change log (reported) and an AI Copilot.
   - Connecting safety function → F-I/O → F-blocks → standard tags is incremental for them.
   - Mitigations: Siemens is single-vendor, cautious about safety claims, and its own manual leaves the impact analysis to the user. (04)

9. **The "audit-ready evidence pack" alone is not differentiated.** Comquent IndustrialFlow already claims all of the following, on-prem:
   - four-eyes release for safety CPUs;
   - signed release packages;
   - SBOM + VEX;
   - an explicit MR 1.1.9 / CRA mapping.

   Copia has raised USD 55M and is moving to air-gapped deployment. **Differentiate on safety-function traceability** (change → affected SFs → re-validation scope → acceptance record) and treat these players as channels or partners. (04)

10. **The Siemens technical path is feasible but needs care.**
    - Openness (V21.1) officially supports export/import of F-blocks, reading F-signatures and block signatures, VCI and HW/SW comparison.
    - **However:** "The use of Openness in productive operation is not permitted". Openness must not be used to generate data *for F-system acceptance*. External tools touching safety data must meet "requirements for offline support tools according to IEC 61508-3".
    - The new **SIMATIC SD** text format (V20/V21: `.s7dcl` + YAML) eases parsing. F-signatures are not in export files and must be read via the API. → Position LogicProof as a **verification-support tool whose output a human reviews** (T2-style), never as acceptance. Run Openness only on engineering PCs. (02, 04)

11. **Rockwell L5X marks safety explicitly** (`Class="Safety"` on tasks, programs and tags; `SafetyInfo`; `SafetySignature` attributes in public samples), and Rockwell publishes an MIT-licensed L5X "explode" Git tool. Every Rockwell documentation page returned HTTP 403 to automated fetches, so Rockwell manual-level facts remain **UNVERIFIED** and must be checked by hand. (02)

12. **We can reuse permissive Rust tooling for ST, but must build SimaticML ourselves.**
    - truST (MIT/Apache-2.0, has a Siemens SCL profile), IronPLC (MIT) and an MIT tree-sitter ST grammar exist.
    - RuSTy, MATIEC and Blark are copyleft: study at most, never embed.
    - There is **no mature SimaticML parser** and **no public safety-program corpus**. We must write synthetic safety programs (PLCopen Safety patterns) and obtain real exports under NDA from design partners. (05)

13. **Research supports a conservative static approach for v1; formal methods belong in v2.**
    - Prior art on the core ideas: SDG-based change-impact analysis for IEC 61131-3 (JKU, SANER 2016), regression verification (KIT/TUM, ETFA 2015), requirement-driven reduction in CERN PLCverif (EPL-2.0, active), and the ESBMC-PLC family (7 arXiv papers, 2026).
    - Researchers report scalability, environment models, graphical-language coverage and vendor dialects as unsolved.
    - Recommended v1: one IR with source links; a dependence graph with within-scan, next-scan and cross-task edges; conservative backward slices from safety outputs, where unknown constructs *widen* the slice and are reported; a two-level diff (structural match, then semantic check); shortest explanation path per finding. (03)

14. **Patent risk is real enough to need an attorney before pilot sales.** The closest item is **Siemens EP2495625** (signatures formed along program paths from safety-relevant outputs, used to find changed sections). Its country-level status is mixed and needs the EPO Register. Next tier: Pilz US8910131, Rockwell EP2942683/US9703277, Siemens EP3647943/US12073316. This scan is preliminary and not legal advice. (06)

15. **LogicProof is itself a CRA "product with digital elements".** It will need its own SBOM, vulnerability handling and Art. 14 reporting process, and possibly a non-default conformity route if classified as "important" (UNVERIFIED; legal review). Build this in from Phase 3. It also helps credibility with buyers who face the same duties. (01)

---

## What changed versus the brief

| Brief said | Research found |
|---|---|
| prEN 50742 "in draft" | Most likely **EN 50742:2026, ratified 13 Nov 2026**; not yet OJEU-cited (medium confidence) |
| 1.2.1(f) log "kept for five years" | EN "enabled for five years after such upload"; **DE "bis zu fünf Jahre"** (up to); Commission guide: "**at least** five years". Design for ≥5 years |
| No method/format prescribed | Still true legally, but **GS-IFA-M25** and the **MEG-endorsed guide chapter** now give a concrete de-facto checklist |
| Evidence pack is the differentiator | **Not alone**: IndustrialFlow already offers signed packs, SBOM/VEX, four-eyes and MR mapping. Differentiate on safety-function impact |
| Competitor list (3.4) | Add: Siemens Safety Validation Assistant + V21 change log, SDA (AI diff "impact" narratives), INTERLOCK (OSS prototype), Schneider ECE Verification (ex-Itris). octoplant is **not** Siemens-owned (Hg portfolio; Siemens only lists it on its marketplace). CodeShuttle now checks the F-collective signature (V21) and states the wrong MR date |
| CODESYS SA ~$660/yr | Confirmed: Professional Developer Edition **US$660 / €550 per user per year**, includes Static Analysis (>100 rules) |
| Tool can produce acceptance evidence | Siemens **forbids** using Openness for F-acceptance data. LogicProof = supporting analysis reviewed by a human, plus vendor printout/function test |
| Research tools ST-Checker, "plca" | **Not found** (UNVERIFIED). ESBMC-PLC+ confirmed (arXiv 2606.23870). PLCreX author is Werner, not Kühne |
| IEC 61131-3 "3rd/4th edition" | **Ed. 4.0 published 2025-05-22** |
| Regulation is the main reason to buy | The functional-safety standards *already* require impact analysis for every change. MR adds urgency and logging/identification duties |

## New ideas that emerged

1. **"Change-acceptance assistant" as the wedge.** Generate the impact analysis and re-validation scope that Siemens §11.10 step 2 and IEC 61508-3 7.8 require, as a reviewable document attached to the vendor's own acceptance record (safety printout / signature report).
2. **Safety-function ↔ validation-test traceability.** Map affected safety functions to the specific validation-plan tests to repeat (IFA MM_1 logic). This turns impact into *saved test time*, which is measurable ROI.
3. **On-machine identification manifest generator.** Produce the per-release software/signature manifest the machine must display or export (1.1.9 §4), plus an SBOM-style safety-software list (GS-IFA-M25 §2), keyed to machine serial numbers.
4. **Field-change reconciliation.** Compare "as-found" uploads and signatures from machines in the field with the released baseline, and flag unexplained divergence. This addresses the guide's "irrelevant who made the change" and "actual status" points.
5. **Integrate, do not replace.** Ship as a Copia Actions check, a Jenkins/IndustrialFlow stage, a TIA Add-In run before safety compile, and an importer of octoplant/Git exports.
6. **Siemens Safety Validation Assistant as an input.** If its safety-function model is readable via Openness, it can seed the SF ↔ code mapping (to be checked).
7. **Lead with the standard-code boundary.** Siemens only *lists* standard tags read by the safety program (§11.9). LogicProof traces *what upstream standard logic feeds them*. That is the "safety leaks through standard code" story from the brief, now with a vendor citation.

## Biggest risks (ranked)

| # | Risk | Why it matters | Mitigation |
|---|---|---|---|
| 1 | **Willingness to pay / buyer unclear** | Budget-owner signals are weak; PLC tools are cheap (CODESYS PDE €550/yr) | 20+ interviews, concierge pilots, price tests before heavy build |
| 2 | **Siemens builds it into TIA** | Owns data, signatures, SVA, Copilot | Multi-vendor, standard-code depth, field reconciliation, speed; possibly partner |
| 3 | **Liability and tool qualification** | IEC 61508-3 offline-tool requirements; a missed impact could contribute to harm | Human-in-the-loop positioning, conservative slicing (over-approximate), published limitations, T2-style qualification kit later, insurance, careful wording |
| 4 | **Vendor licensing** (Openness DLL use, Rockwell SDK, XSDs, EULAs) | Could block the Siemens agent or the corpus | Lawyer review (docs/legal/OPEN_QUESTIONS.md); accept user-produced exports as a zero-install path |
| 5 | **Patent (EP2495625 et al.)** | Closest to "paths from safety outputs" | Professional FTO before pilot sales; design notes; defensive publication |
| 6 | **LAD/FBD semantics and dialect effort** | Largest engineering cost | Siemens-first; SIMATIC SD text path; conservative unknown-construct handling; real exports from design partners |
| 7 | **Evidence-pack commoditisation** | IndustrialFlow, Copia | Differentiate on SF-level traceability; partner |
| 8 | **Founder credibility in functional safety** | Buyers are safety engineers | Advisor or partner with a TÜV-certified FS engineer / consultancy; co-author content |
| 9 | **Regulatory slip** (late postponement) | Weakens urgency | Positioning per insight 7 (standards already require impact analysis) |
| 10 | **Research blind spots** | Rockwell docs blocked; ISO 13849 / IEC 61508-3 normative text not read; no December OJ check | Buy the standards; manual Rockwell review; recheck OJ before GATE 1 |

## Unknowns only customer interviews can answer

1. How long does accepting one safety-program change take today (impact analysis plus re-test), and how often does it happen per machine and year, including field changes?
2. How do they decide which validation tests to repeat? Is there a written rule, or engineer judgement?
3. Is the safety function ↔ code ↔ test mapping documented anywhere (Excel, Safexpert, SISTEMA, ALM)?
4. What is their concrete plan for 1.1.9 §4/§5 and 1.2.1(f) on 20 Jan 2027? Has a notified body or DGUV Test asked for GS-IFA-M25-style evidence?
5. Do they track the accepted signature per machine serial number, and do field changes come back?
6. Platform mix (Siemens F / GuardLogix / Pilz / Beckhoff / CODESYS Safety), and how much safety logic depends on standard code.
7. Who buys (head of controls, quality/CE, R&D), from which budget, at what anchor price, and is it per seat, per machine type or per machine?
8. On-prem or air-gap constraints and IP sensitivity. Would they share exports under NDA for a pilot?
9. Which version-control or backup tools are already in place, and must LogicProof integrate with them?
10. Would they rely on the tool's output in their technical file, and what would make a safety assessor or notified body trust it?

## Recommendation for next steps

1. **Proceed to Phase 1 with a sharpened direction:**
   - **What:** a *safety change-impact and acceptance assistant*.
   - **Platform order:** Siemens-first (SimaticML + SIMATIC SD, F-blocks plus the standard code feeding them), Rockwell L5X second.
   - **Output:** a reviewable impact analysis with re-validation scope, plus an evidence pack mapped to the vendor acceptance-of-changes procedure, GS-IFA-M25 and the MR guide.
   - **Positioning:** decision support. Not a certifier, and not a replacement for vendor acceptance.
2. **Start customer validation now, in parallel:** ICP list, outreach (EN/DE), interview guide built on the questions above, and a concierge pilot (manual impact analysis on a real export).
3. **Commission legal work early:** a patent FTO (EP2495625 first) and licence review (Openness DLL use, Rockwell SDK, XSDs, OSCAT/AX corpus).
4. **Close research gaps:**
   - buy ISO 13849-1:2023, IEC 61508-3 and EN 50742:2026 when published;
   - manually check the Rockwell manuals (1756-RM014, the GuardLogix safety reference manual);
   - recheck the OJ for a harmonised-standards decision and any postponement before GATE 1.
5. **Find a functional-safety advisor** (certified FS engineer or consultancy) to review the concept and lend credibility.

---

## Update 2026-12-15 (after gap-closing pass, see `09-gap-closing-log.md`)

- **EN 50742:2026 is confirmed published** in the CENELEC catalogue (project 77624). Date of ratification 2026-11-13; DOP 2027-11-30. Citation in the OJ under 2023/1230 is "expected". This upgrades insight 6 from "most likely ratified" to **confirmed**.
- **No harmonised-standards decision under 2023/1230 is published yet** (checked against CELLAR, 15 Nov–15 Dec 2026). **No postponement** of Annex III 1.1.9/1.2.1: Art. 54 still says 20 Jan 2027 in the consolidated text. Omnibus IV's "30 months" applies only to its own digital provisions.
- **No corrigendum** aligns the German 1.2.1(f) "bis zu fünf Jahre". The German 1.1.9 wording quoted in `01` §B1 predates the DE corrigendum of 1.4.2025; see `01` update U4.
- **Siemens V21:**
  - The Safety Validation Assistant supports Openness for everything except test execution, and is qualified as a T2 tool.
  - The opt-in engineering change log is confirmed. It has no stated tamper protection or retention.
  - V21 Openness can read offline F-signatures, but whether the *collective* signature is exposed is still `UNVERIFIED`.
  - Openness `SafetyPrintout.Print(...)` (V20) can trigger the vendor safety printout. Whether we may use it is legal question L-24.
- **Rockwell:** the exploded-L5X layout is now verified from Rockwell's MIT source. The safety-locked export behaviour, SDK licence text and full modification procedure are still blocked (manual review).
- **Pain signals:** no survey of machine-builder readiness for MR 2027 exists. The nearest is the PwC Product Security Survey 2026 on the CRA (n=100, 65% machine building, 3% fully compliant). Reddit, LinkedIn and SPS-Forum threads blocked automated access, so they need manual review.
