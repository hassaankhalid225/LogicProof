# lp-ir design notes

Decisions taken while implementing `docs/architecture/IR_SPEC.md` (LPIR v1) where the spec is
silent, ambiguous or would conflict with another rule. The rule of thumb was: choose the
conservative option (more reported changes, more unknowns, fail closed) and record it here.
Each note names the IR rule it relates to. Code comments cite these notes as `D-nn`.

Status: written 2026-12-15 for milestone M1 part A. Canonical-form version `lpir-canon/1`.
Changing any decision marked **(hash)** changes canonical bytes or hashes and therefore needs a
review, a rerun of `tests/golden/compute_golden.py`, and a new `CANON_VERSION` (IR-35).

## D-01 Scope of the crate (IR-01, IR-02)
`lp-ir` holds the data model, canonical forms and hashes only. It parses nothing (no SimaticML,
SD, L5X or ST) and folds nothing (L2 → L3 is `lp-lower`). It also has no deserialiser for
stored IR documents yet: ARCHITECTURE §19 says stored IR is re-derived from raw artefacts on
upgrade, and no consumer needs to read IR JSON back in M1. Because there is no IR parser, no
`ir_roundtrip` fuzz target was added; the property tests check serialise → JSON parse →
re-serialise stability instead. Add both when a reader is needed.

## D-02 Unit-relative local variables in hashed content (§5, §11, ANALYSIS_SPEC §f.3) (hash)
§11 says locations inside hashed content use SIKs. A unit's own variables would then carry the
unit SIK (`dev:d/unit:::FB1/var:x`), so a renamed unit could never have an equal `unit.sem`,
which ANALYSIS_SPEC §f.3 step 2 ("equal `unit.sem` → renamed") needs. Locations of the
containing unit's own variables are therefore `Root::Local { name }` (relative to the unit);
everything outside the unit is referenced by SIK. Still no NIDs, `UId`s or ordinals.

## D-03 `Root::Decl` instead of `Tag(device, name)` (§5) (hash)
`Root::Decl { sik }` covers global tags, L5X controller tags and L5X program tags (accessed
from routines, which are separate units). The SIK already contains the device. `Root::Db`
keeps DB roots separate, as in the spec.

## D-04 `Expr::OpResult` (§6.1, §6.2 Edge "out … or Expr-result", §7.2) (hash)
The §6.1 grammar has no way to use the value an op produces on a wire (o1 → e1 → guard of o2
in §7.2). `Expr::OpResult { op, pin }` adds it. In canonical form it is serialised with the
referenced op's `op` hash (Merkle style), never with the op index, so permuting the op list
does not change any hash. A reference cycle is an error (`IrError::OpRefCycle`); wire cycles
must be broken with a `Pseudo(Feedback)` location (§7.1 step 7).

## D-05 Unresolved symbols (§14 invariant 2)
§14 requires every location to resolve to a declaration or be explicitly `Pseudo`/`Abs` with a
reason. An unresolved symbol is `Pseudo(Unresolved, <source text>)`, and the op should carry
`Widening::UnresolvedSymbol`. Analysis must treat it like `Top` for overlap (to be decided in
`lp-model`/`lp-graph`; conservative reading).

## D-06 Expression canonical form and `Nary` ordering (§6.1, IR-29) (hash)
- Pool ids are in-memory handles. The canonical form of an expression is its **tree**,
  independent of interning order and sharing. Risk: a DAG with heavy diamond sharing expands
  exponentially. Real networks are expected to be shallow; if `lp-lower` meets a problem case,
  switch to a Merkle form (sub-expressions by hash) in a new `canon` version.
- §6.1 says commutative operands are sorted "by canonical hash". §11 defines no hash kind for
  expressions, and adding one would be a spec change. Operands are sorted by their **canonical
  JSON bytes** instead: equally deterministic, total, and easy to recompute. Duplicates are
  kept (multiset). `Opaque` expression inputs are a set (duplicates removed).
- `PureCall` arguments and `Binary` operands keep their order.

## D-07 Object conventions in canonical form (§10) (hash)
Tagged unions are objects with a `"k"` member. Absent optional fields are absent members, never
`null` (IR-31). A `Fact` is `{"src": <source>, "v": <value>}` or `{"unknown": <reason>}`.
Literal integers and durations are always decimal strings (IR-30); other integers are JSON
integers within ±(2^53−1) and decimal strings outside (IR-28). REAL bit patterns are
`"0x"` + 8 (binary32, `"k":"real32"`) or 16 (binary64, `"k":"real64"`) lowercase hex digits.

## D-08 Set ordering (IR-29) (hash)
One rule for every set: elements sorted by the bytes of their canonical JSON, duplicates
removed (multisets keep duplicates). Maps keyed by SIK or name are JSON objects (RFC 8785
member order). Exception: the `snapshot` list is sorted by the UTF-8 bytes of the path, as
§4.1 says "sorted by path".

## D-09 Order relation of graph networks (IR-23, §11 `network.sem`) (hash)
`OpOrder::Partial` holds the wire-induced pairs. Before hashing, the relation is replaced by
its **transitive reduction** (unique for a DAG), and pairs are written as `[op hash, op hash]`
in a sorted multiset; op hashes themselves are a sorted multiset. So the op list order, and
whether the producer gave a reduced or closed relation, do not matter. A cycle is an error
(`IrError::OrderCycle`). Text bodies use `Sequential` or `Cfg`; there the op list order is
semantic (IR-22) and kept. CFG successor lists are sets.

## D-10 What `network.sem` and `unit.sem` contain (§11) (hash)
- `network.sem` = op hashes + order + labels + **language** + content kind (`empty`, `graph`,
  `text`, or `opaque` with reason). The ordinal is excluded (inserting a network must not
  change the others; position is kept by the ordered list in `unit.sem`). Language is
  included conservatively.
- `unit.sem` = kind, language, safety class + reason, protection, **number**, interface,
  semantic and unknown attributes, and the ordered `network.sem` list or the opaque body.
  The unit's **name, namespace and SIK are excluded** (identity; see D-02). The block number
  is included although §13.1 calls it a hint: absolute DB accesses depend on it, so a
  renumbering is reported (conservative).
- `unit.sem` covers the interface but declarations carry no SIK inside it (name + scope only).
- Diagnostics, provenance, titles and comments are never in semantic forms (IR-32).

## D-11 Unknown everywhere (IR-06, §3.2)
- Constructors (`Unit::new`, `Declaration::new`, `Task::new`, …) set every fact to
  `Unknown { reason: "not-recorded" }`. Nothing is defaulted to a plausible value. The only
  constructor default is the process-image model, which §4.3 defines as a reported default
  (`FactSource::Default`).
- `SafetyClass::Unknown` is allowed for units too (§4.6 lists only safety | standard).
- `Unit::language` and `Unit::protection` are `Fact`s; `Unit::number`, declaration start
  values, addresses, I/O bindings and aliases are `Option<Fact<_>>`, where `None` = absent in
  the source and `Some(Unknown)` = present but not understood (IR-31: absent ≠ default).
- The fact source is part of the semantic form (an `inferred` value confirmed by a user is a
  reported change); the fact's `SourceRef` is presentation. The reason text of an unknown is
  semantic.

## D-12 Opaque bodies (§4.10, §6.10, ANALYSIS_SPEC §d)
- A know-how-protected or source-protected unit gets `Body::Opaque` with
  `ContentStatus::Invisible`, not an absent body (§4.6 says "absent for … protected units");
  only data units have no body. This keeps "every unit is modelled or opaque with a reason"
  (§14 invariant 6) checkable.
- ANALYSIS_SPEC §d says changes inside visible-content opaque bodies (STL, GRAPH, SFC) are
  detectable through `unit.sem`. `OpaqueBody::content_digest` carries a digest of the visible
  content, computed by the producer over its noise-free form; it is in `unit.sem`. Its exact
  composition belongs to the parser that produces it (open question Q-3).

## D-13 Text bodies (§4.12, IR-15)
`TextL2` stores the rebuilt text and the token map. The AST is owned by `lp-st` (parallel
work; `lp-ir` must not depend on it) and is re-derived from the text deterministically. L3
holds the analysis view.

## D-14 Interface as a flat list (§4.7)
The interface is `Vec<Declaration>` in source order; each declaration has its scope, and
sections are the contiguous runs of one scope. Section order and member order are both kept,
which is all §4.7 makes semantic.

## D-15 SIK and NID escaping (IR-25, IR-27) (hash)
IR-27 escapes `/`, `%`, `"` and control characters. `lp-ir` also escapes `:` and `.` (as
`%3A`, `%2E`; UTF-8 bytes, uppercase hex) so that `unit:<ns>::<name>` and `var:<a>.<b>` stay
injective for any vendor name (e.g. `Safety.DataFromStandard` is one segment, IR-03). A
Siemens unit without namespace is `dev:<d>/unit:::<name>`.

## D-16 L5X program SIK (§9.1)
§9.1 lists routine, AOI and UDT keys but no program key. A program owns program tags, so
`Sik::l5x_program` gives `dev:<d>/prog:<P>`. IR-05 case folding is the caller's job: the L5X
front end passes the folded key and keeps the spelling in `Unit::name` (Unicode simple case
folding needs a table; deferred to M3, IQ-5).

## D-17 Global tags and `project.sem` (§4.2, §4.3, §9.1, §11) (hash)
- Tag-table tags live in `Device::tags` keyed by `dev:<d>/tag:<name>`; the table name is an
  attribute (class chosen by the producer; `presentation` makes a move between tables
  invisible, as §9.1 intends). `UnitKind::TagTable` remains available.
- `project.sem` = vendor + per device: processor type, safety level, `SafetyInfo`, signatures,
  process-image model, (unit SIK → `unit.sem`), tags, tasks, runtime groups. Device name is
  identity (in the SIK) and excluded. The engineering version and installed products are
  presentation. `safety_function_map_ref` is an analysis input, not code, and is excluded
  (the mapping is versioned and bound to records separately).
- Human-entered signatures and RTG group signatures are included (conservative).

## D-18 REAL/LREAL literals (IR-30)
`decimal_to_f32_bits`/`decimal_to_f64_bits` accept `[+-]digits[.digits][(e|E)[+-]digits]`
with single `_` separators between digits and convert with the Rust standard library parser,
which rounds to nearest, ties to even. Known answers (including exact ties at 1 + 2^-24 and
1 + 3·2^-24, and the smallest subnormal) are checked in unit tests and were computed
independently in Python. A value that rounds to infinity is rejected (`IrError::InvalidReal`),
never clamped. `-0.0` keeps its sign bit. Other spellings (`1.`, `.5`, `inf`) are rejected; a
front end that meets them should keep the literal as `LiteralValue::Raw`.

## D-19 Artefact path normalisation (IR-07a)
- `\` is a separator and becomes `/` (Windows exports). Leading `./` is removed. Leading `/`,
  a drive letter (`C:`) as first segment, empty segments, `.`/`..` segments and NUL are
  rejected.
- Collision check: NFC (crate `unicode-normalization`, MIT OR Apache-2.0 + Unicode-3.0),
  then every character upper-cased then lower-cased, then NFC. This is at least as strict as
  Unicode simple case folding (it also merges `ß`/`ss`, and catches `ς`/`σ` and `K`/`k`),
  so it may flag rare false collisions: fail closed (blocking), never a missed collision. The
  key is never stored or hashed.

## D-20 Types inside a namespace (§9.1) — spec gap
§9.1 gives types the key `dev:<d>/type:<name>` without a namespace. SIMATIC SD / SCL sources
can declare the same type name in two namespaces (`NAMESPACE A … TYPE "T"` and `NAMESPACE A.B
… TYPE "T"`, seen in public sources), which would then share one key and be merged silently.
`Sik::namespaced_type` gives `dev:<d>/type:<namespace>::<name>` for a non-empty namespace (the
form of the unit key); root types keep `dev:<d>/type:<name>`, so no existing key changes. The
namespace is one segment as written (`Unit%2EPart`), as for units. To be folded into §9.1.

## D-21 Analysis version (ADR-0025 condition 8)
`ANALYSIS_VERSION` (`lp-analysis/N`, in `version.rs`) names the semantics of lowering, model,
graph, slice, diff and impact. **Bump it whenever a change to any of them changes hashes or
results** (verdicts, slices, change records) for the same input, even when the canonical form
(`CANON_VERSION`) is unchanged. It is a field of `ToolVersions` (canonical key `analysis`),
`hashes_comparable` requires it to be equal, and the slice, diff and impact JSON outputs carry
it as `analysis_version` (part of their hashes). Canonical vectors do not contain it.

## Open questions
- **Q-1 (IQ-1, IR-23):** if TIA does evaluate independent sub-graphs in `Parts` order, the
  `doc_order` hint becomes semantic and `network.sem` must include it (new `canon` version).
- **Q-2 (D-06):** expression tree expansion size on real networks; measure in M2 (S-01).
- **Q-3 (D-12):** composition of `OpaqueBody::content_digest` for STL/GRAPH/SFC (which
  tokens are noise). Until defined, producers should hash the full visible body text, which
  over-reports changes (conservative).
- **Q-4 (D-10):** confirm with the founder/FS advisor that a block-number change alone should
  be a reported `unit.sem` change.
- **Q-5 (§4.7, IR-08):** attribute-class table (`attr_table`) lives outside `lp-ir`;
  producers must classify, and unclassified attributes must be inserted as `Unknown`.
- **Q-6 (IQ-5, IR-05):** L5X simple case folding implementation (table source and licence).
- **Q-7 (IR-19):** parameter passing is recorded per binding only; the may-alias model is an
  analysis concern (`lp-model`), not stored in the IR.
