#!/bin/bash
# The whole update path (T10, docs/spec-updates.md, CASE-UPD-09 and CASE-UPD-10) with a throw-away test key and a feed on 127.0.0.1:
#   A. a test EdDSA key in a temporary folder (never a real key), sign_update signs and verifies with it
#   B. build N and N+1 (bundle id cx.castle.colima-desk.updatetest, the test key's public half, DESK_UPDATE_FEED on 127.0.0.1),
#      N+1 in a disk image signed with sign_update, a signed appcast with notes, served by python3 -m http.server
#   C. N installed from its own disk image, launched on the in-memory fakes; a feed signed with another key is refused, then a disk image
#      changed after signing (one byte) is refused and N keeps running
#   D. Check for Updates… (the app menu, by Accessibility) shows N+1 and its notes; Install Update, Install and Relaunch; the app that
#      starts is N+1 (its Info.plist and About's version line)
# Accessibility only (Scripts/ui/axdriver.swift): no pointer, no keys. Pictures and the log go to $DESK_MEDIA (default: the sandbox).
# Never part of the gate (it builds the app twice). Nothing outside the sandbox is used but the test's own preferences domain
# (cx.castle.colima-desk.updatetest), removed at the end with `defaults delete`.
#   Scripts/tests/sparkle-update.sh            (exit 0 when every check passes)
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$ROOT"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
SPARKLE_BIN="$ROOT/.build/artifacts/sparkle/Sparkle/bin"
TEST_ID="cx.castle.colima-desk.updatetest"
SANDBOX="$(mktemp -d /private/tmp/desk-sparkle.XXXXXX)"
MEDIA="${DESK_MEDIA:-$SANDBOX/media}"; mkdir -p "$MEDIA"
PASS=0; FAIL=0; SERVER=""; APP_PID=""; OLD_PID=""
ok() { printf 'ok    %s\n' "$*"; PASS=$((PASS + 1)); }
no() { printf 'FAIL  %s\n' "$*"; FAIL=$((FAIL + 1)); }
check() { local what="$1"; shift; if "$@"; then ok "$what"; else no "$what"; fi; }
cleanup() {
  [[ -n "$APP_PID" ]] && kill "$APP_PID" 2>/dev/null
  [[ -n "$OLD_PID" ]] && kill "$OLD_PID" 2>/dev/null
  [[ -n "$SERVER" ]] && kill "$SERVER" 2>/dev/null
  hdiutil detach -quiet "$SANDBOX/mnt" 2>/dev/null
  defaults delete "$TEST_ID" >/dev/null 2>&1
  true
}
trap cleanup EXIT
[[ -x "$SPARKLE_BIN/sign_update" ]] || { echo "Sparkle's tools are not in .build/artifacts (swift package resolve first)"; exit 2; }
AX="$(python3 -I -c 'import sys; sys.path.insert(0, sys.argv[1]); import axlib; print(axlib.binary())' "$ROOT/Scripts/ui")" || { echo "axdriver does not build"; exit 2; }
"$AX" check | grep -q '"trusted":true' || { echo "Accessibility is not granted to this terminal"; exit 2; }

# --- A. the test key ------------------------------------------------------------------------------------------------------------
# Sparkle's generate_keys writes only to the login keychain; the test makes its Ed25519 key with CryptoKit instead: the same 32-byte
# seed (base64) that sign_update --ed-key-file reads, and its public half for SUPublicEDKey.
mkdir -m 700 "$SANDBOX/keys"
cat > "$SANDBOX/keys/make-key.swift" <<'SWIFT'
import CryptoKit
import Foundation
let key = Curve25519.Signing.PrivateKey()
try key.rawRepresentation.base64EncodedString().write(toFile: CommandLine.arguments[1], atomically: true, encoding: .utf8)
print(key.publicKey.rawRepresentation.base64EncodedString())
SWIFT
swiftc -O "$SANDBOX/keys/make-key.swift" -o "$SANDBOX/keys/make-key" 2>/dev/null || { echo "the key tool does not compile"; exit 2; }
# The windows on screen of a process (for the pictures; the driver's windowid lists hidden ones too).
cat > "$SANDBOX/winids.swift" <<'SWIFT'
import CoreGraphics
import Foundation
let pid = Int32(CommandLine.arguments[1])!
let list = (CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]]) ?? []
for w in list where (w[kCGWindowOwnerPID as String] as? Int32) == pid && ((w[kCGWindowLayer as String] as? Int) ?? 99) < 20 {   // normal windows and modal panels (an alert), not the menu bar
    let b = w[kCGWindowBounds as String] as? [String: Any] ?? [:]
    if ((b["Width"] as? Double) ?? 0) > 200, let n = w[kCGWindowNumber as String] as? Int { print(n) }
}
SWIFT
swiftc -O "$SANDBOX/winids.swift" -o "$SANDBOX/winids" 2>/dev/null || { echo "the window list tool does not compile"; exit 2; }
PUB="$("$SANDBOX/keys/make-key" "$SANDBOX/keys/test.key")"; chmod 600 "$SANDBOX/keys/test.key"
OTHER_PUB="$("$SANDBOX/keys/make-key" "$SANDBOX/keys/other.key")"
echo hello > "$SANDBOX/x"; SIG="$("$SPARKLE_BIN/sign_update" -p --ed-key-file "$SANDBOX/keys/test.key" "$SANDBOX/x")"
check "A1 the test key signs and verifies with Sparkle's sign_update" "$SPARKLE_BIN/sign_update" --verify --ed-key-file "$SANDBOX/keys/test.key" "$SANDBOX/x" "$SIG"
check "A2 the public half is 32 bytes and not the other key's" bash -c '[ "$(printf %s "$1" | base64 -D | wc -c | tr -d " ")" = 32 ] && [ "$1" != "$2" ]' _ "$PUB" "$OTHER_PUB"

# --- B. two builds, a disk image, a signed feed -------------------------------------------------------------------------------------
PORT="$(python3 -I -c 'import socket; s=socket.socket(); s.bind(("127.0.0.1",0)); print(s.getsockname()[1])')"
FEED="http://127.0.0.1:$PORT/appcast.xml"
V_OLD="0.2.90"; B_OLD="90000"; V_NEW="0.2.91"; B_NEW="90001"
build() {   # build <version> <build> <dest folder>
  DESK_BUNDLE_ID="$TEST_ID" DESK_VERSION="$1" DESK_BUILD="$2" DESK_UPDATE_FEED="$FEED" DESK_SPARKLE_PUBLIC_KEY="$PUB" \
    bash Scripts/build-app.sh --debug > "$SANDBOX/build-$2.log" 2>&1 || { tail -20 "$SANDBOX/build-$2.log"; return 1; }
  mkdir -p "$3"; ditto "$ROOT/.build/app/Colima Desk.app" "$3/Colima Desk.app"
}
dmg() {   # dmg <folder with the app> <dmg path>
  hdiutil create -quiet -fs APFS -volname "Colima Desk" -srcfolder "$1" -ov -format UDZO "$2"
}
build "$V_OLD" "$B_OLD" "$SANDBOX/old" || { echo "build N failed"; exit 1; }
build "$V_NEW" "$B_NEW" "$SANDBOX/new" || { echo "build N+1 failed"; exit 1; }
PL="$SANDBOX/old/Colima Desk.app/Contents/Info.plist"
check "B1 build N: test id, the test key, the local feed, automatic checks on, a signed feed required" bash -c '
  [ "$(plutil -extract CFBundleIdentifier raw -o - "$1")" = "$2" ] && [ "$(plutil -extract SUPublicEDKey raw -o - "$1")" = "$3" ] &&
  [ "$(plutil -extract SUFeedURL raw -o - "$1")" = "$4" ] && [ "$(plutil -extract SUEnableAutomaticChecks raw -o - "$1")" = true ] &&
  [ "$(plutil -extract SURequireSignedFeed raw -o - "$1")" = true ] && [ "$(plutil -extract SUScheduledCheckInterval raw -o - "$1")" = 86400 ]' _ "$PL" "$TEST_ID" "$PUB" "$FEED"
check "B2 Sparkle.framework embedded without XPC services, its licence in Resources, the signature holds" bash -c '
  [ -d "$1/Contents/Frameworks/Sparkle.framework" ] && [ ! -e "$1/Contents/Frameworks/Sparkle.framework/Versions/B/XPCServices" ] &&
  [ -f "$1/Contents/Resources/Sparkle-LICENSE.txt" ] && codesign --verify --deep --strict "$1"' _ "$SANDBOX/old/Colima Desk.app"
dmg "$SANDBOX/old" "$SANDBOX/ColimaDesk-$V_OLD.dmg"
mkdir -p "$SANDBOX/feed"; dmg "$SANDBOX/new" "$SANDBOX/feed/ColimaDesk-$V_NEW.dmg"
DMG_NEW="$SANDBOX/feed/ColimaDesk-$V_NEW.dmg"
ENCLOSURE="$("$SPARKLE_BIN/sign_update" --ed-key-file "$SANDBOX/keys/test.key" "$DMG_NEW")"   # sparkle:edSignature="…" length="…"
appcast() {   # appcast <key file> <out>: the feed offering N+1 with its notes, signed with the key
  cat > "$2" <<XML
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle">
  <channel>
    <title>Colima Desk</title>
    <item>
      <title>Colima Desk $V_NEW</title>
      <sparkle:version>$B_NEW</sparkle:version>
      <sparkle:shortVersionString>$V_NEW</sparkle:shortVersionString>
      <sparkle:minimumSystemVersion>26.0</sparkle:minimumSystemVersion>
      <pubDate>$(LC_ALL=C date -u '+%a, %d %b %Y %H:%M:%S +0000')</pubDate>
      <description><![CDATA[<h3>New in $V_NEW</h3><ul><li>Test notes: the update window shows these lines.</li><li>Updates itself with Sparkle.</li></ul>]]></description>
      <enclosure url="http://127.0.0.1:$PORT/ColimaDesk-$V_NEW.dmg" type="application/octet-stream" $ENCLOSURE />
    </item>
  </channel>
</rss>
XML
  "$SPARKLE_BIN/sign_update" --ed-key-file "$1" "$2" >/dev/null
}
appcast "$SANDBOX/keys/test.key" "$SANDBOX/feed/appcast.xml"
check "B3 the feed is signed and verifies with the test key" "$SPARKLE_BIN/sign_update" --verify --ed-key-file "$SANDBOX/keys/test.key" "$SANDBOX/feed/appcast.xml"
check "B4 the disk image verifies with the test key" "$SPARKLE_BIN/sign_update" --verify --ed-key-file "$SANDBOX/keys/test.key" "$DMG_NEW" \
  "$(sed -n 's/.*edSignature="\([^"]*\)".*/\1/p' <<<"$ENCLOSURE")"
cp "$DMG_NEW" "$SANDBOX/good.dmg"; cp "$SANDBOX/feed/appcast.xml" "$SANDBOX/good-appcast.xml"
( cd "$SANDBOX/feed" && exec python3 -I -m http.server "$PORT" --bind 127.0.0.1 ) > "$SANDBOX/server.log" 2>&1 &
SERVER=$!
for _ in $(seq 1 50); do curl -s -o /dev/null "$FEED" && break; sleep 0.1; done

# --- the app under test ---------------------------------------------------------------------------------------------------------
INSTALLED="$SANDBOX/Applications/Colima Desk.app"
mkdir -p "$SANDBOX/Applications" "$SANDBOX/mnt"
hdiutil attach -quiet -nobrowse -readonly -mountpoint "$SANDBOX/mnt" "$SANDBOX/ColimaDesk-$V_OLD.dmg"
ditto "$SANDBOX/mnt/Colima Desk.app" "$INSTALLED"
hdiutil detach -quiet "$SANDBOX/mnt"
defaults delete "$TEST_ID" >/dev/null 2>&1
# A first launch checks at once and, with automatic downloads on (the default), fetches N+1 in the background: then Check for
# Updates… only offers "ready to install". The test walks the manual path, so it switches both off first, as a person does in
# Settings > General > Updates (Sparkle's own keys in the test's own domain, removed at the end).
defaults write "$TEST_ID" SUEnableAutomaticChecks -bool false
defaults write "$TEST_ID" SUAutomaticallyUpdate -bool false
running_pid() { pgrep -f "^$INSTALLED/Contents/MacOS/ColimaDesk" | head -1; }
launch() {
  "$INSTALLED/Contents/MacOS/ColimaDesk" --backend fake --fake-delay 0 --start-default off > "$SANDBOX/app-$1.log" 2>&1 &
  APP_PID=$!
  for _ in $(seq 1 80); do "$AX" find "$APP_PID" page-containers 2>/dev/null | grep -q '"found":true' && return 0; sleep 0.25; done
  return 1
}
labels() { "$AX" tree "$1" 2>/dev/null | python3 -I -c 'import json,sys; print("\n".join(" | ".join(str(n.get(k,"")) for k in ("role","title","value","desc")) for n in json.load(sys.stdin)["nodes"]))'; }
wait_label() {   # wait_label <pid> <text> [seconds]: a window of the app shows the text
  local end=$((SECONDS + ${3:-30}))
  while ((SECONDS < end)); do labels "$1" | grep -qF "$2" && return 0; sleep 0.5; done
  return 1
}
snap() {   # snap <pid> <name>: every window of the app
  local i=0
  for id in $("$SANDBOX/winids" "$1"); do
    screencapture -x -o -l "$id" "$MEDIA/$2-$i.png" 2>/dev/null && i=$((i + 1))
  done
}
press() { "$AX" press-label "$1" "$2" >/dev/null 2>&1; }
dismiss_error() {   # Sparkle's error window has one button, Cancel Update; wait until it is gone
  press "$1" "Cancel Update" || press "$1" "OK"
  local end=$((SECONDS + 15))
  while ((SECONDS < end)); do labels "$1" | grep -qF "Update Error" || return 0; sleep 0.5; done
  return 1
}
check_now() { "$AX" menu "$1" "Colima Desk>Check for Updates…" >/dev/null 2>&1; }

check "C1 N starts from its install folder on the fakes" launch n1
check "C2 N reads $V_OLD ($B_OLD) in About" bash -c '"$1" menu "$2" "Colima Desk>About Colima Desk" >/dev/null && sleep 1 && "$1" find "$2" about-version-line | grep -q "$3"' _ "$AX" "$APP_PID" "$V_OLD ($B_OLD)"
snap "$APP_PID" "1-about-old"
# Settings > General > Updates reads Sparkle: both switches off (as written above), the version, Check for Updates…
"$AX" menu "$APP_PID" "Colima Desk>Settings…" >/dev/null 2>&1
for _ in $(seq 1 40); do "$AX" find "$APP_PID" settings-updates-check 2>/dev/null | grep -q '"found":true' && break; sleep 0.25; done
sleep 1
snap "$APP_PID" "1-settings-updates"
check "C2b Settings shows the Updates group: version $V_OLD ($B_OLD), automatic checks off" bash -c '
  "$1" find "$2" settings-updates-check | grep -q "\"found\":true" && "$1" tree "$2" > "$4" &&
  grep -qF "Colima Desk $3" "$4" && grep -qF "Last checked: Never" "$4" && grep -qF "Check for updates automatically" "$4"' _ "$AX" "$APP_PID" "$V_OLD ($B_OLD)" "$SANDBOX/settings-tree.json"

# C3: a feed signed with another key is refused (no update offered)
appcast "$SANDBOX/keys/other.key" "$SANDBOX/feed/appcast.xml"
check_now "$APP_PID"
wait_label "$APP_PID" "Update Error" 30; c=$?
sleep 1.5; snap "$APP_PID" "2-feed-wrong-key"
labels "$APP_PID" > "$SANDBOX/c3.txt"
check "C3 a feed signed with another key is refused" bash -c '[ "$1" = 0 ] && ! grep -q "Install Update" "$2"' _ "$c" "$SANDBOX/c3.txt"
dismiss_error "$APP_PID"

# C4: the right feed, but the disk image changed after it was signed (one byte in the middle)
cp "$SANDBOX/good-appcast.xml" "$SANDBOX/feed/appcast.xml"
python3 -I -c 'import sys; p=sys.argv[1]; b=bytearray(open(p,"rb").read()); b[len(b)//2]^=0xFF; open(p,"wb").write(b)' "$DMG_NEW"
check "C4a the changed disk image no longer verifies" bash -c '! "$1" --verify --ed-key-file "$2" "$3" "$4" >/dev/null 2>&1' _ "$SPARKLE_BIN/sign_update" "$SANDBOX/keys/test.key" "$DMG_NEW" "$(sed -n 's/.*edSignature="\([^"]*\)".*/\1/p' <<<"$ENCLOSURE")"
check_now "$APP_PID"
wait_label "$APP_PID" "Install Update" 30; c0=$?
sleep 1; snap "$APP_PID" "3-offer-before-tampered"
check "C4b0 the right feed offers $V_NEW again after the refused one" [ "$c0" = 0 ]
press "$APP_PID" "Install Update"
wait_label "$APP_PID" "Update Error" 60; c=$?
sleep 1.5; snap "$APP_PID" "4-tampered-refused"
labels "$APP_PID" > "$SANDBOX/c4.txt"
check "C4b Sparkle refuses the changed disk image (an error, no install)" bash -c '[ "$1" = 0 ] && ! grep -q "Install and Relaunch" "$2"' _ "$c" "$SANDBOX/c4.txt"
dismiss_error "$APP_PID"
check "C4c N keeps running, still $V_OLD" bash -c 'kill -0 "$1" && [ "$(plutil -extract CFBundleShortVersionString raw -o - "$2/Contents/Info.plist")" = "$3" ]' _ "$APP_PID" "$INSTALLED" "$V_OLD"

# --- D. the good update ---------------------------------------------------------------------------------------------------------
cp "$SANDBOX/good.dmg" "$DMG_NEW"
check_now "$APP_PID"
wait_label "$APP_PID" "Install Update" 30; c=$?
sleep 2   # the notes (a web view) finish loading
snap "$APP_PID" "5-update-window"
labels "$APP_PID" > "$SANDBOX/d1.txt"
check "D1 Check for Updates… offers $V_NEW with its notes" bash -c '[ "$1" = 0 ] && grep -q "$3" "$2" && grep -q "Test notes: the update window shows these lines" "$2"' _ "$c" "$SANDBOX/d1.txt" "$V_NEW"
OLD_PID="$APP_PID"
press "$APP_PID" "Install Update"
wait_label "$APP_PID" "Install and Relaunch" 60; c=$?
snap "$APP_PID" "6-ready-to-install"
check "D2 the update is downloaded and verified: Install and Relaunch" [ "$c" = 0 ]
press "$APP_PID" "Install and Relaunch"
for _ in $(seq 1 120); do ! kill -0 "$OLD_PID" 2>/dev/null && break; sleep 0.5; done
check "D3 N quits for the install" bash -c '! kill -0 "$1" 2>/dev/null' _ "$OLD_PID"
APP_PID=""
for _ in $(seq 1 120); do p="$(running_pid)"; [[ -n "$p" && "$p" != "$OLD_PID" ]] && APP_PID="$p" && break; sleep 0.5; done
check "D4 the app relaunches from the same place" [ -n "$APP_PID" ]
check "D5 the installed app is now $V_NEW ($B_NEW), signature intact" bash -c '[ "$(plutil -extract CFBundleShortVersionString raw -o - "$1/Contents/Info.plist")" = "$2" ] && [ "$(plutil -extract CFBundleVersion raw -o - "$1/Contents/Info.plist")" = "$3" ] && codesign --verify --deep --strict "$1"' _ "$INSTALLED" "$V_NEW" "$B_NEW"
if [[ -n "$APP_PID" ]]; then
  for _ in $(seq 1 80); do "$AX" find "$APP_PID" page-containers 2>/dev/null | grep -q '"found":true' && break; sleep 0.25; done
  "$AX" menu "$APP_PID" "Colima Desk>About Colima Desk" >/dev/null 2>&1; sleep 1.5
  snap "$APP_PID" "7-about-new"
  check "D6 About of the running app reads $V_NEW ($B_NEW)" bash -c '"$1" find "$2" about-version-line | grep -q "$3"' _ "$AX" "$APP_PID" "$V_NEW ($B_NEW)"
else
  no "D6 About of the running app (no app)"
fi
grep -c '"GET ' "$SANDBOX/server.log" | xargs -I{} echo "      (the feed server answered {} requests, all on 127.0.0.1:$PORT)"
cp "$SANDBOX/server.log" "$MEDIA/server.log" 2>/dev/null
echo; echo "$PASS passed, $FAIL failed (pictures: $MEDIA)"
[[ "$FAIL" = 0 ]]
