"""Shared test helpers for the LogicProof M0 concierge scripts (stdlib unittest only).

All fixtures under tests/fixtures are SYNTHETIC and hand-written for these tests. They are
not vendor exports, not customer code and not copied from third-party projects.
"""

import os
import shutil
import subprocess
import sys
import tempfile

TESTS_DIR = os.path.dirname(os.path.abspath(__file__))
TOOLS_DIR = os.path.dirname(TESTS_DIR)
FIXTURES = os.path.join(TESTS_DIR, "fixtures")
PROJ_V1 = os.path.join(FIXTURES, "proj_v1")
PROJ_V2 = os.path.join(FIXTURES, "proj_v2")
UNKNOWNS = os.path.join(FIXTURES, "unknowns")
SF_OUTPUTS = os.path.join(FIXTURES, "sf_outputs.csv")
SF_LIST = os.path.join(FIXTURES, "sf_list.csv")

if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)


def run_script(name, *args, cwd=None, expect_ok=True):
    """Run a script the way the README says: python3 -I <script> ..."""
    cmd = [sys.executable, "-I", os.path.join(TOOLS_DIR, name)] + [str(a) for a in args]
    proc = subprocess.run(cmd, cwd=cwd, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    if expect_ok and proc.returncode != 0:
        raise AssertionError("%s failed (%d):\n%s" % (name, proc.returncode, proc.stderr.decode("utf-8", "replace")))
    return proc


def run_pipeline(out_dir):
    """Run every script on the synthetic baseline/changed projects. Returns output paths."""
    o = lambda n: os.path.join(out_dir, n)  # noqa: E731
    run_script("inventory.py", PROJ_V1, "--label", "baseline", "--out", o("inv_baseline.json"))
    run_script("inventory.py", PROJ_V2, "--label", "changed", "--out", o("inv_changed.json"))
    run_script("xref.py", PROJ_V1, "--out", o("xref_baseline.csv"), "--by-tag", o("xref_baseline_by_tag.csv"))
    run_script("xref.py", PROJ_V2, "--out", o("xref_changed.csv"), "--by-tag", o("xref_changed_by_tag.csv"))
    run_script("trace.py", "--xref", o("xref_baseline.csv"), "--outputs", SF_OUTPUTS, "--out", o("trace_baseline.json"))
    run_script("trace.py", "--xref", o("xref_changed.csv"), "--outputs", SF_OUTPUTS, "--out", o("trace_changed.json"),
               "--csv", o("trace_changed.csv"))
    run_script("diff.py", PROJ_V1, PROJ_V2, "--out", o("diff.json"))
    run_script("impact.py", "--diff", o("diff.json"), "--trace-old", o("trace_baseline.json"),
               "--trace-new", o("trace_changed.json"), "--sf-list", SF_LIST, "--xref-new", o("xref_changed.csv"),
               "--out", o("impact.json"))
    common = ["--inventory-old", o("inv_baseline.json"), "--inventory-new", o("inv_changed.json"),
              "--diff", o("diff.json"), "--impact", o("impact.json"), "--trace-new", o("trace_changed.json")]
    run_script("report.py", *(common + ["--out", o("report.md")]))
    run_script("report.py", *(common + ["--format", "html", "--out", o("report.html")]))
    run_script("census_export.py", "--inventory", o("inv_changed.json"), "--xref", o("xref_changed.csv"),
               "--trace", o("trace_changed.json"), "--out", o("census.json"))
    return sorted(os.listdir(out_dir))


class TempDir(object):
    def __enter__(self):
        self.path = tempfile.mkdtemp(prefix="lp-concierge-test-")
        return self.path

    def __exit__(self, *exc):
        shutil.rmtree(self.path, ignore_errors=True)
