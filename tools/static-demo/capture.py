#!/usr/bin/env python3
"""Captures the API responses for the static web demo from a real lp-server.

Standard library only, loopback only. Steps:

1. Builds SYNTHETIC inputs in a fresh work folder from fixtures already in the repository:
   the press fixture (lp-safety tests, TIA Portal style) and the GLX robot cell (lp-eval
   holdout2, GuardLogix-style L5X), each with small, named edits as the "new" versions.
2. Generates a throw-away signing key, writes a server config, adds the administrator offline
   (`lp-server user-add`) and starts `lp-server serve` on a free loopback port.
3. Runs the review journey over HTTP the way the web app does (as tests/e2e and
   deploy/bundle/smoke.py): the administrator adds the demo accounts, the projects and the
   roles; the author runs the analyses (affected, not affected, unknown), sends some to
   review; the reviewer sets her own password (four-eyes rule F-05) and approves some.
4. Captures every GET the web app makes, per demo user, plus the responses of the state
   changes the demo simulates (send to review, approve with re-authentication).
5. Scrubs host paths and the work folder from every response, checks that no private key
   material is present and writes `demo-data.js` (a script that sets `window.__LP_DEMO__`).

Usage: capture.py --repo <repo root> --target <cargo target dir> --work <empty folder>
                  --out <demo-data.js>
"""
import argparse
import http.cookiejar
import json
import os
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
}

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
ROLES = {"author": ["author", "safety-approver"], "reviewer": ["safety-approver"]}


# ---------------------------------------------------------------- HTTP


class Client:
    def __init__(self, base):
        self.base = base
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(http.cookiejar.CookieJar()),
            urllib.request.ProxyHandler({}),  # loopback only, never a proxy
        )
        self.csrf = None

    def call(self, method, path, body=None):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.base + path, data=data, method=method)
        req.add_header("Accept", "application/json")
        if body is not None:
            req.add_header("Content-Type", "application/json")
        if self.csrf and method != "GET":
            req.add_header("X-CSRF-Token", self.csrf)
        try:
            with self.opener.open(req, timeout=120) as r:
                raw = r.read()
                return r.status, (json.loads(raw) if raw else None)
        except urllib.error.HTTPError as e:
            raw = e.read()
            try:
                return e.code, json.loads(raw)
            except ValueError:
                return e.code, None

    def ok(self, method, path, body=None, want=(200,)):
        st, b = self.call(method, path, body)
        expect(st in want, f"{method} {path}: {st} {b}")
        return b

    def login(self, user, password):
        b = self.ok("POST", f"{API}/session", {"username": user, "password": password})
        self.csrf = b["csrf_token"]
        return b


def free_port():
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


def wait_health(base):
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    for _ in range(300):
        try:
            with opener.open(base + "/healthz", timeout=2) as r:
                if r.status == 200:
                    return
        except OSError:
            time.sleep(0.1)
    die("lp-server did not become healthy")


# ---------------------------------------------------------------- journey + capture


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--repo", required=True)
    ap.add_argument("--target", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    repo = pathlib.Path(a.repo).resolve()
    target = pathlib.Path(a.target).resolve()
    work = pathlib.Path(a.work).resolve()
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
    log = open(work / "server.log", "ab")
    proc = subprocess.Popen([str(server_bin), "serve", "--config", str(config)],
                            stdout=log, stderr=log)
    try:
        wait_health(base)
        data = journey(base)
    finally:
        proc.terminate()
        proc.wait(timeout=30)
        log.close()

    private_key = (work / "keys/server.key").read_text(encoding="utf-8")
    text = json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
    text = scrub(text, [work, inputs, repo, pathlib.Path.home()])
    # Never ship private key material (the public key is fine).
    expect("PRIVATE KEY" not in text, "private key marker in captured data")
    body = "".join(l for l in private_key.splitlines() if "-----" not in l)
    expect(body and body not in text, "private key body in captured data")
    expect(PASSWORD not in text and REVIEWER_OWN_PASSWORD not in text, "password in data")
    out = pathlib.Path(a.out)
    out.write_text(
        "// Generated by tools/static-demo/capture.py from a local lp-server run on SYNTHETIC\n"
        "// fixtures. Do not edit by hand; re-run tools/static-demo/build-demo.sh.\n"
        f"window.__LP_DEMO__ = {text};\n",
        encoding="utf-8",
    )
    print(f"capture: wrote {out} ({out.stat().st_size} bytes)")


def scrub(text, paths):
    # JSON-escaped and plain forms of every absolute path of this machine.
    for p in sorted({str(p) for p in paths}, key=len, reverse=True):
        for form in (p, p.replace("/", "\\/")):
            text = text.replace(form, FAKE_ROOT)
    leftovers = re.findall(r"/(?:tmp|home|root|Users)/[^\s\"']+", text)
    expect(not leftovers, f"host paths left after scrubbing: {leftovers[:5]}")
    return text


# Justifications the author records on every finding before submitting (ADR-0034: a
# blocking finding needs a disposition; "not relevant" and accepted rule deviations need a
# sentence). SYNTHETIC wording for the demo.
DISPOSITION_TEXT = {
    "confirmed": "Checked against the evidence path; the change is intended and the "
                 "re-tests are planned.",
    "not-relevant": "The flagged path does not reach a safety output in this SYNTHETIC "
                    "fixture; checked during the review.",
}


def dispose_all(c, pid, aid):
    """Gives every finding without a disposition one it accepts (`confirmed` where allowed)."""
    d = c.ok("GET", f"{API}/projects/{pid}/analyses/{aid}")
    for f in d.get("findings", []):
        if f.get("disposition") is not None:
            continue
        kind = "confirmed" if "confirmed" in f.get("allowed", []) else "not-relevant"
        d = c.ok("PUT", f"{API}/projects/{pid}/analyses/{aid}/findings/{f['id']}/disposition",
                 {"kind": kind, "justification": DISPOSITION_TEXT[kind]})
    open_blocking = d.get("findings_status", {}).get("open_blocking", [])
    expect(not open_blocking, f"{aid}: blocking findings left open: {open_blocking}")


def journey(base):
    admin = Client(base)
    admin.login("admin", PASSWORD)
    for user, (name, is_admin) in USERS.items():
        if user == "admin":
            continue
        admin.ok("POST", f"{API}/users",
                 {"username": user, "display_name": name, "password": PASSWORD, "admin": is_admin},
                 want=(201,))
    pids = {}
    for key, name, folder in PROJECTS:
        p = admin.ok("POST", f"{API}/projects", {"name": name, "input_folder": folder}, want=(201,))
        pids[key] = p["id"]
        for user, roles in ROLES.items():
            admin.ok("PUT", f"{API}/projects/{p['id']}/members/{user}", {"roles": roles},
                     want=(204,))

    author = Client(base)
    author.login("author", PASSWORD)
    reviewer = Client(base)
    reviewer.login("reviewer", PASSWORD)
    # Four-eyes rule F-05: one administrator set both passwords, so the reviewer sets her own.
    reviewer.ok("PUT", f"{API}/session/password",
                {"current_password": PASSWORD, "new_password": REVIEWER_OWN_PASSWORD},
                want=(204,))
    clients = {"admin": admin, "author": author, "reviewer": reviewer}

    analyses = []
    for spec in ANALYSES:
        pid = pids[spec["project"]]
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
        dispose_all(author, pid, aid)
        if spec["end"] in ("in-review", "approved"):
            author.ok("POST", f"{API}/projects/{pid}/analyses/{aid}/decisions", {"action": "submit"})
        if spec["end"] == "approved":
            reviewer.ok("POST", f"{API}/projects/{pid}/analyses/{aid}/decisions", {
                "action": "approve", "reason": spec["approve_reason"],
                "password": REVIEWER_OWN_PASSWORD, "statement_confirmed": True,
            })
        analyses.append({"pid": pid, "aid": aid, "status": spec["end"], "key": spec["key"]})
        print(f"capture: {aid} {spec['title']}: {spec['end']}", flush=True)

    # ---- the state at the start of the demo
    anon = Client(base)
    st, b = anon.call("GET", f"{API}/session")
    expect(st == 401, f"anonymous session: {st}")
    data = {
        "schema": "logicproof.static-demo/1",
        "start": {"user": "reviewer", "hash": f"#/projects/{pids['press']}"},
        "anonymous_session": {"status": st, "body": b},
        "users": {},
        "get": {},
        "details": {},
        "analyses": [{"pid": x["pid"], "aid": x["aid"], "status": x["status"]} for x in analyses],
        "transitions": [],
    }
    for user, c in clients.items():
        s = c.ok("GET", f"{API}/session")
        s["csrf_token"] = "demo"
        data["users"][user] = s
        gets = {}
        paths = [f"{API}/session", f"{API}/projects", f"{API}/dashboard", f"{API}/users",
                 f"{API}/keys/server", f"{API}/audit/status"]
        paths += [f"{API}/projects/{pid}" for pid in pids.values()]
        for path in paths:
            st, b = c.call("GET", path)
            if path == f"{API}/session":
                b = s
            gets[path] = {"status": st, "body": b}
        data["get"][user] = gets
        data["details"][user] = {}

    def capture_details(x):
        for user, c in clients.items():
            st, b = c.call("GET", f"{API}/projects/{x['pid']}/analyses/{x['aid']}")
            data["details"][user].setdefault(f"{x['pid']}/{x['aid']}", {})[x["status"]] = {
                "status": st, "body": b,
            }

    for x in analyses:
        capture_details(x)

    # ---- the state changes the demo simulates
    def transition(x, user, action, body):
        c = clients[user]
        st, b = c.call("POST", f"{API}/projects/{x['pid']}/analyses/{x['aid']}/decisions",
                       {"action": action, **body})
        expect(st == 200, f"{user} {action} {x['aid']}: {st} {b}")
        before = x["status"]
        x["status"] = b["summary"]["status"]
        data["transitions"].append({
            "user": user, "pid": x["pid"], "aid": x["aid"], "action": action,
            "from": before, "to": x["status"], "response": {"status": st, "body": b},
        })
        capture_details(x)

    approve = {"reason": DEMO_APPROVE_REASON, "password": REVIEWER_OWN_PASSWORD,
               "statement_confirmed": True}
    for x in analyses:
        if x["status"] == "draft":
            transition(x, "author", "submit", {})
        if x["status"] == "in-review":
            transition(x, "reviewer", "approve", approve)
    st, b = reviewer.call("GET", f"{API}/keys/server")
    expect(st == 200 and "PUBLIC KEY" in b["public_key_pem"], "server public key")
    return data


if __name__ == "__main__":
    main()
