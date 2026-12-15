# Risk-reduction plan: technical spikes before and during M1–M2

| | |
|---|---|
| **Status** | Proposed, pending GATE 2 |
| **Date** | 2026-12-15 |
| **Author** | Architecture agent, for the founder |
| **Related** | `docs/architecture/ARCHITECTURE.md` §23; master prompt §6.3 (7 hardest challenges); PRD §9 (limitations), §13 (risks); ADR-0002 to ADR-0020; `IR_SPEC.md`, `ANALYSIS_SPEC.md`, `EVALUATION_PLAN.md`, `THREAT_MODEL.md` (parallel workstreams) |

## 1. Purpose and rules

A spike is a **timeboxed experiment that answers one risky question with evidence**, before we build on top of the answer. Rules:

1. **Spike code is throw-away by default.** It lives on a branch under `spikes/<id>/`. Code may be promoted into `crates/` only through a normal reviewed PR with tests.
2. **Every spike ends with a short written result** (`docs/architecture/spikes/S-NN-result.md`): question, what we did, numbers, decision (go / change design / stop), follow-ups. ADRs are updated if the result changes a decision.
3. **Inputs are only permissive or self-authored corpus files** (POLICIES §3; research/08 corpus manifest). No customer data. No vendor DLLs or XSDs in the repo.
4. **Timeboxes are in focused engineering days** (founder + AI agents). If a spike hits its timebox without meeting its exit criteria, we stop and decide at a short review: extend once (max +50%), change design, or accept the risk with a documented limitation.
5. Spikes start after GATE 2 (production code rule). S-07b additionally waits for L-02.

## 2. Map: master prompt §6.3 challenges → spikes

| # | Challenge (master prompt §6.3) | Spike(s) | Related PRD risk |
|---|---|---|---|
| 1 | LAD/FBD semantics from vendor XML | **S-01** | R-08 |
| 2 | Vendor dialects and version differences | **S-02** | R-08, R-18 |
| 3 | Inter-procedural slicing across globals and scan cycles without exploding false positives | **S-03** | R-12 |
| 4 | Know-how-protected blocks | **S-04** | R-09 |
| 5 | Mapping safety functions to code with minimal manual effort | **S-05** | R-10 |
| 6 | Explaining results so safety engineers trust them | **S-06** | R-04, R-12, R-14 |
| 7 | Running TIA Openness exports reliably on customer machines | **S-07a**, **S-07b** | R-05, R-06 |
| — | Foundations other spikes depend on | **S-09** (hardened XML + canonical JSON), **S-08** (determinism), **S-10** (evidence + PDF), **S-11** (analyzer isolation) | NFR-010, NFR-020, NFR-022 |

## 3. Ordered plan

```mermaid
gantt
  dateFormat  YYYY-MM-DD
  axisFormat  %d %b
  title Spike order (focused engineering days; start date is a placeholder after GATE 2)
  section Foundation
  S-09 Hardened XML + canonical JSON + fuzz harness :s09, 2027-01-04, 4d
  section Frontends
  S-02 Dialects and versions (SimaticML, SD, SCL, truST) :s02, after s09, 8d
  S-01 LAD/FBD semantics (fold to equations) :s01, after s02, 8d
  S-04 Opaque and KHP blocks :s04, after s01, 3d
  section Analysis
  S-03 Cross-scan, cross-task slicing at scale :s03, after s04, 10d
  S-08 Determinism across OS and threads :s08, after s03, 3d
  S-05 SF mapping with minimal effort :s05, after s08, 5d
  S-06 Explanations engineers trust :s06, after s05, 5d
  section Evidence and platform
  S-10 Evidence signing, verify, PDF :s10, after s09, 4d
  S-11 Analyzer isolation and spool :s11, after s10, 3d
  section Ingestion
  S-07a Export runbook without Openness :s07a, 2027-01-04, 3d
  S-07b Openness agent prototype (after L-02) :s07b, after s07a, 8d
```

The Gantt shows dependency order only; S-07a, S-10 and S-11 can run in parallel with the frontend track. Total ≈ 64 focused days including S-07b (≈ 56 without it). Spikes S-09 → S-02 → S-01 → S-04 overlap with M1/M2 work: their promoted code is the start of `lp-xml`, `lp-st`, `lp-simaticml`, `lp-sd` and `lp-lower`.

### 3.1 Summary table

| Order | ID | Question | Timebox | Depends on | Blocks |
|---|---|---|---|---|---|
| 1 | S-09 | Can we read hostile XML safely and fast, with exact positions, and hash canonically? | 4 d | GATE 2 | everything that parses or hashes |
| 2 | S-02 | Can one namespace-keyed frontend set parse V15.1–V21 SimaticML, SIMATIC SD and SCL? Use truST or build our own? | 8 d | S-09 | M1, M2 |
| 3 | S-01 | Can we fold FlgNet and SD rungs into correct guarded equations? | 8 d | S-02 | M2 |
| 4 | S-04 | Do opaque/KHP blocks propagate correctly to "unknown" without flooding results? | 3 d | S-01 | M4 |
| 5 | S-03 | Can cross-scan, cross-task slicing meet recall ≥ 95%, FP ≤ 20% and < 5 min at 2,000 POUs? | 10 d | S-04 | M4, M5 |
| 6 | S-08 | Are results byte-identical across 100 runs, threads and OSs? | 3 d | S-03 | M5 acceptance |
| 7 | S-05 | Can deterministic rules suggest most I/O → SF links with honest confidence? | 5 d | S-03 | F-022 |
| 8 | S-06 | Do safety engineers understand and trust our evidence paths? | 5 d | S-03, S-05 | F-040 design |
| 9 | S-10 | Do DSSE/in-toto packs verify offline with standard tools; can Typst give PDF/A reproducibly? | 4 d | S-09 | M6-lite |
| 10 | S-11 | Does the no-network analyzer + file spool work on Docker, Podman and survive crashes? | 3 d | S-10 | M7 server |
| 11 | S-07a | Can a customer produce complete exports without our Openness code? | 3 d | TIA licence (founder) | J1 instructions, pilots |
| 12 | S-07b | Does a read-only Openness agent export reliably on real engineering PCs? | 8 d | **L-02 answered**, S-07a | F-003 |

---

## 4. Spike details

### S-09 Hardened XML reader, canonical JSON and fuzz harness (foundation)

- **Goal:** prove ADR-0004 and ADR-0005 in code before frontends depend on them.
- **Method:**
  1. `lp-xml` prototype on quick-xml with the limits in ADR-0004; line index for positions.
  2. Malicious-file set: XXE (external entity, parameter entity), billion laughs, quadratic blow-up, external DTD, deep nesting (10^5), 10^5 attributes, 100 MiB attribute, invalid UTF-8, BOM variants, namespace URI with line break.
  3. `lp-canon` prototype: RFC 8785 JSON with integer-only numbers; test vectors from RFC 8785 appendix for strings and key ordering.
  4. cargo-fuzz targets for `lp-xml` and `lp-canon` round-trips.
  5. Throughput on all permissive SimaticML/L5X samples (research/08 manifest, "May commit = Yes").
- **Exit criteria:**
  - every malicious file → a clean error within 1 s and < 100 MB memory;
  - 30 min fuzzing per target without crash or hang;
  - ≥ 50 MB/s event throughput on the reference laptop (ASSUMPTION; adjust after measuring);
  - canonical JSON matches RFC 8785 test vectors for supported value types;
  - `quick-xml` behaviours assumed in ADR-0004 (DocType event, no external resolution) confirmed by tests.
- **Timebox:** 4 days. **Dependencies:** GATE 2.

### S-02 Dialects and versions: SimaticML, SIMATIC SD, SCL (challenge 2)

- **Goal:** one handler registry keyed on namespace URI (FR-002); SD parsing; one SCL/ST parser; decide truST reuse (ADR-0003).
- **Method:**
  1. Handlers for `Interface/v3–v5`, `FlgNet/v3–v5`, `StructuredText/v2–v4` as observed (research/08 §1.1 table); unknown version → "unsupported version" error for that file.
  2. SCL token-stream rebuild (research/08 §1.3) → text; check lossless rebuild on all samples.
  3. Evaluate truST (`trust-syntax` and lexer) as a dependency: API stability, standalone use, SCL profile coverage on the corpus, licence files in the exact version (Apache-2.0 preferred). Time-boxed to 2 of the 8 days.
  4. Our own rowan CST parser prototype for SCL if truST is not adopted.
  5. SD `.s7dcl` reader: pragmas, interface, `RUNG`/`wire#` structure, SCL bodies; `.s7res` YAML and the XML `<root />` variant.
  6. Edge cases 1–19 from research/08 "Parser edge cases".
- **Exit criteria:**
  - 100% of permissive SimaticML samples V15.1–V21 either parse or fail with a correct, specific error (corrupted namespace, duplicate UId);
  - SCL rebuild is byte-identical to the expected text on all SCL samples;
  - ≥ 95% of SCL/ST bodies parse without error (M1 bar), every IR node with `file:line:col`;
  - all SD samples parse, including out-of-order wire references;
  - written decision on truST: depend, fork, or reference-only, recorded in ADR-0003.
- **Timebox:** 8 days. **Dependencies:** S-09.

### S-01 LAD/FBD semantics from SimaticML and SD (challenge 1)

- **Goal:** fold FlgNet graphs and SD rungs into guarded equations that match hand-written expectations (FR-012).
- **Method:**
  1. Build the common graph form (operand nodes, instruction nodes with named pins, hyperedge wires; research/08 "Implications" 1).
  2. Fold: series → AND, parallel → OR, negation per pin, coils, S/R coils, SR/RS dominance, P/N edges with explicit memory, timers/counters as stateful ops, EN/ENO guards, jumps/labels as guards, coil chaining, fan-out wires.
  3. Instruction catalogue v0 for the instructions in the samples plus ESTOP1, FDBACK, ACK_GL, TWO_H_EN (pins only; semantics as dependence, not timing).
  4. **10 hand-verified networks** (spike target; M2 needs ≥ 30): at least 3 F_FBD (jmeyer V16), 3 LAD V21 (Sparkz400), 2 SD rungs (Chamoswor/Wayan), 2 self-authored with jumps and S/R.
  5. Write down open semantics questions for vendor-doc checking: FlgNet evaluation order inside one network; SR/RS dominance (research/08 marks both `UNVERIFIED`).
- **Exit criteria:**
  - 10/10 networks produce exactly the expected guarded equations; every equation node carries its source `UId`;
  - unknown instructions produce opaque ops and coverage gaps, never identity;
  - list of semantics questions with a plan to answer each (TIA test project, vendor manual);
  - estimate for reaching 30 networks in M2.
- **Timebox:** 8 days. **Dependencies:** S-02; TIA Portal licence for self-authored networks (founder purchase; ASSUMPTION it is available).

### S-04 Know-how-protected and opaque blocks (challenge 4)

- **Goal:** opaque units (KHP blocks, `EncodedData` AOIs, STL, GRAPH, unknown instructions) are represented with their declared interface and make dependent SFs **unknown**, without making everything unknown.
- **Method:**
  1. Self-authored TIA project with one KHP FB (export with interface only; research/08 notes no public KHP sample exists) and one STL block.
  2. Opaque semantics: all outputs depend on all inputs plus hidden state (FR-013, FR-016).
  3. Synthetic project: 10 SFs, one opaque block on the path of 2 SFs; change an input of the opaque block; change something unrelated.
- **Exit criteria:**
  - exactly the 2 SFs become *unknown* when the opaque block's inputs change; the other 8 keep precise verdicts;
  - coverage report lists the block, its reason and its effect per SF (FR-017);
  - the export of a KHP block is documented (what is visible, what is not), with a fixture in the corpus.
- **Timebox:** 3 days. **Dependencies:** S-01; TIA licence.

### S-03 Cross-scan, cross-task slicing at scale and precision (challenge 3)

- **Goal:** confirm the ScanDG design (research/03 §B) meets NFR-001/003 and the M4 quality bars, and choose between full instance expansion and per-type summaries.
- **Method:**
  1. `tools/corpus-gen` v0: synthetic Siemens-like projects at 200 / 2,000 / 10,000 POUs with shared FBs, many instances, 3 cyclic OBs of different priorities, one F-runtime group, globals, HMI-writable tags, a few opaque blocks.
  2. Seeded safety paths (known ground truth) per EVALUATION_PLAN.md.
  3. Build ScanDG with all edge kinds; compute backward slices for 50 SFs; measure time, memory, recall, FP rate.
  4. Compare: (a) full instance-tree expansion, (b) per-FB-type summary edges, (c) hybrid.
  5. Measure the FP contribution of cross-task edges (preemption assumed) and of region-level "may-write" for indirect addressing.
- **Exit criteria:**
  - 2,000-POU project: parse → slices for 50 SFs in **< 5 min** and **≤ 8 GB** on the reference laptop (NFR-001/003), with ≥ 2 min headroom, or a written plan to get there;
  - recall ≥ 95% on seeded paths; FP rate measured and ≤ 20%, or the main FP sources identified with a mitigation that keeps soundness;
  - chosen instance strategy recorded in ANALYSIS_SPEC.md;
  - shortest evidence path computed in < 1 s per finding.
- **Timebox:** 10 days. **Dependencies:** S-04 (opaque semantics), EVALUATION_PLAN.md seeding rules.

### S-08 Determinism across OS and threads (foundation)

- **Goal:** prove FR-042 early so it never becomes a late surprise.
- **Method:** run the S-03 pipeline 100 times on Linux and Windows CI runners with shuffled input order and thread counts 1–16; enable the clippy `disallowed-types`/`disallowed-methods` set; diff any mismatching outputs.
- **Exit criteria:** 100/100 identical output hashes on both OSs; lint set active in CI; any found non-determinism has a root cause and a regression test.
- **Timebox:** 3 days. **Dependencies:** S-03.

### S-05 Safety-function mapping with minimal effort (challenge 5)

- **Goal:** deterministic, explainable suggestions for I/O → SF links (F-022) that reduce mapping effort to below one day per machine type (R-10 early warning).
- **Method:**
  1. Synthetic projects with an SF register (CSV template) and realistic naming (German and English tag names and comments; F-I/O channel naming).
  2. Rule set v0: exact/normalised name match, comment tokens, address match from the register, F-I/O channel ↔ sensor ID, F-system instruction pattern (e.g. ESTOP1 inputs/outputs), dataflow proximity from known SF outputs.
  3. Confidence classes with written rationale; fixed, documented tie-breaks.
  4. Measure precision/recall of suggestions against ground truth; time a walkthrough with the founder acting as P1.
- **Exit criteria:**
  - "high" confidence suggestions: precision ≥ 90% (ASSUMPTION target);
  - ≥ 60% of true links suggested at medium or high confidence (ASSUMPTION target);
  - same inputs → same suggestions in the same order (FR-022);
  - orphan detection works (FR-023);
  - list of what real projects must show us (validated in concierge pilots).
- **Timebox:** 5 days. **Dependencies:** S-03 (dataflow), concierge census data if available.

### S-06 Explanations engineers trust (challenge 6)

- **Goal:** find an evidence-path presentation that a safety engineer can check against TIA quickly.
- **Method:**
  1. Render 6 example findings (direct, standard-code feeder, next-scan, cross-task, via instance, unknown due to opaque block) as: hop list with source links, rendered network snippets, and a small graph.
  2. Paper/HTML prototype using DESIGN_SYSTEM.md tokens.
  3. Sessions with the FS advisor and ≥ 3 controls/safety engineers (from interviews or pilots): "verify this path in TIA", "would you sign based on this?".
- **Exit criteria:**
  - participants verify a path in TIA in ≤ 5 minutes on average (ASSUMPTION target);
  - ≥ 2 of 3 engineers say they would accept the explanation as input to their impact analysis;
  - list of required wording and UI changes fed into DESIGN_SYSTEM.md and FR-036 rendering.
- **Timebox:** 5 days (plus scheduling time). **Dependencies:** S-03, S-05; FS advisor recruited (ADR-0001 §5).

### S-10 Evidence signing, offline verification and PDF (foundation)

- **Goal:** prove ADR-0009 and ADR-0020.
- **Method:**
  1. DSSE envelope + in-toto Statement v1 for an analysis run; Ed25519 with `verify_strict`; ECDSA P-256 variant.
  2. Verify with our verifier **and** with an independent script using only standard tools (OpenSSL or a small Python script) following `VERIFY.md`.
  3. Tamper tests: change one byte in each element, the manifest, a signature.
  4. Key rotation: sign with key A, rotate to B, verify old pack with stored A.
  5. Typst: generate a record PDF with SVG diagrams; PDF/A-2b; check PDF/A-3 embedding of the JSON; test whether two renders are byte-identical when the document date is fixed.
- **Exit criteria:**
  - independent verification succeeds; every tamper case fails with the element named (FR-063);
  - rotation keeps old packs verifiable (NFR-025);
  - PDF/A-2b output validates in an open-source PDF/A validator (tool chosen during the spike; licence checked);
  - written answer: are Typst PDFs byte-reproducible, and can Typst be embedded as a library?
- **Timebox:** 4 days. **Dependencies:** S-09.

### S-11 Analyzer isolation and spool protocol (foundation)

- **Goal:** prove ADR-0006 on Docker and rootless Podman.
- **Method:** minimal `lp-server` and `lp-analyzer` containers; spool protocol from ARCHITECTURE §4.2; analyzer with `network_mode: none`, read-only rootfs, `cap_drop: ALL`; kill tests at every step; a test that the analyzer cannot open any socket.
- **Exit criteria:**
  - jobs complete on Docker and rootless Podman (RHEL 9 or equivalent);
  - killing either process at any step leaves no half-imported result (NFR-041);
  - socket attempts from the analyzer fail (NFR-022);
  - end-to-end job overhead < 1 s.
- **Timebox:** 3 days. **Dependencies:** S-10 (result signing path).

### S-07a Export runbook without Openness (challenge 7, part 1)

- **Goal:** customers can produce complete inputs with no code from us, so v0.5 and pilots do not depend on L-02.
- **Method:** on our own licensed TIA V19/V20/V21 installs (POLICIES §5.2.2) with a self-authored project including F-blocks: try VCI with SimaticML and SIMATIC SD export settings; check which objects appear (F-blocks, F-DBs, tag tables, KHP interface, HW config if any); document steps with screenshots of our own project; same for a Studio 5000 L5X export later (M3).
- **Exit criteria:**
  - EN/DE runbook for J1 step 2, per TIA version;
  - matrix of what each path exports (incl. whether F code blocks export to SD, research/08 open question 4);
  - known gaps listed in PRD §9.2 terms (L7, L8).
- **Timebox:** 3 days. **Dependencies:** TIA Portal licences (founder purchase; ASSUMPTION), STEP 7 Safety option.

### S-07b Openness agent prototype (challenge 7, part 2; gated)

- **Goal:** reliable, read-only export on real engineering PCs (ADR-0016).
- **Start condition:** **L-02 answered positively by counsel** (ADR-0001). Not before.
- **Method:** net48 console app per ADR-0016 on our own TIA installs; export all block types, tag tables, UDTs; read per-block F-signatures; API allowlist check; test on V19, V20, V21; run on a locked-down Windows profile in the "Siemens TIA Openness" group; measure time for a 2,000-block project; failure modes (TIA dialogs, licence prompts, inconsistent blocks).
- **Exit criteria:**
  - exports are identical in content to manual VCI exports for the same project (modulo documented differences);
  - allowlist test passes and fails correctly on a deliberately added write call;
  - 2,000-block export < 15 min (ASSUMPTION target);
  - documented failure modes with user-facing messages.
- **Timebox:** 8 days. **Dependencies:** L-02, S-07a.

---

## 5. Risks this plan does not retire

| Risk | Why not | Where handled |
|---|---|---|
| Real-project constructs differ from synthetic and public samples | Only pilots give real exports | M0 concierge census (ARCHITECTURE §24); pilot exports under NDA |
| Rockwell semantics (`UNVERIFIED` docs) | Rockwell is last in v1 (ADR-0001) | Manual doc review before M3; separate spike at M3 start |
| Assessor acceptance of the T2-style argument | Not technical | FS advisor; R-04 |
| Patent FTO | Legal | L-16, counsel |
| Willingness to pay | Commercial | Validation workstream |

## 6. Reporting

Each spike result updates: the relevant ADR (if a decision changes), `docs/STATUS.md` metrics (parse coverage, recall, FP, time), and this plan's status column (to be added when spikes start).
