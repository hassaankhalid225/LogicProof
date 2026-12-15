# Spike S-01 result: LAD/FBD FlgNet → guarded equations

Spike definition: `docs/architecture/RISK_REDUCTION_PLAN.md` § "S-01 LAD/FBD semantics from
SimaticML and SD". This report covers the SimaticML half. SD rungs (Rockwell) belong to the
lp-sd work and are not assessed here.
Date: 2026-12-15. Code: `crates/lp-simaticml` (reader), `crates/lp-lower/src/graph` (folding),
`lp-catalog` (instruction semantics). Decisions: `crates/lp-lower/DESIGN_NOTES.md` G-01..G-14,
`crates/lp-simaticml/DESIGN_NOTES.md` SM-01..SM-12.

**Verdict: met for the code. Partly met for the evidence.** The folding produces the expected
guarded equations with `UId` provenance on every network checked: 12 self-authored and 9
public networks. Unknown instructions are opaque, never identity. The criterion's sources
were not available. No TIA Portal licence was available, so there are no self-authored
*vendor-exported* networks. The expectations rest on research/08 and public permissive
exports, and several vendor semantics stay UNVERIFIED (list below). The equations are
correct for the format as documented in research/08. They are not confirmed against TIA
runtime behaviour.

## Exit criteria

| Criterion | Result |
|---|---|
| 10/10 networks give exactly the expected guarded equations; every equation node carries its source `UId` | **Met, with the source caveat above.** 12/12 synthetic networks in `tests/fixtures/s01_lad.xml` (10 LAD) and `s01_ffbd.xml` (2 F_FBD). The test is `tests/golden.rs::s01_networks_fold_to_the_hand_derived_equations`. It compares every op line, including `uid[...]` (op node first, then the cone). 9/9 public networks were checked by hand against the XML (table below). They were measured locally and not committed. |
| Unknown instructions give opaque ops and coverage gaps, never identity | **Met.** An instruction not in the catalogue gives `Opaque{UnknownInstruction}` with fresh state `instr:<name>:<digest>`, the guard `opaque:instruction-inputs(…)`, outputs as `OpResult`, widening `unknown-instruction` and warning `graph.unknown-instruction` (IR-36; fixture N10; `PID_Compact` in a public sample). A name the catalogue knows only by name or version (`known-name-unverified`, `VersionNotCovered`) is also coarse/opaque, never identity (G-11). |
| Semantics questions with a plan for each | **Met.** See "Open semantics questions" below. |
| Estimate for 30 networks in M2 | **Given.** See "Estimate" below. |

## Networks checked

Synthetic, self-authored and committed (`tests/fixtures`, marked SYNTHETIC in the file):

| # | Network | Expected equation (abridged) |
|---|---|---|
| 1 | LAD self-holding | `#run := and(or(#start, #run), not(#stop))` |
| 2 | FBD AND with negated output | `#alarm := not(and(#a, #b))` |
| 3 | FBD `Sr` | `setreset #sr_mem s=#a r=#b`, `#q1 := op0.q` (catalogue-default) |
| 4 | LAD TON multi-instance | `stateful siemens.ton inst=#t1 in(IN := #a, PT := T#5s)`, `#timer_done := op0.Q` |
| 5 | LAD conditional jump | `jump L_skip if #c` |
| 6 | LAD label + coil | `label L_skip`, `#q2 := #a` |
| 7 | LAD compare on the rail | `#high := gt(#speed, 100)` (with `SrcType` template) |
| 8 | LAD MOVE with EN | `#count := #speed when #a` |
| 9 | LAD FB call, global instance DB | `call ?Motor inst=db[Motor_DB] in(start := #a) out(on => #motor_on)` |
| 10 | LAD unknown instruction | opaque op + `#vendor_out := op0.out` |
| 11 | F_FBD edge boxes into R/S coils + AND into two chained coils (research/08 Excerpt A shape) | `edge falling … mem=#last_ack`, `#fault_latch := FALSE when op0.out`, …, `SafeOut.enable := and(SafeIn.ok, #fault_latch)`, `Lamp := …` |
| 12 | F_FBD `ESTOP1` F-system block | `stateful siemens.fsys.estop1@1.6 …` (pins catalogue-default), `#estop_ok := op0.Q` |

Public permissive samples, checked by hand against the XML. Local measurement only, never
committed:

| Sample (licence) | Language / version | Networks | Result |
|---|---|---|---|
| jmeyer/block_diagram_z3 `Main_Safety_RTG1` (Apache-2.0) | F_FBD V16 | 2 | Equal to research/08 Excerpt A: N-edge into RCoil, P-edge into SCoil, AND into two chained coils, order op4<op5 |
| jmeyer/block_diagram_z3 `example1_Demo` (Apache-2.0) | F_FBD V16 | 3 | `mute_granted := and(is_slow, mute_req)`; `scanners_ok := and(or(left_clear, mute_granted), or(right_clear, mute_req))`; `stop := not(and(scanners_ok, estop_clear))` |
| sparkz/TIA_MCP `Tgp_R_TRIG_LAD` (Apache-2.0) | LAD V21 | 1 | `edge rising #Signal mem=#Storage`, `#Pulse := op0.Q` |
| sparkz/TIA_MCP `MwLadSet` networks 1 and 4 (Apache-2.0) | LAD V21 | 2 | `MwErr.Bit[700] := TRUE when #In` (SCoil); `MwErr.Wd[3] := 16#0005` (MOVE). This check found and fixed a defect: constant indices of unresolved globals collapsed to `[*]` |
| chenquan/TIAOpennessStudio `contact_coil_fb` (MIT) | LAD V15.1 | 1 | `#Running := and(or(#Start, #Mem), not(#Stop))` (research/08) |

The plan asked for 3 LAD V21 networks from Sparkz400. 3 were checked (R_TRIG, MwLadSet 1 and
4). The plan also asked for at least 3 F_FBD networks from jmeyer V16. 5 were checked.

## Local measurement on public samples

49 SimaticML files were taken from permissive repositories: jmeyer (Apache-2.0), sparkz
(Apache-2.0), chenquan (MIT), marzetouna (MIT), tentypcic (MIT), heilingbrunner (MIT),
dlevine-HVAC (MIT) and sawascwoolf (MIT). The licence file was verified for each. The files
hold 82 FlgNet and 12 StructuredText networks. Result with the CLI (`logicproof ir`):

- **48/49 files read with no blocking diagnostic.**
- The one rejected file (`testdata_blocks_two_nets.xml`) has an `ObjectList` root. It is a
  partial file, and rejecting it as "not SimaticML" is correct.
- Warnings across the set:
  - 6 `simaticml.fragment`: single compile-unit files;
  - 5 `lower.unresolved-callee`: blocks from other files;
  - 2 `simaticml.opaque-language`: GRAPH/STL;
  - 1 `graph.unknown-instruction`: `PID_Compact`.

Three issues found in the samples were fixed during the spike:
- a block element as the root, with no `Document` wrapper;
- `Token Text="\r\n"` in SCL token streams;
- the `<Constant Name="…"/>` access shape.

## What the folding covers

Per `crates/lp-lower/DESIGN_NOTES.md`:
- power flow (series → `and`, parallel → `or`, branch/merge), contacts and coils (negated
  too), `SCoil`/`RCoil`, coil chaining, fan-out;
- `A`/`O` boxes with `Negated` pins;
- `Sr`/`Rs` with the catalogue's dominance;
- P/N edge boxes and R_TRIG/F_TRIG with explicit memory (`Edge` ops);
- edge contacts (coarse, UNVERIFIED);
- timers, counters and F-system blocks as `Stateful` ops;
- EN/ENO with `DisabledENO`;
- compare, MOVE, arithmetic and pure boxes;
- FB/FC calls with instance and parameters;
- jumps, jump lists and labels;
- accesses to constants, typed constants, locals, globals (tags, DB members), components and
  constant/variable indices;
- wire-induced partial order (IR-23); `doc_order` is a presentation hint only.

Blocking shapes (IR-12 multi-driver, IR-14 duplicate UId, cycles, dangling references, size
limits) make the network one opaque op (IR-40).

## Open semantics questions and plan

The plan for every question: a self-authored TIA Portal test project, once a licence is
available (founder purchase; RISK_REDUCTION_PLAN ASSUMPTION). Export it with Openness, then
compare the export and the PLCSIM behaviour with the folded equations. The vendor manual
check needs the TIA Portal online help for the instruction.

| ID | Question | Current handling | Plan |
|---|---|---|---|
| Q-S01-1 | Evaluation order inside one FlgNet network beyond wire dependence: e.g. `SCoil` and `RCoil` on the same operand in parallel branches | Only wire-induced order (IR-23); same-operand writes without a wire path stay unordered, with a `doc_order` hint | TIA test network with S and R coils on one bit in both orders, run in PLCSIM |
| Q-S01-2 | `Sr`/`Rs` dominance, and the pin names `s`, `r1`, `q` | From lp-catalog (pins `catalogue-default`, UNVERIFIED in research/08) | Manual + test project |
| Q-S01-3 | Edge contacts (`PContact`/`NContact`): which signal is edge-detected (operand vs power flow) and when the memory bit is updated | Coarse: `opaque:edge-contact-signal(…)`, memory update guarded by an opaque term | Manual (LAD "Scan operand for positive signal edge") + PLCSIM |
| Q-S01-4 | Unwired `in`/`pre`/`en`: power rail or FALSE? | Unwired or `OpenCon` power/enable inputs = TRUE (G-05, UNVERIFIED for `in`/`pre`); unwired data inputs `opaque:not-supplied:<pin>` | Export of boxes with open pins |
| Q-S01-5 | `DisabledENO="true"`: is ENO always TRUE or always copied from EN? | ENO = EN with `DisabledENO`; otherwise `en ∧ opaque:eno-ok(inputs)` | Manual + test |
| Q-S01-6 | Pin lists of F-system blocks (`ESTOP1`, `FDBACK`, `ACK_GL`, `TWO_H_EN`) and their versions | Stateful op; pins kept as wired; `catalogue-default` widening | Safety Programming manual + a test project with each block |
| Q-S01-7 | Unknown instructions: every output depends on every input + fresh state (IR-36). Is Top for the outputs needed instead (Q-G1)? | All-to-all dependence + fresh state | Lead/architecture decision |
| Q-S01-8 | Catalogue ids differ by path: SCL system FB types use `lp_lower::builtins` names (`TON_TIME`), graph ops use `siemens.ton` | Both are deterministic; a cross-language comparison of the same timer sees different ids | Resolved in M2: `lp_lower::builtins` resolves through `lp_catalog::InstructionSemantics`; SCL and LAD/FBD now give `siemens.ton` (test `scl_and_lad_timers_share_the_catalogue_id`) |

## Estimate for 30 networks in M2

- **Code:** no new folding features are needed for the network shapes seen. Missing items:
  STL/GRAPH (opaque by design), the edge-contact semantics (Q-S01-3) and F-system pin lists
  (Q-S01-6). These are catalogue entries, not folding code.
- **Expectations:** 21 networks are checked now (12 synthetic, 9 public). Reaching 30
  **independent** networks with real exports needs either:
  - (a) a TIA licence: ≈ 2 days to author and export 15 networks covering Q-S01-1..6, plus
    ≈ 1 day to write the expected equations and golden tests; or
  - (b) without a licence: ≈ 1.5 days to hand-check 10 more of the 82 public permissive
    networks (chenquan LAD_V0.1, marzetouna, heilingbrunner `boxes`, jmeyer counters). These
    stay local-only, so CI keeps only the synthetic fixtures.
- **Recommendation:** (a). The public samples cannot be committed, and they cannot answer the
  UNVERIFIED semantics questions.
- **Outcome (M2):** path (b) was taken, because no licence was available. 49 SimaticML networks
  are now hand-checked: 31 public and 18 synthetic. The public ones are reproducible through
  `tests/public_samples.json` with the fetch script and an `#[ignore]`d test. See
  `M2_VERIFICATION.md`. Q-S01-1…7 stay open, because only (a) can answer them.
