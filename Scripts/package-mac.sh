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
#   Scripts/package-mac.sh --test-version           # a test build: with --velopack a pre-release version (0.3.1-test.1) is allowed on the stable channel
#                                                   # (--test-id means the same); without it a version with a "-" part is refused there
#   Scripts/package-mac.sh --velopack               # after the .app, run Velopack's `vpk pack` (osx) on it: the app gets Contents/MacOS/UpdateMac
#                                                   # and sq.version (it can then update itself), and <out>/velopack holds the disk image
#                                                   # Colima-Desk-<version>-macOS-Apple-silicon.dmg (made from that app), the full .nupkg, releases.<channel>.json (the
#                                                   # feed), assets.<channel>.json, RELEASES-<channel>, the Portable zip and the Setup .pkg.
#       --channel NAME           the Velopack channel (default osx-stable; osx-beta): the feed file is releases.NAME.json
#       --previous DIR           a folder of an older --velopack output (its full .nupkg and feed): vpk makes delta packages against it
#       --sign-identity NAME     sign with this Developer ID Application identity (vpk --signAppIdentity: the app and UpdateMac, hardened
#                                runtime, secure timestamp, no entitlements); default is an ad hoc signature (still hardened runtime)
#       --install-identity NAME  Developer ID Installer identity for the Setup .pkg (vpk --signInstallIdentity); default: the .pkg is unsigned
#       --notary-profile NAME    a notarytool keychain profile: vpk notarizes and staples the app (and the .pkg); needs --sign-identity
#       --keychain PATH          the keychain that holds the identities (vpk --keychain)
#       --no-pkg                 do not make the Setup .pkg
#       --notes TEXT             the release notes in the feed (default: Velopack's own, none)
#   VPK_PACK_ID=<id>             the Velopack package id (default: the bundle id). A test uses its own, so Velopack's folders of the real
#                                app (~/Library/Caches/velopack/cx.castle.colima-desk.app) are never shared with it (packaging/test/update-mac.sh)
#   Without --velopack the output is the plain ad hoc signed .app only, as before. The identity and notary options are for the release
#   Mac (ops release/sign-release.sh); nothing here reads a key or a password.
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
TEST_BUILD=0
VELOPACK=0; CHANNEL="osx-stable"; PREVIOUS=""; SIGN_IDENTITY=""; INSTALL_IDENTITY=""; NOTARY_PROFILE=""; KEYCHAIN=""; MAKE_PKG=1; NOTES=""
die() { echo "package-mac: $*" >&2; exit 1; }
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a value}"; shift 2 ;;
    --binary) BINARY="${2:?--binary needs a path}"; shift 2 ;;
    --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
    --test-id) APP_ID="cx.castle.colima-desk.test"; TEST_BUILD=1; shift ;;
    --test-version) TEST_BUILD=1; shift ;;
    --velopack) VELOPACK=1; shift ;;
    --channel) CHANNEL="${2:?--channel needs a name}"; shift 2 ;;
    --previous) PREVIOUS="${2:?--previous needs a folder}"; shift 2 ;;
    --sign-identity) SIGN_IDENTITY="${2:?--sign-identity needs a name}"; shift 2 ;;
    --install-identity) INSTALL_IDENTITY="${2:?--install-identity needs a name}"; shift 2 ;;
    --notary-profile) NOTARY_PROFILE="${2:?--notary-profile needs a profile name}"; shift 2 ;;
    --keychain) KEYCHAIN="${2:?--keychain needs a path}"; shift 2 ;;
    --no-pkg) MAKE_PKG=0; shift ;;
    --notes) NOTES="${2:?--notes needs a text}"; shift 2 ;;
    *) die "usage: Scripts/package-mac.sh [--version X] [--binary PATH] [--out DIR] [--test-id|--test-version] [--velopack [--channel NAME] [--previous DIR] [--sign-identity NAME] [--install-identity NAME] [--notary-profile NAME] [--keychain PATH] [--no-pkg] [--notes TEXT]]" ;;
  esac
done
[[ "$(uname -s)" == "Darwin" ]] || die "this script runs on a Mac"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || die "the version is not semver (1.2.3 or 1.2.3-beta.1): $VERSION"
# The Mac wants numbers and dots in CFBundleShortVersionString; the whole version (with its beta) goes in DeskVersion for About and the updater.
[[ "$CHANNEL" =~ ^osx-[a-z0-9]+$ ]] || die "the Mac channel is osx-<name> (osx-stable, osx-beta): $CHANNEL"
# A pre-release is never published on the stable channel unless it is marked a test build (--test-id or --test-version; updates-S10).
[[ $VELOPACK == 0 ]] || "$ROOT/Scripts/check-release-version.sh" "$VERSION" "$CHANNEL" "$TEST_BUILD" || die "refusing version $VERSION on channel $CHANNEL"
if [[ $VELOPACK == 0 ]]; then
  [[ -z "$SIGN_IDENTITY$INSTALL_IDENTITY$NOTARY_PROFILE$KEYCHAIN$PREVIOUS$NOTES" && "$CHANNEL" == osx-stable && $MAKE_PKG == 1 ]] || die "--channel, --previous, --sign-identity, --install-identity, --notary-profile, --keychain, --no-pkg and --notes go with --velopack"
fi
[[ -z "$NOTARY_PROFILE" || -n "$SIGN_IDENTITY" ]] || die "--notary-profile needs --sign-identity (Apple notarizes only a Developer ID signature)"
[[ -z "$INSTALL_IDENTITY" || -n "$SIGN_IDENTITY" ]] || die "--install-identity goes with --sign-identity"
SHORT_VERSION="${VERSION%%-*}"
BUILD="${DESK_BUILD:-$(git -C "$ROOT" rev-list --count HEAD 2>/dev/null || echo 1)}"
ICON="$ROOT/packaging/mac/ColimaDesk.icns"
[[ -f "$ICON" ]] || die "the app icon is not found: $ICON"

# --- the release build ---------------------------------------------------------------------------------------------------------------------
if [[ -z "$BINARY" ]]; then
  echo "== cargo build --release -p colima_desk"
  # The binary says the version it is packaged as (About, Settings, the updater): desk_ui reads COLIMA_DESK_VERSION when it is built.
  # About shows the build (the commit) beside the version (R07 old-3).
  # MACOSX_DEPLOYMENT_TARGET: the app runs on macOS 14 and later (LSMinimumSystemVersion below); rustc's arm64 default is 11.0, 14.0 states the intent.
  COLIMA_DESK_BUILD="${COLIMA_DESK_BUILD:-$(git rev-parse --short HEAD 2>/dev/null || echo unknown)}" \
    COLIMA_DESK_VERSION="$VERSION" MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}" \
    nice -n 10 cargo build --release -p colima_desk -j "${JOBS:-4}"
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
# SUPublicEDKey: the update key's public half, the one compiled into the app (desk_update::feed). The Rust app does not read it; the Swift
# app's Sparkle (0.2.x) does: it refuses an update whose bundle drops the key it trusts, so the hand-over to this app needs it here.
FEED_KEY="$(sed -n 's/^pub const FEED_PUBLIC_KEY_BASE64: &str = "\(.*\)";$/\1/p' "$ROOT/crates/desk_update/src/feed.rs")"
[[ "$FEED_KEY" =~ ^[A-Za-z0-9+/]{43}=$ ]] || die "the update key is not found in crates/desk_update/src/feed.rs"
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
  <key>LSMinimumSystemVersion</key><string>14.0</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSPrincipalClass</key><string>NSApplication</string>
  <key>SUPublicEDKey</key><string>$FEED_KEY</string>
  <key>NSHumanReadableCopyright</key><string>MIT License. Colima Desk.</string>
</dict>
</plist>
PLIST
plutil -lint "$APP/Contents/Info.plist" >/dev/null || die "Info.plist is not valid"

# --- ad hoc signature (no Developer ID, no hardened runtime, no notarization) ---------------------------------------------------------------
codesign --force --sign - --timestamp=none "$APP" 2>&1 | sed 's/^/codesign: /'
codesign --verify --strict "$APP" || die "the signature does not verify"
[[ "$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$APP/Contents/Info.plist")" == "$APP_ID" ]] || die "bundle id mismatch"
[[ "$(/usr/libexec/PlistBuddy -c 'Print :SUPublicEDKey' "$APP/Contents/Info.plist")" == "$FEED_KEY" ]] || die "SUPublicEDKey is not the update key"
echo "== $APP"
echo "   id $APP_ID, version $VERSION (build $BUILD), ad hoc signed"
du -sh "$APP" | sed 's/^/   size /'

[[ $VELOPACK == 1 ]] || exit 0

# --- Velopack: UpdateMac and sq.version in the app, the full package, the feed, the disk image ---------------------------------------------
# `vpk pack` for the Mac takes the finished .app, copies it, puts UpdateMac (Velopack's updater, the crate `velopack` starts it) and sq.version
# into it, signs the copy again (hardened runtime, with the identity or ad hoc), notarizes it when asked, and writes the packages and the feed.
# vpk must be the version of the `velopack` crate in Cargo.lock: the app talks to the UpdateMac of the same version, and the package
# format of the two must match. Tools: .NET 8 and `dotnet tool install -g vpk --version <that version>` (docs/development.md).
CRATE_VERSION="$(sed -n '/^name = "velopack"$/{n;s/^version = "\(.*\)"$/\1/p;q;}' "$ROOT/Cargo.lock")"
[[ -n "$CRATE_VERSION" ]] || die "the velopack crate is not found in Cargo.lock"
[[ -n "${DOTNET_ROOT:-}" || ! -d "$HOME/.dotnet" ]] || export DOTNET_ROOT="$HOME/.dotnet"
export PATH="$HOME/.dotnet:$HOME/.dotnet/tools:$PATH" DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1
command -v vpk >/dev/null || die "vpk is not installed: dotnet tool install -g vpk --version $CRATE_VERSION (needs the .NET 8 SDK; docs/development.md)"
VPK_VERSION="$(vpk --skip-updates --help 2>&1 | sed -n 's/^  Velopack CLI \([^ ]*\) .*/\1/p' | head -1)"
[[ "$VPK_VERSION" == "$CRATE_VERSION" ]] || die "vpk is $VPK_VERSION but the velopack crate in Cargo.lock is $CRATE_VERSION: dotnet tool update -g vpk --version $CRATE_VERSION"

VOUT="$OUT/velopack"
[[ "$(basename "$VOUT")" == "velopack" ]] || die "refusing to replace $VOUT"
rm -rf "$VOUT"; mkdir -p "$VOUT"
if [[ -n "$PREVIOUS" ]]; then
  [[ -d "$PREVIOUS" ]] || die "--previous is not a folder: $PREVIOUS"
  PREVIOUS="$(cd "$PREVIOUS" && pwd)"
  [[ "$PREVIOUS" != "$VOUT" ]] || die "--previous is the folder this run writes: give a copy of the older output"
  ls "$PREVIOUS"/*-"$CHANNEL"-full.nupkg >/dev/null 2>&1 || die "--previous has no *-$CHANNEL-full.nupkg: $PREVIOUS"
  # vpk reads the older releases from its output folder: the full packages of the channel and the feed that lists them.
  cp "$PREVIOUS"/*-"$CHANNEL"-full.nupkg "$VOUT/"
  for f in "releases.$CHANNEL.json" "RELEASES-$CHANNEL" "assets.$CHANNEL.json"; do [[ ! -f "$PREVIOUS/$f" ]] || cp "$PREVIOUS/$f" "$VOUT/"; done
fi
# The entitlements are none (an empty packaging/mac/ColimaDesk.entitlements; no comment in it, the kernel parser refuses one), as the release Mac signs today; vpk's own default would add JIT and
# "library validation off". Ad hoc is vpk's identity "-" (it still sets the hardened runtime, so the test and the release sign alike).
PACK_ID="${VPK_PACK_ID:-$APP_ID}"
VPK_ARGS=(pack --packId "$PACK_ID" --packVersion "$VERSION" --packDir "$APP" --mainExe ColimaDesk --packTitle "Colima Desk"
  --icon "$ICON" --channel "$CHANNEL" --outputDir "$VOUT" --signEntitlements "$ROOT/packaging/mac/ColimaDesk.entitlements"
  --signAppIdentity "${SIGN_IDENTITY:--}")
[[ $MAKE_PKG == 1 ]] || VPK_ARGS+=(--noInst)
if [[ -n "$NOTES" ]]; then printf '%s\n' "$NOTES" > "$OUT/release-notes.md"; VPK_ARGS+=(--releaseNotes "$OUT/release-notes.md"); fi
[[ -z "$INSTALL_IDENTITY" || $MAKE_PKG == 0 ]] || VPK_ARGS+=(--signInstallIdentity "$INSTALL_IDENTITY")
[[ -z "$NOTARY_PROFILE" ]] || VPK_ARGS+=(--notaryProfile "$NOTARY_PROFILE")
[[ -z "$KEYCHAIN" ]] || VPK_ARGS+=(--keychain "$KEYCHAIN")
echo "== vpk $VPK_VERSION pack $PACK_ID $VERSION (channel $CHANNEL, $([[ -n "$SIGN_IDENTITY" ]] && echo "Developer ID" || echo "ad hoc"))"
vpk '[osx]' --yes --skip-updates "${VPK_ARGS[@]}" 2>&1 | sed 's/^/vpk: /' || die "vpk pack failed"
[[ -f "$VOUT/releases.$CHANNEL.json" ]] || die "vpk made no releases.$CHANNEL.json"
FULL="$(ls "$VOUT"/*-"$VERSION"-"$CHANNEL"-full.nupkg 2>/dev/null | head -1)"
PORTABLE="$(ls "$VOUT"/*-"$CHANNEL"-Portable.zip 2>/dev/null | head -1)"
[[ -f "$FULL" && -f "$PORTABLE" ]] || die "vpk made no full package or Portable zip for $VERSION"

# The disk image holds the app as vpk made it (the Portable zip's app: UpdateMac, sq.version, signed, notarized and stapled when asked).
WORK="$(mktemp -d "${TMPDIR:-/tmp}/package-mac.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT
mkdir -p "$WORK/stage"
ditto -x -k "$PORTABLE" "$WORK/stage"
VAPP="$WORK/stage/Colima Desk.app"
[[ -x "$VAPP/Contents/MacOS/UpdateMac" && -f "$VAPP/Contents/MacOS/sq.version" ]] || die "the app from vpk has no UpdateMac or sq.version"
codesign --verify --deep --strict "$VAPP" || die "the signature of the app from vpk does not verify"
ln -s /Applications "$WORK/stage/Applications"
DMG="$VOUT/Colima-Desk-$VERSION-macOS-Apple-silicon.dmg"
# No Finder window layout: it would need a Finder permission prompt, which nobody can answer in a headless run.
hdiutil create -volname "Colima Desk" -srcfolder "$WORK/stage" -fs HFS+ -format UDZO -imagekey zlib-level=9 -ov "$DMG" 2> >(grep -v "is deprecated" >&2) >/dev/null \
  || die "hdiutil could not make the disk image"
echo "== Velopack output in $VOUT (the disk image is not signed or notarized here: that is the release script's job)"
for f in "$DMG" "$FULL" "$VOUT"/*-"$VERSION"-"$CHANNEL"-delta.nupkg "$VOUT/releases.$CHANNEL.json" "$VOUT/assets.$CHANNEL.json" "$VOUT/RELEASES-$CHANNEL" \
         "$PORTABLE" "$VOUT"/*-"$CHANNEL"-Setup.pkg; do
  [[ -f "$f" ]] && printf '   %-70s %s\n' "${f#"$OUT"/}" "$(du -h "$f" | cut -f1)"
done
true
