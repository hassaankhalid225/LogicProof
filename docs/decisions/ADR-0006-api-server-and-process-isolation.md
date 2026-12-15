# ADR-0006: API server technology and isolation of the analysis core

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** NFR-020, NFR-022, NFR-024, NFR-030, NFR-041; F-070, F-072; ARCHITECTURE §4, §13; THREAT_MODEL.md

## Context

The server exposes the HTTP API and the web app on the customer LAN. NFR-022 requires that parsers run in a separate worker process with no network access and read-only access to their input. The analysis core (ADR-0002) is Rust. The server also signs evidence (ADR-0009) and owns the audit log (ADR-0010), so it must share canonical JSON and signature code with the CLI and the offline verifier.

Two decisions:
1. **Language/framework of the API server.**
2. **How the server and the analysis core talk**, so that the core is never exposed on the network.

## Options: API server

| Option | Pros | Cons |
|---|---|---|
| **A. Rust + axum** (MIT, tokio-rs; 0.8.x released, 0.9 in progress) | Same language as the core: one implementation of canonical JSON, hashing, DSSE and schemas; one toolchain and SBOM; small memory footprint; strong typing of API types → OpenAPI generation | Fewer batteries-included features than NestJS (admin UIs, auth modules); smaller pool of web developers |
| **B. TypeScript (NestJS or Fastify)** | Large ecosystem (OIDC, SAML, sessions); same language as the frontend | Second implementation of canonical JSON and signature verification (risk of hash mismatches); Node.js runtime in the image; core must be called via FFI/N-API or a separate process anyway; two dependency trees for supply-chain review |

## Options: server ↔ core communication

| Option | Pros | Cons |
|---|---|---|
| **1. Core linked into the server process** | Simplest; fastest | Violates NFR-022: a parser exploit runs with the server's keys, DB credentials and network |
| **2. Core as a separate service with gRPC/HTTP** | Standard | Core gets a network interface, which NFR-022 forbids; needs auth between services |
| **3. Child processes spawned by the server** | No network needed; simple on one host | In containers the child shares the server's network namespace and credentials unless extra sandboxing (namespaces, seccomp) is added; harder on Kubernetes |
| **4. Separate analyzer container with no network, talking through a file spool** | Kernel-level network isolation (`network_mode: none`); no secrets in the analyzer; crash-safe via atomic renames; inspectable; same design on Docker, Podman and Kubernetes (RWX volume) | Polling/inotify latency (milliseconds to ~1 s); spool volume must be on one filesystem; needs an RWX volume on Kubernetes |

## Decision

- **API server: Rust with axum** (`services/api`, binary `lp-server`).
- **Isolation: option 4.** `lp-analyzer` runs as a separate container with **no network**, read-only root filesystem, no capabilities, non-root, memory/PID limits, **no keys and no database credentials**. It exchanges jobs and results with `lp-server` through a file spool with atomic renames (protocol in ARCHITECTURE §4.2). `lp-server` re-hashes and schema-validates every result before import.
- The server **never parses vendor XML, ZIP, YAML, CSV or XLSX.** It streams uploads to the CAS and hands them to the analyzer.
- In CLI laptop mode the same crates run in-process (ARCHITECTURE §7.4).

## Consequences

- A malicious export that exploits a parser bug lands in a process with nothing to steal and no way to send it out (THREAT_MODEL.md should treat this as a key control).
- Job latency adds up to about one second; irrelevant against analysis times of seconds to minutes.
- Server-side auth (OIDC, sessions) must be built with Rust crates (`openidconnect`, MIT) and our own session layer; SAML is handled by an external broker (ADR-0011).
- OpenAPI is generated from Rust types; the web client is generated from OpenAPI (ADR-0008).
- On Kubernetes the analyzer needs an RWX volume and an enforced deny-all NetworkPolicy (ARCHITECTURE §7.3).

## Sources (accessed 2026-12-15)
- axum: https://github.com/tokio-rs/axum (MIT; 0.8.x on crates.io; 0.9 in progress).
- openidconnect-rs: https://github.com/ramosbugs/openidconnect-rs (MIT).
- PRD NFR-022 (`docs/product/02-PRD.md` §7).
