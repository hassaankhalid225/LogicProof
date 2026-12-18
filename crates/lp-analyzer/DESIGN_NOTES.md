# lp-analyzer and lp-spool: design notes (M8 part A)

`lp-analyzer` is the analysis worker process of ADR-0006 / NFR-022: `lp-server` parses no
customer file; for each change analysis it writes a job folder (`crates/lp-spool`) and starts
`lp-analyzer run <job folder>`. The CLI (`logicproof`) keeps running the same crates in-process
(ARCHITECTURE §7.4). Server side: `services/api/DESIGN_NOTES.md` API-01, API-05, API-14.
Decisions are AZ-xx; the lead moves accepted items into `docs/`. LogicProof is decision
support: the worker computes the same flags and evidence as the CLI, nothing more.

## AZ-01 One process per job, started by lp-server

The server spawns one `lp-analyzer` per job (ADR-0006 option 3) and supervises it: empty
environment, stdin/stdout on the null device, stderr to `<job>/analyzer.stderr`, job folder as
working directory, wall-clock limit and (Linux) resident-memory limit enforced by killing the
process, output size cap. Command line: `lp-analyzer run <job folder>`, `--version`
(`lp-analyzer <crate version>`; the server refuses to start with another version), `--help`.
Exit codes (`lp_spool::EXIT_*`): 0 done, 2 usage, 3 refused (with `out/error.json`); anything
else or a signal is reported by the server as `analysis.crashed`.

The crate opens no socket and links no network crate (`cargo tree -p lp-analyzer`: parsers,
`lp-pipeline`, `lp-evidence` with `ed25519-dalek`, `serde_json`, `sha2`; no `tokio`, `hyper`
or similar). It reads no key, no environment variable and no clock, and touches no file
outside the job folder, apart from its project's result cache when the server passes `--cache`
(AZ-11). It links `lp-evidence` for the binding types only; it never signs.

## AZ-02 Job folder format (lp-spool)

```text
<job>/job.json          logicproof.analyzer-job/1 (/2 with graph limits, AZ-13), canonical JSON, at most 64 MiB
<job>/blobs/<sha256>    every input file, named by its SHA-256 (lower-case hex)
<job>/out.tmp/ → out/   written by lp-analyzer, published with one rename
    result.json         canonical result (as `logicproof impact --json --revalidation`)
    binding.json        logicproof.binding-transfer/1 (lp-evidence EV-21)
    summary.json        logicproof.analyzer-summary/1: job SHA-256, counts, unresolved
                        calls, flagged functions (affected/unknown)
  or error.json         logicproof.analyzer-refusal/1: job SHA-256, code, detail
```

`job.json` (`lp_spool::Job`): `schema`, `tool_version` (the analyzer refuses another one with
`job.version`), `old` and `new` trees, blob ids of `register` and optional `hints`, optional
`vendor_compare {list, typed_by}`, and in schema /2 only `limits {max_counted_nodes,
is_clone_budget}` (AZ-13). A tree is the root listing plus a flat node list
(`parent`, `name`, `bad_name`, `entry`): `dir` (with its listing: listed, not listed, or the
listing error message), `file` (`size` and `content`: blob id and length, not read, or the
read failure: I/O message, too large, changed while read), `symlink`, `other`. Parsing is
strict: canonical bytes only, unknown members refused, parents before children, sorted and
unique names per folder, blob ids well-formed. Refusal codes
(`lp_spool::output::REFUSAL_CODES`): `input.register-invalid`, `input.hints-invalid`,
`input.vendor-compare-invalid`, `input.folder`, `job.invalid`, `job.version`,
`analysis.internal`, `analysis.too-large` (AZ-13), `sandbox.unavailable`, and `render.failed` and `render.too-large` for
drawing jobs (AZ-12).

**Not ARCHITECTURE §4.2 yet.** §4.2 describes a shared spool with `incoming/`, `running/`,
`done/` and job id = SHA-256 of `job.json`. Here each job folder is private to one server
request (random job id, deleted afterwards), because the worker is a child process, not a
separate container polling the spool (AZ-07). The files inside a job folder are what a
container worker would read and write.

## AZ-03 Byte identity with the CLI

The worker must give the bytes of `logicproof impact --json --revalidation [--vendor-compare]`
(the CLI adds a trailing newline) and the binding of `logicproof record`. Copying the folder
alone would not do that: intake reports listing errors, unreadable files, symlinks, special
files, non-UTF-8 names, size-ceiling skips and files that changed while read, and some of
these appear in the result as diagnostics. So the server's `capture` records **what
`lp_intake::FsSource` reports** (entry kinds from `lstat`, error messages, sizes) for every
entry intake may look at, and `SpoolSource` (an `lp_intake::Source`) replays it, serving file
bytes from the blobs. The walk, the snapshot ids and everything after are then the same code
as the CLI's.

Evidence (`crates/lp-analyzer/tests/spool.rs`, all with the real binary where it matters):

- `capture_ceilings_are_the_intake_ceilings`: `lp_spool::Limits::DEFAULT` equals
  `lp_intake::IntakeLimits::DEFAULT` (entries, file size, total, depth, path length);
- `a_walk_over_the_capture_equals_a_walk_over_the_folder`: the press fixture plus `.git` and
  `.hidden` folders, a dotfile, empty nested folders, non-PLC and binary files, a case-folding
  path collision and (Unix) file, folder and dangling symlinks, non-UTF-8 file and folder
  names, a socket, backslash and colon names give the same `walk` result and the same full
  `ingest` JSON (and `project.sem`) through `FsSource` and `SpoolSource`;
- `the_analyzer_process_gives_the_cli_bytes_with_and_without_a_vendor_list`: the binary's
  `result.json` equals the in-process `lp_pipeline` result byte for byte, twice (determinism),
  with and without the vendor-compare list; the binding equals `Analysis::binding`;
- `rockwell_l5x_folders_give_the_cli_bytes_too`: the same for the SYNTHETIC L5X fixture of
  `lp-l5x` (M3) with an edited safety rung and no hints file;
- `services/api/tests/api.rs`: the stored result of a server job equals the bytes printed by
  the real `logicproof impact --json --revalidation [--vendor-compare]`, and the record hash
  equals the one in a record made by `logicproof record` (with
  `--vendor-compare-typed-by <author id>`), also behind a launcher and with jobs in parallel.

## AZ-04 Folders over the intake ceilings are refused by the server

The CLI analyses an over-ceiling folder partially and marks it blocking. The server instead
stops the capture and fails the job with `input.too-large` (entries over 100 000 or bytes over
4 GiB per folder, `lp_intake::IntakeLimits::DEFAULT`), so it never copies an unbounded folder
into its data folder. Files over the per-file ceiling (256 MiB) are recorded as "too large,
not read" exactly as intake does and do not stop the job. This is the only known behaviour
difference to the CLI; it only affects inputs the CLI would also report as blocking.

## AZ-05 Path confinement

- The analyzer turns no input name into a path. The only files it opens are `job.json` and
  `blobs/<id>`, where `<id>` passed `lp_spool::is_blob_id` (64 lower-case hex digits). Names
  in the tree (which may contain `..`, `/`, `\`, NUL or non-UTF-8 bytes in `bad_name`) are
  only compared (`tests/spool.rs::only_blob_ids_become_paths`).
- Every blob is re-hashed on read; a blob whose content does not match its name is a read
  error, never silently used. A symlink node is answered as a symlink (intake skips it and
  marks the version blocking, as on disk); its target is never recorded or followed.
- The server-side input checks (allowlisted root, no `..`, no symlinks in the request path)
  are unchanged (API-06). Since the M8 security review (F-06) they are made on open file
  descriptors, not on paths: the server opens the input root once (`lp_spool::InputRoot`),
  walks each request path from it segment by segment with `openat(…, O_NOFOLLOW |
  O_DIRECTORY)`, and `capture_dir` reads every sub-folder and file relative to its parent's
  descriptor (`O_NOFOLLOW`, then `fstat` compared with the listed entry). A folder swapped
  for a link after a check is refused (`path.symlink`) or recorded as a link, never followed
  (`crates/lp-spool/tests/capture_race.rs`, 600 attempts against a `RENAME_EXCHANGE`
  swapper). `lp_intake::FsSource` (the CLI path) walks the same way on Unix since the
  pre-pilot hardening (root opened once with `O_NOFOLLOW`, every folder and file relative to
  its parent's descriptor; `crates/lp-intake/tests/fs_race.rs`); on other systems it keeps
  the documented path-based fallback (`docs/security/M8_SECURITY_REVIEW.md` §10).

## AZ-06 The server does not trust the output

`lp_spool::output::read_output` (run by lp-server): every file capped
(`analyzer.max_output_mib`), canonical JSON only, `summary.json`/`error.json` must name the
SHA-256 of the job the server wrote, `binding.json` is read strictly (EV-21) and its file
lists, file hashes and register/hints/vendor-list hashes must equal what the server captured;
the result's SHA-256 and analysis hash must equal the binding's; the summary's counts and
flagged list must match the binding's function verdicts. Exit code and output must agree
(0 with `out/` complete, 3 with a known refusal code). Missing, partial, extra or
inconsistent output is `analysis.output-invalid`
(`tests/spool.rs::the_server_reader_refuses_inconsistent_outputs`; server tests for appended
bytes, oversized and missing output).

## AZ-07 Sandbox: what is enforced, and what is deferred (M8 part A; see AZ-09 for part B)

Enforcement per platform is in `services/api/DESIGN_NOTES.md` API-14 (table). Summary:
process separation, empty environment, copied inputs, no network code, timeout, output cap
and checked import on all platforms; the memory kill on Linux only. Kernel-level network
removal and rlimits are available on Linux through the admin-configured `analyzer.launcher`
(`unshare --net`, `prlimit`), tested in the development container. Deferred, each because it
needs `unsafe` code or a new dependency (and so a decision by the lead):

- **Container worker mode** (ADR-0006 option 4 as written): `lp-analyzer` as its own
  container with `network_mode: none`, read-only root, non-root, no capabilities, claiming
  jobs from a shared spool (`incoming/` → `running/` → `done/`). Needs the claim/rename loop
  and a deployment (`deploy/` is empty).
- **Landlock / seccomp in the analyzer**: **done in M8 part B (AZ-09).**
- **rlimits**: **done in M8 part B (AZ-09)**, set by the analyzer on itself (no `pre_exec`).
- **Windows Job Objects** (memory, CPU time and process limits, kill-on-close, UI
  restrictions), privilege removal and low integrity: **built in the pre-pilot hardening
  (AZ-09, Windows), not yet run on Windows**. An AppContainer or a firewall rule for no
  network stays deferred, so a Windows sandbox is never reported as enforced.
- Killing a whole process group: **done after the M8 review (F-13).** The server starts
  the analyzer (or its launcher) as the leader of a new process group and kills the group
  at the timeout, at the memory limit and after the job (`rustix::process::kill_process_group`),
  so a forking launcher cannot leave the analyzer running.
- **A separate uid for the analyzer** (M8 review F-01): deferred. `lp-server` runs without
  capabilities (`CapabilityBoundingSet=` in the unit), so it cannot switch uid itself; this
  needs the container worker mode or a privileged launcher (`systemd-run --uid`, a setuid
  helper), which v1 brings with the container mode (ADR-0031). Until then the seccomp
  allowlist (ADR-0032) keeps every same-uid call the analysis does not need away from it
  (AZ-09).

## AZ-08 Determinism

The analyzer has no clock, environment or randomness; `job.json`, `result.json`,
`binding.json`, `summary.json` and `error.json` are canonical JSON; the tree is sorted per
folder; blob names are content hashes. The same inputs give the same job SHA-256 and the same
output bytes (tested twice in a row in `tests/spool.rs` and across two server jobs in
`stored_results_are_deterministic`). Job ids, the spool path and stderr are outside every
hashed document.

## AZ-09 In-process OS sandbox (M8 part B; ADR-0029 decision 2)

`src/sandbox.rs`. `lp-analyzer run <job> [--sandbox required|best-effort]
[--max-memory-mib n] [--max-output-mib n]` creates `out.tmp/`, then confines **its own single
thread** (and anything it would start) before `job.json` is parsed; the server passes the
mode and its limits from `analyzer.sandbox`, `analyzer.memory_mib` and
`analyzer.max_output_mib`. Our crates keep `#![forbid(unsafe_code)]`: the system calls are
made inside three dependencies of `lp-analyzer` only (Linux targets only):

| Crate | Version | Licence | Why |
|---|---|---|---|
| `landlock` | 0.4.8 | MIT OR Apache-2.0 | Landlock rulesets (filesystem, TCP, scopes); safe API, upstream Landlock project |
| `seccompiler` | 0.5.0 (`default-features = false`, no JSON) | Apache-2.0 OR BSD-3-Clause | seccomp-BPF filter builder and loader (Firecracker / rust-vmm) |
| `rlimit` | 0.12.0 | MIT | safe `getrlimit`/`setrlimit` |
| `libc` | 0.2.191 (already in the tree) | MIT OR Apache-2.0 | system-call numbers and `errno` constants only |

New transitive crates: `enumflags2`/`enumflags2_derive` 0.7.12 (MIT OR Apache-2.0).
`cargo deny check`: advisories, bans, licences, sources ok.

**Linux layers** (order of application; reported in `summary.json` → `sandbox`,
`logicproof.analyzer-sandbox/2` (`/2` adds `kernel`, from `uname` before the sandbox, and
`landlock_abi`), never in a hashed document):

| Layer | What it enforces | Core |
|---|---|---|
| `rlimits` | `RLIMIT_CORE` 0 (no core dumps with customer data), `RLIMIT_NOFILE` 64, `RLIMIT_NPROC` 0, `RLIMIT_AS` 2 × `memory_mib` (the server's resident-set kill stays the primary memory limit; address space is always larger than the resident set), `RLIMIT_FSIZE` = `max_output_mib`. Hard limits are only lowered, never raised. | yes |
| `no-new-privs` | `PR_SET_NO_NEW_PRIVS` (set by Landlock and by seccompiler) | yes |
| `landlock-fs` | handles every filesystem right of ABI 6; allows only `ReadFile`, `ReadDir`, `MakeDir`, `RemoveDir` below the job folder (the rename `out.tmp` → `out`) and in addition `WriteFile`, `MakeReg` below `out.tmp/`. No execute anywhere. Checked after `restrict_self` by listing `/` (must be refused). ABI 1–2: `partial` (truncate(2) not covered by Landlock; seccomp refuses it). | yes |
| `landlock-net` | ABI ≥ 4 (Linux 6.7): no TCP bind/connect | no (seccomp covers sockets) |
| `landlock-scope` | ABI ≥ 6 (Linux 6.12): no abstract UNIX sockets, no signals outside the sandbox | no (seccomp covers signals) |
| `seccomp` | **allowlist** since the M8 re-check (N-01, N-07; ADR-0032), default `EPERM`. Allowed: `read`, `readv`, `pread64`, `write`, `writev`, `openat`, `close`, `lseek`, `fstat`, `newfstatat`, `statx` (x86-64 also `stat`, `lstat`), `fsync`, `fdatasync`, `fcntl` only `F_GETFD`/`F_SETFD`/`F_GETFL`, `rename`/`renameat` and `renameat2` without flags (the `out.tmp` → `out` rename), `brk`, `mmap` and `mprotect` without `PROT_EXEC`, `munmap`, `mremap`, `madvise`, `rt_sigaction`, `rt_sigprocmask`, `rt_sigreturn`, `sigaltstack`, `restart_syscall`, `getpid`, `gettid`, `kill`/`tkill`/`tgkill` on the analyzer itself only (`abort()` works), `prlimit64` and `sched_getaffinity` on itself only, `futex`, `sched_yield`, `getrandom`, `exit`, `exit_group`. Everything else is refused, including `mkdir`/`mkdirat` (N-03), `fallocate` (N-02), `setsid`/`setpgid` (N-07), `file_getattr`/`file_setattr` (N-01), `ioctl`, `ftruncate`, `unlink*`, links, sockets, process creation, `ptrace`, namespaces, mounts, attribute and time changes, IPC, `getppid`, and every call a newer kernel adds. On x86-64 x32 numbers are never on the list; another architecture's calls kill the process (seccompiler's arch check). | yes |

`enforced` = every core layer `enforced` or `partial`. **Modes:** `required` (default of the
binary and of `analyzer.sandbox`) refuses the job with `sandbox.unavailable` (new refusal
code) before `job.json` is parsed (it is only hashed, so the refusal names the job);
`best-effort` analyses and reports the gaps (`summary.json`, a `DEGRADED` line on stderr, and
the server logs it per job). `lp-analyzer sandbox-status [--sandbox m]` applies the sandbox
with no readable folder to itself and prints the report (exit 3 if required and not met);
the server runs it at start-up and **refuses to start** in `required` mode when a core layer
is missing; it also refuses a job summary that reports a degraded sandbox in `required` mode.

Why an allowlist now (ADR-0032, replacing ADR-0031 decision 1's denylist): the denylist
missed a call three times (F-01, the 6.6+ calls, then `file_setattr` in N-01), and every
new kernel adds calls that a denylist allows by default. The list was measured with
`strace -f` on the sandboxed analyzer over the repository fixtures, the lp-eval open set and
hold-out 2 (2 737 runs) and 65 public sample repositories: after the filter is loaded the
analysis makes only `read`, `openat`, `close`, `statx`, `brk`, `mmap`, `munmap`, `mremap`,
`write`, `fsync`, `sigaltstack`, `rename` and `exit_group`; the rest of the list covers the
error paths (panic message, `abort`, stack-overflow handler, allocation failure; checked by
running out of address space) and other glibc versions (`newfstatat`, `renameat(2)`,
`madvise`, `futex`). The risk ADR-0029 named — a customer's glibc using a call that is not
on the list — shows as a refused job with the call failing `EPERM`, not as a silent gap;
the fix is a reviewed addition to the list. Residual risks: `stat`/`statx` of paths outside
the job folder still answer (Landlock does not restrict metadata reads; names and sizes,
never contents); Landlock below ABI 4 does not cover TCP (seccomp does); kernels without
Landlock can only run `best-effort`. The analyzer runs as the server's uid (see AZ-07).

**Evidence** (`tests/spool.rs`, Linux 6.18, Landlock ABI 7, as root in the development
container):

- `sandboxed_runs_give_the_cli_bytes_and_report_the_sandbox`: `required` and `best-effort`
  results and bindings are byte-identical to the in-process pipeline; every core layer is
  enforced; rlimits as configured;
- `a_sandboxed_job_cannot_reach_outside_its_folder_or_the_network`: the test binary re-runs
  itself as a child (test-only code; the `lp-analyzer` binary has no such mode), applies
  `sandbox_job` to a real job folder and tries to escape. Allowed: read `job.json`, write into
  `out.tmp/`, publish `out/`. `PermissionDenied`: read a file next to the job folder, read
  `/etc/hostname`, list the parent folder, create a file in the job folder, open `job.json`
  for writing, write next to the job folder, create a UDP socket, connect to a TCP listener
  of the parent (which sees no connection), create a UNIX socket, start `/bin/true`;
- `tests/sandbox_escape.rs` (M8 review F-01, the reviewer's PoC as a regression test): the
  confined child tries `chmod`/`chown`/`lchown` on a file and a folder outside the job,
  `readlink` outside, `prlimit64` on its parent (`RLIMIT_FSIZE`, `RLIMIT_NOFILE`); all are
  refused (`EPERM`, or `EACCES` by Landlock for reads and writes), the victim's mode and the
  parent's limits are unchanged, and `prlimit64` on itself still works. Run as root and, in
  the review container, also as uid 65534;
- `without_landlock_required_refuses_and_best_effort_reports_the_gap`: with the `landlock_*`
  calls answering `ENOSYS` (seccomp in the test thread, inherited), `required` gives exit 3
  with `sandbox.unavailable`; `best-effort` gives the same bytes and reports `landlock-fs`
  unavailable, seccomp still enforced; `sandbox-status` exits 3;
- `services/api/tests/api.rs`: the server does not start in `required` mode with an analyzer
  that reports no Landlock, starts in `best-effort`; a degraded job report is refused in
  `required` mode only. All server tests run the real analyzer in `required` mode where the
  kernel allows it (`best-effort` elsewhere, e.g. Windows CI).

**Windows (pre-pilot hardening; built and linted for `x86_64-pc-windows-msvc`, never run on
Windows):** `src/sandbox/windows.rs`, the only module of our crates with `unsafe` blocks
(`windows-sys` 0.61.2, already in the lock, Windows targets only; the crate's lint table sets
`unsafe_code = "deny"` with `undocumented_unsafe_blocks = "deny"`, and only this module allows
it; every block states its contract). Applied to itself before `job.json` is read:

| Layer | What it enforces | Core |
|---|---|---|
| `job-object` | new Job Object, the process assigns itself: `KILL_ON_JOB_CLOSE`, `ACTIVE_PROCESS` = 1 (no child process), `PROCESS_MEMORY` = `memory_mib` (committed memory; on Windows the server measures no resident memory, so this is the memory limit), `PROCESS_TIME` = the server's timeout (user CPU time), `DIE_ON_UNHANDLED_EXCEPTION`, all basic UI restrictions | yes |
| `privileges` | every privilege removed from the process token except `SeChangeNotifyPrivilege` | no |
| `integrity` | job folder and `out.tmp` labelled low (`S:(ML;OICI;NW;;;LW)`), then the token lowered to low integrity: no writes to medium-or-higher objects (data folder, keys, audit log, profile). Reads are not confined: `partial` | yes |
| `network` | always `unavailable` (no in-process way to drop network access without an AppContainer) | yes |

Because `network` is a core layer that is never enforced, a Windows report is never
`enforced`: `required` (the default) refuses on Windows and the server does not start; the
operator must set `analyzer.sandbox` to `best-effort`, which records the degraded state with
every analysis (API-15). Not done: assignment by the server to a process created suspended
(needs `windows-sys` in lp-server, outside ADR-0029's allowance; self-assignment happens
before any input is read), a restricted token (only for a new process; thread impersonation
of one can be reverted by the same code), AppContainer. The CPU-time limit
(`--max-cpu-secs`, the server's timeout) is also set on Linux (`RLIMIT_CPU`), so an analyzer
left behind by a stopped server ends.

## AZ-10 Every analysis runs the safety rule checks (ADR-0038)

The worker calls `lp_pipeline::analyse_with_rules` with the project's hints. The hints'
`external_access` facts feed RC-01; without them RC-01 is reported as not checked, with the
reason. The result therefore carries `impact.rules` and the binding is record-binding/3. Byte
identity (AZ-03) now holds against `logicproof impact --json --revalidation --rules
[--vendor-compare]` and `logicproof record --rules` (`tests/spool.rs` `direct()` and the
server tests). `ANALYSIS_VERSION` is unchanged: the rule section is an option of the same
analysis version, and the binding schema states whether it ran.

## AZ-11 Per-project result cache (ADR-0042)

`lp-analyzer run <job> --cache <dir> [--cache-max-mib <n>]` (lp-server passes
`<data_dir>/cache/<project id>` and `analyzer.cache_mib`, default 2048) memoises the job's
output with `lp-incr` (query `analyzer.job/1`). Key: every version of
`lp_pipeline::incr::key` (including the SHA-256 of this executable) plus the inventory hashes
of both captured folders and the SHA-256 of the register, hints and vendor-compare list and
the vendor-compare typed-by. Cached parts: `result.json`, `binding.json`, the verdict counts
and the flagged list. The job hash and the sandbox report are never cached; `summary.json`
is rebuilt for each job and gains `"cache": "miss" | "hit" | "corrupt"` (absent without a
cache). Result and binding bytes are identical with and without the cache
(`tests/spool.rs`).

Order in `run_job`:

1. Before the sandbox, `JobCache::prepare` creates the folders (`0700`), evicts the oldest
   entries down to the limit (by write time) and hashes the executable. If any step fails,
   the job runs without a cache and stderr says `result cache not used: <reason>`.
2. The sandbox adds one Landlock rule: `ReadFile | WriteFile | MakeReg | RemoveFile` beneath
   `<cache>/lp-incr-1/objects` only (the `fs_detail` text says so). No `ReadDir`, `MakeDir`
   or `Refer`; nothing on the cache root. Seccomp is unchanged, so `mkdir`, `unlink`,
   `getdents` and `utimensat` stay refused: inside the sandbox the worker can open, create,
   read, write and rename files in that one folder, nothing else. The server's check of job
   sandbox reports compares layer names and states only, so the changed detail text does not
   matter there.
3. Entries are at most `min(1 GiB, --max-output-mib)`, so a cache write never reaches
   `RLIMIT_FSIZE` (which would end the process with `SIGXFSZ`).

`tests/sandbox_escape.rs` checks the rule from inside the confined child: write, rename and
read in the objects folder succeed; `mkdir` and `unlink` give `EPERM`; listing the folder,
reading or writing the cache root and renaming a file out of the folder give `EACCES`.

## AZ-12 Drawing jobs for server-built release packs (ADR-0047)

`lp-analyzer render <job> [--sandbox …] [--max-memory-mib …] [--max-output-mib …]
[--max-cpu-secs …]` (no `--cache`) draws the LAD/FBD networks of one program version for a
release pack built by lp-server. Before ADR-0047 server packs had no drawings because the
server parses no vendor file (ADR-0029); the drawing now happens in this process, under the
same sandbox and limits as an analysis.

- **Job** (`lp_spool::render::RenderJob`, `logicproof.analyzer-render-job/1`, canonical,
  strict): `tool_version`, `version` (a tree built by `tree_of_files` from exactly the files
  the release checked against the signed change record: path, blob id, length; folders
  listed, parents first), optional `hints` blob (the hints file the record binds), `lang`
  (`en`, `de`: the pack language).
- **Work**: walk the tree through `SpoolSource`, `lp_pipeline::ingest_inventory` with the
  hints, then for each unit of the linked model and each `Graph` network
  `lp_render::render_network(net, unit, lang, "n<ordinal>")`, origin `<unit> network <n>`:
  the loop of `logicproof pack` (`crates/lp-cli/src/pack.rs` `logic_of`), so the drawings are
  byte-identical to the CLI's for the same files, hints and language (`tests/render.rs`).
- **Output** `out/drawings.json` (`logicproof.analyzer-drawings/1`): job hash,
  `render_version`, sandbox report, every file the walk read (path, SHA-256, sorted), the
  drawings `{origin, svg}`. Or `out/error.json` (`render.failed`, `render.too-large`,
  `input.hints-invalid`, `job.*`, `sandbox.unavailable`).
- **Output limit** (ADR-0053): drawings that do not fit `--max-output-mib` (the server's
  `analyzer.max_output_mib`, also the `RLIMIT_FSIZE` of the process and the server's read
  cap) are refused with `render.too-large` — while drawing, as soon as the SVG text alone is
  over the limit, else once the canonical document is built and is over it. Before ADR-0053
  the write hit `RLIMIT_FSIZE` and the process died by `SIGXFSZ` (`analysis.crashed`), leaving
  a cut-off file in `out.tmp/`. Under the limit the bytes do not depend on it
  (`tests/render.rs` `drawings_over_the_output_limit_are_refused_whole`).
- **Server check** (`lp_spool::render::read_drawings`, AZ-06 applied to drawings): one file,
  size cap, canonical, schema, job hash, sandbox report, every file read is a file of the job
  with the same blob id, and (in `Analyzer::render`) the files read are exactly the files
  given. Each drawing passes `check_svg`: one `<svg>` root in the SVG namespace, only the
  elements and attributes `lp-render` writes (allow-list), no comment, processing
  instruction, doctype or CDATA, no `href`, `style`, event handler, `url(` or `javascript:`,
  only the predefined entities and decimal character references. A failing drawing fails the
  release (`500 release.drawings`); nothing is cleaned up silently.

Trust: an entry is only as trustworthy as the processes that can write the folder: the
service account and this project's earlier jobs. lp-server's approval re-run (FR-054) passes
no `--cache`, so a signed record never comes from the cache; ADR-0042 "Security" lists the
residual risk.

## AZ-13 Graph size settings and `analysis.too-large` (ADR-0060)

lp-server writes the server's `analysis` settings into the job only when they are not the
defaults: member `limits {max_counted_nodes, is_clone_budget}` with job schema
`logicproof.analyzer-job/2` (lp-spool `Job::schema_for`). A job with the defaults is
`analyzer-job/1` byte for byte; `Job::check` refuses `/2` without limits, `/1` with them, a
default value and a value outside 1,000 to 100,000,000 (`job.invalid`). The analyzer passes
the values to `lp_pipeline::Options::limits`; the result cache key gets an extra `limits`
input only when the job has them (AZ-11 keys of default jobs are unchanged). A graph over
`analysis.max_counted_nodes` (`PipelineError::too_large`) ends the job with exit 3 and the
refusal code `analysis.too-large` (lp-spool `REFUSAL_CODES`, now 11), with the CLI's message
text as detail; every other pipeline error stays `analysis.internal`. `read_output` refuses a
binding whose limits are not the job's. lp-server maps `analysis.too-large` to 422 (the
project, not the server). Test: `tests/spool.rs`
`graph_limits_travel_in_the_job_and_a_too_large_graph_has_its_own_code`.

## Tests

- `crates/lp-spool`: canonical/strict job round trip; inconsistent trees and bad blob ids
  refused; capture of files, dirs, deduplicated blobs; ceilings; links recorded, not followed.
- `crates/lp-analyzer/tests/spool.rs`: AZ-03 evidence; structured refusals (bad register,
  bad vendor list, other tool version, non-canonical or missing `job.json`; an existing `out/`
  is never overwritten; usage exit 2); confinement; the server's output reader.
- `services/api/tests/api.rs`: crash by signal and by exit code (stderr not leaked), timeout,
  memory limit (Linux), oversized/tampered/missing output, input refusal as failed job,
  launcher pass-through with parallel jobs, spool empty after each job.

## Open questions

- **Q-AZ-1** ADR-0006 deviation: accept the child-process worker (option 3 plus a job folder)
  for single-host installs and build the container worker mode with the deployment, or
  require the container mode before v1?
- **Q-AZ-2** Resolved by ADR-0029 decision 2 and AZ-09 (Linux). Windows: built with
  `unsafe` blocks confined to `src/sandbox/windows.rs` (pre-pilot hardening). This departs
  from ADR-0029's "our crates keep `#![forbid(unsafe_code)]`" (`windows-sys` has no safe API)
  and needs the lead's acceptance and a second reviewer (SECURE_DEVELOPMENT §6.1); the
  alternative is a reviewed safe wrapper crate (`win32job`, UNVERIFIED). Runtime test on
  Windows open.
- **Q-AZ-5** Resolved (pre-pilot hardening, `services/api/DESIGN_NOTES.md` API-15): the
  job's sandbox report (layer names and states, gaps, kernel, Landlock ABI) is stored with
  each analysis and each approval's re-run, next to the server's own start-up probe, shown in
  the analysis API (`sandbox`, `approval.sandbox`) and written to the `import` and `approval`
  audit entries. It is **not** bound into the change record: the record stays byte-identical
  to `logicproof record` (same inputs → same record), and a self-attested statement about the
  environment (F-17) does not belong in what the record hash covers.
- **Q-AZ-3** AZ-04: should the server analyse over-ceiling folders partially like the CLI
  (copying up to the ceiling) instead of refusing them?
- **Q-AZ-4** Jobs live in memory; a restart loses queued and running jobs (the client sees
  `job.not-found`). Persist jobs with the PostgreSQL move (ADR-0007)?
