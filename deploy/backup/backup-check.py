#!/usr/bin/env python3
"""Checks used by lp-backup.sh and lp-restore.sh (deploy/backup/README.md, PRD FR-084).

Subcommands (all offline, standard library only, never print key material or state content):

  snapshot <data-dir>     Is this copy of the data folder consistent? The copy is taken while
                          the server may be running, so the files can come from different
                          moments. Consistent means what lp-server's start-up rules need
                          (services/api/src/integrity.rs): the audit log ends with a complete
                          line; the state seal names the LAST log entry; state.json (or
                          state.json.next, which the server rolls forward) is the sealed state;
                          audit.checkpoint names an entry the log holds, with the same bytes
                          before it. Structural only: signatures and entry hashes are checked by
                          `logicproof audit verify` and by starting lp-server on a scratch copy.
                          Exit 0 consistent (JSON summary on stdout), 3 inconsistent (take the
                          copy again), 2 unusable.
  objects <data-dir>      Every raw object file's SHA-256 equals its name (a .zst object's
                          content is checked by `lp-server verify-store`), and every object the
                          state refers to (result, signed record, approval statement) exists.
                          Exit 0 or 1.
  config <server.json> <key>
                          Prints one configuration value (data_dir, signing_key, ...; a dotted
                          key reads a nested value: store.kind, store.cas_dir). store.kind is
                          printed as "file" when the configuration has no store section.
  scratch-config <server.json> <out.json> <data-dir> <signing-key> <input-root> <web-dist>
                          Writes a configuration for a verification start on a scratch copy:
                          loopback port 0 (any free port), no checkpoint copy folder (a check
                          must never write into the real one), analyzer sandbox best-effort (no
                          analysis runs), the objects in the scratch data folder (no
                          store.cas_dir), everything else as configured.
  manifest <stage-dir> <summary-json-text> <tool-version> <created-utc>
                          Writes <stage-dir>/MANIFEST.json (schema logicproof.backup/1).
  check-manifest <stage-dir>
                          Checks MANIFEST.json against the staged files. Exit 0 or 1.
"""
import base64
import hashlib
import json
import os
import pathlib
import re
import sys

HEX64 = re.compile(r"^[0-9a-f]{64}$")
# State fields that name objects in data/objects (services/api/src/store.rs, api.rs, release.rs).
OBJECT_REFS = ("result_sha256", "record_sha256", "approval_sha256", "register_sha256", "pack_sha256")
# Lists whose items name an object in their plain `sha256` field (release.rs `StoredLogic`).
OBJECT_LISTS = ("logic",)
MANIFEST_SCHEMA = "logicproof.backup/1"


class Inconsistent(Exception):
    """The copy mixes moments: take it again."""


class Unusable(Exception):
    """The copy cannot become a consistent backup."""


def sha256(b):
    return hashlib.sha256(b).hexdigest()


def statement(envelope_bytes, what):
    try:
        env = json.loads(envelope_bytes)
        return json.loads(base64.b64decode(env["payload"], validate=True))
    except (ValueError, KeyError, TypeError) as e:
        raise Unusable(f"{what}: not a DSSE envelope with an in-toto statement ({e})") from e


def subject_sha256(st, what):
    try:
        [s] = st["subject"]
        return s["digest"]["sha256"]
    except (ValueError, KeyError, TypeError) as e:
        raise Unusable(f"{what}: expected one subject with a sha256 digest") from e


def log_entries(log):
    """(entries, complete) of an audit log: parsed lines, and whether it ends with a newline."""
    complete = log.endswith(b"\n") or not log
    lines = log.split(b"\n")[:-1]  # after the last newline: nothing, or a torn tail
    out = []
    for i, line in enumerate(lines):
        try:
            e = json.loads(line)
        except ValueError as ex:
            raise Unusable(f"audit.log line {i + 1}: not JSON ({ex})") from ex
        if e.get("seq") != i:
            raise Unusable(f"audit.log line {i + 1}: seq {e.get('seq')!r}, expected {i}")
        if i > 0 and e.get("prev_hash") != out[-1].get("entry_hash"):
            raise Unusable(f"audit.log line {i + 1}: prev_hash does not link to entry {i - 1}")
        out.append(e)
    return out, complete


def snapshot(data):
    data = pathlib.Path(data)
    rd = lambda n: (data / n).read_bytes() if (data / n).is_file() else None  # noqa: E731
    log, state, nxt, seal, cp = (rd(n) for n in
                                 ("audit.log", "state.json", "state.json.next", "state.seal", "audit.checkpoint"))
    if log is None:
        if state or seal or cp:
            raise Unusable("audit.log is missing although the data folder has state")
        return {"empty": True}
    entries, complete = log_entries(log)
    if not complete:
        raise Inconsistent("audit.log ends with a partial line (a write was in progress)")
    if not entries:
        raise Unusable("audit.log has no entries")
    last = entries[-1]
    summary = {"audit_seq": last["seq"], "audit_entry_hash": last["entry_hash"],
               "audit_log_sha256": sha256(log), "entries": len(entries)}
    if seal is None:
        if state is not None or last["seq"] > 0:
            raise Unusable("state.seal is missing (lp-server would refuse to start; run "
                           "`lp-server reseal` after checking the state, then back up again)")
    else:
        st = statement(seal, "state.seal")
        p = st.get("predicate", {})
        if p.get("schema") != "logicproof.server-state-seal/1":
            raise Unusable(f"state.seal: unknown schema {p.get('schema')!r}")
        if p.get("audit_seq") != last["seq"] or p.get("audit_entry_hash") != last["entry_hash"]:
            raise Inconsistent(f"state.seal names audit entry {p.get('audit_seq')}, the copied log "
                               f"ends at {last['seq']} (an action happened during the copy)")
        sealed = subject_sha256(st, "state.seal")
        if state is not None and sha256(state) == sealed:
            summary["state_sha256"] = sealed
        elif nxt is not None and sha256(nxt) == sealed:
            summary["state_sha256"] = sealed
            summary["rolls_forward"] = True  # lp-server moves state.json.next into place
        else:
            raise Inconsistent("state.json is not the sealed state (it was saved during the copy)")
    if cp is None:
        if last["seq"] > 0:
            raise Inconsistent("audit.checkpoint is missing")
    else:
        st = statement(cp, "audit.checkpoint")
        p = st.get("predicate", {})
        seq = p.get("seq")
        if not isinstance(seq, int) or seq < 0 or seq > last["seq"]:
            raise Inconsistent(f"audit.checkpoint names entry {seq!r}, beyond the copied log "
                               f"(ends at {last['seq']})")
        if entries[seq]["entry_hash"] != p.get("entry_hash"):
            raise Unusable(f"audit.checkpoint: entry {seq} has another hash in the log (rewritten)")
        prefix = b"".join(line + b"\n" for line in log.split(b"\n")[: seq + 1])
        if sha256(prefix) != subject_sha256(st, "audit.checkpoint"):
            raise Unusable(f"audit.checkpoint: the log up to entry {seq} has other bytes (rewritten)")
        summary["checkpoint_seq"] = seq
    return summary


def walk_refs(v, out):
    if isinstance(v, dict):
        for k, x in v.items():
            if k in OBJECT_REFS and isinstance(x, str) and HEX64.match(x):
                out.add(x)
            if k in OBJECT_LISTS and isinstance(x, list):
                for item in x:
                    h = item.get("sha256") if isinstance(item, dict) else None
                    if isinstance(h, str) and HEX64.match(h):
                        out.add(h)
            walk_refs(x, out)
    elif isinstance(v, list):
        for x in v:
            walk_refs(x, out)


def objects(data):
    data = pathlib.Path(data)
    root = data / "objects"
    bad, have, compressed = [], set(), 0
    if root.is_dir():
        for f in sorted(root.rglob("*")):
            if f.is_symlink():
                bad.append(f"{f.relative_to(data)}: symbolic link")
                continue
            if not f.is_file():
                continue
            rel = f.relative_to(root).as_posix()
            if rel.startswith(".") or "/." in rel or rel.endswith(".tmp"):
                continue  # a temporary file of a write in progress; not an object
            # lp-cas layout (ADR-0040, ADR-0044): objects/ab/cdef… (raw) or objects/ab/cdef….zst
            # (one Zstandard frame). Python has no zstd decoder in its standard library, so a
            # .zst object's name is checked here and its content by `lp-server verify-store`
            # (decompress + SHA-256 + fsck), which lp-backup/lp-restore run on the copy.
            zst = rel.endswith(".zst")
            key = (rel[: -len(".zst")] if zst else rel).replace("/", "")
            if not HEX64.match(key) or len(rel.split("/")[0]) != 2:
                bad.append(f"objects/{rel}: not an object name")
                continue
            if key in have:
                bad.append(f"objects/{rel}: object stored twice (raw and compressed)")
                continue
            if zst:
                compressed += 1
            elif sha256(f.read_bytes()) != key:
                bad.append(f"objects/{rel}: content does not match its name")
            have.add(key)
    refs = set()
    state = data / "state.json"
    if not state.is_file() and (data / "state.json.next").is_file():
        state = data / "state.json.next"
    if state.is_file():
        walk_refs(json.loads(state.read_bytes()), refs)
    missing = sorted(refs - have)
    for m in missing:
        bad.append(f"object {m} named by the state is missing")
    return {"objects": len(have), "compressed": compressed, "referenced": len(refs),
            "problems": bad}


def cfg(path):
    return json.loads(pathlib.Path(path).read_text(encoding="utf-8"))


def cfg_value(c, key):
    """A value of the configuration; `a.b` reads a nested value."""
    v = c
    for part in key.split("."):
        v = v.get(part) if isinstance(v, dict) else None
    if v is None and key == "store.kind":
        return "file"  # no store section: the file store (services/api/src/config.rs)
    return v


def scratch_config(src, out, data_dir, key, input_root, web_dist):
    c = cfg(src)
    c["bind"] = "127.0.0.1:0"
    c["data_dir"] = data_dir
    c["signing_key"] = key
    c["input_root"] = input_root
    c["web_dist"] = web_dist
    c["audit_checkpoint_copy"] = None
    c.pop("allowed_hosts", None)
    # The start check never talks to an identity provider and never needs the SSO client
    # secret (ADR-0041): SSO-provisioned users stay in the state and load without it.
    c.pop("sso", None)
    c.setdefault("analyzer", {})["sandbox"] = "best-effort"
    # The copy holds its objects in its own data folder (ADR-0051: store.cas_dir may name a
    # folder outside the data folder; the check must never read or write the real one).
    if isinstance(c.get("store"), dict):
        c["store"].pop("cas_dir", None)
    fd = os.open(out, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(fd, "w", encoding="utf-8") as f:
        json.dump(c, f, indent=2)


def files_of(stage):
    stage = pathlib.Path(stage)
    return sorted(p for p in stage.rglob("*") if p.is_file() and p.name != "MANIFEST.json")


def manifest(stage, summary_json, tool, created):
    stage = pathlib.Path(stage)
    summary = json.loads(summary_json)
    files = {p.relative_to(stage).as_posix(): sha256(p.read_bytes()) for p in files_of(stage)}
    m = {"schema": MANIFEST_SCHEMA, "created_utc": created, "tool": tool,
         "snapshot": summary.get("snapshot", {}), "objects": summary.get("objects", {}),
         "files": files}
    (stage / "MANIFEST.json").write_text(json.dumps(m, indent=2, sort_keys=True) + "\n", encoding="utf-8")


def check_manifest(stage):
    stage = pathlib.Path(stage)
    m = json.loads((stage / "MANIFEST.json").read_text(encoding="utf-8"))
    if m.get("schema") != MANIFEST_SCHEMA:
        return [f"MANIFEST.json: unknown schema {m.get('schema')!r}"]
    have = {p.relative_to(stage).as_posix(): p for p in files_of(stage)}
    bad = [f"{n}: listed but missing" for n in sorted(set(m["files"]) - set(have))]
    bad += [f"{n}: not listed in the manifest" for n in sorted(set(have) - set(m["files"]))]
    bad += [f"{n}: SHA-256 differs" for n in sorted(set(have) & set(m["files"]))
            if sha256(have[n].read_bytes()) != m["files"][n]]
    return bad


def main(argv):
    if not argv:
        print(__doc__, file=sys.stderr)
        return 2
    cmd, args = argv[0], argv[1:]
    try:
        if cmd == "snapshot" and len(args) == 1:
            print(json.dumps(snapshot(args[0]), sort_keys=True))
            return 0
        if cmd == "objects" and len(args) == 1:
            r = objects(args[0])
            for p in r["problems"]:
                print(f"backup-check: {p}", file=sys.stderr)
            print(json.dumps({k: v for k, v in r.items() if k != "problems"}, sort_keys=True))
            return 1 if r["problems"] else 0
        if cmd == "config" and len(args) == 2:
            v = cfg_value(cfg(args[0]), args[1])
            print("" if v is None else v)
            return 0
        if cmd == "scratch-config" and len(args) == 6:
            scratch_config(*args)
            return 0
        if cmd == "manifest" and len(args) == 4:
            manifest(*args)
            return 0
        if cmd == "check-manifest" and len(args) == 1:
            bad = check_manifest(args[0])
            for b in bad:
                print(f"backup-check: {b}", file=sys.stderr)
            return 1 if bad else 0
    except Inconsistent as e:
        print(f"backup-check: inconsistent copy: {e}", file=sys.stderr)
        return 3
    except (Unusable, OSError, ValueError, KeyError) as e:
        print(f"backup-check: {e}", file=sys.stderr)
        return 2
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
