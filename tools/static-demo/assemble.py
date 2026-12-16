#!/usr/bin/env python3
"""Assembles dist-demo/ from the web build (base './'), the captured data and the shim.

Usage: assemble.py --web <vite outDir> --data <demo-data.js> --files <captured files dir>
                   --shim <shim dir> --out <dir>

index.html gets the demo title, a `claude:search` description right after <title>, the
shim stylesheet, and the data and shim scripts as classic scripts before the app's module
script (module scripts run after them). The app's own CSP meta tag stays.
"""
import argparse
import pathlib
import re
import shutil
import sys

TITLE = "LogicProof demo"
SEARCH = (
    "An interactive demo of LogicProof, a review tool that shows which machine safety "
    "functions a PLC code change affects. Each verdict (affected, not affected, unknown) comes "
    "with an evidence path, and approval follows a four-eyes workflow with signed records. "
    "All projects, programs and people in the demo are synthetic."
)


def die(msg):
    print(f"assemble: FAILED: {msg}", file=sys.stderr)
    sys.exit(1)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--web", required=True)
    ap.add_argument("--data", required=True)
    ap.add_argument("--files", required=True)
    ap.add_argument("--shim", required=True)
    ap.add_argument("--out", required=True)
    a = ap.parse_args()
    web, out, shim = pathlib.Path(a.web), pathlib.Path(a.out), pathlib.Path(a.shim)

    if out.exists():
        shutil.rmtree(out)
    shutil.copytree(web, out)
    shutil.copy(a.data, out / "demo-data.js")
    # The captured download files (reports, records, audit export), shown in the viewer.
    if (out / "files").exists():
        die("the web build already has a files/ folder")
    shutil.copytree(a.files, out / "files")
    shutil.copy(shim / "demo-shim.js", out / "demo-shim.js")
    shutil.copy(shim / "demo-shim.css", out / "demo-shim.css")
    # Static-host headers (Vercel): the same strict CSP as index.html as an HTTP header,
    # plus frame-ancestors, nosniff, no referrer and noindex. Ignored by other hosts.
    shutil.copy(pathlib.Path(__file__).resolve().parent / "vercel.json", out / "vercel.json")

    index = out / "index.html"
    html = index.read_text(encoding="utf-8")
    html, n = re.subn(
        r"<title>.*?</title>",
        f'<title>{TITLE}</title>\n    <meta name="claude:search" content="{SEARCH}" />',
        html,
        count=1,
        flags=re.S,
    )
    if n != 1:
        die("no <title> in index.html")
    module = re.search(r'\n\s*<script type="module"[^>]*src="\./assets/[^"]+"[^>]*></script>', html)
    if module is None:
        die("no module script with a relative ./assets/ path (was the build run with --base ./?)")
    demo = (
        '\n    <link rel="stylesheet" href="./demo-shim.css" />'
        '\n    <script src="./demo-data.js"></script>'
        '\n    <script src="./demo-shim.js"></script>'
    )
    html = html[: module.start()] + demo + html[module.start():]
    if re.search(r'(?:src|href)="/(?!/)', html):
        die("absolute asset path left in index.html")
    index.write_text(html, encoding="utf-8")
    print(f"assemble: wrote {out}")


if __name__ == "__main__":
    main()
