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
