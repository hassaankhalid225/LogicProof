#!/usr/bin/env python3
"""Record `pnpm audit` for the web app's npm dependencies (docs/security/npm-audit.json).

npm has no offline advisory database comparable to the RustSec checkout cargo-deny caches, so
the bundle build (offline) cannot audit npm itself. Instead a maintainer runs this script on a
connected development machine, reviews the result and commits the record; make-vex.py turns
each recorded advisory into an OpenVEX statement and names the audit date and lockfile hash in
the VEX tooling note (STALE if pnpm-lock.yaml changed since).

This is a development-time network call to the npm registry: it sends the dependency names and
versions of pnpm-lock.yaml (public packages), never customer data. It is never run on a
customer installation.

Usage: python3 -I deploy/bundle/npm-audit-record.py [--out docs/security/npm-audit.json]
           [--from-json PROD.json FULL.json]   (record saved `pnpm audit --json` outputs)
"""
import argparse
import datetime
import hashlib
import json
import pathlib
import subprocess
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
RUNS = (("pnpm audit --prod", ["--prod"]), ("pnpm audit", []))


def audit(args):
    # pnpm audit exits non-zero when it finds advisories; the JSON is what counts.
    p = subprocess.run(
        ["pnpm", "audit", "--json", *args], cwd=REPO, capture_output=True, text=True, check=False
    )
    try:
        return json.loads(p.stdout)
    except json.JSONDecodeError:
        sys.exit(f"npm-audit-record: pnpm audit {' '.join(args)} gave no JSON: {p.stderr.strip()}")


def summarize(command, raw):
    advisories = []
    for adv in raw.get("advisories", {}).values():
        versions = sorted({f.get("version", "") for f in adv.get("findings", []) if f.get("version")})
        advisories.append(
            {
                "id": adv.get("id"),
                "github_advisory_id": adv.get("github_advisory_id", ""),
                "cves": sorted(adv.get("cves", []) or []),
                "module_name": adv.get("module_name", ""),
                "versions": versions,
                "vulnerable_versions": adv.get("vulnerable_versions", ""),
                "severity": adv.get("severity", ""),
                "title": adv.get("title", ""),
                "url": adv.get("url", ""),
            }
        )
    meta = raw.get("metadata", {})
    return {
        "command": command,
        "dependencies": meta.get("totalDependencies", meta.get("dependencies")),
        "vulnerabilities": meta.get("vulnerabilities", {}),
        "advisories": sorted(advisories, key=lambda a: (a["module_name"], str(a["id"]))),
    }


def tool_version(cmd):
    try:
        return subprocess.run(cmd, capture_output=True, text=True, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return "UNKNOWN"


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--out", default=str(REPO / "docs" / "security" / "npm-audit.json"))
    ap.add_argument("--from-json", nargs=2, metavar=("PROD", "FULL"))
    a = ap.parse_args()
    if a.from_json:
        raws = [json.loads(pathlib.Path(f).read_text(encoding="utf-8")) for f in a.from_json]
    else:
        raws = [audit(args) for _, args in RUNS]
    registry = tool_version(["pnpm", "config", "get", "registry"])
    record = {
        "schema": "logicproof.npm-audit-record/1",
        "date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
        "tool": f"pnpm {tool_version(['pnpm', '--version'])}",
        "registry": registry,
        "lockfile_sha256": hashlib.sha256((REPO / "pnpm-lock.yaml").read_bytes()).hexdigest(),
        "runs": [summarize(cmd, raw) for (cmd, _), raw in zip(RUNS, raws)],
    }
    pathlib.Path(a.out).write_text(json.dumps(record, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    for run in record["runs"]:
        print(f"{run['command']}: {len(run['advisories'])} advisories over {run['dependencies']} packages")


if __name__ == "__main__":
    main()
