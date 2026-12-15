# Corpus licence register

**Date:** 2026-12-15 · **Status:** register prepared; **no public item has been added.** The lead decides what to add, and when.
**Not legal advice.** Licence readings come from `docs/research/08-format-samples.md` (licence files read at the pinned commit, accessed 2026-12-15) and `docs/research/05-oss-and-corpus.md`. Each one must be re-checked at intake (`README.md` §3.1 rule 4). Rules: `docs/legal/POLICIES_DRAFT.md` §2.1, §3, §5.

## 1. Entry format

One row per public item in section 3, and one `SOURCE.yaml` per item (`README.md` §4). Columns:

| Column | Content |
|---|---|
| Short name | folder name under `public/` |
| Repository @ commit | URL and full pinned commit SHA (HEAD date if no SHA was recorded) |
| Paths | upstream paths taken |
| SPDX | licence identifier as read from the LICENSE file at that commit |
| Copyright / notice | copyright holder as written upstream; NOTICE file present (yes / no / to check) |
| Label | native, generated, synthetic, mixed provenance (research/08 classification) |
| Conditions | what must be done before or when committing |
| Status | `not added` / `approved` / `added YYYY-MM-DD by …` |

Self-authored (tier S) items are not listed here. Their licence is `LicenseRef-LogicProof-Internal` (internal, private, no publication until L-14 is answered), recorded in each `PROVENANCE.md` and manifest.

## 2. Notice text kept with each public item
- `LICENSE`: the upstream licence file, verbatim.
- `NOTICE`: the upstream NOTICE file, verbatim, if the upstream has one (Apache-2.0 §4(d) asks for it to be kept; whether each repository below has one is **to check at intake**, research did not record it).
- Copyright lines: exactly as upstream. For MIT, the copyright notice and permission notice must be kept with the copies.

## 3. Public samples marked "may commit" in research/08

All accessed 2026-12-15 (research/08 "Sources"). **Status of every row: not added.**

| Short name | Repository @ commit | Paths | SPDX | Copyright / notice | Label | Conditions | Status |
|---|---|---|---|---|---|---|---|
| jmeyer-block_diagram_z3 | https://github.com/Jmeyer1292/block_diagram_z3 @ b7180d2dedc33ccb86aa3c58c898dd7adb9653fe | `testdata/**` (17 files, V16) | Apache-2.0 | NOTICE: to check | native (STEP 7 Safety V16); includes F_FBD | Keep LICENSE/NOTICE. The only committable F_FBD source found; candidate for small `PUB-…` slicing manifests | not added |
| sparkz-TIA_MCP | https://github.com/Sparkz400/TIA_MCP @ a253d5b9abcf22e386f121bc47b04436ff6801de | `fixtures/tag-usage/native-owned-v21/*`, `fixtures/typed-graphical/native/*`, `fixtures/block-import-readback/*` | Apache-2.0 | NOTICE: to check | native (V21; README says bytes are TIA output) | Keep LICENSE/NOTICE. Round-trip fixtures are useful for diff-noise tests | not added |
| chenquan-TIAOpennessStudio | https://github.com/chenquan-8041/TIAOpennessStudio @ e2ac694783eb4c533f872f5f9950591b3a6aa097 | `docs/samples/V15.1/**` (7) | MIT | copyright line: to copy at intake | mixed provenance | Label as mixed provenance; do not count as native | not added |
| marzetouna-level-controle-factoryIO | https://github.com/Marzetouna/level-controle-factoryIO @ a25bffd1dda9db1a3739a4a1eaa1d7edc8be4b07 | `Program blocks/*.xml` (3, V17) | MIT | copyright line names "Ten Typ Cic", not the repository owner | native (V17) | **Provenance check first** (copyright holder ≠ repo owner; research/08 open question 7c) | not added |
| tentypcic-tia-plc-viewer | https://github.com/tentypcic/tia-plc-viewer @ 12a6057dda85df5be75bac53c8b98728b2e1e4e5 | `demo/Program blocks/*` | MIT | copyright line: to copy at intake | synthetic (UIds start at 1) | Label synthetic | not added |
| heilingbrunner-vscode-tiaportal | https://github.com/heilingbrunner/vscode-tiaportal-language-support @ a9801da535f5fcc4cdd4bb8f28423e0f7af59d4f | `fixtures/boxes.xml` | MIT | copyright line: to copy at intake | synthetic (duplicate UIds 41/42; STL) | Label synthetic; useful as a fail-closed test (duplicate UIds) | not added |
| dlevine-modular-application-creator-HVAC | https://github.com/dlevine6487/modular-application-creator-HVAC @ 2d67d70c1c67ab5a6f2b1254d8e2c67126039e35 | `TiaPortal_Export_Files/*` | MIT | "Copyright Siemens AG" | generated | Label generated. Siemens copyright under MIT: confirm with counsel together with L-12/L-13 before adding (POLICIES_DRAFT §5.1 lets MIT source from a vendor's public repo in only after the field-of-use question is answered) | not added |
| sawascwoolf-BlockParam | https://github.com/Sawascwoolf/BlockParam @ 112d4b2b089de477e31d8fa9fee05c37837e33fb | `assets/fixtures/*` | MIT | copyright line: to copy at intake | native (V20, DB/UDT) | — | not added |
| chamoswor-s7-lint-vscode (reference exports) | https://github.com/Chamoswor/s7-lint-vscode @ 0735f8ff04ea8496175e8be713d5e004ee5d1e12 | `docs/fbd-knowhow/reference-exports/*`, `scripts/fixtures/reference/lad-fbd-wiring/*` | Apache-2.0 | NOTICE: to check | SD fixtures (degenerate on purpose; research/08 Excerpt C) | **Exclude** `scripts/fixtures/reference/lsafe-estop.s7dcl` (Siemens LSafe library content, "No") | not added |
| chamoswor-s7-lint-vscode (SafetyController) | same @ same | `scripts/fixtures/smoke/.../SafetyController.s7dcl` | Apache-2.0 | NOTICE: to check | synthetic (provenance UNVERIFIED) | Label synthetic; record the UNVERIFIED provenance | not added |
| wayan-multi-plc-agent | https://github.com/Wayan123/multi-plc-agent @ d298b432c6a91ab3682e9f94ca1781d23f32685c | `examples/siemens/02-digital-start-stop/**` | Apache-2.0 | NOTICE: to check | SD (`.s7res` is XML `<root />`) | Useful as an SD edge case | not added |
| czarnak-s7-lsp | https://github.com/Czarnak/s7-lsp @ f577f2ff24ebcdff6c771e828e39b38a9be97728 | `examples/sample.s7res` | MIT | copyright line: to copy at intake | synthetic | Label synthetic | not added |
| hutcheb-acd | https://github.com/hutcheb/acd @ 5633418157e42c86e17e6ed562db98120f2ceb65 | `resources/ACDTestsWithAOI.L5X` (v34.01) | Apache-2.0 | NOTICE: to check | native (RLL, ST, FBD, SFC, AOI) | For M3 | not added |
| reh3376-acd-l5x-tool-lib (safety program) | https://github.com/reh3376/acd-l5x-tool-lib @ 45d3b7bca55a2870dbe491670e3ffbe5ccb4f193 | `docs/exports/SafetyProgram_Program.L5X`, `docs/exports/Main_Program.L5X` (v35.01) | MIT | copyright line: to copy at intake | native; `TargetClass="Safety"` | It looks like **real plant code**: decide whether we want it (research/08 open question 7b; counsel) | not added |
| reh3376-acd-l5x-tool-lib (modules) | same @ same | `module_io_extracted/complete_with_modules.l5x` | MIT | as above | generated (tool-derived) | Label generated | not added |
| juflunaca-Tile-Tech | https://github.com/juflunaca/Tile-Tech @ c6a8cb36f089216021b963eb619bdb5c48969173 | `anexos/PLC/MainProgram.L5X` (v30) | MIT | copyright line: to copy at intake | native (SFC, RLL) | For M3 | not added |
| patrickjmcd-plc-common-objects | https://github.com/patrickjmcd/plc-common-objects @ c1b44505b13c695e3ed7ae444b420c6628a7b9aa | `ShiftRight.L5X` (v31) | MIT | copyright line: to copy at intake | native; source-protected AOI (`EncodedData`) | Protection fixture: the encoded body stays opaque; never decode it (POLICIES_DRAFT §5.2 rule 5) | not added |
| rungstone | https://github.com/arunvenkatadri/rungstone @ 33cb473b4109874aa1dbff833694a109ed5a8104 | `fixtures/plc/estop/Conveyor_Cell.L5X` | MIT | copyright line: to copy at intake | synthetic | Label synthetic | not added |
| robertpietron-safety-matrix-generator | https://github.com/robertpietron-cloud/safety-matrix-generator @ b411d87ec306cbb785e2f7f2540312b962fef44a | `tests/data/DemoCell.L5X` | MIT | copyright line: to copy at intake | synthetic | Label synthetic | not added |
| robin | https://github.com/ScalABLE40/robin @ 42ba56279c4255f769538062f560b76e1a479795 | `robin_updater/cfg/codesys_project.xml` | Apache-2.0 | NOTICE: to check | native CODESYS PLCopen XML (`tc6_0200`) | Post-v1 formats; low priority | not added |
| tcunit | https://github.com/tcunit/TcUnit @ HEAD on 2026-12-15 (**pin a SHA at intake**) | `TcUnit/TcUnit/POUs/FB_XmlControl.TcPOU` | MIT | copyright line: to copy at intake | native TwinCAT | Pin a commit SHA first; post-v1 format | not added |
| xts-base | https://github.com/Beckhoff-USA-Community/XTS_Base @ HEAD on 2026-12-15 (**pin a SHA at intake**) | `Base Project/PLC1/POUs/MAIN_LD.TcPOU` | 0BSD | — | native TwinCAT (LADDER JSON + NWL) | Pin a commit SHA first; 0BSD is not on the POLICIES_DRAFT §2.1 list: **owner approval needed** (§2.2 "any unusual licence") | not added |

## 4. Marked "hold" or "no" in research/08 (for the record; do not add)

| Item | Reason |
|---|---|
| Siemens `tia-portal-openness-code-snippets` (Block_1..5, Block_Merged) | **Hold**: Siemens Royalty-free Software licence with a field-of-use clause; counsel first (research/05 Q6; L-12) |
| deluale FRAMEWORK_PARSER, alon211 versionControl, dlevine Siemens_PLC_Compare, practicalseries, hadefuwa, ebolak, cjmore66, eliasrhoden, dmitrykarpuk, factory-x, matteo TestGit, atmassey LogixAOIs, Beckhoff DemoStandCode | No licence found (tier C). May be cited, not copied |
| chamoswor `lsafe-estop.s7dcl` | Siemens LSafe library content inside an Apache-2.0 repository (research/08 open question 7d) |
| fanno l5x-emulator | GPL-3.0 (copyleft) |
| beremiz | GPLv2+ / LGPL |
| esbmc `regression/ld/*.xml` | Mixed COPYING, not reviewed |
| siemens `tia-portal-ai-extensions` SKILL.md files | Not needed (reference only) |

## 5. Other permissive candidates from research/05 (not assessed at file level)
LogixLibraries (MIT, L5X), TcUnit (MIT), TcOpen (MIT, archived) and PLCHaT-dataset (Apache-2.0; provenance question L-15) were rated "Yes*" at repository level in `docs/research/05-oss-and-corpus.md` §4. They need a file-level review like research/08 before any row is added here.
