#!/usr/bin/env python3
"""xref.py - tag cross-reference of one export folder (who writes, who reads).

LogicProof M0 concierge tooling (ARCHITECTURE.md section 24.2). Python 3 standard library
only; no network, no telemetry. Decision support: check at least 3 safety functions by hand
against the TIA Portal / Studio 5000 cross-references before using the result.

Input : the same export folder as inventory.py.
Output: --out      CSV, one row per unit, network, operand access and block call
                   (the input of trace.py). Columns:
                   row_kind, file, unit, unit_kind, unit_safety, network,
                   tag_scope, tag_owner, tag, mode (r|w|rw), certainty, detail
        --by-tag   optional CSV, one row per tag: writer networks, reader networks and the
                   flags read_by_safety / written_by_standard / standard_to_safety
                   (compare with the "standard tags read by the safety program" list in the
                   Siemens safety summary).

certainty: catalogue (direction from a pin/parameter table), heuristic (from a naming or
syntax rule), conservative (direction unknown: recorded as read AND written).
CSV files start with '# ' comment lines: tool, version and the SHA-256 of every input file.

Example:
    python3 -I xref.py exports/changed --out xref_changed.csv --by-tag xref_changed_by_tag.csv
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from concierge_common import add_common_args, csv_text, make_header, write_text  # noqa: E402
from concierge_formats import parse_folder  # noqa: E402
from concierge_graph import TAG_SUMMARY_COLUMNS, XREF_COLUMNS, Xref, tag_summary, xref_rows  # noqa: E402

SCHEMA = "lp-concierge-xref/1"


def build_xref(export_dir, max_bytes):
    results, skipped = parse_folder(export_dir, max_bytes)
    rows = xref_rows(results)
    for s in skipped:
        rows.insert(0, {"row_kind": "file", "file": s, "detail": "skipped: symbolic link or special file"})
    header = make_header(
        "xref.py",
        [{"path": r["path"], "sha256": r["sha256"], "bytes": r["bytes"]} for r in results],
        SCHEMA,
        {"max_bytes": max_bytes},
    )
    return header, rows


def main(argv=None):
    p = argparse.ArgumentParser(
        description="Tag cross-reference (writer and reader networks per tag) of an export "
        "folder (LogicProof M0).",
        epilog="Stdlib only, offline. Decision support: check by hand against TIA cross-references.",
    )
    p.add_argument("export_dir", help="folder with the customer's exports")
    p.add_argument("--out", "-o", default="-", help="xref CSV (default: stdout)")
    p.add_argument("--by-tag", default=None, help="optional per-tag summary CSV")
    add_common_args(p)
    args = p.parse_args(argv)
    if not os.path.isdir(args.export_dir):
        p.error("not a folder: %s" % args.export_dir)
    header, rows = build_xref(args.export_dir, args.max_bytes)
    write_text(args.out, csv_text(header, XREF_COLUMNS, rows))
    summary = tag_summary(Xref(rows))
    if args.by_tag:
        h2 = dict(header, schema="lp-concierge-xref-by-tag/1")
        write_text(args.by_tag, csv_text(h2, TAG_SUMMARY_COLUMNS, summary))
    n_access = sum(1 for r in rows if r["row_kind"] == "access")
    n_bad = sum(1 for r in rows if r["row_kind"] == "file")
    n_s2s = sum(1 for r in summary if r["standard_to_safety"] == "yes")
    sys.stderr.write(
        "xref: %d access rows, %d distinct tags, %d tags written by standard and read by safety, "
        "%d files not read\n" % (n_access, len(summary), n_s2s, n_bad)
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
