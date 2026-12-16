#!/usr/bin/env bash
# Screenshots of the prototype with headless Edge: ./shots.sh name "hash" [width height]
EDGE="/c/Program Files (x86)/Microsoft/Edge/Application/msedge.exe"
DIR="$(cd "$(dirname "$0")" && pwd -W)"
URL="file:///${DIR// /%20}/index.html"
mkdir -p "$(dirname "$0")/shots"
"$EDGE" --headless=new --disable-gpu --hide-scrollbars --force-device-scale-factor=1 \
  --window-size="${3:-1440},${4:-900}" --virtual-time-budget=5000 \
  --user-data-dir="$TEMP/rosfix-proto-edge" \
  --screenshot="$DIR/shots/$1.png" "$URL#static=1&$2" >/dev/null 2>&1
echo "shots/$1.png"
