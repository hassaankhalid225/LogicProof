"""census_export.py: anonymised statistics only. No identifier from the input may appear."""

import json
import os
import re
import unittest

from _helpers import PROJ_V2, SF_OUTPUTS, UNKNOWNS, TempDir, run_script

import concierge_common as cc


def identifiers(inventory, xref_path):
    """Every customer-side identifier we can find in the M0 outputs: unit names, tag path
    parts, file names, program names and safety-function IDs."""
    names = set()
    for f in inventory["files"]:
        for part in re.split(r"[/.]", f["path"]):
            names.add(part)
        names.add(f["path"])
    for u in inventory["units"]:
        names.add(u["name"])
        names.update(u["name"].split("/"))
        for c in u["calls"]:
            names.add(c["callee"])
    for row in cc.read_csv(xref_path):
        if row.get("tag") and row["row_kind"] == "access":
            for name, _ in cc.parse_path(row["tag"]):
                names.add(name)
        if row.get("tag_owner"):
            names.add(row["tag_owner"])
    with open(SF_OUTPUTS, encoding="utf-8") as f:
        names.update(re.findall(r"SF-\d+", f.read()))
    # Drop vendor vocabulary and file extensions that may legitimately appear (e.g. 'xml').
    return {n for n in names if len(n) >= 4 and n.lower() not in {"xml", "l5x", "s7dcl", "s7res", "fixtures"}}


class CensusTest(unittest.TestCase):
    def run_census(self, export_dir, with_trace):
        with TempDir() as d:
            o = lambda n: os.path.join(d, n)  # noqa: E731
            run_script("inventory.py", export_dir, "--label", "Customer-ACME-Line-7", "--out", o("inv.json"))
            run_script("xref.py", export_dir, "--out", o("xref.csv"))
            args = ["--inventory", o("inv.json"), "--xref", o("xref.csv"), "--out", o("census.json")]
            if with_trace:
                run_script("trace.py", "--xref", o("xref.csv"), "--outputs", SF_OUTPUTS, "--out", o("trace.json"))
                args += ["--trace", o("trace.json")]
            run_script("census_export.py", *args)
            with open(o("inv.json"), encoding="utf-8") as f:
                inv = json.load(f)
            with open(o("census.json"), encoding="utf-8") as f:
                text = f.read()
            ids = identifiers(inv, o("xref.csv"))
            hashes = {f["sha256"] for f in inv["files"]}
            return text, ids, hashes

    def assert_anonymous(self, text, ids, hashes):
        self.assertGreater(len(ids), 10)
        leaked = sorted(i for i in ids if i in text)
        self.assertEqual(leaked, [], "identifiers leaked into the census: %s" % leaked)
        for h in hashes:
            self.assertNotIn(h, text, "export file hash leaked into the census")
        self.assertNotIn("Customer-ACME-Line-7", text)  # the free-text label never leaves

    def test_project_census_is_anonymous(self):
        text, ids, hashes = self.run_census(PROJ_V2, with_trace=True)
        self.assert_anonymous(text, ids, hashes)
        doc = json.loads(text)
        self.assertEqual(doc["files_by_format"]["simaticml"], 4)
        self.assertEqual(doc["standard_to_safety"]["tags_written_by_standard_and_read_by_safety"], 2)
        self.assertEqual([t["sf"] for t in doc["trace_sizes"]], [1, 2, 3])
        self.assertIn("Part:ESTOP1", doc["constructs"])  # vendor vocabulary is kept

    def test_unknown_names_are_bucketed(self):
        text, ids, hashes = self.run_census(UNKNOWNS, with_trace=False)
        self.assert_anonymous(text, ids, hashes)
        for unknown_name in ("FancyNewBox", "ZZZ_UNKNOWN", "Frobnicate", "notes"):
            self.assertNotIn(unknown_name, text)
        doc = json.loads(text)
        self.assertIn("Part:(other)", doc["constructs"])
        self.assertIn("RLL:(other)", doc["constructs"])
        self.assertEqual(doc["know_how_protection"]["protected_units"], 1)
        self.assertGreater(sum(doc["unknown_by_kind"].values()), 0)


if __name__ == "__main__":
    unittest.main()
