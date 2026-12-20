#!/usr/bin/env bash
# The Zeph logo in the other accent colours (Settings -> Look), plus the unread
# tray version of each. Writes only to src-tauri/icons/accents.
# Requires: cargo tauri (tauri-cli v2). The badge is drawn in the SVG.
set -euo pipefail
cd "$(dirname "$0")/.."

SVG="src-tauri/icons/app-icon.svg"
OUT="src-tauri/icons/accents"
WORK="src-tauri/target/accent-icons"
mkdir -p "$OUT" "$WORK"

# Name, then the colours that replace #67E8F9 #06B6D4 #0EA5E9 #22D3EE.
while read -r name light mid deep rim; do
  sed -e "s/#67E8F9/$light/g" -e "s/#06B6D4/$mid/g" -e "s/#0EA5E9/$deep/g" \
    -e "s/#22D3EE/$rim/g" \
    -e 's/stroke-opacity="0.24" stroke-width="6"/stroke-opacity="0.4" stroke-width="10"/' "$SVG" > "$WORK/$name.svg"
  sed 's|</svg>|<circle cx="399" cy="118" r="78" fill="#F43F5E" stroke="#0B1220" stroke-width="24"/></svg>|' \
    "$WORK/$name.svg" > "$WORK/$name-unread.svg"
  for variant in "$name" "$name-unread"; do
    cargo tauri icon "$WORK/$variant.svg" -o "$WORK/$variant" --png 128 < /dev/null
    cp "$WORK/$variant/128x128.png" "$OUT/$variant.png"
  done
done <<'COLOURS'
ember #FFB59E #F26B43 #FF8A4C #FF9678
iris #D0C4FF #8F78EE #6E8BFF #B7A4FF
moss #D3F08F #7FB32B #4FB85A #A9D65C
COLOURS
