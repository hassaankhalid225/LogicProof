#!/usr/bin/env python3
"""Smoke journey against an installed lp-server (fresh-install-test.sh, clean-vm-check.sh).

Standard library only, loopback only. Steps: health, admin login, project, member roles,
analysis job on the press fixture (polled), a disposition for every finding, submit by the
author, approval by a second user (re-authentication + reason), record and server public key
download. Writes the record and the key into --out for `logicproof verify`. Prints one line
per step with its duration.
"""
import argparse
import http.cookiejar
import json
import pathlib
import sys
import time
import urllib.error
import urllib.request


class Client:
    def __init__(self, base):
        self.base = base
        self.jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(self.jar),
            urllib.request.ProxyHandler({}),  # never a proxy: loopback only
        )
        self.csrf = None

    def call(self, method, path, body=None, raw=False):
        data = None if body is None else json.dumps(body).encode()
        req = urllib.request.Request(self.base + path, data=data, method=method)
        if body is not None:
            req.add_header("Content-Type", "application/json")
        if self.csrf and method != "GET":
            req.add_header("X-CSRF-Token", self.csrf)
        try:
            with self.opener.open(req, timeout=60) as r:
                b = r.read()
                return r.status, (b if raw else (json.loads(b) if b else None))
        except urllib.error.HTTPError as e:
            b = e.read()
            try:
                return e.code, json.loads(b)
            except ValueError:
                return e.code, b

    def login(self, user, pw):
        st, b = self.call("POST", "/api/v1/session", {"username": user, "password": pw})
        expect(st == 200, f"login {user}: {st} {b}")
        self.csrf = b["csrf_token"]


def expect(ok, msg):
    if not ok:
        print(f"smoke: FAILED: {msg}", file=sys.stderr)
        sys.exit(1)


def step(name, t0):
    print(f"smoke: {name:<34} {time.monotonic() - t0:7.2f} s", flush=True)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--base", required=True)
    ap.add_argument("--password", required=True, help='or "-": read it from standard input')
    ap.add_argument("--out", required=True)
    ap.add_argument("--admin", default="admin")
    ap.add_argument("--author", default="alice")
    ap.add_argument("--approver", default="bob")
    ap.add_argument("--input", default="press", help="folder below the input share")
    a = ap.parse_args()
    if a.password == "-":  # first line of standard input (keeps it out of the process list)
        a.password = sys.stdin.readline().rstrip("\n")
    out = pathlib.Path(a.out)

    t = time.monotonic()
    for _ in range(300):
        try:
            with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(
                a.base + "/healthz", timeout=2
            ) as r:
                if r.status == 200:
                    break
        except OSError:
            time.sleep(0.1)
    else:
        expect(False, "server did not answer /healthz")
    step("server healthy", t)

    t = time.monotonic()
    admin = Client(a.base)
    admin.login(a.admin, a.password)
    st, p = admin.call("POST", "/api/v1/projects", {"name": "Press line (smoke test)"})
    expect(st == 201, f"create project: {st} {p}")
    pid = p["id"]
    for user, roles in [(a.author, ["author"]), (a.approver, ["safety-approver"])]:
        st, b = admin.call("PUT", f"/api/v1/projects/{pid}/members/{user}", {"roles": roles})
        expect(st == 204, f"roles {user}: {st} {b}")
    step("admin: project and roles", t)

    t = time.monotonic()
    alice = Client(a.base)
    alice.login(a.author, a.password)
    st, job = alice.call(
        "POST",
        f"/api/v1/projects/{pid}/analyses",
        {
            "title": "Release logic edit (smoke test)",
            "old_path": f"{a.input}/old",
            "new_path": f"{a.input}/new",
            "register_path": f"{a.input}/register.json",
            "hints_path": f"{a.input}/hints.json",
        },
    )
    expect(st == 202, f"start analysis: {st} {job}")
    for _ in range(6000):
        st, j = alice.call("GET", f"/api/v1/projects/{pid}/jobs/{job['id']}")
        expect(st == 200, f"job: {st} {j}")
        if j["state"] in ("done", "failed"):
            break
        time.sleep(0.05)
    expect(j["state"] == "done", f"analysis job: {j}")
    aid = j["analysis_id"]
    st, d = alice.call("GET", f"/api/v1/projects/{pid}/analyses/{aid}")
    expect(st == 200, f"analysis detail: {st}")
    step("author: analysis job done", t)

    # ADR-0034: every blocking finding needs a disposition before submission. As in the e2e
    # journey: "Change confirmed" where the finding accepts it, otherwise "Not relevant"; a
    # justification where one is required.
    t = time.monotonic()
    n = 0
    for f in d.get("findings", []):
        if f.get("disposition") is not None:
            continue
        kind = "confirmed" if "confirmed" in f["allowed"] else "not-relevant"
        body = {"kind": kind}
        if kind in f["justification_required"]:
            body["justification"] = "Smoke test: the flagged change is the intended release logic edit."
        st, b = alice.call("PUT", f"/api/v1/projects/{pid}/analyses/{aid}/findings/{f['id']}/disposition", body)
        expect(st == 200, f"disposition {f['id']}: {st} {b}")
        n += 1
    step(f"author: {n} dispositions", t)

    t = time.monotonic()
    # Every blocking finding needs a disposition before submit (ADR-0034, review workflow).
    for f in d.get("findings", []):
        kind = "confirmed" if "confirmed" in f["allowed"] else "not-relevant"
        body = {"kind": kind}
        if kind in f.get("justification_required", []):
            body["justification"] = "Smoke test: checked against the evidence path."
        st, b = alice.call("PUT", f"/api/v1/projects/{pid}/analyses/{aid}/findings/{f['id']}/disposition", body)
        expect(st == 200, f"disposition {f['id']}: {st} {b}")
    st, b = alice.call("POST", f"/api/v1/projects/{pid}/analyses/{aid}/decisions", {"action": "submit"})
    expect(st == 200, f"submit: {st} {b}")
    bob = Client(a.base)
    bob.login(a.approver, a.password)
    st, b = bob.call(
        "POST",
        f"/api/v1/projects/{pid}/analyses/{aid}/decisions",
        {
            "action": "approve",
            "reason": "Smoke test: reviewed the flagged path and the suggested re-test.",
            "password": a.password,
            "statement_confirmed": True,
        },
    )
    expect(st == 200, f"approve: {st} {b}")
    step("submit + approval by a second user", t)

    t = time.monotonic()
    st, rec = bob.call("GET", f"/api/v1/projects/{pid}/analyses/{aid}/record", raw=True)
    expect(st == 200 and rec, f"record: {st}")
    (out / "record.json").write_bytes(rec)
    st, pem = bob.call("GET", "/api/v1/keys/server.pem", raw=True)
    expect(st == 200 and b"PUBLIC KEY" in pem, f"server key: {st}")
    (out / "server.pub").write_bytes(pem)
    print(f"smoke: analysis verdict counts: {json.dumps(d['summary']['counts'], sort_keys=True)}")
    step("record and server key downloaded", t)


if __name__ == "__main__":
    main()
