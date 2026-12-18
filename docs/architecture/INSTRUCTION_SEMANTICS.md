# Instruction semantics catalogue (v1)

| | |
|---|---|
| **Status** | Draft for GATE 2. Catalogue version `2026.12.5` (ADR-0058: `SQR`, `MUX` and the `EN`/`ENO` pins of the standard functions; ADR-0054, `2026.12.4`: vendor-documented IEC counters, `TONR`, IEC timer/counter instance types, `SR`/`RS` dominance and the standard functions `ABS`/`SQRT`/`MIN`/`MAX`/`LIMIT`/`SEL`; levels `E-VEN`/`S-VEN`, §1.2) |
| **Date** | 2026-12-15 (§3.2 `F_TRIG` row and §4.1 note revised 2026-12-16; §3.6 standard functions, §4.1 and §5 revised 2026-12-18) |
| **Owner** | Program-analysis lead (agent B) |
| **Inputs** | `docs/research/08-format-samples.md` (observed names and pins), `docs/research/03-analysis-techniques.md` §1 (IEC semantics pitfalls), `docs/research/02-plc-formats.md`, PRD F-014, FR-014, FR-015 |
| **Used by** | `IR_SPEC.md` §6–7 (folding), `ANALYSIS_SPEC.md` §b.10 (graph construction), §f.8 (equivalence) |

---

## 1. Purpose, status levels and conservative rules

This catalogue lists the instructions LogicProof v1 recognises. For each one it gives:
- the vendor names per format;
- the pins and their direction;
- the **dataflow semantics**: which outputs depend on which inputs and on which internal state;
- edge and timer behaviour;
- the evidence for each of these, and the conservative treatment where evidence is missing.

**Important research gap.** No Siemens or Rockwell **instruction reference manual** was read during research. The Siemens manual read was STEP 7 Safety V21.1, and only its sections §1.2, §8.2, §10.5, §10.8, §10.9, §11.9 and §11.10 (research/04 [S28]). Rockwell manuals returned HTTP 403 (research/02, research/09). As a result, **no entry below is verified against a vendor instruction manual**. Semantics marked S-RES come from IEC 61131-3 behaviour as described in research/03 §1 (with published formal encodings) or from the hand-checked worked examples in research/08. They are *research-supported*, not *vendor-verified*.

### 1.1 Entry schema

```
Entry {
  id:              catalogue id (e.g. "siemens.lad.contact")
  names:           { simaticml_part, sd, l5x, scl } (only names observed or marked UNVERIFIED)
  version_range:   Fact<range of vendor Version attribute>     // F-system instructions carry Version
  pins:            list of { name, dir: in|out|inout|power_in|power_out, type, aliases }
  state:           list of instance members carried across scans (name may be UNVERIFIED)
  timed:           bool                                        // reads Clock (ANALYSIS_SPEC §b.8)
  side_effects:    list of pseudo-locations written (e.g. FIOStatus)
  dependence:      "all-to-all" | matrix out_pin → set(in_pin ∪ state)
  bool_semantics:  formula or none
  equiv:           yes | no                                    // usable by the equivalence check
  encoding_status: E-OBS | E-3P | E-UNV
  semantics_status:S-RES | S-UNV
  sources:         list of research references
}
```

### 1.2 Status levels

| Level | Meaning |
|---|---|
| **E-OBS** | Name (and, where listed, pins) observed in public export samples (research/08). Observed is not vendor-documented |
| **E-3P** | Name reported by a third-party tool or document only (research/03) |
| **E-VEN** | Name (and, where listed, pins and types) documented on a public vendor help page that was read; the entry cites its URL and access date (catalogue 2026.12.4, ADR-0054). Documented is not observed in an export: the spelling in an export file can still differ (UNVERIFIED until observed) |
| **E-UNV** | Not observed and not reported. `UNVERIFIED`: check the vendor manual |
| **S-RES** | Behaviour described in research/03 §1 (IEC semantics; ESBMC-PLC+ encodes TON/TOF/TP, CTU/CTD, R_TRIG/F_TRIG as persistent state, research/03 [23]) or derived in a hand-checked research/08 worked example |
| **S-VEN** | Behaviour described on a public vendor help page that was read (URL in the entry). Only the dataflow and state facts stated there are used; details the page does not state (overflow, ENO, timing edge cases) stay `UNVERIFIED` |
| **S-UNV** | Behaviour `UNVERIFIED`. Only dependence is modelled, conservatively |

### 1.3 Conservative rules (normative)

- **CR-1 (stateful = all-to-all).** In v1, every entry with internal state uses **all-to-all** dependence: every output and every state member depends on every input pin, every state member, and `Clock` if timed. This holds even for S-RES entries. Finer matrices are allowed only for stateless combinational entries (bit logic).
- **CR-2 (pin direction).** Pin directions follow IR §7.1 step 2: catalogue (if the pin list is E-OBS) → callee interface → nested `Sections` of the system type → wiring topology (driver = output, sink = input) → unknown, which means treated as both.
- **CR-3 (unknown instruction).** An instruction not in this catalogue maps to `unknown`: all outputs depend on all inputs plus fresh opaque state, with the widening flag `W(unknown-instruction)` and a coverage gap (FR-014). It is never identity or no-op.
- **CR-4 (equivalence).** `equiv: yes` requires S-RES Boolean semantics **and** E-OBS pins. Every S-UNV entry has `equiv: no`.
- **CR-5 (EN).** If `en` is wired, outputs are may-definitions (IR-20), unless an entry states otherwise with evidence.
- **CR-6 (widening vs coarse dependence).** Two cases are distinguished.
  - **Widened** (`W` flag, can give the verdict *unknown*): entries `unknown` and `known-name-unverified` (§3.12), whose existence or encoding is not observed; and pins whose direction is unknown (CR-2). For these, LogicProof does not know what the construct is.
  - **Coarse** (no `W` flag; paths get the qualifier `coarse`, ANALYSIS_SPEC §g.3): recognised entries with E-OBS encoding whose per-pin semantics is S-UNV (most F-system instructions, edge contacts, SD timer coils, Logix one-shots). LogicProof knows what the instruction is and which pins it has. Only the pin-to-pin dependence is approximated by all-to-all. This may claim a dependence that does not exist (a false *affected*); it never misses one, provided the pin list is complete.

  Pin-list completeness is checked: members read in the program but missing from the pin list are added (IR-09), the type is marked *member-list-incomplete*, and the entry is then treated as widened until reviewed.
- **CR-7 (version change).** A change of an instruction's `Version` attribute (e.g. `FDBACK` `1.5` → another version) is a change of category `logic` on that op.

---

## 2. Notation in the tables

- *Pins* lists pins as `name(dir)`. `pwr` = power flow in LAD. A pin name followed by `?` is `UNVERIFIED` (not observed); the direction then comes from wiring (CR-2).
- *Semantics* uses `x⁻` for the value at the start of the op (previous scan for state) and `x⁺` for the new value.
- *Dep* = dependence: `exact` (the formula's variables) or `all` (CR-1).
- Sources: `[08 §1.2]` = observed in research/08 §1.2; `[08 Ex.A]` = research/08 Excerpt A; `[03 §1.5]` = research/03 §1.5.

---

## 3. Catalogue

### 3.1 Bit logic

| Instruction | Names | Pins | Semantics | State | Dep | Enc / Sem | Equiv | Sources and notes |
|---|---|---|---|---|---|---|---|---|
| NO contact | SimaticML `Contact`; SD `Contact(x)`; L5X `XIC(x)` | `in`(pwr), `operand`(in), `out`(pwr) | `out = in ∧ operand` | — | exact | E-OBS / S-RES | yes | [08 §1.2], [08 §1.8], [08 Ex.D]; chenquan equation `#Running := (#Start OR #Mem) AND NOT #Stop`; SD form [SD-LAD] |
| NC contact | `Contact` + `Negated Name="operand"`; SD `I_Contact(x)`; L5X `XIO(x)` | as above | `out = in ∧ ¬operand` | — | exact | E-OBS / S-RES | yes | [08 §1.2], [08 Ex.C], [08 Ex.D]; SD form and meaning [SD-LAD] (figure: `j = ¬w1 ∧ ¬i`) |
| Coil | `Coil`; SD `Coil(x)`; L5X `OTE(x)` | `in`(pwr), `operand`(out), `out`(pwr) | `operand⁺ = in`; `out = in` (coil chaining) | — | exact | E-OBS / S-RES | yes | [08 Ex.A] (`Coil36.out → Coil37.in`). Inside an L5X `MCR` zone see §3.7. SD form [SD-LAD], [SD-FBD]; SD coil chaining is not shown there, so an SD coil followed by more elements stays provisional (lp-sd SD-19) |
| Negate assignment | `Coil` + `Negated Name="operand"`; SD `I_Coil(x)` | as `Coil` | `operand⁺ = ¬in` | — | exact | E-OBS / S-RES | yes | [SD-FBD] (FBD example ending in `I_Coil`, LAD equivalent `I_Coil`); meaning [SD-NEG]. SD: ends the rung |
| Set coil | `SCoil`; L5X `OTL(x)` | `in`, `operand`, `out?` | if `in`: `operand⁺ = TRUE`, else unchanged | operand | exact | E-OBS / S-RES | yes | [08 Ex.A], [08 Ex.D]; research/03 §A.2 latch `x := x ∨ cond`. `out` pin on S/R coils `UNVERIFIED` |
| Reset coil | `RCoil`; L5X `OTU(x)` | `in`, `operand`, `out?` | if `in`: `operand⁺ = FALSE` | operand | exact | E-OBS / S-RES | yes | as above |
| AND box | `A` (`TemplateValue Card`) | `in1`..`inN`, `out` | `out = in1 ∧ … ∧ inN` | — | exact | E-OBS / S-RES | yes | [08 §1.2], [08 Ex.A] |
| OR box | `O` (`Card`); L5X parallel branch `[ … , … ]`; SD `O(…)` | `in1`..`inN`, `out` | `out = in1 ∨ … ∨ inN` | — | exact | E-OBS / S-RES | yes | [08 §1.2], [08 §3] |
| SD AND box | SD `[NOT] A(in2 := [NOT] v)` | `in1` = the rung's flow (negated by a leading `NOT`), `in2` | as `A` | — | exact | E-OBS / S-RES | yes | [08 §2]; [SD-FBD] (`RUNG #In1 A( in2 := #In2 )`, `NOT A( in2 := NOT #In4 )`). SD `O( in2 := v )` likewise, `in1` = flow ([SD-FBD], `O( in2 := wire#w1 )`) |
| NOT | `Not`; SD `Not()` | `in?`, `out?` | `out = ¬in` | — | exact | E-OBS / S-RES | yes | [08 §1.2], [08 Ex.C] (inverts power flow). Pin names `UNVERIFIED`. SD `Not()` inverts the RLO [SD-LAD] |
| Pin negation | `Negated Name="<pin>"` on any box pin (incl. `out`) | — | negates that pin | — | exact | E-OBS / S-RES | yes | [08 §1.2]; jmeyer Demo: `#stop := NOT(#scanners_ok AND #estop_clear)` |
| XOR | not observed as a `Part` | — | — | — | all | E-UNV / S-UNV | no | `UNVERIFIED`; falls back to `unknown` until added |

### 3.2 Edge detection

| Instruction | Names | Pins | Semantics | State | Dep | Enc / Sem | Equiv | Sources and notes |
|---|---|---|---|---|---|---|---|---|
| Rising-edge box | `PBox` | `in`, `bit`(inout), `out` | `out = in ∧ ¬bit⁻`; `bit⁺ = in` | `bit` | all | E-OBS / S-RES | no | [08 Ex.A] equation (prototype, hand-checked, not vendor-checked) |
| Falling-edge box | `NBox` | `in`, `bit`, `out` | `out = ¬in ∧ bit⁻`; `bit⁺ = in` | `bit` | all | E-OBS / S-RES | no | [08 Ex.A] |
| Rising-edge contact | `PContact`; SD `P_Contact(operand :=, bit :=)` | `in`(pwr), `operand`, `bit`, `out` | edge of `operand` (or of the incoming power) AND-ed with `in`; `bit` updated | `bit` | all | E-OBS / S-UNV | no | [08 §1.2], [08 Ex.C]. Which signal is edge-tested, and whether `bit` updates when `in` is false, is `UNVERIFIED`. Dependence: `out`, `bit` ← `in`, `operand`, `bit⁻` |
| Falling-edge contact | `NContact` | as `PContact` | falling-edge variant | `bit` | all | E-OBS / S-UNV | no | as above |
| R_TRIG | `R_TRIG` (Part with instance; SCL instance call; system type `R_TRIG`) | `CLK`(in), `Q`(out) | `Q = CLK ∧ ¬M⁻`; `M⁺ = CLK` | memory `M` (member name `UNVERIFIED`) | all | E-OBS / S-RES | no | [08 §1.2], sparkz `R_TRIG_LAD` nested sections [08 §1.5]; research/03 §1.5 |
| F_TRIG | `F_TRIG` (Part with instance, Version `1.0`; system type `F_TRIG`) | `CLK`(in), `Q`(out) | `Q = ¬CLK ∧ M⁻`; `M⁺ = CLK` | memory `M` (member name `UNVERIFIED`; the observed type lists Static `Stat_Bit`, role `UNVERIFIED`) | all | E-OBS / S-RES | no | sparkz/TIA_MCP native FBD V21 export: https://github.com/Sparkz400/TIA_MCP, commit `a253d5b9abcf22e386f121bc47b04436ff6801de`, `fixtures/typed-graphical/native/TgpNamespace_F_TRIG_FBD.xml` (accessed 2026-12-15; `crates/lp-simaticml/M2_VERIFICATION.md` P24); research/03 §1.5 (IEC). LAD and other TIA versions not observed |
| L5X one-shot | `ONS(storage)` | rung-in, storage, rung-out | rung-out = rung-in ∧ ¬storage⁻; storage⁺ = rung-in | storage | all | E-OBS / S-UNV | no | mnemonic [08 §3]; semantics `UNVERIFIED` (Rockwell manual not read) |
| L5X one-shot rising / falling | `OSR(…)`, `OSF(…)` | rung-in, storage bit, output bit (argument order `UNVERIFIED`) | output bit = edge of rung-in; storage updated | storage | all | E-OBS / S-UNV | no | [08 §3]; all arguments treated as read and written except literal constants |

All edge memories are persistent and produce next-scan self-dependence (ANALYSIS_SPEC §b.8). Sharing one memory between two edge ops is rule finding RC-05.

### 3.3 Flip-flops

| Instruction | Names | Pins | Semantics | State | Dep | Enc / Sem | Equiv | Sources and notes |
|---|---|---|---|---|---|---|---|---|
| SR flip-flop | `Sr`; SD `S_SR(operand, r1 := …)` | `s`, `r1`, `q`; memory operand pin `operand?` | reset-dominant: `q⁺ = ¬r1 ∧ (s ∨ q⁻)` | memory operand | exact: `q`, memory ← `s`, `r1`, memory⁻ | E-OBS / S-VEN | no | pins hadefuwa [08 §1.2]. Since 2026.12.4: Siemens FBD help "SR: Set/reset flip-flop" [VEN-SR]: input `R1` has priority (reset-dominant); `Q` follows the operand's state. The LAD page and SD `S_SR` were not read (same instruction assumed, UNVERIFIED). Research/03 §1.7 (IEC SR set-dominant) concerns IEC naming, not this Siemens box |
| RS flip-flop | `Rs` | `r`, `s1`, `q`, `operand?` | set-dominant: `q⁺ = s1 ∨ (¬r ∧ q⁻)` | memory operand | exact (as above) | E-OBS / S-VEN | no | Siemens FBD help "RS: Reset/set flip-flop" [VEN-RS]: input `S1` has priority (set-dominant) |

### 3.4 Timers

| Instruction | Names | Pins | Semantics (dataflow) | State | Timed | Dep | Enc / Sem | Equiv | Sources and notes |
|---|---|---|---|---|---|---|---|---|---|
| On-delay | `TON` (Part with instance; system type e.g. `TON_TIME`); SCL instance call; SD `{ S7_Templates := "time_type := Time" } "Db".TON( pt := …, et => … )` | `IN`, `PT`, `Q`, `ET` (V18+); `pt`, `q` in V15.1 | `Q` becomes true when `IN` has been true for at least `PT`; `ET` = elapsed time; `Q, ET, state ⁺ = f(IN, PT, state⁻, Clock)` | instance | yes | all | E-OBS / S-RES | no | [08 §1.2] (both pin spellings, edge case 11); research/03 §1.6. Siemens specifics (PT change while running, ET when IN false, `TemplateValue time_type`) `UNVERIFIED`. SD form [SD-LAD] ("Boxes are listed in the RUNG that is linked to the EN or IN parameter"), [SD-FBD] (rung → `IN`, `Q` → coil) |
| Off-delay | `TOF` | as `TON` | `Q` true while `IN` true and for `PT` after `IN` falls | instance | yes | all | E-OBS / S-RES | no | [08 §1.2]; research/03 §1.6 |
| Pulse | `TP`; SD `#inst.TP(pt := …, et => )` | `IN`?, `PT`/`pt`, `Q`?, `ET`/`et` | pulse of length `PT` on a rising `IN` | instance | yes | all | E-OBS / S-RES | no | [08 §1.2], [08 §2] |
| Timer coils (SD) | `TP_Coil`, `TON_Coil` | rung power, instance, preset (argument names `UNVERIFIED`) | start the named timer type on the instance with rung power as `IN` | instance | yes | all | E-OBS / S-UNV | no | names [08 §2]; meaning inferred from names; SimaticML names for timer coils not observed (→ `unknown` until seen) |
| Reset timer coil (SD) | `RT_Coil` | rung power, instance | resets the instance when powered (inferred) | instance | no | all | E-OBS / S-UNV | no | [08 §2]; meaning `UNVERIFIED` |
| Preset timer coil (SD) | `PT_Coil` | rung power, instance, value | loads a preset into the instance when powered (inferred) | instance | no | all | E-OBS / S-UNV | no | [08 §2]; meaning `UNVERIFIED` |
| IEC timer instance family | system types `TON_LTIME` (→ `siemens.ton.iec-instance`), `TOF_TIME`, `TOF_LTIME` (→ `siemens.tof.iec-instance`), `TP_TIME`, `TP_LTIME` (→ `siemens.tp.iec-instance`) | as `TON` / `TOF` / `TP` | as the base instruction | instance | yes | all | E-VEN / S-RES (`TOF`: S-VEN) | no | Added 2026.12.3 by analogy with the observed `TON_TIME` (E-UNV, widened). Since 2026.12.4 the instance types are listed on the Siemens SCL help pages of `TON`/`TOF`/`TP` [VEN-TON], [VEN-TOF], [VEN-TP] (instance types `TON_TIME`/`TON_LTIME` etc., `IEC_TIMER`, `IEC_LTIMER`): names `documented`, E-VEN, so the instances are **precise** |
| IEC timer data block | `IEC_TIMER`, `IEC_LTIMER` (DB of that type, called `"Db".TON(…)`, `.TOF`, `.TP`, `.TONR`) | as the called instruction | as the called instruction | the DB | yes | all | E-VEN / S-VEN | no | [VEN-TON], [VEN-TOF], [VEN-TP], [VEN-TONR]: these types are the documented instance types; lp-lower lowers `"Db".TON(…)` as `siemens.ton` with the DB as instance (DESIGN_NOTES L-04) |
| Retentive on-delay (Siemens) | `TONR` (system types `TONR_TIME`, `TONR_LTIME`) | `IN`, `R`, `PT`, `Q`, `ET` | accumulates time while `IN` is set; `R` resets the accumulated time (details as on [VEN-TONR]; only the dataflow is modelled) | instance | yes | all | E-VEN / S-VEN | no | Siemens SCL help "TONR: Time accumulator" [VEN-TONR]. Other `TONR_*` spellings are not listed and stay `unknown` |
| L5X timers | `TON(tag, preset, accum)`, `TOF(…)`, `RTO(…)` | rung-in, timer tag, preset, accum (`?` placeholders possible, e.g. `TON(?,?)`) | timer tag members (`.DN`, `.ACC` referenced in research; `.EN`, `.TT` `UNVERIFIED`) ← rung-in, preset, accum, tag⁻, Clock | timer tag | yes | all | E-OBS / S-RES (IEC-like) / Logix specifics S-UNV | no | mnemonics [08 §3]; argument form [08] IR sketch. `RTO` retentive accumulation `UNVERIFIED`. Timer tag data (`<Data Format="L5K">` `[ctrl,PRE,ACC]`, layout `UNVERIFIED`, or `Format="Decorated"`) is kept as one raw start value of the whole tag (holdout2 F-3, lp-l5x L5-19): **no member is excluded**, `PRE` and `ACC` included. Whether `ACC` (an online value) differs between two exports of an unchanged project is `UNVERIFIED`; if it does, such a difference is reported as a `restart-only` start-value change (noise, but conservative) |
| L5X reset | `RES(tag)` | rung-in, tag | resets the timer/counter tag when rung-in is true | tag | no | all | E-OBS / S-UNV | no | [08 §3] |

A change of the preset value (`PT`, L5X preset argument) is category `timer-preset` (ANALYSIS_SPEC §f.5).

### 3.5 Counters

| Instruction | Names | Pins | Semantics | State | Dep | Enc / Sem | Equiv | Sources and notes |
|---|---|---|---|---|---|---|---|---|
| Up counter | `CTU` (Part with instance; system types `CTU_SINT` … `CTU_ULINT`) | `CU`, `R`, `PV` in; `Q`, `CV` out | counts rising edges of `CU`; `R` clears `CV`; `Q = CV ≥ PV` | instance (count + edge memory) | all | E-OBS (name) / S-VEN | no | [08 §1.2]; Siemens SCL help "CTU: Count up" (V21) [VEN-CTU] (pins, `Q = CV >= PV`, instance types; `LINT`/`ULINT` on S7-1500 only). One sentence on that page names `CTUD_<DataType>`; read as a page error, not used |
| Down counter | `CTD` (system types `CTD_SINT` … `CTD_ULINT`) | `CD`, `LD`, `PV` in; `Q`, `CV` out | decrements `CV` on count pulses at `CD` (edge details as on [VEN-CTD]; only the dataflow is modelled); `LD` loads `PV`; `Q = CV ≤ 0` | instance | all | E-VEN / S-VEN | no | Siemens SCL help "CTD: Count down" [VEN-CTD] |
| Up-down counter | `CTUD` (system types `CTUD_SINT` … `CTUD_ULINT`) | `CU`, `CD`, `R`, `LD`, `PV` in; `QU`, `QD`, `CV` out | up on `CU`, down on `CD` (both in one cycle: `CV` unchanged); `R`, `LD` as above; `QU = CV ≥ PV`, `QD = CV ≤ 0` | instance | all | E-VEN / S-VEN | no | Siemens SCL help "CTUD: Count up and down" [VEN-CTUD] |
| IEC counter data block | `IEC_SCOUNTER`, `IEC_USCOUNTER`, `IEC_COUNTER`, `IEC_UCOUNTER`, `IEC_DCOUNTER`, `IEC_UDCOUNTER`, `IEC_LCOUNTER`, `IEC_ULCOUNTER` (called `"Db".CTU(…)` etc.) | as the called instruction | as the called instruction | the DB | all | E-VEN / S-VEN | no | [VEN-CTU], [VEN-CTD], [VEN-CTUD] list these as instance types |
| L5X counters | `CTU(tag, preset, accum)`, `CTD(…)` | rung-in, counter tag, preset, accum | counter tag members ← rung-in, preset, accum, tag⁻ | counter tag | all | E-OBS / S-UNV | no | [08 §3] |

### 3.6 Move, compare, arithmetic, conversion

All entries here are combinational on their own (except `Dec` and L5X `COP` with a variable length). They have `equiv: no` because the v1 equivalence check covers pure Boolean logic only (ANALYSIS_SPEC §f.8).

| Instruction | Names | Pins | Semantics | Dep | Enc / Sem | Sources and notes |
|---|---|---|---|---|---|---|
| Move | `Move` (`DisabledENO` possible) | `en`, `in`?, `out1`, `eno`; more outputs with cardinality `UNVERIFIED` | `out1⁺ = in` when `en` | exact | E-OBS / S-RES | [08 §1.2]; `in` pin name `UNVERIFIED` |
| S_Move | `S_Move` | from wiring | `UNVERIFIED` (name only) | all | E-OBS / S-UNV | [08 §1.2]; check STEP 7 help |
| Compare (LAD/FBD) | `Eq`, `Ne`, `Gt`, `Ge`, `Lt`, `Le` (`TemplateValue SrcType`) | power/`in`?, two operands?, `out` | `out = pwr ∧ (op1 ⊙ op2)` | exact over all wired inputs | E-OBS / S-RES | [08 §1.2]; pin roles `UNVERIFIED` → CR-2 |
| Add / Mul | `Add`, `Mul` | `en`, `in1`.. (cardinality), `out`, `eno` | `out = in1 + …` / `in1 × …`; ENO false on overflow `UNVERIFIED` | exact (ENO: all) | E-OBS / S-RES | [08 §1.2] |
| Sine | `Sin` | `en`, `in`?, `out`, `eno` | `out = sin(in)` | exact | E-OBS / S-RES | [08 §1.2] |
| Standard functions (SCL, catalogue 2026.12.4) | `ABS`, `SQRT`, `MIN` (inputs `IN1`…), `MAX`, `LIMIT` (`MN`, `IN`, `MX`), `SEL` (`G`, `IN0`, `IN1`) | inputs as listed, function value | the result depends on every input (values per the pages; overflow, invalid values and ENO `UNVERIFIED`) | exact (result ← all inputs) | E-VEN / S-VEN | Siemens SCL help pages [VEN-MATH], [VEN-SEL]. Lowered as pure calls (DESIGN_NOTES L-09). Since 2026.12.5 the `EN` (in) / `ENO` (out) pins are documented from the LAD pages [VEN-LAD-ENO]; see the next rows for `ENO => x` |
| `SQR` (SCL, catalogue 2026.12.5) | `SQR` | one input, function value | result = input squared; ENO ← `EN`, input | exact | E-VEN / S-VEN | [VEN-SQR] (SCL page: one floating-point input, function value is the square). Pure call |
| `MUX` (SCL, catalogue 2026.12.5) | `MUX(K, IN0, IN1, …, INELSE)` | `K` (selector), `IN0`… (variadic), `INELSE`, function value; `EN`/`ENO` | result ← `K`, every `IN`, `INELSE` (the selected input, or `INELSE` when `K` is out of range); ENO ← `EN`, `K`, inputs (LAD page: ENO 0 if EN is 0, `K` out of range or an error) | exact | E-VEN / S-VEN | [VEN-MUX]. The SCL page (EN and DE) states: "If a tag with a valid data type is specified at the input parameters and the K parameter has a negative integer, the value of the tag is changed." Which tag and which value are not stated, so a call is a pure value **only** when `K` cannot be negative (a literal ≥ 0 or a plain operand of type `USInt`/`UInt`/`UDInt`/`ULInt` as the lowering resolves it, L-09; bit strings such as `Byte`/`Word` are not accepted); otherwise it stays an unresolved call (Top). A call **without a named `INELSE`** also stays unresolved (lead decision, ADR-0058): the SCL page says "If the input at the K parameter is located outside the available inputs and the INELSE input is not used, the function value is invalid" and does not say what the target then holds. Its arguments always count as written for the index-range facts (L-19) |
| `ENO => x` on a standard function (catalogue 2026.12.5) | `ABS`, `SQRT`, `SQR`, `MIN`, `MAX`, `LIMIT`, `SEL`, `MUX` with `ENO => x` | `ENO` (out, documented) | `x⁺ = opaque(EN, every argument, x⁻)` (dependence only: the ENO value conditions per [VEN-LAD-ENO] are not modelled) | all | E-VEN / S-VEN (pins); value `UNVERIFIED` | Lowered as the pure value plus an `Assign` of `x` (`Opaque{eno:<id>}`) that reads every argument and the old `x`, so a change of any argument reaches readers of `x` and keeping the old value is covered. That SCL accepts `ENO => x` on these functions is `UNVERIFIED` (no public SCL page on the EN/ENO mechanism was found); any other output argument, or `ENO` on a function without a documented `ENO` pin (e.g. the conversions), stays an unresolved call. `DEMUX` was read [VEN-DEMUX] and is **not** catalogued (it writes outputs; its note on implicit conversion changing unselected outputs is not precise enough), so it stays `unknown` |
| Decrement | `Dec` | `en`, operand (inout)? | `operand⁺ = operand⁻ − 1` (inferred from name) | all (operand reads and writes itself) | E-OBS / S-UNV | [08 §1.2] |
| Type conversion (SCL) | `Instruction` + `NamelessParameter`, e.g. `INT_TO_REAL` | argument, result | pure conversion | exact | E-OBS / S-RES | [08 §1.3] |
| Move with type templates | `TemplateValue` `SrcType`, `DestType`, `AutomaticTyped` | — | type information only | — | E-OBS | [08 §1.2]; template changes are `attribute` changes |
| L5X move | `MOV(src, dest)`, `MOVE(…)` | rung-in, src, dest | `dest⁺ = src` when rung-in | exact | E-OBS / S-RES (MOV) ; `MOVE` S-UNV | [08 §3] |
| L5X copy | `COP(src, dest, length)` | rung-in, src, dest, length | copies `length` elements from `src` to `dest` | all; `dest` = whole containing array (or `Top` if not an array), `W(pointer-target)` | E-OBS / S-UNV | [08 §3]; research/03 §A.5 / research/08 "Tricky cases" (`COP` with length) |
| L5X compute | `CPT(dest, expr)` | rung-in, dest, expression | `dest⁺ = expr` | exact over the parsed expression | E-OBS / S-RES | [08 §3]; argument splitting must track parenthesis depth |
| L5X compares | `EQU`, `EQ`, `NE`, `LT`, `GT`, `LE`, `GE`, `GEQ`, `GRT`, `LES`, `LEQ`, `LIM`, `LIMIT`, `MEQ`, `CMP` | rung-in, operands | rung-out = rung-in ∧ comparison | exact over operands | E-OBS / S-RES (EQU…LEQ); `LIM`, `LIMIT`, `MEQ`, `CMP` S-UNV | [08 §3] |
| L5X arithmetic and not-equal (M3, catalogue 2026.12.2) | `NEQ(a, b)`; `ADD`, `SUB`, `MUL`, `DIV` `(srcA, srcB, dest)` | rung-in, operands, dest | `NEQ`: rung-out = rung-in ∧ a ≠ b. Arithmetic: `dest⁺ = f(srcA, srcB)` when rung-in, folded as a dependence-only opaque expression (operand order not kept); overflow/divide-by-zero status bits and rung-out effect `UNVERIFIED` | all (dependence only, coarse) | E-OBS / S-UNV | Encoding observed in public MIT samples: reh3376/acd-l5x-tool-lib@45d3b7b `Analog_Input_AOI.L5X#L1020`, `MashCooler_DeviceLogic_Program.L5X#L17978` (accessed 2026-12-16). Rockwell 1756-RM003 blocked (HTTP 403) — needs manual review by the founder (L-45) |

### 3.7 Program control

| Instruction | Names | Semantics (control) | Enc / Sem | Sources and notes |
|---|---|---|---|---|
| Jump | SimaticML `Jump` (target via `Access Scope="Label"`); SD `JumpCoil()`; L5X `JMP(label)` | if power: continue at the label's network/rung | E-OBS / S-RES | [08 §1.2], [08 §2], [08 §3]. Backward jumps allowed in the CFG |
| Jump if not | SD `I_JumpCoil()` | if **no** power: jump (inferred from the `I_` prefix as in `I_Contact`) | E-OBS / S-UNV | [08 §2] |
| Jump list | SimaticML `JmpList` (`dest0`..`dest3`); SD `JumpList` | jump to destination selected by an index input (index pin name `UNVERIFIED`) | E-OBS / S-RES | [08 §1.2] |
| Switch | SD `Switch` | multi-way branch (`UNVERIFIED`) | E-OBS / S-UNV | [08 §2]; all branch targets are control successors |
| Label | SimaticML `Labels/LabelDeclaration` + `Label Name`; SD `Label()`; L5X `LBL(label)` | jump target | E-OBS | [08 §1.2], [08 §3] |
| Return | SD `ReturnCoil()`; L5X `RET`; SCL `RETURN` | if power: end the body | E-OBS / S-RES | [08 §2], [08 §3] |
| L5X subroutine | `JSR(routine, …)`, `SBR`, `RET` | call of a routine (parameters `UNVERIFIED`) | E-OBS / S-UNV | [08 §3]; modelled as *Call* with all arguments read and written |
| L5X master control reset | `MCR` | zone: when the zone condition is false, outputs in the zone are de-energised (`UNVERIFIED`) | E-OBS / S-UNV | [08 §3] "must be modelled, not dropped"; IR §6.9 zone model |
| L5X always false | `AFI` | rung condition forced false | E-OBS / S-UNV | [08 §3] |
| L5X temporary end | `TND` | ends the routine/scan early when true (`UNVERIFIED`) | E-OBS / S-UNV | [08 §3]; zone model |
| L5X loop | `FOR`, `BRK` | loop over a routine (`UNVERIFIED`) | E-OBS / S-UNV | [08 §3]; CFG back edge, all operands read and written |
| L5X no-op | `NOP` | none | E-OBS / S-RES | [08 §3] |

### 3.8 Calls

| Form | Names | Semantics | Sources |
|---|---|---|---|
| User FB/FC call (graphical) | `Call` + `CallInfo Name BlockType` + `Instance Scope` + `Parameter Name Section Type` | *Call* op; parameters by `NameCon` pin names; IR-19 binding model | [08 §1.2] |
| SCL call | `Access Scope="Call"` + `CallInfo`/`Instance`/`Parameter` | *Call*; `:=` inputs/inouts, `=>` outputs | [08 §1.3] |
| SD call | `#inst.FB(…)` | *Call* | [08 §2] |
| L5X AOI call | mnemonic = AOI name | *Call*; AOI parameters with `EnableIn`/`EnableOut` | [08 §3] |
| EN/ENO on calls | `en`/`eno` pins | IR-20: `en` guards; `eno = en ∧ ok` with `ok` opaque | [08 §1.2] |

### 3.9 Siemens F-system instructions

F-system instructions appear as a `Part` with an `Instance` and a `Version`, not as a `Call` [08 §1.2]. Their instances are declared as interface members with `Datatype="<name>" Version="…"` [08 §1.2]. Template values `f_user_card`, `f_image_card` and `codedbool_type` are observed; their meaning is `UNVERIFIED`, so a change of any of them is an `attribute` change.

**None of the functional descriptions below has been read in a Siemens manual.** Each must be checked in the STEP 7 Safety manual (instruction chapter, not read in research). Until then, every entry is all-to-all over its instance and `timed` (conservative). Observed entries are *coarse*; `SFDOOR` and `MUTING` are *widened* (CR-6).

| Instruction | Evidence of existence | Observed encoding | Pins known from samples | Dataflow model (v1) | Enc / Sem |
|---|---|---|---|---|---|
| `ESTOP1` | Observed: deluale `F_Estop_FB` (V19, `Version="1.6"`); SD `lsafe-estop` (`{ f_user_card := "1"; f_image_card := "0" }`) [08 §1.2, §2] | `Part Name="ESTOP1" Version="1.6"` with `Instance` | None listed in research. An SD actual parameter `ACK_NEC` appears in the SD fixtures [08 edge case 19]; its link to `ESTOP1` is `UNVERIFIED` | Stateful, all-to-all over pins and instance; `Clock` read (a delayed stop would need time; `UNVERIFIED`) | E-OBS / S-UNV. Function presumed from the name (emergency stop); **check the STEP 7 Safety manual** |
| `FDBACK` | Observed: alon211 `SafetyZone1Actuators` [08 §1.2] | `Part Name="FDBACK" Version="1.5"`, `Instance Scope="LocalVariable"` → `instContactor`; `TemplateValue f_user_card`/`f_image_card`; member `Datatype="FDBACK" Version="1.5"` | Output member `ERROR` (read as `#instContactor.ERROR` [08 §1.5]) | Stateful, all-to-all; `Clock` read (`UNVERIFIED`) | E-OBS / S-UNV. Function presumed from the name (feedback monitoring); check the manual |
| `ACK_GL` | Observed in `Part Name` list [08 §1.2]; also recognised by simaticml-decoder (research/03 §2) | `Part Name="ACK_GL"` | none listed | Stateful, all-to-all; **plus side effect**: writes `FIOStatus(m)` for every F-I/O module `m` of its F-runtime group (all F-I/O of the device if the group is unknown). This keeps a change to its acknowledgement input visible to every function that reads those F-I/O (ANALYSIS_SPEC §a.3) | E-OBS / S-UNV. Presumed: global acknowledgement for F-I/O reintegration; check the manual |
| `ACK_OP` | Observed in `Part Name` list [08 §1.2] | `Part Name="ACK_OP"` | none listed | Stateful, all-to-all. If a pin is bound to an HMI-writable location, the `Ext` source makes it visible in feeder traces (rule RC-01) | E-OBS / S-UNV. Presumed from the name: operator acknowledgement (possibly from an HMI); check the manual |
| `TWO_H_EN` | Observed in `Part Name` list [08 §1.2] | `Part Name="TWO_H_EN"` | none listed | Stateful, all-to-all; `Clock` read (`UNVERIFIED`) | E-OBS / S-UNV. Presumed from the name: two-hand control with enable; check the manual |
| `SFDOOR` | Third-party only: simaticml-decoder "recognises F-system safety boxes (ACK_GL, ESTOP1, SFDOOR, FDBACK)" (research/03 §2 [62]); PRD F-014 | not observed in our samples | none | Catalogue entry `known-name-unverified`: same dependence as `unknown`, but reported by name | E-3P / S-UNV. Check the STEP 7 Safety manual |
| `MUTING` | **No research evidence** | not observed | none | Catalogue entry `known-name-unverified` (as `SFDOOR`); if the name never appears in real exports, remove it | E-UNV / S-UNV. **UNVERIFIED: check the STEP 7 Safety manual** |
| Other F-system instructions (e.g. safety communication) | not researched | — | — | `unknown` (CR-3) | — |

### 3.10 Rockwell safety instructions (L5X)

Mnemonics observed in L5X safety programs [08 §3]: `ESTOP`, `RIN`, `DCS`, `LC`, `ROUT`, `CROUT`. Arguments can contain spaces (e.g. `Equivalent - Active High` in a `DCS(…)` call). No Rockwell instruction manual was read (research/02, research/09).

| Mnemonic | Dataflow model (v1) | Enc / Sem | Notes |
|---|---|---|---|
| `ESTOP`, `RIN`, `DCS`, `LC`, `ROUT`, `CROUT` | Stateful, all-to-all. State = the instruction's backing tag if one of the operands is a tag of a structured type, otherwise a fresh pseudo-location per occurrence; `timed` (conservative). Enumerated configuration arguments (e.g. `Equivalent - Active High`) are constants: a change is category `parameter` | E-OBS / S-UNV | Semantics and operand order `UNVERIFIED`: check the GuardLogix safety instruction reference (manual review, research/09 blocked list) |

**Class isolation (not an instruction semantic).** Whether a GuardLogix controller rejects standard code that writes safety-class tags, safety code that writes standard tags, or safety Add-On Instructions in standard code is `UNVERIFIED` (L-45). No instruction entry assumes it: dependences across the class boundary are kept (ANALYSIS_SPEC AL-11). lp-safety flags such accesses as rules `CL-01`..`CL-10` (`crates/lp-safety/DESIGN_NOTES.md` SB-13).

### 3.11 SCL/ST operators and statements

| Construct | Semantics | Dep | Enc / Sem | Equiv | Notes |
|---|---|---|---|---|---|
| `:=` assignment | *Assign* | exact | E-OBS (`Token Text=":="` [08 Ex.B]) / S-RES | yes (Boolean) | |
| `AND`, `OR`, `XOR`, `NOT` | Boolean operators | exact | E-UNV in samples (SCL tokens other than `:=` and `+` not listed in research) / S-RES (IEC ST) | yes | `&` as an AND alias `UNVERIFIED` |
| `+`, `-`, `*`, `/`, `MOD`, `**` | arithmetic | exact | `+` E-OBS [08 Ex.B]; others E-UNV / S-RES (IEC ST); overflow and integer division rounding `UNVERIFIED` | no | |
| `=`, `<>`, `<`, `<=`, `>`, `>=` | comparisons | exact | E-UNV / S-RES | no | |
| IF / CASE / FOR / WHILE / REPEAT / EXIT / CONTINUE / RETURN / GOTO | control flow (IR §6.12) | control | S-RES (IEC ST; SCL labels and jumps per research/03 §4) | — | full Siemens SCL grammar `UNVERIFIED` |
| FB call, function call, `Instruction` built-ins | §3.8; built-ins through this catalogue | per entry | E-OBS [08 §1.3] | per entry | |

### 3.12 Unknown and known-name-unverified

| Entry | Dataflow model | Reporting |
|---|---|---|
| `unknown` | all outputs (wired outputs, instance members, InOut operands) ← all inputs + fresh persistent state; `W(unknown-instruction)` | coverage gap with location and name (FR-014) |
| `known-name-unverified` | same as `unknown`; `W(unverified-semantics)` | reported by name and listed in the verification backlog |

---

## 4. Verification backlog

| # | Item | Where to check | Unblocks |
|---|---|---|---|
| VB-1 | F-system instructions: existence, pins, function, timing behaviour, side effects (`ESTOP1`, `FDBACK`, `ACK_GL`, `ACK_OP`, `TWO_H_EN`, `SFDOOR`, `MUTING`, others) | SIMATIC STEP 7 Safety manual (V21.1, A5E02714440-AS; instruction chapter not read), plus our own authored exports | precise pins; removal of `Clock`/side-effect over-approximation; FR-021 accuracy |
| VB-2 | `Sr`/`Rs`/`S_SR` dominance and memory-operand pin | STEP 7 basic instructions help; own test export | `equiv: yes` for flip-flops. **Partly closed 2026.12.4:** `Sr` reset-dominant and `Rs` set-dominant per the FBD help [VEN-SR], [VEN-RS]; LAD and SD `S_SR` pages and the memory-operand pin in exports still open |
| VB-3 | `PContact`/`NContact`: edge-tested signal; memory update when power is false | STEP 7 help; own test export | `equiv: yes` for edges |
| VB-4 | Timer behaviour details (PT change while running; ET when IN false; `time_type`); SD timer coils `RT_Coil`, `PT_Coil` | STEP 7 help | timing change classification |
| VB-5 | Pin names of `Not`, `Move` (`in`), compare boxes, `CTU`, `JmpList` index, `S_Move` meaning, `Dec` | own test exports (wiring shows pin names) | fewer direction-unknown pins. **`CTU` pins documented 2026.12.4** ([VEN-CTU]: `CU`, `R`, `PV`, `Q`, `CV`; the SimaticML `Part` pin spellings are still not observed) |
| VB-6 | FlgNet evaluation order (IR-23) | own test export (research/08 open question 1) | kills inside networks |
| VB-7 | Logix semantics: `ONS`/`OSR`/`OSF`, timers/counters members, `MCR`, `AFI`, `TND`, `COP`, `LIM`/`MEQ`/`CMP`, safety instructions | Rockwell Logix instruction and GuardLogix safety references (blocked; manual review, research/09) | M3 (Rockwell) |
| VB-8 | Siemens temp initialisation (ANALYSIS_SPEC §b.9) | STEP 7 help | removal of `Undef` edges |
| VB-9 | ENO behaviour per instruction (overflow, disabled outputs written or not) | STEP 7 help | fewer may-definitions |

### 4.1 Spec issues found while transcribing the catalogue (2026-12-15)
The `lp-catalog` transcription (`crates/lp-catalog/README.md`, CQ-1..CQ-8) recorded these points. Until this spec is revised, the catalogue uses the **lower** status or the more conservative reading:
- L5X timers have a mixed status ("S-RES (IEC-like) / Logix specifics S-UNV") and `RET` appears with two statuses; both are recorded as S-UNV.
- CR-1 (stateful ⇒ all-to-all) vs. the `exact` dependence given for set/reset coils and `Sr`/`Rs`: their state is read as operand state; exact rows are kept; the S/R coil `out?` pin got a conservative row.
- CR-4 asks for E-OBS pins for `equiv`, but `Not`, SD `A`, `SCoil`/`RCoil` and SCL operators with E-UNV encoding have `equiv: yes`; kept as written, validated at entry level.
- `F_TRIG` was E-UNV / S-RES and therefore widened (CR-6). Since catalogue `2026.12.1` (2026-12-16) it is E-OBS / S-RES and precise, like `R_TRIG`: the Part, its pins `CLK`/`Q` and the system type were observed in one public native FBD V21 export (§3.2 row). Observed is not vendor-documented; the role of the instance member `Stat_Bit` stays `UNVERIFIED`.
- F-system template values have no row; E-OBS / S-UNV taken from the §3.9 introduction.
- Rows without pin directions: directions inferred from the row's formula or dependence and noted per entry; placeholder pin names are unverified.
- `R_TRIG`/`F_TRIG`: IR_SPEC §6.5 says *Edge* op; the interim `lp-lower` table emits *Stateful*. The catalogue says `edge`; `lp-lower` follows when it is wired to `lp-catalog`.
- (Mostly closed by catalogue 2026.12.4, ADR-0054: `TONR`, `CTD`, `CTUD`, `IEC_TIMER`, `IEC_COUNTER` and `ABS`, `SQRT`, `MIN`, `MAX`, `LIMIT`, `SEL` now have vendor-documented rows; the SD/LAD `SR` spellings remain; `SQR` and `MUX` (non-negative selector only) added in 2026.12.5, ADR-0058; `DEMUX` stays unknown.) The interim `lp-lower` table knows names this spec does not list (e.g. `TONR`, `CTD`, `CTUD`, `IEC_TIMER`, `SR`/`RS` system types, pure functions such as `ABS`, `SQRT`, `MIN`, `MAX`). Through the catalogue they resolve to `unknown` and widen until entries with sources are added here. Since catalogue `2026.12.3` (holdout2 F-6), `TOF_TIME`, `TP_TIME` and `TON_LTIME`/`TOF_LTIME`/`TP_LTIME` have the §3.4 "IEC timer instance family" row (E-UNV names, widened).

Each closed item updates the catalogue version (FR-015), changes the entry's status to vendor-documented (`E-VEN`/`S-VEN`, added in catalogue 2026.12.4; the validator requires a `url` source for every such entry, name or pin), and adds a regression test.

## 5. Sources

Vendor help pages read for catalogue 2026.12.4 (ADR-0054), all accessed 2026-12-17 (the pages render with JavaScript; read with a browser-capable fetch):
- [VEN-CTU] https://docs.tia.siemens.cloud/r/en-us/v21/scl-s7-1200-s7-1500-s7-1200-g2/counter-operations-s7-1200-s7-1500-s7-1200-g2/ctu-count-up-s7-1200-s7-1500-s7-1200-g2
- [VEN-CTD] https://docs.tia.siemens.cloud/r/en-us/v21/scl-s7-1200-s7-1500-s7-1200-g2/counter-operations-s7-1200-s7-1500-s7-1200-g2/ctd-count-down-s7-1200-s7-1500-s7-1200-g2
- [VEN-CTUD] https://docs.tia.siemens.cloud/r/en-us/v21/scl-s7-1200-s7-1500-s7-1200-g2/counter-operations-s7-1200-s7-1500-s7-1200-g2/ctud-count-up-and-down-s7-1200-s7-1500-s7-1200-g2
- [VEN-TON], [VEN-TOF], [VEN-TP], [VEN-TONR] https://docs.tia.siemens.cloud/r/en-us/v20/scl-s7-1200-s7-1500/timer-operations-s7-1200-s7-1500/ + `ton-generate-on-delay-s7-1200-s7-1500`, `tof-generate-off-delay-s7-1200-s7-1500`, `tp-generate-pulse-s7-1200-s7-1500`, `tonr-time-accumulator-s7-1200-s7-1500`
- [VEN-SR] https://docs.tia.siemens.cloud/r/en-us/v20/fbd-s7-1200-s7-1500/bit-logic-operations-s7-1200-s7-1500/sr-set/reset-flip-flop-s7-1200-s7-1500
- [VEN-RS] https://docs.tia.siemens.cloud/r/en-us/v20/fbd-s7-1200-s7-1500/bit-logic-operations-s7-1200-s7-1500/rs-reset/set-flip-flop-s7-1200-s7-1500
- [VEN-MATH] https://docs.tia.siemens.cloud/r/en-us/v20/scl-s7-1200-s7-1500/math-functions-s7-1200-s7-1500/ + `abs-form-absolute-value-s7-1200-s7-1500`, `sqrt-form-square-root-s7-1200-s7-1500`, `min-get-minimum-s7-1200-s7-1500`, `max-get-maximum-s7-1200-s7-1500`, `limit-set-limit-value-s7-1200-s7-1500`
- [VEN-SEL] https://docs.tia.siemens.cloud/r/en-us/v20/scl-s7-1200-s7-1500/word-logic-operations-s7-1200-s7-1500/sel-select-s7-1200-s7-1500

Vendor help pages read for catalogue 2026.12.5 (ADR-0058), all accessed 2026-12-18:
- [VEN-SQR] https://docs.tia.siemens.cloud/r/en-us/v20/scl-s7-1200-s7-1500/math-functions-s7-1200-s7-1500/sqr-form-square-s7-1200-s7-1500
- [VEN-MUX] https://docs.tia.siemens.cloud/r/en-us/v20/scl-s7-1200-s7-1500/word-logic-operations-s7-1200-s7-1500/mux-multiplex-s7-1200-s7-1500 and (German) https://docs.tia.siemens.cloud/r/de-de/v20/scl-s7-1200-s7-1500/wortverknupfungen-s7-1200-s7-1500/mux-multiplexen-s7-1200-s7-1500; LAD https://docs.tia.siemens.cloud/r/en-us/v20/lad-s7-1200-s7-1500/word-logic-operations-s7-1200-s7-1500/mux-multiplex-s7-1200-s7-1500
- [VEN-LAD-ENO] LAD pages listing `EN` (Input, BOOL) and `ENO` (Output, BOOL) with the conditions for ENO 0: https://docs.tia.siemens.cloud/r/en-us/v20/lad-s7-1200-s7-1500/math-functions-s7-1200-s7-1500/ + `abs-form-absolute-value-s7-1200-s7-1500`, `sqrt-form-square-root-s7-1200-s7-1500`, `sqr-form-square-s7-1200-s7-1500`, `min-get-minimum-s7-1200-s7-1500`, `max-get-maximum-s7-1200-s7-1500`, `limit-set-limit-value-s7-1200-s7-1500`; https://docs.tia.siemens.cloud/r/en-us/v20/lad-s7-1200-s7-1500/word-logic-operations-s7-1200-s7-1500/sel-select-s7-1200-s7-1500 and the [VEN-MUX] LAD page
- [VEN-DEMUX] https://docs.tia.siemens.cloud/r/en-us/v20/scl-s7-1200-s7-1500/word-logic-operations-s7-1200-s7-1500/demux-demultiplex-s7-1200-s7-1500 (read, not catalogued)

All accessed or read 2026-12-15 via the research files, except the SD pages below (2026-12-16).
- [SD-LAD] Siemens STEP 7 V21 help, "Representation of LAD program code in SIMATIC SD format", https://docs.tia.siemens.cloud/r/en-us/v21/creating-and-managing-blocks/exporting-and-importing-blocks-in-simatic-sd-format-s7-1200-s7-1500-s7-1200-g2/representation-of-lad-program-code-in-simatic-sd-format-s7-1200-s7-1500-s7-1200-g2 (accessed 2026-12-16; V21.1 identical).
- [SD-FBD] Siemens STEP 7 V21 help, "Representation of FBD program code in SIMATIC SD format", https://docs.tia.siemens.cloud/r/en-us/v21/creating-and-managing-blocks/exporting-and-importing-blocks-in-simatic-sd-format-s7-1200-s7-1500-s7-1200-g2/representation-of-fbd-program-code-in-simatic-sd-format-s7-1200-s7-1500-s7-1200-g2 (accessed 2026-12-16; V21.1 identical).
- [SD-NEG] Siemens STEP 7 V20 help, "Negate assignment" LAD https://docs.tia.siemens.cloud/r/en-us/v20/lad-s7-1200-s7-1500/bit-logic-operations-s7-1200-s7-1500/negate-assignment-s7-1200-s7-1500 and FBD https://docs.tia.siemens.cloud/r/en-us/v20/fbd-s7-1200-s7-1500/bit-logic-operations-s7-1200-s7-1500/negate-assignment-s7-1200-s7-1500 (accessed 2026-12-16).
- Which SD constructs `lp-sd` reads precisely and which stay provisional: `crates/lp-sd/DESIGN_NOTES.md` SD-19.
- `docs/research/08-format-samples.md` §1.2 (Part names, pins, TemplateValues, F-system `Part` encoding), §1.3 (SCL tokens, `Instruction`), §1.5 (system types, multi-instance reads), §2 (SD instruction names), §3 (L5X mnemonics), Excerpts A–D (worked equations).
- `docs/research/03-analysis-techniques.md` §1 (scan, edge, timer, SR/RS semantics), §2 (simaticml-decoder F-box recognition, [62]), refs [23] (ESBMC-PLC+ state encodings).
- `docs/research/04-competition.md` [S28] (which Safety manual sections were read).
