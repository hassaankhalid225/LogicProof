#!/usr/bin/env bash
# Post-install check for a clean test machine (ADR-0030 condition 1; deploy/CLEAN_VM_RUNBOOK.md).
#
# Run as root on a TEST host after the operator steps of deploy/README.md (install.sh, first
# administrator, `systemctl enable --now logicproof`). It checks, and times each check:
#   host facts (distribution, kernel, glibc, systemd, cgroup version, no build tools);
#   the installed copy against the release key (logicproof verify-bundle);
#   the service (enabled, active, user, no_new_privs and seccomp on the server process);
#   the analyzer sandbox (lp-analyzer sandbox-status as the service user, the journal line);
#   the unit's IP filter (a transient unit with the same IPAddress* settings cannot reach this
#   host's own non-loopback address);
#   a smoke journey: three check accounts (server stopped for user-add, then started again),
#   the kit's SYNTHETIC fixture copied to the input share, project, analysis job, submit,
#   approval by a second user, record download;
#   `logicproof verify` of the record with this host's server.pub and the inputs ("first
#   verified record"), `logicproof audit verify` with checkpoint and key, and against the last
#   journal head; `systemd-analyze security logicproof.service`.
#
# It CHANGES the installation: it restarts the service and adds three accounts
# (vmcheck-*-<time>), one project and one analysis. Use a test host, or uninstall with
# --purge afterwards. Makes no network connection beyond loopback and the probe above.
#
# Usage: sudo ./clean-vm-check.sh --test-host --pubkey <release.pub> [--kit <dir>]
#                                 [--config /etc/logicproof/server.json]
#   --kit   folder holding smoke.py and fixture/press/ (default: this script's folder; built
#           by `just clean-vm-kit`)
# Exit 0: no check failed (warnings allowed); 1: a check failed; 2: usage.
set -uo pipefail

KIT=$(cd "$(dirname "$0")" && pwd)
PUBKEY=""
CFG=/etc/logicproof/server.json
ACK=0
while [ $# -gt 0 ]; do
    case "$1" in
        --kit) KIT="${2:?--kit needs a folder}"; shift 2 ;;
        --pubkey) PUBKEY="${2:?--pubkey needs a file}"; shift 2 ;;
        --config) CFG="${2:?--config needs a file}"; shift 2 ;;
        --test-host) ACK=1; shift ;;
        -h|--help) sed -n '2,/^set -uo/p' "$0" | sed '$d; s/^# \{0,1\}//'; exit 0 ;;
        *) echo "clean-vm-check: unknown argument $1" >&2; exit 2 ;;
    esac
done
[ "$(id -u)" -eq 0 ] || { echo "clean-vm-check: run as root" >&2; exit 2; }
[ "$ACK" -eq 1 ] || { echo "clean-vm-check: this adds accounts and an analysis and restarts the service; confirm with --test-host" >&2; exit 2; }
[ -f "$PUBKEY" ] || { echo "clean-vm-check: --pubkey <release public key> is required" >&2; exit 2; }
PUBKEY=$(cd "$(dirname "$PUBKEY")" && pwd)/$(basename "$PUBKEY")
[ -f "$KIT/smoke.py" ] && [ -d "$KIT/fixture/press/old" ] || { echo "clean-vm-check: kit incomplete: $KIT/smoke.py, $KIT/fixture/press/ (just clean-vm-kit)" >&2; exit 2; }
command -v python3 >/dev/null 2>&1 || { echo "clean-vm-check: python3 is required for the smoke journey" >&2; exit 2; }
cd /

BIN=/opt/logicproof/current/bin
TS=$(date -u +%Y%m%d%H%M%S)
WORK=$(mktemp -d /var/tmp/lp-vm-check.XXXXXX)
chmod 0700 "$WORK"
REPORT="$WORK/report.txt"
NPASS=0; NWARN=0; NFAIL=0
T_START=$(date +%s.%N)
T_LAST=$T_START
row() { # status, check, detail
    local now dt
    now=$(date +%s.%N)
    dt=$(awk -v a="$T_LAST" -v b="$now" 'BEGIN { printf "%.2f", b - a }')
    T_LAST=$now
    case "$1" in PASS) NPASS=$((NPASS + 1)) ;; WARN) NWARN=$((NWARN + 1)) ;; FAIL) NFAIL=$((NFAIL + 1)) ;; esac
    printf '%-5s %-26s %7s s  %s\n' "$1" "$2" "$dt" "$3" | tee -a "$REPORT"
}
check() { # check name, detail, command...: PASS on exit 0, FAIL otherwise
    local name=$1 detail=$2; shift 2
    if "$@" > "$WORK/last.txt" 2>&1; then row PASS "$name" "$detail"; return 0; fi
    row FAIL "$name" "$detail (output: $WORK/$name.txt)"; cp "$WORK/last.txt" "$WORK/$name.txt"; return 1
}
cfg() { python3 -I -c 'import json,sys; c=json.load(open(sys.argv[1])); v=c
for k in sys.argv[2].split("."): v=v[k]
print(v)' "$CFG" "$1"; }
echo "clean-vm-check: report $REPORT" | tee "$REPORT"

# --- Host facts ------------------------------------------------------------------------------
OS=$(. /etc/os-release 2>/dev/null && echo "${PRETTY_NAME:-unknown}")
GLIBC=$(getconf GNU_LIBC_VERSION 2>/dev/null || echo "unknown libc")
SYSTEMD=$(systemctl --version 2>/dev/null | head -n 1)
CGROUP=$(stat -fc %T /sys/fs/cgroup 2>/dev/null)
case "$CGROUP" in cgroup2fs) CGROUP="v2 (unified)" ;; tmpfs) CGROUP="v1 or hybrid" ;; esac
VIRT=$(systemd-detect-virt 2>/dev/null || echo none)
row INFO host "$OS; kernel $(uname -r); $GLIBC; $SYSTEMD; cgroup $CGROUP; virtualisation $VIRT"
if [ "$(ps -o comm= -p 1)" = systemd ]; then row PASS "systemd-pid1" "PID 1 is systemd"; else row FAIL "systemd-pid1" "PID 1 is $(ps -o comm= -p 1)"; fi
TOOLS=""
for t in cargo rustc rustup gcc cc clang node pnpm npm; do command -v "$t" >/dev/null 2>&1 && TOOLS="$TOOLS $t"; done
if [ -z "$TOOLS" ]; then row PASS "no-build-tools" "none of cargo, rustc, gcc, cc, node, pnpm on PATH"
else row WARN "no-build-tools" "build tools present:$TOOLS (not a clean machine in the ADR-0030 sense)"; fi

# --- Installed program -----------------------------------------------------------------------
INSTALLED=$(readlink -f /opt/logicproof/current)
check "verify-bundle" "installed copy $INSTALLED against $(basename "$PUBKEY") (self-check: the installed binary checks its own bundle)" \
    "$BIN/logicproof" verify-bundle --pubkey "$PUBKEY" "$INSTALLED" \
    && row INFO "bundle" "$(grep -E '^(bundle|key id)' "$WORK/last.txt" | tr -s ' ' | paste -sd ';' - | sed 's/;/; /g')"

# --- Service ---------------------------------------------------------------------------------
SVC=$(systemctl show -p User --value logicproof.service)
SVC=${SVC:-logicproof}
SVCGROUP=$(id -gn "$SVC" 2>/dev/null || echo "$SVC")
as_svc() { runuser -u "$SVC" -- "$@"; }
UNITWARN=$(journalctl -b -u logicproof.service -o cat 2>/dev/null | grep -E 'logicproof\.service:[0-9]+: ' | sort -u)
if [ -z "$UNITWARN" ]; then row PASS "unit-parse" "systemd reported no ignored or unknown setting in the unit"
else row FAIL "unit-parse" "systemd ignored settings of the unit: $(printf '%s' "$UNITWARN" | paste -sd '|' -)"; fi
check "service-enabled" "systemctl is-enabled" systemctl is-enabled --quiet logicproof.service
check "service-active" "systemctl is-active (user $SVC)" systemctl is-active --quiet logicproof.service
proc_flags() {
    local pid
    pid=$(systemctl show -p MainPID --value logicproof.service)
    [ -n "$pid" ] && [ "$pid" != 0 ] || return 1
    grep -E '^(NoNewPrivs|Seccomp):' "/proc/$pid/status"
    grep -q '^NoNewPrivs:[[:space:]]*1' "/proc/$pid/status" && grep -q '^Seccomp:[[:space:]]*2' "/proc/$pid/status" \
        && [ "$(stat -c %U "/proc/$pid")" = "$SVC" ]
}
check "server-process" "lp-server runs as $SVC with no_new_privs and a seccomp filter (unit)" proc_flags

# --- Analyzer sandbox ------------------------------------------------------------------------
# Core layers (rlimits, no-new-privs, landlock-fs, seccomp) decide "enforced"; landlock-fs is
# "partial" below Landlock ABI 3, landlock-net needs ABI 4 (Linux 6.7), landlock-scope ABI 6
# (Linux 6.12). Anything short of all six enforced is a WARN to record and accept.
if as_svc "$BIN/lp-analyzer" sandbox-status > "$WORK/sandbox-status.json" 2>&1; then
    LAYERS=$(python3 -I -c 'import json,sys; r=json.load(open(sys.argv[1])); print(", ".join("%s=%s" % (l["name"], l["state"]) for l in r["layers"]))' "$WORK/sandbox-status.json" 2>/dev/null)
    ABI=$(grep -o 'Landlock ABI [0-9]*' "$WORK/sandbox-status.json" | head -n 1)
    case "$LAYERS" in
        *=partial*|*=unavailable*|*=failed*) row WARN "sandbox-status" "core layers enforced, others not ($ABI): $LAYERS" ;;
        *) row PASS "sandbox-status" "all layers enforced ($ABI): $LAYERS" ;;
    esac
else
    row FAIL "sandbox-status" "not enforced (exit $?): $(head -c 400 "$WORK/sandbox-status.json")"
fi
INV=$(systemctl show -p InvocationID --value logicproof.service)
SBLINE=$(journalctl -u logicproof.service "_SYSTEMD_INVOCATION_ID=$INV" -o cat 2>/dev/null | grep 'analyzer sandbox' | tail -n 1)
case "$SBLINE" in
    *"analyzer sandbox enforced"*) row PASS "sandbox-journal" "${SBLINE#lp-server: }" ;;
    "") row FAIL "sandbox-journal" "no 'analyzer sandbox' line for the running service in the journal" ;;
    *) row FAIL "sandbox-journal" "${SBLINE#lp-server: }" ;;
esac

# --- Unit IP filter --------------------------------------------------------------------------
PROBE='import errno, socket, sys
s = socket.socket(socket.AF_INET, socket.SOCK_STREAM); s.settimeout(3)
try:
    s.connect((sys.argv[1], 9)); print("connected")
except socket.timeout:
    print("timeout")
except OSError as e:
    print(errno.errorcode.get(e.errno, str(e.errno)))'
ADDR=$(python3 -I -c 'import socket
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
try:
    s.connect(("192.0.2.1", 9)); print(s.getsockname()[0])
except OSError:
    pass' 2>/dev/null)
if [ -z "$ADDR" ] || [ "${ADDR#127.}" != "$ADDR" ]; then
    row WARN "ip-filter" "no non-loopback IPv4 address with a route: IPAddressDeny not probed"
else
    OUTSIDE=$(python3 -I -c "$PROBE" "$ADDR")
    INSIDE=$(systemd-run --quiet --wait --pipe --collect -p IPAddressDeny=any -p IPAddressAllow=localhost \
        python3 -I -c "$PROBE" "$ADDR" 2>&1)
    if [ "$OUTSIDE" != "$INSIDE" ] && { [ "$INSIDE" = EPERM ] || [ "$INSIDE" = timeout ]; }; then
        row PASS "ip-filter" "connect to own address $ADDR:9: '$OUTSIDE' outside, '$INSIDE' under IPAddressDeny=any/IPAddressAllow=localhost"
    else
        row WARN "ip-filter" "connect to $ADDR:9: '$OUTSIDE' outside, '$INSIDE' inside: the unit's IP filter is not shown to work here"
    fi
fi

# --- Smoke journey ---------------------------------------------------------------------------
BIND=$(cfg bind); BIND=${BIND/0.0.0.0/127.0.0.1}
INPUT_ROOT=$(cfg input_root); DATA=$(cfg data_dir); KEY=$(cfg signing_key)
SERVER_PUB="${KEY%.key}.pub"
PW=$(python3 -I -c 'import secrets; print(secrets.token_urlsafe(24))')
A="vmcheck-admin-$TS"; U1="vmcheck-author-$TS"; U2="vmcheck-approver-$TS"
add_users() {
    systemctl stop logicproof.service || return 1
    printf '%s\n' "$PW" | as_svc "$BIN/lp-server" user-add --config "$CFG" --username "$A" --display-name "VM check admin" --admin || return 1
    printf '%s\n' "$PW" | as_svc "$BIN/lp-server" user-add --config "$CFG" --username "$U1" --display-name "VM check author" || return 1
    printf '%s\n' "$PW" | as_svc "$BIN/lp-server" user-add --config "$CFG" --username "$U2" --display-name "VM check approver" || return 1
    systemctl start logicproof.service
}
check "user-add" "stop, lp-server user-add x3 as $SVC, start" add_users
IN="$INPUT_ROOT/lp-vm-check-$TS"
copy_inputs() {
    cp -R "$KIT/fixture/press" "$IN" && chown -R "root:$SVCGROUP" "$IN" \
        && find "$IN" -type d -exec chmod 0750 {} + && find "$IN" -type f -exec chmod 0640 {} +
}
check "inputs" "SYNTHETIC press fixture -> $IN (root:$SVCGROUP, 0750/0640)" copy_inputs
mkdir -p "$WORK/out"
smoke() {
    printf '%s\n' "$PW" | python3 -I "$KIT/smoke.py" --base "http://$BIND" --password - --out "$WORK/out" \
        --admin "$A" --author "$U1" --approver "$U2" --input "lp-vm-check-$TS"
}
if smoke > "$WORK/smoke.txt" 2>&1; then
    row PASS "smoke-journey" "$(grep -o 'verdict counts: .*' "$WORK/smoke.txt")"
else
    row FAIL "smoke-journey" "see $WORK/smoke.txt: $(tail -n 1 "$WORK/smoke.txt")"
fi
verify_record() {
    "$BIN/logicproof" verify --pubkey "$SERVER_PUB" --old "$IN/old" --new "$IN/new" \
        --register "$IN/register.json" --hints "$IN/hints.json" "$WORK/out/record.json"
}
if [ -f "$WORK/out/record.json" ] && verify_record > "$WORK/verify-record.txt" 2>&1; then
    row PASS "record-verify" "$(grep -E '^Result' "$WORK/verify-record.txt") (key $SERVER_PUB)"
    T_RECORD=$(date +%s.%N)
else
    row FAIL "record-verify" "see $WORK/verify-record.txt"
    T_RECORD=""
fi

# --- Audit log -------------------------------------------------------------------------------
check "audit-verify" "audit.log with checkpoint and $SERVER_PUB" \
    as_svc "$BIN/logicproof" audit verify "$DATA/audit.log" --checkpoint "$DATA/audit.checkpoint" --pubkey "$SERVER_PUB"
H=$(journalctl -u logicproof.service -o cat | grep -o 'head seq [0-9]* entry_hash [0-9a-f]*' | tail -n 1 | awk '{print $3":"$5}')
if [ -n "$H" ]; then
    check "audit-journal-head" "against the last journal head ${H%%:*}" \
        as_svc "$BIN/logicproof" audit verify "$DATA/audit.log" --expect-head "$H"
else
    row FAIL "audit-journal-head" "no 'audit checkpoint: head seq' line in the journal"
fi

# --- Unit hardening --------------------------------------------------------------------------
SEC=$(systemd-analyze security logicproof.service 2>/dev/null | grep -o 'Overall exposure level.*')
EXPO=$(printf '%s' "$SEC" | grep -o ': [0-9.]*' | tr -d ': ')
if [ -n "$EXPO" ] && awk -v e="$EXPO" 'BEGIN { exit !(e <= 2.0) }'; then row PASS "systemd-analyze" "$SEC (criterion <= 2.0; README: 1.2)"
else row FAIL "systemd-analyze" "${SEC:-no result} (criterion <= 2.0)"; fi

T_END=$(date +%s.%N)
awk -v a="$T_START" -v b="$T_END" -v r="${T_RECORD:-}" 'BEGIN {
    printf "clean-vm-check: wall time %.1f s", b - a
    if (r != "") printf " (first verified record after %.1f s)", r - a
    printf "\n" }' | tee -a "$REPORT"
echo "clean-vm-check: $NPASS passed, $NWARN warnings, $NFAIL failed; record, outputs and report in $WORK" | tee -a "$REPORT"
[ "$NFAIL" -eq 0 ]
