#!/usr/bin/env bash
# Regenerate all app + tray icons from the single SVG source.
# Requires: cargo tauri (tauri-cli v2) and node.
set -euo pipefail
cd "$(dirname "$0")/.."

SVG="src-tauri/icons/app-icon.svg"

# Full cross-platform app icon set (png sizes, .ico, .icns, Square* logos).
cargo tauri icon "$SVG" -o src-tauri/icons

# macOS menu bar wants a monochrome template image instead of the colour mark.
# Derived from the 512px render of the same SVG; needs only node (no ImageMagick).
node scripts/make-tray-template.mjs

# The tray icons, and the same logo in the other accent colours.
bash scripts/regen-accent-icons.sh

echo "Icons regenerated from $SVG"
