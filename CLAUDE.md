# CLAUDE.md — LogicProof

Persistent instructions for every Claude Code session. Keep under ~150 lines.

## What LogicProof is
On-prem decision-support tool for EU machine builders: shows **which safety functions a PLC
code change touches** (Siemens TIA Portal, Rockwell Studio 5000; later CODESYS/TwinCAT) and
produces **audit-ready evidence** for the EU Machinery Regulation (EU) 2023/1230 and the
Cyber Resilience Act (EU) 2024/2847. Full brief: `LOGICPROOF_MASTER_PROMPT.md`.

## Start of every session
1. Read this file and `docs/STATUS.md`.
2. Continue from "Next steps" in STATUS.md. Do not redo completed research unless its sources
   are older than 3 months or the founder asks.

## End of every session
Update `docs/STATUS.md`, commit (Conventional Commits), print a short summary of what changed
and what is next.

## Ground rules (non-negotiable — from master prompt §2)
1. **Research before code.** No production code until Phase 0 + Phase 1 docs exist and the
   founder passes GATE 1.
2. **Never fabricate.** No invented papers, DOIs, clauses, vendor features, prices, APIs,
   formats or statistics. Mark anything unverified as `UNVERIFIED`. Cite URL + access date.
3. **Verify every date and legal claim** in the brief yourself.
4. **Customer code is crown-jewel IP.** Nothing leaves customer premises by default: no
   telemetry, no cloud LLM calls, no runtime network calls unless the customer enables them.
5. **Deterministic analysis.** Same inputs → same results and hashes. Safety-relevance
   decisions are rule-based and explainable. ML/LLM may only suggest or explain.
6. **No vendor licence violations.** No redistribution/reverse-engineering of vendor DLLs or
   protected formats; never break know-how protection. Log questions in
   `docs/legal/OPEN_QUESTIONS.md`.
7. **Decision support, not a certifier.** Use "flags", "suggests", "evidence"; never
   "certifies" or "guarantees".
8. **Small reviewable steps.** Task list; commit after each meaningful step; never commit
   secrets.
9. **Stop at every GATE** (summary, options with trade-offs, recommendation, wait).
10. **Memory on disk:** this file, `docs/STATUS.md`, `docs/decisions/`.

## Phases and gates
| Phase | Output | Gate |
|---|---|---|
| 0 Research | `docs/research/00-07*.md` | GATE 0 |
| 1 Product rethink | `docs/product/01-concept-exploration.md`, `02-PRD.md` | GATE 1 |
| 2 Architecture | `docs/architecture/ARCHITECTURE.md`, ADRs | GATE 2 |
| 3 Repo foundation | monorepo, CI, quality bars | — |
| 4+ Milestones M1–M8 | see master prompt §8 | gate per milestone |

## Repo map (current)
```
LOGICPROOF_MASTER_PROMPT.md   full founding brief (source of truth for scope)
CLAUDE.md                     this file
docs/STATUS.md                current phase, progress, next steps, open questions
docs/research/                Phase 0 research (never delete; add dated notes)
docs/product/                 Phase 1 concept + PRD
docs/architecture/            architecture, threat model
docs/decisions/               ADR-NNNN-title.md
docs/legal/                   OPEN_QUESTIONS.md (licensing, IP)
docs/validation/              customer-validation material
docs/user-guide/              (later)
```
Planned code layout (after GATE 2): `crates/`, `services/api/`, `apps/web/`,
`agents/tia-export/`, `corpus/`, `tests/e2e/`, `deploy/`.

## Build / test
No code yet. Commands will be added here after Phase 3.

## Research doc format
Each `docs/research/NN-topic.md`: Summary · Findings · Sources (URL + access date) ·
Confidence · Open questions · Implications for LogicProof.

## Git
Development branch for cloud sessions: `claude/admiring-allen-rf1fdz`.
