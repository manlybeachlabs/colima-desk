#!/bin/bash
# Packs the Mac app with Velopack twice (0.3.1-test.1, then 0.3.1-test.2 with --previous) and checks what an update needs from the package:
# UpdateMac in the app, signed like the app (hardened runtime) and runnable; sq.version with the package id and the version; the feed
# releases.osx-stable.json with the full package of test.2 (file, SHA256, size) and its delta; the disk image holds the same app; and the test.1
# app starts (--backend fake, private HOME, closed after 10 s). It uses an ad hoc signature: no identity, no key, no network feed, and
# it never touches the person's Docker, Colima or Kubernetes. It proves the PACKAGE, not an update (that needs the app's start hook).
#   packaging/test/mac-velopack-pack.sh [--binary PATH] [--work DIR] [--keep]
#     --binary PATH  an already built release binary (build it with COLIMA_DESK_VERSION=0.3.1-test.1); both packs use it, so only the
#                    package version differs. Default: the first pack builds it (cargo build --release), the second reuses it.
#     --work DIR     where the packs go (default a new folder under $TMPDIR, removed at the end unless --keep)
# Needs the .NET 8 SDK and vpk of the velopack crate's version (docs/development.md). Runs on a Mac only.
set -euo pipefail
cd "$(dirname "$0")/../.."
ROOT="$PWD"
BINARY=""; WORK=""; KEEP=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --binary) BINARY="${2:?--binary needs a path}"; shift 2 ;;
    --work) WORK="${2:?--work needs a folder}"; shift 2 ;;
    --keep) KEEP=1; shift ;;
    *) echo "usage: packaging/test/mac-velopack-pack.sh [--binary PATH] [--work DIR] [--keep]" >&2; exit 2 ;;
  esac
done
[[ "$(uname -s)" == "Darwin" ]] || { echo "mac-velopack-pack: this test runs on a Mac" >&2; exit 2; }
ID="cx.castle.colima-desk.app"
V1="0.3.1-test.1"; V2="0.3.1-test.2"
fails=0
ok()   { echo "ok   $*"; }
fail() { echo "FAIL $*"; fails=$((fails + 1)); }
check() { local what="$1"; shift; if "$@" >/dev/null 2>&1; then ok "$what"; else fail "$what"; fi; }

if [[ -z "$WORK" ]]; then WORK="$(mktemp -d "${TMPDIR:-/tmp}/mac-velopack-pack.XXXXXX")"; else mkdir -p "$WORK"; WORK="$(cd "$WORK" && pwd)"; fi
APP_PID=""; MNT=""
cleanup() {
  [[ -z "$APP_PID" ]] || kill "$APP_PID" 2>/dev/null || true       # only the process this script started
  [[ -z "$MNT" ]] || hdiutil detach "$MNT" -quiet 2>/dev/null || true
  [[ $KEEP == 1 ]] || rm -rf "$WORK"
}
trap cleanup EXIT
echo "work folder: $WORK"

# --- 1. pack 0.3.1-test.1, then 0.3.1-test.2 against it ---------------------------------------------------------------------------------------
echo "== pack $V1"
if [[ -z "$BINARY" ]]; then
  COLIMA_DESK_BUILD=test Scripts/package-mac.sh --velopack --version "$V1" --out "$WORK/out1" > "$WORK/pack1.log" 2>&1 || { tail -30 "$WORK/pack1.log"; fail "pack $V1"; exit 1; }
  BINARY="${CARGO_TARGET_DIR:-$ROOT/target}/release/colima_desk"
else
  Scripts/package-mac.sh --velopack --version "$V1" --binary "$BINARY" --out "$WORK/out1" > "$WORK/pack1.log" 2>&1 || { tail -30 "$WORK/pack1.log"; fail "pack $V1"; exit 1; }
fi
tail -12 "$WORK/pack1.log"
echo "== pack $V2 (--previous: delta from $V1)"
Scripts/package-mac.sh --velopack --version "$V2" --binary "$BINARY" --out "$WORK/out2" --previous "$WORK/out1/velopack" > "$WORK/pack2.log" 2>&1 || { tail -30 "$WORK/pack2.log"; fail "pack $V2"; exit 1; }
tail -12 "$WORK/pack2.log"
P1="$WORK/out1/velopack"; P2="$WORK/out2/velopack"

# --- 2. the outputs and the feed ---------------------------------------------------------------------------------------------------------------
echo "== outputs"
for f in "Colima-Desk-$V1-macOS-Apple-silicon.dmg" "$ID-$V1-osx-stable-full.nupkg" "releases.osx-stable.json" "$ID-osx-stable-Portable.zip"; do check "$P1/$f exists" test -s "$P1/$f"; done
for f in "Colima-Desk-$V2-macOS-Apple-silicon.dmg" "$ID-$V2-osx-stable-full.nupkg" "$ID-$V2-osx-stable-delta.nupkg" "releases.osx-stable.json" "$ID-osx-stable-Portable.zip"; do check "$P2/$f exists" test -s "$P2/$f"; done
check "assets.osx-stable.json exists" test -s "$P2/assets.osx-stable.json"
FEED_CHECK="$(python3 -I - "$P2" "$ID" "$V1" "$V2" <<'PY'
import hashlib, json, os, sys
d, pid, v1, v2 = sys.argv[1:5]
feed = json.load(open(os.path.join(d, "releases.osx-stable.json"), encoding="utf-8-sig"))
assets = feed["Assets"]
def find(version, kind):
    return [a for a in assets if a["Version"] == version and a["Type"] == kind and a["PackageId"] == pid]
out = []
for version, kind in ((v2, "Full"), (v2, "Delta"), (v1, "Full")):
    found = find(version, kind)
    if len(found) != 1:
        out.append(f"FAIL the feed lists {len(found)} {kind} assets for {version}, not 1")
        continue
    a = found[0]
    path = os.path.join(d, a["FileName"])
    if not os.path.isfile(path):
        out.append(f"FAIL {a['FileName']} (listed in the feed) is not in the folder"); continue
    data = open(path, "rb").read()
    sha = hashlib.sha256(data).hexdigest().upper()
    if sha != a["SHA256"].upper():
        out.append(f"FAIL {kind} {version}: SHA256 in the feed {a['SHA256']} but the file is {sha}")
    elif len(data) != a["Size"]:
        out.append(f"FAIL {kind} {version}: size in the feed {a['Size']} but the file is {len(data)}")
    else:
        out.append(f"ok   the feed lists the {kind} package of {version}: {a['FileName']}, SHA256 {sha[:12]}…, {a['Size']} bytes, both match the file")
print("\n".join(out))
PY
)" || FEED_CHECK="FAIL the feed could not be read"
echo "$FEED_CHECK"; fails=$((fails + $(grep -c '^FAIL' <<<"$FEED_CHECK" || true)))

# --- 3. the app that vpk made (the Portable zip's app) ------------------------------------------------------------------------------------------
echo "== the app from vpk ($V1)"
mkdir -p "$WORK/app1"; ditto -x -k "$P1/$ID-osx-stable-Portable.zip" "$WORK/app1"
APP="$WORK/app1/Colima Desk.app"; MACOS="$APP/Contents/MacOS"
check "UpdateMac is in Contents/MacOS and executable" test -x "$MACOS/UpdateMac"
check "the app's own executable is ColimaDesk" test -x "$MACOS/ColimaDesk"
check "sq.version is in Contents/MacOS" test -s "$MACOS/sq.version"
SQ="$(cat "$MACOS/sq.version" 2>/dev/null || true)"
grep -q "<id>$ID</id>" <<<"$SQ" && ok "sq.version holds the package id $ID" || fail "sq.version has no <id>$ID</id>"
grep -q "<version>$V1</version>" <<<"$SQ" && ok "sq.version holds the version $V1" || fail "sq.version has no <version>$V1</version>"
grep -q "<channel>osx-stable</channel>" <<<"$SQ" && ok "sq.version holds the channel osx-stable" || fail "sq.version has no osx-stable channel"
grep -q "<mainExe>Contents/MacOS/ColimaDesk</mainExe>" <<<"$SQ" && ok "sq.version names the main executable" || fail "sq.version has the wrong mainExe"
UM_VERSION="$("$MACOS/UpdateMac" --version 2>&1 || true)"
EXPECT_VPK="$(sed -n '/^name = "velopack"$/{n;s/^version = "\(.*\)"$/\1/p;q;}' Cargo.lock)"
grep -q "$EXPECT_VPK" <<<"$UM_VERSION" && ok "UpdateMac runs and says $UM_VERSION" || fail "UpdateMac --version says: $UM_VERSION (expected $EXPECT_VPK)"
"$MACOS/UpdateMac" --help >/dev/null 2>&1 && ok "UpdateMac --help runs" || fail "UpdateMac --help does not run"
plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$APP/Contents/Info.plist" 2>/dev/null; }
[[ "$(plist CFBundleIdentifier)" == "$ID" ]] && ok "bundle id $ID kept" || fail "bundle id is $(plist CFBundleIdentifier)"
[[ "$(plist LSMinimumSystemVersion)" == "14.0" ]] && ok "minimum macOS 14.0 kept" || fail "LSMinimumSystemVersion is $(plist LSMinimumSystemVersion)"
# The Swift app's Sparkle refuses an update that drops the key it trusts (the hand-over from 0.2.x needs it).
want_key="$(sed -n 's/^pub const FEED_PUBLIC_KEY_BASE64: &str = "\(.*\)";$/\1/p' "$ROOT/crates/desk_update/src/feed.rs")"
[[ -n "$want_key" && "$(plist SUPublicEDKey)" == "$want_key" ]] && ok "SUPublicEDKey is the update key" || fail "SUPublicEDKey is '$(plist SUPublicEDKey)'"
[[ "$(plist DeskVersion)" == "$V1" ]] && ok "DeskVersion $V1" || fail "DeskVersion is $(plist DeskVersion)"
[[ "$(plist CFBundleExecutable)" == "ColimaDesk" ]] && ok "CFBundleExecutable ColimaDesk" || fail "CFBundleExecutable is $(plist CFBundleExecutable)"
check "codesign --verify --deep --strict" codesign --verify --deep --strict "$APP"
# UpdateMac is signed like the app: the same kind (here ad hoc, with a Developer ID the same identity and team) and the hardened runtime.
sig() { codesign -dvv "$1" 2>&1 | grep -E '^(Signature|Authority|TeamIdentifier)=' | sort | tr '\n' ' '; }
flags() { codesign -dvv "$1" 2>&1 | sed -n 's/.*flags=0x[0-9a-f]*(\(.*\)).*/\1/p'; }
[[ "$(sig "$APP")" == "$(sig "$MACOS/UpdateMac")" ]] && ok "UpdateMac and the app: the same signature kind and team ($(sig "$APP"))" || fail "UpdateMac is signed differently from the app: [$(sig "$MACOS/UpdateMac")] vs [$(sig "$APP")]"
grep -q runtime <<<"$(flags "$APP")" && ok "the app has the hardened runtime ($(flags "$APP"))" || fail "the app has no hardened runtime"
grep -q runtime <<<"$(flags "$MACOS/UpdateMac")" && ok "UpdateMac has the hardened runtime ($(flags "$MACOS/UpdateMac"))" || fail "UpdateMac has no hardened runtime"
check "UpdateMac verifies on its own (--strict)" codesign --verify --strict "$MACOS/UpdateMac"
ENT="$(codesign -d --entitlements - "$APP" 2>&1 | grep -c 'com.apple.security' || true)"
[[ "$ENT" == 0 ]] && ok "no entitlements on the app (as the release Mac signs today)" || fail "the app carries $ENT entitlements"

# --- 4. the disk image holds that app -----------------------------------------------------------------------------------------------------------
echo "== the disk image ($V2)"
MNT="$WORK/mnt"; mkdir -p "$MNT"
if hdiutil attach "$P2/Colima-Desk-$V2-macOS-Apple-silicon.dmg" -readonly -nobrowse -noverify -mountpoint "$MNT" >/dev/null 2>&1; then
  DAPP="$MNT/Colima Desk.app"
  check "the dmg holds Colima Desk.app and an Applications link" test -d "$DAPP" -a -L "$MNT/Applications"
  check "the dmg's app has UpdateMac" test -x "$DAPP/Contents/MacOS/UpdateMac"
  grep -q "<version>$V2</version>" "$DAPP/Contents/MacOS/sq.version" 2>/dev/null && ok "the dmg's app has sq.version $V2" || fail "the dmg's app has no sq.version $V2"
  check "the dmg's app verifies (--deep --strict)" codesign --verify --deep --strict "$DAPP"
  hdiutil detach "$MNT" -quiet && MNT=""
else
  fail "the disk image does not attach"; MNT=""
fi

# --- 5. the test.1 app starts, as before (private HOME, fake world, closed after 10 s) --------------------------------------------------------
echo "== start ($V1, --backend fake, 10 s)"
HOME_DIR="$WORK/home"; mkdir -p "$HOME_DIR/Library" "$WORK/xdg"; chmod 700 "$WORK/xdg"
HOME="$HOME_DIR" XDG_RUNTIME_DIR="$WORK/xdg" "$MACOS/ColimaDesk" --backend fake --world busy-20 > "$WORK/app.log" 2>&1 &
APP_PID=$!
sleep 10
if kill -0 "$APP_PID" 2>/dev/null; then ok "the app is still running after 10 s"; else fail "the app exited within 10 s: $(tail -5 "$WORK/app.log" | tr '\n' ' ')"; fi
kill "$APP_PID" 2>/dev/null || true; wait "$APP_PID" 2>/dev/null || true; APP_PID=""

echo
if [[ $fails == 0 ]]; then echo "MAC VELOPACK PACK OK"; else echo "MAC VELOPACK PACK FAILED: $fails check(s)"; fi
[[ $KEEP == 0 ]] || echo "kept: $WORK"
exit $(( fails > 0 ))
