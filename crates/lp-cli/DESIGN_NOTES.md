# lp-cli design notes

`lp-cli` is the `logicproof` binary: argument parsing, file access and text output around the
analysis crates. These notes cover how it writes text for people. Decisions are CLI-xx;
ADR-0048 records the localisation decisions.

## Decisions

**CLI-01 Every text for people is a Fluent message.** Help texts are in
`locales/{en,de}/cli-help.ftl` (one message per command), all other messages in
`locales/{en,de}/cli.ftl`. Code formats them with `tr!("cli-id")` or
`tr!("cli-id", name = value, …)` (`src/i18n.rs`); values are text or integers (integers
drive plural selection). No English sentence is built in code; only syntax (option names,
paths, `--unit X --network N` lines) is.

**CLI-02 One language per run.** `main` reads `LOGICPROOF_LANG`, `LC_ALL`, `LC_MESSAGES` and
`LANG` once (`i18n::EnvLang::from_env`); `run_to` takes `--lang en|de` / `--lang=…` out of
the arguments wherever it is (`i18n::take_lang`) and fixes the language for the thread. The
order is `lp_i18n::select` (I18N-06). Invalid or repeated explicit choices are usage errors
(exit 2). Unit tests call `run()` without the environment, so they run in English unless they
pass `--lang`.

**CLI-03 Machine output never goes through `tr!`.** JSON, SARIF, records, audit logs,
packs, bundle manifests, hashes, exit codes and finding ids are produced by the library
crates and written unchanged. `tests/lang_cli.rs` runs each such command in five language
settings and compares bytes.

**CLI-04 What stays English.** Analysis text bodies rendered by library crates (`diff`,
`impact`, `slice`, `safety`, `rules check`, `ir --dump/--hashes`, `inventory`), the check
lists of `verify`, `verify-pack`, `verify-bundle`, `audit verify`, library error texts and
values that go into files. Reasons: ADR-0048.

**CLI-05 Document language only from the command line.** `report` and `render` keep their
own `--lang` option. Because `take_lang` removes `--lang` globally, `run_to` puts it back for
these two commands, so `--lang de` sets both the messages and the document. The environment
never sets the document language: the same command line gives the same report file
everywhere.

**CLI-06 Usage errors point to the help.** `i18n::usage_error(cmd, msg)` writes
`logicproof <cmd>: <msg>` and `Run \`logicproof <top> --help\` for the usage.` (exit 2);
`i18n::error` writes the first line only (input, I/O and internal errors);
`i18n::io_error(path, e)` turns common `io::ErrorKind`s into short localised reasons and keeps
the operating system's text for the rest.

**CLI-07 Plurals by Fluent, not by `(s)`.** Counts are passed as integers and selected with
`[one]` / `*[other]` (e.g. `cache verify --fix`, `cache clear`, `record` rule counts, `report`
diagrams not drawn, `sign-bundle`).

**CLI-08 Tests guard the catalogue.** `i18n::tests` scans `src/` for every `tr!`/`text` call
and checks that the message exists in both languages with exactly the variables the code
passes, and that no `cli-*` message is unused. `tests/help_golden.rs` pins every help text in
both languages (`LP_BLESS_HELP=1` rewrites the golden files; review the diff). Integration
tests that check English text set `LOGICPROOF_LANG=en`.

**CLI-09 Graph size options (2026-12-18; ADR-0060).** `src/limits.rs`: `--max-graph-nodes`
and `--is-clone-budget` on `impact`, `record`, `slice` and `rules check` (every command that
builds a graph; `diff`, `ir`, `inventory` and `safety` build none). A value is decimal digits
only, at most 20 characters, from 1,000 to 100,000,000; anything else, and an option given
twice, is a usage error (exit 2, `cli-limit-invalid` names the option, the value and the
range). Bounds: below 1,000 even a small test project is refused (taken as a typing error);
100,000,000 is 20× the default, past 100 GB at the 1.1–5 KiB per counted node ADR-0059
measured, so a larger value is not a real setting. Values other than the defaults are named:
impact report `limits` (lp-impact IM-29) and a text line; `slice` JSON member `limits`
(between `incompleteness` and `mode`) and a "graph limits" text line; `rules check` likewise;
`record` binds them (schema 4, EV-28) and prints a `cli-record-limits` line; the `impact`
cache key gets a `limits` input only then. `verify` re-runs with the recorded values. The
graph-too-large messages end with a pointer to `--max-graph-nodes`. `rules check` with two
folders now reports a size refusal with the graph message instead of an internal error.
Tests: `limits::tests`, `tests/evidence_cli.rs`
`graph_size_settings_are_bound_and_a_too_large_graph_is_refused` (SYNTHETIC FC with 1,500
statements: refused at 1,000, passing at 3,000 and 6,000,000, defaults byte-identical).

**CLI-10 `slice --feeders` streams the trace (2026-12-18; ADR-0061).** `slice` computes the
feeder trace's AN-02 reasons and boundary list before the output starts (the reasons decide
the exit code) and writes each entry while it is computed (lp-slice S-14): JSON
`"feeders":{"entries":[…],"incomplete":[…]}` member by member in canonical order, text the
header line, then each entry. The bytes are those of the collected document (tests
`streamed_json_equals_the_collected_document`, `streamed_feeder_text_equals_the_collected_trace`).

## Open points

- The German texts are a draft awaiting native-speaker review (ADR-0048).
- Analysis text output in German needs message ids in the analysis crates' text renderers.
- Option placeholders in a few messages (`--out <file> is required`) are shown in their
  English form in German messages too.
