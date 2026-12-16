#!/usr/bin/env bash
# Fresh-install test (M8 gate: "fresh install < 30 min on a clean machine").
#
# Approximation of a clean machine, without downloading anything:
#   - a new, empty install root (temporary folder) used as install.sh --prefix;
#   - an empty environment (env -i: no PATH entries for cargo, node or the repo; HOME empty);
#   - a new network namespace with only the loopback interface (unshare --net), so any
#     attempt to reach the network fails;
#   - only the bundle archive, its public key and the press test fixture are used; nothing
#     from the build tree (no target/, no node_modules/).
# It does NOT reproduce a different distribution, a fresh kernel or systemd as PID 1 (the
# unit is installed and checked with systemd-analyze, not started).
#
# Steps, timed: unpack, verify-bundle, install (twice: idempotence), add 3 accounts, start
# lp-server, smoke journey (smoke.py: login, project, analysis job, approval by a second user,
# record download), `logicproof verify` of the record with the server key and the inputs,
# `logicproof audit verify`, stop, uninstall (data kept).
#
# Usage: deploy/bundle/fresh-install-test.sh [<bundle.tar.gz> [<public key>]]
#        (defaults: the newest dist/logicproof-*.tar.gz and dist/TEST-KEY.pub)
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TAR="${1:-$(ls -t "$ROOT"/dist/logicproof-*.tar.gz 2>/dev/null | head -n 1)}"
PUB="${2:-$ROOT/dist/TEST-KEY.pub}"
[ -f "$TAR" ] || { echo "fresh-install-test: no bundle (run 'just bundle' first)" >&2; exit 2; }
[ -f "$PUB" ] || { echo "fresh-install-test: public key $PUB missing" >&2; exit 2; }
PY=$(command -v python3)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/lp-fresh-install.XXXXXX")
KEEP="${LP_FRESH_KEEP:-0}"
cleanup() { [ "$KEEP" = 1 ] || rm -rf "$WORK"; }
trap cleanup EXIT

# Test inputs prepared outside the timed part (an operator copies exports onto the share).
FIX="$WORK/fixture/press"
mkdir -p "$FIX"
cp -R "$ROOT/crates/lp-safety/tests/projects/press" "$FIX/old"
cp -R "$ROOT/crates/lp-safety/tests/projects/press" "$FIX/new"
sed -i 's/"SafeData".out := #Enable AND "SafeData".release;/"SafeData".out := #Enable OR "SafeData".release;/' \
    "$FIX/new/safety/SafetyMain.s7dcl"
if cmp -s "$FIX/old/safety/SafetyMain.s7dcl" "$FIX/new/safety/SafetyMain.s7dcl"; then
    echo "fresh-install-test: the fixture edit did not apply" >&2; exit 1
fi
cp "$ROOT/crates/lp-safety/tests/data/press-register.json" "$FIX/register.json"
cp "$ROOT/crates/lp-safety/tests/data/press-hints.json" "$FIX/hints.json"
cp "$TAR" "$PUB" "$ROOT/deploy/bundle/smoke.py" "$WORK/"
mkdir -p "$WORK/home"

INNER="$WORK/inner.sh"
cat > "$INNER" <<'INNER_EOF'
set -euo pipefail
W="$1"; TARNAME="$2"; PUBNAME="$3"; PY="$4"
cd "$W"
T0=$(date +%s.%N)
lap() { awk -v n="$1" -v a="$T0" -v b="$(date +%s.%N)" 'BEGIN { printf "fresh-install: %-40s %8.2f s\n", n, b - a }'; }
# Loopback up inside the new network namespace (no other interface exists).
"$PY" -I -c '
import fcntl, socket, struct
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
ifr = struct.pack("16sH", b"lo", 0)
flags = struct.unpack("16sH", fcntl.ioctl(s, 0x8913, ifr))[1]
fcntl.ioctl(s, 0x8914, struct.pack("16sH", b"lo", flags | 1))
'
if "$PY" -I -c 'import socket; socket.create_connection(("1.1.1.1", 443), timeout=3)' 2>/dev/null; then
    echo "fresh-install: the test namespace can reach the network; aborting" >&2; exit 1
fi
lap "network namespace (no route out)"
tar -xzf "$TARNAME"
B="$W/${TARNAME%.tar.gz}"
lap "unpacked"
"$B/bin/logicproof" verify-bundle --pubkey "$W/$PUBNAME" "$B" > "$W/verify-bundle.txt"
lap "verify-bundle (signature + files)"
P="$W/root"
"$B/install.sh" --prefix "$P" --no-systemd --user "$(id -un)" > "$W/install-1.txt"
lap "install.sh"
"$B/install.sh" --prefix "$P" --no-systemd --user "$(id -un)" > "$W/install-2.txt"
grep -q "already holds this bundle" "$W/install-2.txt"
grep -q "kept existing $P/etc/logicproof/server.json" "$W/install-2.txt"
grep -q "kept existing signing key" "$W/install-2.txt"
lap "install.sh again (idempotent)"
# Unit with the prefix paths, checked statically (no systemd as PID 1 here).
mkdir -p "$W/unit"
sed -e "s|/opt/logicproof|$P/opt/logicproof|g" -e "s|/etc/logicproof|$P/etc/logicproof|g" \
    -e "s|/var/lib/logicproof|$P/var/lib/logicproof|g" "$B/systemd/logicproof.service" > "$W/unit/logicproof.service"
if command -v systemd-analyze >/dev/null 2>&1; then
    systemd-analyze security --offline=true "$W/unit/logicproof.service" 2>/dev/null | tail -n 1 > "$W/unit-security.txt" || true
fi
CFG="$P/etc/logicproof/server.json"
PORT=$(( 20000 + RANDOM % 20000 ))
"$PY" -I -c '
import json, sys
p, port = sys.argv[1], sys.argv[2]
c = json.load(open(p))
assert c["bind"].startswith("127.0.0.1:") and c["analyzer"]["sandbox"] == "required"
c["bind"] = "127.0.0.1:" + port
json.dump(c, open(p, "w"), indent=2)
' "$CFG" "$PORT"
cp -R "$W/fixture/press" "$P/srv/logicproof/inputs/press"
lap "configured port, copied inputs"
PW="fresh install test passphrase 42"
SRVBIN="$P/opt/logicproof/current/bin"
printf '%s\n' "$PW" | "$SRVBIN/lp-server" user-add --config "$CFG" --username admin --display-name "Site admin" --admin >/dev/null
printf '%s\n' "$PW" | "$SRVBIN/lp-server" user-add --config "$CFG" --username alice --display-name "Alice Author" >/dev/null
printf '%s\n' "$PW" | "$SRVBIN/lp-server" user-add --config "$CFG" --username bob --display-name "Bob Approver" >/dev/null
lap "lp-server user-add (admin + 2 users)"
"$SRVBIN/lp-server" serve --config "$CFG" 2> "$W/server.log" &
SPID=$!
mkdir -p "$W/out"
"$PY" -I "$W/smoke.py" --base "http://127.0.0.1:$PORT" --password "$PW" --out "$W/out"
lap "server started + smoke journey"
DATA="$P/var/lib/logicproof/data"
IN="$P/srv/logicproof/inputs/press"
"$SRVBIN/logicproof" verify --pubkey "$W/out/server.pub" --old "$IN/old" --new "$IN/new" \
    --register "$IN/register.json" --hints "$IN/hints.json" "$W/out/record.json" > "$W/verify-record.txt"
"$SRVBIN/logicproof" audit verify "$DATA/audit.log" > "$W/audit-verify.txt"
lap "logicproof verify (record) + audit verify"
kill -INT "$SPID"
wait "$SPID" || true
grep -q "analyzer sandbox enforced" "$W/server.log"
lap "server stopped"
"$B/uninstall.sh" --prefix "$P" > "$W/uninstall.txt"
[ ! -e "$P/opt/logicproof" ] && [ -f "$DATA/audit.log" ] && [ -f "$P/etc/logicproof/keys/server.key" ]
lap "uninstall.sh (data, audit log, key kept)"
INNER_EOF

# Installer link handling (M8 re-check N-06), with a stub bundle: quick, before the timed run.
TMPDIR="$WORK" "$ROOT/deploy/bundle/install-links-test.sh" | sed 's/^/fresh-install: links: /'

echo "fresh-install: bundle $(basename "$TAR") ($(du -h "$TAR" | cut -f1)), work folder $WORK"
START=$(date +%s.%N)
if [ "$(id -u)" -eq 0 ]; then NS=(unshare --net); else NS=(unshare --user --map-root-user --net); fi
env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin HOME="$WORK/home" LANG=C.UTF-8 \
    "${NS[@]}" bash "$INNER" "$WORK" "$(basename "$TAR")" "$(basename "$PUB")" "$PY"
END=$(date +%s.%N)
echo "fresh-install: verify-bundle: $(grep -E "^Result" "$WORK/verify-bundle.txt")"
echo "fresh-install: record verify: $(grep -E "^Result" "$WORK/verify-record.txt")"
echo "fresh-install: audit verify:  $(grep -E "^Result" "$WORK/audit-verify.txt")"
echo "fresh-install: server log:"; grep -E "sandbox|listening" "$WORK/server.log" | head -n 3
[ -f "$WORK/unit-security.txt" ] && echo "fresh-install: unit: $(cat "$WORK/unit-security.txt")"
awk -v a="$START" -v b="$END" 'BEGIN { printf "fresh-install: TOTAL wall time %.1f s (target < 1800 s)\n", b - a }'
