#!/usr/bin/env bash
# Builds the website into site/dist.
#
#   scripts/build_site.sh            # release build for GitHub Pages (/ros2-safety-lint/)
#   SITE_BASE= PUBLIC_URL=/ scripts/build_site.sh   # build for the root of a server
#   SKIP_RELEASES=1 scripts/build_site.sh           # offline: keep the existing releases.json
#
# Needs: rustup targets wasm32-wasip1 and wasm32-unknown-unknown, trunk, python3.
set -euo pipefail
cd "$(dirname "$0")/.."

SITE_BASE="${SITE_BASE-/ros2-safety-lint}"
PUBLIC_URL="${PUBLIC_URL-/ros2-safety-lint/}"
JOBS="${JOBS:-2}"
TARGET_DIR="${CARGO_TARGET_DIR:-target}"

echo "==> rosfix for the playground (wasm32-wasip1, no C++ and no line editor)"
cargo build --release -j "$JOBS" -p rosfix --bin rosfix \
  --no-default-features --features cli --target wasm32-wasip1
cp "$TARGET_DIR/wasm32-wasip1/release/rosfix.wasm" site/public/rosfix.wasm
if command -v wasm-opt >/dev/null; then
  wasm-opt -Oz --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext \
    site/public/rosfix.wasm -o site/public/rosfix.wasm
fi

echo "==> rule, agent and manual catalog"
(cd site && cargo run --release -j "$JOBS" -p site-catalog -- public/data/catalog.json)

if [ -z "${SKIP_RELEASES:-}" ]; then
  echo "==> published versions"
  python3 scripts/site_releases.py site/public/data/releases.json
fi
test -f site/public/data/releases.json || { echo "site/public/data/releases.json is missing" >&2; exit 1; }

echo "==> site"
# MSYS_NO_PATHCONV: Git Bash on Windows would otherwise turn /ros2-safety-lint/ into a file path.
(cd site && MSYS_NO_PATHCONV=1 SITE_BASE="$SITE_BASE" trunk build --release --public-url "$PUBLIC_URL")
# GitHub Pages serves 404.html for unknown paths: the app then routes /rules, /docs/… itself.
cp site/dist/index.html site/dist/404.html
touch site/dist/.nojekyll
du -sh site/dist
