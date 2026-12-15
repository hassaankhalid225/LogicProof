# Changelog

All notable changes to LogicProof are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added
- Cargo workspace with every planned crate as a documented skeleton (ARCHITECTURE §21),
  pinned toolchain (Rust 1.97.0), workspace lints (clippy pedantic, panic-freedom and
  determinism bans), rustfmt and `deny.toml` (licence allow-list, advisories, bans, sources).
- `lp-xml`: hardened streaming XML reader on quick-xml (ADR-0004): DOCTYPE rejected,
  predefined entities only, size/depth/element/attribute/text limits, UTF-8 only, corrupted
  namespace detection, byte offsets and line/column index; malicious-input and property tests.
- `lp-canon`: RFC 8785 canonical JSON without floats, plain SHA-256 and domain-separated
  semantic hashes for all IR_SPEC §11 kinds (incl. `record`, `audit.entry`); known-answer,
  RFC-vector and property tests; determinism vectors with a committed golden file.
- `lp-server`: axum skeleton with `GET /healthz`, loopback default bind, no outbound network.
- `apps/web`: React + TypeScript + Vite SPA with design tokens, Fluent EN/DE i18n, Biome,
  strict typecheck and Vitest; npm licence check.
- `justfile` task runner, pre-commit hook, cargo-fuzz targets (`xml_reader`, `canon_json`),
  GitHub Actions CI (Linux + Windows, determinism, cargo-deny, web, fuzz smoke).
- Placeholder proprietary `LICENSE` (pending legal review, L-01).
