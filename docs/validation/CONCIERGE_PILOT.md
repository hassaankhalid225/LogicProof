# Concierge pilot: impact-analysis reports before the product exists

**Owner:** founder · **Written:** 2026-12-15 · **Status:** draft method, to be reviewed by a functional-safety advisor before the first pilot

## 1. Purpose

A concierge pilot delivers the **outcome** of LogicProof by hand (or with early scripts) on a customer's real project, before the software exists. It answers four questions that interviews cannot:

1. Will a machine builder **pay** for this outcome? (price hypothesis €3k–6k)
2. Will they **share real exports** under NDA, on site?
3. Is the report **useful** to the safety engineer who signs the acceptance? Does it save time, find things they missed, or reduce re-tests?
4. What does real Siemens/Rockwell safety code look like (constructs, standard-code dependencies, know-how protection), so that we build the right analyser?

**What the pilot is not:**
- Not a certification.
- Not a replacement for the vendor acceptance procedure (Siemens safety printout and functional tests; Rockwell safety signature and validation).
- Not a substitute for the customer's own responsible person.

The report is a **supporting impact analysis** that the customer's qualified person reviews, corrects and signs.

---

## 2. Scope

| Item | Pilot scope |
|---|---|
| Platform | **Siemens S7 F-CPU, TIA Portal V17+ (first choice)**; Rockwell GuardLogix only if the customer is Rockwell-only |
| Projects | 1 machine type (one TIA project / one Logix project) |
| Changes analysed | **2–3 real changes**: at least one past change (where the customer's real acceptance can be compared with ours) and one current or planned change |
| Safety functions | All safety functions of that machine from the risk assessment (typical range unknown; expect 5–40) |
| Code in scope | Safety program (F-blocks, F-I/O, F-DBs) **plus the standard code that writes tags read by the safety program** |
| Out of scope | Hardware design, PL/SIL calculation, risk assessment, writing or downloading code, online access to PLCs, know-how-protected blocks without password (treated as black boxes) |

## 3. Duration: 8 weeks

| Week | Activity | Customer effort (estimate, to validate) |
|---|---|---|
| 0 | Kick-off call; NDA signed; success criteria agreed (§8); data-handling plan agreed (§4) | 1.5 h (safety engineer + head of controls) |
| 1 | Receive the safety-function list and validation plan (format only first, then content on site). Agree which changes to analyse. | 2 h |
| 2 | **On-site day 1:** export on the customer laptop; walk through the project structure with the safety engineer | 4 h (one engineer) |
| 3–4 | Build the SF ↔ code map (§5 step 3); list questions | 1 h of Q&A per week |
| 5 | **On-site day 2:** review the map with the safety engineer; correct it | 3 h |
| 6 | Change analysis for each selected change (§5 step 4) | 1 h of Q&A |
| 7 | Draft report; **blind comparison** with the customer's real past acceptance (what they re-tested vs what we suggest) | 1 h |
| 8 | **Final review meeting:** report walk-through, success-criteria scoring, decision on next step (LOI / subscription / no) | 2 h (safety engineer + buyer) |

**Total customer effort (estimate):** about 15–20 hours. Measure the real effort and record it.

## 4. Price (hypothesis, unvalidated)

- **Price hypothesis:** €3,000–6,000 fixed for 8 weeks (master prompt §3.5). **This is a hypothesis to test**, not a validated price.
- **Suggested test:** quote €4,500 to the first three prospects, then adjust up or down based on how they react. Record every reaction in `GO_NO_GO.md`.
- **Credit option:** credit 100% of the pilot fee against the first 6 months of a subscription, if signed within 60 days. This rewards commitment.
- **Payment:** 50% at kick-off and 50% at the final review. Or 100% at the end for well-known companies, if that is needed to win the first pilot.
- **Free pilots:** avoid them. A free pilot does not test willingness to pay. The exception is one "design partner" with exceptional access (e.g. lets us use anonymised structures for the test corpus); document why.

---

## 5. NDA and data handling (non-negotiable)

Customer code is crown-jewel IP (CLAUDE.md rule 4). The pilot must show that we handle it better than anyone.

| Rule | How |
|---|---|
| **NDA first** | Mutual NDA signed before any project data is seen. Use the customer's template if they insist; check it for a clause that lets us keep *anonymised learnings* (constructs and statistics, no code). |
| **No upload, no cloud** | Project data never leaves the customer's premises or the customer-owned laptop. No e-mail of exports, no cloud storage, no cloud LLMs, no telemetry. |
| **Work location** | Preferred: the **customer's laptop or engineering PC**, on site or via the customer's own remote session. Alternative: a founder laptop that stays on site and is wiped at the end (with a written deletion confirmation). |
| **Tools on the customer machine** | Only read-only tools: the customer's own TIA Portal / Studio 5000 (their licence), plus founder scripts run **from source the customer can inspect**. Python with no network access; the list of packages is given to the customer in advance. |
| **Exports** | The customer makes the exports themselves, in their licensed tool. Siemens: export via TIA (e.g. VCI / SIMATIC SD in V20/V21, or SimaticML via the customer's Openness setup, if they already use it). Rockwell: L5X export from Studio 5000. If exports are not possible, work inside TIA's own cross-reference and compare views (fully manual). |
| **Vendor rules** | We do **not** use TIA Openness to generate data for F-system acceptance: Siemens forbids it (`01-regulation.md` A-7; `02-plc-formats.md`). Our report is a separate supporting analysis. The customer's acceptance still uses the Siemens safety printout, compare and functional tests. No attempt to open know-how-protected blocks without the customer's password. Open licence questions are logged in `docs/legal/OPEN_QUESTIONS.md` (L-02, L-03). |
| **What we take away** | Only (a) the final report, which belongs to the customer (we keep a copy only if the NDA allows), and (b) **anonymised learnings**: counts of block types, languages, constructs, standard→safety dependency patterns, time measurements. No code, no tag names, no customer names, unless written permission is given. |
| **Deletion** | At the end: delete all working files from any non-customer device; sign a deletion confirmation. |
| **Liability** | The pilot contract states: decision support; customer's qualified person decides; no warranty of completeness; liability cap (lawyer to draft). Get professional indemnity insurance before the first paid pilot (open question for the founder). |

---

## 6. Step-by-step method

### Step 1: Safety-function list (from the risk assessment)

**Input:** risk assessment, safety requirements specification (SRS), SISTEMA file or validation plan.

**Output:** a table, one row per safety function.

| SF-ID | Name | PLr / SIL | Trigger (sensor) | Logic (where) | Reaction (actuator) | Validation test ID(s) |
|---|---|---|---|---|---|---|
| SF-01 | e.g. "Guard door open → STO drive M1" | PL d | Door switch S12 (F-DI) | F-FB … | STO via F-DQ / PROFIsafe | VT-07 |

How:
- Take the SF names and PLr exactly from the customer documents. **Do not invent or rename** safety functions.
- If no validation-test IDs exist, record that. It is a key learning (traceability gap).

### Step 2: Export and inventory

1. The customer exports the project (see §5): the accepted **baseline** version and the **changed** version.
2. Record the identifiers of both versions. The customer reads the **collective F-signature** values from their TIA safety printout or safety administration. Rockwell: the safety signature. Our tools do not compute or replace them.
3. Inventory:
   - F-blocks, F-I/O, safety-program structure;
   - **standard tags read by the safety program** (Siemens prints these in the safety summary, §11.9);
   - know-how-protected blocks (listed as black boxes);
   - languages used (LAD/FBD/SCL/STL/GRAPH).
4. Compute SHA-256 hashes of every export file and record them in the report, so that the analysis is reproducible on the same inputs.

### Step 3: Mapping safety functions to code

For each SF, trace **sensor → logic → actuator** in the code:

- **Inputs:** F-I/O channels and their tags → the F-blocks that read them.
- **Logic:** F-blocks, F-FBs and instances in the path, and the safety-program call structure.
- **Outputs:** F-DQ / PROFIsafe telegrams / STO signals the SF writes.
- **Standard-code boundary:** every standard tag that the safety path reads (mode selection, muting enable, acknowledge, HMI parameters, setpoints). For each one, trace **backwards in the standard program**: which networks, FBs, HMI tags or communication blocks write it? Stop at physical inputs, HMI tags or communication interfaces, and record where you stopped.
- **Rule for uncertainty:** when unsure whether an element affects an SF, **include it** and mark it "conservative". Never silently exclude.

**Tools:**
- Manual: TIA cross-references and assignment lists.
- Semi-automated: founder scripts that parse SimaticML / SIMATIC SD / L5X into a dependency list (tag → writer blocks → reader blocks). Every script result is checked by a human against TIA cross-references for at least 3 SFs.

**Output:**
- an SF ↔ code map (table);
- one path diagram per SF (simple box-and-arrow);
- a list of "shared elements" used by several SFs (e.g. a common acknowledge or mode-selection FB).

**Review:** walk through the map with the customer's safety engineer (on-site day 2). Their corrections are data. **Count them** (map accuracy metric).

### Step 4: Change analysis

For each selected change:

1. **List the changes.** Use the TIA compare editor (offline-offline, "Safety" criterion, plus the standard blocks), or an export diff. List every changed element: block, network, tag, parameter, F-I/O parameter, hardware configuration.
2. **Direct impact.** Changed element ∈ SF map → that SF is affected. Record the path.
3. **Indirect impact (the key step).** For each changed element, find what **depends on it**: readers of changed tags, callers of changed FBs, instances of changed FB types, shared DBs, and the next scan cycle where relevant. Then check whether any such dependent element is in an SF map. This is Siemens §11.10 step 2: *"This can also be safety-related project data that has not been changed."*
4. **Standard → safety check.** Does any changed standard element write a tag that the safety program reads? If so, flag every SF that reads the tag.
5. **Unaffected SFs.** For each SF **not** affected, write one sentence explaining why (no path from any changed element). This supports scoped re-validation (MR Recital (26); IFA MM_1).
6. **Re-validation scope.**
   - Map affected SFs to the validation tests in the customer's validation plan.
   - Suggest: tests to repeat; tests not to repeat, with the reason; and any test the plan is missing.
   - The customer's safety engineer decides.
7. **Blind comparison** (past change only). Before looking at what the customer actually re-tested, write our suggestion. Then compare the two lists:
   - what both found;
   - what only we found (potential miss on their side, or a false positive on ours);
   - what only they found (a **miss on our side**: the most important learning).

### Step 5: Report

Use the template in §7. Deliver it as PDF plus the editable source (Word or Markdown) on the customer's machine. Walk through it in the final meeting.

---

## 7. Report template

```markdown
# Safety change impact analysis: supporting report
Customer: {company} · Machine type: {type} · Project: {name}
Report ID: {LP-PILOT-YYYY-NN} · Version: {x.y} · Date: {date}
Prepared by: {founder} (+ FS advisor: {name/qualification}, if involved)
Reviewed and approved by (customer): {name, role, date, signature}

> **Status of this document:** decision support. It does not certify conformity and
> does not replace the acceptance procedure of the safety-system vendor or the
> customer's validation. The customer's responsible person decides on the
> re-validation scope.

## 1. Summary
- Changes analysed: {n}
- Safety functions affected: {list} · not affected: {list}
- Re-validation suggestion: repeat {tests}; not repeat {tests} (reasons in §7)
- Open points and limitations: {count}, see §9

## 2. Scope and method
- What was analysed (versions, blocks, languages), what was not
- Method summary (§6 of the pilot method), tools used and their versions
- Conservative rule: unknown or uncertain elements are counted as affected

## 3. Identification of versions
| | Baseline (accepted) | Changed version |
|---|---|---|
| Project file / export name | | |
| SHA-256 of export files | | |
| Collective F-signature (read by customer from TIA) | | |
| Date / author of change | | |

## 4. Safety functions (from customer documents)
Table: SF-ID · name · PLr/SIL · sensor · logic · actuator · validation test IDs
Source document and revision: {risk assessment / SRS, rev.}

## 5. Safety-function ↔ code map
- Per SF: path sensor → F-I/O → F-blocks → outputs; standard tags read; upstream standard writers
- Shared elements used by several SFs
- Black boxes (know-how-protected blocks) and where the trace stopped
- Map corrections made in review: {count and list}

## 6. Change list
Table: change-ID · element (block/network/tag/parameter/HW) · type (add/modify/delete) · safety program or standard · source (compare editor / diff)

## 7. Impact analysis per change
For each change:
- Directly affected SFs, with the evidence path
- Indirectly affected SFs (unchanged data affected, Siemens §11.10 step 2), with the evidence path
- Standard → safety effects
- Confidence: high / medium / conservative-include
- Reasoning in plain words

## 8. Re-validation scope (suggestion)
| Test ID | Safety function | Repeat? | Reason |
|---|---|---|---|
Also: tests missing from the validation plan (if any).
Unaffected SFs, with a one-sentence reason each.

## 9. Limitations and open points
- Black boxes, unsupported constructs, assumptions, questions to the customer

## 10. Cross-reference (for the customer's records)
| Requirement / guidance | Where this report helps | What it does NOT cover |
|---|---|---|
| Siemens SIMATIC Safety, acceptance of changes (§11.10): step 2 impact analysis | §6–§8 | Steps 3+ (validation and acceptance by the customer; safety printout) |
| IEC 61508-3 7.8 / ISO 13849-1 modification / IFA MM_1 (choice of tests to repeat) | §7–§8 | The customer's modification procedure and test execution |
| MR (EU) 2023/1230 Recital (26) (no re-test of unaffected parts after substantial modification) | §8, unaffected-SF reasons | Whether the change is a substantial modification |
| MR Annex III 1.1.9 / 1.2.1(f) and Commission guide chapter (MEG-endorsed 5 Nov 2026) | §3 version identification supports records | On-machine identification and intervention log are machine functions, not provided by this report |
| DGUV Test GS-IFA-M25 (07/2026), e.g. T03 hash-based identification, T46/T47 version and configuration information | §3 hashes and versions as supporting records | Logging tests (T31–T45) concern the machine itself |

## 11. Approval
Customer reviewer: decision on re-validation scope, deviations from the suggestion and why.
Name / role / date / signature.

## Annex
A. Path diagrams per SF · B. Full dependency lists · C. Hashes of input files ·
D. Tool and script versions (for reproducibility)
```

**Cross-reference rule:** cite only clauses and T-IDs verified in `docs/research/01-regulation.md`. Verify the exact wording before each report.

---

## 8. Success-criteria agreement (sign at kick-off)

Agree on criteria **before** starting, so that the final decision is objective. Template:

| # | Criterion | Measure | Target (agree with customer) | Result |
|---|---|---|---|---|
| S1 | **Map accuracy** | Share of SF ↔ code links the safety engineer accepted without correction | ≥ 90% after review | |
| S2 | **No missed impact** (past change, blind test) | Affected SFs the customer found that we did not | 0 | |
| S3 | **Useful extra findings** | Dependencies the customer had not considered and agrees are relevant | ≥ 1 per project (or confirmation of none) | |
| S4 | **Time** | Customer's estimate of the hours for this impact analysis without the report vs with it | Reported by customer, e.g. ≥ 50% less | |
| S5 | **Re-test scope** | Tests the customer agrees need not be repeated, with documented reasoning | Reported by customer | |
| S6 | **Record quality** | Safety engineer / CE coordinator would attach the report to the acceptance documentation | Yes / no + reason | |
| S7 | **Data handling** | No data left the premises; deletion confirmed | 100% | |
| S8 | **Commercial next step** | Customer decision at week 8 | LOI or subscription discussion / no, with reasons | |

Signed: customer ______ · LogicProof ______ · Date ______

---

## 9. How pilot learnings feed product decisions

After each pilot, write `docs/validation/pilot-{NN}-learnings.md` (anonymised) and update `GO_NO_GO.md`.

| Learning | Measured how | Product decision it informs |
|---|---|---|
| Languages and constructs in real safety and standard code (LAD/FBD/SCL/GRAPH share; timers, edges, SR/RS, jumps) | Inventory counts | Parser priorities for milestones M1/M2; Siemens-first confirmed or not |
| How much safety behaviour flows through standard code | Number of standard tags read by safety; depth of upstream chains | Whether standard-code slicing is the differentiator (insight 7 in `00-SYNTHESIS.md`) |
| Map effort and accuracy | Hours to build the map; correction rate (S1) | How much SF-mapping automation v1 needs; the import format for SF lists |
| Misses and false positives | S2/S3 blind comparison | Conservative slicing rules; explanation-path design; recall/precision targets for M4/M5 |
| Time saved | S4 | ROI story and pricing anchor |
| Which records customers want | S6; requested report sections | Evidence-pack format (PDF/JSON), cross-reference table |
| Export friction | Time and problems to get exports; Openness vs VCI/SD vs manual | Whether the Windows export agent is needed in v1; zero-install path |
| Know-how protection frequency | Count of black-box blocks | How to present "opaque" results |
| Buyer and price reaction | Who signed; price discussion | Packaging (per team / per machine type); `GO_NO_GO.md` |
| Scripts that worked | Reused founder scripts | Seed of `corpus/` test cases (synthetic re-creations only, never customer code) |

**Rule:** a feature enters the v1 backlog only if at least 2 pilots or 5 interviews show the need. Record the decision in `docs/decisions/` if it changes the architecture.

---

## 10. Preparation checklist (before pilot #1)

- [ ] FS advisor recruited to review the method and the first report (credibility; risk #8)
- [ ] Pilot contract and NDA templates reviewed by a lawyer (liability cap, deletion, anonymised learnings)
- [ ] Professional indemnity insurance quote (founder decision)
- [ ] Patent FTO status known for the method (L-16 in `docs/legal/OPEN_QUESTIONS.md`), or written acceptance of the risk
- [ ] Synthetic demo project (guard door + E-stop + muting via standard code) analysed with the full method, to show the report format without customer data
- [ ] Scripts packaged as inspectable source, offline, with a dependency list
- [ ] Time-tracking sheet for founder and customer hours
