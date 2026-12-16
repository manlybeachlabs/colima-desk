#!/bin/bash
# Builds "dist/mac/Colima Desk.app" from one release build of the Rust app: the executable, the app icon (packaging/mac/ColimaDesk.icns), an Info.plist
# with the version and the bundle id cx.castle.colima-desk.app, signed ad hoc (`codesign --sign -`). Nothing is notarized, no Developer ID
# is used and nothing is uploaded: that is the release script's job. Module: docs/backlog/v0.3/15-mac (MAC-002, ops repo).
#   Scripts/package-mac.sh                          # build the release binary, version from VERSION
#   Scripts/package-mac.sh --version 0.3.0-beta.1
#   Scripts/package-mac.sh --binary path/to/colima_desk   # bundle a binary that is already built (build it with COLIMA_DESK_VERSION=<the same
#                                                          # version>, or About shows the version it was built with)
#   Scripts/package-mac.sh --out DIR                # default dist/mac
#   Scripts/package-mac.sh --test-id                # bundle id cx.castle.colima-desk.test, for a throw-away copy that must not touch the real app's
#                                                   # preferences (a check or a picture run)
# Environment: CARGO_TARGET_DIR (where the build goes), JOBS (cargo -j, default 4), DESK_BUILD (the build number; default the commit count).
# It only writes under --out and one temporary folder; it never starts the app or touches the person's Docker, Colima or Kubernetes.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"
APP_ID="cx.castle.colima-desk.app"
VERSION="$(tr -d '[:space:]' < VERSION)"
OUT="$ROOT/dist/mac"
BINARY=""
die() { echo "package-mac: $*" >&2; exit 1; }
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a value}"; shift 2 ;;
    --binary) BINARY="${2:?--binary needs a path}"; shift 2 ;;
    --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
    --test-id) APP_ID="cx.castle.colima-desk.test"; shift ;;
    *) die "usage: Scripts/package-mac.sh [--version X] [--binary PATH] [--out DIR] [--test-id]" ;;
  esac
done
[[ "$(uname -s)" == "Darwin" ]] || die "this script runs on a Mac"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || die "the version is not semver (1.2.3 or 1.2.3-beta.1): $VERSION"
# The Mac wants numbers and dots in CFBundleShortVersionString; the whole version (with its beta) goes in DeskVersion for About and the updater.
SHORT_VERSION="${VERSION%%-*}"
BUILD="${DESK_BUILD:-$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || echo 1)}"
ICON="$ROOT/packaging/mac/ColimaDesk.icns"
[[ -f "$ICON" ]] || die "the app icon is not found: $ICON"

# --- the release build ---------------------------------------------------------------------------------------------------------------------
if [[ -z "$BINARY" ]]; then
  echo "== cargo build --release -p colima_desk"
  # The binary says the version it is packaged as (About, Settings, the updater): desk_ui reads COLIMA_DESK_VERSION when it is built.
  # About shows the build (the commit) beside the version (R07 old-3).
  COLIMA_DESK_BUILD="${COLIMA_DESK_BUILD:-$(git rev-parse --short HEAD 2>/dev/null || echo unknown)}" \
    COLIMA_DESK_VERSION="$VERSION" nice -n 10 cargo build --release -p colima_desk -j "${JOBS:-4}"
  TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
  BINARY="$TARGET/release/colima_desk"
fi
[[ -x "$BINARY" ]] || die "the binary is not found: $BINARY"
file -b "$BINARY" | grep -q "Mach-O" || die "not a Mac binary: $BINARY"

# --- the bundle ----------------------------------------------------------------------------------------------------------------------------
APP="$OUT/Colima Desk.app"
mkdir -p "$OUT"
# Only ever a bundle of this name: the one folder this script deletes.
[[ "$(basename "$APP")" == "Colima Desk.app" ]] || die "refusing to replace $APP"
[[ ! -e "$APP" ]] || rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
install -m 755 "$BINARY" "$APP/Contents/MacOS/ColimaDesk"
strip -x "$APP/Contents/MacOS/ColimaDesk" 2>/dev/null || echo "(strip failed: the binary keeps its symbols)"
cp "$ICON" "$APP/Contents/Resources/ColimaDesk.icns"
python3 "$ROOT/Scripts/notices.py" --check >/dev/null || die "THIRD-PARTY-NOTICES.md is out of date: run python3 Scripts/notices.py"
cp "$ROOT/THIRD-PARTY-NOTICES.md" "$APP/Contents/Resources/THIRD-PARTY-NOTICES.md"
cp "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE.txt"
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
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleShortVersionString</key><string>$SHORT_VERSION</string>
  <key>CFBundleVersion</key><string>$BUILD</string>
  <key>DeskVersion</key><string>$VERSION</string>
  <key>LSApplicationCategoryType</key><string>public.app-category.developer-tools</string>
  <key>LSMinimumSystemVersion</key><string>26.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>NSHumanReadableCopyright</key><string>MIT License. Colima Desk.</string>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist" >/dev/null || die "Info.plist is not valid"

# --- ad hoc signature (no Developer ID, no hardened runtime, no notarization) ---------------------------------------------------------------
codesign --force --sign - --timestamp=none "$APP" 2>&1 | sed 's/^/codesign: /'
codesign --verify --strict "$APP" || die "the signature does not verify"
[[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/Contents/Info.plist")" == "$APP_ID" ]] || die "bundle id mismatch"
echo "== $APP"
echo "   id $APP_ID, version $VERSION (build $BUILD), ad hoc signed"
du -sh "$APP" | sed 's/^/   size /'
