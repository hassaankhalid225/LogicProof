# lp-sd design notes (SIMATIC SD frontend, M2 part B)

Decisions taken while implementing the SIMATIC SD reader (`.s7dcl`, `.s7res`, TIA Portal
V20/V21) against `docs/architecture/IR_SPEC.md` (LPIR v1, §13.7, IR-08, IR-31, IR-32, IR-36,
IR-38, IR-39), `crates/lp-lower/DESIGN_NOTES.md` (L-xx) and research/08 §2. **No SD
specification was available.** Every statement about the SD format below comes from public
sample files and secondary sources and is **UNVERIFIED** unless it says otherwise. The reader is
decision support input: where the format or its meaning is not known it keeps content opaque
and widens, never narrows.

Entry points: `read_s7dcl[_with]`, `read_s7res`, `apply_texts`, `dump::file`. CLI:
`logicproof ir <file.s7dcl> [--res <file.s7res>]`, `logicproof ir <file.s7res>`.

## SD-01 What is read, and by whom
| Part of an `.s7dcl` | Reader | LPIR |
|---|---|---|
| Header pragma `{ S7_… := "…" }` before a block keyword | `lp-sd` (`structure`, `pragma`) | unit attributes, `number`, `language`, `safety`, `protection`, title/comment ids (SD-08, SD-09, SD-11) |
| Block keyword, name, return type, `VAR*` sections, member pragmas, `DATA_BLOCK`, `TYPE` | `lp-lower` on the skeleton (SD-02) | units, interface, UDT/DB members (L-02, L-04) |
| `{ S7_Language := "SCL" } NETWORK … END_NETWORK` | `lp_lower::lower_st_body` in the unit's scope | text network (CFG ops) |
| `{ S7_Language := "LAD"/"FBD" } NETWORK RUNG … END_RUNG … END_NETWORK` | `lp-sd` (`rung`, `graph`) | `GraphL2` + one provisional opaque op (SD-04, SD-05) |
| Network in any other language (`STL`, `GRAPH`, unknown) | — | opaque network, warning `sd.language-unsupported` |
| Anything between networks | — | opaque network, blocking `sd.stray-content` |

Units, SIKs, kinds and name rules are exactly those of `lp-lower` (L-02, L-03); a file may hold
several blocks (all samples hold one). Unit kinds: `FUNCTION_BLOCK` → FB, `FUNCTION` → FC,
`ORGANIZATION_BLOCK` → OB, `DATA_BLOCK` → GlobalDb/InstanceDb, `TYPE` → UDT.

## SD-02 Skeleton text for lp-lower
`lp-lower` reads the original text with header pragmas, network regions and `_.` type prefixes
(SD-12) replaced by spaces; line breaks stay, so byte offsets and line numbers of everything
else are exact and provenance points into the original artefact (artefact hash = hash of the
original bytes). Known inexactness: a multi-byte character inside a blanked range becomes
several spaces, so *columns* of text after it on the same line shift (only header pragmas and
networks are blanked, so this needs non-ASCII pragma text followed by code on the same line).
The header pragma is blanked because `lp-lower` would report a pragma before a unit as
`lower.file-pragma`. Statements written before the first network (not seen in any sample) are
lowered by `lp-lower` as network 1 with warning `sd.text-before-networks`.

## SD-03 Graphical grammar (UNVERIFIED, observed)
`rung.rs` documents the grammar. It is the grammar seen in public samples (research/08 §2,
Excerpts B/C), not taken from a specification:
- `RUNG [start] { wire#name | pragma | element } END_RUNG [wire#name]`; start is
  `wire#powerrail`, `wire#name` or an operand (FBD `RUNG #var`), or absent.
- element `[NOT] Head( args ) [NOT]`; the trailing `NOT` (negated output) must be on the same
  line as `)` and not followed by `(`; a `NOT` on its own line before an element negates that
  element's input.
- head: instruction name (`Contact`, `Coil`, `Move`, …), instance instruction (`#tmr.TON`,
  `#es.ESTOP1`), block call (`"Fc"`, `#inst`, `#arr[1]`, `"Db"`).
- args: `pin := value`, `pin => target`, empty actuals (`ET =>`), positional values; values are
  `NOT value`, `wire#name`, accesses (`#a.b[1]."c".%X3`, `"Db".x`, `%I0.0`) and literals.
- instruction pragmas `{ S7_Templates := "a := X, b := Y" }`, `{ CASE0 := "==" }`, … apply to
  the next element.
- network-level elements without a rung (`Label( L1 )`) are kept as rung-0 elements.
Anything else is a blocking `sd.rung-syntax` / `sd.rung-unterminated` / `sd.duplicate-pin` and
the network becomes opaque (reason `parse-failure`) with the operand set of its tokens.

## SD-04 Graph conventions (`IR_SPEC.md` §4.11) — spec gap
`Node`/`Endpoint` were designed for SimaticML; SD has no UIds and no pin tables. Conventions:
- `NodeKey::Element{rung, index}`: rungs are numbered 1.. in text order; rung 0 holds junctions
  and network-level elements. Keys are presentation-level only (SD-06).
- every element has power-flow pins `$in` and `$out`; positional arguments bind `$arg1`, `$arg2`,
  …; named arguments keep their pin name and direction (`:=`/`=>` in `CallParam.section`).
  Vendor pin names behind `$in`/`$out`/`$argN` (e.g. `in`, `IN`, `operand`) are UNVERIFIED per
  instruction.
- `wire#name` is an `Instr` node `sd:wire` with template value `name=<name>`, inputs `$in1..$inN`
  (one per driver) and output `$out`. Several drivers into one junction are read as OR
  (parallel branches joined by `END_RUNG wire#x`; UNVERIFIED, research/08 Confidence
  low-medium). `wire#powerrail` is `Endpoint::Powerrail`.
- `pin := NOT x` and leading/trailing `NOT` are `negated_pins` of `Instr` nodes. `Node::Call`
  has no negated-pin or template field: for calls they are kept in the digest only (spec gap).
- an empty actual is an `OpenCon`.
A folder (S-01) must map these conventions through an SD pin table before it may fold SD graphs;
until then IR-39 keeps them provisional.

## SD-05 L3 of a graphical network (IR-39, IR-21)
One op `Opaque{reason: sd-graphical-provisional, reads = writes = operand set,
state = Pseudo(State, "sd-graphical:<16 hex of content digest>"), content: visible}` with
widening `sd-graphical-provisional`, order `Partial{}`. The operand set is the variable of
every access, member-granular where the type is known (SD-05a; index operands included),
resolved by L-03 rules; labels are not operands. Conservative additions: `Top` with widening `sd-call-effects` when the network
calls a block or FB instance (its effects are not visible), `Top` with `pointer-target` for
`PEEK*`/`POKE*`. Empty networks (`RUNG wire#powerrail END_RUNG`, `RUNG END_RUNG`, nothing)
have `NetworkContent::Empty` and no ops. One info diagnostic `sd.graphical-provisional` per unit
says how many networks are provisional. Op provenance: the network span plus one `SourceRef`
(line:col span, `VendorKey::Line`) per graph node.

## SD-05a Member-granular operands (ADR-0025 F-3)
The operand set keeps the member path of an access whose root resolves to a typed local, a
global tag or a DB (`Resolver::root_type`: a DB without `based_on` has its own members, an
instance DB has its FB's interface, a UDT-typed DB the UDT's fields). Fields match exactly,
then by unique case fold (`fold_key`), and are emitted in the declared spelling; a constant
integer index on an array type becomes an element (`Sel::Elem`). The path stops (prefix only,
covering every member below) at a variable index (whose own operands are added separately), a
slice, an unknown member or an untyped root. So a write of `"D".b` in a provisional network is
no longer a write of all of `"D"`, and a change elsewhere in `"D"` does not reach it. Sound:
every prefix still overlaps every access below it (lp-graph overlap rules). Changes `unit.sem`
of units with such graphical networks (golden files blessed).

## SD-06 Content digest (what changes `unit.sem`)
`network.sem` contains op hashes, not the `GraphL2`, so the graph's content enters `unit.sem`
through the state location's digest: SHA-256 over the canonical JSON (`lp-canon`) of
`{v: "lp-sd/graphical/1", lang, pragma (network pragma entries except title/comment), rungs,
items}`. Not in the digest (do not change `unit.sem`): whitespace, line breaks, comments, the
textual order of rungs (a multiset, IR-23: only wire-induced order is semantic), the order of
named pins, literal spelling (`T#2s` = `T#2000ms`), node keys. In the digest: everything else,
including wire names (as written), operands, negations, instruction pragmas and the language.
Property tests (`tests/properties.rs`) check both directions. Rung order being non-semantic
inside one LAD network is IR-23 applied to SD; whether TIA executes independent rungs of one
network in text order is an open question (Q-3).

## SD-07 Junction checks (IR-38)
The junction graph is built over the whole network first, so a `wire#` may be used before the
rung that defines it. Blocking, network opaque: `sd.wire-undefined` (used, never driven),
`sd.wire-powerrail` (`powerrail` driven), `sd.wire-cycle` (iterative DFS; no recursion).
Warnings: `sd.negated-junction` (a negated operand flows straight into a junction; kept in the
digest), `sd.dangling-pragma` (pragma not followed by an element).

## SD-08 Pragmas and attribute classes (IR-08)
Header pragma entries become unit attributes named as written. Classes (versioned table to come;
`lp-ir` Q-5): `S7_Optimized`, `S7_Safety`, `S7_IECCheck`, `S7_StandardRetain` semantic;
`S7_Version`, `S7_Author`, `S7_Family`, `S7_EditorMode`, `S7_BlockNumber`, `S7_BlockTitle`,
`S7_BlockComment`, `S7_PreferredLanguage`, `S7_Language` presentation (their meaning is carried
by `number`, `title`, `comment`, `language`); everything else unknown (hashed). Unit language:
`S7_PreferredLanguage`, else header `S7_Language` (exported); else the network languages
(inferred; several → `MIXED`); else unknown — never the `lp-lower` default `SCL`. Network
pragma: `S7_Language` → network language (exported; from the header → inferred);
`S7_NetworkTitle`/`S7_NetworkComment` → texts (SD-15); other entries → unit attribute
`lp.sd.network.<ordinal>.<name>` (unknown) and the digest. Member pragmas (`S7_MLC`,
`S7_Access`, `S7_Visibility`, `S7_Setpoint`, written on the line *above* a declaration) are
lowered by `lp-lower` as declaration attributes (class unknown); this needed the `lp-lower`
fix in SD-16.

## SD-09 Safety class (§13.1; research/02: SD may carry F code — UNVERIFIED)
- `S7_Safety := "TRUE"` (2 samples) → `safety` with reason `sd-pragma:S7_Safety=TRUE`.
- else F-system evidence → `safety`, reason `sd-inferred:<evidence>`, warning
  `sd.safety-inferred`: instructions `ESTOP1`, `FDBACK`, `ACK_GL`, `ACK_OP`, `TWO_H_EN`
  (names from SimaticML F-blocks, research/08 §1.4), instruction pragmas `f_user_card`,
  `f_image_card`, network languages `F_LAD`/`F_FBD` (no SD sample uses these; UNVERIFIED).
- `S7_Safety` with any other value → `unknown` (meaning UNVERIFIED).
- no pragma, no evidence → `unknown` ("absence does not prove standard code"). A unit is never
  classified `standard` from SD text.

## SD-10 `.s7res` and the YAML decision
Evaluated (2026-12-15, temporarily added, then removed): `yaml-rust2` 0.13.2 and
`saphyr-parser` 0.4.1 both pass `cargo deny check` (licences MIT/Apache-2.0, no advisories).
**Not adopted:** (1) the parser paths contain `unreachable!`/`unwrap`/`expect`
(SECURE_DEVELOPMENT §6.1 panic-freedom for untrusted input); (2) full YAML (anchors, aliases,
tags, flow, multi-documents) is far beyond what `.s7res` uses and adds alias-expansion attack
surface; (3) CR-2 requires two reviewers for a parser dependency. Instead `res.rs` reads only the
observed subset (grammar in the module docs): optional BOM, `MultiLingualTexts:` (or `[]`),
list entries with `id` and culture keys (`en-US`, `de-DE`, …), plain / single-quoted /
double-quoted (small escape set) single-line scalars, literal block scalars `|`, `|-`, `|+`,
full-line `#` comments. Everything else (tabs, flow, anchors, aliases, tags, directives,
`---`, folded or multi-line scalars, nulls, nested maps, other top-level keys, `//` comments)
rejects the **whole file** with blocking `sdres.unsupported` at line:column and yields no texts
— never a partial guess. Duplicate id → warning, first kept; non-culture key → warning; entry
without id → warning. The XML variant (`<root />`, seen in TIA readback samples) is read with
`lp-xml`: an empty root element → info `sdres.xml-variant`; anything else → blocking
`sdres.xml-unsupported`; XML errors (DTDs, entities …) → `sdres.xml-error`.

## SD-11 Know-how protection — hypothetical
No sample shows how SD represents a protected block. Conservative rule: a header pragma whose
name contains `KnowHow`, `Know_How` or `Protect` (value not `FALSE`), or `lp-lower`'s
`KNOW_HOW_PROTECT` flag → `protection = know-how-protected` (inferred), body
`Opaque{know-how-protected, operand set unknown, invisible, no digest}`, networks **not read**,
warning `sd.know-how-protected`. The fixture `khp.s7dcl` uses an invented pragma name.

## SD-12 `_.Name` type references (UNVERIFIED)
Samples write UDT and FB types as `_.UDT_X` (`Settings : _.UDT_X;`, `Array[1..2] of _.UDT_X`).
`_` is read as the root namespace and removed (only directly after `:` or `OF`), so the name
resolves like a plain SCL type; info `sd.root-namespace` counts them. Other namespace prefixes
are left as written (they stay unresolved types). Inside a `NAMESPACE` block `_.` is not
removed (SD-18).

## SD-18 `NAMESPACE` blocks (UNVERIFIED, conservative)
Public SD sources for TIA Portal software units (222 sparkz/TIA_MCP `.s7dcl` files, Apache-2.0,
accessed 2026-12-15; not committed) write `NAMESPACE Unit.Part` before the header pragma and
`END_NAMESPACE` after the block. Before this change they were blocked by `ST0202`.
- `lp-st` parses the block (SCL dialect only) and `lp-lower` lowers its items with namespace
  `Unit.Part` (`crates/lp-lower/DESIGN_NOTES.md` L-17): unit SIK
  `dev:<d>/unit:Unit%2EPart::<name>`, the key the SimaticML reader gives a block whose export
  has `<Namespace>Unit.Part</Namespace>` (observed in SimaticML files of the same repository),
  and `Unit::namespace = "Unit.Part"`.
- The structure scan records the namespace of every block (`structure::BlockNs`) and matches a
  block only with the unit of that namespace, so two blocks of one name in different namespaces
  of one file keep their own networks. Blocks in a nested or malformed namespace are not
  matched (`sd.block-not-lowered` or the namespace's unparsed region): no guessed namespace.
- Graphical operands and SCL networks resolve names from the block's namespace
  (`lp_lower::namespace::NamespacedScope`): `"Db".x` inside `Unit.Part` is `Unit.Part.Db` or the
  root `Db` if exactly one exists, ambiguous (unresolved) if both exist; qualified
  `"Unit.Part.Db".x` resolves as written. Parent namespaces are not searched.
- The file's global scope registers namespaced units under qualified names
  (`LoweredFile::global_scope`), so the operands of two namespaces never resolve to one
  symbol.
- `_.Name` (SD-12, "root namespace") inside a `NAMESPACE` block is **not** stripped: an explicit
  root reference must not resolve in the own namespace, and the combination is unobserved.
  Blocking `sd.root-namespace-in-namespace`; the type stays unresolved.
- Local measurement (2026-12-16, `logicproof ir`, samples fetched with
  `crates/lp-simaticml/tests/fetch_public_samples.py`, not committed): the 222 namespaced
  `.s7dcl` files went from 222 blocking (`ST0202`, `lower.unparsed`, `sd.block-not-lowered`)
  to 0 blocking: 304 units (300 FB, 4 FC; two files hold 42 blocks each), 304 provisional
  graphical networks, no warnings. The 27 namespaced `.scl` files of the same repository went
  from 27 blocking to 0. Over all 1,398 `.xml`/`.s7dcl`/`.scl` files of the six fetched
  repositories, every other file has the same exit code and the same `unit.sem` hashes and
  SIKs as before (`--hashes` compared line by line); `.xml`/`.s7dcl` blocking files 288 → 66
  (the 66 are non-SimaticML XML and S7-GRAPH, unchanged).

## SD-13 Limits (tighten-only, like `lp-xml`)
`SdLimits`: input 16 MiB, 10,000 networks per block, 100,000 graph elements per network, 1,000
arguments per element, nesting depth 32, 1,000 pragma entries, 200,000 `.s7res` entries, 1 MiB
per `.s7res` line. The SCL parts are bounded by `lp-st` limits. Exceeding a limit gives
`sd.limit`/`sdres.limit`; the affected network or file is opaque/rejected, never truncated
silently. Parsing is iterative except value nesting, which the depth limit bounds.

## SD-14 Diagnostic codes
Blocking: `sd.too-large`, `sd.invalid-utf8`, `sd.limit`, `sd.pragma-unterminated`,
`sd.pragma-syntax`, `sd.rung-syntax`, `sd.rung-unterminated`, `sd.duplicate-pin`,
`sd.wire-undefined`, `sd.wire-powerrail`, `sd.wire-cycle`, `sd.network-unterminated`,
`sd.stray-content`, `sd.block-not-lowered`, `sd.root-namespace-in-namespace`; `sdres.too-large`, `sdres.invalid-utf8`,
`sdres.limit`, `sdres.unsupported`, `sdres.xml-unsupported`, `sdres.xml-error`.
Warning: `sd.language-unsupported`, `sd.safety-inferred`, `sd.know-how-protected`,
`sd.block-number`, `sd.text-before-networks`, `sd.negated-junction`, `sd.dangling-pragma`;
`sdres.duplicate-id`, `sdres.unknown-key`, `sdres.missing-id`.
Info: `sd.graphical-provisional`, `sd.root-namespace`, `sd.text-missing`; `sdres.empty`,
`sdres.xml-variant`. Plus the `lower.*` and `ST*` codes of the SCL parts.

## SD-15 Texts
Text ids (`MLC_…`) from `S7_BlockTitle`, `S7_BlockComment`, `S7_NetworkTitle`,
`S7_NetworkComment` are stored as `MultilingualText{"x-mlc": id}` (`x-mlc` is a BCP 47
private-use tag, so it cannot clash with a culture). `apply_texts` replaces them with the
cultures from a `.s7res`; ids not found stay and are listed in info `sd.text-missing`. Texts are
presentation (§13): they never change `unit.sem`. Member `S7_MLC` values are left as attributes
(their meaning is not verified; in one sample set they are not ids). The CLI reads a `.s7res`
only when `--res` names it (no implicit sibling lookup).

## SD-16 Changes outside lp-sd
- `lp-lower` (behaviour fix, not only additive): member pragmas written on the line before a
  declaration were silently dropped (IR-08 violation). `decls.rs` gained `leading_pragmas`
  (pragma siblings directly before a declaration), used for section members and struct fields;
  test `crates/lp-lower/tests/pragmas.rs`. A pragma after the last declaration of a section is
  still dropped (open question Q-6).
- `lp-cli`: `logicproof ir` dispatches on `.s7dcl`/`.s7res`, new `--res`; JSON gains an `sd`
  member (network summary); dependency on `lp-sd`.
- Workspace `Cargo.toml`: `lp-sd` path dependency. `fuzz/`: target `sd_reader`.
- `NAMESPACE` (SD-18): `lp-st` grammar, `lp-lower` keys and lookup (L-17), `lp-ir`
  `Sik::namespaced_type` (D-20).

## SD-17 Local measurement (2026-12-15; samples not committed)
Public SD samples from four repositories with verified permissive licences (two MIT, two
Apache-2.0), cloned into a local scratch directory only: 84 `.s7dcl`, 31 `.s7res`.
- `.s7dcl`: 84 units (35 FB, 12 FC, 15 OB, 14 DB, 8 UDT); 337 networks: 288 graphical, 45
  empty, 4 SCL, 0 graphical networks failed to parse; 2 units flagged safety (`S7_Safety`),
  82 unknown. 2 files with blocking diagnostics: the same SCL network in two copies uses a
  member named `Type` (`#Settings.Scaling.Type`), which `lp-st` does not accept as a member
  name (an `lp-st` limitation, Q-7). 16 files use `_.` type prefixes.
- `.s7res`: 20 YAML (138 texts), 10 XML `<root />`, 1 rejected (a hand-written sample with
  `//` comments, which is not YAML). With `--res`, 86 of 87 referenced titles/comments
  resolved.

Fuzzing (`fuzz/fuzz_targets/sd_reader.rs`, seeds = the synthetic fixtures): the first run
crashed after 25 runs (op without provenance, fixed in "fix(sd): give the opaque network …");
the run after the fix was clean: 63,698 runs in 661 s, no crash, no leak.

## UNVERIFIED format facts (summary)
Header/network/member pragma names and meanings; `S7_Safety` semantics; the rung grammar
(SD-03); `wire#` junction semantics incl. OR-joins; FBD `RUNG #var` start; trailing/leading
`NOT`; positional argument directions; `_.` as root namespace; how KHP appears; the `.s7res`
YAML subset and the XML variant; F-instruction names in SD; `F_LAD`/`F_FBD` in SD.

## Open questions
- Q-1 (IQ-4) Differential test SD vs SimaticML of the same blocks, to lift IR-39 (needs an own
  TIA V20/V21 export pair; never vendor/customer files in the repo).
- Q-2 SD pin table: vendor pin names behind `$in`/`$out`/`$argN` per instruction.
- Q-3 Is the order of independent rungs inside one SD LAD network semantic?
- Q-4 KHP representation in SD; F-blocks and F-languages in SD.
- Q-5 Attribute-class table for `S7_*` pragmas (Access, Visibility, Setpoint, MLC).
- Q-6 `lp-lower`: pragma after the last declaration of a section is dropped.
- Q-7 `lp-st`: keywords as member names (`.Type`) after `.` — fixed by the lead 2026-12-15 (member references; bare keyword member *declarations* remain unsupported, UNVERIFIED how TIA writes them).
- Q-8 `Node::Call` has no negated pins/template values (spec gap, §4.11).
- Q-9 `S7_MLC` member texts: id or free text?
- Q-10 `NAMESPACE` (SD-18): vendor lookup rules for unqualified names (own namespace, parent,
  root, software-unit relations), whether `_.` is the root inside a namespace, nesting, and
  whether tags belong to a namespace. All UNVERIFIED; the reader widens.
