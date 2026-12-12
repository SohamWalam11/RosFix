#!/usr/bin/env bash
# Builds the dashboard web app (dashboard-ui/, Leptos + rust-ui + Tailwind) and copies the
# bundle into crates/ros2-safety-lint/assets/dashboard/user/, where rosfix embeds it into
# every dashboard page. Run after changing dashboard-ui/; the result is committed.
#
# Requires trunk (cargo install trunk --locked) and the wasm32-unknown-unknown target.
# Trunk downloads the pinned Tailwind CLI on first use.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
APP="$ROOT/dashboard-ui"
OUT="$ROOT/crates/ros2-safety-lint/assets/dashboard"
WORK="${WORK:-$ROOT/target/dashboard-ui}"

build() {
  local name="$1"; shift
  local dist="$WORK/$name"
  (cd "$APP" && trunk build --release --dist "$dist" "$@")
  mkdir -p "$OUT/$name"
  # The page must name no external URL, not even in a comment: drop the comment lines
  # that carry one (a reference link in the wasm-bindgen glue, the Tailwind banner).
  grep -v '^[[:space:]]*// https\?://' "$dist/rosfix-dashboard-ui.js" > "$OUT/$name/app.js"
  sed -e 's#/\*![^*]*https\?://[^*]*\*/##' "$dist/tailwind.css" > "$OUT/$name/app.css"
  gzip -9n -c "$dist/rosfix-dashboard-ui_bg.wasm" > "$OUT/$name/app.wasm.gz"
  if grep -l 'https\?://' "$OUT/$name/app.js" "$OUT/$name/app.css"; then
    echo "error: the $name bundle names an external URL" >&2
    exit 1
  fi
  printf '%-6s js %7d  css %7d  wasm.gz %7d bytes\n' "$name" \
    "$(wc -c < "$OUT/$name/app.js")" "$(wc -c < "$OUT/$name/app.css")" "$(wc -c < "$OUT/$name/app.wasm.gz")"
}

build user
