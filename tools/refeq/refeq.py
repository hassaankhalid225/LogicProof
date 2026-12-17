#!/usr/bin/env python3
"""Reference-binary equivalence check (ADR-0046, ADR-0050): two `logicproof` binaries must
give byte-identical results on every lp-eval mutation pair.

Runs a reference binary (built from the base commit of a change) and a candidate binary on
the same inputs and compares, for every command, the exit code, stdout and stderr byte for
byte, and the bytes of every file the command writes. A refactoring that claims "outputs
unchanged" (no ANALYSIS_VERSION bump) must show 0 differences here.

Inputs: every pair the lp-eval harnesses wrote under the eval folder (default
`target/lp-eval`: sets `ci`, `open`, `holdout`, `holdout2`, `holdout3`; layout
`<set>/<project>/{register.json, hints.json, base/, m/<mutation>/}`), produced by
`cargo test --locked --release -p lp-eval -- --include-ignored` (`just refeq-corpora`).
All of them are SYNTHETIC (self-authored generators), never customer code.

Commands per pair (old = base, new = mutation):
  - `impact --no-cache --json`
  - `impact --no-cache --json --mode is --rules --revalidation`
  - `impact --no-cache --mode ci --no-kills` (text)
  - `diff --no-cache --json`
  - every --record-every pairs: `record` signed with one fixed key and time and
    `--report-out`, then `report --format html --old --new` of that report (record, report
    and HTML bytes compared)
  - every --slice-every pairs: `slice --witness --feeders --json` of the new version
  - every --ir-every pairs: `ir`, `ir --dump` and `ir --hashes` of the new version folder

Extra pairs (for example the S-03 benchmark): `--pair NAME REGISTER HINTS|- OLD NEW` runs the
same command list on one more pair (repeatable).

Exit code: 0 if every comparison is identical and at least one pair was found; 1 on any
difference, on a command that ends with an exit code other than 0 or 1 in the reference
binary, or when no pair was found; 2 on usage errors.

This check is opt-in (`just refeq ref=<bin> new=<bin>`); it is not part of `just ci`.

Usage:
  python3 -I tools/refeq/refeq.py --ref target/refeq/logicproof-<rev> \\
      --new target/release/logicproof [--eval-dir target/lp-eval] [--jobs 3] [--limit N]
"""
import argparse
import concurrent.futures as cf
import os
import pathlib
import shutil
import subprocess
import sys
import tempfile

SETS = ("ci", "open", "holdout", "holdout2", "holdout3")
RECORD_AT = "2026-12-16T09:30:00Z"


def find_pairs(root, sets):
    """Every (set, work folder, old folder, new folder) under `root`, sorted."""
    pairs = []
    root = pathlib.Path(root)
    for s in sets:
        sd = root / s
        if not sd.is_dir():
            continue
        for pd in sorted(p for p in sd.iterdir() if p.is_dir()):
            base = pd / "base"
            if not ((pd / "register.json").is_file() and base.is_dir()):
                continue
            md = pd / "m"
            if not md.is_dir():
                continue
            for m in sorted(x for x in md.iterdir() if x.is_dir()):
                pairs.append((s, pd, base, m))
    return pairs


class Runner:
    def __init__(self, ref, new, work, every):
        self.ref = str(ref)
        self.new = str(new)
        self.work = pathlib.Path(work)
        self.every = every
        self.key = self.work / "refeq-key"
        if not pathlib.Path(str(self.key) + ".key").exists():
            subprocess.run(
                [self.new, "keygen", "--out", str(self.key)],
                check=True,
                capture_output=True,
            )

    @staticmethod
    def run(binary, args):
        p = subprocess.run([binary] + [str(a) for a in args], capture_output=True)
        return (p.returncode, p.stdout, p.stderr)

    def compare(self, label, args, diffs):
        a = self.run(self.ref, args)
        b = self.run(self.new, args)
        if a != b:
            diffs.append(
                f"{label}: exit {a[0]} vs {b[0]}, stdout {'same' if a[1] == b[1] else 'DIFF'}"
                f", stderr {'same' if a[2] == b[2] else 'DIFF'}"
            )
        if a[0] not in (0, 1):
            diffs.append(f"{label}: unexpected exit {a[0]}: {a[2][:300]!r}")
        return 1

    def compare_record(self, label, i, reg, hints, old, new, diffs):
        outs = []
        # One folder for both binaries, one after the other: `record` prints the paths it
        # writes, so different folders would differ in stdout only.
        for binary in (self.ref, self.new):
            d = self.work / f"rec-{i}"
            if d.exists():
                shutil.rmtree(d)
            d.mkdir(parents=True)
            rec, rep, html = d / "record.json", d / "report.json", d / "report.html"
            r = self.run(
                binary,
                ["record", "--register", reg]
                + hints
                + [
                    "--reviewer", "refeq", "--decision", "approved", "--reason", "refeq",
                    "--at", RECORD_AT, "--key", str(self.key) + ".key",
                    "--out", rec, "--report-out", rep, old, new,
                ],
            )
            h = None
            if rep.exists():
                h = self.run(
                    binary,
                    ["report", "--format", "html", "--old", old, "--new", new, "--out", html, rep],
                )
            files = tuple(f.read_bytes() if f.exists() else None for f in (rec, rep, html))
            outs.append((r, h, files))
            shutil.rmtree(d)
        if outs[0] != outs[1]:
            diffs.append(f"{label} record/report: differs (exit {outs[0][0][0]} vs {outs[1][0][0]})")
        if outs[0][2][0] is None:
            diffs.append(f"{label} record: not written: {outs[0][0][2][:300]!r}")
        return 2

    def pair(self, i, label, reg, hints, old, new):
        """All comparisons of one pair; returns (count, differences)."""
        diffs = []
        n = 0
        h = ["--hints", hints] if hints else []
        base = ["--no-cache", "--register", reg] + h
        n += self.compare(f"{label} impact-json", ["impact", "--json"] + base + [old, new], diffs)
        n += self.compare(
            f"{label} impact-is-rules-revalidation",
            ["impact", "--json", "--mode", "is", "--rules", "--revalidation"] + base + [old, new],
            diffs,
        )
        n += self.compare(
            f"{label} impact-ci-text",
            ["impact", "--mode", "ci", "--no-kills"] + base + [old, new],
            diffs,
        )
        n += self.compare(f"{label} diff-json", ["diff", "--no-cache", "--json"] + h + [old, new], diffs)
        if self.every["record"] and i % self.every["record"] == 0:
            n += self.compare_record(label, i, reg, h, old, new, diffs)
        if self.every["slice"] and i % self.every["slice"] == 0:
            n += self.compare(
                f"{label} slice",
                ["slice", "--register", reg, "--witness", "--feeders", "--json"] + h + [new],
                diffs,
            )
        if self.every["ir"] and i % self.every["ir"] == 0:
            for flag in ([], ["--dump"], ["--hashes"]):
                n += self.compare(f"{label} ir {' '.join(flag)}".rstrip(), ["ir"] + flag + [new], diffs)
        return n, diffs


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--ref", required=True, help="reference logicproof binary (base commit)")
    ap.add_argument("--new", required=True, help="candidate logicproof binary")
    ap.add_argument("--eval-dir", default="target/lp-eval", help="lp-eval pairs (default target/lp-eval)")
    ap.add_argument("--sets", default=",".join(SETS), help="comma-separated sets (default all)")
    ap.add_argument("--pair", nargs=5, action="append", default=[],
                    metavar=("NAME", "REGISTER", "HINTS", "OLD", "NEW"),
                    help="an extra pair; HINTS may be '-' (repeatable)")
    ap.add_argument("--jobs", type=int, default=3)
    ap.add_argument("--limit", type=int, default=0, help="first N eval pairs only (0 = all)")
    ap.add_argument("--record-every", type=int, default=4)
    ap.add_argument("--slice-every", type=int, default=2)
    ap.add_argument("--ir-every", type=int, default=8)
    ap.add_argument("--work", default=None, help="scratch folder (default: a new temporary folder)")
    a = ap.parse_args(argv)
    for b in (a.ref, a.new):
        if not os.access(b, os.X_OK):
            print(f"not an executable: {b}", file=sys.stderr)
            return 2
    pairs = find_pairs(a.eval_dir, [s for s in a.sets.split(",") if s])
    if a.limit:
        pairs = pairs[: a.limit]
    items = [
        (s, f"{s} {m.relative_to(pd.parent)}", str(pd / "register.json"),
         str(pd / "hints.json") if (pd / "hints.json").is_file() else None, str(base), str(m))
        for s, pd, base, m in pairs
    ]
    for name, reg, hints, old, new in a.pair:
        items.append(("extra", f"extra {name}", reg, None if hints == "-" else hints, old, new))
    if not items:
        print(f"no pairs under {a.eval_dir} (run `just refeq-corpora` first)", file=sys.stderr)
        return 1
    work = pathlib.Path(a.work) if a.work else pathlib.Path(tempfile.mkdtemp(prefix="refeq-"))
    work.mkdir(parents=True, exist_ok=True)
    every = {"record": a.record_every, "slice": a.slice_every, "ir": a.ir_every}
    r = Runner(a.ref, a.new, work, every)
    per, total, alld = {}, 0, []

    def one(job):
        i, (s, label, reg, hints, old, new) = job
        n, d = r.pair(i, label, reg, hints, old, new)
        return s, n, d

    with cf.ThreadPoolExecutor(max_workers=max(1, a.jobs)) as ex:
        for s, n, d in ex.map(one, enumerate(items)):
            p = per.setdefault(s, [0, 0])
            p[0] += 1
            p[1] += n
            total += n
            alld += d
    for s, (p, n) in sorted(per.items()):
        print(f"{s}: {p} pairs, {n} comparisons")
    print(f"total: {len(items)} pairs, {total} comparisons, {len(alld)} differences")
    for d in alld[:100]:
        print(d)
    if not a.work:
        shutil.rmtree(work, ignore_errors=True)
    return 1 if alld else 0


if __name__ == "__main__":
    sys.exit(main())
