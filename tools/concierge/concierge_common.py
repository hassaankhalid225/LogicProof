"""Shared helpers for the LogicProof M0 concierge scripts.

M0 throw-away tooling (ARCHITECTURE.md section 24). Python 3 standard library only.
No network access, no telemetry, no LLM. Readable on purpose: the customer may inspect it.

What lives here:
- hardened file and XML loading (size cap, DOCTYPE/ENTITY refusal, depth and element caps);
- SHA-256 helpers and the output header every script writes;
- deterministic JSON and CSV writers;
- the tag-path notation shared by xref.py, trace.py and impact.py.
"""

import csv
import hashlib
import io
import json
import os
import re
import sys
import xml.etree.ElementTree as ET

TOOL_VERSION = "0.1.0"

# Limits. Every script exposes --max-bytes; the others are fixed here so that the values
# appear in the source the customer reviews.
DEFAULT_MAX_BYTES = 64 * 1024 * 1024  # 64 MiB per input file
DEFAULT_MAX_DEPTH = 256  # XML element nesting depth
DEFAULT_MAX_ELEMENTS = 5_000_000  # XML elements per file
MAX_ATTRIBUTE_CHARS = 1_000_000  # characters in one XML attribute value
_XML_CHUNK = 64 * 1024

DISCLAIMER = (
    "Decision support only. These results flag program elements that may be related to a "
    "safety function or a change, based on a static reading of exported files. They do not "
    "certify, approve or accept anything and do not replace the PLC vendor's acceptance "
    "procedure, the safety printout, the vendor compare or functional tests. A qualified "
    "person decides."
)


class InputRejected(Exception):
    """An input file was refused (too large, DTD/entity found, too deep, malformed...)."""


# --------------------------------------------------------------------------------------
# Hashing and file access
# --------------------------------------------------------------------------------------


def sha256_bytes(data):
    return hashlib.sha256(data).hexdigest()


def sha256_file(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        while True:
            chunk = f.read(1024 * 1024)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def read_limited(path, max_bytes=DEFAULT_MAX_BYTES):
    """Read a whole file, refusing files larger than max_bytes."""
    size = os.path.getsize(path)
    if size > max_bytes:
        raise InputRejected(
            "file is %d bytes, above the limit of %d bytes (--max-bytes)" % (size, max_bytes)
        )
    with open(path, "rb") as f:
        data = f.read(max_bytes + 1)
    if len(data) > max_bytes:
        raise InputRejected("file grew above the size limit while reading")
    return data


def decode_text(data):
    """Decode UTF-8 (with or without BOM). Anything else is refused, not guessed."""
    if data.startswith((b"\xff\xfe", b"\xfe\xff")):
        raise InputRejected("UTF-16/UTF-32 encoded file: not supported by the M0 scripts")
    try:
        return data.decode("utf-8-sig")
    except UnicodeDecodeError as exc:
        raise InputRejected("not valid UTF-8 (%s)" % exc.reason)


def scan_folder(root):
    """Return the regular files below root as sorted POSIX relative paths.

    Symbolic links are not followed (they could point outside the export folder); they are
    returned separately so that callers can report them instead of silently dropping them.
    """
    files, skipped = [], []
    root = os.path.abspath(root)
    for dirpath, dirnames, filenames in os.walk(root, followlinks=False):
        dirnames.sort()
        for d in list(dirnames):
            if os.path.islink(os.path.join(dirpath, d)):
                skipped.append(_rel(root, os.path.join(dirpath, d)))
                dirnames.remove(d)
        for name in sorted(filenames):
            full = os.path.join(dirpath, name)
            rel = _rel(root, full)
            if os.path.islink(full) or not os.path.isfile(full):
                skipped.append(rel)
            else:
                files.append(rel)
    return sorted(files), sorted(skipped)


def _rel(root, full):
    return os.path.relpath(full, root).replace(os.sep, "/")


# --------------------------------------------------------------------------------------
# Hardened XML loading
# --------------------------------------------------------------------------------------

_FORBIDDEN_XML = re.compile(rb"<!\s*(DOCTYPE|ENTITY)", re.IGNORECASE)


def check_xml_bytes(data):
    """Refuse inputs that the stdlib parser must never see.

    xml.etree (expat) expands internal entities, so a DTD can cause entity-expansion
    attacks ("billion laughs"). Exports from TIA Portal and Studio 5000 do not need DTDs,
    so any <!DOCTYPE or <!ENTITY is refused before parsing.
    """
    if data.startswith((b"\xff\xfe", b"\xfe\xff")) or b"\x00" in data[:4096]:
        raise InputRejected("UTF-16/UTF-32 or binary file: not supported by the M0 scripts")
    m = _FORBIDDEN_XML.search(data)
    if m:
        raise InputRejected(
            "XML contains a <!%s declaration; refused (no DTDs or entities are processed)"
            % m.group(1).decode("ascii").upper()
        )


def parse_xml_bytes(data, max_depth=DEFAULT_MAX_DEPTH, max_elements=DEFAULT_MAX_ELEMENTS):
    """Parse XML bytes with ElementTree after the safety checks. Returns the root element."""
    check_xml_bytes(data)
    parser = ET.XMLPullParser(events=("start", "end"))
    state = {"depth": 0, "count": 0, "root": None}

    def drain():
        for event, elem in parser.read_events():
            if event == "start":
                state["depth"] += 1
                state["count"] += 1
                if state["root"] is None:
                    state["root"] = elem
                if state["depth"] > max_depth:
                    raise InputRejected("XML nesting deeper than %d elements; refused" % max_depth)
                if state["count"] > max_elements:
                    raise InputRejected("XML has more than %d elements; refused" % max_elements)
                for value in elem.attrib.values():
                    if len(value) > MAX_ATTRIBUTE_CHARS:
                        raise InputRejected("XML attribute longer than %d characters" % MAX_ATTRIBUTE_CHARS)
            else:
                state["depth"] -= 1

    try:
        for i in range(0, len(data), _XML_CHUNK):
            parser.feed(data[i : i + _XML_CHUNK])
            drain()
        parser.close()
        drain()
    except ET.ParseError as exc:
        raise InputRejected("malformed XML: %s" % exc)
    if state["root"] is None:
        raise InputRejected("empty XML document")
    return state["root"]


def local_name(tag):
    """'{namespace}Name' -> 'Name'."""
    if isinstance(tag, str) and tag.startswith("{"):
        return tag.split("}", 1)[1]
    return tag if isinstance(tag, str) else ""


def namespace_of(tag):
    if isinstance(tag, str) and tag.startswith("{"):
        return tag[1:].split("}", 1)[0]
    return ""


def canonical_xml(elem, skip_attrs=("ID",), skip_elems=()):
    """Noise-free canonical text of an element (for hashing and comparison).

    Attribute order, indentation and the attributes in skip_attrs are ignored. Elements whose
    local name is in skip_elems are left out with their subtrees. Namespaces are kept.
    """
    out = []

    def walk(e):
        if local_name(e.tag) in skip_elems:
            return
        attrs = sorted((k, v) for k, v in e.attrib.items() if local_name(k) not in skip_attrs)
        out.append("<" + str(e.tag))
        for k, v in attrs:
            out.append(" %s=%s" % (k, json.dumps(v, ensure_ascii=False)))
        out.append(">")
        text = (e.text or "").strip()
        if text:
            out.append(json.dumps(text, ensure_ascii=False))
        for c in e:
            if isinstance(c.tag, str):
                walk(c)
            tail = (c.tail or "").strip()
            if tail:
                out.append(json.dumps(tail, ensure_ascii=False))
        out.append("</>")

    walk(elem)
    return "".join(out)


# --------------------------------------------------------------------------------------
# Output: header, JSON, CSV
# --------------------------------------------------------------------------------------


def input_record(display_path, path):
    """Header entry for one input file: display path, SHA-256 and size."""
    return {"path": display_path, "sha256": sha256_file(path), "bytes": os.path.getsize(path)}


def make_header(tool, inputs, schema, options=None):
    """The header every output starts with: tool, version, schema and input hashes."""
    return {
        "tool": tool,
        "tool_version": TOOL_VERSION,
        "schema": schema,
        "inputs": sorted(inputs, key=lambda r: (r["path"], r["sha256"])),
        "options": options or {},
        "disclaimer": DISCLAIMER,
    }


def _canon(obj):
    if isinstance(obj, dict):
        return {k: _canon(obj[k]) for k in sorted(obj)}
    if isinstance(obj, (list, tuple)):
        return [_canon(v) for v in obj]
    return obj


def dumps_json(header, body):
    """Deterministic JSON: 'header' first, every other key sorted, LF line ends."""
    doc = {"header": _canon(header)}
    for k in sorted(body):
        doc[k] = _canon(body[k])
    return json.dumps(doc, indent=2, ensure_ascii=False) + "\n"


def write_text(path, text):
    """Write text as UTF-8 with LF line ends to a file, or to stdout when path is '-'."""
    if path in (None, "-"):
        sys.stdout.write(text)
        sys.stdout.flush()
        return
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def csv_text(header, columns, rows):
    """CSV with leading '# ' comment lines that carry the header (tool, version, inputs)."""
    buf = io.StringIO()
    buf.write("# tool=%s version=%s schema=%s\n" % (header["tool"], header["tool_version"], header["schema"]))
    for r in header["inputs"]:
        buf.write("# input sha256=%s bytes=%d path=%s\n" % (r["sha256"], r["bytes"], r["path"]))
    buf.write("# %s\n" % header["disclaimer"])
    w = csv.writer(buf, lineterminator="\n")
    w.writerow(columns)
    for row in rows:
        w.writerow([row.get(c, "") for c in columns])
    return buf.getvalue()


def read_csv(path, max_bytes=DEFAULT_MAX_BYTES):
    """Read a CSV written by csv_text (or by hand). Lines starting with '#' are skipped."""
    text = decode_text(read_limited(path, max_bytes))
    lines = [ln for ln in text.splitlines() if ln.strip() and not ln.lstrip().startswith("#")]
    return list(csv.DictReader(lines))


def read_json(path, max_bytes=DEFAULT_MAX_BYTES):
    return json.loads(decode_text(read_limited(path, max_bytes)))


def add_common_args(parser):
    parser.add_argument(
        "--max-bytes",
        type=int,
        default=DEFAULT_MAX_BYTES,
        help="refuse input files larger than this many bytes (default %(default)s)",
    )


# --------------------------------------------------------------------------------------
# Tag paths
# --------------------------------------------------------------------------------------
#
# A tag path is a list of parts (name, index). index is None, a constant ("3" or "1,2") or
# "*" (variable index: any element). Text form: parts joined by '.', a part quoted with
# double quotes when it is not a plain identifier (TIA style, '"' doubled inside), the index
# in brackets. Examples:  "DataToSafety".run   "Safety.DataFromStandard".x   arr[*].q
# Never split on dots inside quotes: TIA names may contain dots and spaces.

_IDENT = re.compile(r"^[A-Za-z_][A-Za-z0-9_]*$")


def format_part(name, index=None, force_quote=False):
    if force_quote or not _IDENT.match(name):
        s = '"' + name.replace('"', '""') + '"'
    else:
        s = name
    if index is not None:
        s += "[" + index + "]"
    return s


def format_path(parts, quote_first=False):
    return ".".join(
        format_part(n, i, force_quote=(quote_first and k == 0)) for k, (n, i) in enumerate(parts)
    )


def parse_path(text):
    """Inverse of format_path. Raises ValueError on malformed input."""
    text = text.strip()
    parts, i, n = [], 0, len(text)
    if text.startswith("#"):
        i = 1
    while i < n:
        if text[i] == '"':
            j, buf = i + 1, []
            while True:
                if j >= n:
                    raise ValueError("unterminated quote in tag path: %r" % text)
                if text[j] == '"':
                    if j + 1 < n and text[j + 1] == '"':
                        buf.append('"')
                        j += 2
                        continue
                    break
                buf.append(text[j])
                j += 1
            name = "".join(buf)
            i = j + 1
        else:
            m = re.match(r"[^.\[\]\"]+", text[i:])
            if not m:
                raise ValueError("malformed tag path: %r" % text)
            name = m.group(0).strip()
            i += m.end()
        index = None
        if i < n and text[i] == "[":
            j = text.find("]", i)
            if j < 0:
                raise ValueError("unterminated index in tag path: %r" % text)
            index = text[i + 1 : j].strip()
            i = j + 1
        parts.append((name, index))
        if i < n:
            if text[i] != ".":
                raise ValueError("malformed tag path: %r" % text)
            i += 1
    if not parts:
        raise ValueError("empty tag path")
    return parts


def _index_compatible(a, b):
    if a is None or b is None or a == "*" or b == "*":
        return True
    return a.replace(" ", "") == b.replace(" ", "")


def paths_overlap(a, b):
    """True if two tag paths may denote overlapping memory.

    One path is a prefix of the other (a whole structure vs one member), compared
    case-insensitively (conservative: may merge names that differ only in case), and a
    variable index '*' matches any index.
    """
    for (na, ia), (nb, ib) in zip(a, b):
        if na.casefold() != nb.casefold() or not _index_compatible(ia, ib):
            return False
    return True


class TagKey(object):
    """(scope, owner, parts). scope is 'global' or 'local'; owner is the unit for locals."""

    __slots__ = ("scope", "owner", "parts", "text")

    def __init__(self, scope, owner, parts, text=None):
        self.scope = scope
        self.owner = owner or ""
        self.parts = list(parts)
        self.text = text if text is not None else format_path(parts)

    def bucket(self):
        return (self.scope, self.owner.casefold(), self.parts[0][0].casefold())

    def overlaps(self, other):
        return self.bucket() == other.bucket() and paths_overlap(self.parts, other.parts)

    def display(self):
        if self.scope == "local":
            return "%s::#%s" % (self.owner, self.text)
        return self.text

    def ident(self):
        return (self.scope, self.owner, self.text)


def tag_from_row(row):
    """Build a TagKey from an xref CSV row (columns tag_scope, tag_owner, tag)."""
    return TagKey(row["tag_scope"], row.get("tag_owner", ""), parse_path(row["tag"]), row["tag"])
