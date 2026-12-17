#!/usr/bin/env bash
# lp-restore: restores an lp-backup archive onto this host (PRD FR-084; deploy/backup/README.md).
#
# Steps (nothing is deleted; what is replaced is moved aside with a .before-restore-<time>
# suffix):
#   1. checks the archive's .sha256 file and MANIFEST.json (every file's SHA-256);
#   2. checks the staged copy like lp-backup does: snapshot consistency, objects, `logicproof
#      audit verify` (chain, signed checkpoint, sealed head) and a start check: lp-server
#      started on a scratch copy must accept it under every start-up integrity rule;
#   3. refuses while the logicproof service is running (stop it first);
#   4. moves the current data folder and keys aside, puts the backup's data folder and keys in
#      place (owner: the service user, data 0700, server.key 0600); with `store.cas_dir` set
#      (ADR-0051) the objects go to <cas_dir>/objects and the current ones there are moved
#      aside the same way. The current server.json
#      is kept; the backup's is saved next to it as server.json.from-backup for comparison
#      (and installed only when there is none);
#   5. checks the restored folder once more with `logicproof audit verify`, and compares it
#      with the checkpoint copy folder (`audit_checkpoint_copy`) if one is configured: a newer
#      checkpoint there means the restore cut the log, and lp-server will refuse to start
#      until the operator has recorded the restore and moved that checkpoint aside (README).
# The restored data folder keeps its original seal: lp-server starts with every check, no
# `lp-server reseal` needed.
#
# Usage (as root, service stopped; install the same LogicProof version first):
#   lp-restore.sh --archive <file.tar.gz> [--config /etc/logicproof/server.json]
#                 [--bin /opt/logicproof/current/bin] [--user logicproof] [--yes]
#                 [--no-start-check] [--ignore-running]
set -euo pipefail
umask 077

ARCHIVE=""
CONFIG=/etc/logicproof/server.json
BIN=/opt/logicproof/current/bin
SVC_USER=""
YES=0
START_CHECK=1
IGNORE_RUNNING=0
while [ $# -gt 0 ]; do
    case "$1" in
        --archive) ARCHIVE="${2:?--archive needs a file}"; shift 2 ;;
        --config) CONFIG="${2:?--config needs a file}"; shift 2 ;;
        --bin) BIN="${2:?--bin needs a folder}"; shift 2 ;;
        --user) SVC_USER="${2:?--user needs a name}"; shift 2 ;;
        --yes) YES=1; shift ;;
        --no-start-check) START_CHECK=0; shift ;;
        --ignore-running) IGNORE_RUNNING=1; shift ;;
        -h|--help) sed -n '2,29p' "$0"; exit 0 ;;
        *) echo "lp-restore: unknown argument $1" >&2; exit 2 ;;
    esac
done
die() { echo "lp-restore: $*" >&2; exit 1; }
say() { echo "lp-restore: $*"; }
[ -n "$ARCHIVE" ] || { echo "lp-restore: --archive is required" >&2; exit 2; }
HERE=$(cd "$(dirname "$0")" && pwd)
CHECK=(python3 -I "$HERE/backup-check.py")
command -v python3 >/dev/null || die "python3 is needed (RHEL 9: dnf install python3)"
[ -f "$ARCHIVE" ] || die "archive $ARCHIVE not found"
[ -f "$CONFIG" ] || die "configuration $CONFIG not found (install the same LogicProof version first)"
[ -x "$BIN/logicproof" ] || die "$BIN/logicproof not found (--bin)"

# 1. Archive integrity.
SUM="$ARCHIVE.sha256"
[ -f "$SUM" ] || die "$SUM not found (the archive's checksum file)"
want=$(cut -d' ' -f1 "$SUM")
have=$(sha256sum "$ARCHIVE" | cut -d' ' -f1)
[ "$want" = "$have" ] || die "archive SHA-256 $have does not match $SUM ($want): damaged or changed"
say "archive SHA-256 ok"

KIND=$("${CHECK[@]}" config "$CONFIG" store.kind)
[ "$KIND" = file ] || die "store.kind is $KIND: this script restores the file store only. A PostgreSQL store is restored with the database's own tools together with the object store folder (docs/user-guide/postgresql-store.md, Backup)"
DATA=$("${CHECK[@]}" config "$CONFIG" data_dir)
KEY=$("${CHECK[@]}" config "$CONFIG" signing_key)
CAS=$("${CHECK[@]}" config "$CONFIG" store.cas_dir)
CPCOPY=$("${CHECK[@]}" config "$CONFIG" audit_checkpoint_copy)
ETC=$(dirname "$CONFIG")
PUB="${KEY%.key}.pub"
PARENT=$(dirname "$DATA")
[ -d "$PARENT" ] || die "$PARENT not found (install LogicProof first)"
if [ -z "$SVC_USER" ]; then
    if [ -d "$DATA" ]; then SVC_USER=$(stat -c %U "$DATA"); else SVC_USER=logicproof; fi
fi
id "$SVC_USER" >/dev/null 2>&1 || die "service user $SVC_USER does not exist"

STAGE=$(mktemp -d "$PARENT/.lp-restore.XXXXXX")
SCRATCH=""
SPID=""
cleanup() {
    [ -z "$SPID" ] || kill "$SPID" 2>/dev/null || true
    rm -rf "$STAGE"
    [ -z "$SCRATCH" ] || rm -rf "$SCRATCH"
}
trap cleanup EXIT
# Only plain files and folders, below one top folder (no links, no absolute paths, no ..).
if tar -tvzf "$ARCHIVE" | awk '{print substr($1,1,1)}' | grep -qv '^[-d]$'; then
    die "the archive holds links or special files; refused"
fi
if tar -tzf "$ARCHIVE" | grep -Eq '(^/|(^|/)\.\.(/|$))'; then
    die "the archive holds absolute or .. paths; refused"
fi
tar -xzf "$ARCHIVE" -C "$STAGE" --no-same-owner --no-same-permissions
TOP=$(find "$STAGE" -mindepth 1 -maxdepth 1 -type d | head -n 1)
[ -n "$TOP" ] && [ -f "$TOP/MANIFEST.json" ] || die "not an lp-backup archive (no MANIFEST.json)"
"${CHECK[@]}" check-manifest "$TOP" || die "MANIFEST.json check FAILED"
say "manifest ok ($(python3 -I -c 'import json,sys; m=json.load(open(sys.argv[1])); print(len(m["files"]), "files, created", m["created_utc"], "by", m["tool"])' "$TOP/MANIFEST.json"))"

# 2. The staged copy, checked like a backup.
S="$TOP/data"
SUMMARY=$("${CHECK[@]}" snapshot "$S") || die "the backed-up data folder is not consistent"
"${CHECK[@]}" objects "$S" > /dev/null || die "object check FAILED"
SEQ=$(printf '%s' "$SUMMARY" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["audit_seq"])')
HASH=$(printf '%s' "$SUMMARY" | python3 -I -c 'import json,sys; print(json.load(sys.stdin)["audit_entry_hash"])')
"$BIN/logicproof" audit verify "$S/audit.log" --checkpoint "$S/audit.checkpoint" \
    --pubkey "$TOP/etc/keys/server.pub" --expect-head "$SEQ:$HASH" > "$STAGE/audit-verify.txt" \
    || die "audit verify of the backup FAILED: $(grep -v '^ *ok' "$STAGE/audit-verify.txt" | head -n 20)"
say "backup checked: audit head seq $SEQ entry_hash $HASH"
if [ "$START_CHECK" -eq 1 ]; then
    [ -x "$BIN/lp-server" ] || die "$BIN/lp-server not found (--bin), or use --no-start-check"
    SCRATCH=$(mktemp -d "${TMPDIR:-/tmp}/lp-restore-check.XXXXXX")
    cp -pR "$S" "$SCRATCH/data"
    mkdir -p "$SCRATCH/inputs" "$SCRATCH/web"
    cp -p "$TOP/etc/keys/server.key" "$TOP/etc/keys/server.pub" "$SCRATCH/"
    chmod 0600 "$SCRATCH/server.key"
    "${CHECK[@]}" scratch-config "$CONFIG" "$SCRATCH/server.json" "$SCRATCH/data" "$SCRATCH/server.key" "$SCRATCH/inputs" "$SCRATCH/web"
    # Every object the state names: read through lp-cas (zstd decoded, SHA-256 checked), plus
    # the audit chain, checkpoints and seal (ADR-0044 `verify-store`).
    "$BIN/lp-server" verify-store --config "$SCRATCH/server.json" > "$STAGE/verify-store.log" 2>&1 \
        || die "verify-store FAILED on the backup: $(grep -v '^$' "$STAGE/verify-store.log" | tail -n 5)"
    LOGF="$STAGE/start-check.log"
    : > "$LOGF"   # exists before the first poll
    "$BIN/lp-server" serve --config "$SCRATCH/server.json" 2> "$LOGF" &
    SPID=$!
    for _ in $(seq 1 600); do
        grep -q "listening on" "$LOGF" && break
        kill -0 "$SPID" 2>/dev/null || break
        sleep 0.1
    done
    kill -TERM "$SPID" 2>/dev/null || true
    wait "$SPID" 2>/dev/null || true
    SPID=""
    grep -q "listening on" "$LOGF" \
        || die "start check FAILED: lp-server refused the backed-up data folder: $(grep -v '^$' "$LOGF" | tail -n 5)"
    rm -rf "$SCRATCH"; SCRATCH=""
    say "start check passed (lp-server accepted the backup: seal, state, audit log, checkpoint)"
fi

# 3. The service must be stopped.
if [ "$IGNORE_RUNNING" -eq 0 ] && command -v systemctl >/dev/null 2>&1 \
    && systemctl is-active --quiet logicproof 2>/dev/null; then
    die "the logicproof service is running: sudo systemctl stop logicproof, then run lp-restore again"
fi
if [ "$YES" -ne 1 ]; then
    printf 'lp-restore: replace %s and %s/keys with the backup (current ones are kept aside)? [y/N] ' "$DATA" "$ETC"
    read -r answer
    [ "$answer" = y ] || [ "$answer" = Y ] || die "cancelled"
fi

# 4. Put the backup in place; keep what was there.
TS=$(date -u +%Y%m%dT%H%M%SZ)
refuse_link() { [ ! -L "$1" ] || die "$1 is a symbolic link; refused (inspect it first)"; }
refuse_link "$DATA"; refuse_link "$ETC/keys"; refuse_link "$KEY"; refuse_link "$PUB"
if [ -n "$CAS" ] && [ "$CAS" != "$DATA" ]; then
    refuse_link "$CAS"; refuse_link "$CAS/objects"
fi
if [ -e "$DATA" ]; then mv "$DATA" "$DATA.before-restore-$TS"; say "kept the previous data folder as $DATA.before-restore-$TS"; fi
mkdir -p "$(dirname "$KEY")"
for f in "$KEY" "$PUB"; do
    if [ -e "$f" ]; then mv "$f" "$f.before-restore-$TS"; fi
done
rm -rf "$S/spool"
mv "$S" "$DATA"
if [ -n "$CAS" ] && [ "$CAS" != "$DATA" ]; then
    # ADR-0051: the objects belong in store.cas_dir.
    mkdir -p "$CAS"
    if [ -e "$CAS/objects" ]; then
        mv "$CAS/objects" "$CAS/objects.before-restore-$TS"
        say "kept the previous objects as $CAS/objects.before-restore-$TS"
    fi
    if [ -d "$DATA/objects" ]; then mv "$DATA/objects" "$CAS/objects"; else mkdir -p "$CAS/objects"; fi
    chmod 0700 "$CAS/objects"
    if [ "$(id -u)" -eq 0 ]; then chown -R "$SVC_USER:" "$CAS/objects"; fi
    say "restored the objects into $CAS/objects (store.cas_dir)"
fi
install -m 0600 "$TOP/etc/keys/server.key" "$KEY"
install -m 0644 "$TOP/etc/keys/server.pub" "$PUB"
if [ -f "$CONFIG" ]; then
    install -m 0640 "$TOP/etc/server.json" "$CONFIG.from-backup"
else
    install -m 0640 "$TOP/etc/server.json" "$CONFIG"
fi
chmod 0700 "$DATA"
if [ "$(id -u)" -eq 0 ]; then
    chown -R "$SVC_USER:" "$DATA"
    chown "$SVC_USER:" "$KEY" "$PUB"
fi
say "restored $DATA and $KEY from $(basename "$ARCHIVE")"

# 5. Final checks on the restored folder.
"$BIN/logicproof" audit verify "$DATA/audit.log" --checkpoint "$DATA/audit.checkpoint" \
    --pubkey "$PUB" --expect-head "$SEQ:$HASH" > "$STAGE/audit-verify-restored.txt" \
    || die "audit verify of the restored folder FAILED: $(grep -v '^ *ok' "$STAGE/audit-verify-restored.txt" | head -n 20)"
if [ -n "$CPCOPY" ] && [ -f "$CPCOPY/audit.checkpoint" ]; then
    if "$BIN/logicproof" audit verify "$DATA/audit.log" --checkpoint "$CPCOPY/audit.checkpoint" \
        --pubkey "$PUB" > /dev/null 2>&1; then
        say "the checkpoint copy in $CPCOPY is covered by the restored log"
    else
        say "WARNING: the checkpoint copy $CPCOPY/audit.checkpoint names entries the restored log does not hold"
        say "  (the backup is older than the last checkpoint): lp-server will refuse to start. Record the"
        say "  restore in your change management, move that file aside (keep it), then start the service."
    fi
fi
say "OK: audit head seq $SEQ entry_hash $HASH. Start the service: sudo systemctl start logicproof"
say "Entries written after this backup are not in the restored log (RPO: time since the backup)."
