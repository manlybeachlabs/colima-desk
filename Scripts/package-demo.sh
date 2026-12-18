#!/bin/bash
# Builds Colima Desk Demo, the app on made-up engines with scenarios to switch between (apps/colima_desk_demo), packaged apart from
# Colima Desk so the app itself carries none of it:
#   on a Mac:   dist/demo/Colima Desk Demo.app (bundle id cx.castle.colima-desk.demo, signed ad hoc)
#   on Linux:   dist/demo/colima-desk-demo-<version>-linux-<arch>.tar.gz (the executable and a README)
#   Scripts/package-demo.sh [--version 0.3.0-demo.1] [--out DIR]
# Environment: CARGO_TARGET_DIR, JOBS (cargo -j, default 4). It writes only under --out; it never starts the app.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"
VERSION="$(tr -d '[:space:]' < VERSION)"
OUT="$ROOT/dist/demo"
die() { echo "package-demo: $*" >&2; exit 1; }
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a value}"; shift 2 ;;
    --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
    *) die "usage: Scripts/package-demo.sh [--version X] [--out DIR]" ;;
  esac
done
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || die "the version is not semver: $VERSION"
echo "== cargo build --release -p colima_desk_demo"
# About shows the build (the commit) beside the version (R07 old-3).
COLIMA_DESK_BUILD="${COLIMA_DESK_BUILD:-$(git rev-parse --short HEAD 2>/dev/null || echo unknown)}" \
  COLIMA_DESK_VERSION="$VERSION" MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}" \
  nice -n 10 cargo build --release -p colima_desk_demo -j "${JOBS:-4}"
BINARY="${CARGO_TARGET_DIR:-$ROOT/target}/release/colima_desk_demo"
[[ -x "$BINARY" ]] || die "the binary is not found: $BINARY"
mkdir -p "$OUT"

if [[ "$(uname -s)" == "Darwin" ]]; then
  ICON="$ROOT/packaging/mac/ColimaDesk.icns"
  [[ -f "$ICON" ]] || die "the app icon is not found"
  APP="$OUT/Colima Desk Demo.app"
  [[ "$(basename "$APP")" == "Colima Desk Demo.app" ]] || die "refusing to replace $APP"
  [[ ! -e "$APP" ]] || rm -rf "$APP"
  mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
  install -m 755 "$BINARY" "$APP/Contents/MacOS/ColimaDeskDemo"
  strip -x "$APP/Contents/MacOS/ColimaDeskDemo" 2>/dev/null || true
  cp "$ICON" "$APP/Contents/Resources/ColimaDesk.icns"
  cp "$ROOT/LICENSE" "$APP/Contents/Resources/LICENSE.txt"
  cat > "$APP/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key><string>cx.castle.colima-desk.demo</string>
  <key>CFBundleName</key><string>Colima Desk Demo</string>
  <key>CFBundleDisplayName</key><string>Colima Desk Demo</string>
  <key>CFBundleExecutable</key><string>ColimaDeskDemo</string>
  <key>CFBundleIconFile</key><string>ColimaDesk</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleInfoDictionaryVersion</key><string>6.0</string>
  <key>CFBundleShortVersionString</key><string>${VERSION%%-*}</string>
  <key>CFBundleVersion</key><string>$(git rev-list --count HEAD 2>/dev/null || echo 1)</string>
  <key>DeskVersion</key><string>$VERSION</string>
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
</dict>
</plist>
PLIST
  plutil -lint "$APP/Contents/Info.plist" >/dev/null || die "Info.plist is not valid"
  codesign --force --sign - --timestamp=none "$APP" 2>&1 | sed 's/^/codesign: /'
  codesign --verify --strict "$APP" || die "the signature does not verify"
  echo "== $APP ($VERSION)"
else
  ARCH="$(uname -m)"
  NAME="colima-desk-demo-$VERSION-linux-$ARCH"
  STAGE="$(mktemp -d)"
  trap 'rm -rf "$STAGE"' EXIT
  mkdir -p "$STAGE/$NAME"
  install -m 755 "$BINARY" "$STAGE/$NAME/colima-desk-demo"
  strip "$STAGE/$NAME/colima-desk-demo" 2>/dev/null || true
  cp "$ROOT/LICENSE" "$STAGE/$NAME/LICENSE.txt"
  cat > "$STAGE/$NAME/README.txt" <<TXT
Colima Desk Demo $VERSION: Colima Desk on made-up engines. Nothing on this computer is read or changed.
Run ./colima-desk-demo. The Scenarios window switches the scenario (Ctrl+Shift+D brings it back); ./colima-desk-demo --list names them,
./colima-desk-demo --scenario <name> starts on one.
TXT
  tar -C "$STAGE" -czf "$OUT/$NAME.tar.gz" "$NAME"
  echo "== $OUT/$NAME.tar.gz"
fi
