#!/usr/bin/env bash
# The Zeph logo in the other accent colours (Settings -> Look), plus the tray
# icons of every accent. The tray shows 16-32 px, so its logo fills the square
# and has thicker waves. Writes src-tauri/icons/accents and icons/tray*.png.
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
  sed -e 's|x="28" y="28" width="456" height="456" rx="112"|x="10" y="10" width="492" height="492" rx="116"|' \
    -e 's/stroke-width="4[24]"/stroke-width="60"/; s/stroke-width="39"/stroke-width="58"/' \
    "$WORK/$name.svg" > "$WORK/$name-tray.svg"
  sed 's|</svg>|<circle cx="394" cy="118" r="98" fill="#F43F5E" stroke="#0B1220" stroke-width="28"/></svg>|' \
    "$WORK/$name-tray.svg" > "$WORK/$name-unread.svg"
  for variant in "$name" "$name-tray" "$name-unread"; do
    cargo tauri icon "$WORK/$variant.svg" -o "$WORK/$variant" --png 128 < /dev/null
    cp "$WORK/$variant/128x128.png" "$OUT/$variant.png"
  done
done <<'COLOURS'
breeze #67E8F9 #06B6D4 #0EA5E9 #22D3EE
ember #FFB59E #F26B43 #FF8A4C #FF9678
iris #D0C4FF #8F78EE #6E8BFF #B7A4FF
moss #D3F08F #7FB32B #4FB85A #A9D65C
COLOURS
# The default accent's tray icons keep their old place; its logo is the app icon.
mv "$OUT/breeze-tray.png" src-tauri/icons/tray.png
mv "$OUT/breeze-unread.png" src-tauri/icons/tray-unread.png
rm "$OUT/breeze.png"
