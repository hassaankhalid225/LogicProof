#!/usr/bin/env bash
# Writes the smoke-test inputs into <dest>: old/ and new/ (the SYNTHETIC press fixture of
# lp-safety, with one safety-logic edit in new/), register.json and hints.json. Used by
# fresh-install-test.sh and clean-vm-kit.sh; an operator would copy real exports instead.
#
# Usage: deploy/bundle/make-fixture.sh <dest>   (<dest> must not exist yet)
set -euo pipefail
ROOT=$(cd "$(dirname "$0")/../.." && pwd)
DEST="${1:?usage: make-fixture.sh <dest>}"
[ ! -e "$DEST" ] || { echo "make-fixture: $DEST exists" >&2; exit 2; }
mkdir -p "$DEST"
cp -R "$ROOT/crates/lp-safety/tests/projects/press" "$DEST/old"
cp -R "$ROOT/crates/lp-safety/tests/projects/press" "$DEST/new"
sed -i 's/"SafeData".out := #Enable AND "SafeData".release;/"SafeData".out := #Enable OR "SafeData".release;/' \
    "$DEST/new/safety/SafetyMain.s7dcl"
if cmp -s "$DEST/old/safety/SafetyMain.s7dcl" "$DEST/new/safety/SafetyMain.s7dcl"; then
    echo "make-fixture: the fixture edit did not apply" >&2; exit 1
fi
cp "$ROOT/crates/lp-safety/tests/data/press-register.json" "$DEST/register.json"
cp "$ROOT/crates/lp-safety/tests/data/press-hints.json" "$DEST/hints.json"
