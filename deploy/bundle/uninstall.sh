#!/bin/sh
# LogicProof uninstaller (deploy/README.md, "Uninstall").
#
# Default: stops and removes the service and the installed program versions, and KEEPS the
# configuration, the signing key, the data folder (results, signed records, audit log) and
# the input share. Records and the audit log are evidence that may have to be kept for years
# (deploy/README.md, "Retention"); delete them only with --purge, after they are archived.
set -eu

usage() {
    cat <<'USAGE'
USAGE:
    sudo ./uninstall.sh [--prefix <dir>] [--purge --yes-delete-records-and-keys]

    --prefix <dir>   The folder given to install.sh --prefix.
    --purge          Also delete /etc/logicproof (configuration and signing key),
                     /var/lib/logicproof (records, audit log) and /srv/logicproof (inputs),
                     and the logicproof system user. Needs --yes-delete-records-and-keys.
USAGE
}

PREFIX=""
PURGE=0
CONFIRM=0
while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) PREFIX="${2:?--prefix needs a folder}"; shift 2 ;;
        --purge) PURGE=1; shift ;;
        --yes-delete-records-and-keys) CONFIRM=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "uninstall.sh: unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
done
say() { printf 'uninstall: %s\n' "$*"; }
case "$PREFIX" in
    "") ;;
    /*) PREFIX="${PREFIX%/}" ;;
    *) echo "uninstall.sh: --prefix must be an absolute path" >&2; exit 2 ;;
esac
if [ "$PURGE" -eq 1 ] && [ "$CONFIRM" -ne 1 ]; then
    echo "uninstall.sh: --purge deletes signed records, the audit log and the signing key; add --yes-delete-records-and-keys after archiving them" >&2
    exit 2
fi

OPT="$PREFIX/opt/logicproof"
ETC="$PREFIX/etc/logicproof"
VAR="$PREFIX/var/lib/logicproof"
SRV="$PREFIX/srv/logicproof"
UNIT="$PREFIX/etc/systemd/system/logicproof.service"

if [ -f "$UNIT" ]; then
    if [ -z "$PREFIX" ] && command -v systemctl >/dev/null 2>&1; then
        systemctl disable --now logicproof.service 2>/dev/null || true
    fi
    rm -f "$UNIT"
    if [ -z "$PREFIX" ] && command -v systemctl >/dev/null 2>&1; then
        systemctl daemon-reload || true
    fi
    say "removed the service unit"
fi
if [ -d "$OPT" ]; then
    rm -rf "$OPT"
    say "removed $OPT"
fi
if [ "$PURGE" -eq 1 ]; then
    # The service is stopped above. `rm -rf` removes links, never their targets; a top-level
    # folder that is itself a link is refused rather than guessed at (M8 re-check N-06).
    for d in "$ETC" "$VAR" "$SRV"; do
        if [ -L "$d" ]; then
            echo "uninstall.sh: $d is a symbolic link; refusing to purge (inspect it first)" >&2
            exit 1
        fi
    done
    rm -rf "$ETC" "$VAR" "$SRV"
    say "purged $ETC, $VAR and $SRV"
    if [ -z "$PREFIX" ] && [ "$(id -u)" -eq 0 ] && id logicproof >/dev/null 2>&1; then
        # A `sudo -u logicproof` or `runuser` call (first administrator, audit verify) can
        # leave the account's systemd user manager (user@<uid>.service) running for a while
        # (seen on Rocky Linux 9); userdel refuses while it runs.
        if command -v systemctl >/dev/null 2>&1; then
            systemctl stop "user@$(id -u logicproof).service" 2>/dev/null || true
        fi
        if userdel logicproof; then
            say "removed the logicproof user"
        else
            say "WARNING: the logicproof user was not removed (see the userdel message above); remove it later with: userdel logicproof"
        fi
    fi
else
    say "kept $ETC (configuration, signing key), $VAR (records, audit log) and $SRV (inputs)"
fi
