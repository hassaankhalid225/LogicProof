#!/usr/bin/env bash
# lp-backup: consistent, verified backup of a LogicProof server (PRD FR-084, NFR-042;
# deploy/backup/README.md). Runs while the server is running; no stop needed.
#
# What it copies: the data folder (state.json, state.seal, audit.log, audit.checkpoint; not
# spool/, which holds only running jobs), the object store's objects/ (in the data folder, or
# in `store.cas_dir` when that is set, ADR-0051; the archive holds them under data/objects/
# either way) and the configuration folder
# (server.json, keys/ including the PRIVATE signing key). The archive therefore needs the same
# protection as the key: it is written 0600; encrypt it and keep copies off the host.
#
# How the copy stays consistent without stopping the server (services/api/src/integrity.rs):
# the server appends an audit entry, then writes state.json.next, the seal naming the new log
# head, and moves the state into place; checkpoints name an earlier or equal head. The script
# copies the checkpoint, then the seal, the state, then the log (append-only, so it holds every
# entry the seal and checkpoint name), then the immutable objects. It then checks that the seal
# names the LAST copied log entry and the copied state; if an action happened during the copy,
# it copies again (--retries). So the backup restores without `lp-server reseal`.
#
# Verification before the archive is written:
#   1. backup-check.py snapshot   structural consistency (above)
#   2. backup-check.py objects    every object's SHA-256 = its name; every object the state
#                                 names (results, signed records, approvals) is present
#   3. logicproof audit verify    hash chain + signed checkpoint, and --expect-head of the
#                                 sealed head (with the backed-up public key)
#   4. start check                lp-server is started on a scratch copy (loopback, any free
#                                 port, no checkpoint copy folder, sandbox best-effort, no
#                                 analysis) and must pass every start-up integrity rule: seal
#                                 signature, state = sealed state at the log head, checkpoint.
#                                 Then it is stopped and the scratch copy deleted.
# A backup that fails a check is not written (exit 1); the reason is printed.
#
# Usage (as the service user or root):
#   lp-backup.sh --dest <folder> [--config /etc/logicproof/server.json]
#                [--bin /opt/logicproof/current/bin] [--keep 14] [--retries 10]
#                [--no-start-check]
# Output: <dest>/logicproof-backup-<UTC time>-seq<audit seq>.tar.gz (+ .sha256), and one line
# `lp-backup: OK ... head seq <n> entry_hash <hash>` for the change log.
set -euo pipefail
umask 077

CONFIG=/etc/logicproof/server.json
BIN=/opt/logicproof/current/bin
DEST=""
KEEP=14
RETRIES=10
START_CHECK=1
while [ $# -gt 0 ]; do
    case "$1" in
        --dest) DEST="${2:?--dest needs a folder}"; shift 2 ;;
        --config) CONFIG="${2:?--config needs a file}"; shift 2 ;;
        --bin) BIN="${2:?--bin needs a folder}"; shift 2 ;;
        --keep) KEEP="${2:?--keep needs a number}"; shift 2 ;;
        --retries) RETRIES="${2:?--retries needs a number}"; shift 2 ;;
        --no-start-check) START_CHECK=0; shift ;;
        -h|--help) sed -n '2,36p' "$0"; exit 0 ;;
        *) echo "lp-backup: unknown argument $1" >&2; exit 2 ;;
    esac
done
die() { echo "lp-backup: $*" >&2; exit 1; }
say() { echo "lp-backup: $*"; }
[ -n "$DEST" ] || { echo "lp-backup: --dest is required" >&2; exit 2; }
case "$KEEP" in ''|*[!0-9]*) die "--keep must be a number" ;; esac
case "$RETRIES" in ''|*[!0-9]*|0) die "--retries must be a number >= 1" ;; esac
HERE=$(cd "$(dirname "$0")" && pwd)
CHECK=(python3 -I "$HERE/backup-check.py")
command -v python3 >/dev/null || die "python3 is needed (RHEL 9: dnf install python3)"
[ -f "$CONFIG" ] || die "configuration $CONFIG not found"
[ -x "$BIN/logicproof" ] || die "$BIN/logicproof not found (--bin)"
[ -d "$DEST" ] || die "destination $DEST does not exist (create it, owned by the account that runs backups, mode 0700)"

KIND=$("${CHECK[@]}" config "$CONFIG" store.kind)
[ "$KIND" = file ] || die "store.kind is $KIND: this script backs up the file store only. A PostgreSQL store is backed up with the database's own tools together with the object store folder and the signing key (docs/user-guide/postgresql-store.md, Backup)"
DATA=$("${CHECK[@]}" config "$CONFIG" data_dir)
KEY=$("${CHECK[@]}" config "$CONFIG" signing_key)
CAS=$("${CHECK[@]}" config "$CONFIG" store.cas_dir)
CAS=${CAS:-$DATA}
ETC=$(dirname "$CONFIG")
PUB="${KEY%.key}.pub"
[ -d "$DATA" ] || die "data folder $DATA not found"
[ -d "$CAS" ] || die "object store folder $CAS (store.cas_dir) not found"
[ -f "$KEY" ] && [ -f "$PUB" ] || die "signing key $KEY or $PUB not found"

STAGE=$(mktemp -d "$DEST/.lp-backup.XXXXXX")
SCRATCH=""
SPID=""
cleanup() {
    [ -z "$SPID" ] || kill "$SPID" 2>/dev/null || true
    rm -rf "$STAGE"
    [ -z "$SCRATCH" ] || rm -rf "$SCRATCH"
}
trap cleanup EXIT

# 1. Snapshot of the mutable files, repeated until it is consistent.
S="$STAGE/data"
attempt=0
while :; do
    attempt=$((attempt + 1))
    rm -rf "$S"
    mkdir -p "$S"
    # Order matters (header): checkpoint, seal, state (+ next), log.
    for f in audit.checkpoint state.seal state.json state.json.next audit.log; do
        if [ -f "$DATA/$f" ]; then cp -p "$DATA/$f" "$S/$f" 2>/dev/null || true; fi
    done
    set +e
    SUMMARY=$("${CHECK[@]}" snapshot "$S" 2> "$STAGE/snapshot.err")
    rc=$?
    set -e
    [ "$rc" -eq 0 ] && break
    [ "$rc" -eq 3 ] || die "the data folder cannot be backed up as it is: $(cat "$STAGE/snapshot.err")"
    [ "$attempt" -lt "$RETRIES" ] || die "no consistent copy after $attempt attempts (the server is busy): $(cat "$STAGE/snapshot.err")"
    sleep 1
done
# A copy taken between the seal and the state's move into place holds state.json.next as the
# sealed state: do the server's own roll-forward in the copy (integrity.rs), so the backup
# always holds the sealed state as state.json and never a state.json.next.
if [ -f "$S/state.json.next" ]; then
    if printf '%s' "$SUMMARY" | grep -q '"rolls_forward": true'; then
        mv "$S/state.json.next" "$S/state.json"
    else
        rm -f "$S/state.json.next"   # not sealed: the server discards it too
    fi
    SUMMARY=$("${CHECK[@]}" snapshot "$S") || die "the copy is not consistent after the roll-forward"
fi
say "consistent snapshot after $attempt attempt(s)"

# 2. Objects (immutable, content-addressed; copied after the state that names them).
if [ -d "$CAS/objects" ]; then
    cp -pR "$CAS/objects" "$S/objects"
    find "$S/objects" -name '.*.tmp' -type f -delete
fi
OBJECTS=$("${CHECK[@]}" objects "$S") || die "object check failed (see above)"

# Configuration and keys.
mkdir -p "$STAGE/etc/keys"
cp -p "$CONFIG" "$STAGE/etc/server.json"
cp -p "$KEY" "$STAGE/etc/keys/server.key"
cp -p "$PUB" "$STAGE/etc/keys/server.pub"
chmod 0600 "$STAGE/etc/keys/server.key"

# 3. Audit chain, checkpoint signature and the sealed head, with the backed-up public key.
SEQ=$(printf '%s' "$SUMMARY" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["audit_seq"])')
HASH=$(printf '%s' "$SUMMARY" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["audit_entry_hash"])')
"$BIN/logicproof" audit verify "$S/audit.log" --checkpoint "$S/audit.checkpoint" \
    --pubkey "$STAGE/etc/keys/server.pub" --expect-head "$SEQ:$HASH" > "$STAGE/audit-verify.txt" \
    || die "audit verify FAILED: $(grep -v '^ *ok' "$STAGE/audit-verify.txt" | head -n 20)"

# 4. Start check on a scratch copy.
start_check() { # <data copy> <key> <log file>
    local data="$1" key="$2" logf="$3" cfg i
    SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/lp-backup-check.XXXXXX")
    cp -pR "$data" "$SCRATCH/data"
    mkdir -p "$SCRATCH/inputs" "$SCRATCH/web"
    cp -p "$key" "$SCRATCH/server.key"
    cp -p "${key%.key}.pub" "$SCRATCH/server.pub"
    cfg="$SCRATCH/server.json"
    "${CHECK[@]}" scratch-config "$CONFIG" "$cfg" "$SCRATCH/data" "$SCRATCH/server.key" "$SCRATCH/inputs" "$SCRATCH/web"
    # Every object the state names: read through lp-cas (zstd decoded, SHA-256 checked), plus
    # the audit chain, checkpoints and seal (ADR-0044 `verify-store`).
    if ! "$BIN/lp-server" verify-store --config "$cfg" >> "$logf" 2>&1; then
        rm -rf "$SCRATCH"; SCRATCH=""
        return 1
    fi
    "$BIN/lp-server" serve --config "$cfg" 2> "$logf" &
    SPID=$!
    for i in $(seq 1 600); do
        if grep -q "listening on" "$logf"; then break; fi
        if ! kill -0 "$SPID" 2>/dev/null; then
            wait "$SPID" || true
            SPID=""
            return 1
        fi
        sleep 0.1
    done
    kill -TERM "$SPID" 2>/dev/null || true
    wait "$SPID" 2>/dev/null || true
    SPID=""
    rm -rf "$SCRATCH"
    SCRATCH=""
    grep -q "listening on" "$logf"
}
if [ "$START_CHECK" -eq 1 ]; then
    [ -x "$BIN/lp-server" ] || die "$BIN/lp-server not found (--bin), or use --no-start-check"
    start_check "$S" "$STAGE/etc/keys/server.key" "$STAGE/start-check.log" \
        || die "start check FAILED: lp-server refused the copied data folder: $(grep -v '^$' "$STAGE/start-check.log" | tail -n 5)"
    say "start check passed (lp-server accepted the copy: seal, state, audit log, checkpoint)"
else
    say "start check skipped (--no-start-check)"
fi

# Manifest and archive.
CREATED=$(date -u +%Y-%m-%dT%H:%M:%SZ)
rm -f "$STAGE/snapshot.err"
mkdir -p "$STAGE/checks"
mv "$STAGE/audit-verify.txt" "$STAGE/checks/"
[ ! -f "$STAGE/start-check.log" ] || mv "$STAGE/start-check.log" "$STAGE/checks/"
"${CHECK[@]}" manifest "$STAGE" "{\"snapshot\": $SUMMARY, \"objects\": $OBJECTS}" \
    "$("$BIN/logicproof" --version)" "$CREATED"
NAME="logicproof-backup-$(date -u -d "$CREATED" +%Y%m%dT%H%M%SZ)-seq$SEQ"
TAR="$DEST/$NAME.tar.gz"
tar --sort=name --owner=0 --group=0 --numeric-owner -C "$STAGE" \
    --transform "s|^\./|$NAME/|" -czf "$TAR.tmp" ./MANIFEST.json ./data ./etc ./checks
chmod 0600 "$TAR.tmp"
mv "$TAR.tmp" "$TAR"
(cd "$DEST" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")
chmod 0600 "$TAR.sha256"

# Retention: keep the newest --keep archives (0 = keep all).
if [ "$KEEP" -gt 0 ]; then
    ls -1 "$DEST"/logicproof-backup-*.tar.gz 2>/dev/null | sort -r | tail -n +"$((KEEP + 1))" \
        | while IFS= read -r old; do rm -f "$old" "$old.sha256"; done
fi
say "OK $TAR ($(du -h "$TAR" | cut -f1)); head seq $SEQ entry_hash $HASH; sha256 $(cut -d' ' -f1 "$TAR.sha256")"
