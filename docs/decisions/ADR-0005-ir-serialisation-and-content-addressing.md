# ADR-0005: IR representation, canonical serialisation and content addressing

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-006, F-039, FR-008, FR-042, FR-061, FR-063; NFR-010, NFR-011, NFR-051; EP-13; ARCHITECTURE §10, §12, §17, §19; `docs/architecture/IR_SPEC.md`

## Context

We hash four kinds of things: raw input files, the IR per unit, analysis results (the "analysis output hash", EP-13) and evidence elements. FR-042 needs byte-identical output across 100 runs and two OSs. NFR-051 needs evidence readable without LogicProof, with a published schema. The IR itself is large (2,000 POUs), so the in-memory form must be compact.

Two separate questions:
1. **In-memory IR representation.**
2. **Serialised form for hashing, storage and evidence.**

## Options (serialisation)

| Option | Pros | Cons |
|---|---|---|
| **A. Canonical JSON (RFC 8785 JCS)** | Human-readable; needed for evidence anyway (NFR-051); JSON Schema for validation; JCS defines one byte form: no whitespace, keys sorted by UTF-16 code units, ECMAScript number form; verifiable with common tools | Larger than binary (mitigated by zstd at rest); JCS number rules are subtle for floats (mitigated: no JSON floats, IR_SPEC IR-30) |
| **B. Deterministic CBOR (RFC 8949 core deterministic encoding)** | Compact, fast, deterministic rules exist | Not human-readable; fewer verifier tools for auditors; a second format next to the JSON we must publish anyway |
| **C. Protocol Buffers** | Compact; schema evolution tooling | Serialisation is not canonical across implementations by design, so hashes of protobuf bytes are fragile; not readable by auditors; code generation step |

## Decision

1. **In memory:** typed Rust structs in arenas with `u32` indices (`lp-ir`), hash-consed expression DAGs, `SourceLoc` on every node (research/03 §A1; research/08 IR sketch). Details in `IR_SPEC.md`.
2. **One canonical serialisation: RFC 8785 JSON**, implemented once in `lp-canon` and used by analyzer, server, CLI and verifier.
   - **No JSON floating-point numbers** in hashed documents. Integers within ±2^53−1 are JSON integers; other numeric values (REAL bit patterns, TIME in nanoseconds, large integers) are strings in the forms defined by `IR_SPEC.md` IR-30. Shares are basis points; ratios are integer pairs.
   - Strings are UTF-8 as found; no Unicode normalisation of content.
   - Every document has a `schema` field (`lpir/1.0`, `lp-result/1.0`, `lp-pack/1.0`, …) and a JSON Schema in `schemas/`.
3. **Hash: SHA-256** everywhere (inputs, IR units, results, CAS keys, evidence). One algorithm keeps verification simple for third parties and matches GS-IFA-M25 T03's hash-based identification framing (PRD §8.4).
4. **Two kinds of hashes** (exact composition: `IR_SPEC.md` §11, IR-33):
   - **Storage and file hashes are plain SHA-256 of the bytes**, so anyone can recompute them with `sha256sum`: input artefacts (FR-001, EP-02), CAS object keys (compression at rest does not change the key), and every file listed in an evidence-pack manifest.
   - **Semantic hashes are domain-separated**: `H(kind, bytes) = SHA-256("LPIR/1\x00" || kind || "\x00" || bytes)`, so a hash of one kind can never be confused with another. Kinds include `snapshot` (sorted list of path + artefact hash, FR-008), `op`, `network.sem`, `unit.sem` (noise fields such as `DocumentInfo`, `Created`, XML `ID`s and whitespace excluded; research/08 "Implications" 6), `project.sem` and `analysis` (the **analysis output hash** over the canonical `result.json`, which contains no time, host, user or path data).
   - The evidence pack's `VERIFY.md` documents the domain-separation rule so third parties can recompute semantic hashes too.
5. **Internal caches** may use a faster binary encoding, but cache entries are never hashed for evidence, are keyed by canonical hashes, and are discarded on a new tool build.

## Consequences

- One code path for "what is hashed" removes a whole class of verify-mismatch bugs between server, CLI and third-party verifiers.
- Evidence and IR can be inspected with any JSON viewer; `VERIFY.md` in each pack explains how to recompute hashes.
- CPU cost of canonicalisation is small relative to parsing (checked in S-08 and the NFR-001 benchmark).
- The no-floats rule must be enforced by review and a lint on serialised types.
- SHA-256 agility: the hash algorithm is named in every manifest (`"alg": "sha256"`), so a future change is a new schema version, not a silent switch.

## Sources (accessed 2026-12-15)
- RFC 8785 JSON Canonicalization Scheme: https://www.rfc-editor.org/rfc/rfc8785 (Informational, June 2020; no whitespace between tokens; object properties sorted recursively by UTF-16 code units, array order kept; ECMAScript number serialisation; NaN/Infinity are errors). This answers the "re-read RFC 8785" point in `IR_SPEC.md` IQ-8 for these rules.
- `docs/architecture/IR_SPEC.md` §10–§12 (canonical form, hash kinds, versioning), written in parallel; this ADR adopts its hash composition.
- `docs/research/03-analysis-techniques.md` "Recommended technical approach" §A.
- `docs/research/08-format-samples.md` "IR sketch", "Implications" 6.
