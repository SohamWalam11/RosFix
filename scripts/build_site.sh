#!/usr/bin/env bash
# Builds the website into site/dist.
#
#   scripts/build_site.sh            # release build for GitHub Pages (/RosFix/)
#   SITE_BASE= PUBLIC_URL=/ scripts/build_site.sh   # build for the root of a server
#   SKIP_RELEASES=1 scripts/build_site.sh           # offline: keep the existing releases.json
#
# Needs: rustup targets wasm32-wasip1 and wasm32-unknown-unknown, trunk, python3.
set -euo pipefail
cd "$(dirname "$0")/.."

SITE_BASE="${SITE_BASE-/RosFix}"
PUBLIC_URL="${PUBLIC_URL-/RosFix/}"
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
# MSYS_NO_PATHCONV: Git Bash on Windows would otherwise turn /RosFix/ into a file path.
(cd site && MSYS_NO_PATHCONV=1 SITE_BASE="$SITE_BASE" trunk build --release --public-url "$PUBLIC_URL")
# Every route gets its own index.html, so direct links (/rules, /docs/install, …) are served
# with status 200. 404.html stays as the fallback for anything else; the app routes it itself.
cp site/dist/index.html site/dist/404.html
python3 - <<'EOF'
import json, pathlib, shutil
dist = pathlib.Path("site/dist")
docs = json.loads(pathlib.Path("site/public/data/catalog.json").read_text(encoding="utf-8"))["docs"]
routes = ["playground", "rules", "docs", "download", "dashboard"]
routes += ["docs/" + d["name"] for d in docs]
for r in routes:
    (dist / r).mkdir(parents=True, exist_ok=True)
    shutil.copyfile(dist / "index.html", dist / r / "index.html")
print(f"{len(routes)} routes")
EOF
touch site/dist/.nojekyll
du -sh site/dist
