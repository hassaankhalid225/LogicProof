# LogicProof architecture (Phase 2)

| | |
|---|---|
| **Status** | Proposed, pending GATE 2 |
| **Date** | 2026-12-15 |
| **Author** | Architecture agent (principal architect role), for the founder |
| **Inputs** | `LOGICPROOF_MASTER_PROMPT.md` §2, §6, §7, §9, §14, §16; `docs/decisions/ADR-0001-gate1-product-scope.md`; `docs/product/02-PRD.md`; `docs/research/00`, `02`, `03`, `05`, `08`; `docs/legal/POLICIES_DRAFT.md`, `OPEN_QUESTIONS.md` |
| **Companion documents (written in parallel)** | `docs/architecture/IR_SPEC.md` (IR details), `docs/architecture/ANALYSIS_SPEC.md` (slicing, diff, impact semantics), `docs/architecture/THREAT_MODEL.md` and `docs/security/` (STRIDE, CRA process), `docs/product/DESIGN_SYSTEM.md` (UI), `docs/validation/EVALUATION_PLAN.md` (corpus, metrics), `docs/architecture/RISK_REDUCTION_PLAN.md` (spikes) |
| **Decisions** | ADR-0002 to ADR-0020 in `docs/decisions/` |

**Conventions.**
- PRD IDs (`F-`, `FR-`, `NFR-`, `EP-`) and legal IDs (`L-`) are used as written in the PRD and `OPEN_QUESTIONS.md`.
- **ASSUMPTION** marks a design assumption that a spike or a customer must confirm.
- `UNVERIFIED` marks a fact we could not confirm in a primary source.
- Library facts (licence, maintenance) were checked on 2026-12-15. The URLs are listed in §25 and in each ADR.
- Wording rule: LogicProof *flags*, *suggests* and *produces evidence*. It never certifies, approves or accepts. The same rule applies to log messages, API error texts and report strings (FR-070).

---

## Contents
1. Architecture in one page
2. Quality goals and constraints
3. Context (C4 level 1)
4. Containers (C4 level 2)
5. Analysis core components (C4 level 3)
6. Data flow: customer code stays on-prem
7. Deployment views
8. Ingestion path
9. Parsing layer and XML hardening
10. IR pipeline
11. Analysis engine
12. Evidence service
13. API, web app and CLI
14. Authentication, RBAC and four-eyes approval
15. Persistence
16. Observability
17. Determinism strategy
18. Performance strategy
19. Versioning and compatibility
20. CRA-related product engineering
21. Monorepo layout
22. Build, test, CI and quality gates
23. Risk reduction (summary of the spike plan)
24. M0 concierge tooling plan
25. Sources
- Appendix A: NFR → architecture traceability
- Appendix B: open points for GATE 2

---

## 1. Architecture in one page

LogicProof is a **single-tenant, on-premises system** with four runtime parts and one optional Windows tool:

| Part | Technology | Job | Network |
|---|---|---|---|
| **`lp-server`** | Rust, axum | HTTP API (`/api/v1`), web app hosting, auth, workflow (change records, approvals, releases), evidence signing, audit log, job orchestration | Listens on the customer LAN (TLS). Outbound only to hosts the customer configures (OIDC, Git, SMTP, OTel collector) |
| **`lp-analyzer`** | Rust | Parses untrusted vendor exports, builds the IR and the Scan Dependence Graph, runs slicing, diff, impact, rules and rendering. **Holds no keys and no database credentials** | **None.** Runs with no network interface. Talks to `lp-server` only through a file spool on a shared volume |
| **PostgreSQL** | PostgreSQL 18 (17–19 supported) | Workflow state, users, index tables, audit log | Internal network only |
| **Content-addressed store (CAS)** | Filesystem (default) or customer-provided S3-compatible store | Immutable blobs keyed by SHA-256: input files, IR, results, reports, evidence packs | Internal |
| **`logicproof` CLI** | Rust, single binary (Linux, Windows) | Laptop mode (analyse, diff, report, verify without a server); CI use against the server | None needed |
| *Siemens export agent* (later) | C#, .NET Framework 4.8 | Read-only TIA Openness export on the customer's engineering PC. **Built only after legal question L-02 is answered** (ADR-0001) | None |

Five design rules shape everything else:

1. **Untrusted input is parsed in exactly two places:** `lp-analyzer` (server mode) and the CLI (laptop mode). The network-facing server never parses vendor XML, ZIP or YAML. It streams uploads into the CAS and hashes them.
2. **Raw inputs are the source of truth.** Every derived artefact (IR, graph, results, reports) can be rebuilt from the input bytes, the tool version and the rule-set/catalogue version. This makes reproducibility (NFR-011) and upgrades simple: we re-derive, we never migrate derived data.
3. **One canonical form for everything that is hashed:** RFC 8785 JSON (JCS), no JSON floats, SHA-256; plain for files, domain-separated for semantic hashes (ADR-0005, `IR_SPEC.md` §11). The same Rust crate produces and verifies hashes in the analyzer, the server, the CLI and the offline verifier.
4. **Anything the analysis cannot model widens the result and is reported.** It is never dropped. "Unknown" is never shown as "not affected" (FR-035, research/03 "Soundness rule").
5. **No outbound connection by default.** No telemetry, no update check, no cloud service, no LLM. Optional connections go only to hosts the customer names (NFR-030).

---

## 2. Quality goals and constraints

### 2.1 Top quality goals (in priority order)

| # | Goal | Main PRD source | Architectural answer |
|---|---|---|---|
| 1 | **Customer code never leaves the premises** | NFR-030, NFR-031, ground rule 4 | No egress by default; analyzer has no network; offline updates; no telemetry (§6) |
| 2 | **Sound, explainable results** (no silent misses) | FR-030–FR-038, NFR-040 | Widening + coverage report; shortest evidence path; unknown verdict (§11) |
| 3 | **Deterministic and reproducible** | FR-042, NFR-010–NFR-012 | Canonical JSON, stable ordering, versioned catalogues, pinned toolchain, cross-OS CI test (§17) |
| 4 | **Tamper-evident evidence, verifiable without LogicProof** | FR-061–FR-066, NFR-050, NFR-051 | DSSE + in-toto statements, hash-chained audit log, open verification algorithm (§12) |
| 5 | **Secure against malicious inputs** | NFR-020, NFR-022 | Hardened streaming XML, ZIP limits, sandboxed analyzer, fuzzing (§9) |
| 6 | **Fast enough for daily use** | NFR-001–NFR-004 | Incremental computation, CAS caching, compact graphs (§18) |
| 7 | **Easy to install and run air-gapped** | FR-083, NFR-100 | Compose bundle, offline installer, < 30 min install (§7) |

### 2.2 Constraints

| Constraint | Source |
|---|---|
| Decision support only; no output flows into PLC projects or executable code | NG-1, NG-3, NFR-080 |
| No vendor DLLs, XSDs or XSD-generated code in our repos or builds | `POLICIES_DRAFT.md` §5.1; L-05, L-29 |
| Permissive dependencies only (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode; MPL-2.0 unmodified); anything else needs owner + counsel | `POLICIES_DRAFT.md` §2 |
| Openness use only on engineering PCs; never for F-acceptance data; agent gated by L-02 | ADR-0001; research/02 §1.4; L-02, L-03 |
| ML/LLM never decides safety relevance | Ground rule 5; NG-8; patent risk EP3647943 (research/06) |
| Siemens first; Rockwell L5X last in v1 | ADR-0001 |
| Team: founder plus AI agents (ASSUMPTION from ADR-0001) | ADR-0001 §3 |

### 2.3 Reference hardware (fixes the PRD NFR-001 hypothesis)

| Name | Spec (ASSUMPTION, confirm with first pilots) | Used for |
|---|---|---|
| **Reference laptop** | x86-64, 4 physical cores, 16 GB RAM, NVMe SSD, Windows 11 or Ubuntu LTS | NFR-001 (< 5 min, 2,000 POUs), NFR-002, NFR-003; CLI laptop mode |
| **Reference server** | x86-64, 8 vCPU, 32 GB RAM, 500 GB SSD, RHEL 9 / Ubuntu LTS / Debian stable, Docker or Podman | NFR-004 (UI p95 < 300 ms), multi-user server |
| **CI benchmark runner** | A self-hosted runner that matches the reference laptop | Nightly benchmark; results recorded in `docs/STATUS.md` |

---

## 3. Context (C4 level 1)

```mermaid
flowchart LR
  classDef person fill:#dbeafe,stroke:#1e40af,color:#111
  classDef sys fill:#1e3a8a,stroke:#1e3a8a,color:#fff
  classDef ext fill:#e5e7eb,stroke:#6b7280,color:#111
  classDef opt fill:#f3f4f6,stroke:#9ca3af,color:#111,stroke-dasharray: 4 3

  P2["Controls engineer (P2)<br/>uploads exports, enters change reason"]:::person
  P1["Safety engineer (P1)<br/>maps SFs, dispositions findings, approves"]:::person
  P3["Head of controls / admin (P3)<br/>installs, manages users"]:::person
  P4["CE-Koordinator (P4)<br/>exports technical-file sections"]:::person
  P5["Service engineer (P5)<br/>imports as-found data"]:::person
  P6["Assessor / authority (P6)<br/>reads packs, runs offline verify"]:::person

  LP["LogicProof<br/>(on customer premises)"]:::sys

  TIA["TIA Portal on engineering PC<br/>(customer licence)"]:::ext
  S5K["Studio 5000 (customer licence)"]:::ext
  GIT["Customer Git server<br/>(optional)"]:::opt
  IDP["Customer IdP: OIDC (SAML via broker)<br/>(optional)"]:::opt
  SMTP["Customer mail server<br/>(optional)"]:::opt
  OTEL["Customer OTel collector<br/>(optional, opt-in)"]:::opt
  VEND["LogicProof vendor<br/>(signed offline bundles, advisories)"]:::ext

  P1 & P2 & P3 & P4 & P5 -->|HTTPS, browser or CLI| LP
  TIA -->|"exports: SimaticML / SIMATIC SD / VCI folder<br/>(made by the user; agent later, L-02)"| LP
  S5K -->|"L5X export (M3)"| LP
  LP -.->|read-only fetch of two refs| GIT
  LP -.->|login| IDP
  LP -.->|notifications| SMTP
  LP -.->|traces/logs, local only| OTEL
  LP -->|"evidence pack (JSON + HTML + PDF)"| P6
  VEND -->|"signed offline bundle,<br/>carried in by the customer admin"| P3
```

**What is outside the system on purpose:** the PLC itself (no online access, NG-4), the vendor's acceptance procedure and safety printout (NG-2), version control and backup (NG-5), risk-assessment authoring (NG-10).

**There is no arrow from LogicProof to the vendor.** Updates and advisories flow in only through media the customer admin chooses to import (§20.3).

---

## 4. Containers (C4 level 2)

```mermaid
flowchart TB
  classDef c fill:#1e3a8a,stroke:#1e3a8a,color:#fff
  classDef store fill:#0f766e,stroke:#0f766e,color:#fff
  classDef ext fill:#e5e7eb,stroke:#6b7280,color:#111
  classDef opt fill:#f3f4f6,stroke:#9ca3af,color:#111,stroke-dasharray: 4 3

  Browser["Web app (SPA)<br/>React + TypeScript, served by lp-server"]:::c
  CLI["logicproof CLI<br/>Rust single binary"]:::c

  subgraph Host["Customer host (Docker/Podman Compose)"]
    direction TB
    Server["lp-server<br/>Rust, axum<br/>API v1, auth, workflow, evidence signing,<br/>audit log, job orchestration"]:::c
    Analyzer["lp-analyzer<br/>Rust worker<br/>parse, IR, ScanDG, slice, diff, impact,<br/>rules, render<br/><b>network: none</b>"]:::c
    PG[("PostgreSQL<br/>state, index, audit log")]:::store
    CAS[("CAS<br/>filesystem or customer S3<br/>sha256-addressed blobs")]:::store
    Spool[("Job spool volume<br/>inputs + results, atomic rename")]:::store
    Keys[("Key store<br/>encrypted key file / customer PKI;<br/>HSM later")]:::store
  end

  Browser -->|"HTTPS JSON /api/v1, cookie session"| Server
  CLI -->|"HTTPS /api/v1, API token (optional)"| Server
  Server --> PG
  Server --> CAS
  Server -->|"write job dir, read result dir"| Spool
  Analyzer -->|"read job dir, write result dir"| Spool
  Server -->|"sign statements"| Keys

  IDP["Customer IdP"]:::opt
  GIT["Customer Git"]:::opt
  Server -.-> IDP
  Server -.->|"fetch refs into CAS (F-005)"| GIT

  Agent["Siemens export agent<br/>C# .NET Framework 4.8<br/>(gated by L-02)"]:::ext
  Agent -.->|"export folder + manifest,<br/>uploaded by the user"| Browser
```

### 4.1 Container responsibilities

| Container | Owns | Must never |
|---|---|---|
| `lp-server` | Sessions, RBAC, change-record state machine, approvals, releases, serial mapping, audit log, evidence assembly and signing, exports, OpenAPI, static web assets, job queue | Parse vendor XML/ZIP/YAML; execute customer content; send data to the vendor |
| `lp-analyzer` | Hardened unpacking, parsing, IR, project model, ScanDG, slices, diff, impact, scope suggestions, rule checks, coverage report, SVG/HTML/PDF rendering | Open a network socket; read keys; write to PostgreSQL; read outside its spool directories |
| PostgreSQL | Relational state and query indexes; the audit-log table | Hold large blobs (they go to the CAS) |
| CAS | Immutable bytes, addressed by SHA-256 of the stored (uncompressed) content | Be modified in place; delete anything referenced by the audit log or within retention |
| CLI | Laptop mode: the full analysis in-process plus local CAS folder and local key; client mode: upload and fetch via API | Require a network |

**Name mapping to `THREAT_MODEL.md`** (which uses generic names on purpose): api-server (E-02; it also serves the E-01 web-ui) = `lp-server`; **analysis-worker (E-03) = `lp-analyzer`**; **evidence-service (E-04)** = a module inside `lp-server` for statement building, signing and audit appends (it needs the key and the database), while HTML/PDF rendering runs in `lp-analyzer` (untrusted-content processing stays in the sandbox). Splitting signing into its own process is a v1.x hardening option if the threat model asks for it (THREAT_MODEL SR-071 and SECURE_DEVELOPMENT §5.2 ask for it; founder decision D-01 in `CONSISTENCY_REVIEW.md`). The analyzer never fetches from Git; only `lp-server` does (THREAT_MODEL DF-10).

### 4.2 Why the analyzer is a separate process with no network

> **As built (M8, ADR-0029):** v0.5 runs `lp-analyzer` as a child process per job with a job-folder protocol in `<data_dir>/spool/<job>/`; container worker mode as described below is the v1 target and uses the same protocol.

NFR-022 asks that parsers run in a separate worker process with no network access and read-only access to the input. A parser bug triggered by a malicious export (research/08 "Parser edge cases" 25; THREAT_MODEL.md) should, at worst, crash or take over a process that **has nothing to steal and nowhere to send it**:

- no network namespace interface (`network_mode: none` in Compose; deny-all NetworkPolicy in Kubernetes);
- read-only root filesystem, non-root user, all Linux capabilities dropped, default seccomp profile, memory and PID limits;
- no signing keys, no database credentials, no access to the CAS (inputs are copied into the job directory by `lp-server`);
- results are **checked by `lp-server`** (hashes recomputed, JSON schema validated, size limits) before import.

**Spool protocol (summary; full spec in Phase 3):**
1. `lp-server` writes `spool/tmp/<job-id>/` with `job.json` (canonical JSON: job kind, input hashes, tool version, rule-set and catalogue versions, options) and `inputs/<sha256>` files, then renames the directory to `spool/incoming/<job-id>/` (atomic on one filesystem).
2. `job-id` = SHA-256 of `job.json`. The same job twice is the same ID, so a finished result is a cache hit.
3. `lp-analyzer` claims a job by renaming it to `spool/running/`, writes results to `spool/out.tmp/<job-id>/`, then renames to `spool/done/<job-id>/` with `result.json`, `objects/<sha256>` and `log.json`.
4. `lp-server` verifies and imports `done/` into the CAS and PostgreSQL in one transaction, then deletes the job directory. A crash at any step leaves either no result or a complete one (NFR-041).

The file spool was chosen over gRPC or a message broker because it needs no network at all, is easy to inspect and audit, survives restarts and works the same on Docker, Podman and Kubernetes (with an RWX volume). See ADR-0006.

---

## 5. Analysis core components (C4 level 3)

The analysis core is a set of Rust library crates. `lp-analyzer` and the CLI link the same crates, so laptop mode and server mode give identical results (same output hash).

```mermaid
flowchart TB
  classDef in fill:#e0f2fe,stroke:#0369a1,color:#111
  classDef core fill:#1e3a8a,stroke:#1e3a8a,color:#fff
  classDef data fill:#fef3c7,stroke:#b45309,color:#111
  classDef out fill:#dcfce7,stroke:#15803d,color:#111

  subgraph Intake
    Unpack["lp-intake<br/>ZIP/folder walk, limits,<br/>SHA-256 per file, inventory"]:::in
    XML["lp-xml<br/>hardened streaming reader<br/>(quick-xml), line index"]:::in
  end

  subgraph Frontends["Format frontends (namespace-keyed handlers)"]
    SML["lp-simaticml<br/>Interface v3–v5, FlgNet v3–v5,<br/>StructuredText v2–v4, tag tables"]:::core
    SD["lp-sd<br/>.s7dcl rungs + SCL,<br/>.s7res texts"]:::core
    ST["lp-st<br/>SCL/ST lexer (logos) +<br/>recursive-descent parser → rowan CST"]:::core
    L5X["lp-l5x (M3)<br/>RLL neutral text, ST,<br/>safety class, AOIs"]:::core
  end

  CAT[("lp-catalog<br/>versioned instruction catalogue<br/>(data files)")]:::data

  subgraph Model["IR and project model"]
    Lower["lp-lower<br/>LAD/FBD graph → guarded equations;<br/>ST AST → CFG"]:::core
    IR["lp-ir<br/>LPIR types, provenance (SourceLoc),<br/>canonical IDs"]:::core
    Link["lp-model<br/>symbols, types, instance tree,<br/>tasks/OBs, F-runtime groups, call graph"]:::core
  end

  subgraph Analysis
    Safety["lp-safety<br/>safety boundary, SF register,<br/>mapping suggestions (rules)"]:::core
    Graph["lp-graph<br/>Scan Dependence Graph<br/>(intra, next-scan, cross-task, I/O)"]:::core
    Slice["lp-slice<br/>backward/forward slices,<br/>feeders, shortest paths"]:::core
    Diff["lp-diff<br/>normalise, match, change set;<br/>BDD/SAT classes (Should)"]:::core
    Impact["lp-impact<br/>verdicts, unchanged-but-affected,<br/>revalidation scope, vendor-compare reconciliation"]:::core
    Rules["lp-rules (Should)<br/>versioned safety rules"]:::core
    Cov["coverage report<br/>(widened, opaque, gaps)"]:::core
  end

  Incr["lp-incr<br/>salsa database: memoised queries,<br/>keyed by input hashes"]:::core
  Canon["lp-canon<br/>RFC 8785 JSON, SHA-256,<br/>stable ordering helpers"]:::core

  subgraph Output
    Result["result document<br/>(canonical JSON) + output hash"]:::out
    Render["lp-render<br/>LAD/FBD SVG, diff views"]:::out
    Report["lp-report<br/>self-contained HTML, PDF (Typst), SARIF"]:::out
  end

  Unpack --> XML --> SML & L5X
  Unpack --> SD
  SML -->|"SCL token rebuild"| ST
  SD --> ST
  L5X --> ST
  SML & SD & L5X & ST --> Lower --> IR --> Link
  CAT --> Lower & Link & Graph & Rules
  Link --> Safety --> Graph --> Slice --> Impact
  Link --> Diff --> Impact
  Graph --> Rules
  Slice & Impact & Rules --> Cov --> Result
  Result --> Render --> Report
  Incr -. memoises .- SML & SD & ST & Lower & Link & Graph & Slice
  Canon -. used by .- IR & Result
```

| Crate | Responsibility | Key properties | Spec |
|---|---|---|---|
| `lp-canon` | Canonical JSON (RFC 8785), SHA-256, deterministic collections | No floats in hashed data; panics on non-canonical input in debug builds | ADR-0005 |
| `lp-intake` | Walk folders, unpack ZIP, enforce limits, hash each file, detect format | Zip-bomb and path-traversal limits; never follows symlinks | §8, §9 |
| `lp-xml` | Streaming XML events with byte offsets and a line/column index | DOCTYPE rejected; only predefined entities; size/depth/attribute limits | ADR-0004 |
| `lp-simaticml` | SimaticML documents → format model | Handler per namespace URI (`Interface/vN`, `FlgNet/vN`, `StructuredText/vN`); unknown version → "unsupported version" error for that file (FR-002) | IR_SPEC.md |
| `lp-sd` | SIMATIC SD `.s7dcl` (pragmas, interface, rungs, SCL) and `.s7res` | Tolerates out-of-order `wire#` definitions and XML-instead-of-YAML `.s7res` (research/08 §2) | IR_SPEC.md |
| `lp-st` | SCL/ST lexer and parser into a lossless CST; typed AST view | Error-tolerant; dialect profiles (Siemens SCL first, Rockwell ST at M3) | ADR-0003 |
| `lp-l5x` | L5X (full project and l5xplode layout) | `Class="Safety"`; `EncodedData` kept opaque; case-insensitive symbols, case-preserving output | IR_SPEC.md (M3) |
| `lp-catalog` | Instruction catalogue as versioned data: def/use, state, pins, safety-op flag | Unknown instruction → opaque op + coverage gap (FR-014); version printed in every output (FR-015) | ANALYSIS_SPEC.md |
| `lp-lower` | Fold LAD/FBD graphs into guarded equations; lower ST to CFG | Keeps `UId`/line provenance on every node (FR-012) | IR_SPEC.md |
| `lp-ir` | LPIR types | Arena-indexed, canonical IDs, `SourceLoc` on every node | IR_SPEC.md |
| `lp-model` | Symbol table, types, instance tree, task model, call graph | Cross-task assignment per POU (FR-018) | IR_SPEC.md |
| `lp-safety` | Safety boundary (F-blocks, F-I/O, F-runtime groups, standard tags read by safety program), SF register, deterministic mapping suggestions | Suggestions never used until confirmed (FR-022) | ANALYSIS_SPEC.md |
| `lp-graph` | ScanDG with edge kinds intra-scan, control, next-scan, cross-task, I/O | Compact adjacency arrays with `u32` indices | ANALYSIS_SPEC.md |
| `lp-slice` | Backward slice per SF to fixpoint, forward slice from seeds, feeder trace, shortest witness path | Pure reachability; bitset per SF | ANALYSIS_SPEC.md |
| `lp-diff` | Normalise, match (identity → signature → similarity), change set with old/new values | Zero changes for layout/UId/wire-order noise (FR-032) | ANALYSIS_SPEC.md |
| `lp-impact` | Verdicts (affected / not affected / unknown), unchanged-but-affected, vendor-compare reconciliation, revalidation scope | Unknown never collapses to not affected | ANALYSIS_SPEC.md |
| `lp-rules` | Safety rule checks (Should, v1) | Rule ID, version, spec and positive/negative tests per rule | ANALYSIS_SPEC.md |
| `lp-incr` | Persistent content-addressed result cache (v1: whole diff/impact/job results; salsa not used) | Pure queries only | ADR-0019, ADR-0042 |
| `lp-render` | Deterministic SVG for LAD/FBD networks and diffs | Same SVG in UI and PDF | §12.6 |
| `lp-report` | HTML (single file, no scripts needed), PDF via Typst, JSON, SARIF | Language chosen per report (EN/DE) | ADR-0020 |
| `lp-evidence` | Manifests, DSSE envelopes, in-toto statements, audit-chain verification, `verify` logic | Shared by server, CLI and verifier | ADR-0009, ADR-0010 |
| `lp-i18n` | Fluent bundles for reports, CLI and errors | Same `.ftl` files as the web app | ADR-0017 |

---

## 6. Data flow: customer code stays on-prem

```mermaid
flowchart LR
  classDef zone fill:#fff,stroke:#374151,color:#111
  classDef ok fill:#dcfce7,stroke:#15803d,color:#111
  classDef no fill:#fee2e2,stroke:#b91c1c,color:#111

  subgraph CustomerPremises["Customer premises (trust boundary: customer network)"]
    direction LR
    subgraph EngPC["Engineering PC (Windows)"]
      TIA["TIA Portal / Studio 5000"]
      EXP["Export folder<br/>(SimaticML, SD, L5X)"]
      TIA -->|"user export,<br/>or agent (L-02)"| EXP
    end

    subgraph LPHost["LogicProof host"]
      SRV["lp-server"]
      ANA["lp-analyzer<br/>(no network)"]
      DB[("PostgreSQL")]
      STORE[("CAS")]
      SRV <--> DB
      SRV <--> STORE
      SRV <-->|"spool volume"| ANA
    end

    BR["Browsers on customer LAN"]
    EXP -->|"upload over HTTPS<br/>(LAN) or CLI"| SRV
    BR <-->|"HTTPS"| SRV

    OPT["Optional, customer-configured:<br/>IdP, Git, SMTP, OTel collector,<br/>S3-compatible store"]
    SRV -.->|"only hosts the admin names"| OPT

    MEDIA["Removable media / internal file share"]
    MEDIA -->|"signed offline update bundle"| SRV
    SRV -->|"evidence packs, exports<br/>(user-initiated, logged)"| MEDIA
  end

  VENDOR["LogicProof vendor"]:::no
  CLOUD["Any cloud service,<br/>telemetry endpoint, LLM API"]:::no
  SRV -.-x|"no connection, by default and by design"| VENDOR
  SRV -.-x|"no connection"| CLOUD
```

### 6.1 Rules that make the diagram true

| Rule | Enforcement | Test |
|---|---|---|
| No telemetry, no phone-home, no update check | No such code exists; no default outbound endpoint in any config | Code review rule; `cargo-deny` bans list for known telemetry crates; CI egress test |
| Outbound only to admin-configured hosts | Outbound HTTP client is constructed only from explicit config entries; each feature (OIDC, Git, SMTP, OTel, S3) is off by default | Unit tests on config; e2e test with egress blocked (NFR-030) |
| Analyzer has no network | `network_mode: none`; Kubernetes deny-all NetworkPolicy | Integration test: analyzer attempts a connection and must fail (NFR-022) |
| Exports leave only by user action | Every export, pack generation and download is an audit-log entry with actor, object hash and time (FR-065) | Audit tests |
| Logs carry no customer code | Logging policy: identifiers, hashes, counts and error codes only; tag names and code text never logged at INFO or above; DEBUG logging of content needs an admin switch that is itself logged | Log-scrubbing test with canary strings |
| Web app loads nothing from the internet | All assets (fonts, icons, scripts) are bundled; strict Content-Security-Policy `default-src 'self'` | Playwright test with network blocked; CSP header test |
| LLMs | None in v1 (ADR-0015) | Dependency review |

The air-gapped variant (§7.2) is the same picture with the optional box empty and with local accounts for login.

---

## 7. Deployment views

Four supported shapes. All use the same binaries.

| View | For | Status in v1 | Components |
|---|---|---|---|
| 7.1 Single host, Compose | Default team install | **Must** (F-070) | lp-server, lp-analyzer, PostgreSQL, CAS on a local volume |
| 7.2 Air-gapped offline bundle | Sites with no internet | **Must** (F-070, FR-083) | Same as 7.1, installed from a signed bundle |
| 7.3 Kubernetes / Helm | Customers with a platform team | **Could** (built on first customer demand; ASSUMPTION that pilots do not need it) | Same images; analyzer with deny-all NetworkPolicy |
| 7.4 CLI-only laptop mode | Concierge pilots (v0.5), field service, CI | **Must** for v0.5 (F-072) | `logicproof` binary, local folder store, local key file |

### 7.1 Single host with Docker or Podman Compose

```mermaid
flowchart TB
  subgraph HostOS["Linux host (reference server)"]
    subgraph netfront["network: lp-front (published port 443)"]
      S["lp-server<br/>non-root, read-only rootfs<br/>TLS (customer cert or generated)"]
    end
    subgraph netback["network: lp-back (internal: true)"]
      P[("postgres:18<br/>volume: pgdata")]
    end
    A["lp-analyzer<br/>network_mode: none<br/>read-only rootfs, cap_drop: ALL,<br/>mem_limit, pids_limit"]
    V1[("volume: cas")]
    V2[("volume: spool")]
    V3[("volume: keys (ro for lp-server)")]
    S --- P
    S --- V1
    S --- V2
    A --- V2
    S --- V3
  end
  U["Browsers / CLI on LAN"] -->|"443/tcp"| S
```

- **Runtime:** Docker Engine with Compose v2, or Podman with a Compose provider. The tested matrix is fixed at M8 (ASSUMPTION: rootless Podman on RHEL 9 is the most common target in German machine builders' IT; confirm in interviews, Q-C13).
- **TLS** is terminated by `lp-server` (rustls). The admin provides a certificate, or the installer generates a self-signed one and prints its fingerprint.
- **No reverse proxy is bundled.** Fewer moving parts. Customers may put their own in front.
- **Backups:** `logicproof-admin backup` writes a PostgreSQL dump, a CAS manifest and the CAS delta to a target folder; `restore` replays and then runs full verification (FR-084, §15.4).
- **Sizing:** the reference server (§2.3). One analyzer replica with N parallel jobs (default 2); memory limit per job derived from NFR-003 (8 GB).

### 7.2 Air-gapped offline bundle

Bundle file: `logicproof-<version>-<arch>.tar` (one per architecture; x86-64 first).

| Content | Purpose |
|---|---|
| OCI image archives for lp-server, lp-analyzer, PostgreSQL (official image re-packed unchanged) | Load without a registry |
| `compose.yaml`, `.env.template`, `install.sh` (POSIX sh) | Install and configure |
| `logicproof` static CLI binary (Linux, Windows) | Verify the bundle, verify evidence packs, laptop mode |
| `SBOM/` (CycloneDX per image and for the CLI) | CRA (§20) |
| `bundle.manifest.json` + `bundle.dsse.json` | SHA-256 of every file, signed with the LogicProof release key (Ed25519) |
| `docs/` (admin guide, user guide, known limitations, release notes, security advisories) in EN and DE, PDF + HTML | Offline documentation |
| `previous-versions/` index (optional media) | Old analyzer images for re-running archived records (NFR-011) |

**Install flow (target < 30 min, FR-083):**
1. Copy the bundle to the host; run `logicproof bundle verify logicproof-<v>.tar --key <release-root.pub>`. The release root public key fingerprint is printed in the contract, the admin guide and on our website, so the admin can compare it out of band.
2. `install.sh` loads images (`docker load` / `podman load`), generates secrets (database password, session key, instance signing key or a CSR for the customer PKI), writes `.env`, starts the stack, runs database migrations and creates the first admin.
3. The installer runs a self-test: analyse the bundled synthetic sample project, verify the output hash against the value shipped in the bundle, verify the audit chain.

**Updates** use the same bundle format (§20.3). The installer refuses a bundle whose signature or hashes fail, and refuses downgrades unless the admin passes an explicit flag that is logged.

### 7.3 Optional Kubernetes / Helm

```mermaid
flowchart TB
  subgraph NS["namespace: logicproof"]
    ING["Ingress / Service (customer-managed TLS)"]
    SRVD["Deployment lp-server (replicas: 1 in v1)"]
    ANAD["Deployment lp-analyzer<br/>NetworkPolicy: deny all ingress and egress"]
    PGS[("PostgreSQL: customer-managed<br/>or StatefulSet")]
    SP[("PVC spool (ReadWriteMany)")]
    CS[("CAS: PVC or customer S3-compatible store")]
    SEC["Secret: signing key or PKCS#12 from customer PKI"]
    ING --> SRVD
    SRVD --> PGS
    SRVD --> CS
    SRVD --- SP
    ANAD --- SP
    SRVD --- SEC
  end
```

- `lp-server` stays at **one replica in v1**: the audit-log hash chain has a single writer (§12.4). High availability is a v1.x topic.
- The analyzer's isolation depends on the cluster's CNI enforcing NetworkPolicy. The chart refuses to install if the admin has not confirmed this (`values.yaml: networkPolicy.enforced: true`).
- The spool needs a `ReadWriteMany` volume. If none exists, the chart can run the analyzer in the same pod as a second container, **with a documented weaker isolation** (shared network namespace). We recommend against this.
- The chart and images are part of the signed bundle; the chart pulls from a registry the customer controls.

### 7.4 CLI-only laptop mode (concierge pilots, field service, CI)

```mermaid
flowchart LR
  E["Export folder on the<br/>customer laptop"] --> C["logicproof CLI<br/>(analysis in-process)"]
  C --> W[(".logicproof/ workspace<br/>local CAS, results")]
  C --> R["report.html, record.json,<br/>record.dsse.json, SARIF"]
  K["local key file<br/>(Ed25519, passphrase)"] --> C
  R --> V["logicproof verify<br/>(anyone, offline)"]
```

- One binary, no installer, no admin rights, no network. Windows x86-64 and Linux x86-64 in v0.5; macOS and aarch64 later (ASSUMPTION: not needed by pilots).
- Commands (FR-072, FR-080): `analyze`, `diff --impact`, `report`, `verify`, `sf import`, `map suggest`, `record new`. Exit codes 0 / 1 / 2 as FR-080.
- The CLI parses untrusted input in-process. This is acceptable in laptop mode because the user runs it on their own exports on their own machine, but the same hardened parsers and limits apply. Optional OS sandboxing of a child process (Linux Landlock/seccomp; Windows job objects) is a v1.x spike, not a v0.5 requirement (ASSUMPTION).
- Laptop results can be pushed later to a server (`logicproof push`), where the server re-runs the analysis in the analyzer and compares output hashes. A mismatch is a blocking finding.

---

## 8. Ingestion path

### 8.1 Order of input channels

| Order | Channel | Formats | Release | Notes |
|---|---|---|---|---|
| 1 | **User upload** of a ZIP or folder (web or CLI) | SimaticML from a VCI workspace or the customer's existing Openness tooling; SIMATIC SD (`.s7dcl` + `.s7res`) from a VCI workspace or Git | v0.5 | Zero-install path; no Openness by us (F-001, F-002) |
| 2 | **Vendor evidence capture** (form + file upload) | Typed collective F-signature, safety printout PDF, vendor compare result (manual list, CSV, or PDF + typed list) | v0.5 | F-007, FR-009, FR-010; PDFs are stored and hashed, never parsed for content in v1 |
| 3 | **SF register and validation plan** | CSV/XLSX from the LogicProof template | v0.5 | F-020, F-023; XLSX reading library chosen at intake (licence check) |
| 4 | **Git import** (two refs) | SD or SimaticML in a VCI/Git layout | v1 (Should) | `lp-server` fetches into the CAS from the one configured host; the analyzer never touches the network (FR-007) |
| 5 | **Rockwell L5X** | Full project or l5xplode layout | v1, last (M3) | ADR-0001 order |
| 6 | **Siemens export agent** | SimaticML + SD + per-block F-signature ("first indication") + manifest | v1, **only after L-02** | ADR-0016 |
| 7 | As-found import | Export and/or typed signature reading and/or log extract | v1 (Should) | F-060 |

### 8.2 Ingestion sequence

```mermaid
sequenceDiagram
  autonumber
  actor U as Controls engineer
  participant S as lp-server
  participant C as CAS
  participant Q as Spool
  participant A as lp-analyzer
  U->>S: POST /api/v1/projects/{p}/uploads (stream, size-limited)
  S->>C: stream bytes, compute SHA-256, store blob
  S-->>U: 201 upload {sha256, size}
  U->>S: POST /api/v1/projects/{p}/snapshots {upload, kind: baseline|candidate}
  S->>Q: job "ingest" {upload hash, tool/catalogue versions}
  A->>Q: claim job
  A->>A: unpack with limits, hash each file, detect format by content + namespace URI
  A->>A: parse, lower to IR, build inventory + parse errors
  A->>Q: result: inventory, per-file hashes, IR objects, errors
  S->>Q: read result, re-hash objects, validate schema
  S->>C: store IR + result objects
  S->>S: snapshot ID = H(snapshot, sorted (path, file hash) list), domain-separated per ADR-0005 (FR-008)
  S->>S: audit entry "snapshot created"
  S-->>U: inventory: blocks, languages, F-blocks, KHP blocks, parse errors (none skipped)
```

**Format detection** reads the first bytes and the root element and namespace URIs, never the file extension alone. A file that matches no handler is listed as "unsupported" with a reason (FR-001: none is skipped silently).

**Snapshot identity** (FR-008): snapshot ID = domain-separated SHA-256 (`IR_SPEC.md` IR-33, kind `snapshot`) of the canonical JSON list of `(normalised relative path, file SHA-256)` sorted by path. Path normalisation rules (separator, Unicode form, case) are defined in IR_SPEC.md.

### 8.3 Export agent (later, gated by L-02)

Covered in ADR-0016. Architecture constraints, fixed now so nothing else depends on the agent:
- It writes the **same folder layout** a user export produces, plus `agent-manifest.json` (TIA version, agent version, export time, method, per-block signature values labelled "first indication (read via Openness)", FR-005).
- It is read-only. A test checks that it calls only APIs from an allowlist (FR-004, NFR-023).
- The server treats agent output as an ordinary upload; the agent never talks to the server directly in v1 (no network listener on the engineering PC, no credentials on it).

---

## 9. Parsing layer and XML hardening

### 9.1 Threats handled at this layer

From NFR-020, research/08 "Parser edge cases" and THREAT_MODEL.md: XXE (external entities, external DTD), entity expansion ("billion laughs", quadratic blow-up), huge files, deep nesting, huge attributes or text nodes, attribute floods, zip bombs, path traversal and symlinks in archives, malformed UTF-8, BOMs, corrupted namespace URIs, duplicate UIds, YAML alias bombs in `.s7res`.

### 9.2 `lp-xml`: hardened streaming reader

Built on **quick-xml** (MIT; pull reader, "almost zero-copy", high performance per its README). ADR-0004 explains the choice over roxmltree and xml-rs.

| Setting | Value (default; configurable per install within bounds) | Reason |
|---|---|---|
| DOCTYPE | **Rejected.** Any `<!DOCTYPE` event aborts the file with "DTD not allowed" | No vendor format we support needs a DTD (none observed in 117 samples, research/08); fail closed removes XXE and entity expansion completely |
| Entities | Only the five predefined XML entities and numeric character references. Any other `&name;` is an error | No custom entity resolver is ever installed |
| External resources | Never fetched. The reader has no I/O except the input byte slice/stream | XXE |
| Max file size | 256 MiB per XML file (ASSUMPTION; large L5X full-project files are the driver; tune after S-09) | Memory bound |
| Max element depth | 256 | Stack and memory |
| Max attributes per element | 256 | Attribute floods |
| Max attribute value / text node length | 16 MiB | Large `EncodedData` blobs fit; nothing larger |
| Max total elements per file | 50 million | CPU bound |
| Encoding | UTF-8 only, BOM accepted and stripped; invalid UTF-8 is an error | research/08 edge case 1 |
| Namespace URIs | Must match a known pattern exactly; whitespace or line breaks inside a URI → "corrupted file" error | research/08 edge case 3: reject, do not guess |
| Positions | Byte offset per event from the reader; line/column computed from a line-start index built in one pass | Exact `SourceLoc` (FR-011) without a DOM |
| Duplicate `UId` in one network | Error for that network ("fail closed"), network marked unparsed, affected SFs become unknown | research/08 edge case 8; NFR-040 |

Format frontends consume `lp-xml` events through small typed "pull" helpers (expect element X, read attributes Y). They do not build a full DOM. For SimaticML, one block per file keeps memory small. For L5X full-project files, the frontend streams program by program.

### 9.3 Archives and other text formats

| Input | Control |
|---|---|
| ZIP | Max entries (100,000), max total uncompressed size (4 GiB), max ratio per entry (100:1), no absolute paths, no `..`, no symlinks, no device files, names must be valid UTF-8; extraction happens only inside the analyzer job directory |
| Folders (CLI) | Symlinks are not followed; same size limits |
| `.s7res` YAML | Library chosen at intake (candidates must pass licence check); anchors and aliases rejected; 16 MiB limit; XML `<root />` variant tolerated (research/08 §2) |
| `.s7dcl`, SCL/ST text | Own lexer and parser (ADR-0003); max token count and nesting depth; errors recovered locally and reported |
| CSV/XLSX templates | Parsed in the analyzer, not the server; formula cells read as values only; cell count limits |

### 9.4 Fuzzing and malicious-file suite

- `cargo-fuzz` targets for `lp-xml`, `lp-simaticml`, `lp-sd`, `lp-st`, `lp-l5x`, ZIP intake and YAML intake. cargo-fuzz uses libFuzzer and needs nightly Rust; it runs on Linux x86-64/aarch64 only (cargo-fuzz README). Fuzzing therefore runs in the Linux CI jobs.
- A committed **malicious-file set** (XXE, billion laughs, quadratic blow-up, zip bomb, path traversal, deep nesting, huge attribute, bad UTF-8, corrupted namespace) must produce clean errors, never a crash or hang (NFR-020).
- Target: ≥ 0.5 h crash-free per parser per release, growing over time (PRD §10.1).

---

## 10. IR pipeline

The detailed IR is specified in `docs/architecture/IR_SPEC.md`. This section fixes the architecture-level shape, consistent with the research/08 IR sketch and research/03 "Recommended technical approach" §A.

```mermaid
flowchart LR
  F["Format model<br/>(per frontend)"] --> G["Graph form<br/>operand / instruction nodes,<br/>named pins, hyperedge wires"]
  F --> T["ST/SCL CST → AST"]
  G -->|"fold in network order"| E["Guarded equations<br/>per network"]
  T -->|"lower"| CFG["CFG of guarded assignments"]
  E & CFG --> U["LPIR Unit<br/>(POU/type/data) + SourceLoc"]
  U --> L["Link: symbols, types,<br/>instance tree, tasks/OBs,<br/>call graph, F-runtime groups"]
  L --> P["Project model<br/>(LPIR Project)"]
  P --> H["Canonical JSON per unit<br/>+ unit hash"]
```

**Layers** (research/03 §A1):
1. **Project model:** configuration → CPUs/resources → tasks/OBs (type, priority, period, event) → program instances → POU calls; symbol table (globals, DB/UDT members, Rockwell tags, aliases, I/O addresses, retain flags, safety flags).
2. **POU body IR:** a CFG of guarded assignments; expressions as hash-consed DAGs.
3. **Provenance:** every node carries `SourceLoc { file_sha256, format, unit, network_ordinal, vendor_key (UId | FBD ID | localId | rung number), line, col }` (research/08 IR sketch).

**One graph form for all ladder/FBD sources** (research/08 "Implications" 1): FlgNet maps 1:1; SD rungs and L5X neutral text are parsed into the same graph via series/branch construction. Equations and slices come from the graph, not from per-format code.

**SCL from SimaticML** is rebuilt from the `StructuredText` token stream into text, then parsed by the same `lp-st` frontend used for SD and L5X ST, with a token-to-UId map for traceability (research/08 "Implications" 3).

**Opaque units** (know-how-protected blocks, `EncodedData` AOIs, STL and GRAPH in v1, unknown instructions) are units with a declared interface and conservative dataflow: all outputs depend on all inputs plus hidden state (FR-013, FR-014, FR-016). They carry an `opacity` reason that flows into the coverage report.

**Identity.** Node IDs are derived from `(unit qualified name, network ordinal, vendor key)` or a structural path, never from memory addresses or random values. Unit hash = `H(unit.sem, …)`, the domain-separated SHA-256 of the unit's semantic canonical form (ADR-0005; IR_SPEC §11), excluding provenance fields that are noise for comparison (`DocumentInfo`, `Created`, XML `ID`s, whitespace), which are kept separately (research/08 "Implications" 6).

**Instruction catalogue** (`lp-catalog`) is data, not code: one reviewed file per vendor family mapping vendor names (SimaticML `Part Name`, SD names, Logix mnemonics) to normalised ops with pin directions, Boolean semantics, state pins and a safety-op flag. Its version is part of the rule-set version (FR-015).

---

## 11. Analysis engine

Semantics are specified in `docs/architecture/ANALYSIS_SPEC.md`. The architecture fixes the pipeline, the data structures and the invariants.

```mermaid
flowchart TB
  M["Project model (old)"]
  N["Project model (new)"]
  M --> B1["Safety boundary (old)"]
  N --> B2["Safety boundary (new)"]
  B1 --> G1["ScanDG (old)"]
  B2 --> G2["ScanDG (new)"]
  MAP["Confirmed SF mapping<br/>(versioned)"] --> S1 & S2
  G1 --> S1["Backward slices per SF (old)"]
  G2 --> S2["Backward slices per SF (new)"]
  M & N --> D["Diff: normalise → match → change set"]
  D --> SEEDS["Change seeds"]
  SEEDS & S1 & S2 --> I["Impact: verdict per SF<br/>affected / not affected / unknown"]
  I --> P["Evidence paths<br/>(shortest witness, labelled hops)"]
  I --> UBA["Unchanged-but-affected elements"]
  VC["Vendor compare result"] --> R["Reconciliation (FR-040)"]
  D --> R
  VP["Validation plan"] --> SC["Revalidation scope<br/>+ reasons for tests not suggested"]
  I --> SC
  G2 --> RU["Rule checks (Should)"]
  I & SC & R & RU & COV["Coverage report"] --> OUT["Result document<br/>+ analysis output hash"]
```

| Stage | What it computes | Invariant |
|---|---|---|
| Safety boundary | F-blocks (`F_LAD`/`F_FBD`, `S7_Safety`), F-I/O, F-runtime groups, standard tags read by the safety program | Rule-based only; each classification names the rule that produced it |
| ScanDG | Nodes: statements, instruction instances, variable versions at scan boundaries. Edges: intra-scan data, control, next-scan, cross-task, I/O | Every persistent variable gets next-scan edges; cross-task edges assume preemption unless a vendor model proves otherwise (PRD L3) |
| Slices | Backward reachability closure from each SF's safety outputs to a fixpoint; forward slice from change seeds | Sound up to IR coverage; widened nodes are marked |
| Feeders (F-031) | Upstream writers in standard code of every standard tag read by the safety program; externally writable tags flagged | "External write path" flag shows its source (vendor attribute, user list) |
| Diff | Two levels: structural match on normalised IR (identity → signature → similarity), then optional Boolean semantic class (Should) | Layout/UId/wire-order-only differences give zero changes (FR-032) |
| Impact | Affected if a seed is in the SF's slice in old or new version; unknown if the slice contains a widened construct whose inputs changed | Unknown is never "not affected" (FR-035) |
| Evidence path | Shortest path in the ScanDG from seed to safety output, each hop labelled (same scan / next scan / other task / via instance X) with source links | At least one path per affected SF (FR-036) |
| Revalidation scope | Tests linked to affected or unknown SFs; reason for each test not suggested; wiring-test hint for changed I/O addresses | Suggestions only; the engineer's final scope is stored separately (FR-038) |
| Vendor-compare reconciliation | Element-wise comparison of vendor list vs LogicProof list | Any difference is a blocking finding; a vendor-listed change we missed is logged as a P0 product defect (FR-040) |
| Coverage report | Per block and per SF: precise share, widened constructs, opaque blocks, effect on verdicts | Always present in every result (FR-017) |

**Failure semantics (NFR-040).** If any stage fails for part of the project (parse error, unsupported version, resource limit), the analysis still completes for the rest, and every SF whose slice could touch the failed part becomes **unknown** with the reason. A result is never presented as complete when it is not.

**Mapping suggestions (F-022)** are deterministic rules in `lp-safety` (name similarity with a fixed algorithm, comments, addresses, F-I/O channels). Each suggestion carries a rule ID, a confidence class and a rationale string. They are inputs to a human decision and are not used in analysis until confirmed (FR-022).

---

## 12. Evidence service

The evidence service lives in `lp-server` (it holds the keys) and in the shared crate `lp-evidence` (so the CLI and any verifier use the same logic). Formats are in ADR-0009 and ADR-0010; the pack contents are PRD §8.

### 12.1 Content-addressed store

- Key = SHA-256 of the **uncompressed canonical bytes** (for JSON documents) or the raw bytes (for input files). Stored objects may be zstd-compressed at rest; compression never changes the key.
- Write path: write to a temporary file, `fsync`, rename into `objects/ab/cdef…`, `fsync` the directory. Database rows reference an object only after it is durable (NFR-041).
- Objects are immutable. Deletion only by the retention procedure (§12.4), never by garbage collection of referenced objects. Unreferenced temporary uploads are removed after 7 days (configurable).
- Backends: local filesystem (default) or a customer-provided S3-compatible endpoint, via the Apache Arrow `object_store` crate, which supports local filesystem, in-memory and S3 backends (docs.rs). We **do not ship MinIO**: its repository was archived on 2026-04-25, the community edition is source-only, and it is AGPL-3.0 (github.com/minio/minio). ADR-0007.

### 12.2 Analysis manifest and output hash (F-039, EP-13)

Every analysis run produces:
- `result.json`: canonical JSON of the analysis result. It contains **no wall-clock time, host name, user name, path on disk or duration**;
- **analysis output hash** = domain-separated SHA-256 of `result.json` (`IR_SPEC.md` IR-33, kind `analysis`); file hashes in packs and CAS keys stay plain SHA-256 so they can be checked with `sha256sum` (ADR-0005);
- `run.json`: the run envelope: input snapshot IDs, tool version and build ID, rule-set and catalogue versions, configuration hash, output hash, plus non-hashed metadata (start/end time, host, duration);
- an **in-toto Statement v1** for the run (`_type: https://in-toto.io/Statement/v1`; `subject` = input artefacts and `result.json` with `sha256` digests; `predicateType` = our analysis-run predicate URI; `predicate` = `run.json` minus host-specific fields), wrapped in a **DSSE envelope** and signed.

### 12.3 Signing

```mermaid
flowchart LR
  subgraph Keys["Key sources (customer-managed)"]
    KF["Encrypted key file<br/>(Ed25519, PKCS#8)"]
    PKI["Customer PKI:<br/>X.509 cert for the instance key<br/>(Ed25519, or ECDSA P-256 if the CA lacks Ed25519)"]
    HSM["PKCS#11 HSM (later)"]
  end
  ST["in-toto Statement<br/>(canonical JSON)"] --> PAE["DSSE PAE(payloadType, payload)"]
  PAE --> SIG["sign with instance key"]
  Keys --> SIG
  SIG --> ENV["DSSE envelope<br/>{payload, payloadType, signatures[{keyid, sig}]}"]
  ENV --> PACK["evidence pack"]
  CERT["public key / cert chain<br/>(included in pack)"] --> PACK
```

- **Fully offline.** No Sigstore transparency log, no online CA, no timestamp service by default. An RFC 3161 timestamp from a customer-run TSA is an optional add-on (ASSUMPTION: few customers have one).
- **Key types:** Ed25519 by default (`ed25519-dalek`, BSD-3-Clause; strict verification available). ECDSA P-256 is supported for customer CAs that cannot issue Ed25519 certificates (ASSUMPTION; to confirm per pilot).
- **Key ID** = SHA-256 of the public key (SubjectPublicKeyInfo DER). Old public keys and certificates stay in the key registry forever, so rotation keeps old signatures verifiable (NFR-025).
- **Approval statements** (FR-053) are signed by the instance key and bind the approver's pseudonymous person ID (as authenticated, after re-authentication), role, policy in force, reason, time and the record hash. Names are resolved from the identity register when a pack is rendered (see §12.4 and `docs/security/PRIVACY_AND_DATA_FLOW.md` PD-1). They are server attestations of an authenticated human act, not personal signatures. Personal signing with smart cards is a v1.x option.

### 12.4 Hash-chained append-only audit log

Details in ADR-0010.

- Table `audit_log(seq bigint, ts timestamptz, actor_id, action, object_type, object_hash, details_json, prev_hash, entry_hash)`.
- **Pseudonymous actors:** `actor_id` is a stable random person ID, not a name. A separate **identity register** maps person ID → name, role history and organisation, with its own retention rules, so GDPR requests can be handled without breaking the chain (`docs/security/PRIVACY_AND_DATA_FLOW.md` PD-1, PD-4; legal basis open: L-31, L-32). No IP addresses or device data in the audit log. Rendered packs show names or roles + pseudonyms per customer policy (PV-Q2).
- `entry_hash = H(audit.entry, canonical JSON of all fields except entry_hash)` (domain-separated, ADR-0005; IR_SPEC §11), and `prev_hash` = the previous `entry_hash`. Entry 0 is a genesis entry with the instance key ID.
- **Single writer:** appends happen inside the same database transaction as the state change, serialised with a transaction-level advisory lock, so `seq` is gap-free and the chain is linear.
- **Append-only in the database:** the application role has `INSERT` and `SELECT` only on this table; a trigger rejects `UPDATE`, `DELETE` and `TRUNCATE`; schema changes run under a separate migration role.
- **Checkpoints:** every N entries (default 1,000), daily and at every release, the server signs `(seq, entry_hash, time)` as a DSSE envelope and writes it to the CAS (instance key by default; a separate checkpoint key is supported, ADR-0010). Checkpoints can be exported and anchored outside the system (printed, e-mailed by the admin, committed to the customer's Git, or timestamped by a customer TSA). This makes a full rewrite of the database detectable by comparing with an external anchor.
- **Retention:** minimum 5 years enforced; default 10 years (NFR-050). Records younger than the retention period cannot be deleted (FR-066). Archiving old segments to WORM storage (for example S3 Object Lock, if the customer has it) is a documented admin procedure that is itself logged (analogue of GS-IFA-M25 T43/T44).
- **Verification:** `logicproof admin verify-audit` and the J6 UI walk the chain and checkpoints and name the first broken entry (FR-065). It runs at start-up, after restore, daily and on demand (ADR-0010).

### 12.5 Evidence pack layout

```
pack-<id>/
  manifest.json           # every element: path, sha256, media type, EP-ID; canonical JSON
  manifest.dsse.json      # DSSE envelope over an in-toto Statement whose subjects are all elements
  statements/             # analysis-run, approval, release statements (DSSE)
  elements/
    EP-01-header.json  EP-02-inputs.json ... EP-15-anchor.json
  human/
    record.en.html  record.en.pdf   (or .de)
  keys/
    instance-key.pub.pem  chain.pem (if customer PKI)
  VERIFY.md               # plain-language verification steps (sha256sum + any Ed25519 tool)
```

- JSON schemas for every element are published in `schemas/evidence/` (NFR-051).
- `logicproof verify <pack>` checks every hash, every signature, schema versions and the log anchor, offline, and names the first failing element (FR-063).
- The pack is verifiable **without LogicProof**: `VERIFY.md` explains the hash list and the DSSE pre-authentication encoding (`"DSSEv1" SP LEN(type) SP type SP LEN(body) SP body`, per the DSSE protocol) so a third party can verify with standard tools.

### 12.6 Human-readable exports

- **HTML:** one self-contained file per record (inline CSS and SVG, no JavaScript required, no external fonts), readable in any browser for the 10-year retention period.
- **PDF:** generated with **Typst** (Apache-2.0), which can emit PDF/A (1b to 4e) and PDF/UA-1 (Typst docs). PDF/A-2b is the default target; PDF/A-3 (embedding the signed JSON inside the PDF) is evaluated in spike S-10. ADR-0020.
- LAD/FBD diagrams come from `lp-render` as SVG, the same SVG the web UI shows, so the PDF and the screen agree.
- PDFs and HTML are **renderings**: they are hashed and listed in the manifest after rendering, but they are **not** part of the analysis output hash. Their byte-level reproducibility is a goal (spike S-10), not a requirement.

---

## 13. API, web app and CLI

### 13.1 API

- REST + JSON over HTTPS at `/api/v1/`. Major version in the path; additive changes only within v1.
- **OpenAPI 3.1** document generated from the Rust handler types, committed as `schemas/openapi/v1.json`, and checked in CI for breaking changes (tool chosen in Phase 3). The TypeScript client for the web app is generated from it.
- Long operations are **jobs**: `POST` returns `202` with a job resource; clients poll or subscribe to Server-Sent Events for progress.
- Uploads are streamed, size-limited and idempotent (client-supplied idempotency key).
- Error format: RFC 9457 problem details with stable error codes and Fluent message IDs (EN/DE).
- Main resources: `projects`, `uploads`, `snapshots`, `analyses`, `sf-registers`, `mappings`, `validation-plans`, `change-records`, `findings`, `dispositions`, `approvals`, `releases`, `serials`, `reconciliations`, `evidence-packs`, `audit`, `users`, `roles`, `settings`, `keys`.
- The API never returns customer code to roles without read permission on the project, and every download is an audit entry.

### 13.2 Web app

- React + TypeScript SPA built with Vite, served by `lp-server` from the same origin (ADR-0008). No server-side rendering, no Node.js at runtime.
- TanStack Router and TanStack Query (MIT); shadcn/ui components with Base UI primitives (MIT; Base UI is shadcn/ui's default since July 2026) and Tailwind; design tokens from `docs/product/DESIGN_SYSTEM.md`.
- **Graph views:** React Flow (`@xyflow/react`, MIT) with **dagre** layout (MIT). ELK (`elkjs`) gives better layered layouts but is **EPL-2.0**, which needs owner + counsel approval under POLICIES §2.2; new legal question L-37.
- **SCL diff:** CodeMirror 6 merge view (`@codemirror/merge`, MIT), chosen over Monaco (MIT) because CodeMirror documents screen-reader and keyboard-only support and works on mobile, while Monaco's README says it is not supported in mobile browsers and needs web workers. Both are permissive.
- **LAD/FBD diff:** server-rendered SVG from `lp-render` with interactive overlays; changed elements marked by shape and text label, not colour alone (FR-051, NFR-060). Every graph has a table alternative (FR-055).
- Accessibility target WCAG 2.2 AA (NFR-060); i18n via Fluent (ADR-0017).

### 13.3 CLI

`logicproof` (one binary) has two modes:
- **Local (laptop) mode:** full analysis in-process, workspace folder, local key (§7.4).
- **Client mode:** `logicproof --server https://… push|fetch|status` with a scoped API token (cannot approve or release).

Outputs: JSON (canonical), SARIF 2.1.0 for CI tools, HTML report. Exit codes per FR-080.

---

## 14. Authentication, RBAC and four-eyes approval

Details in ADR-0011.

| Topic | Design |
|---|---|
| Local accounts | Always available (air-gapped sites, FR-081). Passwords hashed with Argon2id; lockout and rate limiting; optional TOTP second factor (v1.x) |
| OIDC | Authorization-code flow against the customer IdP (Entra ID, AD FS, Keycloak, …) using the `openidconnect` crate (MIT). Group claims map to roles per project |
| SAML | **Not native in v1.** Customers with SAML-only IdPs use an OIDC broker they run (for example Keycloak, Apache-2.0) or AD FS's OIDC support. Native SAML is reconsidered in v1.x if pilots need it (F-071 lists SAML as Should) |
| Sessions | Server-side sessions, `HttpOnly`, `Secure`, `SameSite=Strict` cookies; CSRF token on state-changing requests; idle timeout 30 min, absolute 12 h (configurable) |
| API tokens | For CLI/CI; scoped to projects and permissions; can never approve, release or administer |
| Roles (FR-081) | Viewer, Author, Safety reviewer, Safety approver, Release manager, Auditor, Admin. Assigned per project; Admin is global and **cannot review or approve** by default (ADR-0011) |
| Four-eyes (FR-053) | Policy engine checks at approval time: approver holds "Safety approver"; approver ≠ author; approver ≠ reviewer (an Admin switch may allow reviewer = approver, FR-053; ADR-0011); re-authentication within the last 5 minutes (password, or OIDC with `max_age`/`prompt=login`); a reason is entered. The active policy is printed in every record |
| Stale approvals (FR-054) | An approval is valid only while `record_hash` at approval time equals the current `record_hash`. The record hash composition is defined in ADR-0011 (input snapshots, mapping, validation plan, rule-set and catalogue versions, tool version, analysis output hash, dispositions, final revalidation scope, classification answers, active four-eyes policy). Any change invalidates approvals and returns the status to `In review`, with a logged reason |
| Break-glass | A local emergency admin account, disabled by default, whose every use is logged and flagged on the audit view |

```mermaid
stateDiagram-v2
  [*] --> Draft
  Draft --> InReview: submit (all findings dispositioned, vendor-compare differences explained)
  InReview --> Draft: reviewer requests changes
  InReview --> ImpactApproved: approver (four-eyes, re-auth, reason), signed approval bound to record hash
  ImpactApproved --> InReview: any input, mapping, plan, rule-set or disposition change (approvals invalidated, logged)
  ImpactApproved --> TestsRecorded: test-result references attached
  TestsRecorded --> InReview: input change
  TestsRecorded --> Released: included in a release (J5)
  Released --> [*]
```

---

## 15. Persistence

### 15.1 PostgreSQL

- **Version:** PostgreSQL 18 as the baseline (supported until November 2030); 17 and 19 also supported (postgresql.org versioning page). PostgreSQL License (permissive).
- **Access:** `sqlx` (MIT/Apache-2.0) with compile-time-checked SQL and cached query metadata for offline builds.
- **Migrations:** forward-only, numbered, tested against a backup of the previous version's schema in CI.
- **Main tables** (indicative): `users`, `role_assignments`, `projects`, `artefacts` (sha256, size, media type), `snapshots`, `snapshot_files`, `analyses` (inputs, versions, output hash, status), `sf_registers` + `sf_register_versions`, `mappings` + `mapping_versions`, `validation_plans`, `change_records`, `findings` (index rows derived from CAS result documents), `dispositions`, `approvals`, `releases`, `serial_assignments`, `reconciliations`, `evidence_packs`, `audit_log`, `audit_checkpoints`, `keys` (public parts only), `settings`.
- **Rule:** large or hashed documents live in the CAS; PostgreSQL holds references and query indexes. Any index row can be rebuilt from CAS documents.

### 15.2 Object storage

Filesystem CAS by default; optional customer S3-compatible endpoint (ADR-0007). Inputs, IR, results, reports, packs and checkpoints are all CAS objects.

### 15.3 Data retention

| Data | Default retention | Minimum |
|---|---|---|
| Audit log, release records, serial mapping, change records, evidence packs | 10 years | 5 years (NFR-050) |
| Programming-logic archive per release (F-057) | 10 years | 5 years |
| Input snapshots referenced by a record or release | Same as the record | Same |
| Unreferenced uploads and analyses | 90 days | — |
| Application logs | 90 days | — |

### 15.4 Backup and restore

`logicproof-admin backup` produces: a PostgreSQL logical dump, the list of CAS objects with hashes, and the CAS objects added since the last backup. Default schedule daily (RPO ≤ 24 h, NFR-042). `restore` loads, then runs `verify-all` (every CAS hash, every audit-chain link and checkpoint, every pack signature) before the system accepts logins (FR-084).

---

## 16. Observability (local only, opt-in)

- **Logs:** structured JSON logs (Rust `tracing`) to stdout, collected by the container runtime. Logging policy in §6.1: no customer code, no tag names at INFO+, no secrets.
- **Health:** `GET /healthz` (process up), `GET /readyz` (database, CAS, spool, analyzer heartbeat). The analyzer writes a heartbeat file to the spool; it has no HTTP port.
- **Metrics and traces:** OpenTelemetry via OTLP, **disabled by default**. The admin may enable export to a collector **on their own network** by setting its address. There is no default endpoint and no vendor endpoint. OpenTelemetry Rust (Apache-2.0) lists logs and metrics as stable and traces as beta (repo README), so we instrument with `tracing` and treat OTel export as a thin, replaceable layer.
- **Admin dashboard** inside the app: job queue, analysis durations, storage use, last backup, last audit verification. This is the main observability tool for small sites without a monitoring stack.
- **Usage metrics** for the business (PRD §10.2) come only from reports a customer chooses to export and share.

---

## 17. Determinism strategy

Goal: same inputs + same tool version + same rule-set/catalogue version → byte-identical `result.json` and identical output hash, 100 runs, Linux and Windows (FR-042, NFR-010–NFR-012).

| Source of non-determinism | Countermeasure |
|---|---|
| Hash-map iteration order | Output-path crates use `BTreeMap`/`BTreeSet` or sort before emitting; `HashMap`/`HashSet` banned in those crates via clippy `disallowed-types` |
| Parallelism | Parallel stages (parsing per file, slicing per SF) collect into vectors that are sorted by a total-order key before use; no "first finished wins" |
| Floating point | No JSON floats in hashed content; REAL values as bit-pattern strings, TIME as integer nanoseconds (`IR_SPEC.md` IR-30). Percentages are integer basis points; ratios as integer pairs. A lint denies float types in `lp-canon`-serialised structs |
| Time, host, environment | Pure analysis functions get no clock, no env, no filesystem paths; clippy `disallowed-methods` bans `SystemTime::now`, `std::env::*` and similar in core crates. Time lives only in the non-hashed part of `run.json` |
| Random IDs | IDs are content- or path-derived. No UUIDv4 inside analysis results (UUIDs are allowed for workflow objects in PostgreSQL, which are not part of the output hash) |
| Serialisation | RFC 8785 JSON Canonicalization Scheme: no whitespace, properties sorted by UTF-16 code units, ECMAScript number form (RFC 8785). Integer-only numbers sidestep float formatting |
| Unicode | Source bytes are hashed raw; identifiers keep their original form; comparison rules (case-insensitive for L5X) are explicit functions with a fixed definition, not locale-dependent |
| Path separators and file order | Relative paths normalised to `/`; inputs processed in sorted order |
| Tool version | `rust-toolchain.toml` pins the compiler; `Cargo.lock` committed; build ID embedded; results name tool version, build ID, rule-set and catalogue versions |
| Rule-set and catalogue changes | Versioned data files with their own hashes; any change bumps the version (FR-015) |
| Translations | Results hold codes and parameters, not sentences. Rendering into EN/DE happens after hashing, so a translation fix never changes an output hash |
| Shortest-path ties | Deterministic tie-break on node ID order |

**Tests:** a CI job runs the full analysis on the synthetic corpus 100 times on Linux and on Windows and compares hashes (FR-042); a property test shuffles input file order and thread counts and expects identical output.

---

## 18. Performance strategy

Targets: NFR-001 (2,000 POUs < 5 min on the reference laptop), NFR-002 (≤ 10 changed blocks against a cached baseline < 30 s), NFR-003 (≤ 8 GB), NFR-004 (UI p95 < 300 ms).

| Lever | Design |
|---|---|
| Incremental computation | `lp-incr` uses **salsa** (MIT/Apache-2.0, "a generic framework for on-demand, incrementalized computation"). Inputs are file blobs keyed by SHA-256. Queries: `parse(file)`, `lower(unit)`, `unit_summary(unit)`, `symbols(project)`, `scandg(project)`, `slice(sf)`. A diff where 10 files changed re-runs only queries whose inputs changed (ADR-0019). **v1 (ADR-0042):** salsa not used; `lp-incr` is a hand-written persistent result cache of whole `diff`/`impact`/analyzer-job results; per-file reuse is the next step (`crates/lp-incr/DESIGN_NOTES.md` IN-11) |
| Persistent memo across restarts | Derived objects are stored in the CAS keyed by `(query, input hashes, tool build ID, catalogue version)`; a new tool build never reuses old derived objects. **v1 (ADR-0042):** own store in the user cache folder (CLI) or `<data_dir>/cache/<project>` (server), keyed by every version incl. the executable's SHA-256; not lp-cas |
| Parallel parsing | Files parsed in parallel (rayon), deterministic merge (§17) |
| Compact graph | ScanDG as compressed adjacency arrays with `u32` node IDs; edge kind in a byte; per-SF backward reachability as a bitset; expected O(SFs × edges) |
| Instance blow-up | Instance tree expanded only where needed; per-FB-type summary edges reused for repeated instances (research/03 §A3). Spike S-03 measures the trade-off |
| Lazy explanation | Shortest paths computed on demand per finding and cached |
| Rendering | SVG rendering per network on demand and cached in the CAS |
| UI | Findings indexed in PostgreSQL; pagination; no analysis on request paths |

**Measurement:** a synthetic project generator (`tools/corpus-gen`, outputs in the corpus repo) produces projects of 200 / 2,000 / 10,000 POUs with realistic structure (shared FBs, many instances, several tasks, an F-runtime group). Nightly benchmarks on the CI benchmark runner record time and peak memory per stage; results go to `docs/STATUS.md` (PRD §10.1). A regression of > 20% fails the nightly job.

**Budget (initial ASSUMPTION, to be checked in S-03):** intake + parse 60 s, link 20 s, ScanDG 30 s, slices for 50 SFs 30 s, rendering on demand. Leaves > 2 min headroom on the 5-minute target.

---

## 19. Versioning and compatibility

| Artefact | Version scheme | Compatibility rule |
|---|---|---|
| Product (`lp-server`, analyzer, CLI) | SemVer `MAJOR.MINOR.PATCH`, one version for all parts | Server and analyzer must be the same version; the CLI talks to servers of the same MAJOR |
| HTTP API | `/api/v1` | Additive changes only within v1; breaking changes need `/api/v2` and a deprecation period of ≥ 1 MINOR release |
| LPIR schema | `lpir/MAJOR.MINOR` | **Internal** in v1. Stored IR carries its schema version. On upgrade, IR is re-derived from raw inputs, never migrated |
| Analysis result schema | `lp-result/MAJOR.MINOR` | Readers accept all MINOR versions of their MAJOR; result documents are archived, not rewritten |
| Evidence pack schema | `lp-pack/MAJOR.MINOR` + JSON Schemas published in `schemas/evidence/` | The verifier supports **every pack version ever released**, for the retention period. Old schemas are never deleted |
| Statement predicate types | URIs with version suffix, e.g. `<base>/analysis-run/v1` (base URI decided when the product domain is registered; ASSUMPTION) | New predicate version = new URI; old ones stay verifiable |
| Rule sets and instruction catalogue | `ruleset/YYYY.N`, catalogue version `YYYY.MM.N` (one version for all vendors, IR-35) with content hash | Printed in every result; part of the record hash, so a change invalidates approvals (FR-054) |
| Database schema | Forward-only migrations | Upgrades run migrations; downgrades restore from backup |

**Re-running archived records (NFR-011):** every release's analyzer image is kept in the customer's offline archive (the bundle's `previous-versions/`). `logicproof admin reproduce <record>` starts the archived analyzer version on the archived inputs and compares output hashes.

---

## 20. CRA-related product engineering

LogicProof is itself a product with digital elements (research/01 A-5; NFR-090). Process documents are written by the security workstream in `docs/security/`; the architecture provides the hooks.

### 20.1 SBOM

- Rust: `cargo-cyclonedx` (Apache-2.0) per binary. Container images and the web bundle: `syft` (Apache-2.0; CycloneDX and SPDX output; scans images and filesystems).
- SBOMs are generated in the release pipeline, signed with the release, shipped inside the offline bundle and listed in the bundle manifest.
- VEX statements for known vulnerabilities that do not affect us: v1.x. (Conflicts with `docs/security/VULNERABILITY_HANDLING.md` VX-1 and `SECURE_DEVELOPMENT.md` §11, which ship VEX in every bundle from M8; founder decision D-11 in `CONSISTENCY_REVIEW.md`.)

### 20.2 Signed releases

- Release artefacts (bundle, CLI binaries, images, SBOMs) are signed with the **LogicProof release key** (Ed25519) using our own DSSE format, so `logicproof bundle verify` uses the same code as evidence verification.
- Container images in the offline bundle are covered by the signed bundle manifest (their archive hashes). For customers who pull images from their own registry (Helm, §7.3), images are additionally signed with **cosign** using a key pair (not keyless), verified offline with `--key` (cosign README). Transparency-log handling for key-mode signatures is detailed in `docs/security/SECURE_DEVELOPMENT.md` §12.2; this answers its open point SD-Q2 together with ADR-0012.
- **Key hierarchy:** an offline **root key** (hardware token, two custodians; ASSUMPTION) signs a **release signing key** with an expiry; the root key fingerprint is printed in the contract and admin guide. Rotation of the release key needs only the root key.
- **Reproducible builds where practical:** pinned toolchains, `SOURCE_DATE_EPOCH`, path remapping, locked dependencies. A second build in CI compares hashes of the CLI binary (goal, not gate, until achieved).
- Windows binaries (CLI, later the agent) are also Authenticode-signed (certificate purchase is a founder action; ASSUMPTION).

### 20.3 Update channel for air-gapped installs

```mermaid
flowchart LR
  REL["LogicProof release pipeline"] -->|"signed bundle + advisory"| PORTAL["Customer download portal<br/>(vendor website)"]
  PORTAL -->|"downloaded on an internet-connected PC<br/>by the customer"| MEDIA["Approved media / file share"]
  MEDIA --> ADMIN["Admin runs:<br/>logicproof bundle verify<br/>install.sh --upgrade"]
  ADMIN --> HOST["LogicProof host<br/>(backup → verify → migrate → self-test)"]
```

- The product **never checks for updates**. Admins learn about updates from security advisories (mailing list or portal; process in `docs/security/`).
- Upgrade steps: verify bundle → automatic backup → stop → migrate → start → self-test (§7.2) → audit entry "upgraded from X to Y".
- A security-only PATCH release can be applied without changing analysis results; if a patch changes analysis output, it is a MINOR release and records analysed before keep their tool version.
- Support period per MAJOR version stated in the contract and documentation (length: founder decision; CRA expects a stated support period; L-17/L-22).

---

## 21. Monorepo layout

Adapts master prompt §7 (ADR-0013). The corpus is a **separate private repository** (POLICIES §3).

```
/
├── CLAUDE.md, README.md, LICENSE (proprietary placeholder, ADR-0018), CHANGELOG.md
├── Cargo.toml                 # workspace
├── rust-toolchain.toml        # pinned compiler
├── deny.toml                  # cargo-deny: licence allow-list = POLICIES §2.1, advisories, bans, sources
├── justfile                   # task runner entry points
├── package.json, pnpm-workspace.yaml, pnpm-lock.yaml
├── crates/
│   ├── lp-canon/  lp-xml/  lp-intake/
│   ├── lp-st/  lp-simaticml/  lp-sd/  lp-l5x/
│   ├── lp-catalog/            # data/: versioned catalogue files + loader
│   ├── lp-ir/  lp-lower/  lp-model/
│   ├── lp-safety/  lp-graph/  lp-slice/  lp-diff/  lp-impact/  lp-rules/
│   ├── lp-incr/
│   ├── lp-render/  lp-report/  lp-i18n/
│   ├── lp-evidence/  lp-cas/
│   ├── lp-analyzer/           # bin: worker
│   └── lp-cli/                # bin: logicproof
├── services/
│   └── api/                   # bin: lp-server (axum); crates: lp-api-types, lp-auth, lp-workflow, lp-audit
├── apps/
│   └── web/                   # React + Vite SPA
├── agents/
│   └── tia-export/            # C# .NET Framework 4.8; EMPTY until L-02 is answered (README only)
├── schemas/
│   ├── openapi/v1.json
│   ├── evidence/              # JSON Schemas for pack elements and statements
│   └── result/                # analysis result schema
├── rulesets/                  # versioned rule specs + tests (Should)
├── locales/
│   ├── en/*.ftl  de/*.ftl     # shared by Rust and web
│   └── glossary.csv           # PRD §15 terms, used by CI checks
├── fuzz/                      # cargo-fuzz targets
├── bench/                     # benchmark harness
├── tools/
│   ├── concierge/             # M0 throw-away Python (stdlib only); never imported by product
│   ├── corpus-gen/            # synthetic project generator (outputs go to the corpus repo)
│   └── wording-lint/          # FR-070 checker
├── tests/
│   ├── e2e/                   # Playwright journeys J1–J7
│   ├── malicious/             # XXE, billion laughs, zip bombs, ...
│   └── determinism/
├── deploy/
│   ├── compose/  helm/  bundle/
└── .github/workflows/
```

---

## 22. Build, test, CI and quality gates

Platform: **GitHub Actions** (ADR-0014). Customer data never enters CI. The private corpus repo is checked out with a read-only deploy key.

### 22.1 Pipeline

```mermaid
flowchart LR
  PR["Pull request"] --> L["Lint<br/>rustfmt, clippy -D warnings,<br/>Biome, tsc, dotnet format (later)"]
  L --> T["Tests Linux + Windows<br/>unit, proptest, golden/snapshot,<br/>malicious-file suite"]
  T --> D["Determinism job<br/>100 runs × 2 OS"]
  T --> S["Supply chain<br/>cargo-deny (licences, advisories, bans, sources),<br/>npm licence + audit"]
  T --> F["Fuzz smoke<br/>10 min per changed parser (Linux)"]
  T --> W["Wording lint (FR-070),<br/>i18n coverage = 100%,<br/>glossary check"]
  T --> E["E2E (Playwright) on Compose stack<br/>with egress blocked"]
  E --> A["Accessibility checks<br/>(axe-based)"]
  D & S & F & W & A --> M["Merge allowed"]
  NIGHT["Nightly"] --> FZ["Fuzz 0.5 h+ per parser"] & BM["Benchmarks on reference runner"] & CORP["Full corpus + mutation suite<br/>(recall/FP metrics)"]
  TAG["Release tag"] --> REL["Reproducible build → SBOMs → bundle →<br/>signing ceremony (offline key) → verify"]
```

### 22.2 Quality gates (merge blockers)

| Gate | Threshold |
|---|---|
| Format and lint | rustfmt clean; clippy with `-D warnings` and the project lint set (incl. `disallowed-types`/`disallowed-methods` in core crates); Biome clean; TypeScript strict |
| Tests | All pass on Linux and Windows |
| Determinism | 100/100 identical output hashes on both OSs (FR-042) |
| Licences | Only POLICIES §2.1 licences; any other fails (NFR-091) |
| Advisories | No unhandled RustSec/npm advisory of high or critical severity |
| Wording | No banned word outside quoted regulation text and the disclaimer (FR-070) |
| i18n | 100% key coverage in EN and DE (NFR-070) |
| Golden files | Changes to golden outputs need an explicit approval label and a note in the PR |
| Coverage of rules | Each rule and catalogue entry has a spec and positive/negative tests (master prompt §9) |
| Egress | Full journey passes with outbound network blocked (NFR-030) |

### 22.3 Nightly and release gates

| Gate | Threshold |
|---|---|
| Fuzzing | ≥ 0.5 h crash-free per parser (PRD §10.1) |
| Performance | NFR-001/002/003 met; no > 20% regression |
| Analysis quality | Slice recall ≥ 95%, FP ≤ 20% (M4); impact recall ≥ 95% (M5) on the seeded suite (EVALUATION_PLAN.md) |
| Release | SBOMs present and signed; bundle verifies; fresh install self-test passes; tool-validation report generated (NFR-080 c) |

### 22.4 Test layers

| Layer | Tooling (licences checked at intake) | Covers |
|---|---|---|
| Unit + property | Rust test harness, proptest | Canonical JSON, hashing, parsers, lowering, graph algorithms |
| Golden/snapshot | snapshot files in-repo | IR, results and reports for corpus files |
| Differential | Copyleft tools as separate processes in CI only (POLICIES §2.2) | Parser and semantics cross-checks |
| Mutation suite | Seeded changes on/off safety paths (EVALUATION_PLAN.md) | Impact recall, FP rate |
| E2E | Playwright | J1–J7 journeys, stale-approval tests, egress-blocked run |
| Security | Malicious-file suite, fuzzing, dependency scans, later external pentest (M8) | NFR-020–NFR-026 |

---

## 23. Risk reduction (summary of the spike plan)

The full plan, with goal, method, exit criteria, timebox and dependencies, is in `docs/architecture/RISK_REDUCTION_PLAN.md`. Order and mapping to the master prompt §6.3 challenges:

| Order | Spike | §6.3 challenge | Timebox |
|---|---|---|---|
| 1 | S-09 Hardened XML reader + canonical JSON + fuzz harness | (foundation) | 4 days |
| 2 | S-02 Dialects and versions: namespace-keyed SimaticML, SD and SCL parsing (incl. truST evaluation) | 2 | 8 days |
| 3 | S-01 LAD/FBD semantics: fold FlgNet and SD rungs into equations; 10 hand-verified networks | 1 | 8 days |
| 4 | S-04 Know-how-protected and opaque blocks: representation and verdict propagation | 4 | 3 days |
| 5 | S-03 Cross-scan, cross-task slicing at scale and precision | 3 | 10 days |
| 6 | S-08 Determinism across OS and threads | (foundation) | 3 days |
| 7 | S-05 Safety-function mapping with minimal effort | 5 | 5 days |
| 8 | S-06 Explanations engineers trust | 6 | 5 days |
| 9 | S-10 Evidence signing, verification and PDF reproducibility | (foundation) | 4 days |
| 10 | S-11 Analyzer isolation and spool protocol | (foundation) | 3 days |
| 11 | S-07a Export runbook without Openness (VCI/SD), then S-07b agent prototype **after L-02** | 7 | 3 + 8 days |

---

## 24. M0 concierge tooling plan

PRD §12: M0 is throw-away tooling to deliver concierge pilots (`docs/validation/CONCIERGE_PILOT.md`) while v0.5 is built. It is **not production code** and is never imported by the product.

### 24.1 Constraints

- Runs on the **customer's laptop** or a founder laptop that stays on site (CONCIERGE_PILOT.md §5). No network, no cloud, no LLM.
- **Python 3 standard library only** (no third-party packages: nothing to licence-check, nothing to install, source readable by the customer). Scripts run with `python3 -I`.
- XML safety: the loader refuses any file containing `<!DOCTYPE` or `<!ENTITY` before parsing with `xml.etree.ElementTree`, and enforces a file-size limit, as in research/08 "Method" step 4.
- Every output starts with the SHA-256 of every input file and the script version, so a report can be reproduced.
- Outputs follow the record structure in PRD §8.3, so pilot reports and the v0.5 product look alike.

### 24.2 Scripts (in `tools/concierge/`)

| Script | Input | Output | Feeds |
|---|---|---|---|
| `inventory.py` | Export folder (SimaticML, SD; L5X if needed) | Block list with language, F-flag, KHP flag, namespace versions, SHA-256 per file; construct census (instruction names, counts) | Report section A; IR_SPEC priorities; catalogue backlog |
| `xref.py` | Same | Tag → writer blocks/networks → reader blocks/networks (CSV); standard tags read by F-blocks | Manual SF mapping (CONCIERGE_PILOT step 3); comparison with Siemens §11.9 list |
| `trace.py` | xref CSV + a list of safety outputs | Backward "who can influence this" trace to a fixpoint, block/network level, conservative | SF ↔ code map draft; checked by hand against TIA cross-references |
| `diff.py` | Two export folders | Changed files/blocks/networks with noise filter (DocumentInfo, Created, IDs, whitespace) | Change list; reconciled with the TIA compare result |
| `impact.py` | diff output + trace output + SF map | Affected / not affected / unknown per SF, with the path at block/network level | Report section C; blind comparison (step 4.7) |
| `report.py` | All of the above + Markdown template | Markdown/HTML report following PRD §8.3, with the disclaimer (POLICIES §6.3) | Customer deliverable |
| `census_export.py` | inventory output | **Anonymised** statistics only (counts of constructs, languages, KHP share, standard→safety dependency counts); no names, no code | The only thing we take away (CONCIERGE_PILOT §5) |

### 24.3 How M0 reduces risk for the product

- The construct census from real exports decides which instructions the catalogue covers first and how often KHP blocks, STL and GRAPH occur (R-09).
- Time measurements per step give the baseline for the "≥ 50% reduction" metric (PRD §10.2).
- Every miss found in the blind comparison becomes a test case (described in our own synthetic form; customer code never enters the corpus, POLICIES §7.2).
- M0 stops when v0.5 CLI can produce the same report; scripts are then archived, not maintained.

---

## 25. Sources

All accessed **2026-12-15**. Project-internal sources are cited by path in the text.

| Topic | URL |
|---|---|
| quick-xml (MIT, pull reader, performance claims) | https://github.com/tafia/quick-xml ; https://docs.rs/quick-xml/latest/quick_xml/ (0.42.0) |
| roxmltree (MIT/Apache-2.0; `allow_dtd` default false; `nodes_limit`) | https://github.com/RazrFalcon/roxmltree ; https://docs.rs/roxmltree/latest/roxmltree/struct.ParsingOptions.html |
| xml-rs (MIT; internal-subset entities supported) | https://github.com/kornelski/xml-rs |
| salsa (MIT/Apache-2.0) | https://github.com/salsa-rs/salsa |
| rowan (MIT/Apache-2.0, lossless syntax trees) | https://github.com/rust-analyzer/rowan |
| logos (MIT/Apache-2.0) | https://github.com/maciejhirsz/logos |
| tree-sitter (MIT) | https://github.com/tree-sitter/tree-sitter |
| axum (MIT, 0.8.x) | https://github.com/tokio-rs/axum |
| sqlx (MIT/Apache-2.0) | https://github.com/launchbadge/sqlx |
| PostgreSQL licence; versioning | https://www.postgresql.org/about/licence/ ; https://www.postgresql.org/support/versioning/ |
| object_store (Apache Arrow; local FS, S3) | https://docs.rs/object_store/latest/object_store/ |
| MinIO (AGPL-3.0, archived 2026-04-25, source-only community edition) | https://github.com/minio/minio |
| in-toto Statement v1 | https://github.com/in-toto/attestation/blob/main/spec/v1/statement.md |
| DSSE envelope and protocol (PAE) | https://github.com/secure-systems-lab/dsse/blob/master/envelope.md ; https://raw.githubusercontent.com/secure-systems-lab/dsse/master/protocol.md |
| RFC 8785 JCS | https://www.rfc-editor.org/rfc/rfc8785 |
| ed25519-dalek (BSD-3-Clause, `verify_strict`) | https://github.com/dalek-cryptography/curve25519-dalek/tree/main/ed25519-dalek ; https://raw.githubusercontent.com/dalek-cryptography/curve25519-dalek/main/ed25519-dalek/LICENSE |
| Typst (Apache-2.0; PDF/A, PDF/UA-1) | https://github.com/typst/typst ; https://typst.app/docs/reference/pdf/ |
| cosign (Apache-2.0; key-pair signing, offline verify) | https://github.com/sigstore/cosign |
| cargo-deny | https://github.com/EmbarkStudios/cargo-deny |
| cargo-cyclonedx (Apache-2.0) | https://github.com/CycloneDX/cyclonedx-rust-cargo |
| syft (Apache-2.0) | https://github.com/anchore/syft |
| cargo-fuzz (nightly, libFuzzer, Unix only) | https://github.com/rust-fuzz/cargo-fuzz |
| OpenTelemetry Rust (Apache-2.0; signal stability) | https://github.com/open-telemetry/opentelemetry-rust |
| openidconnect-rs (MIT) | https://github.com/ramosbugs/openidconnect-rs |
| Keycloak (Apache-2.0) | https://github.com/keycloak/keycloak |
| Fluent (fluent-rs MIT/Apache-2.0; fluent.js Apache-2.0) | https://github.com/projectfluent/fluent-rs ; https://github.com/projectfluent/fluent.js |
| React Flow / xyflow (MIT) | https://github.com/xyflow/xyflow |
| dagre (MIT) | https://github.com/dagrejs/dagre |
| elkjs (EPL-2.0) | https://raw.githubusercontent.com/kieler/elkjs/master/LICENSE.md |
| CodeMirror 6 (MIT, accessibility statement); `@codemirror/merge` (MIT) | https://codemirror.net/ ; https://www.npmjs.com/package/@codemirror/merge |
| Monaco editor (MIT; not supported on mobile; web workers) | https://github.com/microsoft/monaco-editor |
| Vite (MIT); TanStack Router (MIT) | https://github.com/vitejs/vite ; https://github.com/TanStack/router |
| shadcn/ui (MIT); Base UI default since July 2026; Base UI (MIT) | https://github.com/shadcn-ui/ui ; https://ui.shadcn.com/docs/changelog/2026-07-base-ui-default ; https://github.com/mui/base-ui |
| Biome (MIT/Apache-2.0) | https://github.com/biomejs/biome |
| just (CC0-1.0) | https://github.com/casey/just |
| .NET support policy (.NET 8 EOS 2026-11-10; .NET 10 LTS to 2028-11-14) | https://dotnet.microsoft.com/en-us/platform/support/policy/dotnet-core |
| Siemens Openness Extensions NuGet (owner Siemens; net48 target; V21-only compatibility) | https://www.nuget.org/packages/Siemens.Collaboration.Net.TiaPortal.Openness.Extensions/ |

---

## Appendix A: NFR → architecture traceability

| NFR | Where addressed |
|---|---|
| NFR-001–003 | §18, ADR-0002, ADR-0019, S-03 |
| NFR-004 | §13.2, §15.1 (indexes), §18 |
| NFR-010–012 | §17, ADR-0005, S-08 |
| NFR-020 | §9, ADR-0004, S-09 |
| NFR-021 | THREAT_MODEL.md (parallel workstream) |
| NFR-022 | §4.2, ADR-0006, S-11 |
| NFR-023 | §8.3, ADR-0016 |
| NFR-024 | §14, ADR-0011 |
| NFR-025 | §12.3, ADR-0009 |
| NFR-026 | §20.2–20.3, ADR-0012 |
| NFR-030–031 | §6, §7.2 |
| NFR-040–042 | §11 (failure semantics), §12.1, §15.4 |
| NFR-050–052 | §12.4, ADR-0010 |
| NFR-060–061 | §13.2, ADR-0008, DESIGN_SYSTEM.md |
| NFR-070 | ADR-0017 |
| NFR-080–081 | §2.2, §22 (validation report, wording lint), ADR-0015 |
| NFR-090–091 | §20, §22, ADR-0012, ADR-0014 |
| NFR-100–101 | §7, §9.2 (namespace-keyed handlers), ADR-0013 |

## Appendix B: open points for GATE 2

1. **Kubernetes in v1?** Proposed: Could, built only on customer demand (§7.3).
2. **Native SAML in v1?** Proposed: no; OIDC broker instead (§14). Confirm with pilots.
3. **ECDSA P-256 alongside Ed25519** for customer PKIs (§12.3). Proposed: yes.
4. **ELK layout (EPL-2.0)**: needs owner + counsel approval (new L-37). Proposed: start with dagre.
5. **Release root key custody** (two custodians, hardware tokens): founder decision before the first pilot build.
6. **Reference hardware** (§2.3): confirm with the first pilots.
7. **Support period** per MAJOR version (CRA): founder decision with counsel (L-17, L-22).
