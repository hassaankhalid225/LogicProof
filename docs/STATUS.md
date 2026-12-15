# LogicProof — Status

**Last updated:** 2026-12-15
**Current phase:** Phase 2: Architecture and decisions (in progress)
**Next gate:** GATE 2 (architecture, ADRs, risk-reduction plan)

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

## In progress (parallel agents, started 2026-12-15)
- A: `docs/architecture/ARCHITECTURE.md` + ADR-0002…
- B: `docs/architecture/IR_SPEC.md` + `ANALYSIS_SPEC.md` (IR, semantics, slicing, diff, impact)
- C: `docs/architecture/THREAT_MODEL.md` + `docs/security/` (CRA product-security process)
- D: `docs/product/DESIGN_SYSTEM.md` + wireframes
- E: `docs/validation/EVALUATION_PLAN.md` (synthetic safety corpus, seeded mutations, metrics)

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
