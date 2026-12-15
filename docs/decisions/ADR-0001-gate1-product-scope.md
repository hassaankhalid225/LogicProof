# ADR-0001: GATE 1, product shape and v1 scope

- **Status:** Accepted
- **Date:** 2026-12-15
- **Decided by:** the founder delegated the decision ("whatever you think is best, implement it"). The lead agent decided as recommended at GATE 1.

## Context
Phase 1 produced `docs/product/01-concept-exploration.md` (8 reframes scored) and `docs/product/02-PRD.md`. They rest on the Phase 0 research (`docs/research/00`–`09`).

## Decisions
1. **Product framing:** LogicProof is an on-prem **change-impact assistant for safety acceptance**. Wording is always "impact analysis for acceptance", never "acceptance tool". The vendor procedure (Siemens §11.10 / Rockwell) and a named engineer remain the authority, and LogicProof never accepts, certifies or guarantees.
2. **Scope and order:**
   - Siemens first: SimaticML + SIMATIC SD, F-blocks plus feeding standard code.
   - Rockwell L5X (M3) moves to the end of v1, after the web app (M7), with the option to slip it to v1.1.
   - The milestone order follows PRD §12.2: M0 → M1 → M2 → M4 → M5 → M6-lite → M7 → M3 → M8.
3. **Who builds v0.5 (assumption):** the founder plus AI agents. Revisit after the first two concierge pilots.
4. **Legal (founder actions, required before the first pilot):**
   - engage counsel for the P0 items in `docs/legal/OPEN_QUESTIONS.md`: FTO starting with EP2495625, Openness use (L-02/L-03), pilot contract (L-20);
   - buy ISO 13849-1:2023, IEC 61508-3 and EN 50742:2026.

   Engineering follows `docs/legal/POLICIES_DRAFT.md` until counsel answers:
   - no vendor DLLs or XSDs in the repo;
   - permissive-only dependencies;
   - our own synthetic corpus.
5. **Functional-safety advisor:** the founder recruits one before the first pilot. The tool-qualification argument and the GS-IFA-M25 mapping need that review.
6. **Pricing hypotheses to test** (PRD §11): €4,900 concierge pilot; Team €12–24k per safety project per year; Enterprise €36–60k per year.

## Consequences
- Phase 2 (architecture, ADRs, threat model, design system, evaluation plan) starts now.
- Production code may start after Phase 2 (GATE 2).
- The Siemens export agent that loads `Siemens.Engineering.dll` is built only after legal question L-02 is answered. Until then, ingestion relies on user-provided exports (SimaticML / SIMATIC SD / VCI folders).
