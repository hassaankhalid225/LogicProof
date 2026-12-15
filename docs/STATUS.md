# LogicProof — Status

**Last updated:** 2026-12-15
**Current phase:** Phase 0 — Deep research (**complete; waiting at GATE 0**)
**Next gate:** GATE 0: founder reviews `docs/research/00-SYNTHESIS.md` and confirms or redirects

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
- [x] GATE 0 summary to founder (waiting for decision)

### Phase 1 — Product rethink (after GATE 0)
- [ ] `docs/product/01-concept-exploration.md` (≥5 reframes, first principles, analogues, wedge)
- [ ] `docs/product/02-PRD.md`
- [ ] GATE 1

## Completed
- 2026-12-15: Repo skeleton, `CLAUDE.md`, `docs/STATUS.md`, master prompt saved.

- 2026-12-15: Phase 0 research complete. `docs/research/00`–`07` written. Process: a deep-research workflow (3-vote claim verification), 5 focused research passes, and lead re-verification of load-bearing facts (OJ EN/DE text, Siemens V21.1 safety manual, GitHub, patent page, arXiv, IEC webstore).

## In progress
- Waiting for the founder's GATE 0 decision.

## Next steps (after GATE 0 approval)
1. Phase 1: `docs/product/01-concept-exploration.md` (≥5 reframes; recommended wedge is a "safety change-impact & acceptance assistant", Siemens-first).
2. Phase 1: `docs/product/02-PRD.md`, then GATE 1.
3. In parallel: customer-validation docs (`docs/validation/`), legal briefing pack for FTO and licence review.
4. Research gaps to close before GATE 1:
   - recheck the OJ for a harmonised-standards decision or postponement;
   - manual check of Rockwell manuals (blocked to automated fetch);
   - remaining pain-signal searches (Reddit r/PLC, LinkedIn).

## Open questions for the founder
- GATE 0: confirm direction (Siemens-first change-impact & acceptance assistant), or redirect.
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
