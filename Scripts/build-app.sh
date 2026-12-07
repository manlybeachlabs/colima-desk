#!/bin/bash
# Builds ".build/app/Colima Desk.app" (copied from Castle's build-app.sh, cut down): the ColimaDesk executable alone in Contents/MacOS,
# signed ad hoc (`codesign --sign -`). Signing with a real identity comes later. `cdesk` is not in the app: it is an internal tool for
# development and tests (docs/cdesk.md), built by `swift build` into .build/<config>/cdesk; a step below fails if it lands in the bundle.
# Bundle id (D-036): cx.castle.colima-desk.test by default, the app every smoke, live and real run launches (smoke.py refuses any other
# id), so whatever AppKit or SwiftUI writes for it (the status item's `NSStatusItem VisibleCC Item-0`) never lands in the real domain.
# Only the build handed to a person gets the real id cx.castle.colima-desk.app, with --release-id.
#   Scripts/build-app.sh --debug                   # debug build, test id (the gate's build)
#   Scripts/build-app.sh --release                 # release configuration, still ad hoc signed, test id
#   Scripts/build-app.sh --release --release-id    # the build for a person: real id cx.castle.colima-desk.app
#
# Updates (Sparkle 2, T10): Sparkle.framework is embedded in Contents/Frameworks (rpath @executable_path/../Frameworks), its XPC
# services left out (the app is not sandboxed: nested code that would never run), its LICENSE in Resources/Sparkle-LICENSE.txt.
# Info.plist gets the feed (UpdateFeed.releaseURL in Sources/ColimaDesk/Updates.swift, the one place it is written) and the public
# key (Resources/sparkle-public-key.txt; the placeholder means "never updates", said below). Only the release id checks on its own;
# a test-id or debug build never starts its updater unless DESK_UPDATE_FEED names a local test feed.
# Signing stays ad hoc here, inside out, never --deep: Autoupdate, Updater.app, Sparkle.framework, then the app. The release
# script (ops repo) signs in the same order with the Developer ID and the hardened runtime.
# Test builds only (never a release: the release id refuses them) may change:
#   DESK_VERSION / DESK_BUILD     the version and build number      DESK_BUNDLE_ID   another test bundle id (a throw-away install)
#   DESK_UPDATE_FEED              http://127.0.0.1:<port>/appcast.xml (adds the local-network exception)
#   DESK_SPARKLE_PUBLIC_KEY       a test key's public half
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
VERSION="${DESK_VERSION:-$(cat "$ROOT/VERSION" 2>/dev/null || echo 0.1.0)}"
# The build number (About's "Version 0.2.1 (642)"): the count of commits on this checkout's branch. Sparkle compares it.
BUILD="${DESK_BUILD:-$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || echo 1)}"
if [[ -n "${DESK_BUNDLE_ID:-}" ]]; then
  [[ "$APP_ID" == "cx.castle.colima-desk.app" ]] && { echo "DESK_BUNDLE_ID is for test builds, not with --release-id" >&2; exit 2; }
  [[ "$DESK_BUNDLE_ID" == cx.castle.colima-desk.* && "$DESK_BUNDLE_ID" != "cx.castle.colima-desk.app" ]] || { echo "DESK_BUNDLE_ID must be cx.castle.colima-desk.<test name>" >&2; exit 2; }
  APP_ID="$DESK_BUNDLE_ID"
fi
if [[ "$APP_ID" == "cx.castle.colima-desk.app" ]] && [[ -n "${DESK_VERSION:-}${DESK_BUILD:-}${DESK_UPDATE_FEED:-}${DESK_SPARKLE_PUBLIC_KEY:-}" ]]; then
  echo "DESK_VERSION, DESK_BUILD, DESK_UPDATE_FEED and DESK_SPARKLE_PUBLIC_KEY are for test builds, not with --release-id" >&2; exit 2
fi

# --- updates: the feed and the key ----------------------------------------------------------------------------------------------------
SPARKLE_PLACEHOLDER_KEY="AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA="   # 32 zero bytes: no signature matches it (Updates.swift)
FEED_URL="${DESK_UPDATE_FEED:-$(sed -n 's/^ *static let releaseURL = "\(.*\)"$/\1/p' Sources/ColimaDesk/Updates.swift)}"
[[ -n "$FEED_URL" ]] || { echo "No feed address: UpdateFeed.releaseURL is not found in Sources/ColimaDesk/Updates.swift" >&2; exit 1; }
ED_KEY="${DESK_SPARKLE_PUBLIC_KEY:-$(grep -v '^#' Resources/sparkle-public-key.txt | tr -d '[:space:]')}"
[[ "$(printf %s "$ED_KEY" | base64 -D 2>/dev/null | wc -c | tr -d ' ')" == 32 ]] || { echo "The update key is not 32 bytes of base64: Resources/sparkle-public-key.txt" >&2; exit 1; }
FEED_IS_LOCAL=0
case "$FEED_URL" in
  http://127.0.0.1[:/]*|http://localhost[:/]*) FEED_IS_LOCAL=1 ;;
  https://*) ;;
  *) echo "The feed must be https (or http://127.0.0.1 for a test build): $FEED_URL" >&2; exit 1 ;;
esac
# Only the release id checks on its own; a test or debug copy only against its local test feed (no network from smoke runs).
AUTO_CHECKS=false
if [[ "$APP_ID" == "cx.castle.colima-desk.app" ]] || [[ $FEED_IS_LOCAL -eq 1 ]]; then AUTO_CHECKS=true; fi

echo "== swift build -c $CONFIG (ColimaDesk)"
nice -n 10 swift build --scratch-path .build -j 4 -c "$CONFIG" --product ColimaDesk 2>&1 | tail -1
BIN="$(swift build --scratch-path .build -c "$CONFIG" --show-bin-path)"

python3 Scripts/clean.py rm "$APP" >/dev/null
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN/ColimaDesk" "$APP/Contents/MacOS/ColimaDesk"
# Sparkle 2 (MIT), from the pinned package: the framework without its XPC services (for sandboxed apps only), its licence unchanged.
SPARKLE_SRC="$BIN/Sparkle.framework"
[[ -d "$SPARKLE_SRC" ]] || SPARKLE_SRC="$(find -L .build/artifacts/sparkle -type d -name Sparkle.framework -path '*macos-arm64*' 2>/dev/null | head -1)"
[[ -d "$SPARKLE_SRC" ]] || { echo "Sparkle.framework is not found: swift build fetches it with the package (Package.swift)" >&2; exit 1; }
mkdir -p "$APP/Contents/Frameworks"
ditto "$SPARKLE_SRC" "$APP/Contents/Frameworks/Sparkle.framework"
python3 Scripts/clean.py rm "$APP/Contents/Frameworks/Sparkle.framework/Versions/B/XPCServices" >/dev/null
python3 Scripts/clean.py rm "$APP/Contents/Frameworks/Sparkle.framework/XPCServices" >/dev/null
cp .build/artifacts/sparkle/Sparkle/LICENSE "$APP/Contents/Resources/Sparkle-LICENSE.txt"
cp "$ROOT/THIRD-PARTY-NOTICES.md" "$APP/Contents/Resources/THIRD-PARTY-NOTICES.md"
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
PB=/usr/libexec/PlistBuddy
# Updates: once a day, downloaded in the background and installed when the app quits (both switches in Settings > General), no system
# profile, a signed feed required, the disk image's signature checked before it is opened.
"$PB" -c "Add :SUFeedURL string $FEED_URL" -c "Add :SUPublicEDKey string $ED_KEY" \
  -c "Add :SUEnableAutomaticChecks bool $AUTO_CHECKS" -c "Add :SUScheduledCheckInterval integer 86400" \
  -c "Add :SUAutomaticallyUpdate bool true" -c "Add :SUAllowsAutomaticUpdates bool true" \
  -c "Add :SUEnableSystemProfiling bool false" -c "Add :SURequireSignedFeed bool true" \
  -c "Add :SUVerifyUpdateBeforeExtraction bool true" "$APP/Contents/Info.plist"
if [[ $FEED_IS_LOCAL -eq 1 ]]; then
  "$PB" -c "Add :NSAppTransportSecurity dict" -c "Add :NSAppTransportSecurity:NSAllowsLocalNetworking bool true" "$APP/Contents/Info.plist"
fi
plutil -lint "$APP/Contents/Info.plist" >/dev/null
if [[ "$ED_KEY" == "$SPARKLE_PLACEHOLDER_KEY" ]]; then
  echo "note: the update key is the placeholder: this build never updates itself (Resources/sparkle-public-key.txt)"
fi
echo "updates: feed $FEED_URL, automatic checks $AUTO_CHECKS"
# Ad hoc, inside out, never --deep (no hardened runtime: its library validation would refuse a framework with no team).
SPK="$APP/Contents/Frameworks/Sparkle.framework"
codesign --force --sign - "$SPK/Versions/B/Autoupdate"
codesign --force --sign - "$SPK/Versions/B/Updater.app"
codesign --force --sign - "$SPK"
codesign --force --sign - --identifier "$APP_ID" "$APP"
codesign --verify --deep --strict "$APP"   # --deep only to verify: everything nested is sealed and valid
# Only the app's own executable ships in Contents/MacOS: `cdesk` is an internal tool for development and tests (docs/cdesk.md), built by
# `swift build` into .build/<config>/cdesk, never put in the app.
shipped="$(ls "$APP/Contents/MacOS")"
[[ "$shipped" == "ColimaDesk" ]] || { echo "FAILED: Contents/MacOS holds more than ColimaDesk (cdesk is not shipped): $(echo $shipped)" >&2; exit 1; }
echo "built $APP ($CONFIG, $APP_ID, version $VERSION ($BUILD), ad hoc signed)"
