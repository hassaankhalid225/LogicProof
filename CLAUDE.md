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
CLAUDE.md, README.md, CONTRIBUTING.md, CHANGELOG.md, LICENSE (placeholder, L-01)
Cargo.toml, Cargo.lock        Rust workspace; rust-toolchain.toml pins 1.97.0
clippy.toml, rustfmt.toml     lints incl. determinism bans; edge crates have own clippy.toml
deny.toml                     cargo-deny: licence allow-list, advisories, bans, sources
justfile                      task runner (CI calls the same recipes)
package.json, pnpm-*.yaml     pnpm workspace (apps/*), lockfile committed
crates/lp-canon               canonical JSON (RFC 8785, no floats) + SHA-256 hashing (REAL)
crates/lp-xml                 hardened quick-xml reader (REAL)
crates/lp-{st,ir,lower,model,intake,simaticml,sd,catalog,safety,graph,slice,diff,impact,evidence,pipeline,l5x}  REAL (M1–M7, M3 L5X); lp-eval = independent evaluation
crates/lp-{rules,report,render,i18n,cas,pack}  REAL (v1: rule checks, reports, SVG diffs, Fluent, CAS, release pack); lp-incr result cache (ADR-0042)
crates/lp-cli, lp-analyzer    binaries `logicproof` and `lp-analyzer` (sandboxed worker: Landlock, seccomp, rlimits); lp-spool job protocol
services/api                  lp-server (axum; review workflow, four-eyes, signed records, audit; file or PostgreSQL store, ADR-0044) + crates/lp-{api-types,auth,workflow,audit}
apps/web                      React + TS + Vite SPA (login, projects, analysis review; Fluent EN/DE, Biome, Vitest)
tests/e2e                     Playwright + axe journeys against lp-server (`just e2e`; local only)
locales/{en,de}/*.ftl         Fluent messages shared by web and Rust
fuzz/                         cargo-fuzz targets (own workspace, nightly)
tests/determinism/            golden canonical-hash vectors
tools/license-check/          npm licence allow-list check
agents/tia-export/            README only until L-02
deploy/                       offline Linux bundle, install/uninstall, hardened systemd unit, operator guide (`just bundle`, `just fresh-install-test`)
schemas/ rulesets/ bench/ tests/malicious/ tools/*  empty placeholders
corpus/                       corpus metadata only (corpus is a separate private repo)
docs/                         STATUS, research, product, architecture, decisions, security,
                              legal, validation, user-guide
```

## Build / test
Prereqs: rustup, Node 22+, pnpm 10, `cargo install just cargo-deny --locked`, `just secrets-install` (pinned gitleaks).
- `just ci` runs everything CI runs: fmt-check, clippy, test-rust, determinism, deny, web-*.
- `just fmt` / `just fmt-check`; `just clippy` (= `cargo clippy --workspace --all-targets --locked -- -D warnings`).
- `just test` (= `cargo test --workspace --locked --no-fail-fast` + `pnpm --filter @logicproof/web test`).
- `just determinism`: canonical vectors twice + compare with `tests/determinism/canon-vectors.txt`.
  Changing canonical form or hashing: `just determinism-bless` + bump `canon` (IR-35).
- `just deny`, `just web-licenses`: licence/advisory gates. `just sbom`: cargo-cyclonedx.
- `just web-install|web-lint|web-typecheck|web-test|web-build|web-dev`; `just e2e` (Playwright+axe, needs local Chromium).
- `just test-pg` / `just e2e-pg`: lp-server tests / e2e on a throwaway PostgreSQL (`tools/pg-test/`, needs server binaries).
- `just fuzz <target>`: xml_reader, canon_json, st_parser, st_lower, sd_reader, simaticml_reader, intake_link, l5x_reader, oidc_http_response, oidc_jws, oidc_jwks, oidc_discovery (nightly + cargo-fuzz, Unix only; `fuzz-secs=600`); `just fuzz-campaign` (log in `docs/security/FUZZING.md`).
- `just secrets` (gitleaks, in `just ci`), `just npm-audit`, `just determinism-100` (FR-042), `just backup-restore-test` (needs `just bundle`), `just tls-proxy-test` (Docker), `just aarch64-test` (qemu, limited evidence).
- `just setup` enables the pre-commit hook (`just precommit`). CI: `.github/workflows/ci.yml`.

## Research doc format
Each `docs/research/NN-topic.md`: Summary · Findings · Sources (URL + access date) ·
Confidence · Open questions · Implications for LogicProof.

## Git
Development branch for cloud sessions: `claude/admiring-allen-rf1fdz`.
