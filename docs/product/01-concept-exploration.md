# 01 — Concept exploration (Phase 1)

| | |
|---|---|
| **Status** | Draft for GATE 1 |
| **Date** | 2026-12-15 |
| **Author** | Product lead (Claude), for the founder |
| **Inputs** | `LOGICPROOF_MASTER_PROMPT.md` §2, §5, §9–§14; `docs/research/00`–`07`; GATE 0 decision in `docs/STATUS.md` |
| **Next** | `docs/product/02-PRD.md`, then GATE 1 |

**How to read this file.**
- Every factual statement points to a research file, e.g. "(research/04 §2.4)". The research files hold the URLs and access dates.
- **H:** marks a hypothesis. It must be tested with customers before we rely on it.
- `UNVERIFIED` marks a fact we could not confirm. Do not repeat it in sales material.
- Wording rule (master prompt §2.7): LogicProof *flags*, *suggests* and *produces evidence*. It never *certifies* or *guarantees* anything. The engineer and the vendor acceptance procedure decide.

---

## 0. Summary (one page)

**Recommendation.** Keep the GATE 0 direction, with four sharpening changes:

1. **Core product = change-impact assistant for safety acceptance** (reframe G below). It answers the question that the Siemens safety manual leaves to the user: "determine the safety-related project data affected by [the changes] (impact analysis). This can also be safety-related project data that has not been changed" (research/04 §2.8, Siemens V21.1 §11.10, lead-verified).
2. **Sell it on saved revalidation effort, not on compliance** (reframe H as the value message). The functional-safety standards *already* require impact analysis and scoped re-test for every change (research/00 insight 7). MR Recital (26) gives a legal basis for not re-testing unaffected parts (research/01 §B1). The evidence pack is a by-product, because IndustrialFlow already sells signed packs, SBOM/VEX and four-eyes release (research/04 §2.4).
3. **Deliver it as a pull-request-style safety review** (reframe A as the UX), with the release record, identification manifest and ledger (reframes C, D) as outputs, and a small field-reconciliation feature (reframe F) in v1 as a *Should*.
4. **Use careful words.** "Acceptance" is the engineer's act under the vendor procedure. Siemens forbids using Openness "to execute checks or generate data for the acceptance/approval of a fail-safe system" (research/01 A-7; V16 Openness manual, not re-checked for V19+), and the V21.1 safety manual adds that "the use of Openness in productive operation is not permitted" (research/02, lead-verified). So the product name and UI must say *impact analysis for acceptance* ("Auswirkungsanalyse zur Abnahmevorbereitung"), never *acceptance tool*. Our output is reviewed by a human and cross-checked against the vendor's own compare (Section 2.3).

**Why this wins on the evidence.**
- No commercial product found maps a PLC change to the *safety functions* it affects, and none traces impact through standard code (research/04 §1, §3). One open-source prototype, INTERLOCK, does it for Rockwell ladder only (research/04 addendum).
- The method gap is documented by SINTEF ("no guidance on how this analysis shall be carried out") and by the vendor manuals (research/01 §B5, research/07 "Change handling").
- Siemens only *prints a list* of standard tags read by the safety program; it does not trace what upstream standard logic writes them (research/04 §2.8, §11.9). That is our wedge.

**8-week pilot (Section 5.1).** One Siemens S7-1500F machine type, one accepted baseline plus one to three real changes, the customer's safety-function list and validation plan. Output: an impact-analysis record per change, a suggested revalidation scope, a reconciliation against the Siemens compare, and a draft release record. Delivered first as a *concierge* service with early scripts (Section 6).

**Biggest risks.** Willingness to pay; Siemens building it; tool-qualification and liability; Openness licensing; patent EP2495625 (research/00 "Biggest risks").

---

## 1. Problem reframes

### 1.1 The eight reframes

Each reframe is a different answer to "what is the product?". Effort scale: **S** ≤ 1 person-month, **M** 1–3, **L** 3–9, **XL** > 9 person-months (to a sellable v1; *H:* rough estimates, no team data yet).

#### A. Safety-aware code review
*"A pull request for PLC changes, where safety-relevant hunks are highlighted."*

| Aspect | Assessment |
|---|---|
| Who pays | Head of controls, from the engineering-tools budget (research/07 "Budget ownership", weak signal). |
| Why now | Git-style PLC tools are spreading (Copia, CodeShuttle, octoplant) (research/04 §2.1–2.3). Engineers start to expect review UX. |
| Moat | Weak alone. Copia, CodeShuttle and SDA already render diffs; CodeShuttle is already F-block-aware (research/04 §2.3). Highlighting F-blocks is easy to copy. |
| Effort | M (diff + rendering), L if it includes real impact analysis. |
| Risks | Becomes a feature of Copia/CodeShuttle. Price anchored by CodeShuttle at "ab 45 € pro Nutzer und Monat" (research/04 §2.3). |
| Verdict | **Good UX form, weak product.** Use it as the shape of the review screen. |

#### B. Continuous safety-impact CI
*"A required check in the PLC pipeline that fails when a change touches a safety function without sign-off."*

| Aspect | Assessment |
|---|---|
| Who pays | Head of controls / automation DevOps owner. |
| Why now | Copia Actions (launched 2026-05-26) lets third-party checks be required before merge (research/04 §2.1). IndustrialFlow runs Jenkins pipelines for PLC projects (research/04 §2.4). |
| Moat | Medium: the check itself needs our engine. The channel belongs to others. |
| Effort | M on top of the engine (the engine is L–XL). |
| Risks | Many machine builders do not run CI. A vendor survey suggests mixed practice: "IT version control (44%), manual spreadsheets (40%), informal file saving on personal drives (27%)" (research/07 P3, `UNVERIFIED`, US end users). |
| Verdict | **Channel, not product.** Ship a CLI that can run as a check (PRD F-072). |

#### C. Machine software passport
*"For every machine serial number: which safety software, which signatures, which SBOM, readable at the machine."*

| Aspect | Assessment |
|---|---|
| Who pays | R&D / product compliance; MR and CRA costs are framed at "platform architecture" level (research/07 "Budget ownership", inference). |
| Why now | MR applies from 20 Jan 2027. 1.1.9 ¶4: the machine "shall identify the software installed on it that is necessary for it to operate safely" (research/01 §B1). GS-IFA-M25 T03 asks for hash-based identification; T46/T47 ask for human-readable version and configuration (research/01 §B3). |
| Moat | Low. IndustrialFlow claims "version evidence per machine" mapped to MR 1.1.9 (research/04 §2.4). The S7-1500F can show its collective signature on the display or web server (research/07 "Signature hierarchy", snippet). |
| Effort | S–M. |
| Risks | The legal duty is on the *machine*, and the guide says identification "should not require special engineering tools" (research/01 §B4). An engineering-side passport alone does not meet the duty. |
| Verdict | **Useful by-product.** Generate the manifest content the machine must show (PRD F-052). |

#### D. Change evidence ledger
*"A tamper-evident, five-year record of every safety-software version and intervention."*

| Aspect | Assessment |
|---|---|
| Who pays | CE-Koordinator / quality, with R&D budget (research/07 "Persona signals"). |
| Why now | 1.2.1(f) tracing log; the guide says "at least five years", "irrelevant who made the change", and the log must reflect "the actual status" (research/01 §B4). |
| Moat | Very low. IndustrialFlow ("unveränderliches Audit-Log"), Pilz MYZEL ("audit log … records every action"), octoplant (audit-trail reports) (research/04 §2.2, §2.4, §2.10). |
| Effort | M. |
| Risks | Same as C: the machine must collect the evidence; GS-IFA-M25 T35 wants logs collected automatically "ohne Mitwirkung durch Benutzer" (research/01 §B3). An off-machine ledger is supporting evidence only. |
| Verdict | **Necessary plumbing, not a differentiator.** Build a solid append-only log (PRD F-055), do not lead with it. |

#### E. Safety-function traceability graph
*"A living model: safety function ↔ sensors ↔ logic ↔ actuators ↔ validation tests, kept in sync with the code."*

| Aspect | Assessment |
|---|---|
| Who pays | Functional-safety lead; hard to budget as a standalone "model". |
| Why now | ISO 13849-1:2023 adds software requirements (Clause 7) and a functional safety plan covering modification (G.5) (research/01 §B5). |
| Moat | High *once filled with customer data* (switching cost). |
| Effort | L. |
| Risks | Siemens' Safety Validation Assistant already models safety functions "from the sensor to the actuator" inside TIA (research/04 §2.8). Mapping effort may kill adoption if it is manual. |
| Verdict | **The core data asset, not the product.** It powers G and H. |

#### F. Field-change guardrail (reconciliation)
*"Compare what is running in the field with what was released; flag unexplained divergence."*

| Aspect | Assessment |
|---|---|
| Who pays | Service organisation of the machine builder; possibly the operator. |
| Why now | Signals: field-edited copies outrunning the archive, OEM programs "silently modified in the field" (research/07 P4, P5, content-marketing snippets). The guide: "It is irrelevant who made the change … the tracing log reflects the actual status" (research/01 §B4). |
| Moat | Medium. OT-security tools detect *that* logic changed on the network (research/04 §2.12); octoplant verifies running vs intended version (research/04 §2.2). None says what it *means for safety*. |
| Effort | M (uses G's engine). |
| Risks | Needs access to as-found data on site; the operator, not the builder, may own the problem (DGUV FAQ: changes below substantial modification fall under BetrSichV, research/01 §B4). |
| Verdict | **Small v1 feature (Should), larger later module.** |

#### G. Change-impact assistant for safety acceptance (GATE 0 direction)
*"For each change: which safety functions are affected (also via standard code and unchanged blocks), why, and what must be re-validated. Output: a reviewable record that follows the vendor's acceptance-of-changes steps."*

| Aspect | Assessment |
|---|---|
| Who pays | Head of controls (economic buyer, *H*); safety engineering as champion (research/07 "Implications"). |
| Why now | (1) Every safety change already needs an impact analysis: Siemens §11.10 step 2, Rockwell "revalidate all affected elements … as determined by the impact analysis" (snippet), IEC 61508-3 7.8, ISO 13849-1 measures 1.7/2.9, IFA MM_1/MM_2 (research/01 §B5; research/07 "Change handling"). (2) MR from 20 Jan 2027 adds urgency (research/01 A-1). (3) Text formats (SIMATIC SD in V20/V21) lower parsing cost (research/02 §1.3). |
| Moat | High *if deep*: SimaticML LAD/FBD semantics, cross-scan and cross-task slicing, real-project validation, trust and workflow (research/00 insight 2, research/03 "Gap"). The idea itself is copyable (INTERLOCK). |
| Effort | L–XL. |
| Risks | Tool qualification and liability (Siemens S070: external tools on safety data must meet "requirements for offline support tools according to IEC 61508-3", research/04 §2.8). Openness rules (research/02 §1.4). Patent EP2495625 (research/06 §4). |
| Verdict | **Core product.** |

#### H. Revalidation-scope optimizer
*"Tell me which validation tests I must repeat, and which I can justify not repeating."*

| Aspect | Assessment |
|---|---|
| Who pays | Head of controls and project managers (commissioning time is money), plus safety lead. |
| Why now | IFA MM_1: decide "what tests are to be repeated on what levels of the V model"; criteria include "Repetition only of the tests designated as being of high priority" (research/07 "IFA guidance"). Rockwell: "if your validation plan does not require revalidation of unchanged elements, your certification effort can be reduced" (research/07, snippet). MR Recital (26) (research/01 §B1). |
| Moat | High: needs G's engine *and* the customer's test ↔ safety-function mapping. |
| Effort | L (on top of G). |
| Risks | "Optimizer" sounds like "skip tests", which is the most liability-sensitive claim. Must be worded as *suggested scope with reasons*, decided by the engineer. Needs a validation plan with test cases linked to safety functions; many customers may not have one (research/00 unknown 3). |
| Verdict | **The ROI message of G.** Built as part of G (PRD F-035). |

### 1.2 Comparison table (weighted scoring)

Scores 1–5, where 5 is best for LogicProof. Weights reflect a venture-style strategy: a defensible product first, fast revenue second. All scores are the product lead's judgement based on the cited research, so they are *H*.

| Criterion | Weight | What 5 means |
|---|---|---|
| Pain and urgency | 20% | Required today by standards or vendor manuals, and by MR from 20 Jan 2027 |
| Differentiation and moat | 20% | No competitor does it; hard to copy |
| Buyer clarity and willingness to pay | 15% | Clear budget owner; value can be measured in money |
| Time to value in an 8-week pilot | 15% | Customer sees value on their own project within 8 weeks |
| Build effort | 10% | Small effort (5 = S, 1 = XL) |
| Resilience to Siemens | 10% | Siemens is unlikely to ship it soon, or we stay useful if they do |
| Liability and qualification risk | 10% | Low risk (5 = low) |

| Reframe | Pain | Moat | Buyer/WTP | Pilot TTV | Effort | Siemens | Liability | **Weighted** | Effort size |
|---|---|---|---|---|---|---|---|---|---|
| A Safety-aware code review | 3 | 3 | 2 | 3 | 3 | 2 | 4 | **2.85** | M–L |
| B Continuous safety-impact CI | 2 | 3 | 2 | 2 | 3 | 4 | 3 | **2.60** | M (+ engine) |
| C Machine software passport | 4 | 2 | 3 | 4 | 4 | 2 | 4 | **3.25** | S–M |
| D Change evidence ledger | 4 | 1 | 3 | 4 | 4 | 3 | 3 | **3.05** | M |
| E Safety-function traceability graph | 3 | 4 | 2 | 2 | 2 | 2 | 4 | **2.80** | L |
| F Field-change guardrail | 3 | 3 | 2 | 3 | 3 | 3 | 3 | **2.85** | M |
| **G Change-impact assistant for acceptance** | 5 | 5 | 3 | 4 | 2 | 3 | 2 | **3.75** | L–XL |
| H Revalidation-scope optimizer | 4 | 4 | 4 | 3 | 2 | 3 | 2 | **3.35** | L (on G) |

**Sensitivity check.** With "speed to revenue" weights (Pain 20%, Moat 10%, Buyer 20%, TTV 20%, Effort 20%, Siemens 5%, Liability 5%), G still leads (3.55), but C (3.50) and D (3.40) come close. Meaning: the passport and ledger are the *fast-revenue fallback*, but they are already commoditised by IndustrialFlow and others. We should only fall back to them if interviews show nobody pays for impact analysis.

### 1.3 Recommendation

**Build G, sell H, ship A as the UX, produce C and D as outputs, add a small F.**

| Layer | Reframe | Role in v1 |
|---|---|---|
| Engine | G (+ E as the data model) | Slicing, semantic diff, impact with explanation paths |
| Value message | H | "Repeat the right tests, with a written reason for the rest" |
| UX | A | Pull-request-style review of one change, with four-eyes approval |
| Outputs | C, D | Release record, identification manifest, append-only log |
| Expansion seed | F | Compare as-found signatures/exports with the released baseline (Should) |
| Channel | B | CLI usable as a Copia Actions / Jenkins check (Could for v1) |

**Where this challenges the GATE 0 direction (with evidence):**
1. *Headline message.* GATE 0 leads with "audit-ready evidence". The research says the evidence pack is contested (research/00 insight 9). We lead with impact and revalidation scope instead.
2. *Wording.* "Acceptance assistant" can be read as "the tool accepts". Given Siemens' Openness restriction (research/01 A-7) and S070 (research/04 §2.8), we say "impact analysis for acceptance".
3. *Export path.* GATE 0 assumes an Openness agent. Because of Siemens' rules and open licence question L-02 (docs/legal/OPEN_QUESTIONS.md), the pilot default is **user-made exports** (SimaticML or SIMATIC SD via VCI). The agent is optional and read-only. Open technical question: can F code blocks (F_LAD/F_FBD) be exported to SIMATIC SD at all? (`UNVERIFIED`, research/02 §1.3.)
4. *Field reconciliation earlier.* It moves from "later" to a v1 *Should*, because the guide's "actual status" rule creates a gap that a pure engineering tool cannot close alone (research/01 §B4).
5. *Rockwell order.* Siemens-first stays. But INTERLOCK shows Rockwell L5X is the easiest format to prototype on, and L5X marks safety explicitly (research/02 §2.2). If interviews show a Rockwell-heavy ICP, we can swap the order at low cost.

---

## 2. First-principles check: what does a safety engineer need to sign off a change?

### 2.1 The minimum information (sign-off checklist)

This checklist is derived from the Siemens acceptance-of-changes procedure (research/07 "Change handling"; research/04 §2.8), IFA MM_1/MM_2 (research/01 §B5), MR Recital (26) and Annex IV (research/01 §B1). It is what LogicProof must help produce. Items marked **[V]** come from the vendor procedure and stay the engineer's job; LogicProof only supports them.

| # | Question the signer must answer | Source of the requirement | Who/what provides it today | LogicProof support |
|---|---|---|---|---|
| 1 | **Which accepted version is the baseline?** (collective F-signature, safety printout, archived project) | Siemens: compare against the *accepted* program (research/07) | Engineer finds the archived project and printout | Stores baseline with hashes and the human-confirmed signature |
| 2 | **What exactly is the new version?** (signatures, hashes) | Same | Safety printout of new version | Records input hashes; shows API signature as "first indication" only (research/02 §1.4) |
| 3 | **What changed inside the safety program?** (F-blocks, F-I/O parameters, HW config, communication) **[V]** | Siemens §10.5 compare "F-blocks relevant for certification" | Vendor compare editor | Independent structural diff, **reconciled against the vendor compare** |
| 4 | **What changed in standard code that feeds the safety program?** (tags read by the safety program and their upstream writers; HMI-writable paths) | Siemens S015 plausibility warning, §11.9 tag list (research/04 §2.8) | Printed tag list; manual reading | Upstream trace from each standard tag read by the safety program |
| 5 | **Why was the change made, and who authorised it?** | Rockwell: "document all program edits, which include … Authorization, Impact analysis" (research/07, snippet) | Ticket, e-mail, memory | Links reason and requester to the change record |
| 6 | **Which safety functions are affected, and why?** Including via *unchanged* blocks | Siemens §11.10 step 2 (research/04 §2.8); "Rückwirkungsfreiheit" check (research/07) | Engineer judgement | Affected / not affected / unknown per safety function, with evidence path |
| 7 | **Which safety functions are not affected, and why not?** | MR Recital (26); IFA MM_1 (research/01 §B1, §B5) | Rarely written down (*H*) | Written reason per unaffected function (no path from any change) |
| 8 | **Did any safety limit, timer preset or parameter change?** | MR 1.2.1(d) limits of safety functions; guide: "minimum and maximum values" are interventions (research/01 §B1, §B4) | Manual reading | Flags parameter and timing changes on safety paths |
| 9 | **Does the change alter I/O addressing or wiring?** **[V]** | Siemens S071 wiring test (research/07) | Engineer | Flags address changes; suggests wiring test |
| 10 | **Must the risk assessment or SRS be updated? Is it a substantial modification?** | MR Art. 3(16), Art. 18 (research/01 §B1) | CE-Koordinator | Prompts the question; does not answer it |
| 11 | **Which validation tests must be repeated, and which new tests are needed?** | IFA MM_1; Rockwell modification impact test (research/07) | Engineer judgement | Suggested scope with reasons, from the test ↔ function mapping |
| 12 | **Were the tests run and passed?** **[V]** | Siemens: "Funktionstest der geänderten … F-Bausteine" (research/07) | Test record | Stores references to the customer's test results; does not run tests |
| 13 | **What could the analysis not see?** (protected blocks, unsupported constructs) | Soundness principle (research/03 "Recommended approach" B) | Not stated today | Coverage and limitations statement on every record |
| 14 | **Who reviewed and who approved, independently?** | IEC 62061:2021 independence for SW verification (research/01 A-6) | Signatures on paper | Four-eyes approval with roles, reasons, timestamps |
| 15 | **What must be updated after release?** (signature per machine serial, manual, identification data) | MR 1.1.9 ¶4, 1.2.1(f); GS-IFA-M25 T03, T46 (research/01 §B1, §B3) | Spreadsheets (*H*) | Release ↔ serial mapping, identification manifest |

### 2.2 What would make sign-off 10× faster *and* more trustworthy?

We do not know today's baseline time. It is interview question 1 (research/00 "Unknowns"). "10×" is therefore a design goal, not a claim. A simple time model helps us measure it in the concierge pilot:

`T_signoff = T_find_changes + T_impact + T_scope + T_test + T_document + T_approve`

| Lever | Cuts | How | Trust effect |
|---|---|---|---|
| 1. Pre-computed impact with evidence paths | T_impact | Slicing from safety outputs back through standard code, across scans and tasks (research/03 §B) | Each finding has a path the engineer can check in seconds |
| 2. Noise-free semantic diff | T_find_changes, T_impact | Diff the normalised IR, not XML; detect pure refactorings as "behaviour unchanged" with BDD/SAT (research/03 §D) | Fewer false alarms; reviewers stop ignoring the tool |
| 3. Map once, reuse every change | T_scope | Safety function ↔ I/O ↔ test mapping is stored and versioned | Mapping is reviewed once, then reused consistently |
| 4. Independent cross-check with the vendor compare | T_find_changes | Our change set must match the Siemens compare; any mismatch blocks approval until explained | Two independent methods must agree (analogue: ISO 26262 tool-error detection, Section 3.2) |
| 5. "Unchanged since last accepted" proofs | T_impact, T_test | Hash and semantic equality per safety function | Gives a written basis for not re-testing (Recital 26) |
| 6. Review and approval in one place | T_approve | Dispositions, comments, four-eyes, stale-approval reset | No lost e-mails; approvals bound to exact input hashes |
| 7. Evidence assembled automatically | T_document | Record generated from the review, in DE and EN | Same structure every time; easy for assessors |
| 8. Conservative by default | — | Unknown constructs *widen* the slice and are reported (research/03 "Soundness rule") | Errors go towards "too much flagged", not "missed" |

The biggest *time* lever is probably 5 + 3 (fewer tests re-run). The biggest *trust* lever is 4 + 8. Both are *H* until the concierge pilot measures them.

### 2.3 Design principles that follow

1. **Vendor-anchored.** The vendor compare and safety printout stay the authority for *what changed*. LogicProof adds *what it means* and reconciles with the vendor result. This respects Siemens' rule that Openness must not generate acceptance data (research/01 A-7).
2. **Over-approximate, then explain.** A false "affected" costs minutes. A false "not affected" can cost a life. Soundness up to declared coverage (research/03 §B).
3. **The human decides, the record shows it.** Every suggestion has a disposition by a named person.
4. **Bind everything to hashes.** Approvals, mappings and reports refer to exact input hashes; any change invalidates them.
5. **Say what we did not see.** Coverage statement on every output.

---

## 3. Lessons from analogous fields

These lessons use well-known public practice. Clause numbers and dates that we did not check against the primary text are marked `UNVERIFIED`.

### 3.1 Avionics: DO-178C change impact analysis

- **What they do.** DO-178C requires bidirectional traceability between requirements, code and tests. For modified software, an impact analysis identifies the affected requirements, code and tests, and the re-verification needed. (The clause that covers modifications of previously developed software is usually cited as 12.1.1: `UNVERIFIED`.) Tool qualification is in DO-330, with five Tool Qualification Levels (TQL-1 to TQL-5); a tool that can only *fail to detect* an error is in the lowest-rigour group (exact table `UNVERIFIED`).
- **Lessons for LogicProof:**
  1. Traceability is the asset; impact analysis is a *query* over it. This confirms E as the data model behind G.
  2. Impact analysis is a *document reviewed by people*, not a tool verdict. Our record must read like one.
  3. Design LogicProof so its failure mode is "missed detection", never "introduced error" (read-only, never writes to PLC projects). That keeps qualification effort lowest.

### 3.2 Automotive: ISO 26262 tool qualification (TI / TD / TCL)

- **What they do.** ISO 26262-8 (clause 11) rates a tool by **Tool Impact** (TI1: no possible impact; TI2: possible) and **Tool error Detection** (TD1: high confidence that tool errors are prevented or detected, up to TD3). TI and TD give a **Tool Confidence Level** (TCL1–TCL3). TCL1 needs no qualification. (Well-known structure; exact table text `UNVERIFIED` here.)
- **Lessons:**
  1. LogicProof is TI2 (a missed impact could let an error through).
  2. We can argue **TD1** if independent measures catch our errors: (a) reconciliation with the vendor compare, (b) the mandatory functional test of changed safety blocks (research/07 "Change handling"), (c) human review of every finding. This makes reconciliation (PRD F-038) a *qualification feature*, not just a UX feature.
  3. Write the "tool use case" document early: which inputs, which outputs, which checks catch which tool errors.

### 3.3 IEC 61508-3: offline support tools T1 / T2 / T3

- **What it says.** IEC 61508-3 (clause 7.4.4, `UNVERIFIED` clause number; the text was not read, research/01 §B5) classes offline tools as: **T1** generates no outputs that can contribute to the executable code; **T2** supports test or verification, and its errors can *fail to reveal* defects but cannot create them; **T3** generates outputs that can contribute to executable code (e.g. compilers). Siemens points external tools to these requirements (S070, research/04 §2.8). Siemens' Safety Validation Assistant is reported as "T2" (research/04 §2.8, third-party report). Beckhoff calls its TwinSAFE XML *import* interface a T3 tool (research/02 §4).
- **Lessons:**
  1. Aim for **T2** and stay there: read-only, no import back into TIA or Studio 5000, no code generation. (PRD non-goals.)
  2. T2 tools need a specification, a user manual and evidence of fitness (`UNVERIFIED` detail). Plan a "tool safety manual" and a validation report from the seeded-mutation suite (PRD NFR-080).
  3. This is an **assumption pending review** by a functional-safety expert (open question L-03).

### 3.4 Medical devices: FDA "Deciding When to Submit a 510(k) for a Software Change to an Existing Device"

- **What it does.** A final FDA guidance (2017; exact date `UNVERIFIED`) gives a flowchart of questions to decide whether a software change could significantly affect safety or effectiveness, and therefore needs a new submission. The manufacturer documents the reasoning even when no submission is needed (well-known practice; exact wording `UNVERIFIED`). FDA later introduced "predetermined change control plans" for some device software (`UNVERIFIED` scope and dates).
- **Lessons:**
  1. A **structured decision path with a written rationale** beats free text. Our record should ask fixed questions per change (parameter? logic? I/O? HMI path? new hazard?) and store the answers.
  2. The same pattern fits MR "substantial modification" (Art. 3(16)): LogicProof can *prompt* the question with facts, but the CE-Koordinator answers it (PRD F-036, a Should feature).
  3. "Predetermined change envelopes" map to MR Recital (32): the risk assessment "should also address future updates … which are foreseen" (research/01 §B1). Later idea: let customers declare allowed parameter ranges in advance and flag changes outside them.

### 3.5 Semiconductors: ECO flows and logic equivalence checking

- **What they do.** Chip teams use logic equivalence checkers (e.g. Cadence Conformal, Synopsys Formality) to prove that two netlists behave the same. They first match "key points" (registers, ports) by name, then compare the logic cones between them with BDD/SAT. Engineering change orders (ECOs) are small, targeted edits that are re-checked this way. This is accepted sign-off practice in the industry.
- **Lessons:**
  1. PLC scan logic is very close to this model: persistent variables are registers; each scan is combinational logic. **Match state variables by name, then compare each variable's next-state logic.** This is exactly research/03 §D step 3.
  2. Report "non-equivalent points" with a small counter-example, not a wall of diffs.
  3. Equivalence proofs on Boolean logic are complete and cheap. A "behaviour unchanged" verdict for refactored rungs is a strong, explainable trust signal (INTERLOCK caps exhaustive checks at 2^20, research/03 §D).

### 3.6 Code review: GitHub pull-request UX

- **What they do.** File tree with changed files, per-file "Viewed" checkbox, inline comments, required reviewers, CODEOWNERS, required status checks, and an option to dismiss stale approvals when new commits arrive.
- **Lessons:**
  1. Per-safety-function "reviewed" checkboxes, with progress ("7 of 9 affected functions reviewed").
  2. **Safety-function owners** like CODEOWNERS: the owner of SF-03 must approve changes that affect SF-03 (configurable).
  3. **Stale-approval reset**: any change to inputs, mapping or rule set invalidates approvals (PRD FR-054).
  4. Required checks: our CLI as a required check in Copia Actions or Jenkins.

### 3.7 Supply-chain attestations: in-toto, SLSA, Sigstore

- **What they do.** in-toto defines signed *attestations*: a statement with *subjects* (artefact digests) and a typed *predicate* (what was done), usually in a DSSE envelope. SLSA defines provenance levels for builds. Sigstore offers keyless signing with a public transparency log (Rekor), which needs network access.
- **Lessons:**
  1. Use the **in-toto statement format** for our records: subject = SHA-256 of each export; predicate = "impact analysis v1", "approval", "release". Standard formats help assessors and partners (IndustrialFlow, Copia) verify without our software.
  2. **Do not depend on public Sigstore infrastructure by default.** It sends metadata to a public log, which conflicts with ground rule 4 (customer IP stays on premises). Use offline keys or the customer's PKI; a local hash chain gives tamper evidence (PRD F-055).
  3. Reproducibility like SLSA: record tool version, rule-set version and input hashes so anyone can re-run and get the same output hash (master prompt §9).

---

## 4. Modern techniques: real help or fashion?

| Technique | Verdict | Reason | Where in plan |
|---|---|---|---|
| **Incremental computation (salsa-style)** | **Helps, later.** Design for it now. | 2,000 POUs in < 5 min is reachable with batch analysis. Incrementality matters for interactive re-analysis and the TIA Add-In idea. truST already uses logos + rowan + salsa in Rust (research/05 §2). Make every analysis step a pure function keyed by content hash, so salsa can be added without redesign. | Architecture (Phase 2); v1.x |
| **WebAssembly** | **Mostly fashion for the core; one real use.** | The core runs on a server or laptop; WASM adds nothing there. Real use: a **self-verifying evidence-pack viewer** (single HTML file that checks hashes and renders the graph offline, for an assessor without LogicProof). | Could, post-v1 |
| **Graph database (e.g. Neo4j) vs embedded graph** | **Reject the graph DB for v1.** | The dependence graph is computed per version, immutable and analysed in memory. An embedded graph library plus content-addressed files plus PostgreSQL for workflow metadata is simpler, faster to install on-prem, and easier to make deterministic. | ADR in Phase 2 |
| **Local LLMs for explanation only** | **Could, later, opt-in.** | Can turn evidence paths into plain DE/EN sentences. Risks: hallucination in a safety context; GPU needs (IndustrialFlow's local option needs ≥ 24 GB VRAM, research/04 §2.4); patent EP3647943 covers ML deciding whether a change affects safety (research/06 §4), so ML must never decide. Template-based deterministic explanations come first. | Won't v1 (PRD F-076) |
| **Attestations (in-toto style, DSSE, offline signing)** | **Helps now.** | Standard, verifiable, tamper-evident records. Low cost. Differentiates from PDF-only packs. | Must v1 (PRD F-051, F-056) |
| **BDD/SAT for semantic diff** | **Helps now, for Boolean logic.** | Classifies changes as unchanged / strengthened / weakened / mixed (research/03 §D). Cuts false alarms from refactorings. Arithmetic and timers: report "changed" conservatively; SMT later. | Should v1 (PRD F-033) |
| Formal model checking (ESBMC, Kind 2) | Helps, but v2. | Research says scalability, environment models and LD coverage are unsolved (research/03 "Unsolved problems"). | Won't v1 |
| tree-sitter | Helps for editor/UI highlighting; not the analysis parser. | Research recommends a hand-written parser over a lossless CST for analysis (research/05 §5). | Phase 2 ADR |
| Vector DB / RAG / "AI agents" | Fashion here. | No retrieval problem to solve; adds non-determinism. | Reject |
| Blockchain / distributed ledger | Fashion here. | A local hash chain plus signatures gives tamper evidence without network or third parties. | Reject |
| PLC simulation (e.g. PLCSIM Advanced) for running tests | Real, but later. | Would help execute regression tests; IndustrialFlow already targets it (research/04 §2.4). Out of scope for a T2 analysis tool in v1. | Post-v1 partner option |

---

## 5. Wedge and expansion

### 5.1 The wedge: 8-week pilot scope

**Target customer (*H*).** DACH machine builder, Siemens S7-1500F with TIA V19–V21, one machine type with at least one real post-acceptance safety change, a named safety engineer and head of controls, and a written list of safety functions (SRS or risk assessment).

**Inputs from the customer.**
1. Accepted baseline: TIA project archive or exports, plus the safety printout (signature).
2. One to three changed versions (real changes since acceptance).
3. Safety-function list (Excel/CSV) and, if it exists, the validation plan with test cases.
4. The Siemens compare result for each change (PDF or screenshot), produced by the customer.

**Outputs to the customer.**
1. Per change: an impact-analysis record (DE or EN) with affected / not affected / unknown per safety function, evidence paths, standard-code feeders, unchanged-but-affected blocks, parameter and timing changes, coverage statement.
2. Suggested revalidation scope per change, with reasons (and reasons for tests not suggested).
3. Reconciliation of our change list with the Siemens compare.
4. A draft release record and identification manifest for one machine serial.
5. A short findings report: time spent, what the customer's engineer agreed or disagreed with.

**Week plan.**

| Week | Activity | Exit check |
|---|---|---|
| 0 | NDA, data-handling agreement, pilot fee; agree success criteria | Signed |
| 1 | Kick-off on site; collect exports and documents; record the customer's *current* time for the last change (baseline) | Exports parse; baseline time recorded |
| 2 | Build the safety-function ↔ I/O map with the safety engineer; import validation plan | Map reviewed by customer |
| 3–4 | Analyse change 1; review session with customer (findings walk-through) | Customer dispositions every finding |
| 5–6 | Analyse changes 2–3; refine rules and templates | Same |
| 7 | Release record and manifest draft; reconciliation with Siemens compare | Customer review |
| 8 | Results review: metrics, value, price discussion | Go/no-go on paid continuation |

**Success criteria (*H*, to agree with each customer).**
- Zero affected safety functions that the customer's own analysis found and we did not (no known misses).
- The customer's engineer judges ≥ 80% of our "affected" flags as correct or useful (false-positive tolerance per master prompt M4: ≤ 20%).
- Measured reduction of impact-analysis plus documentation time vs the recorded baseline (target to be set per customer; we do not have a baseline number).
- Customer agrees in writing to continue at a stated price, or gives a clear reason why not.

### 5.2 Platform path

| Stage | Scope | Trigger to move on |
|---|---|---|
| **1. Wedge** (v0–v1) | Siemens F + feeding standard code; impact record; revalidation scope; four-eyes; release record | ≥ 3 paid pilots or LOIs (master prompt §13) |
| **2. Second vendor** (v1) | Rockwell L5X incl. GuardLogix safety task | Interviews show Rockwell demand in ICP |
| **3. Field and fleet** (v1.x) | As-found reconciliation per serial; fleet view; service workflows | Customers ask to reconcile field changes |
| **4. Embedded in workflow** (v1.x) | TIA workflow Add-In before safety compile; Copia Actions check; IndustrialFlow stage; octoplant import | Partner agreement or clear pull |
| **5. Assurance depth** (v2) | Formal regression proofs per safety output (ESBMC/Kind 2); qualification kit | Customers or assessors ask for stronger evidence |
| **6. More vendors** (v2+) | TwinCAT/TwinSAFE, PLCopen XML/CODESYS (research/02 "Implications") | Market data |
| **7. Ecosystem** (v2+) | Evidence export to CE tools (ce-copilot, Safexpert), assessor read-only portal (on-prem) | Partner pull |

### 5.3 What we will NOT do (v1)

1. **No acceptance, no certification claims.** We never replace the vendor compare, safety printout or functional test.
2. **No writing back** to TIA Portal, Studio 5000 or PLCs. No code generation. No import of anything into engineering projects (keeps us T2, Section 3.3).
3. **No online PLC access or live monitoring** (master prompt §14). As-found data comes as files.
4. **No use of Openness in productive operation** (research/02 §1.4). The optional agent runs on engineering PCs, read-only.
5. **No version control or backup product.** Copia, octoplant, CodeShuttle own that (research/04 §6). We read their outputs.
6. **No cloud SaaS, no telemetry, no cloud LLM calls** (ground rule 4).
7. **No ML or LLM in any safety-relevance decision** (ground rule 5; patent EP3647943, research/06 §4).
8. **No safety-signature-based "authentication" of programs** over safety paths, pending FTO on EP2495625 (research/06 §6.4).
9. **No CODESYS, TwinCAT, B&R, Pilz in v1** (master prompt §14; research/02 "Implications").
10. **No risk-assessment authoring.** Safexpert, ce-copilot and others do that (research/04 §2.5, §2.10); we import safety functions.
11. **No breaking of know-how protection.** Protected blocks are opaque (research/02 §1.6).
12. **No formal verification in v1** (research/03 §7).
13. **No CRA SBOM/VEX product for the customer's whole machine.** IndustrialFlow and octoplant are there (research/04 §2.2, §2.4). We produce an SBOM-style list of *safety-relevant software* only.

### 5.4 Partnerships and channels

| Partner / channel | What it gives us | What we give them | Risks | Priority |
|---|---|---|---|---|
| **Functional-safety consultancies / certified FS engineers** | Credibility, customer access, expert review of our method (research/00 risk 8) | A tool that makes their impact analyses faster | They may see us as competition | **High (now)** |
| **Comquent IndustrialFlow** | Evidence pipeline, Jenkins stage, MR/CRA story, on-prem customers (research/04 §2.4) | The safety-impact engine they lack | Small company (`UNVERIFIED` size); overlap on evidence | High |
| **Copia Actions** | Required check in a well-funded platform (USD 55M) (research/04 §2.1) | Safety-impact check, MR positioning they lack | Copia could build a simple version; Rockwell-first AI; air-gap not yet verified | Medium |
| **TIA workflow Add-In** | Runs before safety compile; Siemens prints integrated add-ins in the safety summary (research/04 §2.8) | — | V21 broke older Add-Ins (research/02 §1.1); Openness licensing (L-02); qualification questions | Medium (v1.x, after legal) |
| **AMDT octoplant** | Large EU installed base ("more than 2,500 customers", `UNVERIFIED`) (research/04 §2.2) | Safety semantics on top of their compare | Hg could acquire a competitor; slow partner cycles | Medium |
| CE-software vendors (ce-copilot, Safexpert) | Consumers of our evidence export | Code-level facts they explicitly do not have ("no review of your control software", research/04 §2.5) | Low revenue | Low |
| Siemens Xcelerator Marketplace | Visibility (octoplant is listed there as third-party, research/04 §2.2) | — | Siemens sees our roadmap | Later |
| Academia (TUM AIS CHANGE aPS, JKU) | Method credibility, prior art (research/04 §2.11, research/03 §6) | Real-world problems | Spin-off competition | Low/medium |

### 5.5 Siemens-threat strategy

Siemens has the data, the signatures, a safety-function model (Safety Validation Assistant), a new change log and an AI Copilot (research/04 §4). Connecting them is incremental for Siemens.

| Strategy | Concrete moves |
|---|---|
| **1. Be complementary, not a rival** | Position as "the impact analysis your Siemens manual asks you to do" (§11.10 step 2). Consume Siemens artefacts (signatures, §11.9 tag list, SVA model if readable). Follow Siemens' rules strictly (no Openness for acceptance, no productive use). |
| **2. Win where Siemens is weak** | (a) Depth in *standard code* feeding the safety program; (b) multi-vendor (Rockwell second); (c) process across tools (four-eyes, serial mapping, field reconciliation); (d) on-prem with no cloud, while Siemens' Copilot is a Siemens-hosted cloud service (research/04 §2.8). |
| **3. Move fast and go deep** | Ship pilots in 2027 H1 while Siemens' cadence is yearly (research/04 §4). Build a validated corpus of real exports (no public safety corpus exists, research/05 §1). |
| **4. Keep options open** | If Siemens ships a good native impact analysis, pivot weight to multi-vendor, field reconciliation and assurance depth (formal proofs), or seek partnership/acquisition. |
| **5. Watch triggers** | Each TIA release note: SVA ↔ F-block links, impact features, Openness changes. Review quarterly. A Siemens feature that names "impact analysis" is a GATE-level event. |

---

## 6. Concierge-pilot concept

**Idea.** Before the product exists, we deliver the outcome by hand, helped by early scripts. The customer pays for a real result. We learn what the analysis really needs, how long each step takes, and what the record must look like. The detailed operating procedure is being written in parallel in `docs/validation/CONCIERGE_PILOT.md` (workstream B); this section fixes the product view.

### 6.1 How it works

| Step | Who | What | Tools |
|---|---|---|---|
| 1. Agreement | Founder | NDA; data-handling terms; pilot fee; success criteria | Template |
| 2. Data capture | Customer engineer | Exports SimaticML / SIMATIC SD (VCI) for baseline and changes; provides safety printouts, Siemens compare output, SF list, validation plan | Customer's own TIA Portal |
| 3. Parse and index | LogicProof analyst | Run prototype parsers; build cross-reference (who reads/writes which tag, which blocks call which) | Early scripts (SimaticML/SD reader, tag cross-reference) |
| 4. Map safety functions | Analyst + customer safety engineer | Map SF → F-I/O → F-blocks; mark standard tags read by the safety program | Spreadsheet + script suggestions |
| 5. Analyse change | Analyst | Diff versions; trace each change forward to safety outputs and backward from outputs; read LAD/FBD by hand where scripts cannot | Scripts + manual review |
| 6. Draft record | Analyst | Fill the impact-record template (PRD §8) | Template |
| 7. Review | Customer safety engineer | Dispositions each finding; records disagreements | Review meeting |
| 8. Measure | Both | Time per step vs baseline; misses; false alarms; would they pay | Measurement sheet |

### 6.2 Data handling (ground rule 4)

- Default: work happens **on customer premises or on customer hardware**.
- Option, only if the customer chooses it in writing: exports are given to a dedicated, encrypted, offline LogicProof laptop under NDA, deleted at pilot end with a deletion record.
- No cloud services, no LLM APIs, no copies outside the agreed device.

### 6.3 What the early scripts must do (and must not)

| Must | Must not |
|---|---|
| Parse SimaticML and SIMATIC SD files into a simple tag/block cross-reference | Decide safety relevance on their own |
| List F-blocks, F-I/O, standard tags used in F-blocks | Use Openness on any machine in productive operation |
| Produce a structural diff per block/network | Leave the agreed device |
| Compute SHA-256 of every input | Be shipped to customers as a product |

The scripts are prototypes. Their lessons feed Phase 2 (architecture) and M1–M2.

### 6.4 What we learn (instrumented)

1. Real time per step, and the customer's baseline time.
2. Which language constructs and vendor instructions appear in safety-feeding code.
3. How much mapping effort a safety function needs, and how good naming-based suggestions are.
4. What the customer's validation plan looks like, and whether tests are linked to safety functions.
5. Whether the customer's safety engineer trusts the output, and which explanations convince them.
6. Who signs the purchase order and at what price.

### 6.5 Pricing and exit

- Paid pilot (*H*: €4,900 fixed; see PRD §11), credited against the first subscription year.
- Exit criteria are the success criteria in Section 5.1.
- If two concierge pilots show no measurable value or no willingness to pay, stop and return to the founder with a GATE-level decision (reframe C/D fallback or stop).

---

## 7. Open questions raised by this exploration

1. Can F code blocks be exported without Openness (SIMATIC SD via VCI covers F-DB/F-UDT; F_LAD/F_FBD `UNVERIFIED`, research/02 §1.3)? This decides the pilot's default export path.
2. Does Siemens' Openness restriction ("must not … generate data for the acceptance") apply to an impact analysis that a human reviews and cross-checks with the vendor compare? Legal question L-03.
3. Can a T2 / TD1 argument (Sections 3.2–3.3) be accepted by an assessor? Needs a functional-safety expert.
4. How many customers have validation plans with tests linked to safety functions? This decides H's value.
5. Is the Safety Validation Assistant model readable via Openness (research/04 §5 Q2)? Data source or threat?
6. Do customers want field reconciliation from the machine builder side, or is it the operator's problem?

---

*End of document. Next: `docs/product/02-PRD.md`.*
