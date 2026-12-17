"""Shared helpers for the German review workbook (docs/founder/german-review/).

Standard library only. Reads Fluent (.ftl) files line by line; this is a reader for review
purposes, not a full Fluent parser: it finds messages, terms and attributes, their text, the
comment directly above them and the current "## " group heading. The text it shows is the
source text with the common indentation of continuation lines removed (as Fluent does), so a
reviewer sees what the file says, including placeables such as { $n } and select expressions.

Nothing here writes to locales/: the export writes a CSV, the import writes a report.
"""
import hashlib
import pathlib
import re
import textwrap

ENTRY_RE = re.compile(r"^(-?[A-Za-z][A-Za-z0-9_-]*)[ ]*=[ ]?(.*)$")
ATTR_RE = re.compile(r"^[ ]+\.([A-Za-z][A-Za-z0-9_-]*)[ ]*=[ ]?(.*)$")
VAR_RE = re.compile(r"\{\s*\$([A-Za-z][A-Za-z0-9_-]*)")
TERM_REF_RE = re.compile(r"\{\s*(-[A-Za-z][A-Za-z0-9_-]*)")

# Columns of the workbook, in order. The first block is filled by the export; the reviewer
# fills the last three. Keep in sync with docs/founder/german-review/README.md.
COLUMNS = [
    "file",
    "message_id",
    "section",
    "english_source",
    "german_draft",
    "translator_note",
    "german_draft_sha256",
    "verdict",
    "comment",
    "proposed_german",
]
REVIEWER_COLUMNS = ("verdict", "comment", "proposed_german")
MISSING_EN = "(missing in locales/en)"
MISSING_DE = "(missing in locales/de)"

# Verdict words accepted on import (case-insensitive), English or German.
VERDICTS = {
    "": "",
    "ok": "ok",
    "change": "change",
    "ändern": "change",
    "aendern": "change",
    "änderung": "change",
    "question": "question",
    "frage": "question",
}

# Wording the lp-i18n tests refuse in user-facing text (crates/lp-i18n/src/tests.rs,
# FR-070, ADR-0048). The import only warns; the Rust tests are the gate.
BANNED_SUBSTRINGS = (
    "zertifizi",
    "garantier",
    "gewährleist",
    "konform",
    "stellt sicher",
    "beweist",
)
BANNED_WORDS = ("sicher", "sichere", "sicheren", "garantiert", "konform")


class Entry:
    """One message, term or attribute of a Fluent file."""

    __slots__ = ("file", "id", "lines", "section", "note")

    def __init__(self, file, ident, section, note):
        self.file = file
        self.id = ident
        self.lines = []
        self.section = section
        self.note = note

    @property
    def text(self):
        if not self.lines:
            return ""
        first, rest = self.lines[0], self.lines[1:]
        while rest and not rest[-1].strip():
            rest.pop()
        block = textwrap.dedent("\n".join(rest)) if rest else ""
        if first.strip() and block:
            return first.rstrip() + "\n" + block
        if first.strip():
            return first.rstrip()
        return block.strip("\n")


def parse_ftl(text, file_name):
    """Return the entries of one .ftl file in file order."""
    entries = []
    section = ""
    pending_note = []
    current = None  # the Entry receiving continuation lines
    parent = None  # the message an attribute belongs to
    blank_run = []

    for raw in text.splitlines():
        line = raw.rstrip("\r")
        if current is not None:
            if not line.strip():
                blank_run.append("")
                continue
            if line[0] == " ":
                m = ATTR_RE.match(line)
                if m:
                    blank_run = []
                    current = Entry(file_name, f"{parent.id}.{m.group(1)}", section, "")
                    current.lines.append(m.group(2))
                    entries.append(current)
                    continue
                current.lines.extend(blank_run)
                blank_run = []
                current.lines.append(line)
                continue
            current = None
            parent = None
            blank_run = []
        if not line.strip():
            pending_note = []
            continue
        if line.startswith("###"):
            pending_note = []
            continue
        if line.startswith("##"):
            section = line[2:].strip()
            pending_note = []
            continue
        if line.startswith("#"):
            pending_note.append(line[1:].strip())
            continue
        m = ENTRY_RE.match(line)
        if m:
            current = Entry(file_name, m.group(1), section, " ".join(pending_note))
            current.lines.append(m.group(2))
            entries.append(current)
            parent = current
            pending_note = []
            continue
        # Anything else at column 0 is not something a reviewer needs; skip it.
        pending_note = []
    # A message whose value is only attributes has an empty first line and no block.
    return entries


def load_dir(folder):
    """Map file name -> list of entries for every *.ftl in folder (sorted by name)."""
    out = {}
    for path in sorted(pathlib.Path(folder).glob("*.ftl")):
        out[path.name] = parse_ftl(path.read_text(encoding="utf-8"), path.name)
    return out


def text_hash(text):
    """Short, Excel-safe fingerprint of a German draft (prefix keeps it a text cell)."""
    return "sha256:" + hashlib.sha256(text.encode("utf-8")).hexdigest()[:16]


def variables(text):
    return sorted(set(VAR_RE.findall(text)))


def term_refs(text):
    return sorted(set(TERM_REF_RE.findall(text)))


def wording_problems(text):
    lower = text.lower()
    found = [b for b in BANNED_SUBSTRINGS if b in lower]
    words = set(w for w in re.split(r"[^\w]+", lower) if w)
    found += [b for b in BANNED_WORDS if b in words and b not in found]
    return found


def default_locales():
    return pathlib.Path(__file__).resolve().parents[2] / "locales"
