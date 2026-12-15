# lp-lower design notes (ST/SCL lowering, M1 part C)

Decisions taken while implementing the ST/SCL lowering against `docs/architecture/IR_SPEC.md`
(LPIR v1) and `crates/lp-ir/DESIGN_NOTES.md` (D-xx), and the spec gaps they paper over. Every
vendor semantic claim below that does not come from the spec or from research/08 is marked
**UNVERIFIED**; none of it was checked against TIA Portal, an SCL reference manual or the
IEC 61131-3 text. The lowering is decision support input: where the semantics are not known it
widens (more dependences), never narrows.

Entry points: `lower_st_source[_with]` (files), `lower_st_body` (bare statement lists),
`defuse::op_defuse`, `dump`. CLI: `logicproof ir`.

## L-01 Artefact formats for plain sources (§8, IR-07) — spec gap
`ArtefactFormat` had only SimaticML and SD formats. `lp-ir` gained `scl-source` and
`st-source` (commit "feat(ir): add scl-source and st-source artefact formats"). An SCL source
exported from TIA and a hand-written IEC ST file are the two plain-text artefacts M1 reads.
Provenance of every op/declaration/unit is `SourceRef{artefact hash, path, format, unit,
network 1, VendorKey::Line(line), span(line:col..end_line:end_col)}`; columns count Unicode
scalar values, a BOM does not shift columns, `\n`, `\r\n` and lone `\r` end lines.

## L-02 Units, SIKs and kinds (§4.6, §9.1, IR-25)
- `FUNCTION` → `Fc` in the SCL dialect, `Function` in IEC ST; `FUNCTION_BLOCK` → `Fb`;
  `PROGRAM` → `Program`; `ORGANIZATION_BLOCK` → `Ob`; `DATA_BLOCK` → `InstanceDb` if it is
  based on a function block in scope, else `GlobalDb`; each `TYPE` definition → `Udt`.
- SIKs: `Sik::siemens_unit(dev, namespace, name)` for every POU (also IEC ST, which has no
  vendor scheme yet; the device defaults to `cpu0` because a source file names none),
  `Sik::type_` for types, `Sik::tag` for `VAR_GLOBAL` entries. Two units with one SIK in a
  file: the second is not lowered and is listed as an unparsed region (blocking).
- Data blocks have no body. `lp.db.based_on` (semantic) records the base as written. An inline
  `STRUCT` base becomes the DB's members. `BEGIN` start values become semantic attributes
  `init:<canonical location JSON>` = canonical literal (L-14).
- A source text is readable, so `protection = none` unless the header has `KNOW_HOW_PROTECT`
  (then `know-how-protected`, with the body still lowered; what that flag means inside a
  source file is UNVERIFIED). `safety` stays `unknown/not-recorded`: a source file does not
  say whether a block is F-code. Block numbers are not in sources: `number` absent.
- `language` = `SCL`/`ST` for code, `DATA` for DBs and UDTs.

## L-03 Names, case and resolution (IR-03..IR-05, §5, D-05)
- Declared names, type names and member names are stored exactly as written (IR-04);
  quotes of Siemens quoted names are removed.
- Lookup is **exact, then ASCII-case-folded** (`lp-model::scope`). IR-05 calls Siemens matching
  case-sensitive; IEC identifiers are case-insensitive (UNVERIFIED, standard not read). For
  code that compiles under either rule the result is the same. A folded lookup with two
  candidates is ambiguous → unresolved + warning. References are normalised to the declared
  spelling, so the case of a reference does not change any hash.
- SCL: `#x` is a local; an unquoted name is local, then global; `"x"` is global (tag, then
  DB), then a local (for DB start values and quoted member names). IEC ST: names are local,
  then global. Assigning to the function's own name is its return value (`Ret_Val`).
- `VAR_EXTERNAL` (and `VAR_GLOBAL` inside a unit) entries are interface declarations with
  scope `global_tag` and attribute `lp.section`; references resolve to the global variable
  (`Root::Decl{tag SIK}`), not to a local.
- Unresolved names: `Pseudo(Unresolved, key)` with the name as written (`#x`, `"x"`, `x`) and
  `Widening::UnresolvedSymbol` on the op (D-05). Two-pass project builds: lower every file,
  merge `LoweredFile::global_scope()`, lower again with `lower_st_source_with`.
- Locals are `Root::Local` (D-02), globals `Root::Decl`, DBs `Root::Db`, direct addresses
  `Root::Abs{device, area, bit_offset = byte·8 + bit, bit_width}`; `%IW64:P` keeps area `I`
  and adds widening `peripheral-access` (process image vs. peripheral is not modelled).
- Member names of system FB instances are upper-cased (`#t.q` → `#t.Q`): IEC pin names are
  upper case (UNVERIFIED per vendor instruction; the catalogue does not list members yet).

## L-04 Declarations and types (§4.7, §4.8, IR-10, IR-31)
- Sections map to scopes: `VAR_INPUT/OUTPUT/IN_OUT/TEMP` directly, `VAR_STAT` → static,
  `VAR` → static in FB/PROGRAM/OB and temp in FC/FUNCTION, any `CONSTANT` section →
  `constant`, DB sections → `db_member`. `RETAIN`/`NON_RETAIN` → `retentive` fact; the
  contextual qualifiers `DB_SPECIFIC`/`PERSISTENT` → attribute `lp.section.qualifiers`
  (unknown class; semantics UNVERIFIED).
- A function's return type is a trailing `Return` declaration `Ret_Val` (absent for `VOID`).
  `ENO` is not declared; it is `Root::Local{"ENO"}` when assigned (IR-20).
- Elementary type names are kept as written (`Int`, `INT`); `STRING[n]` → elementary
  `STRING[n]` with the length folded from constants; arrays with constant bounds (named
  constants of the unit or global constants are folded) → `Array`; non-constant bounds →
  `Opaque{array-bounds:…}`.
- No LPIR type exists for enumerations and subranges (spec gap): `Opaque{"enum:(A,B:=5)"}`
  and `Opaque{"subrange:INT(0..100)"}`. `POINTER TO T`/`REF_TO T` → `Pointer{pointer|ref_to}`;
  the target type has no field in `Type::Pointer` (spec gap) and goes to attribute
  `lp.pointer.target` (semantic). Unknown named types → `Opaque{"unresolved-type:<name>"}`.
- Type names that match a system FB table entry (`TON`, `R_TRIG`, `TON_TIME`, …) →
  `SysInstance` with `member_list_incomplete = true`; a `LibVersion` member attribute becomes
  its version, else `not-recorded`.
- Start values: literal → `Known`; aggregate (`[…]`, `(a := …)`) → `Literal::raw(canonical
  JSON, ty "AGGREGATE")`; anything else → `Unknown{"non-literal:<normalised text>"}` + warning.
  Absent stays absent (IR-31).
- Unnamed `AT %IX0.0 : BOOL;` (IEC) → a declaration named by its address as written, attribute
  `lp.decl.unnamed` (L-15).
- Pragmas `{ a := 'v' }` → attributes of class **unknown** with one level of quotes removed
  (`'TRUE'` = `"TRUE"`), because no attribute classification table exists yet (IR-08: an
  unknown attribute change is reported). Header `VERSION/AUTHOR/FAMILY/NAME` →
  `header:<KEY>` presentation; `TITLE` → unit title; header flags → `flag:<WORD>` unknown.
  Non-`name := value` pragma content → `lp.pragma.raw`.

## L-05 Text bodies: CFG (§6.9, IR-22, D-09) — spec gap on edge polarity
- One network (ordinal 1) per code unit; content = `Text{text of the statement list, one token
  span per op}`; ops in `OpOrder::Cfg`. The op list order is statement order (IR-22).
- All ops have guard `TRUE` except calls with `EN` (IR-20) and writes whose address depends on
  values (L-07); control dependence comes from the CFG.
- `IF/ELSIF/ELSE` → per condition a conditional `Jump{cond, "$else", negate: true}`; `CASE` →
  an IF chain with tests `Cmp(Eq)` / `And(Ge, Le)` for ranges, `Or` over labels, target
  `$case-next`; `WHILE`/`FOR` → head block with `Jump{cond, "$loop-exit", negate}`; `REPEAT`
  → body, then `Jump{cond, "$loop-head", negate: true}`; `FOR` = init assign, head condition
  `Cmp(Le)` (no step or constant positive step) / `Cmp(Ge)` (constant negative step) /
  `Opaque{"for-condition"}` (variable step; sign unknown), increment assign at the
  continue block. The end expression is evaluated in the head each iteration (whether SCL
  evaluates it once is UNVERIFIED; re-reading only adds dependences).
- **Polarity convention (spec gap):** `CfgBlock.succs` is a set, so it cannot say which
  successor is taken when the jump fires. Convention: for a block that ends in a conditional
  jump, successor `index + 1` is the fall-through (condition false after `negate`), the other
  successor is the target. The builder always allocates the fall-through block next.
- `EXIT`/`CONTINUE`/`GOTO` → unconditional `Jump` (`$loop-exit`, `$loop-continue`, label);
  `RETURN` → `Return{TRUE}`; the following block has no predecessor (unreachable code is kept,
  not dropped). Labels start a block with a `Label` op and are listed in `Network::labels`.
  `GOTO` to an unknown label → blocking diagnostic and edges to every block. `EXIT`/`CONTINUE`
  outside a loop → blocking diagnostic and an edge to an exit sink block.
- `REGION` is transparent (title is presentation); empty statements produce no op.

## L-06 Expressions and def/use (§6.1, IR-16, IR-19..21, D-06)
- `AND/OR/XOR` → flattened `Nary`; `+ - * / MOD **` → `Binary` (no type inference, so integer
  `+` is not treated as commutative: swapping operands is reported, conservative); comparisons
  → `Cmp`; unary minus on numeric literals is folded into the literal; `NOT` → `Unary`.
- `x += e` (SCL) is `x := x + e` (read and write of `x`); also `-=`, `*=`, `/=`.
- `defuse::op_defuse` gives uses, control uses, must- and may-definitions per op. A write is a
  must-definition only if guard and `EN` are `TRUE` and the location is precise (no `AnyElem`,
  `Top` or unresolved root, no partial slice). Function and FB outputs are must-definitions
  without `EN` (copy-out, IR-19), may-definitions with `EN` (IR-20). In/out actuals are read
  and may-written. Instance locations are read and may-written by every FB/stateful call.
- `Expr::OpResult{op, "Ret_Val"}` carries a function result; the call op is emitted before the
  statement that uses it (hoisting), in the same block.

## L-07 Array indices and pointers (IR-16, §5 widening)
- Constant indices (literals, local or global integer constants) → `Sel::Elem`. Any variable
  index → `Sel::AnyElem` + `Widening::VariableIndex`. A read is
  `PureCall{"lp.index", [Read(base[*]…), idx…]}` so the index is a data dependence of the
  value; a write gets guard `Opaque{"target-address", idx…}` so the index is a control
  (address) dependence of the write. Multi-dimensional `a[i, 0]` is one `Elem` of all indices
  or one `AnyElem`.
- `p^` → `Pseudo(Top)` + `Widening::PointerTarget`; reads are `Opaque{"pointer-target",
  [Read(Top), pointer]}`, writes get the pointer as `target-address` guard.

## L-08 Slices — spec gap (IR-16)
`x.%X3` → `Sel::Bit(3)`. `x.%B0/%W0/%D0` have no selector in LPIR v1: the location is the whole
`x` with widening `partial-slice`; writes are may-definitions. IR-16 does not say whether
`AnyElem` overlaps `Bit`, nor how a byte slice relates to bits (spec gap; `lp-model` overlap
must treat `partial-slice` as overlapping every bit of the base).

## L-09 Calls (§6.7, IR-19, IR-20)
- Callee resolution: a variable of type `FbInstance` → `Call{Unit(fb), instance}`; of type
  `SysInstance` → `Stateful{catalogue id, version, instance}` (EN becomes the guard; `R_TRIG`/
  `F_TRIG` are stateful because which member holds the edge memory is UNVERIFIED); an instance
  DB name → `Call{Unit(fb), instance: Db}`; a code block (FC/FUNCTION, or an FB called without
  instance + warning) → `Call{Unit}`; a standard function from the built-in table → pure
  `Expr::PureCall` (named arguments sorted by name, id `NAME(A,B)`); anything else →
  `Call{Callee::Unresolved(name as written)}`.
- **Unresolved callees:** the lead asked for "opaque op with explicit unknown effects". An
  unresolved call is kept as a `Call` op with `Callee::Unresolved` and widening
  `UnresolvedSymbol` instead of `OpKind::Opaque`, so its bindings stay visible in the hash and
  to analysis. Its effects are unknown: `defuse` marks it `unknown_effects` with `Top` read
  and may-written (D-05 reading), and location actuals of pins with unknown direction are
  bound as in/out (read + may-write) with `DirectionUnknownPin`.
- Pins: formal names are spelled as declared; positional arguments map to `Input/InOut/Output`
  members in declaration order, or to `$i` for unknown callees; `name := ` (empty) →
  `NotSupplied`; `NOT q => x` → key `NOT q`; `ENO => x` → out pin `ENO`; `EN := e` → `en`.
  System FB `:=` pins are treated as inputs (in/out pins of system FBs: UNVERIFIED).
- A pure call as a statement → `Opaque{Other("discarded-result")}` op that reads its operands.

## L-10 Literals (IR-30, D-18)
Integers: sign, `_`, bases 2/8/16 → `Int` (spelling is presentation). Reals: correctly rounded
binary64 for untyped literals in bodies; in initialisers, binary32 when the declared type is
`REAL` (whether TIA types an untyped literal by context: UNVERIFIED). Typed literals `INT#…`,
`REAL#…`: the prefix, upper-cased, is the literal type; durations (`T#`, `LT#`, `S5T#`) →
integer nanoseconds with canonical type; dates/times keep the body raw with canonical type
(`D#` → `DATE`, `TOD`, `DT`, …). Strings: `$$ $' $" $L $N $P $R $T $hh` decoded where
unambiguous; otherwise the literal stays raw. Literal type names are upper-cased while
declared type names are kept as written (IR-10 asks for "as written" for declarations only).

## L-11 Pointers in types — spec gap
See L-04: `Type::Pointer` has no target type.

## L-12 Parse errors (IR-40)
Each lp-st error diagnostic and each `ERROR` node is attributed to the smallest enclosing
element (statement → declaration → section → unit → file):
- broken statement → `Opaque{ParseFailure}` op whose reads **and** writes are its operand set
  (every variable, DB, tag and direct address its tokens name; `^` adds `Top`; names that do
  not resolve stay `Pseudo(Unresolved)`), state `Pseudo(State, "stmt:"+digest)`, content
  `visible`, blocking diagnostic; if it contains `EXIT/CONTINUE/RETURN/GOTO`, its block may
  also leave the body (edge to the exit sink);
- an error on a unit's own closing keyword is blamed on the last top-level statement before
  it (unclosed `IF`/`CASE`), not on the whole unit;
- broken declaration → type `Opaque{"parse-failure:<digest>"}` + blocking diagnostic;
- broken section → attribute `lp.interface.parse_failure` + blocking diagnostic;
- other unit-level errors → `Body::Opaque{ParseFailure, operand set, visible, digest of the
  normalised body}` (DB/UDT: attribute `lp.unit.parse_failure`);
- text outside units → `LoweredFile::unparsed` regions + blocking diagnostic.
Digests use the normalised token text (no trivia, comments or region titles; keywords upper
case), so formatting changes inside broken text do not change hashes.

## L-13 Determinism
No hash maps, clock, environment or I/O in the library. Expression interning, op order, block
order and attribute maps are deterministic functions of the input bytes and options. Tests:
every golden fixture is lowered twice and compared; property tests compare two runs; the fuzz
target asserts equality of two runs.

## L-14 Data block start values (§4.7) — spec gap
LPIR has no place for start values of a DB written in its `BEGIN` section (they override the
declaration start values in TIA; UNVERIFIED). They are unit attributes
`init:<canonical location>` (semantic; `unknown` class when the location is widened);
statements that are not `member := literal` become `init:unparsed:<digest>` (unknown class)
with a warning.

## L-15 Unnamed declarations
IEC allows `AT %IX0.0 : BOOL;` without a name. It cannot be referenced by name, but it
declares that the address is used; it is kept as a declaration named by the address text.

## L-16 What changes `unit.sem` (§11, D-10, IR-22, IR-32)
- Not changed: whitespace, line breaks, comments (also `(/* */)` comments and region titles),
  keyword case, integer spelling, the case of references, the unit name (D-10).
- Changed: any operator, literal value, statement order (text bodies are ordered, IR-22; the
  op hash multiset stays equal when two independent statements swap), renaming a local or
  parameter (declaration names are in the interface and locals are referenced by name, D-02),
  pragma/attribute values, types, start values.

## Open questions
- Q-L1: confirm the CFG polarity convention (L-05) or add an explicit "taken" successor to
  `CfgBlock` in a future LPIR version.
- Q-L2: should unresolved callees be `OpKind::Opaque` (lead wording) or `Call{Unresolved}`
  (implemented, L-09)? Analysis must treat both as Top.
- Q-L3: LPIR types for enums/subranges and pointer targets (L-04, L-11); a selector for
  byte/word slices (L-08); a field for DB `BEGIN` start values (L-14).
- Q-L4: SCL semantics to verify against vendor documentation: FOR end-value evaluation,
  untyped real literal typing, `KNOW_HOW_PROTECT` in sources, `DB_SPECIFIC`, system FB pin
  directions and member names, pass-by-reference of in/out (IR-19).

## Lead decisions (2026-12-15, M1 merge)
- **Q-L2 accepted:** unresolved callees stay `Call{Callee::Unresolved}` with `UnresolvedSymbol`
  widening. Condition (checked on a sample): `defuse` reports `unknown_effects`, `Top` read and
  may-write, plus a `lower.unresolved-callee` warning. Analysis must treat it as Top; a test
  that asserts this must stay in place.
- **Unnamed `AT` declarations (L-15) accepted:** keyed by the address as written, with
  `lp.decl.unnamed`. Revisit if pilot exports show conflicts.
- **New artefact formats `scl-source` / `st-source`:** no `canon` bump (hashes of existing inputs
  are unchanged) and no schema bump before the first pilot release. From the first release that
  reaches a pilot, IR_SPEC IR-35 applies strictly.
- **Q-L1, Q-L3:** deferred to M2/M4 (CFG polarity and LPIR type additions), when LAD/FBD lowering
  and slicing need them.
- **Q-L4 and every `UNVERIFIED` vendor-semantics item:** stay open; verify against the Siemens
  SCL reference and real pilot exports before M4 acceptance. Identifier case folding is
  ASCII-only until verified.
