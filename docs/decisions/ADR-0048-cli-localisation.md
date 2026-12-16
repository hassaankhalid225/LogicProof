# ADR-0048: English and German messages for the command line and the operator commands

- **Status:** Proposed (CLI localisation agent, 2026-12-16; lead to accept)
- **Date:** 2026-12-16
- **Deciders:** lead; proposed by the CLI localisation agent
- **Related:** ADR-0017 (one set of Fluent files), ADR-0035 (`lp-i18n`, reports and drawings;
  I18N-01..05), ADR-0002 (core crates read no environment), ADR-0012 (offline bundle),
  ADR-0047 (server completeness; `services/api/src/main.rs` is touched here for message text
  only), ADR-0046 (incremental analysis; one test file touched here to pin the language);
  NFR-070 (every key in every locale); POLICIES_DRAFT §6 (wording);
  `crates/lp-cli/DESIGN_NOTES.md` CLI-01..CLI-08; `crates/lp-i18n/DESIGN_NOTES.md` I18N-06;
  `docs/user-guide/cli-language.md`

## Context

Reports, drawings and the web app were available in English and German (ADR-0035,
ADR-0017). The command line `logicproof` and the operator commands of `lp-server` wrote
English text hard-coded in Rust: help texts, usage and error messages, confirmations. German
machine builders run the command line on engineering PCs and the server commands on plant
servers, often with a German locale. Two constraints come from the product's ground rules:

1. Machine-readable output must never depend on the language: `--json`, canonical JSON,
   hashes, records, audit logs, packs, SARIF, exit codes, finding ids, every hashed or signed
   byte (determinism, ground rule 5).
2. Wording: LogicProof flags, suggests and produces evidence; it never certifies,
   guarantees, or calls anything safe or compliant (ground rule 7).

## Decision

### Where the text lives

- `locales/{en,de}/cli.ftl` — 135 messages: shared errors (needs a value, given twice,
  unknown option, I/O reasons …), per-command errors, confirmations and labels.
- `locales/{en,de}/cli-help.ftl` — 19 messages: one help text per command
  (`logicproof --help`, `logicproof <command> --help`).
- `locales/{en,de}/server.ftl` — 17 messages: `lp-server --help`, argument errors and the
  results of `user-add`, `reseal`, `verify-store`, `store-import`.

All six files are embedded in `lp_i18n::SOURCES` (I18N-01). 171 messages per language.

### Choice of the language (I18N-06, `lp_i18n::select`)

In this order, the first that applies decides:

1. `--lang en|de` on the command line, anywhere (`logicproof --lang de diff …`,
   `logicproof diff … --lang de`, `--lang=de`);
2. the variable `LOGICPROOF_LANG` (`en` or `de`);
3. the POSIX locale variables: `LC_ALL`, then `LC_MESSAGES`, then `LANG`; the first one that
   is set and not empty decides. Its language part (`de` in `de_DE.UTF-8`) gives German;
   `en_*`, `C`, `POSIX` and every other language give English;
4. English.

Rules:

- An empty variable counts as not set (POSIX: "defined and not null").
- An explicit choice is never ignored: `--lang fr`, `--lang` without value, `--lang` given
  twice, or `LOGICPROOF_LANG=fr` are usage errors (exit 2). The error is written in the
  language the environment gives without the invalid setting.
- A locale for a language LogicProof does not have (e.g. `fr_FR.UTF-8`) is not an error: the
  first set locale variable still decides, and it gives English.
- GNU `LANGUAGE` is not consulted (not POSIX; a list of fallbacks that would add rules for
  little gain).
- `lp-i18n` still reads no environment (ADR-0002): the binary passes a lookup function, so
  `select::choose` is a pure function with unit tests.

### What does and does not change with the language

| Output | Language |
|---|---|
| Help, usage and error messages, confirmations (`wrote …`, `record hash …`, `cache folder …`) | chosen language |
| `--json`, canonical JSON, SARIF, records, approvals, audit logs, checkpoints, packs, bundle manifests, hashes, exit codes, finding/rule ids | never (byte-identical; tested) |
| Analysis text output of `diff`, `impact`, `slice`, `safety`, `rules check`, `ir --dump/--hashes`, `inventory` | English (see below) |
| Check lists of `verify`, `verify-pack`, `verify-bundle`, `audit verify` (status labels, `Result:` lines, details) | English (see below) |
| Report HTML and drawings (`report`, `render`) | only `--lang` on the command line (see below) |
| Release pack pages | the release specification's `language` (unchanged, ADR-0040) |
| `lp-server serve` log lines | English (see below) |
| `lp-analyzer` | English (it reads no environment by design and is not run by hand) |
| Values quoted from inputs or results (`approved`, `affected`, rule ids, library error texts) | as they are |

Reasons for the English parts:

- **Analysis text output.** These texts are rendered by the analysis crates and quote
  analysis results (notes, reasons, verdicts) that are part of hashed results. Translating
  them means moving every such sentence to message ids first, as was done for reports
  (I18N-02). The German reviewable form of an analysis is `logicproof report --lang de`. The
  result cache (ADR-0042) therefore needs no language in its key.
- **Verification protocols.** Scripts and runbooks search these lines (`deploy/` scripts
  grep `^Result`; operators compare check names). A fixed English protocol keeps them
  stable. Help, usage and errors of these commands are translated.
- **Report and drawing language from `--lang` only.** A report file should depend only on
  its inputs and its command line, not on the shell it was made in. `--lang` on the command
  line therefore sets both the message language and the document language of `report` and
  `render`; `LOGICPROOF_LANG` and the locale set only the message language.
- **`serve` log lines.** journald consumers, the clean-VM check and the runbooks search them
  (`listening on`, `audit checkpoint: head seq`, `analyzer sandbox enforced`). The
  `verify-store: ok` / `FAILED` result lines of `verify-store` stay English for the same
  reason.

### Usage errors

A usage error now names the problem and where to find the usage, instead of repeating the
whole usage text:

```
logicproof inventory: unknown option: --bogus
Run `logicproof inventory --help` for the usage.
```

I/O errors name the path and a short reason (`no such file or folder`, `permission denied;
check the access rights`); unknown kinds keep the operating system's text. Library error
texts (key parsing, register/hints validation, report consistency) are embedded unchanged.

### Plurals and numbers

Counts go to Fluent as numbers, so `[one]` / `*[other]` use the CLDR rules compiled into
`intl_pluralrules` (I18N-03). This fixes `removed 2 damaged entr(y/ies)` of
`logicproof cache verify --fix`, `removed N file(s)` of `cache clear`, `object(s)` and
`problem(s)` of `lp-server`. MiB sizes use `format_int` (1,234.5 MiB / 1.234,5 MiB).

### German terminology

The German texts follow the terms already used in `web.ftl`, `report.ftl` and `review.ftl`;
formal address ("Sie").

| English | German |
|---|---|
| change record / record | Änderungsnachweis / Nachweis |
| impact report | Auswirkungsbericht |
| change set | Änderungsliste |
| register (of safety functions) | Register (der Sicherheitsfunktionen) |
| model hints | Modellhinweise |
| finding | Befund |
| approval / approval statement | Freigabe / Freigabeerklärung |
| vendor compare | Herstellervergleich |
| audit log, checkpoint | Audit-Protokoll, Prüfpunkt |
| release evidence pack | Release-Nachweispaket |
| folder, block, network | Ordner, Baustein, Netzwerk |
| flags / suggests / evidence | markiert / schlägt vor / Nachweis |
| USAGE / OPTIONS / EXIT CODES / LANGUAGE | AUFRUF / OPTIONEN / EXIT-CODES / SPRACHE |

Command names, options, file formats, schema ids, rule ids and values that go into files
(`approved`, `needs-analysis`, …) are not translated.

**The German text is a draft.** It was written by the agent, not by a native speaker, and is
marked ENTWURF in each German file. It needs review by a German native speaker with
machine-safety vocabulary before a customer sees it. Two inconsistencies already present in
the existing files were noticed and not changed here: `web.ftl` says "Unbestimmt" where
`report.ftl` says "Unbekannt", and `report.ftl` says "Änderungsdatensatz" where `web.ftl`
says "Änderungsnachweis" (this ADR uses "Änderungsnachweis").

### Tests

- `lp-i18n`: `select` unit tests (order, empty values, locale names, invalid values,
  fallback); the same ids in the same order for the new files; a lint that bans the whole
  words safe, proves, guarantees, compliant, sicher, garantiert, konform (and the existing
  substring lint) in the CLI and server files.
- `lp-cli` unit tests: a scan of `src/` checks that every message the code uses exists in
  both languages with exactly the variables the code passes, and that no CLI message is
  unused; `--lang` parsing; plurals; I/O reasons; the record notice equals
  `lp_evidence::NOTICE`.
- `lp-cli/tests/lang_cli.rs`: every JSON/hash command, `record` (record and report files),
  `verify`, `audit init/append/checkpoint/verify`, `report --format json|sarif|html`,
  `sign-bundle` and error exit codes, run five ways (nothing set, `--lang en` under a German
  locale, `--lang de`, `LOGICPROOF_LANG=de`, `LANG=de_DE.UTF-8`), compared byte for byte.
- `lp-cli/tests/help_golden.rs`: 38 golden files (19 help texts × 2 languages); German help
  has the same options as English.
- Existing integration tests pin `LOGICPROOF_LANG=en`, so they pass under any locale.

## Consequences

- An operator with a German locale gets German help and messages without doing anything;
  `--lang en` or `LOGICPROOF_LANG=en` restores English (e.g. for scripts that parse
  messages — they should parse `--json` instead).
- The English help is unchanged except: the `--lang` usage line, a LANGUAGE section instead
  of the outdated "Status: early" line, the `--lang` descriptions of `report` and `render`,
  EXIT CODES for `render`, and "it is not an approval" instead of "it does not certify
  anything" in `slice --help`.
- Usage errors are shorter (one line plus a pointer to `--help`).
- Adding a CLI message means adding it to both `cli.ftl` files; the tests fail otherwise.
- A third language needs a `Lang` variant and its files (I18N open point).

## Alternatives considered

- **Translate the analysis text output too.** Rejected for now: needs message ids in the
  analysis crates' text renderers and in every analysis note (like I18N-02 for reports);
  large and touches crates other agents are changing. Listed as later work.
- **Follow the locale for report documents too.** Rejected: the same command would give a
  different report file on another machine.
- **Use `sys-locale` / `fluent-langneg`.** Rejected (I18N dependencies): the three POSIX
  variables are enough and keep the choice explicit and testable.

## Sources

- POSIX.1-2024, Base Definitions, §8.2 "Internationalization Variables" (precedence LC_ALL,
  LC_\*, LANG; "defined and is not null"),
  https://pubs.opengroup.org/onlinepubs/9799919799/basedefs/V1_chap08.html (accessed
  2026-12-16).
