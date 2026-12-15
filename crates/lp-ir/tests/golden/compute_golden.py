#!/usr/bin/env python3
"""Independent reference for the lp-ir golden test (stdlib only: hashlib, struct).

Rebuilds the semantic forms of the synthetic units in `tests/common/mod.rs` as plain Python
data, serialises them with its own RFC 8785 serialiser (sufficient for these values: no floats,
small integers), and hashes them with the IR-33 domain separation:

    H(kind, bytes) = SHA-256(b"LPIR/1\\x00" + kind + b"\\x00" + bytes)

Usage (from the repository root):
    python3 -I crates/lp-ir/tests/golden/compute_golden.py > crates/lp-ir/tests/golden/expected.txt
"""

import hashlib
import struct
import sys

# ----------------------------------------------------------------------------- canonical JSON


def _esc(s):
    out = ['"']
    for ch in s:
        o = ord(ch)
        if ch == '"':
            out.append('\\"')
        elif ch == "\\":
            out.append("\\\\")
        elif ch == "\b":
            out.append("\\b")
        elif ch == "\t":
            out.append("\\t")
        elif ch == "\n":
            out.append("\\n")
        elif ch == "\f":
            out.append("\\f")
        elif ch == "\r":
            out.append("\\r")
        elif o < 0x20:
            out.append("\\u%04x" % o)
        else:
            out.append(ch)
    out.append('"')
    return "".join(out)


def canon(v):
    """RFC 8785 for the JSON subset used here (keys sorted by UTF-16 code units)."""
    if v is None:
        return "null"
    if v is True:
        return "true"
    if v is False:
        return "false"
    if isinstance(v, int):
        assert -(2**53 - 1) <= v <= 2**53 - 1
        return str(v)
    if isinstance(v, str):
        return _esc(v)
    if isinstance(v, list):
        return "[" + ",".join(canon(x) for x in v) + "]"
    if isinstance(v, dict):
        keys = sorted(v.keys(), key=lambda k: k.encode("utf-16-be"))
        return "{" + ",".join(_esc(k) + ":" + canon(v[k]) for k in keys) + "}"
    raise TypeError(type(v))


def cbytes(v):
    return canon(v).encode("utf-8")


def H(kind, v):
    return hashlib.sha256(b"LPIR/1\x00" + kind.encode() + b"\x00" + cbytes(v)).hexdigest()


def sha256(b):
    return hashlib.sha256(b).hexdigest()


def sset(items):
    """Set: sorted by canonical UTF-8 bytes, duplicates removed."""
    seen = {}
    for x in items:
        seen[cbytes(x)] = x
    return [seen[k] for k in sorted(seen)]


def mset(items):
    """Multiset: sorted by canonical UTF-8 bytes."""
    return sorted(items, key=cbytes)


# ----------------------------------------------------------------------------- IR helpers

DEV = "dev:cpu0"
NR = {"unknown": "not-recorded"}


def unit_sik(name):
    return DEV + "/unit:::" + name


def export(v):
    return {"src": "export", "v": v}


def fact(src, v):
    return {"src": src, "v": v}


def loc_local(name, *fields):
    return {"root": {"k": "local", "name": name}, "sel": [{"k": "field", "name": f} for f in fields]}


def loc_tag(name):
    return {"root": {"k": "decl", "sik": DEV + "/tag:" + name}, "sel": []}


def loc_db(unit, *fields):
    return {"root": {"k": "db", "sik": unit_sik(unit)}, "sel": [{"k": "field", "name": f} for f in fields]}


def elementary(name, kind):
    return {"k": "elementary", "name": name, "kind": kind, "bits": NR}


def lit_bool(b):
    return {"k": "bool", "v": b, "ty": "BOOL"}


def const(lit):
    return {"k": "const", "lit": lit}


def read(loc):
    return {"k": "read", "loc": loc}


TRUE = const(lit_bool(True))
FALSE = const(lit_bool(False))


def decl(name, scope, ty, retentive=NR, safety=None, start=None, constant=False, attributes=None):
    d = {
        "name": name,
        "scope": scope,
        "type": ty,
        "retentive": retentive,
        "safety": safety or {"class": "unknown", "reason": "not-recorded"},
        "hmi": {"readable": NR, "writable": NR},
        "constant": constant,
        "attributes": attributes or {},
    }
    if start is not None:
        d["start"] = start
    return d


def op(kind, guard, widening=(), **fields):
    v = dict(fields)
    v["k"] = kind
    v["guard"] = guard
    v["widening"] = sorted(widening)
    return v


def reduce_order(n, pairs):
    """Transitive reduction of a DAG given as index pairs."""
    succ = {i: set() for i in range(n)}
    for a, b in pairs:
        succ[a].add(b)
    reach = {}
    for s in range(n):
        seen, stack = set(), list(succ[s])
        while stack:
            x = stack.pop()
            if x not in seen:
                seen.add(x)
                stack.extend(succ[x])
        reach[s] = seen
    return [(a, b) for a in range(n) for b in sorted(reach[a])
            if not any(c != b and b in reach[c] for c in reach[a])]


def network_sem(ops, order, language, content, labels=()):
    """Returns (op hashes, network semantic form)."""
    hashes = [H("op", o) for o in ops]
    if order == "seq":
        ops_v = hashes
        order_v = {"k": "seq"}
    else:
        ops_v = mset(hashes)
        pairs = [[hashes[a], hashes[b]] for a, b in reduce_order(len(ops), order)]
        order_v = {"k": "partial", "before": mset(pairs)}
    return hashes, {
        "content": content,
        "labels": sorted(labels),
        "language": language,
        "ops": ops_v,
        "order": order_v,
    }


def unit_sem(kind, number, language, safety, protection, interface, attributes, body):
    u = {
        "kind": kind,
        "number": number,
        "language": language,
        "safety": safety,
        "protection": protection,
        "interface": interface,
        "attributes": attributes,
    }
    if body is not None:
        u["body"] = body
    return u


LINES = []


def emit(kind, name, value, digest):
    LINES.append("%s\t%s\t%s\t%s" % (kind, name, canon(value), digest))


def emit_networks(unit_name, nets):
    """nets: list of (ops, network semantic form, hashes). Returns network.sem hashes."""
    out = []
    for ordinal, (ops, sem, hashes) in enumerate(nets, start=1):
        for i, o in enumerate(ops):
            emit("op", "%s/n%d/o%d" % (unit_name, ordinal, i), o, hashes[i])
        h = H("network.sem", sem)
        emit("network.sem", "%s/n%d" % (unit_name, ordinal), sem, h)
        out.append(h)
    return out


# ----------------------------------------------------------------------------- unit Main_Safety
# IR_SPEC §7.2 worked example (research/08 Excerpt A).


def main_safety():
    f_static = {"class": "safety", "reason": "owner:f-block"}
    iface = [decl(n, "static", elementary("Bool", "bool"), retentive=export(False), safety=f_static)
             for n in ("last_estop_clear", "last_reset", "faults_clear")]
    o0 = op("edge", TRUE, edge="falling", input=read(loc_tag("estop_clear")),
            mem=loc_local("last_estop_clear"))
    h0 = H("op", o0)
    o1 = op("assign", {"k": "result", "op": h0, "pin": "out"},
            target=loc_local("faults_clear"), value=FALSE)
    o2 = op("edge", TRUE, edge="rising", input=read(loc_tag("reset")), mem=loc_local("last_reset"))
    h2 = H("op", o2)
    o3 = op("assign", {"k": "result", "op": h2, "pin": "out"},
            target=loc_local("faults_clear"), value=TRUE)
    conj = {"k": "nary", "op": "and",
            "args": mset([read(loc_db("DataToSafety", "run")), read(loc_local("faults_clear"))])}
    o4 = op("assign", TRUE, target=loc_db("DataFromSafety", "running"), value=conj)
    o5 = op("assign", TRUE, target=loc_tag("interlock"), value=conj)
    ops = [o0, o1, o2, o3, o4, o5]
    hashes, sem = network_sem(ops, [(0, 1), (2, 3)], export("FBD"), {"k": "graph"})
    nets = emit_networks("Main_Safety", [(ops, sem, hashes)])
    u = unit_sem("FB", export(1), export("FBD"), {"class": "safety", "reason": "language:F_FBD"},
                 export("none"), iface,
                 {"ProgrammingLanguage": {"class": "semantic", "v": "F_FBD"}},
                 {"k": "networks", "networks": nets})
    return u


# ----------------------------------------------------------------------------- unit Scale (SCL)


def scale():
    iface = [
        decl("in1", "input", elementary("Real", "real")),
        decl("out", "output", elementary("Real", "real"), retentive=export(False)),
        decl("count", "inout", elementary("Int", "int"), retentive=fact("inferred", True)),
        decl("delay", "temp", elementary("Time", "time"),
             start=export({"k": "duration", "ns": "0", "ty": "Time"})),
    ]
    half_bits = struct.unpack(">I", struct.pack(">f", 0.5))[0]
    half = {"k": "real32", "bits": "0x%08x" % half_bits, "ty": "Real"}
    o0 = op("assign", TRUE, target=loc_local("out"),
            value={"k": "binary", "op": "mul", "l": read(loc_local("in1")), "r": const(half)})
    one = {"k": "int", "v": "1", "ty": "Int"}  # spelling 16#1 is presentation
    o1 = op("assign", TRUE, target=loc_local("count"),
            value={"k": "nary", "op": "add", "args": mset([read(loc_local("count")), const(one)])})
    ms500 = {"k": "duration", "ns": str(500 * 10**6), "ty": "Time"}
    o2 = op("assign", TRUE, target=loc_local("delay"), value=const(ms500))
    ops = [o0, o1, o2]
    hashes, sem = network_sem(ops, "seq", export("SCL"), {"k": "text"})
    nets = emit_networks("Scale", [(ops, sem, hashes)])
    return unit_sem("FC", export(2), export("SCL"), {"class": "standard", "reason": "language:SCL"},
                    export("none"), iface, {}, {"k": "networks", "networks": nets})


# ----------------------------------------------------------------------------- unit Vendor_Lib (KHP)


def khp():
    iface = [decl("enable", "input", elementary("Bool", "bool"))]
    body = {"k": "opaque", "reason": "know-how-protected", "operands": {"unknown": "invisible"},
            "content": "invisible"}
    return unit_sem("FB", export(100), {"unknown": "know-how-protected"},
                    {"class": "unknown", "reason": "know-how-protected"},
                    export("know-how-protected"), iface, {}, body)


# ----------------------------------------------------------------------------- unit DataToSafety (DB)


def db():
    iface = [decl("run", "db_member", elementary("Bool", "bool"), retentive=export(False),
                  start=export(lit_bool(False)))]
    return unit_sem("GLOBAL_DB", export(5), export("DATA"),
                    {"class": "standard", "reason": "language:DB"}, export("none"), iface, {}, None)


# ----------------------------------------------------------------------------- unit Main (OB)


def main_ob():
    not_supplied = {"k": "not-supplied"}
    o0 = op("call", TRUE, callee={"k": "unit", "sik": unit_sik("Vendor_Lib")},
            instance=loc_db("Vendor_Lib_DB"),
            **{"in": {"enable": read(loc_tag("enable"))}, "inout": {}, "out": {"done": not_supplied},
               "en": TRUE})
    top = {"root": {"k": "pseudo", "kind": "top", "key": ""}, "sel": []}
    o1 = op("opaque", TRUE, widening=["catalogue-default"], reason="unknown-instruction",
            reads=sset([loc_tag("enable"), top]), writes=sset([loc_tag("lamp")]),
            state={"root": {"k": "pseudo", "kind": "state", "key": "n1.o1"}, "sel": []},
            content="visible")
    ops1 = [o0, o1]
    h1, sem1 = network_sem(ops1, [], export("LAD"), {"k": "graph"})
    h2, sem2 = network_sem([], [], export("LAD"), {"k": "empty"})
    nets = emit_networks("Main", [(ops1, sem1, h1), ([], sem2, h2)])
    return unit_sem("OB", export(1), export("LAD"), {"class": "standard", "reason": "language:LAD"},
                    export("none"), [], {}, {"k": "networks", "networks": nets})


# ----------------------------------------------------------------------------- project + snapshot


def main():
    units = {}
    for name, build in [("Main_Safety", main_safety), ("Scale", scale), ("Vendor_Lib", khp),
                        ("DataToSafety", db), ("Main", main_ob)]:
        u = build()
        h = H("unit.sem", u)
        emit("unit.sem", name, u, h)
        units[unit_sik(name)] = h
    tags = {DEV + "/tag:" + n: decl(n, "global_tag", elementary("Bool", "bool"))
            for n in ("estop_clear", "reset", "interlock", "enable", "lamp")}
    task = {"kind": fact("inferred", "program-cycle"), "priority": NR, "period_ns": NR,
            "roots": export([unit_sik("Main")]), "class": export("standard"), "restart_only": False}
    rtg = {"calling_task": NR, "main_block": fact("user", unit_sik("Main_Safety")),
           "cycle_time_ns": NR, "f_monitoring_time_ns": NR, "members": [unit_sik("Main_Safety")],
           "signature": NR}
    device = {
        "processor_type": NR,
        "safety_level": NR,
        "safety_info": {},
        "signatures": [],
        "process_image": fact("default", "scan-start-in/scan-end-out"),
        "units": units,
        "tags": tags,
        "tasks": {DEV + "/task:Main": task},
        "runtime_groups": {DEV + "/rtg:RTG1": rtg},
    }
    project = {"vendor": "siemens", "devices": {DEV: device}}
    emit("project.sem", "project", project, H("project.sem", project))

    paths = ["blocks/Main_Safety.xml", "blocks/Main.xml"]
    entries = [[p, sha256(p.encode())] for p in sorted(paths, key=lambda p: p.encode())]
    emit("snapshot", "snapshot", entries, H("snapshot", entries))
    sys.stdout.write("\n".join(LINES) + "\n")


if __name__ == "__main__":
    main()
