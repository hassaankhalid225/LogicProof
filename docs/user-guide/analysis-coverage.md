# Analysis coverage: what LogicProof analyses precisely and what stays "unknown"

LogicProof flags which safety functions a change may touch. Where it lacks information it
says **unknown** and explains why; it never turns missing information into "not affected".
This page lists what analysis version `lp-analysis/5` (ADR-0054) handles precisely that
earlier versions marked unknown, and what still stays unknown.

## Instructions documented by the vendor (catalogue 2026.12.4)

These Siemens instructions are now analysed precisely, based on the public TIA Portal help
pages listed in `docs/architecture/INSTRUCTION_SEMANTICS.md` §5:

- IEC counters `CTU`, `CTD`, `CTUD` and their typed instances (`CTU_INT`, `CTUD_DINT`, …), and
  counter data blocks (`IEC_COUNTER`, `IEC_UDCOUNTER`, …) called as `"Db".CTU(…)`;
- IEC timers `TON`, `TOF`, `TP`, `TONR` with their instance types (`TON_LTIME`, `TOF_TIME`,
  `TONR_TIME`, …) and timer data blocks (`IEC_TIMER`, `IEC_LTIMER`) called as `"Db".TON(…)`;
- the flip-flops `SR` (reset wins) and `RS` (set wins);
- the standard functions `ABS`, `SQRT`, `MIN`, `MAX`, `LIMIT`, `SEL`.

Still unknown (the call is shown as an unresolved instruction and paths through it are
widened): instructions not listed above, for example `MUX` or `SQR`, and any call of a
standard function with an `ENO => …` output.

## Variable array indices

An access such as `#arr[#i]` normally means "any element of `arr`": every element counts as
read or written, so a slice through it is widened and may end as **unknown**. Since
`lp-analysis/5` LogicProof narrows the access to the elements the index can really take
**when the code proves it**:

```
FOR #i := 0 TO 3 DO          // #i is a VAR_TEMP of type Int
    #arr[#i] := #src[#i];    // only arr[0..3] and src[0..3]
END_FOR;

IF #k >= 1 AND #k <= 2 THEN  // #k is a VAR_TEMP too
    #valves[#k] := TRUE;     // only valves[1] and valves[2]
END_IF;
```

Facts it uses: constant bounds and declared constants, `FOR` loop bounds, `IF`/`ELSIF`/`WHILE`
conditions that compare the index with a constant (joined with `AND`), `CASE` labels, and
assignments such as `#j := #i + 1`. The narrowed access must fit the array's declared bounds
and cover at most 16 elements.

Each narrowing is explained by an `info` diagnostic with code `lower.index-range` in the
unit's diagnostics (`logicproof ir <file>`), with the source line of the index, for example:

```
"code":"lower.index-range","message":"variable index narrowed to 4 element accesses:
`#i` in 0..3 (FOR loop bounds of i, line 13)","severity":"info"
```

LogicProof widens as before (any element) whenever a fact is not certain, for example when:
the index variable is not a temporary (`VAR`, a global, an input), the loop changes it, a
call receives it as an argument, the block contains `GOTO` or jump labels, the range could
overflow the variable's type, the range leaves the declared array bounds, or the array has
unknown bounds (`ARRAY[*]`). Declared subranges such as `INT(0..7)` are not used as facts.
The rules are in `crates/lp-lower/DESIGN_NOTES.md` L-19.

## HMI and communication writability

Which tags an HMI, an OPC UA client or another communication partner can write is not in most
TIA Portal exports. State it in the hints file (`external_access`, schema
`logicproof.model-hints/2` with the channel): see `safety-rule-checks.md`. It feeds the
safety rule RC-01; it does not change slices or verdicts.

## S7-GRAPH

S7-GRAPH sequences stay opaque: a function that reaches a GRAPH block is **unknown**. The
public sources found so far do not document the GRAPH export format in full
(`docs/research/10-s7-graph-export.md`).
