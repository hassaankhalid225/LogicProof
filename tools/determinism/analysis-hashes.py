#!/usr/bin/env python3
"""End-to-end analysis determinism (FR-042, NFR-010, ADR-0014 "Determinism", ADR-0037).

Runs the `logicproof` CLI over the repository's SYNTHETIC fixtures (lp-safety press project,
lp-eval corpus, corpus-holdout2 and corpus-holdout3, lp-l5x fixtures) --runs times and checks
that every command's output (stdout bytes and exit code) has the same SHA-256 in every run.
Each run copies the fixtures into a fresh temporary folder, creating the files in a different
(seeded, shuffled) order so that directory-listing order changes between runs, and varies
RAYON_NUM_THREADS / thread-related environment between 1 and 4 (the analysis is single-threaded
today; this keeps the check meaningful if that changes).

The "new" version of each project is the "old" one with one fixed textual edit (the first
match, in sorted path order, of a short list of edits) so that diff and impact have a change to
report. Nothing here is a vendor export or customer code.

Writes a TSV (--out) with one line per command: `name<TAB>exit<TAB>stdout_sha256<TAB>bytes`,
then a line `ALL<TAB>-<TAB><sha256 over the lines above>`. Paths of the temporary folder are
replaced by a fixed token before hashing only if the CLI prints them (reported; the analysis
output must not depend on where the input lives).

Cross-OS comparison: `--compare a.tsv b.tsv [...]` exits 1 unless all files are identical.

Usage:
  python3 -I tools/determinism/analysis-hashes.py --cli target/release/logicproof --runs 100 \
      --out target/determinism/analysis-hashes.tsv
  python3 -I tools/determinism/analysis-hashes.py --compare linux.tsv windows.tsv
"""
import argparse
import base64
import hashlib
import os
import pathlib
import random
import shutil
import subprocess
import sys
import tempfile
import time

REPO = pathlib.Path(__file__).resolve().parents[2]

# (name, base folder, register, hints); all SYNTHETIC fixtures committed in this repository.
PROJECTS = [
    ("press", "crates/lp-safety/tests/projects/press",
     "crates/lp-safety/tests/data/press-register.json", "crates/lp-safety/tests/data/press-hints.json"),
    *[(f"eval-{p}", f"crates/lp-eval/corpus/{p}/base", f"crates/lp-eval/corpus/{p}/register.json",
       f"crates/lp-eval/corpus/{p}/hints.json") for p in ("PK", "PR", "RC")],
    *[(f"holdout2-{p}", f"crates/lp-eval/corpus-holdout2/{p}/base",
       f"crates/lp-eval/corpus-holdout2/{p}/register.json",
       f"crates/lp-eval/corpus-holdout2/{p}/hints.json") for p in ("DUO", "GLX", "MIX", "PAL", "PRT")],
    *[(f"holdout3-{p}", f"crates/lp-eval/corpus-holdout3/{p}/base",
       f"crates/lp-eval/corpus-holdout3/{p}/register.json",
       f"crates/lp-eval/corpus-holdout3/{p}/hints.json") for p in ("CNT", "HST", "SRT")],
    ("l5x-isolation", "crates/lp-l5x/tests/fixtures/isolation",
     "crates/lp-safety/tests/data/isolation-register.json", None),
    ("l5x-cell", "crates/lp-l5x/tests/fixtures/cell", None, None),
]

# Signing key for `logicproof record`: an Ed25519 PKCS#8 v1 key (RFC 8410) built at run time
# from a fixed, public seed, so that records are comparable across runs and operating systems.
# It is a TEST key with no secrecy at all; it is never committed as a key file and never used
# for anything but this check. (Ed25519 signatures are deterministic, RFC 8032.)
TEST_SEED = hashlib.sha256(b"logicproof determinism check: public test seed").digest()
PKCS8_ED25519_PREFIX = bytes.fromhex("302e020100300506032b657004220420")


def test_key_pem():
    b64 = base64.b64encode(PKCS8_ED25519_PREFIX + TEST_SEED).decode()
    return f"-----BEGIN PRIVATE KEY-----\n{b64}\n-----END PRIVATE KEY-----\n"


# First applicable edit wins: ST/SCL/SD logic, then RLL, then a constant.
EDITS = [(b" AND ", b" OR "), (b"XIC(", b"XIO("), (b"TRUE", b"FALSE")]


def files_of(root):
    return sorted(p.relative_to(root) for p in root.rglob("*") if p.is_file())


def edited(root):
    """(relative path, new bytes) of the one fixed edit for this project, or None."""
    for old, new in EDITS:
        for rel in files_of(root):
            data = (root / rel).read_bytes()
            if old in data:
                return rel, data.replace(old, new, 1)
    return None


def materialise(src, dest, rng, edit=None):
    """Copies src to dest, creating files in a shuffled order (changes readdir order)."""
    rels = files_of(src)
    rng.shuffle(rels)
    for rel in rels:
        (dest / rel).parent.mkdir(parents=True, exist_ok=True)
        data = (src / rel).read_bytes()
        if edit and edit[0] == rel:
            data = edit[1]
        (dest / rel).write_bytes(data)


def commands(name, reg, hints):
    """(label, argv with OLD/NEW/REG/HINTS placeholders)."""
    h = ["--hints", "HINTS"] if hints else []
    cmds = [
        (f"{name}/ir", ["ir", "OLD"]),
        (f"{name}/safety-boundary", ["safety", "boundary", *h, "--json", "OLD"]),
        (f"{name}/diff", ["diff", *h, "--json", "OLD", "NEW"]),
    ]
    if reg:
        cmds += [
            (f"{name}/safety-check", ["safety", "check", *h, "--json", "--register", "REG", "OLD"]),
            (f"{name}/impact", ["impact", *h, "--json", "--revalidation", "--register", "REG", "OLD", "NEW"]),
            # The record file (not stdout) is hashed: it binds every input, the change set and
            # the impact report, and is signed with the fixed test key.
            (f"{name}/record", ["record", *h, "--register", "REG", "--reviewer", "det-check",
                                "--decision", "needs-analysis", "--reason", "determinism check",
                                "--at", "2026-12-16T00:00:00Z", "--key", "KEY", "--out", "RECORD",
                                "OLD", "NEW"]),
        ]
    return cmds


def one_run(cli, run_index, seed):
    rng = random.Random(seed * 1_000_003 + run_index)
    threads = str(1 + run_index % 4)
    env = dict(os.environ, RAYON_NUM_THREADS=threads, LP_DETERMINISM_RUN=str(run_index))
    results = []
    with tempfile.TemporaryDirectory(prefix="lp-det-") as tmp:
        tmp = pathlib.Path(tmp)
        key = tmp / "test.key"
        key.write_text(test_key_pem(), encoding="ascii", newline="\n")
        os.chmod(key, 0o600)  # the CLI refuses a key file other users can read (Unix)
        projects = list(PROJECTS)
        rng.shuffle(projects)  # project order changes too; results are sorted by name below
        for name, base, reg, hints in projects:
            src = REPO / base
            if not src.is_dir():
                sys.exit(f"analysis-hashes: fixture missing: {base}")
            old, new = tmp / name / "old", tmp / name / "new"
            edit = edited(src)
            materialise(src, old, rng)
            materialise(src, new, rng, edit)
            record = tmp / name / "record.json"
            repl = {"OLD": str(old), "NEW": str(new), "KEY": str(key), "RECORD": str(record),
                    "REG": str(REPO / reg) if reg else "", "HINTS": str(REPO / hints) if hints else ""}
            for label, argv in commands(name, reg, hints):
                argv = [repl.get(a, a) for a in argv]
                p = subprocess.run([str(cli), *argv], capture_output=True, env=env, check=False)
                is_record = label.endswith("/record")
                out = record.read_bytes() if is_record and record.is_file() else p.stdout
                leaked = str(tmp).encode() in out
                if leaked:
                    out = out.replace(str(tmp).encode(), b"<TMP>")
                results.append((label, p.returncode, hashlib.sha256(out).hexdigest(), len(out),
                                leaked, edit is not None))
    return sorted(results)


def tsv(results):
    lines = [f"{label}\t{rc}\t{h}\t{n}" for label, rc, h, n, _, _ in results]
    body = "\n".join(lines) + "\n"
    return body + f"ALL\t-\t{hashlib.sha256(body.encode()).hexdigest()}\t-\n"


def compare(paths):
    texts = [pathlib.Path(p).read_text(encoding="utf-8") for p in paths]
    if all(t == texts[0] for t in texts):
        print(f"identical: {', '.join(paths)} ({texts[0].strip().splitlines()[-1]})")
        return 0
    base = dict(line.split("\t", 1) for line in texts[0].splitlines())
    for p, t in zip(paths[1:], texts[1:]):
        other = dict(line.split("\t", 1) for line in t.splitlines())
        for k in sorted(set(base) | set(other)):
            if base.get(k) != other.get(k):
                print(f"DIFFERENT {k}: {paths[0]}={base.get(k)}  {p}={other.get(k)}")
    return 1


def main():
    ap = argparse.ArgumentParser(description="FR-042 end-to-end analysis determinism")
    ap.add_argument("--cli", help="path to the logicproof binary")
    ap.add_argument("--runs", type=int, default=2)
    ap.add_argument("--seed", type=int, default=42)
    ap.add_argument("--out", help="write the hash table (TSV) here")
    ap.add_argument("--compare", nargs="+", metavar="TSV")
    a = ap.parse_args()
    if a.compare:
        return compare(a.compare)
    if not a.cli:
        ap.error("--cli is required")
    cli = pathlib.Path(a.cli).resolve()
    if not cli.is_file() and cli.with_suffix(".exe").is_file():
        cli = cli.with_suffix(".exe")  # Windows
    if not cli.is_file():
        sys.exit(f"analysis-hashes: no CLI binary at {cli} (build it first)")
    if a.runs < 1:
        ap.error("--runs must be >= 1")

    t0 = time.monotonic()
    first = one_run(cli, 0, a.seed)
    first_tsv = tsv(first)
    nonzero = [(lb, rc) for lb, rc, *_ in first if rc not in (0, 1)]
    leaked = [lb for lb, _, _, _, lk, _ in first if lk]
    unedited = sorted({lb.split("/")[0] for lb, *_, ed in first if not ed})
    mismatches = 0
    for i in range(1, a.runs):
        cur = one_run(cli, i, a.seed)
        if tsv(cur) != first_tsv:
            mismatches += 1
            for x, y in zip(first, cur):
                if x[:3] != y[:3]:
                    print(f"run {i}: {x[0]} differs: {x[1]}/{x[2][:16]} vs {y[1]}/{y[2][:16]}")
    elapsed = time.monotonic() - t0
    if a.out:
        pathlib.Path(a.out).parent.mkdir(parents=True, exist_ok=True)
        pathlib.Path(a.out).write_text(first_tsv, encoding="utf-8", newline="\n")
    print(f"{len(first)} commands x {a.runs} runs in {elapsed:.1f} s; "
          f"ALL {first_tsv.strip().splitlines()[-1].split(chr(9))[2]}")
    if unedited:
        print(f"note: no edit applied (new == old) for: {', '.join(unedited)}")
    if leaked:
        print(f"note: temp path appears in output of: {', '.join(leaked)} (replaced before hashing)")
    if nonzero:
        print(f"FAIL: exit code 2 or other (usage/internal error) for: {nonzero}")
        return 1
    if mismatches:
        print(f"FAIL: {mismatches} of {a.runs - 1} repeat runs differ from run 0")
        return 1
    print(f"PASS: every output hash identical in all {a.runs} runs")
    return 0


if __name__ == "__main__":
    sys.exit(main())
