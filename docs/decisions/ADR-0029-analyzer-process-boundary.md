# ADR-0029: Analyzer as a per-job child process (amends ADR-0006); M8 part A

- **Status:** Accepted
- **Date:** 2026-12-16
- **Deciders:** lead engineer, under the founder's delegation (ADR-0021)
- **Related:** ADR-0006 (analysis isolation), ADR-0007, ADR-0027 (conditions 3, 4), ARCHITECTURE §4.2,
  `crates/lp-analyzer/DESIGN_NOTES.md`, `services/api/DESIGN_NOTES.md` (API-14), lp-evidence EV-20/EV-21

## Context
ADR-0006 put parsing and analysis of untrusted customer exports into a separate analyzer container
that polls a shared spool and has no network. M8 part A built the boundary as a **child process per
job** (`lp-analyzer run <job-dir>`) with a job-folder protocol (`logicproof.analyzer-job/1`,
`-summary/1`, `-refusal/1`, `binding-transfer/1`) that a container mode can reuse unchanged.

## Evidence (lead re-run after merge)
- `lp-server` links no parser: `cargo tree -p lp-server` contains none of lp-intake, lp-st,
  lp-simaticml, lp-sd, lp-l5x, lp-xml, lp-pipeline.
- Server results are byte-identical to `logicproof impact --json --revalidation` (tests), including
  L5X; copied spool folders walk identically to the originals (symlinks, hidden folders, non-UTF-8
  names, sockets covered).
- `just ci` 671 Rust tests (+8 ignored), `just e2e` 8/8 (jobs polled by the web app).
- Enforcement today: separate process, empty environment, inputs copied, wall-clock kill, output
  caps and strict import on all OSs; resident-memory kill on Linux; kernel network cut-off and
  rlimits only through an operator-configured launcher (`unshare --net`, `prlimit`).

## Decision
1. **Child process per job is accepted for single-host v0.5 installs.** Container worker mode
   (ADR-0006 as written) is required for v1 multi-host or hardened installs; the job-folder
   protocol is the contract for both.
2. **OS sandboxing in the analyzer itself (Q-AZ-2):** allowed as dependencies of `lp-analyzer`
   only, if `cargo deny` passes: `landlock` (filesystem confinement) and `seccompiler` (syscall
   filter, incl. no sockets) on Linux; `windows-sys` Job Objects (memory, process count,
   kill-on-close) on Windows. Our own crates keep `#![forbid(unsafe_code)]`; the `unsafe` stays
   inside those audited crates. This removes the dependence on the operator's launcher (M8 part B).
3. **Over-limit folders (Q-AZ-3):** the server refuses them (`input.too-large`), fail-closed; the CLI
   may still report a partial, blocking analysis. A partial server result would be weaker evidence.
4. **Jobs lost on restart (Q-AZ-4):** acceptable for v0.5 (the user re-runs; no record is signed
   from a lost job); jobs persist with the PostgreSQL move in v1 (ADR-0007).
5. ADR-0027 conditions 3 (`approval/v2` without display name, offline `user-add` audited,
   server-side vendor-list typist) and 4 (analysis behind the process boundary) are **closed**.
