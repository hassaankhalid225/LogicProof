#!/usr/bin/env python3
"""impact.py - affected / not affected / unknown per safety function for one change set.

LogicProof M0 concierge tooling (ARCHITECTURE.md section 24.2). Python 3 standard library
only; no network, no telemetry. Decision support: the result SUGGESTS which safety functions
a change may affect, with the evidence path. The customer's safety engineer decides; the
vendor acceptance procedure (safety printout, compare, functional tests) still applies.

Input : --diff       diff JSON from diff.py
        --trace-old  trace JSON from trace.py, run on the xref of the BASELINE export
        --trace-new  trace JSON from trace.py, run on the xref of the CHANGED export
                     (both are needed: a change can add or remove a dependency)
        --sf-list    optional CSV: sf_id, name, plr, sensor, logic, actuator, tests
                     (the safety-function list from the customer's documents, step 1)
        --xref-new   optional xref CSV of the changed export, for the standard -> safety
                     check (changed standard networks that write tags read by safety code)
Output: JSON with, per safety function, status
        - affected:      a changed element lies in the traced influence set (path given);
        - unknown:       a change could not be read or compared (protected block, file the
                         scripts cannot read, tag table / data type change), so the effect
                         is unknown and must be checked by hand ("unknown widens");
        - not affected:  no changed element lies in the influence set traced in either version,
                         with a one-sentence reason (within the limits of this analysis);
        and per change, the safety functions it touches.

Example:
    python3 -I impact.py --diff diff.json --trace-old trace_baseline.json \\
        --trace-new trace_changed.json --sf-list sf_list.csv --xref-new xref_changed.csv \\
        --out impact.json
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from concierge_common import (  # noqa: E402
    add_common_args,
    dumps_json,
    input_record,
    make_header,
    parse_path,
    read_csv,
    read_json,
    write_text,
)
from concierge_graph import DATA_UNIT_KINDS, TABLE_UNIT_KINDS, Xref, net_label  # noqa: E402

SCHEMA = "lp-concierge-impact/1"
CONFIDENCE = {"catalogue": "high", "heuristic": "medium", "conservative": "conservative-include"}
NETWORK_CHANGES = {"network-added", "network-removed", "network-modified"}
UNIT_CHANGES = {"unit-added", "unit-removed", "attributes-changed", "interface-changed"}


class TraceView(object):
    """Lookups over one trace JSON."""

    def __init__(self, doc):
        self.sfs = {}
        for sf in doc.get("sfs", []):
            nets = {(n["unit"], n["network"]): n for n in sf["networks"]}
            self.sfs[sf["sf_id"]] = {
                "nets": nets,
                "units": set(sf.get("units", [])),
                "black_boxes": set(sf.get("black_boxes", [])),
                "tags": sf.get("tags", []),
                "doc": sf,
            }


def _hit(view, sf_id, unit, network):
    sf = view.sfs.get(sf_id)
    if sf is None or not network:
        return None
    return sf["nets"].get((unit, network))


def _unit_in_trace(view, sf_id, unit):
    sf = view.sfs.get(sf_id)
    return sf is not None and (unit in sf["units"] or unit in sf["black_boxes"])


def _db_read(view, sf_id, db_name):
    sf = view.sfs.get(sf_id)
    if sf is None:
        return None
    for t in sf["tags"]:
        first = parse_path(t["tag"])[0][0]
        if t["scope"] == "global" and first.casefold() == db_name.casefold():
            return t["tag"]
    return None


def _program_in_trace(view, sf_id, program):
    sf = view.sfs.get(sf_id)
    if sf is None:
        return False
    p = program.casefold()
    return any(u.casefold().startswith(p + "/") for u in sf["units"]) or any(
        t["scope"] == "local" and t["owner"].casefold() == p for t in sf["tags"]
    )


def assess(change, sf_id, old, new):
    """Return (status, evidence dict) of one change for one safety function."""
    ch = change["change"]
    if not change["semantic"]:
        return "none", None
    if change["certainty"] == "unknown":
        return "unknown", {"reason": "%s: %s" % (ch, change["detail"] or "effect cannot be determined")}
    if ch in ("file-added", "file-removed"):
        return "none", None  # its units appear as unit-added / unit-removed
    unit = change["unit"]
    if ch in NETWORK_CHANGES:
        for view, net, label in ((old, change["network_old"], "baseline"), (new, change["network_new"], "changed")):
            n = _hit(view, sf_id, unit, net)
            if n is not None:
                return "affected", {
                    "version": label,
                    "network": "%s/%s" % (unit, net),
                    "path": n["path"],
                    "path_networks": n.get("path_networks", []),
                    "confidence": CONFIDENCE.get(n["certainty"], "conservative-include"),
                }
        return "none", None
    if ch in UNIT_CHANGES:
        kind = change["unit_kind"]
        if kind in TABLE_UNIT_KINDS:
            return "unknown", {"reason": "%s of %s (%s): tag table or data type; which tags changed is not "
                               "resolved by M0" % (ch, unit, kind)}
        if kind in DATA_UNIT_KINDS:
            for view, label in ((old, "baseline"), (new, "changed")):
                t = _db_read(view, sf_id, unit)
                if t:
                    return "affected", {"version": label, "network": unit,
                                        "path": ["data block %s changed (%s); the trace reads %s" % (unit, ch, t)],
                                        "confidence": "medium"}
            return "none", None
        if kind == "Program":
            for view, label in ((old, "baseline"), (new, "changed")):
                if _program_in_trace(view, sf_id, unit):
                    return "affected", {"version": label, "network": unit,
                                        "path": ["program %s changed (%s: tags or attributes); the trace uses it" % (unit, ch)],
                                        "confidence": "conservative-include"}
            return "none", None
        for view, label in ((old, "baseline"), (new, "changed")):
            if _unit_in_trace(view, sf_id, unit):
                return "affected", {"version": label, "network": unit,
                                    "path": ["%s %s; the block is in the traced influence set" % (unit, ch)],
                                    "confidence": "high" if ch != "attributes-changed" else "medium"}
        return "none", None
    return "unknown", {"reason": "change type %s not handled by impact.py" % ch}


def std_to_safety(changes, xref):
    """Changed standard networks that write a tag read by a safety network."""
    out = []
    for c in changes:
        if c["change"] not in ("network-modified", "network-added") or not c["network_new"]:
            continue
        key = (c["unit"], c["network_new"])
        net = xref.networks.get(key)
        if net is None or net["safety"]:
            continue
        for wt, _ in sorted(net["writes"], key=lambda x: x[0].text):
            readers = sorted({k for _, k, _ in xref.readers_of(wt) if xref.networks[k]["safety"]})
            if readers:
                out.append({"change": c["id"], "network": net_label(key), "tag": wt.display(),
                            "safety_readers": [net_label(k) for k in readers]})
    return out


def build_impact(diff_path, trace_old_path, trace_new_path, sf_list_path, xref_new_path, max_bytes):
    diff = read_json(diff_path, max_bytes)
    old = TraceView(read_json(trace_old_path, max_bytes))
    new = TraceView(read_json(trace_new_path, max_bytes))
    sf_rows = {}
    if sf_list_path:
        for row in read_csv(sf_list_path, max_bytes):
            if (row.get("sf_id") or "").strip():
                sf_rows[row["sf_id"].strip()] = {k: (v or "").strip() for k, v in row.items() if k}
    sf_ids = sorted(set(old.sfs) | set(new.sfs) | set(sf_rows))
    changes = diff.get("changes", [])
    per_sf, per_change = [], {c["id"]: [] for c in changes}
    for sf in sf_ids:
        affected, unknown = [], []
        for c in changes:
            status, ev = assess(c, sf, old, new)
            if status == "affected":
                affected.append(dict(ev, change=c["id"], element=_element(c)))
                per_change[c["id"]].append({"sf_id": sf, "status": "affected"})
            elif status == "unknown":
                unknown.append(dict(ev, change=c["id"], element=_element(c)))
                per_change[c["id"]].append({"sf_id": sf, "status": "unknown"})
        traced = sf in old.sfs and sf in new.sfs
        limits = []
        for label, view in (("baseline", old), ("changed", new)):
            d = view.sfs.get(sf, {}).get("doc")
            if d is None:
                limits.append("no %s trace for this safety function" % label)
                continue
            if d.get("unknown_networks"):
                limits.append("%s trace passes %d network(s) with unknown constructs" % (label, len(d["unknown_networks"])))
            if d.get("black_boxes"):
                limits.append("%s trace stops at protected block(s): %s" % (label, ", ".join(d["black_boxes"])))
            if d.get("unresolved_calls"):
                limits.append("%s trace has unresolved call(s): %s" % (label, ", ".join(d["unresolved_calls"])))
            if d.get("outputs_without_writer"):
                limits.append("%s: output(s) with no writer in the export" % label)
        if affected:
            status, reason = "affected", "changed element(s) in the traced influence set: " + ", ".join(
                sorted({a["change"] for a in affected}))
        elif unknown or not traced:
            status = "unknown"
            reason = ("effect of change(s) %s cannot be determined by the scripts; check by hand"
                      % ", ".join(sorted({u["change"] for u in unknown}))) if unknown else \
                "safety function not traced in both versions"
        else:
            nb = len(old.sfs[sf]["nets"])
            nn = len(new.sfs[sf]["nets"])
            status = "not affected"
            reason = ("No changed element lies in the influence set traced for this safety function "
                      "(%d networks in the baseline, %d in the changed version), within the limits listed." % (nb, nn))
        per_sf.append({
            "sf_id": sf,
            "sf": sf_rows.get(sf, {}),
            "status": status,
            "reason": reason,
            "affected_by": affected,
            "unknown_by": unknown,
            "limits": limits,
            "suggested_retest": _retest(status, sf_rows.get(sf, {})),
        })
    s2s = []
    if xref_new_path:
        s2s = std_to_safety(changes, Xref.from_csv(xref_new_path, max_bytes))
    inputs = [input_record(os.path.basename(p), p) for p in (diff_path, trace_old_path, trace_new_path, sf_list_path, xref_new_path) if p]
    header = make_header("impact.py", inputs, SCHEMA, {"max_bytes": max_bytes})
    body = {
        "sfs": per_sf,
        "changes": [
            {"id": c["id"], "change": c["change"], "element": _element(c), "semantic": c["semantic"],
             "safety_unit": c["safety"], "sfs": per_change[c["id"]]}
            for c in changes
        ],
        "standard_to_safety": s2s,
        "summary": {
            "sfs_total": len(per_sf),
            "affected": sorted(s["sf_id"] for s in per_sf if s["status"] == "affected"),
            "unknown": sorted(s["sf_id"] for s in per_sf if s["status"] == "unknown"),
            "not_affected": sorted(s["sf_id"] for s in per_sf if s["status"] == "not affected"),
            "changes_total": len(changes),
        },
        "rule": "Conservative: an element whose effect cannot be determined counts as possibly "
        "affecting (status unknown), never as not affected. The customer's responsible person "
        "decides on the re-validation scope.",
    }
    return header, body


def _element(c):
    net = c["network_new"] or c["network_old"]
    if c["unit"]:
        return "%s/%s" % (c["unit"], net) if net else c["unit"]
    return c["file_new"] or c["file_old"]


def _retest(status, sf_row):
    tests = [t.strip() for t in (sf_row.get("tests") or "").replace(",", ";").split(";") if t.strip()]
    if status == "not affected":
        return {"repeat": [], "not_repeat_suggested": tests,
                "note": "suggestion only; the customer's safety engineer decides"}
    return {"repeat": tests, "not_repeat_suggested": [],
            "note": "suggestion only; the customer's safety engineer decides"
            + ("" if tests else "; no validation test IDs given for this safety function")}


def main(argv=None):
    p = argparse.ArgumentParser(
        description="Affected / not affected / unknown per safety function, with evidence paths "
        "(LogicProof M0). Suggestions only.",
        epilog="Stdlib only, offline. The customer's safety engineer decides on the re-validation scope.",
    )
    p.add_argument("--diff", required=True, help="diff JSON from diff.py")
    p.add_argument("--trace-old", required=True, help="trace JSON of the baseline export")
    p.add_argument("--trace-new", required=True, help="trace JSON of the changed export")
    p.add_argument("--sf-list", default=None, help="CSV: sf_id, name, plr, sensor, logic, actuator, tests")
    p.add_argument("--xref-new", default=None, help="xref CSV of the changed export (standard -> safety check)")
    p.add_argument("--out", "-o", default="-", help="impact JSON (default: stdout)")
    add_common_args(p)
    args = p.parse_args(argv)
    try:
        header, body = build_impact(args.diff, args.trace_old, args.trace_new, args.sf_list, args.xref_new, args.max_bytes)
    except (ValueError, KeyError) as exc:
        p.error(str(exc))
    write_text(args.out, dumps_json(header, body))
    s = body["summary"]
    sys.stderr.write(
        "impact: %d safety functions: affected %s; unknown %s; not affected %s\n"
        % (s["sfs_total"], s["affected"] or "-", s["unknown"] or "-", s["not_affected"] or "-")
    )
    return 0


if __name__ == "__main__":
    sys.exit(main())
