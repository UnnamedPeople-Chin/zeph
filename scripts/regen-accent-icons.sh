#!/usr/bin/env bash
# The Zeph logo in the other accent colours (Settings -> Look), plus the tray and
# notification icons of every accent and the exe's icon.ico. Up to 32 px the logo
# fills the square and has thicker waves. Writes src-tauri/icons/accents,
# icons/tray*.png, icons/toast.png and icons/icon.ico.
# Requires: cargo tauri (tauri-cli v2) and node. The badge is drawn in the SVG.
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
    cargo tauri icon "$WORK/$variant.svg" -o "$WORK/$variant" --png 40,128,256 < /dev/null
    cp "$WORK/$variant/128x128.png" "$OUT/$variant.png"
  done
  cp "$WORK/$name/256x256.png" "$OUT/$name.png"
  # Notifications show 16-32 px; from 40 px Windows scales cleanly.
  cp "$WORK/$name-tray/40x40.png" "$OUT/$name-toast.png"
done <<'COLOURS'
breeze #67E8F9 #06B6D4 #0EA5E9 #22D3EE
ember #FFB59E #F26B43 #FF8A4C #FF9678
iris #D0C4FF #8F78EE #6E8BFF #B7A4FF
moss #D3F08F #7FB32B #4FB85A #A9D65C
COLOURS
# The default accent's tray icons keep their old place; its logo is the app icon.
mv "$OUT/breeze-tray.png" src-tauri/icons/tray.png
mv "$OUT/breeze-unread.png" src-tauri/icons/tray-unread.png
mv "$OUT/breeze-toast.png" src-tauri/icons/toast.png
rm "$OUT/breeze.png"

# icon.ico with the sizes Windows asks for at 100, 125, 150 and 200 % scaling.
# 32 px first: tauri reads the first one in development.
cargo tauri icon "$WORK/breeze-tray.svg" -o "$WORK/ico-small" --png 16,20,24,30,32 < /dev/null
cargo tauri icon "$SVG" -o "$WORK/ico-large" --png 36,40,48,60,64,72,96,128,256 < /dev/null
node - "$WORK" src-tauri/icons/icon.ico <<'NODE'
const fs = require("fs");
const [work, out] = process.argv.slice(2);
const frames = [["small", [32, 16, 20, 24, 30]], ["large", [36, 40, 48, 60, 64, 72, 96, 128, 256]]]
  .flatMap(([art, sizes]) => sizes.map((n) => [n, fs.readFileSync(`${work}/ico-${art}/${n}x${n}.png`)]));
const head = Buffer.alloc(6 + 16 * frames.length);
head.writeUInt16LE(1, 2);
head.writeUInt16LE(frames.length, 4);
let at = head.length;
frames.forEach(([n, png], i) => {
  const e = 6 + 16 * i;
  head[e] = head[e + 1] = n % 256;
  head.writeUInt16LE(1, e + 4);
  head.writeUInt16LE(32, e + 6);
  head.writeUInt32LE(png.length, e + 8);
  head.writeUInt32LE(at, e + 12);
  at += png.length;
});
fs.writeFileSync(out, Buffer.concat([head, ...frames.map((f) => f[1])]));
NODE
