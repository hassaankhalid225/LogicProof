# ADR-0014: CI platform and quality gates

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** master prompt §7 quality bars, §9; FR-042, FR-070; NFR-010, NFR-020, NFR-030, NFR-060, NFR-070, NFR-090, NFR-091; ARCHITECTURE §22

## Context

The code is hosted on GitHub. Quality bars from day one: formatting and linting, unit/property/golden/fuzz tests for parsers, licence and vulnerability checks, SBOMs, reproducible builds where practical. Determinism must be checked on Linux and Windows (FR-042). Customer data never enters CI (POLICIES §7.2).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. GitHub Actions** (hosted Linux/Windows runners + one self-hosted benchmark runner) | Already where the code is; Linux and Windows runners; protected environments for releases | Cloud CI sees our source code (acceptable: it is our code, not customer code); runner hardware varies, so benchmarks need a fixed self-hosted runner |
| B. Self-hosted GitLab CI / Jenkins | Full control | Maintenance burden for a small team |
| C. Other hosted CI | Similar to A | Extra integration with GitHub |

## Decision

**GitHub Actions**, with these gates.

### Pull-request gates (merge blockers)
| Gate | Tool | Rule |
|---|---|---|
| Format | `rustfmt --check`, Biome | Clean |
| Lint | `clippy --all-targets -D warnings` with workspace lints (incl. `disallowed-types`/`disallowed-methods` for determinism in core crates); `tsc --strict`; Biome | Clean |
| Tests | `cargo test` (Linux + Windows), proptest, golden/snapshot tests, malicious-file suite, Vitest | All pass |
| Determinism | Full analysis of the synthetic corpus, 100 runs, Linux and Windows; shuffled input order and thread counts | Identical output hashes (FR-042) |
| Licences, advisories, bans, sources | **`cargo-deny`** (licences allow-list = POLICIES §2.1; RustSec advisories; banned crates incl. telemetry; only crates.io as source); equivalent npm licence and audit check | No violation; no unhandled high/critical advisory (NFR-091) |
| Fuzz smoke | **`cargo-fuzz`** (libFuzzer, nightly, Linux only) | 10 min per changed parser target without a crash |
| Wording | `tools/wording-lint` | No banned terms (FR-070) |
| i18n | Fluent key coverage + glossary check | 100% EN and DE (NFR-070) |
| E2E | Playwright against the Compose stack **with outbound network blocked** | J1–J7 smoke passes (NFR-030) |
| Accessibility | Automated axe-based checks in Playwright | No serious/critical violations (NFR-060) |
| API compatibility | OpenAPI diff against `main` | No breaking change in `/api/v1` |
| Golden changes | Label `golden-change` + reviewer note | Required when golden files change |

### Nightly
- Fuzzing ≥ 0.5 h per parser target (PRD §10.1); crashes open issues automatically with the minimised input (synthetic inputs only).
- Benchmarks on the self-hosted reference runner (NFR-001/002/003); > 20% regression fails.
- Full corpus + seeded mutation suite: recall/FP metrics (EVALUATION_PLAN.md), trend into `docs/STATUS.md`.

### Release
- Reproducible-build check (second build, compare CLI hash; goal until achieved).
- **SBOMs** with `cargo-cyclonedx` (Rust) and `syft` (images, web bundle).
- Bundle assembly; signing in an offline ceremony (release key never in CI); CI then verifies signatures before publishing.
- Tool-validation report from the mutation suite attached to the release (NFR-080 c).

## Consequences

- Windows runners make CI slower and more expensive; acceptable for FR-042.
- cargo-fuzz cannot run on Windows (README: Unix-like only), so fuzzing is Linux-only; Windows-specific code paths get property tests instead.
- The self-hosted benchmark runner is a small hardware purchase (founder action; ASSUMPTION).
- Copyleft tools used as test oracles run only as separate processes in CI (POLICIES §2.2) and never enter build artefacts.

## Sources (accessed 2026-12-15)
- cargo-deny: https://github.com/EmbarkStudios/cargo-deny (MIT/Apache-2.0; licences, bans, advisories, sources).
- cargo-fuzz: https://github.com/rust-fuzz/cargo-fuzz (MIT/Apache-2.0; nightly; libFuzzer; Unix-like x86-64/aarch64 only).
- cargo-cyclonedx: https://github.com/CycloneDX/cyclonedx-rust-cargo (Apache-2.0).
- syft: https://github.com/anchore/syft (Apache-2.0).
- Biome: https://github.com/biomejs/biome (MIT/Apache-2.0).
