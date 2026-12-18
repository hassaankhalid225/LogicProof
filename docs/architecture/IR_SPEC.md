# LogicProof IR specification (LPIR v1)

| | |
|---|---|
| **Status** | Draft for GATE 2 |
| **Date** | 2026-12-15 |
| **Owner** | Program-analysis lead (agent B) |
| **Inputs** | `docs/product/02-PRD.md` (FR-001–FR-042, NFR-010–NFR-012, §9); `docs/research/02-plc-formats.md`; `docs/research/03-analysis-techniques.md` ("Recommended technical approach" A–D); `docs/research/08-format-samples.md` (observed structures, IR sketch, parser edge cases) |
| **Related** | `ANALYSIS_SPEC.md` (dependence graph, slicing, diff, impact), `INSTRUCTION_SEMANTICS.md` (instruction catalogue), `ARCHITECTURE.md` (system level, other agent) |

---

## 0. Reading guide and conventions

- **Keywords.** MUST, MUST NOT, SHOULD, MAY are used as in RFC 2119.
- **Rule IDs.** Normative rules are numbered `IR-nn`. The test oracles in `ANALYSIS_SPEC.md` §m cite them.
- **Evidence tags.**
  - `[08 §1.2]` means the element, attribute or behaviour was **observed** in a public sample file, as documented in `docs/research/08-format-samples.md` §1.2. Observed means "seen in files"; it does not mean "documented by the vendor".
  - `[02 §1.3]` and `[03 §A]` point to the other research files.
  - `UNVERIFIED` means not observed in our samples and not confirmed in a vendor document we read. Every `UNVERIFIED` element name in this spec is a **placeholder**. A parser MUST NOT depend on it until it is confirmed on a real export, and the confirmation is logged in §15.
- **Element names** in `monospace` are quoted from research/08 or research/02 only. Names in *italics* are LogicProof's own IR names.
- **Vendor terms.** "Network" = Siemens compile unit; "rung" = L5X/SD rung; "POU" = any code unit (OB, FB, FC, AOI, L5X routine).

## 1. Goals and non-goals

**Goals.**
1. One IR for SimaticML (LAD, FBD, F_LAD, F_FBD, SCL), SIMATIC SD (`.s7dcl`/`.s7res`) and Rockwell L5X (RLL, ST, FBD), so that slicing, diff and impact code is written once (research/08 "Implications" 1).
2. **Provenance on every element.** Every IR element maps back to file, unit, network and vendor key (UId, rung number, line/column). Explanations and evidence depend on it (PRD FR-011, FR-012, FR-036).
3. **Determinism.** Same input bytes + same tool version + same catalogue version → byte-identical IR and identical hashes (NFR-010).
4. **Conservatism is representable.** Anything the parser cannot model precisely is kept as an explicit *opaque* or *widened* element with a reason. Nothing is dropped (PRD §9 core rule).
5. **Stable identity across versions,** so that two snapshots can be matched without relying on vendor IDs that renumber (research/08 §1.7).

**Non-goals (v1).** Code generation, round-trip back to vendor formats, executable simulation, timing semantics, PLCopen XML and TwinCAT (PRD F-078).

## 2. Layered model

```
L0  Artefacts      raw files, SHA-256, format, namespace versions          (§4.1)
 │
L1  Structure      Project → Device → Tasks/F-runtime groups → Units →     (§4.2–4.9)
 │                 Declarations, Types, Instance tree
 │
L2  Bodies         graph bodies (LAD/FBD/RLL/L5X FBD) = Nodes + Pins +      (§4.10–4.12)
 │                 Wires;  text bodies (SCL/ST) = token map + AST
 │
L3  Normalized ops guarded assignments, set/reset, edges, stateful          (§6–7)
 │                 instructions, calls, jumps, opaque ops; expression DAGs
 ▼
    Analysis views (dependence graph, slices, diff, impact) → ANALYSIS_SPEC.md
```

- **IR-01.** L1, L2 and L3 MUST be kept together in one snapshot. L2 is the source of truth for presentation (rendered diffs, FR-051). L3 is the source of truth for analysis.
- **IR-02.** L3 MUST be derivable from L2 alone, plus the instruction catalogue. Folding (§7) is a pure function: `fold(L2 body, catalogue version) → L3 ops`.

## 3. Core conventions

### 3.1 Names and paths
- **IR-03.** A name is a sequence of **segments**. One vendor `Component` = one segment, even if the text contains a dot or spaces. Parsers MUST NEVER build or split paths on `.` (research/08 §1.2: `Component Name="Safety.DataFromStandard"`, `"Estop button 0"`).
- **IR-04.** Names are stored as the exact UTF-8 string from the source, without Unicode normalisation or trimming.
- **IR-05.** Case rules per format:
  - Siemens (SimaticML, SD): case-sensitive matching.
  - L5X: case-insensitive matching using Unicode simple case folding, with the original spelling kept for display. Logix case-insensitivity is `UNVERIFIED` (research/08 Excerpt D notes); it is chosen as the conservative option because it can only merge names, never split one tag into two. If two distinct declarations in one L5X scope fold to the same key, the parser MUST report a blocking diagnostic.

### 3.2 Facts with provenance
Many fields are not always present in exports (OB priority, F-runtime group cycle time, HMI access). They use one type:

```
Fact<T> = Known { value: T, source: FactSource, ref: SourceRef? }
        | Unknown { reason: String }
FactSource = export | agent | user | catalogue | inferred | default
```

- **IR-06.** Analysis MUST treat `Unknown` by the conservative rule defined for that field (listed in each table). It MUST NOT substitute a guessed value silently. `inferred` and `default` facts MUST be shown as such in evidence.

### 3.3 Diagnostics
Every parser and folding problem is a *Diagnostic* `{code, severity (info|warning|blocking), message, SourceRef}`. A blocking diagnostic in a unit makes the unit *opaque* with reason `parse-failure` (§6.10). It never removes the unit (NFR-040).

## 4. Entities and fields

Field tables list: field, type, meaning, source per format, and the rule when the value is unknown. "Presentation" fields are excluded from semantic hashes (§11).

### 4.1 Snapshot and Artefact (L0)

| Field | Type | Meaning |
|---|---|---|
| *snapshot_id* | sha256 | `H(snapshot, …)` over the canonical JSON list of (normalised path, artefact SHA-256), sorted by path (IR-07a, IR-33; FR-008) |
| *artefacts* | list of Artefact | every input file, sorted by normalised relative path |
| *export_method* | Fact<enum user-export \| agent \| git> | from import metadata |
| *tool_versions* | map | LogicProof versions (parser, folder, catalogue, canon) used to build the IR |

**Artefact:** *path* (relative, `/` separators, original case), *sha256* of raw bytes (before BOM handling), *size*, *format* (`simaticml` \| `simatic-sd-dcl` \| `simatic-sd-res` \| `l5x` \| `l5x-exploded`), *format_keys* (namespace URIs for SimaticML [08 §1.1]; `SoftwareRevision`, `SchemaRevision`, `TargetType` for L5X [08 §3]; `S7_Version` for SD [08 §2]), *diagnostics*.

- **IR-07.** Parsers are selected by format key (namespace URI), never by `Engineering version` (FR-002, research/08 §1.1). An unknown namespace version produces a clear "unsupported version" blocking diagnostic for that file, as FR-002 requires; the units in it become opaque (IR-40). Research/08 §1.1 suggested "accept unknown future versions with a warning"; that is available only as an explicit option (`parser.try_nearest_version = on`), and every element parsed that way is marked widened (reason `provisional-version`). Corrupted namespace URIs (wrapped across lines, research/08 edge case 3) are always rejected with a blocking diagnostic.
- **IR-07a. Path normalisation** (used by the snapshot hash and by D-06 in `ANALYSIS_SPEC.md`):
  - separator `/`; no leading `/` or `./`; `.` and `..` segments are rejected (path traversal, NFR-020);
  - Unicode: the path is decoded as UTF-8 and kept as is, with **no** Unicode normalisation (two different byte sequences stay two paths);
  - case: preserved. Two paths that are equal after NFC normalisation plus Unicode simple case folding are a blocking diagnostic for the snapshot (rejected as duplicates), because they would collide on case-insensitive or normalising file systems. The comparison key is used only for this check; the stored and hashed path stays unchanged (THREAT_MODEL SR-025).

### 4.2 Project

| Field | Type | Source | Unknown rule |
|---|---|---|---|
| *vendor* | `siemens` \| `rockwell` | format | — |
| *engineering_version* | Fact<String> | SimaticML `Engineering version` [08 §1.1]; L5X `SoftwareRevision` [08 §3] | informational |
| *installed_products* | list | SimaticML `DocumentInfo/InstalledProducts/Product`, `OptionPackage` [08 §1.1] | informational; presentation |
| *devices* | list of Device | §4.3 | at least one; default single device "cpu0" |
| *safety_function_map_ref* | hash | the confirmed mapping version (PRD J2) | analysis without a mapping computes slices only, no verdicts |

### 4.3 Device (CPU)

| Field | Type | Source | Unknown rule |
|---|---|---|---|
| *name* | String | L5X `Controller Name` [08 §3]; Siemens: not in block exports (`UNVERIFIED` where HW config would carry it) → user | default "cpu0" |
| *processor_type* | Fact<String> | L5X `ProcessorType` [08 §3]; Siemens: user/agent | informational |
| *safety_level* | Fact<String> | L5X `SafetyInfo SafetyLevel` (e.g. `SIL2/PLd`) [08 §3] | informational |
| *safety_info* | map | L5X `SafetyInfo` attributes (`SafetyLocked`, `SignatureRunModeProtect`, `ConfigureSafetyIOAlways`) [08 §3]; stored as provenance (FR-006) | — |
| *signatures* | list of Fact<String> | human-entered from safety printout; agent "first indication" (FR-005, FR-009) | never used for identity alone |
| *tasks* | list of Task | §4.5 | see §4.5 |
| *f_runtime_groups* | list of FRuntimeGroup | §4.4 | — |
| *units* | map SIK → Unit | §4.6 | — |
| *process_image_model* | Fact<enum> | default `scan-start-in / scan-end-out` (PRD L2) | default + reported |

### 4.4 F-runtime group (Siemens) / safety task (Rockwell)

| Field | Type | Source | Unknown rule |
|---|---|---|---|
| *id* | String | user or agent; Openness exposes `RuntimeGroups` [02 §1.4]. Not in block exports (`UNVERIFIED`) | — |
| *calling_task* | Fact<TaskId> | user/agent | Unknown → the group is its own task that may preempt and be preempted by every task (ANALYSIS_SPEC §a) |
| *main_block* | Fact<UnitSIK> | user/agent. The name `Main_Safety_RTG*` is a convention only [02 "Implications" 3] and MAY be used as an `inferred` suggestion that a person confirms | Unknown → every F-block not called by another F-block is a candidate root, each flagged |
| *cycle / F-monitoring time* | Fact<Duration> | Safety Administration (not in exports; `UNVERIFIED`) | informational only (no timing analysis, PRD L4) |
| *members* | set of UnitSIK | computed: units reachable from *main_block* in the call graph | — |
| *group_signature* | Fact<String> | human-entered / agent | informational |
| Rockwell | | `Task Class="Safety"`, `Program Class="Safety"` [08 §3] | — |

### 4.5 Task

| Field | Type | Source | Unknown rule |
|---|---|---|---|
| *id* | String | Siemens: OB name; L5X: `Task Name` [08 §3] | — |
| *kind* | Fact<enum program-cycle \| cyclic \| event \| startup \| error \| safety \| continuous \| periodic> | L5X `Task Type="PERIODIC"` observed [02 §2.2]; other L5X types `UNVERIFIED`. Siemens OB kind attribute not observed in research (`UNVERIFIED`) → user or inferred | Unknown → treated as cyclic, may preempt and be preempted by every other task |
| *priority* | Fact<Int> | Siemens OB priority attribute: `UNVERIFIED`; L5X priority attribute: `UNVERIFIED` | Recorded only. v1 never uses priorities to prune dependence (ANALYSIS_SPEC §a) |
| *period* | Fact<Duration> | L5X `Rate` [02 §2.2] (unit `UNVERIFIED`, assumed ms); Siemens cyclic-interrupt time: `UNVERIFIED` | informational |
| *roots* | list of UnitSIK | Siemens: the OB; L5X: scheduled programs (task→program element `UNVERIFIED`) | L5X unknown → every program is assumed to be scheduled in every task (sound over-approximation, reported) |
| *class* | enum safety \| standard | L5X `Class` [08 §3]; Siemens: task that calls an F-runtime group main block | — |
| *restart_only* | bool | startup OBs | startup tasks feed *restart* edges only (ANALYSIS_SPEC §b) |

### 4.6 Unit (POU or data unit)

| Field | Type | Source |
|---|---|---|
| *sik* | StableId | §9 |
| *kind* | enum OB \| FB \| FC \| FUNCTION \| PROGRAM \| ROUTINE \| AOI \| GLOBAL_DB \| INSTANCE_DB \| UDT \| TAG_TABLE | SimaticML `SW.Blocks.OB/FB/FC/GlobalDB/InstanceDB`, `SW.Types.PlcStruct`, `SW.Tags.PlcTagTable` [08 §1.1]; SD `FUNCTION_BLOCK` [08 §2] (other SD keywords `UNVERIFIED`); L5X `Program`, `Routine`, `AddOnInstructionDefinition`, `DataTypes`, `Tags` [08 §3] |
| *name* | Name | `Name` attribute; SD block name; L5X `Name` |
| *namespace* | Fact<String> | SimaticML `Namespace` [08 §1.1] |
| *number* | Fact<Int> | SimaticML `Number`; SD `S7_BlockNumber` [08 §2] |
| *language* | enum LAD \| FBD \| SCL \| STL \| GRAPH \| RLL \| ST \| L5X_FBD \| SFC \| MIXED \| DATA | `ProgrammingLanguage` [08 §1.1]; SD `S7_PreferredLanguage` + per-network `S7_Language`; L5X `Routine Type` |
| *safety_class* | enum safety \| standard + reason | `ProgrammingLanguage` `F_LAD`/`F_FBD` [08 §1.4]; SD `S7_Safety := "TRUE"` [08 §2]; L5X `Class="Safety"` / `TargetClass="Safety"` [08 §3]; membership of an F-runtime group or safety task |
| *protection* | enum none \| know-how-protected \| source-protected \| write-protected | SimaticML `IsKnowHowProtected` [08 §1.1]; L5X `EncodedData` [08 §3]. SD excludes KHP blocks [02 §1.3] |
| *interface* | Interface | §4.7 |
| *body* | Body? | §4.10–4.12; absent for data units and protected units |
| *attributes* | map AttrName → RawValue + AttrClass | every other attribute, kept raw (e.g. `MemoryLayout`, `SetENOAutomatically`, `IsIECCheckEnabled`, `HeaderVersion`, `S7_Optimized`) |
| *title, comment* | MultilingualText | presentation |
| *provenance* | SourceRef | §8 |

**Attribute classes.** Each known vendor attribute is classified in a versioned table as `semantic` (changes behaviour or safety status, e.g. `ProgrammingLanguage`, `SetENOAutomatically`), `presentation` (e.g. `HeaderVersion`, `AutoNumber`), or `unknown`.
- **IR-08.** An attribute not in the table has class `unknown`. A change of an `unknown` attribute MUST be reported as a change (category *attribute*, ANALYSIS_SPEC §f). Unknown attributes are never silently ignored.

### 4.7 Declarations (variables)

An *Interface* is an ordered list of *Sections*; each section holds *Declarations*. Siemens sections: `Input`, `Output`, `InOut`, `Static`, `Temp`, `Constant`, `Return`, plus `None` inside system types [08 §1.5]. SD sections: `VAR`, `VAR_TEMP`, `VAR CONSTANT`, `VAR RETAIN` observed [08 §2]; `VAR_INPUT`/`VAR_OUTPUT`/`VAR_IN_OUT` are expected from IEC ST but not observed in SD samples (`UNVERIFIED`). L5X: controller tags, program tags, AOI `Parameters` and `LocalTags` [08 §3].

| Field | Type | Source | Unknown rule |
|---|---|---|---|
| *sik* | StableId | §9 | — |
| *name* | Name segment | `Member Name` [08 §1.5]; SD declaration; L5X `Tag Name` | — |
| *scope* | enum input \| output \| inout \| static \| temp \| constant \| return \| global_tag \| db_member \| controller_tag \| program_tag \| aoi_param \| aoi_local | section / container | — |
| *type* | TypeRef | `Datatype` (+ `Version` for system types) [08 §1.5]; L5X DataType attribute name `UNVERIFIED` | unresolved type → *opaque type* (all members overlap, §5) |
| *address* | Fact<AbsAddress> | tag-table address (element name `UNVERIFIED`); L5X module I/O path such as `Local:1:I.Pt00Data` [08 §3] | none = symbolic only |
| *retentive* | Fact<bool> | `Remanence` attribute (values `UNVERIFIED`) [08 §1.5]; SD `VAR RETAIN` [08 §2]; L5X: tags retentive by default (`UNVERIFIED`, research/03 §1.3) | Unknown → treated as retentive for state edges (both cases get next-scan edges; only labelling differs) |
| *start_value* | Fact<Literal> | `StartValue` [08 §1.5]; SD initialiser | absent = type default (default table per type, `UNVERIFIED` vendor defaults; a change absent→present is reported) |
| *safety_class* | enum safety \| standard \| unknown + reason | owning unit is F (F-DB, F-block local); L5X `Tag Class="Safety"` [08 §3]; F-I/O (user/agent); `IsFailsafeCompliant` on UDTs [08 §1.1] is a type property, not a variable class | unknown → standard for boundary computation, flagged |
| *hmi_exposure* | {readable: Fact<bool>, writable: Fact<bool>} | Siemens `Accessibility` member attribute observed [08 §1.5], semantics `UNVERIFIED`; SD `S7_Access`, `S7_Visibility`, `S7_Setpoint` pragmas observed [08 §2], semantics `UNVERIFIED`; the attribute names "ExternalAccessible/ExternalVisible/ExternalWritable" are **not observed** (`UNVERIFIED`); user-provided list (FR-031) | Unknown → tri-state *unknown*; ANALYSIS_SPEC §a.6 |
| *io_binding* | Fact<IoBinding> | `{direction: in\|out, area, address or module path, is_f_io: Fact<bool>, f_channel: Fact<String>}` | F-I/O identification in Siemens exports is `UNVERIFIED` → user/agent |
| *alias_of* | Fact<LocationPath> | L5X alias tags (attribute name `UNVERIFIED`); Siemens `AT` overlays (SD does not support `AT` [02 §1.3]; SimaticML encoding `UNVERIFIED`) | alias present but unresolved → overlaps everything in its container (§5) |
| *constant* | bool | `Constant` section; `VAR CONSTANT` | — |
| *comment* | MultilingualText | presentation | — |
| *vendor_attrs* | map | everything else, with attribute class (IR-08) | — |

### 4.8 Types

```
Type = Elementary { name: String, kind: bool|int|uint|real|time|date|string|char|byte|word|other, bits: Fact<Int> }
     | Struct     { fields: ordered list of (Name, Type) }          // UDT, PlcStruct, inline STRUCT, L5X UDT
     | Array      { dims: list of (lo: Int, hi: Int), elem: Type }
     | FbInstance { fb: UnitSIK }                                    // user FB / AOI instance
     | SysInstance{ catalogue_id: String, version: Fact<String>, members: ordered list of (Name, Dir, Type) }
     | Pointer    { kind: any|variant|pointer|ref_to|unknown }       // names UNVERIFIED for Siemens encoding
     | Opaque     { reason }
```

- System types (`TON_TIME`, `TOF_TIME`, `R_TRIG`, `ESTOP1`, `FDBACK`…) appear as `Datatype` with optional `Version` and optional nested `Sections` [08 §1.2, §1.5]. **IR-09.** When nested sections are present, the parser MUST use them as the member list. When absent, it MUST use the catalogue member list. If the catalogue has none (`UNVERIFIED` entry), member names are collected from uses in the program (`#inst.ERROR` [08 §1.5]) and wiring (§7.2), and the type is marked *member-list-incomplete*.
- Struct field order is kept (it matters for absolute layout in non-optimised blocks; `MemoryLayout` [08 §1.1]).
- **SysInstance `catalogue_id` (`lp-analysis/6`, ADR-0057).** For a declared system type the value is `<catalogue entry id>:<TYPE NAME>` with the name in upper case (`siemens.ctu:CTU_INT`, `siemens.ton:TON_TIME`), the pattern of `PureCall` ids (`siemens.convert:INT_TO_REAL`). One catalogue entry covers a family of sized types, so the name keeps a width change visible in `unit.sem` and the diff. Consumers that need the entry use `lp_ir::sys_entry_id` (the part before the first `:`); graph ops keep the bare entry id. An id without `:` (older IR, other vendors) is the entry id itself.
- **IR-10.** Elementary type names are stored as written (`Bool`, `DInt`, `Time`…) and mapped to *kind* through a versioned table. An unknown type name maps to kind `other`; it never fails the parse.

### 4.9 Instances and the instance tree

An *Instance* binds an FB/AOI/system-instruction type to storage.

| Field | Meaning | Source |
|---|---|---|
| *storage* | single-instance DB (`Instance Scope="GlobalVariable"`), multi-instance static member (`Instance Scope="LocalVariable"`), parameter instance (`UNVERIFIED` encoding), L5X tag of AOI/timer type | `CallInfo/Instance`, `Part/Instance` [08 §1.2]; SD `#inst.FB(…)` [08 §2]; L5X instruction operand |
| *type* | FbInstance or SysInstance | Interface member `Datatype` |
| *call_sites* | list of op IDs | computed |

The **instance tree** is computed per task: root = task root unit; children = instances called from a unit's body, keyed by storage path. **IR-11.**
- One instance storage MAY be called several times in one scan (research/08 §1.2: the same instance DB called twice in one network). Each call is a separate call op sharing one storage.
- Call-graph cycles (recursion) are not expected in IEC 61131-3 code. If one is found, the strongly connected component is analysed context-insensitively and a warning is reported.

### 4.10 Bodies

```
Body = GraphBody { networks: ordered list of Network }   // LAD, FBD, F_LAD, F_FBD, RLL, L5X FBD, SD LAD/FBD
     | TextBody  { text: String, tokens: TokenMap, ast: Ast }   // SCL, ST, SD SCL
     | MixedBody { networks: ordered list of Network }    // each network GraphBody or TextBody
     | OpaqueBody{ reason, operand_set: Fact<set of LocationPath> } // STL, GRAPH, SFC, protected, parse failure
```

**Network:** *ordinal* (1-based in document order of `SW.Blocks.CompileUnit` / SD `NETWORK` / L5X rung number or sheet number), *language*, *labels* (declared labels), *content* (graph or text), *title/comment* (presentation), *provenance*, *empty* flag (`<NetworkSource />` [08 §1.2]).

L5X RLL: one Network per `Rung`; the IR ordinal is the 1-based position in `RLLContent`, and the vendor `Number` is kept in provenance (`Rung` can lack `Number` in the exploded layout [08 §3]). L5X ST: one TextBody per routine, rebuilt from `STContent/Line` in `Number` order. L5X FBD: one Network per `Sheet`.

### 4.11 Graph body (L2)

```
Node = Operand  { uid: VendorKey, access: Access }          // SimaticML Access; L5X IRef/ORef/rung operand; SD argument
     | Instr    { uid, vendor_name, version: Fact<String>, template_values: map, negated_pins: set,
                  instance: Access?, disabled_eno: bool, automatic_typed: set }   // Part, L5X mnemonic/Block/Function
     | Call     { uid, callee_name, block_type, instance: Access?, params: list of (name, section, type) }
     | Rail     { uid }                                     // Powerrail
     | Label    { uid, name }
Pin   = (node uid, pin name)                               // NameCon UId Name
Wire  = { uid, driver: Endpoint, sinks: ordered list of Endpoint }
Endpoint = Powerrail | IdentCon(operand uid) | NameCon(node uid, pin) | OpenCon(uid)
Access = { scope: LocalVariable|GlobalVariable|LiteralConstant|TypedConstant|LocalConstant|GlobalConstant|Label|Call|other,
           path: list of Segment, constant: Literal? }
Segment = Field(Name) | Index(list of IndexExpr)          // Component AccessModifier="Array" with nested Access [08 §1.2]
```

- **IR-12.** In SimaticML the first child of `Wire` is the driver and the rest are sinks [08 §1.2]. A pin with more than one driving wire is not observed; if it occurs the network is opaque with diagnostic `multi-driver-pin` (semantics `UNVERIFIED`).
- **IR-13.** Each `Access` is its own node. The same variable can appear as several operand nodes (research/08 Excerpt A: `#faults_clear` has three UIds). Variable identity is the resolved location (§5), never the UId.
- **IR-14.** UIds MUST be unique per network. Duplicates (seen in a synthetic file, research/08 edge case 8) are a blocking diagnostic for that network ("fail closed").

### 4.12 Text body (SCL/ST)

- SimaticML SCL is a token stream; text is rebuilt exactly by concatenating `Token Text`, `Blank Num` spaces, `NewLine Num` newlines, access paths, constants and comments (research/08 §1.3, Excerpt B). Missing `Num` means 1 (V19, research/08 edge case 18).
- **IR-15.** The rebuilt text is parsed by the same SCL/ST front end used for SD SCL and L5X ST. The *TokenMap* records, for every character range of the rebuilt text, the originating XML element UId. Every AST node therefore has both a line/column and a UId range.
- The AST covers: assignment, IF/ELSIF/ELSE, CASE, FOR, WHILE, REPEAT, EXIT, CONTINUE, RETURN, GOTO/labels (SCL has labels and jumps, research/03 §4), FB calls with `:=`/`=>` parameter binding, function calls, built-in instructions (`Instruction` + `NamelessParameter`, e.g. `INT_TO_REAL` [08 §1.3]), and expressions. The exact SCL grammar is taken from IEC ST plus observed samples; the Siemens SCL reference was not read (`UNVERIFIED` for full coverage). Constructs outside the grammar make the **statement** opaque (§6.10), not the whole unit.

## 5. Locations (memory model)

All analysis works on **abstract locations**.

```
Location = Root × list of Sel
Root = Tag(device, name)                 // global PLC tag / L5X controller tag
     | Db(device, db name)               // global DB or single-instance DB
     | Inst(instance path)               // instance-sensitive mode
     | InstT(fb type)                    // context-insensitive mode: all instances of one FB merged
     | Local(unit, context, name)        // temps, FC params, L5X program tags
     | Abs(device, area, bit_offset, bit_width)   // absolute addresses (%I, %Q, %M, DB absolute); encoding UNVERIFIED
     | Pseudo(kind, key)                 // FIOStatus(module), ExtWriter, Undef(task), Top
Sel  = Field(name) | Elem(int …) | AnyElem | Bit(int) | Whole
```

- **IR-16. Overlap.** Two locations overlap if their roots overlap and their selector paths are compatible. Selectors are compared pairwise: the same `Field`; `Elem` with equal indices; `AnyElem` with any `Elem`/`AnyElem`; a prefix overlaps every extension of it. `Abs` roots overlap by bit-range intersection. `Pseudo(Top)` overlaps every location.
- **IR-17. Precision rules.**
  - Struct/UDT/DB members are field-sensitive.
  - A constant array index gives `Elem(i)`. A non-constant index gives `AnyElem` and is marked *widened (variable index)* (PRD L5).
  - L5X bit-of-word (`Tag.BIT_Logic[1].0` [08 §3]) gives `Bit(0)`.
  - A symbolic location with a known absolute address (tag-table tag, non-optimised DB) also overlaps the matching `Abs` range. When the address of a symbolic location is unknown, absolute accesses to its area overlap all symbolic locations of that area, as a widening.
  - `AT` overlays and L5X aliases: if resolved, alias = same location; if unresolved, the alias overlaps the whole container.
  - Pointer, `ANY`, `VARIANT`, `REF_TO` targets that are not compile-time constants resolve to `Pseudo(Top)` (widened, PRD L5). Constant pointer targets MAY be resolved precisely when the literal syntax is confirmed (`UNVERIFIED` for Siemens pointer literals).
- **Persistent vs transient.** A location is *persistent* unless its root is `Local` with scope `temp` (or an FC `input`/`output` copy). Persistent locations keep their value across scans and get next-scan edges (ANALYSIS_SPEC §b).

## 6. Normalized operations (L3)

### 6.1 Expressions

Expressions are hash-consed DAGs (research/03 §A.1):

```
Expr = Const(Literal) | Read(Location) | Unary(op, Expr) | Binary(op, Expr, Expr)
     | Nary(op ∈ {and, or, xor, add, mul}, multiset of Expr)   // commutative ops store operands sorted by canonical hash
     | Ite(Expr, Expr, Expr) | Cmp(op, Expr, Expr)
     | PureCall(catalogue_id, ordered args)                      // side-effect-free built-ins, e.g. type conversion
     | Opaque(reason, set of Expr)                               // value depends on all listed inputs, unknown function
```

- **IR-18.** `Nary` is used only for operators that the catalogue marks commutative **and** associative over the operand type. Integer `add`/`mul` with overflow are treated as commutative (operand order does not change the wrapped result) but not re-associated (`UNVERIFIED` overflow semantics; re-association could change intermediate overflow). Floating-point `add`/`mul` are never `Nary`.

### 6.2 Op kinds

Every op has: *id* (§9), *kind*, *guard* (an `Expr`, default `Const(TRUE)`), *order_class* (§6.11), *provenance*, *widening* (list of reasons, empty when precise).

| Op | Fields | Defines (may/must) | Uses |
|---|---|---|---|
| *Assign* | target: Location, value: Expr | target: must if guard ≡ TRUE and target is concrete, else may | guard, value, (target if may) |
| *SetReset* | target, set: Expr, reset: Expr, dominance: set\|reset\|unknown | target (may) | set, reset, target (previous value) |
| *Edge* | kind: rising\|falling, input: Expr, mem: Location, out: Location? or Expr-result | mem (may), out | input, mem |
| *Stateful* | catalogue_id, version, instance: Location, in_bind: map pin→Expr, out_bind: map pin→Location | instance (whole, may), out targets | all in pins, instance (whole), clock if catalogue says timed |
| *Call* | callee: UnitSIK, instance: Location?, in_bind, inout_bind, out_bind, en: Expr | out targets, inout actuals, MOD(callee) | in actuals, inout actuals, en, REF(callee) |
| *Jump* | cond: Expr, target: LabelRef, negate: bool | — (control) | cond |
| *JumpList* | index: Expr, targets: list of LabelRef | — | index |
| *Return* | cond: Expr | — (control) | cond |
| *ZoneBegin/ZoneEnd* | kind: mcr\|afi-like\|tnd, cond | — (control) | cond |
| *Opaque* | reason, reads: set of Location, writes: set of Location, state: Location | writes (may), state | reads, state |

- **Must vs may.** Only a *must*-define kills earlier definitions in reaching-definitions analysis. Everything guarded, partial (array `AnyElem`, `Top`) or order-ambiguous is a *may*-define. A *may*-define also implicitly uses the previous value of its target ("keep" semantics), because the location keeps its old value when the op does not write.

### 6.3 Guarded assignment and power flow

LAD/FBD/RLL power flow becomes guards (research/03 §A.2). In a rung, the guard of a coil is the Boolean expression of the power reaching its `in` pin. For a plain coil (`Coil`, `OTE`), the coil writes in both cases: `target := guard`. It is therefore an *Assign* with value = guard and guard = TRUE (a must-define when the network order is known, §6.11).

### 6.4 Set/reset with dominance

- Single set or reset coils (`SCoil`, `RCoil`, `OTL`, `OTU`) become `Assign{target, value: TRUE|FALSE, guard: power}`, a may-define (research/08 "Tricky cases").
- Flip-flop boxes (`Sr`, `Rs`, SD `S_SR`) become one *SetReset* op. `dominance` comes from the catalogue. The observed pin names (`Sr`: `s`, `r1`; `Rs`: `r`, `s1` [08 §1.2]) suggest that the pin with the suffix `1` dominates (`Sr` reset-dominant, `Rs` set-dominant). This reading is **UNVERIFIED** against Siemens documentation (research/08 "Tricky cases"). Until it is verified, the catalogue entry carries `dominance: unknown`, which has no effect on slicing (all three inputs are uses either way) and blocks equivalence proofs (ANALYSIS_SPEC §f).
- Two separate coils on one operand in one network (research/08 Excerpt A: `RCoil` and `SCoil` on `#faults_clear`) remain two ops. Their relative order is governed by §6.11.

### 6.5 Edge detection

All edge forms (`PContact`, `NContact`, `PBox`, `NBox`, SD `P_Contact`, `R_TRIG`/`F_TRIG` instances, L5X `ONS`/`OSR`/`OSF`) become *Edge* ops with an **explicit memory location** (`bit` pin, instance, or storage bit) that is both read and written (research/08 "Tricky cases", research/03 §1.5). The memory is persistent, so the op carries a next-scan self-dependence (ANALYSIS_SPEC §b).

### 6.6 Stateful instructions

Timers, counters and safety instructions are *Stateful* ops on an **instance location** (`#inst`, instance DB, L5X timer tag). Output pins are modelled as members of the instance (`#inst.Q`, `#inst.ET`, `#inst.ERROR`), because programs read them later through the instance (research/08 §1.5). Timer ops also read a pseudo-input *clock* (time is environment input, research/03 §1.6). Pin directions and per-pin dependence come from `INSTRUCTION_SEMANTICS.md`; the conservative default is "every output member depends on every input pin and on the whole instance state".

### 6.7 Calls and parameter binding

- Bindings come from `NameCon` pins on `Call` nodes (pin name = parameter name, `Parameter Name Section` [08 §1.2]), SCL `:=` (input/inout) and `=>` (output), SD named arguments, and L5X AOI operand order (AOI parameter order: `UNVERIFIED` attribute for direction).
- **IR-19. Parameter-passing model (conservative).** Siemens and Rockwell pass-by-value / by-reference rules are `UNVERIFIED` in research. LPIR therefore records every binding as *copy-in/copy-out* **plus** a *may-alias* between formal and actual. The alias is exact substitution in instance-sensitive mode and a may-alias set in context-insensitive mode (ANALYSIS_SPEC §d). Treating a by-value parameter as possibly by-reference adds dependences; it never removes one.
- For FB instances, Input/Output/InOut/Static members live in the instance location. An input that is not supplied at a call keeps its previous value (a persistent read). A supplied input is a may-define of `inst.param` guarded by `en`.
- Unconnected pins (`OpenCon`) are recorded as "not supplied".

### 6.8 EN/ENO

- **IR-20.** A box whose `en` pin is wired gets guard = power at `en`. An output pin of the box writes its target only when the guard is true (may-define), unless the catalogue says the instruction writes outputs even when disabled (`UNVERIFIED` per instruction; default: may-define).
- ENO is an output Boolean: `eno = en ∧ ok`, where *ok* is an `Opaque` Boolean of the instruction's inputs (run-time error status, semantics `UNVERIFIED`). `DisabledENO="true"` [08 §1.2] means ENO is not propagated; the IR sets `eno = en` and records the attribute as `semantic`. `SetENOAutomatically` [08 §1.1] is a unit attribute of class `semantic`.

### 6.9 Jumps, labels, return, zones

- Jumps (`Jump`, `JmpList`, SD `JumpCoil`/`I_JumpCoil`/`JumpList`, L5X `JMP`/`LBL`) and labels (`Labels/LabelDeclaration`, `Access Scope="Label"` [08 §1.2], SD `Label()`) become *Jump*/*JumpList*/*Label* ops. The body's control-flow graph (CFG) has one block per network (or per statement for text bodies), with jump edges added.
- Return (`ReturnCoil()`, SCL `RETURN`, L5X `RET`) ends the body.
- L5X `MCR`, `AFI` and `TND` "change rung semantics and must be modelled, not dropped" (research/08 "Tricky cases"). Their exact Logix semantics are `UNVERIFIED`; LPIR models them as *Zone* ops whose condition becomes a control parent of every op in the zone, with every coil in the zone a may-define.

### 6.10 Opaque ops and units

An *Opaque* op replaces anything not modelled. Reasons: `unknown-instruction`, `know-how-protected`, `source-protected`, `stl`, `graph`, `sfc`, `l5x-fbd-unsupported`, `parse-failure`, `unsupported-statement`, `sd-graphical-provisional`, `provisional-version`, `pointer-target`.

- **IR-21. Opaque effects.**
  - *reads* = all input/inout pins + every location the body textually accesses (the *operand set*, when visible) + `Top` when the body is invisible.
  - *writes* = all output/inout pins + operand set (when visible) + `Top` when invisible.
  - *state* = a fresh persistent pseudo-location for the instance (or unit).
  - The operand set is used for STL/GRAPH/SFC bodies whose operands are visible even when the semantics are not modelled (PRD FR-013). Indirect addressing inside them adds `Top`.
  - Know-how-protected bodies are invisible. The default is `Top` reads and writes, unless the user confirms an "interface-only" assumption, which is recorded in the evidence (ANALYSIS_SPEC §d).
- Each opaque op carries *content_status*: `visible` (a change in its body is detectable) or `invisible` (it is not; ANALYSIS_SPEC §g).

### 6.11 Order classes within a network

FlgNet stores no coordinates and no explicit order. Whether TIA evaluates independent sub-graphs in `Parts` document order is **UNVERIFIED** (research/08 §1.8, open question 1).

- **IR-22.** Ops in different networks are ordered by network order, with jumps (assumption *A-ORD*, ANALYSIS_SPEC §a). Ops in one SCL/ST body are ordered by statement order.
- **IR-23.** Inside one graph network, two ops are *ordered* only if one consumes a value the other produces through wires (a wire path). Otherwise they are *unordered*. Unordered ops MUST NOT kill each other's definitions. A read and a write of the same location by unordered ops get a dependence edge labelled "same or next scan" (ANALYSIS_SPEC §b). The `Parts` document order is stored as a hint (*doc_order*) and used only for presentation and to detect possible order changes in the diff.
- L5X neutral text is evaluated left to right within a rung, and branch legs top to bottom (`UNVERIFIED`; empirical grammar only [08 §3]). IR-23 applies to branch legs as well until confirmed.

### 6.12 Lowering SCL/ST to ops

Each statement becomes ops in a CFG:
- `x := e` → *Assign*;
- IF/CASE → branch blocks; the guard of each op is the path condition from its enclosing branches (kept as a control parent, not inlined, so the dependence graph has explicit control edges);
- loops → CFG back edges; loop-carried dependences come from reaching definitions over the CFG;
- FB call → *Call*; `R_TRIG`/`TON`-typed instance calls → *Edge*/*Stateful* through the catalogue;
- GOTO → *Jump*;
- unsupported statements → *Opaque* (statement-level).

## 7. Folding graph bodies into ops

### 7.1 Algorithm (per network)

1. **Index** nodes by UId (IR-14), and resolve every `Access` to a Location through the unit interface and global symbol tables (§5).
2. **Pin directions.** For each Instr/Call pin, the direction comes from, in this order: (a) the catalogue entry (if the entry's pin list is `observed` or `verified`), (b) the callee interface (user FB/FC `Sections`), (c) nested `Sections` of the system type (IR-09), (d) wiring topology: a `NameCon` that is the first child of a `Wire` is an output; one that is a sink is an input. If none applies, the pin is *direction-unknown*: treated as both input and output.
3. **Power expressions.** Compute, for every input pin, the Boolean expression of the value arriving at it: `Powerrail` → TRUE; `IdentCon` → `Read(location)`; `NameCon` output pin of node *n* → the output expression of *n*; `OpenCon` → not supplied. Fan-out wires give the same expression to all sinks (research/08 §1.2).
4. **Node semantics.** Apply the catalogue's per-node rule (for example `Contact`: `out = in ∧ operand`; `Negated Name="operand"` → `in ∧ ¬operand`; `A`: `in1 ∧ … ∧ inN` with N from `TemplateValue Name="Card"` [08 §1.2]). `Negated Name="out"` negates the output; `Negated` on an input pin negates that input.
5. **Emit ops** for every node with an effect: coils, set/reset, edges (memory updates), stateful instructions, calls, boxes with output pins wired to operands, jumps. Pure nodes (`Contact`, `A`, `O`, `Not`, compare boxes) emit no op; they appear inside expressions.
6. **Order:** derive the wire-induced partial order (IR-23).
7. **Cycles:** a wire cycle inside one network (e.g. a L5X `FeedbackWire` [08 §3]) is broken at the feedback edge, which becomes a read of the previous value (next-scan) of an implicit persistent location `FB(network, wire)`. An undeclared cycle in FlgNet is a blocking diagnostic (opaque network).

Coil chaining through `out` (research/08 edge case 13: `Coil36.out → Coil37.in`) gives both coils the same guard.

### 7.2 Worked example (research/08 Excerpt A, F_FBD)

Folding yields these ops (locations abbreviated):

| Op | Kind | Fields |
|---|---|---|
| o1 | Edge falling | input `"estop_clear"`, mem `#last_estop_clear`, out → e1 |
| o2 | Assign | target `#faults_clear`, value FALSE, guard e1 (from `RCoil`) |
| o3 | Edge rising | input `"reset"`, mem `#last_reset`, out → e2 |
| o4 | Assign | target `#faults_clear`, value TRUE, guard e2 (from `SCoil`) |
| o5 | Assign | target `"DataFromSafety".running`, value `"DataToSafety".run ∧ #faults_clear` |
| o6 | Assign | target `"interlock"`, value `"DataToSafety".run ∧ #faults_clear` (coil chain) |

Order: o1 < o2 and o3 < o4 (wire paths). The pairs {o2, o4} and {o2/o4, o5/o6} are **unordered** (IR-23), because `#faults_clear` is connected to them through separate `Access` nodes, not wires. This matches the open question in research/08 §1.8.

## 8. Source provenance

```
SourceRef = {
  artefact_sha256,            // L0 artefact
  path,                       // relative path, for display
  format,
  unit: UnitSIK,
  network_ordinal: Int?,      // 1-based
  vendor_key: Uid(Int) | Rung(Int?) | FbdId(String) | Line(Int) | None,
  xpath: String?,             // canonical element path, e.g. /Document/SW.Blocks.FB/ObjectList/SW.Blocks.CompileUnit[3]/…/Part[@UId='33']
  span: { line, col, end_line, end_col }?,   // 1-based; in the rebuilt text for SCL, in the file for SD/L5X
  xml_line: Int?              // line of the element start tag in the original file (line-tracking reader)
}
```

- **IR-24.** Every L1, L2 and L3 element MUST carry at least one SourceRef. A derived element (an op produced from several nodes) carries the list of all contributing SourceRefs, sorted canonically.
- XPaths use element names and positional indices among same-named siblings, plus `@UId` where it exists. They are presentation and are not part of semantic hashes.
- Line and column count Unicode scalar values, after the BOM is removed; a BOM does not shift columns.

## 9. Identity and stable IDs

Two kinds of identifiers are used.

### 9.1 Stable identity keys (SIK): for matching across versions

| Element | SIK | Notes |
|---|---|---|
| Device | `dev:<name>` | |
| Unit | `dev:<d>/unit:<namespace>::<name>` (Siemens); `dev:<d>/prog:<P>/routine:<R>`, `dev:<d>/aoi:<A>`, `dev:<d>/udt:<T>` (L5X) | the unit kind is an attribute, not part of the key, so that an FC→FB change is detected as a kind change of one unit |
| Declaration | unit SIK + `/var:` + segment path | tag-table tags: `dev:<d>/tag:<name>` (the table name is an attribute, so moving a tag between tables is not a semantic change) |
| Type | `dev:<d>/type:<name>`; namespaced (SCL/SD `NAMESPACE`): `dev:<d>/type:<ns-escaped>::<name>` | namespaced form added 2026-12-16 (lp-ir D-20); `<ns>` escaped per IR-27 like unit keys. Name lookup inside a namespace: lp-lower L-17 (vendor rules `UNVERIFIED`) |
| Task | `dev:<d>/task:<name>` | |
| F-runtime group | `dev:<d>/rtg:<id>` | |

- **IR-25.** SIKs MUST NOT contain vendor UIds, `ID`s, block numbers or ordinals. Block numbers MAY be used as a secondary hint for rename detection.
- **IR-26.** Networks, rungs, statements and ops have **no SIK**. They are matched by the diff algorithm (alignment, content hash, then similarity; ANALYSIS_SPEC §f). This is deliberate: inserting a network renumbers `ID`s and ordinals (research/08 §1.7). UIds are used only as hints, because UId stability was observed in one round trip only (medium confidence, research/08 Confidence).

### 9.2 Node IDs (NID): for references inside one snapshot

A NID is a structured tuple, serialised as a string:

```
NID = unit SIK  "/n" network_ordinal  "/" local_key
local_key = "u" UId                    (graph node with UId)
          | "r" rung_index "." element_index     (L5X neutral text, SD rung element)
          | "s" stmt_path                (SCL/ST: AST path, e.g. s3.1.2)
          | "o" op_index                 (L3 op: index in the network's canonical op order)
```

- **IR-27.** NIDs are deterministic functions of the snapshot content. Their total order is lexicographic over the tuple, with numeric components compared numerically. All sets of NIDs in outputs are sorted by this order.
- Textual escaping: segment strings are percent-encoded for `/`, `%`, `"` and control characters.

## 10. Canonical serialisation

LPIR is serialised as canonical JSON.

- **IR-28. Base.** UTF-8, no BOM. The JSON Canonicalization Scheme (RFC 8785) is used for object-key order and string escaping (the rules used here were checked against the RFC text in ADR-0005, 2026-12-15). To avoid floating-point formatting issues, **no JSON floating-point numbers appear**: integers within ±2^53−1 are JSON integers; all other numbers are strings in the forms below.
- **IR-29. Ordering.**
  - Objects: keys sorted (RFC 8785).
  - Sets (units, declarations of a global table, diagnostics, SourceRef lists, `Nary` operands, label sets): sorted by canonical key (SIK, NID or operand hash).
  - Sequences whose order is semantic (struct fields, interface members within a section, networks, statements, function arguments, array dimensions) keep source order.
  - Wires: sorted by (driver endpoint, sorted sinks); wire UIds and wire order are not semantic (FR-032).
  - `Parts` order: kept only as the *doc_order* hint (presentation class).
- **IR-30. Literals.**
  - Booleans: `true`/`false` (from `TRUE`, `1` on BOOL, L5X `HIGH`/`LOW` [08 §3]: `HIGH` → true, `LOW` → false, `UNVERIFIED` mapping).
  - Integers: decimal string of the value plus the declared type; radix (`16#FF`) is presentation.
  - REAL/LREAL: the IEEE 754 binary32/binary64 bit pattern of the correctly rounded (round-half-to-even) value, as a hex string, plus the type. The source spelling is presentation.
  - TIME/LTIME: the duration as an integer count of nanoseconds (string), plus the type; `T#500ms` and `T#0.5s` are equal. Vendor resolution and range limits are `UNVERIFIED`; an out-of-range literal is a diagnostic, not silently clamped.
  - Strings: the decoded value; quoting and escape style are presentation.
- **IR-31. Defaults.** A field absent in the source is serialised as absent, unless this spec defines a verified default for it. "Absent" and "present with the default value" are different values when the default is not verified; a change between them is reported (attribute category). This handles `ExportSetting` `WithDefaults` vs `None` (research/08 edge case 7) conservatively.
- **IR-32. Excluded from semantic form:** `DocumentInfo`, `Created`, `ExportSetting`, `InstalledProducts`, `ID`, UIds, XML whitespace and indentation, `Blank`/`NewLine` counts, comments, titles, `MultilingualText`, member comments (including those of the informative members `Initial_Call`/`Remanence` that changed in the sparkz round trip, research/08 §1.6), L5X `ExportDate`, `ExportOptions`, FBD `X`/`Y` coordinates, `SheetSize`/`SheetOrientation`, `TextBox`, `Use="Context"` objects (context, not target; research/08 edge case 21), literal radix and spelling, and the *doc_order* hint. They remain in the **presentation form**.

## 11. Hashing

- **IR-33.** All hashes are SHA-256. Semantic hashes over canonical bytes use domain separation:
  `H(kind, bytes) = SHA-256( "LPIR/1\x00" || kind || "\x00" || bytes )`.
  Storage and file hashes (the `artefact` row below, CAS object keys, files listed in an evidence-pack manifest) are plain SHA-256 of the bytes, without a prefix (ADR-0005 decision 4).
- Hash kinds:

| Hash | Input | Used for |
|---|---|---|
| `artefact` | raw file bytes (no domain prefix; plain SHA-256 so customers can recompute it with standard tools) | FR-001, FR-008, EP-02 |
| `snapshot` | sorted list of (path, artefact hash) | FR-008 |
| `op` | semantic form of one L3 op, with locations as SIKs | diff signature matching |
| `network.sem` | sorted multiset of op hashes + order relation + labels | noise-free equality (FR-032) |
| `network.pres` | presentation form | rendering cache |
| `unit.sem` | kind, semantic attributes, interface semantic form, ordered `network.sem` list | "unit changed?" (FR-040 reconciliation) |
| `project.sem` | Merkle root over sorted (SIK, `unit.sem`) plus tasks/RTGs | analysis manifest (F-039) |
| `analysis` | canonical analysis output (ANALYSIS_SPEC §j) | FR-042 |
| `record` | canonical change-record binding document; composition in ADR-0011 | approval binding, stale-approval check (FR-053, FR-054) |
| `audit.entry` | canonical audit-log entry including the previous `entry_hash`; composition in ADR-0010 | hash chain (FR-065) |
| `catalogue` | canonical instruction-catalogue content (version, spec reference, flags, entries sorted by id); composition in `crates/lp-catalog/README.md` | catalogue stamp in every output (FR-015, IR-35); added 2026-12-15 (additive, no `canon` bump) |
| `sf.register` | canonical safety-function register (`logicproof.sf-register/1`; field order, whitespace, null vs absent, list order and plain-name quoting normalised); composition in `crates/lp-safety/REGISTER_FORMAT.md` | register version in analysis outputs and the record hash; added 2026-12-16 (additive, no `canon` bump) |

- **IR-34.** Hashes never include wall-clock time, host names, absolute paths, user names or random values (NFR-010).
- Location references inside hashed content use SIKs (stable across versions), not NIDs, so that an unchanged op in a renumbered network hashes the same.

## 12. Versioning

- **IR-35.** Each snapshot records `lpir_schema` (the value of the document `schema` field, e.g. `lpir/1.0`, ADR-0005), `canon` (canonical-form version, e.g. `lpir-canon/1`), `catalogue` (instruction catalogue version, e.g. `2026.12.0`), `attr_table` (attribute-class table version), `hash_alg` (`sha256`, the same spelling as the manifest `alg` field in ADR-0005) and `analysis` (the lowering/analysis version, `lp_ir::ANALYSIS_VERSION`, e.g. `lp-analysis/4`; a lowering change can change `unit.sem` for the same input files). A store that keeps a derived snapshot keeps this list with its snapshot id (`lp-pipeline` `SnapshotMeta`, `logicproof.snapshot-meta/1`) and derives again when any of these versions, a component version or the snapshot id differs (`SnapshotMeta::reuse`; ADR-0036). As of 2026-12-16 no component reuses derived snapshots: the server stores snapshot ids and the analyzer derives both versions for every job.
- A change to canonical form, hash composition or normalisation rules increments `canon`. Hashes from different `canon` versions are never compared; a diff across `canon` versions re-derives both snapshots with one tool version (snapshots keep raw artefacts, so this is always possible).
- A change to a catalogue entry increments `catalogue` and creates a new rule-set version (FR-015). Records name the versions used (EP-13).
- Minor schema versions add optional fields only; readers ignore unknown fields only if they are marked `presentation`. A reader that meets an unknown `semantic` field fails closed.

## 13. Per-format mapping tables

### 13.1 SimaticML document and block level

| SimaticML (observed [08 §1.1]) | LPIR | Class |
|---|---|---|
| `Document` | Artefact root | — |
| `Engineering version` | *engineering_version* | presentation |
| `DocumentInfo/Created`, `ExportSetting`, `InstalledProducts/Product`, `OptionPackage` | provenance | presentation |
| `SW.Blocks.OB` / `FB` / `FC` | Unit kind OB / FB / FC (FC with `Return` section of non-Void type → also callable as function) | semantic |
| `SW.Blocks.GlobalDB` / `SW.Blocks.InstanceDB` | GLOBAL_DB / INSTANCE_DB (the attribute linking an instance DB to its FB is `UNVERIFIED`) | semantic |
| `SW.Types.PlcStruct` | UDT | semantic |
| `SW.Tags.PlcTagTable` | TAG_TABLE (inner tag element and address attribute names `UNVERIFIED`) | semantic |
| `AttributeList/Name`, `Number`, `Namespace` | name, number, namespace | semantic (number: hint) |
| `ProgrammingLanguage` (`LAD`, `FBD`, `SCL`, `STL`, `GRAPH`, `F_LAD`, `F_FBD`) | language + safety_class | semantic |
| `IsKnowHowProtected` | protection | semantic |
| `IsFailsafeCompliant` (UDT) | type attribute | semantic |
| `SetENOAutomatically`, `MemoryLayout`, `IsIECCheckEnabled` | attributes | semantic |
| `MemoryReserve`, `AutoNumber`, `HeaderVersion`, `UDABlockProperties`, `UDAEnableTagReadback` | attributes | presentation (`UNVERIFIED` that none affects behaviour; `MemoryReserve` and `UDA*` reviewed at GATE 2) |
| `ObjectList/MultilingualText CompositionName="Comment"\|"Title"` | comment/title | presentation |
| `SW.Blocks.CompileUnit CompositionName="CompileUnits"` | Network (ordinal = document position) | semantic |
| `CompileUnit/AttributeList/NetworkSource`, `ProgrammingLanguage` | network content, language | semantic |
| `ID` attributes | provenance only (IR-25) | presentation |

Compile-unit fragments without a `Document` root (research/08 edge case 6) are accepted with a warning, and the unit name is taken from the surrounding file.

### 13.2 SimaticML Interface

| SimaticML (observed [08 §1.5]) | LPIR |
|---|---|
| `Interface/Sections/Section Name="Input\|Output\|InOut\|Static\|Temp\|Constant\|Return"` | Section scope |
| `Section Name="None"` (nested, in system types) | SysInstance member list |
| `Member Name Datatype [Version]` | Declaration name, type (system type + version) |
| `Member Remanence` | *retentive* (value mapping `UNVERIFIED`) |
| `Member Accessibility` | raw *hmi_exposure* source (semantics `UNVERIFIED`) |
| `Member/AttributeList` | vendor_attrs (each classified, IR-08) |
| `Member/Comment` | presentation |
| `Member/StartValue` | *start_value* |
| nested `Member`/`Sections` inside a struct member | Struct fields |
| array `Datatype` text (bounds syntax `UNVERIFIED` beyond observed samples) | Array type |

### 13.3 SimaticML FlgNet (LAD, FBD, F_LAD, F_FBD)

| FlgNet (observed [08 §1.2]) | LPIR L2 | L3 effect |
|---|---|---|
| `NetworkSource/FlgNet` (`FlgNet/v3\|v4\|v5`) | GraphBody network | — |
| `<NetworkSource />` | empty network | none |
| `Labels/LabelDeclaration UId` + `Label Name` | Label node | *Label* op |
| `Parts/Access Scope UId` + `Symbol/Component Name` | Operand node | `Read`/target location |
| `Component AccessModifier="Array"` + nested `Access` (no UId) | `Index` segment | `Elem(i)` or `AnyElem` |
| `Access Scope="LiteralConstant"\|"TypedConstant"` + `Constant/ConstantType` + `ConstantValue` | constant operand | `Const` |
| `Access Scope="LocalConstant"\|"GlobalConstant"` | named constant | `Const` after resolution (unresolved → `Read` of a constant location) |
| `Access Scope="Label"` | label reference | jump target |
| `Parts/Part Name UId [Version] [DisabledENO]` | Instr node | catalogue lookup by `Name` (+`Version`) |
| `Part/TemplateValue Name Type` | template_values (`Card`, `SrcType`, `DestType`, `time_type`, `f_user_card`, `f_image_card`, `codedbool_type`) | `Card` sets arity; type templates set operand types; F templates kept as semantic attributes (meaning `UNVERIFIED`) |
| `Part/Negated Name` | negated_pins | negation in folding |
| `Part/Instance Scope UId/Component` | instance access (F-system instructions, timers) | *Stateful* instance |
| `Part/AutomaticTyped Name` | automatic_typed | type inference hint |
| `Parts/Call UId` + `CallInfo Name BlockType` + `Instance Scope` + `Parameter Name Section Type` | Call node | *Call* op |
| `Wires/Wire UId` | Wire | — |
| `Powerrail` | Rail endpoint | TRUE |
| `IdentCon UId` | operand endpoint | `Read`/target |
| `NameCon UId Name` | pin endpoint | pin binding |
| `OpenCon UId` | unconnected | "not supplied" |

### 13.4 SimaticML `Part Name` → catalogue

`Part Name` values observed [08 §1.2]: `Contact`, `Coil`, `SCoil`, `RCoil`, `A`, `O`, `Not`, `PContact`, `NContact`, `PBox`, `NBox`, `R_TRIG`, `Sr`, `Rs`, `TON`, `TOF`, `TP`, `CTU`, `Move`, `S_Move`, `Eq`, `Ne`, `Gt`, `Ge`, `Lt`, `Le`, `Add`, `Mul`, `Sin`, `Dec`, `Jump`, `JmpList`, `ESTOP1`, `FDBACK`, `ACK_GL`, `ACK_OP`, `TWO_H_EN`. Their catalogue entries are in `INSTRUCTION_SEMANTICS.md`. **IR-36.** Any other `Part Name` maps to the catalogue entry `unknown` (all outputs depend on all inputs plus fresh state; FR-014). It is never treated as identity or no-op.

### 13.5 SimaticML SCL token stream

| `StructuredText` element (observed [08 §1.3]) | Text rebuild | LPIR |
|---|---|---|
| `Token Text` | the text | token |
| `Blank [Num]` | `Num` spaces (default 1) | whitespace (presentation) |
| `NewLine [Num]` | `Num` newlines (default 1) | whitespace (presentation) |
| `Access Scope` + `Symbol/Component` (with UIds in SCL) | access path text, rendered with `#` for local scope and quotes for global names | identifier; resolves to a Location |
| `Access Scope="LiteralConstant"` + `Constant/ConstantValue` | value text | literal |
| `Access Scope="Call"` + `CallInfo`/`Instance`/`Parameter` | call text | *Call* |
| `Instruction` + `NamelessParameter` | built-in call text | `PureCall` or catalogue op |
| `LineComment/Text` (`Inserted="true"` possible) | `//` comment | presentation |
| `BooleanAttribute` | not rendered | vendor_attrs (class `unknown` until reviewed) |

Rendering rules for quoting and `#` prefixes follow the observed rebuild (`#Io := #Io + 1;`, research/08 Excerpt B). **IR-37.** The parser MUST check that rebuilding then re-tokenising gives the same token sequence; a mismatch is a blocking diagnostic for that network.

### 13.6 STL and GRAPH

STL was seen only in a synthetic fixture (`StatementList/StlStatement/StlToken Text` + `Access`, research/08 §1.3). GRAPH is `Graph/v4` (research/08 §1.1). Both become *OpaqueBody* with a visible operand set (IR-21, PRD FR-013). STL indirect addressing (register-based) adds `Top`; detecting it from tokens is `UNVERIFIED` and is therefore assumed whenever an STL body contains any token not in a reviewed allowlist.

### 13.7 SIMATIC SD (`.s7dcl` + `.s7res`)

| SD (observed [08 §2]) | LPIR |
|---|---|
| Header pragma block `{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "FBD"; S7_Version := "0.1" }` | unit attributes (`S7_Optimized`: semantic; `S7_Version`: format key) |
| `S7_Safety := "TRUE"` | safety_class = safety |
| `S7_BlockNumber`, `S7_Author`, `S7_Family`, `S7_IECCheck` | number; presentation; presentation; semantic attribute |
| `FUNCTION_BLOCK "name"` | Unit FB (other block keywords: `UNVERIFIED`) |
| `VAR`, `VAR_TEMP`, `VAR CONSTANT`, `VAR RETAIN` | sections static, temp, constant, static+retentive |
| member pragmas `S7_Setpoint`, `S7_Access`, `S7_MLC`, `S7_Visibility` | vendor_attrs; `S7_Access`/`S7_Visibility` feed *hmi_exposure* (semantics `UNVERIFIED`); `S7_MLC` → `.s7res` text id |
| network pragma `{ S7_Language := "FBD"; S7_NetworkTitle := "MLC_33t" }` | network language; title id |
| `NETWORK … END_NETWORK` | Network |
| `RUNG wire#powerrail` | LAD rung starting at the rail |
| `RUNG wire#wN` | LAD rung starting at junction wN |
| `wire#wN` inside a rung | named junction: the power at that point |
| `END_RUNG [wire#wN]` | rung end; the optional junction form joins the rung end into wN (`UNVERIFIED` meaning) |
| `RUNG #var` / bare `RUNG` | FBD rung (semantics of the rung argument `UNVERIFIED`) |
| instruction calls with `name := expr` (inputs) and `name => target` (outputs) | pin bindings; an empty actual (`ACK_NEC :=  ,`) or empty output (`et =>`) is "not supplied" |
| `{ S7_Templates := "time_type := Time" }` | template_values |
| `#inst.TP(pt := …, et => )` | *Stateful* on instance `#inst` |
| SCL network text | TextBody (SCL "in its original syntax", research/02 §1.3) |
| `.s7res` YAML `MultiLingualTexts:` → `- id:` + culture keys | MultilingualText (presentation); XML `<root />` variant tolerated (research/08 §2) |

- **IR-38. SD wires.** A wire may be referenced before the rung that defines it (research/08 §2). The parser builds the junction graph over the whole network first, then folds. A cycle among junctions is a blocking diagnostic.
- **IR-39. Provisional SD graphical semantics.** The meaning of `END_RUNG wire#wN` and of the FBD `RUNG #var` form is inferred from fixtures and a Siemens skill document, not from the SD specification (research/08 Confidence: low-medium). Until a differential test shows that the SD and SimaticML exports of the same blocks give the same `network.sem` hashes on our corpus, SD LAD/FBD networks are folded as *OpaqueBody* with a visible operand set (reason `sd-graphical-provisional`). SD SCL networks are parsed normally. *Amended 2026-12-16 (ADR-0030 condition 5):* networks that use only the constructs shown on the Siemens STEP 7 V21 help pages "Representation of LAD/FBD program code in SIMATIC SD format" (contacts, `Not()`, coils, `A`/`O`, `wire#` branches, the `TON` instance box; exact subset and URLs in `crates/lp-sd/DESIGN_NOTES.md` SD-19) are no longer inferred: they are translated into SimaticML `FlgNet` conventions and folded like SimaticML (network kind `folded`). Every other SD LAD/FBD network stays provisional as above; a differential test on own TIA export pairs (IQ-4) is still wanted to confirm the subset.

### 13.8 Rockwell L5X

| L5X (observed [08 §3]) | LPIR |
|---|---|
| `RSLogix5000Content SchemaRevision SoftwareRevision TargetType TargetName TargetClass ContainsContext ExportDate ExportOptions` | format keys; `TargetClass="Safety"` → safety; `ExportDate`/`ExportOptions` presentation |
| `Controller Use Name ProcessorType MajorRev MinorRev` | Device; `Use="Context"` objects are context, not compared (IR-32) |
| `SafetyInfo` (`SafetyLocked`, `SignatureRunModeProtect`, `ConfigureSafetyIOAlways`, `SafetyLevel`, `SafetySignature` where present) | Device.safety_info (provenance, FR-006) |
| `DataTypes` (`Class="User"`) | Types |
| `Modules` | I/O bindings (module structure `UNVERIFIED` beyond names) |
| `AddOnInstructionDefinitions/…` with `Parameters` (incl. `EnableIn`/`EnableOut`), `LocalTags`, `Routines`; attributes `Revision`, `Vendor`, `CreatedBy` | Unit AOI; parameter direction attribute `UNVERIFIED` → direction from use (§7.1 step 2), else unknown |
| `EncodedData EncodedType Name Revision Vendor SignatureID SignatureTimestamp EditedDate SoftwareRevision EncryptionConfig` + `SignatureHistory` + `Parameters` | AOI with protection = source-protected, OpaqueBody (invisible); base64 body never decoded (ground rule 6). Encoded content "mutates with each export" [02 §2.2], so it is excluded from hashes; `SignatureID` is kept as a semantic attribute (change ⇒ content change) |
| `Tags/Tag Name Class` | Declarations; `Class="Safety"` → safety_class |
| `Programs/Program Name MainRoutineName Class` | Unit PROGRAM; main routine = entry |
| `Routines/Routine Name Type="RLL\|ST\|FBD\|SFC"` | Unit ROUTINE with language |
| `RLLContent/Rung Number Type` + `Comment` + `Text` CDATA | Network; neutral text parsed by the rung grammar below |
| `STContent/Line Number` CDATA | TextBody lines |
| `FBDContent/Sheet Number` + `IRef`/`ORef` (`ID X Y Operand`), `Block Type ID Operand VisiblePins`, `Function Type`, `ICon`/`OCon Name`, `Wire FromID FromParam ToID ToParam`, `FeedbackWire`, `TextBox` | GraphBody; v1 folds it as *OpaqueBody* with a visible operand set (PRD §9.1: L5X FBD conservative) |
| `SFCContent` (`Step`, `Transition/Condition/STContent`, `Action Qualifier Preset Body/STContent`, `Stop`, `DirectedLink`) | OpaqueBody with a visible operand set (PRD §9.1) |
| `Tasks/Task Name Type Rate Class` | Task |
| l5xplode routine root with `SafetySignature`, `SafetySignatureTimestamp` | Unit attributes (provenance) |

**Neutral-text grammar** (empirical, research/08 §3):

```
rung     := element* ';'
element  := MNEMONIC '(' args ')' | '[' rung_seq (',' rung_seq)* ']'
args     := arg (',' arg)*        // empty args and '?' allowed; args may contain spaces;
                                 // parenthesis depth MUST be tracked (CPT expressions)
```

Series elements are AND-ed into the power; branch legs are OR-ed; output instructions (`OTE`, `OTL`, `OTU`, timers…) inside a leg receive the power of that leg. Mnemonics map through the catalogue (`INSTRUCTION_SEMANTICS.md` §3.12); AOI calls by name map to *Call*.

## 14. Well-formedness invariants and failure policy

An IR snapshot is well-formed if:
1. every element has a SourceRef (IR-24);
2. every Location resolves to a declaration or is explicitly `Pseudo`/`Abs` with a reason;
3. every pin has at most one driver (IR-12);
4. UIds are unique per network (IR-14);
5. every op's widening list is non-empty if and only if the op used a conservative rule;
6. every unit is either modelled or opaque with a reason; no unit is missing (NFR-040).

**IR-40.** Violations are blocking diagnostics. A blocking diagnostic makes the smallest enclosing element opaque (statement → network → unit), never the whole snapshot, and is listed in the coverage report (FR-017).

## 15. Open questions (to close before freezing LPIR 1.0)

| # | Question | How to close |
|---|---|---|
| IQ-1 | FlgNet evaluation order of unordered sub-graphs (IR-23) | test export with two coils on one operand in both visual orders (research/08 open question 1) |
| IQ-2 | SimaticML encodings for: OB kind/priority, tag-table tags and addresses, instance-DB → FB link, absolute addresses and `:P` peripheral access, pointer/ANY/VARIANT literals, HMI access flags | read the XSDs shipped with TIA once legal question L-29 allows it, or inspect our own authored exports |
| IQ-3 | `Remanence`, `Accessibility`, `S7_Access`, `S7_Visibility`, `S7_Setpoint` value sets and meaning | own authored exports + STEP 7 help |
| IQ-4 | SD graphical semantics (`END_RUNG wire#wN`, `RUNG #var`) | differential test SD vs SimaticML (IR-39); documented subset answered by the Siemens pages (lp-sd SD-19), own export pair still open |
| IQ-5 | L5X: task→program scheduling element, AOI parameter direction attribute, tag DataType attribute, alias attribute, case rules | Rockwell 1756-RM014 (manual review, research/09 blocked list) |
| IQ-6 | Parameter passing (by value / by reference) per vendor and type (IR-19) | Siemens and Rockwell manuals |
| IQ-7 | KHP SimaticML export shape (interface only expected) | own authored export (research/08 open question 3) |
| IQ-8 | RFC 8785 details for the canonical form (IR-28) | Answered for key order, whitespace, numbers and escaping by ADR-0005 (RFC read 2026-12-15); re-check any remaining detail before freezing `lpir-canon/1` |

## 16. Sources

All research files were read on 2026-12-15. Primary sources and access dates are listed in those files.
- `docs/research/08-format-samples.md`: every element and attribute name marked [08 …].
- `docs/research/02-plc-formats.md`: SimaticML/SD scope, KHP export behaviour, L5X safety markers, Openness `RuntimeGroups`.
- `docs/research/03-analysis-techniques.md`: IR design recommendations (§A), semantics pitfalls (§1).
- `docs/product/02-PRD.md`: FR-001–FR-042, NFR-010/040, §9 limitations.
