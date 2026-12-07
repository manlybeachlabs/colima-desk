#!/bin/bash
# Builds ".build/app/Colima Desk.app" (copied from Castle's build-app.sh, cut down): the ColimaDesk executable, `cdesk` beside it in
# Contents/MacOS, signed ad hoc (`codesign --sign -`). Signing with a real identity comes later.
# Bundle id (D-036): cx.castle.colima-desk.test by default, the app every smoke, live and real run launches (smoke.py refuses any other
# id), so whatever AppKit or SwiftUI writes for it (the status item's `NSStatusItem VisibleCC Item-0`) never lands in the real domain.
# Only the build handed to a person gets the real id cx.castle.colima-desk.app, with --release-id.
#   Scripts/build-app.sh --debug                   # debug build, test id (the gate's build)
#   Scripts/build-app.sh --release                 # release configuration, still ad hoc signed, test id
#   Scripts/build-app.sh --release --release-id    # the build for a person: real id cx.castle.colima-desk.app
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
CONFIG=debug
APP_ID="cx.castle.colima-desk.test"
for argument in "$@"; do
  case "$argument" in
    --debug) CONFIG=debug ;;
    --release) CONFIG=release ;;
    --release-id) APP_ID="cx.castle.colima-desk.app" ;;
    *) echo "usage: Scripts/build-app.sh [--debug|--release] [--release-id]" >&2; exit 2 ;;
  esac
done
APP="$ROOT/.build/app/Colima Desk.app"
VERSION="$(cat "$ROOT/VERSION" 2>/dev/null || echo 0.1.0)"
# The build number (About's "Version 0.2.1 (642)"): the count of commits on this checkout's branch.
BUILD="$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || echo 1)"

echo "== swift build -c $CONFIG (ColimaDesk, cdesk)"
nice -n 10 swift build --scratch-path .build -j 4 -c "$CONFIG" --product ColimaDesk 2>&1 | tail -1
nice -n 10 swift build --scratch-path .build -j 4 -c "$CONFIG" --product cdesk 2>&1 | tail -1
BIN="$(swift build --scratch-path .build -c "$CONFIG" --show-bin-path)"

python3 Scripts/clean.py rm "$APP" >/dev/null
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN/ColimaDesk" "$APP/Contents/MacOS/ColimaDesk"
cp "$BIN/cdesk" "$APP/Contents/MacOS/cdesk"
# The app icon (the brand kit's llama on white, rebuilt from its AppIcon.iconset with iconutil: every size from 16 to 1024).
cp "$ROOT/Sources/ColimaDesk/AppIcon/ColimaDesk.icns" "$APP/Contents/Resources/ColimaDesk.icns"
# SwiftPM resource bundles of the linked targets (CastleDesign's brand art: the icon for About and first run, the menu bar template).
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
  <key>CFBundleIconFile</key><string>ColimaDesk</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleShortVersionString</key><string>$VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>DeskProjectURL</key><string>${DESK_PROJECT_URL:-}</string>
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
