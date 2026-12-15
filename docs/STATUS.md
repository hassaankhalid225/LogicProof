# LogicProof — Status

**Last updated:** 2026-12-15
**Current phase:** M1: IR + ST/SCL parser (starting); M0 concierge tooling (in progress)
**Next gate:** M1 demo gate (IR + ST/SCL parser)

## Task list

### Phase 0 — Research
- [x] 4.1 Regulation and standards → `docs/research/01-regulation.md`
- [x] 4.2 PLC ecosystems and file formats → `docs/research/02-plc-formats.md`
- [x] 4.3 Program analysis techniques → `docs/research/03-analysis-techniques.md`
- [x] 4.4 Competition deep-dive → `docs/research/04-competition.md`
- [x] 4.5 Open source and corpus → `docs/research/05-oss-and-corpus.md`
- [x] 4.6 Patents / FTO (preliminary) → `docs/research/06-ip.md`
- [x] 4.7 Users and workflows → `docs/research/07-users-workflows.md`
- [x] 4.8 Synthesis → `docs/research/00-SYNTHESIS.md`
- [x] GATE 0 passed 2026-12-15: founder approved proceeding with the recommended direction (Siemens-first safety change-impact & acceptance assistant) and asked for parallel agent-driven execution

### Phase 1 — Product rethink (after GATE 0)
- [x] `docs/product/01-concept-exploration.md` (8 reframes scored)
- [x] `docs/product/02-PRD.md`
- [x] GATE 1 passed 2026-12-15. The founder delegated the decisions; see `docs/decisions/ADR-0001-gate1-product-scope.md`

## Completed
- 2026-12-15: Repo skeleton, `CLAUDE.md`, `docs/STATUS.md`, master prompt saved.

- 2026-12-15: Phase 0 research complete. `docs/research/00`–`07` written. Process: a deep-research workflow (3-vote claim verification), 5 focused research passes, and lead re-verification of load-bearing facts (OJ EN/DE text, Siemens V21.1 safety manual, GitHub, patent page, arXiv, IEC webstore).

- 2026-12-15: Phase 1 complete, with these deliverables:
  - concept exploration and PRD (`docs/product/`);
  - customer-validation pack (`docs/validation/`);
  - legal briefing pack (`docs/legal/FTO_BRIEF.md`, `LICENSE_REVIEW_BRIEF.md`, `POLICIES_DRAFT.md`; questions L-01 to L-29);
  - gap-closing research (`docs/research/09-gap-closing-log.md`);
  - public format-sample study (`docs/research/08-format-samples.md`, 117 samples studied, none committed).

- 2026-12-15: Phase 2 complete, with these deliverables:
  - ARCHITECTURE, RISK_REDUCTION_PLAN, IR_SPEC, ANALYSIS_SPEC, INSTRUCTION_SEMANTICS, THREAT_MODEL;
  - ADR-0002 to ADR-0020;
  - docs/security/*;
  - DESIGN_SYSTEM and wireframes (private preview: https://claude.ai/artifact/5vYKE86kSwfj23jsLcmAre);
  - EVALUATION_PLAN and the corpus schema.
- 2026-12-15: GATE 2 passed (the founder delegated the decision). Founder-only items stay open: release root-key custody, and the CRA support period with counsel.

- 2026-12-15: Consistency review done (`docs/architecture/CONSISTENCY_REVIEW.md`, 39 fixes). ADR-0002..0020 Accepted; GATE 2 decisions D-01..D-12 recorded in `docs/decisions/ADR-0021-gate2-decisions.md`. D-02 and D-03 remain open for founder/counsel.

- 2026-12-15: Phase 3 foundation complete. Cargo workspace (all ARCHITECTURE §21 crates as skeletons), hardened `lp-xml`, `lp-canon` (RFC 8785, domain-separated SHA-256 incl. `record`/`audit.entry`), axum `/healthz`, Vite/React web skeleton with EN/DE, justfile, fuzz targets, CI workflow, cargo-deny. Lead re-ran `cargo test` (85 passed) and clippy (clean). GitHub CI not yet observed. Open: no secret scan in CI yet (gitleaks), L-40 (`lru-cache`, BlueOak-1.0.0, dev-only).

## In progress (parallel agents)
- M0 concierge tooling → `tools/concierge/` (stdlib Python, offline, synthetic test fixtures)

## Next steps (after GATE 1 approval)
1. Phase 2: `docs/architecture/ARCHITECTURE.md`, ADRs, `THREAT_MODEL.md`, design system and wireframes, then GATE 2.
2. Founder, in parallel:
   - customer outreach (`docs/validation/`);
   - functional-safety advisor;
   - lawyer for the P0 items in `docs/legal/OPEN_QUESTIONS.md`;
   - buy ISO 13849-1:2023, IEC 61508-3 and EN 50742:2026;
   - manual review of the blocked sources listed in `docs/research/09-gap-closing-log.md`.
3. M0 concierge scripts (per PRD) only after GATE 1 approval.

## Open questions for the founder
- GATE 1: approve the product shape and v1 scope in `docs/product/02-PRD.md` (see the questions in its §14).
- Licence for the repository (proprietary by default?): decide before Phase 3.
- Budget for: patent FTO (attorney), licence review (lawyer), purchase of ISO 13849-1:2023 / IEC 61508-3 / EN 50742:2026.
- Can you recruit a functional-safety advisor (certified FS engineer or consultancy)?
- Start customer interviews now (target ≥20), in parallel with Phase 1?

## Metrics
| Metric | Value | Target |
|---|---|---|
| Parse coverage ST/SCL | — | ≥95% |
| Parse coverage SimaticML LAD/FBD | — | ≥30 hand-verified networks |
| Parse coverage L5X | — | ≥90% |
| Slicing recall (seeded) | — | ≥95% |
| Slicing false-positive rate | — | ≤20% |
| Impact recall (mutation suite) | — | ≥95% |
| Analysis time, 2,000 POUs | — | <5 min |
| Crash-free fuzzing hours | — | ≥0.5 h per parser |
