#!/usr/bin/env python3
"""Classified equivalence check for ADR-0061 (`lp-analysis/8`, grouped incompleteness
contributors): runs a reference and a candidate `logicproof` on every lp-eval pair, like
`refeq.py`, and sorts every difference into a category instead of only counting it.

The candidate may differ from the reference only in:
  - `version`: the analysis version string (`lp-analysis/7` -> `lp-analysis/8`);
  - `grouping`: incompleteness contributors whose location is an element (piece) of a
    variable-index location `W` are one contributor for `W` with an `elements` list
    (lp-slice S-15). The check regroups the reference's contributors with the grouping the
    candidate's output declares and then requires equal lists: every reference contributor
    is still there (as itself or as an element), nothing else is added, and `top`, `counts`
    and every other member are equal;
  - `hashes`: values of members named `*hash`, `*sha256`, `signature`, `sig` (derived from the content
    above), and every 64-digit hex string or 12-digit short form inside strings and text;
  - `why-widened lines`: in text output, the contributor lines of a `why widened` block and its
    `... and N more` line (the headline line of each block must be equal).
A signed record's DSSE payload is decoded and compared as JSON. Anything else is `other` and makes the exit code 1. Verdicts, rules, qualifiers, paths and
counts are compared as part of the documents; a `verdicts` line counts the safety-function
results compared one by one in the impact JSON.

Usage:
  python3 -I tools/refeq/groupeq.py --ref target/refeq/logicproof-<rev> \\
      --new target/release/logicproof [--eval-dir target/lp-eval] [--jobs 2] [--work DIR]
"""
import argparse
import base64
import collections
import concurrent.futures as cf
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import refeq  # noqa: E402  (same folder; `-I` leaves it off sys.path)

VERSIONS = ("lp-analysis/7", "lp-analysis/8")
# A SHA-256 in hex, or its 12-digit short form (`impact 4bc5622178cd` in revalidation texts).
HEX = re.compile(r"\b[0-9a-f]{12}(?:[0-9a-f]{52})?\b")
HEXB = re.compile(rb"\b[0-9a-f]{12}(?:[0-9a-f]{52})?\b")
KEY_FIELDS = ("kind", "reason", "unit", "unit_name", "network", "op", "source", "writes_top")


def ckey(c):
    return json.dumps({k: c.get(k) for k in KEY_FIELDS}, sort_keys=True)


def grouping_of(doc, out=None):
    """(contributor key, element) -> W, from every grouped contributor in `doc`."""
    if out is None:
        out = {}
    if isinstance(doc, dict):
        cs = doc.get("contributors")
        if isinstance(cs, list):
            for c in cs:
                if isinstance(c, dict):
                    for e in c.get("elements", []):
                        out[(ckey(c), e)] = c["location"]
        for v in doc.values():
            grouping_of(v, out)
    elif isinstance(doc, list):
        for v in doc:
            grouping_of(v, out)
    return out


def regroup(cs, grouping):
    """Contributors with the elements of `grouping` folded into one contributor per `W`."""
    groups = collections.OrderedDict()
    for c in cs:
        c = dict(c)
        els = set(c.pop("elements", []))
        w = grouping.get((ckey(c), c.get("location")))
        if w is not None:
            els.add(c["location"])
            c["location"] = w
        k = json.dumps(c, sort_keys=True)
        groups.setdefault(k, set()).update(els)
    out = []
    for k, els in groups.items():
        c = json.loads(k)
        if els:
            c["elements"] = sorted(els)
        out.append(c)
    return sorted(out, key=lambda c: json.dumps(c, sort_keys=True))


def normalise(doc, grouping, hashes):
    """`doc` with the analysis version, (with `hashes`) hash members and contributor grouping
    normalised."""
    if isinstance(doc, dict):
        out = {}
        for k, v in doc.items():
            if hashes and (k.endswith("hash") or k.endswith("sha256") or k in ("signature", "sig")):
                out[k] = "<hash>"
            elif k == "contributors" and isinstance(v, list) and grouping is not None:
                out[k] = regroup(v, grouping)
            else:
                out[k] = normalise(v, grouping, hashes)
        return out
    if isinstance(doc, list):
        return [normalise(v, grouping, hashes) for v in doc]
    if isinstance(doc, str) and doc in VERSIONS:
        return "<version>"
    if isinstance(doc, str) and hashes:
        return HEX.sub("<hash>", doc)
    return doc


def decode_payloads(doc):
    """`doc` with the payload of every DSSE envelope (signed record) decoded to JSON."""
    if isinstance(doc, dict):
        out = {}
        for k, v in doc.items():
            if k == "payload" and isinstance(v, str) and "payloadType" in doc:
                try:
                    v = json.loads(base64.b64decode(v, validate=True))
                except (ValueError, UnicodeDecodeError):
                    pass
            out[k] = decode_payloads(v)
        return out
    if isinstance(doc, list):
        return [decode_payloads(v) for v in doc]
    return doc


def parse_json(b):
    try:
        return decode_payloads(json.loads(b))
    except (ValueError, UnicodeDecodeError):
        return None


def text_norm(b, why):
    b = b.replace(VERSIONS[0].encode(), b"<version>").replace(VERSIONS[1].encode(), b"<version>")
    b = HEXB.sub(b"<hash>", b)
    if not why:
        return b
    lines, out, inside = b.split(b"\n"), [], False
    for line in lines:
        if line.lstrip().startswith(b"why widened ("):
            inside = True
            out.append(line)
            continue
        if inside and line.startswith(b"    "):
            continue
        inside = False
        out.append(line)
    return b"\n".join(out)


def classify(a, b):
    """Category of the difference between reference bytes `a` and candidate bytes `b`."""
    if a == b:
        return "identical"
    ja, jb = parse_json(a), parse_json(b)
    if ja is not None and jb is not None:
        if normalise(ja, None, False) == normalise(jb, None, False):
            return "version"
        if normalise(ja, None, True) == normalise(jb, None, True):
            return "version+hashes"
        g = grouping_of(jb)
        if g and normalise(ja, g, True) == normalise(jb, g, True):
            return "version+hashes+grouping"
        return "other"
    if text_norm(a, False) == text_norm(b, False):
        return "version/hashes (text)"
    if text_norm(a, True) == text_norm(b, True):
        return "version/hashes+why-widened lines (text)"
    return "other"


def verdicts(b):
    """(id, verdict, rule, qualifiers, path) of every function of an impact JSON."""
    j = parse_json(b)
    if not isinstance(j, dict):
        return None
    imp = j.get("impact", j)
    fs = imp.get("functions") if isinstance(imp, dict) else None
    if not isinstance(fs, list):
        return None
    return [
        (f.get("id"), f.get("verdict"), f.get("rule"), f.get("qualifiers"), f.get("path"),
         {s: (x.get("top"), x.get("counts")) for s, x in (f.get("incompleteness") or {}).items()})
        for f in fs
    ]


class Checker(refeq.Runner):
    def __init__(self, *a, **k):
        super().__init__(*a, **k)
        self.cats = collections.Counter()
        self.others = []
        self.verdicts = [0, 0]

    def one(self, label, what, a, b):
        c = classify(a, b)
        self.cats[(what, c)] += 1
        if c == "other":
            self.others.append(f"{label} {what}")

    def compare(self, label, args, diffs):
        a = self.run(self.ref, args)
        b = self.run(self.new, args)
        cmd = label.split(" ", 2)[-1]
        if a[0] != b[0]:
            self.others.append(f"{label}: exit {a[0]} vs {b[0]}")
        self.one(label, f"{cmd} stdout", a[1], b[1])
        self.one(label, f"{cmd} stderr", a[2], b[2])
        va, vb = verdicts(a[1]), verdicts(b[1])
        if va is not None:
            self.verdicts[0] += len(va)
            if va != vb:
                self.verdicts[1] += 1
                self.others.append(f"{label}: verdicts or counts differ")
        return 1

    def compare_record(self, label, i, reg, hints, old, new, diffs):
        outs = []
        for binary in (self.ref, self.new):
            d = self.work / f"rec-{i}"
            if d.exists():
                shutil.rmtree(d)
            d.mkdir(parents=True)
            rec, rep, html = d / "record.json", d / "report.json", d / "report.html"
            r = self.run(
                binary,
                ["record", "--register", reg] + hints + [
                    "--reviewer", "refeq", "--decision", "approved", "--reason", "refeq",
                    "--at", refeq.RECORD_AT, "--key", str(self.key) + ".key",
                    "--out", rec, "--report-out", rep, old, new,
                ],
            )
            if rep.exists():
                self.run(binary, ["report", "--format", "html", "--old", old, "--new", new,
                                  "--out", html, rep])
            outs.append((r, [f.read_bytes() if f.exists() else b"" for f in (rec, rep, html)]))
            shutil.rmtree(d)
        if outs[0][0][0] != outs[1][0][0]:
            self.others.append(f"{label} record: exit {outs[0][0][0]} vs {outs[1][0][0]}")
        self.one(label, "record stdout", outs[0][0][1], outs[1][0][1])
        self.one(label, "record stderr", outs[0][0][2], outs[1][0][2])
        for name, a, b in zip(("record.json", "report.json", "report.html"), outs[0][1], outs[1][1]):
            self.one(label, f"record {name}", a, b)
        return 2


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ref", required=True)
    ap.add_argument("--new", required=True)
    ap.add_argument("--eval-dir", default="target/lp-eval")
    ap.add_argument("--sets", default=",".join(refeq.SETS))
    ap.add_argument("--pair", nargs=5, action="append", default=[],
                    metavar=("NAME", "REGISTER", "HINTS", "OLD", "NEW"))
    ap.add_argument("--jobs", type=int, default=2)
    ap.add_argument("--limit", type=int, default=0)
    ap.add_argument("--record-every", type=int, default=4)
    ap.add_argument("--slice-every", type=int, default=2)
    ap.add_argument("--ir-every", type=int, default=8)
    ap.add_argument("--work", default=None)
    a = ap.parse_args(argv)
    for b in (a.ref, a.new):
        if not os.access(b, os.X_OK):
            print(f"not an executable: {b}", file=sys.stderr)
            return 2
    pairs = refeq.find_pairs(a.eval_dir, [s for s in a.sets.split(",") if s])
    if a.limit:
        pairs = pairs[: a.limit]
    items = [
        (f"{s} {m.relative_to(pd.parent)}", str(pd / "register.json"),
         str(pd / "hints.json") if (pd / "hints.json").is_file() else None, str(base), str(m))
        for s, pd, base, m in pairs
    ]
    for name, reg, hints, old, new in a.pair:
        items.append((f"extra {name}", reg, None if hints == "-" else hints, old, new))
    if not items:
        print(f"no pairs under {a.eval_dir}", file=sys.stderr)
        return 1
    work = pathlib.Path(a.work) if a.work else pathlib.Path(tempfile.mkdtemp(prefix="groupeq-"))
    work.mkdir(parents=True, exist_ok=True)
    c = Checker(a.ref, a.new, work,
                {"record": a.record_every, "slice": a.slice_every, "ir": a.ir_every})
    with cf.ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        list(ex.map(lambda j: c.pair(j[0], *j[1]), enumerate(items)))
    print(f"pairs: {len(items)}, outputs compared: {sum(c.cats.values())}")
    for (part, cat), n in sorted(c.cats.items()):
        print(f"  {part:40} {cat:45} {n}")
    print(f"safety-function results compared one by one: {c.verdicts[0]}, pairs with a "
          f"verdict or count difference: {c.verdicts[1]}")
    print(f"unexplained differences: {len(c.others)}")
    for o in c.others[:100]:
        print(f"  {o}")
    shutil.rmtree(work, ignore_errors=True)
    return 1 if c.others else 0


if __name__ == "__main__":
    sys.exit(main())
