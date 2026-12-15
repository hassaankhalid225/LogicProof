# ADR-0019: Incremental computation and performance budget

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** NFR-001, NFR-002, NFR-003, NFR-010; FR-042; ARCHITECTURE §17, §18; spike S-03

## Context

- NFR-001: 2,000 POUs analysed in < 5 min on the reference laptop.
- NFR-002: diff + impact for ≤ 10 changed blocks against a cached baseline in < 30 s.
- NFR-003: ≤ 8 GB peak memory.
- The typical workflow analyses a baseline once, then many candidate versions that differ in a few files. Most work is identical between them.
- Results must stay deterministic (FR-042).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. salsa query database + CAS-backed persistent memo** | Demand-driven, fine-grained incremental recomputation; salsa is MIT/Apache-2.0 with ongoing development (CI, release tooling, open PRs on the repo page) and is already part of truST's workspace (research/05); persistent CAS memo survives restarts | salsa API changes between versions (pin and wrap behind `lp-incr`); salsa memory is in-process only, so persistence is our layer |
| B. Whole-project recomputation with file-level caching of parse results only | Simple | Graph and slices recomputed every time; NFR-002 at risk on large projects |
| C. Hand-written dependency tracking | Full control | Re-invents a hard problem; bug-prone |

## Decision

**Option A.**
- `lp-incr` wraps salsa. Inputs: file blobs keyed by SHA-256, configuration, catalogue and rule-set versions, the confirmed SF mapping. Queries: `parse(file)`, `lower(unit)`, `unit_summary(unit)`, `symbols(project)`, `instance_tree(project)`, `scandg(project)`, `slice(sf)`, `diff(old, new)`, `impact(change, sf)`.
- Query functions are **pure** (no I/O, clock, environment); enforced by clippy `disallowed-methods` in core crates.
- **Persistent memo:** derived objects stored in the CAS keyed by `(query name, input hashes, tool build ID, catalogue version)`. A different tool build ID never reuses old objects.
- In the server, `lp-analyzer` keeps a salsa database per active project in memory (LRU, bounded by the job memory limit); cold starts fill from the CAS memo.
- **Performance budget** (ASSUMPTION, validated in S-03): intake + parse 60 s, link 20 s, ScanDG 30 s, slices for 50 SFs 30 s; > 2 min headroom on NFR-001.
- **Data structures:** arenas with `u32` IDs; compressed adjacency arrays for the ScanDG; per-SF bitsets; parallel parsing with deterministic merge.

## Consequences

- Candidate analyses against a warm baseline touch only changed files and the graph regions they affect.
- salsa upgrades are contained in one crate; pin the version and upgrade deliberately.
- If S-03 shows the graph rebuild dominates, the fallback is incremental graph patching per changed unit (design in ANALYSIS_SPEC.md).

## Sources (accessed 2026-12-15)
- salsa: https://github.com/salsa-rs/salsa (MIT/Apache-2.0; "A generic framework for on-demand, incrementalized computation").
