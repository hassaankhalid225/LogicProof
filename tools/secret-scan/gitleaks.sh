#!/usr/bin/env bash
# Pinned gitleaks for the secret scan (SECURE_DEVELOPMENT SH-2, ADR-0037).
#
#   tools/secret-scan/gitleaks.sh install        download the pinned release into
#                                                target/tools/, verify its SHA-256, done
#   tools/secret-scan/gitleaks.sh <gitleaks args>  run the pinned binary (e.g. `dir . --redact`)
#
# gitleaks: MIT licence (https://github.com/gitleaks/gitleaks, LICENSE at tag v8.30.1, read
# 2026-12-16). We download the release archive directly instead of using gitleaks-action, which
# needs a paid licence key for organisation accounts (README of v8.30.1).
#
# The checksums below were copied from gitleaks_8.30.1_checksums.txt of the GitHub release on
# 2026-12-16 and the linux_x64 archive was verified against it. A changed archive fails here.
# Update deliberately: new version + new checksums in one reviewed commit.
set -euo pipefail
tmp=""

VERSION=8.30.1
declare -A SHA256=(
    [linux_x64]=551f6fc83ea457d62a0d98237cbad105af8d557003051f41f3e7ca7b3f2470eb
    [linux_arm64]=e4a487ee7ccd7d3a7f7ec08657610aa3606637dab924210b3aee62570fb4b080
    [darwin_x64]=dfe101a4db2255fc85120ac7f3d25e4342c3c20cf749f2c20a18081af1952709
    [darwin_arm64]=b40ab0ae55c505963e365f271a8d3846efbc170aa17f2607f13df610a9aeb6a5
)

repo="$(cd "$(dirname "$0")/../.." && pwd)"
dir="$repo/target/tools/gitleaks-$VERSION"
bin="$dir/gitleaks"

platform() {
    local os arch
    case "$(uname -s)" in Linux) os=linux ;; Darwin) os=darwin ;; *) echo "unsupported OS $(uname -s)" >&2; exit 2 ;; esac
    case "$(uname -m)" in x86_64|amd64) arch=x64 ;; aarch64|arm64) arch=arm64 ;; *) echo "unsupported CPU $(uname -m)" >&2; exit 2 ;; esac
    echo "${os}_${arch}"
}

do_install() {
    local p sum  # `tmp` is not local: the EXIT trap reads it after this function returns
    p="$(platform)"
    sum="${SHA256[$p]:-}"
    [ -n "$sum" ] || { echo "gitleaks.sh: no pinned checksum for $p" >&2; exit 2; }
    # The download stays under target/tools/ (not /tmp) and is removed on any exit.
    mkdir -p "$repo/target/tools"
    tmp="$(mktemp -d "$repo/target/tools/.gitleaks-download.XXXXXX")"
    trap '[ -z "$tmp" ] || rm -rf "$tmp"' EXIT
    curl -sSfL --proto '=https' --tlsv1.2 -o "$tmp/g.tar.gz" \
        "https://github.com/gitleaks/gitleaks/releases/download/v$VERSION/gitleaks_${VERSION}_$p.tar.gz"
    echo "$sum  $tmp/g.tar.gz" | sha256sum -c --quiet - \
        || { echo "gitleaks.sh: CHECKSUM MISMATCH for gitleaks $VERSION $p; not installed" >&2; exit 1; }
    mkdir -p "$dir"
    tar -xzf "$tmp/g.tar.gz" -C "$tmp" gitleaks
    install -m 0755 "$tmp/gitleaks" "$bin"
    echo "gitleaks $("$bin" version) installed at $bin (sha256 of archive verified)"
}

if [ "${1:-}" = install ]; then
    [ -x "$bin" ] && { echo "gitleaks $VERSION already at $bin"; exit 0; }
    do_install
    exit 0
fi

if [ -x "$bin" ]; then
    exec "$bin" "$@"
fi
if command -v gitleaks > /dev/null 2>&1 && [ "$(gitleaks version 2>/dev/null)" = "$VERSION" ]; then
    exec gitleaks "$@"
fi
echo "gitleaks.sh: gitleaks $VERSION not found. Run: tools/secret-scan/gitleaks.sh install" >&2
echo "  (or: just secrets-install; it downloads the pinned release and checks its SHA-256)" >&2
exit 127
