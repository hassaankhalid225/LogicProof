# ADR-0013: Monorepo tooling and task runner

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** master prompt §7; NFR-091, NFR-101; ARCHITECTURE §21, §22; POLICIES §3 (separate corpus repo)

## Context

The product has Rust crates (core, analyzer, CLI, server), one TypeScript app (web), shared Fluent locale files and JSON Schemas, a later C# agent, deployment files and docs. The team is small (founder + AI agents). We need one place to run "build, test, lint, fuzz, bench, bundle" the same way locally and in CI. The test corpus must live in a separate private repository (POLICIES §3).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. Cargo workspace + pnpm workspace + `just`** | Native tools for each ecosystem; no extra build system to learn; `just` (CC0-1.0) is a simple command runner usable on Linux and Windows | No cross-language dependency graph or remote cache |
| B. Nx or Turborepo on top | Task graph and caching across JS packages | Built for JS monorepos; adds little for a Rust-heavy repo with one web app |
| C. Bazel or Buck2 | Hermetic, cached, cross-language | High setup and maintenance cost; overkill for this team size |
| D. Make | Ubiquitous | Weak on Windows; awkward syntax for complex recipes |

## Decision

- **Cargo workspace** at the repo root for all Rust crates (`crates/*`, `services/api`), with shared lints in `[workspace.lints]`, `rust-toolchain.toml` pinned, `Cargo.lock` committed.
- **pnpm workspace** for `apps/web` (and later shared TS packages), lockfile committed.
- **`just`** as the single task entry point: `just check`, `just test`, `just fuzz <target>`, `just bench`, `just e2e`, `just bundle`, `just sbom`, `just lint-wording`, `just i18n-check`. CI calls the same recipes.
- **Layout** as in ARCHITECTURE §21.
- **Corpus:** separate private repository `logicproof-corpus`, checked out by CI with a read-only deploy key; tier rules per POLICIES §3.1.
- **Agent:** `agents/tia-export/` contains only a README until L-02 is answered (ADR-0016); then a .NET SDK-style project is added and built on Windows runners.
- **Conventions:** Conventional Commits, SemVer, CHANGELOG, pre-commit hooks for fmt/lint (installed via `just setup`).

## Consequences

- Each ecosystem uses its standard tools; new contributors need nothing exotic.
- No shared build cache across languages; CI uses ecosystem caches (Cargo registry/target, pnpm store).
- Revisit if the number of TS packages grows beyond a few, or CI times exceed ~20 min for PRs.

## Sources (accessed 2026-12-15)
- just: https://github.com/casey/just (CC0-1.0).
