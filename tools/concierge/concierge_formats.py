"""Readers for exported PLC projects: SimaticML, SIMATIC SD and Rockwell L5X.

M0 throw-away tooling (ARCHITECTURE.md section 24). Python 3 standard library only.

Every reader turns one exported file into a neutral model:

    file   -> {path, sha256, bytes, format, status, reason, meta, units, unknown}
    unit   -> {kind, name, call_name, language, safety, protected, networks, ...}
    network-> {id, ordinal, language, constructs, accesses, calls, hash_full, hash_sem}
    access -> {scope, owner, tag, mode r|w|rw, certainty, via}

Rules the readers follow:
- "Unknown widens": a construct the reader does not understand is listed in `unknown`, and
  every operand it touches is recorded as read AND written (certainty "conservative").
  Nothing is dropped silently.
- certainty: "catalogue" (direction from a pin/parameter table), "heuristic" (direction from
  a naming or syntax rule), "conservative" (direction unknown, recorded as rw).
- Format facts come from docs/research/02-plc-formats.md and 08-format-samples.md. Facts not
  confirmed there are marked UNVERIFIED in comments.
- Nothing here computes or checks F-signatures or Rockwell safety signatures.
"""

import os
import re
from collections import Counter

from concierge_common import (
    InputRejected,
    TagKey,
    canonical_xml,
    decode_text,
    format_path,
    local_name,
    namespace_of,
    parse_xml_bytes,
    read_limited,
    sha256_bytes,
)

FMT_SIMATICML = "simaticml"
FMT_SD = "simatic-sd"
FMT_SD_RES = "simatic-sd-res"
FMT_L5X = "l5x"
FMT_UNKNOWN = "unknown"

CERT_CATALOGUE = "catalogue"
CERT_HEURISTIC = "heuristic"
CERT_CONSERVATIVE = "conservative"


# ======================================================================================
# Model helpers
# ======================================================================================


class Ctx(object):
    """Per-file collector for units and unknown constructs."""

    def __init__(self, path):
        self.path = path
        self.units = []
        self.unknowns = []
        self.meta = {}

    def unknown(self, kind, name, note="", unit=None, network=None):
        self.unknowns.append(
            {
                "file": self.path,
                "unit": unit or "",
                "network": network or "",
                "kind": kind,
                "name": name,
                "note": note,
            }
        )


class Unit(object):
    def __init__(self, ctx, fmt, kind, name, call_name=None):
        self.ctx = ctx
        self.fmt = fmt
        self.kind = kind
        self.name = name
        self.call_name = call_name if call_name is not None else name
        self.number = ""
        self.language = ""
        self.safety = False
        self.safety_evidence = []
        self.protected = False
        self.protection_evidence = []
        self.context_only = False
        self.networks = []
        self.hash_attrs = ""
        self.hash_interface = ""
        self.hash_interface_full = ""

    def new_network(self, nid, language):
        net = Network(self, nid, len(self.networks) + 1, language)
        self.networks.append(net)
        return net

    def to_dict(self):
        calls = sorted({c for n in self.networks for c in n.calls})
        return {
            "file": self.ctx.path,
            "format": self.fmt,
            "kind": self.kind,
            "name": self.name,
            "call_name": self.call_name,
            "number": self.number,
            "language": self.language,
            "safety": self.safety,
            "safety_evidence": sorted(set(self.safety_evidence)),
            "protected": self.protected,
            "protection_evidence": sorted(set(self.protection_evidence)),
            "context_only": self.context_only,
            "hash_attrs": self.hash_attrs,
            "hash_interface": self.hash_interface,
            "hash_interface_full": self.hash_interface_full,
            "calls": [{"callee": c[0], "type": c[1]} for c in calls],
            "networks": [n.to_dict() for n in self.networks],
        }


class Network(object):
    def __init__(self, unit, nid, ordinal, language):
        self.unit = unit
        self.id = nid
        self.ordinal = ordinal
        self.language = language
        self.constructs = Counter()
        self.accesses = set()
        self.calls = set()
        self.unknown_count = 0
        self.hash_full = ""
        self.hash_sem = ""

    def add(self, tag, mode, certainty, via=""):
        if tag is None:
            return
        self.accesses.add((tag.scope, tag.owner, tag.text, mode, certainty, via))

    def unknown(self, kind, name, note=""):
        self.unknown_count += 1
        self.unit.ctx.unknown(kind, name, note, unit=self.unit.name, network=self.id)

    def to_dict(self):
        return {
            "id": self.id,
            "ordinal": self.ordinal,
            "language": self.language,
            "constructs": dict(sorted(self.constructs.items())),
            "accesses": [
                {"scope": a[0], "owner": a[1], "tag": a[2], "mode": a[3], "certainty": a[4], "via": a[5]}
                for a in sorted(self.accesses)
            ],
            "calls": [{"callee": c[0], "type": c[1]} for c in sorted(self.calls)],
            "unknown_count": self.unknown_count,
            "hash_full": self.hash_full,
            "hash_sem": self.hash_sem,
        }


def _children(elem, name=None):
    return [c for c in elem if isinstance(c.tag, str) and (name is None or local_name(c.tag) == name)]


def _child(elem, name):
    for c in elem:
        if isinstance(c.tag, str) and local_name(c.tag) == name:
            return c
    return None


def _merge_mode(modes):
    s = set("".join(modes))
    if "r" in s and "w" in s:
        return "rw"
    return "w" if "w" in s else "r"


# ======================================================================================
# Entry point
# ======================================================================================


def parse_file(root_dir, relpath, max_bytes):
    """Read one exported file. Never raises for bad input: problems go into the result."""
    full = os.path.join(root_dir, *relpath.split("/"))
    ctx = Ctx(relpath)
    result = {
        "path": relpath,
        "sha256": "",
        "bytes": os.path.getsize(full),
        "format": FMT_UNKNOWN,
        "status": "parsed",
        "reason": "",
    }
    ext = os.path.splitext(relpath)[1].lower()
    try:
        data = read_limited(full, max_bytes)
        result["sha256"] = sha256_bytes(data)
        if ext == ".s7dcl":
            result["format"] = FMT_SD
            parse_sd(ctx, decode_text(data))
        elif ext == ".s7res":
            result["format"] = FMT_SD_RES
            # Multilingual texts (YAML per the V21 help; some samples are XML '<root />',
            # research/08 section 2). Texts only, no logic: hashed and counted, not parsed.
            text = decode_text(data)
            ctx.meta["text_lines"] = len([ln for ln in text.splitlines() if ln.strip()])
        elif ext in (".xml", ".l5x"):
            root = parse_xml_bytes(data)
            rname = local_name(root.tag)
            if rname == "RSLogix5000Content" or ext == ".l5x":
                result["format"] = FMT_L5X
                parse_l5x(ctx, root)
            elif rname == "Document" or rname.startswith("SW."):
                result["format"] = FMT_SIMATICML
                parse_simaticml(ctx, root)
            else:
                result["status"] = "unsupported"
                result["reason"] = "XML root element not recognised"
                ctx.unknown("unknown-format", "xml-root", "root element is not Document/RSLogix5000Content")
        else:
            result["status"] = "unsupported"
            result["reason"] = "file type not read by the M0 scripts (hashed only)"
            ctx.unknown("unknown-format", ext or "(no extension)", "file hashed but not read")
    except InputRejected as exc:
        if not result["sha256"]:
            result["sha256"] = _safe_hash(full)
        result["status"] = "rejected"
        result["reason"] = str(exc)
        ctx.unknown("rejected", "file", str(exc))
        ctx.units = []
    except Exception as exc:  # a reader bug must not hide a file: report it as unread
        if not result["sha256"]:
            result["sha256"] = _safe_hash(full)
        result["status"] = "reader-error"
        result["reason"] = "%s: %s" % (type(exc).__name__, exc)
        ctx.unknown("reader-error", type(exc).__name__, str(exc))
        ctx.units = []
    result["meta"] = ctx.meta
    result["units"] = [u.to_dict() for u in ctx.units]
    result["unknown"] = sorted(ctx.unknowns, key=lambda d: (d["unit"], d["network"], d["kind"], d["name"], d["note"]))
    if result["unknown"] and result["status"] == "parsed":
        result["status"] = "parsed-with-unknowns"
    return result


def _safe_hash(full):
    from concierge_common import sha256_file

    try:
        return sha256_file(full)
    except OSError:
        return ""


def parse_folder(root_dir, max_bytes):
    """Read every file below root_dir. Returns (file results, skipped paths)."""
    from concierge_common import scan_folder

    files, skipped = scan_folder(root_dir)
    return [parse_file(root_dir, rel, max_bytes) for rel in files], skipped


# ======================================================================================
# SimaticML (TIA Portal Openness XML)
# ======================================================================================

SIEMENS_NS = "http://www.siemens.com/automation/Openness/SW/"

# Namespace families and versions observed in public exports (research/08 section 1.1).
# A version not listed here is reported as "unobserved-namespace-version" and still read.
OBSERVED_NS = {
    "Interface": {"v3", "v4", "v5"},
    "NetworkSource/FlgNet": {"v3", "v4", "v5"},
    "NetworkSource/StructuredText": {"v2", "v3", "v4"},
    "NetworkSource/StatementList": {"v5"},  # seen only in a synthetic V21 file (research/08 1.3)
    "NetworkSource/Graph": {"v4"},  # UNVERIFIED: URI shape inferred from research/08 table
}

BLOCK_ELEMENTS = {
    "SW.Blocks.FB": "FB",
    "SW.Blocks.FC": "FC",
    "SW.Blocks.OB": "OB",
    "SW.Blocks.GlobalDB": "GlobalDB",
    "SW.Blocks.InstanceDB": "InstanceDB",
    "SW.Types.PlcStruct": "PlcStruct",
    "SW.Tags.PlcTagTable": "PlcTagTable",
}

CONSTANT_SCOPES = {"LiteralConstant", "TypedConstant", "LocalConstant", "GlobalConstant"}
KNOWN_SCOPES = CONSTANT_SCOPES | {"LocalVariable", "GlobalVariable", "Label", "Call"}

# Part names observed in research/08 section 1.2.
F_SYSTEM_PARTS = {"ESTOP1", "FDBACK", "ACK_GL", "ACK_OP", "TWO_H_EN"}
KNOWN_PARTS = {
    "Contact", "Coil", "SCoil", "RCoil", "A", "O", "Not",
    "PContact", "NContact", "PBox", "NBox", "R_TRIG",
    "Sr", "Rs", "TON", "TOF", "TP", "CTU",
    "Move", "S_Move", "Eq", "Ne", "Gt", "Ge", "Lt", "Le",
    "Add", "Mul", "Sin", "Dec", "Jump", "JmpList",
} | F_SYSTEM_PARTS

# Effect of a pin on the operand wired to it: r = the instruction reads it, w = writes it.
# From the pin names in research/08 section 1.2 and section "Tricky cases".
PART_PIN_EFFECT = {
    "Contact": {"operand": "r"},
    "Coil": {"operand": "w"},
    "SCoil": {"operand": "w"},
    "RCoil": {"operand": "w"},
    "PContact": {"operand": "r", "bit": "rw"},
    "NContact": {"operand": "r", "bit": "rw"},
    "PBox": {"bit": "rw"},
    "NBox": {"bit": "rw"},
    "Sr": {"operand": "rw"},  # UNVERIFIED: flip-flop operand pin name
    "Rs": {"operand": "rw"},  # UNVERIFIED: flip-flop operand pin name
}
# Generic pin-name rule (heuristic). F-system instruction pins are not in any table we have,
# so they fall through to these rules or to "conservative".
INPUT_PIN = re.compile(r"^(en|in\d*|IN\d*|PT|pt|PV|pv|CU|CD|R|LD|CLK|s|s1|r|r1)$")
OUTPUT_PIN = re.compile(r"^(eno|ENO|out\d*|OUT\d*|Q|q|ET|et|CV|cv|QU|QD)$")

SECTION_EFFECT = {"Input": "r", "Output": "w", "InOut": "rw", "Return": "w"}

PART_CHILDREN_OK = {"TemplateValue", "Negated", "Instance", "AutomaticTyped", "Comment"}
ACCESS_CHILDREN_OK = {"Symbol", "Constant", "Label", "Comment"}
SCL_LAYOUT = {"Blank", "NewLine", "LineComment", "Comment", "Text"}
SCL_ASSIGN_W = {":="}
SCL_ASSIGN_RW = {"+=", "-=", "*=", "/="}

SCL_KEYWORDS = {
    "IF", "THEN", "ELSIF", "ELSE", "END_IF", "CASE", "OF", "END_CASE", "FOR", "TO", "BY", "DO",
    "END_FOR", "WHILE", "END_WHILE", "REPEAT", "UNTIL", "END_REPEAT", "EXIT", "CONTINUE",
    "RETURN", "GOTO", "REGION", "END_REGION", "AND", "OR", "XOR", "NOT", "MOD", "TRUE", "FALSE",
}


def _check_siemens_namespaces(ctx, root):
    seen = set()
    for e in root.iter():
        ns = namespace_of(e.tag)
        if ns:
            seen.add(ns)
    families = []
    for ns in sorted(seen):
        if not ns.startswith(SIEMENS_NS):
            ctx.unknown("unknown-namespace", ns, "namespace outside the Openness SW prefix")
            continue
        rest = ns[len(SIEMENS_NS):]
        m = re.match(r"^(.*)/(v\d+)$", rest)
        if not m:
            ctx.unknown("unknown-namespace", rest, "no version suffix")
            continue
        fam, ver = m.group(1), m.group(2)
        families.append(rest)
        if fam not in OBSERVED_NS:
            ctx.unknown("unknown-namespace", rest, "namespace family not seen in research/08")
        elif ver not in OBSERVED_NS[fam]:
            ctx.unknown("unobserved-namespace-version", rest, "read anyway; check results by hand")
    ctx.meta["namespaces"] = sorted(families)


def parse_simaticml(ctx, root):
    _check_siemens_namespaces(ctx, root)
    rname = local_name(root.tag)
    if rname == "SW.Blocks.CompileUnit":
        # Compile-unit fragment without a Document (research/08 edge case 6).
        ctx.unknown("fragment", "SW.Blocks.CompileUnit", "no block context; read as one network")
        unit = Unit(ctx, FMT_SIMATICML, "fragment", "(fragment:%s)" % ctx.path)
        ctx.units.append(unit)
        _parse_compile_unit(ctx, unit, root)
        return
    if rname != "Document":
        ctx.unknown("unknown-element", rname, "unexpected SimaticML root")
        return
    for child in _children(root):
        ln = local_name(child.tag)
        if ln == "Engineering":
            ctx.meta["engineering_version"] = child.get("version", "")
        elif ln == "DocumentInfo":
            # Provenance only; excluded from comparisons (Created, InstalledProducts...).
            prods = [p.text.strip() for p in child.iter() if local_name(p.tag) == "DisplayName" and p.text]
            if any("Safety" in p for p in prods):
                ctx.meta["safety_option_package_listed"] = True
        elif ln in BLOCK_ELEMENTS:
            _parse_block(ctx, child, BLOCK_ELEMENTS[ln])
        else:
            ctx.unknown("unknown-element", ln, "unexpected child of Document")


def _parse_block(ctx, blk, kind):
    attrs = _child(blk, "AttributeList")
    values = {}
    iface = None
    if attrs is not None:
        for a in _children(attrs):
            ln = local_name(a.tag)
            if ln == "Interface":
                iface = a
            else:
                values[ln] = (a.text or "").strip()
    name = values.get("Name", "")
    if values.get("Namespace"):
        name = values["Namespace"] + "." + name
    if not name:
        name = "(unnamed %s in %s)" % (kind, ctx.path)
        ctx.unknown("unknown-element", "block-name", "block without Name")
    unit = Unit(ctx, FMT_SIMATICML, kind, name)
    unit.number = values.get("Number", "")
    unit.language = values.get("ProgrammingLanguage", "")
    if unit.language.startswith("F_"):
        unit.safety = True
        unit.safety_evidence.append("ProgrammingLanguage=" + unit.language)
    if values.get("IsFailsafeCompliant", "").lower() == "true":
        unit.safety = True
        unit.safety_evidence.append("IsFailsafeCompliant=true")
    if values.get("IsKnowHowProtected", "").lower() == "true":
        # Per research/02 1.6 only the interface is exported (UNVERIFIED: no sample seen).
        unit.protected = True
        unit.protection_evidence.append("IsKnowHowProtected=true")
    if attrs is not None:
        unit.hash_attrs = sha256_bytes(canonical_xml(attrs, skip_elems=("Interface",)).encode("utf-8"))
    if iface is not None:
        unit.hash_interface = sha256_bytes(
            canonical_xml(iface, skip_elems=("Comment", "MultilingualText")).encode("utf-8")
        )
        unit.hash_interface_full = sha256_bytes(canonical_xml(iface).encode("utf-8"))
    ctx.units.append(unit)
    objs = _child(blk, "ObjectList")
    if objs is None:
        if unit.protected:
            unit.protection_evidence.append("no networks visible (black box)")
        return
    for cu in _children(objs):
        ln = local_name(cu.tag)
        if ln == "SW.Blocks.CompileUnit":
            _parse_compile_unit(ctx, unit, cu)
        elif ln in ("MultilingualText",):
            continue
        else:
            ctx.unknown("unknown-element", ln, "unexpected child of ObjectList", unit=unit.name)
    if unit.protected and not unit.networks:
        unit.protection_evidence.append("no networks visible (black box)")


def _parse_compile_unit(ctx, unit, cu):
    attrs = _child(cu, "AttributeList")
    lang, src = "", None
    if attrs is not None:
        pl = _child(attrs, "ProgrammingLanguage")
        lang = (pl.text or "").strip() if pl is not None else ""
        src = _child(attrs, "NetworkSource")
    net = unit.new_network("NW%d" % (len(unit.networks) + 1), lang)
    if lang.startswith("F_") and not unit.safety:
        unit.safety = True
        unit.safety_evidence.append("CompileUnit ProgrammingLanguage=" + lang)
    net.hash_full = sha256_bytes(canonical_xml(cu).encode("utf-8"))
    net.hash_sem = sha256_bytes(
        canonical_xml(cu, skip_elems=("MultilingualText", "Comment", "LineComment")).encode("utf-8")
    )
    content = _children(src) if src is not None else []
    if not content:
        net.constructs["EmptyNetwork"] += 1  # <NetworkSource /> (research/08 1.2)
        return
    for body in content:
        ln = local_name(body.tag)
        if ln == "FlgNet":
            _parse_flgnet(unit, net, body)
        elif ln == "StructuredText":
            _parse_scl(unit, net, body)
        else:
            # STL (StatementList), GRAPH or anything else: not analysed by M0.
            net.constructs["Unsupported:" + ln] += 1
            net.unknown("unsupported-language", ln, "operands recorded as read+write (conservative)")
            _conservative_accesses(unit, net, body, "unsupported:" + ln)


def _constant_text(acc):
    c = _child(acc, "Constant")
    if c is None:
        return "*"
    v = _child(c, "ConstantValue")
    return (v.text or "").strip() if v is not None else "*"


def _access_tag(unit, net, acc):
    """Return (TagKey or None, [index TagKeys read], uncertain flag)."""
    scope = acc.get("Scope", "")
    if scope in CONSTANT_SCOPES or scope == "Label":
        return None, [], False
    for c in _children(acc):
        cn = local_name(c.tag)
        if cn not in ACCESS_CHILDREN_OK and not cn.endswith("Attribute") and cn not in ("CallInfo", "Instruction"):
            net.unknown("unknown-element", cn, "inside Access")
    sym = _child(acc, "Symbol")
    idx_reads = []
    uncertain = False
    if sym is None:
        first = _children(acc)
        label = "%" + (local_name(first[0].tag) if first else scope or "access")
        if first:
            label += ":" + ",".join("%s=%s" % kv for kv in sorted(first[0].attrib.items()))
        net.unknown("unknown-access-form", scope or "(no scope)", "Access without Symbol (e.g. absolute address)")
        return TagKey("global", "", [(label, None)]), [], True
    parts = []
    for comp in _children(sym, "Component"):
        name = comp.get("Name", "")
        index = None
        subs = _children(comp, "Access")
        if subs or comp.get("AccessModifier") == "Array":
            vals = []
            for sub in subs:
                if sub.get("Scope") in CONSTANT_SCOPES:
                    vals.append(_constant_text(sub))
                else:
                    vals.append("*")
                    t, inner, _ = _access_tag(unit, net, sub)
                    if t is not None:
                        idx_reads.append(t)
                    idx_reads.extend(inner)
            index = "*" if (not vals or "*" in vals) else ",".join(vals)
        parts.append((name, index))
    if not parts:
        net.unknown("unknown-access-form", scope, "Symbol without Component")
        return None, idx_reads, True
    if scope == "LocalVariable":
        return TagKey("local", unit.name, parts), idx_reads, False
    if scope != "GlobalVariable":
        net.unknown("unknown-access-scope", scope or "(none)", "treated as a global operand")
        uncertain = True
    return TagKey("global", "", parts, format_path(parts, quote_first=True)), idx_reads, uncertain


def _parse_flgnet(unit, net, fl):
    accesses = {}
    nodes = {}
    wires = []
    for c in _children(fl):
        ln = local_name(c.tag)
        if ln == "Labels":
            for d in c.iter():
                if local_name(d.tag) == "LabelDeclaration":
                    net.constructs["Label"] += 1
        elif ln == "Parts":
            for e in _children(c):
                _flg_node(unit, net, e, accesses, nodes)
        elif ln == "Wires":
            wires = _children(c)
        else:
            net.unknown("unknown-element", ln, "inside FlgNet")
    used = set()
    for w in wires:
        if local_name(w.tag) != "Wire":
            net.unknown("unknown-element", local_name(w.tag), "inside Wires")
            continue
        eps = _children(w)
        for k, ep in enumerate(eps):
            ln = local_name(ep.tag)
            if ln == "IdentCon":
                uid = ep.get("UId")
                acc = accesses.get(uid)
                if acc is None:
                    net.unknown("dangling-reference", "IdentCon", "wire references a UId that is not an Access")
                    continue
                used.add(uid)
                if k == 0:
                    pins = [p for p in eps[1:] if local_name(p.tag) == "NameCon"]
                else:
                    pins = [eps[0]] if local_name(eps[0].tag) == "NameCon" else []
                mode, cert, via = _wire_mode(net, nodes, pins, is_driver=(k == 0))
                _add_access(unit, net, acc, mode, cert, via)
            elif ln in ("NameCon", "Powerrail", "OpenCon"):
                continue
            else:
                net.unknown("unknown-element", ln, "wire endpoint")
    for uid in sorted(accesses):
        if uid not in used:
            _add_access(unit, net, accesses[uid], "r", CERT_HEURISTIC, "unwired")


def _flg_node(unit, net, e, accesses, nodes):
    ln = local_name(e.tag)
    uid = e.get("UId", "")
    if ln == "Access":
        scope = e.get("Scope", "")
        net.constructs["Access:" + (scope if scope in KNOWN_SCOPES else "(other)")] += 1
        accesses[uid] = e
    elif ln == "Part":
        name = e.get("Name", "")
        net.constructs["Part:" + name] += 1
        if name not in KNOWN_PARTS:
            net.unknown("unknown-part", name, "instruction not in the M0 catalogue; pins treated conservatively")
        if name in F_SYSTEM_PARTS:
            net.constructs["FSystemInstruction"] += 1
        for sub in _children(e):
            sn = local_name(sub.tag)
            if sn == "Instance":
                _add_instance(unit, net, sub, "instance of " + name)
            elif sn not in PART_CHILDREN_OK and not sn.endswith("Attribute"):
                net.unknown("unknown-element", sn, "inside Part " + name)
        nodes[uid] = ("Part", name, None)
    elif ln == "Call":
        ci = _child(e, "CallInfo")
        if ci is None:
            net.unknown("unknown-element", "Call", "Call without CallInfo")
            nodes[uid] = ("Part", "(call)", None)
            return
        callee, btype = ci.get("Name", ""), ci.get("BlockType", "")
        net.constructs["Call:" + btype] += 1
        net.calls.add((callee, btype))
        params = {}
        for sub in _children(ci):
            sn = local_name(sub.tag)
            if sn == "Parameter":
                params[sub.get("Name", "")] = sub.get("Section", "")
            elif sn == "Instance":
                _add_instance(unit, net, sub, "instance of " + callee)
        nodes[uid] = ("Call", callee, params)
    else:
        net.unknown("unknown-element", ln, "inside Parts")


def _add_instance(unit, net, inst, via):
    # Instance has Scope + Component children (research/08 1.2), like an Access with an
    # implicit Symbol. UNVERIFIED whether a Symbol element wraps the Components.
    comps = _children(inst, "Component")
    sym = _child(inst, "Symbol")
    if sym is not None:
        comps = _children(sym, "Component")
    parts = [(c.get("Name", ""), None) for c in comps]
    if not parts:
        net.unknown("unknown-access-form", "Instance", "instance without Component")
        return
    if inst.get("Scope") == "LocalVariable":
        tag = TagKey("local", unit.name, parts)
    else:
        tag = TagKey("global", "", parts, format_path(parts, quote_first=True))
    # The instruction reads and updates its instance data.
    net.add(tag, "rw", CERT_CATALOGUE, via)


def _pin_effect(nodes, pin):
    node = nodes.get(pin.get("UId"))
    name = pin.get("Name", "")
    if node is None:
        return None, None, name
    kind, pname, params = node
    via = "%s.%s" % (pname, name)
    if kind == "Call":
        eff = SECTION_EFFECT.get(params.get(name, ""))
        return eff, (CERT_CATALOGUE if eff else None), via
    eff = PART_PIN_EFFECT.get(pname, {}).get(name)
    if eff:
        return eff, CERT_CATALOGUE, via
    if pname not in KNOWN_PARTS:
        return None, None, via  # unknown instruction: direction unknown, widen
    if INPUT_PIN.match(name):
        return "r", CERT_HEURISTIC, via
    if OUTPUT_PIN.match(name):
        return "w", CERT_HEURISTIC, via
    return None, None, via


def _wire_mode(net, nodes, pins, is_driver):
    if not pins:
        return "rw", CERT_CONSERVATIVE, "unpinned wire"
    effects, certs, vias = [], [], []
    for p in pins:
        eff, cert, via = _pin_effect(nodes, p)
        vias.append(via)
        if eff is None:
            return "rw", CERT_CONSERVATIVE, ",".join(sorted(vias))
        effects.append(eff)
        certs.append(cert)
    mode = _merge_mode(effects)
    if not is_driver and mode == "r":
        # An operand fed by an input pin makes no sense: widen.
        return "rw", CERT_CONSERVATIVE, ",".join(sorted(vias))
    cert = CERT_CATALOGUE if all(c == CERT_CATALOGUE for c in certs) else CERT_HEURISTIC
    return mode, cert, ",".join(sorted(vias))


def _add_access(unit, net, acc, mode, cert, via):
    tag, idx_reads, uncertain = _access_tag(unit, net, acc)
    if uncertain:
        mode, cert = "rw", CERT_CONSERVATIVE
    net.add(tag, mode, cert, via)
    for t in idx_reads:
        net.add(t, "r", CERT_CATALOGUE, "array index")


def _top_accesses(elem):
    """Access elements below elem, not descending into an Access."""
    for c in _children(elem):
        if local_name(c.tag) == "Access":
            yield c
        else:
            for a in _top_accesses(c):
                yield a


def _conservative_accesses(unit, net, elem, via):
    for acc in _top_accesses(elem):
        if acc.get("Scope") == "Call":
            _scl_call(unit, net, acc)
        else:
            _add_access(unit, net, acc, "rw", CERT_CONSERVATIVE, via)


def _parse_scl(unit, net, st):
    items = _children(st)
    for i, e in enumerate(items):
        ln = local_name(e.tag)
        if ln in SCL_LAYOUT:
            continue
        if ln == "Token":
            t = e.get("Text", "")
            if re.match(r"^[A-Za-z_]+$", t):
                key = t.upper()
                net.constructs["SCL:" + (key if key in SCL_KEYWORDS else "(other)")] += 1
            continue
        if ln == "Access":
            if e.get("Scope") == "Call":
                _scl_call(unit, net, e)
                continue
            nxt = None
            for f in items[i + 1 :]:
                if local_name(f.tag) not in SCL_LAYOUT:
                    nxt = f
                    break
            op = nxt.get("Text", "") if nxt is not None and local_name(nxt.tag) == "Token" else ""
            if op in SCL_ASSIGN_W:
                mode = "w"
            elif op in SCL_ASSIGN_RW:
                mode = "rw"
            else:
                mode = "r"
            _add_access(unit, net, e, mode, CERT_HEURISTIC, "scl")
            continue
        net.unknown("unknown-element", ln, "inside StructuredText")
        _conservative_accesses(unit, net, e, "unknown:" + ln)


def _scl_call(unit, net, acc):
    ci = _child(acc, "CallInfo")
    instr = _child(acc, "Instruction")
    if ci is not None:
        callee, btype = ci.get("Name", ""), ci.get("BlockType", "")
        net.constructs["Call:" + btype] += 1
        net.calls.add((callee, btype))
        for sub in _children(ci):
            sn = local_name(sub.tag)
            if sn == "Instance":
                _add_instance(unit, net, sub, "instance of " + callee)
            elif sn == "Parameter":
                _scl_param(unit, net, sub, SECTION_EFFECT.get(sub.get("Section", "")), callee)
    elif instr is not None:
        # Built-in instruction (research/08 1.3: Instruction + NamelessParameter).
        # UNVERIFIED: exact nesting of parameters below Instruction.
        name = instr.get("Name", "")
        net.constructs["Instruction:" + name] += 1
        for sub in _children(instr):
            sn = local_name(sub.tag)
            if sn == "NamelessParameter":
                _scl_param(unit, net, sub, "r", name, cert=CERT_HEURISTIC)
            elif sn == "Parameter":
                _scl_param(unit, net, sub, SECTION_EFFECT.get(sub.get("Section", "")), name)
    else:
        net.unknown("unknown-element", "Access[Call]", "SCL call without CallInfo or Instruction")
        for a in _top_accesses(acc):
            _add_access(unit, net, a, "rw", CERT_CONSERVATIVE, "unknown call")


def _scl_param(unit, net, param, effect, callee, cert=CERT_CATALOGUE):
    tokens = [t.get("Text", "") for t in param.iter() if local_name(t.tag) == "Token"]
    if "=>" in tokens:
        effect, cert = "w", CERT_HEURISTIC
    if effect is None:
        effect, cert = "rw", CERT_CONSERVATIVE
    via = "%s.%s" % (callee, param.get("Name", "")) if param.get("Name") else callee
    for a in _top_accesses(param):
        if a.get("Scope") == "Call":
            _scl_call(unit, net, a)
        else:
            _add_access(unit, net, a, effect, cert, via)


# ======================================================================================
# Text helpers shared by SIMATIC SD and Logix ST/RLL
# ======================================================================================


def strip_comments(text, line_comment="//"):
    """Replace comments and single-quoted string literals by spaces (newlines kept).

    Double-quoted text is kept: in SCL/SD it is a quoted identifier. Comment syntax in SD is
    taken from SCL (// and (* *)); UNVERIFIED for SD, as research/08 shows no SD comment.
    """
    out = list(text)
    i, n = 0, len(text)
    while i < n:
        ch = text[i]
        if ch == '"':
            j = text.find('"', i + 1)
            while j != -1 and j + 1 < n and text[j + 1] == '"':
                j = text.find('"', j + 2)
            i = n if j == -1 else j + 1
            continue
        if ch == "'":
            j = text.find("'", i + 1)
            j = n - 1 if j == -1 else j
            for k in range(i, j + 1):
                if out[k] != "\n":
                    out[k] = " "
            i = j + 1
            continue
        end = None
        if text.startswith(line_comment, i):
            end = text.find("\n", i)
            end = n if end == -1 else end
        elif text.startswith("(*", i):
            end = text.find("*)", i + 2)
            end = n if end == -1 else end + 2
        elif text.startswith("/*", i):
            end = text.find("*/", i + 2)
            end = n if end == -1 else end + 2
        if end is not None:
            for k in range(i, end):
                if out[k] != "\n":
                    out[k] = " "
            i = end
            continue
        i += 1
    return "".join(out)


def _matching_paren(text, start):
    """Index of the ')' matching the '(' at text[start], or -1."""
    depth, i, n = 0, start, len(text)
    while i < n:
        ch = text[i]
        if ch == '"':
            j = text.find('"', i + 1)
            if j == -1:
                return -1
            i = j + 1
            continue
        if ch == "(":
            depth += 1
        elif ch == ")":
            depth -= 1
            if depth == 0:
                return i
        i += 1
    return -1


def split_top(text, sep=","):
    """Split on sep at bracket depth 0, outside double quotes."""
    parts, depth, cur, i = [], 0, [], 0
    while i < len(text):
        ch = text[i]
        if ch == '"':
            j = text.find('"', i + 1)
            j = len(text) - 1 if j == -1 else j
            cur.append(text[i : j + 1])
            i = j + 1
            continue
        if ch in "([":
            depth += 1
        elif ch in ")]":
            depth -= 1
        if ch == sep and depth == 0:
            parts.append("".join(cur))
            cur = []
        else:
            cur.append(ch)
        i += 1
    parts.append("".join(cur))
    return parts


_CONST_INDEX = re.compile(r"^\s*-?\d+(\s*,\s*-?\d+)*\s*$")


def _read_path(text, i, parts):
    """Extend parts with '.member' and '[index]' continuations starting at text[i].

    Returns (parts, end, index_texts). Several indexes on one part are joined with ','.
    """
    idx_texts, n = [], len(text)
    while True:
        j = i
        while j < n and text[j] in " \t":
            j += 1
        if j < n and text[j] == "[":
            depth, k = 0, j
            while k < n:
                if text[k] == "[":
                    depth += 1
                elif text[k] == "]":
                    depth -= 1
                    if depth == 0:
                        break
                k += 1
            if k >= n:
                return parts, i, idx_texts
            inner = text[j + 1 : k]
            idx_texts.append(inner)
            name, old = parts[-1]
            new = _index_of(inner)
            if old is not None:
                new = "*" if "*" in (old, new) else old + "," + new
            parts[-1] = (name, new)
            i = k + 1
            continue
        if j < n and text[j] == ".":
            k = j + 1
            while k < n and text[k] in " \t":
                k += 1
            if k < n and text[k] == '"':
                e = text.find('"', k + 1)
                if e == -1:
                    return parts, i, idx_texts
                parts.append((text[k + 1 : e], None))
                i = e + 1
                continue
            m = re.match(r"[A-Za-z0-9_]+", text[k:])
            if m:
                parts.append((m.group(0), None))
                i = k + m.end()
                continue
        return parts, i, idx_texts


def _index_of(inner):
    return re.sub(r"\s+", "", inner) if _CONST_INDEX.match(inner) else "*"


# ---- Siemens-style operands (#local, "global") ---------------------------------------

_SIEMENS_OPERAND_START = re.compile(r'(?<![A-Za-z0-9_#])(#)?("(?:[^"]|"")*"|[A-Za-z_][A-Za-z0-9_]*)')


def siemens_operands(text, owner):
    """Find #local and "global" operands in SCL/SD text.

    Returns a list of (TagKey, start, end, [index TagKeys]). Bare identifiers are keywords,
    instruction names or parameter names and are not operands in TIA syntax.
    """
    found, i = [], 0
    while True:
        m = _SIEMENS_OPERAND_START.search(text, i)
        if not m:
            return found
        is_local = m.group(1) == "#"
        first = m.group(2)
        quoted = first.startswith('"')
        if not (is_local or quoted):
            i = m.end()
            continue
        name = first[1:-1].replace('""', '"') if quoted else first
        parts, end, idx_texts = _read_path(text, m.end(), [(name, None)])
        idx_tags = []
        for inner in idx_texts:
            if not _CONST_INDEX.match(inner):
                idx_tags.extend(t[0] for t in siemens_operands(inner, owner))
        if is_local:
            tag = TagKey("local", owner, parts)
        else:
            tag = TagKey("global", "", parts, format_path(parts, quote_first=True))
        found.append((tag, m.start(), end, idx_tags))
        i = end


def _next_nonspace(text, i):
    while i < len(text) and text[i] in " \t\r\n":
        i += 1
    return text[i : i + 2]


def _prev_nonspace(text, i):
    j = i - 1
    while j >= 0 and text[j] in " \t\r\n":
        j -= 1
    return text[max(0, j - 1) : j + 1]


# ======================================================================================
# SIMATIC SD (.s7dcl)
# ======================================================================================

_SD_BLOCK = re.compile(
    r'\b(FUNCTION_BLOCK|FUNCTION|ORGANIZATION_BLOCK|DATA_BLOCK|TYPE)\b\s*("(?:[^"]|"")*"|[A-Za-z_][A-Za-z0-9_]*)'
)
_SD_KIND = {
    "FUNCTION_BLOCK": "FB",
    "FUNCTION": "FC",
    "ORGANIZATION_BLOCK": "OB",
    "DATA_BLOCK": "GlobalDB",
    "TYPE": "PlcStruct",
}
_SD_PRAGMA = re.compile(r"\{([^{}]*)\}")
_SD_PRAGMA_KV = re.compile(r'([A-Za-z_][A-Za-z0-9_]*)\s*:=\s*"((?:[^"]|"")*)"')
_SD_VAR = re.compile(
    r"\b(VAR(?:_INPUT|_OUTPUT|_IN_OUT|_TEMP|_STAT)?)\b((?:\s+(?:CONSTANT|RETAIN|NON_RETAIN))?)(.*?)\bEND_VAR\b",
    re.S,
)
_SD_DECL = re.compile(r'^\s*("(?:[^"]|"")*"|[A-Za-z_][A-Za-z0-9_]*)\s*:\s*([^;:=]+)', re.M)
_SD_NETWORK = re.compile(r"\bNETWORK\b(.*?)\bEND_NETWORK\b", re.S)
_SD_RUNG = re.compile(r"\bRUNG\b(.*?)\bEND_RUNG\b", re.S)

# Instruction table for SD rungs (names observed in research/08 section 2). "pos" is the
# effect on positional operands, "named" on named inputs (':='); '=>' outputs are writes.
SD_INSTR = {
    "Contact": {"pos": "r"},
    "I_Contact": {"pos": "r"},
    "Coil": {"pos": "w"},
    "Not": {"pos": "r"},
    "A": {"pos": "r", "named": "r"},
    "O": {"pos": "r", "named": "r"},
    "P_Contact": {"pos": "r", "named": "r", "pins": {"operand": "r", "bit": "rw"}},
    "S_SR": {"pos": "rw", "named": "r"},  # UNVERIFIED pin semantics: operand recorded rw
    # Timer coils: semantics UNVERIFIED; all operands rw.
    "TP_Coil": {"pos": "rw", "named": "rw"},
    "TON_Coil": {"pos": "rw", "named": "rw"},
    "RT_Coil": {"pos": "rw", "named": "rw"},
    "PT_Coil": {"pos": "rw", "named": "rw"},
    # Program control: arguments are labels, not operands.
    "Label": {"pos": None},
    "JumpCoil": {"pos": None},
    "I_JumpCoil": {"pos": None},
    "ReturnCoil": {"pos": "r"},
    "JumpList": {"pos": "rw", "named": "rw"},
    "Switch": {"pos": "rw", "named": "rw"},
}
# System FB types that appear as '#inst.TYPE(...)' (research/08 section 2, IEC timer).
SD_INSTANCE_TYPES = {"TP", "TON", "TOF", "TONR", "CTU", "CTD", "CTUD", "R_TRIG", "F_TRIG"}


def parse_sd(ctx, raw_text):
    text = strip_comments(raw_text)
    m = _SD_BLOCK.search(text)
    if not m:
        ctx.unknown("unknown-format", "s7dcl", "no FUNCTION_BLOCK/FUNCTION/ORGANIZATION_BLOCK/DATA_BLOCK/TYPE found")
        return
    kind = _SD_KIND[m.group(1)]
    name = m.group(2)
    name = name[1:-1].replace('""', '"') if name.startswith('"') else name
    header = {}
    for pm in _SD_PRAGMA.finditer(text[: m.start()]):
        for kv in _SD_PRAGMA_KV.finditer(pm.group(1)):
            header[kv.group(1)] = kv.group(2)
    unit = Unit(ctx, FMT_SD, kind, name)
    ctx.units.append(unit)
    unit.number = header.get("S7_BlockNumber", "")
    unit.language = header.get("S7_PreferredLanguage", "")
    if header.get("S7_Safety", "").upper() == "TRUE":
        # research/08 section 2: seen in third-party fixtures only (UNVERIFIED as native export).
        unit.safety = True
        unit.safety_evidence.append('S7_Safety="TRUE"')
    for k in sorted(header):
        if k not in ("S7_Optimized", "S7_PreferredLanguage", "S7_Version", "S7_BlockNumber", "S7_Safety",
                     "S7_Author", "S7_Family", "S7_IECCheck"):
            ctx.unknown("unknown-pragma", k, "header pragma not in research/08", unit=name)
    body = text[m.end():]
    var_types = {}
    var_spans = []
    iface_parts = []
    for vm in _SD_VAR.finditer(body):
        var_spans.append((vm.start(), vm.end()))
        iface_parts.append(re.sub(r"\s+", " ", vm.group(0)).strip())
        decls = _SD_PRAGMA.sub(" ", vm.group(3))
        for dm in _SD_DECL.finditer(decls):
            vname = dm.group(1).strip('"')
            var_types[vname.casefold()] = dm.group(2).strip()
    unit.hash_attrs = sha256_bytes(repr(sorted(header.items())).encode("utf-8"))
    iface = "\n".join(iface_parts)
    unit.hash_interface = sha256_bytes(re.sub(r"\{[^{}]*\}", "", iface).encode("utf-8"))
    unit.hash_interface_full = sha256_bytes(iface.encode("utf-8"))
    # strip_comments keeps offsets, so the raw (commented) body lines up with `body`.
    raw_body = raw_text[m.end():]
    networks = list(_SD_NETWORK.finditer(body))
    if networks:
        prev = 0
        for nm in networks:
            between = body[prev : nm.start()]
            pragmas = {}
            for pm in _SD_PRAGMA.finditer(between):
                for kv in _SD_PRAGMA_KV.finditer(pm.group(1)):
                    pragmas[kv.group(1)] = kv.group(2)
            lang = pragmas.get("S7_Language", "")
            net = unit.new_network("NW%d" % (len(unit.networks) + 1), lang or unit.language)
            content = nm.group(1)
            sem_pragmas = {k: v for k, v in pragmas.items() if k not in ("S7_NetworkTitle", "S7_NetworkComment")}
            net.hash_sem = sha256_bytes(
                (repr(sorted(sem_pragmas.items())) + _norm_ws(content)).encode("utf-8")
            )
            net.hash_full = sha256_bytes(_norm_ws(raw_body[prev : nm.end()]).encode("utf-8"))
            _sd_network(unit, net, _SD_PRAGMA.sub(" ", content), var_types)
            prev = nm.end()
    elif kind in ("FB", "FC", "OB"):
        end_kw = re.search(r"\bEND_(FUNCTION_BLOCK|FUNCTION|ORGANIZATION_BLOCK)\b", body)
        start = var_spans[-1][1] if var_spans else 0
        code = body[start : end_kw.start() if end_kw else len(body)]
        code = _SD_PRAGMA.sub(" ", code)
        if code.strip():
            # No NETWORK: SCL body (Siemens skill doc via research/08). UNVERIFIED layout.
            net = unit.new_network("NW1", unit.language or "SCL")
            net.hash_sem = net.hash_full = sha256_bytes(_norm_ws(code).encode("utf-8"))
            _st_text(unit, net, code, var_types, style="siemens")


def _norm_ws(s):
    return re.sub(r"\s+", " ", s).strip()


def _sd_network(unit, net, content, var_types):
    rungs = list(_SD_RUNG.finditer(content))
    if not rungs:
        if not net.language:
            net.language = "SCL"
        _st_text(unit, net, content, var_types, style="siemens")
        return
    for rm in rungs:
        net.constructs["Rung"] += 1
        rung = rm.group(1)
        head = re.match(r"\s*(wire#[A-Za-z0-9_]+|#?\"(?:[^\"]|\"\")*\"|#[A-Za-z_][A-Za-z0-9_]*)?", rung)
        h = head.group(1) if head else None
        if h and not h.startswith("wire#"):
            # FBD 'RUNG #var' (research/08 section 2): meaning of the operand UNVERIFIED.
            for tag, _, _, idx in siemens_operands(h, unit.name):
                net.add(tag, "rw", CERT_CONSERVATIVE, "RUNG operand")
                for t in idx:
                    net.add(t, "r", CERT_HEURISTIC, "array index")
        rest = rung[head.end():] if head else rung
        rest = re.sub(r"wire#[A-Za-z0-9_]+", " ", rest)
        _sd_calls(unit, net, rest, var_types, rung_mode=True)


def _sd_calls(unit, net, text, var_types, rung_mode):
    """Analyse 'NAME(args)' and '#inst.TYPE(args)' calls. Returns text with calls masked."""
    out = list(text)
    i = 0
    pattern = re.compile(r'(?<![A-Za-z0-9_])(#?"(?:[^"]|"")*"|#?[A-Za-z_][A-Za-z0-9_]*)((?:\s*\.\s*(?:"(?:[^"]|"")*"|[A-Za-z_][A-Za-z0-9_]*)|\s*\[[^\]]*\])*)\s*\(')
    while True:
        m = pattern.search(text, i)
        if not m:
            break
        open_i = m.end() - 1
        head = m.group(1)
        if not head.startswith(("#", '"')) and not m.group(2) and head.upper() in SCL_KEYWORDS:
            i = m.end()  # 'IF (', 'NOT (' ...: not a call
            continue
        close_i = _matching_paren(text, open_i)
        if close_i == -1:
            net.unknown("syntax", "unbalanced-parenthesis", "rest of network read conservatively")
            for tag, _, _, idx in siemens_operands(text[m.start():], unit.name):
                net.add(tag, "rw", CERT_CONSERVATIVE, "unparsed")
            for k in range(m.start(), len(text)):
                out[k] = " "
            break
        callee_txt = text[m.start() : open_i].strip()
        args = text[open_i + 1 : close_i]
        _sd_one_call(unit, net, callee_txt, args, var_types, rung_mode)
        for k in range(m.start(), close_i + 1):
            if out[k] != "\n":
                out[k] = " "
        i = close_i + 1
    return "".join(out)


def _sd_one_call(unit, net, callee_txt, args, var_types, rung_mode):
    is_operand = callee_txt.startswith("#") or callee_txt.startswith('"')
    spec = None
    via = callee_txt
    if not is_operand:
        name = callee_txt
        if rung_mode:
            net.constructs["SD:" + (name if name in SD_INSTR else "(other)")] += 1
            spec = SD_INSTR.get(name)
            if spec is None:
                net.unknown("unknown-instruction", name, "SD instruction not in the M0 catalogue")
        else:
            # Bare name in SCL: built-in instruction (user blocks are quoted in TIA SCL).
            net.constructs["SCL:BuiltinCall"] += 1
            spec = {"pos": "r", "named": "r", "cert": CERT_HEURISTIC}  # inputs read, '=>' outputs written
    else:
        ops = siemens_operands(callee_txt, unit.name)
        tag = ops[0][0] if ops else None
        if tag is not None and len(tag.parts) > 1 and tag.parts[-1][0] in SD_INSTANCE_TYPES:
            # '#inst.TP(...)': system FB on instance #inst.
            inst = TagKey(tag.scope, tag.owner, tag.parts[:-1],
                          format_path(tag.parts[:-1], quote_first=(tag.scope == "global")))
            net.constructs["InstanceCall:" + tag.parts[-1][0]] += 1
            net.add(inst, "rw", CERT_CATALOGUE, "instance of " + tag.parts[-1][0])
            spec = {"pos": "r", "named": "r", "cert": CERT_HEURISTIC}
        elif tag is not None:
            net.constructs["Call:FB"] += 1
            net.add(tag, "rw", CERT_CATALOGUE, "called instance or block")
            vtype = var_types.get(tag.parts[0][0].casefold(), "") if tag.scope == "local" else ""
            if vtype.startswith('"'):
                net.calls.add((vtype.strip('"'), "FB"))
            elif vtype in SD_INSTANCE_TYPES:
                pass
            else:
                # '"Name"(...)': FC call or single-instance DB call; recorded as a call to
                # the named block and as rw on it (conservative). UNVERIFIED SD syntax.
                net.calls.add((tag.parts[0][0], "FB/FC?"))
            spec = {"pos": "r", "named": "r", "cert": CERT_HEURISTIC}
    for arg in split_top(args):
        if not arg.strip():
            continue
        am = re.match(r"\s*([A-Za-z_][A-Za-z0-9_]*)\s*(:=|=>)(.*)$", arg, re.S)
        if am:
            pin, arrow, expr = am.group(1), am.group(2), am.group(3)
            if arrow == "=>":
                eff, cert = "w", CERT_HEURISTIC
            else:
                pins = (spec or {}).get("pins", {})
                eff = pins.get(pin) or (spec or {}).get("named")
                cert = CERT_CATALOGUE if pin in pins else CERT_HEURISTIC
            arg_via = "%s.%s" % (via, pin)
        else:
            expr, eff, arg_via = arg, (spec or {}).get("pos", "rw"), via
            cert = (spec or {}).get("cert", CERT_CATALOGUE)
            if spec is not None and "pos" in spec and spec["pos"] is None:
                continue  # label arguments
        if spec is None or eff is None:
            eff, cert = "rw", CERT_CONSERVATIVE
        inner = _sd_calls(unit, net, expr, var_types, rung_mode)
        for tag, _, _, idx in siemens_operands(inner, unit.name):
            net.add(tag, eff, cert, arg_via)
            for t in idx:
                net.add(t, "r", CERT_HEURISTIC, "array index")


def _st_text(unit, net, code, var_types, style):
    """Analyse SCL (Siemens style) or Logix ST text: assignments write, the rest read."""
    if style == "siemens":
        masked = _sd_calls(unit, net, code, var_types, rung_mode=False)
        ops = siemens_operands(masked, unit.name)
    else:
        masked = _logix_st_calls(unit, net, code)
        ops = logix_operands(masked, unit)
    for w in re.findall(r"\b[A-Z_]{2,}\b", masked):
        if w in SCL_KEYWORDS:
            net.constructs["SCL:" + w if style == "siemens" else "ST:" + w] += 1
    for tag, start, end, idx in ops:
        nxt = _next_nonspace(masked, end)
        if nxt == ":=":
            mode = "w"
        elif nxt in SCL_ASSIGN_RW:
            mode = "rw"
        else:
            mode = "r"
        net.add(tag, mode, CERT_HEURISTIC, "st")
        for t in idx:
            net.add(t, "r", CERT_HEURISTIC, "array index")


# ======================================================================================
# Rockwell L5X
# ======================================================================================

# Logix neutral-text mnemonics observed in research/08 section 3, with operand effects by
# position. A list shorter than the argument count repeats its last entry. None = skip
# (labels, routine names). Pin semantics of the safety instructions are UNVERIFIED, so
# their operands are recorded rw.
L5X_MNEMONICS = {
    "XIC": ["r"], "XIO": ["r"], "OTE": ["w"], "OTL": ["w"], "OTU": ["w"],
    "ONS": ["rw"], "OSR": ["rw", "w"], "OSF": ["rw", "w"],
    "TON": ["rw", "r"], "TOF": ["rw", "r"], "RTO": ["rw", "r"],
    "CTU": ["rw", "r"], "CTD": ["rw", "r"], "RES": ["w"],
    "MOV": ["r", "w"], "MOVE": ["r", "w"], "COP": ["r", "w", "r"], "CPT": ["w", "r"],
    "EQU": ["r"], "EQ": ["r"], "NE": ["r"], "LT": ["r"], "GT": ["r"], "LE": ["r"], "GE": ["r"],
    "GEQ": ["r"], "GRT": ["r"], "LES": ["r"], "LEQ": ["r"], "LIM": ["r"], "LIMIT": ["r"],
    "MEQ": ["r"], "CMP": ["r"],
    "JSR": [None, "rw"], "SBR": ["rw"], "RET": ["rw"], "JMP": [None], "LBL": [None],
    "MCR": [], "TND": [], "AFI": [], "NOP": [], "FOR": [None, "rw"], "BRK": [],
    "ESTOP": ["rw"], "RIN": ["rw"], "DCS": ["rw"], "LC": ["rw"], "ROUT": ["rw"], "CROUT": ["rw"],
}
L5X_SAFETY_MNEMONICS = {"ESTOP", "RIN", "DCS", "LC", "ROUT", "CROUT"}
# Functions inside ST and CPT/CMP expressions: arguments are only read. (In RLL some of these
# names are also box instructions with a destination operand; there the table above applies.)
LOGIX_EXPR_FUNCTIONS = {"ABS", "SQR", "SQRT", "SIN", "COS", "TAN", "ASN", "ACS", "ATN", "LN",
                        "LOG", "DEG", "RAD", "TRN", "MIN", "MAX"}
LOGIX_KEYWORDS = SCL_KEYWORDS | {"HIGH", "LOW", "ELSE", "NOT"}

_LOGIX_OPERAND = re.compile(
    r"(?<![A-Za-z0-9_.:\]#])([A-Za-z_][A-Za-z0-9_]*(?::[A-Za-z0-9_]+)*)"
)


def logix_operands(text, unit):
    """Find tag references in Logix neutral text or ST. Returns (TagKey, start, end, idx)."""
    found, i = [], 0
    while True:
        m = _LOGIX_OPERAND.search(text, i)
        if not m:
            return found
        first = m.group(1)
        parts, end, idx_texts = _read_path(text, m.end(), [(first, None)])
        nxt = _next_nonspace(text, end)[:1]
        if first.upper() in LOGIX_KEYWORDS or nxt == "(":
            i = m.end()
            continue
        idx_tags = []
        for inner in idx_texts:
            if not _CONST_INDEX.match(inner):
                idx_tags.extend(t[0] for t in logix_operands(inner, unit))
        found.append((_logix_tag(unit, parts), m.start(), end, idx_tags))
        i = end


def _logix_tag(unit, parts):
    base = parts[0][0].casefold()
    scope_owner = getattr(unit, "logix_scope", None)
    if scope_owner and ":" not in base and base in scope_owner[1]:
        return TagKey("local", scope_owner[0], parts)
    return TagKey("global", "", parts)


def _logix_st_calls(unit, net, text):
    out = list(text)
    for m in re.finditer(r"(?<![A-Za-z0-9_.])([A-Za-z_][A-Za-z0-9_]*)\s*\(", text):
        if out[m.start()] == " " and text[m.start()] != " ":
            continue  # already masked as part of an outer call
        close_i = _matching_paren(text, m.end() - 1)
        if close_i == -1:
            continue
        name = m.group(1)
        args = split_top(text[m.end() : close_i])
        _logix_instruction(unit, net, name, args, "ST")
        for k in range(m.start(), close_i + 1):
            if out[k] != "\n":
                out[k] = " "
    return "".join(out)


def _logix_instruction(unit, net, name, args, prefix):
    up = name.upper()
    aois = getattr(unit, "logix_aois", {})
    if prefix == "ST" and up in LOGIX_EXPR_FUNCTIONS:
        net.constructs["ST:" + up] += 1
        effects, cert = ["r"], CERT_CATALOGUE
    elif up in L5X_MNEMONICS:
        net.constructs["%s:%s" % (prefix, up)] += 1
        effects = L5X_MNEMONICS[up]
        cert = CERT_CONSERVATIVE if up in L5X_SAFETY_MNEMONICS else CERT_CATALOGUE
        if up in L5X_SAFETY_MNEMONICS:
            net.constructs["SafetyInstruction"] += 1
        if up == "JSR" and args:
            target = args[0].strip()
            net.calls.add((unit.logix_program + "/" + target, "Routine"))
    elif name.casefold() in aois:
        net.constructs["AOICall"] += 1
        net.calls.add((aois[name.casefold()], "AOI"))
        effects, cert = ["rw"], CERT_CONSERVATIVE  # parameter directions not read (UNVERIFIED)
    else:
        net.constructs["%s:(other)" % prefix] += 1
        net.unknown("unknown-instruction", name, "mnemonic not in the M0 catalogue; operands rw")
        effects, cert = ["rw"], CERT_CONSERVATIVE
    for k, arg in enumerate(args):
        eff = effects[k] if k < len(effects) else (effects[-1] if effects else "rw")
        if eff is None:
            continue
        a = arg.strip()
        if not a or a == "?":
            continue
        inner = _logix_st_calls(unit, net, a) if "(" in a else a
        for tag, _, _, idx in logix_operands(inner, unit):
            net.add(tag, eff, cert, "%s arg %d" % (up, k + 1))
            for t in idx:
                net.add(t, "r", CERT_HEURISTIC, "array index")


_RLL_INSTR = re.compile(r"([A-Za-z_][A-Za-z0-9_]*)\s*\(")


def _rll_rung(unit, net, text):
    i, n = 0, len(text)
    while i < n:
        m = _RLL_INSTR.search(text, i)
        if not m:
            break
        close_i = _matching_paren(text, m.end() - 1)
        if close_i == -1:
            net.unknown("syntax", "unbalanced-parenthesis", "rest of rung read conservatively")
            for tag, _, _, _ in logix_operands(text[m.start():], unit):
                net.add(tag, "rw", CERT_CONSERVATIVE, "unparsed")
            return
        _logix_instruction(unit, net, m.group(1), split_top(text[m.end() : close_i]), "RLL")
        i = close_i + 1


def parse_l5x(ctx, root):
    rname = local_name(root.tag)
    if rname != "RSLogix5000Content":
        ctx.unknown("unknown-element", rname, "L5X root is not RSLogix5000Content (exploded layout?)")
        return
    for k in ("SchemaRevision", "SoftwareRevision", "TargetType", "TargetClass", "ContainsContext"):
        if root.get(k) is not None:
            ctx.meta[k] = root.get(k)
    if root.get("ExportDate") is None:
        ctx.meta["note"] = "no ExportDate: possibly not a native Studio 5000 export (research/08 section 3)"
    ctrl = _child(root, "Controller")
    if ctrl is None:
        ctx.unknown("unknown-element", "Controller", "no Controller element")
        return
    si = _child(ctrl, "SafetyInfo")
    if si is not None:
        ctx.meta["SafetyLevel"] = si.get("SafetyLevel", "")
        # Presence only. The value is never computed or checked by M0; the customer reads the
        # safety signature in Studio 5000.
        ctx.meta["safety_signature_attribute_present"] = any("Signature" in k for k in si.attrib)
    aois = {}
    aoi_parent = _child(ctrl, "AddOnInstructionDefinitions")
    for a in _children(aoi_parent) if aoi_parent is not None else []:
        nm = a.get("Name", "")
        if nm:
            aois[nm.casefold()] = nm
    ctrl_tags = _child(ctrl, "Tags")
    cunit = Unit(ctx, FMT_L5X, "ControllerTags", "(controller tags)")
    cunit.hash_attrs = sha256_bytes(
        (canonical_xml(ctrl_tags, skip_elems=("Comment", "Description")) if ctrl_tags is not None else "").encode("utf-8")
    )
    cunit.safety = any(t.get("Class") == "Safety" for t in (_children(ctrl_tags) if ctrl_tags is not None else []))
    if cunit.safety:
        cunit.safety_evidence.append('Tag Class="Safety"')
    ctx.units.append(cunit)
    for c in _children(ctrl):
        ln = local_name(c.tag)
        if ln == "Programs":
            for p in _children(c, "Program"):
                _l5x_program(ctx, p, aois, root)
        elif ln == "AddOnInstructionDefinitions":
            for a in _children(c):
                _l5x_aoi(ctx, a, aois)
        elif ln == "Tasks":
            for t in _children(c, "Task"):
                if t.get("Class") == "Safety":
                    ctx.meta["safety_task_present"] = True


def _l5x_program(ctx, prog, aois, root):
    pname = prog.get("Name", "")
    safety = prog.get("Class") == "Safety" or root.get("TargetClass") == "Safety"
    tags_el = _child(prog, "Tags")
    local = {t.get("Name", "").casefold() for t in (_children(tags_el, "Tag") if tags_el is not None else [])}
    punit = Unit(ctx, FMT_L5X, "Program", pname)
    punit.safety = safety
    if safety:
        punit.safety_evidence.append('Class="Safety"')
    punit.context_only = prog.get("Use") == "Context"
    punit.hash_attrs = sha256_bytes(
        (canonical_xml(tags_el, skip_elems=("Comment", "Description")) if tags_el is not None else "").encode("utf-8")
    )
    attrs = {k: v for k, v in prog.attrib.items() if k not in ("Use",)}
    punit.hash_interface = punit.hash_interface_full = sha256_bytes(repr(sorted(attrs.items())).encode("utf-8"))
    ctx.units.append(punit)
    routines = _child(prog, "Routines")
    for r in _children(routines, "Routine") if routines is not None else []:
        u = Unit(ctx, FMT_L5X, "Routine", pname + "/" + r.get("Name", ""))
        u.language = r.get("Type", "")
        u.safety = safety
        u.safety_evidence = list(punit.safety_evidence)
        u.context_only = punit.context_only
        u.logix_scope = (pname, local)
        u.logix_aois = aois
        u.logix_program = pname
        u.hash_attrs = sha256_bytes(repr(sorted(r.attrib.items())).encode("utf-8"))
        ctx.units.append(u)
        _l5x_routine(ctx, u, r)


def _l5x_aoi(ctx, a, aois):
    ln = local_name(a.tag)
    name = a.get("Name", "")
    u_base = Unit(ctx, FMT_L5X, "AOI", name)
    u_base.safety = a.get("Class") == "Safety"
    if u_base.safety:
        u_base.safety_evidence.append('Class="Safety"')
    if ln == "EncodedData":
        # Source-protected AOI: parameters visible, body base64 (research/08 section 3).
        # Never decoded.
        u_base.protected = True
        u_base.protection_evidence.append("EncodedData EncryptionConfig=%s" % a.get("EncryptionConfig", "?"))
        u_base.hash_attrs = sha256_bytes(canonical_xml(a).encode("utf-8"))
        ctx.units.append(u_base)
        return
    if ln != "AddOnInstructionDefinition":
        ctx.unknown("unknown-element", ln, "inside AddOnInstructionDefinitions")
        return
    params = _child(a, "Parameters")
    ltags = _child(a, "LocalTags")
    local = set()
    for holder in (params, ltags):
        for t in _children(holder) if holder is not None else []:
            local.add(t.get("Name", "").casefold())
    u_base.hash_attrs = sha256_bytes(repr(sorted(a.attrib.items())).encode("utf-8"))
    iface = "".join(canonical_xml(h, skip_elems=("Description", "Comment")) for h in (params, ltags) if h is not None)
    u_base.hash_interface = sha256_bytes(iface.encode("utf-8"))
    u_base.hash_interface_full = sha256_bytes(
        "".join(canonical_xml(h) for h in (params, ltags) if h is not None).encode("utf-8")
    )
    ctx.units.append(u_base)
    routines = _child(a, "Routines")
    for r in _children(routines, "Routine") if routines is not None else []:
        u = Unit(ctx, FMT_L5X, "AOIRoutine", name + "/" + r.get("Name", ""), call_name=name)
        u.language = r.get("Type", "")
        u.safety = u_base.safety
        u.safety_evidence = list(u_base.safety_evidence)
        u.logix_scope = (name, local)
        u.logix_aois = aois
        u.logix_program = name
        u.hash_attrs = sha256_bytes(repr(sorted(r.attrib.items())).encode("utf-8"))
        ctx.units.append(u)
        _l5x_routine(ctx, u, r)


def _l5x_routine(ctx, u, r):
    rtype = r.get("Type", "")
    contents = _children(r)
    for content in contents:
        cn = local_name(content.tag)
        if cn == "RLLContent":
            for k, rung in enumerate(_children(content, "Rung")):
                num = rung.get("Number")
                net = u.new_network("Rung%s" % (num if num is not None else k), "RLL")
                text_el = _child(rung, "Text")
                text = (text_el.text or "") if text_el is not None else ""
                net.hash_sem = sha256_bytes(_norm_ws(text).encode("utf-8"))
                net.hash_full = sha256_bytes(canonical_xml(rung, skip_attrs=("Number",)).encode("utf-8"))
                net.constructs["Rung"] += 1
                _rll_rung(u, net, text)
        elif cn == "STContent":
            lines = [(ln.text or "") for ln in _children(content, "Line")]
            code = "\n".join(lines)
            net = u.new_network("ST", "ST")
            net.hash_full = sha256_bytes(code.encode("utf-8"))
            stripped = strip_comments(code)
            net.hash_sem = sha256_bytes(_norm_ws(stripped).encode("utf-8"))
            _st_text(u, net, stripped, {}, style="logix")
        elif cn == "FBDContent":
            for sheet in _children(content, "Sheet"):
                net = u.new_network("Sheet%s" % sheet.get("Number", len(u.networks) + 1), "FBD")
                net.hash_full = sha256_bytes(canonical_xml(sheet).encode("utf-8"))
                net.hash_sem = sha256_bytes(
                    canonical_xml(sheet, skip_attrs=("X", "Y", "ID"), skip_elems=("TextBox",)).encode("utf-8")
                )
                _l5x_fbd_sheet(u, net, sheet)
        elif cn == "SFCContent":
            net = u.new_network("SFC", "SFC")
            net.hash_full = sha256_bytes(canonical_xml(content).encode("utf-8"))
            net.hash_sem = sha256_bytes(canonical_xml(content, skip_attrs=("X", "Y")).encode("utf-8"))
            net.constructs["Unsupported:SFC"] += 1
            net.unknown("unsupported-language", "SFC", "step/transition logic not analysed; ST operands recorded rw")
            for st in content.iter():
                if local_name(st.tag) == "Line":
                    for tag, _, _, _ in logix_operands(strip_comments(st.text or ""), u):
                        net.add(tag, "rw", CERT_CONSERVATIVE, "sfc")
            for el in content.iter():
                if el.get("Operand"):
                    for tag, _, _, _ in logix_operands(el.get("Operand"), u):
                        net.add(tag, "rw", CERT_CONSERVATIVE, "sfc")
        elif cn in ("Description", "Comment"):
            continue
        else:
            ctx.unknown("unknown-element", cn, "routine content (Type=%s)" % rtype, unit=u.name)


def _l5x_fbd_sheet(u, net, sheet):
    known = {"IRef": "r", "ORef": "w", "Block": "rw", "Function": None, "ICon": None, "OCon": None,
             "Wire": None, "FeedbackWire": None, "TextBox": None, "Attachment": None}
    for el in _children(sheet):
        ln = local_name(el.tag)
        if ln not in known:
            net.unknown("unknown-element", ln, "inside FBD Sheet; Operand recorded rw")
            eff = "rw"
            cert = CERT_CONSERVATIVE
        else:
            eff = known[ln]
            cert = CERT_CATALOGUE if ln in ("IRef", "ORef") else CERT_CONSERVATIVE
        if ln in ("Block", "Function"):
            net.constructs["FBD:%s" % ("Block" if ln == "Block" else "Function")] += 1
        if eff and el.get("Operand"):
            for tag, _, _, _ in logix_operands(el.get("Operand"), u):
                net.add(tag, eff, cert, "fbd " + ln)
