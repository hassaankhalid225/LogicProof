# CONSISTENCY_REVIEW: Phase 2 documents

| | |
|---|---|
| **Date** | 2026-12-15 |
| **Reviewer** | Chief reviewer (AI agent) for the founder |
| **Scope** | `docs/architecture/` (ARCHITECTURE, RISK_REDUCTION_PLAN, IR_SPEC, ANALYSIS_SPEC, INSTRUCTION_SEMANTICS, THREAT_MODEL); ADR-0002 to ADR-0020; `docs/security/*.md`; `docs/product/DESIGN_SYSTEM.md`, `docs/product/wireframes/README.md`; `docs/validation/EVALUATION_PLAN.md`; `corpus/README.md`; `corpus/schema/ground-truth.schema.json` |
| **Reference** | `docs/product/02-PRD.md` and ADR-0001. Where documents disagreed, the fix follows them. For component boundaries, the monorepo layout and crate names, ARCHITECTURE.md §4.1 and §21 and ADR-0013 are authoritative and were **not** changed |
| **Method** | Cross-reading plus scripted checks: every FR/NFR/SR/T/F/ADR/L reference, relative links, and a search for prohibited wording |

## 1. Findings

"Edited = yes" means the inconsistency was fixed with a small, local edit. "Partly" means the v1 baseline was aligned and the remaining choice is listed in §2.

| ID | Documents | Issue | Resolution | Edited |
|---|---|---|---|---|
| C-01 | THREAT_MODEL §2.2 vs ARCHITECTURE §4.1 | THREAT_MODEL describes E-04 evidence-service as a separate process that renders HTML/PDF. ARCHITECTURE makes it a module inside `lp-server` and runs rendering in `lp-analyzer`. THREAT_MODEL had no name mapping | Added the name mapping (E-01…E-10 → `lp-server`, `lp-analyzer`, PostgreSQL, CAS, `lp-cli`); fixed the E-03, E-04 and E-08 rows | yes |
| C-02 | THREAT_MODEL DF-03, DF-04, DF-06 and diagram; PRIVACY diagram and §4.2 | They describe "local IPC / queue", the worker reading and writing the object store, and S3 access by the worker. ARCHITECTURE uses a file spool, and the analyzer never touches the CAS, S3 or the DB | DF rows and both diagrams now show the file spool; the PRIVACY §4.2 S3 row lists the api-server only | yes |
| C-03 | THREAT_MODEL DF-05, T-082–T-084, T-135, SR-084, SR-085, §8.6; SECURE_DEVELOPMENT SH-14, §15.1; PRIVACY D-11, D-12, §4.2–§4.4 | They assume the agent uploads over HTTPS with a token. ADR-0016 says the v1 agent has no network, no token and no server URL | Rows marked "only if a direct-upload mode is added; not in v1 (ADR-0016)". The PRIVACY outbound list and egress test now say "no connection" | yes |
| C-04 | THREAT_MODEL DF-10 vs ARCHITECTURE §4.1 | THREAT_MODEL says the api-server **or the analysis-worker** fetches from Git. ARCHITECTURE says only `lp-server` does | DF-10 fixed; the ARCHITECTURE sentence about DF-10 is reworded to match | yes |
| C-05 | PRIVACY §4.1, §4.2 vs ARCHITECTURE §2, §16 | The OpenTelemetry collector (optional, admin-configured) was missing from the "complete list" of outbound connections and from the commitment text | Row added; the commitment text now names the collector | yes |
| C-06 | THREAT_MODEL SR-071, T-060, §8.6; SECURE_DEVELOPMENT §5.2, §15.1; PRIVACY D-10 vs ARCHITECTURE §4.1 | The security documents require a separate OS user or process for the evidence-service. ARCHITECTURE keeps signing inside `lp-server` and calls splitting it a v1.x option | v1 baseline aligned: the key is readable only by the `lp-server` OS user and never by `lp-analyzer`. The separate signer is listed as decision D-01 (it would add a binary, which touches the layout) | partly |
| C-07 | DESIGN_SYSTEM §7.2–§7.4 vs ANALYSIS_SPEC §b.2, §f.8, §g.3 | Design system lacked: the *affected* qualifiers (restart-only, timing, context-merged, coarse); the class "not classified (limit)"; and edge labels beyond the four from FR-036 | Qualifier chips, the missing class and a pointer to the full label list added. The AN-07 note now says "behaviour unchanged never changes a verdict" | yes |
| C-08 | EVALUATION_PLAN Q-07, R6 vs ANALYSIS_SPEC AN-07 | The plan said the equivalence class lowers the verdict "until F-033", and allowed "not affected" for R6. AN-07 says the class never changes a verdict in v1 | Q-07 text fixed. R6 now expects *affected* plus an advisory class; "affected" and "unknown" are the acceptable verdicts | yes |
| C-09 | EVALUATION_PLAN Q-08, Q-10 vs ANALYSIS_SPEC §g.3, §b.2 | Q-08 assumed every unknown comes from a widened construct, but V1 (mapping) and V4 (content not visible) also give unknown. Q-10 allowed only the four FR-036 hop labels | Both now point to the spec's lists | yes |
| C-10 | `ground-truth.schema.json` `hopKind` vs ANALYSIS_SPEC §b.2 | The enum had no kinds for `DO`, `E` or `R` edges | Added `same_or_next_scan`, `external` and `restart`; the description maps every value to its edge kind. The JSON still parses. The verdict enum already matched | yes |
| C-11 | IR_SPEC IR-33 vs ADR-0005 decision 4 | IR-33 said "all hashes" are domain-separated. Its own table (and ADR-0005) keep artefact, CAS and pack-file hashes as plain SHA-256 | IR-33 reworded: semantic hashes are domain-separated; storage and file hashes are plain | yes |
| C-12 | IR_SPEC IR-35 vs ADR-0005 | IR-35 used `lpir_schema` = `1.0.0` and `hash_alg` = `sha-256`. ADR-0005 uses `schema` = `lpir/1.0` and `"alg": "sha256"` | IR-35 now uses the ADR-0005 values. The field name `lpir_schema` is kept because ANALYSIS_SPEC D-09 uses it | yes |
| C-13 | IR_SPEC IR-28, IQ-8 vs ADR-0005 | IR_SPEC said RFC 8785 had not been re-read. ADR-0005 read it and answers IQ-8 for these rules. IQ-8 also used the name `canon/1` instead of `lpir-canon/1` | Both updated | yes |
| C-14 | ARCHITECTURE §8.2 (sequence diagram), §10 | They describe the snapshot ID and unit hash as plain "SHA-256 of canonical JSON". ADR-0005 makes them `H(snapshot, …)` and `H(unit.sem, …)` | Wording aligned. No layout change | yes |
| C-15 | ADR-0010, ADR-0011, ARCHITECTURE §12.4 vs ADR-0005 | The record hash and audit `entry_hash` were plain SHA-256 over canonical JSON. These are semantic hashes, so the ADR-0005 rule asks for domain separation | They are now `H(record, …)` and `H(audit.entry, …)`, with both kinds added to the IR_SPEC §11 table. **Tell the scaffolding agent** (code impact only; layout unchanged) | yes |
| C-16 | ARCHITECTURE §14, ADR-0011, THREAT_MODEL §8.4, DESIGN_SYSTEM §7.6 | Three different lists of what the record hash covers. Tool version, final test scope and the active policy were missing in some of them | ADR-0011 is the single list (the union). The other three refer to it. Every FR-054 invalidator is covered | yes |
| C-17 | ADR-0010, ARCHITECTURE §12.4 vs THREAT_MODEL SR-040, §8.3 | Checkpoints: the ADR had no per-release checkpoint, which SR-040 requires. Verification: "after restore, weekly" in the ADR vs "start-up, daily, on demand" in SR-040 | Unified: checkpoints every 1,000 entries, daily and at every release; verification at start-up, after restore, daily and on demand | yes |
| C-18 | ADR-0010 vs THREAT_MODEL SR-046, §8.6 | ADR-0010 signs checkpoints with the instance key; the threat model wants a separate checkpoint key | The instance key is the default and the product supports a separate key (as SR-046 says). Stated in ADR-0010, ARCHITECTURE and PRIVACY D-10 | yes |
| C-19 | THREAT_MODEL SR-025, §8.2 vs IR_SPEC IR-07a | The threat model normalises paths to NFC. IR-07a keeps raw paths, and its collision check uses case folding only | Raw paths are kept and hashed. Two paths equal after NFC plus case folding are rejected as duplicates. Both documents say this | yes |
| C-20 | THREAT_MODEL T-041, SR-054 vs ANALYSIS_SPEC D-03 | The threat model uses time budgets that turn functions "unknown". D-03 says limits are counts, never wall-clock time, so a time limit would break determinism | Budgets are counts. A sandbox time or memory kill fails the job with no result, and nothing is shown as "not affected" | yes |
| C-21 | ADR-0010, ARCHITECTURE §12.4, PRIVACY, PRD NFR-050 | Retention | Consistent: at least 5 years, default 10. The identity-register floor (PD-3) is open: D-02 | no (none needed) |
| C-22 | ARCHITECTURE §14 vs ADR-0011, PRD FR-053 | ARCHITECTURE said Admin "cannot approve"; ADR-0011 says "cannot review or approve". ARCHITECTURE also did not mention the reviewer = approver switch | ARCHITECTURE aligned to ADR-0011 and FR-053 | yes |
| C-23 | THREAT_MODEL §8.4 / SR-044, SECURE_DEVELOPMENT §15.1 vs PRD FR-053, ADR-0011 | The security documents add "author ≠ reviewer" to the default policy. The PRD and ADR-0011 only require the approver to differ from the author and the reviewer | Product decision: D-12 | no |
| C-24 | Wireframes README, DESIGN_SYSTEM §7.6 vs FR-053, FR-054, ADR-0011 | Approval semantics, statuses and roles | Consistent (the validation-plan version was added to the dialog list under C-16) | n/a |
| C-25 | EVALUATION_PLAN §9 vs ADR-0001, PRD §12.2 | The order text read "M1 → … → M6 full", and there were no acceptance rows for M7, M3 or M8 | Order text fixed. Short M7, M3 and M8 rows added, built only from PRD criteria (FR-053/054, FR-083, NFR-030/031, L5X ≥ 90%); the one new threshold is marked *H*. RISK_REDUCTION_PLAN already matched | yes |
| C-26 | EVALUATION_PLAN Q-11, §6.4 vs PRD FR-042, ADR-0014, ARCHITECTURE §17, §22 | The plan ran 10 runs on Windows, and 3 runs on Linux only for pull requests. The PRD needs 100 runs on both OSs, and the ADR runs that on every PR | Aligned to 100 runs on Linux and 100 on Windows. The PR stage runs the ADR-0014 job separately; its time budget is set in Phase 3 | yes |
| C-27 | EVALUATION_PLAN Q-12, §6.1; `corpus/README.md` vs ARCHITECTURE §2.3, §18, §21 | Reference hardware is called a "PRD *H* laptop, fixed in Phase 2"; the generator is called `lp-scalegen` | Point to ARCHITECTURE §2.3 and to `tools/corpus-gen` | yes |
| C-28 | EVALUATION_PLAN E-05, E-06; `corpus/README.md` | Listed as open, but ADR-0013 (separate corpus repository) and ARCHITECTURE §2.3 answer them | Marked answered | yes |
| C-29 | EVALUATION_PLAN §6.1 vs ARCHITECTURE §21 | The harness tools `lp-corpus-check`, `lp-bind`, `lp-mutate` and `lp-eval` have no place in the layout | Layout not changed; a note was added. Decision D-07 | partly |
| C-30 | `corpus/` folder, CLAUDE.md repo map vs ARCHITECTURE §21, ADR-0013 | The product repository has a `corpus/` folder and CLAUDE.md plans one. ARCHITECTURE says the corpus is a separate repository | `corpus/README.md` now says the folder is temporary and moves to `logicproof-corpus`. CLAUDE.md not edited (instruction): D-10 | partly |
| C-31 | DESIGN_SYSTEM §3.1, §12; wireframes README vs POLICIES_DRAFT §2.1, ADR-0020, L-38 | The OFL 1.1 fonts are presented as allowed. OFL is not on the allow-list, and ADR-0020 waits for L-38 | Licence gate and fallback to system fonts added; the §12 claim is corrected. The §12 graph-library sentence now points to ADR-0008 | yes |
| C-32 | ADR-0007, ADR-0013, ADR-0012 vs POLICIES_DRAFT §2.1–§2.2 | Not on the allow-list: the PostgreSQL License; the base OS packages (GPL/LGPL, `UNVERIFIED` list) in the bundled official postgres image and in our own base images; `just` (CC0-1.0). ADR-0007 also writes its own exception ("run as unmodified separate programs") | Logged as **L-39** in OPEN_QUESTIONS. Decision D-03 | partly |
| C-33 | THREAT_MODEL §8.10 item 7; SECURE_DEVELOPMENT §12.1, §12.2, §19 SD-Q2 vs ADR-0012 | They still recommend minisign or cosign detached signatures. ADR-0012 chose DSSE with Ed25519, no minisign in v1, and cosign only for registry images | Marked as decided by ADR-0012; SD-Q2 answered | yes |
| C-34 | ARCHITECTURE §20.1 vs VULNERABILITY_HANDLING VX-1, SECURE_DEVELOPMENT §3, §11, THREAT_MODEL §8.10 | VEX ships in v1.x (ARCHITECTURE) vs in every bundle from M8 (security documents) | Cross-reference notes added in all four documents. Decision D-11 | partly |
| C-35 | THREAT_MODEL TM-Q2 vs ADR-0004 | TM-Q2 is open, but ADR-0004 answers the XML crate | Narrowed to the zip/YAML crates and default limits | yes |
| C-36 | `docs/legal/OPEN_QUESTIONS.md` vs VULNERABILITY_HANDLING §13, PRIVACY §8 | Priority mismatch: L-30 and L-36 are P0 in the source documents but P1 in the register; L-31 is conditional P0 in PRIVACY, plain P0 in the register, and missing from the P0 list | Register aligned to the source documents; P0 list updated; L-39 added | yes |
| C-37 | All scoped documents | References to IDs that do not exist | None found: every FR, NFR, SR, T, F, ADR and L reference resolves, and every relative markdown link resolves. Planned files (`VERIFY.md`, `schemas/...`, spike results) do not exist yet, which is expected | no (none needed) |
| C-38 | All scoped documents vs ADR-0001, PRD FR-070, NFR-081 | No affirmative "certifies", "guarantees", "compliant" or "LogicProof accepts" found. PRIVACY called its customer-facing promise the "no-telemetry guarantee", which the wording lint would reject in documents | Renamed to "no-telemetry commitment" | yes |
| C-39 | ARCHITECTURE §4.1 vs THREAT_MODEL §2.2 | The api-server was mapped as "E-01-style"; it is E-02 | Fixed | yes |

## 2. Decisions for the founder

These are product or legal choices, so the review does not decide them. The IDs are referenced from the edited documents.

| ID | Decision | Options | Recommendation |
|---|---|---|---|
| D-01 | Separate signer process / OS user for signing (SR-071, T-060, SECURE_DEVELOPMENT §5.2) | (a) v1 as ARCHITECTURE says: a module in `lp-server`, key readable only by its OS user; (b) a separate signer process in v1 (new binary and container; changes the layout, so it must be coordinated with the scaffolding agent) | (a) for v1 plus PKCS#11/HSM as an option; revisit (b) in v1.x |
| D-02 | Minimum retention of names in the identity register (PRIVACY PD-3) | No floor; or a floor equal to the evidence retention; or a fixed floor (e.g. 10 years for approvers) | Wait for counsel on L-31. Until then, keep default = evidence retention and allow no shorter setting for Safety approvers |
| D-03 | Licences outside POLICIES §2.1 (L-39; also L-37 elkjs, L-38 OFL fonts) | Grant explicit exceptions (PostgreSQL License; aggregation of unmodified OS packages in container images; CC0 for build-only tools), or switch to minimal/distroless images | Ask counsel; add a "build-only tools" rule and a "PostgreSQL License" entry to POLICIES if counsel agrees. Needed before the first offline bundle reaches a pilot |
| D-04 | Per-user signing for approvals (TM-Q3) | Server key (v1 baseline) or user-held smartcard / security key | Server key in v1; per-user signing in v1.x (ARCHITECTURE §12) |
| D-05 | Encrypted evidence-pack export (T-141, TM-Q4) | None (customer channel); or encryption to a recipient key | Ask pilots; default none in v1 |
| D-06 | Where the Git fetch runs (T-015, SR-113) | In `lp-server` (current) or in a separate network-restricted helper | `lp-server` with the exact-host allowlist in v1; a helper is a v1.x hardening option |
| D-07 | Location of the evaluation harness (`lp-corpus-check`, `lp-bind`, `lp-mutate`, `lp-eval`) | `tools/` in this repository (a layout addition), or the `logicproof-corpus` repository | Corpus repository, so that the product layout stays as scaffolded |
| D-08 | Default interprocedural mode for pilots (ANALYSIS_SPEC §d.3, "decide at GATE 2") | `ci` (default today), `ci+refine` or `is`. EVALUATION_PLAN SYN examples (e.g. line ~428) expect instance-sensitive precision | `ci+refine` for pilots, as ANALYSIS_SPEC suggests; report `ci` FP numbers separately |
| D-09 | ARCHITECTURE Appendix B (Kubernetes, native SAML, ECDSA P-256, ELK, release-key custody, reference hardware, support period) | As listed there | As proposed in Appendix B |
| D-10 | CLAUDE.md repo map plans `corpus/` in this repository; ARCHITECTURE and ADR-0013 use a separate repository | Update CLAUDE.md (founder or next session; this review was told not to edit it) | Update CLAUDE.md and move `corpus/` content to `logicproof-corpus` in Phase 3 |
| D-11 | VEX timing | v1.x (ARCHITECTURE §20.1) or every bundle from M8 (security documents) | From M8; the cost is low and it supports CRA Art. 14(8) user information |
| D-12 | Default four-eyes policy: also require author ≠ reviewer? | Add it to ADR-0011 and FR-053, or leave it to configuration | Add it to the default policy (configurable), matching SR-044 |

## 3. Limits of this review
- IR_SPEC §5–§7 and §13, INSTRUCTION_SEMANTICS and VULNERABILITY_HANDLING were scanned and grep-checked, not read line by line.
- Licence facts were taken from the ADRs and DESIGN_SYSTEM, which state their own access dates. They were not re-checked online today. The GPL/LGPL content of container base images is `UNVERIFIED`.
- No code, build files, CI, CLAUDE.md or ARCHITECTURE §21 / ADR-0013 layout was changed.

## 4. GATE 2 readiness

**Ready for GATE 2, with conditions.** After these edits, the documents agree on:
- component boundaries;
- verdict vocabulary;
- hashing;
- audit checkpoints;
- four-eyes rules (record-hash composition);
- milestone order and determinism targets.

Before or at GATE 2, the founder should decide:
- **D-01** (separate signer), **D-11** (VEX timing) and **D-12** (author ≠ reviewer), because they change ADRs;
- whether to accept the C-15 hash-kind change (`record`, `audit.entry`), which the scaffolding agent must implement.

D-03 / L-39 does not block GATE 2, but it blocks shipping an offline bundle to a pilot. The other decisions can follow in Phase 3.
