# `lp-st` parse coverage on public ST/SCL sources (M1 metric Q-01, ST/SCL part)

- **Date:** 2026-12-15. Every source below was accessed (cloned) on 2026-12-15.
- **Tool:** `crates/lp-st/examples/coverage.rs` (added in commit `cbd8e29`), built with rustc 1.97.0
  (`rust-toolchain.toml`), release profile.
- **Parser measured:** "before" = commit `90d446a` (M1 parts A/B, before this work), with the same
  coverage tool copied in; "after" = commit `4155de6` (`fix(st): accept SCL and IEC forms found in the
  public coverage set`). The parser sources did not change after `4155de6`.
- **Not legal advice; nothing was committed.** Downloaded files stayed in a local scratch directory,
  were treated as untrusted data and were only read by the coverage tool. No third-party file, snippet
  or derived text is in this repository; all regression fixtures are self-authored.

## 1. Result

| Set | Before (`90d446a`) | After (`4155de6`) |
|---|---|---|
| **In scope** (IEC ST POUs + Siemens SCL, see §2) | 442 / 470 = 94.0% | **470 / 470 = 100.0%** (95% Wilson lower bound 99.1%) |
| In scope, Siemens SCL (`.scl`, `.s7dcl`, `.db`, `.udt`, SCL in `.st`) | 123 / 134 = 91.7% | 134 / 134 = 100.0% (Wilson lower bound 97.2%) |
| In scope, IEC ST | 319 / 336 = 94.9% | 336 / 336 = 100.0% (Wilson lower bound 98.8%) |
| In scope + files triaged as invalid source (§5.4) | 444 / 482 = 92.1% | 472 / 482 = 97.9% |
| All measured files, any class (§5) | 448 / 1,222 = 36.6% | 476 / 1,222 = 38.9% |
| PLCHaT mutants (near-duplicates, reported separately, §3) | 630 / 630 | 630 / 630 |

Percentages are truncated, never rounded up. "Parses" is strict: **zero error-severity
diagnostics** (warnings `ST0301` do not count; 136 occurred in the whole run).
Two runs of the tool on the same inputs gave byte-identical output (SHA-256 of the "after" report:
`cf74646fdc232bb846526802ee792f3b8ac07b194b0954e37cb7e009ed60cfb4`).

**M1 criterion (≥ 95% of corpus ST/SCL files parse, EVALUATION_PLAN Q-01):** met **on this public
in-scope set, for the parse step only.** What this does *not* show:

- Q-01 counts a file as parsed only when the whole front end yields IR with nothing silently dropped.
  `lp-lower` is not in this worktree, so only `lp-st` was measured.
- The in-scope set was fixed after triage: out-of-scope classes come from token probes decided while
  looking at the failures (§2), and 12 files were triaged by hand as invalid (§5.4). With those 12
  counted as failures the rate is 97.9%.
- The set is small and not representative of customer code: 134 SCL files, mostly hobby, generated
  or tool-test sources; **no native TIA Portal export of a safety program** is in it. The 154 most
  realistic SCL files available (Siemens LGF library content) were excluded for licence reasons (§4).
  The gated measurement needs the private corpus (`corpus/README.md`), which does not exist yet.

## 2. Method

```
cargo build --release -p lp-st --example coverage
target/release/examples/coverage [OPTIONS] DIR...
```

- Files: `.st`, `.iec` (IEC ST) and `.scl`, `.s7dcl`, `.db`, `.udt` (Siemens SCL); `.git` skipped,
  symlinks not followed, paths sorted. `--scl-path` forces SCL for SCL saved as `.st`.
- Entry point: `parse` if the first significant token is a declaration keyword, a `VAR*` section, `{`
  or a block word such as `CLASS`/`CONFIGURATION`; otherwise `parse_statements` (bare bodies such as
  Rockwell `*.body.st` routines).
- Scope classes, from deterministic token probes on identifiers outside comments and strings (the
  first match wins; probe lists are in `coverage.rs`):

| Class | Marker words | Why out of scope for `lp-st` M1 |
|---|---|---|
| `sd-graphical` | `END_RUNG`, `END_NETWORK` | SIMATIC SD LAD/FBD networks; target of `lp-sd` |
| `oop-namespace` | `USING`, `END_METHOD`, `END_CLASS`, `END_INTERFACE`, `END_PROPERTY`, `END_NAMESPACE`, `EXTENDS`, `IMPLEMENTS` | IEC edition 3 / CODESYS / TwinCAT OOP; reported as `ST0202` |
| `iec-config` | `END_CONFIGURATION`, `END_RESOURCE`, `VAR_ACCESS`, `VAR_CONFIG` | IEC configuration elements; not part of Siemens or Rockwell sources |
| `sfc` | `END_STEP`, `END_TRANSITION`, `END_ACTION`, `INITIAL_STEP` | Textual SFC |
| `codesys-ext` | `REFERENCE TO`, `__NEW`, `__DELETE`, `__QUERYINTERFACE`, `__QUERYPOINTER`, `__ISVALIDREF`, `__TRY`, `AND_THEN`, `OR_ELSE` | CODESYS/TwinCAT extensions |
| `trust-test` | `END_TEST_PROGRAM`, `END_TEST_FUNCTION_BLOCK` | truST test harness blocks |
| `codesys-exp` | block comment starting `(*@KEY@:DESCRIPTION*)` | CODESYS V2/OSCAT `.EXP` layout with free text outside comments |
| `expected-invalid` | `--expect-invalid` paths | Inputs their authors wrote to be rejected |
| `invalid-source` | `--invalid` paths | Triaged by hand as invalid in their own dialect (§5.4) |
| `in-scope` | everything else | IEC ST POUs (`FUNCTION`, `FUNCTION_BLOCK`, `PROGRAM`, `TYPE`, global `VAR`) and Siemens SCL |

Out-of-scope constructs are never dropped: the parser reports them (`ST0202` or `ST0201`) and keeps
them as `ERROR` nodes.

The headline run used one root holding all clones, with these options (paths relative to that root):

```
--exclude liuliuliu401_PLCHaT-dataset/repo/benchmark_mutated/
--exclude cangkui_AutoPLC/repo/data/rag_data/st/
--exclude cangkui_AutoPLC/repo/data/rag_data/scl/scl_case_code/LGF_
--exclude Chamoswor_s7-lint-vscode/repo/scripts/fixtures/reference/lsafe-estop.s7dcl
--exclude trust-platform/repo/libraries/oscat/
--exclude trust-platform/repo/examples/OSCAT/
--exclude trust-platform/repo/examples/oscat_smoke/
--exclude trust-platform/repo/crates/trust-runtime/tests/fixtures/oscat/
--exclude trust-platform/repo/docs/internal/references/OSCAT/
--scl-path trust-platform/repo/examples/siemens_scl_v1/
--expect-invalid Chamoswor_s7-lint-vscode/repo/scripts/fixtures/scl-diagnostics/negative/parser/
--expect-invalid ironplc_ironplc/repo/compiler/ironplc-cli/resources/test/binary_file.st
--expect-invalid ironplc_ironplc/repo/compiler/resources/test/first_steps_syntax_error.st
--invalid Chamoswor_s7-lint-vscode/repo/scripts/fixtures/scl-diagnostics/negative/semantic/SEM-REF-009
--invalid Chamoswor_s7-lint-vscode/repo/scripts/fixtures/smoke/distributed-process-control.scl
--invalid chad416_station-control-three-platforms/repo/codesys/src/PLC_PRG.st
--invalid chad416_thick-plate-weld-cell/repo/plc/FB_WeldCell.scl
--invalid jensalmkvist_topiary-structured-control-language/repo/test.scl
--invalid krikva_tree-sitter-scl/repo/test/highlight/
```

Each clone sits in `<owner>_<repo>/repo` (`trust-platform/repo` for truST), made with
`git clone --depth 1 https://github.com/<owner>/<repo>.git`. 1,913 files were excluded: 630 PLCHaT
mutants (measured separately), 764 AutoPLC ST files and 364 truST files (OSCAT-derived), 154 Siemens
LGF files and 1 Siemens LSafe file (§4).

## 3. Sources

Licences were read from the licence file at the commit shown (path relative to the repository
root). All are on the allow-list (POLICIES_DRAFT §2.1). Label: as research/08 would classify it;
labels for repositories research/08 did not review are our reading of their README and are
UNVERIFIED.

| # | Repository (https://github.com/…) | Commit | Licence (file) | Files measured | Label / notes |
|---|---|---|---|---|---|
| 1 | `liuliuliu401/PLCHaT-dataset` | `c9e9e7395e621e9eafcaeebd408b57cd563cb1c0` | Apache-2.0 (`LICENSE`) | 46 (`benchmark_raw`) + 630 mutants | IEC ST adapted for MatIEC; README says the tasks come from the 2024 Siemens Cup competition via AutoPLC (provenance question as in research/05) |
| 2 | `cangkui/AutoPLC` | `be641cad8d3f8780497e0b540787b322d7b9ce53` | MIT (`LICENSE`) | 13 (`data/rag_data/scl/scl_case_code`, non-LGF) | Siemens SCL, generated/competition-derived; see §4 for the excluded parts |
| 3 | `Chamoswor/s7-lint-vscode` | `0735f8ff04ea8496175e8be713d5e004ee5d1e12` | Apache-2.0 (`LICENSE`) | 95 | SCL linter fixtures (positive, negative, smoke) and SD exports; `lsafe-estop.s7dcl` excluded |
| 4 | `Czarnak/simaticml-decoder` | `1766d51e70665a959c00d2dee1ba36d3e465681d` | MIT (`LICENSE`) | 39 | SIMATIC SD `.s7dcl` fixtures (SCL blocks, data blocks, LAD/FBD) |
| 5 | `Czarnak/s7-lsp` | `f577f2ff24ebcdff6c771e828e39b38a9be97728` | MIT (`LICENSE`) | 0 | Only `examples/sample.s7res` (no ST/SCL) |
| 6 | `Wayan123/multi-plc-agent` | `d298b432c6a91ab3682e9f94ca1781d23f32685c` | Apache-2.0 (`LICENSE`, `NOTICE`) | 30 | SD exports and SCL examples, 2 TwinCAT-style `.st` |
| 7 | `ironplc/ironplc` | `643c3f58bfe36ce538ba1bfd023a7fe830f7c633` | MIT (`LICENSE`) | 111 | IEC ST compiler and editor test resources (several are deliberate edge cases) |
| 8 | `HeytalePazguato/tree-sitter-iec61131-3-st` | `00e24f50f8ded0d71c146659030fb66d7c4d1529` | MIT (`LICENSE`) | 14 | IEC ST examples |
| 9 | `radevgit/plc` | `8d940638e85d4e4d721e4a94c6aa85fbf04e9455` | MIT (`LICENSE`) | 1 | SCL test file of `plcscl` |
| 10 | `johannespettersson80/trust-platform` | `7f4a9c39ee290c3a432fd5d05b7636e365271a0b` | MIT OR Apache-2.0 (`LICENSE-MIT`, `LICENSE-APACHE`) | 720 | truST examples, libraries, conformance cases; OSCAT parts excluded |
| 11 | `lopez-dev/Siemens-SCL-Source-Files` | `c36d15ae9978f7bc7af49b691427090eab353299` | MIT (`LICENSE`) | 15 | SCL sources |
| 12 | `LCC-Automation/OpenPID-TIA-SCL` | `6f064de3373a80d664f6cabcfb057ce9f0608b23` | MIT (`LICENSE.txt`; files also say "Released under the MIT License") | 5 | SCL library blocks |
| 13 | `core-engineering/ruckig-scl` | `6580434b2b333bba568c7e341a6b997b6d1cbb93` | MIT (`LICENSE`) | 45 | SD `.s7dcl` (SCL, types, LAD/FBD) |
| 14 | `core-engineering/siemens-plc-tools` | `d96b01f3f723a2e76a333221ee66105788500010` | MIT (`LICENSE`) | 47 | SD `.s7dcl` |
| 15 | `chetanhadagal/plc-elevator-control-scl` | `064c2ef5baf4a7bd0865e08a69d2a0cc2c9f1bf9` | MIT (`LICENSE`) | 1 | SCL |
| 16 | `krikva/tree-sitter-scl` | `f73c9ef493693265ac80e3504f7f2e1e05721e72` | MIT (`LICENSE`) | 7 | Highlighting test snippets (not compilable, §5.4) |
| 17 | `jensalmkvist/topiary-structured-control-language` | `3360eb1cf897fbb9fe397f2a29179f2c5c587ba3` | MIT (`LICENSE`) | 1 | Formatter test snippet (not compilable, §5.4) |
| 18 | `chad416/alternator-routine-test-station` | `5e687c3005832ddbac9a0c4b7946d5213f172b79` | MIT (`LICENSE`) | 2 | IEC ST + SCL generated from it (README) |
| 19 | `chad416/station-control-three-platforms` | `57f4b31f33176130eda3c7310c86e3fecb29aeed` | MIT (`LICENSE`) | 23 | SCL, CODESYS ST and Rockwell ST routine bodies |
| 20 | `chad416/thick-plate-weld-cell` | `656283afd8cd3348d4f7c850db40af7abec0af2c` | MIT (`LICENSE`) | 2 | IEC ST + generated SCL |
| 21 | `rtmachines/LRTM_Open_TIA` | `7b6da8f69ed09c3814f7a246f0ab07648082bfed` | MIT (`LICENSE`) | 1 | SCL |
| 22 | `Mohmad-Kazmouz/step7-scl-runtime-analyzer` | `d6d4c532b03df155d72d106fdea1f4711649792e` | MIT (`LICENSE`) | 2 | SCL |
| 23 | `RafalN797/Master-Slave-Reserve-Control-for-3-VFDs-in-Siemens-TIA-Portal-SCL-HMI-Logging-` | `1c410b2680c6806cb79a934920a2e4ed356db06b` | MIT (`LICENSE`) | 2 | SCL + UDT |

Sources 1–10 come from `docs/research/05-oss-and-corpus.md`, `08-format-samples.md` and
`corpus/LICENSES.md`; 11–23 were found with `gh search repos` (licence filter MIT, Apache-2.0,
BSD-3-Clause) and their licence files were read by hand. Three more search hits had a permissive
licence but no ST/SCL file: `zy015240/S7SCL` (Apache-2.0), `Gunders89/vscode-scl` (MIT),
`chunlongniu/rscl` (Apache-2.0). No source was blocked by a login, access control or rate limit, so
nothing is marked "blocked — needs manual review by the founder".

## 4. Excluded although downloaded (needs manual review by the founder before any use)

| Material | Files | Reason |
|---|---|---|
| AutoPLC `data/rag_data/scl/scl_case_code/LGF_*.scl` | 154 | File headers name "Siemens Industry Online Support" as author and "Library/Family: LGF": Siemens Library of General Functions content inside an MIT repository. Its licence is Siemens', not the repository's (same rule as LSafe, `corpus/README.md` §3.2 rule 4). These files were parsed once in the first exploratory run (43 / 167 together with the 13 non-LGF files, before any fix) and the results were then discarded; no fix is based only on them. |
| AutoPLC `data/rag_data/st/st_case_code/*.st` | 764 | OSCAT library code (revision histories, OSCAT names); OSCAT licence is not on the allow-list (research/05 §4). Never parsed. |
| truST `libraries/oscat/`, `examples/OSCAT/`, `examples/oscat_smoke/`, `crates/trust-runtime/tests/fixtures/oscat/`, `docs/internal/references/OSCAT/` | 364 | OSCAT ports; the repository ships the OSCAT licence text under `docs/internal/references/OSCAT/OSCAT_BASIC/license`. Never parsed. |
| s7-lint-vscode `scripts/fixtures/reference/lsafe-estop.s7dcl` | 1 | Siemens LSafe library content (`corpus/LICENSES.md` §4). Never parsed. |
| PLCHaT `benchmark_mutated/` | 630 | Not excluded for licence reasons: mutants and cleaned copies of the 46 reference tasks, reported separately so near-duplicates do not weight the headline (630 / 630 parse before and after). |

## 5. Results per source and failure categories

### 5.1 Per source (after `4155de6`; "Before" = in-scope files parsed by `90d446a`)

| Source | Files | SCL / ST | In scope | Before | After | Out of scope (classes) | Expected-invalid (parsed) | Invalid source (parsed) |
|---|---|---|---|---|---|---|---|---|
| s7-lint-vscode | 95 | 95 / 0 | 34 | 32 | 34 | 25 (sd-graphical 25) | 34 (4) | 2 (0) |
| simaticml-decoder | 39 | 39 / 0 | 23 | 21 | 23 | 16 (sd-graphical 16) | 0 | 0 |
| tree-sitter-iec61131-3-st | 14 | 0 / 14 | 11 | 11 | 11 | 3 (codesys-ext 1, iec-config 1, oop-namespace 1) | 0 | 0 |
| OpenPID-TIA-SCL | 5 | 5 / 0 | 5 | 5 | 5 | 0 | 0 | 0 |
| step7-scl-runtime-analyzer | 2 | 2 / 0 | 2 | 2 | 2 | 0 | 0 | 0 |
| RafalN797 VFD control | 2 | 2 / 0 | 2 | 2 | 2 | 0 | 0 | 0 |
| multi-plc-agent | 30 | 28 / 2 | 9 | 9 | 9 | 21 (iec-config 1, sd-graphical 20) | 0 | 0 |
| AutoPLC (non-LGF SCL) | 13 | 13 / 0 | 13 | 7 | 13 | 0 | 0 | 0 |
| alternator-routine-test-station | 2 | 1 / 1 | 2 | 2 | 2 | 0 | 0 | 0 |
| station-control-three-platforms | 23 | 10 / 13 | 22 | 21 | 22 | 0 | 0 | 1 (0) |
| thick-plate-weld-cell | 2 | 1 / 1 | 1 | 1 | 1 | 0 | 0 | 1 (0) |
| plc-elevator-control-scl | 1 | 1 / 0 | 1 | 1 | 1 | 0 | 0 | 0 |
| ruckig-scl | 45 | 45 / 0 | 9 | 8 | 9 | 36 (sd-graphical 36) | 0 | 0 |
| siemens-plc-tools | 47 | 47 / 0 | 8 | 8 | 8 | 39 (sd-graphical 39) | 0 | 0 |
| ironplc | 111 | 0 / 111 | 84 | 82 | 84 | 25 (codesys-exp 2, codesys-ext 3, iec-config 15, oop-namespace 2, sfc 3) | 2 (0) | 0 |
| topiary-structured-control-language | 1 | 1 / 0 | 0 | 0 | 0 | 0 | 0 | 1 (0) |
| tree-sitter-scl | 7 | 7 / 0 | 0 | 0 | 0 | 0 | 0 | 7 (2) |
| PLCHaT `benchmark_raw` | 46 | 0 / 46 | 46 | 46 | 46 | 0 | 0 | 0 |
| Siemens-SCL-Source-Files | 15 | 15 / 0 | 15 | 15 | 15 | 0 | 0 | 0 |
| radevgit/plc | 1 | 1 / 0 | 1 | 1 | 1 | 0 | 0 | 0 |
| LRTM_Open_TIA | 1 | 1 / 0 | 1 | 1 | 1 | 0 | 0 | 0 |
| truST | 720 | 2 / 718 | 181 | 167 | 181 | 539 (iec-config 130, oop-namespace 327, trust-test 82) | 0 | 0 |
| **Total** | **1,222** | **316 / 906** | **470** | **442** | **470** | **704** | **36 (4)** | **12 (2)** |

In-scope files by extension after the fixes: `.st` 337 / 337 (one of them SCL, truST `examples/siemens_scl_v1`), `.scl` 93 / 93,
`.s7dcl` 38 / 38, `.db` 1 / 1, `.udt` 1 / 1. Entry points: 464 files via `parse`, 6 bodies via
`parse_statements` (all parse).

### 5.2 In-scope failures before the fixes (28 files) and what fixed them

| Cause | Files | Category | Fix (commit `4155de6`) |
|---|---|---|---|
| `;` missing before `END_TYPE` (`TYPE T : STRUCT … END_STRUCT END_TYPE`) | 14 (truST 13, station-control 1) | (a) missing grammar (tolerance) | `;` optional before `END_TYPE` |
| SCL combined assignment `#x += 1;` (`+=`, `-=`, `*=`, `/=`) | 6 (AutoPLC) | (a) missing grammar | New tokens; `ASSIGN_STMT` with the operator token; `ST0203` in IEC ST |
| IEC directly represented variable without a name (`AT %IX1.1 : BOOL;`) | 2 (ironplc) | (a) missing grammar | Accepted in `VAR*` sections |
| SD `DATA_BLOCK name : "UDT"` | 2 (simaticml-decoder) | (a) missing grammar | Accepted; type is `data_block_type()` |
| `(/* … */)` in `REGION DESCRIPTION` and text after `END_REGION` | 1 (s7-lint positive fixture) | (a) missing grammar | `PAREN_COMMENT` and `REGION_END_NAME` nodes |
| `VAR DB_SPECIFIC` / `VAR_OUTPUT DB_SPECIFIC` | 1 (s7-lint positive fixture) | (a) missing grammar | Contextual section qualifier |
| Array start values without brackets (`:= -1, -1, -1, -1;`) | 1 (ruckig-scl) | (a) missing grammar (tolerance) | Accepted as an array initialiser |
| Repeat element with structure fields (`[2(PT := T#50ms)]`) | 1 (truST) | (a) missing grammar (tolerance) | Accepted as `ARRAY_INIT_REPEAT` holding a `STRUCT_INIT` |

Each fix has a self-authored synthetic regression fixture with a golden file
(`tests/fixtures/scl_tia_shapes.scl`, `st_decl_forms.st`, `err_compound_iec.st`,
`err_region_end_code.scl`) and AST tests (`tests/ast.rs`). No other file changed its result: the 28
files above are the only before/after differences in all 1,222 files, and no file regressed.

All the SCL forms above are UNVERIFIED against the Siemens SCL reference (not read); they are
accepted because public sources use them, and are listed in `SPIKE_S02.md`. Every form also occurs
in a non-LGF file, so no fix depends on the excluded LGF material.

### 5.3 Out of scope (704 files; not fixed)

| Class | Files | Parsed | Note |
|---|---|---|---|
| `oop-namespace` | 330 | 0 | truST 327 (mostly `USING` namespaces and methods), ironplc 2, tree-sitter 1 |
| `iec-config` | 147 | 0 | Many IEC sources end with a `CONFIGURATION … RESOURCE … TASK` block after otherwise in-scope POUs. **Cheapest next step for IEC coverage** if configurations ever matter (they do not for Siemens/Rockwell inputs). |
| `sd-graphical` | 136 | 0 | SIMATIC SD LAD/FBD networks; `lp-sd` (M2) |
| `trust-test` | 82 | 0 | truST test blocks |
| `codesys-ext` | 4 | 0 | `REFERENCE TO`/`REF=`, `AND_THEN` |
| `sfc` | 3 | 0 | ironplc textual SFC |
| `codesys-exp` | 2 | 0 | `.EXP` description text outside comments |

### 5.4 Invalid sources (12 files, triaged by hand; not fixed)

| File | Why it is not valid source |
|---|---|
| s7-lint `negative/semantic/SEM-REF-009-chained-assignment-attempt.scl` | Chained assignment attempt `a ?= b ?= c`; the fixture's own annotation expects an error. `?=` itself is not supported by `lp-st` (see §6). |
| s7-lint `smoke/distributed-process-control.scl` | Member name with spaces (`ForceBackup flow meter : Bool;`) |
| station-control `codesys/src/PLC_PRG.st` | `PROGRAM` without `END_PROGRAM` (CODESYS declaration/implementation split marked `(* @IMPLEMENTATION *)`) |
| weld-cell `plc/FB_WeldCell.scl` | `#T#1S` (a `#` before a duration literal) |
| topiary `test.scl` | Formatter test: statements and `REGION` outside any block |
| tree-sitter-scl `test/highlight/*.scl` (7 files, 2 of them parse) | Highlighting tests: snippets with annotation comments, declarations inside bodies, statements outside blocks |

### 5.5 Expected-invalid inputs (36 files)

32 are rejected as intended. 4 s7-lint "negative/parser" fixtures parse because `lp-st` is lenient
by design: a missing `BEGIN` (`SYN-BLOCK-001`), `EXIT`/`CONTINUE` outside a loop (`SYN-CTRL-001/002`;
a semantic check, not syntax) and `END_IF` without `;` (`SYN-IF-003`; `;` after `END_*` is optional
in `lp-st`). ironplc's `binary_file.st` (invalid UTF-8, `ST0001`) and `first_steps_syntax_error.st`
are rejected.

## 6. What remains

- Parse step on this in-scope set: nothing; every in-scope file parses.
- Known SCL gaps seen in the set but not fixed: `?=` assignment attempt (one file, chained form only;
  TIA Portal semantics UNVERIFIED), `AND_THEN`/`OR_ELSE` (CODESYS; deliberately unsupported,
  `SPIKE_S02.md`).
- Out of scope by decision (§5.3): IEC configuration elements, OOP and namespaces, textual SFC, SD
  graphical networks, CODESYS/TwinCAT extensions, truST test blocks. Exception added after this
  run (2026-12-15): Siemens SCL `NAMESPACE … END_NAMESPACE` around declarations is parsed
  (`SPIKE_S02.md`); the coverage probe still classes such files as `oop-namespace`, and IEC ST
  namespaces stay `ST0202`.
- Lenient acceptance (§5.5) is by design; the `lp-lower` or lint layer would report those cases.
- The measurement needs repeating on native TIA Portal exports (safety programs included) once the
  private corpus exists, and with `lp-lower` in the loop for the full Q-01 definition.

## 7. Public API changes in this work (all additive)

- `SyntaxKind`: tokens `PLUS_ASSIGN`, `MINUS_ASSIGN`, `STAR_ASSIGN`, `SLASH_ASSIGN`; nodes
  `REGION_END_NAME`, `PAREN_COMMENT`. (`SyntaxKind` is not `#[non_exhaustive]`, so an exhaustive
  `match` over it would need new arms; the numeric values were already documented as internal.)
- `Dialect::compound_assignment()`.
- `ast::AssignStmt::{op_token, compound_op, rhs}`. `AssignStmt::value()` keeps its meaning and
  returns `None` for a combined assignment, so a consumer that ignores `compound_op()` cannot read
  `x += 1` as `x := 1`. **`lp-lower` should check `compound_op()`.**
- `ast::RegionStmt::end_title()`, `ast::VarSection::word_qualifiers()`.
- `StmtList::statements()` also skips `PAREN_COMMENT` nodes (comments).
- `VarDecl::names()` is empty for an unnamed `AT %IX0.0 : BOOL;` declaration (`address()` is set).
- New example binary `coverage` (no library API).

## 8. Fuzzing after the changes

`cd fuzz && cargo +nightly fuzz run st_parser -- -max_total_time=360` (the `just fuzz` recipe with
360 s; target `fuzz/fuzz_targets/st_parser.rs`, unchanged; empty starting corpus) on the parser of
commit `4155de6`: **1,768,983 runs in 361 s, no crash, panic, timeout or assertion failure**
(final coverage 6,021 edges, 24,144 features, corpus 5,494 inputs). The target checks no panic,
losslessness, determinism, sorted in-range diagnostics and an error diagnostic for every `ERROR`
node. This is 6 minutes, not the 30 minutes clean that Q-13 asks for at M1.
