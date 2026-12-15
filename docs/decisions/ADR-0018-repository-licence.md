# ADR-0018: Licence for our own repository: proprietary

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder); licence wording pending counsel (L-01)
- **Date:** 2026-12-15
- **Deciders:** founder (L-01), with counsel for the final text
- **Related:** L-01; `docs/legal/POLICIES_DRAFT.md` §2; NFR-090, NFR-091; ARCHITECTURE §21

## Context

`OPEN_QUESTIONS.md` L-01 asks whether the repository is proprietary by default; it is a P0 founder decision before Phase 3. The product is sold as on-prem licences (PRD §11). We depend only on permissive open-source licences (POLICIES §2.1), which allow use in proprietary products if notices are kept. The customer may want to inspect the export agent's source (ADR-0016).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. Proprietary, all rights reserved** | Simple; keeps all options (later open-sourcing of parts, dual licensing); matches on-prem licence sales | No community contributions; must manage third-party notices carefully |
| B. Source-available (e.g. BUSL-1.1) | Customers can read the code | Licence complexity; not "open source"; little benefit before product-market fit |
| C. Open core (permissive core, proprietary evidence/workflow) | Community, credibility with engineers | Exposes the analysis depth that is our moat (research/00 insight 2); premature |

## Decision

**Option A: proprietary.** Revisit open-sourcing specific parts (e.g. the evidence verifier, so assessors can verify packs with an independent open tool) after the first paid pilots.

**Placeholder `LICENSE` text (to be replaced by counsel's wording; the lead creates the file in Phase 3 after the founder confirms L-01):**

```
Copyright (c) 2026 [LEGAL ENTITY NAME]. All rights reserved.

This software and its source code are confidential and proprietary to
[LEGAL ENTITY NAME]. No licence is granted to use, copy, modify, merge,
publish, distribute, sublicense or sell copies of this software, in whole
or in part, except under a separate written agreement with
[LEGAL ENTITY NAME].

Third-party components are licensed under their own terms; see
THIRD_PARTY_NOTICES and the SBOM shipped with each release.
```

Related rules:
- A generated `THIRD_PARTY_NOTICES` file (from cargo metadata and the npm lockfile) ships in every bundle and binary distribution.
- Every source file may carry a short header `SPDX-License-Identifier: LicenseRef-LogicProof-Proprietary` (decide in Phase 3).
- Contributors (including contractors) sign an IP assignment or contributor agreement (counsel; L-20 covers pilot inventions).

## Consequences

- Phase 3 can start once the founder confirms and the legal entity name is known.
- Permissive dependencies remain compatible; copyleft stays excluded from builds (POLICIES §2.2).
- If we later publish a verifier, it gets its own ADR and licence (e.g. Apache-2.0).

## Sources
- Project documents only: `docs/legal/OPEN_QUESTIONS.md` L-01; `docs/legal/POLICIES_DRAFT.md` §2; PRD §11.
