# Analysis coverage: what LogicProof analyses precisely and what stays "unknown"

LogicProof flags which safety functions a change may touch. Where it lacks information it
says **unknown** and explains why; it never turns missing information into "not affected".
This page lists what analysis versions `lp-analysis/5` (ADR-0054), `lp-analysis/6`
(ADR-0057) and `lp-analysis/7` (ADR-0058) handle precisely that earlier versions marked unknown, and what still stays unknown.

## Instructions documented by the vendor (catalogue 2026.12.4 and 2026.12.5)

These Siemens instructions are now analysed precisely, based on the public TIA Portal help
pages listed in `docs/architecture/INSTRUCTION_SEMANTICS.md` §5:

- IEC counters `CTU`, `CTD`, `CTUD` and their typed instances (`CTU_INT`, `CTUD_DINT`, …), and
  counter data blocks (`IEC_COUNTER`, `IEC_UDCOUNTER`, …) called as `"Db".CTU(…)`;
- IEC timers `TON`, `TOF`, `TP`, `TONR` with their instance types (`TON_LTIME`, `TOF_TIME`,
  `TONR_TIME`, …) and timer data blocks (`IEC_TIMER`, `IEC_LTIMER`) called as `"Db".TON(…)`;
- the flip-flops `SR` (reset wins) and `RS` (set wins);
- the standard functions `ABS`, `SQRT`, `MIN`, `MAX`, `LIMIT`, `SEL`, and since
  `lp-analysis/7` `SQR` and `MUX`;
- since `lp-analysis/7`, an `ENO => x` output on these standard functions: LogicProof treats
  it as a write of `x` that depends on `EN`, every argument and the old value of `x`. It does
  not model when the vendor sets ENO to 0 or 1.

`MUX` is analysed precisely only when its selector `K` cannot be negative: a constant ≥ 0 or an
operand of an unsigned type such as `UInt`. The vendor help says a negative `K` changes the
value of an input tag without saying which, so a `MUX` with a signed selector (for example an
`Int` tag) stays unknown. It also needs an `INELSE` argument: without it the vendor help calls
the result "invalid" when `K` is out of range and does not say what the target then holds, so a
`MUX` without `INELSE` stays unknown too.

The declared type name counts (since `lp-analysis/6`): changing `CTU_INT` to `CTU_SINT` or
`CTU_DINT`, `TON_TIME` to `TON_LTIME`, or a data block from `IEC_COUNTER` to `IEC_SCOUNTER`
is reported as a change, and every function that reads the instance or the data block is
flagged *affected*. LogicProof does not judge whether the new width changes the behaviour (for
example whether the count value can exceed the smaller range); the reviewer decides. A change
of the letter case alone (`ctu_int`) is not a change.

Still unknown: instructions not listed above, for example `DEMUX`, a `MUX` whose selector may
be negative or that has no `INELSE`, and a call of a standard function with an output other than `ENO`, or with
`ENO => …` on a function whose `ENO` the catalogue does not document (the conversions such as
`INT_TO_REAL`). The call is shown as an unresolved instruction;
it may write any location, so every function that reads a location such code may write is
**unknown** (rule `V3 incomplete-project` or `V3 widened`), also when the call sits in
standard code far from the function. Code that runs only if such an unresolved call calls it
is not treated as running there: since `lp-analysis/6` its execution context is marked
"(only through unknown code)", and a task that reaches safety code only that way has class
**unknown** (`may-call-unknown-code`), not "Safety (inferred)".

A change LogicProof cannot place in its analysis graph (listed under "unmapped seeds") makes
every safety function that is not already decided **unknown** with rule `unmapped`; it never
ends as "not affected".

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
and cover at most 16 elements. An `ELSIF` uses only its own condition, not the fact that the
earlier conditions were false: in `IF #k < 0 THEN … ELSIF #k <= 1 THEN #arr[#k] := …` the
access stays widened; write `ELSIF #k >= 0 AND #k <= 1` to narrow it.

A range is an interval: `FOR #i := 0 TO 4 BY 2` or `#j := #i * 2` covers every element between
the smallest and the largest value, also the elements the index skips. Those count as possibly
written, so a function that reads a skipped element can be flagged *affected*, and the
explanation path names a write the code never makes; review it with the source line.

A write with an unprovable index (for example `"D".arr[#k]` with `#k` read from an HMI tag)
may write any element: every function that reads an element of that array, or a value
computed from one, is **unknown** (widened path) when that write or its index changes. Since
`lp-analysis/7` (ADR-0058) such a write no longer joins the other elements with each other: a
change of a narrowed writer of `arr[4]` does not make a reader of `arr[1]` unknown just
because some other code writes `arr[#k]` (holdout3 F-1). Still joined: an array copied or
passed as a whole (`"E".arr := "D".arr`), an `IN_OUT` array written with a variable index
from several call sites, accesses with a variable index at two levels (for example `"D".a[#i].b[#j]`)
and arrays with more than 64 element accesses in the program; these stay as before (unknown
where a path goes through them).

The "why unknown" list of such a function (JSON `incompleteness`, the web app's "Incomplete
evidence" box, the text `why widened` block) names the write once: the location with the
variable index (for example `"D".arr[*]`) and the elements of it that the paths reach, for
example `"D".arr[*] (2 elements: "D".arr[1], "D".arr[4])` (JSON member `elements`; since
`lp-analysis/8`, ADR-0061). Before, every element was a line of its own. A plain access of one
element (`"D".arr[4] := …`) on such a path is still listed with its own location.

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
safety rule RC-01; it does not change slices or verdicts. Since `lp-analysis/6` the first hop of
an RC-01 finding for a declared tag reads `Ext [tag] (writable: hints external_access)`.

## S7-GRAPH

S7-GRAPH sequences stay opaque: a function that reaches a GRAPH block is **unknown**. The
public sources found so far do not document the GRAPH export format in full
(`docs/research/10-s7-graph-export.md`).
