"""Hardened input handling: DOCTYPE/ENTITY refusal, depth and size caps, encodings."""

import json
import os
import unittest

from _helpers import TempDir, run_script

import concierge_common as cc


BILLION_LAUGHS = b"""<?xml version="1.0"?>
<!DOCTYPE lolz [
 <!ENTITY lol "lol">
 <!ENTITY lol2 "&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;">
 <!ENTITY lol3 "&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;">
]>
<Document><x>&lol3;</x></Document>
"""

XXE = b"""<?xml version="1.0"?>
<!DOCTYPE d [ <!ENTITY xxe SYSTEM "file:///etc/passwd"> ]>
<Document>&xxe;</Document>
"""


def nested(depth):
    return b"<Document>" + b"<a>" * depth + b"</a>" * depth + b"</Document>"


class XmlSafetyTest(unittest.TestCase):
    def test_doctype_is_refused_before_parsing(self):
        for payload in (BILLION_LAUGHS, XXE, b"<!doctype x><x/>", b"<?xml version='1.0'?>\n<!DOCTYPE x SYSTEM 'x.dtd'><x/>"):
            with self.assertRaises(cc.InputRejected) as ctx:
                cc.parse_xml_bytes(payload)
            self.assertIn("refused", str(ctx.exception))

    def test_entity_without_doctype_is_refused(self):
        with self.assertRaises(cc.InputRejected):
            cc.parse_xml_bytes(b"<x><!ENTITY a 'b'></x>")

    def test_depth_cap(self):
        cc.parse_xml_bytes(nested(50), max_depth=100)
        with self.assertRaises(cc.InputRejected) as ctx:
            cc.parse_xml_bytes(nested(150), max_depth=100)
        self.assertIn("deeper", str(ctx.exception))

    def test_default_depth_cap_applies(self):
        with self.assertRaises(cc.InputRejected):
            cc.parse_xml_bytes(nested(cc.DEFAULT_MAX_DEPTH + 10))

    def test_element_count_cap(self):
        data = b"<r>" + b"<a/>" * 50 + b"</r>"
        with self.assertRaises(cc.InputRejected):
            cc.parse_xml_bytes(data, max_elements=20)

    def test_malformed_and_utf16_are_refused(self):
        with self.assertRaises(cc.InputRejected):
            cc.parse_xml_bytes(b"<a><b></a>")
        with self.assertRaises(cc.InputRejected):
            cc.parse_xml_bytes("<a/>".encode("utf-16"))

    def test_bom_is_accepted(self):
        root = cc.parse_xml_bytes(b"\xef\xbb\xbf<?xml version='1.0' encoding='utf-8'?><Document/>")
        self.assertEqual(root.tag, "Document")

    def test_size_cap(self):
        with TempDir() as d:
            p = os.path.join(d, "big.xml")
            with open(p, "wb") as f:
                f.write(b"<Document>" + b" " * 2000 + b"</Document>")
            with self.assertRaises(cc.InputRejected):
                cc.read_limited(p, 1000)
            self.assertTrue(cc.read_limited(p, 5000))

    def test_inventory_reports_rejected_files_and_continues(self):
        with TempDir() as d:
            exp = os.path.join(d, "export")
            os.makedirs(exp)
            with open(os.path.join(exp, "laughs.xml"), "wb") as f:
                f.write(BILLION_LAUGHS)
            with open(os.path.join(exp, "deep.xml"), "wb") as f:
                f.write(nested(cc.DEFAULT_MAX_DEPTH + 5))
            with open(os.path.join(exp, "big.L5X"), "wb") as f:
                f.write(b"<RSLogix5000Content>" + b" " * 5000 + b"</RSLogix5000Content>")
            out = os.path.join(d, "inv.json")
            run_script("inventory.py", exp, "--out", out, "--max-bytes", "4096")
            with open(out, encoding="utf-8") as f:
                body = f.read()
            inv = json.loads(body)
            status = {f["path"]: (f["status"], f["reason"]) for f in inv["files"]}
            self.assertEqual(status["laughs.xml"][0], "rejected")
            self.assertIn("DOCTYPE", status["laughs.xml"][1])
            self.assertEqual(status["deep.xml"][0], "rejected")
            self.assertIn("deeper", status["deep.xml"][1])
            self.assertEqual(status["big.L5X"][0], "rejected")
            self.assertIn("limit", status["big.L5X"][1])
            # Rejected files are still hashed and listed as unknown, never dropped.
            for f in inv["files"]:
                self.assertEqual(len(f["sha256"]), 64)
            kinds = [u["kind"] for u in inv["unknown"]]
            self.assertEqual(kinds.count("rejected"), 3)
            # No entity text was expanded anywhere in the output.
            self.assertNotIn("lollollol", body)


class TagPathTest(unittest.TestCase):
    def test_round_trip_with_dots_spaces_and_quotes(self):
        parts = [("Safety.DataFromStandard", None), ("x", "3"), ('we"ird name', "*")]
        text = cc.format_path(parts, quote_first=True)
        self.assertEqual(text, '"Safety.DataFromStandard".x[3]."we""ird name"[*]')
        self.assertEqual(cc.parse_path(text), parts)

    def test_overlap_rules(self):
        p = cc.parse_path
        self.assertTrue(cc.paths_overlap(p('"DB".a'), p('"DB".a.b')))
        self.assertTrue(cc.paths_overlap(p('"DB"'), p('"DB".a')))
        self.assertTrue(cc.paths_overlap(p('"db".A'), p('"DB".a')))  # case-insensitive: conservative
        self.assertTrue(cc.paths_overlap(p("arr[*].q"), p("arr[3].q")))
        self.assertFalse(cc.paths_overlap(p("arr[2].q"), p("arr[3].q")))
        self.assertFalse(cc.paths_overlap(p('"DB".a'), p('"DB".b')))


if __name__ == "__main__":
    unittest.main()
