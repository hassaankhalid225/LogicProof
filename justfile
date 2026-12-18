# LogicProof task runner (ADR-0013). CI calls the same recipes (ADR-0014).
# Install just: `cargo install just --locked`. List recipes: `just`.

set windows-shell := ["pwsh.exe", "-NoLogo", "-NoProfile", "-Command"]

# Seconds per fuzz run for `just fuzz` (override: `just fuzz-secs=600 fuzz xml_reader`).
fuzz-secs := "60"

# Show available recipes.
default:
    @just --list --unsorted

# One-time setup: enable the repo's git hooks (pre-commit runs `just precommit`).
setup: secrets-install
    git config core.hooksPath .githooks
    pnpm install --frozen-lockfile

# ---------------------------------------------------------------- Rust

# Format all Rust code.
fmt:
    cargo fmt --all

# Check Rust formatting without changing files.
fmt-check:
    cargo fmt --all --check

# Clippy with warnings as errors (workspace lints incl. determinism bans).
clippy:
    cargo clippy --workspace --all-targets --locked -- -D warnings

# All linters: Rust and web.
lint: fmt-check clippy web-lint web-typecheck

# Rust tests (unit, property, malicious-input, doc tests). --no-fail-fast: one run lists every
# failing test binary (CI on Windows cannot be reproduced locally).
test-rust:
    cargo test --workspace --locked --no-fail-fast

# All tests: Rust and web.
test: test-rust web-test

# lp-server tests against a throwaway local PostgreSQL cluster (ADR-0044): the same suite as
# on the file store, plus the PostgreSQL-only tests in services/api/tests/store.rs. Needs the
# PostgreSQL server binaries (initdb, pg_ctl); the cluster is removed afterwards. Not in `ci`.
test-pg:
    tools/pg-test/with-temp-cluster.sh cargo test -p lp-server --locked --lib --tests --no-fail-fast

# Build all Rust crates (debug) and the web app.
build: web-build
    cargo build --workspace --locked

# Release build of the Rust binaries.
build-release:
    cargo build --workspace --locked --release

# Supply-chain checks: licences, advisories, bans, sources (needs cargo-deny).
deny:
    cargo deny check

# All licence checks: Rust (cargo-deny) and npm.
licenses: web-licenses
    cargo deny check licenses

# Canonical-hash determinism: two runs must match each other and the committed golden file.
determinism:
    cargo run --locked -q -p lp-canon --example canon_vectors -- --out target/canon-run1.txt
    cargo run --locked -q -p lp-canon --example canon_vectors -- --out target/canon-run2.txt
    git diff --no-index --exit-code target/canon-run1.txt target/canon-run2.txt
    git diff --no-index --exit-code tests/determinism/canon-vectors.txt target/canon-run1.txt

# Python 3 on PATH (`python` on Windows runners).
python := if os_family() == "windows" { "python" } else { "python3" }

# Output: target/determinism/analysis-hashes.tsv (one SHA-256 per command; compared across OSes in CI).
# End-to-end analysis determinism (FR-042): CLI over the SYNTHETIC fixtures, `runs` times, shuffled input order.
determinism-e2e runs="2":
    cargo build --locked --release -p lp-cli
    {{python}} -I tools/determinism/analysis-hashes.py --cli target/release/logicproof --runs {{runs}} --out target/determinism/analysis-hashes.tsv

# FR-042 acceptance: 100 runs, every output hash identical.
determinism-100: (determinism-e2e "100")

# ---------------------------------------------------------------- Reference-binary equivalence (opt-in)

# Output: target/refeq/logicproof-<rev> (sources of <rev> unpacked under target/refeq/src-<rev>).
# Build a reference `logicproof` from a git revision (for `just refeq`; ADR-0050). Unix only.
[unix]
refeq-ref rev:
    rm -rf target/refeq/src-{{rev}} && mkdir -p target/refeq/src-{{rev}}
    git archive --format=tar {{rev}} | tar -x -C target/refeq/src-{{rev}}
    cd target/refeq/src-{{rev}} && cargo build --locked --release -p lp-cli --bin logicproof --target-dir ../target
    cp target/refeq/target/release/logicproof target/refeq/logicproof-{{rev}}

# Pairs go to target/lp-eval/{ci,open,holdout,holdout2,holdout3} (several minutes; runs the evaluations too).
# Write every lp-eval mutation pair (inputs of `just refeq`).
refeq-corpora:
    cargo build --locked --release -p lp-cli --bin logicproof
    LP_EVAL_BIN={{justfile_directory()}}/target/release/logicproof cargo test --locked --release -p lp-eval -- --include-ignored

# Not part of `just ci`. Exit 1 on any difference in exit code, stdout, stderr or written files.
# Compare two binaries over every lp-eval pair (ADR-0046, ADR-0050), e.g. `just refeq target/refeq/logicproof-<rev>`.
refeq ref new="target/release/logicproof" jobs="3" *extra="":
    {{python}} -I tools/refeq/refeq.py --ref {{ref}} --new {{new}} --eval-dir target/lp-eval --jobs {{jobs}} {{extra}}

# Only with a reviewed change to canonical form or hashing, which also bumps the `canon`
# version (IR_SPEC IR-35).
# Rewrite the determinism golden file.
determinism-bless:
    cargo run --locked -q -p lp-canon --example canon_vectors -- --out tests/determinism/canon-vectors.txt

# Files are written next to each Cargo.toml as *.cdx.json (git-ignored).
# CycloneDX SBOMs for the Rust workspace (needs `cargo install cargo-cyclonedx --locked`).
sbom:
    cargo cyclonedx --format json --all

# Targets: xml_reader, canon_json, st_parser, st_lower, sd_reader, simaticml_reader, intake_link, l5x_reader,
# oidc_http_response, oidc_jws, oidc_jwks, oidc_discovery (lp-oidc untrusted input, ADR-0041).
# Fuzz one target for fuzz-secs seconds (Unix only; nightly + cargo-fuzz).
[unix]
fuzz target="xml_reader":
    cd fuzz && cargo +nightly fuzz run --target "$(rustc +nightly -vV | sed -n 's/^host: //p')" {{target}} -- -max_total_time={{fuzz-secs}}

# Build all fuzz targets without running them (nightly + cargo-fuzz).
# `--target` is the toolchain's host: a prebuilt cargo-fuzz built for musl would otherwise default
# to the musl target, where the address sanitizer cannot link (seen on GitHub runners 2026-12-17).
[unix]
fuzz-build:
    cd fuzz && cargo +nightly fuzz build --target "$(rustc +nightly -vV | sed -n 's/^host: //p')"

# Hours per target go to docs/security/FUZZING.md (from fuzz/campaign-log.tsv).
# Long fuzzing: each target `secs` seconds, one after another, nice 19, corpus seeded from fixtures.
[unix]
fuzz-campaign secs="1800" +targets="--all":
    fuzz/campaign.sh --secs {{secs}} {{targets}}

# ---------------------------------------------------------------- Supply chain and secrets

# Downloads the pinned gitleaks release into target/tools/ and checks its SHA-256 (network once).
[unix]
secrets-install:
    tools/secret-scan/gitleaks.sh install

# Uses .gitleaks.toml (narrow, reviewed allowlist).
# Secret scan (SECURE_DEVELOPMENT SH-2): full git history plus uncommitted changes (pinned gitleaks).
[unix]
secrets:
    tools/secret-scan/gitleaks.sh git . --redact --no-banner
    tools/secret-scan/gitleaks.sh git . --pre-commit --redact --no-banner

# Secret scan of the staged changes only (pre-commit hook; about 0.1 s).
[unix]
secrets-staged:
    tools/secret-scan/gitleaks.sh git . --pre-commit --staged --redact --no-banner

# Windows: gitleaks.sh is a POSIX script. These stand-ins keep the justfile loadable on Windows
# (`ci`, `setup` and `precommit` name the recipes) and say plainly that no scan ran here; the
# full-history scan runs in the Linux "Secret scan" CI job, or run it in WSL.
[windows]
secrets-install:
    Write-Output "secrets-install: not available on Windows (POSIX script); use WSL or the CI secret-scan job"

[windows]
secrets:
    Write-Output "WARNING: secret scan NOT run on Windows (POSIX script); the Linux CI job scans the full history"

[windows]
secrets-staged:
    Write-Output "WARNING: staged secret scan NOT run on Windows (POSIX script); use WSL or rely on the CI job"

# Development/CI only: sends public package names and versions to the npm registry, never customer data.
# npm advisory gate (ADR-0037): `pnpm audit --prod` fails at moderate, full `pnpm audit` at high, unless waived.
npm-audit:
    {{python}} -I tools/supply-chain/npm-audit-gate.py --record target/npm-audit-record.json

# Unit tests of the Python supply-chain and determinism tooling (no network).
tools-test:
    {{python}} -I -m unittest discover -s tools/supply-chain/tests
    {{python}} -I -m unittest discover -s deploy/backup/tests
    {{python}} -I -m unittest discover -s tools/i18n-review/tests
    {{python}} -I -m unittest discover -s tools/refeq/tests

# German review workbook (docs/founder/german-review/): regenerate the CSV from locales/de.
german-review-export:
    {{python}} -I tools/i18n-review/export.py --out docs/founder/german-review/german-review.csv

# Report of a reviewed workbook against the current locales (applies nothing).
german-review-report workbook:
    {{python}} -I tools/i18n-review/import_review.py {{workbook}} --out target/german-review-report.md

# ---------------------------------------------------------------- Web (apps/web)

# Install web dependencies exactly as locked.
web-install:
    pnpm install --frozen-lockfile

# Biome lint + format check.
web-lint:
    pnpm --filter @logicproof/web lint

# TypeScript strict typecheck.
web-typecheck:
    pnpm --filter @logicproof/web typecheck

# Vitest unit tests.
web-test:
    pnpm --filter @logicproof/web test

# Production build of the SPA into apps/web/dist.
web-build:
    pnpm --filter @logicproof/web build

# npm licence allow-list check (POLICIES_DRAFT §2.1).
web-licenses:
    node tools/license-check/check-npm-licenses.mjs

# Vite dev server.
web-dev:
    pnpm --filter @logicproof/web dev

# ---------------------------------------------------------------- End-to-end (tests/e2e)

# Playwright E2E + axe (WCAG 2.2 AA rules) against a real lp-server and the built web app.
# Builds lp-server, lp-analyzer, lp-cli and apps/web first. Needs a local Chromium for
# Playwright 1.63 (PLAYWRIGHT_BROWSERS_PATH, or LP_E2E_CHROMIUM=<binary>); nothing is
# downloaded. Not part of `ci`: CI runners have no browser and installing one needs network (tests/e2e/README.md).
# Screenshots: LP_E2E_SHOTS=<folder>. Keep the temp folder: LP_E2E_KEEP=1.
e2e: e2e-check
    pnpm --filter @logicproof/e2e test

# The E2E journeys with the server on a throwaway local PostgreSQL cluster (ADR-0044).
e2e-pg:
    tools/pg-test/with-temp-cluster.sh just e2e

# Lint and typecheck the E2E suite (no browser needed; runs in CI).
e2e-check:
    pnpm --filter @logicproof/e2e lint
    pnpm --filter @logicproof/e2e typecheck

# ---------------------------------------------------------------- Offline bundle (deploy/)

# Needs cargo-cyclonedx and cargo-deny; makes no network connection of its own. key: release
# private key (PEM) passed in at build time; empty = throwaway TEST key (dist/TEST-KEY.pub).
# image: build the Rust binaries in that container image (glibc baseline; see
# `bundle-build-image`); empty = on this host, so the bundle needs this host's glibc or later.
# Offline single-host bundle in dist/ (deploy/README.md).
[unix]
bundle key="" image="":
    deploy/bundle/build-bundle.sh {{ if key == "" { "" } else { "--key " + quote(key) } }} {{ if image == "" { "" } else { "--build-image " + quote(image) + " --max-glibc 2.34" } }}

# Needs `just bundle-build-image` once. key: release private key (PEM); empty = TEST key.
# Arguments are positional: `just bundle-el9 /secure/release.key`, not `key=...`.
# Pilot/release bundle (ADR-0033 decision 5): binaries built in the glibc 2.34 image.
[unix]
bundle-el9 key="":
    deploy/bundle/build-bundle.sh {{ if key == "" { "" } else { "--key " + quote(key) } }} --build-image logicproof-build:el9 --max-glibc 2.34

# Needs Docker and network once (Rocky Linux 9 image + gcc); then `just bundle-el9`.
# Build image for glibc-2.34 binaries (RHEL 9, Debian 12, Ubuntu 22.04/24.04).
[unix]
bundle-build-image:
    docker build -t logicproof-build:el9 -f deploy/bundle/build-image.Dockerfile deploy/bundle

# The kit holds clean-vm-check.sh, smoke.py and the SYNTHETIC press fixture; not part of the bundle.
# Clean-VM check kit in dist/ for deploy/CLEAN_VM_RUNBOOK.md.
[unix]
clean-vm-kit:
    deploy/bundle/clean-vm-kit.sh

# Needs Docker (privileged containers) and network for the stock image; local only, not in CI.
# distro: debian12, ubuntu2404 or rocky9. Run `just bundle` and `just clean-vm-kit` first.
# Install test of the newest dist/ bundle on a stock distribution with systemd as PID 1.
[unix]
container-install-test distro:
    deploy/bundle/container-install-test.sh {{ quote(distro) }}

# Needs Docker and network once (ubuntu:24.04 image, nginx package). Run `just bundle` and `just clean-vm-kit` first.
# TLS reverse proxy (nginx) in front of the installed bundle, checked from outside (ADR-0030 condition 4).
[unix]
tls-proxy-test:
    deploy/bundle/tls-proxy-test.sh

# Unpacks, verifies, installs (twice), starts, runs a smoke journey, verifies the record and
# uninstalls in a temp root, empty environment and network namespace; prints the wall time.
# Fresh-install test of the newest dist/ bundle (M8 gate: < 30 min). Run `just bundle` first.
[unix]
fresh-install-test:
    deploy/bundle/fresh-install-test.sh

# Online backup under load, restore onto a second empty install root, negative cases (damaged, edited, forged).
# Backup/restore test of the newest dist/ bundle (FR-084; deploy/backup/README.md). Run `just bundle` first.
[unix]
backup-restore-test:
    deploy/backup/backup-restore-test.sh

# LIMITED evidence: qemu-user has no Landlock/seccomp (ENOSYS) and ignores memory rlimits; see docs/security/AARCH64.md.
# Needs qemu-user, gcc-aarch64-linux-gnu, libc6-dev-arm64-cross and the Rust target aarch64-unknown-linux-gnu.
# aarch64 cross-build of lp-analyzer/lp-server/lp-spool and their tests under qemu-user (local).
[linux]
aarch64-test:
    CARGO_TARGET_DIR=/tmp/lp-aarch64-target \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_LINKER=aarch64-linux-gnu-gcc \
    CARGO_TARGET_AARCH64_UNKNOWN_LINUX_GNU_RUSTFLAGS="-C target-feature=+crt-static" \
    tools/aarch64/qemu-ns.sh cargo test --locked --target aarch64-unknown-linux-gnu -p lp-analyzer -p lp-spool -p lp-server

# Needs no build (stub bundle); as root it uses the `nobody` account, else a user namespace.
# install.sh/uninstall.sh never follow a link planted by the service user (M8 re-check N-06).
[unix]
install-links-test:
    deploy/bundle/install-links-test.sh

# ---------------------------------------------------------------- Aggregates

# Fast checks for the pre-commit hook (the secret scan needs `just secrets-install` once).
precommit: fmt-check clippy web-lint web-typecheck secrets-staged

# `npm-audit` (network), the cross-OS comparison and fuzzing run in CI only.
# Everything CI runs (except the OS matrix and the optional fuzz smoke).
ci: web-install fmt-check clippy test-rust determinism determinism-e2e deny secrets tools-test web-lint web-typecheck e2e-check web-test web-licenses
