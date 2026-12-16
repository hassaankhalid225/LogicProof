# M2 verification — hand-checked LAD/FBD/F-LAD/F-FBD semantics

Milestone M2 gate: "hand-verified semantics on ≥30 representative networks; known gaps
documented". This file records what was checked, how, and what it does **not** show.

## What "hand-verified" means here (honest limits)

- No TIA Portal licence and no PLC were used. **No vendor runtime confirmation exists** for any
  equation below. The expected equations come from reading the SimaticML format and the
  documents cited in SPIKE_S01.md and `docs/research/08`, not from running the code.
- For each public network, the expected `logicproof ir --dump` lines were written by hand from
  the XML **before** running the tool (scratch notes, not committed). They were then compared
  with the tool. Where the two differed, the XML was re-read to decide which side was wrong.
- The check confirms that the folding follows our reading of the format. It does not confirm
  that our reading matches the vendor's execution semantics. Items where the reading itself is
  uncertain are listed as UNVERIFIED below.
- LogicProof flags and suggests; this check is evidence about the tool, not a certification.

## Totals

| Source type | Networks | New in M2 | Languages | TIA versions |
|---|---|---|---|---|
| Public, permissive licence (not committed) | 31 | 22 | LAD 18, FBD 5, F_FBD 8 | V15.1, V16, V17, V21 |
| Synthetic, self-authored (committed fixtures) | 18 | 6 | LAD 11, FBD 2, F_FBD 2, F_LAD 3 | V16, V18, V19, V20 |
| **SimaticML total** | **49** | **28** (22 public = 79 %) | | V15.1–V21 |
| SD `.s7dcl`, structure only (IR-39) | 3 | 3 | LAD (SD) | SD (V21 per research/08) |

Gaps in coverage: no public FlgNet export with a permissive licence was found for V18, V19 or
V20, and none for F_LAD, `Jump`/`JmpList` or `Label`. Those are covered only by synthetic
fixtures. The SCL network in `scl_block.xml` (V21) is not counted.

## Reproducing the public check

The public files are never committed (third-party content). The manifest
`tests/public_samples.json` pins repository, 40-hex commit, path, SHA-256 and licence file
for each file, and lists the expected dump lines per network (access date 2026-12-15).

```sh
python3 -I crates/lp-simaticml/tests/fetch_public_samples.py <empty-dir>   # developer tool, never in CI
LP_PUBLIC_SAMPLES_DIR=<empty-dir> cargo test -p lp-simaticml --test public_samples -- --ignored
```

The fetch script uses only the Python standard library and `git` (shallow fetch of the pinned
commit, hooks disabled, file/ext protocols refused). It checks licence files and SHA-256s. The
test reads files only from `LP_PUBLIC_SAMPLES_DIR` (no network). `manifest_is_well_formed`
always runs; it enforces the licence allow-list, the pin format and the ≥30/≥2 counts.

## Sources (licences verified at the pinned commit, accessed 2026-12-15)

| id | Repository | Commit | Licence (file) |
|---|---|---|---|
| jmeyer | https://github.com/Jmeyer1292/block_diagram_z3 | `b7180d2dedc3…` | Apache-2.0 (`LICENSE`) |
| sparkz | https://github.com/Sparkz400/TIA_MCP | `a253d5b9abcf…` | Apache-2.0 (`LICENSE`, `NOTICE`) |
| chenquan | https://github.com/chenquan-8041/TIAOpennessStudio | `e2ac694783eb…` | MIT (`LICENSE`) |
| marzetouna | https://github.com/Marzetouna/level-controle-factoryIO | `a25bffd1dda9…` | MIT (`LICENSE`) |
| wayan | https://github.com/Wayan123/multi-plc-agent | `d298b432c6a9…` | Apache-2.0 (`LICENSE`, `NOTICE`) |
| chamoswor | https://github.com/Chamoswor/s7-lint-vscode | `0735f8ff04ea…` | Apache-2.0 (`LICENSE`) |

Full commits are in the manifest. Provenance notes: the marzetouna `LICENSE` names "Ten Typ
Cic" as the copyright holder, so who authored the exports is UNVERIFIED (the MIT grant is
still the file's licence). chenquan's sample files are of mixed provenance inside the repo
(MIT, "TIAOpennessStudio contributors").

## Network table

Result column: **=** hand expectation equal to the tool; **= (n)** equal after a notation
correction to the hand line (see below); **struct** SD structure only.

### Public SimaticML (31)

| id | Unit / network | Lang | TIA | Instruction mix | Result |
|---|---|---|---|---|---|
| P01 | jmeyer `Main_Safety_RTG1` 1 | F_FBD | V16 | NBox RCoil PBox SCoil A Coil Coil (research/08 Excerpt A) | = (S-01) |
| P02 | jmeyer `Main_Safety_RTG1` 2 | F_FBD | V16 | A, chained Coils | = (S-01) |
| P03 | jmeyer `Demo` 1 | F_FBD | V16 | A Coil | = (S-01) |
| P04 | jmeyer `Demo` 2 | F_FBD | V16 | O O A Coil | = (S-01) |
| P05 | jmeyer `Demo` 3 | F_FBD | V16 | A with negated output, Coil | = (S-01) |
| P06 | jmeyer `UpdateSensor` 1 | F_FBD | V16 | Lt A O Coil, UDT member access | = |
| P07 | jmeyer `ProcessSensor` 1 | F_FBD | V16 | Ge fan-out to two Coils, Move with open `en` | = |
| P08 | jmeyer `RunSensors` 1 | F_FBD | V16 | two FC calls, A Coil, Move | = |
| P09 | sparkz `Tgp_R_TRIG_LAD` 1 | LAD | V21 | R_TRIG multi-instance | = (S-01) |
| P10 | sparkz `MwLadSet` 1 | LAD | V21 | Contact SCoil on global array bit | = (S-01) |
| P11 | sparkz `MwLadSet` 4 | LAD | V21 | Move, constant index | = (S-01) |
| P12 | sparkz `Tgp_TON_LAD` 1 | LAD | V21 | Contact TON (multi-instance) Coil | = |
| P13 | sparkz `Tgp_TOF_Global_LAD` 1 | LAD | V21 | Contact TOF (global instance DB) Coil | = |
| P14 | sparkz `Tgp_TP_FBD` 1 | FBD | V21 | TP Coil | = |
| P15 | sparkz `Tgp_CTU_LAD` 1 | LAD | V21 | Contact CTU Coil | = |
| P16 | sparkz `Tgp_CTUD_FBD` 1 | FBD | V21 | CTUD (not in catalogue → unknown instruction) Coil | = (1) |
| P17 | sparkz `Tgp_Gt_LAD` 1 | LAD | V21 | Gt on the rail, Coil | = |
| P18 | sparkz `TgpNamespace_MoveInt_LAD` 1 | LAD | V21 | Move, EN from rail, DisabledENO | = |
| P19 | sparkz `Tgp_FC_LAD` 1 | LAD | V21 | FC call with Ret_Val | = |
| P20 | sparkz `Tgp_FB_multi_LAD` 1 | LAD | V21 | FB call, multi-instance | = |
| P21 | sparkz `Tgp_Boolean_FBD` 1 | FBD | V21 | O, A with negated input, Coil | = |
| P22 | sparkz `Tgp_Boolean_LAD` 1 | LAD | V21 | parallel branch, negated contact, Coil | = |
| P23 | sparkz `Tgp_Not_FBD` 1 | FBD | V21 | Coil with negated input | = |
| P24 | sparkz `TgpNamespace_F_TRIG_FBD` 1 | FBD | V21 | F_TRIG, literal TRUE on `en` | = (2) |
| P25 | chenquan `FB_LadInterfaceIO` 1 | LAD | V15.1 | self-holding (research/08) | = (S-01) |
| P26 | chenquan `考试` 4 | LAD | V15.1 | four series contacts (two negated) into CTU, global instance | = |
| P27 | chenquan `考试` 6 | LAD | V15.1 | two parallel branches with negated contacts into TON, ET open | = |
| P28 | chenquan `考试` 7 | LAD | V15.1 | Contact TOF Coil, ET open | = |
| P29 | marzetouna `RAMP` 2 | LAD | V17 | Ne on the rail, negated contact, TON, Coil writing the contact operand | = |
| P30 | marzetouna `ShowPompOn` 1 | LAD | V17 | Le → Move.en and Not → Move.en (EN/ENO, DisabledENO) | = (3) |
| P31 | marzetouna `RandomDisturbance` 1 | LAD | V17 | three TON into Eq.pre, O of three, TP | = |

### Synthetic SimaticML (18, committed in `tests/fixtures`)

| id | Fixture / network | Lang | TIA | Instruction mix | Result |
|---|---|---|---|---|---|
| S01–S10 | `s01_lad.xml` (SPIKE_S01 table rows 1–10) | LAD/FBD | V19 | self-holding, negated-output AND, Sr, TON multi-instance, Jump, Label+Coil, Gt on rail, Move with EN, FB call (global DB), unknown instruction | = (S-01) |
| S11–S12 | `s01_ffbd.xml` (rows 11–12) | F_FBD | V16 | edge boxes into R/S coils, chained coils; ESTOP1 | = (S-01) |
| S13 | `m2_lad.xml` 1 | LAD | V20 | JmpList (2 destinations) with EN | = |
| S14 | `m2_lad.xml` 2 | LAD | V20 | Label, Contact → Ge.pre → Move EN/ENO → Coil | = |
| S15 | `m2_lad.xml` 3 | LAD | V20 | Label, FC call with EN, Ret_Val, ENO → Coil | = |
| S16 | `m2_flad.xml` 1 | F_LAD | V18 | parallel contacts (O), series contact, Coil chained to Coil | = |
| S17 | `m2_flad.xml` 2 | F_LAD | V18 | negated contact → RCoil, parallel branch → SCoil on the same operand | = |
| S18 | `m2_flad.xml` 3 | F_LAD | V18 | ACK_GL F-system block (pin name UNVERIFIED) | = |

S13–S18 expected lines are asserted exactly in `tests/golden.rs`
(`m2_networks_fold_to_the_hand_derived_equations`). All matched on the first run.

### SD structure only (3, not counted towards the 30)

| id | Source | Rungs | Checked | Result |
|---|---|---|---|---|
| D1 | wayan `Outputs02` network 1 | 1 | Contact, I_Contact, Coil in GraphL2 | struct |
| D2 | wayan `Outputs02` network 2 | 1 | Contact, Contact, Coil | struct |
| D3 | chamoswor `wiring_comp_LAD` 1 | 4 | `sd:wire` junction `w1` fan-out to 3 sinks, P_Contact operand/bit, Not, TP instance instruction, `et` open | struct |

Only GraphL2 nodes and wires (keys `r<rung>.<idx>`, pins `$in/$out/$argN`) were compared. No
SD semantics are claimed (IR-39). D3's structure was written by hand before the run and
matched. The D1/D2 dumps were seen before checking, so those two are not independent
(re-checked against the source text).

## Notation corrections to hand lines (no tool defect)

All three differences were in the hand notation, not in the folding:

1. **P16 CTUD**: the op's `state=<state:instr:CTUD:…>` key is a hash of the instance
   identity. It cannot be derived by hand, so it was taken from the tool.
2. **P24 F_TRIG**: a literal `TRUE` wired to `en` folds to no guard (the hand line had
   `when Bool#TRUE`). The `Q` assignment's provenance list starts with the F_TRIG node
   (`uid[24,21,22,23]`), as for every result read from an instruction.
3. **P30 ShowPompOn**: the Real literal `0.0` prints as `Real#real32:0x00000000` (canonical
   bit pattern, IR-30).

Task 1 found **no** disagreement that needed a code fix. The S-01 check had earlier found one
defect (constant indices of unresolved globals collapsed to `[*]`, fixed in S-01).

## Wider sweep (regression only, no semantics checked)

The CLI read every `.xml`/`.s7dcl` file of the six fetched repositories (1237 files): 949
with no blocking diagnostic, 288 with one, **0 crashes or non-0/1 exits**. Every blocking
file was fail-closed for a known reason: 222 SD files using `NAMESPACE` (`ST0202`, not yet
supported), 36 non-SimaticML XML (`simaticml.not-simaticml`) and 30 S7-GRAPH
`NetworkSource/Graph/v6` files (`simaticml.unsupported-version`, FR-002).

After SD `NAMESPACE` support (lp-st, lp-lower L-17, lp-sd SD-18; 2026-12-16) the same sweep
gives 1171 with no blocking diagnostic and 66 with one (the 36 non-SimaticML and 30 S7-GRAPH
files); the 222 namespaced SD files lower with no blocking diagnostic and no warning. The
non-namespaced files have unchanged exit codes and `--hashes` output.

## Remaining UNVERIFIED semantics

- **Order without a wire** (Q-S01-1, VB-6): ops not connected by a wire get no `order` edge.
  Examples are P08 (FC call vs. AND) and S17 (RCoil and SCoil on `#latched`; the vendor
  evaluation order between the two branches is not documented in the format).
- **Call ENO** is `op.eno` of the call; when ENO is false is not modelled.
- **Move ENO** is `opaque:eno-ok(<in>)` (conversion-error rules are not modelled).
- **F_TRIG**: the Part encoding (`F_TRIG`, pins `en`/`CLK`/`Q`, instance type with `Stat_Bit`)
  is observed in a native V21 export (P24). Since catalogue `2026.12.1` the spec row and the
  entry are `E-OBS / S-RES` and precise, so P24 no longer carries `catalogue-default`. The role
  of `Stat_Bit` and LAD/other TIA versions remain `UNVERIFIED`.
- **CTUD/CTD/TONR** are not in the catalogue. They fold as unknown instructions
  (P16), fail-closed with widening.
- **ACK_GL pin `ACK_GLOB`** in S18 is invented for the synthetic fixture; F-system block pins
  come from the catalogue as `catalogue-default`.
- Q-S01-2…Q-S01-7 in SPIKE_S01.md are still open.

## Catalogue id alignment (M2 task 2)

SCL/ST system types and pure functions now resolve through `lp_catalog::InstructionSemantics`
(`lp_lower::builtins`), so SCL, LAD/FBD and SD use one id per instruction (`siemens.ton`;
test `scl_and_lad_timers_share_the_catalogue_id`). Names the catalogue does not list stay
unresolved and widen. One divergence remains: a known-name-unverified type (`SFDOOR`,
`MUTING`) is `Stateful` + `unverified-semantics` in SCL but an unknown-instruction opaque op
as a graph Part. See lp-lower DESIGN_NOTES L-04/L-09.
