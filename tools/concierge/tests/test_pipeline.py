"""End-to-end: every script run as `python3 -I`, expected results, determinism, headers."""

import csv
import hashlib
import json
import os
import re
import unittest

from _helpers import PROJ_V1, TempDir, run_pipeline, run_script


def sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


class PipelineTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls._tmp = TempDir()
        cls.out = cls._tmp.__enter__()
        cls.files = run_pipeline(cls.out)

    @classmethod
    def tearDownClass(cls):
        cls._tmp.__exit__(None, None, None)

    def load(self, name):
        with open(os.path.join(self.out, name), encoding="utf-8") as f:
            return json.load(f)

    def text(self, name):
        with open(os.path.join(self.out, name), encoding="utf-8") as f:
            return f.read()

    def test_every_script_produced_output(self):
        for name in ("inv_baseline.json", "xref_changed.csv", "trace_changed.json", "diff.json",
                     "impact.json", "report.md", "report.html", "census.json"):
            self.assertIn(name, self.files)

    def test_deterministic_output(self):
        with TempDir() as second:
            run_pipeline(second)
            for name in self.files:
                with open(os.path.join(self.out, name), "rb") as a, open(os.path.join(second, name), "rb") as b:
                    self.assertEqual(a.read(), b.read(), "output differs between runs: " + name)

    def test_headers_carry_input_hashes_and_version(self):
        inv = self.load("inv_baseline.json")
        h = inv["header"]
        self.assertEqual(h["tool"], "inventory.py")
        self.assertTrue(h["tool_version"])
        recorded = {r["path"]: r["sha256"] for r in h["inputs"]}
        for rel, digest in recorded.items():
            self.assertEqual(digest, sha(os.path.join(PROJ_V1, *rel.split("/"))))
        self.assertEqual(len(recorded), 7)
        first = self.text("xref_changed.csv").splitlines()[0]
        self.assertTrue(first.startswith("# tool=xref.py version="))
        trace = self.load("trace_changed.json")["header"]
        self.assertEqual({r["path"] for r in trace["inputs"]}, {"xref_changed.csv", "sf_outputs.csv"})

    def test_json_has_no_timestamps(self):
        for name in self.files:
            body = self.text(name)
            self.assertIsNone(re.search(r"20\d\d-\d\d-\d\dT\d\d:\d\d", body), name)

    def test_xref_standard_to_safety(self):
        with open(os.path.join(self.out, "xref_changed_by_tag.csv"), encoding="utf-8") as f:
            rows = list(csv.DictReader(ln for ln in f if not ln.startswith("#")))
        flagged = {r["tag"] for r in rows if r["standard_to_safety"] == "yes"}
        self.assertEqual(flagged, {'"DataToSafety".reqRun', "StdResetReq"})

    def test_trace_paths(self):
        t = {sf["sf_id"]: sf for sf in self.load("trace_changed.json")["sfs"]}
        nets2 = {"%s/%s" % (n["unit"], n["network"]) for n in t["SF-02"]["networks"]}
        self.assertIn("Std_Modes/NW1", nets2)
        self.assertIn("Main_Safety/NW1", nets2)
        nets1 = {"%s/%s" % (n["unit"], n["network"]) for n in t["SF-01"]["networks"]}
        self.assertNotIn("Std_Modes/NW1", nets1)
        bounds = {b["tag"] for b in t["SF-01"]["boundaries"]}
        self.assertIn('"DoorClosed"', bounds)
        path = [n for n in t["SF-03"]["networks"] if n["unit"] == "StdProg/MainRoutine"][0]["path"]
        self.assertEqual(path[-1], "output SafeOut1")

    def test_diff_noise_filter_and_comment_only(self):
        d = self.load("diff.json")
        kinds = {(c["unit"], c["network_new"]): c["change"] for c in d["changes"]}
        # Std_Counter.xml differs only in DocumentInfo/Created and whitespace: no change.
        self.assertFalse(any(c["unit"] == "Std_Counter" for c in d["changes"]))
        # Std_Modes.xml: IDs renumbered (noise), NW1 logic changed, NW2 comment changed.
        self.assertEqual(kinds[("Std_Modes", "NW1")], "network-modified")
        self.assertEqual(kinds[("Std_Modes", "NW2")], "network-comment-only")
        self.assertEqual(kinds[("StdProg/MainRoutine", "Rung0")], "network-modified")
        self.assertEqual(kinds[("Conveyor", "NW2")], "network-modified")
        self.assertEqual(d["summary"]["semantic"], 3)

    def test_impact_results(self):
        imp = self.load("impact.json")
        self.assertEqual(imp["summary"]["affected"], ["SF-02", "SF-03"])
        self.assertEqual(imp["summary"]["not_affected"], ["SF-01"])
        sf1 = [s for s in imp["sfs"] if s["sf_id"] == "SF-01"][0]
        self.assertIn("No changed element", sf1["reason"])
        self.assertEqual(sf1["suggested_retest"]["not_repeat_suggested"], ["VT-01"])
        self.assertEqual(len(imp["standard_to_safety"]), 2)

    def test_unknown_change_is_never_not_affected(self):
        with TempDir() as d:
            # Changed version has an extra file the scripts cannot read.
            import shutil

            v2 = os.path.join(d, "v2")
            shutil.copytree(PROJ_V1, v2)
            with open(os.path.join(v2, "extra.bin"), "wb") as f:
                f.write(b"\x00\x01")
            o = lambda n: os.path.join(d, n)  # noqa: E731
            run_script("xref.py", PROJ_V1, "--out", o("x1.csv"))
            run_script("xref.py", v2, "--out", o("x2.csv"))
            from _helpers import SF_OUTPUTS

            run_script("trace.py", "--xref", o("x1.csv"), "--outputs", SF_OUTPUTS, "--out", o("t1.json"))
            run_script("trace.py", "--xref", o("x2.csv"), "--outputs", SF_OUTPUTS, "--out", o("t2.json"))
            run_script("diff.py", PROJ_V1, v2, "--out", o("d.json"))
            run_script("impact.py", "--diff", o("d.json"), "--trace-old", o("t1.json"), "--trace-new", o("t2.json"),
                       "--out", o("i.json"))
            with open(o("i.json"), encoding="utf-8") as f:
                imp = json.load(f)
            self.assertEqual(imp["summary"]["not_affected"], [])
            self.assertEqual(imp["summary"]["unknown"], ["SF-01", "SF-02", "SF-03"])

    def test_report_content_and_wording(self):
        md = self.text("report.md")
        self.assertTrue(md.startswith("<!-- report.py "))
        for needle in ("## 1. Summary", "## 9. Limitations and open points", "decision-support tool",
                       "It does not certify", "[TO FILL: value read by the customer]",
                       "Manual check against TIA / Studio 5000 cross-references"):
            self.assertIn(needle, md)
        low = md.lower()
        self.assertNotIn("guarantee", low)
        # 'certif' only appears negated.
        for m in re.finditer(r"certif", low):
            self.assertIn("not certify", low[max(0, m.start() - 20): m.end() + 5])
        html = self.text("report.html")
        self.assertTrue(html.startswith("<!DOCTYPE html>"))
        self.assertIn("<table>", html)

    def test_help_works_for_every_script(self):
        for name in ("inventory.py", "xref.py", "trace.py", "diff.py", "impact.py", "report.py", "census_export.py"):
            proc = run_script(name, "--help")
            self.assertIn(b"usage:", proc.stdout)


if __name__ == "__main__":
    unittest.main()
