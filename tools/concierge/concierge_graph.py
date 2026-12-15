"""Cross-reference model and backward trace, shared by xref.py, trace.py, impact.py and
census_export.py.

M0 throw-away tooling (ARCHITECTURE.md section 24). Python 3 standard library only.

The model works at block/network level and is conservative on purpose:
- a network that writes any part of a tag path counts as a writer of the whole path and of
  every member of it (prefix overlap, case-insensitive, variable index matches any index);
- a network in the trace pulls in everything it reads, every block it calls (all networks of
  the callee) and, when it reads block-local data that nothing in the block writes (input
  parameters), every network that calls the block;
- operands recorded "rw" (direction unknown) count as both read and written.
The trace therefore over-approximates. It is a draft for a human to check against the TIA /
Studio 5000 cross-references, never a final answer.
"""

from collections import defaultdict

from concierge_common import TagKey, parse_path

XREF_COLUMNS = [
    "row_kind",
    "file",
    "unit",
    "unit_kind",
    "unit_safety",
    "network",
    "tag_scope",
    "tag_owner",
    "tag",
    "mode",
    "certainty",
    "detail",
]
ROW_ORDER = {"file": 0, "unit": 1, "network": 2, "access": 3, "call": 4}
DATA_UNIT_KINDS = {"GlobalDB", "InstanceDB"}
TABLE_UNIT_KINDS = {"PlcTagTable", "PlcStruct", "ControllerTags"}


def xref_rows(results):
    """Turn reader results (concierge_formats.parse_folder) into xref CSV rows."""
    rows = []
    for r in results:
        if r["status"] in ("rejected", "unsupported", "reader-error"):
            rows.append({"row_kind": "file", "file": r["path"], "detail": "%s: %s" % (r["status"], r["reason"])})
        for u in r["units"]:
            flags = []
            if u["protected"]:
                flags.append("protected")
            if u["context_only"]:
                flags.append("context-only")
            base = {
                "file": u["file"],
                "unit": u["name"],
                "unit_kind": u["kind"],
                "unit_safety": "yes" if u["safety"] else "no",
            }
            rows.append(dict(base, row_kind="unit", tag=u["call_name"], detail=";".join(flags)))
            for n in u["networks"]:
                rows.append(
                    dict(
                        base,
                        row_kind="network",
                        network=n["id"],
                        certainty="unknown" if n["unknown_count"] else "",
                        detail=n["language"],
                    )
                )
                for a in n["accesses"]:
                    rows.append(
                        dict(
                            base,
                            row_kind="access",
                            network=n["id"],
                            tag_scope=a["scope"],
                            tag_owner=a["owner"],
                            tag=a["tag"],
                            mode=a["mode"],
                            certainty=a["certainty"],
                            detail=a["via"],
                        )
                    )
                for c in n["calls"]:
                    rows.append(dict(base, row_kind="call", network=n["id"], tag=c["callee"], detail=c["type"]))
    return sort_rows(rows)


def sort_rows(rows):
    def key(r):
        return (
            r.get("file", ""),
            r.get("unit", ""),
            _net_sort(r.get("network", "")),
            ROW_ORDER.get(r.get("row_kind", ""), 9),
            r.get("tag_scope", ""),
            r.get("tag_owner", ""),
            r.get("tag", ""),
            r.get("mode", ""),
            r.get("certainty", ""),
            r.get("detail", ""),
        )

    return sorted(rows, key=key)


def _net_sort(nid):
    """Sort NW2 before NW10."""
    head = nid.rstrip("0123456789")
    tail = nid[len(head):]
    return (head, int(tail) if tail else -1, nid)


class Xref(object):
    """Index over xref rows: writers/readers per tag, calls, units and networks."""

    def __init__(self, rows):
        self.units = {}
        self.networks = {}
        self.bad_files = []
        self.writers = defaultdict(list)
        self.readers = defaultdict(list)
        self.units_by_call = defaultdict(list)
        self.callers = defaultdict(set)
        for r in rows:
            kind = r.get("row_kind", "")
            if kind == "file":
                self.bad_files.append((r.get("file", ""), r.get("detail", "")))
            elif kind == "unit":
                u = {
                    "unit": r["unit"],
                    "kind": r.get("unit_kind", ""),
                    "safety": r.get("unit_safety") == "yes",
                    "file": r.get("file", ""),
                    "call_name": r.get("tag", "") or r["unit"],
                    "protected": "protected" in (r.get("detail") or "").split(";"),
                    "networks": [],
                }
                self.units[r["unit"]] = u
                self.units_by_call[u["call_name"].casefold()].append(r["unit"])
            elif kind == "network":
                key = (r["unit"], r["network"])
                self.networks[key] = {
                    "unit": r["unit"],
                    "network": r["network"],
                    "file": r.get("file", ""),
                    "safety": r.get("unit_safety") == "yes",
                    "language": r.get("detail", ""),
                    "unknown": r.get("certainty") == "unknown",
                    "reads": [],
                    "writes": [],
                    "calls": [],
                }
                if r["unit"] in self.units:
                    self.units[r["unit"]]["networks"].append(r["network"])
            elif kind == "access":
                key = (r["unit"], r["network"])
                net = self.networks.get(key)
                if net is None:
                    continue
                tag = TagKey(r["tag_scope"], r.get("tag_owner", ""), parse_path(r["tag"]), r["tag"])
                cert = r.get("certainty", "")
                if "r" in r["mode"]:
                    net["reads"].append((tag, cert))
                    self.readers[tag.bucket()].append((tag, key, cert))
                if "w" in r["mode"]:
                    net["writes"].append((tag, cert))
                    self.writers[tag.bucket()].append((tag, key, cert))
            elif kind == "call":
                key = (r["unit"], r["network"])
                if key in self.networks:
                    self.networks[key]["calls"].append(r.get("tag", ""))
                    self.callers[r.get("tag", "").casefold()].add(key)

    @classmethod
    def from_csv(cls, path, max_bytes):
        from concierge_common import read_csv

        return cls(read_csv(path, max_bytes))

    def writers_of(self, tag):
        return [(t, k, c) for (t, k, c) in self.writers.get(tag.bucket(), []) if t.overlaps(tag)]

    def readers_of(self, tag):
        return [(t, k, c) for (t, k, c) in self.readers.get(tag.bucket(), []) if t.overlaps(tag)]


def net_label(key):
    return "%s/%s" % key


def tag_summary(xref):
    """One row per distinct tag text: writers, readers and standard/safety flags."""
    tags = {}
    for bucket in list(xref.readers) + list(xref.writers):
        for t, _, _ in xref.readers.get(bucket, []) + xref.writers.get(bucket, []):
            tags.setdefault(t.ident(), t)
    rows = []
    for ident in sorted(tags):
        t = tags[ident]
        writers = sorted({k for _, k, _ in xref.writers_of(t)})
        readers = sorted({k for _, k, _ in xref.readers_of(t)})
        w_safety = any(xref.networks[k]["safety"] for k in writers)
        w_std = any(not xref.networks[k]["safety"] for k in writers)
        r_safety = any(xref.networks[k]["safety"] for k in readers)
        rows.append(
            {
                "tag_scope": t.scope,
                "tag_owner": t.owner,
                "tag": t.text,
                "writers": "; ".join(net_label(k) for k in writers),
                "readers": "; ".join(net_label(k) for k in readers),
                "read_by_safety": "yes" if r_safety else "no",
                "written_by_safety": "yes" if w_safety else "no",
                "written_by_standard": "yes" if w_std else "no",
                "no_writer_in_export": "yes" if not writers else "no",
                "standard_to_safety": "yes" if (r_safety and w_std) else "no",
            }
        )
    return rows


TAG_SUMMARY_COLUMNS = [
    "tag_scope",
    "tag_owner",
    "tag",
    "writers",
    "readers",
    "read_by_safety",
    "written_by_safety",
    "written_by_standard",
    "no_writer_in_export",
    "standard_to_safety",
]


def backward_trace(xref, outputs):
    """Backward 'who can influence these outputs' trace to a fixpoint.

    outputs: list of TagKey. Returns a dict with networks (each with a path back to an
    output), tags, boundaries (no writer in the export), black boxes, unresolved calls and
    networks with unknown constructs.
    """
    nets = {}
    tags = {}
    boundaries = {}
    black_boxes = set()
    unresolved = set()
    expanded_callers = set()
    frontier = []
    for t in outputs:
        if t.ident() not in tags:
            tags[t.ident()] = {"tag": t, "depth": 0, "parent": None}
            frontier.append(("tag", t.ident()))

    def add_net(key, depth, reason, parent, cert):
        if key in nets or key not in xref.networks:
            return False
        nets[key] = {"depth": depth, "reason": reason, "parent": parent, "certainty": cert}
        return True

    # depth: number of networks between a network and the output (1 = writes the output).
    while frontier:
        nxt = []
        for kind, ident in sorted(frontier, key=lambda x: (x[0], str(x[1]))):
            if kind == "tag":
                t = tags[ident]["tag"]
                ws = xref.writers_of(t)
                if not ws:
                    boundaries[ident] = t
                depth = tags[ident]["depth"] + 1
                for wt, key, cert in sorted(ws, key=lambda x: (x[1], x[0].text, x[2])):
                    if add_net(key, depth, "writes " + wt.display(), ("tag", ident), cert):
                        nxt.append(("net", key))
            else:
                key = ident
                net = xref.networks[key]
                depth = nets[key]["depth"]
                unit = xref.units.get(net["unit"], {})
                for rt, _ in sorted(net["reads"], key=lambda x: (x[0].text, x[1])):
                    if rt.ident() not in tags:
                        tags[rt.ident()] = {"tag": rt, "depth": depth, "parent": key}
                        nxt.append(("tag", rt.ident()))
                for callee in sorted(set(net["calls"])):
                    targets = xref.units_by_call.get(callee.casefold(), [])
                    if not targets:
                        unresolved.add(callee)
                    for tu in sorted(targets):
                        tinfo = xref.units[tu]
                        if tinfo["protected"]:
                            black_boxes.add(tu)
                        for nid in tinfo["networks"]:
                            if add_net((tu, nid), depth + 1, "is called by " + net_label(key), ("net", key), "catalogue"):
                                nxt.append(("net", (tu, nid)))
                # Block-local data with no writer inside the block: it comes from the callers
                # (input parameters). Pull in every network that calls this block.
                if unit and net["unit"] not in expanded_callers:
                    for rt, _ in net["reads"]:
                        if rt.scope == "local" and rt.owner.casefold() == net["unit"].casefold() and not xref.writers_of(rt):
                            expanded_callers.add(net["unit"])
                            for ck in sorted(xref.callers.get(unit["call_name"].casefold(), [])):
                                if add_net(ck, depth + 1, "calls %s (parameters)" % net["unit"], ("net", key), "conservative"):
                                    nxt.append(("net", ck))
                            break
        frontier = nxt

    def path_of(key, labels_only=False):
        steps, cur, guard = [], ("net", key), 0
        while cur is not None and guard < 10000:
            guard += 1
            if cur[0] == "net":
                info = nets[cur[1]]
                steps.append(net_label(cur[1]) if labels_only else "%s %s" % (net_label(cur[1]), info["reason"]))
                cur = info["parent"]
            else:
                info = tags[cur[1]]
                if info["parent"] is None:
                    if not labels_only:
                        steps.append("output " + info["tag"].display())
                    cur = None
                else:
                    cur = ("net", info["parent"])
        return steps

    out_nets = []
    for key in sorted(nets, key=lambda k: (nets[k]["depth"], k)):
        n = xref.networks[key]
        out_nets.append(
            {
                "unit": key[0],
                "network": key[1],
                "file": n["file"],
                "unit_safety": n["safety"],
                "depth": nets[key]["depth"],
                "certainty": nets[key]["certainty"],
                "unknown_constructs": n["unknown"],
                "path": path_of(key),
                "path_networks": path_of(key, labels_only=True),
            }
        )
    return {
        "networks": out_nets,
        "tags": [
            {"scope": v["tag"].scope, "owner": v["tag"].owner, "tag": v["tag"].text, "depth": v["depth"]}
            for _, v in sorted(tags.items(), key=lambda kv: (kv[1]["depth"], kv[0]))
        ],
        "boundaries": [
            {"scope": t.scope, "owner": t.owner, "tag": t.text} for _, t in sorted(boundaries.items())
        ],
        "black_boxes": sorted(black_boxes),
        "unresolved_calls": sorted(unresolved),
        "unknown_networks": sorted(net_label(k) for k in nets if xref.networks[k]["unknown"]),
        "units": sorted({k[0] for k in nets}),
    }
