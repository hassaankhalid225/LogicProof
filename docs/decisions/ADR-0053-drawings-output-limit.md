# ADR-0053: Release-pack drawings against the analyzer output limit (measured; `render.too-large`)

- **Status:** Accepted (lead, 2026-12-17; proposed by the wave-3 security agent)
- **Date:** 2026-12-17
- **Deciders:** lead; proposed by the wave-3 security agent
- **Related:** ADR-0047 (drawings in server-built packs; open question 2 and its lead
  decision), ADR-0046 (S-03 scale inputs), ADR-0029 (sandboxed analyzer); `crates/lp-analyzer`
  `DESIGN_NOTES.md` AZ-12; `services/api/DESIGN_NOTES.md` (release drawings);
  `docs/user-guide/release-pack.md`; `deploy/README.md` (`analyzer.max_output_mib`)

## Context

ADR-0047 lets `lp-server` add LAD/FBD drawings to a release pack through a sandboxed
`lp-analyzer render` job. Its output `drawings.json` is bounded by `analyzer.max_output_mib`
(default 512 MiB): the analyzer process runs with `RLIMIT_FSIZE` = that limit, and the server
reads the file with the same cap. The lead asked (ADR-0047, lead decision 2) to measure
`drawings.json` on S-03 inputs (600 modules and 2,000 POUs) before the first pilot and, if it
can exceed the cap, to fail with a clear, documented error and never with a cut-off pack.

## Measurements (2026-12-17)

**Setup.** Release build of `lp-analyzer` from this branch; jobs written with the new example
`cargo run --release -p lp-analyzer --example spool_render_job -- <folder> <job> --hints <h>`
(the files intake reads, content-addressed blobs, hints, language `en` — as `lp-server`
spools a drawing job); then `lp-analyzer render <job> --sandbox required --max-memory-mib
8192 --max-output-mib 512 --max-cpu-secs 3600` (the server's defaults, CPU limit raised).
CPU time (user+sys) and peak RSS from `getrusage(RUSAGE_CHILDREN)`; the 4-core, 15 GiB host
was shared with five other agents and a fuzzing campaign, so wall times are noisy. Inputs
were copies of the S-03 SYNTHETIC benchmark folders (`b600/new`, `b2000/new` of ADR-0046's
scale run); nothing was modified.

**Finding 1: the S-03 inputs as generated have no graphical network.** They are ST/SCL
(1,806 `.scl` in `b600`), one SIMATIC SD safety program whose networks are all
`S7_Language := "SCL"`, tag tables and a DB. `lp-analyzer render` draws only `Graph`
(LAD/FBD) networks, so `drawings.json` holds no drawing, only the job hash, the sandbox report
and the list of files read:

| Input (S-03, as generated) | Files | Drawings | `drawings.json` | CPU (user+sys) | Peak RSS |
|---|---:|---:|---:|---:|---:|
| 600 modules (`b600/new`) | 605 | 0 | 63,496 B | 0.9 s / 0.9 s | 223 MiB |
| 2,000 POUs (`b2000/new`) | 1,959 | 0 | 203,912 B | 2.9 s / 3.2 s | 685 MiB |

(Two runs each: before and after the change below; identical bytes.)

**Finding 2: with one graphical block per module, the drawings stay far below the cap.** To
measure drawings at S-03 scale, a SYNTHETIC LAD function block was added per module
(`bench/drawings/gen_lad.py <out> <blocks> 10 8`, structure of
`crates/lp-simaticml/tests/fixtures/m2_lad.xml`, put in a `lad/` folder next to a copy of the
S-03 version folder): 10 networks per block, each a rung of 8
contacts in series into a coil — so 6,000 and 20,000 networks:

| Input | Files | Drawings | SVG text | `drawings.json` | Share of 512 MiB | CPU (user+sys) | Peak RSS |
|---|---:|---:|---:|---:|---:|---:|---:|
| S-03 600 + 600 LAD FBs | 1,205 | 6,000 | 24,997,900 B | 27,575,385 B (26.3 MiB) | 5.1 % | 76.4 s / 53.9 s | 1,182 / 1,181 MiB |
| S-03 2,000 + 2,000 LAD FBs | 3,959 | 20,000 | 83,338,900 B | 91,936,601 B (87.7 MiB) | 17.1 % | 850.8 s / 652.4 s | 3,873 / 3,873 MiB |

**Size per network.** Ten blocks × ten networks with 1, 2, 8 and 32 contacts per rung gave
1,403, 1,851, 4,594 and 15,703 bytes of `drawings.json` per network: about
**940 + 460 × (elements in the rung)** bytes for this rung shape. At that rate the 512 MiB cap
is reached at about 117,000 networks of 8 contacts, 34,000 of 32 contacts, or 11,000 rungs of
about 100 elements.

**Memory binds first under the default limits (extrapolated).** Peak RSS grew by about
160 KiB per 8-contact network (958 MiB for 6,000; 3,188 MiB for 20,000, each above the
SCL-only run), roughly 35 times the network's share of `drawings.json`; for 32-contact rungs
the ratio was similar (100 networks: 65 MiB against 26 MiB for 8 contacts). With the default
`analyzer.memory_mib` of 8,192 MiB, a drawing job would be stopped by the memory limit
(`analysis.memory`) at roughly 45,000 such networks, when `drawings.json` is about 200–250 MiB.
So **with the default limits, the 512 MiB output cap is unlikely to be the limit that a large
project hits**; it becomes the limit when an operator raises `memory_mib` or lowers
`max_output_mib`. This is an extrapolation from one synthetic rung shape (UNVERIFIED for real
projects: boxes with many pins and long operand names change both ratios).

**Finding 3 (outside this ADR's scope, flagged): ingest of many SimaticML blocks is
quadratic.** The 2,000-block job took 652–851 s of CPU against 54–76 s for 600 blocks (×11–12 for
×3.3 blocks; two runs each, noisy host). Stack samples (`gdb -batch -ex bt` on the running job, 3 samples) were all in
`lp_simaticml::read` cloning or dropping a `lp_model::scope::NameTable<GlobalSymbol>`, called
from `lp_intake::ingest::link_entries`: `crates/lp-simaticml/src/read.rs:146` clones the whole
global scope (`globals: externals.clone()`) for every file. The same ingest runs for analyses
(`lp-analyzer run`) and for `logicproof` itself. With the default `analyzer.timeout_secs` of
1,800 s, a project of roughly 2,500–3,000 such blocks would fail its release drawings (and its
analysis) with `analysis.timeout` before any size limit. ADR-0046's S-03 measurements did not
show this because S-03 has no SimaticML blocks. **Owner: analysis/intake work; not changed
here.**

**Finding 4: what happened at the cap before this ADR.** With `--max-output-mib 20` on the
600-block job (26.3 MiB of drawings), the analyzer built before this change was killed by
`SIGXFSZ` (exit by signal 25) after 41.8 s of CPU, leaving a cut-off file in `out.tmp/` and no
`out/`; the server reports such a job as `analysis.crashed` and answers
`500 release.drawings (analysis.crashed)`. Nothing was recorded (safe), but the message did
not say why.

## Decision

1. **New refusal code `render.too-large`** (`lp_spool::output::REFUSAL_CODES`, now 10). The
   render job knows its output limit (`--max-output-mib`, the same value as `RLIMIT_FSIZE` and
   the server's read cap). It refuses as soon as the SVG text drawn so far exceeds the limit
   (the JSON document is never smaller than its SVG text, so this needs no full document in
   memory), and otherwise checks the canonical document before writing it. The refusal is a
   normal `out/error.json` (exit 3), never a cut-off `drawings.json`.
2. **Same bytes under the limit.** The limit only decides between "write" and "refuse"; the
   document is unchanged. Checked: the four inputs above give byte-identical `drawings.json`
   with the analyzer before and after the change (SHA-256 prefixes `b2959617c6d1386c`,
   `b8f03f1906a7d8f1`, `a24a03aa76bf7a25`, `451dee9dce2927f1`), and the test
   `drawings_over_the_output_limit_are_refused_whole` shows that a limit of exactly the file
   size writes the same bytes and one byte less refuses.
3. **Clear message.** `lp-server` still answers `500 release.drawings` and records nothing; for
   `render.too-large` (and for a file over the cap on the server side,
   `analysis.output-too-large`) the detail names `analyzer.max_output_mib` and its value and
   says to raise it and build the release again. The analyzer's own detail (number of
   drawings, bytes) goes to the server log. `openapi.json` lists the code.
4. **Default unchanged** (512 MiB). The measurements give no reason to raise it: the memory
   limit binds earlier for drawing-heavy projects (above).

After the change, the same 20 MiB run ends with exit 3 after 38.3 s of CPU and
`out/error.json`:
`{"code":"render.too-large","detail":"the LAD/FBD drawings do not fit the output limit of 20
MiB (5034 drawings so far hold 20973579 bytes of SVG); nothing was written. Raise
analyzer.max_output_mib in the lp-server configuration and build the release again", …}`.

## Consequences

- An oversized drawing set fails early and says so, instead of looking like an analyzer crash.
- The pack is unchanged whenever drawings fit; no pack version or `ANALYSIS_VERSION` change.
- A verifier or server that predates the code reads `render.too-large` as an unknown refusal
  code and refuses the job output as invalid (fail closed); server and analyzer ship
  together.
- Release drawings for projects with thousands of SimaticML blocks are still limited by the
  quadratic ingest (finding 3) and by memory, not by this cap.

## Alternatives considered

- **Split drawings over several files** (`drawings-0001.json`, …) so the cap applies per file:
  more spool schema, the server would need a total cap anyway; the memory limit binds first.
  Rejected for now.
- **Leave out drawings over the cap and mark the pack** ("drawings incomplete"): a pack that
  silently or visibly lacks evidence; ADR-0047 already rejected packs without drawings.
- **Raise the default cap**: no measured need (above).

## UNVERIFIED

- The extrapolation to real projects (bytes and memory per network) rests on one synthetic
  rung shape.
- Whether real TIA Portal projects of 2,000+ blocks hit finding 3 to the same degree (their
  interfaces and global symbol counts differ from the synthetic blocks).

## Open questions

1. Finding 3 (quadratic `globals` clone in `lp_simaticml::read`): to the analysis/intake owner.
2. Should the server check the expected drawing size before starting the job (e.g. from the
   last analysis's network count) to fail faster? Not needed while the analyzer refuses early.

## Lead decisions (2026-12-17)

1. **Accepted as proposed.** `render.too-large` is an additive refusal code (now 10); old
   verifiers fail closed, which is the right direction, and server and analyzer ship in one
   bundle. No `ANALYSIS_VERSION` or pack-version change: the bytes under the limit are
   unchanged (the four SHA-256 prefixes above).
2. **Default stays at 512 MiB.** Memory binds first; raising the cap would only move the
   failure from a clear refusal to an out-of-memory kill.
3. **Open question 1 (quadratic `globals` clone in `lp_simaticml::read`) is assigned** to a
   wave-4 agent (ADR-0055 reserved): near-linear ingest with byte-identical results, proven
   with `just refeq` over every eval pair and a 500/1,500/3,000-block benchmark.
4. **OIDC internal review leftovers** (R-02 residual, R-08, R-09) are assigned to a wave-4
   server-hardening agent (ADR-0056 reserved). SSO stays out of any pilot until they are
   closed **and** the external lp-oidc review is done (ADR-0041 unchanged).
5. **Open question 2** (server-side size pre-check): not needed while the analyzer refuses
   early; revisit only if a pilot shows long waits before the refusal.
