#!/usr/bin/env python3
"""Captures the API responses for the static web demo from a real lp-server.

Standard library only, loopback only. Steps:

1. Builds SYNTHETIC inputs in a fresh work folder from fixtures already in the repository:
   the press fixture (lp-safety tests, TIA Portal style) and the GLX robot cell (lp-eval
   holdout2, GuardLogix-style L5X), each with small, named edits as the "new" versions.
2. Generates a throw-away signing key, writes a server config, adds the administrator offline
   (`lp-server user-add`) and starts `lp-server serve` on a free loopback port.
3. Runs the base journey over HTTP the way the web app does (as tests/e2e and
   deploy/bundle/smoke.py): accounts, projects, roles; the author runs the analyses
   (affected, not affected, unknown), records dispositions and sends some to review; the
   reviewer sets her own password (four-eyes rule F-05) and approves some; comments with
   mentions (notifications); recorded tests, one release per project with its signed
   evidence pack, and serial numbers. The server's data folder is then kept as the "base".
4. Captures every GET the web app makes in the base state, per demo user: lists, analysis
   detail, the traceability graph of every safety function, the rendered changes (EN, DE),
   releases, serial numbers, notifications, single sign-on info; and the files behind the
   download links (reports, record, approval, result, audit export) as static files.
5. Scenarios: for each simulated write (send to review, approve, a comment, a disposition
   change, and approve after those), the base data folder is restored, the server
   restarted, the write done for real and the changed analysis captured again. The demo
   replays exactly these responses; it computes no hash and signs nothing.
6. Scrubs host paths, checks that no private key material or password is present, and
   writes `demo-data.js` (a script that sets `window.__LP_DEMO__`) and the `files/` folder.

Responses are stored once (`blobs`, keyed by content) and referenced, so repeated parts
(the analysis result, the rendered diagrams) cost their size once.

Usage: capture.py --repo <repo root> --target <cargo target dir> --work <empty folder>
                  --out <demo-data.js> --files <folder for the download files>
"""
import argparse
import hashlib
import http.cookiejar
import json
import pathlib
import re
import shutil
import socket
import subprocess
import sys
import time
import urllib.error
import urllib.request

API = "/api/v1"
# Only for the throw-away accounts of this capture run; the demo accepts any password.
PASSWORD = "synthetic demo passphrase 2026"
REVIEWER_OWN_PASSWORD = "synthetic reviewer passphrase 2026"
# What the demo shows instead of the work folder (never a path of the build machine).
FAKE_ROOT = "/srv/logicproof/inputs"
INPUT_LABEL = "/srv/logicproof/inputs"

USERS = {
    # username: (display name, admin)
    "admin": ("Demo Admin", True),
    "author": ("Demo Author", False),
    "reviewer": ("Demo Reviewer", False),
    "release": ("Demo Release Manager", False),
}
PASSWORDS = {u: PASSWORD for u in USERS} | {"reviewer": REVIEWER_OWN_PASSWORD}

VENDOR_LIST = {
    "schema": "logicproof.vendor-compare/1",
    "filter": "f-blocks",
    "source": "SYNTHETIC: typed from the compare editor for the LogicProof demo",
    "changed": [{"name": "SafetyMain"}],
}


def die(msg):
    print(f"capture: FAILED: {msg}", file=sys.stderr)
    sys.exit(1)


def expect(ok, msg):
    if not ok:
        die(msg)


# ---------------------------------------------------------------- inputs


def edit(path, old, new):
    text = path.read_text(encoding="utf-8")
    expect(old in text, f"fixture changed: {old!r} not found in {path}")
    path.write_text(text.replace(old, new, 1), encoding="utf-8")


def prepare_inputs(repo, inputs):
    press_src = repo / "crates/lp-safety/tests/projects/press"
    press_data = repo / "crates/lp-safety/tests/data"
    glx_src = repo / "crates/lp-eval/corpus-holdout2/GLX"

    press = inputs / "press"
    shutil.copytree(press_src, press / "base")
    shutil.copytree(press_src, press / "change-release-interlock")
    edit(
        press / "change-release-interlock/safety/SafetyMain.s7dcl",
        '"SafeData".out := #Enable AND "SafeData".release;',
        '"SafeData".out := #Enable OR "SafeData".release;',
    )
    shutil.copytree(press_src, press / "change-scale-factor")
    edit(press / "change-scale-factor/blocks/Scale.scl", "#y := #x * 2;", "#y := #x * 4;")
    shutil.copy(press_data / "press-register.json", press / "register.json")
    shutil.copy(press_data / "press-hints.json", press / "hints.json")
    (press / "vendor-compare.json").write_text(json.dumps(VENDOR_LIST) + "\n", encoding="utf-8")

    cell = inputs / "robot-cell"
    l5x = glx_src / "base/RoboCell.L5X"
    variants = {
        "base": None,
        "change-sto-delay": (
            '<Tag Name="Sto_Delay" TagType="Base" DataType="TIMER" Class="Safety" '
            'ExternalAccess="None"><Data Format="L5K"><![CDATA[[0,500,0]]]>',
            '<Tag Name="Sto_Delay" TagType="Base" DataType="TIMER" Class="Safety" '
            'ExternalAccess="None"><Data Format="L5K"><![CDATA[[0,2000,0]]]>',
        ),
        "change-speed-scaling": (
            "Std_Speed := Spd_Raw / Spd_Scale; // LP:G-C0",
            "Std_Speed := Spd_Raw / (Spd_Scale * 2); // LP:G-C0",
        ),
        "change-oldprog-speed": (
            "XIC(Hmi_Bypass)MOV(0,Std_Speed);",
            "XIC(Hmi_Bypass)MOV(500,Std_Speed);",
        ),
        "change-alarm-counter": (
            "GRT(Cycle_Cnt,100000)MOV(0,Cycle_Cnt);",
            "GRT(Cycle_Cnt,50000)MOV(0,Cycle_Cnt);",
        ),
    }
    for name, change in variants.items():
        (cell / name).mkdir(parents=True)
        target = cell / name / "RoboCell.L5X"
        shutil.copy(l5x, target)
        if change is not None:
            edit(target, *change)
    shutil.copy(glx_src / "register.json", cell / "register.json")
    shutil.copy(glx_src / "hints.json", cell / "hints.json")


# The analyses of the demo, in creation order. `end`: the status at the start of the demo.
PROJECTS = [
    ("press", "Press line 7 (synthetic TIA Portal export)", "press"),
    ("cell", "Robot cell GLX (synthetic Studio 5000 L5X)", "robot-cell"),
]
ANALYSES = [
    {
        "key": "interlock",
        "project": "press",
        "title": "Release interlock: AND changed to OR",
        "old": "base",
        "new": "change-release-interlock",
        "vendor_compare": "vendor-compare.json",
        "end": "in-review",
    },
    {
        "key": "scale",
        "project": "press",
        "title": "Scaling factor in standard FC Scale",
        "old": "base",
        "new": "change-scale-factor",
        "end": "approved",
        "approve_reason": "No safety function reached; standard scaling only. No re-test needed.",
    },
    {
        "key": "sto",
        "project": "cell",
        "title": "STO channel B delay preset 500 ms to 2000 ms",
        "old": "base",
        "new": "change-sto-delay",
        "end": "approved",
        "approve_reason": "Stop category 1 delay reviewed with the risk assessment; VT-SF-01 re-run planned.",
    },
    {
        "key": "speed",
        "project": "cell",
        "title": "Speed scaling in SpeedCalc (FastProg)",
        "old": "base",
        "new": "change-speed-scaling",
        "end": "in-review",
    },
    {
        "key": "oldprog",
        "project": "cell",
        "title": "Unscheduled OldProg writes Std_Speed",
        "old": "base",
        "new": "change-oldprog-speed",
        "end": "in-review",
    },
    {
        "key": "alarm",
        "project": "cell",
        "title": "Alarm counter rollover limit",
        "old": "base",
        "new": "change-alarm-counter",
        "end": "draft",
    },
]
DEMO_APPROVE_REASON = (
    "Evidence path checked against the change; the suggested re-tests are planned for the "
    "next shift."
)
ROLES = {
    "author": ["author", "safety-approver"],
    "reviewer": ["safety-approver"],
    "release": ["release-manager"],
}

# Justifications recorded on findings (ADR-0034: a blocking finding needs a disposition;
# "not relevant", product defects and accepted rule deviations need a sentence). SYNTHETIC.
DISPOSITION_TEXT = {
    "confirmed": "Checked against the evidence path; the change is intended and the "
                 "re-tests are planned.",
    "not-relevant": "The flagged path does not reach a safety output in this SYNTHETIC "
                    "fixture; checked during the review.",
    "product-defect": "SYNTHETIC demo: reported as a possible LogicProof defect to show the "
                      "defect report path; checked during the review.",
}
# Comments in the base state: they mention a demo account, so it has a notification.
BASE_COMMENTS = [
    ("interlock", 0, "author",
     "@reviewer The OR is intended for the new setup mode; please check the evidence path "
     "for SF-03 before approving. (SYNTHETIC)"),
    ("speed", 0, "reviewer",
     "@author Is the doubled divisor covered by re-test VT-SF-03? (SYNTHETIC)"),
]
# The comment a visitor's comment is replayed as (no mention: notifications stay as they are).
DEMO_COMMENT = "Evidence path checked against the change during the review. (SYNTHETIC)"
# Write replays: for analyses in review at the start, the reviewer's comment and disposition
# changes on the first findings (all findings of the press interlock analysis).
REPLAY_FINDINGS = {"interlock": 99, "speed": 2, "oldprog": 2}

# Releases in the base state (SYNTHETIC values typed as a release manager would).
RELEASES = [
    {
        "project": "press",
        "analyses": ["scale"],
        "serials": "P7-0101..P7-0103",
        "date": "2026-12-14",
        "body": {
            "label": "7.2",
            "manufacturer": "Example Machines GmbH (SYNTHETIC)",
            "machine_type": "Press line 7 (SYNTHETIC)",
            "language": "en",
            "export_method": "user-export",
            "signatures": [{
                "name": "F-collective signature",
                "value": "0x5EED0001",
                "source": "safety printout, page 1 (SYNTHETIC)",
            }],
            "identification": [{
                "name": "SafetyMain", "kind": "block", "version": "7.2",
                "file": "safety/SafetyMain.s7dcl",
            }],
        },
    },
    {
        "project": "cell",
        "analyses": ["sto"],
        "serials": "GLX-0007, GLX-0008",
        "date": "2026-12-15",
        "body": {
            "label": "1.4",
            "manufacturer": "Example Machines GmbH (SYNTHETIC)",
            "machine_type": "Robot cell GLX (SYNTHETIC)",
            "language": "de",
            "export_method": "user-export",
            "signatures": [{
                "name": "Safety signature",
                "value": "0x5EED0002",
                "source": "controller properties, typed by hand (SYNTHETIC)",
            }],
            "identification": [{
                "name": "RoboCell", "kind": "program", "version": "1.4",
                "file": "RoboCell.L5X",
            }],
        },
    },
]
TEST_REFERENCE = "SYNTHETIC test report TR-2026-{n:03d}"


# ---------------------------------------------------------------- HTTP


class Client:
    def __init__(self, base, user):
        self.base = base
        self.user = user
        self.csrf = None
        self.opener = None

    def call_raw(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.base + path, data=data, method=method)
        req.add_header("Accept", "application/json")
        if body is not None:
            req.add_header("Content-Type", "application/json")
        if self.csrf and method != "GET":
            req.add_header("X-CSRF-Token", self.csrf)
        try:
            with self.opener.open(req, timeout=120) as r:
                return r.status, dict(r.headers), r.read()
        except urllib.error.HTTPError as e:
            return e.code, dict(e.headers), e.read()

    def call(self, method, path, body=None):
        st, _, raw = self.call_raw(method, path, body)
        try:
            return st, (json.loads(raw) if raw else None)
        except ValueError:
            return st, None

    def ok(self, method, path, body=None, want=(200,)):
        st, b = self.call(method, path, body)
        expect(st in want, f"{self.user}: {method} {path}: {st} {b}")
        return b

    def login(self, password=None):
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
            urllib.request.ProxyHandler({}),  # loopback only, never a proxy
        )
        self.csrf = None
        b = self.ok("POST", f"{API}/session",
                    {"username": self.user, "password": password or PASSWORDS[self.user]})
        self.csrf = b["csrf_token"]
        return b


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class Server:
    """lp-server on loopback; its data folder can be kept and restored (scenarios)."""

    def __init__(self, binary, config, data_dir, work):
        self.binary, self.config, self.data, self.work = binary, config, data_dir, work
        self.proc = None
        self.log = None

    def start(self, base):
        self.log = open(self.work / "server.log", "ab")
        self.proc = subprocess.Popen([str(self.binary), "serve", "--config", str(self.config)],
                                     stdout=self.log, stderr=self.log)
        opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        for _ in range(300):
            try:
                with opener.open(base + "/healthz", timeout=2) as r:
                    if r.status == 200:
                        return
            except OSError:
                time.sleep(0.1)
        die("lp-server did not become healthy")

    def stop(self):
        if self.proc is not None:
            self.proc.terminate()
            self.proc.wait(timeout=30)
            self.proc = None
            self.log.close()

    def keep(self, name):
        shutil.copytree(self.data, self.work / f"data-{name}")

    def restore(self, name):
        shutil.rmtree(self.data)
        shutil.copytree(self.work / f"data-{name}", self.data)


# ---------------------------------------------------------------- the captured data


class Store:
    """Responses stored once by content; files written once by content."""

    HOIST = 2000  # top-level members larger than this (JSON bytes) are stored on their own

    def __init__(self, files_dir):
        self.blobs = {}
        self.files_dir = files_dir
        self.files = {}

    def put(self, value):
        text = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
        key = hashlib.sha256(text.encode()).hexdigest()[:16]
        self.blobs[key] = value
        return key

    def body(self, value):
        """A response body: large top-level members become `{"$blob": key}`."""
        if isinstance(value, dict):
            out = {}
            for k, v in value.items():
                big = len(json.dumps(v, separators=(",", ":"))) > self.HOIST
                out[k] = {"$blob": self.put(v)} if big and isinstance(v, (dict, list)) else v
            value = out
        return self.put(value)

    def resp(self, status, body):
        return {"s": status, "b": None if body is None else self.body(body)}

    def file(self, raw, headers):
        """A download as a static file; `None` for an error answer."""
        ctype = headers.get("Content-Type", headers.get("content-type", ""))
        disp = headers.get("Content-Disposition", headers.get("content-disposition", ""))
        m = re.search(r'filename="([^"]+)"', disp)
        name = m.group(1) if m else "download"
        if ctype.startswith("text/html"):
            ext, kind = "html", "html"
        elif "json" in ctype and "jsonl" not in ctype:
            ext, kind = "json", "json"
        else:
            ext, kind = "txt", "text"
        digest = hashlib.sha256(raw).hexdigest()
        fname = f"{digest[:24]}.{ext}"
        self.files[fname] = raw
        return {"file": f"files/{fname}", "kind": kind, "name": name, "sha256": digest}


# ---------------------------------------------------------------- journey + capture


class Demo:
    def __init__(self, base, server, store, work, cli_bin):
        self.base = base
        self.server = server
        self.store = store
        self.work = work
        self.cli = cli_bin
        self.c = {u: Client(base, u) for u in USERS}
        self.pids = {}
        self.analyses = []  # {key, pid, aid, k, start, status}
        self.data = {
            "schema": "logicproof.static-demo/2",
            "start": {"user": "reviewer", "hash": None},
            "anonymous_session": None,
            "sso": None,
            "users": {},
            "blobs": None,
            "get": {u: {} for u in USERS},
            "downloads": {u: {} for u in USERS},
            "views": {u: {} for u in USERS},
            "analyses": [],
            "status": {},
            "transitions": [],
            "releases_final": {u: {} for u in USERS},
            "packs": {},
        }

    def by_key(self, key):
        return next(x for x in self.analyses if x["key"] == key)

    def login_all(self):
        for c in self.c.values():
            c.login()

    def restart(self, snapshot=None):
        self.server.stop()
        if snapshot is not None:
            self.server.restore(snapshot)
        self.server.start(self.base)
        self.login_all()

    # ---- base journey

    def base_journey(self):
        admin = self.c["admin"]
        admin.login()
        for user, (name, is_admin) in USERS.items():
            if user == "admin":
                continue
            admin.ok("POST", f"{API}/users", {"username": user, "display_name": name,
                                              "password": PASSWORD, "admin": is_admin},
                     want=(201,))
        for key, name, folder in PROJECTS:
            p = admin.ok("POST", f"{API}/projects", {"name": name, "input_folder": folder},
                         want=(201,))
            self.pids[key] = p["id"]
            for user, roles in ROLES.items():
                admin.ok("PUT", f"{API}/projects/{p['id']}/members/{user}", {"roles": roles},
                         want=(204,))
        author, reviewer, release = self.c["author"], self.c["reviewer"], self.c["release"]
        author.login()
        release.login()
        # Four-eyes rule F-05: one administrator set both passwords, so the reviewer sets
        # her own.
        reviewer.login(PASSWORD)
        reviewer.ok("PUT", f"{API}/session/password",
                    {"current_password": PASSWORD, "new_password": REVIEWER_OWN_PASSWORD},
                    want=(204,))
        reviewer.login()

        for spec in ANALYSES:
            pid = self.pids[spec["project"]]
            body = {
                "title": spec["title"],
                "old_path": spec["old"],
                "new_path": spec["new"],
                "register_path": "register.json",
                "hints_path": "hints.json",
            }
            if "vendor_compare" in spec:
                body["vendor_compare_path"] = spec["vendor_compare"]
            job = author.ok("POST", f"{API}/projects/{pid}/analyses", body, want=(202,))
            for _ in range(2400):
                j = author.ok("GET", f"{API}/projects/{pid}/jobs/{job['id']}")
                if j["state"] in ("done", "failed"):
                    break
                time.sleep(0.05)
            expect(j["state"] == "done", f"analysis job {spec['title']}: {j}")
            aid = j["analysis_id"]
            self.dispose_all(author, pid, aid)
            if spec["end"] in ("in-review", "approved"):
                author.ok("POST", f"{API}/projects/{pid}/analyses/{aid}/decisions",
                          {"action": "submit"})
            if spec["end"] == "approved":
                reviewer.ok("POST", f"{API}/projects/{pid}/analyses/{aid}/decisions", {
                    "action": "approve", "reason": spec["approve_reason"],
                    "password": REVIEWER_OWN_PASSWORD, "statement_confirmed": True,
                })
            self.analyses.append({"key": spec["key"], "pid": pid, "aid": aid,
                                  "k": f"{pid}/{aid}", "start": spec["end"]})
            print(f"capture: {aid} {spec['title']}: {spec['end']}", flush=True)

        for key, n, user, text in BASE_COMMENTS:
            x = self.by_key(key)
            fid = self.finding(user, x, n)["id"]
            self.c[user].ok("POST", f"{self.apath(x)}/findings/{fid}/comments", {"text": text})

        for rel in RELEASES:
            pid = self.pids[rel["project"]]
            aids = [self.by_key(k)["aid"] for k in rel["analyses"]]
            view = reviewer.ok("GET", f"{API}/projects/{pid}/releases")
            for n, cand in enumerate(view["candidates"]):
                if cand["analysis_id"] not in aids:
                    continue
                tests = [{"test_id": t["id"], "outcome": "passed",
                          "reference": TEST_REFERENCE.format(n=100 + i + 10 * n), "note": ""}
                         for i, t in enumerate(cand["suggested_tests"])]
                # No suggested re-test (nothing affected): the functional test done anyway.
                tests = tests or [{"test_id": "FT-01", "outcome": "passed",
                                   "reference": TEST_REFERENCE.format(n=100 + 10 * n),
                                   "note": "Functional test after the change (SYNTHETIC)"}]
                reviewer.ok("PUT", f"{API}/projects/{pid}/analyses/{cand['analysis_id']}/tests",
                            {"acceptance_confirmed": True, "tests": tests})
            r = release.ok("POST", f"{API}/projects/{pid}/releases",
                           rel["body"] | {"analyses": aids}, want=(201,))
            self.verify_pack(pid, r)
            release.ok("POST", f"{API}/projects/{pid}/releases/{r['id']}/serials",
                       {"serials": rel["serials"], "date": rel["date"]})
            print(f"capture: release {r['label']} ({r['id']}) of {pid}: {r['pack_id']}",
                  flush=True)

    def dispose_all(self, c, pid, aid):
        """Gives every finding without a disposition one it accepts (`confirmed` if allowed)."""
        d = c.ok("GET", f"{API}/projects/{pid}/analyses/{aid}")
        for f in d.get("findings", []):
            if f.get("disposition") is not None:
                continue
            kind = "confirmed" if "confirmed" in f.get("allowed", []) else "not-relevant"
            d = c.ok("PUT", f"{API}/projects/{pid}/analyses/{aid}/findings/{f['id']}/disposition",
                     {"kind": kind, "justification": DISPOSITION_TEXT[kind]})
        open_blocking = d.get("findings_status", {}).get("open_blocking", [])
        expect(not open_blocking, f"{aid}: blocking findings left open: {open_blocking}")

    def apath(self, x):
        return f"{API}/projects/{x['pid']}/analyses/{x['aid']}"

    def detail(self, user, x):
        return self.c[user].ok("GET", self.apath(x))

    def finding(self, user, x, n):
        return self.detail(user, x)["findings"][n]

    def verify_pack(self, pid, r):
        """Downloads a release's evidence pack and checks it offline with `logicproof
        verify-pack` (the demo shows the result; the pack itself is not part of the demo).
        Done right after the release is created, so the pack is the one the release lists
        (the server builds the pack at download time, with the serial numbers assigned so
        far)."""
        st, _, raw = self.c["release"].call_raw(
            "GET", f"{API}/projects/{pid}/releases/{r['id']}/pack")
        expect(st == 200, f"pack {pid} {r['id']}: {st}")
        tar = self.work / f"{r['pack_id']}.tar"
        tar.write_bytes(raw)
        v = subprocess.run([str(self.cli), "verify-pack", "--pubkey", "keys/server.pub",
                            tar.name], cwd=self.work, capture_output=True, text=True)
        expect(v.returncode == 0, f"verify-pack {tar.name}: {v.stdout} {v.stderr}")
        lines = [l.strip() for l in v.stdout.splitlines()]
        result = [l for l in lines if l.startswith("Result:")]
        pack = [l.split()[1] for l in lines if l.startswith("pack ")]
        expect(len(result) == 1 and "checks passed" in result[0] and pack == [r["pack_id"]],
               f"verify-pack output changed or another pack id: {v.stdout}")
        self.data["packs"][f"{pid}/{r['id']}"] = {
            "pack_id": pack[0],
            "result": result[0].removeprefix("Result: ").rstrip("."),
            "sha256": hashlib.sha256(raw).hexdigest(),
        }

    # ---- captures

    def get(self, user, path):
        st, b = self.c[user].call("GET", path)
        if path == f"{API}/session" and st == 200:
            b["csrf_token"] = "demo"
        self.data["get"][user][path] = self.store.resp(st, b)
        return st, b

    def download(self, user, path):
        """A download link's file (or the error answer) under `downloads`."""
        st, headers, raw = self.c[user].call_raw("GET", path)
        if st == 200:
            return self.store.file(raw, headers)
        try:
            body = json.loads(raw) if raw else None
        except ValueError:
            body = None
        return self.store.resp(st, body)

    def capture_global(self):
        anon = Client(self.base, "anonymous")
        anon.opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
        st, b = anon.call("GET", f"{API}/session")
        expect(st == 401, f"anonymous session: {st}")
        self.data["anonymous_session"] = self.store.resp(st, b)
        st, b = anon.call("GET", f"{API}/sso")
        expect(st == 200 and b.get("enabled") is False, f"sso info: {st} {b}")
        self.data["sso"] = self.store.resp(st, b)
        self.data["start"]["hash"] = f"#/projects/{self.pids['press']}"
        for user in USERS:
            st, s = self.get(user, f"{API}/session")
            expect(st == 200, f"session of {user}")
            self.data["users"][user] = s
            for p in ("projects", "dashboard", "users", "keys/server", "audit/status",
                      "notifications", "sso/requests", "session/reauth"):
                self.get(user, f"{API}/{p}")
            for pid in self.pids.values():
                self.get(user, f"{API}/projects/{pid}")
                self.get(user, f"{API}/projects/{pid}/releases")
                st, serials = self.get(user, f"{API}/projects/{pid}/serials")
                for s in serials if st == 200 else []:
                    self.get(user, f"{API}/projects/{pid}/serials/{s['serial']}")

    def capture_views(self, x, variant, traces=False):
        k = x["k"]
        self.data["status"].setdefault(k, {})
        for user, c in self.c.items():
            views = self.data["views"][user].setdefault(k, {})
            expect(variant not in views, f"{k} {variant} captured twice")
            rec = {}
            st, d = c.call("GET", self.apath(x))
            rec[""] = self.store.resp(st, d)
            if st == 200:
                self.data["status"][k][variant] = d["summary"]["status"]
                for lang in ("en", "de"):
                    sub = f"/report?format=views&lang={lang}"
                    rec[sub] = self.store.resp(*c.call("GET", self.apath(x) + sub))
                if traces:
                    for f in d["result"]["impact"]["functions"]:
                        sub = f"/trace/{f['id']}"
                        rec[sub] = self.store.resp(*c.call("GET", self.apath(x) + sub))
                # The files behind the download links (each download is audited, as on a
                # real server).
                for fmt in ("html", "json", "sarif"):
                    for lang in ("en", "de"):
                        sub = f"/report?format={fmt}&lang={lang}"
                        rec[sub] = self.download(user, self.apath(x) + sub)
                for sub in ("/record", "/approval", "/result"):
                    rec[sub] = self.download(user, self.apath(x) + sub)
            views[variant] = rec

    def capture_start(self):
        self.capture_global()
        # The administrator's audit export (Q-34-4) and the public key, as files; first, so
        # the export shows the base journey rather than the capture's own downloads.
        for path in (f"{API}/audit/export", f"{API}/audit/export?action=product-defect",
                     f"{API}/keys/server.pem"):
            for user in USERS:
                self.data["downloads"][user][path] = self.download(user, path)
        for x in self.analyses:
            self.capture_views(x, x["start"], traces=True)
            self.data["analyses"].append({"pid": x["pid"], "aid": x["aid"], "variant": x["start"]})

    # ---- scenarios: one write each, from the base state

    def perform(self, x, variant, step):
        op, user = step[0], step[1]
        c = self.c[user]
        if op == "approve-if-allowed":
            if not self.detail(user, x)["actions"]["approve"]["allowed"]:
                return None
            op, step = "decision", ("decision", user, "approve")
        if op == "decision":
            action = step[2]
            body = {"action": action}
            if action == "approve":
                body |= {"reason": DEMO_APPROVE_REASON, "password": REVIEWER_OWN_PASSWORD,
                         "statement_confirmed": True}
            st, b = c.call("POST", f"{self.apath(x)}/decisions", body)
            t = {"op": "decision", "action": action}
            token = action
        elif op == "comment":
            fid = self.finding(user, x, step[2])["id"]
            st, b = c.call("POST", f"{self.apath(x)}/findings/{fid}/comments",
                           {"text": DEMO_COMMENT})
            t = {"op": "comment", "finding": fid}
            token = f"c{step[2]}"
        elif op == "disposition":
            fid = self.finding(user, x, step[2])["id"]
            kind = step[3]
            st, b = c.call("PUT", f"{self.apath(x)}/findings/{fid}/disposition",
                           {"kind": kind, "justification": DISPOSITION_TEXT[kind]})
            t = {"op": "disposition", "finding": fid, "kind": kind}
            token = f"d{step[2]}-{kind}"
        else:
            die(f"unknown step {step}")
        expect(st == 200, f"{user} {step} on {x['k']}: {st} {b}")
        new = f"{variant}>{token}"
        self.data["transitions"].append(t | {
            "user": user, "k": x["k"], "from": variant, "to": new,
            "r": self.store.resp(st, b),
        })
        self.capture_views(x, new)
        return new

    def scenario(self, name, plan):
        """`plan`: [(analysis, [step, ...])]; each analysis runs its steps in order."""
        self.restart("base")
        for x, steps in plan:
            variant = x["start"]
            for step in steps:
                variant = self.perform(x, variant, step)
                if variant is None:
                    break
        print(f"capture: scenario {name}", flush=True)

    def scenarios(self):
        plan = []
        for x in self.analyses:
            if x["start"] == "draft":
                plan.append((x, [("decision", "author", "submit"),
                                 ("decision", "reviewer", "approve")]))
            elif x["start"] == "in-review":
                plan.append((x, [("decision", "reviewer", "approve")]))
        self.scenario("decisions", plan)
        # The release candidates once every analysis is approved (the shim takes a change's
        # candidate row from here when the visitor approved it).
        for user in USERS:
            for pid in self.pids.values():
                st, b = self.c[user].call("GET", f"{API}/projects/{pid}/releases")
                self.data["releases_final"][user][pid] = self.store.resp(st, b)

        replay = []
        for key, limit in REPLAY_FINDINGS.items():
            x = self.by_key(key)
            fs = self.detail("reviewer", x)["findings"][:limit]
            pairs = [(n, kind) for n, f in enumerate(fs) for kind in f["allowed"]
                     if kind != (f["disposition"] or {}).get("kind")]
            replay.append((x, len(fs), pairs))
        approve = ("approve-if-allowed", "reviewer")
        for n in range(max(nf for _, nf, _ in replay)):
            self.scenario(f"comment {n}", [(x, [("comment", "reviewer", n), approve])
                                           for x, nf, _ in replay if n < nf])
        for i in range(max(len(p) for _, _, p in replay)):
            self.scenario(f"disposition {i}", [
                (x, [("disposition", "reviewer", *p[i]), approve])
                for x, _, p in replay if i < len(p)
            ])


def scrub(text, paths):
    # JSON-escaped and plain forms of every absolute path of this machine.
    for p in sorted({str(p) for p in paths}, key=len, reverse=True):
        for form in (p, p.replace("/", "\\/")):
            text = text.replace(form, FAKE_ROOT)
    leftovers = re.findall(r"/(?:tmp|home|root|Users)/[^\s\"']+", text)
    expect(not leftovers, f"host paths left after scrubbing: {leftovers[:5]}")
    return text


def check_secrets(text, private_key, what):
    expect("PRIVATE KEY" not in text, f"private key marker in {what}")
    body = "".join(l for l in private_key.splitlines() if "-----" not in l)
    expect(body and body not in text, f"private key body in {what}")
    expect(PASSWORD not in text and REVIEWER_OWN_PASSWORD not in text, f"password in {what}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True)
    ap.add_argument("--target", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--out", required=True)
    ap.add_argument("--files", required=True)
    a = ap.parse_args()
    repo = pathlib.Path(a.repo).resolve()
    target = pathlib.Path(a.target).resolve()
    work = pathlib.Path(a.work).resolve()
    work.mkdir(parents=True, exist_ok=True)
    server_bin = target / "debug/lp-server"
    cli_bin = target / "debug/logicproof"
    for b in (server_bin, cli_bin, target / "debug/lp-analyzer"):
        expect(b.is_file(), f"missing binary {b} (cargo build -p lp-server -p lp-analyzer -p lp-cli)")

    inputs = work / "inputs"
    prepare_inputs(repo, inputs)
    (work / "keys").mkdir()
    subprocess.run([str(cli_bin), "keygen", "--out", str(work / "keys/server")], check=True,
                   stdout=subprocess.DEVNULL)
    port = free_port()
    base = f"http://127.0.0.1:{port}"
    config = work / "server.json"
    config.write_text(json.dumps({
        "bind": f"127.0.0.1:{port}",
        "data_dir": str(work / "data"),
        "input_root": str(inputs),
        "input_root_label": INPUT_LABEL,
        "signing_key": str(work / "keys/server.key"),
    }), encoding="utf-8")
    subprocess.run(
        [str(server_bin), "user-add", "--config", str(config), "--username", "admin",
         "--display-name", USERS["admin"][0], "--admin"],
        input=PASSWORD + "\n", text=True, check=True, stdout=subprocess.DEVNULL,
    )
    server = Server(server_bin, config, work / "data", work)
    store = Store(pathlib.Path(a.files))
    demo = Demo(base, server, store, work, cli_bin)
    try:
        server.start(base)
        demo.base_journey()
        server.stop()
        server.keep("base")
        demo.restart()
        demo.capture_start()
        demo.scenarios()
    finally:
        server.stop()

    data = demo.data
    data["blobs"] = store.blobs
    private_key = (work / "keys/server.key").read_text(encoding="utf-8")
    paths = [work, inputs, repo, pathlib.Path.home()]
    text = json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    text = scrub(text, paths)
    check_secrets(text, private_key, "captured data")
    out = pathlib.Path(a.out)
    out.write_text(
        "// Generated by tools/static-demo/capture.py from a local lp-server run on SYNTHETIC\n"
        "// fixtures. Do not edit by hand; re-run tools/static-demo/build-demo.sh.\n"
        f"window.__LP_DEMO__ = {text};\n",
        encoding="utf-8",
    )
    # Download files are kept byte for byte (their hashes are evidence): a host path or a
    # secret in one fails the build instead of being rewritten.
    files = pathlib.Path(a.files)
    files.mkdir(parents=True, exist_ok=True)
    total = 0
    for name, raw in sorted(store.files.items()):
        t = raw.decode("utf-8", errors="replace")
        expect(scrub(t, paths) == t, f"host path in download file {name}")
        check_secrets(t, private_key, f"download file {name}")
        (files / name).write_bytes(raw)
        total += len(raw)
    print(f"capture: wrote {out} ({out.stat().st_size} bytes, {len(store.blobs)} blobs); "
          f"{len(store.files)} files ({total} bytes); "
          f"{len(data['transitions'])} replayable writes", flush=True)


if __name__ == "__main__":
    main()
