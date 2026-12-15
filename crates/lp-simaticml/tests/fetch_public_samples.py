#!/usr/bin/env python3
"""Fetch the public samples listed in public_samples.json into a local directory.

Developer tool for milestone M2 (crates/lp-simaticml/M2_VERIFICATION.md). Never run by CI
and never needed by the build. Standard library only; run it isolated:

    python3 -I crates/lp-simaticml/tests/fetch_public_samples.py <dir>
    LP_PUBLIC_SAMPLES_DIR=<dir> cargo test -p lp-simaticml --test public_samples -- --ignored

For every source it makes <dir>/<source id>, fetches only the pinned commit (depth 1) with
`git` and checks it out detached, then checks the SHA-256 of every listed file. Git hooks are
disabled and local-file transports are refused; nothing that is downloaded is executed or
imported. Keep <dir> outside the repository: the samples must not be committed
(corpus/LICENSES.md, docs/legal/POLICIES_DRAFT.md).
"""

import hashlib
import json
import os
import subprocess
import sys

MANIFEST = os.path.join(os.path.dirname(os.path.abspath(__file__)), "public_samples.json")
GIT_SAFE = ["-c", "core.hooksPath=/dev/null", "-c", "protocol.file.allow=never",
            "-c", "protocol.ext.allow=never", "-c", "advice.detachedHead=false"]


def git(cwd, *args):
    subprocess.run(["git", *GIT_SAFE, *args], cwd=cwd, check=True)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 16), b""):
            h.update(chunk)
    return h.hexdigest()


def head(repo):
    if not os.path.isdir(os.path.join(repo, ".git")):
        return None
    r = subprocess.run(["git", *GIT_SAFE, "rev-parse", "HEAD"], cwd=repo,
                       capture_output=True, text=True, check=False)
    return r.stdout.strip() if r.returncode == 0 else None


def main(argv):
    if len(argv) != 2:
        print(__doc__, file=sys.stderr)
        return 2
    root = os.path.abspath(argv[1])
    with open(MANIFEST, encoding="utf-8") as f:
        manifest = json.load(f)
    os.makedirs(root, exist_ok=True)
    bad = 0
    for src in manifest["sources"]:
        sid, repo, commit = src["id"], src["repository"], src["commit"]
        if not (repo.startswith("https://github.com/") and len(commit) == 40):
            print(f"{sid}: refusing repository {repo!r} / commit {commit!r}", file=sys.stderr)
            return 1
        target = os.path.join(root, sid)
        if head(target) != commit:
            if os.path.exists(target) and os.listdir(target):
                print(f"{sid}: {target} exists and is not at {commit}; remove it first",
                      file=sys.stderr)
                return 1
            os.makedirs(target, exist_ok=True)
            git(target, "init", "-q")
            git(target, "fetch", "-q", "--depth", "1", repo, commit)
            git(target, "checkout", "-q", "--detach", "FETCH_HEAD")
        for name in [src["license_file"]] + ([src["notice_file"]] if src.get("notice_file") else []):
            if not os.path.isfile(os.path.join(target, name)):
                print(f"{sid}: licence/notice file {name} missing", file=sys.stderr)
                bad += 1
        for entry in src["files"]:
            path = os.path.join(target, entry["path"])
            got = sha256(path) if os.path.isfile(path) else "missing"
            if got != entry["sha256"]:
                print(f"{sid}/{entry['path']}: sha256 {got} != {entry['sha256']}", file=sys.stderr)
                bad += 1
        print(f"{sid}: {commit} ({src['license']}, {len(src['files'])} files)")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
