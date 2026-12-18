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
- SIKs (namespaces: L-17): `Sik::siemens_unit(dev, namespace, name)` for every POU (also IEC ST, which has no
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
  then global. The function's own name is its return value (`Ret_Val`) in every spelling
  (`Fc`, `"Fc"`, `#Fc`; L-18) unless a local of that name exists.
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
- Type names that `lp_catalog::InstructionSemantics::system_type` matches (`TON`, `TON_TIME`,
  `R_TRIG`, `ESTOP1`, …; a version outside `versions.applies` still matches by name) →
  `SysInstance{catalogue id}` (`siemens.ton`, …) with `member_list_incomplete = true`; a
  `LibVersion` member attribute becomes its version, else `not-recorded`. Names the catalogue
  does not list (`CTUD`, `IEC_TIMER`, `TONR_TIME`) → `Opaque{"unresolved-type:<name>"}`. Since
  catalogue 2026.12.3 (holdout2 F-6), `TOF_TIME`, `TP_TIME` and the `*_LTIME` timer types are
  catalogue names (status `unverified`) in entries `siemens.{ton,tof,tp}.iec-instance` with
  the base instruction's pins; E-UNV, so widened (CR-6). `TON`
  and `TON_TIME` share one type id, so the declared spelling is no longer in the type hash.
  Since catalogue 2026.12.4 (ADR-0054) these names, `CTU_*`/`CTD_*`/`CTUD_*`, `TONR_TIME`/
  `TONR_LTIME`, `IEC_COUNTER`/`IEC_TIMER` and their typed variants are vendor-documented
  (`E-VEN`, status `documented`, a URL source per entry), so the instances are precise; names
  still not listed (e.g. `TONR_DINT`, `CTU_BOOL`) stay `Opaque{"unresolved-type:<name>"}`.
- A data block of an IEC instance type called as `"Db".CTU(...)` / `"Db".TON(...)` names the
  called instruction (`builtins::iec_instance_method`: `IEC_COUNTER` → `CTU`/`CTD`/`CTUD`,
  `IEC_TIMER` → `TON`/`TOF`/`TP`/`TONR`) and is lowered as that stateful instruction with the
  DB as its instance (so `.TON` → `.TOF` stays a change). Any other member name is an
  unresolved call (widened).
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
- Exception: a variable index with a **proven range** (L-19) is lowered as one guarded access
  per element instead.
- `p^` → `Pseudo(Top)` + `Widening::PointerTarget`; reads are `Opaque{"pointer-target",
  [Read(Top), pointer]}`, writes get the pointer as `target-address` guard.

## L-08 Slices — spec gap (IR-16)
`x.%X3` → `Sel::Bit(3)`. `x.%B0/%W0/%D0` have no selector in LPIR v1: the location is the whole
`x` with widening `partial-slice`; writes are may-definitions. IR-16 does not say whether
`AnyElem` overlaps `Bit`, nor how a byte slice relates to bits (spec gap; `lp-model` overlap
must treat `partial-slice` as overlapping every bit of the base).

## L-09 Calls (§6.7, IR-19, IR-20)
- Callee resolution: a variable of type `FbInstance` → `Call{Unit(fb), instance}`; of type
  `SysInstance` → by the catalogue entry's `lowers_to` (`builtins::sys_call`): `Stateful` →
  `Stateful{catalogue id, version, instance}` (EN becomes the guard); `Edge` (`R_TRIG`,
  `F_TRIG`) called with only its edge input/output pins → `Edge{rising|falling, input: CLK,
  mem: <instance>}` plus `Q => x` as `x := op.Q`, the same form as the graph path (memory is
  the instance as a whole; the member holding it is not modelled); an entry that is not
  precise, has status `S-UNV` or a name of status `unverified` adds `catalogue-default`; an
  entry whose `versions.applies` does not cover the version, or a known-name-unverified class
  (`SFDOOR`, `MUTING`) → `Stateful` + `unverified-semantics` + warning
  `lower.unverified-instruction`. An instance DB name → `Call{Unit(fb), instance: Db}`; a code
  block (FC/FUNCTION, or an FB called without instance + warning) → `Call{Unit}`; a function
  the catalogue resolves as a pure call (`InstructionSemantics::pure_function`, today the
  `siemens.convert` conversions) → pure `Expr::PureCall` with id `<catalogue id>:<NAME>`
  (`siemens.convert:INT_TO_REAL`, and since catalogue 2026.12.4 `ABS`, `SQRT`, `MIN`, `MAX`,
  `LIMIT`, `SEL`; since 2026.12.5, ADR-0058, `SQR` and `MUX`); anything else, including
  standard functions the catalogue does not list (`DEMUX`), → `Call{Callee::Unresolved(name as
  written)}`. Since catalogue 2026.12.5 `ENO => x` on a pure function whose catalogue entry has
  a documented `ENO` output pin (`builtins::pure_function_has_eno`) is lowered as the pure value
  plus one `Assign` of `x` placed before the value's use: value `Opaque{eno:<catalogue id>}`
  over every argument and `Read(x)` (dependence only, keeps the old value; the guard and
  widening of `x`'s place apply as for any assignment). Any other output argument, or `ENO` on a
  function without a documented `ENO` pin (the conversions), stays an unresolved call (Info
  `lower.pure-call-unresolved` states why). `MUX` (`builtins::negative_selector`): the vendor
  page says a negative `K` changes an input tag, so the call is pure only when `K` is a literal
  ≥ 0 or a plain resolved operand of an unsigned elementary type with no widening; otherwise it
  is an unresolved call, and for the L-19 range facts its arguments always count as written.
  A `MUX` without a named `INELSE` argument is also an unresolved call (lead decision 2 of
  ADR-0058): the SCL page says the function value is "invalid" when `K` is outside the inputs
  and `INELSE` is not used, without saying what the target holds; a pure value would kill the
  target's old value.
- Known divergence: a known-name-unverified system type is `Stateful` + `unverified-semantics`
  in SCL but `Opaque{UnknownInstruction}` as a graph `Part` (both widen; the op kinds differ).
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

## L-17 SCL `NAMESPACE` blocks (§9.1, IR-25, IR-27, D-05) — UNVERIFIED, conservative
SIMATIC SD / SCL sources for TIA Portal software units wrap declarations in
`NAMESPACE Unit.Part … END_NAMESPACE` (222 public sparkz/TIA_MCP `.s7dcl` files and 27 `.scl`
files, Apache-2.0, accessed 2026-12-15; not committed). No vendor specification was read; every
rule below is a conservative reading of those samples and of SimaticML exports of the same
blocks, which carry `<Namespace>Unit.Part</Namespace>` next to the plain `<Name>` and write
global instances as one component `Unit.Part.Instance`.
- **Keys.** A unit `X` in namespace `N` gets `Sik::siemens_unit(dev, N, X)` =
  `dev:<d>/unit:<N escaped>::X`, the same key the SimaticML reader gives a block with
  `Namespace = N` (the path is one segment, so `.` is escaped as `%2E`, IR-27/D-15). A type
  gets `Sik::namespaced_type` = `dev:<d>/type:<N>::<T>` (lp-ir D-20, spec gap in §9.1); root
  types and units keep their keys, so no existing hash changes. `Unit::namespace` = `N`.
- **Path.** The path after `NAMESPACE` is absolute and replaces `StOptions::namespace` for the
  items inside; `StOptions::namespace` applies to items outside namespace blocks. A malformed
  path → the whole block is an unparsed region (`namespace-parse-failure`); a nested
  `NAMESPACE` → parser `ST0202`, the inner block is an unparsed region. Never a guessed
  namespace.
- **`VAR_GLOBAL` inside a namespace** → unparsed region `namespace-globals` (blocking): tags
  have no namespace in LPIR (`Sik::tag`), so a key would merge equal names of two namespaces.
- **Registration.** `crate::namespace::register_unit` registers a namespaced unit under its
  qualified name `N.X` (root units under `X`); `LoweredFile::global_scope` uses it.
  `lp_model::scope::GlobalScope::add_unit` registers the plain name and must not be used for
  namespaced units (two units `X` of different namespaces would collide; open question Q-L5).
- **Resolution** (`crate::namespace::NamespacedScope`, used by every global lookup of
  `lp-lower` and by `lp-sd` operands): inside namespace `N`, a name `R` without `.` is looked up
  as `N.R` (blocks, types) and as the root `R` (tags, blocks, types). One candidate → that
  symbol; both → ambiguous: unresolved with `UnresolvedSymbol` widening and a warning
  `lower.ambiguous-namespace` (never a silent pick). Parent namespaces are not searched and a
  partly qualified name (`Part.R` inside `Unit`) is not completed: such references stay
  unresolved and widen. A name with `.` is looked up as written (fully qualified). If two
  different symbols are registered under the same dotted name (a root block literally named
  `"A.B"` and `B` in namespace `A`, possible only if the vendor allows `.` in names —
  UNVERIFIED), every lookup of that name is ambiguous. Tags are found from the root side only.
- What TIA does with an unqualified name that exists both in the own namespace and at the root
  or in a parent namespace is UNVERIFIED (Q-L5); the rules above only ever widen.

## Graph folding (M2 part A, spike S-01)

`graph::fold_graph` folds one LAD/FBD (`F_LAD`/`F_FBD`) network's `GraphL2` into L3 ops
(`IR_SPEC.md` §7). The SimaticML reader (`crates/lp-simaticml`) builds the graph; the fold
does not know about XML. Results and limits of the spike: `crates/lp-simaticml/SPIKE_S01.md`.

## G-01 Catalogue interface: `lp-catalog` through a small trait
The fold sees only `trait InstructionCatalog { version(); lookup(part_name, version) }`, which
returns a folding rule, pins (role + evidence) and a status, or `None` for an unknown name.
`LpCatalog` implements it over `lp_catalog::InstructionSemantics` (dialect `simaticml-part`);
the instruction data lives only in `crates/lp-catalog/data`. The rule is chosen by the entry's
`lowers_to`, its named semantics kind and, for expression/assign/box entries, its id
(`siemens.contact`, `siemens.coil.set`, `siemens.cmp.gt`, `siemens.move` ...). Anything the
mapping does not recognise, a `known-name-unverified` entry, or a version the catalogue does not
cover folds as `KnownNameUnverified` (G-11). Pin roles: `power-in` → power, `in`, `out` and
`power-out` → output, `inout` and `unknown` → read and written (`dest*` of a jump list →
label); aliases (`pt` for `PT`) are listed as pins. Evidence: catalogue pin status observed →
`Observed`, else `Unverified`. Status: S-UNV or a non-precise treatment → `Unverified`
(*coarse*, `CatalogueDefault` widening, CR-6). If the built-in catalogue fails to load,
`LpCatalog::builtin()` is empty and every instruction is unknown (conservative). Callers record
`version()` (catalogue version + content hash) next to the IR (FR-015).

## G-02 Wire indexing and blocking shapes (IR-12, IR-14, IR-40)
Every input pin has at most one source: the rail, an operand (`IdentCon`), another pin, or an
`OpenCon`. A second source is blocking `graph.multi-driver-pin`. Duplicate node keys are
blocking `graph.duplicate-uid`. A wire that ends at the rail, connects operand to operand,
or names a node that is not in the network is blocking (`graph.unsupported-wire`,
`graph.dangling-reference`). A blocking network becomes **one** `Opaque{ParseFailure}` op:
reads = writes = every resolvable operand and instance of the network, state
`<state:network:DIGEST16>` where `DIGEST16` is `graph_digest` (UId- and wire-order
independent), so a change inside a broken network still changes `unit.sem`. The graph content
is kept (L2), plus a blocking diagnostic.

## G-03 Evaluation order and op order (IR-23)
Nodes are evaluated in a topological order of pin-to-pin wires (Kahn's algorithm; ties by
`Parts` position, which is not semantic because only wire-induced pairs are recorded). A cycle,
including a self-loop, is blocking `graph.cycle` (§7.1 step 7: undeclared feedback). Each value
carries the set of ops whose results flow into it; when an op consumes a value, every such
producer gets a `(producer, consumer)` pair in `OpOrder::Partial`. The op list order is
evaluation order and is not semantic; `doc_order` is the node's `Parts` position. Iterative,
no recursion over nodes.

## G-04 Pin directions (CR-2) — partly UNVERIFIED
Order: catalogue pin → `CallInfo Parameter Section` (calls) → topology → unknown. Topology:
a pin that drives a wire is an output. A pin fed by an operand is **not** trusted to be an
input: the local sample census showed that an operand bound to a pin is listed first in its
wire (`IdentCon` then `NameCon`) whatever the direction, e.g. for the operand of a `Coil`,
which is written. So: for an unknown instruction, and for a catalogued entry whose pin list
was observed but that meets an unlisted pin, an operand-fed pin is read **and** written
(`DirectionUnknownPin`). For a known name whose pin list was never observed
(`pin_list_observed = false`, e.g. F-system instructions), CR-2's "sink = input" applies.
Pin names compare case-sensitively except where the entry says otherwise (timer pins `IN`,
`PT`, `Q`, `ET` are matched case-insensitively; UNVERIFIED which casing exports use).

## G-05 Unwired power and enable pins — UNVERIFIED
An unwired or `OpenCon` power input (`in` of contacts/coils, `pre` of compare/edge contacts,
`en` of boxes) is `TRUE`, following IR-20 for `en`. For `in`/`pre` this is UNVERIFIED (an
unwired contact input could also mean "no power"). An unwired required data input becomes
`Opaque("not-supplied:<pin>", [])` — never a default value.

## G-06 Contacts, coils, `A`/`O`, compare, move, arithmetic (§7.1 steps 3–4)
Contact: `out = in ∧ operand` (`¬operand` when the `operand` pin is negated). Coil:
`Assign{operand := in}` with guard `TRUE` (a negated coil writes `¬in`). `SCoil`/`RCoil`:
`Assign{operand := TRUE/FALSE}` guarded by `in`. `A`/`O`: n-ary `and`/`or` over `in1..inN`, with
N from `Card` or the highest wired index. Boolean builders drop `TRUE` from `and`, flatten nested
`and`/`or` and remove double negation (all exact for Booleans). Compare:
`out = pre ∧ cmp(in1, in2)`. Move: `Assign{outK := in}` guarded by `en`. Add/Mul: a
left-folded `Binary` chain (operand order kept; IR-18 says arithmetic is not reassociated).
`Sin`: `PureCall("SIN")`. Template values other than `Card` (`SrcType`, `time_type` …) are
kept in the semantic form: compare/move/arith values are wrapped in
`PureCall("lp.tpl:K=V,…", [value])`, stateful ops get `$tpl:K` input bindings, so a type change
is a change. When a box has a non-TRUE `en`, the value it puts on a wire to another pin is
`ite(en, v, opaque:output-when-disabled)`; `eno` is `en ∧ opaque:eno-ok(inputs)`, or `en` when
`DisabledENO` is set (UNVERIFIED reading of `DisabledENO`).

## G-07 Edges (§7.2) — edge contacts UNVERIFIED
`PBox`/`NBox` (P_TRIG/N_TRIG boxes): `Edge{rising|falling, input: in, mem: bit}`, `out` is
`OpResult(op, "out")`. Edge contacts `PContact`/`NContact` (`-|P|-`): which signal is
edge-tested (the operand or the power flow) and whether the memory updates when the rung is
unpowered are UNVERIFIED (VB-3). The fold uses `input = opaque:edge-contact-signal(pre,
operand)` and guard `opaque:edge-memory-update(pre)` (unless `pre` is `TRUE`), with
`CatalogueDefault` widening: both dependences are kept, nothing is claimed about which.

## G-08 Set/reset (§6.4)
`Sr`/`Rs` boxes: `SetReset{target: operand, set, reset, dominance: Unknown}` (the box name
suggests dominance but the spec keeps `Unknown` until verified); `q = OpResult(op, "q")`.

## G-09 Stateful instructions (CR-1, IR-17)
`R_TRIG`/`F_TRIG` placed as a `Part` become `Edge{input: CLK, mem: <instance>}` guarded by `en`
(IR_SPEC §6.5; the memory is the whole instance, the member name of the stored bit is not
assumed); `Q` is `OpResult(op, "Q")`. Timers, counters and the F-system instructions become one
`Stateful{catalogue_id, version (Exported or Unknown "not-in-export"), instance, in_bind,
out_bind}` guarded by `en`. The instance is the `Part`'s `Instance` access; when it is missing
the instance is `<state:instance:ID>` with `Other("missing-instance")`. Output pins wired to
other pins carry `OpResult(op, pin)`; extra operands on the same output wire get an extra
`Assign := OpResult`. `S_Move` (and any `GenericBox` entry) is not stateful: each output :=
`opaque:<id>(all inputs)` guarded by `en`, with `CatalogueDefault`.

## G-10 Calls (§6.7, IR-19, IR-20)
`Call` nodes become `Call{callee, instance, in_bind, inout_bind, out_bind, en}` with guard
`TRUE` (EN is a field). The callee resolves through `GlobalScope::blocks`; otherwise it stays
`Callee::Unresolved(name)` with `UnresolvedSymbol` (lead decision Q-L2). Parameter direction
comes from `Parameter Section` (Input/Output/InOut/Return); a pin with no `Parameter` uses
G-04. An in/out pin fed by an operand binds the location; an in/out pin fed by a computed value
(no location) is recorded as an input with `Other("inout-without-location")`.

## G-11 Unknown instructions and `known-name-unverified` (IR-36, CR-3, b.10)
An instruction that is not in the catalogue (or is `KnownNameUnverified`, e.g. SFDOOR,
MUTING) becomes one `Opaque{UnknownInstruction}` op: reads = operands on input-or-unknown
pins and the instance, writes = operands on output-or-unknown pins and the instance, state
`<state:instr:NAME:H16>` where `H16` hashes name, version, templates, negations and pin set
(so any change of these changes the op hash), guard `opaque:instruction-inputs(inputs)`,
widening `Other("unknown-instruction"|"unverified-semantics")`. Every output pin carries
`OpResult(op, pin)`: downstream logic depends on the opaque op, never on its inputs directly
(no identity, no no-op). A `graph.unknown-instruction` warning is emitted (coverage gap).
`Top` is **not** added to reads/writes: CR-3 and ANALYSIS_SPEC b.10 specify "outputs depend on
all inputs + fresh state", which is what the op carries. Whether the lead's "Top-conservative"
wording means more is open question Q-G1.

## G-12 Provenance (IR-24)
Every op's provenance is the op's own node first, then every node folded into its inputs (the
contacts, boxes and operands of the logic cone), in canonical order. The cone is capped at 256
nodes per value (presentation only; bounds memory on long chains). Network-level fallback ops
carry the network reference.

## G-13 Access resolution (§7.1 step 1, §5)
`LocalVariable` → the unit interface (`Root::Local`), `GlobalVariable` → global tags
(`Root::Decl`) then data blocks (`Root::Db`); otherwise the root name is a pseudo
`<unresolved:#a>` / `<unresolved:a>` with `UnresolvedSymbol` (D-05) and the remaining fields
and indices follow as selectors, so `<unresolved:Err>.Bit[700]` and `.Bit[701]` stay distinct
(found on a public sample during S-01). Literal and typed constants
are `Const`; local/global constants fold to their integer start value when known. Constant
array indices become `Sel::Elem`, variable ones `Sel::AnyElem` + `VariableIndex`, read as
`PureCall("lp.index", [base, indices…])`, written with guard `opaque:target-address(indices)`
(L-07). Index nesting is bounded (depth 32, then `VariableIndex`).

## G-14 Limits
`FoldLimits`: 20 000 nodes, expression depth 200, expanded expression size 200 000 per
network. Beyond them the network is blocking `graph.too-large` / `graph.expression-limit`
(G-02 fallback). Numbered-pin families are capped at 1 024 pins whatever `Card` says.

## L-18 M5 part B changes (2026-12-16)
- **Function return value, `#Fc` spelling.** `#Fc := e` inside function `Fc` was an unresolved
  symbol (`Top` write, `W(unresolved-symbol)`), so every slice through a call of `Fc` was
  flooded (lp-graph open question 4). It now names the `Return` declaration `Ret_Val`, like the
  unquoted and quoted spellings already did. That `#Fc` means the return value in TIA Portal
  SCL is UNVERIFIED (general knowledge, not checked against the SCL reference); the rule is
  safe either way: `#` names a local, the lookup runs only when no local `Fc` exists, and a
  function without return value (`VOID`) keeps `#Fc` unresolved (widened). The call side was
  already precise (`Expr::OpResult{op, "Ret_Val"}` → `Ao`/`Fo` parameter nodes in lp-graph).
  Hash effect: `unit.sem` changes only for functions that assign `#Fc` (golden files
  `lp-st.scl_fc_labels.scl.lower` and `lp-st.err_mismatched_end.scl.lower`); every other unit
  hashes as before. This is a lowering change, not a change of canonical form or hashing, so
  `canon` is not bumped and `just determinism` is unchanged (lead decision of 2026-12-15: no
  schema/`canon` bumps before the first pilot release). Tests: the golden files above and
  `crates/lp-slice/tests/fc_return.rs` (all spellings slice precisely and identically; `VOID`
  stays widened).
- **Performance (ADR-0024 condition 4).** `GlobalScope` lookups by SIK use an index
  (`NameTable::by_sik`, first entry per SIK, as the linear scan returned) instead of scanning
  every global; interface members are borrowed instead of cloned. A plain global DB (no
  `based_on`) is typed `Type::UserType{sik}` and its members are looked up through the scope,
  instead of copying its member list into a `Type::Struct` at each access. Neither changes
  any lowered output or hash (checked: project, unit and graph digests of the 2,000-POU
  synthetic project identical before/after, `SPIKE_S03.md` §7).

## L-19 Range facts for variable array indices (ADR-0054, `lp-analysis/5`)
Code: `src/st/range.rs`, hooks in `src/st/body.rs` (statement flow) and `src/st/expr.rs`
(`place`, `read_place`), `assign`. Tests: `tests/index_range.rs` (positive, negative, two
property tests against concrete execution), unit tests incl. a property test of the interval
arithmetic.

- **What is narrowed.** `a[e1, …, en]` where every index is a constant or an expression whose
  interval is provable, the product of the interval sizes is at most 16 (`MAX_ELEMENTS`), the
  array type has fixed declared bounds that contain every interval, and the place is otherwise
  exact (resolved root, no other widening, no pointer, no earlier variable index). Then a read
  is `Ite(i = k1, a[k1], Ite(i = k2, a[k2], … a[kn]))` and a write `a[e] := v` is one
  `Assign{a[k], v}` per element with guard `i = k` (AND over the variable dimensions). Both keep
  the index as a dependence (data for reads, guard for writes); the writes are may-definitions
  (guard not `TRUE`), so the old value of every element still flows. Call output bindings,
  `FOR` variables and other uses of a place keep widening.
- **Facts.** An interval per tracked variable, with the reasons. Tracked: `VAR_TEMP` (and a
  `FUNCTION`'s `VAR`, which is temporary) of type `SINT`…`ULINT` (`ULINT` capped at `i64::MAX`),
  not a constant, without an absolute address; nothing in a unit that has any overlay (`AT`
  alias) declaration; two declarations equal up to case → neither. Sources: constants
  (literals, declared integer constants as `const_index` resolves them), `v := e` with `e`
  built from `+ - *`, unary minus, parentheses, constants and tracked variables with facts
  (checked `i64` arithmetic; every intermediate must lie in the value range of every
  variable it is computed from, so no wrap-around; the result must lie in `v`'s range), `FOR`
  bounds, conditions of `IF`/`ELSIF`/`WHILE` (conjunctions `AND` of `v op c` or `c op v`,
  `op ∈ {=, <, <=, >, >=}`; `OR`, `NOT`, `<>` give nothing) and `CASE` labels (the hull of the
  arm's constant labels when the selector is a tracked variable).
- **Flow.** Facts flow through a statement list in order. A simple statement removes the facts
  of every variable it may write (`written`: assignment roots, `FOR` variables, every name in a
  call argument except arguments of a catalogue pure function without output arguments; a
  `DEREF`, address reference or unparsed text removes all facts). Expressions of a statement
  are evaluated with the facts before it minus what the statement writes. `IF`: each branch
  starts from the facts before the `IF` minus what the conditions up to it write, refined by
  its condition when the condition writes nothing; after the `IF`, the facts before it minus
  everything the whole `IF` writes. `CASE` the same with the selector. Loops: the body and the
  loop condition use only facts of variables the loop does not write (they hold at every
  iteration; `CONTINUE` and `EXIT` cannot invalidate them); `WHILE` refines the body by its
  condition; `REPEAT`'s condition uses only those invariant facts (a `CONTINUE` reaches it
  from the middle of the body); after a loop, the facts before it minus what it writes.
- **`FOR` bounds.** `FOR v := s TO e BY k`: `v` tracked, `k` a nonzero constant (absent = 1),
  `v` not written by the body, `e` or `k`; `s` evaluated with the facts before the loop, `e`
  with the loop-invariant facts (it is re-evaluated every iteration, L-05); both inside `v`'s
  range; then `v ∈ [s.lo, e.hi]` (`k > 0`) or `[e.lo, s.hi]` (`k < 0`) in the body, provided
  `e.hi + k` (`e.lo + k`) does not leave `v`'s range (else the increment may wrap around and
  `v` could take any value). An empty interval (the body never runs) gives no fact.
- **Disabled.** A body (text network) with any `GOTO` or label: control can enter the middle of
  a statement list, so no fact is derived at all. Data block start values never use it.
- **Explanation.** Every narrowed access emits one `Info` diagnostic `lower.index-range` per
  index expression, e.g. ``variable index narrowed to 4 element accesses: `#i` in 0..3 (FOR loop
  bounds of i, line 18)`` — the facts used, with lines. Unit diagnostics are not part of
  `unit.sem` (L-16); the ops are.
- **Assumptions (stated, not verified against Siemens documentation).** A temporary is
  visible only to its own block, so a called block can change it only through an argument
  (IEC 61131-3 scoping as commonly described; not quoted); arithmetic on an integer type wraps
  or faults outside its range (either way the "no wrap-around" check keeps facts sound);
  `ULINT`/`UDINT` values fit the intervals. If any assumption is wrong for a customer's
  platform, the result could be narrower than the truth; the checks above are written so that
  any doubt widens.
- **Not done.** Facts across networks (each text network starts with no facts), `MOD`/`/`
  and bit operations, facts from `ELSE` branches (negated conditions), index ranges in LAD/FBD
  graph networks and in L5X. **Declared subranges** (`INT(0..7)`) are deliberately not facts:
  LPIR v1 keeps them as `Opaque{"subrange:…"}` (L-04), and whether a runtime keeps a variable
  inside its declared subrange (or what it does on violation) is UNVERIFIED for every
  supported vendor, so a subrange would be an assumption, not a proof. Such variables are
  not tracked (their type is not an integer type), so indices through them widen.

- **Precision limits found by holdout3 (ADR-0057, documented, not changed).** (F-2) A fact is
  an interval (a hull): `FOR i := 0 TO 5 BY 2` and `j := i * 2` give every element between the
  smallest and the largest value, also those the index never takes; those guarded writes are
  may-definitions, so the safe direction holds (*affected*, never a missed effect), but the
  explanation path can name an element the code never writes. A stride (congruence) domain
  would remove this; not added because every interval operation (`add`, `sub`, `mul`, `meet`,
  refinement by conditions) would need a sound stride rule and its own property tests. (O-2)
  An `ELSIF` uses only its own condition, not the negation of the earlier ones (the same rule
  as `ELSE`, above); the user guide now says so.

## L-20 Declared names of system instance types (holdout3 C-1, ADR-0057, `lp-analysis/6`)
One catalogue entry covers a family of sized instance types (`siemens.ctu`: `CTU_SINT` ..
`CTU_ULINT`; `siemens.tof.iec-instance`: `TOF_TIME`/`TOF_LTIME`; `siemens.iec-counter`:
`IEC_SCOUNTER` .. `IEC_ULCOUNTER`; …). The declaration's type was `SysInstance { catalogue_id:
"siemens.ctu" }` for each of them, so `CTU_INT` -> `CTU_SINT` gave equal `unit.sem` and no
change, although the count range differs (a reader of `CV > 150` can never be true with a
`SINT` counter; vendor help for CTU names the type table but does not tie the `CV` data type to
the instance name in words: the width per name is UNVERIFIED, the name difference itself is
what the diff needs). `builtins::system_type_key` now gives `<entry id>:<NAME>` (name upper
case, so the spelling `ctu_int` equals `CTU_INT`), used for every declared system type in SCL,
ST, SD and SimaticML interfaces and for the type of `"Db".CTU(…)` instances. Every consumer
that needs the catalogue entry calls `lp_ir::sys_entry_id` (instance tree, call targets,
`"Db".CTU` methods, safety cone, SD resolution); graph ops keep the bare entry id, so op hashes
are unchanged. The canonical form of a type is unchanged (the same keys; only the value of
`id`), so this is a lowering change (`ANALYSIS_VERSION`), not a `canon` change; the same
pattern as pure functions (`siemens.convert:INT_TO_REAL`). The diff reports a changed
declaration type as an `interface` edit and seeds every op that reads or writes the instance
(lp-diff `member_seeds`).

## L-21 Namespace clash test per name (2026-12-18; performance, no output change)
`NamespacedScope` (L-17) treats a dotted name as ambiguous if its folded spelling is registered
for two different SIKs in any table of any scope (a root `"A.B"` and `B` in namespace `A`).
That test built, once per `NamespacedScope`, the set of all clashing folded names by reading
every entry of every table. Each SD file and each namespaced unit gets its own
`NamespacedScope` over the project scope, so on a project where every block is in a namespace
the cost was O(units x project). SYNTHETIC measurement (`bench/ingest/gen_sd.py <dir> <N> 1`,
`logicproof ir --hashes`, release build, before L-21 but after SD-20): 1,500 blocks
1.3 s, 3,000 blocks 4.7 s; after L-21: 0.4 s and 0.9 s (the same as with the clash test
switched off, which was measured as a timing probe only).

The test now answers per name: `clashes(name)` reads only the entries whose spelling folds to
the same key, from the per-layer index of lp-model LM-26, and stops at the second distinct
SIK. The answer is the same as membership in the old set, for every name. Tests: proptest
`clash_test_equals_the_old_clash_set` (512 cases: random dotted and plain symbols in the
block, type and tag tables, as a per-file scope over a shared project scope, flat or with a
LM-25 front layer, and as lists of several scopes; every dotted name in two spellings is
compared with a verbatim copy of the old set computation); forcing `clashes` to `false` was
caught by it. The shrunk case it found during development is kept in
`proptest-regressions/namespace.txt`.

## Open questions
- Q-L1: confirm the CFG polarity convention (L-05) or add an explicit "taken" successor to
  `CfgBlock` in a future LPIR version.
- Q-L2: should unresolved callees be `OpKind::Opaque` (lead wording) or `Call{Unresolved}`
  (implemented, L-09)? Analysis must treat both as Top.
- Q-L3: LPIR types for enums/subranges and pointer targets (L-04, L-11); a selector for
  byte/word slices (L-08); a field for DB `BEGIN` start values (L-14).
- Q-G1: "Top-conservative" for unknown instructions — G-11 follows CR-3/b.10 (all inputs →
  all outputs + fresh state, no `Top`). Should an unknown instruction also read/write `Top`?
- Q-G2: verify against TIA documentation/exports: edge-contact signal and memory update (G-07),
  unwired `in`/`pre` (G-05), `DisabledENO` (G-06), compare `pre`/`in1`/`in2` and `Move` `in`
  pin names, `Sr`/`Rs` pin names and dominance, F-system pin lists.
- Q-L5: namespaces (L-17): vendor name lookup rules for unqualified names (own namespace,
  parent, root, software-unit relations), whether tags can be namespaced, whether `.` may occur
  in block names, nested `NAMESPACE`. For project linking: `GlobalScope::add_unit` (lp-model)
  and the SimaticML reader still register the plain name; they should use
  `lp_lower::namespace::register_unit` so SimaticML and SD units of one namespace resolve alike.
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

## Lead decision on Q-G1 (2026-12-15)
Unknown instructions follow INSTRUCTION_SEMANTICS CR-3 exactly: all outputs depend on all inputs plus
fresh opaque state, widening `W(unknown-instruction)` and a coverage gap. No extra `Top` read/write:
the widening flag already makes every safety function whose slice reaches the op `unknown` rather than
`not affected` (ANALYSIS_SPEC). Revisit only if a verified vendor instruction is found to have hidden
global side effects (as `ACK_GL` has; that one is modelled explicitly).
