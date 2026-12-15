# Open legal and licensing questions

Every licensing or IP question goes here. Not legal advice; a qualified lawyer must review.
Details and context: `docs/research/02-plc-formats.md`, `05-oss-and-corpus.md`, `06-ip.md`, `01-regulation.md`.

| # | Question | Source doc | Raised | Status | Priority | Brief section |
|---|---|---|---|---|---|---|
| L-01 | Repository licence: proprietary by default? | — | 2026-12-15 | Open (founder) | P0 | — (founder decision before Phase 3; low effort) |
| L-02 | May a third-party commercial tool load `Siemens.Engineering.dll` (TIA Openness) from the customer's install (CopyLocal=False) without a Siemens partner agreement? Do TIA EULA terms restrict automated access or use of exported data? Is Add-In signing needed from V21? | 02 | 2026-12-15 | Open | P0 | [LICENSE_REVIEW_BRIEF.md L-02](LICENSE_REVIEW_BRIEF.md#l-02) |
| L-03 | Siemens states Openness must not be used "in productive operation" or for F-acceptance data, and that external tools must meet IEC 61508-3 offline-tool requirements. What liability and tool-qualification position should LogicProof take? | 02, 04 | 2026-12-15 | Open | P0 | [LICENSE_REVIEW_BRIEF.md L-03](LICENSE_REVIEW_BRIEF.md#l-03) |
| L-04 | Rockwell Logix Designer SDK: licence terms; may a third-party tool invoke the customer's SDK; redistribution of clients/wheels? | 02 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-04](LICENSE_REVIEW_BRIEF.md#l-04) |
| L-05 | May we embed/redistribute vendor XSDs (SimaticML, L5X, PLCopen TC6, IEC 61131-10) or code generated from them? | 02, 05 | 2026-12-15 | Open | P1 (P0 if a pilot build contains XSD-derived code) | [LICENSE_REVIEW_BRIEF.md L-05](LICENSE_REVIEW_BRIEF.md#l-05) |
| L-06 | CODESYS: does reading customer FBS/Git JSON with our parser conflict with licence terms? Are PDE licences needed for CI exports? | 02 | 2026-12-15 | Open | P2 | [LICENSE_REVIEW_BRIEF.md L-06](LICENSE_REVIEW_BRIEF.md#l-06) |
| L-07 | Beckhoff TwinSAFE XML export is a "T3 tool" interface that will change "due to the legal situation". What obligations apply when we only read it? | 02 | 2026-12-15 | Open | P2 | [LICENSE_REVIEW_BRIEF.md L-07](LICENSE_REVIEW_BRIEF.md#l-07) |
| L-08 | LGPL-3.0 Rust crates (e.g. RuSTy) in a closed, statically linked binary: allowed? (Assumption: no.) | 05 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-08](LICENSE_REVIEW_BRIEF.md#l-08) |
| L-09 | Running GPL/LGPL tools (MATIEC, Blark, iec-checker, `l5x`) as separate processes in CI or as an optional customer-side comparison: OK? | 05 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-09](LICENSE_REVIEW_BRIEF.md#l-09) |
| L-10 | Clean-room policy: does studying copyleft grammars create derivative-work risk? | 05 | 2026-12-15 | Open | P0 | [LICENSE_REVIEW_BRIEF.md L-10](LICENSE_REVIEW_BRIEF.md#l-10); [POLICIES_DRAFT §2.4](POLICIES_DRAFT.md#2-oss) |
| L-11 | OSCAT legacy licence and EPL-2.0 (new OSCAT, PLCverif) code as private test data: allowed? | 05 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-11](LICENSE_REVIEW_BRIEF.md#l-11) |
| L-12 | SIMATIC AX Royalty-Free Software License v1.4 field-of-use clause vs use as a multi-vendor test corpus | 05 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-12](LICENSE_REVIEW_BRIEF.md#l-12) |
| L-13 | Siemens application examples / Rockwell sample code: internal testing use? Seek written permission? | 05 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-13](LICENSE_REVIEW_BRIEF.md#l-13) |
| L-14 | Do TIA / Studio 5000 EULAs restrict storing or publishing XML exported from projects *we* author? | 05 | 2026-12-15 | Open | P0 (internal use) / P2 (publication) | [LICENSE_REVIEW_BRIEF.md L-14](LICENSE_REVIEW_BRIEF.md#l-14) |
| L-15 | Dataset provenance: do AutoPLC (MIT) and PLCHaT (Apache-2.0) validly license OSCAT- and competition-derived content? | 05 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-15](LICENSE_REVIEW_BRIEF.md#l-15) |
| L-16 | Patent FTO before pilot sales: EP2495625 (Siemens), US8910131 (Pilz), EP2942683/US9703277 (Rockwell), EP3647943/US12073316 (Siemens), US9032376; full classification and assignee sweep | 06 | 2026-12-15 | Open (needs attorney) | P0 | [FTO_BRIEF.md §5-§7](FTO_BRIEF.md#5-known-references) |
| L-17 | CRA classification of LogicProof itself (default vs "important" product category) and resulting conformity route | 01 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-17](LICENSE_REVIEW_BRIEF.md#l-17) |
| L-18 | Product wording and liability: use of LogicProof output in a customer's MR technical file (decision support, not certification) | 01, 04 | 2026-12-15 | Open | P0 | [LICENSE_REVIEW_BRIEF.md L-18](LICENSE_REVIEW_BRIEF.md#l-18); [POLICIES_DRAFT §6](POLICIES_DRAFT.md#6-wording) |
| L-19 | New EU Product Liability Directive (EU) 2024/2853 (software is a "product"; applies to products placed on the market after 9 Dec 2026): can it reach LogicProof as an engineering tool, and what follows for wording, updates, insurance and B2B terms? | 01 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-19](LICENSE_REVIEW_BRIEF.md#l-19) |
| L-20 | Pilot and licence contract terms: NDA, ownership of customer code and results, data protection (DPA where we see personal data), on-prem / no telemetry, deletion, liability cap, IP indemnity, inventions made during pilots | — | 2026-12-15 | Open | P0 | [LICENSE_REVIEW_BRIEF.md L-20](LICENSE_REVIEW_BRIEF.md#l-20); [POLICIES_DRAFT §7](POLICIES_DRAFT.md#7-customer-data) |
| L-21 | Own patent filings vs defensive publication; does a pilot presentation under NDA count as disclosure; order of filing vs publishing | 06 | 2026-12-15 | Open (needs attorney) | P1 (P0 if any public demo, talk or paper is planned before pilots) | [FTO_BRIEF.md §9](FTO_BRIEF.md#9-defensive-publication-and-own-patents) |
| L-22 | CRA status of 2027 pilot software: is a pilot "making available on the market" (Art. 3(22)), so Art. 14 reporting applies? Does the Art. 4(3) testing exemption help, and what notice wording is needed? | 01 | 2026-12-15 | Open | P0 | [LICENSE_REVIEW_BRIEF.md L-22](LICENSE_REVIEW_BRIEF.md#l-22) |
| L-23 | Could LogicProof be a "safety component" (MR Art. 3(3)) or otherwise regulated under the Machinery Regulation? (Assumption: no.) | 01 | 2026-12-15 | Open | P1 | [LICENSE_REVIEW_BRIEF.md L-23](LICENSE_REVIEW_BRIEF.md#l-23) |
| L-24 | May LogicProof trigger the Siemens safety printout (or other STEP 7 Safety functions) through Openness, given Siemens says Openness must not be used "in productive operation" or for F-acceptance data? | 09, 02 | 2026-12-15 | Open | P1 | — |
| L-25 | Siemens sample/snippet field-of-use clause ("only with Siemens products"): may such content sit in a multi-vendor test corpus? | 08 | 2026-12-15 | Open | P1 | — |
| L-26 | May real plant PLC code published under MIT (e.g. reh3376 repo) be used as test corpus? Any confidentiality or ownership risk despite the licence? | 08 | 2026-12-15 | Open | P2 | — |
| L-27 | Repo whose MIT copyright line names a different person than the author (Marzetouna): is the licence grant valid? | 08 | 2026-12-15 | Open | P2 | — |
| L-28 | Siemens LSafe content redistributed inside an Apache-2.0 repo: may we rely on the Apache licence for it? (Assumption: no.) | 08 | 2026-12-15 | Open | P1 | — |
| L-29 | May we read the official SimaticML XSDs shipped with TIA into our tooling (code generation, validation)? See L-05 | 08 | 2026-12-15 | Open | P1 | — |
| L-30 | Safe-harbour wording for security researchers in the vulnerability disclosure policy | security/VULNERABILITY_HANDLING | 2026-12-15 | Open | P0 (CVD policy must be live before the first pilot install; VULNERABILITY_HANDLING §13) | — |
| L-31 | GDPR legal basis and 10-year retention of engineer identities in the audit log; includes a minimum identity-retention period for PRIVACY PD-3 | security/PRIVACY_AND_DATA_FLOW | 2026-12-15 | Open | P1 (P0 for pilots that run v1 with real users; PRIVACY §8) | — |
| L-32 | German works-council co-determination (§87 BetrVG, UNVERIFIED) for the audit log at customer sites | security/PRIVACY_AND_DATA_FLOW | 2026-12-15 | Open | P1 | — |
| L-33 | Does CRA Annex I(2)(l) require a user opt-out for the audit log? | security/PRIVACY_AND_DATA_FLOW | 2026-12-15 | Open | P1 | — |
| L-34 | Is a known analysis modelling gap a CRA "vulnerability"? What duty do we have to notify customers of analysis defects? | security/VULNERABILITY_HANDLING | 2026-12-15 | Open | P1 | — |
| L-35 | Lawfulness of support-period option S-B (≥10 years, support through the latest version) under CRA Art. 13(8)/(10)/(11) | security/VULNERABILITY_HANDLING | 2026-12-15 | Open | P1 | — |
| L-36 | When does the CRA Art. 14 24-hour clock start for a vendor without telemetry? | security/VULNERABILITY_HANDLING | 2026-12-15 | Open | P0 (with L-22; VULNERABILITY_HANDLING §13) | — |
| L-37 | May we bundle `elkjs` (EPL-2.0, unmodified) in the web app for graph layout? POLICIES §2.2 requires owner + counsel approval; default until answered: dagre (MIT) | architecture/ARCHITECTURE §13.2, ADR-0008 | 2026-12-15 | Open | P2 | — |
| L-38 | May we bundle fonts under the SIL Open Font License 1.1 (unmodified) in the web app and in generated PDFs? OFL is not on the POLICIES §2.1 list | ADR-0020 | 2026-12-15 | Open | P1 | — |
| L-39 | Licences outside the POLICIES §2.1 list in the chosen stack: (a) PostgreSQL License (`PostgreSQL`, permissive but not listed) for the bundled database (ADR-0007); (b) the official PostgreSQL container image and the base images of our own containers, shipped unmodified in the offline bundle, contain OS packages under GPL/LGPL and other licences (`UNVERIFIED` for the exact package list; check with the SBOM), while POLICIES §2.2 says copyleft tools are "never shipped": is mere aggregation of unmodified separate programs acceptable, or do we need minimal/distroless images? (c) `just` (CC0-1.0, ADR-0013), a developer tool that is not shipped: does POLICIES need an exception or a "build-only tools" rule? | architecture/CONSISTENCY_REVIEW | 2026-12-15 | Open | P1 (P0 if a pilot receives the offline bundle) | — |
| L-40 | `lru-cache` (BlueOak-1.0.0) enters the web toolchain as a dev/test-only dependency of jsdom (Vitest). BlueOak-1.0.0 is permissive but not on the POLICIES §2.1 list. Is it acceptable for build/test-only use (not shipped)? Related to the "build-only tools" rule asked in L-39(c). Until answered, the npm licence check lets it through as "pending approval" | Phase 3 foundation (apps/web) | 2026-12-15 | Open | P2 | — |
| L-41 | Public MIT/Apache repositories used for parser coverage measurement contain embedded third-party code whose own licence may differ from the repository licence: Siemens LGF library sources (154 files in AutoPLC; headers name Siemens Industry Online Support) and one Siemens LSafe file. They were excluded from the lp-st measurement and are not committed; note: the lp-sd local measurement (2026-12-15) did parse one such file (`lsafe-estop.s7dcl` from s7-lint-vscode, carries `S7_Safety`) in the scratchpad only, never committed, and no fixture or rule copies its content. May we use such files for private measurement at all (never committed, never shipped)? Related: L-11, L-15 | lp-st COVERAGE.md (2026-12-15) | 2026-12-15 | Open | P2 | — |

## Priority key (added 2026-12-15)

- **P0** blocks pilots (concierge or paid, 2027).
- **P1** blocks the v1 sale.
- **P2** later.

Current P0 items: L-01, L-02, L-03, L-10, L-14 (internal use), L-16, L-18, L-20, L-22, L-30, L-36; conditional P0: L-31 (pilots running v1 with real users), L-39 (pilots receiving the offline bundle).

Briefing documents for counsel:
- `FTO_BRIEF.md`: patent freedom-to-operate brief (L-16, L-21).
- `LICENSE_REVIEW_BRIEF.md`: licensing, CRA, liability and contract brief (L-02 to L-15, L-17 to L-20, L-22, L-23).
- `POLICIES_DRAFT.md`: internal engineering rules that apply until counsel answers.
