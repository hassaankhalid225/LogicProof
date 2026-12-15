"""Readers: SimaticML, SIMATIC SD and L5X on synthetic fixtures; unknown constructs."""

import unittest

from _helpers import PROJ_V1, UNKNOWNS

import concierge_formats as cf


def _accesses(results, unit, network):
    for r in results:
        for u in r["units"]:
            if u["name"] == unit:
                for n in u["networks"]:
                    if n["id"] == network:
                        return {(a["scope"], a["tag"]): (a["mode"], a["certainty"]) for a in n["accesses"]}
    raise AssertionError("no %s/%s" % (unit, network))


def _unit(results, name):
    for r in results:
        for u in r["units"]:
            if u["name"] == name:
                return u
    raise AssertionError("no unit " + name)


class ReaderTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.v1, cls.v1_skipped = cf.parse_folder(PROJ_V1, 10 * 1024 * 1024)
        cls.unk, _ = cf.parse_folder(UNKNOWNS, 10 * 1024 * 1024)

    def test_all_fixture_files_read(self):
        self.assertEqual({r["status"] for r in self.v1}, {"parsed"})
        self.assertEqual(self.v1_skipped, [])

    def test_simaticml_safety_block(self):
        u = _unit(self.v1, "Main_Safety")
        self.assertTrue(u["safety"])
        self.assertIn("ProgrammingLanguage=F_FBD", u["safety_evidence"])
        self.assertEqual(len(u["networks"]), 4)
        acc = _accesses(self.v1, "Main_Safety", "NW1")
        self.assertEqual(acc[("global", '"DataFromSafety".fbRunning')], ("w", "catalogue"))
        self.assertEqual(acc[("global", '"DataToSafety".reqRun')][0], "r")
        acc2 = _accesses(self.v1, "Main_Safety", "NW2")
        self.assertEqual(acc2[("local", "lastAck")], ("rw", "catalogue"))  # edge memory
        self.assertEqual(acc2[("local", "faultsClear")], ("w", "catalogue"))

    def test_f_system_instruction_pins_are_conservative(self):
        acc = _accesses(self.v1, "Main_Safety", "NW3")
        # ESTOP1 pin names are not in the catalogue: operand recorded rw (unknown widens).
        self.assertEqual(acc[("global", '"EStopChannel"')], ("rw", "conservative"))
        self.assertEqual(acc[("local", "instEstop")], ("rw", "catalogue"))

    def test_scl_token_stream(self):
        acc = _accesses(self.v1, "Std_Counter", "NW2")
        self.assertEqual(acc[("global", '"Stats".cycleTotal')][0], "w")
        self.assertEqual(acc[("local", "cycleCount")][0], "r")

    def test_calls_and_instances(self):
        u = _unit(self.v1, "CyclicMain")
        self.assertEqual(sorted(c["callee"] for c in u["calls"]), ["Std_Counter", "Std_Modes"])
        acc = _accesses(self.v1, "CyclicMain", "NW2")
        self.assertEqual(acc[("global", '"Std_Counter_DB"')][0], "rw")

    def test_simatic_sd(self):
        u = _unit(self.v1, "Conveyor")
        self.assertEqual(u["format"], "simatic-sd")
        self.assertEqual(u["kind"], "FB")
        acc = _accesses(self.v1, "Conveyor", "NW1")
        self.assertEqual(acc[("global", '"ConvStartPB"')][0], "r")
        self.assertEqual(acc[("local", "convRun")][0], "w")
        acc2 = _accesses(self.v1, "Conveyor", "NW2")
        self.assertEqual(acc2[("global", '"ConvMotor"')][0], "w")
        self.assertEqual(acc2[("local", "timerStart")][0], "rw")

    def test_l5x(self):
        u = _unit(self.v1, "SafetyProg/MainRoutine")
        self.assertTrue(u["safety"])
        acc = _accesses(self.v1, "SafetyProg/MainRoutine", "Rung1")
        self.assertEqual(acc[("global", "SafeOut1")], ("w", "catalogue"))
        self.assertEqual(acc[("local", "ResetDone")], ("r", "catalogue"))
        std = _unit(self.v1, "StdProg/MainRoutine")
        self.assertFalse(std["safety"])

    def test_signatures_are_not_computed(self):
        l5x = [r for r in self.v1 if r["format"] == "l5x"][0]
        self.assertNotIn("signature", " ".join(sorted(l5x["meta"])).replace("safety_signature_attribute_present", ""))

    def test_unknown_constructs_are_reported_not_dropped(self):
        kinds = {(u["kind"], u["name"]) for r in self.unk for u in r["unknown"]}
        self.assertIn(("unknown-part", "FancyNewBox"), kinds)
        self.assertIn(("unknown-element", "Frobnicate"), kinds)
        self.assertIn(("unobserved-namespace-version", "NetworkSource/FlgNet/v9"), kinds)
        self.assertIn(("unsupported-language", "Graph"), kinds)
        self.assertIn(("unknown-instruction", "ZZZ_UNKNOWN"), kinds)
        self.assertIn(("unsupported-language", "SFC"), kinds)
        self.assertIn(("unknown-format", ".txt"), kinds)

    def test_unknown_widens_to_read_and_write(self):
        acc = _accesses(self.unk, "Odd_Block", "NW1")
        for tag in ('"OddInput"', '"OddMystery"', '"OddOutput"'):
            self.assertEqual(acc[("global", tag)], ("rw", "conservative"))
        graph = _accesses(self.unk, "Odd_Block", "NW2")
        self.assertEqual(graph[("global", '"OddGraphTag"')], ("rw", "conservative"))
        rung = _accesses(self.unk, "OddProg/OddRung", "Rung0")
        self.assertEqual(rung[("global", "OddTagB")], ("rw", "conservative"))
        self.assertEqual(rung[("global", "OddTagC")], ("w", "catalogue"))

    def test_unknown_networks_are_flagged(self):
        u = _unit(self.unk, "Odd_Block")
        self.assertTrue(all(n["unknown_count"] > 0 for n in u["networks"]))

    def test_protected_block_is_a_black_box(self):
        u = _unit(self.unk, "Protected_Block")
        self.assertTrue(u["protected"])
        self.assertEqual(u["networks"], [])
        self.assertIn("IsKnowHowProtected=true", u["protection_evidence"])

    def test_unreadable_file_is_listed(self):
        txt = [r for r in self.unk if r["path"] == "notes.txt"][0]
        self.assertEqual(txt["status"], "unsupported")
        self.assertEqual(len(txt["sha256"]), 64)


class TextHelpersTest(unittest.TestCase):
    def test_strip_comments_keeps_quoted_identifiers(self):
        s = cf.strip_comments('"a//b" := 1; // comment\n(* block *) x := \'str // no\';')
        self.assertIn('"a//b"', s)
        self.assertNotIn("comment", s)
        self.assertNotIn("block", s)
        self.assertNotIn("str", s)
        self.assertEqual(s.count("\n"), 1)

    def test_siemens_operands(self):
        ops = cf.siemens_operands('#a.b[#i] := "DB x".y + 16#FF + T#2s;', "FB1")
        texts = [(t.scope, t.text) for t, _, _, _ in ops]
        self.assertIn(("local", "a.b[*]"), texts)
        self.assertIn(("global", '"DB x".y'), texts)
        self.assertNotIn(("local", "FF"), texts)


if __name__ == "__main__":
    unittest.main()
