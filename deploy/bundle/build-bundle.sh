#!/usr/bin/env bash
# Builds the offline single-host bundle (ADR-0012; deploy/README.md):
#   dist/logicproof-<version>-<target>.tar.gz   (+ .sha256)
# containing the release binaries (logicproof, lp-server, lp-analyzer), the built web app,
# locales, default configuration, systemd unit, install/uninstall scripts, CycloneDX SBOMs
# (Rust per binary, npm for the web app), an OpenVEX skeleton, SHA256SUMS and the signed
# manifest MANIFEST.dsse.json.
#
# Usage: deploy/bundle/build-bundle.sh [--key <release private key>] [--out <dir>] [--skip-build]
#                                      [--build-image <image>] [--max-glibc <version>]
#
# glibc baseline: the binaries link dynamically against glibc and need at least the newest
# GLIBC_x.y symbol version they reference, which is the build host's glibc for some symbols
# (Rust's std references pidfd_spawnp@GLIBC_2.39 weakly when built on glibc 2.39, and the
# loader still refuses an older glibc). The requirement is written into VERSION
# (`glibc_min=`), install.sh refuses an older host, and --max-glibc fails the build above a
# limit. --build-image runs only the cargo build inside that container image (offline,
# `--network none`, the same source, cargo and rustup folders mounted at the same paths), so
# the binaries link against the image's glibc: deploy/bundle/build-image.Dockerfile
# (Rocky Linux 9, glibc 2.34) covers RHEL 9, Debian 12 and Ubuntu 24.04 (tested) and 22.04.
#
# Signing key: passed in at build time, never read from the repository (D-09: release-key
# custody is a founder decision). Without --key a throwaway TEST key is generated in a
# temporary folder and its public key is written next to the bundle as TEST-KEY.pub; such a
# bundle is for tests only.
#
# Reproducibility: --locked builds, SOURCE_DATE_EPOCH (default: the last commit's time),
# --remap-path-prefix for the source and cargo folders, codegen-units = 1 (workspace release
# profile), deterministic SBOM/VEX/tar (sorted, fixed owner and times, gzip -n). With a fixed
# key, builds from empty target folders and from checkouts at different absolute paths gave
# the same archive on one machine, with and without --build-image (deploy/README.md).
# Network: none beyond what the Rust and pnpm caches already need (`--offline` for cargo-deny).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
OUT="$ROOT/dist"
KEY=""
SKIP_BUILD=0
BUILD_IMAGE=""
MAX_GLIBC=""
while [ $# -gt 0 ]; do
    case "$1" in
        --key) KEY="${2:?--key needs a file}"; shift 2 ;;
        --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
        --skip-build) SKIP_BUILD=1; shift ;;
        --build-image) BUILD_IMAGE="${2:?--build-image needs an image}"; shift 2 ;;
        --max-glibc) MAX_GLIBC="${2:?--max-glibc needs a version}"; shift 2 ;;
        *) echo "build-bundle: unknown argument $1" >&2; exit 2 ;;
    esac
done
case "$OUT" in /*) ;; *) OUT="$ROOT/$OUT" ;; esac

export SOURCE_DATE_EPOCH="${SOURCE_DATE_EPOCH:-$(git log -1 --format=%ct)}"
COMMIT=$(git rev-parse HEAD)
if [ -n "$(git status --porcelain --untracked-files=no)" ]; then
    COMMIT="$COMMIT+modified"
fi
TARGET=$(rustc -vV | sed -n 's/^host: //p')
VERSION=$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)
NAME="logicproof-$VERSION-$TARGET"
BT="$ROOT/target/bundle"            # separate target folder: release flags differ from `just build-release`
# A container build links against another glibc: its own target folder, so that cargo never
# reuses binaries linked on the host (or in another image).
[ -z "$BUILD_IMAGE" ] || BT="$ROOT/target/bundle-image-$(printf '%s' "$BUILD_IMAGE" | tr -c 'A-Za-z0-9._-' '_')"
REL="$BT/$TARGET/release"
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
RUSTUP_HOME_DIR="${RUSTUP_HOME:-$HOME/.rustup}"
log() { printf 'bundle: %s\n' "$*"; }

if [ "$SKIP_BUILD" -eq 0 ]; then
    log "building release binaries for $TARGET (SOURCE_DATE_EPOCH=$SOURCE_DATE_EPOCH)${BUILD_IMAGE:+ in container image $BUILD_IMAGE}"
    REMAP="--remap-path-prefix=$ROOT=/build/logicproof --remap-path-prefix=$CARGO_HOME_DIR=/build/cargo"
    CARGO_ARGS=(build --release --locked --target "$TARGET" --target-dir "$BT" -p lp-server -p lp-analyzer -p lp-cli)
    if [ -n "$BUILD_IMAGE" ]; then
        # Dependencies must already be in the cargo cache (`cargo fetch --locked` on the host).
        docker run --rm --network none --user "$(id -u):$(id -g)" \
            -v "$ROOT:$ROOT" -v "$CARGO_HOME_DIR:$CARGO_HOME_DIR" -v "$RUSTUP_HOME_DIR:$RUSTUP_HOME_DIR" \
            -w "$ROOT" -e HOME=/tmp -e CARGO_HOME="$CARGO_HOME_DIR" -e RUSTUP_HOME="$RUSTUP_HOME_DIR" \
            -e PATH="$CARGO_HOME_DIR/bin:/usr/bin:/bin" -e SOURCE_DATE_EPOCH -e CARGO_INCREMENTAL=0 \
            -e RUSTFLAGS="$REMAP" "$BUILD_IMAGE" cargo "${CARGO_ARGS[@]}" --offline
    else
        RUSTFLAGS="$REMAP" cargo "${CARGO_ARGS[@]}"
    fi
    log "building the web app"
    pnpm install --frozen-lockfile --offline >/dev/null
    pnpm --filter @logicproof/web build >/dev/null
fi
for b in logicproof lp-server lp-analyzer; do
    [ -x "$REL/$b" ] || { echo "bundle: $REL/$b missing (run without --skip-build)" >&2; exit 1; }
done
[ -f apps/web/dist/index.html ] || { echo "bundle: apps/web/dist missing" >&2; exit 1; }

# Newest glibc symbol version the binaries need (see the header).
GLIBC_MIN=""
if command -v readelf >/dev/null 2>&1; then
    GLIBC_MIN=$(for b in logicproof lp-server lp-analyzer; do readelf -V --wide "$REL/$b"; done \
        | grep -o 'Name: GLIBC_[0-9][0-9.]*' | sed 's/.*GLIBC_//' | sort -V | tail -n 1)
fi
if [ -n "$GLIBC_MIN" ]; then
    log "the binaries need glibc $GLIBC_MIN or later on the host (RHEL 9: 2.34, Debian 12: 2.36, Ubuntu 24.04: 2.39)"
    if [ -n "$MAX_GLIBC" ] && [ "$(printf '%s\n%s\n' "$GLIBC_MIN" "$MAX_GLIBC" | sort -V | tail -n 1)" != "$MAX_GLIBC" ]; then
        echo "bundle: the binaries need glibc $GLIBC_MIN, above --max-glibc $MAX_GLIBC: build with --build-image (deploy/bundle/build-image.Dockerfile)" >&2
        exit 1
    fi
else
    log "WARNING: readelf (binutils) not found: glibc requirement not recorded"
fi

mkdir -p "$OUT"
STAGE=$(mktemp -d "$OUT/.stage.XXXXXX")
KEYTMP=""
cleanup() { rm -rf "$STAGE"; [ -z "$KEYTMP" ] || rm -rf "$KEYTMP"; }
trap cleanup EXIT
B="$STAGE/$NAME"
mkdir -p "$B"/{bin,web,locales,config,systemd,sbom,vex,backup}

install -m 0755 "$REL/logicproof" "$REL/lp-server" "$REL/lp-analyzer" "$B/bin/"
cp -R apps/web/dist/. "$B/web/"
cp -R locales/. "$B/locales/"
install -m 0644 deploy/bundle/server.json "$B/config/server.json"
install -m 0644 deploy/bundle/logicproof.service "$B/systemd/logicproof.service"
install -m 0755 deploy/bundle/install.sh deploy/bundle/uninstall.sh "$B/"
install -m 0644 deploy/README.md "$B/README.md"
install -m 0644 LICENSE "$B/LICENSE"
# Backup and restore tools (deploy/backup/README.md; FR-084): scripts and the timer example.
install -m 0755 deploy/backup/lp-backup.sh deploy/backup/lp-restore.sh "$B/backup/"
install -m 0644 deploy/backup/backup-check.py deploy/backup/README.md \
    deploy/backup/logicproof-backup.service deploy/backup/logicproof-backup.timer "$B/backup/"
printf 'product=LogicProof\nversion=%s\ntarget=%s\nsource_commit=%s\nsource_date_epoch=%s\n' \
    "$VERSION" "$TARGET" "$COMMIT" "$SOURCE_DATE_EPOCH" > "$B/VERSION"
[ -z "$GLIBC_MIN" ] || printf 'glibc_min=%s\n' "$GLIBC_MIN" >> "$B/VERSION"

log "SBOMs (cargo-cyclonedx, pnpm)"
SB=$(mktemp -d "$OUT/.sbom.XXXXXX")
cargo cyclonedx --manifest-path "$ROOT/Cargo.toml" --format json --describe binaries \
    --spec-version 1.5 --target "$TARGET" --no-build-deps -q
for pair in "crates/lp-cli/logicproof_bin.cdx.json:logicproof" \
            "services/api/lp-server_bin.cdx.json:lp-server" \
            "crates/lp-analyzer/lp-analyzer_bin.cdx.json:lp-analyzer"; do
    src=${pair%%:*}; bin=${pair##*:}
    # Strip build-machine paths (the SBOM content is otherwise unchanged).
    sed -e "s|$ROOT|/build/logicproof|g" -e "s|$CARGO_HOME_DIR|/build/cargo|g" "$src" > "$B/sbom/$bin.cdx.json"
done
find "$ROOT" -name '*.cdx.json' -not -path '*/node_modules/*' -not -path "$OUT/*" -delete
node deploy/bundle/npm-sbom.mjs > "$B/sbom/web.cdx.json"
rm -rf "$SB"

log "VEX skeleton (cargo-deny --offline, cached RustSec database)"
DENY_JSON="$STAGE/deny.json"
set +e
cargo deny --offline --format json check advisories > "$DENY_JSON" 2>&1
DENY_RC=$?
set -e
DB_DIR=$(find "$CARGO_HOME_DIR/advisory-dbs" -mindepth 1 -maxdepth 1 -type d 2>/dev/null | sort | head -n 1 || true)
python3 -I deploy/bundle/make-vex.py --deny-json "$DENY_JSON" --deny-toml deny.toml \
    --db-dir "$DB_DIR" --version "$VERSION" --epoch "$SOURCE_DATE_EPOCH" \
    --tooling "$(cargo deny --version)" > "$B/vex/logicproof.openvex.json"
rm -f "$DENY_JSON"
[ "$DENY_RC" -eq 0 ] || log "WARNING: cargo-deny reported advisories; see vex/logicproof.openvex.json"

# Normalise permissions and times.
find "$B" -type d -exec chmod 0755 {} +
find "$B" -type f ! -path "$B/bin/*" ! -name '*.sh' -exec chmod 0644 {} +
find "$B" -exec touch -h -d "@$SOURCE_DATE_EPOCH" {} +

if [ -z "$KEY" ]; then
    KEYTMP=$(mktemp -d)
    "$REL/logicproof" keygen --out "$KEYTMP/TEST-KEY" >/dev/null
    KEY="$KEYTMP/TEST-KEY.key"
    install -m 0644 "$KEYTMP/TEST-KEY.pub" "$OUT/TEST-KEY.pub"
    log "WARNING: no --key given: signed with a throwaway TEST key ($OUT/TEST-KEY.pub); not a release"
fi
"$REL/logicproof" sign-bundle --key "$KEY" --target "$TARGET" \
    --source-date-epoch "$SOURCE_DATE_EPOCH" --source-commit "$COMMIT" "$B" | sed 's/^/bundle: /'
chmod 0644 "$B/SHA256SUMS" "$B/MANIFEST.dsse.json"
touch -h -d "@$SOURCE_DATE_EPOCH" "$B/SHA256SUMS" "$B/MANIFEST.dsse.json"

TAR="$OUT/$NAME.tar.gz"
tar --sort=name --mtime="@$SOURCE_DATE_EPOCH" --owner=0 --group=0 --numeric-owner \
    --format=gnu -C "$STAGE" -cf - "$NAME" | gzip -n -9 > "$TAR.tmp"
mv "$TAR.tmp" "$TAR"
(cd "$OUT" && sha256sum "$NAME.tar.gz" > "$NAME.tar.gz.sha256")

log "contents:"
(cd "$B" && du -sh bin/* web locales sbom vex config systemd backup 2>/dev/null | sed 's/^/bundle:   /')
log "unpacked $(du -sh "$B" | cut -f1), archive $(du -h "$TAR" | cut -f1): $TAR"
log "sha256 $(cut -d' ' -f1 "$TAR.sha256")"
