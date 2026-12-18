# Large projects: the graph size limit

LogicProof analyses a project by building a graph of every operation and every data flow
between them. For most projects the graph grows in step with the project. Some project
shapes make it grow much faster, especially in the instance-sensitive mode `is`: one
analysed copy of a block per call path, and many call paths when long chains of blocks call
each other and nothing in the exported folder calls the top of the chain (for example a
partial export of a block library). Without a limit such a project could use all the memory
of the computer before the analysis stopped.

Background: ADR-0059 (`docs/decisions/ADR-0059-graph-size-limit.md`), ANALYSIS_SPEC AN-04a.

## What the limit does

- Before it builds the connections between blocks, LogicProof counts the operation nodes and
  the call connections the graph would have. If the count would pass **5,000,000**
  (`analysis.max_counted_nodes`), it does not build that graph.
- The count is a number of nodes, not a time or a memory reading: the same project gives the
  same answer on every computer.
- Below the limit nothing changes: the results are byte for byte the same as without it.

## What you see

**Default mode (`ci+refine`).** LogicProof analyses every safety function in the
context-insensitive mode `ci` first and refines only the ones that need it in `is`. If the
`is` graph needed for that is over the limit, the safety function keeps its `ci` result and the
report has a note such as:

```
old version: instance-sensitive refinement not done: the is graph would have more than
5000000 op and call-linkage nodes (…); the ci results are kept
```

A `ci` result is never less cautious than the refined one: it may flag more than `is` would,
never less. `logicproof slice` shows "is graph over the size limit
(analysis.max_counted_nodes), ci slice kept" and counts it as a finding.

**Mode `is` (`--mode is`), or a `ci` graph over the limit.** Nothing is analysed and the
command stops with exit code 2 and a message that names the mode, the limit and the count,
for example:

```
logicproof impact: the is graph of this project would have more than 5000000 op and
call-linkage nodes (at least …; … analysed copies of blocks; analysis.max_counted_nodes);
nothing was analysed.
Use the default mode ci+refine, which keeps the ci results when the is graph is too large,
or analyse a smaller folder
```

If the `ci` graph itself is over the limit, every mode stops; the message then ends with
"Analyse a smaller folder, for example only the PLC programs that belong together".

The message is in German when the command line runs in German (see `cli-language.md`).

On the server, an analysis over the limit fails with the same message text; the error code
shown is still the general `analysis.internal`. The server analyses in `ci+refine`, so only a
`ci` graph over the limit stops it.

## What to do

- Use the default mode `ci+refine`.
- Analyse a smaller folder: the PLC programs that belong together, rather than a whole
  library export.
- If you export a library of blocks without the organisation blocks that call them, every
  block is analysed as a possible starting point. Exporting the calling organisation blocks
  too gives a smaller and more precise graph.

## Memory

The limit bounds a count, not memory. On LogicProof's own synthetic test projects a whole
analysis needed between about 1 KB and about 5 KB per counted node (4 million counted nodes:
about 4.5 GB on one shape; 1 million: about 5.3 GB on another). A project can therefore need
more memory than the computer has and still be below the limit. How much memory a real
project needs per node has not been measured (UNVERIFIED). The limit cannot be changed from the command line or the
server settings at present.
