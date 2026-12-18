"""Unit tests of the difference classes of tools/refeq/groupeq.py (ADR-0061; no Rust build)."""
import base64
import json
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import groupeq  # noqa: E402

C = {"kind": "variable-index", "reason": "variable-index", "unit": "u", "unit_name": "Main",
     "network": 1, "op": 0, "source": ["main.scl:3:3"], "writes_top": False}


def contrib(location, elements=None, **over):
    c = dict(C, location=location, **over)
    if elements:
        c["elements"] = elements
    return c


def doc(version, contributors, h="a" * 64, counts=None):
    return json.dumps({
        "analysis_version": version,
        "impact_hash": h,
        "functions": [{"id": "SF-1", "verdict": "unknown", "incompleteness": {"new": {
            "top": False, "counts": counts or {"variable-index": 2},
            "contributors": contributors}}}],
    }).encode()


OLD = [contrib('"A".a[*]'), contrib('"A".a[10]'), contrib('"A".a[2]'),
       contrib('"A".a[2]', op=1)]
NEW = [contrib('"A".a[*]', ['"A".a[2]', '"A".a[10]']), contrib('"A".a[2]', op=1)]


class Classify(unittest.TestCase):
    def test_identical_and_version(self):
        a = doc("lp-analysis/7", OLD)
        self.assertEqual(groupeq.classify(a, a), "identical")
        self.assertEqual(groupeq.classify(a, doc("lp-analysis/8", OLD)), "version")
        self.assertEqual(
            groupeq.classify(a, doc("lp-analysis/8", OLD, h="b" * 64)), "version+hashes")

    def test_grouping_is_accepted(self):
        self.assertEqual(
            groupeq.classify(doc("lp-analysis/7", OLD), doc("lp-analysis/8", NEW, h="b" * 64)),
            "version+hashes+grouping")

    def test_a_group_without_the_own_entry_of_w_is_accepted(self):
        old = [c for c in OLD if c["location"] != '"A".a[*]']
        self.assertEqual(
            groupeq.classify(doc("lp-analysis/7", old), doc("lp-analysis/8", NEW)),
            "version+hashes+grouping")

    def test_lost_added_or_changed_information_is_other(self):
        old = doc("lp-analysis/7", OLD)
        lost = [contrib('"A".a[*]', ['"A".a[2]']), contrib('"A".a[2]', op=1)]
        self.assertEqual(groupeq.classify(old, doc("lp-analysis/8", lost)), "other")
        added = [contrib('"A".a[*]', ['"A".a[2]', '"A".a[3]', '"A".a[10]']),
                 contrib('"A".a[2]', op=1)]
        self.assertEqual(groupeq.classify(old, doc("lp-analysis/8", added)), "other")
        other_op = [contrib('"A".a[*]', ['"A".a[2]', '"A".a[10]'], op=7), contrib('"A".a[2]', op=1)]
        self.assertEqual(groupeq.classify(old, doc("lp-analysis/8", other_op)), "other")
        counts = doc("lp-analysis/8", NEW, counts={"variable-index": 1})
        self.assertEqual(groupeq.classify(old, counts), "other")

    def test_signed_payload_is_decoded(self):
        def env(version, cs, sig):
            payload = base64.b64encode(doc(version, cs)).decode()
            return json.dumps({"payload": payload, "payloadType": "x",
                               "signatures": [{"keyid": "k", "sig": sig}]}).encode()
        self.assertEqual(
            groupeq.classify(env("lp-analysis/7", OLD, "s1"), env("lp-analysis/8", NEW, "s2")),
            "version+hashes+grouping")
        self.assertEqual(
            groupeq.classify(env("lp-analysis/7", OLD, "s1"), env("lp-analysis/8", OLD[:1], "s2")),
            "other")

    def test_text(self):
        a = b"analysis lp-analysis/7 hash " + b"a" * 64 + b"\n  why widened (new): x\n    [v] 1\nend"
        b = b"analysis lp-analysis/8 hash " + b"b" * 64 + b"\n  why widened (new): x\n    [v] 2\nend"
        self.assertEqual(groupeq.classify(a, a.replace(b"/7", b"/8")), "version/hashes (text)")
        self.assertEqual(groupeq.classify(a, b), "version/hashes+why-widened lines (text)")
        self.assertEqual(groupeq.classify(a, b.replace(b"end", b"END")), "other")
        self.assertEqual(groupeq.classify(a, b.replace(b": x", b": y")), "other")


if __name__ == "__main__":
    unittest.main()
