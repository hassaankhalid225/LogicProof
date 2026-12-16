# lp-i18n design notes

`lp-i18n` turns language-neutral messages (a Fluent id and its arguments) into English or
German text for reports, `logicproof render`, the `logicproof` and `lp-server` command-line
messages (ADR-0048) and API error texts. It reads the same
`locales/{en,de}/*.ftl` files as the web app (ADR-0017). Decisions are I18N-xx; ADR-0035
records the report and rendering decisions that depend on this crate.

## Public API

```rust
pub enum Lang { En, De }                       // ALL, as_str(), parse("en"|"de")
pub enum Arg { Str(String), Int(i64) }
pub struct Msg { id: String, args: BTreeMap<String, Arg> }   // new(), with(), to_value()
pub static SOURCES: &[Source];                 // embedded .ftl files
pub struct Catalog;                            // load(), from_sources(), format(), text(), fmt(),
                                               // has(), ids(), problems()
pub fn catalog() -> Result<&'static Catalog, I18nError>;    // loaded once
pub fn format_int(Lang, i64) -> String;        // 1,234 / 1.234
pub fn message_ids(&str) -> Vec<String>;
pub mod select {                               // language choice of a command line (I18N-06)
    pub fn choose(Option<&str>, &dyn Fn(&str) -> Option<String>) -> Result<Choice, ChoiceError>;
    pub fn fallback(&dyn Fn(&str) -> Option<String>) -> Lang;
    pub fn lang_of_locale(&str) -> Option<Lang>;
}
```

## Decisions

**I18N-01 One set of message files.** The Fluent files in `locales/` are the only place for
user-visible text. Rust embeds them with `include_str!` at build time (`SOURCES`). The web app
imports the same files through Vite. A test (`every_ftl_file_is_embedded_and_current`) fails
when a file exists on disk but is not embedded, so a new `.ftl` file needs one line in
`SOURCES` per language. Message ids must be unique across all files of one language.
Loading a file with a syntax error or a duplicate id is an `I18nError` that names the file.
The tests catch this; at run time the error is reported and nothing is rendered.

**I18N-02 Results carry codes, not sentences.** Analysis results and records keep message ids
and parameters (`Msg`, canonical form `{"id", "args"}`). Text is made only when a report or
screen is rendered, and that happens after every analysis hash has been computed. A language
choice or a translation fix therefore never changes an analysis output hash.
`lp-report`'s `language_never_changes_an_analysis_hash` test proves it for reports (RP-04).

**I18N-03 Formatting does not depend on the host.** The crate reads no environment, locale,
clock or file at run time. The rules:

- Bundles are built with `set_use_isolating(false)`. Both languages are left-to-right, and the
  hidden U+2068/U+2069 marks would otherwise end up in copied identifiers. The web app does
  the same.
- Integer arguments reach Fluent as plain numbers. Plural selection (`[one]` / `*[other]`)
  uses the CLDR rules that are compiled into `intl_pluralrules`, not the host's rules.
- `format_int` gives a fixed digit grouping when a page wants one. It uses `,` for English
  and `.` for German.
- Dates are ISO 8601 strings supplied by the caller.

The property test `formatting_is_a_pure_function` checks that equal inputs give equal text.

**I18N-04 Fallback is visible, and tests forbid it.** A message missing in German falls back
to English. A message missing everywhere is shown as `[id]`. Two tests forbid both cases for
shipped files: `catalogue_loads_with_the_same_ids_in_every_language`, and lp-report's
`every_report_message_exists_in_both_languages`. A missing argument shows Fluent's own
placeholder. `Catalog::problems` lists missing messages and arguments for tests.

**I18N-05 Wording lint (FR-070).** `report_and_render_files_use_decision_support_wording`
rejects these terms in `render.ftl` and `report.ftl`: certif\*, guarantee\*, ensur\*,
compliant/compliance, zertifizi\*, garantier\*, gewährleist\*, konform\*, "stellt sicher" and
"beweist". The only exceptions are the PRD §8.3 H disclaimer (`report-disclaimer`) and the
section H text (`report-h-text`); both say what LogicProof does *not* do. `web.ftl` is owned
by the web app and its own review. Quoted regulation text lives in `lp-report` (RP-07), not
in Fluent files.

**I18N-06 Language of a command line (ADR-0048).** `select::choose` applies a fixed order:
the command-line option, then `LOGICPROOF_LANG`, then the first set and non-empty of `LC_ALL`,
`LC_MESSAGES`, `LANG` (POSIX §8.2 precedence), then English. Its language part decides
(`de_DE.UTF-8` → German; `C`, `POSIX` and other languages → English). An invalid option or
`LOGICPROOF_LANG` is an error, never ignored; `fallback` gives the language to report it in.
The crate still reads no environment: callers pass a lookup function. The CLI files
(`cli.ftl`, `cli-help.ftl`, `server.ftl`) are also checked for the whole words safe, proves,
guarantees, compliant, sicher, garantiert and konform (`command_line_files_avoid_claims`).

## Dependencies

- `fluent-bundle` 0.16 (Apache-2.0 OR MIT) and `unic-langid` 0.9 (Apache-2.0 OR MIT).
- Their transitive dependencies (`intl_pluralrules`, `intl-memoizer`, `fluent-syntax`,
  `self_cell`, `smallvec`, `tinystr`, …) pass `just deny`.
- No `fluent-langneg` or `sys-locale`: language negotiation is the caller's choice of `Lang`,
  never the host's.

## Tests

`src/tests.rs`: 10 unit tests and 2 property tests; `src/select.rs`: 7 unit tests. They cover embedding, the same ids in
both languages, formatting without arguments, arguments and fallback, the wording lint, the
`Msg` canonical form, digit grouping, error reporting for a broken source, and purity.

## Open points

- Only `en` and `de`. A third language needs a `Lang` variant and its files. Region tags such
  as `de-AT` are refused on purpose, so that a record's language has exactly two spellings.
- CLI and operator-command messages are Fluent messages (ADR-0048). API error texts and the
  analysis text output of the CLI are still English strings in code.
