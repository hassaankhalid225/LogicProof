#!/usr/bin/env python3
"""Turn a reviewed German workbook (CSV) into a Markdown report. Applies nothing.

Usage (from the repository root):
    python3 -I tools/i18n-review/import_review.py reviewed.csv --out target/german-review-report.md

Reads the CSV written by export.py after a reviewer filled in verdict / comment /
proposed_german (semicolon, comma or tab separated; UTF-8 with or without byte-order mark,
as German Excel and LibreOffice save it). Compares every reviewed row with the CURRENT
locales/ and reports, per row:

- the proposal next to the current German text and the English source;
- "draft changed since export": the German text in locales/ is no longer the one reviewed;
- "spreadsheet changed the draft cell": the german_draft cell no longer matches its hash
  (for example Excel turned a text that starts with "--" into a formula);
- "message removed": the id is no longer in locales/;
- placeholder differences ({ $name } present in one text but not the other);
- select expressions (->) and lines starting with [ * . that need care in Fluent;
- wording the lp-i18n tests refuse (FR-070).

A person then edits locales/de/*.ftl by hand (or asks an engineer to), runs `just ci`, and
commits. Exit code: 0 report written, 2 unreadable input. Standard library only.
"""
import argparse
import csv
import io
import pathlib
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import ftl_review  # noqa: E402

REQUIRED = ("file", "message_id", "german_draft_sha256", "verdict", "comment", "proposed_german")


class InputError(Exception):
    pass


def read_rows(path):
    raw = pathlib.Path(path).read_bytes()
    try:
        text = raw.decode("utf-8-sig")
    except UnicodeDecodeError as e:
        raise InputError(
            f"{path} is not UTF-8 ({e}). In Excel use 'Save as' > 'CSV UTF-8'."
        ) from None
    header = text.split("\n", 1)[0]
    counts = {d: header.count(d) for d in (";", ",", "\t")}
    delim = max(counts, key=lambda d: counts[d])
    if counts[delim] == 0:
        raise InputError(f"{path}: no ';', ',' or tab in the first line; not a CSV workbook")
    reader = csv.DictReader(io.StringIO(text, newline=""), delimiter=delim)
    fields = [f.strip() for f in (reader.fieldnames or [])]
    missing = [c for c in REQUIRED if c not in fields]
    if missing:
        raise InputError(f"{path}: missing column(s): {', '.join(missing)}")
    rows = []
    for n, r in enumerate(reader, start=2):
        r = {(k or "").strip(): (v or "") for k, v in r.items()}
        r["_line"] = n
        rows.append(r)
    return rows


def norm(text):
    """Spreadsheets save line breaks as CRLF or LF; compare and show with LF."""
    return text.replace("\r\n", "\n").replace("\r", "\n")


def check_row(r, current):
    """Return (kind, notes) for one reviewed row; kind is None if the row has no input."""
    verdict_raw = r.get("verdict", "").strip()
    verdict = ftl_review.VERDICTS.get(verdict_raw.lower())
    comment = norm(r.get("comment", "")).strip()
    proposed = norm(r.get("proposed_german", "")).strip("\n")
    notes = []
    if verdict is None:
        notes.append(f"unknown verdict '{verdict_raw}' (use ok, change or question)")
        verdict = "question"
    if not (verdict or comment or proposed.strip()):
        return None, notes
    if verdict == "ok" and not (comment or proposed.strip()):
        return "ok", notes

    key = (r["file"].strip(), r["message_id"].strip())
    entry = current.get(key)
    sheet_draft = r.get("german_draft")
    if sheet_draft not in (None, "", ftl_review.MISSING_DE) and \
            ftl_review.text_hash(norm(sheet_draft)) != r["german_draft_sha256"].strip():
        notes.append("spreadsheet changed the german_draft cell; read the current text below")
    if entry is None:
        notes.append("message removed from locales/ since the export")
        cur = ""
    else:
        cur = entry.text
        if ftl_review.text_hash(cur) != r["german_draft_sha256"].strip():
            notes.append("German draft changed since the export; check the proposal still fits")
    if proposed.strip():
        if proposed == cur:
            notes.append("proposal equals the current text (nothing to change)")
        miss = sorted(set(ftl_review.variables(cur)) - set(ftl_review.variables(proposed)))
        extra = sorted(set(ftl_review.variables(proposed)) - set(ftl_review.variables(cur)))
        if miss:
            notes.append("placeholder(s) missing in the proposal: "
                         + ", ".join("{ $" + v + " }" for v in miss))
        if extra:
            notes.append("placeholder(s) not in the current text: "
                         + ", ".join("{ $" + v + " }" for v in extra))
        if "->" in cur or "->" in proposed:
            notes.append("select expression (->): keep the Fluent structure when applying")
        if any(line.lstrip()[:1] in ("[", "*", ".") for line in proposed.split("\n")[1:]):
            notes.append("a continuation line starts with [ * or . (Fluent syntax); escape it")
        if proposed.count("{") != proposed.count("}"):
            notes.append("unbalanced { } in the proposal")
        bad = ftl_review.wording_problems(proposed)
        if bad:
            notes.append("wording the lp-i18n tests refuse (FR-070): " + ", ".join(bad))
    kind = "proposal" if proposed.strip() else ("question" if verdict == "question" else "comment")
    return kind, notes


def cell(text):
    text = norm(text).strip("\n")
    if not text:
        return ""
    return text.replace("|", "\\|").replace("\n", "<br>")


def build_report(rows, locales, source_name):
    de = ftl_review.load_dir(pathlib.Path(locales) / "de")
    en = ftl_review.load_dir(pathlib.Path(locales) / "en")
    current = {(f, e.id): e for f, es in de.items() for e in es}
    english = {(f, e.id): e for f, es in en.items() for e in es}

    groups = {"proposal": [], "question": [], "comment": []}
    ok = 0
    warned = 0
    for r in rows:
        kind, notes = check_row(r, current)
        if kind is None:
            continue
        if kind == "ok":
            ok += 1
            continue
        if notes:
            warned += 1
        groups[kind].append((r, notes))

    def sort_key(item):
        r = item[0]
        return (r["file"].strip(), r["message_id"].strip(), r["_line"])

    out = []
    out.append("# German review: report of reviewed proposals")
    out.append("")
    out.append(f"Source workbook: `{source_name}`. Compared with the current `locales/`.")
    out.append("Nothing was applied. A person edits `locales/de/*.ftl` by hand, runs `just ci` and")
    out.append("commits; see `docs/founder/german-review/README.md`.")
    out.append("")
    out.append("| Rows read | Marked ok | Proposals | Questions | Comments only | Rows with notes |")
    out.append("|---|---|---|---|---|---|")
    out.append(f"| {len(rows)} | {ok} | {len(groups['proposal'])} | {len(groups['question'])} "
               f"| {len(groups['comment'])} | {warned} |")
    titles = {
        "proposal": "Proposed changes",
        "question": "Questions (no proposed text)",
        "comment": "Comments (no proposed text)",
    }
    for kind in ("proposal", "question", "comment"):
        items = sorted(groups[kind], key=sort_key)
        out.append("")
        out.append(f"## {titles[kind]} ({len(items)})")
        out.append("")
        if not items:
            out.append("None.")
            continue
        if kind == "proposal":
            out.append("| File | Message id | English | Current German | Proposed German | Comment | Notes |")
            out.append("|---|---|---|---|---|---|---|")
        else:
            out.append("| File | Message id | English | Current German | Comment | Notes |")
            out.append("|---|---|---|---|---|---|")
        for r, notes in items:
            key = (r["file"].strip(), r["message_id"].strip())
            cur = current[key].text if key in current else "(removed)"
            src = english[key].text if key in english else ""
            cols = [f"`{key[0]}`", f"`{key[1]}`", cell(src), cell(cur)]
            if kind == "proposal":
                cols.append(cell(r.get("proposed_german", "")))
            cols.append(cell(r.get("comment", "")))
            cols.append(cell("\n".join(notes)))
            out.append("| " + " | ".join(cols) + " |")
    out.append("")
    return "\n".join(out)


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    p.add_argument("workbook", help="reviewed CSV")
    p.add_argument("--locales", default=str(ftl_review.default_locales()),
                   help="folder with en/ and de/ (default: the repository's locales/)")
    p.add_argument("--out", help="Markdown report to write (default: print)")
    a = p.parse_args(argv)
    try:
        rows = read_rows(a.workbook)
    except (InputError, OSError) as e:
        print(f"error: {e}", file=sys.stderr)
        return 2
    report = build_report(rows, a.locales, pathlib.Path(a.workbook).name)
    if a.out:
        out = pathlib.Path(a.out)
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_text(report, encoding="utf-8")
        print(f"wrote {out}")
    else:
        sys.stdout.write(report)
    return 0


if __name__ == "__main__":
    sys.exit(main())
