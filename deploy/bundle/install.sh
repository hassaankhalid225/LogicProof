#!/bin/sh
# LogicProof offline installer for one Linux host (deploy/README.md).
#
# Idempotent: running it again with the same bundle changes nothing; an existing
# configuration, signing key, data folder and input share are never overwritten. Makes no
# network connection. Verifies every file of the bundle against SHA256SUMS before it copies
# anything (integrity). The signature of the bundle is checked with
# `logicproof verify-bundle` using a logicproof binary you already trust (--verify-with).
#
# Layout (below --prefix, default /):
#   /opt/logicproof/<version>/   binaries, web app, locales, SBOMs, VEX (read-only)
#   /opt/logicproof/current      symbolic link to the active version
#   /etc/logicproof/server.json  configuration (kept if present)
#   /etc/logicproof/keys/        server signing key (generated once, mode 0600; folder root-owned)
#   /var/lib/logicproof          root-owned; the service user owns only data/ below it
#   /var/lib/logicproof/data     state, results, signed records, audit log (keep 5 years+)
#   /srv/logicproof/inputs       input share: exported projects, registers (read by the server)
#   /etc/systemd/system/logicproof.service   (with --systemd)
set -eu

usage() {
    cat <<'USAGE'
USAGE:
    sudo ./install.sh [--systemd | --no-systemd] [--verify-with <logicproof> --pubkey <file>]
    ./install.sh --prefix <dir> --no-systemd       (test or unprivileged install)

OPTIONS:
    --prefix <dir>          Install below this folder instead of / (paths in the configuration
                            and the unit are adjusted).
    --systemd               Install the systemd unit (default when run as root on a host
                            with systemd).
    --no-systemd            Do not install the unit.
    --user <name>           Service account (default: logicproof, created as a system user
                            when run as root; the current user otherwise).
    --verify-with <bin>     A trusted logicproof binary to check the bundle signature with.
    --pubkey <file>         The release public key (received separately) for --verify-with.
    --allow-downgrade       Activate an older version than the current one.
USAGE
}

PREFIX=""
SYSTEMD=auto
SERVICE_USER=""
VERIFY_WITH=""
PUBKEY=""
ALLOW_DOWNGRADE=0
while [ $# -gt 0 ]; do
    case "$1" in
        --prefix) PREFIX="${2:?--prefix needs a folder}"; shift 2 ;;
        --systemd) SYSTEMD=yes; shift ;;
        --no-systemd) SYSTEMD=no; shift ;;
        --user) SERVICE_USER="${2:?--user needs a name}"; shift 2 ;;
        --verify-with) VERIFY_WITH="${2:?--verify-with needs a binary}"; shift 2 ;;
        --pubkey) PUBKEY="${2:?--pubkey needs a file}"; shift 2 ;;
        --allow-downgrade) ALLOW_DOWNGRADE=1; shift ;;
        -h|--help) usage; exit 0 ;;
        *) echo "install.sh: unknown argument: $1" >&2; usage >&2; exit 2 ;;
    esac
done

say() { printf 'install: %s\n' "$*"; }
die() { printf 'install: ERROR: %s\n' "$*" >&2; exit 1; }

case "$PREFIX" in
    "") ;;
    /*) PREFIX="${PREFIX%/}" ;;
    *) die "--prefix must be an absolute path" ;;
esac

BUNDLE=$(cd "$(dirname "$0")" && pwd)
cd "$BUNDLE"
[ -f VERSION ] && [ -f SHA256SUMS ] || die "run install.sh from an unpacked bundle folder"
VERSION=$(sed -n 's/^version=//p' VERSION)
case "$VERSION" in
    ""|*/*|*..*|*" "*) die "VERSION file is not valid" ;;
esac

# 0. Nobody else may change the bundle while it is checked and copied (M8 review F-10): the
#    folder and its files must not be writable by others or by a group other than the
#    invoking user's, and, when run as root, must belong to root or the invoking user.
[ -z "$(find . -perm -0002 -print -quit)" ] || die "the bundle folder holds files writable by others: unpack it into a private folder (umask 022, not shared /tmp)"
[ -z "$(find . -perm -0020 ! -group 0 ! -group "${SUDO_GID:-$(id -g)}" -print -quit)" ] || die "the bundle folder holds files writable by another group: unpack it into a private folder"
if [ "$(id -u)" -eq 0 ]; then
    others=$(find . ! -user 0 ! -user "${SUDO_UID:-0}" -print -quit)
    [ -z "$others" ] || die "the bundle folder holds files of another user ($others): unpack it as root"
fi

# The file list and manifest are read once, into a private folder; every later check (the
# copy check included) uses these copies, never the bundle folder's again.
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT
cp SHA256SUMS "$WORK/SHA256SUMS"
[ ! -f MANIFEST.dsse.json ] || cp MANIFEST.dsse.json "$WORK/MANIFEST.dsse.json"
SUMS="$WORK/SHA256SUMS"

# 1. Integrity: every listed file matches, and no unlisted file is present.
command -v sha256sum >/dev/null 2>&1 || die "sha256sum (coreutils) is required"
sha256sum --quiet --strict -c "$SUMS" || die "bundle files do not match SHA256SUMS: do not install"
listed=$(sed 's/^[0-9a-f]*  //' "$SUMS" | sort)
present=$(find . -type f ! -path ./SHA256SUMS ! -path ./MANIFEST.dsse.json | sed 's|^\./||' | sort)
[ "$listed" = "$present" ] || die "the bundle holds files that SHA256SUMS does not list (or misses some)"
[ -z "$(find . -type l)" ] || die "the bundle contains symbolic links"
say "integrity ok: $(wc -l < "$SUMS") files match SHA256SUMS"
if [ -n "$VERIFY_WITH" ]; then
    [ -n "$PUBKEY" ] || die "--verify-with needs --pubkey"
    "$VERIFY_WITH" verify-bundle --pubkey "$PUBKEY" "$BUNDLE" || die "bundle signature check FAILED: do not install"
    say "signature ok (checked with $VERIFY_WITH)"
else
    say "signature not checked here: run 'logicproof verify-bundle --pubkey <release key> $BUNDLE' with a trusted logicproof binary (deploy/README.md)"
fi

# glibc: the binaries need the version the bundle was built against or later (VERSION,
# glibc_min; written by build-bundle.sh). Refused here, before anything is installed, instead
# of a server that cannot start.
GLIBC_MIN=$(sed -n 's/^glibc_min=//p' VERSION)
if [ -n "$GLIBC_MIN" ]; then
    HOST_GLIBC=$(getconf GNU_LIBC_VERSION 2>/dev/null | sed -n 's/^glibc //p')
    [ -n "$HOST_GLIBC" ] || die "this bundle needs glibc $GLIBC_MIN or later; this host's C library is not glibc (getconf GNU_LIBC_VERSION)"
    newest=$(printf '%s\n%s\n' "$HOST_GLIBC" "$GLIBC_MIN" | sort -V | tail -n 1)
    [ "$newest" = "$HOST_GLIBC" ] || die "this bundle needs glibc $GLIBC_MIN or later; this host has $HOST_GLIBC. Ask for a bundle built for an older glibc baseline (deploy/README.md, 'Building a bundle')"
    say "glibc ok: host $HOST_GLIBC, bundle needs $GLIBC_MIN or later"
fi

# 2. Service account.
IS_ROOT=0
[ "$(id -u)" -eq 0 ] && IS_ROOT=1
if [ -z "$SERVICE_USER" ]; then
    if [ "$IS_ROOT" -eq 1 ]; then SERVICE_USER=logicproof; else SERVICE_USER=$(id -un); fi
fi
if ! id "$SERVICE_USER" >/dev/null 2>&1; then
    [ "$IS_ROOT" -eq 1 ] || die "user $SERVICE_USER does not exist (run as root to create it)"
    command -v useradd >/dev/null 2>&1 || die "useradd not found: create the system user $SERVICE_USER yourself"
    NOLOGIN=/usr/sbin/nologin
    [ -x "$NOLOGIN" ] || NOLOGIN=/sbin/nologin
    useradd --system --user-group --no-create-home --home-dir /var/lib/logicproof \
        --shell "$NOLOGIN" "$SERVICE_USER"
    say "created system user $SERVICE_USER"
fi
SERVICE_GROUP=$(id -gn "$SERVICE_USER")

OPT="$PREFIX/opt/logicproof"
ETC="$PREFIX/etc/logicproof"
VAR="$PREFIX/var/lib/logicproof"
SRV="$PREFIX/srv/logicproof"

# 3. Version folder (read-only copy of the bundle) and the `current` link.
if [ -L "$OPT/current" ]; then
    CUR=$(basename "$(readlink "$OPT/current")")
    if [ "$CUR" != "$VERSION" ] && [ "$ALLOW_DOWNGRADE" -eq 0 ]; then
        newest=$(printf '%s\n%s\n' "$CUR" "$VERSION" | sort -V | tail -n 1)
        [ "$newest" = "$VERSION" ] || die "version $CUR is active and newer than $VERSION (use --allow-downgrade)"
    fi
fi
DEST="$OPT/$VERSION"
if [ -d "$DEST" ] && cmp -s "$SUMS" "$DEST/SHA256SUMS" \
    && (cd "$DEST" && sha256sum --quiet --strict -c "$SUMS" >/dev/null 2>&1); then
    say "$DEST already holds this bundle"
else
    [ ! -e "$DEST" ] || die "$DEST exists but differs from this bundle; move it away first"
    mkdir -p "$OPT"
    TMP="$OPT/.install-$VERSION.$$"
    rm -rf "$TMP"
    mkdir -p "$TMP"
    while IFS= read -r line; do
        f=${line#*  }
        mode=0644
        [ -x "$f" ] && mode=0755
        install -D -m "$mode" "$f" "$TMP/$f"
    done < "$SUMS"
    install -m 0644 "$SUMS" "$TMP/SHA256SUMS"
    [ ! -f "$WORK/MANIFEST.dsse.json" ] || install -m 0644 "$WORK/MANIFEST.dsse.json" "$TMP/MANIFEST.dsse.json"
    find "$TMP" -type d -exec chmod 0755 {} +
    # The copy is checked against the list read before the first check, and (with
    # --verify-with) its signature again, so a file swapped in the bundle folder after the
    # first check cannot reach the installed version.
    (cd "$TMP" && sha256sum --quiet --strict -c "$SUMS") || { rm -rf "$TMP"; die "copy check failed: the bundle changed while it was copied"; }
    if [ -n "$VERIFY_WITH" ]; then
        "$VERIFY_WITH" verify-bundle --pubkey "$PUBKEY" "$TMP" || { rm -rf "$TMP"; die "signature check of the copy FAILED"; }
    fi
    mv "$TMP" "$DEST"
    say "installed $DEST"
fi
ln -sfn "$VERSION" "$OPT/current.new"
mv -T "$OPT/current.new" "$OPT/current"
say "active version: $VERSION"

# 4. Folders, configuration, signing key.
#
#    Never follow a link the service user could have planted (M8 re-check N-06): as root,
#    every folder below is checked to be a real folder (not a symbolic link) with an expected
#    owner, created one level at a time with mkdir (which never follows a link), owned with
#    `chown -h`, and only changed after its parent is known to be root-owned, so that nobody
#    else can swap the entry between the check and the change. The service user owns only
#    the data folder and its key file; $VAR and $ETC/keys belong to root (older installs,
#    where the service user owned them, are converted here).
own() { [ "$IS_ROOT" -eq 1 ] && chown -h "$@" || true; }
uid_of() { stat -c %u "$1"; }
# A path must not be a symbolic link; an existing one must be a folder.
no_link_dir() {
    [ ! -L "$1" ] || die "$1 is a symbolic link; refusing to follow it as root (the service user may have planted it, M8 re-check N-06). Inspect it, replace it with the real folder, then run install.sh again"
    [ ! -e "$1" ] || [ -d "$1" ] || die "$1 exists but is not a folder"
}
# The parent of $1 must be root-owned and writable by nobody else (only when run as root).
root_parent() {
    [ "$IS_ROOT" -eq 1 ] || return 0
    parent=$(dirname "$1")
    [ ! -L "$parent" ] || die "$parent is a symbolic link; refusing to continue"
    [ "$(uid_of "$parent")" -eq 0 ] || die "$parent is not owned by root; refusing to change $1 below it"
    [ -z "$(find "$parent" -maxdepth 0 -perm /0022 -print)" ] || die "$parent is writable by group or others; refusing to change $1 below it"
}
# The owner of an existing $1 must be one of the uids given.
owner_in() {
    [ ! -L "$1" ] || die "$1 is a symbolic link; refusing to follow it as root (the service user may have planted it, M8 re-check N-06). Inspect it and replace it with the real file or folder, then run install.sh again"
    [ "$IS_ROOT" -eq 1 ] && [ -e "$1" ] || return 0
    u=$(uid_of "$1"); p=$1; shift
    for want in "$@"; do [ "$u" -eq "$want" ] && return 0; done
    die "$p is owned by uid $u, expected one of: $*; refusing to change it (M8 re-check N-06)"
}
# Creates folder $1 (mode $3, owner $2) or brings an existing one to that owner and mode.
safe_dir() {
    root_parent "$1"
    no_link_dir "$1"
    [ -d "$1" ] || mkdir -m "$3" "$1" || die "cannot create $1"
    no_link_dir "$1"
    own "$2" "$1"
    chmod "$3" "$1"
}
SVC_UID=$(id -u "$SERVICE_USER")
mkdir -p "$(dirname "$ETC")" "$(dirname "$VAR")" "$(dirname "$SRV")"
safe_dir "$ETC" "root:root" 0755
owner_in "$ETC/keys" 0 "$SVC_UID"
safe_dir "$ETC/keys" "root:$SERVICE_GROUP" 0750
owner_in "$VAR" 0 "$SVC_UID"
safe_dir "$VAR" "root:$SERVICE_GROUP" 0750
owner_in "$VAR/data" 0 "$SVC_UID"
safe_dir "$VAR/data" "$SERVICE_USER:$SERVICE_GROUP" 0700
# The input share: created root-owned once; an existing share keeps the owner and mode the
# operator gave it (it may belong to the account that copies exports onto it).
root_parent "$SRV"
no_link_dir "$SRV"
if [ ! -d "$SRV" ]; then safe_dir "$SRV" "root:$SERVICE_GROUP" 0750; fi
root_parent "$SRV/inputs"
no_link_dir "$SRV/inputs"
if [ ! -d "$SRV/inputs" ]; then safe_dir "$SRV/inputs" "root:$SERVICE_GROUP" 0750; fi

subst() {
    sed -e "s|/opt/logicproof|$OPT|g" -e "s|/etc/logicproof|$ETC|g" \
        -e "s|/var/lib/logicproof|$VAR|g" -e "s|/srv/logicproof|$SRV|g" "$1"
}
# $ETC is root-owned (checked above): nobody else can place a link there.
[ ! -L "$ETC/server.json" ] || die "$ETC/server.json is a symbolic link; refusing to continue"
if [ -f "$ETC/server.json" ]; then
    say "kept existing $ETC/server.json"
else
    rm -f "$ETC/server.json.tmp"
    subst config/server.json > "$ETC/server.json.tmp"
    chmod 0640 "$ETC/server.json.tmp"
    own "root:$SERVICE_GROUP" "$ETC/server.json.tmp"
    mv "$ETC/server.json.tmp" "$ETC/server.json"
    say "wrote $ETC/server.json (loopback bind, analyzer sandbox required)"
fi
# $ETC/keys is root-owned now, so its entries cannot change any more; links planted while
# the service user owned it (older installs) are refused.
for f in "$ETC/keys/server.key" "$ETC/keys/server.pub"; do
    [ ! -L "$f" ] || die "$f is a symbolic link; refusing to follow it as root (M8 re-check N-06). Inspect it and restore the real key file"
    [ ! -e "$f" ] || [ -f "$f" ] || die "$f is not a regular file"
done
if [ -f "$ETC/keys/server.key" ]; then
    owner_in "$ETC/keys/server.key" 0 "$SVC_UID"
    say "kept existing signing key $ETC/keys/server.key"
else
    [ ! -e "$ETC/keys/server.pub" ] || die "$ETC/keys/server.pub exists without server.key; move it away first"
    # Generated in a folder only root can enter, owner and mode set there, then moved in.
    KG=$(mktemp -d "$ETC/.keygen.XXXXXX")
    # keygen names the temporary folder; show the final paths instead.
    (umask 077 && "$OPT/current/bin/logicproof" keygen --out "$KG/server") \
        | sed -e "s|$KG/|$ETC/keys/|g" -e 's/^/install:   /'
    chmod 0600 "$KG/server.key"
    chmod 0644 "$KG/server.pub"
    own "$SERVICE_USER:$SERVICE_GROUP" "$KG/server.key" "$KG/server.pub"
    mv "$KG/server.key" "$KG/server.pub" "$ETC/keys/"
    rmdir "$KG"
    say "generated the server signing key; back up $ETC/keys/server.key offline (deploy/README.md)"
fi

# 5. systemd unit.
if [ "$SYSTEMD" = auto ]; then
    if [ "$IS_ROOT" -eq 1 ] && [ -z "$PREFIX" ] && [ -d /run/systemd/system ]; then SYSTEMD=yes; else SYSTEMD=no; fi
fi
if [ "$SYSTEMD" = yes ]; then
    UNIT_DIR="$PREFIX/etc/systemd/system"
    install -d -m 0755 "$UNIT_DIR"
    subst systemd/logicproof.service | sed "s|^User=logicproof|User=$SERVICE_USER|; s|^Group=logicproof|Group=$SERVICE_GROUP|" \
        > "$UNIT_DIR/logicproof.service.tmp"
    chmod 0644 "$UNIT_DIR/logicproof.service.tmp"
    mv "$UNIT_DIR/logicproof.service.tmp" "$UNIT_DIR/logicproof.service"
    if [ -z "$PREFIX" ] && command -v systemctl >/dev/null 2>&1; then
        systemctl daemon-reload
    fi
    say "installed $UNIT_DIR/logicproof.service (not started)"
fi

# 6. Analyzer sandbox status on this kernel.
if "$OPT/current/bin/lp-analyzer" sandbox-status >/dev/null 2>&1; then
    say "analyzer sandbox: enforced on this kernel"
else
    say "WARNING: the analyzer sandbox cannot be enforced on this kernel; lp-server will refuse to start while analyzer.sandbox is \"required\" (deploy/README.md, 'Sandbox status')"
    "$OPT/current/bin/lp-analyzer" sandbox-status --sandbox best-effort || true
fi

cat <<EOF
install: done. Next steps (deploy/README.md):
  1. Create the first administrator (server stopped), as the service user $SERVICE_USER;
     the password is read from standard input (keep it out of the shell history):
       $OPT/current/bin/lp-server user-add --config $ETC/server.json --username admin --display-name "Site admin" --admin
  2. Start the server:  systemctl enable --now logicproof   (or: $OPT/current/bin/lp-server serve --config $ETC/server.json)
  3. Put a TLS reverse proxy in front before other machines connect.
EOF
