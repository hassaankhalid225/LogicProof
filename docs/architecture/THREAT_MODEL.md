# THREAT_MODEL — LogicProof (STRIDE)

| | |
|---|---|
| **Status** | Draft for GATE 2 (PRD NFR-021) |
| **Date** | 2026-12-15 |
| **Owner** | Product-security engineer (Claude), for the founder |
| **Inputs** | `LOGICPROOF_MASTER_PROMPT.md` §6.1, §9; `docs/product/02-PRD.md` (FR/NFR IDs); `docs/research/01-regulation.md`; `docs/legal/LICENSE_REVIEW_BRIEF.md`; `docs/legal/POLICIES_DRAFT.md` |
| **Related** | `docs/security/SECURE_DEVELOPMENT.md`, `docs/security/VULNERABILITY_HANDLING.md`, `docs/security/PRIVACY_AND_DATA_FLOW.md`; `docs/architecture/ARCHITECTURE.md` (written in parallel) |

**Conventions.**
- IDs are stable and never re-used. Threats: `T-xxx`. Data flows: `DF-xx`. Elements: `E-xx`. Attacker profiles: `A-x`. Security requirements: `SR-xxx` (three digits, so they do not clash with the IEC 62443-4-1 requirement codes "SR-1" to "SR-5").
- `UNVERIFIED` = not confirmed from a source in this session. Sources are listed at the end (all accessed 2026-12-15).
- Component names are **generic** on purpose (e.g. "api-server", "analysis-worker"). The table in §2.2 lists them so that this document can be reconciled with `ARCHITECTURE.md`. If the architecture uses other names, rename here; do not re-number.
- Wording rule: LogicProof *flags*, *suggests* and *produces evidence*. Security controls *reduce* risk; nothing here *guarantees* security.

---

## Contents
1. Scope, assumptions and method
2. System description
3. Trust boundaries and data-flow diagram
4. Assets
5. Attacker profiles
6. STRIDE per element
7. STRIDE per data flow
8. Deep dives on specific threats
9. Security requirements (SR-xxx)
10. Mapping to IEC 62443-4-2 foundational requirements
11. Residual risks for the founder to accept
12. Open questions
13. Sources

---

## 1. Scope, assumptions and method

### 1.1 In scope
- The LogicProof product as described in master prompt §6.1 and the PRD: Rust analysis core and CLI, API server, web app, PostgreSQL, object store (filesystem or S3-compatible), evidence service (signing, hash-chained audit log, evidence packs), offline verifier, Windows export agent (TIA Openness), and the release / offline-update channel.
- Analysis correctness as a security property. A false "not affected" verdict is the most dangerous failure mode of the product, whether caused by an attacker or by a defect.

### 1.2 Out of scope (owned by the customer or by others)
- Security of the customer's host OS, hypervisor, container runtime, network, physical site, backups media and identity provider. We state assumptions (§1.3) and give hardening guidance (`SECURE_DEVELOPMENT.md` §15).
- Security of TIA Portal, Studio 5000, PLCs and the machine itself. The MR duties in Annex III 1.1.9 / 1.2.1 sit on the machine, not on LogicProof (research/01 "Implications" 1).
- The customer's own processes for acceptance (vendor compare, safety printout, function tests). LogicProof supports, never replaces, them (PRD NG-1, NG-2).

### 1.3 Assumptions (to check with pilots)
| # | Assumption | If wrong |
|---|---|---|
| AS-1 | The server runs on a single customer-managed Linux host with a container runtime (NFR-100), inside the customer's office/engineering network, not in the OT cell network | Re-assess network threats; stronger segmentation guidance |
| AS-2 | The customer patches the host OS and controls admin access to it | Host compromise defeats most in-product controls (see T-071) |
| AS-3 | Users have named accounts (no shared logins) | Four-eyes and attribution are weakened (T-120) |
| AS-4 | The engineering PC that runs the export agent is managed by the customer and may also run TIA Portal with online access to PLCs | A compromised agent has safety impact (T-080) |
| AS-5 | Air-gapped installs receive updates only via removable media or an internal file share | Update channel threats as in §8.10 |
| AS-6 | Evidence packs are shared with external parties (assessors, notified bodies, authorities) by the customer, using the customer's channels | Pack confidentiality depends on those channels (T-056) |

### 1.4 Method
- STRIDE (Spoofing, Tampering, Repudiation, Information disclosure, Denial of service, Elevation of privilege) **per element** (§6) and **per data flow** (§7).
- Ratings use three levels. They are a planning tool, not a measured risk.

| Level | Impact | Likelihood |
|---|---|---|
| **H** | Safety-relevant wrong result, loss of customer source code, forged evidence, or code execution | Expected without the control; known attack technique; low skill |
| **M** | Partial disclosure, service outage, evidence that needs manual repair | Needs insider access, or moderate skill |
| **L** | Nuisance, quickly detected and repaired | Needs high skill plus rare preconditions |

"Residual" is the rating **after** the listed mitigations, assuming the SRs in §9 are implemented and tested.

---

## 2. System description

### 2.1 What the system does
LogicProof ingests exports of PLC projects (SimaticML XML, SIMATIC SD text files `.s7dcl` / `.s7res`, later Rockwell L5X XML), builds an intermediate representation (IR), computes which safety functions a change may affect, and produces a change impact record and a release evidence pack. People review and approve the impact analysis under four-eyes rules. Every state change goes into an append-only, hash-chained audit log kept ≥ 5 years (default 10; PRD NFR-050). Evidence packs are signed and can be verified offline (`logicproof verify`, PRD FR-063).

### 2.2 Elements (generic names)
Name mapping to `ARCHITECTURE.md` §4.1 (authoritative for component boundaries): E-01 web-ui = `apps/web` served by `lp-server`; E-02 api-server = `lp-server`; E-03 analysis-worker = `lp-analyzer`; E-04 evidence-service = a module inside `lp-server` (statement building, signing, audit appends), while HTML/PDF rendering runs in `lp-analyzer`; E-05 = PostgreSQL; E-06 = CAS (filesystem or customer S3 via `object_store`); E-09/E-10 = `logicproof` CLI (`lp-cli`). Where this document asks for a separate signer process (SR-071, T-060), that is an open founder decision (`CONSISTENCY_REVIEW.md` D-01), not the v1 baseline.

| ID | Element | Runs where | Notes |
|---|---|---|---|
| E-01 | **web-ui** | User's browser | TypeScript single-page app served by the api-server |
| E-02 | **api-server** | Server host (container) | Versioned API (OpenAPI); authentication, authorisation, workflow state machine |
| E-03 | **analysis-worker** | Server host (separate process/container) | Rust core: archive handling, parsers, IR, slicing, diff, impact, rule checks, HTML/PDF/SVG rendering. No network; read-only input (PRD NFR-022); exchanges files with E-02 only through the job spool (ARCHITECTURE §4.1); no direct object-store or database access |
| E-04 | **evidence-service** | Server host; in v1 a module inside the api-server process (ARCHITECTURE §4.1) | Builds and signs statements (DSSE/in-toto layout, PRD §8.1), appends to the audit log, assembles packs. HTML/PDF reports are rendered by E-03 and only hashed and signed here |
| E-05 | **database** | Server host | PostgreSQL: users, roles, projects, records, dispositions, approvals, audit log table |
| E-06 | **object-store** | Server host or customer S3-compatible store | Content-addressed artefacts (SHA-256): uploads, IR, results, reports, packs, log checkpoints |
| E-07 | **key-store** | Server host, or customer PKI / hardware token | Evidence-signing private keys and trusted public keys |
| E-08 | **export-agent** | Customer Windows engineering PC | C#/.NET; calls TIA Openness read/export APIs only (PRD FR-004, NFR-023). In v1: no network, no token; the user uploads its output via DF-02 (ADR-0016) |
| E-09 | **cli** | Engineer laptop, CI runner, or server | Same Rust core as E-03: analyse, diff, report, verify (PRD F-072) |
| E-10 | **offline-verifier** | Any computer (assessor, auditor) | `logicproof verify <pack>`; no network (PRD FR-063) |
| E-11 | **release-and-update channel** | LogicProof build environment → removable media → customer installer | Signed offline bundle (PRD NFR-026, FR-083) |
| E-12 | **rule sets and instruction catalogue** | Shipped data, loaded by E-03 | Versioned; changes create a new rule-set version (PRD FR-015) |
| E-13 | **identity** | api-server local accounts and/or customer OIDC provider | Roles per PRD FR-081 |
| E-14 | **host platform** | Customer | OS, container runtime, disk, backup, time source (assumption AS-2) |

External entities: users in roles Viewer, Author, Safety reviewer, Safety approver, Release manager, Auditor, Admin (PRD FR-081); external assessor; customer IdP; customer Git server; LogicProof (vendor) support staff.

### 2.3 Data flows
| ID | From → To | Content | Protocol / medium | Default |
|---|---|---|---|---|
| DF-01 | web-ui ↔ api-server | Login, review, dispositions, approvals, downloads | HTTPS (TLS) | On |
| DF-02 | User → api-server → object-store | Uploads: zip archives, SimaticML/L5X XML, SD folders, CSV/XLSX registers and plans, printout PDF | HTTPS multipart | On |
| DF-03 | api-server → analysis-worker | Job spec (`job.json`) + copies of the input objects | File spool on a shared volume, atomic renames (ARCHITECTURE §4.1) | On |
| DF-04 | analysis-worker → api-server (→ object-store) | IR, results, coverage, hashes, renderings | File spool; the api-server validates and stores them in the object-store | On |
| DF-05 | export-agent → user → api-server | Snapshot + agent manifest | Files the user uploads via DF-02 (v1; ADR-0016). A direct HTTPS upload with agent token is not in v1 | Optional |
| DF-06 | api-server → evidence-service | Sign requests (approval, record, release), log appends | In-process call (same process in v1) | On |
| DF-07 | evidence-service ↔ key-store | Signing operations | Local file / PKCS#11 / customer PKI | On |
| DF-08 | evidence-service → database / object-store | Audit-log entries, signed checkpoints | Local | On |
| DF-09 | api-server → customer IdP | OIDC discovery, token exchange | HTTPS | **Off** (customer enables) |
| DF-10 | api-server → customer Git server | Clone/fetch of two refs (PRD FR-007); the analysis-worker never fetches (ARCHITECTURE §4.1) | HTTPS/SSH | **Off** (customer enables) |
| DF-11 | Customer → external assessor → offline-verifier | Evidence pack (JSON, HTML, PDF, signatures) | Customer's channel | Manual |
| DF-12 | LogicProof release pipeline → media → customer installer | Offline update bundle, SBOM, VEX, signatures | Download + removable media | Manual |
| DF-13 | Local files → cli → CI system | JSON / SARIF reports, exit code | Local / CI | Optional |
| DF-14 | database + object-store ↔ backup medium | Backup and restore (PRD FR-084) | Customer backup tooling | Customer |
| DF-15 | Customer ↔ LogicProof support | Support bundle; remote session | Customer-controlled channel | **Off** |
| DF-16 | Release bundle → analysis-worker | Rule sets and instruction catalogue | Part of DF-12 | Manual |

---

## 3. Trust boundaries and data-flow diagram

### 3.1 Trust boundaries
| ID | Boundary | Why it matters |
|---|---|---|
| TB-1 | Browser ↔ server host | Users and their browsers are less trusted than the server; plant office networks are shared |
| TB-2 | Engineering PC (export-agent) ↔ server host | Engineering PCs are exposed (USB, e-mail, vendor tools) and may have online PLC access |
| TB-3 | Untrusted input files ↔ analysis-worker sandbox | **Every uploaded file is attacker-controlled until proven otherwise** |
| TB-4 | Application processes ↔ data stores | Database or storage admins are not the same people as safety approvers |
| TB-5 | evidence-service ↔ key-store | Signing keys are the root of evidence integrity |
| TB-6 | Customer site ↔ optional external services (IdP, Git, SMTP) | Only hosts the customer names; off by default (PRD NFR-030) |
| TB-7 | LogicProof vendor (build, release, support) ↔ customer site | Supply chain and update path; no phone-home |
| TB-8 | Customer ↔ external evidence consumers (assessors, authorities) | Evidence must stay verifiable without LogicProof (NFR-051) |

### 3.2 Data-flow diagram

```mermaid
flowchart LR
  subgraph VENDOR["TB-7: LogicProof vendor (outside customer site)"]
    RP["Release pipeline<br/>(build, SBOM, sign)"]
  end

  subgraph SITE["Customer site (no outbound connections by default)"]
    subgraph ENGPC["TB-2: Engineering PC (Windows)"]
      TIA["TIA Portal<br/>(customer licence)"]
      AG["E-08 export-agent<br/>(read-only Openness)"]
    end
    subgraph BROWSER["TB-1: User workstation"]
      UI["E-01 web-ui"]
      CLI["E-09 cli"]
    end
    subgraph HOST["Server host (customer-managed)"]
      API["E-02 api-server"]
      subgraph SANDBOX["TB-3: Parser sandbox<br/>(no network, read-only input)"]
        WK["E-03 analysis-worker<br/>+ E-12 rule sets"]
      end
      subgraph EVID["TB-5: Evidence boundary"]
        EV["E-04 evidence-service"]
        KS[("E-07 key-store")]
      end
      subgraph DATA["TB-4: Data stores"]
        DB[("E-05 database<br/>incl. audit log")]
        OS[("E-06 object-store<br/>content-addressed")]
      end
    end
    BK[("Backup medium")]
    IDP["Customer IdP (OIDC)"]
    GIT["Customer Git server"]
    CI["Customer CI system"]
  end

  subgraph EXT["TB-8: External evidence consumers"]
    VER["E-10 offline-verifier"]
  end

  TIA -- "Openness read/export" --> AG
  AG -. "DF-05 snapshot files (user uploads via DF-02; v1 has no agent network)" .-> UI
  UI -- "DF-01 HTTPS" --> API
  UI -- "DF-02 uploads (untrusted)" --> API
  API -- "DF-02 store raw" --> OS
  API -- "DF-03 job + inputs (file spool)" --> WK
  WK -- "DF-04 IR, results, renderings (file spool)" --> API
  API -- "DF-06 sign / log" --> EV
  EV -- "DF-07" --> KS
  EV -- "DF-08 log, checkpoints" --> DB
  EV -- "signed packs" --> OS
  API --- DB
  DB -. "DF-14 backup" .-> BK
  OS -. "DF-14 backup" .-> BK
  API -. "DF-09 optional, customer-enabled" .-> IDP
  API -. "DF-10 optional, customer-enabled" .-> GIT
  RP -. "DF-12 signed offline bundle<br/>via removable media" .-> API
  EV -- "DF-11 evidence pack (customer channel)" --> VER
  CLI -- "DF-13 JSON / SARIF, exit code" --> CI
```

Dashed lines are optional or manual. There is **no** arrow from the customer site to the vendor: LogicProof has no telemetry, update check or licence call-home (PRD NFR-030; `PRIVACY_AND_DATA_FLOW.md` §4).

---

## 4. Assets

| ID | Asset | Security property | Why it matters | Where |
|---|---|---|---|---|
| AS-01 | **Customer PLC source code and exports** (crown-jewel IP) | Confidentiality, integrity | Trade secret of the machine builder; also contains safety logic; customers will not share it without strong guarantees (L-20) | object-store, IR, reports, packs, backups, support bundles |
| AS-02 | **Analysis correctness** (verdicts affected / not affected / unknown, evidence paths, coverage) | Integrity, availability of a correct "unknown" | **A false "not affected" verdict can lead an engineer to skip a needed re-test of a safety function.** This is a safety-relevant failure mode, not only a security one | analysis-worker, results, records |
| AS-03 | **Evidence integrity** (records, packs, manifests, signatures) | Integrity, authenticity, non-repudiation | Used in the customer's technical file for ≥ 10 years (MR Art. 10(3), research/01 §B1) | evidence-service, object-store, external copies |
| AS-04 | **Evidence-signing keys** | Confidentiality, integrity, availability | Whoever holds them can create convincing false evidence | key-store, backups |
| AS-05 | **Audit log** (hash-chained, ≥ 5 years, default 10) | Integrity, completeness (no truncation), availability, ordering | Shows who changed, reviewed, approved and released what (PRD FR-065, FR-066) | database, checkpoints in object-store |
| AS-06 | **Approvals and four-eyes policy** | Integrity, authenticity, freshness | An approval must bind to exactly what was reviewed (PRD FR-053, FR-054) | database, signed statements |
| AS-07 | **Credentials** (user passwords, sessions, OIDC client secret, agent tokens, DB and object-store credentials, signing-key passphrases) | Confidentiality | Allow impersonation or direct data access | database, config files, engineering PC |
| AS-08 | **Rule sets and instruction catalogue** | Integrity, version authenticity | Define what the analysis "sees"; a tampered or downgraded catalogue changes verdicts | release bundle, installation |
| AS-09 | **LogicProof release artefacts and release-signing keys** | Integrity, authenticity | Supply-chain root for every customer | vendor build environment, offline signing hardware |
| AS-10 | **Personal data of users** (names, user IDs, roles, timestamps, reasons, comments) | Confidentiality, lawful retention | Kept for up to 10 years in the audit log; GDPR applies (`PRIVACY_AND_DATA_FLOW.md` §5) | database, packs |
| AS-11 | **Engineering PC and PLC safety integrity** (indirect asset) | Integrity | The export agent runs next to TIA Portal; misuse could change a project or a PLC | engineering PC |
| AS-12 | **Service availability** | Availability | An outage delays acceptance work, but does not by itself create a safety risk | server host |

---

## 5. Attacker profiles

| ID | Profile | Goal | Capabilities and access | Typical attacks | Key controls |
|---|---|---|---|---|---|
| **A-1** | **Malicious insider who wants to hide a safety change** (an Author under schedule pressure; possibly colluding with a reviewer; or an Admin) | Get a change through review as "not affected" or with a reduced re-test scope; later deny it | Legitimate account with Author role; may edit exports before upload; knows the plant; may have Admin or DB access | Doctored export (remove a changed network), crafted code that evades slicing (§8.8), unmapping a safety output, "Not relevant" dispositions, self-approval via second account or policy change, editing the audit log, replaying an old evidence pack | Vendor-compare reconciliation (FR-040); human-entered collective signature (FR-009); unknown ≠ not affected (FR-035); four-eyes and independence (FR-053); stale-approval invalidation (FR-054); signed log checkpoints (SR-040); policy printed in records |
| **A-2** | **External attacker on the plant / office network** | Steal source code; gain a foothold; disrupt; plant false evidence | Network access to the server port; phishing of users; may have compromised another host | Credential stuffing, session theft, web vulnerabilities (XSS, CSRF, SSRF, injection), TLS interception, attacks on DB/object-store ports | TLS everywhere (NFR-024), hardened auth (SR-010–SR-016), strict CSP, deny-by-default authorisation, data stores not exposed (SR-070) |
| **A-3** | **Malicious or malformed input file** (attacker-crafted, or a broken export by accident) | Code execution in the parser, denial of service, data leakage, or a silently wrong analysis | Any file a user uploads or the agent sends; files may come from suppliers or integrators | XXE, billion laughs, quadratic blowup, huge files, deep nesting, zip bombs, path traversal, YAML alias bombs, XSS payloads in names/comments, unknown schema versions | Input hardening (SR-020–SR-029), sandbox (SR-030), fuzzing (SR-031), no-silent-skip (SR-050) |
| **A-4** | **Supply-chain attacker** | Run code in our build or in every customer install | Compromised open-source package, maintainer takeover, typosquat, CI compromise, stolen release key, tampered update media | Malicious crate/npm/NuGet version, `build.rs` or install scripts, poisoned update bundle, rollback to a vulnerable version | Dependency policy (SR-090), SBOM, pinned lockfiles, offline signing, anti-rollback (SR-100–SR-106) |
| **A-5** | **Compromised export agent or engineering PC** | Use the agent's position to modify TIA projects or PLCs; feed false exports; steal tokens | Code execution on the engineering PC (malware, malicious Openness add-in, DLL planting) | Write calls through Openness, doctored snapshots, DLL search-order hijack, token theft | Read-only API allowlist + CI check (SR-080), code signing (SR-081), assembly signature check (SR-083), reconciliation with vendor evidence (SR-051) |
| **A-6** | **Data-thief insider** (authorised user or admin who copies code) | Exfiltrate customer IP | Valid account; maybe host access | Mass download, backup copy, support bundle misuse | Least privilege, export logging, encrypted backups (SR-060–SR-064) |
| **A-7** | **The vendor itself (LogicProof staff), or anyone impersonating it** | (Trust question) Receive customer data without consent | Release pipeline; support contact | Telemetry, hidden update checks, over-broad support bundles | No outbound connections (SR-110–SR-114); support bundles exclude code by default (SR-115) |

---

## 6. STRIDE per element

Columns: **ID** · **STRIDE** · **Threat** · **Impact** · **Likelihood** · **Mitigation (SR refs)** · **Residual**.

### 6.1 E-01 web-ui
| ID | S/T/R/I/D/E | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-001 | S | Session theft (XSS, shared engineering-floor PC, cookie leakage) lets an attacker act as a reviewer or approver | H | M | HttpOnly, Secure, SameSite=Strict cookies; idle and absolute timeouts; re-authentication for approvals (SR-013, SR-014) | L |
| T-002 | T / E | **Stored XSS from customer files**: block names, tag names, comments, `.s7res` user texts or L5X descriptions contain script and are rendered in tables, LAD/FBD SVG, diff viewer or reports | H | M | Framework output encoding; no raw-HTML rendering of input; SVG built from the model with escaped text; strict CSP without inline script (SR-017); XSS payload corpus in the malicious-file suite (SR-029) | L |
| T-003 | T | CSRF on state-changing calls (disposition, approval, policy change) | H | L | SameSite cookies + anti-CSRF token; approvals need re-auth (SR-014, SR-018) | L |
| T-004 | I | UI loads remote fonts, scripts or maps; this leaks usage and creates outbound connections | M | M | All assets bundled; CSP `default-src 'self'`; egress test (SR-017, SR-112) | L |
| T-005 | E | Authorisation done only in the UI (hidden buttons) | H | M | All checks server-side; role-matrix tests (SR-015) | L |

### 6.2 E-02 api-server
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-010 | S | Password guessing / credential stuffing on local accounts | H | M | Adaptive password hash (NFR-024), rate limiting and back-off, optional MFA, MFA recommended for approvers and admins (SR-010, SR-011) | L |
| T-011 | S | OIDC flaws: wrong issuer/audience accepted, missing `state`/`nonce`/PKCE, weak algorithms | H | L | Maintained OIDC library; strict validation; config self-test (SR-012) | L |
| T-012 | E | Broken object-level authorisation (access another project's code by ID); role confusion (Author can approve) | H | M | Central deny-by-default policy; per-project membership; automated role × endpoint matrix tests (SR-015) | L |
| T-013 | E / R | **Admin weakens four-eyes policy** (e.g. allows author = approver), approves, then restores the policy | H | L | Policy change is a logged, signed event; active policy printed in every record (FR-053); a policy change invalidates pending approvals; optional "two admins" rule; audit view highlights policy changes (SR-043, SR-044) | M |
| T-014 | T | SQL injection | H | L | Parameterised queries only; lint rule (SR-019) | L |
| T-015 | I / E | **SSRF** through Git URL import (FR-007), OIDC discovery URL or S3 endpoint: server probes the plant network | H | M | Only Admin configures external hosts; exact-host allowlist; no cross-host redirects; Git fetch in network-restricted process (SR-113; in v1 the fetch runs in `lp-server`, see `CONSISTENCY_REVIEW.md` D-06) | L |
| T-016 | D | Upload floods fill disk or memory | M | M | Auth before upload; streaming; per-user and per-project quotas; size limits (SR-021) | L |
| T-017 | R | User denies having approved | M | L | Re-auth + reason + signed approval statement + log entry (SR-041) | L |
| T-018 | I | Secrets or code snippets end up in application logs or error messages | M | M | Structured logging with redaction; never log file content; generic error messages (SR-063) | L |
| T-019 | I | Authorised user mass-exports code (insider A-6) | H | M | Least-privilege roles; per-project access; every export logged (J6); optional download limits (SR-061) | M |
| T-020 | T | Workflow bypass: API call sets status `Impact approved` directly | H | L | Server-side state machine; transitions only through defined commands with preconditions (SR-042) | L |

### 6.3 E-03 analysis-worker (archives, parsers, analysis)
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-030 | I / E | **XXE**: external entity reads local files (keys, config) or makes network calls | H | M | DTDs disabled; any `<!DOCTYPE>` with `SYSTEM`/`PUBLIC` rejected; no entity resolver; worker has no network (SR-020, SR-030) | L |
| T-031 | D | **Billion laughs** (nested entity expansion) | M | M | Reject DTDs; if a format ever needs a DTD, only predefined XML entities; expansion caps (SR-020) | L |
| T-032 | D | **Quadratic blowup** (one large entity used many times; huge attribute counts; hash-collision floods) | M | M | Same as T-031; limits on attribute count, name and value length; DoS-resistant hashing in internal maps (SR-022) | L |
| T-033 | D | **Huge files** / huge text nodes / millions of elements | M | M | Per-file and per-import size limits; streaming parser; node-count limit; memory and CPU limits on the worker (SR-021, SR-030) | L |
| T-034 | D | **Deep nesting** (XML elements, ST expressions, nested FB calls) overflows the stack of recursive parsers or visitors | M | M | Depth limits; iterative algorithms or explicit stacks; deep-input fuzz seeds (SR-023, SR-031) | L |
| T-035 | D | **Zip bombs** in uploaded archives (also XLSX, which is a zip of XML): extreme ratio, nested archives, many entries, lying size headers | M | M | Count actual decompressed bytes; caps on total size, ratio, entry count; no nested-archive extraction by default (SR-024) | L |
| T-036 | T / E | **Path traversal ("zip slip")** in archives: `../`, absolute paths, drive letters, UNC paths, symlink entries, duplicate names after case folding or Unicode normalisation | H | M | Never write to the filesystem using entry names; store by content hash; validate and normalise logical paths; reject symlinks and duplicates (SR-025) | L |
| T-037 | D | **YAML alias bomb** in SIMATIC SD `.s7res` files | M | L | YAML parser with alias/anchor limits or aliases rejected; size limits (SR-026) | L |
| T-038 | E | Memory-safety bug in a parser or native dependency gives code execution | H | L | Safe Rust; `unsafe` forbidden in parser crates; no C XML libraries; fuzzing; sandbox (SR-027, SR-030, SR-031) | L |
| T-039 | T (correctness) | **Silent drop**: parser skips an unknown element, namespace version or instruction, so logic is missing from the IR → false "not affected" | **H (safety)** | M | No silent skip (FR-001, FR-002); unknown construct → coverage gap → widening → "unknown" (FR-013, FR-014, NFR-040); vendor-compare reconciliation (FR-040); golden tests (SR-050–SR-053) | M |
| T-040 | T (correctness) | **Crafted code that evades slicing** (indirect addressing, opaque blocks, overlays, absolute addresses, HMI writes, cross-task): see §8.8 | **H (safety)** | M | Widening and the conservative "unknown" verdict; coverage report; rule checks for suspicious constructs; vendor-compare reconciliation (SR-050–SR-055) | M |
| T-041 | D | Algorithmic DoS in analysis (path explosion, slow fixpoint, BDD blow-up in F-033) | M | M | Count-based budgets per job (BDD nodes, clone budget, tree size; ANALYSIS_SPEC D-03), each with a defined, reported result; sandbox time and memory limits as a last resort: a killed job gives no result at all, never a partial "not affected" (SR-054) | L |
| T-042 | T | **Non-determinism** (hash-map iteration order, thread scheduling, locale, clock) changes output hashes and undermines reproducibility evidence | M | M | Canonical ordering; no wall-clock or host data in hashed content; 100-run and cross-OS tests (NFR-010, FR-042; SR-056) | L |
| T-043 | I | Compromised dependency inside the worker tries to exfiltrate code | H | L | Worker runs with no network namespace; read-only input; no credentials (SR-030) | L |
| T-044 | T | Cached IR or results in the object-store are modified to change verdicts | H | L | Content addressing; hash verified on every read; record binds result hashes (SR-032) | L |

**v0.5 status of the worker sandbox (M8 security review, ADR-0029, ADR-0031).** The analysis worker is a child process per job that confines itself (Landlock, a seccomp **allowlist** with `EPERM` as default since the re-check, rlimits; `crates/lp-analyzer/DESIGN_NOTES.md` AZ-09, ADR-0032). The review found that confined code could still change file modes outside its folder and the server's resource limits through same-uid system calls (F-01); the re-check found further calls a denylist missed (`file_setattr`, `setsid`/`setpgid`, `fallocate`, `mkdir`; N-01 to N-03, N-07). All are now refused because only measured calls are allowed, and tested. The server counts allocated blocks against the output cap and removes job folders with a descriptor-bounded walk. The worker still runs as the server's uid (separate uid with the v1 container mode), its sandbox report is self-attested (F-17), and the server reads inputs through descriptor-relative opens so a swapped symbolic link is not followed (F-06).

### 6.4 E-04 evidence-service
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-050 | S / T | **Approval forgery**: insert an approval row in the DB; abuse an API bug; or sign a fake approval with the server key | H | L | Approvals created only by the evidence-service after it checks a fresh re-auth proof itself (no confused deputy); signed statement; log entry; signed checkpoints; DB admin ≠ key custodian (SR-041, SR-045, SR-046) | M |
| T-051 | T | **Stale approval**: approval stays valid after the input, mapping, validation plan, rule set or a disposition changed; or a change lands between "review" and "approve" (TOCTOU) | H | M | Approval statement binds the record hash, which covers all inputs; validity recomputed, never a stored flag; server rejects approval if the hash shown to the approver differs from the current hash (FR-054; SR-042) | L |
| T-052 | T | **Log tampering**: edit or delete entries, or rewrite the whole chain with DB admin rights | H | M | Hash chain (FR-065); DB role for the app has INSERT only on the log table; signed periodic checkpoints with a key the DB admin does not hold; checkpoint copies exported (packs carry the log anchor, EP-15) (SR-040) | M |
| T-053 | T / D | **Log truncation**: delete the newest entries, or restore an old DB backup to erase history | H | M | Monotonic sequence numbers; signed checkpoints contain sequence + head hash; verification compares with the latest known checkpoint; a restore writes a signed "restore event" with the gap (FR-066 analogue of GS-IFA-M25 T43/T44) (SR-040, SR-047) | M |
| T-054 | R / T | **Clock manipulation** to back-date approvals | M | L | Sequence order is authoritative; documented time source (NFR-052); clock jumps logged; optional customer RFC 3161 time-stamp authority (SR-048) | M |
| T-055 | I / E | **Report renderer injection**: HTML-to-PDF engine runs scripts or loads `file://` or network URLs from customer strings | H | M | Templates with escaped data; renderer with JavaScript off, no network, no file access, in a sandbox (SR-028) | L |
| T-056 | I | Evidence pack shared with an assessor contains more IP than intended (full source) | M | M | Pack profiles (with / without programming-logic archive, EP-17); preview before export; export logged (SR-062) | M |
| T-057 | T / S | **Replay of an old, authentic evidence pack** to suggest a machine still runs an approved version and hide later unapproved changes | H | M | Pack carries release label, serials, issue time, previous-pack hash (EP-03) and log anchor (EP-15); "superseded by" statements; serial timeline export signed at request time (J6) (SR-049) | M |
| T-058 | S | Fake pack signed with an attacker key that claims to be the manufacturer's | H | L | Verifier trusts only keys the user supplies explicitly; key fingerprint printed in the technical file; never trust a key shipped inside the pack (SR-075) | L |
| T-059 | T | Signature format confusion or downgrade (unsigned pack accepted, wrong DSSE payload type, weak algorithm) | H | L | Strict verifier: fixed algorithm list, payload type checked, every manifest element required (SR-076) | L |

### 6.5 E-05 database and E-06 object-store
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-070 | I | Theft of DB files, object-store contents or backups → all customer code | H | M | Data stores not reachable from outside the host network; unique strong credentials; TLS where not loopback; disk encryption and encrypted backups (customer, guided) (SR-060, SR-064, SR-070) | M |
| T-071 | T | DBA or host admin edits records directly (verdicts, mapping, dispositions) | H | L | Records and approvals are signed and hash-bound; integrity check on read; log anchors expose rewrites (SR-032, SR-040) | M |
| T-072 | D | Ransomware, disk corruption, failed upgrade | M | M | Backup/restore with integrity check (FR-084, NFR-042); restore drills (SR-064) | M |
| T-073 | I / T | S3-compatible store misconfigured (public bucket, shared credentials) | H | L | Private bucket required; startup check; unique credentials; hash verification on read (SR-070, SR-032) | L |

### 6.6 E-07 key-store
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-060 | I | **Key theft** (key file copied from host, backup or memory dump) → convincing false evidence for years | H | M | Key encrypted at rest; key readable only by the `lp-server` OS user, never by `lp-analyzer` (a separate signer OS user is open: `CONSISTENCY_REVIEW.md` D-01); key not in plain backups; optional PKCS#11 token / HSM / TPM; key IDs, rotation and signed revocation statements (NFR-025; SR-071–SR-074) | M |
| T-061 | D | Key loss → cannot sign new evidence | M | L | Documented key backup with split custody; old public keys archived so old signatures stay verifiable (SR-072) | L |
| T-062 | T | Public-key substitution in the trust store so that forged packs verify | H | L | Key fingerprints logged at creation, printed in packs and records; manual fingerprint check by assessors (SR-075) | L |

### 6.7 E-08 export-agent
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-080 | E / T | **Compromised agent calls Openness write APIs** (change a project, compile, download to PLC) → direct safety impact | **H (safety)** | L | Read/export allowlist enforced in code and checked in CI (FR-004); no online/download code paths; minimal dependencies; Authenticode-signed; no listener; runs only on user request; no self-update (SR-080–SR-084) | M |
| T-081 | T | Agent (or malware on the PC) produces a **doctored export** that hides a changed network | H | L | Vendor-compare reconciliation (FR-040); collective F-signature entered by a person from the safety printout (FR-009); agent signature reads labelled "first indication" (FR-005) (SR-051) | M |
| T-082 | S | Attacker impersonates the agent and uploads a fake snapshot | M | L | v1: no agent upload path (ADR-0016); agent output is an ordinary user upload, hashed and attributed to the user. If a direct-upload mode is added later: per-agent scoped token (upload only); snapshot attributed to agent + user; snapshots need human acceptance as baseline (SR-085) | L |
| T-083 | I | Agent token stolen from the engineering PC (only if a direct-upload mode is added; not in v1, ADR-0016) | M | M | Token scoped to "upload snapshot to project X"; revocable; stored with Windows DPAPI (SR-085) | L |
| T-084 | I | Agent sends data to a host other than the configured server | H | L | v1: the agent has no network code at all (ADR-0016). If a direct-upload mode is added later: single configured server URL; TLS with pinned server certificate fingerprint; no other network code (SR-084) | L |
| T-085 | E | **DLL planting / search-order hijack**: a planted `Siemens.Engineering.dll` runs in the agent | H | L | Install in an admin-only directory; resolve the assembly from the customer's TIA install path; check the vendor's Authenticode signature before loading (exact Openness loading mechanism `UNVERIFIED`) (SR-083) | L |

### 6.8 E-09 cli and E-10 offline-verifier
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-090 | E / D | CLI in CI parses untrusted exports from a merge request → parser attack on the CI runner | M | M | Same input hardening as E-03; resource limits; CLI makes no network calls (SR-020–SR-027) | L |
| T-091 | T | CLI exit code hides a parse failure → CI gate passes | H | L | Exit codes per FR-080: "unknown" or error ≠ 0 (SR-055) | L |
| T-092 | I | SARIF/JSON with code snippets uploaded by the customer's CI to a cloud code-scanning service | M | M | Default SARIF without source snippets; documented option; warning in docs (SR-116) | L |
| T-095 | T | **Verifier accepts a tampered pack** (ambiguous canonical JSON, duplicate keys, Unicode tricks, path tricks in the pack) | H | L | Strict canonical form; reject duplicate keys; fuzz the verifier; published test vectors; verification spec so third parties can check with standard tools (SR-076, SR-077) | L |
| T-096 | S | Assessor runs a **fake verifier** | H | L | Signed verifier binaries; published hashes; independent verification procedure documented (SR-077) | L |

### 6.9 E-11 release-and-update channel and E-12 rule sets
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-100 | T / E | **Dependency compromise**: malicious crate/npm/NuGet version, typosquat, maintainer takeover, build scripts | H | M | Lockfiles; `cargo-deny` (advisories, bans, licences, sources); review of new and updated dependencies; cool-down before adopting new versions; vendored sources for release builds; SBOM; `cargo-auditable` (SR-090–SR-095) | M |
| T-101 | T | Build / CI compromise produces a malicious release | H | L | Release builds on a dedicated, clean builder; signing on a separate offline machine with two people; reproducible-build comparison where practical; provenance record (SR-100, SR-101) | M |
| T-102 | T | **Unsafe update channel for air-gapped installs**: tampered bundle on USB, phishing "update", rollback to a vulnerable version | H | M | Signed bundle verified by the installer with a pinned key **before** anything is unpacked or run; anti-rollback; fingerprints published out of band; hashes in the advisory (SR-102–SR-105) | L |
| T-103 | S | Release-signing key theft → malicious "official" updates | H | L | Offline keys on hardware tokens; key ceremony; pre-announced successor key; signed key-revocation notice (SR-101, SR-106) | M |
| T-104 | I | Secrets or debug data inside release artefacts | M | L | Secret scanning of artefacts; release checklist (SR-097) | L |
| T-110 | T | **Rule-set or catalogue downgrade** (older version that lacks a fix for a known false negative), or a tampered rule set | **H (safety)** | L | Rule sets signed; minimum version pinned per install; downgrade needs Admin + reason, is logged, printed in records and invalidates approvals (FR-054); withdrawn-version list shipped with updates (SR-057, SR-058) | L |
| T-111 | T | Catalogue entry edited to model an instruction as "no data flow" | **H (safety)** | L | Catalogue is part of the signed rule set; catalogue hash in every record (FR-015); unknown or changed entries widen (SR-057) | L |

### 6.10 E-13 identity and E-14 host platform
| ID | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|
| T-120 | S / R | Shared accounts on the engineering floor make four-eyes meaningless | H | M | Named accounts required in licence terms and admin guide; product shows "last used from" and concurrent-session warnings (SR-016) | M |
| T-121 | E | Default admin password | H | L | No default credentials; first-run creates the admin with a one-time secret (SR-010) | L |
| T-122 | S | One person holds two accounts (local + SSO) to approve their own change | H | L | Person identity attribute links accounts; independence check on person, not account; admin report of multi-account persons (SR-044) | M |
| T-125 | E | Host compromise (root on the server) defeats in-product controls | H | L | Out of scope for prevention (AS-2); detection through external log anchors and signed checkpoints held outside the host (SR-040); hardening guide (SR-120) | M |

---

## 7. STRIDE per data flow

| ID | Flow | STRIDE | Threat | Imp. | Lik. | Mitigation | Res. |
|---|---|---|---|---|---|---|---|
| T-130 | DF-01 web-ui ↔ api-server | T / I | TLS interception or downgrade on the office network | H | M | TLS 1.2+ only for non-loopback (NFR-024); HSTS; customer certificate or generated certificate with fingerprint shown at setup (SR-018) | L |
| T-131 | DF-02 uploads | T | File changed in transit or in storage before parsing | M | L | Hash on receipt (before parsing, NFR-020); hash shown to the user; stored by hash (SR-032) | L |
| T-132 | DF-02 uploads | I | Upload of files that contain more than needed (full project incl. HMI, passwords in comments) | M | M | Inventory view lists what was uploaded; guide on minimal exports; delete function within retention rules (SR-062) | M |
| T-133 | DF-03 job dispatch | T / E | Job spec tampered so the worker reads outside its input set | M | L | Worker receives only content hashes; mounts a read-only view of exactly those objects (SR-030) | L |
| T-134 | DF-04 results | T | Worker (compromised by input) writes forged results | H | L | Results staged; api-server validates schema and binds results to input hashes and tool version; a crash or invalid result → "unknown" (SR-054) | L |
| T-135 | DF-05 agent upload (only if a direct-upload mode is added; not in v1, ADR-0016) | S / T / I | Fake server, man-in-the-middle, token replay | M | L | TLS with pinned server fingerprint; short-lived upload tokens; idempotent uploads keyed by content hash (SR-084, SR-085) | L |
| T-136 | DF-06 sign requests | E | **Confused deputy**: api-server asks the evidence-service to sign an approval the user never gave | H | L | Evidence-service verifies the re-auth proof itself and builds the statement from DB state; it never signs arbitrary bytes from the api-server (SR-045) | L |
| T-137 | DF-07 key access | I | Key material read by another process on the host | H | L | Separate OS user; file permissions; PKCS#11 option (SR-071) | M |
| T-138 | DF-08 log append | T | Race conditions break chain ordering or allow interleaving | M | L | Single writer; serialised appends in one transaction; chain verified after write (SR-040) | L |
| T-139 | DF-09 OIDC | S | Token from wrong issuer; IdP spoofed via DNS | H | L | Pinned issuer; TLS validation; strict claims (SR-012) | L |
| T-140 | DF-10 Git | T / E / I | Malicious repository (huge objects, submodules to other hosts, hooks, LFS); SSRF via redirects | M | M | Library-based fetch without hooks; no submodule recursion; size limits; exact-host allowlist (SR-113) | L |
| T-141 | DF-11 pack to assessor | I / T | Interception of the pack; replay; modification | H | M | Signatures (integrity); confidentiality is the customer's channel (AS-6); optional encrypted pack export (`UNVERIFIED` need; open founder decision, `CONSISTENCY_REVIEW.md` D-05, TM-Q4); replay controls (SR-049) | M |
| T-142 | DF-12 update | T / S | See §8.10 | H | M | SR-102–SR-106 | L |
| T-143 | DF-13 CLI → CI | I | Reports with code uploaded to cloud services | M | M | SR-116 | L |
| T-144 | DF-14 backup | I / T | Unencrypted backup copies; restore of a manipulated backup | H | M | Encrypted backups guidance; integrity and chain verification on restore (FR-084); restore event logged (SR-047, SR-064) | M |
| T-145 | DF-15 support | I | Support bundle contains customer code or personal data | H | M | Bundle excludes code and personal data by default; user sees the content before export; remote sessions only through customer-controlled tools (SR-115) | L |
| T-146 | DF-16 rule sets | T | Unsigned or downgraded rule set loaded | H | L | SR-057, SR-058 | L |

---

## 8. Deep dives on specific threats

### 8.1 Hostile XML: XXE, billion laughs, quadratic blowup, huge files, deep nesting (T-030–T-034)
- **Formats.** SimaticML and L5X are XML; XLSX registers are zipped XML; SIMATIC SD uses text (`.s7dcl`) and YAML (`.s7res`) (PRD FR-003).
- **Policy (SR-020–SR-023).**
  1. DTD processing is **off**. A document with `<!DOCTYPE` is rejected, unless a format is shown (with real exports) to need one; then only an internal subset without entity declarations is allowed. Whether real SimaticML or L5X exports ever contain a DOCTYPE is `UNVERIFIED`; check with the format-sample set (research/08).
  2. No external entity resolution, no XInclude, no schema fetching, no network.
  3. Limits (defaults; configurable downwards only by Admin; values are hypotheses to tune in M1/M2): file size, total import size, element depth, attributes per element, attribute value length, text node length, total node count, processing time and memory per job.
  4. Streaming (pull) parsing; no full DOM for large files unless node-count limited.
- **Library notes (as documented 2026-12-15).** `roxmltree` rejects any DTD by default (`allow_dtd = false`), offers a `nodes_limit`, and states that it "still has checks for billion laughs attack". `quick-xml` reports the DOCTYPE as an event and leaves custom entity handling to the caller (`unescape_with` with a resolver; entities "will not be resolved recursively"). With `quick-xml` we therefore must reject the DOCTYPE ourselves and must not supply a resolver. The final choice belongs to ARCHITECTURE/ADR; both need our own limits.
- **Test.** A malicious-file suite (XXE file and network variants, billion laughs, quadratic blowup, 2 GB file, depth 100,000, 1 million attributes) runs in CI (NFR-020; SR-029).

### 8.2 Archives: zip bombs and path traversal (T-035, T-036)
- Archives are opened by the worker, never by the api-server.
- Count **actual** decompressed bytes while streaming; do not trust header sizes.
- Limits: total uncompressed size, compression ratio per entry and overall, entry count, path length; nested archives are listed but not opened (SR-024).
- Entries are never written to disk under their own names. Content goes to the object-store by SHA-256; the logical path is validated: no `..` segments, no absolute or drive paths, no UNC, no NUL, no backslash confusion; the path is stored unchanged (IR_SPEC IR-07a), and two entries equal after NFC + case folding are rejected as duplicates; symlink and device entries rejected (SR-025).
- Encrypted zip entries are rejected with a clear message (we never try passwords; POLICIES_DRAFT §5.2.5 spirit).

### 8.3 Log tampering and truncation (T-052, T-053, T-054)
Design (details to reconcile with ARCHITECTURE):
1. Each entry: sequence number, timestamp, actor (pseudonymous person ID, see `PRIVACY_AND_DATA_FLOW.md` §5), action, object hash, previous-entry hash (FR-065).
2. The application DB role may only INSERT into the log table; UPDATE/DELETE are revoked and blocked by a trigger. This stops application bugs, not a DB superuser.
3. **Signed checkpoints**: every 1,000 entries, daily and at every release (ADR-0010), the evidence-service signs (sequence, head hash, time). Checkpoints go to the object-store and can be exported to write-once storage, printed, or sent to the customer's QA system.
4. Every evidence pack and change record carries the latest checkpoint (EP-15 "log anchor"). Packs that leave the site therefore act as **external witnesses**: a later rewrite of the chain no longer matches the anchors in circulation.
5. Verification runs at start-up, after restore, daily and on demand (ADR-0010). It reports the first broken entry (FR-065) and any sequence gap.
6. Truncation: the verifier compares the current head with the newest signed checkpoint it knows. A missing tail is reported as "truncated after sequence N".
7. Reset or archive move only via a documented admin procedure that is itself logged (FR-066; analogue of GS-IFA-M25 T43/T44, research/01 §B3). A restore from backup writes a signed restore event that states the gap.
8. Time: sequence order is authoritative; timestamps come from the documented time source (NFR-052); large clock jumps create log entries.

**Residual.** A person who controls the host, the DB and the checkpoint key and who can also reach every exported anchor can still rewrite history. This is why the checkpoint key should be held apart from the DB admin role (SR-046) and why anchors leave the host.

**Implementation status (v0.5 file-based server, after the M8 security review F-07, ADR-0031).** Signed checkpoints are written at start-up, every 100 entries, after every approval, after offline commands and at shutdown, to the data folder and optionally to a second folder (`audit_checkpoint_copy`); signed approvals carry the audit head (`audit_anchor`); `state.json` is sealed with a signed statement. The server refuses to start when the state exists without its log, when the log is shorter than or differs from a checkpoint, or when the state matches neither its seal nor the previous state; `lp-server reseal` is the logged restore procedure (point 7). Since the re-check (N-05, ADR-0032) the seal names the audit head and start-up also refuses entries after it, a missing checkpoint or a missing state once the log has entries beyond genesis, and a state put back one step; each checkpoint head is written to the system journal, and `logicproof audit verify --expect-head` checks the log against it (a whole older, consistent data folder put back is otherwise accepted: RR-2). Not yet: daily and per-release checkpoints, anchors in change records and packs (approvals only), and key separation (the checkpoint key is the server key, RR-2).

### 8.4 Approval forgery and stale approvals (T-050, T-051, T-013, T-122)
- An approval is a **signed statement** over the record hash. The record hash composition is defined in ADR-0011 (single source): input snapshot IDs, mapping version, validation-plan version, rule-set and catalogue versions, tool version, analysis output hash, all dispositions, the final test scope, change-classification answers and the active four-eyes policy.
- **Validity is computed, not stored.** On every read, the server recomputes the record hash and compares it with the signed approvals. Any difference → status `In review`, and the log says what changed (FR-054).
- **TOCTOU.** The approver's screen shows the record hash; the approve call carries it; the server rejects the call if the current hash differs.
- **Re-authentication** (password or MFA, or a fresh OIDC login with `max_age`/`prompt=login`; exact OIDC parameters `UNVERIFIED` per IdP) is checked by the evidence-service itself (SR-045).
- **Independence** (author ≠ reviewer ≠ approver, configurable) is checked on the *person* identity, not the account (SR-044). **v0.5 status (M8 security review F-05, ADR-0031):** local accounts only, so the server checks account provenance instead: an approval is refused when one admin set the passwords of both the author's and the approver's account, and, with the optional two-admin rule (SR-043), also when one admin created or granted the roles of both. Both accounts' history is shown with the approval and written to its audit entry. Since the re-check (N-04, ADR-0032) control is followed transitively through admin accounts, and under the two-admin rule the admin flag needs a second, independent admin's confirmation (first admins offline only). Residual without the two-admin rule: an admin can change a puppet account's password to make it count as self-set; that leaves audit entries and is stated in the approval view.
- **Server-key limitation.** Approvals are signed with the installation's key on behalf of the user. Someone with that key can forge approvals. Stronger option for ARCHITECTURE to consider: per-user signing with a hardware authenticator or smartcard (user-held keys). Recommendation: v1 server key + strict key separation; per-user signing as a v1.x option for customers who want it.

### 8.5 Replay of old evidence packs (T-057)
An old pack stays cryptographically valid forever; that is intended (10-year evidence). The threat is using it **out of context**.
- Each pack states: pack ID, release label, serial numbers, issue time, previous pack ID and hash (EP-03), log anchor (EP-15), and the key ID.
- When a newer release for the same serials exists, LogicProof writes a signed "superseded by" statement and shows it in the serial timeline (J6).
- `logicproof verify` prints the pack's position (issue time, anchor sequence) and states clearly: "This tool checks integrity and origin. It cannot tell whether a newer release exists. Ask the manufacturer for the current serial timeline."
- For an authority request, the Auditor exports a fresh, signed **serial timeline** that includes the request date and a reference given by the requester (a nonce-like value), so that the response is bound to that request (SR-049).
- Residual M: an offline verifier alone cannot detect replay; the process step (request a fresh timeline) is needed.

### 8.6 Key theft and key management (T-060–T-062, T-103)
| Key | Holder | Default storage | Stronger options | Rotation / revocation |
|---|---|---|---|---|
| Evidence-signing key (per installation) | Customer | Encrypted file readable only by the `lp-server` OS user (separate signer user: `CONSISTENCY_REVIEW.md` D-01); passphrase supplied at start or from a sealed file | PKCS#11 token, HSM, TPM-backed key, customer PKI (NFR-025) | Key ID in every signature; rotation keeps old public keys in the trust store; signed revocation statement with "not valid after" time; checkpoints made before revocation stay trusted |
| Checkpoint key | Customer (ideally QA, not IT) | Separate from the evidence-signing key | Hardware token | Same |
| Release-signing key(s) | LogicProof | Offline hardware token(s), two-person use | Split custody, successor key pre-announced | Signed revocation notice shipped in next bundle and published |
| Authenticode certificate for the agent | LogicProof | Hardware module, as required for publicly trusted code-signing certificates since 1 June 2023 (CA/Browser Forum code-signing baseline requirements) | — | CA revocation; RFC 3161 timestamps keep old signatures valid |
| Agent upload tokens (only if a direct-upload mode is added; none in v1, ADR-0016) | Customer | DPAPI-protected on the engineering PC | — | Revocable per agent |

LogicProof does **not** issue certificates or run a certificate authority. This keeps the design away from the CRA Annex III category "public key infrastructure and digital certificate issuance software" (L-17; LICENSE_REVIEW_BRIEF §7).

### 8.7 Downgrade of rule sets (T-110, T-111)
- Rule sets and the instruction catalogue are versioned data packages, signed with the release key, and shipped in the update bundle (DF-16).
- Each install keeps a **minimum accepted version** (monotonic). Loading an older version needs Admin, a reason, a log entry, and a banner in every record produced with it. It invalidates approvals that used another version (FR-054).
- Each update bundle carries a signed list of **withdrawn** rule-set versions (e.g. a version with a known false negative). Records made with a withdrawn version are flagged in the UI and by `logicproof verify`.
- This links to analysis-defect advisories (`VULNERABILITY_HANDLING.md` §6).

### 8.8 Crafted PLC code that evades slicing (T-040)
An insider (A-1) or a third-party supplier could write code that hides a data flow into a safety function. Known evasion patterns and the planned handling:

| Pattern | Example | Handling |
|---|---|---|
| Indirect addressing | Pointers, `ANY`/`VARIANT`, `DB[x].DW[y]`, variable array index; Rockwell indirect and alias chains | Region-level "may write" (PRD L5) → slice widens → function may become **unknown** |
| Overlays and absolute addresses | `AT` views over a structure; absolute `%M`/`%DB` access overlapping symbolic tags | Treat overlapping regions as aliases (widening); flag with a rule check (F-037). Exact overlap semantics per vendor `UNVERIFIED` |
| Opaque blocks | Know-how-protected blocks; STL; GRAPH; unknown instructions | Outputs depend on all inputs + hidden state (FR-013, FR-014, FR-016); listed in coverage; may cause **unknown** |
| Cross-task and next-scan flows | Write in a fast OB, read in the F-runtime group | Cross-task and next-scan edges (FR-018, FR-030) |
| External writes | HMI/OPC UA writes to a standard tag read by the safety program | "External write path" flag when known (FR-031); HMI projects not parsed (PRD L9) → stated gap |
| Restart-only effects | Changed initial values / retain flags | "Restart-only impact" flag (PRD L12) |
| Doctored export | Edited XML that removes a changed network | Vendor-compare reconciliation (FR-040) and human-entered collective signature (FR-009) |
| Hidden in "noise" | Real change disguised as a layout change | Diff on normalised IR, not on layout (FR-032); any IR change is a change |

**Core rule:** anything LogicProof cannot model widens the slice and is reported; **"unknown" is never shown as "not affected"** (FR-035; research/03 "Soundness rule"). The real residual risk is a construct the analysis *believes* it models precisely but models wrongly (a modelling defect). Controls: written specification and positive/negative tests per rule and instruction model (master prompt §9; NFR-101), seeded-mutation suite with ≥ 95 % recall (FR-035), vendor-compare agreement target 100 % (PRD §10.1), and the analysis-defect process (`VULNERABILITY_HANDLING.md` §6).

### 8.9 Dependency compromise (T-100)
See `SECURE_DEVELOPMENT.md` §10. Highlights: lockfiles committed; `cargo-deny` checks advisories, bans, licences and sources; only crates.io, npm registry and nuget.org as sources (no Git dependencies without approval); new dependencies need review; updates of security-critical crates (XML, zip, crypto, TLS, auth) need a second reviewer; release builds from vendored, hash-checked sources; `npm ci` with lifecycle scripts disabled where possible; SBOM per release; `cargo-auditable` embeds the dependency list in Rust binaries so customers can scan them later.

### 8.10 Unsafe update channel for air-gapped installs (T-102, T-103)
1. The customer downloads the bundle on an internet-connected machine, or receives it on media from us.
2. The bundle is a single archive with: images/binaries, SBOM (CycloneDX), VEX (timing open: `CONSISTENCY_REVIEW.md` D-11), release notes, rule sets, a manifest of SHA-256 hashes, and a detached signature over the manifest.
3. The installer verifies the signature with the **public key pinned at first install** (and any successor key announced in a signed bundle) **before** it unpacks or executes anything.
4. First install: the customer checks the public-key fingerprint out of band (website over HTTPS, printed in the contract or delivery note, or by phone). This is the only trust-on-first-use step.
5. Anti-rollback: the installer refuses a version older than the installed one, unless the Admin passes an explicit downgrade flag; this is logged and shown in records.
6. Security updates are shipped separately from feature updates where technically feasible (CRA Annex I Part II(2)).
7. The advisory states the bundle hash so the customer can check media on a separate machine with a standard tool (`sha256sum` or equivalent; the manifest signature is DSSE, verified by `logicproof bundle verify` and documented in `VERIFY.md`; decided in ADR-0012, no minisign in v1).
8. Customer media scanning follows the customer's own process.

### 8.11 Compromised export agent (T-080–T-085)
The agent is the only LogicProof component on a machine that can reach PLCs. Its design goal is "cannot hurt even if misused":
- Only Openness **read/export** calls from an allowlist; a CI test fails on any call outside it (FR-004). A Roslyn-based or IL-based check of referenced API members is a candidate implementation (`UNVERIFIED` feasibility).
- No online, compile, download or project-save calls in the code base at all.
- No network listener, no self-update, no plugin loading, no scripting.
- Signed with Authenticode (`signtool sign /fd SHA256 /tr <RFC 3161 URL> /td SHA256`), verifiable with `signtool verify /pa`.
- Runs as the interactive user, on demand; does not need admin rights (Openness user-group requirements `UNVERIFIED`; see L-02).
- Outputs are treated as untrusted input on the server (TB-3).
- Openness is never used for F-acceptance data (POLICIES_DRAFT §5.2.7; L-03).

---

## 9. Security requirements (SR-xxx)

Trace columns: **Threats** (T-IDs) and **PRD** (FR/NFR IDs where they exist). "New" means not yet in the PRD; propose adding at next PRD revision.

### 9.1 Identity, sessions, authorisation
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-010 | Local accounts: adaptive password hash (e.g. Argon2id; final choice in ADR), no default credentials, first-run admin setup with one-time secret, rate limiting and back-off on login | T-010, T-121 | NFR-024, FR-081 |
| SR-011 | Optional MFA (TOTP or WebAuthn; choice in ADR); policy option "MFA required for Safety approver and Admin" | T-010, T-001 | New |
| SR-012 | OIDC: authorisation-code flow with PKCE, strict issuer/audience/nonce/state checks, pinned issuer, allowed algorithms list | T-011, T-139 | FR-081 |
| SR-013 | Sessions: HttpOnly, Secure, SameSite=Strict cookies; idle timeout (default 30 min) and absolute timeout (default 12 h); logout invalidates server-side | T-001 | NFR-024 |
| SR-014 | Re-authentication for approvals, policy changes, key operations and exports of packs | T-001, T-003, T-050 | FR-053, NFR-024 |
| SR-015 | Deny-by-default authorisation in the api-server, per project and per role; automated role × endpoint test matrix | T-005, T-012 | FR-081 |
| SR-016 | Named accounts only; concurrent-session and "last login" display; admin guide forbids shared accounts | T-120 | New |
| SR-017 | Strict Content-Security-Policy (`default-src 'self'`, no inline script, no remote origins); all UI assets bundled; no raw HTML from input | T-002, T-004 | NFR-030 |
| SR-018 | TLS 1.2 or newer for every non-loopback connection; HSTS; anti-CSRF tokens on state-changing calls | T-003, T-130 | NFR-024 |
| SR-019 | Parameterised DB access only; lint rule against string-built SQL | T-014 | New |

### 9.2 Untrusted input
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-020 | XML: DTDs off, DOCTYPE rejected (or only entity-free internal subset if a format proves to need it), no external entities, no XInclude, no network | T-030, T-031 | NFR-020 |
| SR-021 | Size limits per file, per import, per user quota; streaming reads; node-count limit | T-016, T-033 | NFR-020 |
| SR-022 | Limits on attributes per element, name/value/text length; DoS-resistant hashing for maps keyed by input; deterministic ordering for anything that reaches output (see SR-056) | T-032 | NFR-020 |
| SR-023 | Nesting-depth limits in every parser and every recursive IR visitor; no unbounded recursion on input-controlled depth | T-034 | NFR-020 |
| SR-024 | Archives: count real decompressed bytes; caps on total size, ratio, entry count; nested archives not opened by default | T-035 | NFR-020 |
| SR-025 | Archives: no extraction by entry name; content-addressed storage; strict path validation (no `..`, absolute, drive, UNC, NUL; paths kept as raw bytes, never rewritten (IR_SPEC IR-07a); two paths equal after NFC + case folding are rejected as duplicates; symlinks rejected) | T-036 | NFR-020 |
| SR-026 | YAML: aliases/anchors rejected or capped; size limits | T-037 | NFR-020 |
| SR-027 | Parser crates: `unsafe` forbidden (`#![forbid(unsafe_code)]`); no C/C++ XML or zip libraries; panics on input are bugs (fuzz findings) | T-038 | New |
| SR-028 | Report rendering: escaped templates; PDF/HTML renderer with scripting, network and file access disabled, in a sandbox | T-055 | New |
| SR-029 | Malicious-file test suite in CI (XXE, billion laughs, quadratic blowup, huge file, deep nesting, zip bomb, zip slip, YAML bomb, XSS strings, CSV/XLSX formula strings) | T-002, T-030–T-037 | NFR-020 |

### 9.3 Sandbox and storage integrity
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-030 | analysis-worker runs as a separate process/container: non-root, no network namespace, read-only view of exactly the job's input objects, CPU/memory/time limits, minimal syscalls where the platform allows | T-030, T-033, T-038, T-043, T-133 | NFR-022 |
| SR-031 | Every parser and the pack verifier has fuzz targets; crash-free fuzzing ≥ 0.5 h per parser per release, growing; short fuzz run per merge request | T-034, T-038, T-095 | NFR-020, PRD §10.1 |
| SR-032 | Every object is addressed by SHA-256; hash verified on every read; inputs hashed before parsing | T-044, T-071, T-131 | F-006, FR-008, NFR-020 |

### 9.4 Evidence, audit log, approvals
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-040 | Audit log: hash chain; INSERT-only DB role; single serialised writer; signed checkpoints every 1,000 entries, daily and at every release (ADR-0010); anchors in every record/pack; verification at start-up, after restore, daily and on demand; reports first broken entry and gaps | T-052, T-053, T-071, T-125, T-138 | FR-065, FR-066, NFR-050 |
| SR-041 | Approval = signed statement binding person ID, role, time, reason, record hash and active policy | T-017, T-050 | FR-053 |
| SR-042 | Approval validity computed from current record hash on every read; approve call carries the hash shown to the approver; mismatch rejected; workflow state machine server-side | T-020, T-051 | FR-054 |
| SR-043 | Four-eyes policy changes are logged, signed, printed in every record, and invalidate pending approvals; optional two-admin rule (v0.5: `two_admin_rule` for account creation, role grants and admin grants, transitive through admin accounts; ADR-0031, ADR-0032) | T-013 | FR-053 |
| SR-044 | Independence rules are checked on person identity (linked accounts), not on account (v0.5, local accounts: account-provenance check `four-eyes.same-admin`, ADR-0031; person linking with SSO) | T-122 | FR-053 |
| SR-045 | evidence-service verifies the re-auth proof itself and builds statements from stored state; it exposes no "sign arbitrary bytes" interface | T-050, T-136 | New |
| SR-046 | Separation of duties: checkpoint key custody separate from DB administration (documented in admin guide; default is the instance key, ADR-0010; product supports a separate checkpoint key) | T-050, T-052 | New |
| SR-047 | Restore from backup writes a signed restore event stating the sequence gap; reset/archive only via logged admin procedure | T-053, T-144 | FR-066, FR-084 |
| SR-048 | Documented time source; sequence numbers authoritative; clock jumps logged; optional RFC 3161 time stamps from a customer TSA | T-054 | NFR-052 |
| SR-049 | Replay controls: packs carry release, serials, issue time, previous-pack hash and log anchor; "superseded by" statements; fresh signed serial-timeline export bound to a requester reference | T-057, T-141 | FR-061, FR-064, EP-03, EP-15 |

### 9.5 Analysis correctness (safety-relevant)
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-050 | No silent skip: every unparsed file, element, namespace version or instruction is a listed coverage gap | T-039 | FR-001, FR-002, FR-014 |
| SR-051 | Vendor-compare reconciliation and human-entered collective signature are mandatory steps before submission; mismatches block | T-081, T-040 | FR-009, FR-040 |
| SR-052 | Widening for anything not modelled; "unknown" never displayed, exported or exit-coded as "not affected" | T-039, T-040 | FR-013, FR-035, NFR-040 |
| SR-053 | Each rule and instruction model has a written specification and positive/negative tests; seeded-mutation suite with recall ≥ 95 % gates releases | T-040 | FR-035, FR-041, NFR-101 |
| SR-054 | Job budgets are counts (BDD nodes, clone budget, tree size), never wall-clock time; hitting one gives the defined result in ANALYSIS_SPEC (D-03). On sandbox kill (time/memory), crash or invalid result the job fails with no result; nothing is ever shown as "not affected" | T-041, T-134 | NFR-040, NFR-041 |
| SR-055 | CLI exit codes: 0 only if no function is affected or unknown and there was no error | T-091 | FR-080 |
| SR-056 | Determinism: canonical JSON, stable ordering, no wall-clock/host data in hashed content; 100-run and cross-OS tests | T-042 | NFR-010, FR-042 |
| SR-057 | Rule sets and catalogue signed, versioned, hashed into every record; unknown or changed entries widen | T-110, T-111, T-146 | FR-015 |
| SR-058 | Minimum rule-set version pinned; downgrade needs Admin + reason, is logged, bannered, invalidates approvals; withdrawn-version list shipped and checked | T-110 | FR-054, New |

### 9.6 Confidentiality of customer data
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-060 | Data stores bound to the internal host network only; unique generated credentials; TLS if not loopback | T-070 | NFR-024 |
| SR-061 | Every export and download of code, records or packs is logged (who, what, when) | T-019 | J6, FR-065 |
| SR-062 | Evidence-pack profiles (with/without programming-logic archive); preview before export; upload inventory view | T-056, T-132 | New |
| SR-063 | Logs never contain file contents, secrets or tokens; redaction tests | T-018 | NFR-024 |
| SR-064 | Backup guidance with encryption; integrity and chain verification on restore; restore drill in the admin guide | T-070, T-072, T-144 | FR-084, NFR-042 |

### 9.7 Keys
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-070 | Startup checks: S3 bucket not public, DB not listening on external interfaces, TLS configured; refuse to start or warn loudly | T-070, T-073 | New |
| SR-071 | Signing key encrypted at rest, readable only by the `lp-server` OS user (separate signer user/process: `CONSISTENCY_REVIEW.md` D-01); PKCS#11/HSM/TPM option | T-060, T-137 | NFR-025 |
| SR-072 | Key backup with split custody documented; old public keys archived for verification for the retention period | T-061 | NFR-025, NFR-050 |
| SR-073 | Key rotation and signed revocation statements; key ID in every signature | T-060 | NFR-025 |
| SR-074 | No certificate-authority function in the product | (L-17) | New |
| SR-075 | Verifier trusts only explicitly supplied keys/fingerprints; fingerprints printed in packs and records | T-058, T-062 | FR-063 |
| SR-076 | Strict verifier: fixed algorithm list, payload type checks, all manifest elements required, duplicate JSON keys rejected | T-059, T-095 | FR-063 |
| SR-077 | Verifier binaries signed; published verification spec and test vectors so a third party can verify with standard tools | T-095, T-096 | NFR-051 |

### 9.8 Export agent
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-080 | Openness API allowlist (read/export only) enforced in code and by a CI check | T-080 | FR-004, NFR-023 |
| SR-081 | Authenticode-signed (SHA-256 digest, RFC 3161 timestamp); documented list of APIs called | T-080, T-085 | NFR-023 |
| SR-082 | No listener, no self-update, no plug-ins, no scripting; minimal dependencies | T-080 | NFR-023 |
| SR-083 | Load vendor assemblies only from the customer's TIA install; check vendor signature before load; install directory admin-writable only | T-085 | New |
| SR-084 | Only if a direct-upload mode is added (not in v1; ADR-0016: no network code in the agent): one configured server URL; TLS with pinned fingerprint; no other outbound traffic | T-084, T-135 | NFR-030 |
| SR-085 | Only if a direct-upload mode is added (not in v1, ADR-0016): per-agent, per-project, upload-only, revocable token, stored with DPAPI | T-082, T-083, T-135 | New |

### 9.9 Supply chain and updates
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-090 | Dependency policy enforced in CI (`cargo-deny` advisories/bans/licences/sources; npm and NuGet equivalents); licence allow-list per POLICIES_DRAFT §2.1 | T-100 | NFR-091 |
| SR-091 | Lockfiles committed; registries limited to crates.io, npm registry, nuget.org; no Git dependencies without approval | T-100 | NFR-091 |
| SR-092 | New or updated security-critical dependencies (XML, zip, YAML, crypto, TLS, auth, PDF) need a second reviewer | T-100 | New |
| SR-093 | Release builds from vendored, hash-checked sources on a clean builder | T-100, T-101 | New |
| SR-094 | SBOM (CycloneDX) per release for every deliverable | T-100 | NFR-090 |
| SR-095 | `cargo-auditable` (or equivalent) embeds dependency data in Rust binaries | T-100 | New |
| SR-097 | Secret scanning on repositories and release artefacts | T-104 | New |
| SR-100 | Provenance record per release (builder, commit, toolchain, hashes); reproducible-build comparison where practical | T-101 | New |
| SR-101 | Release signing offline, on hardware tokens, two-person rule | T-101, T-103 | NFR-026 |
| SR-102 | Offline bundle signed; installer verifies with pinned key before unpacking or executing | T-102 | NFR-026 |
| SR-103 | Anti-rollback with explicit, logged downgrade override | T-102 | NFR-026 |
| SR-104 | Key fingerprints published out of band; bundle hashes in advisories | T-102 | NFR-026 |
| SR-105 | Security updates separate from feature updates where feasible (CRA Annex I Part II(2)) | T-102 | NFR-090 |
| SR-106 | Successor release key pre-announced in a signed bundle; signed revocation notice process | T-103 | New |

### 9.10 No outbound connections and support
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-110 | No telemetry, crash reporting, update check or licence call-home in any component | A-7 | NFR-030 |
| SR-111 | All outbound connections go through one egress module with an exact-host allowlist that is **empty by default** | T-015, A-7 | NFR-030 |
| SR-112 | CI egress test: full user journey in a network with no egress, with connection and DNS attempts captured; any attempt fails the build | T-004, A-7 | NFR-030, NFR-031 |
| SR-113 | Git/OIDC/S3 hosts set only by Admin; no cross-host redirects; Git without hooks or submodule recursion; size limits | T-015, T-140 | FR-007 |
| SR-114 | HTTP client crates banned from analysis and parser crates (`cargo-deny` bans) | T-043, A-7 | NFR-012 |
| SR-115 | Support bundles exclude code and personal data by default; user reviews the content; remote access only via customer-controlled tools | T-145 | New |
| SR-116 | SARIF/JSON outputs exclude source snippets by default | T-092, T-143 | New |

### 9.11 Platform hardening
| ID | Requirement | Threats | PRD |
|---|---|---|---|
| SR-120 | Hardened defaults and a hardening guide (see `SECURE_DEVELOPMENT.md` §15) | T-125 | NFR-090 |

---

## 10. Mapping to IEC 62443-4-2 foundational requirements

**Status of this mapping.** IEC 62443-4-2 defines technical security requirements for IACS components, grouped under seven foundational requirements (FR 1–7). The FR and CR **titles** below are taken from the public table of contents of ANSI/ISA-62443-4-2 (ISA preview TOC). The ISA document is the US adoption; that the IEC 62443-4-2:2019 numbering is identical is assumed (`UNVERIFIED`). We have **not** read the normative requirement text, so the content of every CR and of the security levels is `UNVERIFIED`. LogicProof is an engineering-side software application, not a control-system component in an IACS zone; we use 4-2 as a structured checklist, not as a conformity claim. The TOC shows component types "software application", "embedded device", "host device" and "network device" (clauses 12–15); LogicProof's server and agent are best treated as **software applications** (SAR) on customer-managed hosts.

| FR (title per TOC) | CRs most relevant to LogicProof (titles per TOC) | LogicProof controls | Notes |
|---|---|---|---|
| **FR 1 – Identification and authentication control** | CR 1.1 Human user identification and authentication; CR 1.2 Software process and device identification and authentication; CR 1.3 Account management; CR 1.4 Identifier management; CR 1.5 Authenticator management; CR 1.7 Strength of password-based authentication; CR 1.9 Strength of public key-based authentication; CR 1.10 Authenticator feedback; CR 1.11 Unsuccessful login attempts; CR 1.12 System use notification | SR-010–SR-016, SR-085 (agent tokens), SR-044 | CR 1.6 (wireless), CR 1.8 (PKI certificates), CR 1.13 (untrusted networks), CR 1.14 (symmetric keys) to be assessed in ARCHITECTURE |
| **FR 2 – Use control** | CR 2.1 Authorization enforcement; CR 2.5 Session lock; CR 2.6 Remote session termination; CR 2.7 Concurrent session control; CR 2.8 Auditable events; CR 2.9 Audit storage capacity; CR 2.10 Response to audit processing failures; CR 2.11 Timestamps; CR 2.12 Non-repudiation; SAR 2.4 Mobile code | SR-013–SR-015, SR-040–SR-048, SR-017 (no remote code in UI) | Audit-log design §8.3 is the main contribution; CR 2.12 matches signed approvals |
| **FR 3 – System integrity** | CR 3.1 Communication integrity; CR 3.3 Security functionality verification; CR 3.4 Software and information integrity; CR 3.5 Input validation; CR 3.6 Deterministic output; CR 3.7 Error handling; CR 3.8 Session integrity; CR 3.9 Protection of audit information; CR 3.10 Support for updates; SAR 3.2 Protection from malicious code | SR-018, SR-020–SR-032, SR-040, SR-054, SR-056, SR-057, SR-102–SR-105 | "Deterministic output" in 4-2 likely concerns output behaviour of control components under attack; our determinism (NFR-010) is a different property. Meaning `UNVERIFIED` |
| **FR 4 – Data confidentiality** | CR 4.1 Information confidentiality; CR 4.2 Information persistence; CR 4.3 Use of cryptography | SR-018, SR-060–SR-064, SR-071, SR-110–SR-116 | Secure deletion at decommissioning (CRA Annex I Part I(2)(m)) |
| **FR 5 – Restricted data flow** | CR 5.1 Network segmentation; CR 5.4 Application partitioning (CR 5.2 / 5.3 mainly network devices) | SR-030 (sandbox), SR-060, SR-111, SR-113; deployment guide | Mostly a deployment topic for the customer |
| **FR 6 – Timely response to events** | CR 6.1 Audit log accessibility; CR 6.2 Continuous monitoring | Audit view (J6); log export; structured operational logs for the customer's monitoring (no outbound push) | Continuous monitoring is the customer's; we provide local logs and health endpoints |
| **FR 7 – Resource availability** | CR 7.1 Denial of service protection; CR 7.2 Resource management; CR 7.3 Control system backup; CR 7.4 Control system recovery and reconstitution; CR 7.6 Network and security configuration settings; CR 7.7 Least functionality; CR 7.8 Control system component inventory | SR-021, SR-024, SR-030, SR-054, SR-064, SR-120, SR-094 (SBOM as inventory) | — |

The TOC also lists four "Common component security constraints" (CCSC 1 Support of essential functions; CCSC 2 Compensating countermeasures; CCSC 3 Least privilege; CCSC 4 Software development process). CCSC 4 points to the development process covered in `SECURE_DEVELOPMENT.md` (IEC 62443-4-1).

**Target security level.** Planning assumption: design so that a later assessment against SL-C 2 for a software application is realistic. Whether SL 2 is the right target, and what it requires, is `UNVERIFIED` until the standard is bought and read (add to the purchase list with ISO 13849-1 etc.).

---

## 11. Residual risks for the founder to accept (GATE 2)

| # | Residual risk | Rating | Why it remains | Recommendation |
|---|---|---|---|---|
| RR-1 | **Modelling defect** produces a false "not affected" (T-039, T-040) | M | Static analysis of vendor dialects cannot be proven complete | Accept with controls SR-050–SR-058; publish limitations; analysis-defect advisory process; insurance (L-19) |
| RR-2 | Insider with host + DB + checkpoint-key control rewrites history (T-052, T-125) | M | Software on a host cannot defend against the host's owner | Accept; require key separation in admin guide; anchors leave the site in every pack |
| RR-3 | Server-key signed approvals can be forged by the key holder (T-050) | M | v1 uses installation keys | Accept for v1; offer per-user signing in v1.x |
| RR-4 | Replay of authentic old packs (T-057) | M | Offline verification cannot know freshness | Accept; assessor guidance + fresh signed serial timelines |
| RR-5 | Shared accounts at customers (T-120) | M | Organisational | Contract and admin guide; product warnings |
| RR-6 | Compromised engineering PC misuses Openness despite our allowlist (T-080) | M | The agent process holds the user's rights; Openness itself is not restricted by us | Keep agent optional (F-003 conditional); document; prefer user-made exports |
| RR-7 | Dependency or build compromise (T-100, T-101) | M | Industry-wide problem | SR-090–SR-106; review cadence |

---

## 12. Open questions

| # | Question | Owner |
|---|---|---|
| TM-Q1 | Do real SimaticML / L5X exports ever contain a DOCTYPE? (decides SR-020 strictness) | Parser lead, using research/08 samples |
| TM-Q2 | XML crate: answered by ADR-0004. Still open: zip/YAML crates and limit defaults | Phase 3 / M1 |
| TM-Q3 | Per-user signing for approvals in v1 or v1.x? | Founder at GATE 2 |
| TM-Q4 | Encrypted evidence-pack export (for e-mail to assessors): needed in v1? | Pilot feedback |
| TM-Q5 | Exact TIA Openness assembly-loading and user-group requirements (affects SR-083) | Agent spike; L-02 |
| TM-Q6 | Buy IEC 62443-4-1 and 4-2 to verify the mapping in §10 and `SECURE_DEVELOPMENT.md` | Founder (budget) |
| TM-Q7 | Default limits for SR-021–SR-024 (sizes, depth, ratio) from real exports | M1/M2 |

New legal questions raised by this work are in `VULNERABILITY_HANDLING.md` §13 and `PRIVACY_AND_DATA_FLOW.md` §8.

---

## 13. Sources (all accessed 2026-12-15)

- ANSI/ISA-62443-4-2 table of contents (public preview; FR/CR titles, clauses 12–15, CCSC 1–4): https://www.isa.org/documents/d/isa-public/isa-62443-4-2-toc
- IEC 62443-4-2:2019 webstore page: https://webstore.iec.ch/en/publication/34421
- roxmltree `ParsingOptions` (allow_dtd default false; nodes_limit; billion-laughs checks): https://docs.rs/roxmltree/latest/roxmltree/struct.ParsingOptions.html
- quick-xml `unescape_with` (resolver; no recursive resolution): https://docs.rs/quick-xml/0.40.0/quick_xml/escape/fn.unescape_with.html ; custom entities example: https://docs.rs/crate/quick-xml/0.24.0/source/examples/custom_entities.rs
- Microsoft SignTool (sign `/fd`, `/tr`, `/td`; verify `/pa`): https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool
- CA/Browser Forum code-signing requirements (hardware key storage from 1 June 2023): https://cabforum.org/working-groups/code-signing/requirements/ ; Thales summary: https://cpl.thalesgroup.com/blog/encryption/ca-b-forum-code-signing-requirements-private-keys
- CRA, Regulation (EU) 2024/2847, OJ text: http://publications.europa.eu/resource/celex/32024R2847 (Annex I Part II(2); Annex III categories via LICENSE_REVIEW_BRIEF §7)
- Internal: PRD (`docs/product/02-PRD.md`), research/01, research/03, research/08, LICENSE_REVIEW_BRIEF, POLICIES_DRAFT.
