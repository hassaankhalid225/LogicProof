# Spike S-02 (ST/SCL part): reuse truST or IronPLC, or build `lp-st`?

- **Date:** 2026-12-15 (all sources accessed 2026-12-15)
- **Scope:** the parser-reuse question of S-02 (RISK_REDUCTION_PLAN §4, method step 3) and ADR-0003
  ("Option D, with C as an accelerator"). SimaticML/SD handlers are out of scope here.
- **Timebox:** about 1 hour of research, then implementation.
- **Decision:** **build `lp-st` ourselves (ADR-0003 option D); truST and IronPLC are reference-only.**
  No code, grammar rule, test file or comment was copied from either project.

## Summary

truST's parser crate (`trust-syntax`) has the architecture ADR-0003 asks for (logos + rowan), but it
is not published on crates.io, so using it means a git dependency, which our supply-chain policy
does not allow without approval (`deny.toml`: `allow-git = []`, DP-2). Its Siemens profile is
documented as a "v1 baseline" that treats Siemens attributes as trivia, and its documentation does
not mention several SCL constructs we need. IronPLC's parser is a PEG parser that builds an AST, not a
lossless tree, and does not list Siemens SCL. Building our own parser on the same stack (logos 0.16,
rowan 0.17) costs little and keeps the option to adopt truST pieces later with attribution.

## Findings

### truST / trust-platform

| Question | Finding | Source |
|---|---|---|
| Licence | "Licensed under either of MIT or Apache-2.0, at your option"; the repository lists both licence files. Workspace `license = "MIT OR Apache-2.0"`. On the allow-list (POLICIES_DRAFT §2.1). | [T1], [T2] |
| Parser crate | `crates/trust-syntax`, description "Lexer, parser, and concrete syntax tree for IEC 61131-3 Structured Text"; dependencies `logos`, `rowan`, `text-size`, `drop_bomb` (workspace-pinned: logos 0.16.1, rowan 0.17.0). | [T2], [T3] |
| Standalone use / distribution | **Not on crates.io under its own name.** The crates.io name `trust-syntax` (versions 0.1.0–0.2.2) belongs to an unrelated project (`briannadoubt/trust`, "Parsing and re-emission for the Trust dialect"). Consuming truST needs a git dependency or a vendored copy. | [T4]; `cargo info trust-syntax` |
| API stability | Workspace version 0.45.0, internal crates pinned with `=0.45.0`; 44 workspace members (runtime, LSP, simulators, device ports); 6,333 commits. High churn; no stability promise found. Stability is UNVERIFIED. | [T1], [T2] |
| Siemens SCL profile | Documented as "v1 baseline": `#` local references in expressions, assignments, call statements and `FOR` variables. "Siemens-specific pragmas/attributes are parsed as pragmas (trivia), not executed semantics." The page does not mention `"quoted"` names, `REGION`, `GOTO`, `VAR_TEMP`, `DATA_BLOCK` or `ORGANIZATION_BLOCK` as parser input (its exporter *writes* `ORGANIZATION_BLOCK`). Coverage of those is UNVERIFIED. | [T5] |
| Fit with our needs | We must report attributes such as `S7_Optimized_Access` and member attributes, because unknown attributes must never be dropped (IR_SPEC IR-08). Trivia pragmas would need a fork. | IR_SPEC IR-08 |
| Corpus coverage | Not measured: the private corpus repository is not available in this worktree. UNVERIFIED. | — |

### IronPLC

| Question | Finding | Source |
|---|---|---|
| Licence | MIT (repository licence and badge). On the allow-list. | [I1] |
| Parser technology | `compiler/parser` (`ironplc-parser` 0.261.0) depends on `logos` 0.16.1 and `peg` 0.8.5: a PEG parser producing an AST (`ironplc-dsl`), not a lossless CST. | [I2] |
| Distribution | crates.io has only `ironplc-parser`/`ironplc-dsl`/`ironplc-plc2x` 0.1.1 from an older repository (`garretfick/ironplc`); the current 0.261.0 is not on crates.io (UNVERIFIED whether it is published elsewhere). | `cargo search ironplc` |
| Dialects | README lists ST (`.st`, `.iec`), PLCopen XML and TwinCAT files; Siemens SCL is not mentioned. | [I1] |
| Fit | No lossless round-trip (needed for comment-only-change detection and exact report rendering, ADR-0003); no SCL. Useful later as a reference for TwinCAT (research/05). | — |

### Others

- `tree-sitter-iec61131-3-st` 0.1.2 (MIT) is on crates.io; ADR-0003 rules tree-sitter out of the core,
  so it was not evaluated further.
- Copyleft parsers (RuSTy, MATIEC, Blark) were **not opened** (POLICIES_DRAFT §2.4.2).

## Decision

1. `lp-st` is our own logos lexer + hand-written recursive-descent parser building a rowan lossless
   CST with typed AST views, exactly as ADR-0003 option D describes.
2. truST and IronPLC are **reference-only**. For this spike we read only their README, documentation
   pages and Cargo manifests (licences, crate layout, dependency versions, documented dialect
   scope). We did not read their parser or grammar source files, so no attribution is needed and
   nothing in `lp-st` derives from their code.
3. We use the same stack versions as truST (logos 0.16, rowan 0.17), so individual truST parts can
   still be adopted later through the POLICIES_DRAFT §2.5 intake, with the licence notice kept.
4. **Revisit** if truST publishes its syntax crate on crates.io with a stated API stability policy,
   or if `lp-st` misses the M1 bar (≥ 95% of corpus ST/SCL files) on constructs truST handles.
5. ADR-0003 asks for this decision to be recorded in the ADR; `docs/` is outside this task, so the
   lead should copy the decision into ADR-0003 (source log per POLICIES_DRAFT §2.4.4).

## Sources used to write the grammar (clean-room log, POLICIES_DRAFT §2.4.4)

- IEC 61131-3 Structured Text as commonly documented (statement set, operator priorities, literal
  forms). The standard text itself was **not** read; items that depend on it are marked below.
- `docs/research/02-plc-formats.md` §1.2–1.3, `docs/research/08-format-samples.md` §1.3, §2 and edge
  cases 18–19 (SCL token streams, SD pragmas with `"..."` values, `VAR RETAIN`, `VAR CONSTANT`,
  empty actual parameters, `et =>` without a target), `docs/research/03-analysis-techniques.md` §4
  (SCL has labels and jumps), `docs/architecture/IR_SPEC.md` §4.12, `INSTRUCTION_SEMANTICS.md` §3.11.
- General knowledge of TIA Portal SCL source files (block header, `BEGIN`, member attributes).
  Everything taken only from this is marked UNVERIFIED below.
- truST and IronPLC: manifests and documentation only (see Decision 2).
- Coverage run (`COVERAGE.md`, 2026-12-15): public permissive ST/SCL files were used only as parser
  **inputs** to find unsupported forms. No grammar or parser code was read or copied from them;
  every regression fixture for the resulting fixes is self-authored and synthetic.

## Grammar facts that are UNVERIFIED (to check against the Siemens SCL reference / IEC text)

| Item | What `lp-st` does |
|---|---|
| `/* ... */` comments in Siemens SCL (IEC edition 3 has them, from memory) | Accepted in both dialects |
| Nested `(* (* *) *)` comments | Not nested in either dialect (`Dialect::nested_comments`) |
| `&` as `AND` in SCL | Accepted as `AND` in both dialects |
| Priority of unary minus vs `**`, and associativity of `**` | Unary binds tighter; `**` is left-associative |
| `<,>,<=,>=` above `=,<>` in SCL | Two levels, as in IEC |
| `AND_THEN`, `OR_ELSE` | **Not supported** (could not be verified for either dialect) |
| Classic S7-SCL `LABEL ... END_LABEL` declaration section | Not supported; `label:` and `GOTO label;` are |
| `VAR_STAT` keyword | Accepted as a section keyword |
| Header attributes `TITLE`, `VERSION`, `AUTHOR`, `FAMILY`, `NAME`; flags `KNOW_HOW_PROTECT`, `UNLINKED`, `READ_ONLY`; value = rest of line | Accepted in SCL only |
| Member attributes after the name (`x { A := 'v' } : Bool;`) | Accepted after names, after the type and after the initialiser |
| `REGION` title = rest of the line | As stated |
| Literal prefixes `S5T#`, `S5TIME#`, `DTL#`, `B#`, `W#`, `DW#`, `LW#`, `L#` | Accepted as typed/duration literals |
| `%IW256:P` peripheral suffix; `%DB1.DBX0.0` | Lexed as one direct-address token |
| Combined assignments `+=`, `-=`, `*=`, `/=` in SCL (added after the coverage run, `COVERAGE.md`) | Accepted in SCL as `ASSIGN_STMT` with its own operator token; `ST0203` in IEC ST |
| `(/* ... */)` between statements (TIA block templates, `REGION DESCRIPTION`) | Kept as a `PAREN_COMMENT` node in SCL and IEC; only where a statement starts |
| Text after `END_REGION` on the same line | Kept as `REGION_END_NAME`, unless the rest of the line holds `:=` or `;` |
| `VAR DB_SPECIFIC` / `VAR_OUTPUT DB_SPECIFIC` ("set in IDB" retentivity) | Contextual section qualifier, like `PERSISTENT` |
| SIMATIC SD `DATA_BLOCK name : "UDT"` | Accepted; the type is the data block type |
| SIMATIC SD / SCL `NAMESPACE A.B … END_NAMESPACE` around declarations (222 public sparkz `.s7dcl` files, 2026-12-15) | SCL only: `NAMESPACE_DECL` with a `NAMESPACE_NAME` of identifiers joined by `.` on the `NAMESPACE` line; `NAMESPACE`/`END_NAMESPACE` are contextual words, not keywords. Nested `NAMESPACE`, a malformed path or a missing `END_NAMESPACE` are errors (nested: `ST0202`). IEC ST keeps `NAMESPACE` unsupported (`ST0202`). How names resolve: `lp-lower` DESIGN_NOTES L-17 |
| Array start values without brackets (`Array[0..2] of Int := 1, 2, 3;`, seen in SD sources) | Accepted as an array initialiser |
| IEC directly represented variable without a name (`AT %IX0.0 : BOOL;`), `n(a := 1)` repeat elements, `;` before `END_TYPE` optional | Accepted (IEC text not read; the last two are tolerance for CODESYS-style sources) |

## Sources

- [T1] https://github.com/johannespettersson80/trust-platform (README, licence section) — accessed 2026-12-15
- [T2] https://raw.githubusercontent.com/johannespettersson80/trust-platform/main/Cargo.toml — accessed 2026-12-15
- [T3] https://raw.githubusercontent.com/johannespettersson80/trust-platform/main/crates/trust-syntax/Cargo.toml — accessed 2026-12-15
- [T4] https://crates.io/api/v1/crates/trust-syntax — accessed 2026-12-15
- [T5] https://johannespettersson80.github.io/trust-platform/migrate/siemens/ — accessed 2026-12-15
- [I1] https://github.com/ironplc/ironplc (README) — accessed 2026-12-15
- [I2] https://raw.githubusercontent.com/ironplc/ironplc/main/compiler/parser/Cargo.toml — accessed 2026-12-15
- crates.io metadata via `cargo info` / `cargo search` for `logos` 0.16.2, `rowan` 0.17.0,
  `trust-syntax`, `ironplc-*`, `tree-sitter-iec61131-3-st` — accessed 2026-12-15
- `docs/research/05-oss-and-corpus.md` §2 (candidate list; lead spot-check of licences)

## Confidence

- High: licences, crate layout, crates.io status (checked directly).
- Medium: truST SCL coverage (documentation only, not run on our corpus).
- Low until the corpus run: whether `lp-st` reaches the M1 bar on real exports. The public coverage
  run (`COVERAGE.md`) is a first data point; native TIA exports from the private corpus are still
  missing.
