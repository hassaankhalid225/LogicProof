#!/usr/bin/env python3
"""diff.py - changed files, blocks and networks between two export folders.

LogicProof M0 concierge tooling (ARCHITECTURE.md section 24.2). Python 3 standard library
only; no network, no telemetry. Decision support: the vendor compare (TIA compare editor,
Studio 5000 compare) is the authority. Reconcile this list with it and record differences.

Input : two export folders (baseline, changed).
Output: JSON with one entry per change:
        file-added / file-removed / file-unread-changed (a file the scripts cannot read
        changed: its effect is unknown) / texts-changed (.s7res texts) /
        format-version-changed / unit-added / unit-removed / attributes-changed /
        interface-changed / interface-comment-changed / protected-unit-changed /
        network-added / network-removed / network-modified / network-comment-only.
        Each entry says whether the change is semantic (logic or data) or not (comments,
        texts, format versions).

Noise filter: DocumentInfo (incl. Created), block-wide ID attributes, attribute order,
indentation and whitespace are ignored; L5X ExportDate is ignored; comments are compared
separately (network-comment-only). Networks are matched by content in order (like a text
diff), so inserting a network does not mark the following ones as changed.

Example:
    python3 -I diff.py exports/baseline exports/changed --out diff.json
"""

import argparse
import difflib
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from concierge_common import add_common_args, dumps_json, make_header, write_text  # noqa: E402
from concierge_formats import FMT_SD_RES, parse_folder  # noqa: E402

SCHEMA = "lp-concierge-diff/1"
UNREAD = ("rejected", "unsupported", "reader-error")


def _units(results):
    units, dups = {}, []
    for r in results:
        for u in r["units"]:
            key = (u["format"], u["kind"], u["name"])
            if key in units:
                dups.append(key)
                key = key + (u["file"],)
            units[key] = u
    return units, dups


def _entry(change, semantic, unit_old=None, unit_new=None, net_old=None, net_new=None, detail="", certainty="compare", file_old="", file_new=""):
    u = unit_new or unit_old or {}
    return {
        "change": change,
        "semantic": semantic,
        "certainty": certainty,
        "format": u.get("format", ""),
        "unit_kind": u.get("kind", ""),
        "unit": u.get("name", ""),
        "safety": bool((unit_old or {}).get("safety") or (unit_new or {}).get("safety")),
        "file_old": (unit_old or {}).get("file", file_old),
        "file_new": (unit_new or {}).get("file", file_new),
        "network_old": net_old["id"] if net_old else "",
        "network_new": net_new["id"] if net_new else "",
        "detail": detail,
    }


def compare(old_results, new_results):
    changes, notes = [], []
    old_files = {r["path"]: r for r in old_results}
    new_files = {r["path"]: r for r in new_results}
    for path in sorted(set(old_files) | set(new_files)):
        a, b = old_files.get(path), new_files.get(path)
        if a is None:
            changes.append(_entry("file-added", True, detail=b["format"], file_new=path))
            if b["status"] in UNREAD:
                changes.append(_entry("file-unread-changed", True, detail="%s: %s" % (b["status"], b["reason"]), certainty="unknown", file_new=path))
            continue
        if b is None:
            changes.append(_entry("file-removed", True, detail=a["format"], file_old=path))
            continue
        if a["sha256"] == b["sha256"]:
            continue
        if a["status"] in UNREAD or b["status"] in UNREAD:
            changes.append(_entry("file-unread-changed", True, detail="bytes differ; file not read (%s / %s)" % (a["status"], b["status"]), certainty="unknown", file_old=path, file_new=path))
        elif a["format"] == FMT_SD_RES:
            changes.append(_entry("texts-changed", False, detail="multilingual texts (.s7res)", file_old=path, file_new=path))
        for k in ("engineering_version", "namespaces", "SoftwareRevision", "SchemaRevision"):
            if a["meta"].get(k) != b["meta"].get(k):
                changes.append(_entry("format-version-changed", False, detail="%s: %s -> %s" % (k, a["meta"].get(k), b["meta"].get(k)), file_old=path, file_new=path))
    old_units, d1 = _units(old_results)
    new_units, d2 = _units(new_results)
    for key in sorted(set(d1) | set(d2)):
        notes.append("duplicate unit name %s/%s/%s: matched per file" % key[:3])
    for key in sorted(set(old_units) | set(new_units)):
        uo, un = old_units.get(key), new_units.get(key)
        if uo is None:
            changes.append(_entry("unit-added", True, unit_new=un, detail="%d networks" % len(un["networks"])))
            continue
        if un is None:
            changes.append(_entry("unit-removed", True, unit_old=uo, detail="%d networks" % len(uo["networks"])))
            continue
        if uo.get("context_only") and un.get("context_only"):
            continue  # L5X Use="Context": exported for reference only (research/08 edge case 21)
        if uo["protected"] or un["protected"]:
            same = uo["hash_attrs"] == un["hash_attrs"] and uo["hash_interface"] == un["hash_interface"]
            file_same = _file_sha(old_files, uo) == _file_sha(new_files, un)
            if not (same and file_same):
                changes.append(_entry("protected-unit-changed", True, uo, un, detail="protected content cannot be compared; effect unknown", certainty="unknown"))
            continue
        if uo["hash_attrs"] != un["hash_attrs"]:
            changes.append(_entry("attributes-changed", True, uo, un))
        if uo["hash_interface"] != un["hash_interface"]:
            changes.append(_entry("interface-changed", True, uo, un))
        elif uo["hash_interface_full"] != un["hash_interface_full"]:
            changes.append(_entry("interface-comment-changed", False, uo, un))
        changes.extend(_compare_networks(uo, un))
    for i, c in enumerate(changes, start=1):
        c["id"] = "C%03d" % i
    return changes, notes


def _file_sha(files, unit):
    f = files.get(unit["file"])
    return f["sha256"] if f else ""


def _compare_networks(uo, un):
    out = []
    a = [n["hash_sem"] for n in uo["networks"]]
    b = [n["hash_sem"] for n in un["networks"]]
    sm = difflib.SequenceMatcher(None, a, b, autojunk=False)
    for op, i1, i2, j1, j2 in sm.get_opcodes():
        if op == "equal":
            for k in range(i2 - i1):
                no, nn = uo["networks"][i1 + k], un["networks"][j1 + k]
                if no["hash_full"] != nn["hash_full"]:
                    out.append(_entry("network-comment-only", False, uo, un, no, nn, detail="comments/titles only"))
            continue
        olds, news = uo["networks"][i1:i2], un["networks"][j1:j2]
        if op == "replace":
            for k in range(min(len(olds), len(news))):
                out.append(_entry("network-modified", True, uo, un, olds[k], news[k], detail=news[k]["language"]))
            olds, news = olds[len(news):], news[len(olds):]
        for no in olds:
            out.append(_entry("network-removed", True, uo, un, net_old=no, detail=no["language"]))
        for nn in news:
            out.append(_entry("network-added", True, uo, un, net_new=nn, detail=nn["language"]))
    return out


def build_diff(old_dir, new_dir, max_bytes):
    old_results, old_skipped = parse_folder(old_dir, max_bytes)
    new_results, new_skipped = parse_folder(new_dir, max_bytes)
    changes, notes = compare(old_results, new_results)
    for s in old_skipped + new_skipped:
        notes.append("skipped (link or special file): %s" % s)
    inputs = [{"path": "baseline/" + r["path"], "sha256": r["sha256"], "bytes": r["bytes"]} for r in old_results]
    inputs += [{"path": "changed/" + r["path"], "sha256": r["sha256"], "bytes": r["bytes"]} for r in new_results]
    header = make_header("diff.py", inputs, SCHEMA, {"max_bytes": max_bytes})
    summary = {
        "changes_total": len(changes),
        "semantic": sum(1 for c in changes if c["semantic"]),
        "non_semantic": sum(1 for c in changes if not c["semantic"]),
        "in_safety_units": sum(1 for c in changes if c["safety"] and c["semantic"]),
        "unknown_effect": sum(1 for c in changes if c["certainty"] == "unknown"),
    }
    body = {
        "changes": changes,
        "notes": sorted(notes),
        "summary": summary,
        "unknown_baseline": [u for r in old_results for u in r["unknown"]],
        "unknown_changed": [u for r in new_results for u in r["unknown"]],
        "authority": "The vendor compare (TIA compare editor with the Safety criterion / Studio 5000 "
        "compare) is the authority for the change list. Reconcile this list with it.",
    }
    return header, body


def main(argv=None):
    p = argparse.ArgumentParser(
        description="Changed files, blocks and networks between two export folders, with a noise "
        "filter (LogicProof M0).",
        epilog="Stdlib only, offline. The vendor compare is the authority; reconcile with it.",
    )
    p.add_argument("baseline_dir", help="export folder of the accepted baseline")
    p.add_argument("changed_dir", help="export folder of the changed version")
    p.add_argument("--out", "-o", default="-", help="diff JSON (default: stdout)")
    add_common_args(p)
    args = p.parse_args(argv)
    for d in (args.baseline_dir, args.changed_dir):
        if not os.path.isdir(d):
            p.error("not a folder: %s" % d)
    header, body = build_diff(args.baseline_dir, args.changed_dir, args.max_bytes)
    write_text(args.out, dumps_json(header, body))
    s = body["summary"]
    sys.stderr.write(
        "diff: %d changes (%d semantic, %d non-semantic, %d in safety units, %d with unknown effect)\n"
        % (s["changes_total"], s["semantic"], s["non_semantic"], s["in_safety_units"], s["unknown_effect"])
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
