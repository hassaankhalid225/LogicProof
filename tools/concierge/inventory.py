#!/usr/bin/env python3
"""inventory.py - block inventory and construct census of one export folder.

LogicProof M0 concierge tooling (ARCHITECTURE.md section 24.2). Python 3 standard library
only; no network, no telemetry. Decision support: the output lists what the scripts could
read and flags what they could not. It is checked by a person against TIA Portal /
Studio 5000.

Input : a folder with exports made by the customer (SimaticML .xml, SIMATIC SD .s7dcl/.s7res,
        Rockwell .L5X). Other files are hashed and listed as not read.
Output: JSON with
        - header: tool, version and the SHA-256 of every input file;
        - files: format, read status, format versions (namespace URIs, SoftwareRevision);
        - units: blocks/routines with language, safety flag (+ evidence), know-how /
          source-protection flag, network count, called blocks;
        - constructs: instruction/construct names with counts (all, safety, standard);
        - unknown: every construct the scripts did not understand ("unknown widens").

F-signatures and Rockwell safety signatures are NOT computed or checked. Record the values
the customer reads in their own tool (TIA safety printout / Studio 5000).

Example:
    python3 -I inventory.py exports/baseline --label baseline --out inventory_baseline.json
"""

import argparse
import os
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from concierge_common import add_common_args, dumps_json, make_header, write_text  # noqa: E402
from concierge_formats import parse_folder  # noqa: E402

SCHEMA = "lp-concierge-inventory/1"


def build_inventory(export_dir, max_bytes, label=""):
    results, skipped = parse_folder(export_dir, max_bytes)
    files, units, unknown = [], [], []
    census = {}
    langs = Counter()
    for r in results:
        files.append({k: r[k] for k in ("path", "sha256", "bytes", "format", "status", "reason", "meta")})
        unknown.extend(r["unknown"])
        for u in r["units"]:
            net_langs = Counter(n["language"] or "(none)" for n in u["networks"])
            units.append(
                {
                    "file": u["file"],
                    "format": u["format"],
                    "kind": u["kind"],
                    "name": u["name"],
                    "number": u["number"],
                    "language": u["language"],
                    "safety": u["safety"],
                    "safety_evidence": u["safety_evidence"],
                    "protected": u["protected"],
                    "protection_evidence": u["protection_evidence"],
                    "context_only": u["context_only"],
                    "networks": len(u["networks"]),
                    "network_languages": dict(sorted(net_langs.items())),
                    "networks_with_unknown_constructs": sum(1 for n in u["networks"] if n["unknown_count"]),
                    "calls": u["calls"],
                }
            )
            for lang, cnt in net_langs.items():
                langs[(lang, u["safety"])] += cnt
            for n in u["networks"]:
                for name, cnt in n["constructs"].items():
                    c = census.setdefault(name, {"construct": name, "total": 0, "in_safety_units": 0, "in_standard_units": 0})
                    c["total"] += cnt
                    c["in_safety_units" if u["safety"] else "in_standard_units"] += cnt
    for s in skipped:
        unknown.append({"file": s, "unit": "", "network": "", "kind": "skipped", "name": "link-or-special-file",
                        "note": "symbolic link or special file: not followed, not read"})
    units.sort(key=lambda u: (u["file"], u["kind"], u["name"]))
    unknown.sort(key=lambda d: (d["file"], d["unit"], d["network"], d["kind"], d["name"], d["note"]))
    summary = {
        "files_total": len(files),
        "files_by_format": dict(sorted(Counter(f["format"] for f in files).items())),
        "files_by_status": dict(sorted(Counter(f["status"] for f in files).items())),
        "files_skipped": len(skipped),
        "units_total": len(units),
        "units_by_kind": dict(sorted(Counter(u["kind"] for u in units).items())),
        "units_safety": sum(1 for u in units if u["safety"]),
        "units_protected": sum(1 for u in units if u["protected"]),
        "networks_total": sum(u["networks"] for u in units),
        "networks_by_language": {
            "%s|%s" % (lang, "safety" if s else "standard"): cnt for (lang, s), cnt in sorted(langs.items())
        },
        "unknown_total": len(unknown),
        "unknown_by_kind": dict(sorted(Counter(d["kind"] for d in unknown).items())),
    }
    header = make_header(
        "inventory.py",
        [{"path": f["path"], "sha256": f["sha256"], "bytes": f["bytes"]} for f in files],
        SCHEMA,
        {"label": label, "max_bytes": max_bytes},
    )
    body = {
        "files": sorted(files, key=lambda f: f["path"]),
        "skipped": skipped,
        "units": units,
        "constructs": [census[k] for k in sorted(census)],
        "unknown": unknown,
        "summary": summary,
    }
    return header, body


def main(argv=None):
    p = argparse.ArgumentParser(
        description="Inventory of an export folder: blocks, languages, safety and protection "
        "flags, format versions, SHA-256 per file and a construct census (LogicProof M0).",
        epilog="Stdlib only, offline. Decision support: check the result by hand.",
    )
    p.add_argument("export_dir", help="folder with the customer's exports")
    p.add_argument("--out", "-o", default="-", help="output JSON file (default: stdout)")
    p.add_argument("--label", default="", help="free text stored in the header, e.g. 'baseline'")
    add_common_args(p)
    args = p.parse_args(argv)
    if not os.path.isdir(args.export_dir):
        p.error("not a folder: %s" % args.export_dir)
    header, body = build_inventory(args.export_dir, args.max_bytes, args.label)
    write_text(args.out, dumps_json(header, body))
    s = body["summary"]
    sys.stderr.write(
        "inventory: %d files (%s), %d units (%d safety, %d protected), %d networks, %d unknown items\n"
        % (s["files_total"], ", ".join("%s=%d" % kv for kv in s["files_by_status"].items()), s["units_total"],
           s["units_safety"], s["units_protected"], s["networks_total"], s["unknown_total"])
    )
    if s["unknown_total"]:
        sys.stderr.write("inventory: review the 'unknown' list; unknown constructs are treated conservatively\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
