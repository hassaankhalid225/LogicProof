# Fuzzing record

Status: maintained record (ADR-0037 decision 5). Requirement: SECURE_DEVELOPMENT FZ-1 (every
parser has a fuzz target) and the M8/pilot bar "long fuzzing >= 0.5 h crash-free per parser".

This file records **how long each cargo-fuzz target has run without a crash**, on what corpus,
and when. It is evidence that the parsers survived random and mutated input for that time on
that build. It is not evidence that they are free of bugs: libFuzzer finds crashes, panics,
timeouts and memory blow-ups, not wrong analysis results (a wrong "not affected" verdict is
found by the validation corpus, not here).

## How the hours are produced

- `just fuzz-campaign 1800 <target>...` (or `--all`) runs `fuzz/campaign.sh`: each target in
  turn, `nice -n 19`, `cargo +nightly fuzz run <t> fuzz/corpus/<t> -- -max_total_time=<secs>
  -print_final_stats=1 -rss_limit_mb=2048`.
- Before the first run the corpus is seeded from the repository's own SYNTHETIC and public
  test fixtures (no customer code, nothing downloaded). Targets whose input starts with a
  selector byte (`st_parser`, `st_lower`, `sd_reader`) get the matching prefix.
- One TSV line per run goes to `fuzz/campaign-log.tsv` (committed):
  `date_utc target seconds_requested seconds_run execs corpus_files corpus_bytes result`.
  `result` is `clean` (libFuzzer reached `max_total_time`, exit 0) or `FAIL(<exit>)`; the
  crashing input stays in `fuzz/artifacts/<target>/`.
- The corpora themselves (`fuzz/corpus/`) are not committed (`.gitignore`); they are large and
  rebuilt from fixtures plus fuzzing. Their sizes at the end of each run are in the log.
- CI: the weekly scheduled workflow (`.github/workflows/scheduled.yml`, Sunday 03:41 UTC, or
  `workflow_dispatch`) runs every target for 1800 s and keeps the log line and any crash as an
  artifact. CI runs have not happened yet (UNVERIFIED until the workflow has run on GitHub).

## Crash triage rule

A crash is reproduced with `cargo +nightly fuzz run <t> fuzz/artifacts/<t>/<file>`, minimised
with `cargo +nightly fuzz tmin`, fixed in the crate, and covered by a regression test in that
crate that feeds the minimised input (or an equivalent synthetic input) to the public entry
point. The campaign for that target is then restarted; hours before the fix do not count
towards the crash-free total.

## Long runs, 2026-12-16 (ADR-0037)

Host: the shared x86-64 Linux build container of this session (4 CPUs, 15 GiB), nightly Rust,
cargo-fuzz, `nice -n 19`; other builds ran at the same time, so executions per second are
lower than on an idle machine and are not a performance figure. Code: branch
`worktree-agent-aeade20303c8fc214` (base `claude/admiring-allen-rf1fdz`, lead branch merged
in during the day; each target was built from the tree at its start). Source of every number:
`fuzz/campaign-log.tsv`. "Corpus" is the size at the end of the run (files / bytes).

| Target | What it reads | Seconds | Executions | Corpus | Result |
|---|---|---:|---:|---|---|
| `xml_reader` | lp-xml hardened reader | 1801 | 32,821,615 | 13,835 / 5.9 MB | clean |
| `canon_json` | canonical-JSON check (verifiers) | 1802 | 48,349,526 | 6,522 / 1.8 MB | clean |
| `simaticml_reader` | SimaticML (TIA Openness XML) | 1801 | 843,732 | 2,333 / 17.1 MB | clean |
| `st_lower` | ST/SCL parse + lowering to LPIR | 1802 | 80,322 | 3,976 / 4.3 MB | clean |
| `sd_reader` | SIMATIC SD `.s7dcl` / `.s7res` | 1802 | 173,161 | 4,529 / 5.1 MB | clean |
| `intake_link` | folder intake + project linking | 1696 | 771,844 | 1,832 / 0.14 MB | stopped by the session's task time limit after 1696 s, no crash; re-run below |
| `l5x_reader` | Rockwell L5X | 1802 | 399,093 | 2,404 / 21.0 MB | clean |
| `oidc_http_response` | lp-oidc HTTP/1.1 response parser | 601 | 39,409,878 | 1,289 / 0.21 MB | clean |
| `oidc_jws` | lp-oidc compact JWS + ID-token claims | 602 | 19,576,121 | 1,633 / 0.23 MB | clean |
| `oidc_jwks` | lp-oidc JWK set + ring key use | 602 | 18,103,800 | 1,788 / 0.56 MB | clean |
| `oidc_discovery` | lp-oidc discovery path (response, JSON, URLs) | 601 | 23,560,121 | 2,514 / 0.52 MB | clean |
| `intake_link` (re-run) | folder intake + project linking | 1802 | 450,011 | 3,772 / 0.45 MB | clean |

`st_parser` was not re-run: it already had 1811 s crash-free (3,638,681 runs, 2026-12-15,
STATUS). `st_lower` is slow per input (about 44 executions per second here, peak RSS 1 GB):
each input is parsed and lowered; its 1802 s are still far fewer executions than the other
targets.

The lp-oidc targets ran 10 minutes each as the lead asked; the 30-minute pilot run per target
is the weekly scheduled job (`.github/workflows/scheduled.yml`) or locally
`just fuzz-campaign 1800 oidc_http_response oidc_jws oidc_jwks oidc_discovery`. ADR-0041 keeps
SSO out of a pilot until those runs are recorded here.

## Crash-free time per target (all recorded runs)

Earlier runs come from `docs/STATUS.md` and `docs/security/M8_SECURITY_REVIEW.md` (runs after
the last fix only). Runs are on different code versions; the total says how long each target
has been fuzzed without a crash, not that the current code has been fuzzed that long.

| Target | Earlier crash-free runs | 2026-12-16 long run | Longest single run | >= 0.5 h single run |
|---|---|---:|---:|---|
| `st_parser` | 1811 s (2026-12-15); 648k runs / 15 min (M1) | — | 1811 s | yes |
| `st_lower` | 631 s (after a fix), 150 s (M8 review) | 1802 s | 1802 s | yes |
| `sd_reader` | 661 s, 631 s | 1802 s | 1802 s | yes |
| `simaticml_reader` | 621 s | 1801 s | 1801 s | yes |
| `xml_reader` | 121 s | 1801 s | 1801 s | yes |
| `intake_link` | 331 s | 1696 s (stopped), 1802 s | 1802 s | yes |
| `l5x_reader` | not recorded (M3 added the target) | 1802 s | 1802 s | yes |
| `canon_json` | smoke only | 1802 s | 1802 s | yes |
| `oidc_http_response` | — (new) | 601 s | 601 s | no (10 min run) |
| `oidc_jws` | — (new) | 602 s | 602 s | no (10 min run) |
| `oidc_jwks` | — (new) | 602 s | 602 s | no (10 min run) |
| `oidc_discovery` | — (new) | 601 s | 601 s | no (10 min run) |

Crashes found on 2026-12-16: **none** (no file in `fuzz/artifacts/`). Earlier fuzz crashes,
fixed before the runs above (STATUS): `st_lower` (invalid UTF-8 offset, M1) and `sd_reader`
(one crash, M2).

## What these targets do not cover

- `oidc_discovery` cannot call `OidcClient::discover` (private, async, needs TLS); it repeats
  the parsing steps through the public API. The token-endpoint JSON handling inside
  `OidcClient` is not reached directly either; its parts (HTTP response, JWS, claims) are.
- No target for the archive/evidence-pack verifier, CSV/XLSX register import (FZ-1 lists them;
  not built yet or not in this scope).
- Fuzzing finds crashes, panics, hangs and memory blow-ups; it does not check that an
  analysis result is right.
