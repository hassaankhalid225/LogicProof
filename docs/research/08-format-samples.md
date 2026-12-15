# 08: Public format samples: what real exports look like (Phase 0 research)

Date: 2026-12-15. Author: research agent E. Status: research, not legal advice.
This study uses public sample files. They were stored and analysed outside the repo in a session scratchpad and never executed. No sample file has been copied into this repository. Short excerpts (under 25 lines each) come only from Apache-2.0 or MIT samples, with attribution.

Related: `02-plc-formats.md` (format documentation), `03-analysis-techniques.md` (dataflow and slicing), `05-oss-and-corpus.md` (licences and corpus rules).

---

## Summary

- **Collected:** 38 public GitHub sources, 117 files:
  - 71 complete SimaticML documents plus 7 compile-unit fragments, covering TIA V15, V15.1 and V16 to V21;
  - 12 `.s7dcl` and 4 `.s7res` files (SIMATIC SD);
  - 10 L5X files plus 1 exploded l5xplode routine;
  - 4 PLCopen XML files;
  - 3 TwinCAT `.TcPOU` files.

  **Safety content is present in every vendor family:**
  - 25 SimaticML files hold `F_LAD`/`F_FBD` code (153 compile units in all).
  - One SD file is a safety FB (`S7_Safety := "TRUE"`).
  - Four L5X files carry `Class="Safety"` programs or tasks, two of them native exports.
  - One exploded routine carries a `SafetySignature`.
- **SimaticML LAD and FBD share one encoding:** a graph called FlgNet. It has three element kinds:
  - `Access` nodes are operands;
  - `Part` and `Call` nodes are instructions and block calls;
  - `Wire` elements are hyperedges. The first child of a `Wire` is the source and the other children are sinks.

  Pins are named, through `NameCon Name="…"`. The graph has no coordinates. Network-local `UId`s start at 21 in all 169 native networks we checked. One V21 TIA export → import → re-export left the network XML byte-identical, so UIds look stable across that round trip.
- **SCL is a lossless token stream, not plain text.** It is built from `Token`, `Blank`, `NewLine`, `Access`, `LineComment` and similar elements. Text can be rebuilt exactly.
- **Namespace versions are cleanly keyed by TIA version.** This corrects `02-plc-formats.md`:
  - `FlgNet/v5` already appears at **V19 and V20**, not only V21.
  - V17 uses `Interface/v5`, not v4.
- **F-blocks are marked only by `ProgrammingLanguage` `F_LAD`/`F_FBD`,** at block level and compile-unit level. No F-signature appears in any SimaticML sample.
- **F-system instructions are not encoded like user FB calls:**
  - F-system instructions (`ESTOP1`, `FDBACK`, `ACK_GL`, `TWO_H_EN`…) appear as a `Part` with an `Instance` and a `Version`.
  - User FBs appear as a `Call/CallInfo`.
- **SIMATIC SD is a readable, rung-oriented text format:**
  - LAD is written `RUNG wire#…` with named `wire#wN` joins. FBD is written `RUNG #var`/`RUNG`.
  - One third-party V21 fixture is a Siemens LSafe **F-FB exported to SD**. This is new evidence that SD can carry F code blocks; `02` only mentioned F-DB/F-UDT.
- **L5X ladder is one neutral-text string per rung,** for example `XIC(a)[XIC(b) ,XIO(c) ]OTE(d);`.
  - A 60-line tokenizer plus branch parser handled 359 of 360 sample rungs.
  - Safety is marked by `Class="Safety"` on Program, Task, Tag and AOI.
  - Source-protected AOIs keep their parameters and signature history visible and base64-encode the body (`EncodedData`).
- **PLCopen XML and TwinCAT `.TcPOU` keep ST as CDATA or xhtml text.**
  - PLCopen LD/FBD is a `localId`/`refLocalId` graph with coordinates.
  - TwinCAT has two graphical encodings: a legacy `NWL` XmlArchive, and a newer `LADDER` element whose model is a JSON string embedded in XML.
- **Recommendation:** one graph IR (operand nodes, instruction nodes with named pins, hyperedge wires) can absorb FlgNet, PLCopen LD/FBD, SD rungs, L5X rungs and L5X FBD. Equations are derived from the graph. Each node keeps a source key (file hash + unit + network + UId/ID + line).

## Method

1. **Read first:** `02`, `03` and `05`.
2. **Searched** the GitHub code-search API for distinctive strings: `Engineering version`, `FlgNet`, `F_LAD`, `S7_Safety`, `RSLogix5000Content`, `Class="Safety"`, `EncodedData`, `tc6_0201`, `TcPlcObject`.
   - `gh` and `api.github.com/repos` were refused (HTTP 403) in this environment.
   - Licences were read from raw `LICENSE*`/`COPYING` files at the same commit.
3. **Downloaded** raw files only, from `raw.githubusercontent.com` at a pinned commit SHA where possible. Each source went into its own folder. A `_MANIFEST.txt` recorded the HTTP code, size, path, repo and ref.
4. **Parsed** with throwaway scripts run as `python3 -I`. The XML loader refuses any file containing `<!DOCTYPE` or `<!ENTITY` before calling `xml.etree.ElementTree.fromstring`, so no DTDs or entities are processed. Nothing in the samples was executed.
5. **Scripts written:**
   - namespace and version survey;
   - FlgNet and StructuredText element census;
   - per-network dump;
   - SCL text rebuild;
   - UId statistics;
   - FlgNet→equation prototype;
   - L5X survey;
   - rung mnemonic tally;
   - rung tokenizer, branch parser and equation prototype, with a coverage test.
6. **Classified each file** as *native* (exported by TIA or Studio 5000), *generated* (written by a tool) or *synthetic* (hand-written fixture). Signs of a native SimaticML export:
   - UTF-8 BOM;
   - `Created` with 7-digit fractional seconds;
   - `DocumentInfo/InstalledProducts`;
   - UIds starting at 21;
   - sequential hex `ID`s.

   Signs of a native L5X export: `ExportDate` and `ExportOptions` present.
7. **Rule:** element and attribute names in this doc are quoted only from files we opened. Each is cited as `source:file:line`. Source short names are defined in the Sources section.

## Findings per format

### 1. SimaticML (TIA Portal Openness XML)

#### 1.1 Root, namespaces, versions

**Document skeleton** (jmeyer `Main_Safety_RTG1.xml`, L1–27):
- `<Document>`
- `<Engineering version="V16" />`
- `<DocumentInfo>`, containing:
  - `<Created>2021-09-16T19:23:48.2768921Z</Created>`
  - `<ExportSetting>WithDefaults</ExportSetting>`
  - `<InstalledProducts>`, with `Product` and `OptionPackage` children; the latter lists `STEP 7 Safety` `V16`.
- The block element.

`DocumentInfo` is optional; some generated files omit it.

**Block elements observed:**
- `SW.Blocks.FB`, `SW.Blocks.FC`, `SW.Blocks.OB`;
- `SW.Blocks.GlobalDB`, `SW.Blocks.InstanceDB` (factory-x, generated);
- `SW.Types.PlcStruct`;
- `SW.Tags.PlcTagTable` (jmeyer `tags0.xml`).

**Block layout:**
- `AttributeList` holds `Interface` and scalar attributes. Those observed are:
  - `Name`, `Number`, `Namespace`;
  - `ProgrammingLanguage`, `MemoryLayout`, `MemoryReserve`;
  - `IsIECCheckEnabled`, `SetENOAutomatically`, `AutoNumber`;
  - `HeaderVersion`, `UDABlockProperties`, `UDAEnableTagReadback`;
  - `IsKnowHowProtected ReadOnly="true"` (factory-x, L49; value `false`);
  - `IsFailsafeCompliant` (practicalseries UDT; value `false`).
- `ObjectList` holds:
  - `MultilingualText CompositionName="Comment"|"Title"` → `ObjectList/MultilingualTextItem/AttributeList/Culture,Text`;
  - one `SW.Blocks.CompileUnit CompositionName="CompileUnits"` per network.
- Each compile unit has `AttributeList/NetworkSource` + `ProgrammingLanguage`, and its own Comment/Title.

**Namespace URI vs TIA version,** as observed (the prefix `http://www.siemens.com/automation/Openness/SW/` is left out below):

| `Engineering version` | Interface | NetworkSource | Sources (native unless noted) |
|---|---|---|---|
| V15 | `Interface/v3` | (DB only) | factory-x (generated) |
| V15.1 | `Interface/v3` | `FlgNet/v3`, `StructuredText/v2`, `Graph/v4` | chenquan (mixed provenance) |
| V16 | `Interface/v4` | `FlgNet/v4` | jmeyer, practicalseries |
| V17 | `Interface/v5` | `FlgNet/v4`, `StructuredText/v3` | eliasrhoden, marzetouna |
| V18 | `Interface/v5` | `FlgNet/v4`, `StructuredText/v3` | ebolak, cjmore66 |
| V19 | `Interface/v5` | `FlgNet/v5`, `StructuredText/v4` | Siemens snippets, alon211, deluale, dmitrykarpuk |
| V20 | `Interface/v5` | `FlgNet/v5`, `StructuredText/v4` (v3 only in dlevine-HVAC, generated) | hadefuwa, sawascwoolf |
| V21 | `Interface/v5` | `FlgNet/v5`, `StructuredText/v4`, `StatementList/v5` (synthetic only) | sparkz, heilingbrunner (synthetic) |

**Corrections to `02-plc-formats.md` §1.3 table:**
- V17 is `Interface/v5` (02 says v4).
- V20 is `FlgNet/v5` (02 says v4, from a third-party doc).
- `FlgNet/v5` already appears at V19 in four independent native sources.

**Parser rules that follow:**
- Key on the namespace URI, not on `Engineering version`.
- Accept unknown future versions with a warning.

**Formatting differs by version.** V≤V19 writes the inner `NetworkSource` XML de-indented on the same line as `<NetworkSource>` (jmeyer L74; Siemens Block_1 L35). V20/V21 indent it (sparkz MwInc L101). Whitespace must not matter.

#### 1.2 LAD/FBD: `FlgNet`

Both LAD and FBD compile units contain `NetworkSource/FlgNet` with `Parts` and `Wires`; the only difference is `ProgrammingLanguage`. Optional `Labels/LabelDeclaration UId/Label Name` precede `Parts` (ebolak nokButtonQUE L213–217). Empty networks are written `<NetworkSource />` (deluale F_Estop_FB L186, L478).

**Operands: `Access`**
- Attributes are `Scope` and `UId`. Scopes observed:
  - `LocalVariable`, `GlobalVariable`;
  - `LiteralConstant`, `TypedConstant`, `LocalConstant`, `GlobalConstant`;
  - `Label` (jump target, ebolak L130–141);
  - `Call` (in SCL).
- A symbol is `Symbol/Component Name=…`, one `Component` per path segment.
- Array index: `Component AccessModifier="Array"` containing a nested `Access` with no `UId` (sparkz MwLadSet L110–118, index `DInt` `700`).
- Literal: `Constant/ConstantType` + `ConstantValue`.
- One `Component` can contain a dot: `Component Name="Safety.DataFromStandard"` (alon211 Main_Safety_RTG1 L181–185, a namespaced DB). Global names contain spaces (`"Estop button 0"`, same file L395). **Never build paths by splitting on dots.**

**Instructions: `Part`**
- Attributes: `Name`, `UId`, optional `Version`, optional `DisabledENO="true"` (ebolak L259 `Move`; practicalseries OB00030 L662).
- Child elements:
  - `TemplateValue Name Type`;
  - `Negated Name="…"` (pin negation);
  - `Instance Scope UId/Component` (for system FBs);
  - `AutomaticTyped Name` (practicalseries L662–664).
- `Part Name` values observed:
  - bit logic: `Contact`, `Coil`, `SCoil`, `RCoil`, `A`, `O`, `Not`;
  - edges: `PContact`, `NContact`, `PBox`, `NBox`, `R_TRIG`;
  - flip-flops: `Sr`, `Rs`;
  - timers and counters: `TON`, `TOF`, `TP`, `CTU`;
  - move and compare: `Move`, `S_Move`, `Eq`, `Ne`, `Gt`, `Ge`, `Lt`, `Le`;
  - arithmetic: `Add`, `Mul`, `Sin`, `Dec`;
  - jumps: `Jump`, `JmpList`;
  - F-system: `ESTOP1`, `FDBACK`, `ACK_GL`, `ACK_OP`, `TWO_H_EN`.
- `TemplateValue` names observed:
  - `Card` (`Type="Cardinality"`, number of inputs of `A`/`O`);
  - `SrcType`, `DestType`, `time_type`;
  - `f_user_card`, `f_image_card`, `codedbool_type`.
- Pin names observed:

  | Part | Pins |
  |---|---|
  | Contact / Coil | `in`, `operand`, `out` |
  | Most boxes | `en` |
  | Edge boxes | `bit` |
  | `A`/`O` | `in1`..`inN` |
  | `Sr` | `s`, `r1`, `q` (hadefuwa 20) |
  | `Rs` | `r`, `s1`, `q` (hadefuwa 20) |
  | `TON`/`TOF` (V18+) | `IN`, `PT`, `Q`, `ET` |
  | `TON`/`TOF` (chenquan V15.1) | lower-case `pt`, `q` |
  | `Move` | `out1` |
  | `JmpList` | `dest0`..`dest3` |
  | `R_TRIG` | `CLK`, `Q` |

**Wires: `Wire UId`**
- Children are endpoints. The first is the driver and the rest are sinks; fan-out is common (jmeyer Main_Safety_RTG1 L139–196).
- Endpoint kinds:
  - `Powerrail` (left rail);
  - `IdentCon UId` (an `Access`);
  - `NameCon UId Name` (a pin of a Part/Call);
  - `OpenCon UId` (unconnected pin; jmeyer statics L117; alon211 L370–401).

**Block calls: `Call UId`**
- `CallInfo Name BlockType` contains `Instance Scope UId/Component` and `Parameter Name Section Type`. Example: alon211 SafetyZone1Actuators L354–366 calls `Safety.DrvSafeSinaSTlg30`, `BlockType="FB"`, with a `LocalVariable` instance `instDrive1`. Its parameters run from `ack`/`Input` to `controlWord`/`Output`.
- Instance types:
  - `Scope="GlobalVariable"` means a single-instance DB. jmeyer statics Main_Safety_RTG1 L90–97 calls `MyCounter` with `MyCounter_DB0`, and the same instance DB is called twice in one network.
  - `LocalVariable` means a multi-instance.

**F-system instructions use `Part`, not `Call`.** alon211 SafetyZone1Actuators L173–179 has `Part Name="FDBACK" Version="1.5"` with `Instance Scope="LocalVariable"` → `instContactor`, plus `TemplateValue` `f_user_card`/`f_image_card`. The interface declares it as `Member Name="instContactor" Datatype="FDBACK" Version="1.5"` (L83). Likewise `ESTOP1` `Version="1.6"` (deluale F_Estop_FB L12).

#### 1.3 SCL: `StructuredText`

- **A token stream,** not text. Child elements observed:
  - `Token Text`, `Blank Num`, `NewLine Num`;
  - `Access` (same shape as FlgNet);
  - `LineComment/Text`, with an optional `Inserted="true"` (chenquan SCL L98);
  - `Constant/ConstantValue`.
- **Calls** are `Access Scope="Call"` with `CallInfo`/`Instance`/`Parameter`. Built-in calls use `Instruction` and `NamelessParameter` (chenquan L110–121, `INT_TO_REAL`, `StructuredText/v2`). `BooleanAttribute` also occurs.
- **Version quirks:**
  - V19 omits `Num` on single blanks and newlines (Siemens Block_1 L37, L45). V21 writes `Num="1"` (sparkz MwInc L102–103).
  - In SCL, `Symbol`, `Component`, `Constant` and `ConstantValue` also carry `UId`s (sparkz MwInc L104–106). FlgNet `Component`s do not (sparkz MwLadSet L103–106).
  - UId numbering has gaps, e.g. 36→38 and 49→51 in MwInc, and 24→26 in Siemens Block_1.
- **Text rebuild:** concatenating `Token Text`, `Blank Num` spaces, newlines, access paths and comments reproduced the source exactly. For example, sparkz MwInc rebuilds to `#Io := #Io + 1;` and `#Done := TRUE;`.
- **STL:** `StatementList/StlStatement/StlToken Text` + `Access` was seen only in a synthetic V21 fixture (heilingbrunner boxes.xml L96–105). No native STL export was found.

#### 1.4 F-block marking

- `ProgrammingLanguage` is `F_LAD` or `F_FBD` on the block (jmeyer L57; alon211 L109) and on each compile unit. Across samples: 103 `F_LAD` and 50 `F_FBD` occurrences.
- Version and provenance clues:
  - The STEP 7 Safety option package appears in `InstalledProducts`.
  - F-system FB members carry a `Version` attribute.
  - UDTs have `IsFailsafeCompliant`.
- **No collective or block F-signature appears in any SimaticML sample.** This is consistent with `02` §1, which says signatures come from the Openness `SafetySignatureProvider`, not from export files.

#### 1.5 Interfaces and multi-instances

- **Sections:** `Interface/Sections/Section Name="Input|Output|InOut|Static|Temp|Constant|Return"` → `Member Name Datatype [Version] [Remanence] [Accessibility]` with optional `AttributeList`, `Comment` and `StartValue`.
- **System types** (`TOF_TIME`, `R_TRIG`) may embed their own nested `Sections`:
  - hadefuwa 09 L106–118 embeds `Section Name="None"`;
  - sparkz R_TRIG_LAD L83–97 embeds Input and Output sections.
- In other exports such members have no nested sections (alon211). The parser must accept both forms.
- **Multi-instance use:** a `Part` or `Call` whose `Instance Scope="LocalVariable"` names a Static member. Its outputs are read later as `#inst.Q`-style multi-`Component` paths. Example from alon211 CU 3C: `#instContactor.ERROR OR #instDrive1.status.safetyFault OR …`.

#### 1.6 Comments and titles

- `MultilingualText` with `CompositionName="Comment"` or `"Title"` appears on the block and on each `CompileUnit`. Text is per `Culture` (e.g. `en-US`, `de-DE`).
- Member comments live in the `Interface`.
- The sparkz round trip changed only `DocumentInfo` and the comments of the informative members `Initial_Call`/`Remanence` (sparkz block-import-readback README). **Exclude both from semantic hashes.**

#### 1.7 `UId` and `ID` stability

- **`UId` is network-local:** 169 of 172 compile units start at 21. The three that start at 1 are synthetic (tentypcic). Values are unique within a network in native files; heilingbrunner boxes.xml (synthetic) has duplicates 41/42.
- **`ID` is block-wide and sequential hex** (`3`, `8`, `D`… in jmeyer L72, L222, L306). Inserting a network renumbers everything after it. **Never use `ID` as an identity key.**
- **Proposed identity:** (block namespace+name, compile-unit ordinal, UId). Use a structural hash of the network as a fallback, for matching moved networks.

#### 1.8 What dataflow equations need

From FlgNet:
1. Map `UId` → node (Access, Part or Call).
2. For each `Wire`, connect the driver endpoint to each sink.
3. Use per-Part semantics:
   - pin direction;
   - Boolean function;
   - memory pins (`bit` on edge boxes, `operand` on S/R coils);
   - `Negated` pins.
4. Resolve operand paths through the block `Interface` and global DB/UDT/tag tables, for types and Safety-ness.

The equation prototype (`flg2eq.py`) handled Contact, Coil, SCoil, RCoil, A, O, PBox, NBox, Sr, Rs, Calls and instances in the jmeyer, chenquan and alon211 networks. See the worked examples below.

**Open: evaluation order of independent sub-graphs in one network.** FlgNet stores no coordinates and no explicit order. When two coils write the same operand (RCoil and SCoil on `#faults_clear` in jmeyer CU 3), document order of `Parts` is the only available hint. **UNVERIFIED** whether TIA's execution order equals `Parts` order. This needs a test export.

### 2. SIMATIC SD (`.s7dcl` + `.s7res`)

- **Header pragma block, then declarations.** Observed:
  - `{ S7_Optimized := "TRUE"; S7_PreferredLanguage := "FBD"; S7_Version := "0.1" }`, then `FUNCTION_BLOCK "…"` (chamoswor timers.s7dcl L1–6);
  - var sections `VAR`, `VAR_TEMP`, `VAR CONSTANT` (lad-wiring-comparison L7–15) and `VAR RETAIN` (counters L7);
  - member pragmas `S7_Setpoint` (timers L8), `S7_Access`, `S7_MLC`, `S7_Visibility`.
- **Networks:** a pragma `{ S7_Language := "FBD"; S7_NetworkTitle := "MLC_33t" }`, then `NETWORK … END_NETWORK` (timers L24–36).
  - Title and comment values are keys into the `.s7res` YAML: `MultiLingualTexts:` → `- id: MLC_33t` / `en-US: 'TP: Generate pulse'` (timers.s7res L1–3).
- **Rungs:**
  - LAD: `RUNG wire#powerrail` or `RUNG wire#w1`.
  - FBD: `RUNG #T1` or a bare `RUNG`.
  - Both end with `END_RUNG`, optionally `END_RUNG wire#wN`.

  A wire can be referenced before the rung that defines it, so rung order is not topological (lsafe-estop L169–217). Siemens' own skill doc gives the same rule: `RUNG wire#` → LAD; `RUNG 1` or `RUNG "DB.var"` → FBD; no `RUNG` → SCL (siemens-tia-ai-extensions simatic-sd SKILL.md).
- **Instruction names differ from SimaticML,** so the IR needs a per-format mapping table:

  | Kind | SD names observed | Where |
  |---|---|---|
  | Contacts and coils | `Contact`, `I_Contact` (negated contact), `Coil`, `Not()` | |
  | Edge | `P_Contact(operand :=, bit :=)` | |
  | Logic boxes | `A(in2 := …)`, `O(…)` | |
  | Flip-flop | `S_SR(operand, r1 := …)` | |
  | Timer coils | `TP_Coil`, `TON_Coil`, `RT_Coil`, `PT_Coil` | |
  | Program control | `Label()`, `JumpCoil()`, `I_JumpCoil()`, `JumpList`, `Switch`, `ReturnCoil()` | program-control L7–13 |
  | IEC timer instance | `#IEC_Timer_0_Instance.TP(pt := …, et => )` with `{ S7_Templates := "time_type := Time" }` | lad-wiring-comparison L43–48 |
- **Safety:**
  - lsafe-estop.s7dcl L1–11 has `S7_Author := "SIEMENS"`, `S7_Family := "LSafe"`, `S7_IECCheck := "TRUE"` and **`S7_Safety := "TRUE"`**.
  - Its `ESTOP1` call carries `{ f_user_card := "1"; f_image_card := "0" }` (L151–167).
  - SafetyController.s7dcl also has `S7_Safety` and `S7_BlockNumber`.
  - Both are third-party fixtures. Whether they are verbatim TIA exports is **UNVERIFIED**; the repo's provenance README returned 404.
- **Edge cases:**
  - Wayan's "native-readback" `.s7res` files are 11 bytes: a BOM + `<root />`, i.e. XML, not YAML.
  - Czarnak's `sample.s7res` is hand-written in a different layout.
  - Parsers must tolerate both.

### 3. Rockwell L5X

- **Root `RSLogix5000Content`.** Attributes observed:
  - `SchemaRevision="1.0"`, `SoftwareRevision` (`34.01`, `35.01`, `37.00`…);
  - `TargetType` (`Controller`, `Program`, `AddOnInstructionDefinition`), `TargetName`;
  - `TargetClass="Safety"` (reh3376 SafetyProgram L2);
  - `ContainsContext`, `ExportDate`;
  - `ExportOptions`, e.g. `"References NoRawData L5KData DecoratedData Context Dependencies ForceProtectedEncoding AllProjDocTrans"`.

  reh3376 `complete_with_modules.l5x` has no `ExportOptions`; it is tool-derived, not a Studio 5000 export.
- **`Controller`:**
  - `Use="Target"|"Context"`, `Name`, `ProcessorType` (`1756-L85E`, `5069-L330ERMS2`), `MajorRev`, `MinorRev` (hutcheb L3).
  - Children observed: `RedundancyInfo`, `Security`, `SafetyInfo`, `DataTypes`, `Modules`, `AddOnInstructionDefinitions`, `Tags`, `Programs`, `Tasks`, `CST`, `WallClockTime`, `Trends`, `DataLogs`, `TimeSynchronize`, `EthernetPorts`.
- **Programs and routines:** `Program Name … MainRoutineName … Class="Safety"|"Standard"` → `Tags`, `Routines/Routine Name Type="RLL"|"ST"|"FBD"|"SFC"`.
  - Tasks carry `Class` too (fanno L5399 SafetyTask; rungstone L116).
  - Tags carry `Class="Safety"` (reh3376 L155). DataTypes use `Class="User"`.
- **AOIs (hutcheb L70–112):**
  - attributes `Revision`, `Vendor`, `CreatedBy`…;
  - children `Parameters` (incl. `EnableIn`/`EnableOut`), `LocalTags`, `Routines`.
- **RLL:** `RLLContent/Rung Number Type="N"` → optional `Comment` CDATA + `Text` CDATA (hutcheb L493–514).
- **ST:** `STContent/Line Number="0…"` CDATA, one element per source line (hutcheb L536–559).
- **FBD (hutcheb L459–491):** `FBDContent SheetSize SheetOrientation` → `Sheet Number` → elements:
  - `IRef`/`ORef` (`ID X Y Operand`);
  - `Block Type="BAND" ID Operand VisiblePins="In1 In2 In3 In4 Out"`;
  - `Function Type`;
  - `ICon`/`OCon Name`;
  - `Wire FromID [FromParam] ToID [ToParam]`;
  - `FeedbackWire` (fanno L2264);
  - `TextBox`.
- **SFC:** `SFCContent` → elements:
  - `Step InitialStep="true"`;
  - `Transition/Condition/STContent`;
  - `Action Qualifier` (`NonStored`, `PulseRisingEdge`…) with `Preset` and `Body/STContent` (fanno L4856–4871);
  - `Stop`, `DirectedLink FromID ToID` (hutcheb L515–534).
- **Safety marking:**
  - `Class="Safety"` on `Program`, `Task`, `Tag`, AOI definitions and `InputTag`/`OutputTag`.
  - `SafetyInfo` on `Controller` (fanno L8: `SafetyLocked`, `SignatureRunModeProtect`, `ConfigureSafetyIOAlways`, `SafetyLevel="SIL2/PLd"`; `SIL3/PLe` seen elsewhere).
  - `SafetySignatureExists` appears only in rungstone L4, which is **synthetic**; `02` §2 flagged this as possibly synthetic, and that is now confirmed by provenance clues (no `ExportDate`). `SafetySignature` on `SafetyInfo` appears only in tool-derived files. `SafetyTagMap` appears in a synthetic file.
  - In the l5xplode exploded layout, the routine root carries `SafetySignature="CB935655 - … - 0CA5AA32"` and `SafetySignatureTimestamp` (matteo `_200_RFID_Key.xml` L2), and rungs have no `Number`.
- **Source-protected AOI** (patrickjmcd ShiftRight L9–38):
  - `EncodedData EncodedType="AddOnInstructionDefinition" Name Revision Vendor SignatureID SignatureTimestamp EditedDate SoftwareRevision EncryptionConfig="7"`; atmassey's AOI has `"9"`.
  - `SignatureHistory` (L13–24) and `Parameters` (L25–37) stay in clear text, followed by a base64 body.
  - An XML comment precedes the root (L2).
- **Neutral-text rung grammar** (empirical, 360 rungs):
  - `rung := element* ';'`
  - `element := MNEMONIC '(' args ')' | '[' rung_seq (',' rung_seq)* ']'`
  - Branch legs are separated by `,` and are often followed by a space (`… ,XIC(Conv_Run) ]`).
  - 28 rungs have nested branches.
  - Argument forms:
    - empty args (`,,`) and `?` placeholders (`TON(?,?)`, fanno L4344);
    - args with spaces (`Equivalent - Active High` in rungstone L102 `DCS(…)`; PXRQ in fanno L1954);
    - `HIGH`/`LOW` keywords (fanno L4157);
    - module I/O paths `Local:1:I.Pt00Data`, `ENET_ECP103_A_0:3:O.Pt00.Data`;
    - bit-of-word `Milling_1_Safety.BIT_Logic[1].0`;
    - expressions with nested parentheses inside `CPT` (reh3376 module_io L123). This is the one tokenizer failure: argument splitting must track parenthesis depth.
  - Mnemonics observed:
    - bit and edge: `XIC`, `XIO`, `OTE`, `OTL`, `OTU`, `ONS`, `OSR`, `OSF`;
    - timers and counters: `TON`, `TOF`, `RTO`, `CTU`, `CTD`, `RES`;
    - move and copy: `MOV`, `MOVE`, `COP`, `CPT`;
    - compare: `EQU`, `EQ`, `NE`, `LT`, `GT`, `LE`, `GE`, `GEQ`, `GRT`, `LES`, `LEQ`, `LIM`, `LIMIT`, `MEQ`, `CMP`;
    - program control: `JSR`, `SBR`, `RET`, `JMP`, `LBL`, `MCR`, `TND`, `AFI`, `NOP`, `FOR`, `BRK`;
    - safety instructions: `ESTOP`, `RIN`, `DCS`, `LC`, `ROUT`, `CROUT`;
    - AOI calls by name.

### 4. PLCopen XML (TC6)

- **Namespaces:**
  - `http://www.plcopen.org/xml/tc6_0201` (Beremiz `first_steps/plc.xml` L2; esbmc);
  - `…/tc6_0200` (CODESYS V3.5 SP15 export, robin L2–3).

  CODESYS wraps POUs in `addData/data name="http://www.3s-software.com/plcopenxml/pou"` (robin L140–141).
- **ST:**
  - Beremiz: `<ST><xhtml:p><![CDATA[…]]></xhtml:p></ST>` (L67–68).
  - CODESYS: `<ST><xhtml xmlns="http://www.w3.org/1999/xhtml">` + raw text (robin L260–261).
- **LD:**
  - elements `leftPowerRail`, `contact`, `coil`, each with `localId`, `position`, `connectionPointIn/connection refLocalId` and `variable` (Beremiz L1157–1176).
  - Attributes `negated`, `storage` (`none`/`reset` observed) and `edge` (`none`/`rising` observed) appear in esbmc `edge_two_sinks.xml` L9–13.
  - `rightPowerRail` appears only in the hand-made esbmc files.
- **FBD:**
  - `block typeName instanceName` with `inputVariables`/`outputVariables/variable formalParameter`;
  - `inVariable`/`outVariable` with `expression`;
  - `connection refLocalId formalParameter` (Beremiz L149–178, L378).
- **SFC (Beremiz):** `step`, `transition` (with `condition/inline`), `actionBlock`, `selectionDivergence`, `jumpStep`.

### 5. TwinCAT `.TcPOU`

- **Root and declaration:** `TcPlcObject Version="1.1.0.1" [ProductVersion]` → `POU Name Id SpecialFunc` → `Declaration` CDATA (TcUnit FB_XmlControl L2–4).
- **Bodies:** `Implementation/ST` CDATA (L43–44). Additional `Method`, `Property` (`Get`/`Set`) and `Action` children each carry their own `Declaration` and `Implementation` (L46–50, L85–88).
- **Legacy graphical:** `Implementation/NWL/XmlArchive/Data/o t="NWLImplementationObject"` with `DefaultViewMode` `"Ld"` (xts-base L3080–3086) or `"Fbd"` (Beckhoff DemoStandCode L25). Object types observed include `NetworkList`, `BoxTreeBox`, `BoxTreeOperand`, `BoxTreeAssign`, `BoxTreeDemux` and `ILStatement`.
- **New ladder:** `Implementation/LADDER/XmlArchive/Data/o t="LadderImplementationObject"` → `<v n="ModelJson">"{ "$type": "LadderDataModel", "Networks": [ … ] }"`, plus a `TypeList` (xts-base L39–46, L2355–2366). The JSON is a quoted string inside XML. Strip the outer quotes, then parse with a JSON parser that has strict size limits.

## Worked examples

### Excerpt A: F_FBD network, SimaticML V16

Source: jmeyer `testdata/intro/.../Main_Safety_RTG1.xml` L128–150, Apache-2.0. Native export (STEP 7 Safety V16), `ProgrammingLanguage` `F_FBD` (L57), `FlgNet/v4` (L74).

```xml
    <Part Name="NBox" UId="31" />          <!-- falling edge box: pins in, bit, out -->
    <Part Name="RCoil" UId="32" />         <!-- reset coil: pins in, operand -->
    <Part Name="PBox" UId="33" />          <!-- rising edge box -->
    <Part Name="SCoil" UId="34" />         <!-- set coil -->
    <Part Name="A" UId="35">               <!-- AND, cardinality 2 -> in1,in2 -->
      <TemplateValue Name="Card" Type="Cardinality">2</TemplateValue>
    </Part>
    <Part Name="Coil" UId="36" />
    <Part Name="Coil" UId="37" />
  </Parts>
  <Wires>
    <Wire UId="38">                         <!-- driver first, then sink(s) -->
      <IdentCon UId="21" />                 <!-- Access 21 = "estop_clear" (global) -->
      <NameCon UId="31" Name="in" />
    </Wire>
    <Wire UId="39">
      <IdentCon UId="22" />                 <!-- Access 22 = #last_estop_clear (edge memory) -->
      <NameCon UId="31" Name="bit" />
    </Wire>
    <Wire UId="40">
      <NameCon UId="31" Name="out" />       <!-- pin-to-pin wire: NBox.out -> RCoil.in -->
      <NameCon UId="32" Name="in" />
    </Wire>
```

The Accesses for UIds 21–30 (L76–127) are:

| UId | Operand |
|---|---|
| 21 | `"estop_clear"` |
| 22 | `#last_estop_clear` |
| 23 | `#faults_clear` |
| 24 | `"reset"` |
| 25 | `#last_reset` |
| 26 | `#faults_clear` |
| 27 | `"DataToSafety".run` (two `Component`s) |
| 28 | `#faults_clear` |
| 29 | `"DataFromSafety".running` |
| 30 | `"interlock"` |

The rest of the wiring (L151–196): `PBox(in=24, bit=25).out → SCoil.in`, `SCoil.operand=26`, `A(in1=27, in2=28).out → Coil36.in`, `Coil36.operand=29`, `Coil36.out → Coil37.in`, `Coil37.operand=30`. XML comments in the excerpt are our annotations. Each `Access` is wired as a separate node, so the same operand (`#faults_clear`) appears three times with three UIds.

**Equations derived** (prototype output, path quoting corrected by hand):

```
nedge   := NOT "estop_clear" AND #last_estop_clear ;  #last_estop_clear := "estop_clear"   // NBox
IF nedge THEN #faults_clear := FALSE                                                     // RCoil
pedge   := "reset" AND NOT #last_reset ;              #last_reset := "reset"             // PBox
IF pedge THEN #faults_clear := TRUE                                                      // SCoil
"DataFromSafety".running := "DataToSafety".run AND #faults_clear                         // A -> Coil 36
"interlock"              := "DataToSafety".run AND #faults_clear                         // Coil 36.out -> Coil 37
```

**Dataflow slice for impact:** `"interlock"` and `"DataFromSafety".running` depend on `"DataToSafety".run` and on `#faults_clear`. `#faults_clear` in turn depends on `"estop_clear"`, `"reset"` and two edge memories. A change to any of these flags both safety outputs.

Caveat: execution order between the RCoil/SCoil pair and the AND read is **UNVERIFIED** (§1.8).

**Further checked networks (cited, not excerpted):**
- chenquan V15.1 `interface_io_contact_coil_fb.xml` L86–133, MIT: an `O` with `Card=2` and a `Contact` with `Negated Name="operand"`. Equation: `#Running := (#Start OR #Mem) AND NOT #Stop`.
- jmeyer `example1/Demo.xml` CU D: `A` with `Negated Name="out"`. Equation: `#stop := NOT(#scanners_ok AND #estop_clear)`.
- alon211 CU 3C, no licence, so cited only: `#safetyFault := #instContactor.ERROR OR #instDrive1.status.safetyFault OR #instDrive2.status.safetyFault`. It reads outputs of an F-system `Part` instance and of user FB multi-instances.

### Excerpt B: SCL token stream, SimaticML V21

Source: sparkz `fixtures/tag-usage/native-owned-v21/MwInc.xml` L101–124, Apache-2.0. The README says the bytes are TIA output kept unchanged.

```xml
<StructuredText xmlns="http://www.siemens.com/automation/Openness/SW/NetworkSource/StructuredText/v4">
  <NewLine Num="1" UId="21" />
  <Blank Num="1" UId="22" />
  <Access Scope="LocalVariable" UId="23">      <!-- #Io -->
    <Symbol UId="24">                          <!-- in SCL, Symbol/Component carry UIds -->
      <Component Name="Io" UId="25" />
    </Symbol>
  </Access>
  <Blank Num="1" UId="26" />
  <Token Text=":=" UId="27" />                 <!-- operators/keywords are Token Text -->
  <Blank Num="1" UId="28" />
  <Access Scope="LocalVariable" UId="29">
    <Symbol UId="30">
      <Component Name="Io" UId="31" />
    </Symbol>
  </Access>
  <Blank Num="1" UId="32" />
  <Token Text="+" UId="33" />
  <Blank Num="1" UId="34" />
  <Access Scope="LiteralConstant" UId="35">
    <Constant UId="36">
      <ConstantValue UId="38">1</ConstantValue> <!-- UId 37 skipped: gaps are normal -->
    </Constant>
  </Access>
```

(Indentation reduced; XML comments are our annotations.) Rebuilt text: `#Io := #Io + 1;` then `#Done := TRUE;`.

**Implication:** rebuild the text, then parse it with the SCL parser. Keep a token→UId map so diagnostics can point back to XML nodes.

### Excerpt C: SIMATIC SD LAD rungs

Source: chamoswor `scripts/fixtures/reference/lad-fbd-wiring/lad-wiring-comparison.s7dcl` L17–34, Apache-2.0.

```
    {
        S7_Language := "LAD";
    }
    NETWORK
        RUNG wire#powerrail            // rung starts at the left rail
            Contact( #temp_var )
            wire#w1                    // named junction: later rungs can start here
            I_Contact( #temp_var )     // negated contact (SimaticML: Contact + Negated)
            Not()
            Coil( #temp_var )
        END_RUNG
        RUNG wire#w1                   // parallel branch from junction w1
            P_Contact(
                operand := #temp_var,
                bit := #temp_var       // edge memory, as in SimaticML PContact
            )
            Coil( #temp_var )
        END_RUNG
```

The `//` comments are our annotations. Equations: `w1 := #temp_var`. Then `#temp_var := NOT(w1 AND NOT #temp_var)` from rung 1, and `#temp_var := R_EDGE(w1; mem=#temp_var)` from rung 2. Fixtures like this one are deliberately degenerate, which makes them good parser tests but poor semantic tests.

### Excerpt D: L5X safety-program rungs

Source: reh3376 `docs/exports/SafetyProgram_Program.L5X` L2517–2534, MIT. Native v35.01 export with `TargetClass="Safety"` (L2), from Program `SafetyProgram` `Class="Safety"` (L2498).

```xml
<Rung Number="0" Type="N">
<Text>
<![CDATA[XIO(DI_ECP103_A_1.Pt02.Data)XIC(Milling_1_Safety.BIT_Logic[1].0)OTL(MIlling_1_Safety_Reset);]]>
</Text>
</Rung>
<Rung Number="1" Type="N">
<Text>
<![CDATA[XIC(DI_ECP103_A_1.Pt02.Data)OTU(MIlling_1_Safety_Reset);]]>
</Text>
</Rung>
<Rung Number="2" Type="N">
<Comment>
<![CDATA[Temporary logic for Hammer Mill Safety I/O Check]]>
</Comment>
<Text>
<![CDATA[XIC(MIlling_1_Safety_Reset)[OTE(ENET_ECP103_A_0:3:O.Pt00.Data) ,OTE(ENET_ECP103_A_0:3:O.Pt01.Data) ];]]>
</Text>
</Rung>
```

**Equations** (prototype `rung2eq.py`, checked by hand):

```
IF NOT DI_ECP103_A_1.Pt02.Data AND Milling_1_Safety.BIT_Logic[1].0 THEN MIlling_1_Safety_Reset := 1   // OTL latch
IF DI_ECP103_A_1.Pt02.Data THEN MIlling_1_Safety_Reset := 0                                          // OTU unlatch
ENET_ECP103_A_0:3:O.Pt00.Data := MIlling_1_Safety_Reset                                              // branch leg 1
ENET_ECP103_A_0:3:O.Pt01.Data := MIlling_1_Safety_Reset                                              // branch leg 2
```

Notes:
- The tag names differ only in case: `Milling_1_…` vs `MIlling_1_…`. Logix tag names are case-insensitive (**UNVERIFIED** in a primary Rockwell source), so symbol resolution must be case-insensitive for L5X and case-preserving in reports.
- A seal-in rung (rungstone L76, synthetic, MIT) `XIC(S_EStop_OK)XIO(Jam_Fault)[XIC(Conv_Start) ,XIC(Conv_Run) ]XIC(Conv_Stop)OTE(Conv_Run);` gives `Conv_Run := S_EStop_OK AND NOT Jam_Fault AND (Conv_Start OR Conv_Run) AND Conv_Stop`. That is a self-dependency, so the solver must treat a variable read before it is written in the same scan as a state variable.

## IR sketch

All IDs are deterministic. Every node carries `SourceLoc { file_sha256, format, unit, network_ordinal, vendor_key (UId | FBD ID | localId | rung number), line, col }`. Lines come from a line-tracking XML reader.

| Entity | Key fields | SimaticML | SD | L5X | PLCopen / TwinCAT |
|---|---|---|---|---|---|
| `Project` | vendor, format, format_version keys, controller type, safety level | `Engineering version`, namespace URIs, `InstalledProducts` | header `S7_Version` | `SoftwareRevision`, `ProcessorType`, `SafetyInfo` | `tc6_020x`, `ProductVersion` |
| `Unit` (POU/type/data) | kind (FB/FC/OB/Program/Routine/AOI/DB/UDT/TagTable), qualified name (namespace + name, never split on `.`), number, language, **safety_class**, **protection** (none/KHP/source-protected), signature (if present) | `SW.Blocks.*`, `Namespace`, `ProgrammingLanguage` `F_*`, `IsKnowHowProtected` | `FUNCTION_BLOCK`, `S7_Safety`, `S7_PreferredLanguage` | `Program`/`Routine`/`AddOnInstructionDefinition`, `Class`, `EncodedData`, `SafetySignature` | `pou pouType`, `POU`, `Method`, `Action` |
| `Var` | path = list of segments + index exprs, datatype (+ system type `Version`), section, retain, initial, safety_class, comment | `Interface/Sections/Member`, nested `Sections` | `VAR*` + `S7_*` pragmas | `Tag Class`, `Parameters`, `LocalTags`, alias | `interface` / `Declaration` text |
| `Network` | ordinal, title, comment (per culture), language | `SW.Blocks.CompileUnit` | `NETWORK` + pragma + `.s7res` | `Rung` / `Sheet` / SFC element / ST `Line`s | LD/FBD body, `NetworkList` |
| `Node` | kind: Operand / Instr / Call / Label / Rail, normalized op + vendor op name, pins (name, dir, negated), template values, instance ref, `en`/`eno` flags | `Access`, `Part`, `Call`, `Powerrail` | instruction tokens, `wire#` | mnemonics, `IRef`/`ORef`/`Block`/`Function` | `contact`/`coil`/`block`/`inVariable` |
| `Edge` | from (node, pin) → to (node, pin); hyperedges expanded | `Wire` (first child = driver) | rung sequence + `wire#wN` | series/branch structure; FBD `Wire FromID FromParam ToID ToParam` | `connection refLocalId formalParameter` |
| `Stmt` (ST/SCL AST) | AST + token→source map | `StructuredText` rebuilt to text | SCL body text | `STContent/Line` | `ST` CDATA/xhtml |
| `Equation` (derived) | target, expr, guard (set/reset), state reads (edge/timer memory), order hint | computed | computed | computed | computed |
| `CallGraph` / `Instance` | callee, instance var (single DB / multi / parameter), actuals | `CallInfo` + `Instance Scope`, Part `Instance` | `#inst.FB(…)` | `JSR`, AOI call, FBD `Block Operand` | `block instanceName` |

**Tricky cases and how the IR represents them:**
- **Set/reset coils** (`SCoil`/`RCoil`, `OTL`/`OTU`, PLCopen `storage="set|reset"`) become guarded assignments. The target is a state variable that keeps its previous value when the guard is false. `Sr`/`Rs` and `S_SR` map to a single flip-flop op that records dominance: `Sr` = reset-dominant (pin `r1`), `Rs` = set-dominant (pin `s1`). The dominance reading is inferred from the pin naming and is **UNVERIFIED** against Siemens documentation.
- **Edges** (`PContact`/`NContact`/`PBox`/`NBox`/`P_Contact`, `R_TRIG` FB, `ONS`/`OSR`/`OSF`, PLCopen `edge=`) become an edge op with an explicit memory operand: the `bit` pin, the `R_TRIG` instance, or the ONS storage bit. The memory variable is both read and written.
- **Timers and counters** (`TON`/`TOF`/`TP`/`CTU`, timer coils, Logix `TON(tag,pre,acc)`) are opaque stateful ops. Their output depends on their inputs plus the instance state (`Q`/`ET`, `.DN`/`.ACC`). For impact analysis, their dataflow is "inputs → outputs + instance".
- **Jumps and labels** (`Jump`, `JmpList`, `Labels/LabelDeclaration`, `Access Scope="Label"`, `JumpCoil`, `Label()`, `JMP`/`LBL`, `MCR`, `AFI`, `TND`, `RET`) become control-flow edges between networks or rungs. Equations in skipped networks get an extra guard. `MCR` zones and `AFI` change rung semantics and must be modelled, not dropped.
- **Nested boxes and boolean networks** (`A`/`O` with `Card`, nested branches) flatten to expressions. Branches in L5X are parsed recursively.
- **EN/ENO:** an `en` pin wired to the rung acts as a guard for the box's outputs. `DisabledENO="true"` means ENO is not propagated. `OpenCon` marks an unconnected pin. `SetENOAutomatically` is a block attribute.
- **Multi-instance FBs:** `Instance Scope="LocalVariable"` gives the callee state the path `#inst`. Outputs are read as `#inst.out`. The same DB can be called twice in one network (jmeyer statics), so each call is a separate node.
- **Indirect addressing and arrays:** `AccessModifier="Array"` with a constant index is precise. A variable index maps to an "array, any element" may-alias. The same rule applies to Logix `[expr]` and to bit-of-word `.0`.
- **Pointers, `ANY`, `VARIANT`, `REF_TO`, `PEEK`/`POKE`, `COP` with length:** treat as may-write to every compatible target in scope and flag it to the user. Keep the analysis conservative and say so in the report. (`PEEK`/`POKE`/`REF_TO` were not observed in the samples; listed from `02`/`03`.)
- **Know-how / source protection:**
  - SimaticML: `IsKnowHowProtected`. Per `02`, the interface only is exported. No protected sample was found.
  - L5X: `EncodedData`, with parameters visible and body encoded.
  - Model the unit as a black box with a declared interface and conservative "all inputs → all outputs" dataflow. Surface it as an "opaque" flag in evidence. Never attempt to decode it.
- **Safety boundaries:** F-system instructions (`FDBACK`, `ESTOP1`, `ACK_GL`) are `Part`s with a `Version`. The IR needs a catalogue of known safety ops (Siemens F-system, Logix `ESTOP`/`DCS`/`ROUT`, PLCopen Safety) with pin semantics. An unknown op falls back to opaque.

## Parser edge cases

1. A UTF-8 BOM before `<?xml` appears in all native TIA, SD and L5X samples.
2. An XML comment before the root (patrickjmcd ShiftRight L2).
3. Namespace URIs wrapped across lines (dlevine Siemens_PLC_Compare L7, L34). The file is corrupted. Reject it with a clear message; do not guess.
4. Inner `NetworkSource` XML is indented differently by version, so whitespace must not matter.
5. `<NetworkSource />` empty networks.
6. Compile-unit fragments with no `Document` root (jmeyer `testdata/blocks/*`).
7. Optional `DocumentInfo`; `ExportSetting` `None` vs `WithDefaults`. `WithDefaults` adds default-valued attributes, so normalize before hashing.
8. UId gaps. Synthetic files have UIds starting at 1 or duplicate UIds (heilingbrunner 41/42). Fail closed on duplicates.
9. `Access` without a `UId` (an array index nested in a `Component`).
10. A dot inside a `Component Name` (namespaces); spaces in tag names.
11. Both `TON` pin spellings: `PT`/`Q` vs `pt`/`q`. Compare case-insensitively per Part, with a mapping table.
12. A `Wire` with more than two children (fan-out); `OpenCon`; a `Powerrail` that drives several sinks.
13. Coil-chaining through the `out` pin (jmeyer Coil36 → Coil37).
14. `Negated Name="out"` on boxes and `Negated Name="operand"` on contacts.
15. System-FB members with or without nested `Sections`; `Section Name="None"`.
16. F-system ops as `Part` with `Instance`, versus user FBs as `Call`.
17. The same instance DB called twice in one network.
18. SCL `Blank`/`NewLine` with `Num` omitted (default 1); `LineComment Inserted="true"`; `NamelessParameter`.
19. SD: wires referenced before they are defined; `END_RUNG wire#wN`; `RUNG` with no argument; empty actual parameters (`ACK_NEC :=  ,`); `et =>` with no target; `.s7res` that is XML `<root />` instead of YAML.
20. L5X: `Rung` without `Number` (exploded layout); `?` args; empty args; args with spaces; nested parentheses in `CPT`; nested branches; `HIGH`/`LOW` keywords; module paths with `:`; case-different tag spellings.
21. L5X: `Use="Context"` vs `"Target"`. Partial exports contain context objects that must not be counted as changed.
22. L5X: `EncodedData` with `EncryptionConfig` 7 or 9.
23. PLCopen: `tc6_0200` vs `tc6_0201`; ST inside `xhtml:p` CDATA vs default-namespace `xhtml`; POUs inside `addData`.
24. TwinCAT: JSON string inside `<v n="ModelJson">`; the NWL binary-ish archive object model; `Method`/`Property`/`Action` sub-bodies.
25. **Security:**
    - never resolve DTDs or entities;
    - limit file size, element depth and attribute length;
    - base64 bodies stay opaque;
    - embedded JSON is parsed with limits.

## Corpus manifest proposal

Rules (from `05` §4): only permissive licences, with the LICENSE/NOTICE kept next to the files, in a separate `corpus/` repo or submodule. No licence = do not commit. Copyleft = do not commit. Content that is vendor library code, even in a permissive repo, = do not commit. Synthetic and generated files go in only as labelled synthetic fixtures. Paths are relative to the repo root at the pinned ref in Sources.

| Sample | Source URL | Licence | Format | Language | Safety? | May commit? |
|---|---|---|---|---|---|---|
| `testdata/**` (17 files, V16) | github.com/Jmeyer1292/block_diagram_z3 | Apache-2.0 | SimaticML + fragments | F_FBD, LAD, tags | Yes (F_FBD) | **Yes** (with NOTICE) |
| `fixtures/tag-usage/native-owned-v21/*`, `fixtures/typed-graphical/native/*`, `fixtures/block-import-readback/*` (V21) | github.com/Sparkz400/TIA_MCP | Apache-2.0 | SimaticML | LAD, FBD, SCL | No | **Yes** |
| `docs/samples/V15.1/**` (7) | github.com/chenquan-8041/TIAOpennessStudio | MIT | SimaticML | LAD, SCL, GRAPH, DB, UDT | No | **Yes**, label as mixed provenance |
| `Program blocks/*.xml` (3, V17) | github.com/Marzetouna/level-controle-factoryIO | MIT (copyright line names "Ten Typ Cic") | SimaticML | LAD, SCL | No | Yes, after a provenance check (copyright holder ≠ repo owner) |
| `demo/Program blocks/*` | github.com/tentypcic/tia-plc-viewer | MIT | SimaticML | LAD, DB | No | Yes, as **synthetic** |
| `fixtures/boxes.xml` | github.com/heilingbrunner/vscode-tiaportal-language-support | MIT | SimaticML | LAD, SCL, STL | No | Yes, as **synthetic** |
| `TiaPortal_Export_Files/*` | github.com/dlevine6487/modular-application-creator-HVAC | MIT (Copyright Siemens AG) | SimaticML | SCL, UDT | No | Yes, as **generated** |
| `assets/fixtures/*` | github.com/Sawascwoolf/BlockParam | MIT | SimaticML | DB, UDT | No | Yes |
| `.../PLCBlocks/Block_1..5, Block_Merged` (V19) | github.com/siemens/tia-portal-openness-code-snippets | Siemens Royalty-free Software licence (MIT for source; field-of-use clause §1.1) | SimaticML | SCL | No | **Hold**: counsel (as for SIMATIC AX, `05` Q6) |
| `openness_development/skills/*/SKILL.md` | github.com/siemens/tia-portal-ai-extensions | MIT (Siemens AG) | docs | — | — | Not needed (reference only) |
| deluale `blocks/000_Safety/*`, `050_Safety/FUN/*` (V19) | github.com/DeLuAle/FRAMEWORK_PARSER | none found | SimaticML | F_LAD | **Yes** | **No** |
| `软件单元/Safety/程序块/*` (V19) | github.com/alon211/versionControl | none found | SimaticML | F_LAD, F_FBD | **Yes** | **No** |
| `data/PLC_1/Program_blocks/Main_Safety_RTG1.xml` | github.com/dlevine6487/Siemens_PLC_Compare | none found | SimaticML (corrupted) | F_LAD | Yes | **No** |
| practicalseries, hadefuwa, ebolak, cjmore66, eliasrhoden, dmitrykarpuk, factory-x files | see Sources | none found | SimaticML | LAD, SCL, DB, UDT | No | **No** |
| `docs/fbd-knowhow/reference-exports/*`, `scripts/fixtures/reference/lad-fbd-wiring/*` | github.com/Chamoswor/s7-lint-vscode | Apache-2.0 | SD | LAD, FBD | No | **Yes** |
| `scripts/fixtures/reference/lsafe-estop.s7dcl` | same | Apache-2.0 repo, but `S7_Author := "SIEMENS"` LSafe library content | SD | FBD | **Yes** | **No** (third-party vendor content) |
| `scripts/fixtures/smoke/.../SafetyController.s7dcl` | same | Apache-2.0 | SD | FBD | Yes | Yes, as **synthetic** (UNVERIFIED provenance) |
| `examples/siemens/02-digital-start-stop/**` | github.com/Wayan123/multi-plc-agent | Apache-2.0 | SD | LAD | No | Yes |
| `examples/sample.s7res` | github.com/Czarnak/s7-lsp | MIT | SD res | — | No | Yes, as **synthetic** |
| `resources/ACDTestsWithAOI.L5X` (v34.01) | github.com/hutcheb/acd | Apache-2.0 | L5X | RLL, ST, FBD, SFC, AOI | No | **Yes** |
| `docs/exports/SafetyProgram_Program.L5X`, `Main_Program.L5X` (v35.01) | github.com/reh3376/acd-l5x-tool-lib | MIT | L5X | RLL | **Yes** (`TargetClass="Safety"`) | **Yes**, but it is real plant code; consider whether we want it |
| `module_io_extracted/complete_with_modules.l5x` | same | MIT | L5X (tool-derived) | RLL | Yes | Yes, as **generated** |
| `anexos/PLC/MainProgram.L5X` (v30) | github.com/juflunaca/Tile-Tech | MIT | L5X | SFC, RLL | No | Yes |
| `ShiftRight.L5X` (v31) | github.com/patrickjmcd/plc-common-objects | MIT | L5X | encoded AOI | No | Yes (protection fixture) |
| `fixtures/plc/estop/Conveyor_Cell.L5X` | github.com/arunvenkatadri/rungstone | MIT | L5X | RLL, safety task | Yes | Yes, as **synthetic** |
| `tests/data/DemoCell.L5X` | github.com/robertpietron-cloud/safety-matrix-generator | MIT | L5X | RLL | Yes | Yes, as **synthetic** |
| `Plc_emulator.L5X` (v37.00) | github.com/fanno/l5x-emulator | GPL-3.0 | L5X | RLL, FBD, SFC, safety | Yes | **No** (copyleft) |
| `RSLogix5000Content/.../_200_RFID_Key.xml` | github.com/Matteo-Mantovani/TestGit | none found | L5X exploded | RLL | Yes (signature) | **No** |
| `Array_SUM.L5X` | github.com/atmassey/LogixAOIs | none found | L5X | encoded AOI | No | **No** |
| `exemples/first_steps/plc.xml` | github.com/beremiz/beremiz | GPLv2+/LGPL (per README; no root LICENSE seen) | PLCopen 0201 | ST, LD, FBD, SFC | No | **No** |
| `regression/ld/*.xml` | github.com/esbmc/esbmc | mixed COPYING (not reviewed) | PLCopen 0201 | LD | No | **No** until reviewed |
| `robin_updater/cfg/codesys_project.xml` | github.com/ScalABLE40/robin | Apache-2.0 | PLCopen 0200 | ST | No | **Yes** |
| `TcUnit/TcUnit/POUs/FB_XmlControl.TcPOU` | github.com/tcunit/TcUnit | MIT | TcPOU | ST | No | **Yes** |
| `Base Project/PLC1/POUs/MAIN_LD.TcPOU` | github.com/Beckhoff-USA-Community/XTS_Base | 0BSD | TcPOU | LD (LADDER JSON + NWL) | No | **Yes** |
| `.../MAIN_FBD_IL_LD.TcPOU` | github.com/Beckhoff-USA-Community/DemoStandCode | none found | TcPOU | FBD, IL, LD | No | **No** |

Net result: committable permissive **safety** samples are scarce. They are jmeyer (F_FBD, V16 only) and reh3376 (Logix safety program, simple). Synthetic files add a little more. Real F_LAD at V19+ exists publicly only without a licence. This confirms `05`: we must author our own safety corpus (TIA F_LAD/F_FBD V19–V21, GuardLogix, TwinSAFE).

## Confidence

- **High:** element and attribute names, nesting and pin names quoted above. They were observed directly, across several independent native sources.
- **High:** SCL token-stream structure and lossless text rebuild.
- **High:** L5X skeleton, RLL/ST/FBD/SFC encoding, `Class="Safety"`, `EncodedData` shape.
- **Medium-high:** the namespace-version table. It is consistent across sources, but with 1–4 sources per version; V15 and V15.1 rest on generated or mixed files.
- **Medium:** UId stability. One round trip in one V21 project; not tested across TIA upgrades or after edits.
- **Medium:** neutral-text grammar (360 rungs, 9 files; no official grammar consulted).
- **Low-medium:** SD for F code (one third-party fixture whose provenance README is missing); SD wire semantics (inferred from fixtures and Siemens skill doc).
- **Low:** execution order inside a FlgNet network; Logix case-insensitivity; S/R dominance semantics. All are marked UNVERIFIED.
- **Not observed:** a native know-how-protected SimaticML export; native STL; native SD DB/UDT; an F-signature in any Siemens export; a TwinSAFE file; an official L5X XSD.

## Open questions

1. **FlgNet evaluation order.** Does TIA evaluate independent sub-graphs of one network in `Parts` document order? Test: export a network with two coils on one operand in both visual orders.
2. **v4 → v5 differences.** What actually changed between FlgNet v4 and v5, and between Interface v4 and v5? We saw no structural difference in the elements we use. The official XSDs ship with TIA (`02` §1). Check their licence terms before reading them into tooling (add to `docs/legal/OPEN_QUESTIONS.md`).
3. **Know-how protection, SimaticML.** What does a KHP block look like in SimaticML? Expected: interface only (`02`); needs a real export.
4. **F-blocks in SD.** Is `S7_Safety := "TRUE"` SD export of F code blocks officially supported in V21, and is it importable? Verify on a TIA V21 install and in the V21 Openness manual.
5. **F-signature in L5X.** Does a full Studio 5000 controller export with a safety signature carry it in `SafetyInfo` (attribute name?), or only the exploded routine form (`SafetySignature` on `Routine`)? We saw no native controller export with a signature.
6. **TwinCAT LADDER.** Is the `LADDER`/`ModelJson` format documented by Beckhoff, and from which TwinCAT version is it the default?
7. **Corpus legal questions** (for counsel, to add to `docs/legal/OPEN_QUESTIONS.md`):
   - (a) The Siemens snippets field-of-use clause.
   - (b) Using real plant code under MIT (reh3376) as a test corpus.
   - (c) Marzetouna's MIT copyright line naming a different person.
   - (d) Siemens LSafe content redistributed inside an Apache-2.0 repo.
8. **Rockwell semantics.** `Sr` vs `Rs` dominance, `MCR`/`AFI` semantics and Logix name case rules need primary vendor documentation before the semantics tables are frozen.

## Implications for LogicProof

1. **One graph IR for all ladder/FBD sources.** Use operand nodes, instruction nodes with named pins, and wires as hyperedges with a single driver. FlgNet maps 1:1. PLCopen LD/FBD and L5X FBD are direct. SD rungs and L5X neutral text are parsed into the same graph via series/branch construction. Equations and slices come from the graph, not from per-format code.
2. **Version-key on namespace URIs** (`FlgNet/v3|v4|v5`, `Interface/v3|v4|v5`, `StructuredText/v2|v3|v4`, `tc6_0200|0201`) and on L5X `SoftwareRevision`. Unknown versions warn and continue (decision support).
3. **SCL via rebuild then parse.** Rebuild text from tokens and parse it with the same SCL/ST front end used for SD, L5X ST and TwinCAT. Keep a UId map for traceability.
4. **Op catalogue as data.** Build a versioned, reviewed table mapping vendor op names to normalized ops: SimaticML `Part Name`, SD names, Logix mnemonics, PLCopen elements. It records pin directions, Boolean semantics, state/memory pins and a safety-op flag. Anything not in the table is opaque but stays visible in reports.
5. **Safety classification inputs, all rule-based:**
   - `F_LAD`/`F_FBD`;
   - `S7_Safety`;
   - `Class="Safety"`/`TargetClass="Safety"`;
   - F-system instruction `Part`s and Logix safety mnemonics;
   - membership in safety tasks and programs.

   Signatures are not in SimaticML exports, so the Siemens evidence pack needs the Openness `SafetySignatureProvider` path from `02`.
6. **Stable identity and hashing.**
   - Node keys: (unit qualified name, network ordinal, UId).
   - Semantic hash: canonicalized network content, excluding `DocumentInfo`, `ID`s, whitespace, `Created` and informative member comments.
   - Report diffs keyed by UId where possible, with a structural-match fallback.
7. **Conservative opacity.** Know-how-protected blocks, `EncodedData` AOIs, pointers, `ANY`/`VARIANT` and variable indices produce explicit "cannot see inside" flags in the evidence. They are never silently dropped.
8. **Hardened XML intake.**
   - Treat customer exports as untrusted input: no DTD or entities, size and depth limits.
   - Handle the BOM.
   - Reject corrupted namespaces with a clear message.
   - Fail closed on duplicate UIds.
9. **Build our own safety corpus.** Public, committable safety samples are too thin (V16 F_FBD and one simple GuardLogix program). Phase 3 should author F_LAD/F_FBD (V19–V21, SimaticML + SD), GuardLogix and TwinCAT samples from PLCopen Safety Part 1 FBs, with seeded changes for golden impact tests.

## Sources

All accessed 2026-12-15 via `raw.githubusercontent.com` at the commit listed, or via the GitHub code-search API. Licences are as read from the repo's LICENSE/COPYING file at that ref, or as noted.

| Short name | Repository @ ref | Licence |
|---|---|---|
| jmeyer | https://github.com/Jmeyer1292/block_diagram_z3 @ b7180d2dedc33ccb86aa3c58c898dd7adb9653fe | Apache-2.0 |
| sparkz | https://github.com/Sparkz400/TIA_MCP @ a253d5b9abcf22e386f121bc47b04436ff6801de | Apache-2.0 |
| chenquan | https://github.com/chenquan-8041/TIAOpennessStudio @ e2ac694783eb4c533f872f5f9950591b3a6aa097 | MIT |
| Siemens snippets | https://github.com/siemens/tia-portal-openness-code-snippets @ 4a8cc79d0666633e524e52f3335d99ff993f8830 | Siemens Royalty-free Software licence (LICENSE.md; §2 MIT for source code; §1.1 field of use) |
| siemens-tia-ai-extensions | https://github.com/siemens/tia-portal-ai-extensions @ bd51721b76a0a636d044c6bb7c64d615d698fc40 (`openness_development/skills/simatic-sd/SKILL.md`, `.../blocks/SKILL.md`) | MIT, Siemens AG |
| alon211 | https://github.com/alon211/versionControl @ 44efc0f88b2948d8d8f5eaf3cc322e81dc03e36c | none found |
| deluale | https://github.com/DeLuAle/FRAMEWORK_PARSER @ 46aba310f98172f979af044414e30b7bc78bc9a6 | none found |
| dlevine Compare | https://github.com/dlevine6487/Siemens_PLC_Compare @ 1c0694f391986fc9f7d8d2f11014355e0de3f269 | none found |
| dlevine-HVAC | https://github.com/dlevine6487/modular-application-creator-HVAC @ 2d67d70c1c67ab5a6f2b1254d8e2c67126039e35 | MIT (Copyright Siemens AG) |
| tentypcic | https://github.com/tentypcic/tia-plc-viewer @ 12a6057dda85df5be75bac53c8b98728b2e1e4e5 | MIT |
| heilingbrunner | https://github.com/heilingbrunner/vscode-tiaportal-language-support @ a9801da535f5fcc4cdd4bb8f28423e0f7af59d4f | MIT |
| marzetouna | https://github.com/Marzetouna/level-controle-factoryIO @ a25bffd1dda9db1a3739a4a1eaa1d7edc8be4b07 | MIT |
| practicalseries | https://github.com/practicalseries/PS2001-pal-software @ e46b222ed9fb736456ccda40c4aa33af6c143b32 | none found |
| hadefuwa | https://github.com/hadefuwa/tia-portal-mcp @ fc0ef749cc752408c65272e88b79809af68c586e | none found |
| ebolak | https://github.com/ebolak/tabule-plc-vci @ a293fe722a90bef4cb84969df5ababf9cfc99b16 | none found |
| cjmore66 | https://github.com/CJMORE66/Garett-GMT-OP010 @ bcde1f09b295e85c14f48f0b5e0421062ca2390d | none found |
| eliasrhoden | https://github.com/eliasrhoden/tia-statemachine @ d6157d53a59d44767e6598e4f37b2849b3a78866 | none found |
| dmitrykarpuk | https://github.com/DmitryKarpuk/VCITestProject @ c2f20820bfc780e2837bfa0426a976b68e762a3f | none found |
| sawascwoolf | https://github.com/Sawascwoolf/BlockParam @ 112d4b2b089de477e31d8fa9fee05c37837e33fb | MIT |
| factory-x | https://github.com/factory-x/fx-example @ bcab404fe80715b2a4f84f70fb5e070e9ffea1d9 | none found |
| chamoswor | https://github.com/Chamoswor/s7-lint-vscode @ 0735f8ff04ea8496175e8be713d5e004ee5d1e12 | Apache-2.0 |
| wayan | https://github.com/Wayan123/multi-plc-agent @ d298b432c6a91ab3682e9f94ca1781d23f32685c | Apache-2.0 |
| czarnak | https://github.com/Czarnak/s7-lsp @ f577f2ff24ebcdff6c771e828e39b38a9be97728 | MIT |
| hutcheb | https://github.com/hutcheb/acd @ 5633418157e42c86e17e6ed562db98120f2ceb65 | Apache-2.0 |
| reh3376 | https://github.com/reh3376/acd-l5x-tool-lib @ 45d3b7bca55a2870dbe491670e3ffbe5ccb4f193 | MIT |
| fanno | https://github.com/fanno/l5x-emulator @ 521be3f63bd3d332c5fbbec334e13c6869f6b97e | GPL-3.0 |
| juflunaca | https://github.com/juflunaca/Tile-Tech @ c6a8cb36f089216021b963eb619bdb5c48969173 | MIT |
| patrickjmcd | https://github.com/patrickjmcd/plc-common-objects @ c1b44505b13c695e3ed7ae444b420c6628a7b9aa | MIT |
| atmassey | https://github.com/atmassey/LogixAOIs @ bd2233c7fd5e26626b150211ad340a8d1beb1a0a | none found |
| rungstone | https://github.com/arunvenkatadri/rungstone @ 33cb473b4109874aa1dbff833694a109ed5a8104 | MIT |
| robertpietron | https://github.com/robertpietron-cloud/safety-matrix-generator @ b411d87ec306cbb785e2f7f2540312b962fef44a | MIT |
| matteo | https://github.com/Matteo-Mantovani/TestGit @ HEAD (2026-12-15) | none found |
| beremiz | https://github.com/beremiz/beremiz @ b857b7f7552de165a3755022aac30c6624feb412 | GPLv2+ IDE / LGPL runtime per README (no root LICENSE fetched) |
| esbmc | https://github.com/esbmc/esbmc @ d9199c719737c63224ef096519d395e9edd12c41 | mixed (COPYING, not reviewed) |
| robin | https://github.com/ScalABLE40/robin @ 42ba56279c4255f769538062f560b76e1a479795 | Apache-2.0 |
| TcUnit | https://github.com/tcunit/TcUnit @ HEAD (2026-12-15) | MIT |
| xts-base | https://github.com/Beckhoff-USA-Community/XTS_Base @ HEAD (2026-12-15) | 0BSD |
| Beckhoff DemoStandCode | https://github.com/Beckhoff-USA-Community/DemoStandCode @ 9ac91cad691d3ad63eb403852c0df4e7d7e8cfb1 | none found |

GitHub code search: https://api.github.com/search/code (queries listed in Method), accessed 2026-12-15.
