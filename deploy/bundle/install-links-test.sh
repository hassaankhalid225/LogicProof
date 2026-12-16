#!/usr/bin/env bash
# Installer regression test for M8 re-check N-06: install.sh and uninstall.sh, run as root,
# must never follow a symbolic link that the service user could have planted below the
# folders it owns or owned (the data folder, the key folder), and must convert the older
# layout (service user owning $VAR and $ETC/keys) without following anything.
#
# Uses the repository's install.sh and uninstall.sh with a stub bundle (shell scripts in place
# of the binaries), so it needs no build. As root it installs for the `nobody` account (real
# owner changes); otherwise it runs in a user namespace as mapped root with the invoking user
# as the service account (owner checks then trivially hold; link checks are still tested).
#
# Usage: deploy/bundle/install-links-test.sh
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
if [ "$(id -u)" -ne 0 ]; then
    exec unshare --user --map-root-user bash "$0" "$@"
fi
SVC=nobody
id "$SVC" >/dev/null 2>&1 || SVC=root
SVC_UID=$(id -u "$SVC")
W=$(mktemp -d "${TMPDIR:-/tmp}/lp-install-links.XXXXXX")
trap 'rm -rf "$W"' EXIT
chmod 0755 "$W"
B="$W/bundle"; P="$W/prefix"; V="$W/victim"
mkdir -p "$B/bin" "$B/config" "$P" "$V"
cp "$ROOT/deploy/bundle/install.sh" "$ROOT/deploy/bundle/uninstall.sh" "$B/"
cp "$ROOT/deploy/bundle/server.json" "$B/config/server.json"
cat > "$B/bin/logicproof" <<'STUB'
#!/bin/sh
# Stub: `logicproof keygen --out <base>` writes <base>.key and <base>.pub (must not exist).
[ "$1" = keygen ] && [ "$2" = --out ] || exit 2
set -o noclobber
echo "stub private key" > "$3.key" && echo "stub public key" > "$3.pub" && echo "stub keygen"
STUB
printf '#!/bin/sh\nexit 0\n' > "$B/bin/lp-analyzer"
chmod 0755 "$B/bin/logicproof" "$B/bin/lp-analyzer" "$B/install.sh" "$B/uninstall.sh"
echo "version=0.0.0-test" > "$B/VERSION"
(cd "$B" && find . -type f ! -name SHA256SUMS | sed 's|^\./||' | sort | xargs sha256sum > SHA256SUMS)
chmod -R go-w "$B"
echo "root-owned folder" > "$V/file"
chmod 0755 "$V"; chmod 0600 "$V/file"
victim() { stat -c '%u:%g %a' "$V" "$V/file" | tr '\n' ' '; }
V0=$(victim)

ETC="$P/etc/logicproof"; VAR="$P/var/lib/logicproof"; SRV="$P/srv/logicproof"
install_() { (cd "$B" && ./install.sh --prefix "$P" --no-systemd --user "$SVC") > "$W/out.txt" 2>&1; }
fails() { # what, then the expected message part
    if install_; then echo "FAIL: install.sh accepted $1"; cat "$W/out.txt"; exit 1; fi
    grep -q "$2" "$W/out.txt" || { echo "FAIL: $1: unexpected message"; cat "$W/out.txt"; exit 1; }
    [ "$(victim)" = "$V0" ] || { echo "FAIL: $1: the link target changed: $(victim) (was $V0)"; exit 1; }
    echo "ok: refused $1; link target unchanged"
}
layout() { stat -c '%U %a %n' "$VAR" "$VAR/data" "$ETC/keys" "$ETC/keys/server.key" | sed "s|$P||"; }

# 1. Fresh install: $VAR and the key folder root-owned, data and key owned by the service user.
install_ || { cat "$W/out.txt"; exit 1; }
[ "$(stat -c '%u %a' "$VAR")" = "0 750" ] || { echo "FAIL: \$VAR"; layout; exit 1; }
[ "$(stat -c '%u %a' "$VAR/data")" = "$SVC_UID 700" ] || { echo "FAIL: data"; layout; exit 1; }
[ "$(stat -c '%u %a' "$ETC/keys")" = "0 750" ] || { echo "FAIL: keys"; layout; exit 1; }
[ "$(stat -c '%u %a' "$ETC/keys/server.key")" = "$SVC_UID 600" ] || { echo "FAIL: key"; layout; exit 1; }
echo "ok: fresh install layout"; layout | sed 's/^/    /'

# 2. The older layout (service user owns $VAR and $ETC/keys), and the re-check PoC: the
#    service user replaced data/ with a link to a root-owned folder.
chown -h "$SVC" "$VAR" "$ETC/keys"
mv "$VAR/data" "$VAR/data.real"
ln -s "$V" "$VAR/data"
fails "a link at \$VAR/data (re-check N-06 PoC)" "is a symbolic link"
rm "$VAR/data"; mv "$VAR/data.real" "$VAR/data"

# 3. A link in the key folder (it was writable by the service user in older installs).
chown -h "$SVC" "$ETC/keys"
mv "$ETC/keys/server.pub" "$W/server.pub"
ln -s "$V/file" "$ETC/keys/server.pub"
fails "a link at \$ETC/keys/server.pub" "is a symbolic link"
rm "$ETC/keys/server.pub"; mv "$W/server.pub" "$ETC/keys/server.pub"

# 4. A link in place of a missing key: keygen must not write through it.
chown -h "$SVC" "$ETC/keys"
mv "$ETC/keys/server.key" "$W/server.key"; mv "$ETC/keys/server.pub" "$W/server.pub"
ln -s "$V/file" "$ETC/keys/server.key"
fails "a link in place of a missing key" "is a symbolic link"
rm "$ETC/keys/server.key"; mv "$W/server.key" "$W/server.pub" "$ETC/keys/"

# 5. A link at the input share and at the data folder's parent.
mv "$SRV/inputs" "$SRV/inputs.real"; ln -s "$V" "$SRV/inputs"
fails "a link at \$SRV/inputs" "is a symbolic link"
rm "$SRV/inputs"; mv "$SRV/inputs.real" "$SRV/inputs"
mv "$VAR" "$VAR.real"; ln -s "$V" "$VAR"
fails "a link at \$VAR" "is a symbolic link"
rm "$VAR"; mv "$VAR.real" "$VAR"

# 6. An unexpected owner of the data folder is refused, not taken over.
if [ "$SVC_UID" -ne 0 ] && id daemon >/dev/null 2>&1; then
    chown -h daemon "$VAR/data"
    fails "a data folder owned by another account" "is owned by uid"
    chown -h "$SVC" "$VAR/data"
fi

# 7. The older layout is converted by a clean re-run (still the service user's data).
chown -h "$SVC" "$VAR" "$ETC/keys"
install_ || { cat "$W/out.txt"; exit 1; }
[ "$(stat -c '%u' "$VAR")" = 0 ] && [ "$(stat -c '%u' "$ETC/keys")" = 0 ] \
    && [ "$(stat -c '%u' "$VAR/data")" = "$SVC_UID" ] || { echo "FAIL: conversion"; layout; exit 1; }
grep -q "kept existing signing key" "$W/out.txt"
echo "ok: older layout converted (\$VAR and \$ETC/keys root-owned, data kept)"

# 8. uninstall --purge refuses a top-level link and never deletes through one.
mv "$VAR" "$VAR.real"; ln -s "$V" "$VAR"
if (cd "$B" && ./uninstall.sh --prefix "$P" --purge --yes-delete-records-and-keys) > "$W/un.txt" 2>&1; then
    echo "FAIL: uninstall purged through a link"; cat "$W/un.txt"; exit 1
fi
[ -f "$V/file" ] && [ "$(victim)" = "$V0" ] || { echo "FAIL: uninstall touched the link target"; exit 1; }
rm "$VAR"; mv "$VAR.real" "$VAR"
(cd "$B" && ./uninstall.sh --prefix "$P" --purge --yes-delete-records-and-keys) > "$W/un.txt"
[ ! -e "$VAR" ] && [ ! -e "$ETC" ] && [ -f "$V/file" ]
echo "ok: uninstall refused a link, then purged"

# 9. glibc baseline (VERSION glibc_min): a host older than the bundle needs is refused before
#    anything is installed; a host that meets it installs.
sums() { (cd "$B" && find . -type f ! -name SHA256SUMS | sed 's|^\./||' | sort | xargs sha256sum > SHA256SUMS); }
if getconf GNU_LIBC_VERSION >/dev/null 2>&1; then
    printf 'version=0.0.0-test\nglibc_min=999.0\n' > "$B/VERSION"; sums
    if install_; then echo "FAIL: install.sh accepted a bundle that needs glibc 999.0"; exit 1; fi
    grep -q "needs glibc 999.0 or later" "$W/out.txt" || { echo "FAIL: glibc: unexpected message"; cat "$W/out.txt"; exit 1; }
    [ ! -e "$P/opt/logicproof" ] || { echo "FAIL: glibc: installed something before refusing"; exit 1; }
    printf 'version=0.0.0-test\nglibc_min=2.17\n' > "$B/VERSION"; sums
    install_ || { cat "$W/out.txt"; exit 1; }
    grep -q "glibc ok" "$W/out.txt"
    (cd "$B" && ./uninstall.sh --prefix "$P" --purge --yes-delete-records-and-keys) > "$W/un.txt"
    echo "ok: glibc baseline enforced (999.0 refused, 2.17 installed)"
fi
echo "install-links-test: PASSED (service user $SVC, uid $(id -u))"
