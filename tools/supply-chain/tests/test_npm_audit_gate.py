"""Tests for tools/supply-chain/npm-audit-gate.py (no network: saved pnpm audit JSON only).

Run: python3 -I -m unittest discover -s tools/supply-chain/tests -v
The advisories below are SYNTHETIC (made-up ids and packages), never real advisories.
"""
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

GATE = pathlib.Path(__file__).resolve().parents[1] / "npm-audit-gate.py"


def audit_json(advisories):
    counts = {k: 0 for k in ("info", "low", "moderate", "high", "critical")}
    adv = {}
    for i, (sev, ghsa, module) in enumerate(advisories, start=1):
        counts[sev] += 1
        adv[str(1000 + i)] = {
            "id": 1000 + i,
            "github_advisory_id": ghsa,
            "cves": [],
            "module_name": module,
            "findings": [{"version": "1.0.0", "paths": [module]}],
            "vulnerable_versions": "<2.0.0",
            "severity": sev,
            "title": f"SYNTHETIC {sev} advisory",
            "url": "https://example.invalid/advisory",
        }
    return {"actions": [], "advisories": adv, "muted": [],
            "metadata": {"vulnerabilities": counts, "dependencies": 3, "totalDependencies": 3}}


class GateTest(unittest.TestCase):
    def run_gate(self, prod, full, assessments=None, today="2026-12-16", extra=()):
        with tempfile.TemporaryDirectory() as d:
            dp = pathlib.Path(d)
            (dp / "prod.json").write_text(json.dumps(prod), encoding="utf-8")
            (dp / "full.json").write_text(json.dumps(full), encoding="utf-8")
            (dp / "a.json").write_text(json.dumps({"assessments": assessments or []}), encoding="utf-8")
            p = subprocess.run(
                [sys.executable, "-I", str(GATE), "--from-json", str(dp / "prod.json"),
                 str(dp / "full.json"), "--assessments", str(dp / "a.json"), "--today", today,
                 "--record", str(dp / "rec.json"), *extra],
                capture_output=True, text=True, check=False,
            )
            rec = json.loads((dp / "rec.json").read_text()) if (dp / "rec.json").exists() else None
            return p.returncode, p.stdout + p.stderr, rec

    def test_clean_audit_passes_and_writes_a_record(self):
        rc, out, rec = self.run_gate(audit_json([]), audit_json([]))
        self.assertEqual(rc, 0, out)
        self.assertIn("npm-audit-gate: passed", out)
        self.assertEqual(rec["schema"], "logicproof.npm-audit-record/1")
        self.assertEqual([r["command"] for r in rec["runs"]], ["pnpm audit --prod", "pnpm audit"])

    def test_prod_moderate_fails_but_dev_moderate_does_not(self):
        rc, out, _ = self.run_gate(audit_json([("moderate", "GHSA-test-0001", "a")]), audit_json([]))
        self.assertEqual(rc, 1, out)
        rc, out, _ = self.run_gate(audit_json([]), audit_json([("moderate", "GHSA-test-0002", "b")]))
        self.assertEqual(rc, 0, out)
        self.assertIn("below threshold", out)

    def test_dev_high_and_unknown_severity_fail(self):
        rc, out, _ = self.run_gate(audit_json([]), audit_json([("high", "GHSA-test-0003", "c")]))
        self.assertEqual(rc, 1, out)
        full = audit_json([("low", "GHSA-test-0004", "d")])
        full["advisories"]["1001"]["severity"] = "weird"
        rc, out, _ = self.run_gate(audit_json([]), full)
        self.assertEqual(rc, 1, out)

    def test_unexpired_waiver_passes_and_expired_or_undated_fails(self):
        adv = audit_json([("critical", "GHSA-test-0005", "e")])
        waiver = {
            "vulnerability": "GHSA-test-0005", "status": "not_affected",
            "justification": "vulnerable_code_not_in_execute_path",
            "impact_statement": "SYNTHETIC: only the CLI of e is affected; we import its parser.",
            "assessed_by": "tester", "date": "2026-12-16", "expires": "2027-01-31",
        }
        rc, out, _ = self.run_gate(audit_json([]), adv, [waiver])
        self.assertEqual(rc, 0, out)
        self.assertIn("WAIVED", out)
        rc, out, _ = self.run_gate(audit_json([]), adv, [waiver], today="2027-02-01")
        self.assertEqual(rc, 1, out)
        self.assertIn("expired", out)
        undated = {k: v for k, v in waiver.items() if k != "expires"}
        rc, out, _ = self.run_gate(audit_json([]), adv, [undated])
        self.assertEqual(rc, 1, out)
        self.assertIn("must expire", out)

    def test_fixed_or_under_investigation_does_not_waive(self):
        adv = audit_json([("high", "GHSA-test-0006", "f")])
        for status in ("fixed", "under_investigation"):
            a = {"vulnerability": "GHSA-test-0006", "status": status, "assessed_by": "t",
                 "date": "2026-12-16", "expires": "2027-01-31"}
            rc, out, _ = self.run_gate(audit_json([]), adv, [a])
            self.assertEqual(rc, 1, out)

    def test_not_affected_without_reason_is_refused(self):
        a = {"vulnerability": "GHSA-test-0007", "status": "not_affected", "assessed_by": "t",
             "date": "2026-12-16", "expires": "2027-01-31"}
        rc, out, _ = self.run_gate(audit_json([]), audit_json([]), [a])
        self.assertNotEqual(rc, 0, out)
        self.assertIn("never claim not_affected without a reason", out)

    def test_pnpm_error_output_is_exit_2(self):
        err = {"error": {"code": "ERR_PNPM_AUDIT_BAD_RESPONSE", "message": "SYNTHETIC offline"}}
        rc, out, rec = self.run_gate(err, err)
        self.assertEqual(rc, 2, out)
        self.assertIsNone(rec)


if __name__ == "__main__":
    unittest.main()
