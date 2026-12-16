# Result cache

LogicProof keeps the results of `logicproof diff` and `logicproof impact`, and of the
server's analyses, in a local cache. When you run the same analysis again, with the same
input files, the same register, hints and options, and the same LogicProof build, the
answer comes from the cache in a fraction of a second.

Background: ADR-0042 (`docs/decisions/ADR-0042-incremental-analysis-cache.md`) and
`crates/lp-incr/DESIGN_NOTES.md`.

## What it does and does not do

- A cached answer is byte for byte the answer the analysis computes. Any change to an input
  file, the register, the hints, an option or the LogicProof build starts a new analysis.
- A change to one file is **not** faster yet: it is a full analysis. The cache helps when
  the same comparison is repeated, for example by a script, a second reviewer or a re-run
  after a crash.
- Every entry is checked (SHA-256) when it is read. A damaged entry is ignored and the
  result is computed again.
- `logicproof record`, `logicproof verify` and the approval step on the server never use the
  cache: evidence is always computed afresh.
- The cache holds analysis results derived from your project files. It stays on the
  computer where the analysis runs; nothing is sent anywhere.

## Command line

By default the cache is in your user cache folder:

| System | Folder |
|---|---|
| Linux | `$XDG_CACHE_HOME/logicproof`, or `~/.cache/logicproof` |
| Windows | `%LOCALAPPDATA%\LogicProof\cache` |
| macOS | `~/Library/Caches/LogicProof` |

Options on `diff` and `impact`:

| Option | Meaning |
|---|---|
| `--cache <dir>` | use this cache folder |
| `--no-cache` | neither read nor write a cache |
| `--cache-max-mib <n>` | size limit; the oldest-used entries are removed after a write (default 1024) |

Maintenance:

```text
logicproof cache stats  [--cache <dir>]           number and size of cached results
logicproof cache verify [--cache <dir>] [--fix]   check every entry; --fix removes damaged ones
logicproof cache clear  [--cache <dir>]           remove every cached result
```

`verify` exits with 1 if it found damaged entries. `clear` only removes files the cache
wrote.

Example (synthetic 2,000-block project, about 65,000 operations):

```text
$ logicproof diff --json --hints hints.json old new > a.json        8.8 s
$ logicproof diff --json --hints hints.json old new > b.json        0.1 s (from the cache)
$ cmp a.json b.json                                                  (no output: identical)
```

## Server

Each project has its own cache in `<data_dir>/cache/<project id>/` (for example
`/var/lib/logicproof/data/cache/P-0001/`).

| Setting | Default | Meaning |
|---|---|---|
| `analyzer.cache_mib` | `2048` | size limit per project; the oldest entries are removed before each analysis; `0` switches the cache off |

To clear one project's cache, run on the server host as the service user:

```text
logicproof cache clear --cache /var/lib/logicproof/data/cache/P-0001
```

This is safe while the server runs. To clear all projects, stop the server and remove
`<data_dir>/cache/`.

The analysis worker may only create, read and replace files in its own project's cache
folder; it cannot list it, delete files, create folders or reach other projects' caches.
`summary.json` of each job says `"cache": "hit"`, `"miss"` or `"corrupt"`.
