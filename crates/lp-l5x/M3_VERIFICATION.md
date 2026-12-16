# M3 verification — hand-checked RLL rung semantics (Rockwell L5X)

Milestone M3 task 4: "hand-verify the semantics of ≥10 representative rungs (public where
possible) against expected equations". This file records what was checked, how, and what it
does **not** show.

## What "hand-verified" means here (honest limits)

- No Studio 5000 licence and no Logix controller were used. **No vendor runtime confirmation
  exists** for any equation below.
- The Rockwell instruction reference (publication 1756-RM003, *Logix 5000 Controllers General
  Instructions*) could not be read: literature.rockwellautomation.com and
  rockwellautomation.com returned HTTP 403 on 2026-12-16 (blocked, needs manual review by the
  founder). The rung reading below (XIC = bit is true, XIO = bit is false, series = AND,
  `[a ,b ]` branch = OR, OTE = assign the rung condition, OTL/OTU = set/reset when the rung is
  true, OSR/ONS = rising edge with a storage bit, AFI = always false, EQU/NEQ/LEQ = compare)
  is general domain knowledge plus the public samples. It is **UNVERIFIED** against the vendor
  manual (catalogue entries are `S-UNV` unless stated otherwise).
- Independence: for the public rungs the `logicproof ir --dump` output was produced first.
  Each line was then checked by hand against the rung text, using the reading above. The
  expected lines are therefore **not** independent hand predictions as in M2. They are a
  reviewed record that the tool's output matches the reading. A disagreement would have been
  investigated (one display question came up, see "Notes on the notation").
- The check confirms that the folding follows our reading of the format. It does not confirm
  that our reading matches Logix execution. LogicProof flags and suggests; this check is
  evidence about the tool, not a certification.

## Totals

| Source type | Rungs | Ops | Instruction families |
|---|---|---|---|
| Public, MIT licence (not committed) | 15 (V01–V15) | 26 | XIC XIO OTE OTL OTU OSR ONS AFI EQU NEQ LEQ MOV ADD SUB MUL DIV TON TOF, AOI call, nested branches |
| Synthetic, self-authored (`tests/fixtures/cell/Cell.L5X`) | 9 (S01–S09) | 9 | the same plus JSR, alias rewrite, module tags, variable index |

The synthetic rows are asserted exactly in `tests/read.rs`
(`rungs_fold_into_guarded_equations`). The public rows are asserted exactly by the ignored test
`public_samples_coverage` from the `checks` list in `tests/public_samples.json`.

## Reproducing the public check

The public files are never committed (third-party content). The manifest
`tests/public_samples.json` pins repository, 40-hex commit, path, SHA-256 and licence for each
of the 582 files (42 repositories, access date 2026-12-16). It also holds the 15 checks: rung
text, unit SIK, network number and expected dump lines.

```sh
python3 -I crates/lp-l5x/tests/fetch_public_samples.py <empty-dir>   # developer tool, never in CI
LP_PUBLIC_SAMPLES_DIR=<empty-dir> cargo test --release -p lp-l5x --test public_samples -- --ignored --nocapture
```

The fetch script uses only the Python standard library and `git` (shallow fetch of the pinned
commit, hooks disabled, file/ext protocols refused) and checks every SHA-256. The test reads only
from `LP_PUBLIC_SAMPLES_DIR` (no network). `manifest_is_well_formed` always runs. It enforces
the licence allow-list (MIT, Apache-2.0, BSD-2-Clause, BSD-3-Clause, 0BSD, ISC) and checks that
each check names a listed source.

## Sources of the checked rungs (licences verified at the pinned commit, accessed 2026-12-16)

| Source id | Repository | Commit | Licence | File |
|---|---|---|---|---|
| robertpietron-cloud_safety-matrix-generator | https://github.com/robertpietron-cloud/safety-matrix-generator | `b411d87ec306…` | MIT (`LICENSE`) | `tests/data/DemoCell.L5X` |
| arunvenkatadri_rungstone | https://github.com/arunvenkatadri/rungstone | `33cb473b4109…` | MIT (`LICENSE`) | `fixtures/ops/pump_station/Pump_Station.L5X` |
| reh3376_acd-l5x-tool-lib | https://github.com/reh3376/acd-l5x-tool-lib | `45d3b7bca55a…` | MIT (`LICENSE`) | `docs/exports/Analog_Input_AOI.L5X`, `docs/exports/MashCooler_DeviceLogic_Program.L5X` |

Provenance: `DemoCell.L5X` is itself a synthetic test file of its project (GuardLogix-style
safety program with safety tags), not a Studio 5000 export. `Pump_Station.L5X` sits in the
`fixtures/` folder of its project; who generated it is UNVERIFIED. The reh3376 files carry a
partial export (`TargetType="AddOnInstructionDefinition"`, `Use="Context"` controller,
`SoftwareRevision="35.01"`) in the Analog_Input case. Whether any of the files came from Studio
5000 cannot be confirmed from the files alone. Full commits are in the manifest.

## Rung table

Notation: `S(x)` is the value of tag `x`, `∧ ∨ ¬` are AND/OR/NOT and `x+` is the value after
the rung. Tag names are shortened. SIKs are lower-cased and `:` is percent-encoded as `%3A`,
for example `robot_drive%3Aso` is the module tag `Robot_Drive:SO`.

### Public (15)

| id | Unit / network | Rung text | Hand equation | Result |
|---|---|---|---|---|
| V01 | DemoCell AOI `TwoOfTwo` 1 | `XIC(In1)XIC(In2)OTE(Both);` | Both+ = In1 ∧ In2 | = |
| V02 | DemoCell `SafetyProgram/Inputs` 1 | `XIC(Safety_FromStd[0].0)OSR(Reset_Storage,Reset_Edge);` | Reset_Edge+ = rising edge of Safety_FromStd[0].0, storage Reset_Storage | = |
| V03 | DemoCell `Inputs` 10 | `[XIC(Switch_Unused.O1) ,XIC(Maintenance_Jumper) ]OTE(Safety_ToStd[0].5);` | Safety_ToStd[0].5+ = Switch_Unused.O1 ∨ Maintenance_Jumper | = |
| V04 | DemoCell `Inputs` 12 | `XIC(EStop_Panel.O1)XIC(EStop_Robot.O1)XIC(Door_Robot.O1)XIC(EStop_Spare.O1)OTE(Zone_Robot_OK);` | Zone_Robot_OK+ = conjunction of the four `.O1` | = |
| V05 | DemoCell `Inputs` 13 | `[XIC(LC_Infeed.O1) ,XIC(Safety_FromStd[0].2) ]XIC(Gate_Infeed.O1)XIC(EStop_Panel.O1)OTE(Zone_Infeed_OK);` | (LC_Infeed.O1 ∨ Safety_FromStd[0].2) ∧ Gate_Infeed.O1 ∧ EStop_Panel.O1 | = |
| V06 | DemoCell `Inputs` 14 | `XIC(EStop_Panel.O1)[XIC(Door_Press.O1) ,EQU(Press_Mode,2) ]OTE(Zone_Press_OK);` | EStop_Panel.O1 ∧ (Door_Press.O1 ∨ Press_Mode = 2) | = (1) |
| V07 | DemoCell `Inputs` 15 | `TwoOfTwo(TwoOfTwo_1,Zone_Robot_OK,Zone_Infeed_OK,Cell_OK);` | call of AOI TwoOfTwo with instance TwoOfTwo_1, In1/In2 := operands 2/3, Cell_OK := Out | = (2) |
| V08 | DemoCell `Inputs` 16 | `AFI()OTE(Spare_Bit);` | Spare_Bit+ = FALSE | = |
| V09 | DemoCell `SafetyProgram/Outputs` 5 | `[XIC(Reset_Edge) ,XIC(Robot_Drive:SO.SafeTorqueOff) ]XIC(Cell_OK)XIO(Robot_Drive:SI.ConnectionFaulted)OTE(Robot_Drive:SO.SafeTorqueOff);` | seal-in: (Reset_Edge ∨ SO.SafeTorqueOff) ∧ Cell_OK ∧ ¬SI.ConnectionFaulted on safety module tags | = |
| V10 | DemoCell `Outputs` 6 | `XIC(Zone_Press_OK)TOF(Press_SS1,2000,0);` | TOF instance Press_SS1 enabled by Zone_Press_OK, preset 2000, accum 0 | = (3) |
| V11 | DemoCell `MainProgram/MainRoutine` 5 | `XIC(Seq_Unlock)OTL(Std_ToSafety[0].5);` | Std_ToSafety[0].5+ = TRUE when Seq_Unlock (else unchanged) | = |
| V12 | rungstone `Pumps/P101_Control` 4 | `XIC(Fault_Reset)XIC(PSL_101)OTU(P101_LowSuct_Trip);` | P101_LowSuct_Trip+ = FALSE when Fault_Reset ∧ PSL_101; alias PSL_101 → `Local:1:I.Data.2` | = (4) |
| V13 | rungstone `P101_Control` 5 | `[XIC(HMI_Start_PB) ,XIC(P101_Run) ]XIO(HMI_Stop_PB)XIC(P101_Permissive)OTE(P101_Run);` | start/stop seal-in on alias P101_Run → `Local:2:O.Data.0` | = (4) |
| V14 | reh3376 AOI `Analog_Input` 38 (rung 37, xml line 1020) | eight parallel legs: MUL, TON, NEQ+OTE, SUB, LEQ+NEQ+OTE, DIV DIV, branch ONS MOV MOV, branch ONS OTU | one op per leg output (12 ops), see below | = (5) |
| V15 | reh3376 MashCooler `MashCooler_DeviceLogic/_PMP_2030_MASH_PUMP` 3 | `XIC(MashCooler.Startup_Step_OK[11])ADD(MashCooler.SP_Logic[1],FIT_2038:I1.Process_variables_Totalizer_value_2,MashCooler.SP_Logic[49]);` | SP_Logic[49]+ depends on SP_Logic[1] and the module input when Startup_Step_OK[11] | = (6) |

V14 in detail (the rung text is the `rung` field of check V14):

| Leg | Hand reading | Tool op |
|---|---|---|
| 1 | `MUL(HMI_OOSResetHR,3600000,L_AlmOOSTime.PRE)` unconditional | op0 `#L_AlmOOSTime.PRE := opaque:rockwell.mul(#HMI_OOSResetHR, 3600000)` |
| 2 | TON L_AlmOOSTime enabled by Cfg_EnableOOSTime ∧ Sts_OOSOn ∧ ¬HMI_BypOOSReset (`?` operands) | op1 stateful `rockwell.ton`, `in()` |
| 3 | L_OOSDN+ = L_AlmOOSTime.DN ∧ HMI_OOSResetHR ≠ 0 | op2 |
| 4 | SUB(PRE, ACC) → Sts_OOSOutRemaining when L_AlmOOSTime.TT | op3 |
| 5 | Sts_OOSWarnToReset+ = TT ∧ Sts_OOSOutRemaining ≤ 300000 ∧ HMI_OOSResetHR ≠ 0 | op4 |
| 6 | two DIV in series when Cfg_EnableOOSTime ∧ ¬L_OOSDN; the second also needs the first's ENO | op5, op6 |
| 7 | ONS(L_ONS[0]) on (L_OOSDN ∨ L_AlmBypDN ∨ ¬Cfg_EnableOOSTime), then two MOV 0 | op7 edge, op8, op9 (order op7<op8, op7<op9) |
| 8 | ONS(L_ONS[1]) on (Sts_OOSOn ∨ ¬CfgEnableBypTime), then OTU(Sts_AlmBypOn) | op10 edge, op11 (order op10<op11) |

The exact expected lines are in the manifest. All 15 checks pass on the pinned files
(`public_samples_coverage`, release build, 2026-12-16).

### Synthetic (9, `tests/fixtures/cell/Cell.L5X`, header states SYNTHETIC)

| id | Routine / rung | Rung text | Asserted op |
|---|---|---|---|
| S01 | AOI TwoOfTwo 0 | `XIC(In1)XIC(In2)OTE(Both);` | `#Both := and(#In1, #In2)` |
| S02 | AOI TwoOfTwo 1 | `XIC(Both)OTE(Out);` | `#Out := #Both` |
| S03 | SafetyProgram/Main 0 | `TwoOfTwo(TwoOfTwo_1,Door_Closed,SafeIO:SI.Pt01Data,Ok_Local);` | call with alias Door_Closed rewritten to `SafeIO:SI.Pt00Data` |
| S04 | SafetyProgram/Main 1 | `JSR(Interlock,0);` | `call …/routine:interlock` |
| S05 | Interlock 0 | `XIC(Ok_Local)[XIC(Reset_PB) ,XIC(SF1_Out) ]OTE(SF1_Out);` | `or(and(ok_local, reset_pb), and(ok_local, sf1_out))` (equal to ok ∧ (reset ∨ sf1)) |
| S06 | Interlock 1 | `XIC(SF1_Out)OTE(SafeIO:SO.Pt00Data);` | safety output module tag written |
| S07 | Interlock 2 | `XIC(TwoOfTwo_1.Out)OTE(SafeIO:SO.Pt01Data);` | AOI output read through the instance tag |
| S08 | MainRoutine 1 | `XIC(T1.DN)XIC(Run_PB)OTE(Lamp);` | alias Run_PB rewritten to `Local:1:I.Data.0` |
| S09 | MainRoutine 2/3 | `[XIC(Lamp) ,XIO(Mtr.Run) ]MOV(5,Cnt);`, `…MOV(Cnt,Mtr.Hist[Idx]);` | MOV guarded by the branch; variable index widens to `Hist[*]` |

The CLI end-to-end tests (`crates/lp-cli/tests/l5x_cli.rs`) build on S05–S07. A change to the
Interlock seal-in rung, or to the AOI logic, makes the safety function that reads the safety
output tag `affected`.

## Notes on the notation (no tool defect)

1. **V06**: a branch that is not at the start of the rung is distributed. `a [b ,c ]` folds to
   `or(and(a, b), and(a, eq(…)))`, which is logically equal to `a ∧ (b ∨ c)` (DESIGN_NOTES L5-08).
2. **V07**: AOI operands bind instance first, then the AOI's *required* parameters in
   declaration order (DESIGN_NOTES L5-14, UNVERIFIED). The call's power-in is the rung condition
   (TRUE here). Outputs when EnableIn is false are not modelled (UNVERIFIED).
3. **V10**: timer operands bind as `preset`/`accum` inputs with `catalogue-default` (pin list
   from the catalogue, not from the export). `out()` is empty because no output member is
   referenced in this rung; member reads such as `Press_SS1.DN` in other rungs read the instance tag.
4. **V12/V13**: alias tags are rewritten to their base tag (`alias_of`). The module tag name
   `Local:1:I` is derived from the I/O tree (DESIGN_NOTES L5-12/L5-13, UNVERIFIED).
5. **V14/V15, opaque argument order**: ADD/SUB/MUL/DIV are `S-UNV` catalogue entries. They fold
   as `GenericBox`: each output is `opaque:<id>(inputs)`. lp-lower sorts and deduplicates the
   inputs of an opaque expression by expression id, so the display is a **dependence set, not
   the operand order**. For example `DIV(L_AlmOOSTime.ACC,3600000,L_OOSTimeAcc)` prints as
   `opaque:rockwell.div(3600000, #L_AlmOOSTime.ACC)` because the literal was interned first (by
   the MUL leg). No arithmetic result is claimed. The `missing-instance` widening marks the
   box's synthetic state key (conservative). The second DIV's power-in is
   `en ∧ opaque:eno-ok(…)` because ENO conditions (overflow, divide by zero) are UNVERIFIED.
6. **Order between parallel legs**: Logix is understood to scan legs top to bottom, but this
   is UNVERIFIED. lp-l5x only orders ops along one series path (`OpOrder::Partial`), so e.g.
   op1 (TON) and op2 (reads `L_AlmOOSTime.DN`) have no order edge. Reaching-definitions then
   treats both orders as possible (conservative).

## Wider sweep (regression; no semantics checked)

`public_samples_coverage` over all 582 manifest files (2026-12-16, release build, 1.9 s):

| Measure | Value |
|---|---|
| Files | 582 (42 repositories) |
| Not `RSLogix5000Content` (out of scope) | 0 |
| Hostile files rejected as expected (`"expect": "rejected"`: DOCTYPE/XXE, adversarial) | 14 |
| In scope | 568 |
| Read without a blocking diagnostic | **562 (98.9 %)**, M3 target ≥ 90 % |
| Rungs / rungs opaque | 9961 / 9 |
| ST routines / with a blocking diagnostic | 239 / 0 |

The six blocking files fail closed for a known reason:

- `l5x.rung-parse` (5): `asqi-carter_lgx-mcp` `DemoCrossProgram.L5X` and
  `DemoUnparsedRungs.L5X`, `stellentus_l5x/test.L5X` and its copy in
  `Gaskony-Ignition_module-plc-emulator`, `votecoffee_RockwellMCPServer` `ReviewDemo.L5X`.
  These are parser test files with deliberately malformed rungs or with `BST/NXB/BND` branch
  mnemonics. The `BST/NXB/BND` syntax is not read (open question: no cited source for it).
- `l5x.xml-rejected` (1): `reh3376_acd-l5x-tool-lib` `PLC100_Mashing_Detailed.L5X` holds invalid
  UTF-8 in comments; the hardened reader refuses it.

Main warning counts: `l5x.unknown-instruction` 660 and `graph.unknown-instruction` 1843
(instructions not in the catalogue, opaque and widening), `lower.unresolved-callee` 218,
`l5x.no-main-routine` 103, `l5x.opaque-language` 76 (FBD/SFC), `l5x.source-protected` 41
(EncodedData, never decoded), `graph.write-to-constant` 40.

## Remaining UNVERIFIED semantics

- All instruction semantics are read from public samples, not from 1756-RM003 (HTTP 403).
- OSR/ONS rung-out and storage-bit behaviour; OTL/OTU when the rung is false (unchanged).
- TON/TOF member semantics (`DN`, `TT`, `ACC`), `?` operands.
- Arithmetic results, overflow and status flags (ADD/SUB/MUL/DIV are dependence-only).
- AOI operand order, EnableIn-false behaviour, Prescan/Postscan.
- Leg scan order inside a branch; MCR/RET/TND as control flow (folded as jumps to unknown
  labels, conservative).
- Module tag names derived from the I/O tree; aliases.
