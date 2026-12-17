# lp-incr: design notes (incremental re-analysis, ADR-0042)

`lp-incr` is the persistent result cache behind `logicproof diff`, `logicproof impact` and
the server's `lp-analyzer` jobs. It answers an analysis that was already computed (same
input files, same options, same LogicProof build) from disk, byte for byte. The decision and
the alternatives are in ADR-0042 (`docs/decisions/ADR-0042-incremental-analysis-cache.md`);
user documentation is in `docs/user-guide/result-cache.md`. Decisions are IN-xx.

The cache is an accelerator, never a source of evidence. A cached answer is the computed
answer; no entry is hashed into a record, and `logicproof record`, `logicproof verify` and the
server's re-run at approval never read the cache.

## IN-01 What is memoised, and why only whole queries

ADR-0019 planned fine-grained salsa-style queries (`parse(file)`, `lower(unit)`,
`scandg(project)`, `slice(sf)`, ...). For v1 the cache memoises **whole queries**: the
complete stdout of `diff` and `impact`, and the complete output of an analyzer job. Reasons
(checked in the code on 2026-12-16):

1. Every process is short-lived. The CLI runs one command; the server starts one sandboxed
   `lp-analyzer` per job (ADR-0006, AZ-01). An in-memory query database (salsa) is gone when
   the process ends, so all reuse comes from the persistent layer, which ADR-0019 already
   said would be ours.
2. The intermediate results have no deserialiser. The IR (`lp-ir`), the model (`lp-model`)
   and the ScanDG (`lp-graph`) serialise to canonical JSON for hashing and debugging but
   cannot be read back; writing and testing readers for them (the IR alone is about 5,400
   lines) is a larger and riskier change than this cache.
3. The natural units are not independent. Lowering a file needs the global scope from the
   link pass (`lp_model::link` calls back with `|i, scope|`), and the graph build of a change
   analysis depends on the change set (extra locations and seed maps in `lp_impact`). A
   per-file key would have to include the global scope, which changes with any interface
   change, so per-file reuse would be correct only with a dependency analysis that does not
   exist yet.

Consequence, stated plainly: **a run after a one-file change is not faster than a cold run**
(see IN-10). Only an exact repeat is. IN-11 sketches the next step.

## IN-02 Keys: every version, every input

A key (`key.rs`) is a canonical JSON document (RFC 8785 via `lp-canon`):

```json
{"schema":"logicproof.incr-key/1","query":"cli.impact/1",
 "versions":{...},"inputs":{...}}
```

and its id is the SHA-256 of those bytes. `KeyBuilder` refuses a key with no version, a
member given twice, or a query name outside `[a-z0-9./_-]{1,64}`.

`lp_pipeline::incr::key` adds the versions that shape any result:

| Member | Source |
|---|---|
| `cache_format` | `lp-pipeline-incr/1` (this layout) |
| `build` | SHA-256 of the running executable (`lp_incr::executable_id`) |
| `tool` | `lp_pipeline::TOOL_VERSION` |
| `analysis`, `lpir_schema`, `canon`, `hash_alg`, `attr_table`, `components` | `lp_ir::ToolVersions::current` (IR-35) |
| `catalogue`, `catalogue_hash` | the built-in catalogue's version and content hash |
| `rule_set`, `rule_set_version`, `rule_set_hash` | `lp_rules::RuleSet::builtin()` |
| `diff_schema`, `impact_schema`, `trace_schema` | output schemas |

The `build` member alone makes any rebuilt binary start from an empty cache, even if a
developer forgets to bump a version. The other members make the reason readable in an entry
and keep the key correct for a future cross-build cache.

Inputs:

- each walked folder: the SHA-256 of the canonical inventory (`Inventory::to_value`: every
  path, size, SHA-256 and every refusal of the walk). The analysis reads the folder only
  through this inventory (`lp_pipeline::walk` then `ingest_inventory`; a test checks that
  this equals `ingest`), so the folder is read once and the key covers exactly the bytes
  analysed;
- each side file (register, hints, vendor-compare list): SHA-256 of its bytes, or `null`;
- every option that changes the output (`--json`, `--mode`, `--kill`, `--rules`,
  `--revalidation`, the vendor-compare typed-by, ...).

Query names: `cli.diff/1`, `cli.impact/1` (`crates/lp-cli/src/change.rs`) and
`analyzer.job/1` (`crates/lp-analyzer/src/lib.rs`).

## IN-03 Entry format

```text
magic      "LPINCR\0\x01"                      8 bytes
key id     SHA-256 of the key document         32 bytes
query      u16 length + UTF-8
key doc    u32 length + canonical JSON
parts      u32 count, then per part: u16 name length + name, u64 length + bytes
trailer    SHA-256 of everything before it     32 bytes
```

`decode` refuses an entry unless every length is consistent, nothing follows the trailer,
the trailer matches, the stored id is the SHA-256 of the stored key document, and that
document equals the requested key byte for byte. Proptests: every truncation and extension,
every single-bit flip and random bytes are refused; a forged entry with a wrong id is
refused.

The trailer is an integrity check against damage (a torn write, a disk error, a truncated
copy). It is **not** authentication: whoever can write the cache folder can write a
well-formed entry. IN-08 and ADR-0042 cover what follows from that.

## IN-04 Store layout

```text
<root>/CACHEDIR.TAG                 marks the folder as a cache for backup tools
<root>/lp-incr-1/objects/<64 hex>   one entry per key id
<root>/lp-incr-1/objects/.tmp-*     entries being written
```

Folders are created `0700`, files `0600` (Unix). The temporary files sit in the objects
folder itself so that the final rename never crosses folders (Landlock refuses a rename into
another folder without the `REFER` right, see IN-07). The `CACHEDIR.TAG` signature is the one
of the Cache Directory Tagging Specification (https://bford.info/cachedir/; the signature was
taken from memory and not fetched in this session: UNVERIFIED). The store works without the
tag.

## IN-05 Concurrency: content addressing, no lock

A write goes to `.tmp-<key id>-<pid>-<seq>` (created with `create_new`, so two writers never
share a file), is flushed (`sync_data`) and renamed onto the entry name. Rename is atomic on POSIX and on NTFS for files in one folder. Two writers of the
same key write the same bytes (same key, deterministic analysis), so whichever rename wins
leaves a correct entry. A reader sees either no entry or a complete one, and checks it anyway.
No lock file exists, so a crashed process cannot leave the cache locked. Tests: 8 threads on
one store (`store.rs`), and 8 `logicproof` processes × 2 rounds on one folder
(`concurrent_processes_share_one_cache`).

## IN-06 Damage, verify and clear

- `get` refuses a damaged entry, counts it as corrupt, and removes it if it can. The query
  is then computed and the entry written again.
- `verify` reads every entry and runs the full check; `--fix` removes the damaged ones.
- `clear` removes only names the store writes (64 lower-case hex digits, `.tmp-*`), so a
  wrong `--cache` folder does not lose unrelated files.

## IN-07 Eviction and size limits

- After a non-hit, the CLI evicts the oldest entries (by modification time) until the store
  fits `--cache-max-mib` (default 1024). A hit touches the entry's modification time, so the
  CLI's order is least recently used.
- The analyzer evicts **before** the sandbox (default limit 2048 MiB, `analyzer.cache_mib`
  on the server). Inside the sandbox seccomp refuses `utimensat`, so the analyzer does not
  touch on hit; its order is oldest write first.
- Temporary files older than one hour are removed (left by a killed process).
- An entry larger than `max_entry` is not stored: 1 GiB, and in the analyzer at most the
  output-file cap (`RLIMIT_FSIZE`), so a cache write can never raise `SIGXFSZ`.

## IN-08 The analyzer's cache in the sandbox

The server passes `--cache <data_dir>/cache/<project id> --cache-max-mib N` (only for project
ids of letters, digits, `-`, `_`). `lp-analyzer`:

1. before the sandbox: creates the folders, evicts, and hashes its own executable;
2. adds one Landlock rule: `ReadFile | WriteFile | MakeReg | RemoveFile` beneath the objects
   folder only (no `ReadDir`, no `MakeDir`, no `Refer`, nothing on the cache root). Seccomp
   is unchanged: `mkdir`, `unlink` and `getdents` stay refused, so inside the sandbox the
   process can only open, create, read, write and rename files in that one folder;
3. stores the job's result, binding, counts and flagged list under `analyzer.job/1`; the
   key holds the inventory hashes of both captured folders and the hashes of the side files.
   The sandbox report and the job hash are not cached; they are always the current job's.
4. reports `"cache": "miss" | "hit" | "corrupt"` in `summary.json` (absent without a cache).

`sandbox_escape.rs` checks from inside the confined process: write, rename and read in the
objects folder succeed; `mkdir` and `unlink` there fail with `EPERM`; listing it, reading or
writing the cache root, and renaming out of the folder fail with `EACCES`.

One job's sandbox cannot reach another project's cache. A process that a malicious input
took over could write well-formed entries into its own project's cache (IN-03); the server's
re-run at approval never uses the cache, so a signed record is always computed afresh
(FR-054), and a planted result shows up there as a changed record hash. ADR-0042 lists the
residual risk.

## IN-09 Correctness argument

A cached answer equals the computed one if (a) the key covers everything the computation
reads and (b) the computation is deterministic.

- (a) The analysis reads only the walked inventory, the side files and the options (the
  pipeline reads no clock, no environment, no other file; clippy `disallowed-methods` and
  IR-35), and the code that runs is identified by the executable hash. All of these are key
  members (IN-02).
- (b) Determinism is a project rule (CLAUDE.md rule 5) checked by `just determinism`, the
  lp-eval determinism checks and the golden tests.

Errors are never stored (`memo` stores only `Ok`), and only `Stdout`/`Findings` outcomes of
the CLI are cached (exit codes 0 and 1).

## IN-10 Tests and measurements

Tests (2026-12-16):

| Where | What |
|---|---|
| `lp-incr` (20) | key order independence, every member changes the id; entry proptests (truncation, extension, bit flips, random bytes, forged id); store put/get, private permissions, corrupt entries, verify/fix, clear, LRU eviction, touch, oversize, 8 threads; `memo` hit/miss/corrupt, errors not stored |
| `lp-pipeline` | every version in the key; inventory hash follows every byte; walk + link = ingest |
| `lp-cli` unit | cache flags, no default cache in tests, only Stdout/Findings cached |
| `lp-cli/tests/incr_differential.rs` | random edit sequences (two synthetic projects × 4 steps, the press fixture × 5 steps, random options, two registers, hints in 3 of 4 runs): cold (`--no-cache`), first cached and warm run compared (exit code and stdout byte for byte, empty stderr) — 104 cached runs, 0 differences; five kinds of damage recomputed and reported by `verify`; 8 concurrent processes; `lp_eval_corpora` (ignored): every lp-eval mutation pair, `impact --json` and `diff --json` — run 2026-12-16 (release): 2,297 pairs (ci 111, open 706, holdout 176, holdout2 652, holdout2-parse 652), 9,188 cached runs compared with cold runs, 0 differences |
| `lp-analyzer/tests/spool.rs` | sandboxed jobs: miss, hit, corrupt give the uncached result and binding byte for byte; the store verifies clean afterwards; an unusable cache folder runs the job without a cache |
| `lp-analyzer/tests/sandbox_escape.rs` | the cache rights inside the sandbox (IN-08) |
| `services/api/tests/api.rs` | two identical analyses leave one entry; `cache_mib = 0` creates no cache; folder names only from plain project ids |

Measurements (release build, 4-core container, 2026-12-16; wall time and peak RSS of the
`logicproof` process; "one file changed" appends a comment line to one file of the new
version after the warm run; all outputs byte-identical to the cold run of the same inputs):

| Input | Command | Cold (`--no-cache`) | First run with cache (miss + write) | Warm (hit) | One file changed (miss) |
|---|---|---|---|---|---|
| press fixture (SYNTHETIC, 12 files) | `impact --json --rules --revalidation` | 0.02 s, 13 MiB | 0.03 s, 14 MiB | 0.02 s, 12 MiB | 0.03 s, 14 MiB |
| press fixture | `diff --json --hints` | 0.01 s, 12 MiB | 0.03 s, 12 MiB | 0.01 s, 12 MiB | 0.02 s, 12 MiB |
| S-03 synthetic, 2,000 POUs, ~65k ops | `diff --json --hints` | 8.77 s, 1,377 MiB | 8.09 s, 1,378 MiB | 0.10 s, 27 MiB | 8.90 s, 1,377 MiB |
| S-03 synthetic, 2,000 POUs, ~159k ops | `diff --json --hints` | 20.08 s, 3,254 MiB | 18.69 s, 3,254 MiB | 0.09 s, 44 MiB | 19.26 s, 3,254 MiB |
| S-03 synthetic, ~200 POUs (180 modules), ~6.3k ops | `impact --json --rules --revalidation` (84 MB output) | 33.71 s, 1,589 MiB | 33.99 s, 1,591 MiB | 0.29 s, 171 MiB | 32.94 s, 1,591 MiB |

`impact` on the 2,000-POU projects was not measured in this first round (more than 6 CPU
minutes and about 11 GB with `logicproof.trace/1`). After ADR-0045 (trace tables) and
ADR-0046 (impact analysis, IM-25), measured 2026-12-16 the same way (S-03, `LP_BENCH_REPS=4`;
"one file changed" is a logic edit, one `AND NOT` → `OR NOT` in `Mod_187.scl` of the new
version; every output byte-identical between the two builds):

| Input | Build | First run with cache | Warm (hit) | One file changed (miss) | Hit after the change |
|---|---|---|---|---|---|
| S-03, 600 modules, `impact --json` (6.0 MB) | before ADR-0046 (6bdd2bf) | 54.9 s, 1,066 MiB | 0.05 s, 26 MiB | 64.5 s, 1,066 MiB | 0.05 s |
| same | after ADR-0046 | 22.5 s, 967 MiB | 0.05 s, 26 MiB | 20.1 s, 967 MiB | 0.05 s |
| S-03, 2,000 POUs, `impact --json` (18.9 MB) | before ADR-0046 | 219.1 s, 3,341 MiB | 0.12 s, 62 MiB | 240.1 s, 3,342 MiB | 0.14 s |
| same | after ADR-0046 | 87.2 s, 3,041 MiB | 0.13 s, 62 MiB | 82.8 s, 3,042 MiB | 0.14 s |

A one-file change is still a full recomputation (stage 0, IN-11). NFR-002 (< 30 s) is met at
600 modules and not at 2,000 POUs on this shared VM.

Reproduce: `LP_BENCH_DIR=<dir> LP_BENCH_REPS=10 cargo test --release -p lp-pipeline --test
bench_gen -- --ignored` writes `old/`, `new/`, `register.json`, `hints.json` (reps 4 ≈ 65k
ops, reps 10 ≈ 159k ops; `LP_BENCH_MODULES=180` for the small one), then time the commands
above with `--no-cache` and `--cache <dir>`.

## IN-11 Next step: reuse after a one-file change

What would make a one-file change faster, in order of payoff and risk:

1. **Per-file parse cache.** Parsing and lowering of a file depend on its bytes and, for
   lowering, on the global scope. Key `parse(file)` by the file's SHA-256 alone; it needs a
   reader for the parse result (AST or IR per file) with a round-trip property test against
   the canonical writer.
2. **Per-unit lowering keyed by (file hash, hash of the interface slice of the global scope
   the unit references).** Needs the link pass to report which scope entries a unit used.
3. **Baseline graph reuse.** NFR-002 assumes a cached baseline: store the old version's
   ScanDG and slices keyed by its inventory hash, and patch the graph per changed unit
   (ADR-0019 fallback). This needs a ScanDG reader and a proof that patching equals a
   rebuild (differential tests like `incr_differential.rs`).

Each step must keep the differential harness at zero differences before it ships.

**Status (2026-12-16, ADR-0046): stages 1–3 are not built; the cache stays at stage 0 (whole
results).** Measured first: after the impact analysis itself was made ~3× faster with
byte-identical output (lp-impact IM-25, lp-graph G-21, lp-slice S-12), a cold run of S-03 at
2,000 POUs spends ≈ 5 s reading and lowering both versions and ≈ 8–9 s building the old
version's two graphs, of ≈ 82 s; the per-function loop (≈ 25 s) and the trace builder
(≈ 28 s) dominate and depend on both versions' whole graphs. Stages 1–3 together could save
at most ≈ 15 % of a one-file change (ESTIMATE from temporary timers), while each needs a new
reader of derived customer data (IR or ScanDG) with its own correctness argument, and stage 3
entries of hundreds of MiB per version and mode. A next step with payoff would reuse work
inside the per-function loop and the trace builder (per function, keyed by the content of its
slices); not designed yet (ADR-0046 open question 3).

**Status (2026-12-17, ADR-0050): per-function reuse designed, not built.** The key that makes
a reused per-function result equal a recomputed one is the subgraph induced by the function's
backward slice (closed under predecessors) in global node order, with node and edge content,
the seeds and records in it, the criterion, the invisible/established sets, renames, graph
options, catalogue, rules, `ANALYSIS_VERSION` and the executable hash. On S-03 at 2,000 POUs a
one-file change (`new` vs `new1`) leaves 1 of 50 function entries and 0 of 50 trace rows
unchanged, and every function's slice holds the changed file: 0 of 50 possible hits, at a key
cost near the trace builder's (ESTIMATE). NFR-002 stays open at 2,000 POUs. The approval re-run
never reuses (unchanged).

## Open questions

- Q-IN-1: should the CLI cache default to on? It stores results derived from customer code
  in the user's cache folder (on the same computer, `0600`). Lead decision: off unless
  `--cache <dir>` or `LOGICPROOF_CACHE` is given (`crates/lp-cli/src/cache.rs`).
- Q-IN-2: should a server administrator get an API endpoint to clear a project's cache? Now
  it is `logicproof cache clear --cache <data_dir>/cache/<project id>` on the host.
