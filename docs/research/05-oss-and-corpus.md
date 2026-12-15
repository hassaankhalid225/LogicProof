# 05: Open source parsers, format libraries and test corpus (Phase 0 research)

Status: draft, Phase 0. Access date for every source: **2026-12-15**.
Method: web search plus direct fetches of GitHub, docs.rs, PyPI and vendor pages. `gh api` and direct `api.github.com` calls were **refused in this environment** (HTTP 403 from the session proxy). Repo facts therefore come from the rendered github.com pages (About box, LICENSE file, commits page), read through a summarising fetch tool. Star counts are snapshots and drift. "Last activity" is the newest commit date on the repo's commits page, unless a different source is named. A cell marked `UNVERIFIED` means I did not confirm it from a primary page.
The web-search budget ran out near the end of the session. A few rows are therefore less complete than intended; they are marked.

This is not legal advice. Every licence call below is a first engineering read and needs review by counsel before code or data enters the product repo.

---

> **Lead spot-check (2026-12-15):** Independent fetches confirmed that truST/trust-platform (MIT OR Apache-2.0), IronPLC (MIT; ST, PLCopen XML, TwinCAT formats) and tree-sitter-iec61131-3-st (MIT, base ST only) exist with the licences stated. Repository licences can change; re-check them before any code is vendored.

## 1. Summary

- **No single permissive, production-grade parser covers all four of our input families** (ST/SCL text, SimaticML XML, L5X XML, PLCopen XML/TwinCAT). Building our own Rust front ends is unavoidable. Several **permissively licensed Rust projects** are strong references or reuse candidates:
  - **truST / trust-platform** (MIT OR Apache-2.0, Rust, logos + rowan + salsa). It has vendor profiles for CODESYS, TwinCAT, Siemens SCL and Mitsubishi, plus PLCopen XML import/export. Very active (commits on 2026-12-14).
  - **IronPLC** (MIT, Rust). Parses ST, PLCopen XML and TwinCAT `.TcPOU/.TcGVL/.TcDUT`. Very active (2026-12-15).
  - **radevgit/plc** (MIT, Rust). A family of small crates: `l5x` (types generated from the L5X XSD, plus an RLL/ladder parser), `plcopen` (types generated from the TC6 v2.01 XSD), `iecst`/`iec61131` (ST), `plcscl` (Siemens SCL). One maintainer, 17 stars.
  - **tree-sitter-iec61131-3-st** (MIT). An IEC 61131-3 3rd-edition ST grammar. Vendor dialects are only *planned*. Young project (15 stars).
- **The best-known open-source PLC compilers are copyleft** and should not be embedded in a proprietary on-prem product without counsel's sign-off:
  - RuSTy (LGPL-3.0, `Cargo.toml` says `LGPL-3.0`; the repo also ships GPL-3.0 COPYING)
  - MATIEC (GPL-3.0)
  - Beremiz (GPLv2+ IDE / LGPLv2+ Python runtime / GPLv3+ C runtime)
  - Blark (GPL-2.0)
  - STruC++ (GPL-3.0, runtime exception)
  - iec-checker (LGPL-3.0)
  - Python `l5x` (GPLv3+)
  - OpenPLC v3 (GPL-3.0, end of life)
- **SimaticML has no mature open-source parser.**
  - `simaticml-decoder` (MIT, Python, TIA V21 only, 8 stars) is the only one I verified. It is useful as a reference.
  - `SimaticML.NET` came up in search, but its GitHub page returned 404 (`UNVERIFIED`).
  - We will need to write our own SimaticML reader, and we need real TIA exports to test against.
- **Corpus:**
  - Permissive and committable (with notices): LogixLibraries (MIT, L5X), TcUnit (MIT, TwinCAT), TcOpen (MIT, TwinCAT, archived), PLCHaT-dataset (Apache-2.0, ST + mutants) and AutoPLC (MIT, with provenance caveats).
  - OSCAT moved to the Eclipse Foundation in 2026. *New* OSCAT work is EPL-2.0. The *legacy* OSCAT BASIC/NETWORK/BUILDING archive keeps its original custom licence: free private and business use, with distribution required to be free of charge and to credit oscat.de. That needs a lawyer's read before we commit it.
  - Siemens application examples and the Rockwell Sample Code Library carry restrictive or unclear terms. **Do not commit them.**
- **Safety-specific public code is very scarce.** I found no public corpus of fail-safe programs (F-blocks, GuardLogix safety tasks, TwinSAFE). The PLCopen Safety Part 1 spec (v2.10, free PDF) defines the standard safety function blocks, so we can write our own test programs against it. The most realistic route to a safety corpus is **self-authored projects exported from TIA Portal / Studio 5000 / TwinCAT**, plus pilot-customer projects under NDA.

---

## 2. Parsers and grammars for IEC 61131-3 ST / SCL

Licence key: P = permissive (MIT/Apache/BSD), WC = weak copyleft (LGPL/EPL), C = strong copyleft (GPL).

| Name | Lang | Licence | Last activity | Dialects / scope | Embeddable in proprietary product? | URL |
|---|---|---|---|---|---|---|
| truST (trust-platform) | Rust (logos, rowan, salsa in workspace deps) | MIT OR Apache-2.0 (P), per README and workspace `Cargo.toml` | 2026-12-14 (commits page); 246 stars | Vendor profiles: CODESYS, TwinCAT, Siemens SCL (v1 baseline, `#` locals), Mitsubishi GX Works3. PLCopen XML import/export. No SimaticML import (docs) | **Yes (P).** Strongest reuse/reference candidate. Check the `trust-syntax` crate's API stability and whether it can be used standalone | https://github.com/johannespettersson80/trust-platform |
| IronPLC | Rust | MIT (P) | 2026-12-15 (commits page); 140 stars | ST (`.st`, `.iec`), PLCopen XML, TwinCAT `.TcPOU/.TcGVL/.TcDUT`. Compiler, VM, VS Code extension, MCP server | **Yes (P).** Good reference for TwinCAT/PLCopen front ends | https://github.com/ironplc/ironplc |
| radevgit/plc: `iecst`, `iec61131`, `plcscl` crates | Rust | MIT (P) (repo LICENSE; docs.rs for `iec61131`) | Repo 2026-06-22; `iec61131` 0.7.0 released 2025-12-11; 17 stars | `iec61131`: ST "generated from the IEC 61131-3:2013 EBNF". `plcscl`: hand-written recursive-descent parser for Siemens SCL (FB/FC/DB/OB/TYPE) with security limits | **Yes (P).** Small, single maintainer; treat as reference or fork, not a critical dependency | https://github.com/radevgit/plc ; https://docs.rs/crate/iec61131/latest |
| tree-sitter-iec61131-3-st (HeytalePazguato) | tree-sitter (C/JS), Rust, Python, Go, npm bindings | MIT (P) (LICENSE file) | 2026-06-15 (release 0.1.2); 15 stars | IEC 61131-3 3rd edition ST base only; error-tolerant. TwinCAT/CODESYS/B&R/Siemens/Rockwell dialects only *planned* as separate grammars | **Yes (P).** Usable base if we choose tree-sitter; we would write the SCL/Rockwell dialect extensions ourselves | https://github.com/HeytalePazguato/tree-sitter-iec61131-3-st ; https://heytalepazguato.github.io/tree-sitter-iec61131-3-st/ |
| tree-sitter-structured-text (tmatijevich) | tree-sitter | MIT (P), (c) 2021 Tyler Matijevich | 2021-05-18; 7 stars | ST for B&R Automation Studio | Yes (P), but stale | https://github.com/tmatijevich/tree-sitter-structured-text |
| tree-sitter-structured-text (jamie8johnson fork; crates.io `tree-sitter-structured-text` 0.1.0, 2026-04-03) | tree-sitter + Rust binding | MIT (P) (LICENSE.md copies Matijevich's notice) | 1 commit; 0 stars | "Extended fork"; dialects not documented | Yes (P), but negligible maturity | https://github.com/jamie8johnson/tree-sitter-structured-text ; https://docs.rs/crate/tree-sitter-structured-text/latest |
| RuSTy (PLC-lang) | Rust (logos lexer, hand-written recursive-descent parser, inkwell/LLVM 21) | `LGPL-3.0` in `Cargo.toml` (WC); repo also ships GPL-3.0 `COPYING` (About box: "LGPL-3.0, GPL-3.0") | 2026-12-15 (commits page); 383 stars | ST, aims at IEC 61131-3 2nd edition plus extensions; CFC crate | **Caution (WC).** Statically linking LGPL Rust crates into a closed binary raises relinking obligations. Lawyer question. Fine as an external reference or test oracle | https://github.com/PLC-lang/rusty ; https://plc-lang.github.io/rusty/arch/architecture.html |
| MATIEC (Beremiz) | C/C++ | GPL-3.0 (C) (COPYING) | 2026-11-15; 121 stars | IEC 61131-3 v2 ST/IL/SFC to C | **No** (C). Use as external oracle only | https://github.com/beremiz/matiec |
| Beremiz | Python / C | IDE GPLv2+, Python runtime LGPLv2+, C runtime GPLv3+ (C) | `UNVERIFIED` (date not visible); 477 stars | IEC 61131-3 IDE; PLCopen TC6 XML native format | **No** for embedding; useful for PLCopen XML samples and XSD reference (licence of bundled XSD: open question) | https://github.com/beremiz/beremiz |
| OpenPLC v3 | C++/Python | GPL-3.0 (C) | Archived, "End of Life" notice; 1.6k stars | Uses MATIEC-derived toolchain (per third-party note, `UNVERIFIED`) | No | https://github.com/thiagoralves/OpenPLC_v3 |
| STruC++ (Autonomy-Logic) | TypeScript compiler, emits C++ | GPL-3.0 (C); runtime GPL-3.0 with runtime-library exception | 2026-12-10; 100 stars | "Broad subset of IEC 61131-3 Ed. 3 plus common CODESYS extensions" | No (C) | https://github.com/Autonomy-Logic/STruCpp |
| Blark | Python (Lark Earley grammar `iec.lark`) | GPL-2.0 (C) (LICENSE file) | 2025-12-03; 71 stars | TwinCAT `.TcPOU/.TcGVL/.tsproj/.sln`, plain `.st` | **No** for embedding. Its grammar is a useful *specification reference* only; do not copy it. External oracle OK, subject to counsel | https://github.com/klauer/blark |
| iec-checker | OCaml (+ Python tooling) | LGPL-3.0 (WC) | 2026-11-28; 109 stars | ST (MATIEC-compatible + extensions), PLCopen XML, SEL XML; 27 PLCopen coding-guideline checks | Caution (WC; OCaml). Run as external tool only. Good feature benchmark for our lints | https://github.com/jubnzv/iec-checker |
| vlsi/iec61131-parser | ANTLR4 / Java | MIT (P) (README) | Last push 2016 per ecosyste.ms snippet (`UNVERIFIED`); 46 stars; 5 commits | ST-focused ANTLR4 grammar | Yes (P), but stale and Java | https://github.com/vlsi/iec61131-parser |
| antlr/grammars-v4 | ANTLR4 | n/a | n/a | **No IEC 61131 grammar found.** Top-level listing checked only up to "dif"; the search found none. `UNVERIFIED` absence | n/a | https://github.com/antlr/grammars-v4 |
| ST LSP (pirminbleiker/st-lsp) | TypeScript (own lexer + AST parser) | MIT (P) | 2026-03-09; 0 stars | TwinCAT 3 ST, `.TcPOU/.TcGVL/.TcDUT/.TcIO`, `.plcproj` | Yes (P), TS, small | https://github.com/pirminbleiker/st-lsp |
| TcBlack (Roald87) | (C#, `UNVERIFIED`) | MIT (P) | `UNVERIFIED`; 129 stars; "alpha" | TwinCAT formatter | Yes (P); reference only | https://github.com/Roald87/TcBlack |
| Roald87/st | `UNVERIFIED` | MIT (P) | `UNVERIFIED`; 2 stars, 9 commits | ST parser (toy) | Not worth it | https://github.com/Roald87/st |
| manux81/stc | Python (PLY), executable EBNF | `UNVERIFIED` | `UNVERIFIED` | ST POUs | Unknown | https://github.com/manux81/stc |
| PLCverif (CERN) | Java/Eclipse (Xtext-based parser per 2016 paper) | EPL-2.0 per CERN/arXiv papers (one copy says "EPL-2.01"); repo licence file **not seen** (`UNVERIFIED`) | `UNVERIFIED` | Siemens STL and SCL (V5.3 / S7-300/400; partial for S7-1200/1500 per 2021 paper), formal verification | Caution (WC). Prior art for SCL parsing and verification | https://gitlab.com/plcverif-oss ; https://arxiv.org/pdf/2203.17253 |
| vscode-scl (d-ani) | TextMate grammar | `UNVERIFIED` | `UNVERIFIED` | SCL syntax highlighting only | n/a | https://github.com/d-ani/vscode-scl |

---

## 3. Format libraries (L5X, SimaticML/TIA, PLCopen XML, TwinCAT)

| Name | Format | Lang | Licence | Last activity | Notes / suitability | URL |
|---|---|---|---|---|---|---|
| `l5x` crate (radevgit/plc) | Rockwell L5X | Rust (quick-xml + serde; types generated from official L5X XSD; RLL/ladder text parser) | MIT (P) per 0.6.0 manifest (search result) and repo LICENSE | 0.6.0 released 2026-03-09; repo 2026-06-22 | **Best Rust starting point for L5X.** Has security limits for untrusted input. Small project; licence of embedded Rockwell XSD-derived types is an open question | https://docs.rs/crate/l5x/latest ; https://github.com/radevgit/plc |
| `plcopen` crate (radevgit/plc) | PLCopen TC6 XML v2.01 | Rust (generated from TC6 v2.01 XSD) | MIT (P) | 0.3.1 released 2025-12-14 | Good start for PLCopen XML | https://docs.rs/crate/plcopen/latest |
| `plceye` / `plcviz` (radevgit/plc) | L5X + PLCopen analysis / SVG call and dataflow graphs | Rust | MIT (P) | as above | Code-smell detector and dataflow viz; **closest OSS analogue to parts of LogicProof** (competitive awareness) | https://github.com/radevgit/plc ; https://docs.rs/crate/plceye/latest/source/src/lib.rs |
| L5Sharp | Rockwell L5X | C# (.NET Std 2.0 / .NET 8) | MIT (P) | 2026-10-09; 109 stars | Mature L5X object model, including tag reference search in rungs. Reference for L5X semantics | https://github.com/tnunnink/L5Sharp |
| `l5x` (PyPI, jvalenzuela) | Rockwell L5X | Python | GPLv3+ (C) | 1.7 released 2026-03-15; 54 stars | Do not embed; test-oracle use only | https://pypi.org/project/l5x/ ; https://github.com/jvalenzuela/l5x |
| simaticml-decoder (Czarnak) | Siemens SimaticML (TIA V21) LAD/FBD/SCL to SCL + JSON | Python (stdlib XML only) | MIT (P) | `UNVERIFIED` date; 64 commits; 8 stars | Only verified OSS SimaticML parser. LAD decoded via netlist; FBD "not corpus-qualified"; GRAPH/STL deferred. **Reference for our Rust SimaticML reader** | https://github.com/Czarnak/simaticml-decoder |
| SimaticML.NET (repsaj96) | SimaticML | C# | `UNVERIFIED` (GitHub page returned 404 on 2026-12-15) | `UNVERIFIED` | Mentioned in search results only | https://github.com/repsaj96/SimaticML.NET |
| TiaFileFormat (jfk-solutions) | Native TIA project files (not SimaticML) | C# | Not shown on org page (`UNVERIFIED`); sibling repos MIT | `UNVERIFIED` | Could avoid needing TIA Openness for reading projects; licence must be checked | https://github.com/jfk-solutions |
| tia-portal-xml-generator (Repsay) | Generates SimaticML for import (DB/FB/OB) | Python | `UNVERIFIED` | "about two years ago" per relatedrepos (`UNVERIFIED`) | Generator, not parser | https://github.com/Repsay/tia-portal-xml-generator |
| TiaExportBlocks (Speedstuff) | Openness-based exporter (SCL, DBs, UDTs, tag tables) | C# (`UNVERIFIED`) | `UNVERIFIED` | `UNVERIFIED` | Useful pattern for a customer-side export helper | https://github.com/Speedstuff/TiaExportBlocks |
| Siemens TIA Portal Openness (official) | SimaticML export/import API | .NET API, needs TIA Portal install and licence | Proprietary (Siemens) | n/a | Official export route; customer side runs it. Docs: | https://cache.industry.siemens.com/dl/files/802/109773802/att_1007204/v1/TIAPortalOpenness_en-US.pdf |
| mattsse/plcopen-xml | PLCopen XML v2.01 | Java | GPL-3.0 (C) | `UNVERIFIED`; 2 stars | Do not use | https://github.com/mattsse/plcopen-xml |
| Beremiz `plcopen/` | PLCopen TC6 XML (native) | Python | GPLv2+ (IDE) | see above | Reference / sample source only | https://github.com/beremiz/beremiz |
| PLCopen TC6 XML v2.01 spec + XSD | PLCopen XML | spec | PLCopen download; licence terms of XSD not checked (`UNVERIFIED`) | n/a | Normative reference; now IEC 61131-10 (paywalled) | https://www.plcopen.org/system/files/downloads/tc6_xml_v201_technical_doc.pdf |
| Blark | TwinCAT `.TcPOU/.TcGVL/.tsproj` | Python | GPL-2.0 (C) | 2025-12-03 | Oracle only | https://github.com/klauer/blark |
| IronPLC / truST / ST LSP | TwinCAT XML, PLCopen XML | Rust / Rust / TS | MIT / MIT-or-Apache-2.0 / MIT | see section 2 | Permissive TwinCAT readers to learn from | see section 2 |
| cds-text-sync (ArthurkaX) | CODESYS project <-> ST files | `UNVERIFIED` | `UNVERIFIED` | `UNVERIFIED` | Possible route for CODESYS projects later | https://github.com/ArthurkaX/cds-text-sync |

---

## 4. Corpus candidates

"Can commit?" means "commit into our proprietary product repo". **Yes*** = permissive; keep the LICENSE/NOTICE next to the files, preferably in a separate `corpus/` repo or git submodule. **Careful** = copyleft, custom or restricted terms, so counsel must decide. **No** = no licence or restrictive terms.

| Name | Content (formats, size) | Licence | Can commit? | URL |
|---|---|---|---|---|
| OSCAT legacy archive (eclipse-oscat/oscat-libs-archive) | OSCAT BASIC 1.10 to 3.36, NETWORK net100 to net135, BUILDING 1.00. `.lib`, `.exp`, CODESYS V3 `.library`, `.zip` packages for Siemens S7, PC Worx, Beckhoff, plus docs. Read-only archive (repo updated 2026-06-19) | Original OSCAT licence per library (explicitly **excluded** from EPL-2.0). OSCAT BASIC licence text (2013): "use ... is free of charge and it can be utilized for private or business purposes. Distribution ... has to be free of charge and contain a reference to ... WWW.OSCAT.DE"; also "commercial use of the description, or excerpts of it, is not permitted" | **Careful.** Internal test use looks compatible; committing or redistributing inside a paid product is ambiguous. Ask counsel. Prefer fetching at test time over vendoring | https://github.com/eclipse-oscat/oscat-libs-archive ; https://eclipse.dev/oscat/ ; licence PDF: https://us.store.codesys.com/media/n98_media_assets/files/604300-F/0/License%20Agreement.pdf |
| OSCAT (Eclipse, new work) | eclipse-oscat org currently shows only docs repos (EPL-2.0), website, archive | EPL-2.0 (WC) for current libraries and docs per eclipse.dev/oscat | Careful (EPL-2.0 is file-level copyleft; test data only, not linked into the product, is likely fine, but confirm) | https://github.com/eclipse-oscat |
| TcOscatBasic (mihaiginta) | OSCAT BASIC port to TwinCAT 3 (`.sln`, `.libcat.xml`, project folders; 112 commits; 5 stars) | "Same license as the original" (LICENSE.md), i.e. legacy OSCAT terms | Careful (as OSCAT) | https://github.com/mihaiginta/TcOscatBasic |
| brOscatLib (tkucic) | OSCAT port to B&R Automation Studio | References an "OSCAT LICENSE" file (`UNVERIFIED`; not opened) | Careful / `UNVERIFIED` | https://github.com/tkucic/brOscatLib |
| LogixLibraries (JeremyMedders) | Rockwell **L5X only**: AOIs, UDTs, sample programs (Array, CIP, Modbus TCP, PackML, ISA-18.2 alarms...). 547 commits, 142 stars. No safety AOIs mentioned | MIT (LICENSE.MD) | **Yes*** | https://github.com/JeremyMedders/LogixLibraries |
| TcUnit | TwinCAT 3 unit-test framework, TwinCAT project files (`.sln`, `.libcat.xml`); 429 stars; "stable but resting" | MIT ((c) 2018 Jakob Sagatowski and contributors) | **Yes*** | https://github.com/tcunit/TcUnit |
| TcOpen | Large TwinCAT 3 OOP framework (ST + .NET); 1,052 commits; archived 2025-03-25 | MIT | **Yes*** (archived, stable snapshot; good large TwinCAT corpus) | https://github.com/TcOpenGroup/TcOpen |
| SIMATIC AX org (Siemens, `simatic-ax`) | 70 repos of ST (SIMATIC AX dialect) libraries and app examples, e.g. lpmlv2022 (PackML ST source + tests); very active (Dec 2026) | lpmlv2022 checked: "Royalty-Free Software License v1.4", source code under MIT (s.2.2), but s.1.1 says the material "shall only be used for the development and test of software" that works with Siemens products; other repos `UNVERIFIED` | **Careful.** The field-of-use restriction plus MIT is ambiguous for a multi-vendor analyser; ask counsel. Very valuable as a *Siemens-dialect ST* corpus | https://github.com/simatic-ax ; https://github.com/simatic-ax/lpmlv2022/blob/main/LICENSE.md |
| AutoPLC benchmarks (cangkui/AutoPLC, ASE 2025) | `data/benchmarks`: oscat, lgf, competition, agents4plc sets; Siemens SCL (TIA V19) and CODESYS ST; paper reports 914 requirement-code pairs (`UNVERIFIED` vs repo) | MIT (repo LICENSE) | **Careful.** Repo is MIT, but sub-sets are derived from OSCAT, a competition and Agents4PLC, so upstream rights may not have passed. Usable internally; check provenance per subset before committing | https://github.com/cangkui/AutoPLC ; https://arxiv.org/html/2412.02410v2 |
| PLCHaT-dataset (liuliuliu401) | 46 ST reference tasks (`.st` + JSON input schemas + C harness) and 318 mutants with patch diffs; from 2024 Siemens Cup competition per search summary | Apache-2.0 (LICENSE) | **Yes*** (Apache-2.0 NOTICE). Competition provenance: confirm. Mutants are handy for change-impact tests | https://github.com/liuliuliu401/PLCHaT-dataset |
| Agents4PLC benchmark | 23 public tasks (per AutoPLC paper); NL requirement, formal spec, reference ST | Repo / licence **not found** (`UNVERIFIED`) | **No** until a licence is confirmed | https://arxiv.org/abs/2410.14209v2 |
| LLM4PLC | Project webpage (UCI), fine-tuning weights; no dataset licence found | `UNVERIFIED` | **No** | https://arxiv.org/pdf/2401.05443v1.pdf |
| plc_generation_empirical_study (warmjademe) | Benchmark programs, requirements, properties | `UNVERIFIED` | No until checked | https://github.com/warmjademe/plc_generation_empirical_study (from search result; not opened) |
| Hugging Face: Subfunction/test_dataset; zandiebear/CodeSyS-V3-Micro | ST prompt/code snippets; CODESYS training text | `UNVERIFIED` (not opened) | No until checked | https://huggingface.co/datasets/Subfunction/test_dataset ; https://huggingface.co/datasets/zandiebear/CodeSyS-V3-Micro |
| Beremiz / MATIEC / iec-checker test suites | ST, PLCopen XML test files | GPL / LGPL | **No** in product repo. Possibly fetched at CI time as external oracle data (counsel) | see section 2 |
| PLCverif test cases | Siemens SCL/STL | EPL-2.0 (`UNVERIFIED`) | Careful / `UNVERIFIED` | https://gitlab.com/plcverif-oss |
| Siemens SIOS application examples | Many TIA projects, incl. safety examples | Legal notice (seen only in secondary copies): "Sharing the application examples with third parties or copying ... is permitted only in combination with your own products"; non-exclusive, non-transferable right of use. Official SIOS wording `UNVERIFIED` | **No** (do not commit; internal evaluation only after counsel confirms) | https://support.industry.siemens.com/dokumentation/ExtendedAGB.aspx (SIOS terms, not fetched) ; secondary: https://1847.siemens.com.cn/static/statement |
| Rockwell Sample Code Library | Logic, HMI, drives code | No sample-code licence found. Site access terms (via search snippet; page returned 403) restrict downloads to customers who acquired Rockwell products; no mirroring. Contact given on help page: RASampleCode@ra.rockwell.com | **No** | https://www.rockwellautomation.com/en-be/support/product/product-downloads/sample-code-library.html ; https://www.rockwellautomation.com/en-us/company/about-us/legal-notices/terms-and-conditionsofaccess.html (403) |
| Studio 5000 bundled sample projects | Sample projects shipped with Logix Designer (file format not checked) | Software EULA (not reviewed) | No (internal export for testing only, after EULA check) | https://rockwellautomation.com/en-pr/docs/studio-5000-logix-designer/37-00/contents-ditamap/studio-5000-logix-designer/vendor-sample-projects-command.html |
| PLCopen Safety Part 1 v2.10 (spec) | 194-page PDF defining standard safety FBs (E-Stop, safety door, two-hand, muting...) | Free download; redistribution terms not checked | Do not commit the PDF; **use it to author our own** safety test programs | https://plcopen.org/system/files/downloads/plcopen_safety_part_1_version_2.10.pdf |
| Self-authored exports (recommended) | Our own TIA (SimaticML, incl. F-blocks), Studio 5000 (L5X, incl. safety task), TwinCAT/TwinSAFE, CODESYS projects | We own copyright (EULA terms on exported XML to be confirmed) | **Yes** | n/a |

---

## 5. Recommendation: reuse vs build

1. **Build our own analysis front ends in Rust.** Do not depend on a single external parser. No permissive project covers SimaticML (LAD/FBD/SCL/GRAPH/F-blocks) and L5X (RLL/ST/FBD/SFC + safety task) and ST dialects with the source-span and incremental fidelity that slicing and change-impact analysis need.
2. **Parser technology.** Prefer a **hand-written recursive-descent parser over a lossless CST** (logos lexer + rowan green/red trees, salsa for incrementality), which is the approach truST uses.
   - It gives exact spans for diffs, good error recovery, and full control over dialects (SCL `#locals`, `REGION`, Rockwell ST quirks, TwinCAT pragmas/OOP).
   - **tree-sitter remains a viable alternative** for editor and highlighting integration. The MIT `tree-sitter-iec61131-3-st` grammar is a reasonable base if we want that, but it has only the IEC base today and we would own the SCL/Rockwell dialects.
   - Decision point for the architecture doc: one parser stack or two (analysis CST + tree-sitter for UI).
3. **Evaluate truST (`trust-syntax`, `trust-plcopen`) and IronPLC seriously** (both permissive Rust, very active) as either (a) dependencies, (b) forks, or (c) design references.
   - Risks: single-author velocity (6,333 commits on truST suggests heavy and possibly AI-assisted churn), unknown API stability, and a scope (runtime, compiler) much broader than ours.
   - Spike: parse 200 real ST/SCL files with each and measure coverage, error recovery and span fidelity.
4. **XML formats.**
   - **L5X:** start from or borrow from the MIT `l5x` crate (XSD-generated types plus RLL parser). Cross-check semantics against L5Sharp (MIT).
   - **PLCopen XML:** MIT `plcopen` crate or our own serde types from the TC6 v2.01 XSD.
   - **SimaticML:** build our own quick-xml reader, using `simaticml-decoder` (MIT, Python) as a behavioural reference. Collect real exports across TIA V16 to V21, including F-blocks and safety-related attributes.
   - **TwinCAT:** own reader (XML wrapper around ST); IronPLC/truST as references.
5. **Use copyleft tools only as external test oracles**, never linked or vendored. Run them as separate, unmodified processes in CI: MATIEC, RuSTy, Blark, iec-checker, Python `l5x`. Even this should be confirmed by counsel; see open questions.
6. **Corpus strategy.**
   - (a) Commit permissive sets (LogixLibraries, TcUnit, TcOpen, PLCHaT) into a separate `logicproof-corpus` repo with licence files.
   - (b) Keep OSCAT, SIMATIC AX and AutoPLC in a "restricted, internal-only" tier pending counsel.
   - (c) Author a **safety corpus ourselves** from PLCopen Safety Part 1 FB definitions, implemented in TIA (F-FBs), Studio 5000 (GuardLogix safety task) and TwinCAT. This is where public data is weakest and where LogicProof's value lies.
   - (d) Plan NDA-based access to pilot-customer projects early.

---

## 6. Open questions for counsel (licences)

1. **LGPL-3.0 in Rust:** Can we statically link LGPL-3.0 crates (e.g. RuSTy's `plc_parser`) into a closed, on-prem binary? What relinking or object-file obligations apply, given Rust's static linking? (Current assumption: no.)
2. **GPL tools as CI oracles:** Is running unmodified GPL/LGPL tools (MATIEC, Blark, iec-checker, Python `l5x`) as separate processes in internal CI and benchmarks OK? Does shipping a customer-side "comparison mode" that invokes them change this?
3. **Reading copyleft grammars:** Does studying a GPL grammar (Blark `iec.lark`) to inform our own grammar create derivative-work risk? We need a clean-room policy.
4. **OSCAT legacy licence:** Does "distribution ... free of charge" allow storing OSCAT sources in our private repo and using them in tests of a commercial product, if we never redistribute them? What does "commercial use of the description ... not permitted" cover?
5. **EPL-2.0 (new OSCAT, PLCverif):** Is it OK to use EPL-2.0 code purely as test data?
6. **SIMATIC AX Royalty-Free Software License v1.4:** Does the field-of-use clause ("only ... for the development and test of software" that works with Siemens products) allow use as test corpus for a multi-vendor analyser? Does the MIT grant for source code in s.2.2 override it?
7. **Siemens application examples / Rockwell sample code:** Can customers' own engineers run LogicProof on them? Can we use them internally for testing? Should we approach Siemens/Rockwell for written permission?
8. **Vendor XSD schemas:** Can we embed types generated from vendor XSD schemas (Rockwell L5X XSD, SimaticML XSDs shipped with TIA Openness, PLCopen TC6 XSD) in a commercial product?
9. **Exported XML and EULAs:** Do the TIA Portal / Studio 5000 EULAs restrict how XML exported from projects *we* author may be stored or published (e.g. in a public test corpus)?
10. **Dataset provenance:** For AutoPLC (MIT) and PLCHaT (Apache-2.0), do repo licences validly cover content derived from OSCAT and competition material?
11. **MIT-only dependencies:** For MIT-only dependencies (no patent grant), is Apache-2.0 preferred when there is a choice (truST is dual MIT/Apache-2.0)?

---

## 7. Sources (all accessed 2026-12-15)

Parsers / grammars
- https://github.com/johannespettersson80/trust-platform ; https://github.com/johannespettersson80/trust-platform/commits/main ; https://raw.githubusercontent.com/johannespettersson80/trust-platform/main/Cargo.toml ; https://johannespettersson80.github.io/trust-platform/migrate/siemens/
- https://github.com/ironplc/ironplc ; https://github.com/ironplc/ironplc/commits/main
- https://github.com/radevgit/plc ; https://github.com/radevgit/plc/commits/main ; https://github.com/radevgit/plc/tree/main/plcscl ; https://docs.rs/crate/iec61131/latest
- https://github.com/HeytalePazguato/tree-sitter-iec61131-3-st ; https://github.com/HeytalePazguato/tree-sitter-iec61131-3-st/commits/main ; https://heytalepazguato.github.io/tree-sitter-iec61131-3-st/ ; https://pypi.org/project/tree-sitter-iec61131-3-st/
- https://github.com/tmatijevich/tree-sitter-structured-text ; https://github.com/tmatijevich/tree-sitter-structured-text/commits
- https://github.com/jamie8johnson/tree-sitter-structured-text ; https://docs.rs/crate/tree-sitter-structured-text/latest
- https://github.com/PLC-lang/rusty ; https://github.com/PLC-lang/rusty/commits/master ; https://raw.githubusercontent.com/PLC-lang/rusty/master/Cargo.toml ; https://plc-lang.github.io/rusty/arch/architecture.html ; https://packages.guix.gnu.org/packages/rusty
- https://github.com/beremiz/matiec ; https://github.com/beremiz/matiec/commits ; https://github.com/beremiz/beremiz
- https://github.com/thiagoralves/OpenPLC_v3
- https://github.com/Autonomy-Logic/STruCpp ; https://github.com/Autonomy-Logic/STruCpp/commits
- https://github.com/klauer/blark ; https://github.com/klauer/blark/blob/master/LICENSE ; https://github.com/klauer/blark/commits/master
- https://github.com/jubnzv/iec-checker ; https://github.com/jubnzv/iec-checker/commits/master
- https://github.com/vlsi/iec61131-parser ; https://awesome.ecosyste.ms/projects/github.com%2Fvlsi%2Fiec61131-parser
- https://github.com/antlr/grammars-v4
- https://github.com/pirminbleiker/st-lsp ; https://github.com/pirminbleiker/st-lsp/commits/main
- https://github.com/Roald87/TcBlack ; https://github.com/Roald87/st ; https://github.com/manux81/stc ; https://github.com/d-ani/vscode-scl
- https://github.com/myutzy/awesome-structured-text
- https://arxiv.org/pdf/2203.17253 ; https://gitlab.com/plcverif-oss ; https://arxiv.org/abs/2606.23870

Format libraries
- https://docs.rs/crate/l5x/latest ; https://docs.rs/crate/plcopen/latest ; https://docs.rs/crate/plceye/latest/source/src/lib.rs
- https://github.com/tnunnink/L5Sharp ; https://github.com/tnunnink/L5Sharp/commits
- https://pypi.org/project/l5x/ ; https://github.com/jvalenzuela/l5x
- https://github.com/Czarnak/simaticml-decoder ; https://pypi.org/project/simaticml-decoder/
- https://github.com/repsaj96/SimaticML.NET (404)
- https://github.com/jfk-solutions ; https://github.com/Repsay/tia-portal-xml-generator ; https://github.com/Speedstuff/TiaExportBlocks
- https://cache.industry.siemens.com/dl/files/802/109773802/att_1007204/v1/TIAPortalOpenness_en-US.pdf
- https://github.com/mattsse/plcopen-xml ; https://www.plcopen.org/system/files/downloads/tc6_xml_v201_technical_doc.pdf
- https://github.com/ArthurkaX/cds-text-sync

Corpus
- https://eclipse.dev/oscat/ ; https://github.com/eclipse-oscat ; https://github.com/eclipse-oscat/oscat-libs-archive
- https://us.store.codesys.com/media/n98_media_assets/files/604300-F/0/License%20Agreement.pdf (OSCAT BASIC licence, 2013)
- https://github.com/mihaiginta/TcOscatBasic ; https://github.com/tkucic/brOscatLib
- https://github.com/topics/l5x-schema ; https://github.com/JeremyMedders/LogixLibraries
- https://github.com/tcunit/TcUnit ; https://github.com/tcunit/TcUnit/blob/master/LICENSE ; https://github.com/TcOpenGroup/TcOpen
- https://github.com/simatic-ax ; https://github.com/simatic-ax/lpmlv2022 ; https://github.com/simatic-ax/lpmlv2022/blob/main/LICENSE.md
- https://github.com/cangkui/AutoPLC ; https://arxiv.org/html/2412.02410v2
- https://github.com/liuliuliu401/PLCHaT-dataset
- https://arxiv.org/abs/2410.14209v2 ; https://arxiv.org/pdf/2401.05443v1.pdf
- https://huggingface.co/datasets/Subfunction/test_dataset ; https://huggingface.co/datasets/zandiebear/CodeSyS-V3-Micro
- https://1847.siemens.com.cn/static/statement (secondary copy of Siemens application-example terms)
- https://www.rockwellautomation.com/en-be/support/product/product-downloads/sample-code-library.html ; https://www.rockwellautomation.com/en-be/support/product/product-downloads/application-code-library/sample-code/help.html
- https://rockwellautomation.com/en-pr/docs/studio-5000-logix-designer/37-00/contents-ditamap/studio-5000-logix-designer/vendor-sample-projects-command.html
- https://plcopen.org/system/files/downloads/plcopen_safety_part_1_version_2.10.pdf ; https://plcopen.org/node/672
