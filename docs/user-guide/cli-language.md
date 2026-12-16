# Language of the command line

`logicproof` and the operator commands of `lp-server` write their help, messages and
confirmations in English or German (ADR-0048). The German text is a draft awaiting review by
a native speaker.

## How the language is chosen

The first of these that applies decides:

1. `--lang en` or `--lang de` on the command line. It may come before or after the command:
   `logicproof --lang de diff old new` and `logicproof diff old new --lang de` are the same;
   `--lang=de` works too.
2. The variable `LOGICPROOF_LANG` (`en` or `de`).
3. The locale: `LC_ALL`, then `LC_MESSAGES`, then `LANG`. The first one that is set and not
   empty decides. `de_DE.UTF-8`, `de_AT`, `de` give German; anything else (`en_US.UTF-8`,
   `C`, `POSIX`, `fr_FR.UTF-8`) gives English.
4. English.

An empty variable counts as not set. `--lang` with any other value, `--lang` given twice, or
`LOGICPROOF_LANG` set to any other value stops the command with exit code 2 and says what to
change.

Examples:

```
$ logicproof --lang de inventory --bogus
logicproof inventory: unbekannte Option: --bogus
Die Aufrufsyntax zeigt `logicproof inventory --help`.

$ LOGICPROOF_LANG=en logicproof cache stats
cache folder /home/eng/.cache/logicproof
no cache here yet (nothing stored)
```

## What never changes with the language

`--json` output, SARIF, change records, approvals, audit logs and checkpoints, release packs,
bundle manifests, every hash and every exit code are byte-for-byte the same in English and
German. Scripts should read these, not the messages.

## What stays English

- The text output of the analyses (`diff`, `impact`, `slice`, `safety`, `rules check`,
  `ir --dump`, `inventory`): it quotes analysis results. For a German review document use
  `logicproof report --lang de` (see [reports.md](reports.md)).
- The check lists of `verify`, `verify-pack`, `verify-bundle` and `audit verify`, including
  the `Result:` line, so that scripts and runbooks can search them.
- The log lines of `lp-server serve` and the `verify-store: ok` / `FAILED` lines.
- Values written into files, such as `approved` or `affected`.

## Report and drawing language

`logicproof report` and `logicproof render` take the language of the document from `--lang`
on the command line only. `LOGICPROOF_LANG` and the locale change their messages, not the
file they write, so the same command line gives the same report on every machine.
