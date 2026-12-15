# ICP and target list: who to talk to, and where to find them

**Owner:** founder · **Written:** 2026-12-15 · **Status:** working document for customer validation (master prompt §13)

**What this file is for:** finding the first ≥20 interview partners and ≥3 pilot customers. It does not prove that the market exists. The ICP below is a **hypothesis** built from Phase 0 research (`docs/research/00-SYNTHESIS.md`, `07-users-workflows.md`). Interviews must confirm or change it.

**Rules:**
- No company names are listed as targets here. The founder builds the list from the verified sources in §4, writing the source URL and date for every row.
- Every URL in §4 was opened or found by search on 2026-12-15. "UNVERIFIED" means only third-party listings were found, or the official page did not load.

---

## 1. Ideal customer profile (ICP), version 0.1

### 1.1 One-sentence ICP

> An EU machine builder (DACH first) that designs and CE-marks its own machines, runs safety logic on **Siemens S7 F-CPUs** (or **Rockwell GuardLogix**), and **changes safety-related code after FAT**: during commissioning, for variants, or in the field.

### 1.2 Firmographics

| Attribute | Core ICP (priority A) | Acceptable (priority B) | Notes |
|---|---|---|---|
| Company type | Machine builder (OEM), series or special machines (Sondermaschinenbau) | System integrator that builds and CE-marks complete lines | The integrator is also a **channel** (§5) |
| Country | Germany, Austria, Switzerland | Italy (North), Nordics, Benelux | DACH first: German-language material, DGUV/IFA references |
| Employees | 50–1,000 | 1,000–5,000 (one business unit) | Below ~50: often no dedicated controls team |
| Controls team | 3–30 PLC/controls engineers in-house | 1–2 engineers plus external partners | Ask for the number in the interview |
| Safety platform | Siemens S7-1500F / ET 200SP F / S7-1200F, TIA Portal V17+ | Rockwell GuardLogix / Compact GuardLogix, Studio 5000 | Pilz, Sick and CODESYS Safety are out of scope for v1 |
| Safety implementation | Safety program in the F-CPU, **and standard code that feeds it** (modes, muting, HMI parameters, interlocks) | Safety program only | The "standard code feeds safety" case is our differentiator |
| Sectors (hypothesis) | Packaging, food and beverage, woodworking, plastics/rubber, assembly and handling, robot cells, intralogistics | Machine tools (often CNC-integrated safety), printing, textile | All sectors are hypotheses; track pain by sector |
| Market | Sells machines into the EU (MR applies from 20 Jan 2027) | Non-EU OEM exporting into the EU | |
| Change frequency | Safety-code changes after FAT several times per machine/year (to be measured) | Rare changes, but high cost per change | **Kill signal** if nobody changes safety code after FAT (see `GO_NO_GO.md`) |

### 1.3 People (personas, from `07-users-workflows.md`)

| Role (DE / EN) | Role in buying | What they care about |
|---|---|---|
| Leiter Steuerungstechnik / Leiter Elektrokonstruktion und Automatisierung / Head of Controls | **Economic buyer (hypothesis)**, owns tools and standards | Team time, risk, schedule, tool cost |
| Functional Safety Engineer / Sicherheitsingenieur Maschinensicherheit / Validierungsingenieur | **Primary user and champion** | Correct impact analysis, re-test scope, defensible records |
| CE-Koordinator / CE-Beauftragter / Product Compliance | **Influencer**: owns the technical file | Evidence for MR 1.1.9 / 1.2.1, notified-body questions |
| Inbetriebnahme / Commissioning / Service engineer | User for field changes | Fast, safe partial acceptance on site |
| Geschäftsführer / CTO (small firms) | Final signature | Liability, cost, reputation |

### 1.4 Trigger events (why now)

A trigger event raises the priority score (§6). Record the evidence URL and date for each.

| # | Trigger | How to spot it | Why it matters |
|---|---|---|---|
| T1 | **New machine series to be placed on the EU market in 2027** (MR applies 20 Jan 2027) | Press releases, trade-fair launches (LIGNA, automatica, FACHPACK 2027), product pages "neu 2027" | New CE route under the Machinery Regulation; first contact with 1.1.9/1.2.1 duties |
| T2 | **Notified-body type-examination** (machines in MR Annex I) or a voluntary DGUV Test certification | Company mentions "Baumusterprüfung", "EU-Baumusterprüfbescheinigung", DGUV Test marks on product pages | DGUV Test uses GS-IFA-M25 as a partial test inside MR type-examinations (`01-regulation.md` B3) |
| T3 | **Field incident, recall or accident** involving machine safety | Trade press, authority notices, LinkedIn posts. Handle with care and **never mention it in outreach**. | Change and acceptance process is under review |
| T4 | **New safety-engineer or CE-coordinator hire** | Job ads: "Functional Safety Engineer", "CE-Koordinator", "Validierung funktionale Sicherheit" (Arbeitsagentur, StepStone, LinkedIn Jobs) | New role = new process = budget and attention |
| T5 | **Machinery Regulation / CRA readiness project** | Webinar speakers, LinkedIn posts by the company's staff, "MVO 2027" pages | Active search for methods and tools |
| T6 | **Platform migration** (TIA Portal V19 → V20/V21, S7-300F → S7-1500F, new GuardLogix generation) | Job ads ("Migration", "Retrofit"), integrator case studies | Many safety changes at once; acceptance effort spikes |
| T7 | **Retrofit / modernisation business line** | Company offers "Retrofit", "Modernisierung" of installed machines | Repeated changes to existing safety programs |
| T8 | **Customer audit pressure** (automotive, pharma, food OEM end customers) | Industry focus; questions in interviews | End customers ask for change records |

### 1.5 Disqualifiers (do not spend time on these, for now)

| # | Disqualifier | Reason |
|---|---|---|
| D1 | No safety PLC: only safety relays or hard-wired safety | Nothing to analyse in code |
| D2 | Safety only in configurable devices (Pilz PNOZmulti, Sick Flexi Soft) or CODESYS Safety / TwinSAFE, with no Siemens F or GuardLogix | Out of v1 scope. Log the demand. |
| D3 | Pure end user / plant operator that does not build machines | Secondary market; MR duties differ. Talk only if they modify machines substantially. |
| D4 | All controls engineering outsourced, with no internal owner of safety code | No user; target their integrator instead |
| D5 | Fewer than ~20 employees or a one-person controls "team" | Pain too small; budget unlikely |
| D6 | Policy forbids any external person seeing project data, even on site under NDA | Concierge pilot impossible; interview only |
| D7 | Machines never placed on the EU market | No MR driver (FS standards still apply, but lower urgency) |
| D8 | Competitor or tool vendor posing as a customer | Talk as a partner, not as a customer interview |
| D9 | Large corporate (>5,000 employees) with central procurement as the **first** pilot | Sales cycle too long for the validation window. Interview them, but do not count them on for pilots. |

---

## 2. Search plan in one page

1. **Week 1–2:** build 150 rows from VDMA sector associations, LIGNA/FACHPACK/interpack/automatica exhibitor lists and Italian association lists (§4). Score them (§6) and pick the top 60.
2. Find 1–2 people per company on LinkedIn (§4.5 strings). Use **warm intros first** (§5, `OUTREACH.md`).
3. In parallel, contact **5–10 functional-safety consultancies and integrators** as channels (§4.6). One partner can open 5–10 doors.
4. Before 20 Jan 2027, use the date as a **news hook**, not as fear marketing.

---

## 3. Legal hygiene for prospecting (read before sending anything)

This is not legal advice. Have a lawyer confirm it for each country.

- **Germany: cold e-mail and cold calls.** The IHK München guidance on UWG §7 says e-mail advertising needs **prior consent, also B2B** ("Das Gesetz unterscheidet nicht zwischen B2B und B2C"). An e-mail address in an Impressum is **not** consent. B2B phone calls need at least presumed consent, which courts accept mainly after prior contact, such as a meeting at a trade fair. Source: https://www.ihk-muenchen.de/ratgeber/recht/werbung-fairer-wettbewerb/marketing-per-email-telefon-brief-etc/ (accessed 2026-12-15).
  - **Consequences for us:**
    - In Germany, lead with LinkedIn, warm intros, trade-fair conversations and partner referrals.
    - Send the cold e-mail sequence in `OUTREACH.md` only after a person has agreed to e-mail contact (for example, they replied on LinkedIn or met you at a fair), or in countries where a lawyer has confirmed it is lawful.
    - A research interview request may still count as advertising if its purpose is to sell later, so treat it like advertising.
- **GDPR.** A target list with names is personal data.
  - Keep only what you need.
  - Note a legal basis (legitimate interest, assessed and documented).
  - Provide the Art. 14 information when you first contact someone.
  - Honour objections at once.
  - Delete unconverted contacts after a fixed period (suggestion: 12 months; lawyer to confirm).
- **LinkedIn limits.** LinkedIn Help says a personalised invitation note can be **up to 200 characters**, and free members can personalise **3 invitations per month**; Premium members have no monthly cap on personalised invitations. Source: https://www.linkedin.com/help/linkedin/answer/46662 (accessed 2026-12-15). Some third-party sources mention 300 characters for Premium, but LinkedIn's own page says 200, so **all connection notes in `OUTREACH.md` are ≤200 characters**. A Premium or Sales Navigator subscription is effectively required for this campaign.

---

## 4. Where to find targets (verified sources, accessed 2026-12-15)

### 4.1 German associations (VDMA)

| Source | What you get | URL | Status |
|---|---|---|---|
| VDMA member list (Mitgliederliste, A–Z filter, contact data) | All VDMA members; filter by letter | https://www.vdma.eu/de/mitglieder (www.vdma.org/mitglieder redirects to vdma.eu) | Opened 2026-12-15 |
| VDMA Food Processing and Packaging Machinery (Nahrungsmittelmaschinen und Verpackungsmaschinen, NuV) | Sector association page; says >320 member companies; the packaging department has ~120 makers. No public member list found. | https://www.vdma.eu/nahrungsmittelmaschinen-verpackungsmaschinen | Found by search; member list not public (UNVERIFIED) |
| VDMA Woodworking Machinery (Holzbearbeitungsmaschinen) | Sector page; ~100 members per a VDMA page | https://www.vdma.eu/en/woodworking-machinery | Found by search |
| VDMA Plastics and Rubber Machinery (Kunststoff- und Gummimaschinen) | Sector page; >200 European makers | https://vdma.eu/plastics-rubber-machinery | Found by search |
| VDMA Electrical Automation (Elektrische Automation) | Sector page; publishes a "Branchenführer" of members (DE/EN) | https://www.vdma.eu/electrical-automation | Found by search. Members are mainly automation **suppliers**, so useful for channels. |
| VDMA manufacturer directory | Product and supplier search | https://www.vdma-products.com | Returned HTTP 503 on 2026-12-15 (UNVERIFIED) |

**Tip:** VDMA sector pages publish board members and working-group chairs. These are often senior people at ICP companies and good targets for a warm intro.

### 4.2 Trade fairs: exhibitor lists and meeting places

Exhibitor lists give **company names**. At automation fairs (SPS, Hannover Messe) most exhibitors are **suppliers**, so use those fairs for meetings, channels and partners. Use machine fairs (LIGNA, FACHPACK, interpack, automatica) for **machine-builder target lists**.

| Fair | Relevance | Dates (verified) | Exhibitor list | Source / status |
|---|---|---|---|---|
| **SPS – Smart Production Solutions**, Nuremberg | High for **channels** (integrators, safety consultants, tool vendors) and for meeting controls engineers who visit | 2026 edition was 24–26 Nov 2026 (past). **Next: 23–25 Nov 2027** | https://sps.mesago.com/nuernberg/en/expo/exhibitor-search.html | Organiser page https://sps.mesago.com/nuernberg/en/expo.html, opened 2026-12-15 |
| **HANNOVER MESSE** | Medium: suppliers and partners; Pilz, Siemens and others present | **5–8 Apr 2027** | via https://www.hannovermesse.de | Organiser page https://www.hannovermesse.de/en/for-visitors/opening-hours/, opened 2026-12-15 |
| **LIGNA**, Hannover (woodworking machinery) | **High**: woodworking machine builders exhibit | **10–14 May 2027** | https://www.ligna.de/en/discover/exhibitor-product-search/ | https://www.ligna.de/en/news/news-articles/ligna-with-new-event-dates-from-2027-onwards, opened 2026-12-15 |
| **automatica**, Munich (robotics, assembly, handling; every two years) | **High**: robot-cell and assembly machine builders | **22–25 Jun 2027** | Exhibitor directory at https://automatica-munich.com/en/trade-fair/exhibitor-directory/ | https://automatica-munich.com/en/trade-fair/plan-your-visit/opening-hours/, opened 2026-12-15 |
| **FACHPACK**, Nuremberg (packaging) | **High**: packaging machine builders, many mid-sized DACH firms | **21–23 Sep 2027** | https://www.fachpack.de/en/exhibitors-products/find-exhibitors (may still show the 2025 list) | https://www.fachpack.de/en/all-about-the-exhibition/fachpack/messedetails, opened 2026-12-15 |
| **interpack**, Düsseldorf (packaging and processing) | **High**: use the **2026 exhibitor list** as a target source now | 2026 edition is past. **Next: 10–15 Jun 2029** (six days, Sun–Fri) | https://www.interpack.com/vis/v1/en/search ("Exhibitors & Products 2026") | https://www.interpack.com (opened) and https://www.industrial-production-worldwide.com/news/interpack-2029-moving-new-date-and-adopting-more-compact-trade-show-format (opened), 2026-12-15 |
| **EMO** (machine tools) | Medium: machine tools often use CNC-integrated safety, not a separate F-PLC program. Check in interviews. | **No EMO Hannover in 2027.** EMO MILANO **4–8 Oct 2027** (fieramilano). EMO Hannover returns in 2029. | Check https://www.emo-milan.com (returned 503 on 2026-12-15) | UCIMU press release PDF https://machinesitalia.org/sites/default/files/news_pdf/UCIMU%20Press%20Release%20EMO%202027.pdf (text read); VDW decision https://vdw.de/en/emo-the-worlds-leading-trade-fair-for-production-technology-to-remain-in-hanover/ (search result), 2026-12-15 |
| **drinktec**, Munich (beverage and liquid food) | Medium-high: filling and packaging lines | 2025 edition is past. **Next: 11–15 Sep 2028** | 2025 exhibitor list, if still online, via https://www.drinktec.com (not checked) | https://messe-muenchen.de/en/events/drinktec-2028.html, opened 2026-12-15 |
| **Fakuma**, Friedrichshafen (plastics processing) | Medium: injection-moulding and automation suppliers | 2026: 12–16 Oct 2026 (past). **2027: 11–15 Oct 2027 per third-party listings only (UNVERIFIED)** | via https://www.fakuma-messe.de | https://fakuma-messe.de/en/specials/fakuma-2026-with-new-scheduling/ (2026 dates only), 2026-12-15 |
| **K**, Düsseldorf (plastics and rubber) | Medium: plastics machinery | **18–25 Oct 2028** | via https://www.k-online.com | Search result citing the organiser, 2026-12-15 |

**Recommended fair calendar for 2027:**
- HANNOVER MESSE (Apr): partners and meetings.
- LIGNA (May): woodworking targets.
- SPS Italia (May): see §4.3.
- automatica (Jun): robot-cell builders.
- FACHPACK (Sep): packaging.
- SPS Nuremberg (Nov): channels and visitors.

Book meetings **before** each fair. A fair meeting also creates the "prior contact" needed for lawful e-mail follow-up in Germany (§3).

### 4.3 Italy

| Source | What you get | URL | Status |
|---|---|---|---|
| **UCIMA** (Italian packaging machinery makers) | "Elenco aziende": about 180 member companies with address, phone, website; filter by town | https://www.ucima.it/aziende/ | Opened 2026-12-15 |
| **ACIMALL** (Italian woodworking machinery and tools) | "Imprese associate" member list with guided search | https://www.acimall.com/imprese-associate/pagina-1 | Link found on https://www.acimall.com, opened 2026-12-15 |
| **AMAPLAST** (Italian plastics and rubber machinery; ~160–170 members per third-party sources) | Member directory location not confirmed | https://www.amaplast.org | Site returned HTTP 503 on 2026-12-15 (UNVERIFIED) |
| **SPS Italia**, Parma (automation fair) | Italian controls engineers and integrators | **25–27 May 2027** at Fiere di Parma; exhibitor list under "Exhibitors and Products" | https://spsitalia.it.messefrankfurt.com/parma/en.html, opened 2026-12-15 |
| **IPACK-IMA**, Milan (packaging and processing) | Italian packaging OEMs | **29 May – 1 Jun 2028** per press coverage (official page not opened: UNVERIFIED) | https://www.ipackima.com |
| **EMO MILANO 2027** | Machine tools (see §4.2) | 4–8 Oct 2027 | See §4.2 |

**Italy note:** many Italian packaging OEMs use Siemens and Rockwell. Language matters: use English first, and get Italian translations reviewed by a native speaker before use. Italy is priority B until DACH is validated.

### 4.4 Nordics

| Source | What you get | URL | Status |
|---|---|---|---|
| **Teknologiateollisuus** (Technology Industries of Finland) | 84-page PDF list of member companies (names only, 16 Sep 2024). Very broad, so filter for machine builders by hand. | https://teknologiateollisuus.fi/wp-content/uploads/2024/09/Teknologiateollisuuden-jasenyritykset-16.9.2024.pdf | Opened 2026-12-15 (list is from 2024) |
| **Teknikföretagen** (Association of Swedish Engineering Industries, ~4,500 members) | No public member search found | https://www.teknikforetagen.se | Found by search; no directory (UNVERIFIED) |
| **Automationsteknik**, Malmö | Nordic automation fair | 19–20 May 2027 per third-party listings (**UNVERIFIED**; confirm with the organiser) | e.g. https://www.eventseye.com/fairs/f-automationsteknik-31905-1.html |
| **Scanautomatic**, Gothenburg | Nordic automation fair | 2026 edition 20–22 Oct 2026 (past); next expected Oct 2028 per third-party listings (**UNVERIFIED**) | https://www.scanautomatic.se (not opened) |

**Nordics note:** priority C for now. The best Nordic route is likely LinkedIn (§4.5) plus Siemens/Rockwell integrators in the region (§4.6).

### 4.5 LinkedIn title searches (EN and DE)

LinkedIn supports Boolean search with quotes, parentheses, NOT, AND and OR, typed in capitals. Source: https://www.linkedin.com/help/linkedin/answer/75814 (found by search 2026-12-15). Put the strings into the **Title** filter, then filter by location (DACH) and industry ("Machinery Manufacturing" / "Maschinenbau").

**German titles:**
```
("Leiter Steuerungstechnik" OR "Leiter Elektrokonstruktion" OR "Teamleiter Elektrokonstruktion" OR "Teamleiter Steuerungstechnik" OR "Leiter Automatisierung" OR "Gruppenleiter SPS")
```
```
("Sicherheitsingenieur" OR "Maschinensicherheit" OR "funktionale Sicherheit" OR "CE-Koordinator" OR "CE-Beauftragter" OR "CE-Manager" OR "Produktsicherheit")
```
```
("SPS-Programmierer" OR "Softwareentwickler SPS" OR "Inbetriebnahme" OR "Validierung") AND (Safety OR Sicherheit)
```

**English titles:**
```
("Functional Safety Engineer" OR "Machine Safety Engineer" OR "Machinery Safety" OR "Safety Validation Engineer" OR "CE Coordinator" OR "Product Compliance")
```
```
("Head of Controls" OR "Controls Engineering Manager" OR "Head of Automation" OR "Electrical Engineering Manager" OR "Lead Controls Engineer")
```

**Exclusions** (add with NOT, if the operator limit allows):
```
NOT (Recruiter OR "Talent Acquisition" OR Student OR Werkstudent OR Sales OR Vertrieb)
```

**Keyword boosters** (profile text, not title): `"TIA Portal" "F-CPU" "S7-1500F" "GuardLogix" "Safety Integrated" "ISO 13849" "SISTEMA" "Abnahme" "FAT" "SAT"`.

**Good LinkedIn practice:**
- Look at the person's last 3 posts before contacting them. A comment on their post is a soft first touch.
- Follow the company page.
- **CMSE® holders and "FS Engineer (TÜV Rheinland)"** often show the certificate on their profile. Search `"CMSE" OR "FS Engineer"` with machine-builder industries.

### 4.6 Channels: functional-safety consultancies and system integrators

Consultancies and integrators see **many** machine builders' change processes. Use them to learn fast, borrow credibility (risk #8 in `00-SYNTHESIS.md`), and get introductions.

| Source | What you get | URL | Status |
|---|---|---|---|
| **Certipedia list of FS Engineers (TÜV Rheinland)** | Public list of valid FS Engineer certificates: name, country, topic, valid-until. 17,753 entries on 2026-12-15; filter by country and topic. Use it to find **independent consultants and small consultancies** (cross-check on LinkedIn). Do not mass-mail from it (GDPR). | https://www.certipedia.com/search/matching_fs_engineer_certificates?locale=en (linked from https://www.tuv.com/landingpage/en/training-functional-safety-cyber-security/detail-pages/zertifikate/fs-engineer.html) | Opened 2026-12-15 |
| **CMSE® (Certified Machinery Safety Expert)**, by Pilz with TÜV NORD | Course and certificate; holders list it on LinkedIn. No public register found. | https://www.pilz.com/en-INT/trainings/cmse | Found by search 2026-12-15 |
| **Siemens Solution Partner Finder** (Automation Drives) | Siemens-certified integrators by technology module (e.g. Safety Integrated, if offered), industry and country | https://www.partnerfinder.automation.siemens.com/s/siemens-partner-finder?language=en_US (linked from https://www.siemens.com/de-de/partners/industry/solution-partners/) | Link verified on the Siemens page 2026-12-15; the finder itself needs JavaScript, so open it in a browser |
| **Rockwell Automation PartnerNetwork, system integrator locator** | Integrators by country, capability, machine segment | e.g. https://www.rockwellautomation.com/de-at/sales/partner-locator.html?ptyp=SI | Rockwell pages return HTTP 403 to automated fetch; found by search only (UNVERIFIED) |
| VDMA Electrical Automation (see §4.1) | Supplier and integrator members | https://www.vdma.eu/electrical-automation | Found by search |
| SPS Nuremberg exhibitor search (see §4.2) | Filter by product group for "safety technology", "engineering services" | https://sps.mesago.com/nuernberg/en/expo/exhibitor-search.html | Opened 2026-12-15 |

**Partner types and what to offer them:** see `OUTREACH.md` §6.
- FS consultancies (risk assessment, validation, CE): co-deliver the concierge pilot; referral fee.
- Siemens/Rockwell integrators that write safety code for OEMs.
- Version-control vendors (Copia, AMDT octoplant, CodeShuttle, Comquent IndustrialFlow; see `04-competition.md` §6.8): integration or partnership talks later. They are **not** interview targets for customer pain.

---

## 5. Warm paths first

Order of channels (best first):
1. **Personal network:** former colleagues, university (Lehrstühle für Automatisierungstechnik), alumni.
2. **Introductions** from FS consultants and integrators (§4.6).
3. **Trade-fair meetings** booked in advance (§4.2).
4. **LinkedIn** connection plus a value-first message (`OUTREACH.md`).
5. **Speaking or writing:** a short, correct article in German on "Abnahme von Änderungen: die Auswirkungsanalyse" (impact analysis at change acceptance). Get it reviewed by an FS advisor before publishing.
6. **Cold e-mail:** only where lawful (§3).

---

## 6. Scoring model

Score each company from 0 to 100. Score it once at research time, and update it after the first contact.

| Factor | Weight | 0 points | Half points | Full points |
|---|---|---|---|---|
| **F1 Safety platform fit** | 25 | No F-CPU / GuardLogix evidence | Evidence of Siemens/Rockwell but safety platform unknown | Evidence of S7 F-CPU or GuardLogix (job ad, case study, manual download page, photos of the machine control cabinet) |
| **F2 Company profile** | 15 | Disqualifier D1–D9 | Outside 50–1,000 employees or not DACH | 50–1,000 employees, DACH, own machines CE-marked |
| **F3 Sector / change intensity** | 15 | Standard machines, rarely changed | Mixed | Special machines, variants, retrofit business, frequent commissioning changes |
| **F4 Trigger event** (T1–T8) | 20 | None found | One trigger older than 12 months | One or more triggers in the last 12 months |
| **F5 Safety maturity signal** | 10 | No safety roles visible | One safety/CE role visible | Dedicated FS engineer or CE coordinator, CMSE/FS Engineer holders on staff |
| **F6 Reachability** | 15 | No contact found | Contact found, no shared connection | Warm intro possible or met in person |

**Priority:** A = 70–100 (contact this week) · B = 50–69 (next batch) · C = <50 (park).

**Calibrate after 10 interviews.** Compare the scores with real pain scores from the interviews (`INTERVIEW_GUIDE.md` §5). Change the weights if the model ranks the wrong companies high.

---

## 7. Target-list spreadsheet template (CSV)

Save as `targets.csv` **outside the Git repository**: it contains personal data (§3). Columns:

```csv
id,company,country,city,website,sector,employees_band,source_name,source_url,source_accessed,safety_platform,safety_platform_evidence_url,other_platforms,machine_types,ce_route,trigger_code,trigger_evidence_url,trigger_date,contact_name,contact_title,contact_linkedin,contact_role_type,warm_intro_via,email_consent,consent_date,consent_source,f1_platform,f2_profile,f3_sector,f4_trigger,f5_maturity,f6_reach,score_total,priority,status,first_touch_date,last_touch_date,next_step,next_step_date,interview_date,pain_score,pilot_stage,art14_notice_sent,delete_by,notes
```

**Allowed values:**
- `employees_band`: `<50`, `50-249`, `250-1000`, `1000-5000`, `>5000`
- `safety_platform`: `S7-F`, `GuardLogix`, `both`, `other`, `unknown`
- `ce_route`: `self-assessment`, `notified-body`, `unknown`
- `trigger_code`: `T1`…`T8` (several separated by `;`)
- `contact_role_type`: `buyer`, `champion`, `influencer`, `user`, `channel`
- `email_consent`: `none`, `given`, `fair-contact`, `existing-relationship` (meaning in §3)
- `status`: `new`, `researched`, `contacted`, `replied`, `interview-booked`, `interviewed`, `pilot-discussed`, `pilot-signed`, `lost`, `do-not-contact`
- `pilot_stage`: `-`, `sample-export`, `NDA`, `offer-sent`, `LOI`, `paid`

**Example row** (placeholders only, no real data):
```csv
001,<Company A>,DE,<City>,<https://...>,packaging,250-1000,LIGNA 2027 exhibitor search,https://www.ligna.de/en/discover/exhibitor-product-search/,2026-12-15,S7-F,<job-ad URL>,ET200SP,<cartoner>,unknown,T4,<job-ad URL>,2026-11-30,<Name>,Leiter Steuerungstechnik,<URL>,buyer,<mutual contact>,none,,,25,15,10,20,5,8,83,A,researched,,,LinkedIn connect,2026-12-17,,,-,no,2027-12-15,
```

---

## 8. Weekly routine (suggested)

| Day | Task | Output |
|---|---|---|
| Mon | Add 30 new rows from one source; score them | 30 scored rows |
| Tue | Send 10–15 LinkedIn connections (A-priority); comment on 5 posts | Touches logged |
| Wed | Follow-ups; ask 2 partners for intros | Intros requested |
| Thu | Interviews (aim for 3–5 per week from week 3) | Notes in template |
| Fri | Synthesis; update `GO_NO_GO.md` tracking table | Weekly numbers |

---

## 9. Open questions

1. Which sectors have the most post-FAT safety changes? (Packaging vs woodworking vs robot cells: unknown.)
2. Is the buyer the head of controls (hypothesis) or quality/CE? Track `contact_role_type` against who actually decides.
3. Do machine-tool builders with CNC-integrated safety have the same pain, or a different workflow?
4. Do Italian and Nordic machine builders feel MR urgency the same way as DACH? (The DGUV Test / GS-IFA-M25 route is German.)

## Sources (all accessed 2026-12-15)

All URLs are listed in the tables above. Additional sources:
- IHK München, "Marketing per E-Mail, Telefon, Brief etc.": https://www.ihk-muenchen.de/ratgeber/recht/werbung-fairer-wettbewerb/marketing-per-email-telefon-brief-etc/
- LinkedIn Help, "Personalize invitations to connect": https://www.linkedin.com/help/linkedin/answer/46662
- LinkedIn Help, "Use Boolean search on LinkedIn": https://www.linkedin.com/help/linkedin/answer/75814 (search result only)
- Persona and trigger background: `docs/research/07-users-workflows.md`, `docs/research/01-regulation.md`, `docs/research/04-competition.md`
