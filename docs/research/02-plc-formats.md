# 02 – PLC project formats, export mechanisms and safety markers (Phase 0 research)

Status: DRAFT. Research date and access date for all sources: 2026-12-15.
Conventions: `[n]` = numbered source at the end. `UNVERIFIED` = I could not confirm it on a fetched primary page. It may come from a search-result snippet, a third-party page, or my inference. "Observed in sample" = seen directly in a public file I downloaded. Those files are not vendor-certified.

Method note: I ran about 37 web searches (the session's search budget then ran out) and about 45 page/PDF fetches. Rockwell's literature library and docs site (`literature.rockwellautomation.com`, `www.rockwellautomation.com/.../docs/...`) returned HTTP 403 to every fetch attempt. As a result, **no Rockwell manual text was read directly**. The Rockwell facts below come from (a) Rockwell's own GitHub repo, (b) public L5X sample files, and (c) search snippets of Rockwell manuals, which are marked UNVERIFIED. Three other hosts could not be reached from this session: `docs.simatic-ax.siemens.io`, `docplayer.net` and `prod-aem.rockwellautomation.com`. They would have to be allowed in the session's network settings.

---

> **Lead verification (2026-12-15), against the text extracted from the SIMATIC Safety V21.1 manual (11/2026, A5E02714440-AS, §1.2):** Openness as part of STEP 7 Safety supports "Export and import of F-blocks and F-compliant PLC data types (UDT)", "Comparison of hardware and software", "Version control interface (VCI) support", "Reading out PLC online fingerprint for the Safety program" and "Reading out the F-signatures and block signatures". The manual also states: "The use of Openness in productive operation is not permitted." This confirms for the *current* version the V16/V19-based statements below. Source: https://support.industry.siemens.com/dl/files/126/54110126/att_915537/v7/ProgFAILenUS_en-US.pdf

## Summary

- **Siemens TIA Portal** now has two official machine-readable export paths, both driven by Openness (C#/.NET, Windows, TIA Portal installed):
  1. **SimaticML XML.** Per-language XSDs; covers LAD/FBD/STL/SCL/GRAPH and F-blocks (`F_LAD`/`F_FBD`).
  2. **SIMATIC SD ("source documents").** A text format: a `.s7dcl` code file plus a YAML `.s7res` comment file. It arrived in V20 for DBs, UDTs and LAD. V21 extends it to FBD, SCL and mixed-language blocks, plus F-DBs and F-UDTs through VCI. Export is via `ExportAsDocuments` in Openness or via VCI [5][6][7].

  The F-signature is **not** in the export files. It is read through the Openness `SafetySignatureProvider` service (per block, `UInt64`). Siemens states that these signatures are only "a first indication" and that Openness must not be used for F-system acceptance or in productive operation [3][4]. Know-how-protected blocks export only their interface, and they are excluded from SIMATIC SD [3][5].
- **SIMATIC AX** is Git-native: ST `.st` files plus `apax.yml`, VS Code-based, sold as a yearly subscription [8][9][10]. AX **does not support fail-safe/F programs**. This comes from a community thread, not an official page, so it is UNVERIFIED. AX is therefore out of scope for safety code today.
- **Rockwell Studio 5000** exports **L5X** (XML) and **L5K** (text). In L5X, ladder is "neutral text" in `<Rung><Text><![CDATA[...]]>`, ST is `<STContent><Line>` CDATA, and FBD and SFC are XML (observed in sample [12]). Safety is explicit:
  - `Class="Safety"` on `Task`, `Program` and `Tag` elements.
  - `<SafetyInfo SafetyLocked=… SignatureRunModeProtect=… SafetyLevel="SIL2/PLd" …/>` under `<Controller>`.

  A safety signature appears as a `SafetySignature` attribute, observed in samples [12][13][14]. Rockwell published an official MIT-licensed "L5X explode" Git tool (`ra-logix-designer-vcs-custom-tools`). It needs Logix Designer V38+ and **Logix Designer SDK 2.2+** for ACD operations [15].
- **CODESYS:**
  - PLCopen XML export.
  - **CODESYS Git**, which stores projects as JSON.
  - **File-Based Storage**, where ST is plain text and graphical languages are JSON. FBS v1.1.0.0 was released 25.11.2026 and needs a Professional Developer Edition subscription [17][18][19].
  - **CODESYS Safety SIL3** (Safety FBD, PLCopen Basic/Extended levels) uses a **pin CRC** for the whole safety application and per-object CRCs [20][21]. I did not confirm whether safety objects can be exported to PLCopen XML or FBS.
- **Beckhoff TwinCAT 3:**
  - PLC objects are per-object XML files (`.TcPOU/.TcDUT/.TcGVL`) that Beckhoff explicitly designed for source control [22].
  - ST is in CDATA. LD/FBD are a serialized object archive (`<NWL><XmlArchive>`), observed in sample [23].
  - TwinSAFE projects can be exported to a documented **"TwinCAT 3 XML" format "for Source Control"**. It has an XSD from XML version 0.31 and a `<ProjectCRC>` element. Export uses the Automation Interface `ProduceXml/ConsumeXml` [24].

  Beckhoff warns that this interface will change "due to the legal situation" (cybersecurity) [24].
- **PLCopen XML TC6:**
  - v2.01 (May 2009) has a free XSD download, targetNamespace `http://www.plcopen.org/xml/tc6_0201`, and the notice "Copyright © 2003–2009 PLCopen. All rights reserved" [26][27].
  - The successor is **IEC 61131-10:2019** (Ed. 1.0, CHF 475). Its code-component XSD can be downloaded from PLCopen [27][28].
  - CODESYS exports in practice still declare `tc6_0200` (observed in sample [29]).
- **Market signal (estimates):**
  - GMI, global 2025: Siemens about 22%, Rockwell 14%, Mitsubishi about 11%, top five about 62%; Europe is 28% of revenue [41].
  - Mordor, Europe 2025: Siemens + Schneider + Rockwell = 52% [42].
- **Recommendation:** start with Siemens (SimaticML plus SIMATIC SD) and Rockwell L5X, then TwinCAT and PLCopen XML/CODESYS.

---

## 1. Siemens TIA Portal / Openness / SIMATIC SD / SIMATIC AX

### 1.1 Openness evolution V16 → V21

The V16 baseline was already verified and is not repeated here (SimaticML; XSDs Graph_v4, LADFBD_v3, STL_v3, SCL_v2; consistent blocks only; `F_` prefix; no Openness for F-acceptance; Windows group "Siemens TIA Openness") [1].

**API versioning / long-term stability.** These points come from the V19 Openness System Manual, 11/2023 [3]:
- "Because the Siemens.Engineering.dll assemblies of V16, V17 and V18 are included in the scope of delivery, applications based on V16, V17 and V18 also run in V19 without modification."
- "V15.1 Siemens.Engineering.dll will not be available as part of TIA Portal Openness V19."
- The API table shows that TIA Portal V18 ships the V15.1, V16 and V17 APIs plus the new V18 API. V19 ships V16, V17 and V18 as "old API" plus V19.
- Export with older assemblies: "The Siemens.Engineering.dll assemblies V16, V17 and V18 will create Simatic ML files of TIA Portal version V19."
- Import: each assembly imports SimaticML "from that version and any supported version from a previous release."

**V19 new Openness features** [3]:
- "Import of any supported SimaticML version regardless which API version is used."
- "Extension of SimaticML schema to support usage of Named Value Types."
- Safety: "Configure serial numbers for unique identification of a F-PLC in Safety Administration Editor."
- "Download PLC including Safety to SIMATIC memory card folder."
- VCI: "VCI setting to handle not active project languages during SimaticML import."

**V17 / V18 specific feature lists:** not fetched (UNVERIFIED). The V19 manual has "Major changes for long-term stability in TIA Portal Openness V17" on p.1635. Read it if needed.

**V21** (docs.tia.siemens.cloud, "What's new in V21", system functions) [7]:
- "New modular TIA Portal Openness libraries with simplified assembly management."
- Add-Ins developed for V20 and earlier "no longer work in V21". This is a breaking change for any Add-In based integration.
- "Text-based file exchange format "SIMATIC SD" for graphical programming languages."
- A Safety Validation Assistant for Safety Activation Tests.
- VCI: "Export/import in SIMATIC SD format is supported for the blocks (SCL, FBD, LAD), DB, F-DB, UDT and F-UDT", with per-workspace export-format selection.

**V21.1:** a Siemens press release (search snippet only, UNVERIFIED) says SIMATIC SD "now also cover[s] hardware configuration in V21.1". Download was due end of November 2026, with package delivery in December 2026 [43].

**SimaticML namespace versions seen in the wild.** These are observations only, not authoritative:

| TIA version in `<Engineering version>` | Namespaces observed | Where |
|---|---|---|
| V16 | `.../SW/NetworkSource/FlgNet/v4` | third-party GitHub sample [30] |
| V17 | `.../SW/Interface/v4`, `.../FlgNet/v4` | third-party GitHub sample [30] |
| V19 | `.../SW/Interface/v5`, `.../SW/NetworkSource/StructuredText/v4` | **Siemens official** `siemens/tia-portal-openness-code-snippets` [31] |
| V20 | `Interface/v5`, `FlgNet/v4` | third-party doc [30] |
| V21 | `FlgNet/v5` | third-party sample [30] |

The V19 manual still lists the XSD files as `SW.InterfaceSections_v3.xsd`, `SW.PlcBlocks.Graph_v4.xsd`, `LADFBD_v3`, `STL_v3`, `SCL_v2`, `Access_v3` and `SW.Common_v2.xsd` under `C:\Program Files\Siemens\Automation\Portal V*\PublicAPI\V*\Schemas\` [3]. The real XSD set must be harvested from each installed TIA version (UNVERIFIED that the manual's list is current). **Design implication:** the parser must key on the namespace URI version, not on the TIA version.

### 1.2 SCL/STL as text ("Generate source")

From the V19 Openness manual [3]:
- `PlcExternalSourceSystemGroup.GenerateSource(IEnumerable<IGenerateSource>, FileInfo, GenerateOptions)`.
- Generates UTF-8 sources "from STL or SCL blocks, data blocks and PLCTypes".
- "Only the STL and SCL programming languages are supported for blocks."
- Required extensions: `*.scl`, `*.awl` (STL), `*.db` and `*.udt`.
- `GenerateOptions.WithDependencies` includes dependent objects.
- The reverse path is `PlcExternalSource.GenerateBlocksFromSource()`.

LAD, FBD and GRAPH cannot be generated as source.

### 1.3 SIMATIC SD (text "source documents") and VCI

From the V21 STEP 7 help page "Exporting and importing blocks in SIMATIC SD format (S7-1200, S7-1500, S7-1200 G2)" [5]:
- **Files:**
  - `s7dcl` is a "text file[s] for the code" holding the block definition and code.
  - `s7res` holds multilingual user texts: "The format for the text of the s7res files is YAML."
  - There are up to two files per block.
- **s7dcl structure:**
  1. Pragmas such as `S7_PreferredLanguage`, `S7_Optimized`, `S7_Version`, optional `S7_BlockNumber`.
  2. Block type and name.
  3. Interface.
  4. Code per network, each with its language.
  5. Block end.
- **Scope:** OB, FB, FC, DB and PLC data types. Languages: LAD, FBD, SCL. "SCL is represented in its original syntax" [6].
  - The page does not mention GRAPH or STL, so I infer they are not supported (UNVERIFIED).
  - The page does not mention F code blocks either. VCI lists only F-DB and F-UDT [7]. **Whether `F_LAD`/`F_FBD` code blocks can be exported to SD is UNVERIFIED** and is an open question.
- **Exclusions and losses:**
  - "Know-how protected blocks and write-protected blocks are excluded."
  - The OB type is lost on export.
  - The IEC Check attribute is lost.
  - The AT construct is not supported.
  - Octal display becomes hex.
  - PLC supervisions and alarms are not exported.
  - LAD blocks from before V20 Update 4 must be regenerated.
- **Mechanisms:**
  - Openness: `ExportAsDocuments`. The What's-new page calls it "ExportsAsDocuments"; the exact member name needs checking against the V21 API reference (UNVERIFIED).
  - VCI: Extras > Settings > Version Control Interface > Export formats = "SIMATIC SD (s7dcl, s7res)".
- **History:** V21 What's new says that previously "only DBs, PLC data types and LAD blocks" were supported, which points to the V20 introduction [6]. A forum post (403, UNVERIFIED) says "as from TIA V20" [44].
- **Upgrade caveat (V21 Update 1 readme, search snippet, UNVERIFIED):** blocks with user texts upgraded from V20 lose those texts and their MLC IDs unless "Prepare for SIMATIC SD" is run first [45].

**VCI** "enables the connection and usage of any versioning system, such as … GIT". VCI is file-sync based: TIA Portal syncs a workspace folder, and the user commits with their own Git client [7]. Third parties (e.g. an IgorCoraine VCI-Git Add-In on GitHub) bridge VCI to Git. That was not evaluated.

### 1.4 Safety: F-blocks, F-signatures, Openness safety services

- **Marking in SimaticML:**
  - `<ProgrammingLanguage>F_LAD</ProgrammingLanguage>` or `F_FBD`. This was observed in public V19 exports of `Main_Safety_RTG1` [32] and is consistent with the verified "F_" prefix [1].
  - In the one F-block sample examined, **no F-signature element/attribute was present** (observed [32]). I could not confirm whether any SimaticML schema carries a signature (UNVERIFIED).
- **Export/import matrix (V19 manual):** "Failsafe blocks: Export X, Import X"; "Know-how protected blocks: Export X, Import –"; "System blocks: Export X, Import –" [3].
- **Openness safety API** (V19 manual §5.27 "F-related Openness"; namespace `Siemens.Engineering.Safety`) [3]:
  - `GlobalSettings` service (from `TiaPortal`): `SafetyModificationsPossible(bool)` and `UsernameForFChangeHistory(string)`.
  - `SafetySignatureProvider` (from a `PlcBlock` via `GetService<>`): `SafetySignatureComposition Signatures`, `UInt64 SafetySignature.Value`, `SafetySignatureType SafetySignature.Type`. Example type: `SafetySignatureType.BlockOfflineSignature`.
    - "If the F-signature does not exist or is no longer valid due to a recent change, 0 is returned."
    - The provider is null for non-F blocks or non-S7-1200/1500 F-CPUs.
    - **"The signatures read out give a first indication about changes to F-blocks. For plant acceptance, continue as described in the section entitled 'System acceptance' in the 'SIMATIC Safety – Configuring and Programming' manual."**
  - `SafetyAdministration` (from the PLC `DeviceItem`):
    - Password actions: `IsSafetyOfflineProgramPasswordSet`, `SetSafetyOfflineProgramPassword`, `RevokeSafetyOfflineProgramPassword`, `IsLoggedOnToSafetyOfflineProgram`, `LoginToSafetyOfflineProgram`, `LogoffFromSafetyOfflineProgram`.
    - Properties: `RuntimeGroups` (create, delete, find F-runtime groups) and `Settings`.
  - `SafetyPrintout.Print(...)`.
  - Licensing note: "A valid Safety license must be installed for actions and setting values… **Reading values is possible without a license.**"
- **Collective F-signature via Openness:** a third-party MCP project claims `SafetyAdministration.ProgramSignatures` and collective/software/hardware/communication `SafetySignatureType` values are **V21-only**, and that on V20 the collective signature returns null [33]. UNVERIFIED; check the V21 Openness reference.
- **Siemens safety docs, V20 "Hardware and software components"** [4]:
  - Openness supports roughly 20 safety functions, including export/import of F-blocks and HW/SW compare. "Downloading to a device" is not supported.
  - **"The use of Openness in productive operation is not permitted."**
  - Openness and other tools used with safety data must keep data integrity. STEP 7 Safety cannot detect violations, so final verification per "System acceptance" is required.

### 1.5 Openness licensing and redistribution

- **Requirements (V19 manual):** "A product based on the TIA Portal is installed on the PC, for example, 'STEP 7 Professional'…" and "The 'TIA Portal Openness' is installed", selected as an option in TIA setup. The user must be in "Siemens TIA Openness" [3]. No separate Openness licence is stated in the manual; a "free" statement was not found either. Treat it as **UNVERIFIED: no separate Openness licence**.
- **DLL handling:** the manual tells developers to reference `Siemens.Engineering.dll` from `C:\Program Files\Siemens\Automation\Portal V..\PublicAPI\V..` with **"CopyLocal" = "False"** and resolve it at runtime [3].
  - Inference (not a licence statement): Siemens expects applications to load the customer's installed DLL rather than ship it.
  - I found **no explicit redistribution clause** for `Siemens.Engineering.dll`. This is a lawyer question.
- **Siemens sample code licence:** "Royalty-free Software provided by Siemens on sharing platforms" [34].
  - "The Software shall only be used for the development and test of software which can be used with Siemens products."
  - "You shall not decompile, translate, extract, modify or distribute the Software", except where an open-source licence grants it.
  - Source code is under MIT (§2), and open-source terms prevail (§3.2).
- **Conclusion (inference):** a third-party on-prem tool can drive the **customer's** licensed TIA Portal through Openness, loading the DLL from the customer's install. The legal terms for doing this commercially were not found. See Open questions.

### 1.6 Know-how protection

From the V19 manual [3]: "If the block is exported without unlocking, only the public block interface will be exported." With `PlcBlockProtectionProvider` and the password, a KHP block can be unlocked and exported in full. SIMATIC SD excludes KHP and write-protected blocks entirely [5]. **Implication:** OEM-library F-blocks that are know-how protected are opaque to LogicProof unless the customer holds the password.

### 1.7 SIMATIC AX

- **What it is:** a "State-of-the-art IDE based on VS Code"; "native Git" source control; "Object-oriented programming" in structured text; a package-management solution [8]. Logic Control Engineering supports S7-1500 and S7-1200 G2; Motion supports S7-1500.
- **Licensing:** "Yearly subscription with an initial 3-month trial" (page metadata). "Contact us for sales and pricing information." No public price [8].
- **File layout (observed, official Siemens template repo [10]):**
  - `template-app/template/` contains `apax.yml`, `apax-lock.json`, `make.yml`, `src/Configuration.st`, `src/MainProgram.st` and `test/`.
  - The `apax.yml` manifest names the `@simatic-ax` npm registry (`https://npm.pkg.github.com/`).
  - The GitHub org notes that "the SIMATIC AX toolchain is not hosted in this space and … may need to be purchased" [9].
  - A community announcement says `apax build` → `apax make` with targets moving to `make.yml` (UNVERIFIED, consistent with the observed `make.yml`) [46].
- **Safety:** the official AX pages fetched [8][11] **do not mention F/fail-safe**. A Mendix community thread (search snippet; page not renderable) says S7-1500F with F-activation enabled is not supported, fail-safe is not available for any target, and a first fail-safe release is planned "end of 2026" for AX standalone [47]. **UNVERIFIED.**

**Key facts – Siemens**

| export mechanism | format | spec/XSD | licensing | languages | safety marking | public samples |
|---|---|---|---|---|---|---|
| Openness `PlcBlock.Export` (SimaticML); `ExportAsDocuments` (SIMATIC SD, V20+/V21); `GenerateSource` (SCL/STL text); VCI (GUI/Openness) | SimaticML XML; `.s7dcl` + YAML `.s7res`; `.scl/.awl/.db/.udt` | XSDs shipped in `PublicAPI\V*\Schemas` (not public online; UNVERIFIED); SD format documented in STEP 7 help [5] | Needs installed, licensed TIA product plus Openness option; Safety licence for safety *writes*, reads free [3]; DLL redistribution terms not found | SimaticML: LAD, FBD, STL, SCL, GRAPH (+F_LAD/F_FBD); SD: LAD, FBD, SCL, DB, UDT, F-DB, F-UDT; source: SCL/STL/DB/UDT | `ProgrammingLanguage` = `F_LAD`/`F_FBD`; F-signature only via `SafetySignatureProvider` API (UInt64); collective signature API V21 (UNVERIFIED) | Siemens `tia-portal-openness-code-snippets` (V19 SimaticML) [31]; many third-party repos [30][32]; AX templates [10] |

---

## 2. Rockwell Studio 5000 Logix Designer

### 2.1 Formats and manuals

- **L5X** (XML) and **L5K** (ASCII) full-project exports. Partial L5X exports exist for programs, routines, rungs, AOIs, UDTs and so on. The source is a search snippet of the Logix Designer v37 "Import and export" help; the page itself returned 403. UNVERIFIED [35].
- **Manual numbers (snippets only, UNVERIFIED):** the current Import/Export reference is **1756-RM014** (a Scribd copy shows "1756-RM014A-EN-P – March 2022", superseding **1756-RM084Z-EN-P – September 2020**) [36]. Related: 1756-PM019 *Import/Export Project Components Programming Manual*, and 1756-RM015 (Logix SIS safety reference) [37]. The Rockwell PDF URL `literature.rockwellautomation.com/.../1756-rm014_-en-p.pdf` exists but returned 403.
- **No official public XSD found.**
  - `benmusson/l5x-schema` (MIT) offers L5X XSDs of undocumented provenance [38].
  - `danomagnum/gologix` contains a Go schema with a `SafetyInfo` type (observed in code search).
  - The status of an official Rockwell XSD is UNVERIFIED.

### 2.2 Representation in L5X (observed in public sample `fanno/l5x-emulator/Plc_emulator.L5X` [12])

```
<RSLogix5000Content SchemaRevision="1.0" SoftwareRevision="37.00" TargetType="Controller"
    ExportOptions="NoRawData L5KData DecoratedData ForceProtectedEncoding AllProjDocTrans">
 <Controller ... ProcessorType="5069-L330ERMS2" MajorRev="37" ...>
  <SafetyInfo SafetyLocked="false" SignatureRunModeProtect="false" ConfigureSafetyIOAlways="false" SafetyLevel="SIL2/PLd"/>
  ...
  <Program Name="SafetyProgram" ... Class="Safety">
  <Task Name="SafetyTask" Type="PERIODIC" Rate="20" ... Class="Safety">
  <Routine Type="RLL"><RLLContent><Rung Number="0" Type="N"><Text><![CDATA[XIC(input)OTE(output);]]></Text></Rung>
  <Routine Type="ST"><STContent><Line Number="0"><![CDATA[Toggle := not Toggle;]]></Line>
  <Routine Type="FBD"><FBDContent SheetSize=... >      (graphical XML)
  <Routine Type="SFC"><SFCContent ...> (with embedded <STContent> for actions/transitions)
```

- **Safety tags:** `<Tag ... Class="Safety" ...>`, observed in several public L5X files [13].
- **Safety signature:**
  - Controller level: `<SafetyInfo SafetySignature="16#0000_0000_0000_0000"/>` (observed [13]).
  - Another sample has `SafetySignatureExists="true"`; that file may be synthetic [13].
  - Routine level: in an exploded L5X, `<Routine Name="_200_RFID_Key" Type="RLL" SafetySignature="CB935655 - AC135CFC - … - 0CA5AA32" SafetySignatureTimestamp="09/04/2024, 01:27:10.661 PM">` (observed [14]). This appears to be a per-routine/per-AOI signature tied to a safety library (`LibHdr CatalogNumber="RFID_Key"`). Its semantics are UNVERIFIED.
- **Manual snippets (UNVERIFIED):** "For L5X, this attribute is on the `<SafetyInfo>` tag element". `SafetyLocked` and `SafetySignature` are "exported only; ignored on import". `SafetyLockPassword` / `SafetyUnlockPassword` are "encrypted on export" [39].
- **Import restrictions (1756-RM015 snippet, UNVERIFIED):** "you cannot import a safety Add-On Instruction into a safety controller project that has been safety-locked or one that has a safety signature" [37]. I found **no evidence that export of safety content is blocked** when a project is safety-locked; export of signature and lock state as attributes suggests it is not. UNVERIFIED.
- **Source protection:** encoded content is "non-human readable in XML", and "the encoded content mutates with each export causing files in git to change" (Rockwell repo README [15]). Encoded AOIs block dependency ordering in the explode tool.

### 2.3 Logix Designer SDK and git-friendly formats

- **`RockwellAutomation/ra-logix-designer-vcs-custom-tools`** (official org, **MIT**) [15]:
  - `l5xplode` splits an L5X into "a structured directory of XML and text files" and re-implodes it. Each explode writes a `schema_version` into `RSLogix5000Content/export-options.yaml`.
  - `l5xgit` adds ACD conversion and Git commit, diff and restore. It is .NET 10.
  - It needs Studio 5000 and the **Logix Designer SDK** for ACD operations. Tests require "Logix Designer V38 or newer" and "Logix Designer SDK 2.2 or higher".
  - "Output formats may change"; "not accepting contributions."
  - The exploded layout appears to be `RSLogix5000Content/Programs/<Program>/Routines/<Routine>.xml` (observed in a third-party repo using it [14]; UNVERIFIED as the tool's canonical layout).
- **Logix Designer SDK** (snippets, UNVERIFIED):
  - It is for scripting "manual click-by-click tasks". It supports projects for Logix Designer v31 and later and exposes `IServiceApiClientV2` / `IControllerApiClient` (getting-results guide LDSDK-GR001, 403) [40].
  - Third-party wrappers state the Python wheel "ships with your own licensed Studio 5000 v36+ install" and that the C# client cannot be redistributed. Those statements come from the `pyldsdk` author (fetched [48]).
  - Licence terms: Rockwell's Software and Cloud Services Agreement (not read).
- **Logix Designer v38:** v38.00 lets you generate a safety signature in Program/Remote Run modes on 5590/5580/5380 (snippet, UNVERIFIED) [35].
- **FactoryTalk Design Studio** has built-in commit/push/pull version control (snippet of Rockwell docs, 403). Its file format and Logix coverage are UNVERIFIED [35].
- **"Studio 5000 compare tool":** not researched further (search budget exhausted). UNVERIFIED.

**Key facts – Rockwell**

| export mechanism | format | spec/XSD | licensing | languages | safety marking | public samples |
|---|---|---|---|---|---|---|
| Logix Designer GUI Save As/Export; Logix Designer SDK (v31+ projects) for scripted ACD→L5X; Rockwell `l5xplode/l5xgit` (V38+, SDK 2.2+) | L5X (XML, `RSLogix5000Content SchemaRevision="1.0"`); L5K (text); exploded XML/ST directory | Manual 1756-RM014 (UNVERIFIED read); no official public XSD found | SDK licence terms not read; wheel ships with licensed Studio 5000 (UNVERIFIED); VCS tools MIT | RLL (neutral text CDATA), ST (Line CDATA), FBD (XML), SFC (XML + ST CDATA) | `Class="Safety"` on Task/Program/Tag; `<SafetyInfo SafetyLocked SignatureRunModeProtect SafetyLevel SafetySignature…>`; routine-level `SafetySignature` + `SafetySignatureTimestamp` (observed) | GitHub: `fanno/l5x-emulator`, `hutcheb/acd`, `JeremyMedders/LogixLibraries`, `reh3376/acd-l5x-tool-lib`, L5Sharp tests [12][13] |

---

## 3. CODESYS

- **PLCopen XML:** the command "opens a dialog for exporting objects from a project to an XML file PLCopen format" and lists exportable device-tree objects. A known limitation: VAR_GLOBAL and VAR_GLOBAL CONSTANT must be split into separate lists [16]. The native alternative is CODESYS XML `*.export` (via Schneider/ABB CODESYS docs [49]).
  - Observed namespace in a CODESYS V3.5 SP15 export: `<project xmlns="http://www.plcopen.org/xml/tc6_0200">`, not `tc6_0201` (third-party GitHub samples [29]).
  - Forum users report that not all data round-trips (recipes, CANopen config, tasks in `addData`). Search snippet, UNVERIFIED.
- **CODESYS Git:** "CODESYS Git is part of the tool bundle CODESYS Professional Developer Edition" and uses a dedicated project storage of JSON text. Editing outside CODESYS Git is discouraged.
  - The US store shows v1.7.0.0 (15.01.2025), which needs CDS ≥ V3.5.19.30 [17].
  - The FBS page references "CODESYS Git 2.0.0.0 or later" [18]. The Git 2.0 release date is UNVERIFIED.
- **CODESYS File-Based Storage (FBS)** [18][19]:
  - Text files per object, named `<name>.<class>.<language>`, e.g. `Timer.fb.st`; subobjects go in a `Name.fb.st^/` directory.
  - ST is plain text. Graphical languages (LD/FBD/CFC/SFC) are JSON between `__BEGIN_IMPLEMENTATION('<lang>')` … `__END_IMPLEMENTATION`.
  - Metadata is JSON in a leading `(* METADATA … *)` comment. `ProjectInfo.json` and `ProjectSettings.json` sit at the root. Objects without a native format fall back to `.xml.v3`.
  - v1.1.0.0, released 25.11.2026. It needs CDS ≥ V3.5.22.0 and a **PDE subscription**. Without a licence, files open read-only.
  - The store lists PDE at €550 per user (local licence) and from €2,750 for 5 users (network licence), as shown on the fetched store page.
  - Whether safety objects are supported by FBS or Git is **not stated** (UNVERIFIED).
- **CODESYS Safety SIL3** (Safety Extension help) [20][21]:
  - One safety application object per Safety Logic node.
  - The **pin CRC** is "a CRC for all objects of the safety application" (including libraries). The object CRC identifies an object's content plus its version. CNF (configuration) and MAP (mapping) CRCs also exist.
  - Language: "Safety FBD" restricted to the PLCopen **Basic** and **Extended** levels, chosen per POU. Safety LD was not mentioned.
- **CODESYS Safety SIL2:** product page fetch failed (429). Per snippets it is a pre-certified runtime and its programming rules follow the PLCopen "General Rules for Safety-Related Function Blocks". UNVERIFIED.
- **Safety distribution:** CODESYS Safety reaches users through device manufacturers (e.g. ABB AC500-S, Schneider). UNVERIFIED; product pages not fetched.

**Key facts – CODESYS**

| export mechanism | format | spec/XSD | licensing | languages | safety marking | public samples |
|---|---|---|---|---|---|---|
| Project > Export PLCopenXML; native `.export`; CODESYS Git; File-Based Storage; scripting (not researched) | PLCopen XML (`tc6_0200` observed); JSON (Git); text+JSON (FBS) | PLCopen TC6 XSD (public); FBS format documented in help [19] | Git and FBS need a PDE subscription (€550/user/yr, store); PLCopen export in the base IDE | ST, IL, LD, FBD, CFC, SFC | Objects under a "Safety Logic" node / safety application object; pin CRC + object CRC; per-POU Basic/Extended level | CODESYS PLCopen XML on GitHub [29] |

---

## 4. Beckhoff TwinCAT 3 / TwinSAFE

- **Project files (TE1000 Source Control manual v1.4.2, 2026-08-31)** [22]:
  - Files under source control: `*.tsproj`, `*.plcproj`, `*.xti`, `*.TcTTO`, `*.TcPOU`, `*.TcDUT` and `*.TcGVL`. They can be merged "use TwinCAT Project Compare Tool."
  - `*.tmc` is not mergeable for PLC. `*.TcVis` is "Not currently supported" for merging.
  - `*.sln` and `*.suo` should not be put under source control.
  - "Independent Project File" splits I/O and other parts into `.xti` files.
- **TcPOU XML** (observed in samples [23]):
  - `<TcPlcObject Version="1.1.0.1" ProductVersion="3.1.4026.12"><POU Name=… Id="{GUID}">`.
  - `<Declaration><![CDATA[…]]>` and `<Implementation><ST><![CDATA[…]]></ST>`.
  - Methods are `<Method>` elements, each with its own declaration and implementation.
  - **LD/FBD** are stored as `<NWL><XmlArchive><Data><o t="NWLImplementationObject">…` with `<v n="DefaultViewMode">"Ld"</v>` and `BoxTreeBox` items. This is a serialized object graph with no public schema found (UNVERIFIED).
  - `<SFC>` and `<CFC>` implementation elements were also observed.
  - Beckhoff also offers "Export PLCopenXML" (Infosys command page exists; not fetched).
- **TwinSAFE, current (TwinCAT 3 Safety Editor TE9000)** – "Import and export of XML files" v1.2.0, 2025-12-16 [24]:
  - Two XML formats exist. The **"TwinCAT 3 XML format … allows you to save the project in XML format for Source Control"**, and "The XML schema … also provides the ability to create a project."
  - Versions: XML 0.24 (no XSD) → 0.27 → 0.30 → 0.31 (XSD available) → 0.32 → 0.33 (TE9000 1.5.0+, new FBs FBSequence/FBLookUpTable/FBCam).
  - Root: `<TwinCATExport Version="0.31">` with children `GeneralInformation`, `References`, `TargetSystemConfiguration`, `ApplicationConfiguration` and `TargetSystemProcessImage`. `<GeneralInformation><ProjectName/><ProjectCRC>0xFB2D</ProjectCRC><Author/>…`. Library references carry a `<Crc>`.
  - Export only works for valid projects. It is not for the TwinCAT Safety PLC Safety C variant.
  - Automation Interface: `LookupTreeItem("TISC")`, then `ProduceXml()`; set `Commands/Export/{Active,File,Format="TwinCAT 3 Xml Export Format"}`, then `ConsumeXml()`.
  - Warnings: the interface is a **T3 tool per IEC 61508**. Importing external XML disables "essential safety measures". **"This interface will be expanded in the future as part of the adaptation to cybersecurity requirements. Due to the legal situation, it is not possible to maintain the interface in its current form."**
  - Where the XSD file is shipped: UNVERIFIED. The document describes elements but the file location was not seen.
- **TwinCAT Safety PLC (Safety C), TcSafetyPLC v1.2.0, 2017** [25]:
  - Each group contains `*.grp` (group configuration), alias devices `*.sds`, and `*.h`/`*.cpp` (`<GroupName>.cpp`, `<GroupName>IoData.h`, `SafeModuleHelper.h`).
  - **CRC distribution:** "an internally calculated checksum is distributed to TwinSAFE components … verified when the TwinCAT Safety PLC starts up."
- **`.sal` (Safety Application Logic) and `.splcProj`:** named by Copia, a third party. UNVERIFIED [50].

**Key facts – Beckhoff**

| export mechanism | format | spec/XSD | licensing | languages | safety marking | public samples |
|---|---|---|---|---|---|---|
| Native per-object files (no export needed); Automation Interface; TwinSAFE XML export (GUI or `ProduceXml`) | XML per object (`.TcPOU` etc.); TwinSAFE `TwinCATExport` XML | TwinSAFE XSD for XML ≥ 0.31 (doc [24]); no public XSD for TcPOU (UNVERIFIED) | TwinCAT XAE engineering is a free download (UNVERIFIED, not fetched) | ST (CDATA), LD/FBD (NWL archive), SFC, CFC; TwinSAFE graphical FBs; Safety C (C++) | Separate safety project tree (TISC) and TwinSAFE XML; `ProjectCRC` | Many GitHub repos (TcUnit, Beckhoff-USA-Community) [23] |

---

## 5. PLCopen XML TC6 / IEC 61131-10

- **Versions:**
  - v2.0 "Official Release" and v2.01 "Official Release", dated May 08, 2009. 2.01 changes were "in the graphics in Chapter 3.8 and the remark on pragmas, as well as two type definitions changed in the schema and one attribute … should in practice not effect the upwards compatibility" [27].
  - Version history 1.0 (2005) → 2.0 (2008) → 2.01 (2009) comes from a search snippet; only 2.0 and 2.01 are confirmed [27]. A version 1.01 exists: PLCnext imports "PLCopen XML schema version 1.01" [51].
- **XSD:** `tc6_xml_v201.xsd` is downloaded from plcopen.org/downloads with no registration [26]. It has `targetNamespace="http://www.plcopen.org/xml/tc6_0201"` (verified from the file). Elements include `project/fileHeader/contentHeader` and `addData` vendor extensions throughout.
  - Coverage: types, POUs and bodies in IL, ST, LD, FBD and SFC (graphical with coordinates), plus configurations/resources. Coverage is per the spec; I did not enumerate it fully.
- **Licence:** the technical paper says "Copyright © 2003 - 2009 by PLCopen. All rights reserved." and carries a warranty disclaimer. The XSD file has **no licence header** (checked). The downloads page shows no licence terms [26][27]. **The XSD's licence is unclear and is a lawyer question.**
- **IEC 61131-10 Ed. 1.0 (2019-04-24):** "specifies an XML-based exchange format for the export and import of IEC 61131-3 projects". CHF 475; stability date 2028 [28].
  - PLCopen offers "Code Components of IEC 61131-10" as a zip containing `IEC61131_10_Ed1_0.xsd` with `targetNamespace="www.iec.ch/public/TC65SC65BWG7TF10"`, plus extension XSDs (`AddData_*`, `Extension_*`).
  - It is "not compatible to previous versions of PLCopen XML" (snippet, UNVERIFIED).
  - PLCnext Engineer exports IEC 61131-10 XML [51].
- **PLCopen Safety** (separate from XML): Basic/Extended levels and certified FB library. Used by CODESYS Safety [21] and Omron NX-SL (snippet).

**Key facts – PLCopen XML**

| export mechanism | format | spec/XSD | licensing | languages | safety marking | public samples |
|---|---|---|---|---|---|---|
| Vendor IDE export (CODESYS, TwinCAT, Machine Expert, PLCnext import) | XML `tc6_0200`/`tc6_0201`; IEC 61131-10 XML | Public XSDs (2.01 and IEC 61131-10 code components) [26] | Doc "All rights reserved"; XSD licence unstated; IEC standard paid | IL, ST, LD, FBD, SFC | None standardized (vendor `addData` only, UNVERIFIED) | esbmc regression tests, CODESYS exports on GitHub [29] |

---

## 6. Brief survey of other ecosystems

- **B&R Automation Studio:**
  - Text-based project tree: `.apj`, `.st`, `.var`, `.typ`, `.c`, `.ab`, `.il`, `.fbd`, `.ld`, `.sfc`, `.set` (Copia docs, third-party [50]).
  - Safety (SafeDESIGNER / mapp Safety): a B&R community thread and the B&R DevOps package say "the safety projects are stored in form of binaries", Git use is "not officially supported", and merging is impossible (snippets, UNVERIFIED [52]).
  - B&R "Safety+" claims an open, text-based direction (press, not read).
- **Schneider EcoStruxure Control Expert (Unity):**
  - Formats: `.STU`, `.STA`, `.ZEF`, `.XEF`. "The option to export a Unity application to a '.xef' file was removed in Unity 8." "The '.xef' file is included as part of the … '.zef'." [53]
  - M580 Safety export behaviour is UNVERIFIED.
- **Schneider EcoStruxure Machine Expert** (CODESYS-based):
  - Object export as `.export` XML, plus PLCopenXML.
  - The Machine Expert – Safety project is integrated into the main project, and import/export happens through the SLC node. Import overwrites the existing safety project (Schneider help snippet, UNVERIFIED [49]).
- **Omron Sysmac Studio:** NX-SL safety uses PLCopen safety FBs. No confirmed XML export of safety programs was found (UNVERIFIED).
- **Mitsubishi GX Works3:** the project is `*.gx3`; global labels can be exported/imported (Iconics docs snippet). No confirmed ST or safety-program text export was found (UNVERIFIED).
- **Phoenix Contact PLCnext Engineer** (official help [51]):
  - Imports PLCopen XML 1.01 and IEC 61131-10 XML. Exports IEC 61131-10 XML and AutomationML.
  - Safety data moves as a "Compressed Batch File, *.pcustx" script package. **"This special export can currently only be carried out by Phoenix Contact."**
  - The PLCopen types import is not available for safety POUs (2023.6 snippet).

---

## 7. Market-share signal (estimates only)

- **GMI (global PLC market, 2025):** Siemens "over 21.95%"; Rockwell "14.00%"; Mitsubishi "10.84%"; top five "61.96% in 2025"; Europe "accounted for 28% of 2025 revenue" [41].
- **Mordor Intelligence (Europe PLC, 2025/26):** "Siemens, Schneider Electric and Rockwell Automation together commanded 52% in 2025." Beckhoff/WAGO are mid-tier at "9% share in discrete manufacturing" (ambiguous attribution) [42].
- Neither source gives an EU *machine-builder* split. Analyst methodology is opaque.
- **Qualitative (UNVERIFIED):** Siemens dominates DACH OEMs; Rockwell's EU presence is mostly in multinational end-users and US-spec lines; Beckhoff is strong in PC-based OEMs.
- A paid ARC/Interact Analysis report would be needed for a defensible number.

---

## Cross-vendor comparison

| Ecosystem | Headless export? | Text/diff-friendly native? | Language coverage in export | Safety code identifiable in export? | Safety integrity value available | Barriers |
|---|---|---|---|---|---|---|
| Siemens TIA | Yes, via Openness (needs running TIA on Windows) | SIMATIC SD (V20+/V21) / SimaticML XML | All (SimaticML); LAD/FBD/SCL (SD) | Yes: `F_LAD`/`F_FBD`, F-DB/F-UDT | Per-block F-signature via API (UInt64); collective via V21 API (UNVERIFIED); not in files | KHP blocks opaque; Openness not for acceptance/productive use; DLL licensing unclear |
| Siemens AX | Native files | Yes (`.st`) | ST (+LAD reuse) | n/a: no F support (UNVERIFIED) | n/a | Subscription; no safety |
| Rockwell Logix | GUI; SDK (v31+ projects) | L5X XML / L5K; l5xplode | RLL text, ST, FBD XML, SFC XML | Yes: `Class="Safety"` | `SafetySignature` attrs (controller + routine level, observed) | Rockwell docs not read; SDK licence; source-protected encodings |
| CODESYS | PLCopen export; Git/FBS (PDE) | FBS text/JSON | All IEC + CFC | Safety app object under Safety Logic (format in exports UNVERIFIED) | Pin CRC / object CRC (in IDE; export UNVERIFIED) | PDE subscription; safety export unknown |
| Beckhoff | Native files; Automation Interface | Yes (XML per object) | ST text; graphical as archive | Separate TwinSAFE project; XML export | `ProjectCRC` in TwinSAFE XML | NWL archive undocumented; TwinSAFE XML interface to change |
| PLCopen XML | n/a (format) | XML | IL/ST/LD/FBD/SFC | No standard marker | No | Vendor `addData` divergence; 0200/0201/IEC namespaces |
| PLCnext | IEC 61131-10 export | XML | IEC languages | Safety only via `.pcustx` (Phoenix-only export) | UNVERIFIED | Safety export restricted |
| B&R | Native files | Yes (standard code) | ST/C/IL/graphical | Safety project binary (UNVERIFIED) | UNVERIFIED | Binary safety |

---

## Confidence per section

| Section | Confidence | Why |
|---|---|---|
| 1 Siemens Openness (V19 API, safety services, GenerateSource, KHP) | **High** | Read directly in the V19 System Manual PDF [3] |
| 1 SIMATIC SD / VCI (V21) | **High** for format and scope; **Low** for F code blocks in SD | Official V21 help [5][6][7]; F code blocks not mentioned |
| 1 Openness licensing/redistribution | **Low** | No explicit clause found; inference from CopyLocal guidance |
| 1 SIMATIC AX | **Medium** (product/layout), **Low** (safety) | Official pages + template repo; safety only from community snippet |
| 2 Rockwell L5X structure | **Medium** | Observed in public samples; manual text not readable (403) |
| 2 Rockwell SDK / licensing / safety-lock export behaviour | **Low** | Snippets and third-party only |
| 3 CODESYS storage formats | **High** (FBS/Git format), **Low** (safety export) | Official help/store pages |
| 4 Beckhoff TcPOU + TwinSAFE XML | **High** | Official PDFs read in full |
| 5 PLCopen XML | **High** (versions/namespace/XSD), **Low** (licence) | XSD and spec PDF downloaded |
| 6 Survey | **Low–Medium** | Mostly snippets; PLCnext and Control Expert fetched |
| 7 Market share | **Low** | Commercial estimates with opaque methods |

---

## Open questions

**For a lawyer (licensing):**
1. **Siemens Openness:** can a third-party commercial product reference and load `Siemens.Engineering.dll` from the customer's TIA install (CopyLocal=False) without a Siemens partner agreement? Do the TIA Portal EULA / Siemens software licensing conditions restrict automated access, or use of exported data, by third-party tools? Is any Openness-specific licence or "Openness Add-In signing" needed from V21? Get the TIA EULA and `Readme_OSS` from an install.
2. **Siemens safety disclaimer:** Siemens says Openness F-signatures are only "a first indication" and that Openness must not be used for acceptance or productive operation [3][4]. What liability position does LogicProof take if customers use its change-impact report as evidence in an EU Machinery Regulation technical file? Ensure product wording says "supporting evidence, not acceptance".
3. **Siemens royalty-free sample licence:** "only … with Siemens products" [34]. Avoid copying Siemens snippets into LogicProof except MIT-licensed source.
4. **Rockwell Logix Designer SDK:** licence terms (Software and Cloud Services Agreement); whether a third-party tool may invoke the customer's SDK; redistribution of the C# client or Python wheel (third-party says no) [48].
5. **PLCopen XSD / IEC 61131-10 code components:** may we embed and redistribute the XSDs, or code generated from them, in a commercial product? The PLCopen spec says "All rights reserved", and IEC code components usually carry IEC licence terms.
6. **CODESYS:** does reading customer FBS/Git JSON files with our own parser conflict with CODESYS licence terms? (Probably not, but confirm.) Do CI agents need PDE licences when LogicProof triggers CODESYS exports?
7. **Beckhoff:** the TwinSAFE XML interface is a "T3 tool" and is to change "due to the legal situation". What obligations apply if LogicProof only *reads* the export (likely T2 or T1 tool classification under IEC 61508-3)?

**Technical, still open:**
- Can `F_LAD`/`F_FBD` code blocks be exported to SIMATIC SD in V21/V21.1? Does any SD or SimaticML file carry the F-signature?
- V21 Openness collective F-signature API (`SafetyAdministration.ProgramSignatures`?) — confirm in the V21 Openness manual.
- Exact SimaticML XSD set per TIA version (harvest from `PublicAPI\V*\Schemas`).
- Rockwell: confirm `SafetyInfo` attributes, routine-level `SafetySignature` semantics (which controllers and versions), and whether a safety-locked project exports fully. This requires access to 1756-RM014 and the v38 help, both blocked here.
- CODESYS Safety: are safety application objects included in PLCopen XML / FBS / Git exports? Is the pin CRC exposed in any file?
- TwinSAFE: where is the XSD shipped; is `ProjectCRC` identical to the CRC shown online?
- SIMATIC AX fail-safe: official status as of Dec 2026.
- Get real customer exports (one per vendor) under NDA to validate.

---

## Implications for LogicProof

1. **Support first:** (a) **Siemens SimaticML** (all languages, F-blocks) plus **SIMATIC SD** (`.s7dcl`/`.s7res`) for V20/V21+; (b) **Rockwell L5X**, including the exploded l5xplode layout. Together these cover the EU market leader and the main US-spec alternative. Next: **TwinCAT `.TcPOU/.TcGVL/.TcDUT` + TwinSAFE XML**, then **PLCopen XML (tc6_0200/0201) / IEC 61131-10** as the generic path for CODESYS, Machine Expert and PLCnext. Defer **CODESYS FBS/Git JSON**, B&R, Omron and Mitsubishi.
2. **How to get exports:**
   - **Siemens:** ship an optional on-prem "exporter agent" (C#/.NET Framework 4.8) that runs on the customer's engineering PC. It loads `Siemens.Engineering.dll` from their install (CopyLocal=False), uses `PlcBlock.Export` and `ExportAsDocuments`, and reads `SafetySignatureProvider` values. Also accept user-provided VCI workspaces / Git repos (SD files) as a zero-install path. Detect V21 Add-In incompatibility.
   - **Rockwell:** accept L5X (or exploded directories) produced by the user. Optionally integrate the customer's Logix Designer SDK for ACD→L5X, pending licence review.
   - **Beckhoff:** read the Git repo directly. TwinSAFE needs the user, or an Automation Interface script, to produce the TC3 XML.
   - **CODESYS:** PLCopen XML export from the user. Read FBS files if present.
3. **Safety markers to rely on:**
   - Siemens: `ProgrammingLanguage` starting `F_`, F-DB/F-UDT objects, the F-runtime-group main blocks (`Main_Safety_RTG*` naming is convention only), and the per-block F-signature from the API, stored alongside the export as provenance.
   - Rockwell: `Class="Safety"` on Task/Program/Tag/AOI plus the `SafetyInfo` and routine `SafetySignature` attributes.
   - Beckhoff: the TwinSAFE project (separate tree/XML) and `ProjectCRC`.
   - CODESYS: membership under the Safety Logic / safety application object, plus the pin CRC.
   - Treat vendor signatures/CRCs as *change-detection evidence*, never as LogicProof's own acceptance claim.
4. **IR design:**
   - Normalize ladder from Rockwell neutral text, Siemens FlgNet XML / SD LAD and TwinCAT NWL archives into one LD/FBD graph model.
   - Normalize ST from SCL (tokenized `StructuredText/v4` in SimaticML vs plain text in SD/`.scl`), Logix ST and TcPOU CDATA.
   - Version-key the parsers on namespace URIs (`Interface/v4|v5`, `FlgNet/v4|v5`, `tc6_0200|0201`) and on L5X `SoftwareRevision`.
5. **Gaps to flag to customers:** know-how-protected or source-protected blocks are opaque (interface only). TwinSAFE XML and Siemens SD are evolving. AX has no safety support.

---

## Sources (all accessed 2026-12-15)

1. Siemens, TIA Portal Openness V16 System Manual (previously verified) – https://cache.industry.siemens.com/dl/files/802/109773802/att_1007204/v1/TIAPortalOpenness_en-US.pdf
2. (reserved)
3. Siemens, "Openness: API for automation of engineering workflows", System Manual 11/2023 (TIA Portal V19) – https://cache.industry.siemens.com/dl/files/886/109826886/att_1163875/v1/TIAPortalOpenness_enUS_en-US.pdf
4. Siemens, SIMATIC Safety – Configuring and Programming V20, "Hardware and Software Components" – https://docs.tia.siemens.cloud/r/en-us/v20/simatic-safety-configuring-and-programming/product-overview/hardware-and-software-components?contentId=tJSvR3AHBEIfMfa8Xct0nw
5. Siemens STEP 7 V21 help, "Exporting and importing blocks in SIMATIC SD format (S7-1200, S7-1500, S7-1200 G2)" – https://docs.tia.siemens.cloud/r/en-us/v21/creating-and-managing-blocks/exporting-and-importing-blocks-in-simatic-sd-format-s7-1200-s7-1500-s7-1200-g2/exporting-and-importing-blocks-in-simatic-sd-format-s7-1200-s7-1500-s7-1200-g2
6. Siemens, What's new in V21 – SIMATIC STEP 7 – https://docs.tia.siemens.cloud/r/en-us/v21/what-s-new-in-tia-portal/what-s-new-in-v21/simatic-step-7
7. Siemens, What's new in V21 – System functions – https://docs.tia.siemens.cloud/r/en-us/v21/what-s-new-in-tia-portal/what-s-new-in-v21/system-functions
8. Siemens, SIMATIC AX Logic Control Engineering – https://www.siemens.com/en-gb/products/simatic-ax/logic-control-engineering/
9. SIMATIC AX GitHub organisation – https://github.com/simatic-ax
10. SIMATIC AX template-app (apax.yml; template/src) – https://github.com/simatic-ax/template-app/tree/main/template and https://raw.githubusercontent.com/simatic-ax/template-app/HEAD/apax.yml
11. Siemens customer story, Barmag / SIMATIC AX – https://www.siemens.com/en-gb/customer-success-stories/barmag-simatic-ax/
12. Public L5X sample `Plc_emulator.L5X` (Logix 37.00) – https://raw.githubusercontent.com/fanno/l5x-emulator/master/Plc_emulator.L5X
13. GitHub code search results for L5X `Class="Safety"` / `SafetyInfo` (e.g. `reh3376/acd-l5x-tool-lib`, `arunvenkatadri/rungstone`, `tnunnink/L5Sharp` tests) – https://github.com/search?q=SafetyInfo+SafetySignature&type=code
14. Exploded L5X routine with routine-level SafetySignature – https://raw.githubusercontent.com/Matteo-Mantovani/TestGit/HEAD/RSLogix5000Content/Programs/SafetyProgram/Routines/_200_RFID_Key.xml
15. Rockwell Automation, ra-logix-designer-vcs-custom-tools (README) – https://github.com/RockwellAutomation/ra-logix-designer-vcs-custom-tools
16. CODESYS help, Command "Export PLCopenXML" – https://content.helpme-codesys.com/en/CODESYS%20Development%20System/_cds_cmd_export_plcopenxml.html
17. CODESYS Store, CODESYS Git – https://us.store.codesys.com/codesys-git.html
18. CODESYS Store, CODESYS File-Based Storage – https://store.codesys.com/en/codesys-file-based-storage.html
19. CODESYS help, File-Based Storage – storage format – https://content.helpme-codesys.com/en/CODESYS%20File-Based%20Storage/_fbstrge_storage_format.html
20. CODESYS Safety Extension help, Safety application (SIL3) – https://content.helpme-codesys.com/en/CODESYS%20Safety%20Extension/sil3_safetyapp.html
21. CODESYS Safety Extension help, Programming level Basic – Extended – https://content.helpme-codesys.com/en/CODESYS%20Safety%20Extension/sil3_fbd_programlevel.html
22. Beckhoff, TE1000 TwinCAT 3 Source Control, v1.4.2 (2026-08-31) – https://download.beckhoff.com/download/Document/automation/twincat3/TC3_SourceControl_EN.pdf
23. Public TcPOU samples – https://raw.githubusercontent.com/tcunit/TcUnit/master/TcUnit/TcUnit/POUs/FB_XmlControl.TcPOU ; https://raw.githubusercontent.com/Beckhoff-USA-Community/XTS_Base/HEAD/Base%20Project/PLC1/POUs/MAIN_LD.TcPOU
24. Beckhoff, TwinCAT 3 Safety Editor – Import and export of XML files, v1.2.0 (2025-12-16) – https://download.beckhoff.com/download/Document/automation/twinsafe/twincat3-safety-editor_xml-import_export_en.pdf
25. Beckhoff, TwinCAT Safety PLC documentation v1.2.0 (2017) – https://download.beckhoff.com/download/document/automation/twinsafe/TcSafetyPLC_en.pdf
26. PLCopen downloads page (XSD 2.01 zip, IEC 61131-10 code components zip) – https://plcopen.org/downloads ; XSD zip https://www.plcopen.org/download_file/force/d397ab98-6a21-47d5-9fb1-37da9e94ef34/342/ ; code components https://www.plcopen.org/download_file/force/0df46fd9-5dc4-40a9-9bcf-bee135b1c253/342/
27. PLCopen TC6, "XML Formats for IEC 61131-3", Version 2.01 Official Release (May 2009) – https://www.plcopen.org/download_file/force/df0925d6-8953-4d87-a12d-f603ad25ddc6/342/
28. IEC webstore, IEC 61131-10:2019 – https://webstore.iec.ch/en/publication/33034
29. CODESYS PLCopen XML samples using `tc6_0200` (e.g. `ScalABLE40/robin` codesys_project.xml) – https://github.com/search?q=%22plcopen.org%2Fxml%2Ftc6_0200%22&type=code
30. GitHub code search results for SimaticML `<Engineering version=…>` and namespaces (third-party repos, e.g. `mking2203/CodeGeneratorOpenness`, `bulaofen0036-coder/TIA_Portal_Openness_MCP`) – https://github.com/search?q=%22Engineering+version%3D%5C%22V21%5C%22%22&type=code
31. Siemens, tia-portal-openness-code-snippets (V19 SimaticML sample Block_2) – https://github.com/siemens/tia-portal-openness-code-snippets ; https://raw.githubusercontent.com/siemens/tia-portal-openness-code-snippets/HEAD/src/TiaPortal.Openness.CodeSnippets.Plain.Step7/PLC/ProgramBlocks/Resources/PLCBlocks/Block_2
32. Public F-block SimaticML export (V19, `F_LAD`) – https://raw.githubusercontent.com/dlevine6487/Siemens_PLC_Compare/HEAD/data/PLC_1/Program_blocks/Main_Safety_RTG1.xml
33. asckye/TIA_Portal_Openness_MCP release v2.7.25 (third-party claim on V21 safety API; search snippet only) – https://github.com/asckye/TIA_Portal_Openness_MCP/releases/tag/v2.7.25
34. Siemens Royalty-free Software licence (LICENSE.md in code-snippets repo) – https://raw.githubusercontent.com/siemens/tia-portal-openness-code-snippets/HEAD/LICENSE.md
35. Rockwell Logix Designer v37/v38 help pages (search snippets; fetch returned 403) – https://www.rockwellautomation.com/en-tr/docs/studio-5000-logix-designer/37-00/contents-ditamap/studio-5000-logix-designer/import-and-export.html ; https://www.rockwellautomation.com/en-us/docs/studio-5000-logix-designer/38-01/contents-ditamap/studio-5000-logix-designer/safety-application-protection/view-safety-status-and-signature.html ; https://www.rockwellautomation.com/en-hu/docs/factorytalk-design-studio/current/contents-ditamap/using-the-software/project-version-control.html
36. Logix 5000 Controllers Import/Export Reference Manual 1756-RM014 (Rockwell URL 403; Scribd copy via snippet) – https://literature.rockwellautomation.com/idc/groups/literature/documents/rm/1756-rm014_-en-p.pdf ; https://www.scribd.com/document/688637567/1756-rm014-en-p
37. Rockwell 1756-RM015 Logix SIS Safety Reference Manual, "Export and Import the Safety Add-On Instruction" (snippet; 403) – https://www.rockwellautomation.com/en-ua/docs/technical/logix5000/_online/1756-rm015/logix-sis-safety-reference-manual-ditamap/safety-add-on-instructions/export-and-import-the-safety-add-on-instruction.html
38. benmusson/l5x-schema – https://github.com/benmusson/l5x-schema
39. Logix Import/Export manual snippets on SafetyInfo (via search; manualzz copy 403) – https://manualzz.com/doc/9955225/logix5000-controllers-importexport-reference-manual
40. Rockwell Logix Designer SDK Getting Results Guide LDSDK-GR001 (snippet; 403) – https://literature.rockwellautomation.com/idc/groups/literature/documents/gr/ldsdk-gr001_-en-p.pdf
41. GMI, Programmable Logic Controller Market report page – https://www.gminsights.com/industry-analysis/programmable-logic-controller-market
42. Mordor Intelligence, Europe PLC Market – https://www.mordorintelligence.com/industry-reports/europe-programmable-logic-controller-plc-market
43. Siemens press, TIA Portal V21 / V21.1 (snippet) – https://press.siemens.com/global/en/pressrelease/tia-portal-v21-combines-engineering-efficiency-higher-plant-availability
44. Siemens Industry Online Support forum on SIMATIC SD (403; snippet) – https://support.industry.siemens.com/forum/GB/en/post/1251036
45. Siemens, ReadMe TIA Portal V21 Update 1 (snippet) – https://cache.industry.siemens.com/dl/files/775/109989775/att_1356373/v1/ReadMe_TIA_V21_UPD1_enUS.pdf
46. Mendix community, "Upcoming Breaking Changes in SIMATIC AX" (snippet) – https://community.mendix.com/link/spaces/simatic-ax/exchanges/929
47. Mendix community, "TIAX library development workflow and safety" (snippet; page not renderable) – https://community.mendix.com/link/space/simatic-ax/questions/143351
48. pyldsdk (third-party Python wrapper for Logix Designer SDK) – https://pypi.org/project/pyldsdk/
49. Schneider Electric Machine Expert help, Importing/Exporting Projects (snippet) – https://product-help.schneider-electric.com/Machine%20Expert/V2.1/en/mwt/mwt/_modules/ImportExportProject_SE.html
50. Copia docs, B&R supported vendor page (third-party) – https://docs.copia.io/docs/git-based-source-control/supported-vendors/bnr ; Beckhoff page https://docs.copia.io/docs/git-based-source-control/supported-vendors/beckhoff
51. Phoenix Contact PLCnext Engineer help, Importing/Exporting Project Data and Safety Data Import – https://engineer.plcnext.help/latest/ImportExport_Data.htm ; https://engineer.plcnext.help/latest/ImportExport_SafetyDataImport.htm
52. B&R community / DevOps package on SafeDESIGNER and Git (snippets) – https://community.br-automation.com/t/gitignore-file-for-as-projects/3714 ; https://br-automation-com.github.io/BnR-DevOps-Package/VersionControl_2_Sourcetree
53. Schneider Electric FAQ FA241538 (XEF/ZEF) – https://www.se.com/us/en/faqs/FA241538/

---

## Update 2026-12-15 (gap-closing pass)

Scope: gap 2 (Rockwell formats and SDK facts still `UNVERIFIED`), using only openly accessible sources. All sources accessed 2026-12-15; numbered G1–G9 (this section only).

**Access status (unchanged): Rockwell blocks automated fetches.** All rockwellautomation.com documentation pages and literature PDFs tried this pass returned **HTTP 403** to automated fetches:
- Logix Designer v38.01 "View safety status and signature";
- "Access the Safety object";
- 1756-RM012 PDF;
- the Studio 5000 Logix Designer product page;
- the Logix Designer SDK blog;
- the Software and Cloud Services Agreement page.

These are recorded as **blocked — needs manual review by the founder**. No mirrors, caches or distributor copies were used. Text below marked "snippet" comes from search-engine result summaries of the official Rockwell pages.

### Findings

**R1. Rockwell's public GitHub organisation** lists five repositories [G1]. Two are relevant:
- `ra-logix-designer-vcs-custom-tools` (MIT), already known.
- **`ra-logix-cicd` (MIT, new to us).** It is an "example CI/CD system for Logix control systems" built around Jenkins, with folders `1-production-files`, `2-cicd-config` (`1-ci-teststage`, `2-cd-deploystage`) and `3-test-report-examples`. It points to a Rockwell "Industrial DevOps: CI/CD for Logix Control Systems Application Technique" document for dependencies. Its README says nothing about the SDK version, safety, GuardLogix or signatures, and states "We are currently not accepting contributions at this time." [G2]
- Implication: Rockwell itself promotes Git, CI and test pipelines for Logix. A LogicProof "safety-impact stage" fits that pipeline shape (cf. Copia Actions, Jenkins/IndustrialFlow).

**R2. The exploded-L5X layout is now verified from Rockwell's own source code.**
- `src/L5xploderLib/L5xDefaultConfig.cs` defines the explode targets by XPath [G3]:
  - `Controller/DataTypes/*`, `Controller/Modules/*`;
  - `Controller/AddOnInstructionDefinitions/*` (with nested `Routines/*`);
  - `Controller/AlarmDefinitions/*`, `Controller/Tags/*`;
  - `Controller/Programs/*` (with nested `Tags/*` and `Routines/*`);
  - `Controller/Tasks/*`, `Controller/Trends/*`, `Controller/DataLogs/*`.
- Folder and file names come from each element's `Name` attribute, with invalid filename characters replaced by `_`.
- So `…/Programs/<Program>/Routines/<Routine>` is the tool's canonical layout. This closes the earlier "UNVERIFIED as canonical layout" note in §2.3.
- `L5xExportOptions.cs` documents the typical root `ExportOptions` value: "NoRawData L5KData DecoratedData Dependencies ForceProtectedEncoding AllProjDocTrans" [G3].
- A grep of three core source files found **no special handling** of `Class="Safety"`, `SafetyInfo` or `SafetySignature`. The tool appears to treat safety content as ordinary XML. This was a limited check, not the whole repo (`UNVERIFIED` for the full code base).
- README facts re-confirmed: "Logix Designer SDK 2.2 or higher"; "Logix Designer V38 or newer" recommended for L5X export; .NET 10; "Source-protected content is non-human readable in XML"; "encoded content mutates with each export" [G4].

**R3. L5X safety markers: no new primary evidence. They remain "observed in public samples" (§2.2).** New snippet-level facts about the controller-side **Safety object**, from Logix Designer v37/v38 "Access the Safety object" (403) [G5]:
- GSV attributes include `SafetySignatureExists`, `SafetyLockedState`, `SafetySignatureIDLong` (a 32-byte signature ID on Compact GuardLogix 5380 / GuardLogix 5580) and a 27-character signature date-time string.
- These are runtime (controller) attributes, not L5X attributes. They are relevant for **reading the running signature from the machine** (field reconciliation, MR 1.1.9 §4).

**R4. Export of safety-locked projects: still `UNVERIFIED`.**
- No openly accessible source states whether L5X/L5K export is blocked, restricted or complete when a project is safety-locked or signed.
- Snippets say:
  - a safety application counts as "Safety Secured" when it is locked or a safety signature exists;
  - on upload from a safety controller, the standard and safety applications and any safety signature are uploaded together, and the lock state follows the controller (two document versions differ in wording) [G5].
- Hypothesis unchanged: export is not blocked; lock and signature are exported as attributes.
- **Manual check needed** in 1756-RM014 (Import/Export reference) and in a hands-on test with a locked demo project.

**R5. The Rockwell safety signature is not a semantic diff** (1756-RM015 "Programmatic Changes to the Safety Application Signature", snippet) [G6]:
- Copying a safety routine between projects where a referenced tag is program-scoped in one and controller-scoped in the other changes the routine's signature.
- "nothing in the standard application is included in the safety signature".
- Each element's timestamp changes when its signature ID changes.
- Implication: signature deltas localise *where* something changed, not *whether behaviour changed*. Standard-side logic feeding safety tags is invisible to it, which is the same "standard-code boundary" gap as on Siemens.

**R6. Logix Designer SDK licensing (third-party statement; Rockwell pages 403).** Copia's public help-centre article [G7]:
- "You will require Studio 5000 v31 Professional (or Service Edition) or later";
- the SDK is "included with Studio 5000 Professional (or Service Edition) v35 or later" and "Downloadable from Rockwell";
- "You will need to be using Logix Designer SDK v2.01 or later";
- "Your Studio 5000 should be under support with Rockwell";
- the licence "must be activated as CodeMeter. (not Flexera)".

Rockwell's Software and Cloud Services Agreement page returned 403. Its snippet describes a limited, non-transferable, non-exclusive right to download and use, subject to fees and activation, with an April 2026 revision [G8]. SDK-specific terms (third-party invocation, redistribution) remain **unread → legal open question unchanged**.

Implications:
- A LogicProof Rockwell agent that drives the SDK would depend on the **customer's** Professional/Service Edition with active support and CodeMeter activation.
- The zero-install path (user-exported L5X) stays the default.
- Do not ship or redistribute SDK binaries.

**R7. FactoryTalk Design Studio safety-change rules (snippets)** [G9]:
- Safety objects (programs, routines, tags, safety I/O) cannot be created or modified when the controller is safety-locked or hardware/firmware is incompatible.
- When deploying safety changes to a controller that has a safety signature, a warning requires deleting the signature.
- Authorised roles can acknowledge and unlock.

### Confidence (updates)

| Item | Previous | Now |
|---|---|---|
| Rockwell exploded-L5X layout | UNVERIFIED | **High** (Rockwell source code) |
| L5X safety attributes | Medium (samples) | Medium (unchanged; no manual text) |
| Export of safety-locked projects | UNVERIFIED | UNVERIFIED (no source either way) |
| SDK licensing prerequisites | Low | **Low-medium** (one third-party vendor KB; consistent with earlier pyldsdk statement) |
| Safety-object runtime attributes | n/a | Medium-low (snippets, multiple regional copies) |

### Open questions (updated)

- Founder manual review: 1756-RM014 (L5X `SafetyInfo` attributes; behaviour of export when locked or signed); Logix Designer v38 help "View safety status and signature"; SDK licence text (LDSDK-GR001 + SCSA).
- Hands-on: export a safety-locked, signed GuardLogix demo project to L5X and diff it against the unlocked export.
- Does `ra-logix-cicd` (or its Application Technique) include safety-signature checks in the pipeline? The README is silent. Read the scripts and the Application Technique (Rockwell literature, probably 403).

### Sources (accessed 2026-12-15)

- G1. GitHub, RockwellAutomation organisation repositories: https://github.com/orgs/RockwellAutomation/repositories
- G2. GitHub, RockwellAutomation/ra-logix-cicd (README; `2-cicd-config` folder): https://github.com/RockwellAutomation/ra-logix-cicd ; https://github.com/RockwellAutomation/ra-logix-cicd/tree/main/2-cicd-config
- G3. Rockwell `ra-logix-designer-vcs-custom-tools` source files: https://raw.githubusercontent.com/RockwellAutomation/ra-logix-designer-vcs-custom-tools/main/src/L5xploderLib/L5xDefaultConfig.cs ; https://raw.githubusercontent.com/RockwellAutomation/ra-logix-designer-vcs-custom-tools/main/src/L5xploderLib/L5xExportOptions.cs ; https://raw.githubusercontent.com/RockwellAutomation/ra-logix-designer-vcs-custom-tools/main/src/L5xploderLib/Constants.cs
- G4. GitHub, RockwellAutomation/ra-logix-designer-vcs-custom-tools README: https://github.com/RockwellAutomation/ra-logix-designer-vcs-custom-tools
- G5. Rockwell Logix Designer help, "Access the Safety object" (v37/v38; 403, snippet only): https://www.rockwellautomation.com/en-us/docs/studio-5000-logix-designer/38-01/contents-ditamap/instruction-set/input-output-instructions/access-the-safety-object.html ; "Considerations for Upload from a Safety Controller" (snippet): https://www.rockwellautomation.com/en-us/docs/technical/logix5000/_online/1756-um543/controllogix-5580-and-guardlogix-5580-controllers-/create-a-controller-project/considerations-for-upload-from-a-safety-controller.html ; "Safety application protection" (snippet): https://rockwellautomation.com/en-dk/docs/studio-5000-logix-designer/37-00/contents-ditamap/studio-5000-logix-designer/safety-application-protection.html
- G6. Rockwell 1756-RM015, "Programmatic Changes to the Safety Application Signature" (403, snippet only): https://www.rockwellautomation.com/en-pl/docs/technical/logix5000/_online/1756-rm015/logix-sis-safety-reference-manual-ditamap/safety-signature/programmatic-changes-to-the-safety-signature.html
- G7. Copia help centre (third party), "Logix Designer SDK – no valid license": https://help.copia.io/knowledge/rslogix/logix-designer-sdk-no-valid-license
- G8. Rockwell Software and Cloud Services Agreement (403, snippet only): https://www.rockwellautomation.com/en-hu/company/about-us/legal-notices/software-cloud-services-agreement.html
- G9. Rockwell FactoryTalk Design Studio docs, "Safety-locked with Safety Changes" and "Safety Signature with Safety Changes" (403, snippets only): https://www.rockwellautomation.com/en-gb/docs/factorytalk-design-studio/current/technical-content/ftds-pm001/web_ftds-pm001-ditamap/deploy-safety-application/safety-locked-safety-changes.html ; https://www.rockwellautomation.com/en-ca/docs/factorytalk-design-studio/current/technical-content/ftds-pm001/web_ftds-pm001-ditamap/deploy-safety-application/safety-signature-safety-changes.html

## Correction note 2026-12-15 (from `08-format-samples.md`, observed in public exports)

- TIA V17 exports use `Interface/v5`, not v4.
- `FlgNet/v5` already appears in V19 and V20 exports, not only V21.
- A third-party V21 SIMATIC SD file contains a safety FB (`S7_Safety := "TRUE"`). This suggests SD can carry F code blocks. It is a single third-party file, so treat it as `UNVERIFIED` until checked on a V21 install.
- The L5X sample with `SafetySignatureExists` is synthetic, as suspected above.
- No F-signature appears in any SimaticML export observed (25 F_LAD/F_FBD files).
