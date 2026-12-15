# ADR-0015: Local-LLM explanations deferred; ML never decides

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** ground rules 4 and 5; NG-7, NG-8; F-076 (Won't v1); NFR-012; R-03; patent risk EP3647943/US12073316 (research/06; `FTO_BRIEF.md` §8); ARCHITECTURE §1, §6.1

## Context

Engineers value plain-language explanations (master prompt §5.4 asks where modern techniques help). Competitors market AI copilots (research/04). But:
- safety-relevance decisions must be rule-based and explainable; ML/LLM may only suggest or explain (ground rule 5);
- no cloud LLM calls (ground rule 4, NG-7);
- analysis paths must contain no ML (NFR-012);
- an ML-based "change affects safety" gate is a patent-risk area pending FTO (POLICIES §4.3);
- an LLM explanation that contradicts the verdict could mislead a safety engineer (R-03).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. No LLM in v1; define the boundary now** | Zero risk to determinism, privacy and wording; no model licences to review; smaller install | No "AI" marketing story in v1 |
| B. Optional local LLM explanations in v1 | Nicer explanations | Model licences, GPU/CPU sizing on customer hardware, hallucination risk, evaluation effort; distracts from core |
| C. Cloud LLM | Best models | Violates ground rule 4; excluded |

## Decision

**Option A.** v1 contains no ML or LLM code and no model files. Explanations are the deterministic evidence paths, hop labels and rule texts (FR-036).

**Boundary for any future explanation feature (v2+):**
1. Runs **locally** on customer hardware, as a separate optional service, **off by default**, enabled by Admin (logged).
2. Input: only already-computed results (verdicts, paths, rule hits) and the code excerpts the user can already see. It cannot read other projects.
3. Output: text labelled "AI-generated explanation; not part of the analysis", shown next to, never instead of, the deterministic evidence.
4. **It cannot change** any verdict, slice, scope suggestion, disposition, approval or hash. Its output is **never** part of `result.json`, the analysis output hash or a signed statement.
5. No network egress; model and runtime licences go through POLICIES §2 intake.
6. Not used for mapping suggestions (F-022 stays rule-based) unless a new ADR, FTO advice and an evaluation show a benefit; even then only as a suggestion requiring human confirmation.

## Consequences

- Determinism (NFR-010–012) and the T2-style tool argument (NFR-080) stay simple.
- The architecture keeps a clean place for a later explainer: it would read result documents from the CAS and write separate, unsigned annotation documents.
- Marketing must not imply AI decisions (wording rule).

## Sources
- Project documents only: master prompt §2; PRD §1.4, §5.8, §7; `docs/legal/POLICIES_DRAFT.md` §4.3; `docs/legal/FTO_BRIEF.md` §8.
