# LogicProof — Status

**Last updated:** 2026-12-16
**Current phase:** M8 passed (Linux-only concierge pilot). Next: first pilot preparation and the open conditions of ADR-0030
**Next gate:** none defined after M8 in the master prompt; first concierge pilot (founder: NDA, real exports)

## Task list

### Phase 0 — Research
- [x] 4.1 Regulation and standards → `docs/research/01-regulation.md`
- [x] 4.2 PLC ecosystems and file formats → `docs/research/02-plc-formats.md`
- [x] 4.3 Program analysis techniques → `docs/research/03-analysis-techniques.md`
- [x] 4.4 Competition deep-dive → `docs/research/04-competition.md`
- [x] 4.5 Open source and corpus → `docs/research/05-oss-and-corpus.md`
- [x] 4.6 Patents / FTO (preliminary) → `docs/research/06-ip.md`
- [x] 4.7 Users and workflows → `docs/research/07-users-workflows.md`
- [x] 4.8 Synthesis → `docs/research/00-SYNTHESIS.md`
- [x] GATE 0 passed 2026-12-15: founder approved proceeding with the recommended direction (Siemens-first safety change-impact & acceptance assistant) and asked for parallel agent-driven execution

### Phase 1 — Product rethink (after GATE 0)
- [x] `docs/product/01-concept-exploration.md` (8 reframes scored)
- [x] `docs/product/02-PRD.md`
- [x] GATE 1 passed 2026-12-15. The founder delegated the decisions; see `docs/decisions/ADR-0001-gate1-product-scope.md`

## Completed
- 2026-12-15: Repo skeleton, `CLAUDE.md`, `docs/STATUS.md`, master prompt saved.

- 2026-12-15: Phase 0 research complete. `docs/research/00`–`07` written. Process: a deep-research workflow (3-vote claim verification), 5 focused research passes, and lead re-verification of load-bearing facts (OJ EN/DE text, Siemens V21.1 safety manual, GitHub, patent page, arXiv, IEC webstore).

- 2026-12-15: Phase 1 complete, with these deliverables:
  - concept exploration and PRD (`docs/product/`);
  - customer-validation pack (`docs/validation/`);
  - legal briefing pack (`docs/legal/FTO_BRIEF.md`, `LICENSE_REVIEW_BRIEF.md`, `POLICIES_DRAFT.md`; questions L-01 to L-29);
  - gap-closing research (`docs/research/09-gap-closing-log.md`);
  - public format-sample study (`docs/research/08-format-samples.md`, 117 samples studied, none committed).

- 2026-12-15: Phase 2 complete, with these deliverables:
  - ARCHITECTURE, RISK_REDUCTION_PLAN, IR_SPEC, ANALYSIS_SPEC, INSTRUCTION_SEMANTICS, THREAT_MODEL;
  - ADR-0002 to ADR-0020;
  - docs/security/*;
  - DESIGN_SYSTEM and wireframes (private preview: https://claude.ai/artifact/5vYKE86kSwfj23jsLcmAre);
  - EVALUATION_PLAN and the corpus schema.
- 2026-12-15: GATE 2 passed (the founder delegated the decision). Founder-only items stay open: release root-key custody, and the CRA support period with counsel.

- 2026-12-15: Consistency review done (`docs/architecture/CONSISTENCY_REVIEW.md`, 39 fixes). ADR-0002..0020 Accepted; GATE 2 decisions D-01..D-12 recorded in `docs/decisions/ADR-0021-gate2-decisions.md`. D-02 and D-03 remain open for founder/counsel.

- 2026-12-15: Phase 3 foundation complete. Cargo workspace (all ARCHITECTURE §21 crates as skeletons), hardened `lp-xml`, `lp-canon` (RFC 8785, domain-separated SHA-256 incl. `record`/`audit.entry`), axum `/healthz`, Vite/React web skeleton with EN/DE, justfile, fuzz targets, CI workflow, cargo-deny. Lead re-ran `cargo test` (85 passed) and clippy (clean). GitHub CI not yet observed. Open: no secret scan in CI yet (gitleaks), L-40 (`lru-cache`, BlueOak-1.0.0, dev-only).

- 2026-12-15: M0 concierge tooling complete (`tools/concierge/`): inventory, xref, trace, diff, impact, report, census_export; stdlib Python, offline, hardened XML (DOCTYPE/ENTITY refused, size/depth caps), deterministic output with input hashes. 39 tests on synthetic fixtures pass (re-run by lead). Format details marked UNVERIFIED are listed in `tools/concierge/README.md` and must be checked against real pilot exports.

- 2026-12-15: M1 parts A and B merged. `lp-ir` (types, canonical forms, hashes; 19 design decisions and 7 open questions in `crates/lp-ir/DESIGN_NOTES.md`; golden hashes match an independent Python script). `lp-st` (ST/SCL lexer + lossless parser; S-02: build our own, truST/IronPLC reference-only, recorded in ADR-0003; fuzz 648k runs / 15 min, no crash). Lead re-ran after merge: 161 tests pass, clippy, fmt, cargo deny clean.

- 2026-12-15: M1 parse coverage measured (`crates/lp-st/COVERAGE.md`): 23 public MIT/Apache repos (licences checked at pinned commits; nothing committed). In-scope IEC ST + Siemens SCL: 442/470 → 470/470 after 28 parser fixes (with self-authored fixtures); 97.9% if 12 files judged invalid are counted as failures. Caveats: scope boundary set during triage; only 134 SCL files, mostly hobby/tool code, no native safety exports; new SCL forms UNVERIFIED. Excluded: Siemens LGF/LSafe library code inside MIT repos (L-41) and OSCAT code (L-11/L-15). Lead re-ran after merge: 166 tests pass, clippy/fmt/deny clean.

- 2026-12-15: M1 part C merged: ST/SCL → LPIR lowering (`lp-lower`, decisions in `crates/lp-lower/DESIGN_NOTES.md` incl. lead decisions), minimal symbol scope (`lp-model`), `logicproof ir` CLI. Fuzz `st_lower`: one crash found and fixed (invalid UTF-8 offset), final run 39,645 runs / 631 s clean. Lead re-ran after merge: 207 tests pass, clippy/fmt/deny clean; CLI checked on a sample (unknown callee → Top effects + warning).

- 2026-12-15: **M1 gate passed** (delegated; `docs/decisions/ADR-0022-m1-gate.md`). `st_parser` fuzz 3,638,681 runs / 1,811 s clean. Caveats carried to M4: no native TIA safety export parsed yet; UNVERIFIED SCL facts.

- 2026-12-15: M2 part C merged: `lp-catalog` (133 entries: 61 Siemens incl. 8 F-system, 51 Rockwell, 21 generic; strict fail-closed loader; status levels never above INSTRUCTION_SEMANTICS; content hash via new additive `catalogue` hash kind, adopted in IR_SPEC §11). Spec inconsistencies logged in INSTRUCTION_SEMANTICS §4.1. Lead re-ran: 239 tests, clippy/fmt/deny/determinism clean.

- 2026-12-15: M2 part B merged: `lp-sd` reads `.s7dcl`/`.s7res` into LPIR (decisions SD-01..SD-17 in `crates/lp-sd/DESIGN_NOTES.md`). SD graphical networks are one provisional opaque op per network with a content digest (IR-39) until a differential test against SimaticML passes. No YAML crate (panic paths, attack surface): hardened subset reader. Safety class only from `S7_Safety` or F-instructions, else unknown. lp-lower fix: member pragmas on the preceding line were silently dropped. Local measurement (public MIT/Apache samples, not committed): 288 graphical networks, none failed to parse; 2 files blocked by an lp-st gap (keyword `Type` as member name). Fuzz `sd_reader`: one crash fixed; 63,698 runs / 661 s clean. Lead re-ran: 276 tests, clippy/fmt/deny/determinism clean.

- 2026-12-15: M2 part A merged: `lp-simaticml` (namespace-keyed handlers, FB/FC/OB/DB/UDT/tag tables, KHP → opaque, SCL token rebuild, STL/GRAPH opaque) and S-01 LAD/FBD folding in `lp-lower/src/graph` using `lp-catalog`. S-01: 12 synthetic + 9 public networks match hand-derived equations; 48/49 public sample files read without blocking diagnostics (local only). Fuzz `simaticml_reader` 316,769 runs / 621 s clean. Lead fixed an `lp-xml` `skip_element` bug (pending end tag after text; regression test; xml_reader fuzz 4.9M runs / 121 s clean). Lead re-ran: 317 tests, all gates clean.
- 2026-12-15: **M2 gate not yet met:** master prompt needs hand-verified semantics on ≥30 representative networks; 21 so far, no own vendor exports (no TIA licence). Agent started to reach ≥30 with reproducible public-sample checks and to align SCL/graph catalogue ids.

- 2026-12-15: **M2 gate passed** (delegated; `docs/decisions/ADR-0023-m2-gate.md`): 49 hand-verified SimaticML networks (31 public native exports, reproducible manifest re-checked by lead; 18 synthetic), SCL and LAD/FBD share catalogue ids. Caveats carried forward: no own vendor exports (L-42), V18–V20/F_LAD synthetic only, SD graphical networks provisional.

- 2026-12-16: M2 follow-ups merged: SCL/SD `NAMESPACE` (public sweep: 1,237 files 949 → 1,171 ok; remaining 66 = 36 non-SimaticML XML + 30 S7-GRAPH; non-namespaced outputs unchanged), `F_TRIG` E-OBS from public V21 export (catalogue 2026.12.1), CI fuzz smoke for `st_lower`/`sd_reader`. Namespaced type key adopted in IR_SPEC §9.1. Lead re-ran: 336 tests, all gates, public-sample check.

- 2026-12-16: M4 prep merged: `lp-intake` (safe folder walk: no symlinks, hostile-name and collision checks, tighten-only limits, SHA-256 per file, content-based format detection; ZIP not supported) and `lp-model` project linking (multi-pass scope merge, SIK-based duplicate/conflict detection fail-closed, cross-file UDT layouts, call graph with Top for unknown callees, instance tree, IR-19 alias model, OB tasks, inferred F-runtime groups with confirmation warning, per-POU task sets FR-018); `logicproof ir|inventory <folder>`. Public samples: 6 folders link deterministically in 2–3 passes; mixed-variant folders block as intended. Fuzz `intake_link` 17,743 runs / 331 s clean (added to CI smoke). Lead re-ran: 362 tests, all gates.

- 2026-12-16: M4 part B merged: `lp-safety` — safety boundary with evidence (F-units, F-DBs, F-I/O candidates until confirmed, F-runtime groups NOT CONFIRMED until in hints, standard data read by the safety program §c.3 with completeness flag), strict SF register (`logicproof.sf-register/1`, new additive `sf.register` hash kind), rule-based suggestions SG-01..05 (no ML; never criteria until confirmed, FR-022), strict hints file, criteria; CLI `logicproof safety boundary|suggest|check`. Lead re-ran: 391 tests, all gates; wording test bans "certif/guarantee/ensures/proves".

- 2026-12-16: M4 core merged: `lp-graph` (ScanDG, ANALYSIS_SPEC §b; invariants checked fail-closed; decisions G-01..G-16) and `lp-slice` (backward/forward slices to a fixpoint, modes ci / ci+refine (default) / is, tiers precise ⊆ unmerged ⊆ unwidened ⊆ all, Dijkstra witness paths, feeder trace §e; criteria types now owned by lp-slice); CLI `logicproof slice`. Spike S-03 (`crates/lp-slice/SPIKE_S03.md`): recall 100 % on synthetic seeded paths; "affected" FP 0 % in ci+refine (71 % in plain ci); 2,000 POUs/65k ops in 64 s / 1.9 GB, 159k ops in 204 s / 4.7 GB. Lead re-ran: 425 tests (+5 ignored), all gates, public-sample check; ran `slice --boundary --feeders --witness` on the plant fixture.
- 2026-12-16: **M4 gate passed with open conditions** (delegated; `docs/decisions/ADR-0024-m4-gate.md`): same-author synthetic corpus only; feeder trace vs Siemens §11.9 list needs a pilot project; "unknown"-tier flood from missing blocks must be reported once in M5; 159k-op headroom 96 s (< 120 s). ANALYSIS_SPEC §d.3 records the ci+refine implementation.

- 2026-12-16: M5 part A merged: `lp-diff` (§f.1–§f.7: SIK/sem-hash/Dice unit matching with renames, LCS network alignment, op-level edits, all §f.5 categories, restart-only/timing tags, graph-independent seeds; noise suppression; `logicproof.diff/1` canonical JSON; decisions DF-01..DF-18) and `lp-impact` (§g: rules V1–V5 + device rule, qualifiers, unknown never collapses, explanation paths via lp-slice witnesses, unchanged-but-affected, input-set changes, unresolved calls reported once; decisions IM-01..IM-15); CLI `logicproof diff|impact` (exit 0 = nothing to review, 1 = findings). 30+ spec oracles covered with synthetic fixtures. Lead re-ran: 484 tests (+5 ignored), all gates; demo on the press fixture: comment/layout edit gives 0 changes, one logic edit flags SF-03 affected with path, SF-01 not affected.

- 2026-12-16: M5 part B merged (closes ADR-0024 conditions 4, 6 and the slice side of 3a): perf fixes in lp-graph (alias-global linking per call site via root index), lp-lower (SIK index, no DB member copies), lp-slice (one-pass tiers, targeted witness search, bitsets); outputs byte-identical before/after. 2,000 POUs / 159k ops: 207 s → **88.8 s** parse→slices (lead re-run; 4.5 GiB peak), 65k ops 64 s → 34.6 s. `lp_slice::Incompleteness` (project and per-slice summary of unresolved calls, variable indices, opaque contributors). `logicproof slice` streams. SCL `#FcName :=` now lowers to the return value (UNVERIFIED TIA meaning; `unit.sem` changes only for such FCs). Lead re-ran: 494 tests (+5 ignored), all gates.

- 2026-12-16: M5 part C merged: `crates/lp-eval`, an independent evaluation (agent did not read analysis code): 3 synthetic machines (robot cell, two-hand station, press), 122 labelled elements, 882 seeded mutations (MO-01..MO-20), 20 % hold-out; `ci_subset` in CI. Open: recall 100 % (403/403), Q-07 26.1 %, deterministic 706/706, noise 0/88 failures. Hold-out: recall 100 % (102/102), Q-07 25.0 %. Lead re-ran both: identical; reproduced F-2 by hand.
- 2026-12-16: **M5 gate passed with open conditions** (delegated; `docs/decisions/ADR-0025-m5-gate.md`): recall and determinism met; FP 26 % above the 20 % target, almost all from F-2 (uncalled blocks analysed as running); six conservative-side findings F-1..F-6 to fix before v0.5.

- 2026-12-16: M5 fixes merged (ADR-0025 conditions 1–6 and 8 closed; addendum): uncalled code not executed when the task model is confirmed (reported as "changed but not called"), group main call = group activation, DB member granularity in SD networks, timer-preset change = one `timing` record, complete empty OB = empty body, `ANALYSIS_VERSION` in all outputs, `unknown` verdicts explain what is missing. Lead re-ran: 512 tests (+7 ignored), all gates; open set recall 100 %, Q-07 0.0 %; hold-out recall 100 %, Q-07 0.0 %, unexpected unknown 0.0 %. Hold-out no longer fully blind → fresh hold-out at the next eval gate.

- 2026-12-16: M6-lite merged: `lp-evidence` — signed change record (DSSE + in-toto v1, Ed25519 via `ed25519-dalek`, BSD-3-Clause), offline `verify` with 26 checks incl. analysis re-run, hash-chained audit log with signed checkpoints; CLI `keygen|record|verify|audit`. Tamper tests: exhaustive byte flips, every signed field, input files, audit log. MR 1.1.9/1.2.1 mapping table (quotes checked against research/01).
- 2026-12-16: M5 §h/§i merged: revalidation-scope suggestion (rules S1–S8; unknown suggests at least what affected would) and reconciliation with a typed vendor-compare list (`logicproof.vendor-compare/1`, explicitly not a vendor format; findings R1–R4 blocking); `impact --revalidation|--vendor-compare`. Lead re-ran after both merges: 575 tests (+7 ignored), all gates; demo: record → verify 24/24 ok; AND→OR after signing → 5 FAILED; 1 bit flipped → signature FAILED.
- 2026-12-16: **M6-lite gate passed** (delegated; `docs/decisions/ADR-0026-m6-lite-gate.md`); conditions: bind the vendor-compare list into `record` before v0.5; full pack, server key, PKCS#11, retention and FS-advisor review in v1.

- 2026-12-16: M7 first slice merged: lp-server (localhost by default; projects, change analysis from allowlisted folders run in-process, review states, four-eyes `lp.four-eyes.default@1` incl. author and sender-back refused, re-auth + reason for approval, re-run before signing, signed record via lp-evidence, hash-chained audit log, security headers), lp-auth (Argon2id via RustCrypto `argon2`, sessions, CSRF, lockout, RBAC matrix, OIDC stub), web app screens (login, projects, analysis review with verdicts, paths, re-tests, approval, record download, EN/DE). Lead re-ran: `just ci` (606 Rust tests, 18 Vitest), `just e2e` 4/4 (Playwright + axe WCAG 2.2 AA: 0 violations in light theme). Deviations: analysis in-process (not the lp-analyzer sandbox, ADR-0006), file storage instead of PostgreSQL (ADR-0007), third copy of the analysis pipeline.

- 2026-12-16: M7 second slice merged: `lp-pipeline` (one analysis pipeline for CLI and server; outputs byte-identical), `record-binding/2` binds the vendor-compare list (closes ADR-0026 condition 1), signed `approval/v1` statement + `verify --approval`, audit codes for project/user creation, dashboard, user and member admin UI. Lead re-ran: `just ci` (623 Rust tests, 25 Vitest), `just e2e` 8/8 incl. keyboard-only approval, axe light+dark EN/DE 0 violations, 320 px reflow.
- 2026-12-16: **M7 gate passed with open conditions** (delegated; `docs/decisions/ADR-0027-m7-gate.md`): manual screen-reader pass, real SSO, `approval/v2` without display name (personal data), audit offline user creation, analysis behind lp-analyzer sandbox (M8), German review.

- 2026-12-16: M3 Rockwell merged: `lp-l5x` (L5X → LPIR: tags/aliases/UDTs/AOIs/tasks, RLL rungs folded like LAD, ST via lp-st adapter, FBD/SFC and protected content opaque), declared L5X tasks in lp-model (LM-19), AOI instance storage in lp-graph, catalogue 2026.12.2 (NEQ/ADD/SUB/MUL/DIV, sources = public MIT samples; Rockwell manuals blocked HTTP 403), fuzz `l5x_reader`. Public coverage 98.9 % (562/568, 42 repositories; lead re-ran). Lead hand-checked 7 public rungs. `just ci`: 647 Rust tests (+8 ignored).
- 2026-12-16: **M3 gate passed with open conditions** (delegated; `docs/decisions/ADR-0028-m3-gate.md`): Rockwell manuals need manual download (L-45), GuardLogix standard-writes-safety flag and alias use in lp-safety before Rockwell pilots; licence questions L-43..L-45.

- 2026-12-16: M8 part A merged: `lp-analyzer` worker process per analysis job + `lp-spool` job protocol (inputs copied, empty env, timeout and Linux memory kill, output caps, strict import; lp-server links no parser), 202 jobs polled by the web app, `approval/2` without display name, offline `user-add` audited, server binds the authenticated author as vendor-list typist. Lead re-ran: `just ci` 671 Rust tests (+8 ignored), `just e2e` 8/8. ADR-0029 accepts the child-process boundary for v0.5 (amends ADR-0006) and closes ADR-0027 conditions 3 and 4.

- 2026-12-16: M8 part B merged: in-analyzer sandbox on Linux (rlimits, no-new-privs, Landlock fs/net/scope, seccomp; `required` by default, server refuses to start without it; Windows not implemented → best-effort only), signed reproducible offline bundle (`just bundle`, DSSE manifest, `logicproof verify-bundle`), idempotent `install.sh`/`uninstall.sh`, hardened systemd unit (`systemd-analyze security` 1.2 OK), CycloneDX SBOMs, OpenVEX skeleton, `deploy/README.md` operator guide. Lead re-ran: `just ci` 683 Rust tests (+8 ignored), `just e2e` 8/8, `just bundle`, `just fresh-install-test` 1.3 s (empty prefix, env -i, loopback-only netns; not a different distro or systemd as PID 1); one byte changed in the bundle → verify-bundle FAILED, install.sh refused.

- 2026-12-16: Second independent hold-out (`holdout2`) merged: new evaluator, 5 new SYNTHETIC machines (PAL, MIX Siemens; GLX, PRT L5X; DUO two F-runtime groups), 652 mutations, frozen corpus, `crates/lp-eval/RESULTS_HOLDOUT2.md`. Lead re-ran: identical `pairs.tsv`. Q-06 recall 99.8 % (546/547); Q-07 9.7 % overall but **Rockwell 26.9 %** (fails ≤20 %); noise failures 8/59; unexpected unknown 6.5 % (fails ≤5 %); PRT base vs copy unknown. **One safety-relevant miss (F-3), reproduced by the lead:** a change to a safety TIMER preset in L5X tag data (500→2000) is not in the semantic model ("No semantic changes"). Findings F-1..F-9 went to a fix agent; after the fixes, `holdout2` is no longer blind.

- 2026-12-16: M8 independent security review merged (`docs/security/M8_SECURITY_REVIEW.md`): **0 Critical, 1 High, 6 Medium, 7 Low, 5 Info**. Lead reproduced the High (F-01): with every sandbox layer enforced, analyzer code could still chmod a 0600 file outside the sandbox to 0644 and lower the server's resource limits (parent then crashed). Mediums: login lockout race (F-02), unbounded parallel Argon2 (F-03), unbounded lockout table (F-04), one admin can produce a four-eyes approval with two accounts (F-05, SR-044 missing), input-root symlink TOCTOU (F-06), audit-log truncation undetected (F-07, SR-040 missing). M8 gate waits for the fixes and a re-check.

- 2026-12-16: holdout2 findings fixed and merged (`lp-analysis/2`, catalogue 2026.12.3): F-1 equal protected L5X content established by `SignatureID` + encoded SHA-256 + equal `unit.sem` (IM-19); F-3 L5X tag data and nested Siemens start values in the model, DB `BEGIN` start values now seeded (DF-25, was lost); F-4 L5X code no declared task runs widened (`V3 not-scheduled`), handler programs executing; F-5 task moves seed only the moved program (+ `timing` record); F-6 IEC timer instance family (E-UNV, widened) and paths only through unknown callers → V3; F-7 startup-code changes `restart-only`; F-8 moved statements in straight-line text networks (partly: DUO-119 still affected); F-9, F-2 documented (ANALYSIS_SPEC AL-10, AL-11 + design note); O-1 qualifier wording. Re-run (release): open and holdout unchanged (Q-06 100 %, Q-07 0 %); holdout2 Q-06 99.8 % → 100 %, Q-07 9.7 % → 0.0 % (Rockwell 26.9 % → 0 %), noise 8 → 1 (GLX-167 = evaluator error E-1), unexpected unknown 6.5 % → 6.1 %. Hold-out labels untouched. Lead re-ran gates (704 Rust tests) and all three sets with the same numbers; F-3 repro now `affected (restart-only)` with a path, PRT copy `not affected` exit 0.

- 2026-12-16: M8 security fixes merged (ADR-0031; fix status in `docs/security/M8_SECURITY_REVIEW.md` §7): F-01 seccomp denylist (chmod/chown/xattr/utime, readlink, prlimit/setpriority/sched on other processes, SysV IPC, setuid family …), output caps; F-02..F-04 atomic lockout reservation, at most min(CPUs,4) parallel Argon2 + 503, names ≤64 bytes, bounded lockout table; F-05 `four-eyes.same-admin` + optional `two_admin_rule` + account history on the approval; F-06 fd-based capture (`openat` + `O_NOFOLLOW`, rustix 1.1.6); F-07 signed audit checkpoints, `state.seal`, approval `audit_anchor`, `lp-server reseal`; F-08..F-19 fixed or documented. Residuals: separate analyzer uid (v1 container), `stat` outside the job folder, puppet-account path without `two_admin_rule`, lp-intake CLI walk by path, RR-2 host owner. **Upgrade step:** older data folders need `lp-server reseal` once. Lead re-ran: `just ci` 727 Rust tests (+10 ignored), 29 web tests; `just e2e` 9/9; `just bundle`; `just fresh-install-test` 1.0 s; reviewer F-01 PoC now EPERM everywhere, victim stays 0600, parent limits unchanged.

- 2026-12-16: Independent security re-check (new reviewer; `docs/security/M8_SECURITY_REVIEW.md` §8): **0 Critical, 0 High open**. Closed: F-02, F-03, F-04, F-06 (server), F-08, F-09, F-11, F-14..F-16, F-10/F-18/F-19 (by reading). Partly: F-01, F-05, F-07. New: N-01 Low (seccomp denylist misses `file_getattr`/`file_setattr`, Linux 6.17+; lead checked the PoC output: IMMUTABLE set on a file outside the sandbox when run as root), N-02 Medium (fallocate bypasses the output cap → disk full, torn audit log), N-03 Medium (deep folder chain breaks job clean-up), N-04 Medium (second admin account defeats `two_admin_rule`), N-05 Medium (rollback/deletion of state or checkpoint by data-folder write), N-06 Medium (installer follows a symlink at `$VAR/data` as root; lead read the code and the PoC output), N-07..N-09 Info. Lead decision: fix N-01..N-08 before recording the M8 gate; seccomp moves to an allowlist.

- 2026-12-16: Re-check fixes merged (ADR-0032; `M8_SECURITY_REVIEW.md` §9): seccomp allowlist (default EPERM; 0 EPERM over 2,965 eval runs and 65 public samples under strace, per fix agent), fallocate/mkdir/setsid/setpgid denied, output cap counts allocated blocks, iterative fd-based job clean-up, audit writer one write per line + torn-tail rule, seal bound to the audit head, fail-closed start-up rules, journal checkpoint heads + `audit verify --expect-head`, admin chains + second-admin confirmation under `two_admin_rule`, installer refuses links and foreign owners. Lead re-ran: `just ci` 737 Rust tests (+10 ignored), 29 web tests; `just e2e` 9/9; `just bundle`; `just fresh-install-test` 1.1 s incl. installer link test; F-01 and N-01 PoCs → EPERM, nothing changed outside the sandbox.
- 2026-12-16: **M8 gate passed with open conditions** (delegated; `docs/decisions/ADR-0030-m8-gate.md`): Linux-only single-site concierge pilot. Conditions: fresh install on a clean VM with systemd, no Windows sandbox, accepted security residuals (same uid, `stat`, `two_admin_rule` off by default, RR-2), pnpm audit/SSO/PostgreSQL/TLS proxy untested, carried-over conditions (a11y, German review, WEB-09, GuardLogix flag, Rockwell manuals, real exports), release root-key custody.

- 2026-12-16: Static, server-less web demo (`tools/static-demo/`: captures real lp-server responses on SYNTHETIC fixtures, fetch shim, banner "Demo with synthetic data…"; scrubbed of host paths/keys) published as a **private** claude.ai artifact "LogicProof demo" (owner-only; sharing is the founder's choice). Built from `489214d` web code; rebuild with `tools/static-demo/build-demo.sh` after the web pre-pilot work merges. No GitHub release of the offline bundle: it is signed with a TEST key until D-09 is decided.

- 2026-12-16: Pre-pilot, GuardLogix merged: lp-safety class-isolation flags CL-01..CL-10 (standard writes safety tag / safety I/O, opaque standard units, safety writes or reads standard tags, safety AOI in standard code, alias class mismatch, unresolved alias chains, register reference names an alias), aliases classified by ultimate base (lp-l5x L5-21 `l5x.alias-uses`), schemas `safety-boundary/2`, `sf-check/2`. Flags only; eval reports byte-identical. Lead re-ran gates (749 Rust tests). ADR-0028 condition 2 closed; two correctness gaps found (alias register refs, writes through undeclared alias bases) → fix agent.
- 2026-12-16: Pre-pilot, ops merged: sandbox report stored per analysis (+ server probe, `matches_probe`) in API and audit entries; lp-intake walks by fd on Unix (race test); Windows Job Object + privilege removal + low integrity (compiled and linted only, never run); `pnpm audit` 0 advisories (prod 11, full 159 packages), RustSec DB 2026-12-16, VEX covers npm; release-key custody proposal (D-09). Lead re-ran: `just ci` 753 Rust tests, Windows `cargo check`, `just e2e` 9/9, `just bundle`, `just fresh-install-test` 1.4 s. Decisions in ADR-0033 (Windows `unsafe` confined to one module, second review + Windows host run before any Windows pilot).

- 2026-12-16: Pre-pilot, clean machine merged: systemd 252 (Debian 12, RHEL 9) drops `@sandbox` → unit lists the syscalls; host-built binaries need glibc 2.39 → Rocky 9 build image, `just bundle-el9` (glibc 2.34; `VERSION` `glibc_min`; installer refuses older hosts); README fixes (bundled verify-bundle, bash for first admin); `deploy/CLEAN_VM_RUNBOOK.md`, `clean-vm-check.sh`, `container-install-test.sh`; bundle reproducible across checkouts; CI prints sandbox status. Lead fixed `just bundle image=…` (just reads recipe arguments by position) and re-ran: image-built bundle on stock Debian 12 and Rocky 9 containers with systemd PID 1, **17/17 checks PASS, copy → first verified record 5.0 s / 5.5 s**, uninstall + purge passed. Host kernel 6.18 in containers; real VMs with stock kernels remain for the founder.
- 2026-12-16: Pre-pilot, web merged: WEB-09 reconciliation section on the analysis page (typed list, typist, per-block status with meaning, record-binding/2 details, blocking-differences banner), admin chain and pending-admin UI, scripted WCAG 2.2 AA pass (`docs/user-guide/ACCESSIBILITY_REVIEW.md`: 138 failures → 0, incl. forced-colours focus, focus management, error identification, idle-timeout warning). Lead re-ran: `just ci` 753 Rust + 39 web tests, `just e2e` 14/14 (5 new WCAG tests). Human screen-reader test still open. Private demo artifact rebuilt and republished from this web code.

- 2026-12-16: Pre-pilot, SD graphical networks merged (`lp-analysis/3`): the documented SIMATIC SD LAD/FBD subset is folded precisely through the SimaticML graph fold (SD-19: power-rail and branch rungs, `Contact`/`I_Contact`/`Not()`/`Coil`, FBD `A(`/`O(`/`NOT A(`/`I_Coil`, TON with `S7_Templates` pragma); everything else stays widened. Sources: Siemens STEP 7 V21 online help (LAD and FBD pages), accessed 2026-12-16; **lead had both pages re-read independently**: syntax confirmed; local-instance `#inst.TON(` is composed (page shows a DB instance) and the LAD page's prose `END_RUNG wire#1` disagrees with its example `wire#w2` — both stay UNVERIFIED notes. Fuzz `sd_reader` 631 s clean. Lead re-ran: `just ci` 761 Rust tests; open/holdout unchanged (Q-06 100 %, Q-07 0 %); **holdout2 unexpected unknown 6.1 % → 3.4 %** (target ≤ 5 % met), strict recall 95.6 % → 98.9 %, Q-06 100 %, Q-07 0 %. ADR-0030 condition 5 (holdout2 unknown) closed.

## In progress (parallel agents)
Pre-pilot conditions (ADR-0030), started 2026-12-16:
- Rockwell: alias register references resolved to base, writes through undeclared alias bases widened, CL-03 summary (`lp-analysis/4`)

## Next steps
1. Before the first pilot (ADR-0030 conditions): fresh install on a clean VM with systemd (time it); manual a11y pass; GuardLogix standard-writes-safety flag + alias use in lp-safety (ADR-0028); WEB-09 reconciliation on the page; Windows Job Objects (or keep pilots Linux-only); persist sandbox state per analysis; npm VEX / `pnpm audit` with network; lower holdout2 unexpected unknown (SD graphical networks); lp-intake CLI walk by fd.
2. Follow-ups: add an analysis/lowering version to snapshot metadata so lowering changes that alter `unit.sem` force a rebuild (before first pilot); wire `Incompleteness` reasons into lp-impact's V3 explanations; S7-GRAPH remains opaque (30 public files blocked as unsupported version); IEC standard functions/CTUD in catalogue need sources; range facts for variable indices; HMI/communication writability facts.
3. Then M6-lite (record + verify), M7 web, M3 Rockwell, M8 (PRD §12.2 order).
4. M0 done; first concierge pilot needs a signed NDA and real exports (founder). Real TIA safety exports remain the biggest validation gap (ADR-0022/0023 caveats).
5. CI hygiene: add a secret scan (gitleaks) to CI; observe the first GitHub Actions run.
6. Founder, in parallel:
   - customer outreach (`docs/validation/`; no German cold e-mail, UWG §7);
   - functional-safety advisor;
   - lawyer for the P0 items in `docs/legal/OPEN_QUESTIONS.md` (L-01, L-02, L-03, L-10, L-14, L-16, L-18, L-20, L-22, L-31) and the licence items L-37..L-42;
   - TIA Portal + STEP 7 Safety licence for our own test exports (strongest M2/M4 evidence), after counsel answers L-42;
   - patent FTO (EP2495625) before pilot sales;
   - buy ISO 13849-1:2023, IEC 61508-3 and EN 50742:2026;
   - manual review of the blocked sources listed in `docs/research/09-gap-closing-log.md`.

## Open questions for the founder
- Release root-key custody (ARCHITECTURE Appendix B; ADR-0021 D-09).
- CRA support period, with counsel (ADR-0021 D-09).
- D-02: minimum retention of approver names (L-31, counsel).
- D-03: licences outside the allow-list (L-37..L-40, counsel) — before the first offline bundle reaches a pilot.
- Rockwell manuals (1756-RM003 etc.) are blocked for automated download (HTTP 403): please download them manually (L-45). Licence questions on L5X samples: L-43..L-45.
- Final proprietary licence wording (L-01, counsel); `LICENSE` is a placeholder.
- Budget: FTO attorney, licence/contract lawyer, standards purchase, FS advisor.

## Metrics
| Metric | Value | Target |
|---|---|---|
| Parse coverage ST/SCL | 100% (470/470 in-scope public files, parse only; 97.9% incl. files judged invalid) | ≥95% |
| Parse coverage SimaticML LAD/FBD | 49 hand-verified networks (31 public, 18 synthetic) | ≥30 hand-verified networks |
| Parse coverage L5X | 98.9% (562/568 public files, 42 repositories) | ≥90% |
| Slicing recall (seeded) | 100% (synthetic, same author; S-03) | ≥95% |
| Slicing false-positive rate | 0% "affected" (ci+refine); "unknown" 1.9–100% with widening sources (S-03) | ≤20% |
| Impact recall (mutation suite) | 100% open (403/403), 100% hold-out (102/102); Q-07 FP 0.0% after fixes; holdout2 (new evaluator, 652 mutations): 99.8% → 100% (547/547), Q-07 9.7% → 0.0% after fixes; unexpected unknown 6.1% → 3.4% after SD-19 (target ≤5%; lead re-ran all three sets; holdout2 no longer blind) | ≥95% |
| Analysis time, 2,000 POUs | 34.6 s at 65k ops; 88.8 s at 159k ops (synthetic, 4-core container) | <5 min |
| Crash-free fuzzing hours | st_parser 0.5 h; xml_reader/canon_json smoke only | ≥0.5 h per parser |
