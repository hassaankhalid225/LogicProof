#!/usr/bin/env python3
"""report.py - supporting report (Markdown or HTML) from the M0 script outputs.

LogicProof M0 concierge tooling (ARCHITECTURE.md section 24.2). Python 3 standard library
only; no network, no telemetry. The report follows the template in
docs/validation/CONCIERGE_PILOT.md section 7 and the record structure in PRD section 8.3,
and carries the disclaimer of docs/legal/POLICIES_DRAFT.md section 6.3.

Input : --inventory-old / --inventory-new   inventory JSON of both exports
        --diff, --impact, --trace-new        outputs of diff.py, impact.py, trace.py
        --meta     optional JSON with the fields a person fills in, e.g.
                   {"customer": "...", "machine_type": "...", "project": "...",
                    "report_id": "LP-PILOT-2027-01", "version": "0.1", "date": "2027-01-15",
                    "prepared_by": "...", "fs_advisor": "...",
                    "f_signature_baseline": "...", "f_signature_changed": "...",
                    "change_date_author": "...", "sf_source_document": "...",
                    "manual_check": "SF-01, SF-02, SF-03 checked against TIA cross-references by ... on ..."}
                   Missing fields appear as [TO FILL: ...]. The F-signature / safety
                   signature values are those the CUSTOMER reads in TIA Portal / Studio 5000;
                   the scripts never compute them.
        --template optional Markdown file with {{placeholders}} (see DEFAULT_TEMPLATE)
Output: Markdown (default) or simple HTML (--format html). No timestamps are added: the date
        comes from --meta, so the same inputs give the same bytes.

Example:
    python3 -I report.py --inventory-old inv_baseline.json --inventory-new inv_changed.json \\
        --diff diff.json --impact impact.json --trace-new trace_changed.json \\
        --meta meta.json --out report.md
"""

import argparse
import html
import os
import re
import sys
from collections import Counter

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

from concierge_common import (  # noqa: E402
    TOOL_VERSION,
    add_common_args,
    input_record,
    read_json,
    sha256_bytes,
    write_text,
)

POLICY_DISCLAIMER = (
    "This report was produced by LogicProof, a decision-support tool. It flags program elements "
    "and safety functions that may be affected by a change, based on a static analysis of the "
    "exported files listed below. It does not certify, approve or accept any program, and it does "
    "not replace the acceptance procedure of the PLC vendor or the review by a qualified person. "
    "Known limits of this analysis are listed in section 9. The results are reproducible with the "
    "tool version, rule-set version and input hashes stated in this report. "
    "(Draft text from POLICIES_DRAFT section 6.3; counsel to finalise, L-18.)"
)

DEFAULT_TEMPLATE = """# Safety change impact analysis: supporting report
Customer: {{customer}} · Machine type: {{machine_type}} · Project: {{project}}
Report ID: {{report_id}} · Version: {{version}} · Date: {{date}}
Prepared by: {{prepared_by}} (+ FS advisor: {{fs_advisor}})
Reviewed and approved by (customer): {{approved_by}}

> **Status of this document:** decision support. It does not certify conformity and
> does not replace the acceptance procedure of the safety-system vendor or the
> customer's validation. The customer's responsible person decides on the
> re-validation scope.

## 1. Summary
{{summary}}

## 2. Scope and method
{{scope_method}}

## 3. Identification of versions
{{versions_table}}

## 4. Safety functions (from customer documents)
{{sf_table}}

## 5. Safety-function ↔ code map
{{sf_map}}

## 6. Change list
{{change_list}}

## 7. Impact analysis per change
{{impact_per_change}}

## 8. Re-validation scope (suggestion)
{{revalidation}}

## 9. Limitations and open points
{{limitations}}

## 10. Cross-reference (for the customer's records)
{{cross_reference}}

## 11. Approval
Customer reviewer: decision on re-validation scope, deviations from the suggestion and why.

Name / role / date / signature: {{approval}}

## Annex
{{annex}}

---
{{disclaimer}}
"""

# Copied from CONCIERGE_PILOT.md section 7. Rule from there: cite only clauses and T-IDs verified
# in docs/research/01-regulation.md, and verify the exact wording before each report.
CROSS_REFERENCE = """> [CHECK BEFORE ISSUE] Verify every clause and T-ID below against docs/research/01-regulation.md.

| Requirement / guidance | Where this report helps | What it does NOT cover |
|---|---|---|
| Siemens SIMATIC Safety, acceptance of changes (§11.10): step 2 impact analysis | §6–§8 | Steps 3+ (validation and acceptance by the customer; safety printout) |
| IEC 61508-3 7.8 / ISO 13849-1 modification / IFA MM_1 (choice of tests to repeat) | §7–§8 | The customer's modification procedure and test execution |
| MR (EU) 2023/1230 Recital (26) (no re-test of unaffected parts after substantial modification) | §8, unaffected-SF reasons | Whether the change is a substantial modification |
| MR Annex III 1.1.9 / 1.2.1(f) and Commission guide chapter (MEG-endorsed 5 Nov 2026) | §3 version identification supports records | On-machine identification and intervention log are machine functions, not provided by this report |
| DGUV Test GS-IFA-M25 (07/2026), e.g. T03 hash-based identification, T46/T47 version and configuration information | §3 hashes and versions as supporting records | Logging tests (T31–T45) concern the machine itself |"""

M0_LIMITS = [
    "Analysis at block/network level only: a network that writes one tag and reads another is "
    "treated as if every output depended on every input (over-approximation).",
    "Indirect addressing, pointers, ANY/VARIANT, REF_TO, PEEK/POKE and copy instructions with a "
    "length are not resolved; operands found in them are recorded but memory aliasing is not modelled.",
    "Operand directions of F-system instructions, Logix safety instructions and AOI parameters are "
    "not in the M0 catalogue; such operands are recorded as read and written (conservative).",
    "Execution order inside a network and between tasks/cycles is not modelled.",
    "Know-how-protected blocks and source-protected AOIs are black boxes; their content is never opened.",
    "F-signatures and Rockwell safety signatures are not computed or checked by the scripts; "
    "section 3 records values read by the customer in their own tool.",
    "Some format details used by the scripts are UNVERIFIED (see the script sources and "
    "docs/research/08-format-samples.md).",
    "Script results were checked by hand against TIA / Studio 5000 cross-references only for the "
    "safety functions listed in section 5.",
]


def esc(s):
    """Escape a value for a Markdown table cell."""
    return str(s).replace("|", "\\|").replace("\n", " ")


def fill(meta, key, what):
    v = meta.get(key)
    return esc(v) if v not in (None, "") else "[TO FILL: %s]" % what


def table(headers, rows):
    out = ["| " + " | ".join(headers) + " |", "|" + "---|" * len(headers)]
    for r in rows:
        out.append("| " + " | ".join(esc(c) for c in r) + " |")
    return "\n".join(out)


def bullets(items, empty="none"):
    items = list(items)
    return "\n".join("- " + i for i in items) if items else "- " + empty


def build_sections(inv_old, inv_new, diff, impact, trace_new, meta):
    sfs = impact["sfs"]
    changes = diff["changes"]
    by_id = {c["id"]: c for c in changes}
    sem = [c for c in changes if c["semantic"]]
    s = impact["summary"]
    retest = [t for sf in sfs for t in sf["suggested_retest"]["repeat"]]
    no_retest = [t for sf in sfs for t in sf["suggested_retest"]["not_repeat_suggested"]]
    not_read = [f for inv in (inv_old, inv_new) for f in inv["files"] if f["status"] in ("rejected", "unsupported", "reader-error")]
    lim = []
    for f in not_read:
        lim.append("File not read: %s (%s: %s)" % (f["path"], f["status"], f["reason"]))
    for label, inv in (("baseline", inv_old), ("changed", inv_new)):
        by_kind = inv["summary"]["unknown_by_kind"]
        if by_kind:
            lim.append("Unknown constructs in %s export: %s (full list in the inventory JSON)" % (
                label, ", ".join("%s %d" % kv for kv in by_kind.items())))
        prot = [u["name"] for u in inv["units"] if u["protected"]]
        if prot:
            lim.append("Protected blocks (black boxes) in %s export: %s" % (label, ", ".join(prot)))
    for sf in sfs:
        for item in sf["limits"]:
            lim.append("%s: %s" % (sf["sf_id"], item))
    for n in diff.get("notes", []):
        lim.append("Diff note: %s" % n)

    sec = {}
    sec["summary"] = bullets([
        "Changes analysed: %d (%d semantic, %d non-semantic such as comments or texts)"
        % (len(changes), len(sem), len(changes) - len(sem)),
        "Safety functions flagged as affected: %s · not affected: %s · unknown (check by hand): %s"
        % (", ".join(s["affected"]) or "none", ", ".join(s["not_affected"]) or "none", ", ".join(s["unknown"]) or "none"),
        "Re-validation suggestion: repeat %s; not repeat %s (reasons in §8)"
        % (", ".join(sorted(set(retest))) or "none listed", ", ".join(sorted(set(no_retest))) or "none listed"),
        "Open points and limitations: %d specific to this analysis plus %d general limits of the M0 scripts, see §9"
        % (len(lim), len(M0_LIMITS)),
    ])

    def inv_line(inv, label):
        sm = inv["summary"]
        return "%s export: %d files (%s), %d blocks/routines (%d safety, %d protected), %d networks; languages: %s" % (
            label, sm["files_total"], ", ".join("%s %d" % kv for kv in sm["files_by_format"].items()),
            sm["units_total"], sm["units_safety"], sm["units_protected"], sm["networks_total"],
            ", ".join("%s %d" % kv for kv in sm["networks_by_language"].items()) or "none")

    sec["scope_method"] = bullets([
        inv_line(inv_old, "Baseline"),
        inv_line(inv_new, "Changed"),
        "Not analysed: %d file(s) the scripts could not read (listed in §9); constructs reported as unknown: %d"
        % (len(not_read), inv_old["summary"]["unknown_total"] + inv_new["summary"]["unknown_total"]),
        "Method: CONCIERGE_PILOT.md §6 (safety-function list, export and inventory, mapping, change "
        "analysis). Scripts: LogicProof M0 concierge tools version %s (inventory, xref, trace, diff, impact, report)."
        % TOOL_VERSION,
        "Change list authority: the vendor compare (TIA compare editor with the Safety criterion / "
        "Studio 5000 compare); the export diff is reconciled with it: %s" % fill(meta, "compare_reconciliation", "reconciliation result"),
        "Conservative rule: unknown or uncertain elements are counted as affected or as unknown, never as not affected.",
    ])

    def hashes(inv):
        return "%d files, see Annex C (combined: %s)" % (
            len(inv["files"]), sha256_bytes("".join(f["sha256"] for f in inv["files"]).encode("ascii"))[:16] + "…")

    sec["versions_table"] = table(
        ["", "Baseline (accepted)", "Changed version"],
        [
            ["Project file / export name", fill(meta, "baseline_name", "baseline export name"), fill(meta, "changed_name", "changed export name")],
            ["SHA-256 of export files", hashes(inv_old), hashes(inv_new)],
            ["Collective F-signature / safety signature (read by customer in TIA / Studio 5000)",
             fill(meta, "f_signature_baseline", "value read by the customer"), fill(meta, "f_signature_changed", "value read by the customer")],
            ["Date / author of change", "", fill(meta, "change_date_author", "date and author")],
        ],
    )

    sf_rows = []
    for sf in sfs:
        r = sf["sf"]
        sf_rows.append([sf["sf_id"], r.get("name", ""), r.get("plr", ""), r.get("sensor", ""), r.get("logic", ""), r.get("actuator", ""), r.get("tests", "")])
    sec["sf_table"] = table(["SF-ID", "Name", "PLr / SIL", "Sensor", "Logic", "Actuator", "Validation test IDs"], sf_rows) + \
        "\n\nSource document and revision: %s" % fill(meta, "sf_source_document", "risk assessment / SRS, revision")

    parts = []
    usage = Counter()
    for t in trace_new["sfs"]:
        for n in t["networks"]:
            usage["%s/%s" % (n["unit"], n["network"])] += 1
    for t in trace_new["sfs"]:
        parts.append("### %s" % t["sf_id"])
        parts.append("Outputs: %s" % ", ".join("`%s`" % o["tag"] for o in t["outputs"]))
        parts.append("")
        parts.append(table(
            ["Depth", "Block / network", "Program part", "Certainty", "Unknown constructs"],
            [[n["depth"], "%s/%s" % (n["unit"], n["network"]), "safety" if n["unit_safety"] else "standard",
              n["certainty"], "yes" if n["unknown_constructs"] else "no"] for n in t["networks"]],
        ))
        parts.append("")
        parts.append("Trace stopped at (no writer in the export: physical inputs, HMI, communication or data outside the export): "
                     + (", ".join("`%s`" % (b["tag"] if b["scope"] == "global" else "%s::#%s" % (b["owner"], b["tag"])) for b in t["boundaries"]) or "none"))
        parts.append("")
        parts.append("Black boxes (protected): %s · unresolved calls: %s"
                     % (", ".join(t["black_boxes"]) or "none", ", ".join(t["unresolved_calls"]) or "none"))
        parts.append("")
    shared = sorted(k for k, v in usage.items() if v > 1)
    parts.append("**Shared elements** (in the trace of more than one safety function): %s" % (", ".join(shared) or "none"))
    parts.append("")
    parts.append("**Manual check against TIA / Studio 5000 cross-references** (at least 3 safety functions): %s"
                 % fill(meta, "manual_check", "which safety functions, by whom, when, result"))
    parts.append("")
    parts.append("Map corrections made in review: %s" % fill(meta, "map_corrections", "count and list"))
    sec["sf_map"] = "\n".join(parts)

    sec["change_list"] = table(
        ["Change-ID", "Element", "Type", "Safety program or standard", "Semantic", "Source"],
        [[c["id"], _elem(c), c["change"], "safety" if c["safety"] else "standard", "yes" if c["semantic"] else "no", "export diff (diff.py)"]
         for c in changes],
    ) + "\n\nReconcile with the vendor compare result; record differences in §9."

    s2s = {}
    for e in impact.get("standard_to_safety", []):
        s2s.setdefault(e["change"], []).append(e)
    per_change = []
    changed_elems = {_elem(c) for c in sem}
    for c in sem:
        per_change.append("### %s: %s (%s)" % (c["id"], esc(_elem(c)), c["change"]))
        flagged, unchanged, unknown = [], [], []
        for sf in sfs:
            for a in sf["affected_by"]:
                if a["change"] == c["id"]:
                    flagged.append("%s (confidence: %s; %s version): %s" % (sf["sf_id"], a["confidence"], a["version"], " → ".join(a["path"])))
                    for n in a.get("path_networks", [])[1:]:
                        if n not in changed_elems:
                            unchanged.append("%s (%s)" % (n, sf["sf_id"]))
            for u in sf["unknown_by"]:
                if u["change"] == c["id"]:
                    unknown.append("%s: %s" % (sf["sf_id"], u["reason"]))
        per_change.append("- Safety functions flagged (the changed element is in their traced influence set), with the evidence path: "
                          + ("; ".join(flagged) or "none found"))
        per_change.append("- Unchanged elements affected through this change (Siemens §11.10 step 2, unchanged data): "
                          + (", ".join(sorted(set(unchanged))) or "none found"))
        per_change.append("- Standard → safety effects: " + ("; ".join(
            "writes %s, read by safety network(s) %s" % (e["tag"], ", ".join(e["safety_readers"])) for e in s2s.get(c["id"], [])) or "none found"))
        if unknown:
            per_change.append("- Effect unknown, check by hand: " + "; ".join(unknown))
        per_change.append("- Reasoning in plain words: %s" % fill(meta, "reasoning_" + c["id"], "engineer's reasoning for " + c["id"]))
        per_change.append("")
    sec["impact_per_change"] = "\n".join(per_change) if per_change else "No semantic change found by the export diff."

    rv_rows, reasons = [], []
    for sf in sfs:
        for t in sf["suggested_retest"]["repeat"]:
            rv_rows.append([t, sf["sf_id"], "yes (suggested)", "status %s: %s" % (sf["status"], sf["reason"])])
        for t in sf["suggested_retest"]["not_repeat_suggested"]:
            rv_rows.append([t, sf["sf_id"], "no (suggested)", sf["reason"]])
        if sf["status"] == "not affected":
            reasons.append("%s: %s" % (sf["sf_id"], sf["reason"]))
        if not sf["sf"].get("tests"):
            reasons.append("%s: no validation test IDs recorded (traceability gap)" % sf["sf_id"])
    sec["revalidation"] = table(["Test ID", "Safety function", "Repeat?", "Reason"], rv_rows) + \
        "\n\nTests missing from the validation plan (if any): %s\n\nUnaffected safety functions and notes:\n%s\n\nThe customer's safety engineer decides." % (
            fill(meta, "missing_tests", "tests missing from the validation plan"), bullets(reasons))

    sec["limitations"] = bullets(lim + M0_LIMITS) + "\n\nQuestions to the customer: %s" % fill(meta, "open_questions", "open questions")

    sec["cross_reference"] = CROSS_REFERENCE
    sec["approval"] = fill(meta, "approval", "customer signature")

    annex = ["A. Path diagrams per SF: paths are listed in §5 and §7 (draw box-and-arrow diagrams by hand if needed).",
             "", "B. Full dependency lists: see the xref and trace outputs (CSV/JSON) kept with this report.",
             "", "C. Hashes of input files (SHA-256):", ""]
    rows = [["baseline", f["path"], f["sha256"], f["status"]] for f in inv_old["files"]]
    rows += [["changed", f["path"], f["sha256"], f["status"]] for f in inv_new["files"]]
    annex.append(table(["Version", "File", "SHA-256", "Read status"], rows))
    annex += ["", "D. Tool and script versions:", ""]
    annex.append(bullets(sorted({"%s %s (%s)" % (d["header"]["tool"], d["header"]["tool_version"], d["header"]["schema"])
                                 for d in (inv_old, inv_new, diff, impact, trace_new)} | {"report.py %s" % TOOL_VERSION})
                         + ["Python: %s" % fill(meta, "python_version", "output of python3 --version")]))
    sec["annex"] = "\n".join(annex)
    sec["disclaimer"] = POLICY_DISCLAIMER

    for key, what in (("customer", "company"), ("machine_type", "machine type"), ("project", "project name"),
                      ("report_id", "LP-PILOT-YYYY-NN"), ("version", "x.y"), ("date", "date"),
                      ("prepared_by", "name"), ("fs_advisor", "name/qualification, if involved"),
                      ("approved_by", "name, role, date, signature")):
        sec[key] = fill(meta, key, what)
    return sec


def _elem(c):
    net = c["network_new"] or c["network_old"]
    if c["unit"]:
        return "%s/%s" % (c["unit"], net) if net else c["unit"]
    return c["file_new"] or c["file_old"]


def render(template, sections):
    used = set()

    def sub(m):
        key = m.group(1)
        if key in sections:
            used.add(key)
            return sections[key]
        return m.group(0)

    text = re.sub(r"\{\{([a-z_]+)\}\}", sub, template)
    unknown = sorted(set(re.findall(r"\{\{([a-z_]+)\}\}", text)))
    return text, unknown


def md_to_html(md, title):
    """Very small Markdown subset to HTML: headings, tables, lists, quotes, paragraphs, `code`."""

    def inline(s):
        s = html.escape(s, quote=False)
        s = re.sub(r"`([^`]+)`", r"<code>\1</code>", s)
        return re.sub(r"\*\*([^*]+)\*\*", r"<strong>\1</strong>", s)

    out = ['<!DOCTYPE html>', '<html lang="en"><head><meta charset="utf-8">',
           "<title>%s</title>" % html.escape(title),
           "<style>body{font-family:sans-serif;max-width:60em;margin:2em auto;line-height:1.4}"
           "table{border-collapse:collapse}td,th{border:1px solid #999;padding:.2em .4em;vertical-align:top}"
           "blockquote{border-left:4px solid #999;margin-left:0;padding-left:1em}</style>",
           "</head><body>"]
    lines = md.split("\n")
    i = 0
    while i < len(lines):
        ln = lines[i]
        if ln.startswith("#"):
            level = len(ln) - len(ln.lstrip("#"))
            out.append("<h%d>%s</h%d>" % (level, inline(ln[level:].strip()), level))
        elif ln.startswith("|"):
            rows = []
            while i < len(lines) and lines[i].startswith("|"):
                rows.append(lines[i])
                i += 1
            out.append("<table>")
            for k, r in enumerate(rows):
                if k == 1 and re.match(r"^\|(-+\|)+$", r.replace(" ", "")):
                    continue
                cells = [c.replace("\\|", "|") for c in re.split(r"(?<!\\)\|", r.strip())[1:-1]]
                tag = "th" if k == 0 else "td"
                out.append("<tr>" + "".join("<%s>%s</%s>" % (tag, inline(c.strip()), tag) for c in cells) + "</tr>")
            out.append("</table>")
            continue
        elif ln.startswith("- "):
            out.append("<ul>")
            while i < len(lines) and lines[i].startswith("- "):
                out.append("<li>%s</li>" % inline(lines[i][2:]))
                i += 1
            out.append("</ul>")
            continue
        elif ln.startswith(">"):
            quote = []
            while i < len(lines) and lines[i].startswith(">"):
                quote.append(lines[i][1:].strip())
                i += 1
            out.append("<blockquote><p>%s</p></blockquote>" % inline(" ".join(quote)))
            continue
        elif ln.strip() == "---":
            out.append("<hr>")
        elif ln.strip():
            out.append("<p>%s</p>" % inline(ln))
        i += 1
    out.append("</body></html>")
    return "\n".join(out) + "\n"


def main(argv=None):
    p = argparse.ArgumentParser(
        description="Supporting report (Markdown/HTML) from the M0 script outputs, following "
        "CONCIERGE_PILOT.md section 7 (LogicProof M0).",
        epilog="Stdlib only, offline. Decision support; the customer's responsible person decides.",
    )
    p.add_argument("--inventory-old", required=True)
    p.add_argument("--inventory-new", required=True)
    p.add_argument("--diff", required=True)
    p.add_argument("--impact", required=True)
    p.add_argument("--trace-new", required=True)
    p.add_argument("--meta", default=None, help="JSON with fields filled in by a person")
    p.add_argument("--template", default=None, help="Markdown template with {{placeholders}}")
    p.add_argument("--format", choices=("md", "html"), default="md")
    p.add_argument("--out", "-o", default="-")
    add_common_args(p)
    args = p.parse_args(argv)
    mb = args.max_bytes
    docs = [read_json(x, mb) for x in (args.inventory_old, args.inventory_new, args.diff, args.impact, args.trace_new)]
    meta = read_json(args.meta, mb) if args.meta else {}
    if not isinstance(meta, dict):
        p.error("--meta must contain a JSON object")
    template = DEFAULT_TEMPLATE
    if args.template:
        from concierge_common import decode_text, read_limited

        template = decode_text(read_limited(args.template, mb))
    sections = build_sections(*docs, meta=meta)
    text, unknown = render(template, sections)
    inputs = [input_record(os.path.basename(x), x) for x in
              (args.inventory_old, args.inventory_new, args.diff, args.impact, args.trace_new, args.meta, args.template) if x]
    stamp = "<!-- report.py %s; inputs: %s -->\n" % (
        TOOL_VERSION, "; ".join("%s sha256=%s" % (r["path"], r["sha256"]) for r in sorted(inputs, key=lambda r: r["path"])))
    if args.format == "html":
        page = md_to_html(text, "Safety change impact analysis: supporting report")
        first, rest = page.split("\n", 1)
        out = first + "\n" + stamp + rest
    else:
        out = stamp + "\n" + text
    write_text(args.out, out)
    if unknown:
        sys.stderr.write("report: unknown placeholders left in the template: %s\n" % ", ".join(unknown))
    todo = len(re.findall(r"\[TO FILL:", text))
    sys.stderr.write("report: written; %d [TO FILL] fields remain for a person to complete\n" % todo)
    return 0


if __name__ == "__main__":
    sys.exit(main())
