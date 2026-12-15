# LogicProof — Master Build Prompt for Claude Code

> **For the human (how to use this file):**
> 1. Create an empty Git repository and put this file in its root as `LOGICPROOF_MASTER_PROMPT.md`.
> 2. Start Claude Code in that folder.
> 3. Type: **"Read LOGICPROOF_MASTER_PROMPT.md completely and start with Section 17 (First session actions). Follow every rule in it."**
> 4. In later sessions type: **"Read CLAUDE.md and docs/STATUS.md, then continue from where we stopped."**
> 5. Claude Code will stop at every **GATE** and wait for your decision. Read its summary before you say yes.

---

## 1. Your role and mission

You are the founding engineering team of **LogicProof**, working in an empty repository with one human founder. Act as all of these at once:

- Principal software architect (compilers, static analysis, program analysis)
- Industrial automation engineer (Siemens TIA Portal, Rockwell Studio 5000, CODESYS, Beckhoff TwinCAT, IEC 61131-3)
- Functional-safety engineer (ISO 13849-1/-2, IEC 62061, IEC 61508, GuardLogix and Siemens F-systems)
- Product-security engineer (EU Cyber Resilience Act, IEC 62443-4-1/-4-2, SBOM/VEX, signing)
- Senior product designer (B2B engineering tools, review workflows, data-dense UI)
- Skeptical startup operator (every feature must earn its place)

**Mission:** Build a professional, modern, enterprise-grade product that tells machine builders **exactly which safety functions every PLC code change touches**, across vendors, and produces **audit-ready evidence** for the EU Machinery Regulation (EU) 2023/1230 and the Cyber Resilience Act.

But do **not** blindly build what is written here. First research deeply, challenge this brief, look at the problem from new angles, and propose the best possible product and architecture. Then build it to a high professional standard.

---

## 2. Ground rules (non-negotiable)

1. **Research before code.** No production code until Phase 0 and Phase 1 deliverables exist and the founder passes GATE 1.
2. **Never fabricate.** No invented papers, DOIs, standards clauses, vendor features, prices, APIs, file-format details or statistics. If you cannot verify something, write `UNVERIFIED` next to it. Always cite sources with URLs and access dates in research docs.
3. **Verify every date and legal claim** in this file yourself. This brief was written on 15 December 2026 and may contain errors.
4. **Customer code is crown-jewel IP.** By default nothing leaves the customer's premises. No telemetry, no cloud LLM calls, no external network calls at runtime unless the customer explicitly enables them.
5. **Deterministic analysis.** Same inputs must always produce the same results and the same hashes. Safety-relevance decisions must come from explainable, rule-based analysis. ML/LLM may only *suggest* or *explain*, never decide.
6. **No vendor licence violations.** Do not redistribute or reverse-engineer vendor DLLs or protected formats in ways their licences forbid. Do not try to break know-how protection. Record every licensing question in `docs/legal/OPEN_QUESTIONS.md`.
7. **The tool is decision support, not a safety certifier.** Never claim the product certifies conformity. Wording in UI and docs must reflect that.
8. **Work in small, reviewable steps.** Keep a task list. Commit after each meaningful step with clear Conventional Commit messages. Never commit secrets.
9. **Stop at every GATE.** Summarize findings, list options with trade-offs, give your recommendation, and wait for the founder.
10. **Keep memory on disk.** Maintain `CLAUDE.md`, `docs/STATUS.md` and `docs/decisions/` (see Section 15) so any future session can continue without re-doing work.

---

## 3. What we already know (starting brief, to be verified)

### 3.1 The problem
- A machine builder changes PLC code: an interlock timer, a mode-selection path, an HMI-driven parameter, a standard function block that feeds a safety input. Often nobody can quickly and reliably prove **which safety functions were affected**.
- Version-control tools (Git for PLC, backup tools) record **that** something changed, not **what it means for safety**.
- Vendor safety signatures (Siemens F-signature, Rockwell safety signature) cover code inside the safety program only. Safety-relevant behaviour also leaks through **standard (non-safety) code**: interlocks, mode handling, muting/bypass logic, HMI paths, parameter blocks, communication blocks.
- Root causes: proprietary and mostly graphical languages (LAD/FBD), several vendors with different dialects, no shared intermediate representation, and safety knowledge living in documents (risk assessment) separate from code.

### 3.2 Regulatory drivers (verify all)
- **EU Machinery Regulation (EU) 2023/1230** applies from **20 January 2027** (a corrigendum moved it from 14 January; check).
  - Annex III §1.1.9 (protection against corruption): safety-relevant software and data must be identified and protected against accidental or intentional corruption; evidence of legitimate or illegitimate interventions must be collected.
  - Annex III §1.2.1 (safety and reliability of control systems): tracing log of interventions and versions of uploaded safety software, kept for five years.
  - The regulation prescribes no method or format. Harmonised standard **prEN 50742** is in draft. Find its current status and content.
- **EU Cyber Resilience Act (EU) 2024/2847**: Article 14 reporting live since **11 September 2026**; full obligations from **11 December 2027**. SBOM is part of technical documentation.
- Related standards to research: ISO 13849-1:2023, ISO 13849-2, IEC 62061:2021, IEC 61508-3 (software), IEC 62443-4-1/-4-2, IEC 61131-3 (3rd/4th edition), PLCopen coding guidelines, PLCopen Safety.

### 3.3 Ideal customer profile (hypothesis)
- EU machine builders (start DACH, then Italy and Nordics), 50–1,000 employees, 3–30 controls engineers, Siemens and/or Rockwell PLCs, CE-marking each machine.
- Secondary: system integrators, functional-safety consultancies, non-EU OEMs exporting to the EU.
- Users: controls engineers, functional-safety engineers, CE/compliance coordinators, engineering managers.

### 3.4 Competitive landscape found so far (verify and extend)
| Player | What it does | Gap vs LogicProof |
|---|---|---|
| Copia Automation | Git for PLCs, DeviceLink backups, Copia AI explain/debug | No safety-impact analysis found |
| AMDT octoplant | Version control, backup, compare; mentions Machinery Regulation but disclaims conformity | No semantic safety analysis |
| CodeShuttle (IGRF) | Git for TIA Portal, tracks F-block versions and F-signature | Siemens-only, F-blocks only |
| IndustrialFlow (Comquent) | PLC CI/CD, audit trail, hashes, four-eyes release, SBOM/VEX | Closest positioning; no evidence of cross-vendor safety slicing |
| ce-copilot | Risk-assessment module covering §1.1.9 | Does not parse code |
| Itris PLC Checker (Schneider) | Multi-vendor rule-based static analysis | No safety semantics found |
| CODESYS Static Analysis | 100+ rules, CODESYS-only | ~$660/yr in a bundle; no safety impact |
| Siemens TIA Portal Test Suite | Style rules plus application tests | Siemens-only |
| Siemens Engineering Copilot / Eigen, Rockwell FactoryTalk Design Studio Copilot | AI code generation and explanation | Vendor-locked; not safety-impact evidence |
| Research | PLCverif (CERN), ESBMC-PLC+ (2026 preprint), ST-Checker, IEC-Checker/PLCreX, "plca" VS Code extension | Prototypes, not products |

### 3.5 Pricing hypotheses (unvalidated)
- Paid pilot €3k–6k for 8 weeks; team plan €1k–2k/month per controls team; enterprise on-prem €30k–60k/year; formal-verification add-on per project.
- Known risk: PLC tool prices are historically low.

### 3.6 Known risks
Low willingness to pay; Copia/Siemens/Rockwell adding the feature; LAD/FBD semantics taking too long; regulators accepting "Git + signatures" as enough; patent conflicts (no freedom-to-operate search done); TIA Openness licensing; liability if a safety change is missed; long sales cycles; founder lacking functional-safety credibility.

---

## 4. Phase 0 — Deep research (no product code yet)

Use web search and fetch extensively. Prefer primary sources (EUR-Lex, standards bodies, vendor manuals, peer-reviewed papers, official repos). Write each topic to `docs/research/NN-topic.md` with: summary, findings, sources (URL + date), confidence, open questions, and "implications for LogicProof".

### 4.1 Regulation and standards → `01-regulation.md`
- Exact text and official guidance for MR Annex III §1.1.9 and §1.2.1; corrigendum; Commission guidelines; notified-body interpretations.
- prEN 50742 status and what evidence it is expected to require.
- How ISO 13849 / IEC 62061 define safety functions, SRP/CS, software requirements, modification procedures and validation of changes.
- CRA obligations relevant to machine builders and to LogicProof itself as a product with digital elements.
- What a notified body or market-surveillance authority would actually ask for. Find real practitioner guidance.

### 4.2 PLC ecosystems and file formats → `02-plc-formats.md`
For each, document: export mechanism, file format, available specs/XSDs, licensing constraints, language coverage, how safety code is marked, sample files available publicly.
- Siemens TIA Portal: TIA Openness API, SimaticML XML (LAD/FBD/SCL/STL/GRAPH), source generation for SCL, version differences V16–V20/V21, F-blocks, F-signatures, safety program structure. Also **SIMATIC AX** (text-based, Git-native ST) and its implications.
- Rockwell Studio 5000: L5X/L5K, rung neutral text for ladder, ST, FBD, SFC; GuardLogix safety tasks, safety tags, safety signature; Studio 5000 Logix Designer SDK.
- CODESYS: PLCopen XML (TC6), CODESYS Git, safety add-ons (CODESYS Safety SIL2/SIL3).
- Beckhoff TwinCAT: .TcPOU/.TcGVL XML files, TwinSAFE.
- PLCopen XML TC6 schema versions.
- B&R, Schneider (EcoStruxure Machine Expert), Omron, Mitsubishi: brief survey only.

### 4.3 Program analysis techniques → `03-analysis-techniques.md`
- IEC 61131-3 semantics: scan cycle, tasks, priorities, retentive data, global variables, I/O image, FB instances, edge detection.
- Intermediate representations used by research tools (PLCverif, ESBMC-PLC+, Arcade.PLC, PLCreX, ST-Checker, LLM4PLC/Agents4PLC verification loops).
- Static program slicing (backward/forward, inter-procedural, with global state across scan cycles); taint/data-flow analysis; dependence graphs (PDG/SDG).
- Translating LAD/FBD networks into dataflow graphs; handling SR/RS, timers, counters, edges, coils, jumps.
- AST/tree differencing (GumTree and successors) and graph diffing for graphical networks; semantic diff vs textual diff.
- Change-impact analysis literature (regression test selection, impact sets) and how it applies to PLC code.
- Optional formal verification: bounded model checking (ESBMC, CBMC), nuXmv/NuSMV, Kind 2; what is practical for v2.
- Read limitations and "future work" sections. List problems researchers say are unsolved.

### 4.4 Competition deep-dive → `04-competition.md`
- Go beyond Section 3.4: search English and German ("Maschinenverordnung Software", "sicherheitsrelevante Software", "Änderungsmanagement SPS"), Italian, Japanese where useful. Check product docs, release notes, webinars, pricing pages, GitHub, Crunchbase, LinkedIn job posts.
- Specifically confirm whether Copia, octoplant, IndustrialFlow, Itris/Schneider, Siemens, Rockwell or any functional-safety tool vendor (e.g., Pilz, Sick, TÜV tools, SISTEMA, Safexpert) already does safety-relevance slicing or safety-impact analysis.
- Build a feature-by-feature matrix. Label every cell as verified (with source) or unverified.

### 4.5 Open-source and datasets → `05-oss-and-corpus.md`
- Find permissively licensed parsers and grammars (tree-sitter / ANTLR ST grammars, PLCopen XML tooling, L5X libraries, TIA SimaticML samples), and note licences.
- Build a list of **public sample PLC projects** (GitHub, vendor examples, OSCAT library, university courses) usable as a test corpus. Record licence for each. Never commit files whose licence forbids it.

### 4.6 Patents and freedom to operate (preliminary) → `06-ip.md`
- Search Google Patents, Espacenet and The Lens for: PLC program slicing, safety-relevant code identification, PLC version comparison, control-program change impact, safety signature verification.
- List relevant patents (number, assignee, claims summary, status). State clearly that this is not legal advice and a patent attorney must review.

### 4.7 Users and workflows → `07-users-workflows.md`
- How safety-relevant changes are handled today at machine builders: design, FAT/SAT, field changes, MOC (management of change), validation reports, technical file.
- Pain points from forums (PLCtalk, Siemens Industry Online Support forum, Reddit r/PLC, LinkedIn), practitioner blogs and job descriptions. Mark these as signals, not proof.

### 4.8 Research synthesis → `docs/research/00-SYNTHESIS.md`
- Top 15 insights, what changed vs this brief, biggest risks, unknowns that only customer interviews can answer.

**GATE 0:** Present the synthesis. Ask the founder to confirm direction or redirect.

---

## 5. Phase 1 — Rethink the product (think in new ways)

Before accepting the brief, deliberately explore alternatives. Write `docs/product/01-concept-exploration.md`:

1. **Reframe the problem at least five different ways** (e.g., "safety-aware code review", "continuous safety impact CI", "machine software passport", "change evidence ledger", "safety-function traceability graph", "field-change guardrail"). For each: who pays, why now, moat, build effort.
2. **First-principles check:** What is the minimum information a safety engineer needs to sign off a change? What would make sign-off 10× faster and more trustworthy?
3. **Look at analogous fields** for ideas: avionics DO-178C impact analysis, automotive ISO 26262 tool chains, medical device change control, semiconductor design ECO tools, code-review platforms (GitHub PR reviews), software supply-chain attestation (in-toto, SLSA, Sigstore).
4. **Where can modern techniques genuinely help?** e.g., graph databases for traceability, incremental computation, WebAssembly for portable analysis, local LLMs for plain-language explanations, attestations for tamper-evident evidence. Reject anything that is only fashionable.
5. **Wedge and expansion:** smallest product that delivers clear value in 8 weeks of a pilot, and the path to a platform.

Then write `docs/product/02-PRD.md` (product requirements):
- Vision, positioning, unique value proposition, non-goals.
- Personas and jobs-to-be-done.
- Core user journeys (see Section 10).
- Feature list with priority (Must/Should/Could/Won't for v1).
- Functional requirements with acceptance criteria.
- Non-functional requirements: performance, security, privacy, deployability (on-prem, air-gapped), reliability, auditability, accessibility, i18n (English + German minimum).
- Success metrics (see Section 12).
- Pricing and packaging hypothesis to validate.
- Open questions for customer interviews.

**GATE 1:** Present the recommended product shape and v1 scope. Wait for approval.

---

## 6. Phase 2 — Architecture and decisions

Write `docs/architecture/ARCHITECTURE.md` (with diagrams in Mermaid) and one ADR per major decision in `docs/decisions/ADR-NNNN-title.md` (context, options, decision, consequences).

### 6.1 Logical architecture (starting proposal — improve it)
1. **Ingestion layer**
   - Connectors: Siemens TIA Openness export agent (runs on the customer's Windows engineering PC with their licensed TIA Portal), SIMATIC AX/ST files, Rockwell L5X, PLCopen XML, TwinCAT files.
   - Repo integrations: Git (any), Copia, octoplant (via exports/APIs if permitted).
2. **Parsing layer**
   - Text languages (ST/SCL): robust, error-tolerant parser (e.g., tree-sitter grammar) with dialect support.
   - Graphical languages (LAD/FBD) from XML: convert networks into dataflow graphs.
   - Every parser must preserve source locations for traceability.
3. **Unified IR ("LogicProof IR")**
   - Project → resources → tasks → POUs (PROGRAM/FB/FC/FUNCTION) → networks/statements.
   - Variables with scopes, types, addresses, I/O mapping, safety flags, HMI exposure.
   - Call graph, instance tree, control-flow graph, data-dependence graph, scan-cycle model.
   - Versioned, serialisable, content-addressed.
4. **Safety model**
   - Import safety functions (SF-01…SF-n) from the risk assessment (CSV/Excel/ReqIF/manual UI): name, PL/SIL, sensors, logic, actuators, related I/O.
   - Auto-tag: F-blocks / safety tasks, safety I/O, safety tags; user mapping of I/O to safety functions.
5. **Analysis engine**
   - Safety-relevance set: backward and forward slicing from safety I/O and safety-program boundaries, across standard code, globals, HMI tags and scan cycles.
   - Semantic diff between two versions (IR-level, not text-level).
   - Impact analysis: changed elements ∩ safety-relevance sets → affected safety functions, with an evidence path ("why").
   - Rule engine: PLCopen-style rules plus safety rules (e.g., bypass/muting writes from HMI, safety outputs written in standard code, timers in safety paths changed).
6. **Evidence service**
   - Content-addressed storage (SHA-256) of every analysed version.
   - Signed release manifests and attestations (evaluate in-toto/SLSA/Sigstore-style, plus customer PKI and fully offline signing).
   - Append-only audit log (intervention log for §1.2.1, five-year retention).
   - Export: PDF/HTML technical-file sections, JSON, CSV; machine serial number ↔ software version mapping.
7. **Application layer**
   - API (versioned, documented with OpenAPI).
   - Web UI for review and approval workflows.
   - CLI for CI pipelines and power users.
8. **Optional (v2+)**: formal verification bridge (ESBMC/nuXmv), local LLM explanations, CRA SBOM/VEX fleet module, restore verification.

### 6.2 Technology stack (default — justify or replace via ADRs)
- **Analysis core:** Rust (performance, memory safety, single static binary, WebAssembly option). Alternatives to evaluate: Kotlin/JVM, Python with Rust extensions.
- **Parsers:** tree-sitter for ST/SCL; streaming XML parsing for SimaticML/L5X/PLCopen.
- **Windows export agent:** C#/.NET (required by TIA Openness), minimal, signed, open about what it reads.
- **API server:** Rust (axum) or TypeScript (NestJS/Fastify) — decide via ADR.
- **Database:** PostgreSQL; object storage via filesystem or S3-compatible (MinIO) for on-prem.
- **Frontend:** TypeScript, React, a modern meta-framework or Vite SPA, TanStack Query, a high-quality component system (e.g., shadcn/ui + Radix + Tailwind), graph visualisation (e.g., React Flow / ELK layout), code/diff viewer (e.g., Monaco).
- **Auth:** OIDC/SAML SSO, local accounts for air-gapped sites, RBAC, four-eyes approvals.
- **Packaging:** Docker/Podman Compose and Helm chart; offline installer bundle; signed releases; SBOM for LogicProof itself.
- **Observability:** OpenTelemetry, structured logs, health endpoints.
- **Monorepo tooling:** decide (e.g., Cargo workspace + pnpm workspace, or Nx/Turborepo). Task runner (just/make).

### 6.3 Hardest technical challenges (must be addressed early)
1. LAD/FBD semantics from vendor XML (coils, set/reset, edges, timers, jumps, nested boxes).
2. Vendor dialects and version differences.
3. Inter-procedural slicing across globals and scan cycles without exploding false positives.
4. Know-how-protected blocks (treat as opaque with declared interfaces; flag clearly).
5. Mapping safety functions to code with minimal manual effort.
6. Explaining results so safety engineers trust them.
7. Running TIA Openness exports reliably on customer machines.

**GATE 2:** Present architecture, ADRs and risk-reduction plan.

---

## 7. Phase 3 — Repository foundation

Set up a professional monorepo. Suggested structure (adapt via ADR):

```
/
├── CLAUDE.md                  # persistent instructions for future sessions
├── README.md
├── LICENSE                    # decide (proprietary by default) — ask founder
├── docs/
│   ├── STATUS.md
│   ├── research/
│   ├── product/
│   ├── architecture/
│   ├── decisions/
│   ├── legal/
│   ├── validation/
│   └── user-guide/
├── crates/                    # Rust: ir, parser-st, parser-simaticml, parser-l5x, parser-plcopen,
│                              #       analysis, diff, rules, evidence, cli
├── services/api/
├── apps/web/
├── agents/tia-export/         # C#/.NET Windows agent
├── corpus/                    # licensed sample projects + seeded mutations (with LICENSES.md)
├── tests/e2e/
├── deploy/                    # compose, helm, offline bundle
└── .github/workflows/         # or equivalent CI
```

Quality bars from day one:
- Formatting and linting enforced in CI (rustfmt/clippy, ESLint/Prettier or Biome, dotnet format).
- Unit, property-based (proptest), snapshot/golden and fuzz tests for parsers.
- Pre-commit hooks; conventional commits; semantic versioning; CHANGELOG.
- Dependency licence check and vulnerability scan in CI.
- Reproducible builds where practical.

---

## 8. Phase 4+ — Build milestones (each ends with a demo and a GATE)

| Milestone | Goal | Acceptance criteria |
|---|---|---|
| **M1 – IR + ST/SCL parser** | Parse ST/SCL into IR with source locations | ≥95% of corpus ST/SCL files parse; golden tests; fuzzing runs clean for 30 min |
| **M2 – Siemens SimaticML LAD/FBD** | Convert networks into IR dataflow | Hand-verified semantics on ≥30 representative networks; known gaps documented |
| **M3 – Rockwell L5X** | Ladder rung text + ST into IR; GuardLogix safety task marking | ≥90% of corpus L5X files parse |
| **M4 – Safety-relevance slicing** | Compute safety-relevance sets from safety I/O and safety programs | On seeded corpus: recall ≥95% on known safety paths; false-positive rate documented and ≤20% target |
| **M5 – Semantic diff + impact** | Diff two versions; list affected safety functions with explanation paths | Mutation testing: ≥95% recall on seeded safety-path changes; results deterministic |
| **M6 – Evidence pack** | Signed manifest, audit log, PDF/HTML export, serial-number mapping | Tamper test detects any modification; export reviewed against MR §1.1.9/§1.2.1 checklist |
| **M7 – Web app** | Review & approval workflow, SSO/RBAC, dashboards | Core journeys pass E2E tests; accessibility checks pass (WCAG 2.2 AA target) |
| **M8 – Pilot-ready release** | Installer, docs, hardening | Security review with no critical findings; fresh install < 30 min on a clean machine |

Later (post-v1): CODESYS/TwinCAT/PLCopen, formal verification add-on, CRA SBOM/VEX fleet module, local-LLM explanations, AI-generated-code gate, insurer/auditor portal.

---

## 9. Engineering standards

- **Correctness first:** every analysis rule has a written specification, examples, and tests including negative cases.
- **Explainability:** every finding links to exact source locations and a human-readable evidence path.
- **Determinism:** stable ordering, no hidden randomness, versioned rule sets; output hash recorded in the evidence pack.
- **Performance targets:** typical mid-size project (e.g., 2,000 POUs) analysed in under 5 minutes on a normal laptop; incremental re-analysis much faster. Measure and record.
- **Security:** threat model (STRIDE) for the product in `docs/architecture/THREAT_MODEL.md`; least privilege; input hardening against malicious XML (XXE, billion laughs, huge files); signed updates; secrets management; secure defaults.
- **Privacy:** no telemetry by default; clear data-flow diagram showing that customer code stays local.
- **Liability-aware wording:** "flags", "suggests", "evidence"; never "certifies" or "guarantees".
- **Documentation:** public API docs, admin guide, user guide, rule catalogue, known limitations page.

---

## 10. UX and design standards (modern, high-class)

- Design for expert engineers: dense but calm, keyboard-friendly, fast, dark and light themes.
- Core journeys:
  1. **Connect project** (upload/export/repo link) → first analysis in minutes.
  2. **Map safety functions** (import risk assessment, guided mapping with suggestions, confidence shown).
  3. **Review a change** (pull-request style: changed networks/statements, rendered LAD/FBD diffs, affected safety functions, evidence paths, rule violations).
  4. **Approve with four eyes** (sign-off with reason, role checks).
  5. **Release & evidence** (generate signed manifest, attach to machine serial numbers, export technical-file section).
  6. **Audit view** (five-year intervention log, search, export).
- Visual safety-function traceability graph (sensor → logic → actuator) with highlighted impacted paths.
- German and English UI from the start.
- Create a small design system first (tokens, typography, components) and document it in `docs/product/DESIGN_SYSTEM.md`. Produce wireframes before building screens.

---

## 11. Evidence pack specification (draft — refine with research)

Each release evidence pack should contain at minimum:
- Machine/product identifiers, project name, version, serial-number range.
- SHA-256 of every analysed source artefact and of the compiled/downloaded program where available.
- List of safety functions with their mapped code elements.
- Diff summary vs previous release; affected safety functions with explanation paths.
- Rule-check results and accepted deviations with justification.
- Reviewer and approver identities, timestamps, signatures.
- Tool version, rule-set version, analysis output hash (for reproducibility).
- Cross-reference to MR Annex III §1.1.9/§1.2.1 and relevant ISO 13849/IEC 62061 clauses (verified wording only).
- Formats: signed JSON (machine-readable), PDF/HTML (human-readable).

---

## 12. Test corpus and success metrics

- Build `corpus/` from licensed public projects plus synthetic projects you write that mimic real machine patterns (guard doors, E-stops, light curtains with muting, two-hand control, mode selection, safe speed).
- **Seeded mutation suite:** automatically inject changes on and off safety paths; measure recall and false positives of impact analysis.
- Track metrics in `docs/STATUS.md`: parse coverage per format, slicing recall/precision, diff accuracy, analysis time, crash-free fuzzing hours.
- Business metrics to support validation: review time per safety-relevant change (before/after), defects caught, evidence-pack preparation time.

---

## 13. Support the founder's customer validation (in parallel)

The founder must validate demand before full build-out (target: ≥3 paid pilots or letters of intent at ≥€1k/month, ≥20 interviews). Help with:
- `docs/validation/ICP_AND_TARGET_LIST.md`: how to find machine builders (VDMA directories, trade fair exhibitor lists such as SPS Nuremberg and Hannover Messe, LinkedIn titles: "Leiter Steuerungstechnik", "Functional Safety Engineer", "CE-Koordinator").
- `docs/validation/OUTREACH.md`: short outreach messages in English and German.
- `docs/validation/INTERVIEW_GUIDE.md`: interview questions (current change process, time per safety review, how they will meet §1.1.9/§1.2.1, whether Git + signatures satisfy their notified body, incident costs, budget owner, willingness to pay at €1k/€2k/€4k per month).
- `docs/validation/CONCIERGE_PILOT.md`: how to deliver a manual analysis report from early scripts before the product exists.
- A simple landing-page draft and pilot offer one-pager.
- Go/no-go criteria recorded in `docs/validation/GO_NO_GO.md`.

---

## 14. Things to exclude from v1

Formal verification, CODESYS/TwinCAT (unless research shows they are the better wedge), cloud SaaS hosting, LLM-based decisions, PLC online access/live monitoring, writing code back to PLCs, generating PLC code, multi-tenant billing complexity, mobile apps.

---

## 15. Session continuity (very important)

Create and maintain:
- **`CLAUDE.md`**: short project summary, ground rules from Section 2, repo map, how to build/test, current phase, links to key docs. Keep it under ~150 lines.
- **`docs/STATUS.md`**: current phase, completed items, in-progress items, next steps, open questions for the founder, metrics table, last-updated date.
- **`docs/decisions/`**: one ADR per decision.
- **`docs/research/`**: never delete research; update with dated notes.

At the **end of every session**: update STATUS.md, commit, and print a short summary of what changed and what is next.
At the **start of every session**: read CLAUDE.md and STATUS.md first, then continue. Do not repeat completed research unless sources are older than 3 months or the founder asks.

---

## 16. Definition of done for v1 (commercially usable)

- Parses Siemens (SCL + LAD/FBD via SimaticML) and Rockwell (L5X ladder + ST) from the corpus and at least 3 real pilot projects.
- Computes safety-relevance sets and change impact with measured recall ≥95% on the seeded suite.
- Produces signed, reproducible evidence packs and a five-year audit log.
- Web review/approval workflow with SSO/RBAC; CLI for CI.
- On-prem, offline install in under 30 minutes; signed releases; SBOM for LogicProof.
- Documentation, known-limitations page, security review done.
- At least 2 pilot customers confirm measurable value.

---

## 17. First session actions (do these now, in order)

1. Create a task list for Phase 0 and Phase 1.
2. Create `CLAUDE.md` and `docs/STATUS.md` skeletons and commit them.
3. Run Phase 0 research topic by topic (4.1 → 4.8). Write each file as you go and commit after each one. Use many searches; follow primary sources; record every source.
4. Write `docs/research/00-SYNTHESIS.md`.
5. Stop at **GATE 0**: give the founder a concise summary (in simple English) with: what you confirmed, what you found was wrong in this brief, new ideas, biggest risks, and your recommendation for next steps. Wait for approval.
