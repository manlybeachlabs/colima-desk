#!/bin/bash
# Remakes packaging/icons/hicolor/<size>/apps/cx.castle.colima-desk.png (16 to 512) from the app icon assets/colima-desk.png (512 px). Needs ImageMagick.
set -euo pipefail
cd "$(dirname "$0")/.."
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "packaging/icons/hicolor/${s}x${s}/apps"
  convert assets/colima-desk.png -filter Lanczos -resize "${s}x${s}" -strip "packaging/icons/hicolor/${s}x${s}/apps/cx.castle.colima-desk.png"
done
