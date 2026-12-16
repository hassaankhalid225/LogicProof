"""Tests for deploy/backup/backup-check.py (structural checks; no network, no server).

The data folders here are SYNTHETIC and unsigned: backup-check.py checks structure only
(signatures are the job of `logicproof audit verify` and of the lp-server start check, which
deploy/backup/backup-restore-test.sh exercises end to end).

Run: python3 -I -m unittest discover -s deploy/backup/tests -v
"""
import base64
import hashlib
import json
import pathlib
import subprocess
import sys
import tempfile
import unittest

CHECK = pathlib.Path(__file__).resolve().parents[1] / "backup-check.py"


def h(b):
    return hashlib.sha256(b).hexdigest()


def envelope(subject_sha, predicate, predicate_type):
    st = {"_type": "https://in-toto.io/Statement/v1",
          "subject": [{"name": "x", "digest": {"sha256": subject_sha}}],
          "predicateType": predicate_type, "predicate": predicate}
    return json.dumps({"payload": base64.b64encode(json.dumps(st).encode()).decode(),
                       "payloadType": "application/vnd.in-toto+json",
                       "signatures": [{"keyid": "k", "sig": "AAAA"}]}).encode()


def make_log(n):
    lines, prev = [], "0" * 64
    for i in range(n):
        e = {"seq": i, "prev_hash": prev, "action": "genesis" if i == 0 else "import"}
        e["entry_hash"] = h(json.dumps(e, sort_keys=True).encode())
        prev = e["entry_hash"]
        lines.append(json.dumps(e, sort_keys=True).encode() + b"\n")
    return lines


class Folder:
    """A consistent synthetic data folder: log of n entries, state sealed at the last one,
    checkpoint at entry cp."""

    def __init__(self, root, n=5, cp=3, state=b'{"analyses":{}}'):
        self.d = pathlib.Path(root) / "data"
        self.d.mkdir()
        self.lines = make_log(n)
        (self.d / "audit.log").write_bytes(b"".join(self.lines))
        self.state = state
        (self.d / "state.json").write_bytes(state)
        self.seal_at(n - 1, state)
        head = json.loads(self.lines[cp])
        prefix = b"".join(self.lines[: cp + 1])
        (self.d / "audit.checkpoint").write_bytes(envelope(
            h(prefix), {"schema": "logicproof.audit-checkpoint/1", "seq": cp,
                        "entry_hash": head["entry_hash"], "time": "2026-12-16T00:00:00Z"},
            "https://logicproof.invalid/audit-checkpoint/v1"))

    def seal_at(self, seq, state):
        e = json.loads(self.lines[seq])
        (self.d / "state.seal").write_bytes(envelope(
            h(state), {"schema": "logicproof.server-state-seal/1", "audit_seq": seq,
                       "audit_entry_hash": e["entry_hash"], "time": "2026-12-16T00:00:00Z"},
            "https://logicproof.invalid/server-state-seal/v1"))


def run(*args):
    p = subprocess.run([sys.executable, "-I", str(CHECK), *map(str, args)],
                       capture_output=True, text=True, check=False)
    return p.returncode, p.stdout, p.stderr


class SnapshotTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.f = Folder(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def test_consistent_copy_passes_with_its_head(self):
        rc, out, err = run("snapshot", self.f.d)
        self.assertEqual(rc, 0, err)
        s = json.loads(out)
        self.assertEqual(s["audit_seq"], 4)
        self.assertEqual(s["checkpoint_seq"], 3)
        self.assertEqual(s["state_sha256"], h(self.f.state))

    def test_log_longer_than_the_seal_is_inconsistent(self):
        # An action appended an entry after the seal was copied: copy again.
        (self.f.d / "audit.log").write_bytes(b"".join(self.f.lines + make_log(6)[5:]))
        rc, _, err = run("snapshot", self.f.d)
        self.assertEqual(rc, 3, err)
        self.assertIn("an action happened during the copy", err)

    def test_torn_tail_is_inconsistent(self):
        (self.f.d / "audit.log").write_bytes(b"".join(self.f.lines) + b'{"seq": 5, "pre')
        rc, _, err = run("snapshot", self.f.d)
        self.assertEqual(rc, 3, err)
        self.assertIn("partial line", err)

    def test_state_not_sealed_is_inconsistent_and_sealed_next_rolls_forward(self):
        (self.f.d / "state.json").write_bytes(b'{"analyses":{"x":1}}')
        rc, _, err = run("snapshot", self.f.d)
        self.assertEqual(rc, 3, err)
        (self.f.d / "state.json.next").write_bytes(self.f.state)
        rc, out, err = run("snapshot", self.f.d)
        self.assertEqual(rc, 0, err)
        self.assertTrue(json.loads(out)["rolls_forward"])

    def test_checkpoint_beyond_the_log_is_inconsistent_and_a_rewrite_is_unusable(self):
        short = b"".join(self.f.lines[:3])
        (self.f.d / "audit.log").write_bytes(short)
        self.f.lines = self.f.lines[:3]
        self.f.seal_at(2, self.f.state)
        rc, _, err = run("snapshot", self.f.d)
        self.assertEqual(rc, 3, err)
        # Same length, but entry 1 rewritten: the chain breaks before the checkpoint matters.
        other = pathlib.Path(self.tmp.name) / "b"
        other.mkdir()
        f2 = Folder(other)
        lines = list(f2.lines)
        e = json.loads(lines[1]); e["action"] = "rewritten"
        lines[1] = json.dumps(e, sort_keys=True).encode() + b"\n"
        (f2.d / "audit.log").write_bytes(b"".join(lines))
        rc, _, err = run("snapshot", f2.d)
        self.assertEqual(rc, 2, err)

    def test_missing_log_with_state_is_unusable(self):
        (self.f.d / "audit.log").unlink()
        rc, _, err = run("snapshot", self.f.d)
        self.assertEqual(rc, 2, err)


class ObjectsTest(unittest.TestCase):
    def test_objects_are_hashed_and_references_must_exist(self):
        with tempfile.TemporaryDirectory() as t:
            blob = b"SYNTHETIC result"
            k = h(blob)
            state = json.dumps({"analyses": {"CA-1": {"result_sha256": k,
                                                     "approval": {"record_sha256": k}}}}).encode()
            f = Folder(t, state=state)
            (f.d / "objects" / k[:2]).mkdir(parents=True)
            (f.d / "objects" / k[:2] / k[2:]).write_bytes(blob)
            (f.d / "objects" / k[:2] / ".x.tmp").write_bytes(b"in progress")
            rc, out, err = run("objects", f.d)
            self.assertEqual(rc, 0, err)
            self.assertEqual(json.loads(out), {"objects": 1, "compressed": 0, "referenced": 1})
            (f.d / "objects" / k[:2] / k[2:]).write_bytes(b"changed")
            rc, _, err = run("objects", f.d)
            self.assertEqual(rc, 1)
            self.assertIn("does not match its name", err)
            (f.d / "objects" / k[:2] / k[2:]).unlink()
            rc, _, err = run("objects", f.d)
            self.assertEqual(rc, 1)
            self.assertIn("named by the state is missing", err)

    def test_lp_cas_zstd_objects_are_named_checked_and_counted(self):
        # lp-cas stores most objects as objects/ab/cdef….zst (ADR-0040, ADR-0044); their
        # content is checked by `lp-server verify-store`, their names here.
        with tempfile.TemporaryDirectory() as t:
            k = h(b"SYNTHETIC result")
            state = json.dumps({"analyses": {"CA-1": {"result_sha256": k}}}).encode()
            f = Folder(t, state=state)
            (f.d / "objects" / k[:2]).mkdir(parents=True)
            (f.d / "objects" / k[:2] / (k[2:] + ".zst")).write_bytes(b"(zstd frame)")
            rc, out, err = run("objects", f.d)
            self.assertEqual(rc, 0, err)
            self.assertEqual(json.loads(out), {"objects": 1, "compressed": 1, "referenced": 1})
            (f.d / "objects" / k[:2] / k[2:]).write_bytes(b"SYNTHETIC result")
            rc, _, err = run("objects", f.d)
            self.assertEqual(rc, 1)
            self.assertIn("stored twice", err)
            (f.d / "objects" / k[:2] / k[2:]).unlink()
            (f.d / "objects" / k[:2] / "zz.zst").write_bytes(b"x")
            rc, _, err = run("objects", f.d)
            self.assertEqual(rc, 1)
            self.assertIn("not an object name", err)

    def test_release_objects_are_references_too(self):
        # release.rs: register_sha256, pack_sha256 and logic[].sha256 name objects.
        with tempfile.TemporaryDirectory() as t:
            blobs = [b"SYNTHETIC register", b"SYNTHETIC pack", b"SYNTHETIC logic"]
            reg, pack, logic = (h(b) for b in blobs)
            state = json.dumps({"releases": {"R-1": {
                "register_sha256": reg, "pack_sha256": pack, "manifest_sha256": h(b"not stored"),
                "logic": [{"origin": "a.scl", "sha256": logic}]}}}).encode()
            f = Folder(t, state=state)
            for b in blobs:
                k = h(b)
                (f.d / "objects" / k[:2]).mkdir(parents=True, exist_ok=True)
                (f.d / "objects" / k[:2] / k[2:]).write_bytes(b)
            rc, out, err = run("objects", f.d)
            self.assertEqual(rc, 0, err)
            self.assertEqual(json.loads(out), {"objects": 3, "compressed": 0, "referenced": 3})
            for k in (pack, logic):
                (f.d / "objects" / k[:2] / k[2:]).rename(f.d / "gone")
                rc, _, err = run("objects", f.d)
                self.assertEqual(rc, 1, k)
                self.assertIn("named by the state is missing", err)
                (f.d / "gone").rename(f.d / "objects" / k[:2] / k[2:])


class ManifestAndConfigTest(unittest.TestCase):
    def test_manifest_detects_changed_missing_and_extra_files(self):
        with tempfile.TemporaryDirectory() as t:
            f = Folder(t)
            stage = pathlib.Path(t)
            rc, _, err = run("manifest", stage, '{"snapshot": {}, "objects": {}}', "logicproof 0.1.0",
                             "2026-12-16T00:00:00Z")
            self.assertEqual(rc, 0, err)
            self.assertEqual(run("check-manifest", stage)[0], 0)
            (f.d / "state.json").write_bytes(b"{}")
            (stage / "extra").write_bytes(b"x")
            (f.d / "audit.checkpoint").unlink()
            rc, _, err = run("check-manifest", stage)
            self.assertEqual(rc, 1)
            for want in ("SHA-256 differs", "not listed", "listed but missing"):
                self.assertIn(want, err)

    def test_scratch_config_never_keeps_the_checkpoint_copy_folder(self):
        with tempfile.TemporaryDirectory() as t:
            src = pathlib.Path(t) / "server.json"
            src.write_text(json.dumps({"bind": "0.0.0.0:443", "audit_checkpoint_copy": "/mnt/worm",
                                       "allowed_hosts": ["lp"], "analyzer": {"sandbox": "required"},
                                       "sso": {"issuer": "https://idp.example.test"}}))
            out = pathlib.Path(t) / "scratch.json"
            rc, _, err = run("scratch-config", src, out, "/d", "/k", "/i", "/w")
            self.assertEqual(rc, 0, err)
            c = json.loads(out.read_text())
            self.assertEqual(c["bind"], "127.0.0.1:0")
            self.assertIsNone(c["audit_checkpoint_copy"])
            self.assertNotIn("allowed_hosts", c)
            self.assertNotIn("sso", c)
            self.assertEqual(c["analyzer"]["sandbox"], "best-effort")
            self.assertEqual(out.stat().st_mode & 0o777, 0o600)
            self.assertEqual(run("config", src, "audit_checkpoint_copy")[1].strip(), "/mnt/worm")


if __name__ == "__main__":
    unittest.main()
