#!/usr/bin/env python3
"""Export the German UI/CLI/report texts into a review workbook (CSV for German Excel).

Usage (from the repository root):
    python3 -I tools/i18n-review/export.py --out docs/founder/german-review/german-review.csv
    python3 -I tools/i18n-review/export.py --check docs/founder/german-review/german-review.csv

One row per message id in locales/de/*.ftl (plus any id that exists only in English), with
the English source, the German draft, the file, the comment above the message, a short hash
of the German draft (used on re-import to spot texts that changed since the export) and three
empty columns for the reviewer: verdict, comment, proposed_german.

The file is UTF-8 with a byte-order mark and semicolons, which German Excel opens directly.
Output is deterministic: same locales, same bytes (no date, no host data).
Standard library only; no network. Never writes to locales/.
"""
import argparse
import csv
import io
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import ftl_review  # noqa: E402

MISSING_EN = ftl_review.MISSING_EN
MISSING_DE = ftl_review.MISSING_DE


def build_rows(locales):
    de = ftl_review.load_dir(pathlib.Path(locales) / "de")
    en = ftl_review.load_dir(pathlib.Path(locales) / "en")
    rows = []
    for file_name in sorted(set(de) | set(en)):
        de_entries = de.get(file_name, [])
        en_by_id = {e.id: e for e in en.get(file_name, [])}
        seen = set()
        for e in de_entries:
            seen.add(e.id)
            src = en_by_id.get(e.id)
            rows.append(
                {
                    "file": file_name,
                    "message_id": e.id,
                    "section": e.section,
                    "english_source": src.text if src else MISSING_EN,
                    "german_draft": e.text,
                    "translator_note": e.note,
                    "german_draft_sha256": ftl_review.text_hash(e.text),
                    "verdict": "",
                    "comment": "",
                    "proposed_german": "",
                }
            )
        for e in en.get(file_name, []):
            if e.id in seen:
                continue
            rows.append(
                {
                    "file": file_name,
                    "message_id": e.id,
                    "section": e.section,
                    "english_source": e.text,
                    "german_draft": MISSING_DE,
                    "translator_note": "",
                    "german_draft_sha256": ftl_review.text_hash(""),
                    "verdict": "",
                    "comment": "",
                    "proposed_german": "",
                }
            )
    return rows


def render_csv(rows):
    buf = io.StringIO()
    w = csv.DictWriter(
        buf,
        fieldnames=ftl_review.COLUMNS,
        delimiter=";",
        quoting=csv.QUOTE_ALL,
        lineterminator="\r\n",
    )
    w.writeheader()
    for r in rows:
        w.writerow(r)
    return "\ufeff" + buf.getvalue()


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("--locales", default=str(ftl_review.default_locales()),
                   help="folder with en/ and de/ (default: the repository's locales/)")
    g = p.add_mutually_exclusive_group(required=True)
    g.add_argument("--out", help="CSV file to write (an existing file is replaced)")
    g.add_argument("--check", metavar="CSV",
                   help="exit 1 if this CSV differs from a fresh export (nothing is written)")
    a = p.parse_args(argv)

    if not (pathlib.Path(a.locales) / "de").is_dir():
        print(f"error: no de/ folder under {a.locales}", file=sys.stderr)
        return 2
    rows = build_rows(a.locales)
    data = render_csv(rows).encode("utf-8")
    if a.check:
        path = pathlib.Path(a.check)
        if not path.is_file() or path.read_bytes() != data:
            print(f"{a.check} is out of date: run export.py --out {a.check}", file=sys.stderr)
            return 1
        print(f"{a.check} is up to date ({len(rows)} rows)")
        return 0
    out = pathlib.Path(a.out)
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_bytes(data)
    files = len({r["file"] for r in rows})
    print(f"wrote {out}: {len(rows)} rows from {files} files")
    return 0


if __name__ == "__main__":
    sys.exit(main())
