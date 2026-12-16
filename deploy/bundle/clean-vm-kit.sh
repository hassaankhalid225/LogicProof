#!/usr/bin/env bash
# Packs the clean-VM check kit (deploy/CLEAN_VM_RUNBOOK.md): clean-vm-check.sh, smoke.py and the
# SYNTHETIC press fixture, as dist/logicproof-clean-vm-kit.tar.gz. Test material only; it is
# not part of the signed bundle and is not installed.
#
# Usage: deploy/bundle/clean-vm-kit.sh [<out dir>]   (default: dist/)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
OUT="${1:-$ROOT/dist}"
mkdir -p "$OUT"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
K="$STAGE/logicproof-clean-vm-kit"
mkdir -p "$K/fixture"
install -m 0755 "$ROOT/deploy/bundle/clean-vm-check.sh" "$K/"
install -m 0644 "$ROOT/deploy/bundle/smoke.py" "$K/"
"$ROOT/deploy/bundle/make-fixture.sh" "$K/fixture/press"
find "$K" -type d -exec chmod 0755 {} +
find "$K/fixture" -type f -exec chmod 0644 {} +
EPOCH="${SOURCE_DATE_EPOCH:-$(git -C "$ROOT" log -1 --format=%ct)}"
tar --sort=name --mtime="@$EPOCH" --owner=0 --group=0 --numeric-owner --format=gnu \
    -C "$STAGE" -cf - logicproof-clean-vm-kit | gzip -n -9 > "$OUT/logicproof-clean-vm-kit.tar.gz"
echo "clean-vm-kit: $OUT/logicproof-clean-vm-kit.tar.gz"
