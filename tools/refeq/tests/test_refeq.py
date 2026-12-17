"""Unit tests of tools/refeq/refeq.py with fake binaries (no Rust build, no network).

The fakes are small Python programs that print their arguments with full paths (so equal
binaries give equal outputs only if both are given the same paths, as `record` prints the
paths it writes) and write the files `record` and `report` are asked to write.
"""
import contextlib
import io
import os
import pathlib
import stat
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parents[1]))
import refeq  # noqa: E402

FAKE = '''#!{python} -I
import sys
args = sys.argv[1:]
if args[0] == "keygen":
    open(args[args.index("--out") + 1] + ".key", "w").write("k")
    sys.exit(0)
for flag in ("--out", "--report-out"):
    if flag in args:
        open(args[args.index(flag) + 1], "w").write(args[0] + {tag!r})
out = " ".join(args)  # full paths: the real binary prints the paths it writes
if {differ!r} and args[0] == "diff":
    out += " changed"
print(out)
sys.exit(1 if args[0] == "impact" else 0)
'''


def fake(dir, name, differ=False, tag=""):
    p = pathlib.Path(dir) / name
    p.write_text(FAKE.format(python=sys.executable, differ=differ, tag=tag))
    p.chmod(p.stat().st_mode | stat.S_IXUSR)
    return str(p)


def eval_tree(root):
    pd = pathlib.Path(root) / "open" / "P1"
    (pd / "base").mkdir(parents=True)
    (pd / "m" / "m1").mkdir(parents=True)
    (pd / "m" / "m2").mkdir(parents=True)
    (pd / "register.json").write_text("{}")
    (pd / "hints.json").write_text("{}")
    return pd


@unittest.skipIf(os.name != "posix", "fake binaries need a POSIX shebang")
class RefeqTest(unittest.TestCase):
    def run_main(self, args):
        out = io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
            code = refeq.main(args)
        return code, out.getvalue()

    def test_finds_every_mutation_pair(self):
        with tempfile.TemporaryDirectory() as d:
            pd = eval_tree(d)
            pairs = refeq.find_pairs(d, refeq.SETS)
            self.assertEqual([p[3].name for p in pairs], ["m1", "m2"])
            self.assertTrue(all(p[1] == pd for p in pairs))

    def test_equal_binaries_give_no_difference(self):
        with tempfile.TemporaryDirectory() as d:
            eval_tree(d)
            a, b = fake(d, "a"), fake(d, "b")
            code, out = self.run_main(["--ref", a, "--new", b, "--eval-dir", d, "--jobs", "1",
                                       "--record-every", "1", "--slice-every", "1", "--ir-every", "1"])
            self.assertEqual(code, 0, out)
            # 4 commands + record/report (2) + slice + 3 ir forms, per pair.
            self.assertIn("total: 2 pairs, 20 comparisons, 0 differences", out)

    def test_a_different_output_is_reported(self):
        with tempfile.TemporaryDirectory() as d:
            eval_tree(d)
            a, b = fake(d, "a"), fake(d, "b", differ=True)
            code, out = self.run_main(["--ref", a, "--new", b, "--eval-dir", d, "--jobs", "1"])
            self.assertEqual(code, 1)
            self.assertIn("diff-json: exit 0 vs 0, stdout DIFF, stderr same", out)

    def test_a_different_written_file_is_reported(self):
        with tempfile.TemporaryDirectory() as d:
            eval_tree(d)
            a, b = fake(d, "a"), fake(d, "b", tag="x")
            code, out = self.run_main(["--ref", a, "--new", b, "--eval-dir", d, "--jobs", "1",
                                       "--record-every", "1"])
            self.assertEqual(code, 1)
            self.assertIn("record/report: differs", out)

    def test_no_pairs_fails(self):
        with tempfile.TemporaryDirectory() as d:
            a = fake(d, "a")
            code, _ = self.run_main(["--ref", a, "--new", a, "--eval-dir", d])
            self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main()
