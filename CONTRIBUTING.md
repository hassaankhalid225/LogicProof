# Contributing to LogicProof

LogicProof is proprietary software (see `LICENSE`, a placeholder pending legal review). These
rules apply to everyone, including AI coding assistants. The full rules are in
`docs/security/SECURE_DEVELOPMENT.md` and `docs/legal/POLICIES_DRAFT.md`; this page is the
short version.

## Setup

```sh
cargo install just --locked      # task runner
cargo install cargo-deny --locked
just setup                       # enables .githooks/pre-commit, installs web dependencies
just ci                          # everything CI runs
```

## Commits and reviews

- **Conventional Commits**: `type(scope): summary`, e.g. `feat(xml): reject DOCTYPE`,
  `fix(canon): sort keys by UTF-16`, `docs: …`, `build: …`, `ci: …`, `test: …`.
  Security fixes reference the internal advisory ID, not exploit details (CR-6).
- Small, reviewable changes. Every change to `main` goes through a pull request with a
  reviewer who did not write it; parsers, analysis soundness, evidence/signing, auth and
  dependency changes in security-critical areas need two reviewers (CR-1, CR-2).
- CI must be green. No force-pushes to protected branches.
- Update `CHANGELOG.md` (Keep a Changelog) for user-visible changes. Versions follow SemVer.
- Changes to golden files (e.g. `tests/determinism/canon-vectors.txt`) need an explicit
  reviewer note: they change hashes that customers may have recorded.

## Code rules

- **Determinism** (ARCHITECTURE §17): no `HashMap`/`HashSet` iteration in output paths, no
  clock, environment or absolute paths in analysis crates (enforced by `clippy.toml`), no
  floats in hashed data, sort before emitting.
- **No panics on input**: input-handling code returns `Result`; `unwrap`/`expect` are lint
  warnings outside tests. `unsafe` is forbidden.
- **Untrusted input**: every parser has limits, malicious-input tests and a fuzz target
  before it merges (FZ-1).
- **Customer code stays local**: no telemetry, no outbound network calls, no cloud LLM calls
  in the product. Never put customer files in this repository, issues, CI or prompts.
- **Secrets**: never commit them (`.env`, keys, tokens). The pre-commit hook runs gitleaks
  when installed.

## Wording (POLICIES_DRAFT §6)

Use "flags", "suggests", "indicates", "evidence", "decision support", "for review by a
qualified person". Never claim that LogicProof or its output "certifies", "guarantees",
"ensures", "proves", is "compliant", "approves" or "validates", or that something is "safe".
This applies to UI strings (EN and DE), reports, docs, code comments customers can see and
commit messages.

## Dependencies and licences

- Allowed without approval: MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, ISC, Zlib,
  MPL-2.0 (unmodified only), Unicode-3.0, Unicode-DFS-2016. A dual licence is fine if one
  option is on the list. Everything else, including any copyleft (GPL, LGPL, AGPL, EPL, …),
  needs written approval (POLICIES_DRAFT §2.2).
- `cargo deny check` and `just web-licenses` enforce this in CI.
- Sources: crates.io and the npm registry only. Lockfiles are committed; installs are locked.
- Before adding a dependency, check the licence file of the exact version, prefer fewer and
  well-maintained crates/packages, and record why it is needed (POLICIES_DRAFT §2.5).
- **Clean room**: never copy from, or read while writing parsers, copyleft parser sources
  (MATIEC, RuSTy, Blark, …) or vendor material (POLICIES_DRAFT §2.4).
- **No vendor DLLs, XSDs or other vendor files** in this repository or any build output, and
  never anything that breaks know-how protection (POLICIES_DRAFT §5).
