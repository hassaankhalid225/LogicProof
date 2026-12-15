# Go / no-go criteria for LogicProof (customer validation)

**Owner:** founder · **Written:** 2026-12-15 · **Decision date:** 2027-04-30 (see §4)
**Basis:** master prompt §13 (≥20 interviews; ≥3 paid pilots or LOIs at ≥€1k/month) and the risks in `docs/research/00-SYNTHESIS.md`.

**Why write this now:** founders tend to move the goalposts once they are emotionally invested. These criteria are fixed **before** the first interview. Change them only with a dated note in §7 that gives the reason.

---

## 1. GO criteria (all must be met by the decision date)

| # | Criterion | Threshold | How measured |
|---|---|---|---|
| G1 | **Interviews** | ≥ 20 problem interviews with ICP-fit people. At least 12 different companies; at least 10 from outside the founder's personal network. | Interview notes (`INTERVIEW_GUIDE.md` §4) |
| G2 | **Paid commitment** | ≥ 3 paid pilots **or** signed LOIs at ≥ €1,000 per month (or a paid pilot at ≥ €3,000). At least 2 of the 3 must be from different companies with no personal tie to the founder. | Signed documents / invoices |
| G3 | **Frequency of the problem** | ≥ 60% of ICP interviews report at least one safety-related code change **after FAT** per machine-year (incl. commissioning, variants, field) | Interview Block 2, question 2.8 |
| G4 | **Pain intensity** | ≥ 40% of ICP interviews are **qualified leads** (Pain ≥ 4, Urgency ≥ 3, Budget + Authority ≥ 6; rubric in `INTERVIEW_GUIDE.md` §5) | Scores |
| G5 | **Effort** | Median impact-analysis effort ≥ 4 person-hours per change, **or** ≥ 3 companies describe a miss, finding or delay with a cost they can name | Block 3 and 6 answers |
| G6 | **Standard-code relevance** | ≥ 50% of Siemens-F interviewees say safety behaviour depends on standard code (modes, muting, HMI parameters, interlocks), confirmed in at least 1 pilot by real tag counts | Q1.4; pilot inventory |
| G7 | **Data access** | ≥ 2 companies let us work on real exports on site under NDA | Pilot records |
| G8 | **Pilot value** (if a pilot finished by the decision date) | Pilot success criteria S1, S2 and S7 met (`CONCIERGE_PILOT.md` §8): map accuracy ≥ 90%, zero missed impacts in the blind test, no data incidents | Pilot scorecard |

**Notes:**
- If no pilot has finished by 2027-04-30, G8 moves to the first pilot review. The GO is then **conditional**: build only what pilot #1 needs until G8 is known.
- **Price signal (input, not a gate):** the median Van Westendorp "good deal" price among buyers or champions. If it is below €1k/month while G2 is met, prices must be redesigned (per machine type, per release, or with a partner) before scaling.

---

## 2. Kill criteria (any one triggers a stop-or-pivot review within 1 week)

| # | Kill criterion | Threshold / trigger | How to watch for it |
|---|---|---|---|
| K1 | **Siemens ships an equivalent** | A Siemens release (TIA Portal / STEP 7 Safety / Safety Validation Assistant) maps code changes to **safety functions**, including through standard code, and suggests re-tests, in the standard licence or a cheap add-on | Read the TIA / STEP 7 Safety release notes and the "what's new" of each version and update; watch SPS 2027 and Hannover Messe 2027 announcements. Check monthly. |
| K2 | **Nobody changes safety code after FAT** | < 30% of ICP interviews (after ≥ 12 interviews) report any post-FAT safety-code change per machine-year | Q2.1 / Q2.8 |
| K3 | **"Git + signatures" is enough and there is no pain** | ≥ 70% of interviewees say their assessor / notified body accepts signatures plus version control **and** their impact analysis takes < 1 hour per change | Q5.4 and Q3.1 |
| K4 | **No willingness to pay** | 0 paid pilots or LOIs after **15 explicit pilot asks** to qualified leads, **or** the median "too expensive" price is < €500 per month | Block 9–10 results |
| K5 | **No data access** | 0 of the first 8 pilot asks allow on-site work on real exports, even under NDA | Pilot pipeline |
| K6 | **Legal blocker** | Patent FTO (L-16) finds a blocking claim with no practical design-around, **or** vendor licence terms (L-02, L-04) forbid the needed export path with no user-made-export alternative | `docs/legal/OPEN_QUESTIONS.md` |
| K7 | **Credibility gap** (soft) | No functional-safety advisor or consultancy willing to work with us after 10 asks | `OUTREACH.md` §6 log |

**A kill criterion does not always mean stop.** Use the matching pivot below if the evidence points to one:

| Trigger | Pivot to consider |
|---|---|
| K1 (Siemens builds it) | Rockwell-first or multi-vendor; field-change reconciliation (as-found vs released baseline); partner with or sell to a version-control vendor |
| K2 (few post-FAT changes, but many during commissioning) | Commissioning-phase tool, or a service/retrofit-company focus |
| K3 (no pain, but evidence demand) | Evidence-pack / MR 1.1.9 records for CE coordinators (a contested space: IndustrialFlow, Copia; see `04-competition.md`) |
| K4 (low WTP, high interest) | Sell through FS consultancies as their tool; per-project pricing |
| K5 (no data access) | Fully on-prem self-service tool before any pilot (higher build risk) |

---

## 3. What counts (definitions)

- **ICP-fit interview:** a person at a machine builder or integrator that meets ICP v0.1 (`ICP_AND_TARGET_LIST.md` §1) and has hands-on or management responsibility for safety PLC code. Partner and consultancy talks are logged **separately** and do not count toward G1.
- **Interview:** ≥ 25 minutes, following the guide, with notes. A five-line chat does not count.
- **LOI:** a signed letter stating the intent to buy a defined scope at a stated price (≥ €1k/month) under stated conditions, e.g. "if the pilot meets S1–S3". It does not need to be legally binding, but it must be signed by someone with budget authority.
- **Paid pilot:** a signed order with an invoice, at ≥ €3,000.
- **Personal tie:** a former colleague, friend or family member of the founder.

---

## 4. Decision timeline

| Date | Milestone | Minimum expected | If missed |
|---|---|---|---|
| 2026-12-15 (W0) | Validation pack written; first 60 targets scored | — | — |
| 2027-01-08 (W3) | Outreach started (slow over the holidays) | 40 connection requests; 3 interviews booked; FS advisor search started | Increase warm-intro asks |
| 2027-01-20 | MR (EU) 2023/1230 applies: a neutral news hook | — | — |
| **2027-01-29 (CP1, W6)** | Checkpoint 1 | ≥ 8 interviews; ≥ 2 pilot conversations; first synthesis written | Review the ICP and messages; change one variable at a time |
| **2027-03-12 (CP2, W12)** | Checkpoint 2 | ≥ 15 interviews; ≥ 1 signed paid pilot or LOI; pilot #1 started | Check kill criteria K2–K5 early |
| 2027-04-05 to 04-08 | HANNOVER MESSE: meetings with partners and prospects | ≥ 5 meetings booked in advance | — |
| **2027-04-30 (DECISION)** | **Go / pivot / no-go** | G1–G7 (G8 if available) | Pivot review, or one extension (below) |
| 2027-06-30 (only if extended) | Final decision | Same criteria | No-go or pivot. **No second extension.** |

**One extension (max 8 weeks) is allowed only if** G1 is met, at least 1 paid pilot or LOI exists, and at least 3 more are in the late stage (offer sent, NDA signed). Record the reason in §7.

**Decision meeting format** (CLAUDE.md rule 9):
- summary of the evidence;
- options (GO / PIVOT X / NO-GO) with trade-offs;
- recommendation;
- founder decides.

Record the decision as `docs/decisions/ADR-NNNN-validation-go-no-go.md`.

---

## 5. Weekly tracking table

Update every Friday. Numbers are cumulative unless marked "(week)".

| Week | Date (Fri) | Targets scored | LinkedIn sent (week) | Accepted (week) | Replies (week) | Interviews done (cum.) | ICP-fit interviews | Qualified leads | Post-FAT change reported (%) | Median analysis h/change | Pilot asks (cum.) | NDAs | Paid pilots | LOIs ≥€1k/mo | Partner talks | FS advisor? | Kill flags | Notes |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| W0 | 2026-12-18 | | | | | 0 | 0 | 0 | – | – | 0 | 0 | 0 | 0 | 0 | no | – | Pack written |
| W1 | 2026-12-25 | | | | | | | | | | | | | | | | | Holidays |
| W2 | 2027-01-01 | | | | | | | | | | | | | | | | | Holidays |
| W3 | 2027-01-08 | | | | | | | | | | | | | | | | | |
| W4 | 2027-01-15 | | | | | | | | | | | | | | | | | |
| W5 | 2027-01-22 | | | | | | | | | | | | | | | | | MR applies 20 Jan |
| W6 | 2027-01-29 | | | | | | | | | | | | | | | | | **CP1** |
| W7 | 2027-02-05 | | | | | | | | | | | | | | | | | |
| W8 | 2027-02-12 | | | | | | | | | | | | | | | | | |
| W9 | 2027-02-19 | | | | | | | | | | | | | | | | | |
| W10 | 2027-02-26 | | | | | | | | | | | | | | | | | |
| W11 | 2027-03-05 | | | | | | | | | | | | | | | | | |
| W12 | 2027-03-12 | | | | | | | | | | | | | | | | | **CP2** |
| W13 | 2027-03-19 | | | | | | | | | | | | | | | | | |
| W14 | 2027-03-26 | | | | | | | | | | | | | | | | | |
| W15 | 2027-04-02 | | | | | | | | | | | | | | | | | |
| W16 | 2027-04-09 | | | | | | | | | | | | | | | | | Hannover Messe |
| W17 | 2027-04-16 | | | | | | | | | | | | | | | | | |
| W18 | 2027-04-23 | | | | | | | | | | | | | | | | | |
| W19 | 2027-04-30 | | | | | | | | | | | | | | | | | **DECISION** |

**Price-reaction log** (one row per pilot or price conversation):

| Date | Company code | Role | Price quoted | Reaction (verbatim) | Outcome |
|---|---|---|---|---|---|
| | | | | | |

---

## 6. Scorecard at the decision date (fill in on 2027-04-30)

| Criterion | Threshold | Result | Met? |
|---|---|---|---|
| G1 Interviews | ≥ 20 ICP-fit, ≥ 12 companies, ≥ 10 non-network | | |
| G2 Paid commitment | ≥ 3 pilots/LOIs (≥ €1k/mo or ≥ €3k pilot) | | |
| G3 Frequency | ≥ 60% post-FAT changes | | |
| G4 Pain | ≥ 40% qualified leads | | |
| G5 Effort | median ≥ 4 h, or ≥ 3 costed misses | | |
| G6 Standard code | ≥ 50% + 1 pilot confirms | | |
| G7 Data access | ≥ 2 companies | | |
| G8 Pilot value | S1, S2, S7 met | | |
| K1–K7 | none triggered | | |

**Decision:** GO / PIVOT (which) / NO-GO · **Date:** ____ · **Signed (founder):** ____

---

## 7. Change log of criteria

| Date | Change | Reason | Evidence |
|---|---|---|---|
| 2026-12-15 | Initial version | — | master prompt §13; `00-SYNTHESIS.md` |
