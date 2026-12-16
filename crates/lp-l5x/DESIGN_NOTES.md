# lp-l5x design notes

Decisions taken while building the Rockwell Studio 5000 L5X frontend (M3). IDs `L5-nn` are
notes of this crate. Format facts come from `docs/research/08-format-samples.md` §3 and
Excerpt D (research/08) and from the permissive public samples measured locally
(`tests/public_samples.json`, `M3_VERIFICATION.md`). The Rockwell manuals could not be read:
literature.rockwellautomation.com and rockwellautomation.com returned HTTP 403 on 2026-12-16
(blocked, needs manual review by the founder). These include the *Logix 5000 Controllers
Import/Export* manual (publication 1756-RM014, title UNVERIFIED) and the *General Instructions*
reference (1756-RM003). **Every vendor fact below that research/08 or a public sample does not
show is UNVERIFIED.** LogicProof flags and suggests; nothing here certifies Logix behaviour.

## L5-01 Scope of one read; L5K is not read

`lp_l5x::read(bytes, path, options, externals, catalog)` reads one `.L5X` file:

| Element | Result |
|---|---|
| root `RSLogix5000Content` (`SoftwareRevision`, `TargetType`, `TargetName` kept) | `L5xFile` metadata |
| `Controller` (`SafetyInfo` present → safety controller) | device `dev:<options.device>` |
| `DataTypes/DataType` | `Udt` unit, members as interface |
| `Modules/Module` | derived module connection tags (L5-12) |
| `AddOnInstructionDefinitions/AddOnInstructionDefinition` | `Aoi` unit (L5-16), or opaque if `EncodedData` |
| `Tags/Tag` (controller scope) | `LoweredFile::tags` (L5-13) |
| `Programs/Program` | `Program` unit + one `Routine` unit per routine (L5-17) |
| `Tasks/Task` | `L5xFile::tasks` (lp-model LM-19) |
| any other first element | blocking `l5x.not-l5x`, no units |
| `CST`, `WallClockTime`, `Trends`, `DataLogs`, `EthernetPorts`, … | skipped (no logic) |

L5K (the Logix text export) is not read. `looks_like_l5k` recognises it (first non-comment line
starts with `IE_VER`, UNVERIFIED as a general rule), and `lp-intake` reports Warning
`format-not-supported` for `.l5k`. Reading it would need a second grammar with no permissive
corpus measured. Exploded `l5xplode` layouts (research/08) are not handled specially: each file
is read as an L5X file, and duplicates across files are a known gap (open questions).

## L5-02 Streaming with node-limited subtrees (ARCHITECTURE §9, THREAT_MODEL)

Same as lp-simaticml SM-02. The reader pulls `lp-xml` events and holds one component at a time
(a data type, module, AOI, tag, program or task) as a small element tree limited by
`ReadOptions::max_subtree_nodes` (default 2 000 000). A larger component is skipped with blocking
`l5x.too-large`. All `lp-xml` limits apply unchanged, and DOCTYPE and entities are rejected. Any
`lp-xml` error rejects the whole input (blocking `l5x.xml-rejected`; units, tags and tasks are
cleared), as ADR-0004 requires. Invalid UTF-8 in a CDATA comment is such an error (one public
file, `M3_VERIFICATION.md`).

## L5-03 Units, SIKs and provenance

| Item | SIK |
|---|---|
| program | `dev:D/prog:P` |
| routine | `dev:D/prog:P/routine:R` |
| AOI | `dev:D/aoi:A` (parameters and local tags `…/var:x`) |
| UDT | `dev:D/udt:T` |
| controller tag, module tag | `dev:D/tag:T` |
| program tag | `dev:D/prog:P/var:T` |
| task | `dev:D/task:T` |

Names are folded with `lp_model::scope::fold_key` before they enter a SIK (L5X names are
case-insensitive, research/08 Excerpt D, UNVERIFIED in a primary source). The name as written is
kept on the unit or declaration. Every unit, declaration, network and op carries a `SourceRef`
(file hash, path, line:column of the XML element, or of the ST `Line`). Ops built by the reader
itself also carry provenance: program-body calls point at the program element and AOI summary
ops at their routine. This was found by the `l5x_reader` fuzz target and is enforced by test
`every_op_has_provenance`.

## L5-04 Routine languages; `Use="Reference"`

`Routine Type` selects the language. When `Type` is missing (seen in tool-derived files), the
content element decides: `RLLContent`, `STContent`, `FBDContent` or `SFCContent`. An unknown
type is blocking `l5x.unknown-routine-type` with an opaque body.

- RLL → rung parser (L5-05) → `GraphL2` → guarded equations (L5-08).
- ST → adapter (L5-15) → `lp-st` → `lp-lower`.
- FBD and SFC → opaque with a SHA-256 content digest and Warning `l5x.opaque-language`. Their
  writes are `Top` (conservative). The structure is in research/08 §3, but folding it is out of
  M3 scope.
- `EncodedData` routines and AOIs (source protection) → opaque, `SourceProtected`, content
  `Invisible`, no digest, Warning `l5x.source-protected`. The encoded body is **never decoded**
  (ground rule 6). Clear-text parameters of a protected AOI are kept as its interface.

Routines with `Use="Reference"` in partial exports are context stubs, not the routine's code.
They are skipped, so a call to such a routine stays unresolved and widens.

## L5-05 Rung text parser

Grammar from research/08 §3 (empirical, 360 rungs): `rung := element* ';'`,
`element := MNEMONIC '(' args ')' | '[' seq (',' seq)* ']'`. Arguments are split on top-level
commas, tracking `()` and `[]` depth. Empty arguments and `?` are kept as "no operand". The
parser never panics. It enforces `MAX_DEPTH` 64 (branch and parenthesis nesting) and
`MAX_ELEMENTS` 20 000 per rung. A rung it cannot parse becomes an opaque network with blocking
`l5x.rung-parse`; the rest of the routine is still read. `Rung Type` other than `N` (pending
edits, UNVERIFIED meaning) gives Warning `l5x.rung-edit-pending`, and the `N` text is used.
The `BST`/`NXB`/`BND` branch mnemonics (seen in parser test files only) are not read (open
question).

## L5-06 Operands

An operand is a literal (integers with `16#`/`8#`/`2#` radix, reals, `1.5e3`), `?` or
empty, a tag reference (`Name`, `Local:1:I` module roots, `.Member`, `.3` bit, `[i]`,
`[i,j]`, `[expr]`), or else an expression (`CPT`/`CMP` text). From an expression, only the tag
references are extracted, as reads (dependence only; nesting limit 16). A variable index widens
the access to "any element" (`variable-index`), as for SimaticML.

## L5-07 Catalogue adapter

`L5xCatalog` exposes the `lp-catalog` entries of dialect `l5x` (Rockwell vendor file) to the
shared graph folder. `catalog::layout` maps operand positions of each known mnemonic to
catalogue pins: power-in, power-out, `Pin(name, dir)`, `Instance`, `Label`, `Exprs` and `Rest`
(repeated). Catalogue entries without a specific layout, and instructions not in the
catalogue (Warning `l5x.unknown-instruction`), bind every operand as `InOut`: read and
may-written, with whole-root widening (L5-10). Variadic `src<i>` input pins are added for
`Rest(In)` layouts (`MEQ`, `LIM`, `LIMIT`).

Catalogue 2026.12.2 adds `rockwell.cmp.neq`, `rockwell.add`, `rockwell.sub`, `rockwell.mul` and
`rockwell.div`. They are `E-OBS` / `S-UNV` / coarse, with the source being a pinned line of a
public MIT sample (`crates/lp-catalog/data/rockwell.json`). Arithmetic folds as `GenericBox`:
`dest := opaque:<id>(inputs) when en`. That is dependence only; no result is claimed.

## L5-08 Rungs fold into the LAD graph

A rung becomes a `GraphL2`. Each instruction gets the current power on its power-in pin and
passes on its power-out (if it has one, otherwise the power continues unchanged). A branch
gives every leg the same incoming power, and the power after it is the OR of the legs (junction
node `lp:branch-or`, catalogue id `l5x.branch.or`). `lp_lower::graph::fold_graph` (shared with
LAD, lp-lower G-xx) produces the guarded equations. A branch after a series contact is
distributed: `a [b ,c ]` → `or(and(a,b), and(a,c))`, which is logically equal. Box instructions
pass `eno = en ∧ opaque:eno-ok(…)`, because overflow and fault conditions are UNVERIFIED.
Series order inside one path is `OpOrder::Partial` edges. Parallel legs get no mutual order:
Logix is understood to scan legs top to bottom, but this is UNVERIFIED, and treating them as
unordered is conservative for reaching definitions.

AOI calls (`Name(instance, args…)`): the call's `en` is the rung condition. Outputs while
EnableIn is false are not modelled (UNVERIFIED, the AOI's EnableInFalse routine is summarised,
L5-16). Operands bind to the AOI's parameters as described in L5-14. `JSR` input and return
parameters have unknown direction: a literal binds as `In`, anything else as `InOut`.

## L5-09 RET, TND, MCR, BRK

These instructions leave the normal rung flow. Their effects (end of routine, MCR zone
de-energising outputs, loop break) are UNVERIFIED. They fold as jumps to a synthetic label that
no rung declares, so `lp-graph` treats control as possibly reaching any later rung or the end.
That is conservative: no rung is assumed skipped or executed. `JMP`/`LBL` use their label
operand.

## L5-10 Whole-root widening

`COP` (a length operand) and every instruction without a specific layout, unknown ones
included, may read or write more than the indexed element. Their indexed operands widen to the
whole root tag. That is conservative. Other range instructions (`CPS`, `FLL`, `FAL`, `FSC`) are
not in the catalogue, so they take this path as unknown instructions.

## L5-11 Scopes and shadowing

Each program sees its program tags, then controller tags of other names, all routines of the
program, all AOIs and all types. Program tags shadow controller tags of the same folded name.
AOI logic sees only its parameters, local tags, other AOIs and types, not controller tags.
`externals` (from `lp-model` linking) supplies controller-level items of other files. Program
tags and routines of other files are never visible (each program is complete in its export).
Duplicate tag names in one scope give Warning `l5x.duplicate-tag`.

## L5-12 Module connection tags (UNVERIFIED naming)

Module I/O tags are not listed under `Tags`. They are derived from `Modules`:
`Parent:Slot:I|O` when the module's upstream port has a numeric `Address` (for example
`Local:1:I`), otherwise `Name:I|O`. The suffix comes from the connection's `InputTagSuffix` /
`OutputTagSuffix` when given (for example `SafeIO:SI`). The class comes from the
`InputTag`/`OutputTag` `Class` attribute; two connections with one name are Safety only if both
say so. A tag referenced in logic whose root contains `:` but is not derived is declared on
first use without a class. Derived tags carry `io_binding` (area `module`) and the
attributes `l5x.implicit` / `l5x.module`. A real tag of the same name, in this file or another,
wins. The naming rule matches every public sample measured but is not confirmed in a Rockwell
source (UNVERIFIED).

## L5-13 Aliases, constants, classes

- `AliasFor` tags are declared with type `Opaque("l5x-alias")` and `alias_of` (Fact). In logic,
  an alias is rewritten to its target before resolution. Chains are followed for at most 8
  steps; a cycle leaves the name unresolved (widened).
- `Constant="true"` → constant declaration, so a write gives `graph.write-to-constant`.
- `Class="Safety"` → `SafetyClass::Safety`, `Standard` → Standard, any other value → Unknown.
  Without `Class`, a program tag inherits its program's class; otherwise the class is not
  recorded. A program without `Class` is Standard (UNVERIFIED default, stated in the reason).
- `ExternalAccess`: `Read/Write` → HMI readable and writable, `Read Only` → readable,
  `None` → neither (exported facts).
- Start values come from `Data Format="L5K"` scalars only. The `Decorated` form is not
  interpreted.

## L5-14 Enumeration names and AOI operand binding (UNVERIFIED)

In a complete controller export (`TargetType="Controller"`), a bare operand that is no tag,
parameter or module tag is taken as an enumeration value **only** when it is an operand of an
instruction whose catalogue entry declares enumerated configuration arguments and it is not a
definite write (an output pin or an instance operand). Those entries are the GuardLogix safety
instructions (`safety_op`: `ESTOP`, `RIN`, `DCS`, `LC`, `ROUT`, `CROUT`; their entries say
"Enumerated configuration arguments (e.g. `Equivalent - Active High`) are constants", from the
`DCS(…)` and `HIGH`/`LOW` operands research/08 §3 shows; test
`safety_ops_declare_enumerated_arguments` keeps the two in step). Such an operand becomes a raw
literal constant (`Stats::enums`). Everywhere else (a write, any other instruction, an index, an
AOI or `JSR` operand, a partial export) an undeclared name stays **unresolved** and widens
(`<unresolved:X>`, rule `V3`): treating it as a constant would drop the write, or lose the
dependence between a write and a read of the same undeclared name. A name reached through an
alias is never an enumeration value: an alias names a tag (L5-21). Measured on a local copy of
the public samples of `M3_VERIFICATION.md` (2026-12-16, 290 bare words read as enumeration
values before the change): the constants kept are the `DCS`/`ESTOP`/`RIN` configuration words
(`AUTOMATIC`, `MANUAL`, `EQUIVALENT`, `ACTIVE`, `HIGH`, …); the names now widened are mostly
names not declared in the export used as operands of `XIC`/`XIO`/`MOV`/`CPT`/`SUB`/`CMP`, and
`GSV`/`PCMD` keywords, for which no source was read
(`lp-analysis/4`; ST already widened undeclared names). AOI call operands bind, after the instance, to the AOI's
`Required="true"` parameters other than `EnableIn`/`EnableOut`, in definition order. This holds
on every public AOI call checked (V07 in `M3_VERIFICATION.md`), but is not confirmed in a
Rockwell source. A count mismatch gives Warning `l5x.aoi-operands`, and the extra or missing
operands are widened.

## L5-15 ST adapter (differences from SCL handled before `lp-st`)

`lp-st` reads Siemens SCL. Logix ST is close but differs, so `st::adapt` rewrites the text
without adding or removing lines (op provenance maps back to each `Line`):

1. Module-tag roots are quoted (`Local:1:I.Data` → `"Local:1:I".Data`). Quoted names resolve as
   global tags.
2. Alias tags are replaced by their target (L5-13).
3. `JSR(Routine, n, args…)` → `Routine(args…)` when `Routine` is in the program.
4. `tag.[expr]` → `tag[expr]` (indirect bit, widened to the whole tag).
5. Leading-dot reals `.5` → `0.5`.
6. Empty call operands `( ,` / `, ,` / `, )` → `0` (reads nothing).
7. Words that SCL reserves but Logix ST does not (`LOGIX_ST_KEYWORDS`, IEC statement keywords;
   UNVERIFIED list) are quoted as ordinary names, for example a tag named `Region`.

A construct `lp-st` still cannot parse gives its blocking diagnostic for that routine (0 of 239
public ST routines, `M3_VERIFICATION.md`).

## L5-16 AOI routines

`Logic` is the AOI body. `Prescan`, `Postscan` and `EnableInFalse` run under other conditions
(UNVERIFIED scheduling). Each becomes one opaque summary network that reads and may-writes every
location its ops touch, with a state key from its content. An opaque routine (FBD, SFC,
protected) contributes a `Top` network. Parameters bind by name (`In`/`Out`/`InOut` from
`Usage`). `EnableIn`/`EnableOut` are ordinary parameters.

## L5-17 Program bodies

A `Program` unit's body is one network: a call of `MainRoutineName` (en TRUE), then a call of
`FaultRoutineName` under an opaque condition `l5x-fault-routine`. That lets the call graph and
the task model reach routines through programs. A main routine missing from the export gives
Warning `l5x.no-main-routine` or `l5x.routine-not-found`. Routines that no `JSR` reaches stay
in the unit list and are covered by lp-model's unscheduled rule.

## L5-18 AOI instance tags are instance storage

A tag whose data type is an AOI is that AOI's instance. `lp-graph` treats such tags (controller
or program scope) as instance storage roots, so `TwoOfTwo_1.Out` read in a rung links to the
AOI's `Out` write (CLI test `an_aoi_logic_change_reaches_the_output_through_the_instance_tag`).

## L5-19 Tag data as start values (holdout2 F-3)

The start value of a tag is: the decoded literal for a scalar `L5K` value; else the `Data`
element with `Format="Decorated"` (preferred) as canonical text (element names, sorted
attributes, children, trimmed text); else the trimmed `L5K` text. Both are raw literals
`l5x-decorated:<text>` / `l5x-l5k:<text>`, or `<form>:sha256:<hex>` when the text exceeds 512
bytes. No member is excluded: timer `PRE` and `ACC`, counter and UDT members all count, so a
change of any member is a `restart-only` start-value change that reaches the readers of every
member (`T1.DN`). If `ACC` differs between exports of an unchanged project (`UNVERIFIED`), that
is reported (conservative noise; INSTRUCTION_SEMANTICS §3.4 L5X timers row).

## L5-20 Handler programs and encoded-content digests (holdout2 F-4, F-1)

Every `Controller` attribute whose name ends in `Program` with a non-empty value (e.g.
`MajorFaultProgram`, `PowerLossProgram`; names `UNVERIFIED`) makes that program the root of a
pseudo-task `$handler-<attribute>` (kind event, inferred; priority and period unknown), so it
counts as executing (ANALYSIS_SPEC A-08b). For every `EncodedData` element (AOI, routine), the
SHA-256 of its text with ASCII whitespace removed is recorded as presentation attribute
`l5x.encoded-sha256` (never decoded, ground rule 6; not in `unit.sem`); lp-impact uses it with an
equal `SignatureID` (IM-19).

## L5-21 Alias uses as evidence (class isolation, ADR-0028 condition 2)

Logic is read with aliases rewritten to their base (L5-13), so the ops do not say whether a
rung named an alias. For lp-safety's class-isolation evidence (lp-safety SB-13/SB-14), each
program routine records the alias tags its operands name as the **presentation** attribute
`l5x.alias-uses`: space-separated `<network ordinal>:<alias as written>` pairs, sorted (RLL:
one network per rung; ST: network 1). Index operands inside `[...]` are not recorded. The
attribute is not part of `unit.sem` (test `alias_uses_are_recorded_as_presentation`), so
hashes, slices and verdicts do not change. Alias declarations keep `l5x.AliasFor` and
`l5x.TagType` (semantic) and their own `Class`; lp-safety resolves the chain itself.

Gap found with it, fixed in `lp-analysis/4`: in a controller export, an alias whose base is
not declared was rewritten to the bare base name, which L5-14 then read as an enumeration
constant, so a write through it was dropped (`graph.write-to-constant`) and a change of that
rung gave "not affected". The reader now never reads a name reached through an alias as an
enumeration value: the access is `<unresolved:Base>` (widened; a write may write any location,
so the unit is listed by lp-safety CL-03 and dependences through it give `unknown`). lp-safety
still flags every network that names such an alias (CL-09). Tests: `read.rs`
`undeclared_names_are_widened_not_dropped`, lp-cli
`a_write_through_an_alias_without_a_base_is_widened` (`not affected` before, `unknown` after).

## UNVERIFIED vendor facts relied on

Instruction semantics (all `S-UNV`), rung and leg scan order, OSR/ONS/OSF storage behaviour,
timer member names, AOI operand order and EnableIn-false behaviour, module tag naming, the
enumeration rule, `Rate` unit milliseconds, the meaning of `Rung Type` other than `N`, case
insensitivity, the program class default, and `MCR` zone behaviour.

## Open questions

- Exploded or multi-file layouts: the same tag or module tag in two files gives duplicate
  diagnostics. Should one file win by `Use="Target"`?
- `BST`/`NXB`/`BND` branch syntax: is it a Logix export form, or only the parser tests'? No cited
  source.
- GuardLogix isolation (standard code cannot write safety tags) is not modelled as a barrier.
  Answered for flagging (2026-12-16): lp-safety flags it (CL-01..CL-09, lp-safety SB-13); the
  vendor behaviour stays UNVERIFIED and is never used to drop dependences (ANALYSIS_SPEC AL-11).
- An alias with an undeclared base becomes an enumeration constant in controller exports
  (L5-21): should the reader widen it instead? **Answered (2026-12-16, `lp-analysis/4`):** yes,
  and every undeclared name outside a safety instruction's operands is widened (L5-14).
- Safety instruction operand directions (`ESTOP`, `DCS`, `ROUT`) come from the catalogue's
  `direction-unknown` pins (InOut); they need 1756-RM003 or the safety reference manual.
- `alias_of` is recorded but not yet used by lp-safety for SF anchoring through aliases.
  **Answered (2026-12-16):** lp-safety resolves `l5x.AliasFor` itself and rewrites register
  references to aliases to their base (lp-safety SB-15, `lp-analysis/4`).
