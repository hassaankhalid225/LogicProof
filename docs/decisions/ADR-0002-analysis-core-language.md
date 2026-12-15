# ADR-0002: Analysis-core language: Rust

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** NFR-001, NFR-003, NFR-010, NFR-012, NFR-020, NFR-022, NFR-100; F-070, F-072; `docs/architecture/ARCHITECTURE.md` §1, §5, §17, §18

## Context

The analysis core parses untrusted vendor exports, builds an IR and a Scan Dependence Graph for projects of about 2,000 POUs, and must produce byte-identical results on Linux and Windows. It ships in three forms: the server-side analyzer, a CLI for laptops and CI (single binary, no installer, no admin rights), and possibly a WebAssembly verifier later. The team is the founder plus AI agents (ADR-0001, assumption).

Requirements that weigh most:
- NFR-001/003: < 5 min and ≤ 8 GB for 2,000 POUs on a 4-core, 16 GB laptop.
- NFR-010/012: determinism, no hidden randomness.
- NFR-020/022: robust against malicious input; parser process isolation.
- F-072 / §7.4 laptop mode: one portable binary for Windows engineering PCs and Linux.
- Reuse: the strongest permissive PLC parsing projects are in Rust: truST/trust-platform (MIT OR Apache-2.0; logos, rowan, salsa), IronPLC (MIT), the radevgit `l5x`/`plcopen` crates (MIT) (research/05 §2–3).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. Rust** | Memory safety without GC; predictable memory (NFR-003); single static binary per OS; strong ecosystem for parsers (logos, rowan), incremental computation (salsa), fuzzing (cargo-fuzz); direct reuse of truST/IronPLC; WebAssembly target; same language as the API server (ADR-0006), so canonical JSON and signing code exist once | Slower compile times; smaller hiring pool than JVM; steeper learning curve; some enterprise libraries (SAML, XLSX) are less mature |
| **B. Kotlin/JVM** | Mature tooling; large hiring pool; good XML and enterprise auth libraries; GC simplifies graph code | Needs a JVM or a native-image build for the laptop binary (larger, slower start-up, native-image reflection config); GC pauses and higher memory per node for large graphs; no reuse of the Rust PLC parsers; hash-map ordering pitfalls the same as Rust |
| **C. Python + Rust extensions** | Fastest prototyping; good for M0 scripts; scientific libraries | Two languages in the core; packaging a Python runtime for air-gapped Windows laptops is hard; performance-critical parts end up in Rust anyway; dynamic typing raises the defect risk in a safety-adjacent tool; determinism depends on discipline across the FFI boundary |

## Decision

**Rust** for the analysis core, the analyzer worker, the CLI and the shared evidence crate.

Python is used only for the throw-away M0 concierge scripts (standard library only; ARCHITECTURE §24). It is never part of the product.

## Consequences

- **Good:** one toolchain for core, server and CLI; one implementation of canonical JSON, hashing and signature verification; the CLI is a single binary for Windows and Linux; fuzzing and property testing are first-class; truST and IronPLC can be evaluated as dependencies (ADR-0003).
- **Bad:** compile times need managing (workspace split into small crates, `sccache` or similar in CI, chosen in Phase 3). Hiring later needs Rust experience or ramp-up time.
- **Rules that follow:**
  - `rust-toolchain.toml` pins the compiler; `Cargo.lock` is committed (determinism, ARCHITECTURE §17).
  - `unsafe` is forbidden in our crates (`#![forbid(unsafe_code)]`) except in a reviewed allowlist (none planned).
  - Core crates have no I/O, clock or environment access (clippy `disallowed-methods`).
- **Revisit if:** a pilot customer requires analysis inside a JVM-only platform (unlikely), or Rust hiring blocks progress after the first hire.

## Sources (accessed 2026-12-15)
- `docs/research/05-oss-and-corpus.md` §2–3 (truST, IronPLC, radevgit crates; licences lead-verified).
- salsa: https://github.com/salsa-rs/salsa (MIT/Apache-2.0).
- rowan: https://github.com/rust-analyzer/rowan (MIT/Apache-2.0).
- logos: https://github.com/maciejhirsz/logos (MIT/Apache-2.0).
- cargo-fuzz: https://github.com/rust-fuzz/cargo-fuzz.
