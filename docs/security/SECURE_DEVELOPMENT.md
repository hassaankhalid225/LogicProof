# SECURE_DEVELOPMENT — LogicProof secure development lifecycle (SDL)

| | |
|---|---|
| **Status** | Draft for GATE 2. Applies from Phase 3 (repository foundation) |
| **Date** | 2026-12-15 |
| **Owner** | Product-security engineer (Claude), for the founder; one named human "product security owner" must be appointed before the first pilot install |
| **Inputs** | `docs/architecture/THREAT_MODEL.md` (T-xxx, SR-xxx); `docs/product/02-PRD.md` (NFR-020–NFR-026, NFR-090, NFR-091); `docs/legal/POLICIES_DRAFT.md`; CRA (EU) 2024/2847 Annex I |
| **Related** | `VULNERABILITY_HANDLING.md`, `PRIVACY_AND_DATA_FLOW.md` |

**Conventions.** `UNVERIFIED` = not confirmed in this session. Tool facts were checked on the tools' own pages on 2026-12-15 (Sources, §20). "Must" = required before the stated milestone; "should" = target.

**Alignment claim.** This SDL is *aligned at a high level* with the eight practices of IEC 62443-4-1 and with CRA Annex I. It is **not** a claim of conformity or certification. We have not bought or read IEC 62443-4-1; practice names come from its public table of contents, and individual requirement codes (e.g. "SM-1", "DM-3") from secondary summaries, so codes are marked `UNVERIFIED`.

---

## Contents
1. Scope and principles
2. Map: IEC 62443-4-1 practices, CRA Annex I and this document
3. Practice 1 — Security management (SM)
4. Practice 2 — Specification of security requirements (SR)
5. Practice 3 — Secure by design (SD)
6. Practice 4 — Secure implementation (SI) and code review rules
7. Practice 5 — Security verification and validation testing (SVV)
8. Practice 6 — Management of security-related issues (DM)
9. Practice 7 — Security update management (SUM)
10. Dependency policy
11. SBOM per release
12. Signed releases
13. Secrets handling
14. Security testing in CI
15. Practice 8 — Security guidelines (SG) and hardening defaults
16. Release security checklist
17. AI coding assistants
18. Roles for a small team
19. Open points
20. Sources

---

## 1. Scope and principles

**Scope.** All LogicProof code and artefacts: Rust crates (analysis core, parsers, CLI, verifier, evidence service, API server if Rust), TypeScript web app, C#/.NET export agent, deployment files, installers, rule sets and the instruction catalogue, documentation shipped to customers.

**Principles.**
1. **Safety first, then security.** A false "not affected" verdict is our worst defect class. Security practices also protect analysis correctness (THREAT_MODEL §8.8).
2. **Untrusted input everywhere.** Every customer file, archive, register and agent upload is hostile until parsed safely (THREAT_MODEL TB-3).
3. **Nothing leaves the customer.** No telemetry, no call-home (CLAUDE.md ground rule 4; PRD NFR-030).
4. **Secure by default.** The product ships in its safest configuration; customers loosen it consciously (CRA Annex I Part I(2)(b)).
5. **Small, reviewable steps** (CLAUDE.md ground rule 8). Security is part of each milestone gate, not a final phase.

---

## 2. Map: IEC 62443-4-1 practices, CRA Annex I and this document

IEC 62443-4-1 groups its process requirements into eight practices: security management; specification of security requirements; secure by design; secure implementation; security verification and validation testing; management of security-related issues; security update management; security guidelines (public TOC and summaries; Sources). The common short codes SM, SR, SD, SI, SVV, DM, SUM, SG are used below.

| 62443-4-1 practice | This document | Main CRA anchor (verbatim item text: CRA OJ text, read 2026-12-15) |
|---|---|---|
| 1 SM Security management | §3, §18 | Art. 13(2)–(3): cybersecurity risk assessment, documented and updated |
| 2 SR Specification of security requirements | §4; THREAT_MODEL §9 | Art. 13(3); Annex I Part I(1) "an appropriate level of cybersecurity based on the risks" |
| 3 SD Secure by design | §5; THREAT_MODEL | Annex I Part I(2)(b) "secure by default configuration"; (j) "limit attack surfaces"; (k) "exploitation mitigation mechanisms" |
| 4 SI Secure implementation | §6, §10, §13, §17 | Annex I Part I(2)(a) "without known exploitable vulnerabilities"; Art. 13(5) due diligence on third-party components |
| 5 SVV Verification and validation testing | §7, §14 | Annex I Part II(3) "apply effective and regular tests and reviews of the security" |
| 6 DM Management of security-related issues | §8; `VULNERABILITY_HANDLING.md` | Annex I Part II(1), (2), (4)–(6); Art. 14 |
| 7 SUM Security update management | §9, §12 | Annex I Part II(2) security updates, "provided separately from functionality updates" where feasible; (7) "securely distribute updates"; (8) free of charge, with advisories; Art. 13(9) availability of updates ≥ 10 years |
| 8 SG Security guidelines | §15 | Annex I Part I(2)(b), (m); Annex II (information and instructions to the user) |
| — | §11 SBOM | Annex I Part II(1) SBOM "covering at the very least the top-level dependencies"; Annex VII 2(b) (research/01 A-3) |

### 2.1 CRA Annex I Part I(2) checklist (product properties)

| Item | Short text (CRA) | How LogicProof addresses it | Where |
|---|---|---|---|
| (a) | no known exploitable vulnerabilities | Dependency and advisory gates; pre-release scan; VEX | §10, §14 |
| (b) | secure by default configuration … possibility to reset | Hardening defaults; documented factory reset that keeps the audit log (retention rules) | §15 |
| (c) | vulnerabilities can be addressed through security updates … automatic … where applicable | Offline signed bundles; automatic installation is **not** applicable for air-gapped on-prem (justify in technical documentation, Art. 13(4)); notification via advisories | §9, §12 |
| (d) | protection from unauthorised access … authentication, identity or access management | Local accounts, OIDC, RBAC, four-eyes | THREAT_MODEL SR-010–SR-016 |
| (e) | confidentiality … encrypting relevant data at rest or in transit | TLS; encrypted keys; disk/backup encryption guidance | SR-018, SR-060, SR-064, SR-071 |
| (f) | integrity … report on corruptions | Content addressing; hash chain; signed records; verification | SR-032, SR-040 |
| (g) | data minimisation | Only exports needed; no telemetry; pseudonymous log actors | `PRIVACY_AND_DATA_FLOW.md` |
| (h) | availability … resilience … denial-of-service | Job budgets; quotas; sandbox | SR-021, SR-030, SR-054 |
| (i) | minimise negative impact on other devices or networks | No outbound traffic; agent read-only | SR-080, SR-110 |
| (j) | limit attack surfaces, including external interfaces | One HTTPS port; data stores internal; no listener in agent | SR-060, SR-082 |
| (k) | exploitation mitigation mechanisms | Memory-safe languages; sandbox; compiler hardening | §6, SR-030 |
| (l) | recording and monitoring relevant internal activity … with an opt-out mechanism | Audit log (FR-065) for state changes; operational logs. **Note:** the audit log is a product purpose (MR evidence), so an opt-out for it would defeat its function; operational logging levels can be reduced. Legal view needed (VULNERABILITY_HANDLING §13, L-33) | §15 |
| (m) | securely and easily remove on a permanent basis all data and settings | Decommissioning procedure: export evidence, then secure deletion of DB, object-store, keys; documented | §15 |

---

## 3. Practice 1 — Security management (SM)

| # | Rule | Evidence |
|---|---|---|
| SM-a | A named **product security owner** (human) is appointed before the first pilot install. Until then, the founder. | `docs/STATUS.md` |
| SM-b | Security activities are part of each milestone's definition of done (table below). A milestone gate fails if its security items are open. | Gate summaries |
| SM-c | The threat model is reviewed at each GATE and when a new interface, format, component or dependency class is added. | THREAT_MODEL revision history |
| SM-d | Everyone with commit rights (incl. contractors) reads this document, THREAT_MODEL and POLICIES_DRAFT, and confirms in writing. Annual refresher. | Training log |
| SM-e | Development and CI environments are protected: MFA on the code host, branch protection on `main`, signed commits (should), least-privilege CI tokens, no customer data in CI (POLICIES_DRAFT §7.2.4). | Settings export |
| SM-f | The cybersecurity risk assessment required by CRA Art. 13(2)–(3) = THREAT_MODEL + this SDL + residual-risk acceptance at GATE 2; it is updated during the support period. | Technical documentation (Annex VII) |
| SM-g | Third-party components follow §10 (CRA Art. 13(5)). | CI logs |
| SM-h | This process is reviewed once a year and after every Art. 14 notification. | Review record |

**Security items per milestone** (master prompt §8 milestones):

| Milestone | Security items that must be done |
|---|---|
| Phase 3 foundation | CI gates of §14 (lint, deny, audit, secrets, SBOM dry run); branch protection; this SDL adopted |
| M1 ST/SCL parser | Fuzz target; depth limits; malicious-input tests for text; ≥ 30 min crash-free fuzzing (master prompt M1) |
| M2 SimaticML / SD | XML and archive hardening (SR-020–SR-026); fuzz targets per format; malicious-file suite |
| M4/M5 analysis | Budgets → "unknown"; determinism tests; mutation suite gate |
| M6 evidence | Signing, key handling, log checkpoints, verifier fuzzing, tamper tests |
| M7 web app | AuthN/AuthZ tests, CSP, CSRF, DAST baseline, accessibility of security prompts |
| M3 L5X | Same as M2 for L5X |
| M8 pilot-ready | Independent penetration test; SBOM + VEX in bundle; signed offline installer; hardening guide; vulnerability-handling process live (VULNERABILITY_HANDLING §8) |

---

## 4. Practice 2 — Specification of security requirements (SR)

- Security requirements live in THREAT_MODEL §9 (`SR-xxx`) and trace to threats and PRD IDs.
- New features need a short "security notes" section in their ADR or design note: new inputs, new outputs, new trust boundaries, new dependencies, data that may contain personal data.
- Security requirements are reviewed at every GATE with the product owner (founder).
- The product's **security context** (on-prem, office network, engineering PCs, air-gapped option) is stated in THREAT_MODEL §1.3 and in the admin guide (CRA Annex II item 4 "security environment").

---

## 5. Practice 3 — Secure by design (SD)

Design principles (checked in design review):
1. **Defence in depth** for the safety-relevant path: widening → "unknown" → vendor-compare reconciliation → human review → four-eyes → customer's own vendor acceptance.
2. **Least privilege**: separate OS users/containers for `lp-server` and `lp-analyzer` (ARCHITECTURE §4.1; the evidence-service is a module inside `lp-server` in v1; a separate signer user/process is founder decision D-01 in `docs/architecture/CONSISTENCY_REVIEW.md`); DB roles per component; INSERT-only on the audit log.
3. **Minimise attack surface**: one exposed HTTPS port; data stores on an internal network; agent with no listener.
4. **Fail safe**: on any error, results become "unknown"; never partial "not affected" (NFR-040).
5. **Separation of duties** in key handling (THREAT_MODEL §8.6).
6. **No custom crypto**: use maintained libraries; algorithms fixed in an ADR; crypto agility through key IDs and algorithm identifiers in signed envelopes.
7. **Explicit trust anchors**: verifier and installer trust only keys given explicitly or pinned at install.

A **design review** with the security checklist is required for: new parsers or formats, evidence/signing changes, auth changes, new outbound connections, agent changes.

---

## 6. Practice 4 — Secure implementation (SI) and code review rules

### 6.1 Language rules

**Rust (core, parsers, CLI, verifier, services)**
- Parser, archive and verifier crates: `#![forbid(unsafe_code)]`. Elsewhere `unsafe` needs a written justification and a second reviewer.
- No panics on input: functions that handle input return `Result`; `unwrap`/`expect` on input-derived values are rejected in review (Clippy lints such as `unwrap_used` in parser crates; exact lint set in Phase 3).
- `overflow-checks = true` in the release profile for parser and analysis crates (should; measure cost).
- No `HashMap` iteration order may reach output or hashed content (determinism; THREAT_MODEL SR-056). Use ordered maps or sort.
- No network or HTTP client crates in analysis/parser crates (`cargo-deny` bans; SR-114).
- `cargo clippy -D warnings`, `rustfmt` in CI.

**TypeScript (web app)**
- `strict` compiler settings; no `eval`, `new Function`, or raw-HTML injection APIs for input-derived data (lint rule).
- All assets bundled; no CDN; CSP-compatible (no inline scripts or styles that need `unsafe-inline`).
- CSV/XLSX exports neutralise formula prefixes (`=`, `+`, `-`, `@`) in cells from input data.

**C#/.NET (export agent)**
- Nullable reference types on; .NET analyzers at warning-as-error for security rules (exact rule set in Phase 3).
- No insecure deserialisers (e.g. `BinaryFormatter`); no dynamic code loading; no reflection over Openness beyond the allowlist.
- Openness API allowlist check in CI (THREAT_MODEL SR-080).

### 6.2 Code review rules
| Rule | Detail |
|---|---|
| CR-1 | Every change to `main` goes through a merge request with at least **one** reviewer who did not write it. AI-generated changes count as written by the person who submits them. |
| CR-2 | **Two** reviewers (one with security focus) for changes to: parsers and archive handling; analysis soundness (widening, verdict logic); evidence, signing, audit log; authN/authZ; agent; installer/updater; dependency additions or major updates in security-critical areas (XML, zip, YAML, crypto, TLS, auth, PDF rendering). |
| CR-3 | Reviewers use the checklist: input validation and limits; error → "unknown"; no secrets or customer data; no new outbound connection; authorisation checked server-side; logs redacted; determinism; tests (incl. negative and malicious cases) added. |
| CR-4 | CI must be green; required checks cannot be skipped. Exceptions only by the product security owner, written in the merge request, with a follow-up issue. |
| CR-5 | No direct pushes to `main`; no force-push to protected branches. |
| CR-6 | Commit messages follow Conventional Commits; security fixes reference the internal advisory ID, not exploit details, until the advisory is public. |
| CR-7 | Licence and provenance rules of POLICIES_DRAFT §2 (clean room) apply in review: reject code that looks copied from copyleft or vendor sources. |

---

## 7. Practice 5 — Security verification and validation testing (SVV)

### 7.1 Fuzzing requirements (every parser)
| Rule | Detail |
|---|---|
| FZ-1 | **Every parser** (SimaticML, SIMATIC SD `.s7dcl` and `.s7res`, ST/SCL, L5X, CSV/XLSX register and plan import, archive reader, evidence-pack verifier, canonical-JSON reader) has at least one fuzz target before it merges to `main`. |
| FZ-2 | Rust fuzzing uses `cargo-fuzz`, which drives libFuzzer through `libfuzzer-sys` ("not a fuzzer, but a tool to invoke a fuzzer"). Whether it needs a nightly toolchain was not confirmed on its book page (`UNVERIFIED`; widely reported to need nightly). Property tests (`proptest`) complement fuzzing. |
| FZ-3 | Seed corpora: self-authored files (tier S), permissive public samples (tier A) per POLICIES_DRAFT §3; **never** customer files (tier X). Plus the malicious-file suite. |
| FZ-4 | Structure-aware targets for XML (grammar-based mutation) should be added for SimaticML and L5X by M2/M3. |
| FZ-5 | Budgets: per merge request: short run (e.g. 2–5 min per touched parser); nightly: ≥ 30 min per parser; per release: ≥ 0.5 h crash-free per parser (PRD §10.1), growing over time. Results recorded in `docs/STATUS.md` metrics. |
| FZ-6 | Every crash, hang, out-of-memory or limit bypass becomes a regression test and a defect; security-relevant ones go through `VULNERABILITY_HANDLING.md`. |
| FZ-7 | Differential checks: our parse results vs. independent tools as **separate processes in internal CI only** (POLICIES_DRAFT §2.2; L-09), never shipped. |

### 7.2 Other verification
| Activity | When | Notes |
|---|---|---|
| Malicious-file suite (THREAT_MODEL SR-029) | Every CI run | XXE, billion laughs, quadratic blowup, huge file, deep nesting, zip bomb, zip slip, YAML alias bomb, XSS strings, formula strings |
| AuthZ matrix tests | Every CI run (from M7) | Role × endpoint × project |
| Determinism (100 runs, Linux + Windows) | Nightly; release | NFR-010, FR-042 |
| Seeded-mutation suite (recall ≥ 95 %) | Release gate | FR-035; safety-relevant |
| Egress test | Every CI run (from first service) | SR-112; `PRIVACY_AND_DATA_FLOW.md` §4.4 |
| SAST | Every CI run | Clippy + a SAST tool for TS and C# (tool choice in Phase 3; `UNVERIFIED` which) |
| DAST baseline against a running stack | Nightly from M7 | Tool choice in Phase 3 |
| Tamper tests on packs and log | Every CI run from M6 | FR-063, FR-065 |
| **Independent penetration test** | Before v1 GA (M8); then yearly and after major architecture change | Tester independent from the developers (IEC 62443-4-1 has a tester-independence requirement per secondary sources; code `UNVERIFIED`) |

---

## 8. Practice 6 — Management of security-related issues (DM)

Handled in `VULNERABILITY_HANDLING.md`: intake, triage, fix, advisory, VEX, CRA Art. 14 reporting, analysis-defect advisories. Developers' duties:
- Security bugs are filed in a **restricted** tracker area, not in public or customer-visible trackers.
- No exploit details in commit messages before disclosure (CR-6).
- Fixes include a regression test.
- Vulnerabilities found in third-party components are reported to the component's maintainer (CRA Art. 13(6)).

---

## 9. Practice 7 — Security update management (SUM)

| Rule | Detail |
|---|---|
| SU-1 | Security updates ship as **patch releases**, separate from feature releases where technically feasible (CRA Annex I Part II(2)). |
| SU-2 | Patch releases are signed offline bundles (§12), with SBOM, VEX and an advisory. |
| SU-3 | Security updates are free of charge during the support period (CRA Annex I Part II(8)). |
| SU-4 | Each security update stays available for at least 10 years after issue or the rest of the support period, whichever is longer (CRA Art. 13(9)). We keep an offline-capable archive of all released bundles and their signatures. |
| SU-5 | Updates never run automatically on air-gapped installs; the admin guide and the UI show the installed version and the date of the newest advisory the admin imported. Justification for not using automatic updates goes into the technical documentation (CRA Art. 13(4), Annex I Part I(2)(c)). |
| SU-6 | Rule-set/catalogue updates follow the same signing and anti-rollback rules (THREAT_MODEL SR-057, SR-058). |
| SU-7 | Old tool versions stay runnable offline for reproducing archived records (NFR-011). They are flagged as "unsupported – for reproduction only" when outside support (CRA Art. 13(11)). |

---

## 10. Dependency policy

### 10.1 Rules
| # | Rule |
|---|---|
| DP-1 | Licences: only the allow-list in POLICIES_DRAFT §2.1 (MIT, Apache-2.0, BSD-2/3-Clause, ISC, Zlib, MPL-2.0 unmodified, Unicode-3.0 / Unicode-DFS-2016). Anything else needs written approval (POLICIES_DRAFT §2.2). No GPL/LGPL linked into the product (NFR-091, L-08). |
| DP-2 | Sources: crates.io, the npm registry and nuget.org only. Git or path dependencies outside the monorepo need approval. |
| DP-3 | Lockfiles (`Cargo.lock`, `pnpm-lock.yaml` or `package-lock.json`, `packages.lock.json`) are committed and used in CI (`--locked`, `npm ci`/`pnpm install --frozen-lockfile`, NuGet locked mode). |
| DP-4 | New dependency = intake record (POLICIES_DRAFT §2.5): name, version, SPDX licence, why, how linked, maintenance signal (activity, maintainers), and `unsafe`/native-code use for Rust crates. |
| DP-5 | Prefer fewer, well-maintained dependencies; avoid dependencies for trivial code. |
| DP-6 | Updates: routine updates in batches; a **cool-down** of a few days before adopting a new version of a non-security update (reduces exposure to freshly compromised releases); security updates applied fast after review. |
| DP-7 | Install scripts: run JavaScript installs with lifecycle scripts disabled where the toolchain allows; Rust `build.rs` in new dependencies is reviewed. |
| DP-8 | Release builds use vendored sources (`cargo vendor` or equivalent) whose hashes match the lockfile. |
| DP-9 | Vendor binaries and XSDs are never dependencies (POLICIES_DRAFT §5.1). |

### 10.2 Tools (verified 2026-12-15)
| Ecosystem | Tool | Verified facts | Use |
|---|---|---|---|
| Rust | **cargo-deny** | Checks: `advisories`, `bans`, `licenses`, `sources`. Advisories default to the RustSec advisory database (https://github.com/RustSec/advisory-db); unmaintained crates error by default | CI gate on every merge request; config `deny.toml` mirrors DP-1/DP-2; bans HTTP clients in analysis crates (SR-114) |
| Rust | **cargo-auditable** | Embeds the dependency list in compiled binaries (Zlib-compressed JSON in a `.dep-v0` linker section, < 4 kB); read by `cargo audit bin`, trivy, osv-scanner, syft (≥ 1.15.0) | Release builds; lets customers scan installed binaries offline |
| Rust | cargo-audit | `cargo audit bin <binary>` scans auditable binaries | Release check |
| JavaScript | **npm audit** | Sends a description of the dependency tree (names, versions; fallback also npm/node version, platform) to the registry's advisory endpoint; `--audit-level` sets the failure threshold; `npm audit signatures` verifies registry signatures and provenance attestations | CI gate (vendor CI only; never on customer sites). If pnpm is chosen, use its audit equivalent (`UNVERIFIED` exact command) |
| .NET | **dotnet package list --vulnerable** (`dotnet list package --vulnerable` before .NET 10) | Lists packages with known vulnerabilities; `--include-transitive`; `--format json` | CI gate for the agent |
| All | Licence check | cargo-deny `licenses`; JS and NuGet licence checkers (tool choice in Phase 3, `UNVERIFIED`) | CI gate, fail on anything outside DP-1 |

**Air-gapped development.** Not needed; our own development has internet. Advisory databases are fetched in vendor CI only.

---

## 11. SBOM per release

| Rule | Detail |
|---|---|
| SB-1 | Every release and patch release ships a **CycloneDX** SBOM for each deliverable (server images, CLI binaries, verifier, agent, web assets) plus one merged SBOM for the bundle. CRA minimum is "at the very least the top-level dependencies" (Annex I Part II(1)); we include **all transitive** dependencies. |
| SB-2 | SBOMs are signed with the release key and included in the bundle and in the technical documentation (CRA Annex VII 2(b)). |
| SB-3 | The format may be fixed later by a Commission implementing act (CRA Art. 13(24)); re-check before each major release. |
| SB-4 | SBOMs are produced from lockfiles **and** checked against the built artefacts (binary scan) to catch drift. |
| SB-5 | Our product SBOM is separate from the customer-facing "SBOM-style list of safety-relevant software" (PRD FR-068), which describes the customer's PLC software, not LogicProof. |

**Tools (verified 2026-12-15):**
| Deliverable | Tool | Verified facts |
|---|---|---|
| Rust crates/binaries | **cargo-cyclonedx** (`cargo install cargo-cyclonedx`, run as `cargo cyclonedx`) | CycloneDX project, Apache-2.0. Output format options not shown on the README page we read (`UNVERIFIED`; expected JSON/XML) |
| Web app (npm) | **@cyclonedx/cyclonedx-npm** (`cyclonedx-npm`, also via `npx`) | Output JSON (default) or XML (`--of`) |
| Export agent (.NET) | **CycloneDX .NET tool** (`dotnet tool install --global CycloneDX`, command `dotnet-CycloneDX`) | `-F/--output-format`: Auto, Json, UnsafeJson, Xml |
| Container images, installer bundle, binary cross-check | **syft** (Anchore, Apache-2.0) | Scans container images, filesystems and archives; outputs CycloneDX (e.g. `-o cyclonedx-json`), SPDX and Syft JSON; lists Rust, JavaScript and .NET ecosystems; reads cargo-auditable data from v1.15.0 |
| Merge | Merge per-deliverable SBOMs into one bundle SBOM | Tool choice in Phase 3 (`UNVERIFIED`, candidate: CycloneDX CLI) |

**VEX.** (Timing differs from ARCHITECTURE §20.1, which says v1.x; founder decision D-11 in `docs/architecture/CONSISTENCY_REVIEW.md`.) Each release ships a VEX document stating, for known vulnerabilities in our components, whether LogicProof is affected (`VULNERABILITY_HANDLING.md` §7).

---

## 12. Signed releases

### 12.1 What is signed
| Artefact | Signature type |
|---|---|
| Offline bundle manifest (hashes of all files) | DSSE signature, Ed25519 release key (ADR-0012) |
| SBOM, VEX, advisories (CSAF) | DSSE signature, release key (ADR-0012) |
| Rule sets and instruction catalogue | DSSE signature, release key (THREAT_MODEL SR-057; ADR-0012) |
| Container images (if delivered as images) | Signature over image digest (cosign-style) or covered by the signed bundle manifest |
| Windows export agent (`.exe`, `.dll`, installer `.msi`) | **Authenticode** + detached release-key signature |
| `logicproof verify` binaries | Release-key signature (+ Authenticode on Windows) |

### 12.2 Options for the release key (verified 2026-12-15)
| Option | Verified facts | Fit for air-gapped customers | Notes |
|---|---|---|---|
| **minisign** | Commands `minisign -G` (generate), `-S` (sign), `-V` (verify); trusted comments covered by the signature (`-t`); files pre-hashed by default. Current docs state minisign uses **SLH-DSA** signatures (post-quantum; files `.minisig2`) and still supports **Ed25519** keys with `-E` (`.minisig`) | Very good: single small binary; verification fully offline with a public key | SLH-DSA support in Rust verification libraries `UNVERIFIED`; if `logicproof verify`/installer must verify natively, Ed25519 mode may be simpler. Decide in ADR |
| **cosign with a self-managed key** | `cosign generate-key-pair` writes `cosign.key`/`cosign.pub` (password-protected); KMS-backed keys possible; `cosign sign-blob --key cosign.key --bundle …` signs files. `--tlog-upload` defaults to true; `--tlog-upload=false` skips the Rekor transparency log; verification of such signatures then needs `--insecure-ignore-tlog` (documented as insecure because it skips transparency checks) | Good if signatures are made without the public log, or if a bundle with the log proof is shipped and verified offline (offline bundle verification details `UNVERIFIED` for blobs) | Public transparency log adds detection of key misuse; but customers cannot query it offline. A hybrid (sign with tlog, ship bundle) needs an ADR |
| OpenPGP (e.g. GnuPG) | Not researched this session (`UNVERIFIED`) | Good, widely known by IT | Larger tool surface |
| **Authenticode** (Windows agent) | `signtool sign /fd SHA256 /tr <RFC 3161 URL> /td SHA256 <file>`; `/fd` is required; verify with `signtool verify /pa`. Publicly trusted code-signing certificates require the private key in a hardware crypto module since 1 June 2023 (CA/Browser Forum) | Windows verifies offline (timestamp keeps validity after certificate expiry) | Requires buying an OV/EV code-signing certificate; signing machine needs access to the timestamp server |

**Recommendation (for ADR at GATE 2):** *Decided in ADR-0012: the release key signs in our own DSSE format (Ed25519), verified natively by `logicproof bundle verify` and the installer; no minisign in v1; cosign in key mode only for registry images (Helm). Item 1 below is kept for the record.*
1. ~~**minisign** (or cosign in key mode without transparency log)~~ superseded by ADR-0012 (DSSE) for bundle manifests, SBOM, VEX, rule sets and verifier binaries. Keys generated and kept **offline** on a dedicated machine or hardware token, used by two people.
2. **Authenticode** with a hardware-backed certificate for all Windows executables.
3. Publish public-key fingerprints on our website (HTTPS), in contracts and delivery notes, and in the admin guide.
4. Pre-announce a successor key in each signed bundle (THREAT_MODEL SR-106).

### 12.3 Release key ceremony (summary)
- Keys generated on an offline machine; backup copies encrypted and split between two custodians; ceremony documented (date, people, fingerprints).
- Signing happens on the offline machine; the manifest is carried in and the signature out on dedicated media.
- Key compromise: revoke via signed notice with the successor key; advisory; customers re-pin.

### 12.4 Reproducible builds (should)
Rust release builds with pinned toolchain, `--locked`, vendored sources and path remapping should be byte-reproducible; a second builder compares hashes. Where not achieved, document why (master prompt §7 "Reproducible builds where practical").

---

## 13. Secrets handling

### 13.1 In development and CI
| Rule | Detail |
|---|---|
| SH-1 | No secrets in repositories, issues, chat or AI prompts. `.env` and key files are git-ignored. |
| SH-2 | **gitleaks** (MIT) runs as a pre-commit hook and in CI (`gitleaks git` for history, `gitleaks dir` for files). Note: the project page says gitleaks is "feature complete" and receives security patches only; re-evaluate the tool yearly. |
| SH-3 | CI secrets are scoped to the jobs that need them; release-signing keys are **never** in CI. |
| SH-4 | Leaked secret → rotate first, then clean history; log the incident. |
| SH-5 | Test fixtures use obviously fake credentials. |

### 13.2 In the product
| Rule | Detail |
|---|---|
| SH-10 | No default credentials. First run generates DB, object-store and internal service secrets and asks for the first admin. |
| SH-11 | Secrets are read from files with restrictive permissions (or container secrets), not from command lines; environment variables only when the platform offers nothing else. |
| SH-12 | Secrets and tokens are never logged; redaction tests (THREAT_MODEL SR-063). |
| SH-13 | Signing keys are encrypted at rest; passphrase or token PIN required to unlock (SR-071). |
| SH-14 | Agent tokens stored with Windows DPAPI (SR-085), only if a direct-upload mode is added; the v1 agent has no network and no token (ADR-0016). |
| SH-15 | Rotation procedures for every secret are in the admin guide. |
| SH-16 | Passwords stored with an adaptive hash (NFR-024); OIDC client secret stored encrypted. |

---

## 14. Security testing in CI

| Job | Tool / method | Trigger | Gate |
|---|---|---|---|
| Format and lint | rustfmt, Clippy (`-D warnings`), TS linter, .NET analyzers | Every merge request (MR) | Fail |
| Unsafe check | `forbid(unsafe_code)` in parser crates; report of `unsafe` elsewhere | Every MR | Fail |
| Dependency advisories, bans, licences, sources | `cargo deny check`; npm audit (`--audit-level` high); `dotnet package list --vulnerable --include-transitive` | Every MR + nightly | Fail on high/critical or licence violation; exceptions with expiry date |
| Registry signatures | `npm audit signatures` | Nightly | Warn → fail after Phase 3 stabilises |
| Secret scan | gitleaks | Every MR (+ pre-commit) | Fail |
| Unit, property, golden tests | cargo test, proptest | Every MR | Fail |
| Malicious-file suite | Own suite (SR-029) | Every MR | Fail |
| Fuzz (short) | cargo-fuzz per touched parser | Every MR | Fail on crash |
| Fuzz (long) | cargo-fuzz all targets | Nightly | Issue + block release |
| Determinism | 100 runs; Linux + Windows | Nightly + release | Fail |
| Egress test | Full journey in a no-egress network; capture connection and DNS attempts | Every MR touching services; nightly | Fail on any attempt |
| AuthZ matrix | API tests per role | Every MR (from M7) | Fail |
| DAST baseline | Tool TBD | Nightly (from M7) | Triage |
| Openness allowlist | Static check of referenced APIs | Every MR (agent) | Fail |
| SBOM generation | cargo-cyclonedx, cyclonedx-npm, CycloneDX .NET tool, syft | Every MR (dry run); release | Fail if generation fails |
| Wording lint | FR-070 | Every MR | Fail |
| Release-only | Signature creation (offline), bundle verification test, anti-rollback test, `cargo audit bin` on release binaries, mutation suite | Release | Fail |

Exceptions: a time-limited waiver file (component, advisory ID, reason, expiry, approver) reviewed weekly.

---

## 15. Practice 8 — Security guidelines (SG) and hardening defaults

### 15.1 Hardening defaults (shipped configuration)
| Area | Default |
|---|---|
| Network | One HTTPS port exposed; DB, object-store and `lp-analyzer` on internal networks only (the analyzer with no network at all); **outbound allowlist empty** |
| TLS | TLS 1.2+ (1.3 preferred); generated certificate at install with fingerprint shown, customer certificate recommended; HSTS |
| Accounts | No default accounts; first-run admin; password policy per current NIST/BSI-style guidance (choice in ADR); lockout/back-off; MFA option; MFA recommended for approvers/admins |
| Sessions | Idle 30 min, absolute 12 h; re-auth for approvals, policy and key operations, pack exports |
| Four-eyes | Strict policy on (author ≠ reviewer ≠ approver) |
| Containers | Non-root users; read-only root filesystem where possible; dropped capabilities; resource limits; worker without network |
| Logging | Audit log always on (product purpose); operational logs at "info" without content; no remote log shipping unless the customer configures it |
| Updates | No automatic checks; installer verifies signatures; anti-rollback on |
| Integrations | OIDC, Git, SMTP, S3 off until configured by an Admin to named hosts |
| Agent | No network code, no server URL, no token in v1 (ADR-0016); no autostart |
| UI | Strict CSP; no external resources |
| Data | Retention minimum 5 years, default 10 years for evidence (FR-066); uploads not referenced by any record can be deleted |

### 15.2 Guidelines shipped to customers (CRA Annex II)
- **Admin and hardening guide**: host requirements, network placement (office/engineering network, not OT cell), firewall egress deny, disk and backup encryption, key custody and separation of duties, time source, backup/restore drill, monitoring hooks.
- **Secure operation**: account management, roles, four-eyes policy, MFA, agent installation and token handling.
- **Update guide**: how to verify a bundle (fingerprint, command), how to install, rollback rules.
- **Decommissioning guide**: export evidence packs and audit log for retention, then permanent removal of DB, object-store, keys and backups (CRA Annex I Part I(2)(m); Annex II 8(d)).
- **Support period** end date and contact for vulnerabilities (CRA Annex II items 2 and 7).
- **Known limitations** (PRD §9.2) and tool safety manual (NFR-080).

---

## 16. Release security checklist

1. All CI gates green; waivers reviewed and not expired.
2. Long fuzzing ≥ 0.5 h crash-free per parser recorded.
3. Mutation-suite recall ≥ 95 %; determinism passed on both OSs.
4. SBOMs generated, merged, checked against binaries, signed.
5. VEX updated for all open advisories in dependencies.
6. Advisory drafted for security fixes (CSAF).
7. Bundle built on clean builder from vendored sources; provenance record written.
8. Offline signing done by two people; signatures verified on a third machine.
9. Authenticode signatures verified (`signtool verify /pa`).
10. Release notes state support-period end date and security-relevant changes.
11. Bundle, signatures and advisories archived for ≥ 10 years (CRA Art. 13(9)).

---

## 17. AI coding assistants

- Assistants may be used (they wrote much of this repository). Rules: POLICIES_DRAFT §2.4.5 and §7.2.3 apply. No customer data, secrets or copyleft/vendor source in prompts.
- AI-generated code gets the same review as human code (CR-1, CR-2). Reviewers check for copied-looking blocks.
- Assistants run with least privilege in CI; they do not hold release keys.

---

## 18. Roles for a small team

| Role | Who (now) | Duties |
|---|---|---|
| Product security owner | Founder until appointed | Owns this SDL, waivers, Art. 14 decisions, key custody (one of two) |
| Second key custodian | A second trusted person (to be named) | Two-person signing; Art. 14 back-up |
| Developers (humans and AI agents) | Team | Follow §6, §10, §13, §17 |
| External penetration tester | Contractor | §7.2 |
| Counsel | External | Legal questions in `docs/legal/OPEN_QUESTIONS.md` |

A one-person company cannot achieve true separation of duties. Until a second person exists, document the gap as a residual risk (THREAT_MODEL RR-7) and compensate with offline signing and the external pen test.

---

## 19. Open points
| # | Point | Owner |
|---|---|---|
| SD-Q1 | Buy IEC 62443-4-1 and verify practice requirement codes and content | Founder |
| SD-Q2 | Choose release-signing tool (minisign Ed25519 vs SLH-DSA vs cosign key mode) and verification library for the installer | **Answered by ADR-0012** (own DSSE format, Ed25519; cosign key mode for registry images) |
| SD-Q3 | SAST/DAST tool choice; JS/NuGet licence checker | Phase 3 |
| SD-Q4 | Is `cargo-fuzz` nightly-only today? Pin a nightly for fuzz jobs if so | Phase 3 |
| SD-Q5 | Status of EN/IEC 62443-4-1 amendments or CRA harmonised standards (a secondary source mentions a 2026 European amendment; not confirmed, `UNVERIFIED`) | Research follow-up |

---

## 20. Sources (all accessed 2026-12-15)

- CRA (EU) 2024/2847, OJ text (Art. 13, Annex I, Annex II read this session): http://publications.europa.eu/resource/celex/32024R2847
- IEC 62443-4-1 practice structure: IEC webstore https://webstore.iec.ch/en/publication/33615 ; EN IEC 62443-4-1:2018 shop TOC https://shop.standards.ie/en-ie/standards/en-iec-62443-4-1-2018-353424_saig_cenelec_cenelec_806161 ; secondary summaries (requirement codes): https://www.jtsec.es/es/files/IEC%2062443-4-1%20Practices%20&%20Requirementes.pdf (403 when fetched; search snippet only), https://onekey.com/whitepaper-iec-62443/ , https://safeguard.sh/resources/blog/iec-62443-4-1-explained-secure-product-development-lifecycle-requirements-for-industrial-suppliers
- cargo-deny: https://embarkstudios.github.io/cargo-deny/ ; advisories check: https://embarkstudios.github.io/cargo-deny/checks/advisories/index.html
- cargo-auditable: https://github.com/rust-secure-code/cargo-auditable
- npm audit: https://docs.npmjs.com/cli/v11/commands/npm-audit
- dotnet package list: https://learn.microsoft.com/en-us/dotnet/core/tools/dotnet-package-list
- cargo-cyclonedx: https://github.com/CycloneDX/cyclonedx-rust-cargo
- cyclonedx-npm: https://github.com/CycloneDX/cyclonedx-node-npm
- CycloneDX .NET: https://github.com/CycloneDX/cyclonedx-dotnet
- syft: https://github.com/anchore/syft
- cargo-fuzz (Rust Fuzz Book): https://rust-fuzz.github.io/book/cargo-fuzz.html
- minisign: https://jedisct1.github.io/minisign/ ; https://github.com/jedisct1/minisign
- cosign: https://docs.sigstore.dev/cosign/signing/signing_with_blobs/ ; https://docs.sigstore.dev/cosign/key_management/signing_with_self-managed_keys/ ; flag behaviour (`--tlog-upload`, `--insecure-ignore-tlog`): https://www.github.com/sigstore/cosign/blob/2acc28b29616f229a6ad13fc0ff150225a3215a0/doc/cosign_sign-blob.md , https://sources.debian.org/src/cosign/2.6.2-1/doc/cosign_verify.md , https://yandex.cloud/en/docs/kms/operations/signature-verification-cosign , https://www.chainguard.dev/docs/open-source/sigstore/cosign/verifying-in-air-gapped-environments
- SignTool: https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool
- CA/Browser Forum code-signing requirements: https://cabforum.org/working-groups/code-signing/requirements/
- gitleaks: https://github.com/gitleaks/gitleaks
- Internal: THREAT_MODEL, PRD, POLICIES_DRAFT, research/01 (A-3).
