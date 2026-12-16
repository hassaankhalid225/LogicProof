#!/usr/bin/env bash
# Install test on a stock distribution image with systemd as PID 1 (ADR-0030 condition 1).
#
# Closer to a clean machine than fresh-install-test.sh: another distribution and C library,
# systemd as PID 1, the unit enabled and started with systemctl, the real /opt, /etc, /var
# and /srv paths, the system user created by install.sh. The container gets ONLY the bundle
# archive, its .sha256, the public key and the clean-VM kit (deploy/bundle/clean-vm-kit.sh);
# no repository and no toolchain. The image adds to the stock one only systemd, sudo, python3
# (smoke journey) and curl (the README's health check).
#
# Steps (timed, as an operator types them from deploy/README.md): copy, sha256sum + unpack,
# verify-bundle, install.sh, first administrator, enable --now + health check, then
# clean-vm-check.sh (smoke journey up to the first verified record, audit verify,
# systemd-analyze security, sandbox status). Afterwards (not timed): uninstall.sh keeps data,
# uninstall.sh --purge removes it.
#
# NOT a VM: the kernel is the build host's, the container runs --privileged with the host's
# cgroup tree (systemd needs it), and the host's Landlock/seccomp support applies. The founder
# still repeats this on a real VM (deploy/CLEAN_VM_RUNBOOK.md).
#
# Usage: deploy/bundle/container-install-test.sh <debian12|ubuntu2404|rocky9>
#            [<bundle.tar.gz> [<public key> [<kit.tar.gz>]]]
#   defaults: newest dist/logicproof-*.tar.gz, dist/TEST-KEY.pub, dist/logicproof-clean-vm-kit.tar.gz
# Environment: LP_BASE_IMAGE (override the stock image, e.g. a registry mirror),
#   LP_BUILD_CA (rocky9: CA file trusted only while dnf installs packages into the image, for
#   a TLS-intercepting proxy), LP_KEEP=1 (keep the container).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DISTRO="${1:?usage: container-install-test.sh <debian12|ubuntu2404|rocky9> [bundle] [pubkey] [kit]}"
TAR="${2:-$(ls -t "$ROOT"/dist/logicproof-[0-9]*.tar.gz 2>/dev/null | head -n 1)}"
PUB="${3:-$ROOT/dist/TEST-KEY.pub}"
KITTAR="${4:-$ROOT/dist/logicproof-clean-vm-kit.tar.gz}"
for f in "$TAR" "$TAR.sha256" "$PUB" "$KITTAR"; do
    [ -f "$f" ] || { echo "container-install-test: $f missing (just bundle, just clean-vm-kit)" >&2; exit 2; }
done
command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1 \
    || { echo "container-install-test: needs a running Docker daemon" >&2; exit 2; }

case "$DISTRO" in
    debian12)   BASE=docker.io/library/debian:12
                PKG='apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends systemd systemd-sysv dbus sudo python3 curl procps ca-certificates && apt-get clean && rm -rf /var/lib/apt/lists/*'
                CAINST=true; CARM=true ;;  # apt sources are plain HTTP (signed indexes)
    ubuntu2404) BASE=docker.io/library/ubuntu:24.04
                PKG='apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends systemd systemd-sysv dbus sudo python3 curl procps ca-certificates && apt-get clean && rm -rf /var/lib/apt/lists/*'
                CAINST=true; CARM=true ;;  # apt sources are plain HTTP (signed indexes)
    rocky9)     BASE=quay.io/rockylinux/rockylinux:9
                PKG='dnf -y install --setopt=install_weak_deps=False systemd sudo python3 procps-ng shadow-utils && dnf clean all'
                CAINST='cp /tmp/build-ca.crt /etc/pki/ca-trust/source/anchors/build-ca.crt && update-ca-trust'
                CARM='rm -f /etc/pki/ca-trust/source/anchors/build-ca.crt && update-ca-trust' ;;
    *) echo "container-install-test: unknown distribution $DISTRO" >&2; exit 2 ;;
esac
BASE="${LP_BASE_IMAGE:-$BASE}"
IMAGE="logicproof-clean-$DISTRO:test"
NAME="lp-clean-$DISTRO-$$"
W=$(mktemp -d "${TMPDIR:-/tmp}/lp-container-install.XXXXXX")
cleanup() {
    [ "${LP_KEEP:-0}" = 1 ] || docker rm -f "$NAME" >/dev/null 2>&1 || true
    rm -rf "$W"
}
trap cleanup EXIT

# Image: stock distribution + systemd, sudo, python3, curl. Not timed.
CA_RUN=""
if [ -n "${LP_BUILD_CA:-}" ]; then
    cp "$LP_BUILD_CA" "$W/build-ca.crt"
    CA_RUN="$CAINST && "
    PKG="$PKG && $CARM && rm -f /tmp/build-ca.crt"
fi
{
    echo "FROM $BASE"
    [ -z "$CA_RUN" ] || echo "COPY build-ca.crt /tmp/build-ca.crt"
    echo "RUN $CA_RUN$PKG"
    echo "STOPSIGNAL SIGRTMIN+3"
    echo 'CMD ["/sbin/init"]'
} > "$W/Dockerfile"
BUILD_ARGS=()
for v in HTTPS_PROXY https_proxy HTTP_PROXY http_proxy NO_PROXY no_proxy; do
    [ -z "${!v:-}" ] || BUILD_ARGS+=(--build-arg "$v")
done
echo "container-install-test: image $IMAGE from $BASE"
docker build --network host -q "${BUILD_ARGS[@]}" -t "$IMAGE" "$W" >/dev/null

docker run -d --name "$NAME" --privileged --cgroupns=host -v /sys/fs/cgroup:/sys/fs/cgroup:rw \
    --tmpfs /run --tmpfs /run/lock --tmpfs /tmp "$IMAGE" >/dev/null
for _ in $(seq 1 60); do
    st=$(docker exec "$NAME" systemctl is-system-running 2>/dev/null || true)
    case "$st" in running|degraded) break ;; esac
    sleep 1
done
echo "container-install-test: $DISTRO booted (system state: $st; PID 1: $(docker exec "$NAME" ps -o comm= -p 1))"

TARNAME=$(basename "$TAR"); BN=${TARNAME%.tar.gz}
PW="container install test passphrase $$"
ex() { docker exec -i -w /root/lp "$NAME" bash -c "$1"; }
T0=$(date +%s.%N); TL=$T0
declare -a ROWS=()
lap() {
    local now; now=$(date +%s.%N)
    ROWS+=("$(awk -v n="$1" -v a="$TL" -v b="$now" -v t="$T0" 'BEGIN { printf "%-48s %8.2f s %9.2f s", n, b - a, b - t }')")
    TL=$now
}
fail() { echo "container-install-test: FAILED at: $1" >&2; printf '%s\n' "${ROWS[@]}"; exit 1; }

# 1. Copy (README Install step 1).
docker exec "$NAME" install -d -m 0700 /root/lp
docker cp "$TAR" "$NAME:/root/lp/" && docker cp "$TAR.sha256" "$NAME:/root/lp/" \
    && docker cp "$PUB" "$NAME:/root/lp/release.pub" && docker cp "$KITTAR" "$NAME:/root/lp/" || fail copy
lap "1 copy archive, .sha256, release.pub, kit"
# 2. Check and unpack (step 2).
ex "sha256sum -c $TARNAME.sha256 && tar -xzf $TARNAME" > "$W/unpack.txt" 2>&1 || { cat "$W/unpack.txt"; fail unpack; }
lap "2 sha256sum -c, tar -xzf"
ex "./$BN/bin/logicproof verify-bundle --pubkey release.pub $BN" > "$W/verify-bundle.txt" 2>&1 \
    || { cat "$W/verify-bundle.txt"; fail verify-bundle; }
lap "3 verify-bundle (bundled binary, first install)"
# 3. Install (step 3).
ex "cd $BN && sudo ./install.sh" > "$W/install.txt" 2>&1 || { cat "$W/install.txt"; fail install.sh; }
lap "4 sudo ./install.sh"
# First administrator (README "First administrator"), password on standard input.
printf '%s\n' "$PW" | ex 'sudo systemctl stop logicproof
sudo -u logicproof bash -c '"'"'IFS= read -rsp "New password for admin: " PW && printf "%s\n" "$PW" | \
  /opt/logicproof/current/bin/lp-server user-add --config /etc/logicproof/server.json \
  --username admin --display-name "Site admin" --admin'"'" > "$W/admin.txt" 2>&1 || { cat "$W/admin.txt"; fail "first administrator"; }
lap "5 first administrator (user-add, server stopped)"
ex 'sudo systemctl enable --now logicproof && for i in $(seq 1 100); do curl -sf http://127.0.0.1:8080/healthz && exit 0; sleep 0.1; done; exit 1' \
    > "$W/start.txt" 2>&1 || { cat "$W/start.txt"; docker exec "$NAME" journalctl -u logicproof --no-pager | tail -n 20; fail "enable --now"; }
lap "6 systemctl enable --now, curl /healthz"
KITNAME=$(basename "$KITTAR"); KITDIR=${KITNAME%.tar.gz}
if ex "tar -xzf $KITNAME && ./$KITDIR/clean-vm-check.sh --test-host --pubkey release.pub" > "$W/check.txt" 2>&1; then
    CHECK_RC=0
else
    CHECK_RC=$?
fi
lap "7 clean-vm-check.sh (smoke -> verified record)"
T_REC=$(date +%s.%N)

# Not timed: uninstall keeps data, --purge removes it and the user.
ex 'cd '"$BN"' && sudo ./uninstall.sh && ! systemctl cat logicproof.service >/dev/null 2>&1 && [ ! -e /opt/logicproof ] \
    && [ -f /var/lib/logicproof/data/audit.log ] && [ -f /etc/logicproof/keys/server.key ] \
    && sudo ./uninstall.sh --purge --yes-delete-records-and-keys && [ ! -e /var/lib/logicproof ] && [ ! -e /etc/logicproof ] \
    && ! id logicproof >/dev/null 2>&1' > "$W/uninstall.txt" 2>&1 && UNINSTALL=passed || UNINSTALL=FAILED

echo "container-install-test: $DISTRO, bundle $TARNAME"
grep -E 'glibc|sandbox|created system user' "$W/install.txt" | sed 's/^/  /' || true
sed 's/^/  /' "$W/check.txt"
printf '%-48s %10s %11s\n' "step" "duration" "cumulative"
printf '%s\n' "${ROWS[@]}"
awk -v a="$T0" -v b="$T_REC" 'BEGIN { printf "container-install-test: copy -> first verified record: %.1f s (target < 1800 s)\n", b - a }'
echo "container-install-test: uninstall (keep data, then --purge): $UNINSTALL"
[ "$UNINSTALL" = passed ] || sed 's/^/  uninstall: /' "$W/uninstall.txt"
[ "$CHECK_RC" -eq 0 ] && [ "$UNINSTALL" = passed ]
