# 01 — Regulation and standards

**Phase 0 deliverable · research date 2026-12-15 · all sources accessed 2026-12-15**

How this file was produced:
1. A multi-agent research workflow did searches and fetches, then put each claim to 3-vote adversarial verification. Its results are in **Part A** and cited as `[Wn]`.
2. A focused follow-up research pass is in **Part B** and cited as `[Sn]`.
3. The lead researcher re-checked the load-bearing legal wording against the Official Journal text (EN + DE XHTML from the Publications Office cellar): Annex III 1.1.9 ¶4–5 and 1.2.1(f), in both languages. It matches verbatim.

Rules: no clause, quote, date or figure without a source. Anything else is marked `UNVERIFIED`.

---

## Summary

| Brief claim | Verdict | Evidence |
|---|---|---|
| MR (EU) 2023/1230 applies from 20 Jan 2027 (corrigendum moved it from 14 Jan) | **Confirmed** | Corrigendum of 4 Jul 2023 corrected Arts 51(2), 52(1), 54 [W1][W2][W3] |
| Annex III 1.1.9: identify and protect safety-relevant software and data; collect evidence of interventions | **Confirmed, verbatim** | §B1 below [S1] |
| Annex III 1.2.1: tracing log of interventions and safety-software versions, five years | **Confirmed, with nuance** | EN: "enabled for five years after such upload". DE: "**bis zu** fünf Jahre" (up to five years). The Commission guide chapter says "**at least** five years" [S1][S2][S5]. Lead re-verified both language versions. |
| "The regulation prescribes no method or format" | **Confirmed** | Guidance is non-binding. The DGUV FAQ says storage location is the manufacturer's decision [S16] |
| prEN 50742 is in draft | **Outdated** | Most likely ratified as **EN 50742:2026 on 13 Nov 2026** (medium confidence). **Not yet cited in the OJEU**, so no presumption of conformity yet [S7–S14] |
| CRA Art. 14 reporting from 11 Sep 2026; full application 11 Dec 2027; SBOM in technical documentation | **Confirmed** | Art. 71(2); Annex I Part II(1); Annex VII 2(b) [W4–W7] |

**What the brief missed:**
1. **Concrete auditor checklist.** DGUV Test's **GS-IFA-M25** (07/2026) has 66 test items. Notified bodies use it as a partial test in MR type-examinations. It asks for an SBOM with versions, hash-based software identification, automatic and tamper-protected logs kept at least 5 years, and manual instructions on reading the logs [S15].
2. **Official interpretation now exists.** A Commission guide chapter on 1.1.9/1.2.1(a)(f) was endorsed by the Machinery Expert Group on 5 Nov 2026. Its key points:
   - identification "should not require special engineering tools";
   - parameter and min/max changes count as interventions;
   - "It is irrelevant who made the change";
   - the log must reflect "the actual status of the safety-related software" [S4][S5][W8].
3. **The legal duty sits on the machine, not on an engineering tool.** LogicProof can generate and reconcile evidence, but the machine itself must identify its software and log interventions.
4. **Art. 10(3) and Annex IV(m):** the source code or programming logic of safety-related software must be available on reasoned request, and technical documentation is kept 10 years [S1].
5. **Recital (26)** says unaffected parts need not be re-tested after a substantial modification. That is effectively a legal basis for *scoped revalidation after impact analysis* [S1].
6. **The functional-safety standards require an impact analysis before modifying safety software but give no method:**
   - IEC 61508-3 7.8 (and 7.1.2.9 / 7.5.2.6, secondary quotes);
   - ISO 13849-1 measures 1.7/2.9, and IFA MM_1/MM_2;
   - IEC 62061:2021+A1:2024, 4.5 / 8.3.8 / 8.4.10 / 9.5.4 [S25][S27][S28][W9];
   - SINTEF notes IEC 61508 gives "no guidance on how this analysis shall be carried out" [S29].
   This is the gap LogicProof targets.
7. **Siemens' own safety manual makes the user do the impact analysis.** It also states external tools touching safety data must meet IEC 61508-3 offline-tool requirements (see `04-competition.md`, lead-verified). Siemens forbids using TIA Openness for checks or data used in F-system acceptance [W10].
8. **Postponement risk.** Industry (CECE, CECIMO, EGMF, FEM, CEMA) asked in Jan 2026 to move 1.1.9/1.2.1(f) to 11 Dec 2027. **No postponement has been adopted** as of the sources seen (medium confidence; no December OJ check) [S17][S18][W3].

---

## Findings, Part A: workflow-verified claims (3-vote adversarial verification)

**A-1. Application date.** MR 2023/1230 applies in full from 20 January 2027. The 4 July 2023 corrigendum changed 14 to 20 January 2027 in Arts 51(2), 52(1) and 54. DGUV Test (31 Aug 2026): "Die EU-Maschinenverordnung, die ab dem 20. Januar 2027 in vollem Umfang gilt". The Digital Omnibus on AI (Reg. (EU) 2026/1744) did not change the date. Vote 3-0, high confidence [W1][W2][W3].

**A-2. CRA dates.** Art. 71(2): "This Regulation shall apply from 11 December 2027. However, Article 14 shall apply from 11 September 2026 and Chapter IV (Articles 35 to 51) shall apply from 11 June 2026." The Commission confirmed on 11 Sep 2026 that reporting has started: early warning within 24 h, notification within 72 h, final report, via ENISA's Single Reporting Platform. It also applies to products already on the market. 3-0, high [W4][W5][W6][W7].

**A-3. CRA SBOM.** Annex I Part II(1): "drawing up a software bill of materials in a commonly used and machine-readable format covering at the very least the top-level dependencies of the products". Annex VII point 2(b) puts the SBOM in the technical documentation. Art. 13(24) lets the Commission specify SBOM format and elements by implementing act. 3-0, high [W4].

**A-4. CRA Recital 53 bridges CRA and MR.** Machinery products with digital elements must meet both regulations. Harmonised standards for the cybersecurity aspects of MR Annex III 1.1.9/1.2.1 should take the CRA into account. CRA compliance can make 1.1.9/1.2.1 compliance easier, but both conformity procedures still apply. One evidence tool serving both regimes is legally coherent. 3-0, high [W4].

**A-5. LogicProof itself is a product with digital elements under the CRA.** It is software placed on the EU market, so from 11 Dec 2027 it needs its own SBOM, vulnerability handling, security updates, and Art. 14 reporting (already live for products on the market). Classification is `UNVERIFIED`: whether it falls in a CRA Annex III "important" category, which would change the conformity route, needs legal review. *(Lead inference from A-2/A-3; not separately verified.)*

**A-6. IEC 62061:2021+AMD1:2024 (Ed. 2.1).**
- Subclauses include 4.4 Configuration management, 4.5 Modification, 8.3.8 / 8.4.10 "Configuration and modification management process" (SW level 1/2), and 9.5.4 "Validation of safety-related software". Table 8 defines levels of application software.
- The 2021 edition added a functional safety plan, use cases for software, and independence requirements for software verification and validation.
- It refers to IEC TS 63074 for security.
- Only the TOC and foreword were read; the normative content is `UNVERIFIED`. 3-0 on TOC facts [W9].

**A-7. Siemens Openness and F-system acceptance.** "You must not use the TIA Portal Openness API to execute checks or generate data for the acceptance/approval of a fail-safe system. ... The TIA Portal Openness API is no substitute." From the V16 manual. 3-0, medium (not re-checked on V19+) [W10]. The V21.1 safety manual contains the related IEC 61508-3 offline-tool warning (lead-verified; see 04).

**A-8. prEN 50742 scope.**
- It addresses MR Annex III 1.1.9 and "associated requirements of (Annex III, 1.2.1. a) and f))".
- It applies to hardware that transmits signals or data, and to "software and data if they could influence the safety of the machine", against accidental and intentional corruption.
- Note 2 excludes functional-safety requirements of control systems.
- It does not apply to machinery installed before publication.
- 3-0, high [W11][W12].

**A-9. DGUV/IFA-hosted guide chapter**, "Final version – 18 October 2026", MEG-endorsed per the Commission cover page. Quotes are in §B4. 3-0, medium [W8].

**A-10. Refuted by verification (do not use):** "GS-IFA-M25 is based on a finalised EN 50742" (1-2). The primary PDF shows it is based on prEN 50742:2025 [S15].

## Findings, Part B: Machinery Regulation text, EN 50742, GS-IFA-M25, guidance and standards

### B1. Regulation (EU) 2023/1230: exact legal text

> **Annex III, 1.1.9 Protection against corruption (EN, verbatim) [S1]**
>
> "The machinery or related product shall be designed and constructed so that the connection to it of another device, via any feature of the connected device itself or via any remote device that communicates with the machinery or related product does not lead to a hazardous situation.
>
> A hardware component transmitting signal or data, relevant for connection or access to software that is critical for the compliance of the machinery or related product with the relevant essential health and safety requirements shall be designed so that it is adequately protected against accidental or intentional corruption. The machinery or related product shall collect evidence of a legitimate or illegitimate intervention in that hardware component, when relevant for connection or access to software that is critical for the compliance of the machinery or related product.
>
> Software and data that are critical for the compliance of the machinery or related product with the relevant essential health and safety requirements shall be identified as such and shall be adequately protected against accidental or intentional corruption.
>
> The machinery or related product shall identify the software installed on it that is necessary for it to operate safely, and shall be able to provide that information at all times in an easily accessible form.
>
> The machinery or related product shall collect evidence of a legitimate or illegitimate intervention in the software or a modification of the software installed on the machinery or related product or its configuration."

> **Annex III, 1.2.1 Safety and reliability of control systems: opening, (a), (c), (d), (f) (EN, verbatim) [S1]**
>
> "Control systems shall be designed and constructed in such a way as to prevent hazardous situations from arising.
> Control systems shall be designed and constructed in such a way that:
> (a) they can withstand, where appropriate to the circumstances and the risks, the intended operating stresses and intended and unintended external influences, including reasonably foreseeable malicious attempts from third parties leading to a hazardous situation;
> [...]
> (c) errors in the control system logic shall not lead to hazardous situations;
> (d) the limits of the safety functions are to be established as part of the risk assessment performed by the manufacturer and no modifications are allowed to the settings or rules generated by the machinery or related product or by operators, including during the machinery or related product learning phase, where such modifications could lead to hazardous situations;
> [...]
> (f) the tracing log of the data generated in relation to an intervention and of the versions of safety software uploaded after the machinery or related product has been placed on the market or put into service is enabled for five years after such upload, exclusively to demonstrate the conformity of the machinery or related product with this Annex further to a reasoned request from a competent national authority."
>
> The same section continues with "Particular attention shall be given to the following points: ... (b) the parameters of the machinery or related product shall not change in an uncontrolled way, where such change could lead to hazardous situations; (c) modifications to the settings or rules, generated by the machinery or related product or by operators, including during the machinery or related product learning phase, shall be prevented, where such modifications could lead to hazardous situations;"

> **Annex III, 1.2.1(f), German version (verbatim) [S2]**
>
> "das Rückverfolgungsprotokoll der Daten, das im Zusammenhang mit einem Eingreifen generiert wurden, und der Versionen der Sicherheitssoftware, die nach dem Inverkehrbringen oder der Inbetriebnahme der Maschine oder des dazugehörigen Produkts hochgeladen wurden, **bis zu fünf Jahre** nach dem Hochladen ausschließlich für den Nachweis der Konformität der Maschine oder des dazugehörigen Produkts mit diesem Anhang auf begründete Anforderung einer zuständigen nationalen Behörde zugänglich ist."
>
> In the German version, 1.1.9 paragraph 5 says machines "müssen Nachweise für ein rechtmäßiges oder unrechtmäßiges Eingreifen in die Software oder eine Veränderung der ... installierten Software oder ihrer Konfiguration sammeln."

> **Article 10(3) (EN, verbatim) [S1]**
>
> "Manufacturers shall keep the technical documentation and the EU declaration of conformity at the disposal of the market surveillance authorities for at least 10 years after the machinery or the related product has been placed on the market or put into service. Where relevant, the source code or the programming logic included in the technical documentation shall, upon a reasoned request, be made available to the competent national authorities, if that source code or programming logic is necessary in order for them to be able to check compliance with the essential health and safety requirements set out in Annex III."
>
> Article 11(3) has equivalent wording for partly completed machinery.

> **Annex IV, Part A (technical documentation for machinery), items relevant to software (EN, verbatim) [S1]**
>
> "(b) the documentation on risk assessment demonstrating the procedure carried out, including: (i) a list of the essential health and safety requirements that are applicable ...; (ii) the description of the protective measures implemented to meet each applicable essential health and safety requirement ..."
> "(g) reports and/or results of the design calculations, tests, inspections and examinations carried out to verify the conformity of the machinery or related product with the applicable essential health and safety requirements;"
> "(l) for machinery or related products produced in series, the internal measures that will be implemented to ensure that the machinery or related product remains in conformity with this Regulation;"
> "(m) the source code or programming logic of the safety related software to demonstrate the conformity of the machinery or related product with this Regulation further to a reasoned request from a competent national authority provided that is necessary in order for those authorities to be able to check compliance with the essential health and safety requirements set out in Annex III;"
>
> The German version renders (m) as "den Quellcode oder die Programmierlogik der Schaltung der sicherheitsrelevanten Software" [S2].

> **Article 3(16) substantial modification and Article 18 (EN, verbatim, abridged) [S1]**
>
> "'substantial modification' means a modification of machinery or a related product, by physical or digital means after that machinery or related product has been placed on the market or put into service, which is not foreseen or planned by the manufacturer, and which affects the safety of that machinery or related product, by creating a new hazard, or by increasing an existing risk, which requires: (a) the addition of guards or protective devices to that machinery or related product the processing of which necessitates the modification of the existing safety control system; or (b) the adoption of additional protective measures to ensure the stability or mechanical strength ..."
>
> Art. 18: "A natural or legal person that carries out a substantial modification of machinery or a related product shall be considered to be a manufacturer for the purposes of this Regulation ..."

Other relevant provisions [S1]:
- **Article 20(9)** presumes conformity with 1.1.9 and 1.2.1 for products certified under an EU cybersecurity certification scheme (Reg. 2019/881), "insofar as those requirements are covered".
- **Recital (32)** says: "The risk assessment should also address future updates or developments of software installed in the machinery or related product, which are foreseen when the machinery or related product is placed on the market or put into service."
- **Recital (26)** says that the person carrying out a substantial modification "should not be required to repeat tests and produce new documentation in relation to machinery or related products that are part of an assembly of machinery, and that are not affected by the modification". That is effectively a legal basis for scoped revalidation after an impact analysis.

Amendments in 2026:
- The Digital Omnibus on AI (Reg. (EU) 2026/1744) amends 2023/1230 for AI and moves high-risk AI requirements into the MR via a delegated act due by 2 Aug 2028, according to EUROGIP [S21]. I saw no indication that it touches 1.1.9 or 1.2.1 (`UNVERIFIED`: I did not read the amending text).
- Omnibus IV (digitalisation; 2025/0134(COD)) lists 2023/1230 among the acts it amends [S20]. The EGMF Activity Report says the final agreement "extends the transition period for the revised Machinery Regulation provisions to 30 months" [S19]. That appears to concern the digital-information and DoC provisions; whether it affects 1.1.9 or 1.2.1 is `UNVERIFIED`.

### B2. EN 50742 status (Dec 2026)

| Source | What it says | Weight |
|---|---|---|
| IBF article, last updated 20 Nov 2026 [S7] | Ratified 13 Nov 2026; provision to national bodies planned 20 Nov 2026; national publication (e.g. DIN EN / ÖNORM EN 50742) expected by mid-January 2027 | Reputable consultancy; secondary |
| Genorma catalogue [S8] | "EN 50742:2026", stage 60.60 "Standard published", publication date Nov 13, 2026; CLC/TC 44X; 69 pages; but its buying section says "Status: Draft" | Third-party aggregator; inconsistent |
| ISS (Serbia) [S9] | "dnaSRPS EN 50742:2026", stage 50.99 ("final text approved for publication"), 7 Dec 2026 | National standards body; national adoption step |
| VDE Verlag [S10] | Only E DIN EN 50742 (VDE 0113-742):2026-03 draft listed; comment deadline 2026-04-20; no final DIN edition | German publisher |
| BSI Knowledge [S11] | "BS EN 50742 ... Current, Published 5 Dec 2025, identical to EN 50742:2025", ref 25/30551049 DC | Looks like the draft-for-comment record, so probably misleading |
| Commission harmonised-standards page [S12]; IBF, 21 Oct 2026 [S13]; Swissmem, 29 Nov 2026 [S14] | No implementing decision under the MR yet; the first list is "expected before the end of 2026". Swissmem says EN 50742 "apparently" will be in that round | Official plus secondary |

**Conclusion:** EN 50742 was most likely ratified as EN 50742:2026 in November 2026 (medium confidence). I could not confirm it in the CENELEC catalogue. As of the sources seen, it is **not cited in the OJEU**, so it does not yet give presumption of conformity (`UNVERIFIED` whether a December 2026 implementing decision has appeared since).

According to IBF's summary of the draft [S7], the standard contains:
- risk assessment leading to a Safety-Related Security Level (SRSL0–SRSL3);
- Approach A (based on ISO 12100) or Approach B (based on IEC 62443);
- logging requirements: digital records must be readable, binary formats documented well enough for third parties to build a converter, and seals used where digital logging is not adequate;
- Annex A example log formats: CLF, Syslog, W3C extended, CEF.

These describe the prEN text; the final text may differ, as IBF itself notes.

### B3. GS-IFA-M25 (DGUV Test, "Stand 07-2026") [S15]

The file at the given URL ("_e_protokoll") is in German. It is "Prüfgrundsätze ... zum Schutz vor Korrumpierung", first issued 2026-07-06/07, with editorial corrections dated 2026-07-13.

- **Scope:** a partial test within EU or voluntary type-examination under the MR. No separate test mark is issued, because it "nur die Minimalanforderungen der MVO zum Schutz vor Korrumpierung enthalten". Its basis is prEN 50742:2025 (to be replaced by DIN EN 50742 once published), together with CVSS 4.0, RFC 9116, CWE and BSI TR-02102-1.
- **Documents the manufacturer must supply (section 2):**
  - risk assessment;
  - documentation of the safety functions;
  - a list of all physical and logical interfaces;
  - "Auflistung aller Softwarekomponenten mit Versionsständen als SBOM";
  - a statement of how prEN 50742 is met (Weg A or Weg B);
  - a threat assessment;
  - in the operating instructions: security context, safety-relevant software versions and configuration, "wie die eindeutige Software-Version und Konfiguration für sicherheitsrelevante Teile ermittelt werden kann", residual security risks, and "Dokumentation zum Auslesen und Interpretieren der Logdaten";
  - an RFC 9116 emergency contact for vulnerability reports.
- **Software identification:**
  - T03: "Software wird über einen Hash eindeutig und dauerhaft gekennzeichnet registriert".
  - T46: the product provides software version and configuration on request, either itself or through an external aid.
  - T47: the information is human-readable.
- **Interventions to log (heading "Protokollierung"):**
  - safety-relevant parameterisation or configuration, identified by CRC etc.;
  - update or modification of SRESW;
  - update or modification of SRASW, identified "nur über CRC, Versionsnummer, etc.";
  - parameterisation of HMIs where hazards could result;
  - update of software that displays safety-relevant instructions.
- **Log tests:**
  - T31–T34: digital or physical means; digital evidence readable and accessible; physical measures need a justification.
  - T35: collected automatically "ohne Mitwirkung durch Benutzer".
  - T36: protected against deactivation.
  - T37: storage location documented (controller, components, or external).
  - T38: at least the last entry per intervention type.
  - T39: documented whether and how the data are kept "mindestens für 5 Jahre".
  - T40: activated at the latest at commissioning.
  - T42: logs protected against manipulation.
  - T43 and T44: reset only through a documented process, and the reset itself is logged.
  - T45: each entry carries the type of intervention and a correlating means (timestamp, sequence number, boot counter).
- **Roles:** T20 asks whether the operating manual says "unter welchen Rollen Änderungen durchgeführt werden dürfen".

### B4. Commission guidance

- The Commission's machinery page says the Guide to the application of Reg. 2023/1230 "is currently under development and expected to be fully finalised in the course of 2027". Meanwhile, "temporary and partial guidance sections are made available", meaning sections approved by the Editorial Group and endorsed by the Expert Group on Machinery [S3].
- The partial publication PDF (created 10 Nov 2026) lists four endorsed sections, including "Annex III, 1.1.9 and 1.2.1(a) & (f) – protection against corruption and Cyber-safety", endorsed "via the written procedure ending on 5 November 2026" [S4]. It is a one-page cover. The chapter text I read is the IBF-hosted copy titled "Final version – 18 October 2026", which carries a DRAFT watermark [S5]. It matches the DGUV-hosted file listed as already verified.

Key interpretive statements in the guide chapter [S5], verbatim:

> **On 1.1.9 §4 (software identification):**
> "The information about the installed safety-relevant software and, if available, integrity/authenticity checks, must be provided in an easily accessible form according to the state-of-the-art, e.g., on the machine's display or as an exportable file. It should be ensured that the information provided is maintained at correct version and/or revision level."
> "'Easily accessible' means that access to the information does not require disproportionate effort. For example, the information should be obtainable through the means normally provided with the machinery or related product and for machinery it should not require special engineering tools, or complex multi-step procedures."

> **On 1.1.9 §5 (evidence of interventions):**
> "Machinery (or related product) must maintain evidence of an intervention e.g., • intervention in the software that could have an impact on the safety and its related security (e.g. changes to safety program sequences or algorithms) • change to this software (e.g. update of the firmware of the safety controller) • change of its hardware or software configuration (e.g. process parameters, minimum and maximum values)."
> "To this end, appropriate state-of-the-art measures should be used to ensure that all changes and safety-related interventions (authorised or unauthorised) can be traced and recorded."
> "Dependent on the type of machinery ... it might be necessary that supplementary information such as timestamps, counters, or details of the type of intervention (e.g. firmware update or configuration change) is collected and stored appropriately within or externally to, the machinery or related product."
> "If external devices are used for storage or monitoring, it must be ensured that the machinery or related product can only be operational when the external data processing or monitoring has stored all necessary evidence of an intervention successfully."

> **On 1.2.1(f):**
> "Each specific event must be stored for at least five years after a change in the safety software.
> This requirement applies if there is a possibility of making changes to the safety software after it has been placed on the market or put into service. It is irrelevant who made the change and if this is intended or not. It must be ensured that the tracing log reflects the actual status of the safety-related software.
> The tracing log should be stored in a reliable storage location."

> **On 1.1.9 §3 (examples of countermeasures):** "signature verification upon software updating, cryptographic message authentication code, hashes, checksums (only protection against accidental corruption), organizational measures (special procedural instructions)."

DGUV Test FAQ [S16], German, page undated:
- "Aus der MVO ergibt sich per se keine Nachrüstforderung für bestehende Anlagen und Maschinen."
- Changes below the substantial-modification threshold are handled under BetrSichV and the state of the art.
- On where the log is stored: "Da es keine Anforderung zum Ort der Datenspeicherung gibt, ist dies eine Entscheidung des Herstellers."

I did not find Machinery Expert Group minutes on 1.1.9 or 1.2.1. The CIRCABC library [S3] requires login, so this is `UNVERIFIED`.

### B5. Functional-safety and security standards: what they say about software change

**ISO 13849-1:2023 (4th ed.).** The ISO OBP preview returned 403. The structure below comes from the official iTeh redline sample [S22], the DGUV/IFA article "Fourth edition of EN ISO 13849-1" [S23], and IEEE slides [S24].
- The Foreword change list includes: "new Clause 7 on software safety requirements"; "validation (updated Clause 8 and moved to Clause 10)"; "new G.5 on management of the functional safety"; "new Annex N on fault-avoiding measures for the design of safety related software" [S22].
- New TOC (from the redline):
  - 6.3 "Software based manual parameterization": 6.3.4 "Verification of the parameterization tool", 6.3.5 "Documentation of software based manual parameterization";
  - 7 "Software safety requirements": 7.2 "Limited variability language (LVL) and full variability language (FVL)", 7.3 "Safety-related embedded software (SRESW)", 7.4 "Safety-related application software (SRASW)";
  - 10 "Validation": 10.1.2 "Validation plan", 10.6.3 "Validation of safety-related software", 10.8 "Validation record", 10.9 "Validation maintenance requirements";
  - 11 "Maintainability of SRP/CS"; 12 "Technical documentation"; 13 "Information for use" [S22].
- IFA's description [S23]:
  - Validation "has been taken over entirely from sections 4 to 12 of EN ISO 13849-2", with content "essentially ... unchanged".
  - A simplified two-stage V-model applies to LVL SRASW built from validated function blocks.
  - "Programming languages are considered LVL if they comply with IEC 61131-3 – ladder diagram, function block diagramm, sequential function chart and Boolean algebra."
  - G.5 sets out a functional safety plan to "identify all the relevant activities throughout the design process, from specification to validation and modification".
- I could not see the exact normative wording on modifying SRASW in the 2023 edition, or what 10.9 contains (`UNVERIFIED`; needs a licensed copy).
- For the 2015 edition, IFA Report 1/2020e cites clause 4.6.2 basic measure (1.7) and additional measure (2.9): "Impact analysis and appropriate software safety life cycle activities following changes" (SRESW) [S25]. IFA's MM_1 guidance: "Before changes are made to the software, an analysis of the possible impacts should be performed and the affected software modules identified ... it is to be determined, in consideration of the PLr, what tests are to be repeated on what levels of the V model". It also says that "detailed documentation of, reasoning for and evaluation of the test cases performed (for each software module) is required" so that regression scope can be chosen. MM_2 adds: "Performance of the impact analysis described in MM_1 is imperative" [S25].
- In the UK, EN ISO 13849-1:2015 is listed for removal on 15 May 2027 (DBT notice 0155/26, 26 Nov 2026) [S34]. That is UK-only context; for the EU see B2.

**IFA matrix method (IFA Report 2/2016; authors Huelke, Becker, Eggeling) and SOFTEMA.** The method "can be used to specify, validate and document the application software of safety functions". The IFA page still describes SOFTEMA as a tool "the IFA is developing" and mentions no change-impact or traceability-to-code features [S26]. The brief named "IFA Report 2/2017", but that report covers ISO 13849 generally. The SRASW report is **2/2016** [S23][S25].

**IEC 61508-3:2010.**
- The TOC confirms "7.8 Software modification", with 7.8.1 Objective and 7.8.2 Requirements, and Table C.8 "Software modification" [S27].
- The exact 7.8.2 text is `UNVERIFIED` (no licensed copy).
- exida quotes 7.1.2.9 ("an impact analysis shall determine (1) which software modules are impacted" and "which earlier safety lifecycle activities shall be repeated") and 7.5.2.6 ("any change to the integrated system shall be subject to an impact analysis ... shall determine all software modules impacted, and the necessary re-verification activities") [S28]. This is a secondary quote from 2013 and may reflect the 1998 or 2010 edition.
- SINTEF (Myklebust et al., PSAM12, 2014): impact-analysis requirements in IEC 61508 "does, however, not provide any guidance on how this analysis shall be carried out and documented" [S29].
- Rockwell's GuardLogix manual points to IEC 61508-3 Section 7.8 for modification (07-users-workflows.md).

**IEC TS 63074:2023:** it identifies the IEC 62443 aspects relevant to safety-related control systems, focuses on intentional malicious actions, and excludes physical hardware manipulation. It was adopted as CLC IEC/TS 63074:2024. `UNVERIFIED`: from a search summary of the IEC webstore and iTeh listings; I did not fetch the pages.

**IEC 62443-4-1/-4-2:** EN 50742 Approach B uses EN IEC 62443-4-1, IEC 62443-3-3 and IEC 62443-4-2 [S7]. I did not separately analyse their relevance.

**IEC 61131-3:2025, Ed. 4.0:** published 2025-05-22, stability date 2027. The IEC summary of changes lists "inclusion of UTF-8 strings and their associated functions" and an Annex B listing features added, removed or deprecated [S30]. Parser implication for LogicProof: support the Ed. 3 OO features plus the Ed. 4 deprecations.

**PLCopen:** Safety Part 1 (function blocks) v2.0 (2018) and v2.10 (Nov 2023), and Coding Guidelines v1.0 (63 rules). `UNVERIFIED`: from search snippets only; the PDF link returned 404 [S32].

### B6. Notified-body and practitioner signals; lobbying

- **TÜV SÜD:** the July 2026 press release and the knowledge-hub article returned 403. Search snippets attribute to TÜV SÜD the statement that "Validation evidence and traceability for software-based safety functions may not always be documented at the level expected under the Regulation" (`UNVERIFIED`, snippet only) [S33].
- **DGUV Test** is the notified-body-side source with the most operational detail (GS-IFA-M25 [S15], FAQ [S16]).
- I did not find a 2026 VDMA, ZVEI, Pilz, Sick or Schmersal guidance document on 1.1.9 or 1.2.1 before the search budget ran out (`UNVERIFIED`; worth a follow-up).
- **Lobbying.** The joint industry position (PDF dated 2026-01-19, hosted by CEMA) [S17]:
  - asks to align 1.1.9 and 1.2.1(f) with the CRA date of 11 Dec 2027;
  - says harmonised standards "remain very general regarding EHSR 1.2.1 f) concerning the activation of the data log ... manufacturers currently have no information to help them understand these expectations";
  - claims compliance costs of "more than €1 million per platform architecture", and that each product with digital elements integrated into machinery ("often more than 100 per configuration") needs an SBOM, vulnerability management and validation of secure updates. These are association estimates, not audited data.
  - IBF names the signatories as CECE, CECIMO, EGMF and FEM, and says an updated paper went to the Expert Group meeting of 27 Apr 2026. As of IBF's article, a postponement "wurde bislang nicht in der Maschinenverordnung verankert", and "derzeit keine entsprechenden Pläne der EU-Kommission bekannt" [S18]. That page is dated 19.03.2026 but mentions later events, so its date is inconsistent.
- Status Dec 2026: I found no adopted postponement. The guide chapter endorsed on 5 Nov 2026 interprets the requirements with no deferral. Confidence is medium that no postponement exists; I did not check the OJ in December.

---

## Confidence

| Item | Confidence | Why |
|---|---|---|
| Verbatim 1.1.9, 1.2.1, Art. 10(3), Annex IV(m), Art. 3(16) | High | Read directly from the OJ XHTML via the Publications Office cellar (EN and DE) |
| DE/EN divergence ("bis zu" vs "for") | High that it exists in the original OJ text; low on whether a corrigendum fixed it | Corrigendum not checked |
| Commission guide chapter content | High (text read); medium on final wording | Commission says § numbering and minor refinements may still change |
| EN 50742 ratified Nov 2026 | Medium | Three independent secondary signals; not seen in CENELEC catalogue |
| EN 50742 not OJ-cited | Medium-high | Commission page says the list is still being prepared |
| GS-IFA-M25 content | High | Primary PDF read |
| ISO 13849-1:2023 structure | Medium-high | Redline sample plus IFA article; normative text not read |
| IEC 61508-3 7.8 wording | Low | TOC only; secondary quotes |
| No postponement | Medium | No contrary evidence; no December OJ check |

## Open questions

1. Has a Commission Implementing Decision citing harmonised standards under 2023/1230 appeared in OJ L in December 2026, and does it include EN 50742:2026, EN ISO 13849-1:2023 and EN IEC 62061:2021/A1:2024, with or without restrictions?
2. Has a corrigendum aligned the German "bis zu fünf Jahre" with the English "for five years"? Check the other language versions too.
3. What exactly does ISO 13849-1:2023 require in 7.4 (SRASW) and 10.9 ("Validation maintenance requirements") on modification and revalidation? A licensed copy is needed.
4. What is the exact IEC 61508-3:2010 7.8.2 text (e.g. 7.8.2.3, impact analysis)? A licensed copy is needed.
5. What does final EN 50742:2026 say about log content and format (Annex A), and does "versions of safety software" require hashes or signatures?
6. Will market surveillance authorities accept an engineering-side (off-machine) tracing log, given the guide's rule that the machine may only operate once external storage has stored the evidence?
7. Did Omnibus IV's "30 months transition" touch any Annex III provisions?

## Implications for LogicProof

1. **The legal duty is on the machine; LogicProof is engineering-side.** 1.1.9 §4/§5 and 1.2.1(f) require the *machinery* to identify its software and collect evidence, and the guide says identification "should not require special engineering tools". LogicProof should therefore not claim to satisfy these requirements by itself. It should:
   - (a) generate the on-machine identification manifest (safety program signatures or CRCs per safety function, for display on the HMI or as an exportable file);
   - (b) ingest and interpret on-machine evidence (PLC signature history, audit logs) and reconcile it with the engineering baseline. The guide says the log must reflect "the actual status of the safety-related software" and that "it is irrelevant who made the change".
2. **Impact analysis is the unserved core.** IEC 61508-3 (7.1.2.9, 7.5.2.6, 7.8), ISO 13849-1 measures 1.7/2.9, IFA MM_1/MM_2, and MR Recital (26) on not repeating tests for unaffected parts all require identifying impacted modules and scoping re-verification. None of them provides a method. That is LogicProof's differentiator: *changed code → affected safety functions → required retests*, with traceable reasoning.
3. **Map the evidence pack directly to GS-IFA-M25 T-IDs** (T03, T16–T22, T37–T47) and to the guide paragraphs. Notified bodies (DGUV Test) already check against them. The pack should include an SBOM-style list of safety software components with versions and hashes (section 2.3d).
4. **Five-year retention, designed as "at least five years"** (guide), not "up to" (German text). Records need to be tamper-evident (T42), and resets must be logged (T44).
5. **Art. 10(3) and Annex IV(m)** mean "source code or programming logic" must be producible on reasoned request for at least 10 years. LogicProof can archive human-readable programming logic per released version. On-prem fits IP concerns: the guide notes 1.1.9 "does not cover the confidentiality of data or intellectual property".
6. **Positioning for 20 Jan 2027:** standards are not yet OJ-cited and the guide is partial. Buyers face uncertainty, which favours evidence-generation tools over certified-compliance claims. Avoid "compliant with EN 50742" claims until the text is published and cited.
7. **Parser scope:** IEC 61131-3 Ed. 4 (2025), plus vendor formats (Siemens F-blocks, Rockwell safety task).

## Sources

### Part A sources (workflow, accessed 2026-12-15)
- [W1] DGUV Test news: https://www.dguv.de/dguv-test/aktuelles/details-aktuelles_710401.jsp
- [W2] EUR-Lex corrigendum to Reg. (EU) 2023/1230 (4 Jul 2023): https://eur-lex.europa.eu/eli/reg/2023/1230/corrigendum/2023-07-04/oj/eng
- [W3] IBF, postponement of MR requirements: https://www.ibf-solutions.com/en/news-and-knowledge/technical-papers-and-news-on-ce-marking/postponement-of-mr-requirements-for-cybersecurity-and-ai
- [W4] Regulation (EU) 2024/2847 (CRA): https://eur-lex.europa.eu/legal-content/EN/TXT/?uri=CELEX%3A32024R2847 (also http://publications.europa.eu/resource/celex/32024R2847)
- [W5] European Commission news, 11 Sep 2026: https://commission.europa.eu/news-and-media/news/safer-and-more-secure-digital-products-2026-09-11_en
- [W6] Commission CRA implementation factpage: https://digital-strategy.ec.europa.eu/en/factpages/cyber-resilience-act-implementation
- [W7] Hogan Lovells, CRA reporting: https://www.hoganlovells.com/en/publications/eu-cyber-resilience-act-preparing-for-vulnerability-and-incident-reporting
- [W8] Guide chapter (DGUV/IFA-hosted): https://dguv.de/medien/ifa/en/fac/industrial-security/protection_against_corruption_119_121.pdf
- [W9] IEC 62061 Ed. 2.1 preview: https://www.vde-verlag.de/iec-normen/preview-pdf/info_iec62061{ed2.1}en.pdf
- [W10] Siemens TIA Portal Openness V16 manual: https://cache.industry.siemens.com/dl/files/802/109773802/att_1007204/v1/TIAPortalOpenness_en-US.pdf
- [W11] EVS, prEN 50742:2025: https://www.evs.ee/en/pren-50742-2025
- [W12] iTeh sample of prEN 50742: https://cdn.standards.iteh.ai/samples/sist/osist-pren-50742-2026/bfbe0c977f5442d9927d380b20e9679e/osist-pren-50742-2026.pdf

### Part B sources (accessed 2026-12-15)

- S1. Regulation (EU) 2023/1230, OJ L 165, 29.6.2023, EN XHTML via Publications Office: http://publications.europa.eu/resource/cellar/51ed7804-1617-11ee-806b-01aa75ed71a1.0006.03/DOC_1 (resolved from http://publications.europa.eu/resource/celex/32023R1230; EUR-Lex HTML https://eur-lex.europa.eu/legal-content/EN/TXT/HTML/?uri=CELEX:32023R1230 returned an empty 202)
- S2. Same, DE XHTML: http://publications.europa.eu/resource/cellar/51ed7804-1617-11ee-806b-01aa75ed71a1.0004.03/DOC_1
- S3. European Commission, Machinery page: https://single-market-economy.ec.europa.eu/sectors/mechanical-engineering/machinery_en
- S4. European Commission, "Guide to the application of the Machinery Regulation (EU) 2023/1230 – TEMPORARY and PARTIAL publication": https://single-market-economy.ec.europa.eu/document/download/c36aa81c-0328-4b27-8702-d79fec52194e_en?filename=Temporary%20and%20Partial%20edition%20of%20the%20MR%20Guide%20v1.00%281%29.pdf
- S5. Guide chapter "Annex III, 1.1.9 and 1.2.1(a) & (f) – protection against corruption, Final version – 18 October 2026" (IBF-hosted copy): https://www.ibf-solutions.com/fileadmin/dateidownloads/draft-mr-protection-aginst-corruption.pdf
- S6. IBF, "Guide to the Machinery Regulation (EU) 2023/1230 – new and amended requirements" (posted 24 Nov 2026): https://www.ibf-solutions.com/en/news-and-knowledge/technical-papers-and-news-on-ce-marking/guide-to-the-machinery-regulation-eu-2023/1230-new-and-amended-requirements
- S7. IBF, "Neue Norm prEN 50742 – Schutz gegen Korrumpierung" (updated 20 Nov 2026): https://www.ibf-solutions.com/fachbeitraege/neue-norm-pren-50742-schutz-gegen-korrumpierung
- S8. Genorma, EN 50742:2026: https://genorma.com/en/standards/en-50742-2026
- S9. ISS (Serbia), project dnaSRPS EN 50742:2026: https://iss.rs/sr_Latn/project/show/iss:proj:106182
- S10. VDE Verlag, E DIN EN 50742 (VDE 0113-742):2026-03: https://www.vde-verlag.de/standards/1101006/e-din-en-50742-vde-0113-742-2026-03.html
- S11. BSI Knowledge, BS EN 50742: https://knowledge.bsigroup.com/products/bs-en-50742-safety-of-machinery-protection-against-corruption
- S12. European Commission, Harmonised standards – Machinery: https://single-market-economy.ec.europa.eu/single-market/goods/european-standards/harmonised-standards/machinery-md_en
- S13. IBF, "Machinery Regulation – Status of harmonised standards" (21 Oct 2026): https://www.ibf-solutions.com/en/seminars-and-news/news/new-machinery-regulation-status-of-harmonised-standards
- S14. Swissmem, "Teile des Leitfadens veröffentlicht, harmonisierte Normen in Sichtweite" (29 Nov 2026): https://www.swissmem.ch/de/wissen/eu-maschinenverordnung-2023/1230-teile-des-leitfadens-veroeffentlicht-harmonisierte-normen-in-sichtweite.html
- S15. DGUV Test / IFA, GS-IFA-M25 "Grundsätze für die Prüfung und Zertifizierung des Schutzes vor Korrumpierung", Stand 07-2026: https://www.dguv.de/medien/dguv-test-medien/_pdf_zip_doc_ppt/pruefgrundsaetze/ifa/gs-ifa-m25_e_protokoll.pdf
- S16. DGUV Test, FAQ zur EU-Maschinenverordnung: https://www.dguv.de/dguv-test/prod-pruef-zert/konform-prod/maschinen/eu-maschinenverordnung/faq-zur-eu-maschinenverordnung/index.jsp
- S17. Joint industry position "Request for postponement of the application of cybersecurity provisions in the Machinery Regulation" (2026-01-19): https://www.cema-agri.org/images/publications/News/2026-01-19-Joint_industry_Position_on_cybersecurity_provisions_in_the_Machinery_Regulation.pdf
- S18. IBF, "Verschiebung MVO-Anforderungen an Cybersecurity und KI": https://www.ibf-solutions.com/fachbeitraege/verschiebung-mvo-anforderungen-an-cybersecurity-und-ki
- S19. EGMF Activity Report 2026: https://egmf.org/wp-content/uploads/EGMF-Activity-Report-2026.pdf
- S20. European Parliament OEIL, Omnibus IV document summary: https://oeil.europarl.europa.eu/oeil/en/document-summary?id=1888119
- S21. EUROGIP, "Machinery Regulation 2023/1230: what the Digital Omnibus on AI changes": https://eurogip.fr/en/machinery-regulation-2023-1230-what-the-digital-omnibus-on-ai-changes/
- S22. ISO 13849-1:2023 redline sample (iTeh): https://cdn.standards.iteh.ai/samples/73481/53161c0051c842dfa32a139fd0729a4c/ISO-13849-1-2023.pdf
- S23. DGUV/IFA, "Fourth edition of EN ISO 13849-1 – Most important new features in 2023 at a glance": https://publikationen.dguv.de/widgets/pdf/download/article/4894
- S24. D. Nix, "Safety of Machinery – Does ISO 13849-1:2023 work for you?" IEEE SCV PSES, 14 Jun 2023: https://r6.ieee.org/scv-pses/wp-content/uploads/sites/17/2023/11/Safety-of-Machinery-Does-ISO-13849-1-2023-work-for-you-DNix-2023-rev2.pdf
- S25. IFA Report 1/2020e, "Practicable implementation of the requirements concerning safety-related embedded software to EN ISO 13849-1" (Aug 2021): https://publikationen.dguv.de/widgets/pdf/download/article/4343
- S26. IFA, "Safety-related application software for machinery – The IFA matrix method (IFA Report 2/2016)": https://dguv.de/ifa/fachinfos/arbeiten-4-0/industrie-4-0/sicherheitsbezogene-maschinensoftware/index-2.jsp
- S27. IEC 61508-3:2010 preview (TOC), VDE Verlag: https://www.vde-verlag.de/iec-normen/preview-pdf/info_iec61508-3%7Bed2.0%7Db.pdf
- S28. exida blog, J. Yozallinas, "So What's an Impact Analysis?" (6 Mar 2013): https://www.exida.com/Blog/so_whats_an_impact_analysis
- S29. Myklebust, Stålhane, Hanssen, Haugset, "Change Impact Analysis as required by safety standards, what to do?" (PSAM12, 2014): https://www.sintef.no/globalassets/_div.-opprydding-2023/change-impact-analysis-and-safescrum_psam12.pdf
- S30. IEC Webstore, IEC 61131-3:2025: https://webstore.iec.ch/en/publication/68533
- S31. IEC Webstore, IEC TS 63074:2023 (search result only, not fetched): https://webstore.iec.ch/en/publication/69228
- S32. PLCopen Safety v2.0 release note (search result only, not fetched): https://plcopen.org/node/186
- S33. TÜV SÜD press release July 2026 (403, snippet only): https://www.tuvsud.com/en/newsroom/press-releases/2026/july/the-biggest-challenges-in-implementing-the-machinery-regulation ; TÜV SÜD knowledge hub (403): https://www.tuvsud.com/en-us/knowledge-hub/articles/new-eu-machinery-regulation-what-you-need-to-know
- S34. UK DBT Notice of Publication 0155/26 (26 Nov 2026): https://assets.publishing.service.gov.uk/media/6b07150fc49f083f621bd6fd/0155_26_Machinery_Notice_of_Publication.pdf
