#!/usr/bin/env python3
"""trace.py - backward "who can influence this output" trace per safety function.

LogicProof M0 concierge tooling (ARCHITECTURE.md section 24.2). Python 3 standard library
only; no network, no telemetry. Decision support: the result is a DRAFT of the safety
function <-> code map. A person checks it against the TIA Portal / Studio 5000
cross-references (at least 3 safety functions) and corrects it with the customer's safety
engineer. Corrections are counted (CONCIERGE_PILOT.md step 3).

Input : --xref     xref CSV from xref.py
        --outputs  CSV with columns sf_id, tag [, scope, owner]
                   one row per safety output (actuator / F-DQ / STO tag) of a safety
                   function, written as in the program: "Q_STO_Drive1", "DB".member, or
                   a Logix tag such as SafeOut1. scope defaults to global; for a local
                   tag give scope=local and owner=<block or program>.
Output: JSON per safety function: networks that can influence the outputs (block/network
        level, conservative fixpoint) each with a path back to the output; tags met;
        boundaries (tags with no writer in the export: physical inputs, HMI, communication
        or data outside the export); black boxes (know-how / source protected); calls that
        could not be resolved; networks with unknown constructs.
        Optional --csv: one row per (safety function, network).

Conservative rules (unknown widens): see concierge_graph.py.

Example:
    python3 -I trace.py --xref xref_changed.csv --outputs sf_outputs.csv --out trace_changed.json
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from concierge_common import (  # noqa: E402
    TagKey,
    add_common_args,
    csv_text,
    dumps_json,
    input_record,
    make_header,
    parse_path,
    read_csv,
    write_text,
)
from concierge_graph import Xref, backward_trace  # noqa: E402

SCHEMA = "lp-concierge-trace/1"
CSV_COLUMNS = ["sf_id", "depth", "unit", "network", "unit_safety", "certainty", "unknown_constructs", "path"]


def load_outputs(path, max_bytes):
    sfs = {}
    for i, row in enumerate(read_csv(path, max_bytes), start=1):
        sf = (row.get("sf_id") or "").strip()
        tag = (row.get("tag") or "").strip()
        if not sf or not tag:
            raise ValueError("outputs row %d: sf_id and tag are required" % i)
        scope = (row.get("scope") or "global").strip() or "global"
        owner = (row.get("owner") or "").strip()
        if scope not in ("global", "local"):
            raise ValueError("outputs row %d: scope must be global or local" % i)
        parts = parse_path(tag)
        sfs.setdefault(sf, []).append(TagKey(scope, owner, parts, tag))
    return sfs


def build_trace(xref_path, outputs_path, max_bytes):
    xref = Xref.from_csv(xref_path, max_bytes)
    sfs = load_outputs(outputs_path, max_bytes)
    out = []
    for sf in sorted(sfs):
        res = backward_trace(xref, sfs[sf])
        outputs = sfs[sf]
        res["sf_id"] = sf
        res["outputs"] = [{"scope": t.scope, "owner": t.owner, "tag": t.text} for t in outputs]
        res["outputs_without_writer"] = [
            {"scope": t.scope, "owner": t.owner, "tag": t.text} for t in outputs if not xref.writers_of(t)
        ]
        res["counts"] = {
            "networks": len(res["networks"]),
            "networks_in_standard_units": sum(1 for n in res["networks"] if not n["unit_safety"]),
            "tags": len(res["tags"]),
            "boundaries": len(res["boundaries"]),
            "max_depth": max([n["depth"] for n in res["networks"]] or [0]),
        }
        out.append(res)
    header = make_header(
        "trace.py",
        [input_record(os.path.basename(xref_path), xref_path), input_record(os.path.basename(outputs_path), outputs_path)],
        SCHEMA,
        {"max_bytes": max_bytes},
    )
    body = {
        "sfs": out,
        "files_not_read": [{"file": f, "detail": d} for f, d in sorted(xref.bad_files)],
        "method": "Backward fixpoint over writer networks at block/network level. Includes callees of "
        "traced networks and callers of blocks whose local inputs have no writer. Unknown "
        "operand directions count as read and write. Draft only: check by hand.",
    }
    return header, body


def main(argv=None):
    p = argparse.ArgumentParser(
        description="Backward trace from safety outputs to every network that can influence them "
        "(LogicProof M0). Conservative; a draft for manual checking.",
        epilog="Stdlib only, offline. Decision support: check by hand against TIA cross-references.",
    )
    p.add_argument("--xref", required=True, help="xref CSV from xref.py")
    p.add_argument("--outputs", required=True, help="CSV: sf_id, tag [, scope, owner]")
    p.add_argument("--out", "-o", default="-", help="trace JSON (default: stdout)")
    p.add_argument("--csv", default=None, help="optional CSV, one row per safety function and network")
    add_common_args(p)
    args = p.parse_args(argv)
    try:
        header, body = build_trace(args.xref, args.outputs, args.max_bytes)
    except (ValueError, KeyError) as exc:
        p.error(str(exc))
    write_text(args.out, dumps_json(header, body))
    if args.csv:
        rows = []
        for sf in body["sfs"]:
            for n in sf["networks"]:
                rows.append(
                    {
                        "sf_id": sf["sf_id"],
                        "depth": n["depth"],
                        "unit": n["unit"],
                        "network": n["network"],
                        "unit_safety": "yes" if n["unit_safety"] else "no",
                        "certainty": n["certainty"],
                        "unknown_constructs": "yes" if n["unknown_constructs"] else "no",
                        "path": " <- ".join(reversed(n["path"])),
                    }
                )
        write_text(args.csv, csv_text(dict(header, schema="lp-concierge-trace-csv/1"), CSV_COLUMNS, rows))
    for sf in body["sfs"]:
        c = sf["counts"]
        sys.stderr.write(
            "trace %s: %d networks (%d in standard code), %d boundaries, %d black boxes, %d unknown networks\n"
            % (sf["sf_id"], c["networks"], c["networks_in_standard_units"], c["boundaries"],
               len(sf["black_boxes"]), len(sf["unknown_networks"]))
        )
    return 0


if __name__ == "__main__":
    sys.exit(main())
