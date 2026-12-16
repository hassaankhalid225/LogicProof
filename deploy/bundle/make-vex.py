#!/usr/bin/env python3
"""OpenVEX skeleton for a release bundle (ADR-0021 D-11: VEX ships with every bundle from M8).

Inputs, all offline:
  --deny-json   output of `cargo deny --offline --format json check advisories` (JSON lines;
                uses the RustSec advisory database already cached by cargo-deny, no fetch)
  --deny-toml   deny.toml (advisories the project chose to ignore, with their reasons)
  --db-dir      the cached advisory-db checkout (for its commit id and date), optional
  --version, --epoch (SOURCE_DATE_EPOCH), --tooling (cargo-deny version)

Every advisory cargo-deny reports for the dependency graph becomes a statement with status
"under_investigation": a person must assess it and set not_affected (with a justification),
affected (with an action statement) or fixed before the bundle is released. Ignored
advisories from deny.toml are listed the same way with the recorded reason as status_notes.
An empty statement list means: no RustSec advisory matched the locked Rust dependencies in
that database snapshot. npm dependencies are NOT covered (no offline advisory source).

Deterministic: sorted statements, timestamp from --epoch, no random ids.
"""
import argparse
import datetime
import json
import pathlib
import re
import subprocess
import sys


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
    a = ap.parse_args()

    product = f"pkg:generic/logicproof@{a.version}"
    ts = datetime.datetime.fromtimestamp(a.epoch, datetime.timezone.utc).strftime(
        "%Y-%m-%dT%H:%M:%SZ"
    )
    statements = []
    for adv in advisories_from_deny(a.deny_json):
        st = {
            "vulnerability": {"name": adv["id"]},
            "products": [
                {"@id": product, "subcomponents": [{"@id": p} for p in adv["packages"]]}
            ],
            "status": "under_investigation",
            "status_notes": f"SKELETON: reported by cargo-deny ({adv['severity']}): "
            f"{adv['title']}. Assess and set not_affected/affected/fixed before release.",
        }
        if adv["aliases"]:
            st["vulnerability"]["aliases"] = adv["aliases"]
        statements.append(st)
    for ig in ignored_from_toml(a.deny_toml):
        statements.append(
            {
                "vulnerability": {"name": ig["id"]},
                "products": [{"@id": product}],
                "status": "under_investigation",
                "status_notes": "SKELETON: ignored in deny.toml"
                + (f" ({ig['reason']})" if ig["reason"] else "")
                + ". Record the not_affected justification before release.",
            }
        )
    statements.sort(key=lambda s: (s["vulnerability"]["name"], s["status_notes"]))
    doc = {
        "@context": "https://openvex.dev/ns/v0.2.0",
        "@id": f"https://logicproof.invalid/vex/logicproof-{a.version}",
        "author": "LogicProof release process (generated skeleton; needs human review)",
        "timestamp": ts,
        "version": 1,
        "tooling": f"{a.tooling}; {db_info(a.db_dir)}; deploy/bundle/make-vex.py. "
        "Covers the locked Rust dependencies only; npm dependencies of the web app are not "
        "covered (no offline advisory source).",
        "statements": statements,
    }
    json.dump(doc, sys.stdout, indent=2, sort_keys=True, ensure_ascii=False)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
