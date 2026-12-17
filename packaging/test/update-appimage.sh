#!/bin/bash
# The AppImage updates itself, for real, on a local feed (updates-S06, S07, S12, S23): build 0.3.1-test.1 and 0.3.1-test.2, install test.1 in
# a private HOME, point it at a feed folder that has test.2 (signed with a key made here), and drive Check for Updates… and Install Update
# through the program itself (`colima_desk --update-selftest check|install`); the relaunched process reports 0.3.1-test.2. A feed signed with
# another key and a package changed by one byte are refused, and test.1 keeps running.
#   packaging/test/update-appimage.sh [WORKDIR]      default tmp/update-appimage (everything is written there, and /var/tmp/velopack/<test id>)
# Needs: vpk (dotnet tool, the version of the velopack crate: 1.3.39-g8d2844f; DOTNET_ROOT/PATH as in docs/release-linux.md), appimagetool
# (APPIMAGETOOL=path), cargo-deb, cargo-generate-rpm, Xvfb, dbus-launch. Takes about 10 minutes the first time (two release builds).
# Prints "APPIMAGE UPDATE OK" and exits 0 when every check passed. Stops only the processes it started.
set -uo pipefail
cd "$(dirname "$0")/../.."
mkdir -p "${1:-tmp/update-appimage}"; WORK="$(cd "${1:-tmp/update-appimage}" && pwd)"
# shellcheck source=packaging/test/update-lib.sh
. packaging/test/update-lib.sh
command -v vpk >/dev/null || upd_die "vpk is not on PATH (dotnet tool install -g vpk --version 1.3.39-g8d2844f)"
upd_build
upd_make_keys
LOG="$WORK/update-appimage.log"; exec > >(tee "$LOG") 2>&1

V1="$WORK/pkg/test1/velopack"; V2="$WORK/pkg/test2/velopack"
ls "$V1" "$V2"
APPIMAGE_NAME="$(cd "$V1" && ls *.AppImage | head -1)"
[[ -n "$APPIMAGE_NAME" ]] || upd_die "vpk made no AppImage in $V1"

# --- the feeds: good (test.2 signed with the test key), a wrong signature, a damaged package ---------------------------------------------
FEEDS="$WORK/feeds"; rm -rf "$FEEDS"; mkdir -p "$FEEDS/good" "$FEEDS/wrong-signature" "$FEEDS/damaged"
for f in "$V2"/*.nupkg "$V2"/releases.linux-stable.json; do cp "$f" "$FEEDS/good/"; done
cp "$FEEDS/good/"* "$FEEDS/wrong-signature/"; cp "$FEEDS/good/"* "$FEEDS/damaged/"
upd_sign good "$FEEDS/good/releases.linux-stable.json" "$FEEDS/damaged/releases.linux-stable.json"
upd_sign other "$FEEDS/wrong-signature/releases.linux-stable.json"
for p in "$FEEDS/damaged/"*-full.nupkg; do upd_flip_byte "$p"; done   # the feed and its signature are untouched: only the package changed
echo "== feeds:"; ls -l "$FEEDS"/*/

# --- the private world ---------------------------------------------------------------------------------------------------------------
H="$WORK/home"; rm -rf "$H"; mkdir -p "$H/apps" "$H/config" "$H/data" "$H/cache"
RUN="$(mktemp -d /tmp/ucd.XXXXXX)"; chmod 700 "$RUN"          # a short XDG_RUNTIME_DIR (socket paths are short)
APP="$H/apps/Colima-Desk.AppImage"
cp "$V1/$APPIMAGE_NAME" "$APP"; chmod +x "$APP"
STARTED=()
cleanup() {
  for pid in "${STARTED[@]}"; do kill "$pid" 2>/dev/null || true; done
  # the relaunched app: a process that carries our private APPIMAGE path in its environment (it was started by the update we ran)
  for p in /proc/[0-9]*; do
    if tr '\0' '\n' < "$p/environ" 2>/dev/null | grep -qx "APPIMAGE=$APP"; then kill "${p#/proc/}" 2>/dev/null || true; fi
  done
  rm -rf "/var/tmp/velopack/$TEST_PACK_ID" "$RUN"
}
trap cleanup EXIT
Xvfb -screen 0 1280x800x24 -displayfd 3 3> "$WORK/display" >"$WORK/xvfb.log" 2>&1 &
STARTED+=($!)
for _ in $(seq 50); do [[ -s "$WORK/display" ]] && break; sleep 0.2; done
DISPLAY=":$(head -1 "$WORK/display")"
eval "$(dbus-launch --sh-syntax)"; STARTED+=("$DBUS_SESSION_BUS_PID")
echo "== private HOME $H, DISPLAY $DISPLAY, runtime dir $RUN, app $APP"

app() {   # app <feed> <args...>: run the installed AppImage in the private world, against a feed folder, with the test key
  local feed="$1"; shift
  env -i PATH="$PATH" HOME="$H" XDG_CONFIG_HOME="$H/config" XDG_DATA_HOME="$H/data" XDG_CACHE_HOME="$H/cache" XDG_RUNTIME_DIR="$RUN" \
    DISPLAY="$DISPLAY" DBUS_SESSION_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS" DESK_SYSTEM_DOCKER_SOCKET=/nonexistent \
    COLIMA_DESK_UPDATE_FEED="$feed" COLIMA_DESK_UPDATE_TEST_KEY="$PUB" "$APP" "$@"
}
field() { python3 -I -c 'import json,sys; d=json.loads(sys.stdin.read().strip().splitlines()[-1]); v=d.get(sys.argv[1]); print("" if v is None else (v if isinstance(v,str) else json.dumps(v)))' "$1"; }
sha() { sha256sum "$1" | cut -d' ' -f1; }

echo; echo "=== 0. test.1 installed, before any update"
OUT0="$(app "$FEEDS/good" --update-selftest status)"; echo "$OUT0"
upd_assert "the installed AppImage is 0.3.1-test.1 and can update" test "$(echo "$OUT0" | field version)" = "0.3.1-test.1" -a "$(echo "$OUT0" | field can_update)" = "true"
BEFORE="$(sha "$APP")"

echo; echo "=== 1. a feed signed with another key is refused"
OUT1="$(app "$FEEDS/wrong-signature" --update-selftest check)"; CODE1=$?; echo "$OUT1 (exit $CODE1)"
upd_assert "wrong signature: exit 1, 'The update could not be verified'" test $CODE1 -eq 1 -a "$(echo "$OUT1" | field error)" != "" -a "$(echo "$OUT1" | grep -c 'could not be verified')" -ge 1
upd_assert "wrong signature: the AppImage is unchanged" test "$(sha "$APP")" = "$BEFORE"

echo; echo "=== 2. a package changed by one byte is refused (checksum) and deleted"
OUT2="$(app "$FEEDS/damaged" --update-selftest check)"; CODE2=$?; echo "$OUT2 (exit $CODE2)"
upd_assert "damaged package: exit 1, 'The downloaded update is damaged'" test $CODE2 -eq 1 -a "$(echo "$OUT2" | grep -c 'is damaged')" -ge 1
upd_assert "damaged package: no package file is left in /var/tmp/velopack/$TEST_PACK_ID/packages" test "$(find "/var/tmp/velopack/$TEST_PACK_ID/packages" -name '*.nupkg' -o -name '*.partial' 2>/dev/null | wc -l)" -eq 0
upd_assert "damaged package: the AppImage is unchanged and still test.1" test "$(sha "$APP")" = "$BEFORE" -a "$(app "$FEEDS/good" --update-selftest status | field version)" = "0.3.1-test.1"

echo; echo "=== 3. Check for Updates… finds test.2 and downloads it"
OUT3="$(app "$FEEDS/good" --update-selftest check)"; CODE3=$?; echo "$OUT3 (exit $CODE3)"
upd_assert "check: exit 0, test.2 available and downloaded (ready), with its notes" test $CODE3 -eq 0 -a "$(echo "$OUT3" | field available)" = "0.3.1-test.2" -a "$(echo "$OUT3" | field state)" = "ready" -a "$(echo "$OUT3" | field notes | grep -c 'Test build 2')" -ge 1
upd_assert "check: the package is in /var/tmp/velopack/$TEST_PACK_ID/packages" test "$(ls "/var/tmp/velopack/$TEST_PACK_ID/packages" | grep -c 'test.2.*full.nupkg')" -ge 1

echo; echo "=== 4. Install Update: the app quits, the applier replaces the AppImage and starts the new version"
T0="$(date +%s)"
OUT4="$(app "$FEEDS/good" --update-selftest install)"; CODE4=$?; echo "$OUT4 (exit $CODE4)"
upd_assert "install: exit 0, handed over to the applier" test $CODE4 -eq 0
for _ in $(seq 120); do [[ "$(sha "$APP")" != "$BEFORE" ]] && break; sleep 0.5; done
upd_assert "install: the AppImage file was replaced" test "$(sha "$APP")" != "$BEFORE"
# the relaunched process: it carries our APPIMAGE path in its environment and was started after the install call
NEWPID=""
for _ in $(seq 60); do
  for p in /proc/[0-9]*; do
    if readlink "$p/exe" 2>/dev/null | grep -q '/usr/bin/colima-desk$' && tr '\0' '\n' < "$p/environ" 2>/dev/null | grep -qx "APPIMAGE=$APP" \
       && ! tr '\0' ' ' < "$p/cmdline" 2>/dev/null | grep -q -- "--update-selftest"; then NEWPID="${p#/proc/}"; fi
  done
  [[ -n "$NEWPID" ]] && break; sleep 0.5
done
if [[ -n "$NEWPID" ]]; then
  echo "relaunched process: pid $NEWPID, started $(( $(date +%s) - T0 ))s after the install call: $(tr '\0' ' ' < /proc/$NEWPID/cmdline) (exe $(readlink /proc/$NEWPID/exe))"
fi
upd_assert "install: a relaunched Colima Desk process is running" test -n "$NEWPID" -a -d "/proc/${NEWPID:-none}"
sleep 3
if [[ -n "$NEWPID" ]]; then import -display "$DISPLAY" -window root "$WORK/relaunched.png" 2>/dev/null && echo "picture of the relaunched app: $WORK/relaunched.png"; fi
upd_assert "install: the relaunched app still runs 3 s later" test -d "/proc/${NEWPID:-none}"
OUT5="$(app "$FEEDS/good" --update-selftest status)"; echo "$OUT5"
upd_assert "the replaced AppImage reports 0.3.1-test.2" test "$(echo "$OUT5" | field version)" = "0.3.1-test.2"
if [[ -n "$NEWPID" ]]; then
  # the running process is the new one: its mapped executable is the extracted/mounted test.2 (its sq.version names the version)
  RUNVER="$(tr '\0' '\n' < /proc/$NEWPID/environ | grep '^APPDIR=' | cut -d= -f2-)"
  echo "relaunched APPDIR: $RUNVER"; [[ -n "$RUNVER" && -f "$RUNVER/usr/bin/sq.version" ]] && grep -o '<version>[^<]*' "$RUNVER/usr/bin/sq.version"
  upd_assert "the relaunched process runs from a test.2 image (its sq.version)" test "$(grep -c '0.3.1-test.2' "$RUNVER/usr/bin/sq.version" 2>/dev/null)" -ge 1
fi
echo; echo "=== 5. after the update the same feed has nothing newer"
OUT6="$(app "$FEEDS/good" --update-selftest check)"; echo "$OUT6"
upd_assert "test.2 checks against the same feed: up to date" test "$(echo "$OUT6" | field state)" = "up-to-date"

echo
if [[ $UPD_FAILS -eq 0 ]]; then echo "APPIMAGE UPDATE OK (log: $LOG)"; else echo "APPIMAGE UPDATE FAILED: $UPD_FAILS check(s) (log: $LOG)"; exit 1; fi
