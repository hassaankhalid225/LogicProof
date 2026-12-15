# 03 — Analysis techniques for LogicProof (Phase 0 technical research)

Draft, 2026-12-15. All sources accessed 2026-12-15. Reference numbers [n] point to the list at the end. Anything I could not confirm against a primary or indexed source is marked `UNVERIFIED`. The caller had already verified three sources (Grimmer et al. SANER 2016, Ulewicz et al. ETFA 2015, PLCverif ICALEPCS 2021); they are cited but were not re-researched.

Method note: bibliographic metadata was checked against the Crossref REST API (api.crossref.org) or Semantic Scholar where publisher pages blocked access (Springer, IEEE, JKU). Full text was read where it was open (arXiv, author PDFs, Zenodo, RPTU). The web-search budget for this session ran out before two planned vendor-semantics lookups (Rockwell task model, Siemens S7-1500 OB priorities). Statements about those topics are therefore marked `UNVERIFIED` and need a follow-up.

---


> **Lead spot-check (2026-12-15):** Independent fetches confirmed four things. (1) github.com/het-P301204/interlock exists (Apache-2.0, 1 star, 22 commits) and diffs Rockwell L5X exports against a JSON safety manifest. (2) The ESBMC-PLC paper family is on arXiv (7 papers, 2026, Dantas/Cordeiro/Junior; e.g. 2606.15461, 2606.23870). (3) IEC 61131-3 Ed. 4.0 was published 2025-05-22 (IEC webstore 68533). (4) PLCverif-related claims rest on the sources cited.

## Summary

- **No published work does what LogicProof plans to do end to end.** I found nothing that slices safety I/O across ST, Siemens LAD/FBD and Rockwell ladder, diffs two versions and explains which safety functions a change affects. The closest academic lines are:
  - JKU Linz/KEBA: SDG-based change impact analysis for IEC 61131-3, built on Soot via Jimple [2][12][13].
  - KIT/TUM: regression verification of PLC versions [3][53].
  - CERN PLCverif: requirement-driven cone-of-influence reduction [4][6].
  - VetPLC: a static analysis that crosses scan cycles [31].
- **The closest artefact is a new open-source project, INTERLOCK** (Apache-2.0, all 22 visible commits dated 4 Oct 2026, 1 star) [63]. It diffs two Rockwell L5X exports against a declared safety manifest. It runs a symbolic single scan, compares firing conditions, and computes blast radius and alarm-path suppression. Its limits: ST is parsed but treated as opaque writes, FBD/SFC are not analysed, there is no task interleaving, it uses a single-scan steady-state model, and it has never been tested on a real plant export. It is a direct conceptual competitor and a useful design reference.
- **The 2026 verification research has largely moved to ESBMC.** The ESBMC-PLC family (Manchester/UFAM, arXiv June–Sept 2026 [22][23][24][25]) supports LD (PLCopen XML), ST via MATIEC, and k-induction. PLCverif is still actively maintained: EPL-2.0, commits on 2026-12-15 [5].
- **Semantics pitfalls that decide soundness:**
  - Program state carried across scans: FB statics, timers, edge memories, latches, globals, retentive data.
  - The I/O process image.
  - Execution order of LD/FBD networks.
  - Multi-task preemption.
  - Vendor-specific instructions.
  - Every 2026 tool models multitask programs as single-task or not at all [23][63].
- **IEC 61131-3 Edition 4.0 is published.** It is dated 2025-05 and replaces Ed. 3 (2013) [1]. In the Ed. 4 table of contents, ST is the only entry under "Textual languages"; Instruction List no longer appears there. Ed. 4 adds UTF-8 strings, namespaces, and mutex/semaphore synchronisation sections [1].
- **Recommendation for v1:** a vendor-neutral, provenance-preserving IR with these properties:
  - LD and FBD are folded into guarded assignments per network, in execution order.
  - FB instances are expanded as an instance tree.
  - A Scan Dependence Graph (SDG with explicit next-scan edges) supports sound backward slices from safety outputs, computed to a cross-scan fixpoint.
  - The diff has two levels: structural matching with GumTree-style AST matching on the normalised IR, then semantic comparison of per-variable Boolean/arithmetic definitions with BDD/SAT/SMT.
  - Impact is the intersection of the forward slice from the change with the backward slice from the safety outputs. The explanation is the shortest witness path.
  - Formal regression verification (ESBMC / Kind 2 / CBMC) is deferred to v2.

---

## Findings

### 1. IEC 61131-3 semantics relevant to static analysis

**Edition status (verified).**
- IEC 61131-3:2025 is "Edition 4.0 2025-05" [1].
- The foreword says it "cancels and replaces the third edition published in 2013" and is a "technical revision". The listed significant changes are "(a) inclusion of UTF-8 strings and their associated functions; (b) Annex B contains a comprehensive list of features that have been added, removed or deprecated in comparison to IEC 61131-3:2013" [1].
- FDIS 65B/1281/FDIS, RVD 65B/1291/RVD [1].
- Search results report BSI publication on 22 May 2025 and CENELEC approval of EN IEC 61131-3:2025 on 2025-06-26 (seen in search results, not opened) [1b].
- Table of contents of the sample (read directly) [1]:
  - "Textual languages" lists only Structured text (ST); no IL section appears.
  - New sections: "Synchronization of concurrent execution" (Mutex, Object-oriented mutex, Semaphore) and "Namespaces".
  - Sections relevant to analysis are present: Retentive variables (RETAIN, NON_RETAIN); Directly represented variables (%); Function blocks; Classes/Interfaces/OO features; Configuration elements → Tasks (Table 64); Graphical languages → "Evaluation of networks", "Execution control elements", LD "Order of network evaluation", FBD "Order of network evaluation"; Table 45 "Standard edge detection function blocks".
- Whether IL is formally *deleted* (Annex B.4) or only absent from the TOC could not be confirmed from the sample: `UNVERIFIED`. A practitioner blog claims Ed. 4 removes IL (seen in search, not primary).
- **Implication:** Siemens STL and Rockwell ladder are vendor languages outside the standard anyway, so LogicProof must be dialect-driven, not standard-driven.

**Semantics an analyser must model.** The standard body is paywalled and was not read; the points below are domain knowledge, cross-checked against published formal encodings where cited.

1. **Scan cycle and the process image.**
   - Each cycle copies inputs into the process image, executes programs, then writes outputs.
   - Variables keep their values between cycles, so every variable read before it is written in a scan carries a loop-carried dependence from the previous scan.
   - ESBMC-PLC/PLC+ encode this as `while(true){ inputs := nondet(); body; }` with persistent statics [22][23]. PLCverif represents inputs as nondeterministic per cycle [4].
   - Caveat: VetPLC models ST as having "no dataflow within one scan cycle" because "value changes … do not become effective until the next cycle" [31]. That holds for physical outputs written through the process image. It does not hold for internal variables, which ST/LD update sequentially within the scan; ESBMC-PLC also evaluates rungs in order [22][23]. LogicProof must model both intra-scan sequential dependences and inter-scan dependences.
   - Direct/immediate I/O access (Siemens `:P` peripheral access, Rockwell IOT/immediate instructions) and asynchronous I/O updates break the process-image assumption. Vendor specifics: `UNVERIFIED` (search budget exhausted).
2. **Tasks, priorities, preemption.**
   - IEC tasks can be cyclic or event-triggered, with priorities.
   - Whether scheduling is preemptive is implementation-dependent (my recollection of Ed. 3 2.7.2; Ed. 4 text not read: `UNVERIFIED`).
   - Lee & Bae (FM 2024) give a K-framework semantics for multitask ST with preemption. The Springer excerpt says preemption may occur after any statement, with abstraction needed to keep the semantics executable [33].
   - ESBMC-PLC+ explicitly models multitask programs as single-task [23]. INTERLOCK does not model task interleaving [63].
   - Implication: a static slicer has to treat any variable shared between tasks conservatively, with flow-insensitive cross-task edges.
3. **Retentive data and initialisation.**
   - RETAIN/NON_RETAIN (Ed. 4 section listed [1]) and vendor equivalents (Siemens retentive DB members, Rockwell tags are retentive by default; vendor details `UNVERIFIED`) mean the initial state after a warm restart is not the declared initial value.
   - Arcade.PLC's static analysis targets "PLC specific errors, e.g., during a restart" (seen in search summary of the Biallas dissertation) [9].
   - For slicing, retained variables are simply state, so they get next-scan edges. For semantic diff, a changed initial value of a retentive variable is a behavioural change only on cold start.
4. **FB instance state.**
   - Every FB instance has its own static memory, so analysis has to be instance-sensitive.
   - ESBMC-PLC+ declares FB state before the scan loop and updates each FB once per scan in rung order [23].
   - The JKU KEBA work needed points-to and call-graph analysis because IEC 61131-3 programs (CODESYS/KEBA dialects) use pointers and references heavily [10][11].
5. **Edge detection (R_TRIG/F_TRIG).**
   - Each is a one-scan pulse computed from the current input and a stored previous value [23]. The stored value is an inter-scan dependence: Q at scan k depends on CLK at k and k−1.
   - LD P/N contacts and coils (Siemens "P/N edges" in SimaticML [62]) carry a hidden memory bit operand. That operand has to be part of the IR.
6. **Timers (TON/TOF/TP) and counters.**
   - Timer outputs depend on IN, PT and elapsed time. Elapsed time is environment input, not program state.
   - ESBMC-PLC+ counts elapsed time in scans, and leaves the conversion from scan count to time to the engineer [23].
   - The 2026 LD benchmark paper reports "format and timer-semantics differences across tools" [25].
   - For dependence analysis, model a timer as `Q, ET := f(IN, PT, state, clock)`, with state carried to the next scan.
7. **SR/RS bistables and latches.**
   - SR is set-dominant and RS is reset-dominant (domain knowledge; standard text not read: `UNVERIFIED` wording).
   - Rockwell OTL/OTU and Siemens S/R coils are latches. Their output depends on its own previous value, which gives a self-loop next-scan edge.
   - simaticml-decoder reports "structural latch detection" in SimaticML LAD [62]. INTERLOCK handles TON/TOF and previous-scan values in its symbolic scan [63].
8. **LD/FBD evaluation order.**
   - The standard has explicit "Order of network evaluation" sections for LD and FBD [1].
   - In PLCopen XML, FBD blocks carry `executionOrderId` and connections use `localId`/`refLocalId` [14] (Werner's formalisation).
   - The ESBMC-PLC+ LD frontend resolves the `localId/refLocalId` graph by DFS [23].
   - SimaticML stores LAD/FBD as a `FlgNet`, "a flat netlist of parts and wires, not line-shaped rungs" [62].

### 2. Research tools and their IRs

See the tool table below. Key points:

- **PLCverif (CERN).**
  - Parses Siemens SCL/STL into Control Flow Automata (CFA) and applies requirement-specific CFA reductions that "remove parts of the program which do not influence the result of the currently checked requirement" [4].
  - Backends: NuSMV, nuXmv, Theta, CBMC [4].
  - Licence and repository: EPL-2.0 per the GitLab API on `plcverif-oss/cern.plcverif` and `cern.plcverif.plc.step7`. Repository created 2020-07-28, latest commits 2026-12-14/15 (e.g. "[PV-254] Drop the license header rule for new files") [5].
  - The ICALEPCS paper says it is "available publicly since September 2020 … under an EPL-2.0 license on GitLab". EPL-2.0 was chosen as weak copyleft that "allows to link the code to proprietary applications" [4].
  - LD/FBD are not supported natively; ESBMC-PLC+ says LD must be translated manually [23].
  - Darvas et al. argue that ST can serve as a pivot language for verification. For Siemens, LAD/FBD "can only be exported if they are translated to IL' [STL] first" [7] (2016 statement; TIA Openness has since changed this, see [62]).
- **Arcade.PLC (RWTH Aachen).**
  - Biallas, Brauer, Kowalewski, ASE 2012 [9].
  - Static analysis (value-set/interval abstract interpretation) plus ACTL/ptLTL model checking with CEGAR, "exploits knowledge of the hardware platform" [9].
  - The project host arcade.embedded.rwth-aachen.de did not resolve from this session, so availability, licence and activity are `UNVERIFIED`. It appears dormant; the last dated item I saw was the 2016 dissertation.
- **PLCreX (RPTU Kaiserslautern-Landau).**
  - Marcel Christian Werner and Klaus Schneider, MBMV 2024 [14]; dissertation defended 4 July 2025 [14b].
  - Python CLI with an AST-like "PLCreX Intermediate Model (PIM)".
  - Features: FBD→ST, FBD/ST→SCCharts, ST→Quartz, ST→SCL, an FBD optimiser, an "I/O-Impact Analysis" (`fbdia`), a test-case generator, and a bundled IEC-Checker. Input is PLCopen XML [14b].
  - GPLv3 per search snippets of the GitHub README; the GitHub page returned 404 when fetched, so the repository may have moved: `UNVERIFIED` current location.
  - The "Kühne" attribution in the brief is not supported by any source I found; the author is Werner.
- **iec-checker.**
  - OCaml (5.1+), LGPL-3.0. Parses ST (matiec dialect), PLCopen XML and SEL XML.
  - Intraprocedural CFA for unreachable code, declaration analysis, 27 PLCopen guideline checks plus out-of-bounds/unused variables/uncalled FB instances. JSON IR dump [15].
- **ESBMC-PLC / ESBMC-PLC+ / K-ESBMC** (Dantas, Cordeiro, Junior; Manchester/UFAM; arXiv 2026).
  - PLCopen XML LD → ESBMC GOTO IR. The scan cycle is a loop with nondeterministic inputs; BMC plus k-induction [22].
  - PLC+ adds ST via MATIEC `iec2c` → C, YAML property injection, and graphical LD. It encodes TON/TOF/TP, CTU/CTD and R_TRIG/F_TRIG as persistent state [23].
  - ESBMC itself is "mainly distributed under the Apache License 2.0" and lists an ESBMC-PLC LD frontend [21]. The PLC+ paper's table lists PLC+ as MIT "(via ESBMC)", which is inconsistent with [21]: licence of the PLC+ artefact `UNVERIFIED`.
  - K-ESBMC gives an executable K semantics for LD and used it to find "an unsound skip that certifies unsafe programs, and an imprecise havoc that produces spurious counterexamples" in the ESBMC-PLC translation [24].
- **K-ST.** Wang et al., IEEE TSE 2023: an executable K semantics for ST, validated against CODESYS, CX-Programmer and GX Works2 on 509 GitHub programs; found 5 bugs and 9 functional defects in the OpenPLC compiler [32].
- **LLM4PLC** (Fakih et al., ICSE-SEIP 2024, arXiv 2401.05443).
  - Iterative LLM generation steered by grammar checkers, compilers and SMV verifiers. Reports success rising from 47% to 72% (from search results) [27].
  - Repository AICPS/LLM_4_PLC: 1 commit, no licence file [27b].
- **Agents4PLC** (Liu et al., arXiv 2410.14209 v2, Dec 2024). A multi-agent generate/syntax-check/verify/debug loop. A later paper says the verification step uses PLCverif and the benchmark has 117 tasks [28][29].
- **RuSTy** (PLC-lang): an ST compiler in Rust using LLVM (inkwell). LGPL-3.0 and GPL-3.0; 383 stars; release dates not shown [16].
- **blark**: TwinCAT ST parser in Python using Lark (Earley); `lark.Tree` → dataclasses; GPL-2.0 [17].
- **MATIEC** (beremiz/matiec): `iec2c`/`iec2iec`; targets ST, IL and SFC (textual) only; GPL-3.0 [18].
- **OpenPLC_v3**: GPL-3.0, archived 4 Apr 2026, "replaced by OpenPLC Runtime v4" [19].
- **IronPLC**: Rust toolchain with semantic analyser, VS Code extension and MCP server. Inputs: ST, PLCopen XML, TwinCAT files. MIT [20].
- **Not found / `UNVERIFIED`:**
  - "ST-Checker": no paper or tool under this name located.
  - "plca" VS Code extension: not found. Related extensions found instead: IronPLC, rust-plc, vscode_siemens/plccheck (seen in search only).
  - "STVD": not researched (search budget).
- **Format-level parsers relevant to LogicProof's inputs:**
  - **simaticml-decoder** (PyPI 0.1.0–0.2.3, June–July 2026, Czarnak): decodes TIA V21 SimaticML LAD/FBD `FlgNet` netlists into a Boolean-tree IR and SCL. Every IR node keeps the source `UId`; it fails loudly on unknown parts; it recognises F-system safety boxes (ACK_GL, ESTOP1, SFDOOR, FDBACK). No licence declared in the metadata [62].
  - Rust `l5x` crate (MIT; RLL → AST, tag references) and `plceye` (L5X/PLCopen smell detector) were seen in search results [65]. Python `l5x2c` (L5X ladder → C for verification, PLY-based, work in progress) and .NET `L5Sharp` were also seen [65].

### 3. Slicing and dependence graphs for PLC code

- **Classics.**
  - Weiser, "Program Slicing", IEEE TSE SE-10(4), 1984, pp. 352–357, DOI 10.1109/TSE.1984.5010248 [35].
  - Horwitz, Reps, Binkley, "Interprocedural Slicing Using Dependence Graphs", ACM TOPLAS 1990 (PLDI 1988 version in SIGPLAN Notices). Introduces the system dependence graph with summary edges built via an attribute-grammar–style linkage graph to handle calling context [36].
- **PLC-specific.**
  - **Grimmer et al., SANER 2016** (already verified) [2]: IEC 61131-3 ASTM → Jimple → Soot, then SDG-based change impact. Follow-ups:
    - Angerer, Prähofer, Grünbacher, ICSME 2016, "Modular Change Impact Analysis for Configurable Software" [13].
    - Angerer, Grimmer, Prähofer, Grünbacher, *Automated Software Engineering* 2019: "interprocedural and configuration-aware change impact analysis … implemented using standard control flow and data flow analysis", "more precise than existing CIA approaches", evaluated on industrial product lines [12].
  - **Prähofer et al.**, IEEE TII 2017 (static analysis of IEC 61131-3 with control/data flow, call-graph and pointer analysis; large-scale industrial use) [10] and ETFA 2012 [11]. A JKU master thesis extends this to a generic framework for the CODESYS dialect (seen in search) [68].
  - **PLCverif / Darvas et al., FORTE 2014**: "general rule-based reductions and a customized version of the Cone of Influence (COI) reduction" for PLC models [6]. This is the closest published analogue to a safety-relevance slice: a backward closure from requirement variables over the intermediate model.
  - **VetPLC** (Zhang et al., IEEE S&P 2019) [31]:
    - Static use-def analysis over ST builds timed event causality graphs and treats IF-conditions as implicit event entry points.
    - It states that "ideally, we can consider an infinite chain of scan cycles and compute backward dataflow exhaustively in an iterative fashion. However, such computation is excessively expensive … we take a conservative approach and only look back for one previous cycle. As a result, our analysis may miss some dependencies."
    - Lesson for LogicProof: for a slice (a reachability set, not a path enumeration), the infinite-scan closure is just a graph fixpoint and is cheap. VetPLC's cost problem comes from enumerating event sequences, not from reachability.
  - **Gourcuff, De Smet, Faure**, WODES 2006: derives variable dependency relations over two successive PLC cycles to build compact NuSMV models (search summary; DOI verified) [58].
  - **Omron Technics vol. 55** applies control- and data-dependence slicing to IEC 61131-3 code for causal defect analysis. Seen in search; page returned 403, so details are `UNVERIFIED` [67].
- **Gap.** No paper found presents a sound, instance-sensitive, cross-scan, multi-task SDG for Siemens LAD/FBD/SCL plus Rockwell RLL. That is a genuine contribution area, and also a risk: there is no reference implementation to copy.

### 4. LAD/FBD → dataflow/IR translation

- **Darvas, Majzik, Blanco Viñuela**:
  - 2016 Mini-Symposium [7]: LD and FBD are "minor and mainly syntactic" variants of each other. Both map element-wise to IL, introducing explicit variables for implicit wires. They do not map element-wise to ST because of jumps (Siemens SCL, though, has labels and jumps). ST features such as variable array indexing cannot go back to LD/FBD.
  - Periodica Polytechnica EECS 2017, "PLC Program Translation for Verification Purposes" [8].
- **Werner and Schneider**:
  - FDL 2022 "From IEC 61131-3 Function Block Diagrams to Sequentially Constructive Statecharts"; FDL 2023 FBD optimisation; MBMV 2024 ST → Quartz/SC models.
  - The 2025 dissertation formalises the PLCopen FBD syntax (`localId`, `refLocalId`, `executionOrderId`, `formalParameter`) and proves the translations semantics-preserving [14][14b].
- **ESBMC-PLC** [22]:
  - Proves, under eight stated hypotheses, that one loop iteration equals one scan for a defined LD subset, with timer behaviour supported by evidence rather than proof.
  - "Rejects unsupported constructs" rather than approximating them.
  - K-ESBMC then found real unsoundness in that frontend [24], which shows that LD frontends need differential testing against an oracle (OpenPLC/MATIEC or K semantics).
- **simaticml-decoder** [62] (engineering artefact, not a paper) shows a practical fold of SimaticML LAD/FBD:
  - series → AND; `O` → OR; `A` → AND; fan-out; `Negated` → NOT on contacts and on individual box pins; daisy-chained coils; latch detection.
  - The design is three phases (parse → fold to IR → emit) and keeps the source `UId`.
- **Aiken, Fähndrich, Su**, TACAS 1998 (journal version STTT 2000) [34]:
  - Constraint-based (set-constraint) analysis of production Relay Ladder Logic (Rockwell-style XIC/XIO/OTE/TON).
  - Detects relay races and constant wires, combining conservative analysis with probabilistic testing.
  - Funded in part by a gift from Rockwell. It is the earliest serious static analysis of ladder logic I found.
- **Formal semantics of graphical languages**: K-ESBMC (LD in K, scan-for-scan validated against OpenPLC/MATIEC) [24]; K-ST [32]. A Blech and Ould Biha Coq semantics for IL/LD/SFC appeared in a search summary only: `UNVERIFIED` citation.
- **Diffing graphical PLC programs**:
  - Jetley et al., ETFA 2013, "An approach for comparison of IEC 61131-3 graphical programs" (ABB), DOI 10.1109/ETFA.2013.6647938 [46]. The abstract was not retrievable; a search snippet says it diffs an XML representation and maps changes back.
  - A 2015 Nedved/Vrba/Obitko paper on RSLogix 5000 XML diffing with LCS/token passing was seen only in a search snippet: `UNVERIFIED`.

### 5. AST / tree / graph differencing

- **GumTree** (Falleri, Morandat, Blanc, Martinez, Monperrus, ASE 2014, DOI 10.1145/2642937.2642982) [37]. Successors:
  - Martinez, Falleri, Monperrus, "Hyperparameter Optimization for AST Differencing", IEEE TSE 2023, DOI 10.1109/TSE.2023.3315935 [39].
  - Falleri and Martinez, "Fine-grained, accurate and scalable source differencing", ICSE 2024, DOI 10.1145/3597503.3639148 ("gumtree-simple": faster, smaller edit scripts per a third-party description) [38].
  - The GumTree repository is LGPL-3.0/GPL-3.0 [64].
- **Other tree diffs**:
  - ChangeDistiller (Fluri, Würsch, Pinzger, Gall, TSE 2007) [41].
  - Frick, Grassauer, Beck, Pinzger, ICSME 2018, "Generating Accurate and Compact Edit Scripts Using Tree Differencing" [42]. The "IJM" tool name is `UNVERIFIED` from primary text.
  - Erdweg, Szabó, Pacak, PLDI 2021, "Concise, Type-Safe, and Efficient Structural Diffing" [40]. The "truediff" tool name is `UNVERIFIED` from primary text.
  - Alikhanifard and Tsantalis, refactoring-aware AST diff built on RefactoringMiner, arXiv 2403.05939, accepted at ACM TOSEM. It lists five limitations of AST diff tools, including "matching semantically incompatible nodes" and "ignoring language cues" [43].
- **Model and diagram differencing**:
  - Kolovos, Di Ruscio, Pierantonio, Paige, CVSM 2009, a taxonomy of matching approaches [44]:
    - static identity-based;
    - signature-based;
    - similarity-based (SiDiff, similarity flooding);
    - custom language-specific.
  - Kehrer, Kelter, Taentzer, ASE 2011: semantic lifting of low-level model differences into edit operations using Henshin rules [45].
  - Deissenboeck et al., ICSE 2008: clone detection in Simulink/TargetLink dataflow models via graph matching [47].
  - LemonTree and EMF Compare: the search confirmed EMF Diff/Merge and Simulink's comparison tools exist, but I found no primary LemonTree source (`UNVERIFIED`). SiDiff appears via [44] and Kehrer et al.
- **Semantic diff / regression verification**:
  - Godlin and Strichman, DAC 2009 [54].
  - SymDiff (Lahiri, Hawblitzel, Kawaguchi, Rebêlo, CAV 2012) [55].
  - Backes, Person, Rungta, Tkachuk, "Regression Verification Using Impact Summaries", SPIN 2013 [56]: uses static change-impact to shrink equivalence queries, which matches LogicProof's slice-then-prove plan.
  - Person et al., Directed Incremental Symbolic Execution, PLDI 2011 [57].
  - PLC-specific: Beckert, Ulbrich, Vogel-Heuser, Weigl, ICFEM 2015 [53], and Ulewicz et al., ETFA 2015 [3].
- **Lesson.** Raw XML diffs of SimaticML/L5X are dominated by layout and ID noise: coordinates, renumbered UIds, wire order. Diff the normalised IR, using identity keys (block/routine/network names, tag names) first, then signature hashes of normalised expressions, then similarity (GumTree) as fallback. This is Kolovos et al.'s hybrid recommendation [44].

### 6. Change-impact analysis literature

- **Arnold and Bohner**, "Impact analysis — Towards a framework for comparison", ICSM 1993, DOI 10.1109/ICSM.1993.366933 [48]. The often-cited 1996 IEEE CS Press book *Software Change Impact Analysis* was not verified: `UNVERIFIED`.
- **Yoo and Harman**, "Regression testing minimization, selection and prioritization: a survey", STVR 2012 [49].
- **Vogel-Heuser group (TUM)**:
  - JSS 2015, "Evolution of software in automated production systems: Challenges and research directions" (Vogel-Heuser, Fay, Schaefer, Tichy) [51].
  - Vogel-Heuser and Ocker, *Control Engineering Practice* 2018: industrial survey of 68 companies on maintainability and evolvability (SWMAT4aPS+); "almost all criteria were met below expectations" [52].
  - Ulewicz and Vogel-Heuser, IEEE TASE 2018: system regression test prioritisation using runtime data plus change identification and impact analysis; testing in aPS is otherwise manual and intuition-driven [50].
  - Search results also show TUM work on automatic identification and classification of changes in IEC 61131-3 code for test selection, and FBD metrics by Wilch, Fischer et al. Not opened: `UNVERIFIED` details.
  - "MAAS" as a named method was not found: `UNVERIFIED`.
- **JKU/KEBA** CIA line [2][12][13]: variability-aware, configuration-aware CIA on an SDG. Most directly reusable for LogicProof's "which safety functions does this change affect" query.

### 7. Formal verification options for v2

| Engine | Licence (verified) | Fit |
|---|---|---|
| ESBMC | "mainly" Apache-2.0 [21] | C/C++/Python/Solidity/Java-Kotlin frontends plus an LD frontend; BMC and k-induction; active PLC research line [22][23] |
| CBMC | 4-clause BSD [61] | Bounded; PLCverif backend [4]. ESBMC-PLC+ calls it "bounded proofs" only [23] |
| Kind 2 | Apache-2.0 [61] | Lustre input; BMC, k-induction, IC3, invariant generation. Synchronous dataflow semantics fits the scan cycle closely; I found no published PLC→Lustre→Kind 2 pipeline (an SFC→Lustre semantics was seen in search only) |
| Theta | Apache-2.0 [61] | CFA/XCFA/STS; abstraction refinement; PLCverif backend [4][61] |
| nuXmv | Binary-only, non-commercial/academic use; "not distributed under LGPL" [60] | Commercial use needs an FBK licence; avoid as a default commercial dependency |
| PLCverif (platform) | EPL-2.0 [5] | Could be an external option for Siemens SCL/STL |

PLC-specific results 2023–2026:
- ESBMC-PLC: 241 variants; 127 proved safe versus 2 for ESBMC on MATIEC-generated C. "All k-induction proofs closed at k = 2, and properties that depend on longer execution histories remained unproved" [22].
- ESBMC-PLC+: reports 400–2000× speedups over the nuXmv BDD backend on timer programs [23].
- LD benchmark: 50 programs, 83 variants, SV-COMP witnesses [25].
- LLM loops: LLM4PLC [27], Agents4PLC [28], SemaPLC (verified-pass rate 72.6% over 117 + 65 tasks; KUKA iiQworks) [29].
- SPECPLC: hardware-aware safety specification generation plus fuzzing over 190 ST programs and 14 PLC hardware models [30].

---

## Table of research tools

| Name | Org | IR | Languages | Analyses | Licence | Last activity | Source |
|---|---|---|---|---|---|---|---|
| PLCverif | CERN | CFA (control flow automata) | Siemens SCL, STL (TIA/STEP 7) | Model checking via NuSMV/nuXmv/Theta/CBMC; requirement-driven COI reductions; assertion and pattern requirements | EPL-2.0 | Commits 2026-12-15 (GitLab API) | [4][5][6] |
| Arcade.PLC | RWTH Aachen (Embedded Software Lab) | Internal; value-set/interval abstract domains | ST, SFC (per search summary); "languages used in industry" | Abstract interpretation bug finding, ACTL/ptLTL MC with CEGAR | `UNVERIFIED` (host unreachable) | Probably dormant (2016 dissertation) `UNVERIFIED` | [9] |
| PLCreX | RPTU Kaiserslautern-Landau (Werner, Schneider) | PIM (AST-like) | PLCopen XML FBD, ST | FBD optimisation, FBD/ST → ST/SCL/Quartz/SCCharts, I/O-impact analysis, test-case generation, bundled IEC-Checker, NuSMV | GPLv3 (search snippet) | Dissertation July 2025; repo location `UNVERIFIED` (404) | [14][14b] |
| iec-checker | iec-checker org | Internal AST/CFA; JSON dump | ST (matiec dialect), PLCopen XML, SEL XML | 27 PLCopen checks, unreachable code, unused vars, OOB, uncalled FB instances | LGPL-3.0 | Not shown | [15] |
| ESBMC-PLC / PLC+ | Univ. Manchester / UFAM | ESBMC GOTO IR (LD); C via MATIEC (ST) | LD (PLCopen XML, textual), ST/SCL | BMC, k-induction, YAML properties, FB state encodings | ESBMC Apache-2.0; artefact licence `UNVERIFIED` | arXiv v2 28 Oct 2026 | [21][22][23] |
| K-ESBMC | Univ. Manchester / UFAM | K semantics | LD | Executable semantics, differential testing of verifier frontends, kprove | Paper CC BY 4.0; code `UNVERIFIED` | arXiv Jul 2026 | [24] |
| K-ST | Wang et al. (affiliation `UNVERIFIED`) | K semantics | ST | Executable semantics; compiler conformance testing | Repo wkyml/K-ST (licence `UNVERIFIED`) | TSE 2023 | [32] |
| VetPLC | Cornell/UIUC/UMich | Timed event causality graph | ST (+ robot code) | Use-def over 1 previous scan; event-sequence generation for safety vetting | Not stated | S&P 2019 | [31] |
| JKU/KEBA analyser | JKU Linz / KEBA / SCCH | ASTM → Jimple; Soot SDG | KEBA KemroIEC, CODESYS dialect | Static checks, points-to, call graph, change impact | Proprietary/research | 2016–2019 papers | [2][10][12] |
| LLM4PLC | UC Irvine / Siemens | n/a (LLM pipeline) | ST | LLM + grammar/compiler/SMV loop | No licence file | 1 commit | [27][27b] |
| Agents4PLC | Zhejiang Univ. et al. | n/a | ST | Multi-agent generate/verify (PLCverif per [29]) | `UNVERIFIED` | arXiv v2 Dec 2024 | [28] |
| RuSTy | PLC-lang | AST → LLVM IR | ST | Compilation, diagnostics | LGPL-3.0 / GPL-3.0 | Not shown (1,833 commits) | [16] |
| blark | klauer | lark.Tree → Python dataclasses | TwinCAT ST, .TcPOU/.tsproj | Parsing, formatting | GPL-2.0 | Not shown | [17] |
| MATIEC | Beremiz | AST → C (iec2c) | ST, IL, SFC (textual) | Compilation | GPL-3.0 | Not shown | [18] |
| OpenPLC v3 | Autonomy Logic (thiagoralves) | uses MATIEC (not stated on page) | IEC languages via editor | Runtime | GPL-3.0 | Archived 2026-04-04 | [19] |
| IronPLC | ironplc | Rust AST/semantic model | ST, PLCopen XML, TwinCAT | Semantic checks, VS Code, MCP server | MIT | Not shown (2,492 commits) | [20] |
| simaticml-decoder | Czarnak (individual) | Boolean tree + assignments with UId provenance | SimaticML LAD/FBD/SCL (TIA V21) | Folding, cross-reference, latch detection | Not declared | v0.2.3, 2026-07-20 | [62] |
| INTERLOCK | het-P301204 (individual) | Vendor-neutral model; hash-consed Boolean expressions | Rockwell L5X (RLL semantic; ST opaque) | Symbolic single scan, firing-condition diff, blast radius, alarm-path suppression, SARIF | Apache-2.0 | All 22 commits dated 2026-10-04 | [63] |
| ST-Checker | ? | ? | ? | ? | ? | Not found | `UNVERIFIED` |
| plca (VS Code) | ? | ? | ? | ? | ? | Not found | `UNVERIFIED` |
| STVD | — | — | — | — | — | Not researched | `UNVERIFIED` |

---

## Unsolved problems (from limitations and future-work sections)

1. **State-space explosion from numeric variables.** A nondeterministic 16-bit input gives 2^16 values; CEGAR/SMT help but simplification is "under investigation" [4]. ESBMC-PLC+ needed k-induction to avoid nuXmv BDD timeouts [23].
2. **No generic compositional method for large PLC projects.** "Different compositional verification approaches have been analysed but no generic method has been found yet" [4].
3. **Counterexample comprehension.** Counterexamples on interacting variables are large; PLCverif investigates pointing users to code locations that affect the assertion [4]. This is exactly a slicing/explanation problem.
4. **Graphical-language and feature coverage.**
   - ESBMC-PLC+ LD lacks REAL/FLOAT, strings, arrays and multiple POUs [23].
   - MATIEC targets only textual ST/IL/SFC [18].
   - PLCverif has no LD [23].
   - INTERLOCK does not analyse ST/FBD/SFC semantically [63].
5. **Vendor dialects and vendor FBs.**
   - Unsupported vendor FBs fall back to nondeterministic over-approximation, "which can yield spurious SAFE results" [23].
   - The ST frontend depends on a specific MATIEC commit [23].
   - Siemens SCL support is future work for ESBMC-PLC+ [23].
   - The standard is ambiguous and vendors resolve it differently [7].
6. **Multitask/preemption.**
   - Modelled as single-task in ESBMC-PLC+ [23].
   - Not modelled in INTERLOCK [63].
   - A preemption-complete semantics blows up (preemption after any statement) [33].
7. **Timer semantics.** Engineers must convert timers to scan counts by hand [23]; timer semantics differ across tools [25].
8. **Unverified translation frontends.** Real unsound and imprecise bugs were found by differential semantics testing [24].
9. **Long-history properties.** Properties depending on longer execution histories remained unproved with k-induction [22].
10. **Cross-scan dependence precision vs. cost.** VetPLC limits itself to one previous scan and admits it "may miss some dependencies" [31].
11. **Benchmarks and real-plant validation are scarce.** The 2026 LD benchmark claims to be the first [25]. INTERLOCK "has never been tested against an export from a real plant" [63]. ESBMC-PLC+'s evaluation is 18 benchmarks with one original ST program [23].
12. **Environment, physical and hardware context.** Safety depends on event timing [31] and on hardware-specific constraints [30]. INTERLOCK excludes transients, first-scan behaviour, watchdogs and process safety time [63].
13. **Variability and configuration.** Variant-rich control software needs configuration-aware CIA [12][13].
14. **Semantic diffing of graphical programs.** Text diffs cannot capture semantic change in graphical programs (Jetley et al., per search snippet [46]). Little follow-up work was found.
15. **Manual, intuition-driven regression testing in automation** [50], and below-expectation maintainability maturity in industry [52].

---

## Recommended technical approach for LogicProof v1

### A. IR design ("LPIR")

1. **Three layers.**
   - **(i) Project model:** configuration → resources/CPUs → tasks/OBs (type, priority, period, event) → program instances → routine/POU calls. Includes the symbol table: globals, DB/UDT members, Rockwell controller/program tags, aliases, I/O addresses, retentive flags, safety flags (F-DBs, safety tasks). The data model must not assume a single task; per-task assignment of POUs is required.
   - **(ii) POU body IR:** a CFG of guarded assignments in three-address/SSA-friendly form. Expressions are hash-consed DAGs, as in INTERLOCK [63].
   - **(iii) Provenance:** every node carries source anchors (file hash, XML path/UId/localId, rung number, ST line/col). simaticml-decoder [62] and INTERLOCK [63] both make provenance a first-class invariant. It is essential for explanation paths and audit evidence.
2. **Lowering LD/FBD.**
   - Fold each network into ordered guarded assignments: series → AND, parallel → OR, negation per pin, coils → assignment, S/R coils and OTL/OTU → latch assignments `x := x ∨ cond` / `x := x ∧ ¬cond`.
   - Follow `executionOrderId` (PLCopen) or network order (SimaticML/L5X).
   - Make implicit wires and edge-memory bits explicit variables [7][14b][62].
   - Siemens SCL/STL and Rockwell ST lower into the same CFG.
   - STL needs accumulator and status-word modelling [7]. Consider deferring STL to v1.x or treating it conservatively.
3. **FB/AOI instances.**
   - Expand an instance tree: one node per instance path, because PLC programs have finite, static instance sets and normally no recursion. This gives instance-sensitivity for free.
   - Keep per-type summaries (HRB summary edges [36]) as an optimisation for very large libraries.
   - Multi-instance and parameter-instance FBs, and Rockwell InOut parameters, need alias handling.
4. **Standard and vendor instruction catalogue as data.** For each instruction record def/use sets, state carried across scans, and time/IO dependence. Examples:
   - TON: `Q, ET ← f(IN, PT, state, clock)`.
   - R_TRIG: `Q ← f(CLK, M)`, `M' ← CLK`.
   - Unknown instructions default to "all outputs depend on all inputs plus a fresh opaque state" and are reported as a coverage gap. Never treat them as identity or no-op; see the spurious-SAFE risk [23].
5. **Memory model.**
   - Field-sensitive for structs/UDTs/DBs.
   - Arrays are index-insensitive unless the index is constant.
   - Indirect addressing (Siemens ANY/VARIANT/pointers/`DB[x].DW[y]`, Rockwell indirect `[tag]`, and Rockwell alias chains) resolves to a region-level "may-write". JKU needed points-to analysis for exactly this [10][11].

### B. Dependence graph and slicing algorithm ("Scan Dependence Graph", ScanDG)

- **Nodes:** IR statements and instruction instances, plus variable-version nodes at scan boundaries.
- **Edges:**
  - (a) intra-scan data dependence via reaching definitions, sequential within a task;
  - (b) control dependence: IF/CASE guards, rung conditions as guards, EN/ENO, jumps/labels, MCR zones;
  - (c) **next-scan edges** from the last definitions of a variable in scan k to its upward-exposed uses in scan k+1, for every persistent variable: globals, FB statics, timers, edges, latches, retentive data, outputs read back;
  - (d) **cross-task edges:** any definition in task A reaches any use in task B, flow-insensitively, whenever B can run between A's definitions (with preemption assumed unless the vendor model proves otherwise);
  - (e) I/O edges: the process-image read at scan start, written at scan end, plus immediate-I/O exceptions.
- **Slice.** The safety-relevance set is the backward reachability closure from the safety outputs (and safety-function sub-goals, e.g. trip condition, alarm) over all edge types. This is a plain fixpoint, so the "infinite chain of scans" that VetPLC avoided [31] costs nothing extra. It is sound by construction, up to IR coverage.
- **Optional precision.** Context-sensitivity via the instance tree, and a "chop" (forward slice from inputs intersected with backward slice from outputs) for explanation.
- **Soundness rule.** Anything the frontend cannot model widens the slice and is reported as a gap. Precedents: INTERLOCK's UNDECLARED/NOT_ANALYZED and PARTIAL_COVERAGE verdicts [63], and PLCverif's sound COI reductions [4][6].

### C. Handling scan cycles conservatively

- Treat one scan as a transition function. Slicing uses the cross-scan closure, with no bound on scan count.
- First-scan and warm-restart behaviour is modelled by marking retentive and initialised variables. Changes to initial values or retain flags are classified as "cold-start/restart-only" impact.
- Timers depend on a clock input. Changed presets are reported as "timing change", in the spirit of INTERLOCK's preset comparison [63]. v1 does no time reasoning beyond dependence.

### D. Diff approach

1. **Parse both versions into LPIR, then normalise:**
   - strip layout, coordinates and UIds;
   - canonicalise commutative operators;
   - resolve aliases;
   - inline constant parameters.
2. **Match.**
   - First by identity: qualified POU/routine/network/tag names, plus stable rung comments.
   - Then by signature: normalised expression hashes per assignment target.
   - Then by similarity: GumTree-style top-down/bottom-up matching on the normalised expression trees [37][38]. Follows the hybrid strategy in [44].
   - Detect moves and renames, e.g. tag renames via def/use-graph isomorphism.
3. **Semantic classification per changed target.**
   - Compare the per-scan transition relation of each assigned variable using BDDs or SAT for Boolean logic (INTERLOCK limits exhaustive enumeration at 2^20 [63]) and SMT for arithmetic.
   - Output classes: unchanged (refactor), strengthened, weakened, mixed, always/never firing.
   - This matches the user-facing verdicts INTERLOCK found useful [63].
4. **Impact.**
   - Seeds are the changed definitions and uses.
   - Affected safety functions are those whose backward slice in v1 or v2 contains a seed. Also report changes in each safety output's dependency set (an added bypass input, a removed interlock input).
5. **Explanation path.** The shortest (or minimal-edge-weight) path in the ScanDG from the seed to the safety output. Each hop is labelled intra-scan, next-scan, cross-task or via instance X, with a source anchor. This addresses the counterexample/explanation problem PLCverif lists [4].
6. **v2 regression verification.**
   - Encode both versions' scan functions with shared nondeterministic inputs and prove k-scan equivalence or a property-preserving refinement per safety output. Precedents: Ulewicz/Beckert [3][53], impact-summary reduction [56].
   - Use ESBMC k-induction (Apache-2.0) [21][22] or Kind 2 via a Lustre encoding (Apache-2.0) [61].

### E. Validation strategy

- Differential-test the frontends against an independent oracle: OpenPLC/MATIEC execution and the K semantics, as K-ESBMC did [24][32].
- Use the 2026 LD benchmark corpus [25] and K-ST's 509 GitHub ST programs [32] as parser and semantics regression suites.
- Seek real anonymised plant exports early. INTERLOCK's lack of real-plant testing [63] is the main credibility weakness to avoid.

---

## Confidence

- **High:** IEC 61131-3 Ed. 4 date and status; PLCverif licence and activity; the ESBMC-PLC family's content and limitations; INTERLOCK's feature set and limits; classic slicing and diffing references (DOIs via Crossref); VetPLC's cross-scan treatment (read in full text).
- **Medium:** tool activity where repository pages showed no dates (RuSTy, blark, iec-checker, IronPLC); PLCreX licence and location; Arcade.PLC status; Agents4PLC's use of PLCverif (secondary source).
- **Low / `UNVERIFIED`:** vendor-specific task, preemption, retentive and immediate-I/O semantics (search budget exhausted); ST-Checker, plca, STVD, LemonTree, MAAS; the Omron slicing article; IL deletion status in Ed. 4 Annex B.

## Open questions

1. Siemens S7-1500 and Rockwell Logix task/OB preemption and process-image rules: need vendor manuals (Siemens "S7-1500 cycle and response times"; Rockwell "Logix 5000 Controllers Tasks, Programs, and Routines"). Not fetched.
2. Ed. 4 Annex B: exactly which features were removed or deprecated (IL? `%` addressing changes?). This requires the purchased standard.
3. Does the SimaticML schema in TIA V19–V21 export F-block (Safety Advanced) logic fully, or are F-blocks protected/encrypted in exports? This decides whether safety programs themselves can be analysed or only standard-program interactions with them.
4. Rockwell GuardLogix safety tasks in L5X: same question.
5. Is the PLCreX I/O-impact analysis (`fbdia`) a dependence-based slice? Not described in the text I read.
6. Licence of the ESBMC-PLC+ artefact (MIT vs Apache-2.0) and of simaticml-decoder (undeclared).
7. Is INTERLOCK an active project or a one-off? It is a single author, all commits on one day, 1 star.

## Implications for LogicProof

- **Positioning.** The academic SOTA is verification-centric (PLCverif, ESBMC-PLC+). It is weak on Siemens LAD/FBD and Rockwell RLL coverage, multi-task semantics and explanation. A sound, multi-vendor slicer with diff and explanation fills a real gap. INTERLOCK shows the product concept: safety manifest, firing-condition diff, SARIF/CI gating. It is Rockwell-only and single-scan.
- **Soundness posture.** Be explicit that v1 is a sound over-approximating dependence analysis with declared coverage gaps, not formal verification. Unknown constructs must widen, never drop. This is the central lesson from [23][24][63].
- **Licensing.** Prefer Apache-2.0/MIT/BSD components: ESBMC, Kind 2, Theta, CBMC, IronPLC.
  - Avoid nuXmv for commercial use without an FBK licence [60].
  - GPL components (MATIEC, RuSTy, blark, GumTree, OpenPLC) should be external processes or reimplemented to keep the core licence flexible.
  - EPL-2.0 (PLCverif) is weak copyleft and linkable [4].
- **Engineering priorities, in order:**
  1. SimaticML LAD/FBD and L5X RLL frontends with provenance, differentially tested.
  2. Instruction catalogue with def/use and state semantics, starting with TON/TOF/TP, R_TRIG/F_TRIG, SR/RS, CTU/CTD and Siemens F-system blocks.
  3. ScanDG with next-scan and cross-task edges.
  4. Normalised-IR diff with BDD/SAT semantic classification.
  5. Explanation paths.
  6. v2 equivalence proofs per safety output.

---

## References

All accessed 2026-12-15. "(Crossref)" means title/authors/venue/year confirmed via the api.crossref.org record for that DOI.

1. IEC. *IEC 61131-3:2025 Programmable controllers – Part 3: Programming languages*, Edition 4.0, 2025-05. Sample (foreword + TOC) read at https://cdn.standards.iteh.ai/samples/iec/iec-61131-3-2025/147ba9c730934a119d196fa0473464f8/iec-61131-3-2025.pdf ; catalogue https://webstore.iec.ch/en/publication/68533
   1b. Search-result listings for publication dates: BSI https://knowledge.bsigroup.com/products/programmable-controllers-part-3-programming-languages ; EN IEC 61131-3:2025 https://standards.iteh.ai/catalog/standards/clc/22c5055d-d4da-4264-8716-4387b63814af/en-61131-3-1993 (snippets only).
2. Grimmer, A.; Angerer, F.; Prähofer, H.; Grünbacher, P. "Supporting Program Analysis for Non-Mainstream Languages: Experiences and Lessons Learned." SANER 2016. DOI 10.1109/SANER.2016.15 (pre-verified by caller). https://doi.org/10.1109/SANER.2016.15
3. Ulewicz, S.; Vogel-Heuser, B.; Ulbrich, M.; Weigl, A.; Beckert, B. "Proving equivalence between control software variants for Programmable Logic Controllers." IEEE ETFA 2015. DOI 10.1109/ETFA.2015.7301603 (pre-verified; Crossref). https://formal.kastel.kit.edu/beckert/pub/etfa2015.pdf
4. Lopez-Miguel, I. D.; Tournier, J-C.; Fernandez, B. "PLCverif: Status of a Formal Verification Tool for Programmable Logic Controller." ICALEPCS 2021, doi:10.18429/JACoW-ICALEPCS2021-MOPV042; arXiv:2203.17253 (pre-verified; full text read). https://arxiv.org/abs/2203.17253
5. PLCverif GitLab group `plcverif-oss` and GitLab API records for `cern.plcverif`, `cern.plcverif.plc.step7` (licence EPL-2.0; commits 2026-12-14/15). https://gitlab.com/plcverif-oss
6. Darvas, D.; Fernández Adiego, B.; Vörös, A.; Bartha, T.; Blanco Viñuela, E.; González Suárez, V. M. "Formal Verification of Complex Properties on PLC Programs." FORTE 2014, LNCS 8461, pp. 284–299. DOI 10.1007/978-3-662-43613-4_18 (Crossref). https://doi.org/10.1007/978-3-662-43613-4_18
7. Darvas, D.; Majzik, I.; Blanco Viñuela, E. "Generic Representation of PLC Programming Languages for Formal Verification." Proc. 23rd PhD Mini-Symposium, BME MIT, 2016. http://hdl.handle.net/10890/1546 ; PDF https://zenodo.org/records/51064/files/Minisy2016_Darvas.pdf
8. Darvas, D.; Majzik, I.; Blanco Viñuela, E. "PLC Program Translation for Verification Purposes." Periodica Polytechnica Electrical Engineering and Computer Science, 2017. DOI 10.3311/PPee.9743 (Crossref). https://doi.org/10.3311/PPee.9743
9. Biallas, S.; Brauer, J.; Kowalewski, S. "Arcade.PLC: a verification platform for programmable logic controllers." ASE 2012. DOI 10.1145/2351676.2351741 (Crossref). https://publications.embedded.rwth-aachen.de/file/3w
10. Prähofer, H.; Angerer, F.; Ramler, R.; Grillenberger, F. "Static Code Analysis of IEC 61131-3 Programs: Comprehensive Tool Support and Experiences from Large-Scale Industrial Application." IEEE Trans. Industrial Informatics, 2017. DOI 10.1109/TII.2016.2604760 (Crossref). https://doi.org/10.1109/TII.2016.2604760
11. Prähofer, H.; Angerer, F.; Ramler, R.; Lacheiner, H.; Grillenberger, F. "Opportunities and challenges of static code analysis of IEC 61131-3 programs." IEEE ETFA 2012. DOI 10.1109/ETFA.2012.6489535 (Crossref). https://doi.org/10.1109/ETFA.2012.6489535
12. Angerer, F.; Grimmer, A.; Prähofer, H.; Grünbacher, P. "Change impact analysis for maintenance and evolution of variable software systems." Automated Software Engineering, 2019. DOI 10.1007/s10515-019-00253-7 (Crossref; abstract via Semantic Scholar). https://doi.org/10.1007/s10515-019-00253-7
13. Angerer, F.; Prähofer, H.; Grünbacher, P. "Modular Change Impact Analysis for Configurable Software." IEEE ICSME 2016. DOI 10.1109/ICSME.2016.69 (Crossref). https://doi.org/10.1109/ICSME.2016.69
14. Werner, M. C.; Schneider, K. "PLCreX – Open-Source Project for Simplification, Transformation, Analysis, and Validation of Programmable Logic Controllers." MBMV 2024, ITG-Fachbericht, VDE, pp. 182–185 (as cited in [14b]). Repo (seen in search; 404 on fetch): https://github.com/marwern/PLCreX
   14b. Werner, M. C. *Model-Based Design of Program Organization Units Using Synchronous Languages.* Dr.-Ing. dissertation, RPTU Kaiserslautern-Landau, defended 4 July 2025. https://es.cs.rptu.de/publications/datarsg/Wern25.pdf
15. iec-checker documentation and repository (LGPL-3.0). https://iec-checker.github.io/docs/intro ; https://github.com/iec-checker/iec-checker
16. RuSTy (PLC-lang). https://github.com/PLC-lang/rusty
17. blark (klauer). https://github.com/klauer/blark
18. matiec (Beremiz). https://github.com/beremiz/matiec
19. OpenPLC_v3 (archived 2026-04-04). https://github.com/thiagoralves/OpenPLC_v3
20. IronPLC. https://github.com/ironplc/ironplc
21. ESBMC repository. https://github.com/esbmc/esbmc
22. Dantas, P.; Cordeiro, L.; Junior, W. "ESBMC-PLC: Formal Verification of IEC 61131-3 Ladder Diagram Programs Using SMT-Based Model Checking." arXiv:2606.15461, v1 13 Jun 2026, v2 28 Oct 2026. https://arxiv.org/abs/2606.15461
23. Dantas, P.; Cordeiro, L.; Junior, W. "ESBMC-PLC+: A Unified IEC 61131-3 Formal Verification Framework as a PLCverif Successor." arXiv:2606.23870, v2 24 Jun 2026. https://arxiv.org/abs/2606.23870 (HTML read: https://arxiv.org/html/2606.23870v2)
24. Dantas, P.; Cordeiro, L.; Junior, W. "K-ESBMC: An Executable Formal Semantics of IEC 61131-3 Ladder Diagram for Validating Verifier Translations." arXiv:2607.10499, Jul 2026. https://arxiv.org/pdf/2607.10499
25. Dantas, P.; Cordeiro, L.; Junior, W. "A Benchmark Suite and Ground-Truth Methodology for Formal Verification of IEC 61131-3 Ladder Diagram Programs." arXiv:2609.18994, 17 Jul 2026. https://arxiv.org/abs/2609.18994
26. (ESBMC-LLB, ladder logic bomb detection) arXiv:2607.08417. Seen in search results only; title and authors `UNVERIFIED`. https://arxiv.org/abs/2607.08417
27. Fakih, M. et al. "LLM4PLC: Harnessing Large Language Models for Verifiable Programming of PLCs in Industrial Control Systems." ICSE-SEIP 2024; arXiv:2401.05443 (seen in search results). https://arxiv.org/abs/2401.05443
   27b. AICPS/LLM_4_PLC repository. https://github.com/AICPS/LLM_4_PLC
28. Liu, Z.; Zeng, R.; Wang, D.; Peng, G.; Wang, J.; Liu, Q.; Liu, P.; Wang, W. "Agents4PLC: Automating Closed-loop PLC Code Generation and Verification in Industrial Control Systems using LLM-based Agents." arXiv:2410.14209, v2 25 Dec 2024. https://arxiv.org/abs/2410.14209
29. Tu, Y. et al. "SemaPLC: A Project-Grounded, Verification-Gated Agent Harness for PLC Code Generation." arXiv:2608.18565, Aug/Oct 2026. https://arxiv.org/abs/2608.18565
30. Chowdhury, S. Y.; Garcia, L.; Zhang, M.; Uluagac, S.; Zhu, W.; Sun, R. "SPECPLC: Hardware-Aware Safety Specification Generation and Validation for Programmable Logic Controllers." arXiv:2612.09115, 5 Dec 2026. https://arxiv.org/abs/2612.09115
31. Zhang, M.; Chen, C.-Y.; Kao, B.-C.; Qamsane, Y.; Shao, Y.; Lin, Y.; Shi, E.; Mohan, S.; Barton, K.; Moyne, J.; Mao, Z. M. "Towards Automated Safety Vetting of PLC Code in Real-World Plants." IEEE S&P 2019. https://sibin.github.io/papers/2019_s&p_vetplc_mu.pdf
32. Wang, K. et al. "K-ST: A Formal Executable Semantics of the Structured Text Language for PLCs." IEEE TSE, 2023. DOI 10.1109/TSE.2023.3315292 (Crossref); arXiv:2202.04076. https://arxiv.org/abs/2202.04076
33. Lee, J.; Bae, K. "Formal Semantics and Analysis of Multitask PLC ST Programs with Preemption." FM 2024, LNCS. DOI 10.1007/978-3-031-71162-6_22 (Crossref). https://link.springer.com/chapter/10.1007/978-3-031-71162-6_22
34. Aiken, A.; Fähndrich, M.; Su, Z. "Detecting Races in Relay Ladder Logic Programs." TACAS 1998, LNCS 1384, pp. 184–200 (PDF read); journal version Int. J. STTT 2000, DOI 10.1007/PL00010810 (Crossref). https://www.microsoft.com/en-us/research/wp-content/uploads/1998/03/tacas98.pdf
35. Weiser, M. "Program Slicing." IEEE TSE SE-10(4):352–357, 1984. DOI 10.1109/TSE.1984.5010248 (seen in search results). https://se421-fall2018.github.io/resources/readings/WeiserStaticSlicing.pdf
36. Horwitz, S.; Reps, T.; Binkley, D. "Interprocedural Slicing Using Dependence Graphs." ACM TOPLAS 12(1), 1990 (PDF read; Crossref DOI 10.1145/77606.77608); PLDI 1988 version DOI 10.1145/960116.53994. https://www.csa.iisc.ac.in/~raghavan/CleanedPav2011/horwitz-sdg-slicing-1990.pdf
37. Falleri, J.-R.; Morandat, F.; Blanc, X.; Martinez, M.; Monperrus, M. "Fine-grained and accurate source code differencing." ASE 2014. DOI 10.1145/2642937.2642982 (Crossref). https://www.labri.fr/perso/xblanc/data/papers/ASE14.pdf
38. Falleri, J.-R.; Martinez, M. "Fine-grained, accurate and scalable source differencing." ICSE 2024. DOI 10.1145/3597503.3639148 (Crossref). https://conf.researchr.org/details/icse-2024/icse-2024-research-track/148/Fine-grained-accurate-and-scalable-source-differencing
39. Martinez, M.; Falleri, J.-R.; Monperrus, M. "Hyperparameter Optimization for AST Differencing." IEEE TSE, 2023. DOI 10.1109/TSE.2023.3315935 (Crossref). https://doi.org/10.1109/TSE.2023.3315935
40. Erdweg, S.; Szabó, T.; Pacak, A. "Concise, type-safe, and efficient structural diffing." PLDI 2021. DOI 10.1145/3453483.3454052 (Crossref). https://doi.org/10.1145/3453483.3454052
41. Fluri, B.; Würsch, M.; Pinzger, M.; Gall, H. "Change Distilling: Tree Differencing for Fine-Grained Source Code Change Extraction." IEEE TSE, 2007. DOI 10.1109/TSE.2007.70731 (Crossref). https://doi.org/10.1109/TSE.2007.70731
42. Frick, V.; Grassauer, T.; Beck, F.; Pinzger, M. "Generating Accurate and Compact Edit Scripts Using Tree Differencing." ICSME 2018. DOI 10.1109/ICSME.2018.00036 (Crossref). https://doi.org/10.1109/ICSME.2018.00036
43. Alikhanifard, P.; Tsantalis, N. "A Novel Refactoring and Semantic Aware Abstract Syntax Tree Differencing Tool and a Benchmark for Evaluating the Accuracy of Diff Tools." arXiv:2403.05939 (accepted to ACM TOSEM). https://arxiv.org/abs/2403.05939
44. Kolovos, D. S.; Di Ruscio, D.; Pierantonio, A.; Paige, R. F. "Different Models for Model Matching: An analysis of approaches to support model differencing." CVSM 2009 (ICSE workshop). DOI 10.1109/CVSM.2009.5071714 (seen in search). https://www.mancoosi.org/papers/cvsm09.pdf
45. Kehrer, T.; Kelter, U.; Taentzer, G. "A Rule-Based Approach to the Semantic Lifting of Model Differences in the Context of Model Versioning." ASE 2011. DOI 10.1109/ASE.2011.6100050 (Crossref). https://www.uni-marburg.de/de/fb12/arbeitsgruppen/swt/publikationen/dateien/2011/kkt11.pdf
46. Jetley, R. P.; Rath, A.; Aparajithan, V.; Kumar, D.; Prasad, V.; Ramaswamy, S. "An approach for comparison of IEC 61131-3 graphical programs." IEEE ETFA 2013. DOI 10.1109/ETFA.2013.6647938 (Crossref). https://researchr.org/publication/JetleyRAKPR13
47. Deissenboeck, F.; Hummel, B.; Jürgens, E.; Schätz, B.; Wagner, S.; Girard, J.-F.; Teuchert, S. "Clone detection in automotive model-based development." ICSE 2008. DOI 10.1145/1368088.1368172 (Crossref). https://doi.org/10.1145/1368088.1368172
48. Arnold, R. S.; Bohner, S. A. "Impact analysis — Towards a framework for comparison." Conference on Software Maintenance (ICSM) 1993. DOI 10.1109/ICSM.1993.366933 (Crossref). https://doi.org/10.1109/ICSM.1993.366933
49. Yoo, S.; Harman, M. "Regression testing minimization, selection and prioritization: a survey." Software Testing, Verification and Reliability, 2012. DOI 10.1002/stvr.430 (Crossref). https://doi.org/10.1002/stvr.430
50. Ulewicz, S.; Vogel-Heuser, B. "Industrially Applicable System Regression Test Prioritization in Production Automation." IEEE Trans. Automation Science and Engineering, 2018, DOI 10.1109/TASE.2018.2810280; arXiv:2212.05960. https://arxiv.org/abs/2212.05960
51. Vogel-Heuser, B.; Fay, A.; Schaefer, I.; Tichy, M. "Evolution of software in automated production systems: Challenges and research directions." Journal of Systems and Software 110, 2015. DOI 10.1016/j.jss.2015.08.026 (Crossref). https://mediatum.ub.tum.de/node?id=1303223
52. Vogel-Heuser, B.; Ocker, F. "Maintainability and evolvability of control software in machine and plant manufacturing — An industrial survey." Control Engineering Practice 80, 2018. DOI 10.1016/j.conengprac.2018.08.007; arXiv:2212.04328. https://arxiv.org/abs/2212.04328
53. Beckert, B.; Ulbrich, M.; Vogel-Heuser, B.; Weigl, A. "Regression Verification for Programmable Logic Controller Software." ICFEM 2015, LNCS. DOI 10.1007/978-3-319-25423-4_15 (Crossref). http://mediatum.ub.tum.de/node?id=1278246
54. Godlin, B.; Strichman, O. "Regression verification." DAC 2009. DOI 10.1145/1629911.1630034 (Crossref). https://doi.org/10.1145/1629911.1630034
55. Lahiri, S. K.; Hawblitzel, C.; Kawaguchi, M.; Rebêlo, H. "SYMDIFF: A Language-Agnostic Semantic Diff Tool for Imperative Programs." CAV 2012. DOI 10.1007/978-3-642-31424-7_54 (Crossref). https://www.microsoft.com/en-us/research/publication/symdiff-a-language-agnostic-semantic-diff-tool-for-imperative-programs/
56. Backes, J.; Person, S.; Rungta, N.; Tkachuk, O. "Regression Verification Using Impact Summaries." SPIN 2013 (Model Checking Software), LNCS. DOI 10.1007/978-3-642-39176-7_7 (Crossref). https://doi.org/10.1007/978-3-642-39176-7_7
57. Person, S.; Yang, G.; Rungta, N.; Khurshid, S. "Directed incremental symbolic execution." PLDI 2011 (ACM SIGPLAN Notices). DOI 10.1145/1993316.1993558 (Crossref). https://doi.org/10.1145/1993316.1993558
58. Gourcuff, V.; De Smet, O.; Faure, J.-M. "Efficient Representation for Formal Verification of PLC Programs." WODES 2006. DOI 10.1109/WODES.2006.1678428 (Crossref). https://www.researchgate.net/publication/224644265_Efficient_representation_for_formal_verification_of_PLC_programs
59. Ovatman, T.; Aral, A.; Polat, D.; Ünver, A. O. "An overview of model checking practices on verification of PLC software." Software & Systems Modeling, 2014/2016. DOI 10.1007/s10270-014-0448-7 (Crossref). https://eprints.cs.univie.ac.at/7071
60. nuXmv licence and FAQ pages, FBK (from search results). https://nuxmv.fbk.eu/license.html ; https://nuxmv.fbk.eu/faq.html
61. Kind 2 repository (Apache-2.0) https://github.com/kind2-mc/kind2 ; Theta repository (Apache-2.0) https://github.com/ftsrg/theta ; CBMC repository (4-clause BSD) https://github.com/diffblue/cbmc
62. simaticml-decoder (Czarnak), PyPI JSON metadata and README, v0.2.3 (2026-07-20). https://pypi.org/project/simaticml-decoder/ ; https://github.com/Czarnak/simaticml-decoder
63. INTERLOCK — PLC Safety Logic Integrity & Impact Analyzer (het-P301204), README and commit list. https://github.com/het-P301204/interlock
64. GumTree repository. https://github.com/GumTreeDiff/gumtree
65. L5X tooling seen in search results (not individually verified beyond listing): Rust `l5x` crate https://docs.rs/crate/l5x/0.5.0 ; `plceye` https://docs.rs/crate/plceye/0.7.1 ; `l5x2c` https://github.com/alairjunior/l5x2c ; L5Sharp https://github.com/tnunnink/L5Sharp
66. (unused)
67. Omron Technics vol. 55, "A Proposal for a Causal Analysis Method for Product Defect by Integrating Control Program Analysis and Data Analysis" (seen in search; HTTP 403 on fetch; content `UNVERIFIED`). https://www.omron.com/global/en/technology/omrontechnics/vol55/003.html
68. Huber, C. "A generic approach for static code analysis of PLC-programs." Master's thesis, JKU Linz (seen in search; not opened). https://epub.jku.at/download/pdf/1491180
