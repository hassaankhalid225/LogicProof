# LogicProof

On-prem decision-support tool for machine builders: it flags which **safety functions** a
PLC code change may affect (Siemens TIA Portal first, then Rockwell Studio 5000) and prepares
**evidence** for review by a qualified person, supporting work under the EU Machinery
Regulation (EU) 2023/1230 and the Cyber Resilience Act (EU) 2024/2847.

Status: **Phase 3, repository foundation.** Analysis features arrive with milestones M1 to M8
(`LOGICPROOF_MASTER_PROMPT.md` §8). Current state and next steps: `docs/STATUS.md`.

## Quick start

Prerequisites: Rust via rustup (the toolchain in `rust-toolchain.toml` installs itself),
Node 22+, pnpm 10, and `just`:

```sh
cargo install just --locked
cargo install cargo-deny --locked   # supply-chain checks
just setup                          # git hooks + web dependencies
just ci                             # fmt, clippy, tests, determinism, deny, web checks
```

Common recipes (`just` lists them all):

| Task | Command |
|---|---|
| Format / check formatting | `just fmt` / `just fmt-check` |
| Lint (Rust + web) | `just lint` |
| Test (Rust + web) | `just test` |
| Determinism check | `just determinism` |
| Licences, advisories, bans | `just deny`, `just web-licenses` |
| Build | `just build` |
| SBOM (CycloneDX) | `just sbom` (needs `cargo-cyclonedx`) |
| Fuzz (nightly, Linux/macOS) | `just fuzz xml_reader` (needs `cargo-fuzz`) |
| Web dev server | `just web-dev` |
| API server | `cargo run -p lp-server` then `curl http://127.0.0.1:8080/healthz` |

Without `just`, run the commands shown in `justfile` directly, for example
`cargo clippy --workspace --all-targets --locked -- -D warnings`.

## Repository layout

```
crates/            Rust analysis core (lp-canon, lp-xml, frontends, IR, analysis, evidence, CLI)
services/api/      lp-server (axum) and its crates (api types, auth, workflow, audit)
apps/web/          React + TypeScript + Vite single-page app
locales/           Fluent EN/DE message files shared by Rust and web
fuzz/              cargo-fuzz targets (separate workspace, nightly)
tests/             cross-crate tests (determinism golden files, later E2E and malicious files)
tools/             helper scripts (npm licence check; later wording lint, concierge scripts)
agents/tia-export/ Windows export agent: README only until legal question L-02 is answered
corpus/            corpus metadata only; the corpus itself is a separate private repository
docs/              research, product, architecture, ADRs, security, legal, validation
```

See `docs/architecture/ARCHITECTURE.md` §21 for the full planned layout and `CLAUDE.md` for
working rules. Contributing rules: `CONTRIBUTING.md`.

## Licence

Proprietary, all rights reserved. The `LICENSE` file is a placeholder pending legal review.
