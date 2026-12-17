#!/usr/bin/env bash
# Backup/restore test (PRD FR-084, NFR-042; deploy/backup/README.md).
#
# Like fresh-install-test.sh: empty install roots (install.sh --prefix), an empty environment
# (env -i) and a network namespace with only loopback. Uses only the bundle archive, its
# public key and the SYNTHETIC press fixture.
#
#   host A: install, 3 accounts, server running, smoke journey (analysis, approval, signed
#           record); lp-backup.sh WHILE sign-ins keep writing audit entries (consistency
#           under load); stop.
#   host B: a second, empty install root with its own new key ("new host"); lp-restore.sh;
#           start lp-server with every start-up rule and the analyzer sandbox required; then:
#           the record downloaded from B is byte-identical to A's and passes `logicproof
#           verify`; `logicproof audit verify` with checkpoint and A's public key passes; B's
#           log holds A's head at backup time; every object of the backup is on B.
#   layout: LP_BACKUP_TEST_LAYOUT=cas (default) gives both hosts an object store outside the
#           data folder (`store.cas_dir`, ADR-0051): the backup reads the objects there and the
#           restore puts them into B's; =plain keeps the objects in the data folders.
#   negative: a damaged archive (one byte), a backup whose state.json was edited (manifest
#           and checksum recomputed, so only the seal check can notice), and one whose seal
#           signature was altered (structurally fine, only the start check can notice) are
#           all refused, and B's data folder is unchanged by each refusal.
#
# Usage: deploy/backup/backup-restore-test.sh [<bundle.tar.gz> [<public key>]]
#        (defaults: the newest dist/logicproof-*.tar.gz and dist/TEST-KEY.pub)
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
TAR="${1:-$(ls -t "$ROOT"/dist/logicproof-[0-9]*.tar.gz 2>/dev/null | head -n 1)}"
PUB="${2:-$ROOT/dist/TEST-KEY.pub}"
[ -f "$TAR" ] || { echo "backup-restore-test: no bundle (run 'just bundle' first)" >&2; exit 2; }
[ -f "$PUB" ] || { echo "backup-restore-test: public key $PUB missing" >&2; exit 2; }
PY=$(command -v python3)
WORK=$(mktemp -d "${TMPDIR:-/tmp}/lp-backup-test.XXXXXX")
KEEP="${LP_BACKUP_TEST_KEEP:-0}"
LAYOUT="${LP_BACKUP_TEST_LAYOUT:-cas}"
case "$LAYOUT" in cas|plain) ;; *) echo "backup-restore-test: LP_BACKUP_TEST_LAYOUT is cas or plain" >&2; exit 2 ;; esac
cleanup() { [ "$KEEP" = 1 ] || rm -rf "$WORK"; }
trap cleanup EXIT

mkdir -p "$WORK/fixture" "$WORK/home"
"$ROOT/deploy/bundle/make-fixture.sh" "$WORK/fixture/press"
cp "$TAR" "$PUB" "$ROOT/deploy/bundle/smoke.py" "$WORK/"

INNER="$WORK/inner.sh"
cat > "$INNER" <<'INNER_EOF'
set -euo pipefail
W="$1"; TARNAME="$2"; PUBNAME="$3"; PY="$4"; LAYOUT="$5"
cd "$W"
say() { echo "backup-test: $*"; }
"$PY" -I -c '
import fcntl, socket, struct
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
ifr = struct.pack("16sH", b"lo", 0)
flags = struct.unpack("16sH", fcntl.ioctl(s, 0x8913, ifr))[1]
fcntl.ioctl(s, 0x8914, struct.pack("16sH", b"lo", flags | 1))
'
tar -xzf "$TARNAME"
B="$W/${TARNAME%.tar.gz}"
"$B/bin/logicproof" verify-bundle --pubkey "$W/$PUBNAME" "$B" > /dev/null
PW="backup restore test passphrase 42"

install_host() { # <prefix> <port>
    "$B/install.sh" --prefix "$1" --no-systemd --user "$(id -un)" > "$1.install.txt"
    local cas=""
    if [ "$LAYOUT" = cas ]; then cas="$1/var/lib/logicproof/cas"; mkdir -p "$cas"; chmod 0700 "$cas"; fi
    "$PY" -I -c '
import json, sys
p, port, cas = sys.argv[1], sys.argv[2], sys.argv[3]
c = json.load(open(p))
c["bind"] = "127.0.0.1:" + port
if cas:
    c.setdefault("store", {"kind": "file"})["cas_dir"] = cas
json.dump(c, open(p, "w"), indent=2)
' "$1/etc/logicproof/server.json" "$2" "$cas"
}
objects_of() { # <prefix>: the folder holding objects/
    if [ "$LAYOUT" = cas ]; then echo "$1/var/lib/logicproof/cas"; else echo "$1/var/lib/logicproof/data"; fi
}
start_server() { # <prefix> <log>
    : > "$2"   # exists before the first poll
    "$1/opt/logicproof/current/bin/lp-server" serve --config "$1/etc/logicproof/server.json" 2> "$2" &
    SPID=$!
    for _ in $(seq 1 300); do
        grep -q "listening on" "$2" && return 0
        kill -0 "$SPID" 2>/dev/null || { cat "$2" >&2; return 1; }
        sleep 0.1
    done
    return 1
}
stop_server() { kill -INT "$SPID"; wait "$SPID" || true; SPID=""; }
SPID=""
trap '[ -z "$SPID" ] || kill "$SPID" 2>/dev/null || true' EXIT

# ---- host A
A="$W/hostA"; PA=$(( 20000 + RANDOM % 10000 ))
install_host "$A" "$PA"
cp -R "$W/fixture/press" "$A/srv/logicproof/inputs/press"
CA="$A/etc/logicproof/server.json"; BA="$A/opt/logicproof/current/bin"
for u in "admin --display-name Admin --admin" "alice --display-name Alice" "bob --display-name Bob"; do
    # shellcheck disable=SC2086
    printf '%s\n' "$PW" | "$BA/lp-server" user-add --config "$CA" --username $u > /dev/null
done
start_server "$A" "$W/serverA.log"
mkdir -p "$W/outA"
"$PY" -I "$W/smoke.py" --base "http://127.0.0.1:$PA" --password "$PW" --out "$W/outA" > "$W/smokeA.txt"
say "host A: smoke journey done (analysis, approval, record)"

# Audited actions during the backup: the admin creates projects in a loop; each one appends
# an audit entry and saves the sealed state, so the copy races real writes.
"$PY" -I - "$PA" "$PW" "$W" > "$W/load.txt" 2>&1 <<'PYEOF' &
import sys, time
sys.path.insert(0, sys.argv[3])
from smoke import Client
c = Client(f"http://127.0.0.1:{sys.argv[1]}")
c.login("admin", sys.argv[2])
n, end = 0, time.time() + 6
while time.time() < end:
    st, _ = c.call("POST", "/api/v1/projects", {"name": f"Load project {n}"})
    if st not in (200, 201):
        print("project create failed:", st); break
    n += 1
print("projects created during the backup:", n)
PYEOF
LOAD=$!
sleep 0.5
mkdir -p "$W/backups"
"$A/opt/logicproof/current/backup/lp-backup.sh" --dest "$W/backups" --config "$CA" --bin "$BA" > "$W/backup.txt"
wait "$LOAD"
cat "$W/backup.txt" "$W/load.txt" | sed 's/^/backup-test: A: /'
ARCH=$(ls "$W"/backups/logicproof-backup-*.tar.gz | head -n 1)
HEAD=$(sed -n 's/.*head seq \([0-9]*\) entry_hash \([0-9a-f]*\).*/\1:\2/p' "$W/backup.txt")
[ -n "$HEAD" ] || { echo "backup-test: no head line" >&2; exit 1; }
[ "$(stat -c %a "$ARCH")" = 600 ] || { echo "backup-test: archive is not 0600" >&2; exit 1; }
stop_server
say "host A stopped; backup head $HEAD"

# ---- host B: a new install root with its own new key
H="$W/hostB"; PB=$(( 30000 + RANDOM % 10000 ))
install_host "$H" "$PB"
CB="$H/etc/logicproof/server.json"; BB="$H/opt/logicproof/current/bin"; RB="$H/opt/logicproof/current/backup"
DB="$H/var/lib/logicproof/data"
OA=$(objects_of "$A"); OB=$(objects_of "$H")
cmp -s "$A/etc/logicproof/keys/server.pub" "$H/etc/logicproof/keys/server.pub" \
    && { echo "backup-test: host B has host A's key before the restore" >&2; exit 1; }

# Negative cases first, each against the same host B.
snap() { find "$H/var/lib/logicproof" "$H/etc/logicproof" -type f -exec sha256sum {} + 2>/dev/null | sort; }
BEFORE=$(snap)
neg() { # <name> <archive> <expected text>
    if "$RB/lp-restore.sh" --archive "$2" --config "$CB" --bin "$BB" --yes --ignore-running > "$W/neg-$1.txt" 2>&1; then
        echo "backup-test: NEGATIVE $1: the restore was NOT refused" >&2; cat "$W/neg-$1.txt" >&2; exit 1
    fi
    grep -q "$3" "$W/neg-$1.txt" || { echo "backup-test: NEGATIVE $1: unexpected message" >&2; cat "$W/neg-$1.txt" >&2; exit 1; }
    [ "$(snap)" = "$BEFORE" ] || { echo "backup-test: NEGATIVE $1: host B changed" >&2; exit 1; }
    say "negative $1: refused: $(grep -E 'lp-restore: .*(FAIL|not consistent|does not match)' "$W/neg-$1.txt" | head -n 1 | cut -c1-160)"
}
repack() { # <name> <python edit of the extracted top folder> -> prints archive path
    local d="$W/rp-$1" top name
    mkdir -p "$d/x"
    tar -xzf "$ARCH" -C "$d/x"
    top=$(ls "$d/x"); name="$top.tar.gz"
    "$PY" -I -c "$2" "$d/x/$top"
    "$PY" -I -c '
import hashlib, json, pathlib, sys
t = pathlib.Path(sys.argv[1]); m = json.loads((t / "MANIFEST.json").read_text())
m["files"] = {k: hashlib.sha256((t / k).read_bytes()).hexdigest() for k in m["files"]}
(t / "MANIFEST.json").write_text(json.dumps(m, indent=2, sort_keys=True) + "\n")
' "$d/x/$top"
    tar -C "$d/x" -czf "$d/$name" "$top"
    (cd "$d" && sha256sum "$name" > "$name.sha256")
    echo "$d/$name"
}
mkdir -p "$W/damaged"
cp "$ARCH" "$ARCH.sha256" "$W/damaged/"
DA="$W/damaged/$(basename "$ARCH")"
"$PY" -I -c 'import sys; p=sys.argv[1]; b=bytearray(open(p,"rb").read()); b[len(b)//2]^=1; open(p,"wb").write(b)' "$DA"
neg damaged "$DA" "does not match"
EDIT_STATE='
import pathlib, sys
p = pathlib.Path(sys.argv[1]) / "data" / "state.json"
p.write_bytes(p.read_bytes().replace(b"Alice", b"Mallory", 1))
'
neg edited-state "$(repack state "$EDIT_STATE")" "not consistent"
# Only the signature bytes change; the envelope stays byte-for-byte the same otherwise.
EDIT_SIG='
import base64, json, pathlib, sys
p = pathlib.Path(sys.argv[1]) / "data" / "state.seal"
b = p.read_bytes()
old = json.loads(b)["signatures"][0]["sig"]
s = bytearray(base64.b64decode(old)); s[0] ^= 1
new = base64.b64encode(bytes(s)).decode()
assert len(new) == len(old) and b.count(old.encode()) == 1
p.write_bytes(b.replace(old.encode(), new.encode()))
'
neg forged-seal "$(repack seal "$EDIT_SIG")" "verify-store FAILED"

# The real restore.
"$RB/lp-restore.sh" --archive "$ARCH" --config "$CB" --bin "$BB" --yes --ignore-running > "$W/restore.txt"
sed 's/^/backup-test: B: /' "$W/restore.txt"
cmp -s "$A/etc/logicproof/keys/server.pub" "$H/etc/logicproof/keys/server.pub" \
    || { echo "backup-test: host B does not have host A's key after the restore" >&2; exit 1; }
start_server "$H" "$W/serverB.log"
grep -q "analyzer sandbox enforced" "$W/serverB.log" || { echo "backup-test: sandbox not enforced on B" >&2; exit 1; }
say "host B: lp-server started on the restored data (every start-up rule, sandbox required)"
"$PY" -I - "$PB" "$PW" "$W/outB" <<'PYEOF'
import json, pathlib, sys, urllib.error, urllib.request, http.cookiejar
port, pw, out = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3])
out.mkdir()
jar = http.cookiejar.CookieJar()
op = urllib.request.build_opener(urllib.request.HTTPCookieProcessor(jar), urllib.request.ProxyHandler({}))
def call(path, body=None):
    req = urllib.request.Request(f"http://127.0.0.1:{port}{path}", method="POST" if body else "GET",
        data=json.dumps(body).encode() if body else None, headers={"Content-Type": "application/json"})
    with op.open(req, timeout=30) as r:
        return r.read()
call("/api/v1/session", {"username": "bob", "password": pw})
projects = json.loads(call("/api/v1/projects"))
projects = projects.get("projects", projects) if isinstance(projects, dict) else projects
found = []
for p in projects:
    try:
        detail = json.loads(call(f"/api/v1/projects/{p['id']}"))
    except urllib.error.HTTPError:
        continue  # a load-test project bob is not a member of
    found += [(p["id"], x["id"]) for x in detail.get("analyses", [])]
assert len(found) == 1, f"expected the one analysis of the smoke journey, found {found}"
pid, aid = found[0]
(out / "record.json").write_bytes(call(f"/api/v1/projects/{pid}/analyses/{aid}/record"))
print(f"backup-test: B: signed in as bob (password from the backup), project {pid}, analysis {aid}, record downloaded")
PYEOF
cmp "$W/outA/record.json" "$W/outB/record.json"
say "record from B is byte-identical to the record from A"
IN="$H/srv/logicproof/inputs/press"
cp -R "$W/fixture/press" "$IN"
"$BB/logicproof" verify --pubkey "$W/outA/server.pub" --old "$IN/old" --new "$IN/new" \
    --register "$IN/register.json" --hints "$IN/hints.json" "$W/outB/record.json" > "$W/verifyB.txt"
grep -E "^Result" "$W/verifyB.txt" | sed 's/^/backup-test: B: record verify: /'
stop_server
"$BB/logicproof" audit verify "$DB/audit.log" --checkpoint "$DB/audit.checkpoint" \
    --pubkey "$W/outA/server.pub" --expect-head "$HEAD" > "$W/auditB.txt"
grep -E "^Result" "$W/auditB.txt" | sed 's/^/backup-test: B: audit verify: /'
missing=0
[ "$(find "$OA/objects" -type f ! -name '.*' | wc -l)" -gt 0 ] || { echo "backup-test: host A stored no objects in $OA" >&2; exit 1; }
for f in $(cd "$OA" && find objects -type f ! -name '.*'); do
    if [ ! -f "$OB/$f" ]; then
        if tar -tzf "$ARCH" | grep -q "/data/$f\$"; then missing=$((missing + 1)); fi
    fi
done
[ "$missing" -eq 0 ] || { echo "backup-test: $missing backed-up objects missing on B" >&2; exit 1; }
say "every backed-up object is on B in $OB/objects ($(find "$OB/objects" -type f ! -name '.*' | wc -l) objects; layout $LAYOUT)"
say "PASSED"
INNER_EOF

if [ "$(id -u)" -eq 0 ]; then NS=(unshare --net); else NS=(unshare --user --map-root-user --net); fi
START=$(date +%s)
env -i PATH=/usr/sbin:/usr/bin:/sbin:/bin HOME="$WORK/home" LANG=C.UTF-8 \
    "${NS[@]}" bash "$INNER" "$WORK" "$(basename "$TAR")" "$(basename "$PUB")" "$PY" "$LAYOUT"
echo "backup-test: wall time $(( $(date +%s) - START )) s"
