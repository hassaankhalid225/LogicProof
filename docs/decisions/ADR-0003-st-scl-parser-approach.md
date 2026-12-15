# ADR-0003: ST/SCL parser approach

- **Status:** Accepted (GATE 2, 2026-12-15, delegated by founder; see ADR-0021)
- **Date:** 2026-12-15
- **Deciders:** founder at GATE 2; proposed by the architecture agent
- **Related:** F-010, FR-011 (≥ 95% of corpus ST/SCL parse; exact locations), M1; NFR-010, NFR-020, NFR-101; `docs/legal/POLICIES_DRAFT.md` §2.4 (clean room); ARCHITECTURE §5, §10

## Context

One ST/SCL frontend must serve four sources:
1. SCL rebuilt from SimaticML `StructuredText` token streams (research/08 §1.3);
2. SCL inside SIMATIC SD `.s7dcl` files ("SCL is represented in its original syntax", research/02 §1.3);
3. Rockwell ST in L5X `STContent` (M3);
4. later, CODESYS/TwinCAT ST (v1.x).

It needs: exact source positions for every IR node (FR-011), error tolerance (one bad statement must not hide a whole block; NFR-040), dialect profiles, robustness against hostile input (NFR-020), and deterministic output.

Permissive candidates (research/05 §2; licences lead-verified): truST/trust-platform (MIT OR Apache-2.0; Rust; logos + rowan + salsa; has a Siemens SCL profile; very active), IronPLC (MIT; Rust), tree-sitter-iec61131-3-st (MIT; base ST only, dialects "planned"), radevgit `plcscl` (MIT; hand-written recursive descent for SCL; single maintainer). Copyleft parsers (RuSTy LGPL-3.0, MATIEC GPL-3.0, Blark GPL-2.0) are excluded and must not be read while writing ours (POLICIES §2.4).

## Options

| Option | Pros | Cons |
|---|---|---|
| **A. tree-sitter grammar** (MIT runtime; MIT base ST grammar exists) | Proven incremental, error-tolerant parsing; editor ecosystem; grammar is declarative | Generated C parser and C runtime inside the core (FFI, separate fuzzing story); SCL and Rockwell dialects must be written by us anyway; the concrete tree is untyped, so lowering code is stringly-typed; precise custom error messages are harder |
| **B. Hand-written recursive descent producing our own AST** | Full control over dialects, errors, limits; pure Rust; easy to fuzz | Losing trivia (comments, whitespace) makes exact round-trips and "comment-only change" detection harder; more code to write |
| **C. Reuse truST / IronPLC components** (permissive) | Fastest start; truST already has a Siemens SCL profile and uses logos + rowan + salsa; active maintainers | External API stability unknown (research/05 flags "check the `trust-syntax` crate's API stability and whether it can be used standalone"); their IR goals (compilers, LSP) differ from ours; dependency risk on a single project |
| **D. Rowan-style lossless CST with a hand-written recursive-descent parser** (our own grammar, logos lexer) | Lossless: every byte, comment and whitespace kept, so positions are exact and round-trips are byte-identical; proven error-recovery pattern (rust-analyzer); typed AST views over the CST; pure Rust; same architecture as truST, so truST parts can be adopted piece by piece | More upfront design than B; rowan trees use more memory than a plain AST (mitigated: CST is dropped after lowering, only spans are kept) |

## Decision

**Option D, with C as an accelerator:**
- Our own **logos lexer + hand-written recursive-descent parser** that builds a **rowan lossless CST**, with typed AST accessors, in crate `lp-st`. Dialect differences (Siemens SCL first: `#` locals, `"quoted"` globals, regions, pragmas; Rockwell ST at M3) are profile flags in the lexer and parser, not separate grammars.
- **Spike S-02 evaluates truST** (`trust-syntax` and related crates) as a direct dependency or vendored fork. If its API is usable standalone and its SCL profile covers the corpus, we depend on it (MIT OR Apache-2.0; prefer Apache-2.0 per POLICIES §2.1) and contribute fixes upstream. If not, we write `lp-st` ourselves, using truST and IronPLC only as permissive references, and record this in the clean-room log (POLICIES §2.4.4).
- tree-sitter is **not** used in the core. The web app highlights SCL with CodeMirror's own parser (ADR-0008).

Hard limits in the parser: max tokens per file, max nesting depth, max recovery attempts; on limit → error for that unit, unit becomes opaque, affected SFs unknown.

## Consequences

- Exact `file:line:col` for every IR node, and byte-identical text reconstruction (useful for comment-only-change classification and for the HTML report).
- One frontend for SimaticML SCL, SD SCL and L5X ST, so fixes help all formats.
- The parser is pure Rust and fuzzable with cargo-fuzz (ADR-0014).
- Effort: S-02 plus M1. M1 acceptance (≥ 95% of corpus files parse) is tested on SD/SimaticML SCL from the permissive corpus plus our self-authored files (research/08 corpus manifest).
- Source log: we record, with dates, which permissive projects and documents we used (POLICIES §2.4.4).

## Sources (accessed 2026-12-15)
- `docs/research/05-oss-and-corpus.md` §2 (candidate list, licences, activity).
- `docs/research/08-format-samples.md` §1.3, "Implications" 3 (SCL token stream rebuild).
- rowan: https://github.com/rust-analyzer/rowan ("library for lossless syntax trees"; MIT/Apache-2.0).
- logos: https://github.com/maciejhirsz/logos (MIT/Apache-2.0).
- tree-sitter: https://github.com/tree-sitter/tree-sitter (MIT; incremental, error-tolerant).

## Addendum 2026-12-15: S-02 parser sub-spike result

**Decision confirmed: build our own (logos 0.16 + recursive descent + rowan 0.17); truST and IronPLC are reference-only.** Full report with sources: `crates/lp-st/SPIKE_S02.md`.
- truST (MIT OR Apache-2.0): its `trust-syntax` parser is not published on crates.io (the crates.io name belongs to an unrelated project), so it would need a git dependency, which `deny.toml` forbids (`allow-git = []`). Its documented Siemens profile treats attributes as trivia, which conflicts with IR-08 (unknown attributes must be reported). Fast-moving internal versioning is an API-stability risk.
- IronPLC (MIT): PEG parser to an AST, not lossless; Siemens SCL is not listed in its README.
- Only READMEs, documentation and manifests were read; no source code was read or copied, so no attribution is needed. Because we use the same stack as truST, parts may be adopted later through the licence intake process (POLICIES §2.4).
- Known gaps and UNVERIFIED SCL grammar facts are listed in `SPIKE_S02.md`; they must be checked against the Siemens SCL reference and real exports.
