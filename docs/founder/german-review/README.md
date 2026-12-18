# German review workbook

**What it is for:** every German text LogicProof shows (web app, reports, release evidence
packs, traceability graph, command line, server messages) is a draft written by engineers who
are not native German safety engineers. The files say so ("ENTWURF",
"Arbeitsübersetzung … Prüfung … ausstehend"). A German pilot site will read these texts next
to its acceptance documents, so the review is a pilot condition: ADR-0027, **ADR-0030
condition 5**, and the open terminology questions **UX-Q08** and **UX-Q11**
(`docs/product/DESIGN_SYSTEM.md` §13).

**Who:** a native German speaker who works in machine functional safety (for example a
safety engineer who has done acceptance of safety-program changes with TIA Portal or
Studio 5000). A professional translator without safety background is not enough for the
terminology questions.

**Time (ESTIMATE):** 1–2 working days for all 1,796 texts. If time is short, do them in the
priority order below; the first group alone is about 3–4 hours.

| Priority | Files (column `file`) | Texts | Where they appear |
|---|---|---|---|
| 1 | `web.ftl`, `review.ftl`, `trace.ftl` | 735 + 122 + 101 | Web app: pages, findings, dispositions, approval, graph |
| 2 | `report.ftl`, `release.ftl`, `render.ftl`, `rules.ftl` | 219 + 281 + 52 + 27 | HTML/JSON reports, release evidence packs, LAD/FBD drawings, rule checks; these may end up in a customer's technical file |
| 3 | `cli.ftl`, `cli-help.ftl`, `server.ftl`, `sso.ftl` | 139 + 19 + 26 + 75 | Command line help and messages, operator messages, single sign-on (incl. the server's "too many sign-in attempts" page, `server-page-*`) |

`cli-help.ftl` has only 19 rows, but each row is a whole help page.

## Files

- `german-review.csv`: the workbook. One row per message. UTF-8 with byte-order mark,
  semicolon-separated, for German Excel. **Regenerate it right before sending** (other work
  may have changed texts): `just german-review-export` (or
  `python3 -I tools/i18n-review/export.py --out docs/founder/german-review/german-review.csv`).
  `--check <file>` tells you whether a copy is still current.
- This README: send it with the CSV.

## For the founder: steps

1. Regenerate the CSV (command above) and commit it if it changed.
2. Send the reviewer the CSV, this README and, for context, `docs/product/DESIGN_SYSTEM.md`
   §9 (glossary) and the demo at https://logicproof-demo.vercel.app (switch to Deutsch in
   the header; SYNTHETIC data).
3. Agree how proposals are returned: the same CSV, filled in, saved as **CSV UTF-8**.
4. When it comes back, give the file to the lead. The lead runs
   `just german-review-report <file>` (writes `target/german-review-report.md`), applies the
   accepted texts by hand in `locales/de/*.ftl`, runs `just ci` (wording and key checks),
   and removes the draft markers.

**Send back:** the reviewed CSV, and answers to the questions in "Open terminology questions"
below (in the CSV rows they concern, or in a short separate note).

**Closes:** the German review in ADR-0027 / ADR-0030 condition 5; UX-Q08 and UX-Q11 when
answered; the "German strings stay drafts" note in ADR-0049 Q-4 and ADR-0048.

## For the reviewer: how to open and fill in the workbook

**Open it as text, not by double-click.** Some texts start with `--` (command-line options) or
`{`; Excel may treat such cells as formulas when it opens a CSV directly (UNVERIFIED for
every Excel version; the import step below avoids it). In Excel: **Daten → Aus Text/CSV**,
choose the file, *Dateiursprung* 65001 (UTF-8), *Trennzeichen* Semikolon, then
**Daten transformieren** and set all columns to type **Text** (or choose "Datentypen nicht
erkennen" if offered). In LibreOffice Calc: open the file, character set UTF-8, separator
semicolon, and set all columns to **Text** in the import dialog.

Fill in only the last three columns. Leave the others unchanged; the report uses them to
detect texts that changed after the export.

| Column | Meaning |
|---|---|
| `file` | The message file (`locales/de/<file>`) |
| `message_id` | The text's key. Do not change. `name.attr` is an attribute of a message |
| `section` | The heading of the file section the text is in |
| `english_source` | The English text (the source of truth for meaning) |
| `german_draft` | The current German text |
| `translator_note` | The comment above the text in the file, if any (often a UX-Q or ADR reference) |
| `german_draft_sha256` | A fingerprint of the German draft. Do not change |
| **`verdict`** | `ok`, `ändern` (change) or `frage` (question). English `change`/`question` also work. Empty = not reviewed |
| **`comment`** | Why, in German or English |
| **`proposed_german`** | Your full proposed text (not only the changed word) |

Save as **CSV UTF-8 (durch Trennzeichen getrennt)**. The report accepts semicolon, comma or
tab, with or without byte-order mark.

### Rules for proposed texts

1. **Keep placeholders exactly:** `{ $name }`, `{ $n }`, `{ $id }` and so on stand for values
   filled in at run time. You may move them, not rename or remove them. The report flags a
   missing or extra placeholder.
2. **Plural/select blocks** look like this:
   ```
   { $n ->
       [one] ein Befund
      *[other] { $n } Befunde
   }
   ```
   Change only the words after `[one]` / `*[other]`; keep the brackets, the `*` and the
   braces. If unsure, write the wording in `comment` and leave the rest to the engineer.
3. **Never translate code:** block and tag names, rule ids (`RC-01`, `CL-03`, `SD-19`), file
   formats, command names and options (`--lang`), hashes, JSON field names, `LogicProof`.
4. **Decision support wording (FR-070, POLICIES §6):** LogicProof *markiert*, *schlägt vor*
   and records *Nachweise*. Do not propose "zertifiziert", "garantiert", "gewährleistet",
   "stellt sicher", "beweist", "konform", or "sicher" as a claim about the machine or the
   result (the word *Sicherheitsfunktion* is of course fine). Automated tests refuse these
   words; the report flags them. Quotes of the regulation in reports are the exception and are
   marked as quotes.
5. **One term, one meaning.** Use the glossary terms below consistently; if you change a
   glossary term, say so once in `comment` and we change it everywhere.
6. **Lines that start with `[`, `*` or `.`** inside a multi-line text have a special meaning
   in the file format. Avoid starting a line with them, or mention it in `comment`.

## Terminology decisions already taken (please confirm or challenge)

From `docs/product/DESIGN_SYSTEM.md` §9.2 (glossary) and the lead decisions of 2026-12-16
(ADR-0048, ADR-0049). "WT" in the glossary means working translation, to be checked by you.

| English | German now | Status |
|---|---|---|
| Unknown (verdict) | **Unbekannt** | Lead decision 2026-12-16 (ADR-0049), replacing "Unbestimmt" in the web app, to match the command line and reports. Open as **UX-Q08** |
| Change record | **Änderungsnachweis** | Lead decision 2026-12-16 (ADR-0049), replacing "Änderungsdatensatz" |
| Affected / Not affected | Betroffen / Nicht betroffen | WT |
| Safety function | Sicherheitsfunktion (SF) | From PRD §15 |
| Acceptance (of changes) | Abnahme (von Änderungen) | From PRD §15 (Siemens wording) |
| Impact analysis | Auswirkungsanalyse | PRD (WT there) |
| Freedom from side effects | Rückwirkungsfreiheit | PRD |
| Finding / Rule finding | Befund / Regelbefund | WT |
| Disposition | Bewertung | WT |
| Approver / Approve | Freigebende/r / Freigeben | WT |
| Release (software version) | Release (Softwarestand) | WT; "Freigabe" is kept for approval (UX-Q11) |
| Vendor compare | Herstellervergleich | WT; the Siemens German UI term for the compare editor is `UNVERIFIED` |
| Evidence pack | Nachweispaket | WT |
| Widened (conservative) | Konservativ erweitert | WT |
| Flags / Suggests | Markiert / Schlägt vor | PRD |

The full table (43 terms) is in `DESIGN_SYSTEM.md` §9.2.

## Open terminology questions

Please answer these in the rows named, or in a short note.

1. **UX-Q08: "Unbekannt" for *unknown*.** The verdict means: LogicProof could not decide
   whether the change can reach this safety function (for example a block was unreadable),
   so a person must check it. It never means "not affected". Is "Unbekannt" right, or is
   another word clearer to a safety engineer (e.g. the former "Unbestimmt", or a phrase)?
   Rows: `web.ftl` `verdict-unknown`, `count-unknown`; `report.ftl` and `trace.ftl` rows
   with "Unbekannt".
2. **UX-Q11: "Freigabe" — approval or release?** We use *Freigabe/freigeben* only for the
   reviewer's approval of an impact analysis, and *Release (Softwarestand)* for a software
   version delivered with a machine. Does that match how your company speaks? Note that the
   release pack currently says `pack-k-released-at = Freigegeben am` (`release.ftl`), which
   mixes the two; please propose a text.
3. **UX-Q11: the WT glossary terms** in the table above and in `DESIGN_SYSTEM.md` §9.2,
   especially *Verdrahtungstest* (wiring test), *Abgenommener Referenzstand* (accepted
   baseline), *Vorgefundener Stand* (as-found), *Feldabgleich* (field reconciliation).
4. **"Bewertung" is used for two things:** the verdict of a safety function
   (`web.ftl` `col-verdict = Bewertung`, `review.ftl` `finding-source-verdict = Bewertung
   einer Sicherheitsfunktion`) and a person's disposition of a finding
   (`findings-heading = Befunde und Bewertungen`, glossary "Disposition = Bewertung"). Should
   one of them get another word (for example *Ergebnis* or *Einstufung* for the verdict)?
5. **Disposition names.** The web app offers "Änderung bestätigt", "Nicht relevant",
   "Produktfehler" and, for rule findings, "Akzeptierte Abweichung" (`review.ftl`
   `disp-kind-*`). The glossary still lists older values "Zustimmen / Nicht relevant /
   Analyse erforderlich". Which wording does a German safety engineer expect? (The
   glossary will be updated to whatever you choose.)
6. Optional, **UX-Q07:** if you use a German keyboard, do the shortcuts `?`, `/`, `[`, `]`
   work for you in the web app (they need modifier keys on German layouts)? A short note is
   enough.

Thank you. Every answer goes into the glossary, the texts and the record of the decision.
