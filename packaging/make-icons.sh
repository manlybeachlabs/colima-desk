#!/bin/bash
# Remakes packaging/icons/hicolor/<size>/apps/cx.castle.colima-desk.png (16 to 512) from the Swift app's AppIcon (512 px). Needs ImageMagick.
set -euo pipefail
cd "$(dirname "$0")/.."
for s in 16 24 32 48 64 128 256 512; do
  mkdir -p "packaging/icons/hicolor/${s}x${s}/apps"
  convert Sources/CastleDesign/Resources/AppIcon*2x.png -filter Lanczos -resize "${s}x${s}" -strip "packaging/icons/hicolor/${s}x${s}/apps/cx.castle.colima-desk.png"
done
