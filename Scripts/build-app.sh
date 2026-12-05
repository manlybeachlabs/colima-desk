#!/bin/bash
# Builds ".build/app/Colima Desk.app" (copied from Castle's build-app.sh, cut down): the ColimaDesk executable, `cdesk` beside it in
# Contents/MacOS, bundle id cx.castle.colima-desk.app, signed ad hoc (`codesign --sign -`). Signing with a real identity comes later.
#   Scripts/build-app.sh --debug      # debug build (the only mode for now)
#   Scripts/build-app.sh --release    # release configuration, still ad hoc signed
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
CONFIG=debug
for argument in "$@"; do
  case "$argument" in
    --debug) CONFIG=debug ;;
    --release) CONFIG=release ;;
    *) echo "usage: Scripts/build-app.sh [--debug|--release]" >&2; exit 2 ;;
  esac
done
APP_ID="cx.castle.colima-desk.app"
APP="$ROOT/.build/app/Colima Desk.app"
VERSION="$(cat "$ROOT/VERSION" 2>/dev/null || echo 0.1.0)"

echo "== swift build -c $CONFIG (ColimaDesk, cdesk)"
nice -n 10 swift build --scratch-path .build -j 4 -c "$CONFIG" --product ColimaDesk 2>&1 | tail -1
nice -n 10 swift build --scratch-path .build -j 4 -c "$CONFIG" --product cdesk 2>&1 | tail -1
BIN="$(swift build --scratch-path .build -c "$CONFIG" --show-bin-path)"

python3 Scripts/clean.py rm "$APP" >/dev/null
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN/ColimaDesk" "$APP/Contents/MacOS/ColimaDesk"
cp "$BIN/cdesk" "$APP/Contents/MacOS/cdesk"
# SwiftPM resource bundles of the linked targets (if any).
for bundle in "$BIN"/*.bundle; do
  [[ -e "$bundle" ]] && cp -R "$bundle" "$APP/Contents/Resources/"
done
cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>$APP_ID</string>
  <key>CFBundleName</key><string>Colima Desk</string>
  <key>CFBundleDisplayName</key><string>Colima Desk</string>
  <key>CFBundleExecutable</key><string>ColimaDesk</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>26.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST
codesign --force --sign - "$APP/Contents/MacOS/cdesk"
codesign --force --sign - --identifier "$APP_ID" "$APP"
codesign --verify --strict "$APP"
echo "built $APP ($CONFIG, $APP_ID, ad hoc signed)"
