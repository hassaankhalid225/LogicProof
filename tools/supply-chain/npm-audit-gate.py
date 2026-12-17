#!/usr/bin/env python3
"""CI gate over `pnpm audit` for the web app's npm dependencies (ADR-0037, SECURE_DEVELOPMENT §14).

Runs `pnpm audit --prod --json` (packages shipped in the bundle's web app) and `pnpm audit --json`
(everything, incl. dev and build tooling), using the same summary as
deploy/bundle/npm-audit-record.py, and fails when an advisory at or above the threshold has no
valid waiver:

  shipped runtime (`--prod`)   fails at severity >= moderate   (--prod-level)
  everything                   fails at severity >= high       (--full-level)

Lower severities are printed and do not fail. A waiver is a reviewed assessment in
docs/security/vex-assessments.json (the same file make-vex.py turns into OpenVEX statements,
validated by make-vex.py's own rules: not_affected needs an OpenVEX justification and an impact
statement, affected needs an action statement) for that vulnerability id, with status
not_affected or affected AND an `expires` date (YYYY-MM-DD, UTC) that has not passed. A waiver
without an expiry date, an expired waiver, or a `fixed` / `under_investigation` assessment for
an advisory pnpm still reports does not waive anything.

Network: the two pnpm audit calls send the public package names and versions of
pnpm-lock.yaml to the npm registry (development/CI only, never on a customer site).

Exit codes: 0 gate passed, 1 gate failed, 2 the audit could not run (no JSON from pnpm).

Usage: python3 -I tools/supply-chain/npm-audit-gate.py [--record OUT.json]
           [--from-json PROD.json FULL.json] [--assessments FILE] [--today YYYY-MM-DD]
"""
import argparse
import datetime
import hashlib
import importlib.util
import json
import pathlib
import sys

REPO = pathlib.Path(__file__).resolve().parents[2]
LEVELS = ["info", "low", "moderate", "high", "critical"]
WAIVABLE = ("not_affected", "affected")


sys.dont_write_bytecode = True  # importing the deploy/bundle scripts must not leave __pycache__


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


RECORD = load("npm_audit_record", REPO / "deploy" / "bundle" / "npm-audit-record.py")
VEX = load("make_vex", REPO / "deploy" / "bundle" / "make-vex.py")


def vuln_id(adv):
    """The id make-vex.py uses for an npm advisory."""
    return adv.get("github_advisory_id") or f"npm-{adv.get('id', 'UNKNOWN')}"


def rank(sev):
    return LEVELS.index(sev) if sev in LEVELS else len(LEVELS)  # unknown severity counts as worst


def waiver(assessment, today):
    """(ok, reason) for an assessment used as a CI waiver."""
    if assessment is None:
        return False, "no assessment in vex-assessments.json"
    status = assessment.get("status")
    if status not in WAIVABLE:
        return False, f"assessment status {status!r} does not waive (needs not_affected or affected)"
    exp = assessment.get("expires", "")
    try:
        exp_date = datetime.date.fromisoformat(exp)
    except (TypeError, ValueError):
        return False, f"assessment has no valid expires date ({exp!r}); a CI waiver must expire"
    if exp_date < today:
        return False, f"waiver expired on {exp}; re-assess"
    return True, f"waived until {exp}: {status} (assessed by {assessment['assessed_by']} on {assessment['date']})"


def gate(runs, reviewed, levels, today):
    """Prints one line per advisory; returns the number of failing advisories."""
    failures = 0
    for (command, _), summary in zip(RECORD.RUNS, runs):
        threshold = levels[command]
        advisories = summary["advisories"]
        counts = summary.get("vulnerabilities", {})
        print(f"{command}: {len(advisories)} advisories over {summary['dependencies']} packages "
              f"{json.dumps(counts, sort_keys=True)}; fails at >= {threshold}")
        for adv in advisories:
            vid = vuln_id(adv)
            sev = adv.get("severity", "")
            where = f"{adv.get('module_name', '?')}@{','.join(adv.get('versions', [])) or '?'}"
            head = f"  {vid} [{sev or 'unknown severity'}] {where}: {adv.get('title', '')}"
            if rank(sev) < rank(threshold):
                print(f"{head}\n    below threshold, not failing (record it in VEX when releasing)")
                continue
            ok, why = waiver(reviewed.get(vid), today)
            print(f"{head}\n    {'WAIVED' if ok else 'FAIL'}: {why}")
            if not ok:
                failures += 1
    return failures


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--from-json", nargs=2, metavar=("PROD", "FULL"),
                    help="saved `pnpm audit --json` outputs instead of running pnpm")
    ap.add_argument("--record", help="also write a logicproof.npm-audit-record/1 file here")
    ap.add_argument("--assessments", default=str(VEX.DEFAULT_ASSESSMENTS))
    ap.add_argument("--prod-level", default="moderate", choices=LEVELS)
    ap.add_argument("--full-level", default="high", choices=LEVELS)
    ap.add_argument("--today", help="YYYY-MM-DD (tests); default: today in UTC")
    a = ap.parse_args()

    today = (datetime.date.fromisoformat(a.today) if a.today
             else datetime.datetime.now(datetime.timezone.utc).date())
    reviewed = VEX.assessments(a.assessments)  # exits non-zero on an assessment without reasons
    if a.from_json:
        raws = [json.loads(pathlib.Path(f).read_text(encoding="utf-8")) for f in a.from_json]
    else:
        try:
            raws = [RECORD.audit(args) for _, args in RECORD.RUNS]
        except SystemExit as e:  # npm-audit-record exits with a message when pnpm gave no JSON
            print(e, file=sys.stderr)
            return 2
    for raw in raws:
        if "error" in raw or "metadata" not in raw:
            print(f"npm-audit-gate: pnpm audit returned no audit result: {json.dumps(raw)[:300]}",
                  file=sys.stderr)
            return 2
    runs = [RECORD.summarize(cmd, raw) for (cmd, _), raw in zip(RECORD.RUNS, raws)]
    levels = {"pnpm audit --prod": a.prod_level, "pnpm audit": a.full_level}

    lock = REPO / "pnpm-lock.yaml"
    recorded = REPO / "docs" / "security" / "npm-audit.json"
    if recorded.is_file() and lock.is_file():
        rec = json.loads(recorded.read_text(encoding="utf-8"))
        if rec.get("lockfile_sha256") != hashlib.sha256(lock.read_bytes()).hexdigest():
            print("note: docs/security/npm-audit.json was recorded for another pnpm-lock.yaml; "
                  "re-run deploy/bundle/npm-audit-record.py before the next release bundle")

    if a.record:
        record = {
            "schema": "logicproof.npm-audit-record/1",
            "date": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
            "tool": f"pnpm {RECORD.tool_version(['pnpm', '--version'])}",
            "registry": RECORD.tool_version(["pnpm", "config", "get", "registry"]),
            "lockfile_sha256": hashlib.sha256(lock.read_bytes()).hexdigest(),
            "runs": runs,
        }
        pathlib.Path(a.record).parent.mkdir(parents=True, exist_ok=True)
        pathlib.Path(a.record).write_text(json.dumps(record, indent=2, sort_keys=True) + "\n",
                                          encoding="utf-8")

    failures = gate(runs, reviewed, levels, today)
    if failures:
        print(f"npm-audit-gate: FAILED, {failures} advisory(ies) at or above the threshold without "
              "a valid waiver (docs/security/DEPENDENCY_AUDIT.md, 'CI gate and waivers')")
        return 1
    print("npm-audit-gate: passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
