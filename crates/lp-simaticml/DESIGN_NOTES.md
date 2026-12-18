# lp-simaticml design notes

Decisions taken while building the SimaticML frontend (M2 part A). IDs `SM-nn` are notes of
this crate (not spike IDs). Graph folding notes live in `crates/lp-lower/DESIGN_NOTES.md`
G-01..G-14; the spike result is in `SPIKE_S01.md`. Format facts come from
`docs/research/08-format-samples.md` (research/08). Anything not seen there or in the permissive
public samples measured locally is marked UNVERIFIED.

## SM-01 Scope of one read

`lp_simaticml::read(bytes, path, options, externals, catalog)` reads one file:

| Element | Result |
|---|---|
| `Document` with `Engineering`, `DocumentInfo`, blocks | units; `DocumentInfo` skipped (IR-32) |
| `SW.Blocks.FB/FC/OB/GlobalDB/InstanceDB` | unit with interface, attributes, networks |
| `SW.Types.PlcStruct` | `UnitKind::Udt` with the members as interface |
| `SW.Tags.PlcTagTable` with `SW.Tags.PlcTag` / `PlcUserConstant` | tags in `LoweredFile::tags` + `TagTable` unit |
| a block element as root (no `Document`) | read like a block (seen in public samples) |
| a bare `SW.Blocks.CompileUnit` root | one-network FC named after the file + warning `simaticml.fragment` |
| any other root | blocking `simaticml.not-simaticml`, no units |

Tag tables: the element names `SW.Tags.PlcTagTable`, `PlcTag`, `PlcUserConstant` and the
attributes `DataTypeName`, `LogicalAddress`, `Value` follow the Openness object model names
(UNVERIFIED: no permissive tag-table export was available; IR_SPEC §13 lists tag tables as
in scope). Tag attributes other than those are kept with class `Unknown`.

Cross-file names: `externals` (a `GlobalScope`) supplies tags, DBs, types and blocks from
other files; the file's own units and tags are added as they are read. A project-level caller
reads in two passes (collect, then read with the collected scope; see `tests/golden.rs`). The
CLI reads one file, so globals from other files show as `<unresolved:…>` with
`UnresolvedSymbol` widening.

## SM-02 Streaming with node-limited subtrees (ARCHITECTURE §9, THREAT_MODEL)

The reader pulls `lp-xml` events and never holds the document. It holds one subtree at a
time (an `AttributeList`, one `SW.Blocks.CompileUnit`, one tag) as a small element tree
(`xml::El`) limited by `ReadOptions::max_subtree_nodes` (default 1 000 000). A subtree over
the limit is skipped with blocking `simaticml.too-large`; for a compile unit the network
becomes opaque. All `lp-xml` limits (input size, depth, attributes, attribute and text
length, element count, DOCTYPE/entities rejected) apply unchanged; any `lp-xml` error rejects
the whole input (blocking `simaticml.xml-rejected`, no units), as ADR-0004 requires.

`Cursor::skip` counts its own `Start`/`End` events instead of calling
`lp_xml::XmlReader::skip_element`, because skipping an empty element (`<Engineering …/>`)
through `skip_element` consumed the following sibling in the local measurement. Root cause
(found by the lead 2026-12-15): `skip_element` stopped on the depth change while the end tag
was still held back behind preceding text; fixed in lp-xml with a regression test. The local
`Cursor::skip` counter stays; it may switch back to `skip_element` later.

## SM-03 Namespaces (FR-002, IR-07)

`ns::HANDLERS` maps (family, version) to a handler: `Interface` v3–v5, `FlgNet` v3–v5,
`StructuredText` v2–v4, `StatementList` v5, `Graph` v4 (versions seen in research/08 §1.1;
`StatementList/v5` and `Graph/v4` UNVERIFIED). A Siemens Openness URI of a known family with
another version is "unsupported version": blocking for the file, and every code unit of the
file becomes `Opaque{Other("unsupported-version")}` with the file hash as content digest.
With `ReadOptions::try_nearest_version` the nearest supported version is used and every op of
that network carries `ProvisionalVersion`. Foreign namespaces are ignored. Namespace URIs and
the engineering version are presentation attributes (IR-32).

## SM-04 Block facts

- Kind from the element name; name, number (`Number`), namespace (`Namespace`, if present).
- Language from `ProgrammingLanguage` (`F_LAD` → LAD etc.); the raw value stays a semantic
  attribute, so `LAD` → `F_LAD` is a change.
- Safety: `F_` languages → `SafetyClass::Safety` with the reason
  `ProgrammingLanguage F_…`; other code blocks → `Standard`. **UNVERIFIED rule**: the export
  carries no F-signature or F-runtime-group membership (research/08 §1.4), so F-DBs and
  standard blocks called from the safety program are not recognised here; lp-sd/lp-model
  should refine this from the call graph.
- Know-how protection: `IsKnowHowProtected=true` → `Protection::KnowHowProtected`, the body is
  `Opaque{KnowHowProtected, Invisible}` and the compile units are skipped unread. Protection
  is never broken or bypassed; the interface (exported in clear) is still read. The attribute
  name and the export shape of a protected block are UNVERIFIED (no public KHP sample, research
  /08).
- A code block without compile units: `Opaque` body ("body not exported").
- Instance DBs: `InstanceOfName` becomes `lp.db.based_on` (used by lp-model to resolve calls).

## SM-05 Unknown XML inside known elements

- Unknown `Part` children: kept as `<Name>` template values with a noise-free digest of the
  child, so they reach `unit.sem`.
- Unknown elements inside `Parts`: an unknown instruction (opaque, IR-36) plus warning
  `simaticml.unknown-part-element`.
- Unknown elements directly in `FlgNet`: blocking `simaticml.unknown-element`; the network
  becomes one opaque op (IR-40). Unknown network sources: `simaticml.unknown-network-source`,
  network opaque.
- Unknown member attributes: kept with class `Unknown`.
- Unknown top-level elements in a `Document`: skipped with warning
  `simaticml.unsupported-element`.

Nothing is dropped silently.

## SM-06 Attribute classes (IR-08, IR-32)

Block attributes are classified once (`read.rs::attr_class`):

- semantic: `ProgrammingLanguage`, `IsKnowHowProtected`, `IsFailsafeCompliant`,
  `SetENOAutomatically`, `MemoryLayout`, `IsIECCheckEnabled`, `InstanceOfName`,
  `InstanceOfType`, `IsRetainMemResEnabled`;
- presentation: dates, `AutoNumber`, `Header*`, `MemoryReserve`, `UDA*`, `IsConsistent`,
  `ParameterModified`, `StructureModified`, `InstanceOfNumber`, titles, comments, `ID`s,
  `UId`s, namespace URIs, engineering version;
- everything else: `Unknown` (kept in `unit.sem`; the conservative choice).

The split for `MemoryReserve` and `IsIECCheckEnabled` is a judgement call (UNVERIFIED): an
IEC-check change alters type checking, not the compiled behaviour of accepted code.

## SM-07 Interfaces

`Sections/Section/Member` → `Declaration`s with the section scope; `Datatype` parsed for
elementary types, `Array[..] of`, `Struct` (nested members), quoted UDT/FB names (resolved
through `externals`, else opaque `unresolved-type`), system types (`TON_TIME`, `ESTOP1` …)
via `lp_lower::builtins::system_type`, i.e. the lp-catalog id (`siemens.ton`), and
multi-instances with `Version`. A type with nested `Sections` (an instance of a system or
library type) that the catalogue does not know → `Opaque{"unknown-system-type:<name>@<ver>"}`
rather than an elementary type of that name. `Remanence` → `retentive`.
`StartValue` is parsed as a literal; a value that does not lex becomes
`Fact::unknown("non-literal:…")` (never a guess). Member attributes and `AttributeList`
entries are kept as `Unknown` attributes. `Return` of type `Void` is skipped.

## SM-08 FlgNet → GraphL2

`flgnet.rs` builds `GraphL2` nodes: `Access` → operand, `Part` → instruction (with
`Negated`, `TemplateValue`, `AutomaticTyped`, `Instance`, `Version`, `DisabledENO`), `Call` →
call (with `CallInfo`, `Instance`, `Parameter`s), `Powerrail` → rail, `LabelDeclaration` →
label. Wires keep all endpoints; operand pins are wired `IdentCon`-first even for outputs
(seen in samples), so direction comes from the catalogue, not from the endpoint order. An
`OpenCon` is an unconnected endpoint (seen driving `en`). Folding is in
`lp_lower::graph::fold_graph` with `lp_lower::graph::LpCatalog` over `lp-catalog`.

## SM-09 StructuredText → SCL text → lp-st (IR-37)

`scl.rs` rebuilds SCL text from the token stream: `Token`, `Blank Num`, `NewLine Num`,
`LineComment`, `Comment`, `Access` (locals as `#name`, globals quoted, constants, labels,
`Call` with `CallInfo`/`Instance`/`Parameter`/`NamelessParameter`). Each rebuilt piece
remembers its `UId` and element offset. IR-37 check: every non-whitespace `Token` must be one
whole `lp-st` lexer token at its position; otherwise the network becomes opaque
(blocking `simaticml.scl-rebuild`). Whitespace-only tokens (`Token Text="\r\n"`, seen in generated
files) are layout and not checked. The rebuilt text is lowered with `lp_lower::lower_st_body`;
op and diagnostic provenance is mapped back to the innermost piece: `vendor_key = Uid`,
`xml_line` = XML line; `span` stays the position in the rebuilt text (`TextL2` keeps the text
and the UId spans).

## SM-10 STL and GRAPH

STL and GRAPH networks are one `Opaque` op (reads and writes Top, state
`network:<digest16>`, content digest of the noise-free subtree) plus warning
`simaticml.opaque-language` (coverage gap). No STL/GRAPH semantics are claimed.

## SM-11 Provenance (IR-24)

Every unit, declaration, network and op carries `SourceRef{artefact_sha256, path,
format: SimaticMl, unit, network_ordinal, vendor_key, span, xml_line}`. Graph ops have
`VendorKey::Uid` of the op's own node first, then the sorted UIds of the nodes that feed it.
Line:column come from the XML byte offset (`lp_xml::LineIndex`).

## SM-12 Determinism and noise (IR-32)

`unit.sem` does not depend on `UId`/`ID` values, attribute order, whitespace between
elements, `DocumentInfo`, `Created`, the engineering version, titles, comments, the order of
`Parts` or of `Wires` (property tests in `tests/properties.rs`). The graph digest used for
opaque state names is UId- and order-independent (`lp_lower::graph::graph_digest`).

## SM-15 OB without compile units (ADR-0025 F-6)

A code block without any `SW.Blocks.CompileUnit` is opaque (`body-not-exported`, warning):
the body may simply be missing from the export. One exception: an **OB** whose export is
complete in every other respect is read as an empty body (`Body::Networks([])`, info
`simaticml.empty-body`). Complete means all of: an `ObjectList` element, an `Interface`,
`IsKnowHowProtected` = `false` stated by the export, and a `ProgrammingLanguage` attribute.
Any other shape (FB/FC, missing object list, interface, protection or language) stays opaque.
UNVERIFIED: how TIA Portal exports an OB without networks (no export seen); the rule is
narrow on purpose and is tested in `tests/empty_ob.rs`.

## SM-16 Nested start values (holdout2 F-3)
Start values below a member that its type does not carry (members of a PLC data type, FB or
system instance under `Sections/Section/Member/StartValue`, e.g. `PT` of a `TON_TIME` instance,
and array elements under `Subelement/StartValue`) are collected in document order as
`path=value` and kept as one raw start value of the member (`simaticml-nested:<text>`, or
`simaticml-nested:sha256:<hex>` above 512 bytes); when the member has its own `StartValue`
too, the text goes to the semantic attribute `lp.nested-start-values`. Fields of an anonymous
`Struct` carry their own start values and are not collected twice. Element names follow this
repository's fixtures; the vendor schema of `Subelement` is UNVERIFIED. Test:
`crates/lp-impact/tests/holdout2_findings.rs` (`f3_simaticml_...`).

## SM-17 Per-file scope: the caller's symbols shared, the file's own on top (2026-12-17)
`read` gives every file its own `GlobalScope`: the caller's `externals` plus, in document
order, each unit of the file (after its interface, before its networks: SM-01) and each tag.
Until 2026-12-17 this was a deep copy of `externals` per file, so a project read cost
O(files × project symbols): ADR-0053 finding 3 (2,000 LAD blocks: 652–851 s CPU in a release
drawing job, gdb samples in `NameTable` clone/drop). Now `externals.clone()` shares the
caller's table (`lp-model` LM-24) and the file's symbols go into a private top layer; the
caller's scope is never changed.

**Invariant relied on:** the per-file scope answers every query exactly as the flat table
`externals ++ own symbols in document order` did, for every consumer that reads it through
`&GlobalScope`: `TypeCx` (types and FB instances), `fold_graph` (LAD/FBD operands, calls,
instance DBs), `lp_lower::lower_st_body` (SCL networks, through `NamespacedScope`, whose
dotted-name clash set iterates entries) and `GlobalScope::block_in`. In particular, as before:
a caller's symbol with the same spelling as a file's own symbol wins (duplicate; the
caller's entry is earlier); a file's own symbol whose name differs from a caller's only in
letter case makes a third spelling ambiguous (unresolved, widened); a file's own symbol is not
visible to units above it in the same file. Tests: `tests/scope_layers.rs` (every fixture read
with the caller's symbols in one layer, all on top, or split gives the same dump, hashes and
diagnostics; reading leaves the caller's scope unchanged; shadowing, clash and order cases
through UDT references).

Measured 2026-12-18 (SYNTHETIC inputs only; release builds; reference binary from the lead
tip `3ab9143` (`lp-analysis/6`) via `just refeq-ref`, candidate = that tip merged with this
change; CPU user+sys and peak RSS from `getrusage(RUSAGE_CHILDREN)` with
`bench/ingest/rusage.py`; old and new back to back, two repetitions, 4-core VM shared with
other agents). `p<N>`: `bench/ingest/gen_simaticml.py <dir> <N>` (N files in a cycle of LAD
FB, instance DB, SCL FC, UDT, plus a 526-tag table and an OB). `l<N>`:
`bench/drawings/gen_lad.py <dir> <N> 10 8` (the ADR-0053 shape: FBs with 90 interface members
and ten 8-contact rungs). Command: `logicproof ir <dir> --hashes`.

| Input | Old CPU (s) run 1 / 2 | New CPU (s) run 1 / 2 | Old peak RSS (MiB) | New peak RSS (MiB) |
|---|---:|---:|---:|---:|
| p500 | 2.0 / 1.9 | 0.4 / 0.4 | 61 | 59 |
| p1500 | 18.1 / 17.0 | 1.1 / 1.1 | 161 | 155 |
| p3000 | 85.7 / 74.1 | 2.2 / 2.2 | 310 | 298 |
| l500 | 12.0 / 11.1 | 4.9 / 4.8 | 459 | 444 |
| l1500 | 110.2 / 88.4 | 14.5 / 14.5 | 1,363 | 1,317 |
| l3000 | 483.0 / 438.4 | 29.0 / 29.1 | 2,716 | 2,626 |
| p1500 `impact --json` (one SCL operand changed) | 47.9 / 45.2 | 13.7 / 13.9 | 1,798 | 1,811 |

Old: CPU grows about ×4–9 per ×2–3 files (quadratic); new: ×2.0–3.0 per ×2–3 (linear). The
same runs against the earlier base `14645e5` gave the same picture (l3000 613 / 596 s → 29 s).
Outputs are byte-identical: `ir --dump`, `--hashes`, `--json` and `--pres` on p500, p1500,
p3000 and l500, `--dump` and `--hashes` on l1500 (old against new: stdout, stderr, exit code),
and `just refeq` over every eval pair (2,026 pairs incl. holdout3, 10,893 comparisons) plus a
p200 pair: 0 differences. No `ANALYSIS_VERSION` change.
