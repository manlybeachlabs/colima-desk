#!/bin/bash
# Remakes the app icon's raster files from the brand kit (colima-desk-ops refs/brand-kit, README "macOS icon"): give it the kit's
# macOS/app-icon-1024.png and it writes assets/colima-desk.png (512 px: the About page, the Connection Manager, the first run, the window
# icon) and packaging/icons/hicolor/<size>/apps/cx.castle.colima-desk.png (16 to 512); with no path it remakes the sizes from
# assets/colima-desk.png. The kit's app-icon.svg is copied as it is to assets/colima-desk.svg and the hicolor scalable icon, and its
# ColimaDesk.icns to packaging/mac/. Needs ImageMagick.
#   packaging/make-icons.sh [path/to/app-icon-1024.png]
set -euo pipefail
cd "$(dirname "$0")/.."
source_png="${1:-assets/colima-desk.png}"
if [[ "$source_png" != assets/colima-desk.png ]]; then
  convert "$source_png" -filter Lanczos -resize 512x512 -strip assets/colima-desk.png
fi
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "packaging/icons/hicolor/${s}x${s}/apps"
  convert assets/colima-desk.png -filter Lanczos -resize "${s}x${s}" -strip "packaging/icons/hicolor/${s}x${s}/apps/cx.castle.colima-desk.png"
done
