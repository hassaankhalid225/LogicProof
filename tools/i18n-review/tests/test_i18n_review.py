"""Tests for tools/i18n-review (export.py, import_review.py, ftl_review.py). No network.

Run: python3 -I -m unittest discover -s tools/i18n-review/tests -v
The Fluent texts below are SYNTHETIC, written for these tests.
"""
import csv
import importlib.util
import io
import pathlib
import subprocess
import sys
import tempfile
import unittest

HERE = pathlib.Path(__file__).resolve().parents[1]
REPO = HERE.parents[1]
EXPORT = HERE / "export.py"
IMPORT = HERE / "import_review.py"


def load(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    mod = importlib.util.module_from_spec(spec)
    sys.path.insert(0, str(HERE))
    try:
        spec.loader.exec_module(mod)
    finally:
        sys.path.remove(str(HERE))
    return mod


ftl = load("ftl_review")

EN_WEB = """\
### Resource comment, not shown.

## Frame

app-name = LogicProof
# Shown on every page.
greeting = Hello { $name }
multi =
    First line
    second line

    after a blank line
choice = { $n ->
    [one] one finding
   *[other] { $n } findings
}
button = Save
    .title = Save the settings
"""

DE_WEB = """\
### Ressourcenkommentar.

## Rahmen

app-name = LogicProof
# UX-Q11: Prüfung ausstehend.
greeting = Hallo { $name }
multi =
    Erste Zeile
    zweite Zeile

    nach einer Leerzeile
choice = { $n ->
    [one] ein Befund
   *[other] { $n } Befunde
}
button = Speichern
    .title = Einstellungen speichern
de-only = Nur deutsch
"""

EN_CLI = """\
cli-x = --lang needs a value
en-only = English only
"""

DE_CLI = """\
cli-x = --lang braucht einen Wert
"""


def make_locales(root):
    for lang, files in (("en", {"web.ftl": EN_WEB, "cli.ftl": EN_CLI}),
                        ("de", {"web.ftl": DE_WEB, "cli.ftl": DE_CLI})):
        d = root / lang
        d.mkdir(parents=True)
        for name, text in files.items():
            (d / name).write_text(text, encoding="utf-8")


def run(script, *args):
    return subprocess.run([sys.executable, "-I", str(script), *args],
                          capture_output=True, text=True, encoding="utf-8")


def read_csv(path, delim=";"):
    return list(csv.DictReader(io.StringIO(path.read_text(encoding="utf-8-sig"), newline=""),
                               delimiter=delim))


def write_csv(path, rows, delim=";", bom=True, crlf_cells=False):
    buf = io.StringIO()
    w = csv.DictWriter(buf, fieldnames=list(rows[0].keys()), delimiter=delim,
                       lineterminator="\r\n")
    w.writeheader()
    for r in rows:
        if crlf_cells:
            r = {k: v.replace("\n", "\r\n") for k, v in r.items()}
        w.writerow(r)
    path.write_text(("\ufeff" if bom else "") + buf.getvalue(), encoding="utf-8", newline="")


class ParserTest(unittest.TestCase):
    def test_messages_attributes_sections_and_notes(self):
        entries = {e.id: e for e in ftl.parse_ftl(DE_WEB, "web.ftl")}
        self.assertEqual(
            list(entries),
            ["app-name", "greeting", "multi", "choice", "button", "button.title", "de-only"])
        self.assertEqual(entries["greeting"].text, "Hallo { $name }")
        self.assertEqual(entries["greeting"].note, "UX-Q11: Prüfung ausstehend.")
        self.assertEqual(entries["greeting"].section, "Rahmen")
        self.assertEqual(entries["app-name"].note, "")
        self.assertEqual(entries["multi"].text,
                         "Erste Zeile\nzweite Zeile\n\nnach einer Leerzeile")
        self.assertIn("*[other] { $n } Befunde", entries["choice"].text)
        self.assertEqual(entries["button"].text, "Speichern")
        self.assertEqual(entries["button.title"].text, "Einstellungen speichern")

    def test_comment_separated_by_blank_line_is_not_a_note(self):
        e = ftl.parse_ftl("# standalone\n\nmsg = x\n", "f.ftl")[0]
        self.assertEqual(e.note, "")

    def test_wording_and_variables(self):
        self.assertEqual(ftl.wording_problems("Das ist sicher."), ["sicher"])
        self.assertEqual(ftl.wording_problems("Sicherheitsfunktion"), [])
        self.assertIn("garantier", ftl.wording_problems("Wir garantieren es"))
        self.assertEqual(ftl.variables("{ $a } und {$b} { -term }"), ["a", "b"])

    def test_every_repository_message_is_found(self):
        # Cross-check the reader against a plain line count on the real files.
        for path in sorted((REPO / "locales" / "de").glob("*.ftl")):
            text = path.read_text(encoding="utf-8")
            expected = sum(1 for line in text.splitlines()
                           if ftl.ENTRY_RE.match(line)) + sum(
                1 for line in text.splitlines() if ftl.ATTR_RE.match(line))
            self.assertEqual(len(ftl.parse_ftl(text, path.name)), expected, path.name)


class ExportTest(unittest.TestCase):
    def test_export_rows_and_format(self):
        with tempfile.TemporaryDirectory() as d:
            root = pathlib.Path(d)
            make_locales(root / "locales")
            out = root / "out" / "wb.csv"
            r = run(EXPORT, "--locales", str(root / "locales"), "--out", str(out))
            self.assertEqual(r.returncode, 0, r.stderr)
            raw = out.read_bytes()
            self.assertTrue(raw.startswith(b"\xef\xbb\xbf"), "UTF-8 byte-order mark for Excel")
            self.assertIn(b'"file";"message_id";', raw)
            rows = read_csv(out)
            self.assertEqual([c for c in rows[0]], ftl.COLUMNS)
            ids = [(x["file"], x["message_id"]) for x in rows]
            self.assertEqual(ids, [
                ("cli.ftl", "cli-x"), ("cli.ftl", "en-only"),
                ("web.ftl", "app-name"), ("web.ftl", "greeting"), ("web.ftl", "multi"),
                ("web.ftl", "choice"), ("web.ftl", "button"), ("web.ftl", "button.title"),
                ("web.ftl", "de-only")])
            by = {x["message_id"]: x for x in rows}
            self.assertEqual(by["greeting"]["english_source"], "Hello { $name }")
            self.assertEqual(by["multi"]["german_draft"],
                             "Erste Zeile\nzweite Zeile\n\nnach einer Leerzeile")
            self.assertEqual(by["en-only"]["german_draft"], ftl.MISSING_DE)
            self.assertEqual(by["de-only"]["english_source"], ftl.MISSING_EN)
            self.assertEqual(by["greeting"]["german_draft_sha256"],
                             ftl.text_hash("Hallo { $name }"))
            for x in rows:
                self.assertEqual((x["verdict"], x["comment"], x["proposed_german"]), ("", "", ""))

    def test_deterministic_and_check(self):
        with tempfile.TemporaryDirectory() as d:
            root = pathlib.Path(d)
            make_locales(root / "locales")
            a, b = root / "a.csv", root / "b.csv"
            run(EXPORT, "--locales", str(root / "locales"), "--out", str(a))
            run(EXPORT, "--locales", str(root / "locales"), "--out", str(b))
            self.assertEqual(a.read_bytes(), b.read_bytes())
            ok = run(EXPORT, "--locales", str(root / "locales"), "--check", str(a))
            self.assertEqual(ok.returncode, 0, ok.stderr)
            (root / "locales" / "de" / "cli.ftl").write_text("cli-x = geändert\n",
                                                             encoding="utf-8")
            stale = run(EXPORT, "--locales", str(root / "locales"), "--check", str(a))
            self.assertEqual(stale.returncode, 1)
            self.assertIn("out of date", stale.stderr)

    def test_missing_de_folder(self):
        with tempfile.TemporaryDirectory() as d:
            r = run(EXPORT, "--locales", d, "--out", str(pathlib.Path(d) / "x.csv"))
            self.assertEqual(r.returncode, 2)

    def test_repository_export_covers_every_german_message(self):
        with tempfile.TemporaryDirectory() as d:
            out = pathlib.Path(d) / "wb.csv"
            r = run(EXPORT, "--out", str(out))
            self.assertEqual(r.returncode, 0, r.stderr)
            rows = read_csv(out)
            de = ftl.load_dir(REPO / "locales" / "de")
            want = {(f, e.id) for f, es in de.items() for e in es}
            self.assertEqual({(x["file"], x["message_id"]) for x in rows} >= want, True)


class ImportTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.root = pathlib.Path(self.tmp.name)
        self.locales = self.root / "locales"
        make_locales(self.locales)
        self.wb = self.root / "wb.csv"
        r = run(EXPORT, "--locales", str(self.locales), "--out", str(self.wb))
        self.assertEqual(r.returncode, 0, r.stderr)
        self.rows = read_csv(self.wb)

    def tearDown(self):
        self.tmp.cleanup()

    def row(self, mid):
        return next(x for x in self.rows if x["message_id"] == mid)

    def report(self, path=None):
        r = run(IMPORT, str(path or self.wb), "--locales", str(self.locales))
        self.assertEqual(r.returncode, 0, r.stderr)
        return r.stdout

    def test_untouched_workbook_has_nothing_to_report(self):
        out = self.report()
        self.assertIn("| 9 | 0 | 0 | 0 | 0 | 0 |", out)
        self.assertIn("## Proposed changes (0)", out)

    def test_proposals_checks_and_no_writes(self):
        before = {p: p.read_bytes() for p in self.locales.rglob("*.ftl")}
        self.row("greeting").update(verdict="Ändern", proposed_german="Guten Tag",
                                    comment="Zu salopp")
        self.row("app-name").update(verdict="ok")
        self.row("button").update(verdict="change", proposed_german="Das ist sicher")
        self.row("multi").update(verdict="frage", comment="Was ist gemeint?")
        self.row("cli-x").update(comment="Passt | gut")
        self.row("choice").update(verdict="change",
                                  proposed_german="{ $n ->\n[one] ein Befund\n*[other] { $n } Befunde\n}")
        write_csv(self.wb, self.rows)
        out = self.report()
        self.assertIn("| 9 | 1 | 3 | 1 | 1 |", out)
        self.assertIn("placeholder(s) missing in the proposal: { $name }", out)
        self.assertIn("wording the lp-i18n tests refuse (FR-070): sicher", out)
        self.assertIn("select expression (->)", out)
        self.assertIn("a continuation line starts with [ * or .", out)
        self.assertIn("Passt \\| gut", out)
        self.assertIn("## Questions (no proposed text) (1)", out)
        after = {p: p.read_bytes() for p in self.locales.rglob("*.ftl")}
        self.assertEqual(before, after, "the import must never change locales/")

    def test_draft_changed_since_export_and_removed_message(self):
        self.row("greeting").update(verdict="change", proposed_german="Hallo, { $name }")
        self.row("de-only").update(comment="Fehlt im Englischen")
        write_csv(self.wb, self.rows)
        (self.locales / "de" / "web.ftl").write_text(
            DE_WEB.replace("Hallo { $name }", "Servus { $name }").replace(
                "de-only = Nur deutsch\n", ""), encoding="utf-8")
        out = self.report()
        self.assertIn("German draft changed since the export", out)
        self.assertIn("message removed from locales/ since the export", out)

    def test_spreadsheet_changed_cell_and_unknown_verdict(self):
        self.row("cli-x").update(german_draft="#NAME?", verdict="vielleicht")
        write_csv(self.wb, self.rows)
        out = self.report()
        self.assertIn("spreadsheet changed the german_draft cell", out)
        self.assertIn("unknown verdict 'vielleicht'", out)

    def test_comma_delimited_crlf_without_bom(self):
        self.row("multi").update(verdict="change",
                                 proposed_german="Erste Zeile\nzweite Zeile\n\nnach einer Leerzeile!")
        other = self.root / "libre.csv"
        write_csv(other, self.rows, delim=",", bom=False, crlf_cells=True)
        out = self.report(other)
        self.assertIn("## Proposed changes (1)", out)
        self.assertNotIn("spreadsheet changed", out)
        self.assertNotIn("changed since the export", out)

    def test_bad_inputs(self):
        bad = self.root / "bad.csv"
        bad.write_text("a;b\n1;2\n", encoding="utf-8")
        r = run(IMPORT, str(bad), "--locales", str(self.locales))
        self.assertEqual(r.returncode, 2)
        self.assertIn("missing column(s)", r.stderr)
        latin = self.root / "latin.csv"
        latin.write_bytes("file;message_id\nä;ö\n".encode("latin-1"))
        r = run(IMPORT, str(latin), "--locales", str(self.locales))
        self.assertEqual(r.returncode, 2)
        self.assertIn("CSV UTF-8", r.stderr)

    def test_report_file_is_deterministic(self):
        self.row("greeting").update(verdict="change", proposed_german="Guten Tag { $name }")
        write_csv(self.wb, self.rows)
        a, b = self.root / "r1.md", self.root / "r2.md"
        for p in (a, b):
            r = run(IMPORT, str(self.wb), "--locales", str(self.locales), "--out", str(p))
            self.assertEqual(r.returncode, 0, r.stderr)
        self.assertEqual(a.read_bytes(), b.read_bytes())


if __name__ == "__main__":
    unittest.main()
