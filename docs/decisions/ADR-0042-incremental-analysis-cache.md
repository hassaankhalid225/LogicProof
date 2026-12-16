# ADR-0042: Incremental analysis — a persistent content-addressed result cache, hand-written

- **Status:** Proposed (incremental-analysis agent, 2026-12-16; lead to accept)
- **Date:** 2026-12-16
- **Deciders:** lead; proposed by the incremental-analysis agent
- **Related:** ADR-0019 (incremental computation), ADR-0006 / ADR-0029 (analyzer process and
  sandbox), FR-042, FR-054, NFR-001, NFR-002, NFR-003; ARCHITECTURE §5, §17, §18; IR-35;
  master prompt §9 ("incremental re-analysis much faster. Measure and record.")
- **Design notes:** `crates/lp-incr/DESIGN_NOTES.md` (IN-01 … IN-11)

## Context

ADR-0019 chose salsa plus a persistent memo keyed by input hashes, with fine-grained queries
(`parse`, `lower`, `scandg`, `slice`, `impact`). Building it on 2026-12-16 showed:

- Every analysis process is short-lived: the CLI runs one command, the server starts one
  sandboxed `lp-analyzer` per job (ADR-0006). An in-memory query database never sees a
  second request, so all reuse must come from the persistent layer.
- The intermediate results (IR, model, ScanDG) can be written as canonical JSON but not read
  back; lowering depends on the global scope of the link pass, and the graph build of a
  change analysis depends on the change set (DESIGN_NOTES IN-01).
- Correctness bar for this work: incremental output byte-identical to a cold run, damaged
  entries detected and ignored, concurrent runs safe.

## Options

| Option | Pros | Cons |
|---|---|---|
| A. salsa (ADR-0019) + persistent memo | Fine-grained in-process reuse; MIT/Apache-2.0 (ADR-0019 sources) | No in-process reuse in short-lived processes; persistence is ours anyway; fine-grained persistence needs readers for IR/model/ScanDG that do not exist; a new dependency with a changing API (current version not checked in this session: UNVERIFIED) |
| **B. Hand-written persistent memo of whole queries (diff, impact, analyzer job)** | Small (one crate, `lp-canon` + `sha2`, no new dependency, nothing new for `just deny`); obviously correct: key = every version + hashes of all inputs; works across processes and in the sandbox | An edited file means a full recomputation: only exact repeats are faster |
| C. B plus per-file parse/lower cache now | Faster one-file changes | Needs IR readers and a scope-dependency analysis; much larger correctness surface; not done in this step |

## Decision

**Option B**, as the first step of ADR-0019's persistent memo. salsa is not added.

1. `crates/lp-incr`: keys, entry format, store (DESIGN_NOTES IN-02 … IN-07).
   - Key: canonical JSON with the query name, **every** version (the SHA-256 of the running
     executable, tool, analysis, IR schema, canonical form, hash algorithm, attribute
     table, component versions, catalogue version and hash, rule-set id/version/hash, diff,
     impact and trace schemas, cache format) and the inputs (SHA-256 of each walked folder's
     canonical inventory, of each side file, and every option).
   - Entry: length-delimited, SHA-256 trailer, full check on every read.
   - Store: content-addressed files, written as temporary file + flush + rename in the same
     folder; no lock; eviction by modification time.
2. CLI: `diff` and `impact` use a cache in the user's cache folder by default
   (`$XDG_CACHE_HOME/logicproof`, `~/.cache/logicproof`, `%LOCALAPPDATA%\LogicProof\cache`,
   `~/Library/Caches/LogicProof`); `--cache <dir>`, `--no-cache`, `--cache-max-mib`;
   `logicproof cache stats|verify [--fix]|clear`. `record` and `verify` never use it. The
   lp-eval harnesses pass `--no-cache`, so their determinism checks compare computations.
3. Server: `analyzer.cache_mib` (default 2048, 0 = off) gives each project a cache in
   `<data_dir>/cache/<project id>`; lp-server passes `--cache` to `lp-analyzer run`. The
   re-run at approval (FR-054) **never** uses the cache. Administrators clear a project's
   cache with `logicproof cache clear --cache <data_dir>/cache/<project id>`.
4. Sandbox: the analyzer creates folders, evicts and hashes its executable before it
   confines itself; Landlock then adds one rule, `ReadFile | WriteFile | MakeReg |
   RemoveFile` on the cache's objects folder only. Seccomp is unchanged (no `mkdir`,
   `unlink`, `getdents`, `utimensat`). Entry size is capped at the output cap, so
   `RLIMIT_FSIZE` is never hit. Tested from inside the sandbox (`sandbox_escape.rs`).
5. Analysis output is unchanged; `ANALYSIS_VERSION` stays. `summary.json` of the analyzer
   gains an optional `cache` member (`miss`/`hit`/`corrupt`; absent without a cache).

## Consequences

- An exact repeat answers in about 0.1 s instead of 8.8 s (diff, 2,000 POUs, ~65k ops) or
  20 s (diff, ~159k ops), and in 0.29 s instead of 34 s (impact with rules and
  revalidation, ~200 POUs); measurements in DESIGN_NOTES IN-10.
- **A one-file change is as slow as a cold run.** NFR-002 ("≤ 10 changed blocks against a
  cached baseline in < 30 s") is not met by this step; IN-11 gives the path (per-file parse
  cache, scope-aware lowering, baseline graph reuse), each behind the same differential
  harness.
- Disk: up to `cache_mib` per project on the server and `--cache-max-mib` (1 GiB) per user
  for the CLI. Impact outputs with the trace are large (84 MB at ~200 POUs).
- Customer data at rest: the cache holds analysis results derived from customer code. It
  stays on the same computer (CLI: user's cache folder, `0700`/`0600`; server: inside the
  data folder, already in the unit's `ReadWritePaths`), and `CACHEDIR.TAG` lets backup tools
  skip it. It is a new place customer-derived data sits, which the operator guide names.

## Security

- **Integrity, not authentication.** The SHA-256 trailer detects damage, not an attacker who
  can write the folder. Who can write it: the user (CLI); the server's service account and
  the project's own analyzer jobs (server).
- **Cache poisoning by a compromised analyzer.** A job that a malicious input took over can
  already forge its own result (AZ-06). With the cache it could also plant a well-formed
  entry for a future job of the **same** project with inputs it can predict. Mitigations: one
  cache per project and Landlock limits a job to its own project's objects folder; the
  approval re-runs without the cache, so a signed record is always freshly computed and a
  planted result appears as a changed record hash (`inputs.changed`); `logicproof cache
  clear` and `analyzer.cache_mib = 0`. Residual risk: a reviewer may look at a planted
  result before approval; approval refuses it.
- **Windows:** the analyzer's sandbox lowers its integrity level, so it presumably cannot
  write the cache folder; writes then fail silently (the cache is optional) and every job is
  a miss. Not run on Windows: UNVERIFIED.

## Sources (accessed 2026-12-16)

- ADR-0019 and its sources (salsa licence and repository).
- Cache Directory Tagging Specification, https://bford.info/cachedir/ (signature taken from
  memory, page not fetched in this session: UNVERIFIED).
- Linux `rename(2)` atomicity within one file system, Landlock `LANDLOCK_ACCESS_FS_REFER`
  semantics: as used and tested in `crates/lp-analyzer` (AZ-09); behaviour checked by the
  sandbox tests on this kernel (Linux 6.18, Landlock ABI 7).

## Lead decisions on the open points (2026-12-16, founder's delegation, ADR-0021)

- **Q-IN-1 (CLI cache default): off.** The cache holds results derived from customer code
  (ground rule 4). `diff`/`impact` use a cache only with `--cache <dir>` or `LOGICPROOF_CACHE`
  (`on` = user cache folder, or an absolute path). `cache stats|verify|clear` still default to
  the user cache folder so an existing cache can be inspected and removed. Supersedes point 2
  of the decision above for the CLI; the server cache (`analyzer.cache_mib`, inside the data
  directory the operator manages) stays on by default.
- **Q-IN-2 (admin endpoint to clear a project cache): not now.** The documented
  `logicproof cache clear --cache <data_dir>/cache/<pid>` is enough for a single-site pilot;
  revisit with the admin UI.
- **Trace size at scale** (agent finding: ~99 % of a 248 MB result at 600 modules, > 11 GB at
  2,000 POUs): scheduled as its own work item (trace performance, ADR-0045), since it misses
  NFR-001/NFR-003 independently of caching.
- **One-file incremental analysis (NFR-002)** remains open; IN-11 is the plan.
