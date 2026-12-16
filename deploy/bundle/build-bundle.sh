#!/usr/bin/env bash
# Builds the offline single-host bundle (ADR-0012; deploy/README.md):
#   dist/logicproof-<version>-<target>.tar.gz   (+ .sha256)
# containing the release binaries (logicproof, lp-server, lp-analyzer), the built web app,
# locales, default configuration, systemd unit, install/uninstall scripts, CycloneDX SBOMs
# (Rust per binary, npm for the web app), an OpenVEX skeleton, SHA256SUMS and the signed
# manifest MANIFEST.dsse.json.
#
# Usage: deploy/bundle/build-bundle.sh [--key <release private key>] [--out <dir>] [--skip-build]
#
# Signing key: passed in at build time, never read from the repository (D-09: release-key
# custody is a founder decision). Without --key a throwaway TEST key is generated in a
# temporary folder and its public key is written next to the bundle as TEST-KEY.pub; such a
# bundle is for tests only.
#
# Reproducibility: --locked builds, SOURCE_DATE_EPOCH (default: the last commit's time),
# --remap-path-prefix for the source and cargo folders, codegen-units = 1 (workspace release
# profile), deterministic SBOM/VEX/tar (sorted, fixed owner and times, gzip -n). Only the
# packaging step has been shown to be byte-reproducible on one machine (deploy/README.md).
# Network: none beyond what the Rust and pnpm caches already need (`--offline` for cargo-deny).
set -euo pipefail

ROOT=$(cd "$(dirname "$0")/../.." && pwd)
cd "$ROOT"
OUT="$ROOT/dist"
KEY=""
SKIP_BUILD=0
while [ $# -gt 0 ]; do
    case "$1" in
        --key) KEY="${2:?--key needs a file}"; shift 2 ;;
        --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
        --skip-build) SKIP_BUILD=1; shift ;;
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
REL="$BT/$TARGET/release"
CARGO_HOME_DIR="${CARGO_HOME:-$HOME/.cargo}"
log() { printf 'bundle: %s\n' "$*"; }

if [ "$SKIP_BUILD" -eq 0 ]; then
    log "building release binaries for $TARGET (SOURCE_DATE_EPOCH=$SOURCE_DATE_EPOCH)"
    RUSTFLAGS="--remap-path-prefix=$ROOT=/build/logicproof --remap-path-prefix=$CARGO_HOME_DIR=/build/cargo" \
        cargo build --release --locked --target "$TARGET" --target-dir "$BT" \
        -p lp-server -p lp-analyzer -p lp-cli
    log "building the web app"
    pnpm install --frozen-lockfile --offline >/dev/null
    pnpm --filter @logicproof/web build >/dev/null
fi
for b in logicproof lp-server lp-analyzer; do
    [ -x "$REL/$b" ] || { echo "bundle: $REL/$b missing (run without --skip-build)" >&2; exit 1; }
done
[ -f apps/web/dist/index.html ] || { echo "bundle: apps/web/dist missing" >&2; exit 1; }

mkdir -p "$OUT"
STAGE=$(mktemp -d "$OUT/.stage.XXXXXX")
KEYTMP=""
cleanup() { rm -rf "$STAGE"; [ -z "$KEYTMP" ] || rm -rf "$KEYTMP"; }
trap cleanup EXIT
B="$STAGE/$NAME"
mkdir -p "$B"/{bin,web,locales,config,systemd,sbom,vex}

install -m 0755 "$REL/logicproof" "$REL/lp-server" "$REL/lp-analyzer" "$B/bin/"
cp -R apps/web/dist/. "$B/web/"
cp -R locales/. "$B/locales/"
install -m 0644 deploy/bundle/server.json "$B/config/server.json"
install -m 0644 deploy/bundle/logicproof.service "$B/systemd/logicproof.service"
install -m 0755 deploy/bundle/install.sh deploy/bundle/uninstall.sh "$B/"
install -m 0644 deploy/README.md "$B/README.md"
install -m 0644 LICENSE "$B/LICENSE"
printf 'product=LogicProof\nversion=%s\ntarget=%s\nsource_commit=%s\nsource_date_epoch=%s\n' \
    "$VERSION" "$TARGET" "$COMMIT" "$SOURCE_DATE_EPOCH" > "$B/VERSION"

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
(cd "$B" && du -sh bin/* web locales sbom vex config systemd 2>/dev/null | sed 's/^/bundle:   /')
log "unpacked $(du -sh "$B" | cut -f1), archive $(du -h "$TAR" | cut -f1): $TAR"
log "sha256 $(cut -d' ' -f1 "$TAR.sha256")"
