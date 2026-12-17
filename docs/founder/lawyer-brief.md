# Lawyer brief: open legal questions in priority order

**What it is for:** a cover note the founder can send to counsel with the two detailed briefs.
It lists every open question from `docs/legal/OPEN_QUESTIONS.md`, highest priority first,
with the exact question, why it matters to us, and where the detail is. **It contains no
legal conclusions of ours.** Where our files state an assumption, it is labelled as our
assumption for counsel to confirm or correct.

**Who:** the founder sends it; a software/IT and contract lawyer answers the licensing,
contract, CRA and liability questions; a patent attorney answers L-16 and L-21. One firm may
cover both, or two firms.

**Time (ESTIMATE):** 30 min for the founder to send it and book a first call. Counsel's
effort is counsel's estimate (`LICENSE_REVIEW_BRIEF.md` §10 asks for a fixed fee for the P0
set; `FTO_BRIEF.md` §10 has an RFQ template).

**Send with this note:**
- `docs/legal/LICENSE_REVIEW_BRIEF.md` (licensing, CRA, liability, customer terms)
- `docs/legal/FTO_BRIEF.md` (patent freedom to operate, own filings)
- `docs/legal/POLICIES_DRAFT.md` (our interim internal rules, for review)
- `docs/legal/OPEN_QUESTIONS.md` (the register)
- `docs/validation/CONCIERGE_PILOT.md` §5 (how pilot data is handled today)

**What we need back:** `LICENSE_REVIEW_BRIEF.md` §10 lists it: a short written answer per
question (starting with P0), templates (NDA, pilot agreement, DPA, on-prem licence; EN and DE
where advisable), a reviewed `POLICIES_DRAFT.md`, standard "decision support" wording, a list
of questions to put to vendors in writing, a quote, and a conflict check. Patent: an FTO
opinion per `FTO_BRIEF.md` §7.

**How results close conditions:** the lead records each answer in `OPEN_QUESTIONS.md`
(status, date, reference to counsel's letter) and in STATUS; answers to L-20 unblock the NDA
and real exports ([pilot-customer-pack.md](pilot-customer-pack.md)); answers to L-39 and
L-37..L-40 allow the offline bundle to go to a pilot site; L-30 lets the vulnerability
disclosure policy go live before the first pilot install.

Priority key (from `OPEN_QUESTIONS.md`): **P0** blocks pilots (concierge or paid, 2027);
**P1** blocks the v1 sale; **P2** later.

## 1. P0: needed before the first pilot

| # | Exact question (from the register) | Why it matters to us | Detail |
|---|---|---|---|
| L-20 | Pilot and licence contract terms: NDA, ownership of customer code and results, data protection (DPA where we see personal data), on-prem / no telemetry, deletion, liability cap, IP indemnity, inventions made during pilots | We receive customer code in the first pilot; no export is seen before an NDA is signed | `LICENSE_REVIEW_BRIEF.md` [L-20](../legal/LICENSE_REVIEW_BRIEF.md#l-20); `POLICIES_DRAFT.md` §7 |
| L-18 | Product wording and liability: use of LogicProof output in a customer's MR technical file (decision support, not certification) | Our first pilot report goes to a customer and may end up in their technical file | [L-18](../legal/LICENSE_REVIEW_BRIEF.md#l-18); `POLICIES_DRAFT.md` §6 |
| L-03 | Siemens states Openness must not be used "in productive operation" or for F-acceptance data, and that external tools must meet IEC 61508-3 offline-tool requirements. What liability and tool-qualification position should LogicProof take? | Defines how we may position Siemens analyses in pilots | [L-03](../legal/LICENSE_REVIEW_BRIEF.md#l-03) |
| L-02 | May a third-party commercial tool load `Siemens.Engineering.dll` (TIA Openness) from the customer's install (CopyLocal=False) without a Siemens partner agreement? Do TIA EULA terms restrict automated access or use of exported data? Is Add-In signing needed from V21? | Our planned Windows export agent depends on it; until answered, pilots use only files the customer exports in their own tool | [L-02](../legal/LICENSE_REVIEW_BRIEF.md#l-02) |
| L-22 | CRA status of 2027 pilot software: is a pilot "making available on the market" (Art. 3(22)), so Art. 14 reporting applies? Does the Art. 4(3) testing exemption help, and what notice wording is needed? | Decides which CRA duties apply during pilots | [L-22](../legal/LICENSE_REVIEW_BRIEF.md#l-22) |
| L-36 | When does the CRA Art. 14 24-hour clock start for a vendor without telemetry? | We collect no telemetry by design, so we learn of problems only from customers | `docs/security/VULNERABILITY_HANDLING.md` §13 |
| L-30 | Safe-harbour wording for security researchers in the vulnerability disclosure policy | The disclosure policy must be live before the first pilot install (VULNERABILITY_HANDLING §13) | `docs/security/VULNERABILITY_HANDLING.md` §13 |
| L-10 | Clean-room policy: does studying copyleft grammars create derivative-work risk? | Governs how our engineers (and agents) write parsers | [L-10](../legal/LICENSE_REVIEW_BRIEF.md#l-10); `POLICIES_DRAFT.md` §2.4 |
| L-14 | Do TIA / Studio 5000 EULAs restrict storing or publishing XML exported from projects *we* author? (P0 for internal use, P2 for publication) | Our own safety test corpus would be built this way | [L-14](../legal/LICENSE_REVIEW_BRIEF.md#l-14) |
| L-16 | Patent FTO before pilot sales: EP2495625 (Siemens), US8910131 (Pilz), EP2942683/US9703277 (Rockwell), EP3647943/US12073316 (Siemens), US9032376; full classification and assignee sweep | Needed before we charge for a pilot | `FTO_BRIEF.md` §5–§7 |
| L-01 | Repository licence: proprietary by default? (Founder decision; `LICENSE` is a placeholder; final proprietary licence wording needs counsel) | Every bundle and pack we hand out carries the licence | STATUS "Open questions for the founder" |

## 2. Conditional P0: needed before the first pilot *if* the condition applies

| # | Exact question | Condition that makes it P0 | Detail |
|---|---|---|---|
| L-39 | Licences outside the POLICIES §2.1 list in the chosen stack: (a) PostgreSQL License for the bundled database; (b) container base images with OS packages under GPL/LGPL and other licences shipped unmodified in the offline bundle (`UNVERIFIED` package list; check with the SBOM) — is mere aggregation acceptable, or do we need minimal/distroless images? (c) `just` (CC0-1.0), a build tool that is not shipped — exception or "build-only tools" rule? | A pilot site receives the offline bundle | `OPEN_QUESTIONS.md`; STATUS D-03 |
| L-31 | GDPR legal basis and 10-year retention of engineer identities in the audit log; includes a minimum identity-retention period for PRIVACY PD-3 | The pilot runs v1 with real user accounts | `docs/security/PRIVACY_AND_DATA_FLOW.md` §8; STATUS D-02 |
| L-05 | May we embed/redistribute vendor XSDs (SimaticML, L5X, PLCopen TC6, IEC 61131-10) or code generated from them? | A pilot build contains XSD-derived code | [L-05](../legal/LICENSE_REVIEW_BRIEF.md#l-05) |
| L-21 | Own patent filings vs defensive publication; does a pilot presentation under NDA count as disclosure; order of filing vs publishing | Any public demo, talk or paper before pilots. **Fact for counsel:** a demo of the web app with SYNTHETIC data is reachable without login at https://logicproof-demo.vercel.app (HTTP 200 and `x-robots-tag: noindex`, checked 2026-12-17) | `FTO_BRIEF.md` §9 |

## 3. Asked in STATUS for the first offline bundle (licence items L-37..L-40)

STATUS asks counsel for L-37..L-40 "before the first offline bundle reaches a pilot" (D-03).
L-39 is above; the others:

| # | Exact question | Priority |
|---|---|---|
| L-37 | May we bundle `elkjs` (EPL-2.0, unmodified) in the web app for graph layout? (Default until answered: not used) | P2 |
| L-38 | May we bundle fonts under the SIL Open Font License 1.1 (unmodified) in the web app and in generated PDFs? (Today: system fonts only) | P1 |
| L-40 | `lru-cache` (BlueOak-1.0.0) is a dev/test-only dependency of jsdom (Vitest). Is it acceptable for build/test-only use (not shipped)? | P2 |

## 4. Needed for a specific next step

| # | Exact question | Next step it unblocks | Priority |
|---|---|---|---|
| L-42 | May a purchased or trial TIA Portal + STEP 7 Safety licence be used for developing and testing a third-party analysis product, and may exports we author with it be committed to a private test corpus and used in CI? | Buying the licence for our own test exports (strongest M2/M4 evidence) | P1 |
| L-45 | Do MIT-licensed samples under the RockwellAutomation GitHub organisation carry additional terms that restrict use for testing a third-party product? May we cite Rockwell manuals (e.g. 1756-RM003) from a manually downloaded copy? | Rockwell manuals and Rockwell pilots ([pilot-readiness.md](pilot-readiness.md) §3.9) | P2 |
| L-46 | Typst-based PDF reports fail our licence and advisory gate (`psm` Apache-2.0 WITH LLVM-exception; `biblatex` 0BSD OR CC0-1.0; several RustSec advisories). May we allow these licences for these crates? Is a build without the bibliography crates acceptable? Which fonts may PDFs embed? | PDF reports (today: HTML that can be printed) | P1 |
| L-47 | Customer S3 object store: the planned crate `object_store` fails our licence/advisory gate (banned HTTP client crates, one RustSec advisory). No legal question on licences (they pass); this is a dependency-policy decision for us — listed so counsel knows it is not pending with them. | S3 storage (deferred) | P2 |
| L-48 | May our developers read the S7-GRAPH schema file installed with a licensed TIA Portal (`SW.PlcBlocks.Graph_v4.xsd`) to write a reader, and may that reader ship? (Related: L-05.) | S7-GRAPH support (today: opaque) | P2 |
| L-24 | May LogicProof trigger the Siemens safety printout (or other STEP 7 Safety functions) through Openness, given Siemens says Openness must not be used "in productive operation" or for F-acceptance data? | A possible future feature; not used today | P1 |

## 5. P1 and P2 (not pilot-blocking; for the same engagement if budget allows)

| # | Short form of the question (full text in `OPEN_QUESTIONS.md`) | Priority |
|---|---|---|
| L-04 | Rockwell Logix Designer SDK licence terms; third-party invocation; redistribution | P1 |
| L-08 | LGPL-3.0 Rust crates in a closed, statically linked binary (our assumption: no) | P1 |
| L-09 | GPL/LGPL tools as separate processes in CI or as optional customer-side comparison | P1 |
| L-11 | OSCAT legacy licence and EPL-2.0 code as private test data | P1 |
| L-12 | SIMATIC AX Royalty-Free Software License v1.4 field-of-use clause vs a multi-vendor test corpus | P1 |
| L-13 | Siemens application examples / Rockwell sample code for internal testing; written permission? | P1 |
| L-15 | Dataset provenance of AutoPLC (MIT) and PLCHaT (Apache-2.0) | P1 |
| L-17 | CRA classification of LogicProof (default vs "important") and conformity route | P1 |
| L-19 | New EU Product Liability Directive (EU) 2024/2853: can it reach LogicProof; consequences for wording, updates, insurance, B2B terms | P1 |
| L-23 | Could LogicProof be a "safety component" (MR Art. 3(3)) or otherwise regulated under the MR? (our assumption: no) | P1 |
| L-25 | Siemens sample/snippet field-of-use clause ("only with Siemens products") in a multi-vendor corpus | P1 |
| L-28 | Siemens LSafe content inside an Apache-2.0 repository (our assumption: we may not rely on the Apache licence for it) | P1 |
| L-29 | Reading the official SimaticML XSDs shipped with TIA into our tooling (see L-05) | P1 |
| L-32 | German works-council co-determination for the audit log at customer sites (§87 BetrVG, `UNVERIFIED`) | P1 |
| L-33 | Does CRA Annex I(2)(l) require a user opt-out for the audit log? | P1 |
| L-34 | Is a known analysis modelling gap a CRA "vulnerability"; duty to notify customers of analysis defects | P1 |
| L-35 | Support-period option S-B (≥ 10 years) under CRA Art. 13(8)/(10)/(11); also the CRA support period decision (D-09) | P1 |
| L-06 | CODESYS: reading FBS/Git files; PDE licences for CI | P2 |
| L-07 | Beckhoff TwinSAFE XML "T3 tool" interface obligations | P2 |
| L-26 | Real plant PLC code published under MIT as test corpus | P2 |
| L-27 | MIT copyright line naming a different person than the author | P2 |
| L-41 | Third-party code embedded in MIT/Apache repositories used for private parser measurement | P2 |
| L-43 | "Syn_Visu" library inside an MIT repository: does the MIT licence cover it? | P2 |
| L-44 | Copies of L5X files from other repositories: whose licence applies? | P2 |

## 6. Also for counsel or a broker (from our own pilot plan)

- Professional indemnity insurance before the first paid pilot
  (`docs/validation/CONCIERGE_PILOT.md` §5, "open question for the founder").
- Rockwell Software and Cloud Services Agreement: third-party automation, SDK use and
  reverse-engineering clauses (the page returned HTTP 403 to automated reads;
  `docs/research/09-gap-closing-log.md`, "Blocked — needs manual review").
