#!/usr/bin/env python3
"""census_export.py - ANONYMISED statistics from the M0 outputs (the only thing we take away).

LogicProof M0 concierge tooling (ARCHITECTURE.md section 24.2, CONCIERGE_PILOT.md section 5:
"What we take away ... anonymised learnings: counts of block types, languages, constructs,
standard->safety dependency patterns ... No code, no tag names, no customer names").

Input : --inventory  inventory JSON (required)
        --xref       optional xref CSV (standard -> safety dependency counts)
        --trace      optional trace JSON (size and depth of the traced influence sets)
Output: JSON with COUNTS ONLY:
        - files per format and read status; format versions (only values matching the
          vendor version patterns, e.g. V19, FlgNet/v5, 35.01);
        - units per kind (safety / standard), networks per language, know-how-protection share;
        - construct counts, ONLY for names on a fixed vendor-vocabulary allowlist (instruction
          names such as Contact, TON, XIC); every other name is counted under "(other)";
        - unknown-construct counts by our own category names;
        - standard -> safety dependency counts; trace sizes per safety function (numbered
          1..n, the customer's SF identifiers are dropped).
        It contains no block, tag, file, program or customer names, no code, no paths and no
        hashes of the customer's export files. The header carries the SHA-256 of the M0 output
        files used as input, so the customer can check which run the census came from.

Review the output together with the customer before it leaves the premises.

Example:
    python3 -I census_export.py --inventory inv_changed.json --xref xref_changed.csv \\
        --trace trace_changed.json --out census.json
"""

import argparse
import os
import re
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from concierge_common import TOOL_VERSION, add_common_args, dumps_json, read_csv, read_json, sha256_file, write_text  # noqa: E402
from concierge_formats import (  # noqa: E402
    KNOWN_PARTS,
    KNOWN_SCOPES,
    L5X_MNEMONICS,
    LOGIX_EXPR_FUNCTIONS,
    SCL_KEYWORDS,
    SD_INSTANCE_TYPES,
    SD_INSTR,
)
from concierge_graph import Xref, tag_summary  # noqa: E402

SCHEMA = "lp-concierge-census/1"
OTHER = "(other)"

ALLOWED_PLAIN = {
    "Label", "FSystemInstruction", "EmptyNetwork", "Rung", "AOICall", "SafetyInstruction",
    "FBD:Block", "FBD:Function",
}
ALLOWED_BY_PREFIX = {
    "Access": set(KNOWN_SCOPES) | {OTHER},
    "Part": set(KNOWN_PARTS),
    "Call": {"FB", "FC", "OB", "SFB", "SFC", "FB/FC?"},
    "Unsupported": {"StatementList", "Graph", "SFC"},
    "SCL": set(SCL_KEYWORDS) | {OTHER, "BuiltinCall"},
    "ST": set(SCL_KEYWORDS) | set(LOGIX_EXPR_FUNCTIONS) | set(L5X_MNEMONICS) | {OTHER},
    "SD": set(SD_INSTR) | {OTHER},
    "InstanceCall": set(SD_INSTANCE_TYPES),
    "RLL": set(L5X_MNEMONICS) | {OTHER},
    "Instruction": set(),  # SCL built-in names are not listed: counted as (other)
}
UNIT_KINDS = {"FB", "FC", "OB", "GlobalDB", "InstanceDB", "PlcStruct", "PlcTagTable", "fragment",
              "Program", "Routine", "AOI", "AOIRoutine", "ControllerTags"}
LANGUAGES = {"LAD", "FBD", "SCL", "STL", "GRAPH", "F_LAD", "F_FBD", "F_SCL", "F_STL", "DB", "F_DB",
             "RLL", "ST", "SFC", "(none)"}
FORMATS = {"simaticml", "simatic-sd", "simatic-sd-res", "l5x", "unknown"}
STATUSES = {"parsed", "parsed-with-unknowns", "rejected", "unsupported", "reader-error"}
UNKNOWN_KINDS = {
    "unknown-element", "unknown-part", "unknown-namespace", "unobserved-namespace-version",
    "unsupported-language", "unknown-access-scope", "unknown-access-form", "dangling-reference",
    "unknown-format", "rejected", "reader-error", "fragment", "unknown-pragma", "syntax",
    "unknown-instruction", "unresolved-call", "skipped",
}
VERSION_PATTERNS = {
    "engineering_version": re.compile(r"^V\d{1,2}(\.\d{1,2})?$"),
    "namespace": re.compile(r"^(Interface|NetworkSource/(FlgNet|StructuredText|StatementList|Graph))/v\d{1,2}$"),
    "SoftwareRevision": re.compile(r"^\d{1,3}\.\d{1,3}$"),
}


def allowed_construct(key):
    if key in ALLOWED_PLAIN:
        return key
    prefix, sep, name = key.partition(":")
    if sep and prefix in ALLOWED_BY_PREFIX:
        return key if name in ALLOWED_BY_PREFIX[prefix] else prefix + ":" + OTHER
    return OTHER


def _bucket(value, allowed):
    return value if value in allowed else OTHER


def _count(values):
    return dict(sorted(Counter(values).items()))


def build_census(inv, xref_rows=None, trace=None):
    files = inv["files"]
    units = inv["units"]
    versions = Counter()
    for f in files:
        meta = f.get("meta") or {}
        ev = meta.get("engineering_version")
        if ev:
            versions["engineering_version " + (ev if VERSION_PATTERNS["engineering_version"].match(ev) else OTHER)] += 1
        for ns in meta.get("namespaces") or []:
            versions["namespace " + (ns if VERSION_PATTERNS["namespace"].match(ns) else OTHER)] += 1
        sr = meta.get("SoftwareRevision")
        if sr:
            versions["SoftwareRevision " + (sr if VERSION_PATTERNS["SoftwareRevision"].match(sr) else OTHER)] += 1
    kinds = Counter()
    langs = Counter()
    for u in units:
        part = "safety" if u["safety"] else "standard"
        kinds["%s|%s" % (_bucket(u["kind"], UNIT_KINDS), part)] += 1
        for lang, n in (u.get("network_languages") or {}).items():
            langs["%s|%s" % (_bucket(lang, LANGUAGES), part)] += n
    constructs = {}
    for c in inv["constructs"]:
        key = allowed_construct(c["construct"])
        d = constructs.setdefault(key, {"total": 0, "in_safety_units": 0, "in_standard_units": 0})
        for k in d:
            d[k] += c[k]
    n_units = len(units)
    n_prot = sum(1 for u in units if u["protected"])
    body = {
        "contents": "Anonymised counts only. No block, tag, file, program or customer names, no code, "
        "no paths, no hashes of export files.",
        "files_by_format": _count(_bucket(f["format"], FORMATS) for f in files),
        "files_by_status": _count(_bucket(f["status"], STATUSES) for f in files),
        "format_versions": dict(sorted(versions.items())),
        "units_by_kind": dict(sorted(kinds.items())),
        "networks_by_language": dict(sorted(langs.items())),
        "networks_total": sum(u["networks"] for u in units),
        "networks_with_unknown_constructs": sum(u.get("networks_with_unknown_constructs", 0) for u in units),
        "know_how_protection": {
            "protected_units": n_prot,
            "units": n_units,
            "share": round(n_prot / n_units, 4) if n_units else 0.0,
        },
        "constructs": {k: constructs[k] for k in sorted(constructs)},
        "unknown_by_kind": _count(_bucket(d["kind"], UNKNOWN_KINDS) for d in inv["unknown"]),
    }
    if xref_rows is not None:
        x = Xref(xref_rows)
        summary = tag_summary(x)
        body["standard_to_safety"] = {
            "tags_total": len(summary),
            "tags_read_by_safety": sum(1 for r in summary if r["read_by_safety"] == "yes"),
            "tags_written_by_standard_and_read_by_safety": sum(1 for r in summary if r["standard_to_safety"] == "yes"),
            "tags_read_by_safety_without_writer": sum(
                1 for r in summary if r["read_by_safety"] == "yes" and r["no_writer_in_export"] == "yes"),
            "networks_safety": sum(1 for n in x.networks.values() if n["safety"]),
            "networks_standard": sum(1 for n in x.networks.values() if not n["safety"]),
        }
    if trace is not None:
        sizes = []
        for i, sf in enumerate(sorted(trace.get("sfs", []), key=lambda s: s.get("sf_id", "")), start=1):
            nets = sf.get("networks", [])
            sizes.append({
                "sf": i,
                "networks": len(nets),
                "networks_in_standard_code": sum(1 for n in nets if not n.get("unit_safety")),
                "max_depth": max([n.get("depth", 0) for n in nets] or [0]),
                "max_depth_in_standard_code": max([n.get("depth", 0) for n in nets if not n.get("unit_safety")] or [0]),
                "boundaries": len(sf.get("boundaries", [])),
                "black_boxes": len(sf.get("black_boxes", [])),
                "networks_with_unknown_constructs": len(sf.get("unknown_networks", [])),
            })
        body["trace_sizes"] = sizes
    return body


def main(argv=None):
    p = argparse.ArgumentParser(
        description="Anonymised statistics (counts only) from the M0 outputs; the only output "
        "meant to leave the customer's premises (LogicProof M0).",
        epilog="Stdlib only, offline. Review the output with the customer before it leaves the premises.",
    )
    p.add_argument("--inventory", required=True, help="inventory JSON from inventory.py")
    p.add_argument("--xref", default=None, help="optional xref CSV from xref.py")
    p.add_argument("--trace", default=None, help="optional trace JSON from trace.py")
    p.add_argument("--out", "-o", default="-", help="census JSON (default: stdout)")
    add_common_args(p)
    args = p.parse_args(argv)
    inv = read_json(args.inventory, args.max_bytes)
    if (inv.get("header") or {}).get("schema") != "lp-concierge-inventory/1":
        p.error("--inventory is not an inventory.py output")
    rows = read_csv(args.xref, args.max_bytes) if args.xref else None
    trace = read_json(args.trace, args.max_bytes) if args.trace else None
    body = build_census(inv, rows, trace)
    # Inputs are labelled generically: file names chosen on site may contain customer names.
    inputs = [{"path": label, "sha256": sha256_file(path), "bytes": os.path.getsize(path)}
              for label, path in (("inventory", args.inventory), ("xref", args.xref), ("trace", args.trace)) if path]
    header = {
        "tool": "census_export.py",
        "tool_version": TOOL_VERSION,
        "schema": SCHEMA,
        "inputs": inputs,
        "options": {},
        "disclaimer": "Anonymised statistics for product learning. Review with the customer before export.",
    }
    write_text(args.out, dumps_json(header, body))
    sys.stderr.write("census_export: anonymised counts written; review with the customer before it leaves the premises\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
