#!/usr/bin/env bash
# Builds the static, server-less web demo into tools/static-demo/dist-demo/.
#
# 1. cargo build lp-server, lp-analyzer, lp-cli (debug), unless LP_DEMO_SKIP_CARGO=1;
# 2. capture.py: runs a real lp-server on loopback with SYNTHETIC fixtures in a temp folder,
#    scripts the review journey over HTTP and captures the responses (demo-data.js);
# 3. builds apps/web with Vite and `--base ./` into a temp folder (the committed Vite config
#    and the web sources are not changed);
# 4. assemble.py: copies the build, adds the shim, the data and the demo meta tags.
#
# Re-run after changes to apps/web or the API. Needs: cargo, pnpm (dependencies installed:
# `pnpm install --frozen-lockfile`), python3. No network access beyond 127.0.0.1.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
repo="$(cd "$here/../.." && pwd)"
target="${CARGO_TARGET_DIR:-$repo/target}"
out="${LP_DEMO_OUT:-$here/dist-demo}"

work="$(mktemp -d "${TMPDIR:-/tmp}/lp-static-demo.XXXXXX")"
cleanup() { rm -rf "$work"; }
trap cleanup EXIT

if [[ "${LP_DEMO_SKIP_CARGO:-}" != "1" ]]; then
  (cd "$repo" && cargo build --locked -p lp-server -p lp-analyzer -p lp-cli)
fi

mkdir -p "$work/capture"
python3 -I "$here/capture.py" --repo "$repo" --target "$target" --work "$work/capture" \
  --out "$work/demo-data.js" --files "$work/files"

(cd "$repo" && pnpm --filter @logicproof/web exec vite build --base ./ \
  --outDir "$work/web" --emptyOutDir --logLevel warn)

python3 -I "$here/assemble.py" --web "$work/web" --data "$work/demo-data.js" \
  --files "$work/files" --shim "$here/shim" --out "$out"

echo "static demo: $out"
(cd "$out" && find . -type f -not -path './files/*' | sort | xargs ls -l | awk '{print "  " $5 "\t" $9}')
echo "  $(find "$out/files" -type f | wc -l) captured files in files/: $(du -sh "$out/files" | cut -f1)"
echo "  total: $(du -sh "$out" | cut -f1)"
