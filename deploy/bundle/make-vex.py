#!/usr/bin/env python3
"""OpenVEX skeleton for a release bundle (ADR-0021 D-11: VEX ships with every bundle from M8).

Inputs, all offline:
  --deny-json   output of `cargo deny --offline --format json check advisories` (JSON lines;
                uses the RustSec advisory database already cached by cargo-deny, no fetch)
  --deny-toml   deny.toml (advisories the project chose to ignore, with their reasons)
  --db-dir      the cached advisory-db checkout (for its commit id and date), optional
  --version, --epoch (SOURCE_DATE_EPOCH), --tooling (cargo-deny version)

  --npm-audit   the recorded npm audit (docs/security/npm-audit.json, written on a connected
                machine by deploy/bundle/npm-audit-record.py; default: that file if present)
  --assessments reviewed VEX assessments (docs/security/vex-assessments.json; default: that
                file if present)

Every advisory cargo-deny reports for the dependency graph, and every advisory in the recorded
npm audit, becomes a statement with status "under_investigation", unless a reviewed
assessment for that vulnerability exists: then its status (not_affected with a justification
and an impact statement, affected with an action statement, or fixed) is used, with the
assessment's author and date in status_notes. An assessment that claims not_affected without
a justification and an impact statement, or affected without an action, is refused (non-zero exit):
never claim not_affected without a reason. Ignored advisories from deny.toml are listed the
same way. An empty statement list means: no advisory matched the locked Rust dependencies in
that database snapshot, nor the npm lockfile in the recorded audit (whose date and lockfile
hash the tooling note names; a recorded audit of another lockfile is marked STALE).

Deterministic: sorted statements, timestamp from --epoch, no random ids.
"""
import argparse
import datetime
import hashlib
import json
import pathlib
import re
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
DEFAULT_NPM_AUDIT = REPO / "docs" / "security" / "npm-audit.json"
DEFAULT_ASSESSMENTS = REPO / "docs" / "security" / "vex-assessments.json"

# OpenVEX v0.2.0 status justifications for not_affected.
JUSTIFICATIONS = {
    "component_not_present",
    "vulnerable_code_not_present",
    "vulnerable_code_not_in_execute_path",
    "vulnerable_code_cannot_be_controlled_by_adversary",
    "inline_mitigations_already_exist",
}


def advisories_from_deny(path):
    """Advisory diagnostics; exits 2 if cargo-deny logged an error or gave no summary (an
    empty VEX must never come from a run that did not check anything)."""
    out = []
    summary = False
    for line in pathlib.Path(path).read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line.startswith("{"):
            continue
        d = json.loads(line)
        if d.get("type") == "log" and d.get("fields", {}).get("level") == "ERROR":
            sys.exit(f"make-vex: cargo-deny failed: {d['fields'].get('message', '')}")
        if d.get("type") == "summary":
            summary = True
        if d.get("type") != "diagnostic":
            continue
        f = d.get("fields", {})
        adv = f.get("advisory")
        if not adv:
            continue
        pkgs = []
        for g in f.get("graphs", []):
            k = g.get("Krate") or g.get("krate") or {}
            if k.get("name"):
                pkgs.append(f"pkg:cargo/{k['name']}@{k.get('version', '')}")
        out.append(
            {
                "id": adv.get("id", "UNKNOWN"),
                "aliases": sorted(adv.get("aliases", []) or []),
                "title": adv.get("title", ""),
                "packages": sorted(set(pkgs)),
                "severity": f.get("severity", ""),
            }
        )
    if not summary:
        sys.exit("make-vex: no cargo-deny summary in the input (did the check run?)")
    return out


def ignored_from_toml(path):
    """`ignore = [...]` entries of [advisories]: strings or { id = "...", reason = "..." }."""
    text = pathlib.Path(path).read_text(encoding="utf-8")
    m = re.search(r"^\[advisories\](.*?)^\[", text, re.S | re.M)
    block = m.group(1) if m else ""
    m = re.search(r"^ignore\s*=\s*\[(.*?)\]", block, re.S | re.M)
    if not m:
        return []
    body = m.group(1)
    out = []
    for e in re.finditer(r'\{[^}]*id\s*=\s*"([^"]+)"[^}]*?(?:reason\s*=\s*"([^"]*)")?[^}]*\}', body):
        out.append({"id": e.group(1), "reason": e.group(2) or ""})
    for e in re.finditer(r'^\s*"([A-Z]+-[0-9]{4}-[0-9]+)"', body, re.M):
        out.append({"id": e.group(1), "reason": ""})
    return sorted(out, key=lambda x: x["id"])


def npm_audit(path):
    """Advisories of the recorded npm audit, and a tooling note (date, lockfile, STALE)."""
    p = pathlib.Path(path) if path else None
    if p is None or not p.is_file():
        return [], "npm dependencies NOT covered (no recorded npm audit)"
    rec = json.loads(p.read_text(encoding="utf-8"))
    if rec.get("schema") != "logicproof.npm-audit-record/1":
        sys.exit(f"make-vex: {p}: unknown schema {rec.get('schema')!r}")
    lock = REPO / "pnpm-lock.yaml"
    current = hashlib.sha256(lock.read_bytes()).hexdigest() if lock.is_file() else ""
    stale = "" if rec.get("lockfile_sha256") == current else "STALE (recorded for another pnpm-lock.yaml; re-run) "
    out = []
    for run in rec.get("runs", []):
        for adv in run.get("advisories", []):
            out.append(
                {
                    "id": adv.get("github_advisory_id") or f"npm-{adv.get('id', 'UNKNOWN')}",
                    "aliases": sorted(adv.get("cves", []) or []),
                    "title": adv.get("title", ""),
                    "packages": sorted(
                        {f"pkg:npm/{adv.get('module_name', '')}@{v}" for v in adv.get("versions", [])}
                    ),
                    "severity": adv.get("severity", ""),
                    "source": "pnpm audit",
                }
            )
    counts = ", ".join(
        f"{r.get('command', '?')}: {len(r.get('advisories', []))} advisories over "
        f"{r.get('dependencies', '?')} packages"
        for r in rec.get("runs", [])
    )
    note = (
        f"npm: {stale}recorded audit of {rec.get('date', '?')} ({rec.get('tool', '?')}, "
        f"lockfile sha256 {rec.get('lockfile_sha256', '?')[:16]}...; {counts})"
    )
    # The same advisory can appear in the --prod and the full run.
    uniq = {}
    for a in out:
        u = uniq.setdefault(a["id"], a)
        u["packages"] = sorted(set(u["packages"]) | set(a["packages"]))
    return sorted(uniq.values(), key=lambda a: a["id"]), note


def assessments(path):
    """Reviewed assessments by vulnerability id; refuses claims without their reasons."""
    p = pathlib.Path(path) if path else None
    if p is None or not p.is_file():
        return {}
    doc = json.loads(p.read_text(encoding="utf-8"))
    out = {}
    for a in doc.get("assessments", []):
        vid, status = a.get("vulnerability"), a.get("status")
        who, when = a.get("assessed_by", ""), a.get("date", "")
        if not vid or not who or not when:
            sys.exit(f"make-vex: assessment {a!r}: vulnerability, assessed_by and date are required")
        if status == "not_affected":
            if a.get("justification") not in JUSTIFICATIONS or not a.get("impact_statement"):
                sys.exit(
                    f"make-vex: {vid}: not_affected needs an OpenVEX justification and an "
                    "impact_statement (never claim not_affected without a reason)"
                )
        elif status == "affected":
            if not a.get("action_statement"):
                sys.exit(f"make-vex: {vid}: affected needs an action_statement")
        elif status not in ("fixed", "under_investigation"):
            sys.exit(f"make-vex: {vid}: unknown status {status!r}")
        out[vid] = a
    return out


def apply_assessment(st, a):
    st["status"] = a["status"]
    for k in ("justification", "impact_statement", "action_statement"):
        if a.get(k):
            st[k] = a[k]
    st["status_notes"] = f"Assessed by {a['assessed_by']} on {a['date']}." + (
        f" {a['notes']}" if a.get("notes") else ""
    )


def db_info(db_dir):
    if not db_dir:
        return "advisory-db snapshot not identified"
    try:
        r = subprocess.run(
            ["git", "-C", db_dir, "log", "-1", "--format=%H %cI"],
            capture_output=True, text=True, check=True,
        )
        commit, date = r.stdout.strip().split(" ", 1)
        return f"RustSec advisory-db {commit} ({date})"
    except (OSError, subprocess.CalledProcessError, ValueError):
        return "advisory-db snapshot not identified"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--deny-json", required=True)
    ap.add_argument("--deny-toml", required=True)
    ap.add_argument("--db-dir", default="")
    ap.add_argument("--version", required=True)
    ap.add_argument("--epoch", type=int, required=True)
    ap.add_argument("--tooling", default="cargo-deny")
    ap.add_argument("--npm-audit", default=str(DEFAULT_NPM_AUDIT))
    ap.add_argument("--assessments", default=str(DEFAULT_ASSESSMENTS))
    a = ap.parse_args()
    reviewed = assessments(a.assessments)
    npm_advisories, npm_note = npm_audit(a.npm_audit)

    product = f"pkg:generic/logicproof@{a.version}"
    ts = datetime.datetime.fromtimestamp(a.epoch, datetime.timezone.utc).strftime(
        "%Y-%m-%dT%H:%M:%SZ"
    )
    statements = []
    found = [dict(x, source="cargo-deny") for x in advisories_from_deny(a.deny_json)]
    for adv in found + npm_advisories:
        st = {
            "vulnerability": {"name": adv["id"]},
            "products": [
                {"@id": product, "subcomponents": [{"@id": p} for p in adv["packages"]]}
            ],
            "status": "under_investigation",
            "status_notes": f"SKELETON: reported by {adv['source']} ({adv['severity']}): "
            f"{adv['title']}. Assess and set not_affected/affected/fixed before release.",
        }
        if adv["aliases"]:
            st["vulnerability"]["aliases"] = adv["aliases"]
        if adv["id"] in reviewed:
            apply_assessment(st, reviewed[adv["id"]])
        statements.append(st)
    for ig in ignored_from_toml(a.deny_toml):
        st = {
            "vulnerability": {"name": ig["id"]},
            "products": [{"@id": product}],
            "status": "under_investigation",
            "status_notes": "SKELETON: ignored in deny.toml"
            + (f" ({ig['reason']})" if ig["reason"] else "")
            + ". Record the not_affected justification before release.",
        }
        if ig["id"] in reviewed:
            apply_assessment(st, reviewed[ig["id"]])
        statements.append(st)
    statements.sort(key=lambda s: (s["vulnerability"]["name"], s["status_notes"]))
    doc = {
        "@context": "https://openvex.dev/ns/v0.2.0",
        "@id": f"https://logicproof.invalid/vex/logicproof-{a.version}",
        "author": "LogicProof release process (generated skeleton; needs human review)",
        "timestamp": ts,
        "version": 1,
        "tooling": f"{a.tooling}; {db_info(a.db_dir)}; {npm_note}; deploy/bundle/make-vex.py"
        + (f" with {len(reviewed)} reviewed assessment(s)" if reviewed else "")
        + ". Covers the locked Rust dependencies (cargo-deny, offline)"
        + (
            " and the web app's npm dependencies as of the recorded audit."
            if npm_note.startswith("npm: recorded") or npm_note.startswith("npm: STALE")
            else "; npm dependencies are not covered."
        ),
        "statements": statements,
    }
    json.dump(doc, sys.stdout, indent=2, sort_keys=True, ensure_ascii=False)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
