# Large projects: the graph size limit

LogicProof analyses a project by building a graph of every operation and every data flow
between them. For most projects the graph grows in step with the project. Some project
shapes make it grow much faster, especially in the instance-sensitive mode `is`: one
analysed copy of a block per call path, and many call paths when long chains of blocks call
each other and nothing in the exported folder calls the top of the chain (for example a
partial export of a block library). Without a limit such a project could use all the memory
of the computer before the analysis stopped.

Background: ADR-0059 (`docs/decisions/ADR-0059-graph-size-limit.md`), ADR-0060 (the limit is
settable), ANALYSIS_SPEC AN-04a.

## What the limit does

- Before it builds the connections between blocks, LogicProof counts the operation nodes and
  the call connections the graph would have. If the count would pass **5,000,000** by default
  (`analysis.max_counted_nodes`; see [Changing the limit](#changing-the-limit)), it does not
  build that graph.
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
"Analyse a smaller folder, for example only the PLC programs that belong together". Both
messages end with "If this computer has the memory for a larger graph, the limit can be raised
with --max-graph-nodes".

The message is in German when the command line runs in German (see `cli-language.md`).

On the server, an analysis over the limit fails with the error code `analysis.too-large`. The
web app says: "The project is too large for the analysis graph size limit (server setting
analysis.max_counted_nodes). Nothing was analysed and no result was stored. Analyse a smaller
folder, or ask an administrator whether this server has the memory to raise the limit …".
The server analyses in `ci+refine`, so only a `ci` graph over the limit stops it.

## What to do

- Use the default mode `ci+refine`.
- Analyse a smaller folder: the PLC programs that belong together, rather than a whole
  library export.
- If you export a library of blocks without the organisation blocks that call them, every
  block is analysed as a possible starting point. Exporting the calling organisation blocks
  too gives a smaller and more precise graph.
- If the computer has the memory for it, raise the limit (next section).

## Changing the limit

Command line: `impact`, `record`, `slice` and `rules check` take

| Option | Setting | Default | Allowed |
|---|---|---|---|
| `--max-graph-nodes <n>` | `analysis.max_counted_nodes` | 5000000 | 1000 to 100000000 |
| `--is-clone-budget <n>` | `analysis.is_clone_budget` (copies of blocks the `is` mode may analyse before it falls back to `ci`, AN-04) | 5000000 | 1000 to 100000000 |

for example `logicproof impact --max-graph-nodes 8000000 --register reg.json old new`. A value
must be plain digits (no sign, no separators, no `1e6`). Anything else, including 0, stops
with exit code 2 and the message "--max-graph-nodes needs a whole number from 1000 to
100000000 (digits only), not "…"". Why these bounds: below 1,000 even a small test project is
refused, so a smaller value is taken to be a typing error; 100,000,000 is 20 times the default,
which at the memory per node measured on test projects (below) needs more than 100 GB.

Server: the administrator sets the `analysis` section of the server configuration (operator
guide `deploy/README.md`, "Graph size settings"). The values apply to every project on the
server; there is no per-project setting yet.

### What a changed value does to the evidence

- **The defaults change nothing.** Giving `--max-graph-nodes 5000000` gives the same bytes as
  not giving the option: the same report, the same signed record.
- **Any other value is named** wherever the result is used as evidence, so a reviewer can see
  that the analysis did not run with the defaults:
  - the impact report: JSON member `limits`
    (`{"is_clone_budget":…,"max_counted_nodes":…}`), the text line "Graph size settings (not
    the defaults): …" and the row "Graph size settings (not the defaults)" of the HTML report;
  - `slice` and `rules check` output: member `limits`, text line "graph limits …";
  - the signed change record: binding schema `logicproof.record-binding/4` with
    `options.max_counted_nodes` and `options.is_clone_budget`; `logicproof record` prints a
    "graph limits" line, and `logicproof verify` shows a `limits` check and re-runs the
    analysis with the recorded values;
  - on the server, the `import` audit entry.
- **A higher `--max-graph-nodes` does not change any result** that the default limit also
  produces. It only lets a larger project be analysed at all. A lower one can only refuse more
  projects (or, in `ci+refine`, keep more `ci` results), never make a result less cautious.
- **`--is-clone-budget` can change results** of the `is` refinement: with a lower budget more
  parts of the project fall back to `ci` (listed in the report, AN-04), with a higher one fewer.
  A `ci` result is never less cautious than the `is` result it replaces (AN-03), so a lower
  budget can only flag more. That is why the value is recorded.
- **On the server, a changed value** makes the approval of an analysis made before the change
  fail ("The input files or the analysis settings of the server changed after the analysis was
  run"). Create a new analysis; approvals already given stay valid.

## Memory

The limit bounds a count, not memory. On LogicProof's own synthetic test projects a whole
analysis needed between about 1 KB and about 5 KB per counted node (4 million counted nodes:
about 4.5 GB on one shape; 1 million: about 5.3 GB on another). A project can therefore need
more memory than the computer has and still be below the limit. How much memory a real
project needs per node has not been measured (UNVERIFIED). Raising the limit therefore needs
a computer with matching memory; on the server, the administrator also raises the memory limit
of each analysis (`analyzer.memory_mib`), or a large analysis is stopped for its memory instead
of refused for its size.

`logicproof slice --feeders` writes the standard-to-safety feeder trace one boundary entry at
a time (since ADR-0061), so its memory is the graph plus one entry, not the whole trace. The
trace itself can be very large, because every upstream writer comes with its full witness path:
on the synthetic 2,000-block benchmark (`LP_BENCH_REPS=4`) the JSON output is 5.5 GB (about
1.2 GB of memory, 2.7 minutes of CPU). Write it to a file on a disk with room for it, or slice
individual criteria (`--criterion`, `--register`) instead.
