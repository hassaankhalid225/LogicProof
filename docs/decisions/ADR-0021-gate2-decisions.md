# ADR-0021: GATE 2 decisions (architecture accepted)

- **Status:** Accepted
- **Date:** 2026-12-15
- **Deciders:** lead engineer, under the founder's explicit delegation ("implement whatever decision you think is best")
- **Related:** `docs/architecture/CONSISTENCY_REVIEW.md` §2 (D-01..D-12); ADR-0002..ADR-0020; `docs/legal/OPEN_QUESTIONS.md`

## Context

Phase 2 produced ARCHITECTURE.md, ADR-0002..ADR-0020, IR_SPEC, ANALYSIS_SPEC, INSTRUCTION_SEMANTICS, THREAT_MODEL, the security documents and a risk-reduction plan. An independent consistency review fixed 39 inconsistencies. It judged the set "ready for GATE 2 with conditions" and listed 12 decisions. The founder delegated gate decisions to the lead.

## Decision

1. **ADR-0002..ADR-0020 are Accepted.** ADR-0018 (proprietary licence) is accepted as a direction only. The final licence wording waits for counsel (L-01).
2. **Hash domain separation:** add the semantic-hash kinds `record` (change-record binding, ADR-0011) and `audit.entry` (audit-log chain, ADR-0010), as written in IR_SPEC §11 (IR-33). `lp-canon` must implement them.
3. **Review decisions:**

| ID | Decision |
|---|---|
| D-01 | Signing is a module in `lp-server` with a key readable only by its OS user. PKCS#11/HSM is a configuration option. A separate signer process is a v1.x hardening item. |
| D-02 | **Open (founder/counsel, L-31).** Interim rule: names in the identity register are kept for the evidence-retention period. No shorter setting is allowed for Safety approvers. |
| D-03 | **Open (counsel, L-37/L-38/L-39).** Must be resolved before the first offline bundle reaches a pilot. Until then, no new dependency outside POLICIES §2.1 without an entry in OPEN_QUESTIONS. |
| D-04 | Approvals are signed with the server key in v1. Per-user signing (smartcard or security key) comes in v1.x. |
| D-05 | Evidence-pack export is not encrypted by default in v1. Ask the pilots about this. |
| D-06 | Git fetch runs in `lp-server`, restricted by an exact-host allowlist. A separate helper is a v1.x option. |
| D-07 | The evaluation harness (`lp-corpus-check`, `lp-bind`, `lp-mutate`, `lp-eval`) goes in the separate `logicproof-corpus` repository. |
| D-08 | Pilots default to the `ci+refine` interprocedural mode. False-positive numbers for plain `ci` are reported separately. |
| D-09 | ARCHITECTURE Appendix B is adopted as proposed. Release root-key custody and the CRA support period remain founder decisions. |
| D-10 | CLAUDE.md is updated to the separate corpus repository. `corpus/` (README, LICENSES, schema) stays in this repository as a staging area until `logicproof-corpus` is created. Customer or vendor files are never committed here. |
| D-11 | VEX statements ship with every release bundle from M8. |
| D-12 | The default four-eyes policy also requires author ≠ reviewer (configurable; SR-044). ADR-0011/FR-053 follow this. |

## Consequences

- Phase 3 (repository foundation) proceeds on this architecture, and M1 starts after it.
- Founder-only items stay open: D-02 (L-31), D-03 (L-37..L-39), release root-key custody, the CRA support period, and every P0 legal item before pilots.
- Accepting these ADRs does not settle any legal question. It does not authorise building the Openness agent: ADR-0016 still waits for L-02.
