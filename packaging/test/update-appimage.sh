#!/bin/bash
# The AppImage updates itself, for real, on a local feed (updates-S06, S07, S12, S31): build 0.3.1-test.1 and 0.3.1-test.2, install test.1 in
# a private HOME, point it at a feed folder that has test.2 (signed with a key made here), and drive Check for Updates… and Install Update
# through the program itself (`colima_desk --update-selftest check|install`); the relaunched process reports 0.3.1-test.2. A feed signed with
# another key and a package changed by one byte are refused, and test.1 keeps running.
#   packaging/test/update-appimage.sh [WORKDIR]      default tmp/update-appimage (everything is written there: the app's packages go to its private
#                                                     $XDG_CACHE_HOME/colima-desk/velopack/packages, never to /var/tmp/velopack)
# The AppImage under test is the file the release publishes, Colima-Desk-<version>-Linux-x86_64.AppImage (made by vpk, Scripts/package-linux.sh).
# Needs: vpk (dotnet tool, the version of the velopack crate: 1.3.39-g8d2844f; DOTNET_ROOT/PATH as in docs/release-linux.md),
# cargo-deb, cargo-generate-rpm, Xvfb, dbus-launch. Takes about 10 minutes the first time (two release builds).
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
# the published file: Colima-Desk-<version>-Linux-x86_64.AppImage next to the velopack/ folder (not an AppImage inside velopack/)
PUBLISHED="$WORK/pkg/test1/Colima-Desk-0.3.1-test.1-Linux-x86_64.AppImage"
[[ -f "$PUBLISHED" ]] || upd_die "the build made no $PUBLISHED"
[[ -z "$(ls "$V1"/*.AppImage 2>/dev/null)" ]] || upd_die "an AppImage is left inside $V1: the published one is $PUBLISHED"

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
cp "$PUBLISHED" "$APP"; chmod +x "$APP"
PK="$H/cache/colima-desk/velopack/packages"   # where the app keeps packages (updates-S33)
STARTED=()
cleanup() {
  for pid in "${STARTED[@]}"; do kill "$pid" 2>/dev/null || true; done
  # the window of step 6: a process that carries our private APPIMAGE path in its environment (we started it)
  for p in /proc/[0-9]*; do
    if { tr '\0' '\n' < "$p/environ" | grep -qx "APPIMAGE=$APP"; } 2>/dev/null; then kill "${p#/proc/}" 2>/dev/null || true; fi
  done
  rm -rf "$RUN"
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
upd_assert "damaged package: no package file is left in $PK" test "$(find "$PK" -name '*.nupkg' -o -name '*.partial' 2>/dev/null | wc -l)" -eq 0
upd_assert "damaged package: the AppImage is unchanged and still test.1" test "$(sha "$APP")" = "$BEFORE" -a "$(app "$FEEDS/good" --update-selftest status | field version)" = "0.3.1-test.1"

echo; echo "=== 3. Check for Updates… finds test.2 and downloads it"
OUT3="$(app "$FEEDS/good" --update-selftest check)"; CODE3=$?; echo "$OUT3 (exit $CODE3)"
upd_assert "check: exit 0, test.2 available and downloaded (ready), with its notes" test $CODE3 -eq 0 -a "$(echo "$OUT3" | field available)" = "0.3.1-test.2" -a "$(echo "$OUT3" | field state)" = "ready" -a "$(echo "$OUT3" | field notes | grep -c 'Test build 2')" -ge 1
upd_assert "check: the package is in $PK" test "$(ls "$PK" | grep -c 'test.2.*full.nupkg')" -ge 1
upd_assert "check: the packages folder and every folder above it that the app made are mode 700 and ours" test "$(stat -c '%a %U' "$PK" "$H/cache/colima-desk/velopack" "$H/cache/colima-desk" | sort -u)" = "700 $(id -un)"
upd_assert "check: the saved signed feed (pin) is beside the package" test -s "$PK/colima-desk-pin.json"
upd_assert "check: nothing was written to Velopack's shared /var/tmp folder for this app" test ! -e "/var/tmp/velopack/$TEST_PACK_ID"

echo; echo "=== 4. the start hook: a downloaded package that waits is applied when the app starts (updates-S31)"
# Velopack's start hook (desk_update::start_hook, the first thing main does) finds the package of step 3, quits, applies it and starts the new
# version again with the same arguments: so this `status` run is replaced by a `status` run of test.2, which inherits stdout.
OUT4="$(app "$FEEDS/good" --update-selftest status)"; CODE4=$?; echo "$OUT4 (exit $CODE4)"
upd_assert "start hook: the AppImage was replaced by the hook" test "$(sha "$APP")" != "$BEFORE"
upd_assert "start hook: the relaunched process (started by the applier) reports 0.3.1-test.2" test "$(echo "$OUT4" | grep -c '"step":"status","version":"0.3.1-test.2"')" -ge 1
upd_assert "start hook: nothing of test.1's own status line (the hook ran before the app)" test "$(echo "$OUT4" | grep -c '"version":"0.3.1-test.1"')" -eq 0

echo; echo "=== 5. Install Update through the app: back to test.1, then check, download and Install Update in one process"
cp "$PUBLISHED" "$APP"; chmod +x "$APP"; rm -rf "$PK"
BEFORE="$(sha "$APP")"
# the relaunched app is the window (Install Update restarts it with no arguments), so its stdout must not be a pipe this script waits on
app "$FEEDS/good" --update-selftest install > "$WORK/install.out" 2>&1 < /dev/null &
wait $!; CODE5=$?
OUT5="$(cat "$WORK/install.out")"; echo "$OUT5 (exit $CODE5)"
upd_assert "install: the test.1 process found test.2 and downloaded it (ready)" test "$(echo "$OUT5" | grep -c '"step":"check","version":"0.3.1-test.1".*"state":"ready","available":"0.3.1-test.2"')" -ge 1
upd_assert "install: install_and_restart returned Ok in the test.1 process (step install, no error), exit 0" test $CODE5 -eq 0 -a "$(echo "$OUT5" | grep -c '"step":"install","version":"0.3.1-test.1".*"error":null')" -ge 1
for _ in $(seq 120); do [[ "$(sha "$APP")" != "$BEFORE" ]] && break; sleep 0.5; done
upd_assert "install: the AppImage file was replaced" test "$(sha "$APP")" != "$BEFORE"
# the relaunched process: the window of the new version (exe .../usr/bin/colima-desk, our private APPIMAGE, no --update-selftest)
NEWPID=""
for _ in $(seq 60); do
  for p in /proc/[0-9]*; do
    if readlink "$p/exe" 2>/dev/null | grep -q '/usr/bin/colima-desk$' && { tr '\0' '\n' < "$p/environ" | grep -qx "APPIMAGE=$APP"; } 2>/dev/null \
       && ! tr '\0' ' ' < "$p/cmdline" 2>/dev/null | grep -q -- "--update-selftest"; then NEWPID="${p#/proc/}"; fi
  done
  [[ -n "$NEWPID" ]] && break; sleep 0.5
done
upd_assert "install: the app was started again by the applier (pid ${NEWPID:-none})" test -n "$NEWPID"
if [[ -n "$NEWPID" ]]; then
  echo "relaunched process: $(readlink /proc/$NEWPID/exe), arguments: [$(tr '\0' ' ' < /proc/$NEWPID/cmdline)]"
  RUNDIR="$(dirname "$(readlink /proc/$NEWPID/exe)")"
  echo "its image says: $(grep -o '<version>[^<]*' "$RUNDIR/sq.version" 2>/dev/null)"
  upd_assert "install: the relaunched process runs from the test.2 image (its sq.version)" test "$(grep -c '0.3.1-test.2' "$RUNDIR/sq.version" 2>/dev/null)" -ge 1
  sleep 4
  import -display "$DISPLAY" -window root "$WORK/relaunched.png" 2>/dev/null && echo "picture of the relaunched app: $WORK/relaunched.png"
  upd_assert "install: the relaunched app still runs 4 s later" test -d "/proc/$NEWPID"
  kill "$NEWPID" 2>/dev/null
fi
OUT5B="$(app "$FEEDS/good" --update-selftest status)"; echo "$OUT5B"
upd_assert "the replaced AppImage reports 0.3.1-test.2" test "$(echo "$OUT5B" | field version)" = "0.3.1-test.2"

echo; echo "=== 6. after the update the same feed has nothing newer"
OUT6="$(app "$FEEDS/good" --update-selftest check)"; echo "$OUT6"
upd_assert "test.2 checks against the same feed: up to date" test "$(echo "$OUT6" | field state)" = "up-to-date"

echo; echo "=== 7. the updated AppImage starts as a window (the start hook leaves a normal start alone)"
app "$FEEDS/good" --backend fake --world busy-20 > "$WORK/gui.log" 2>&1 &
sleep 8
GUIPID=""
for p in /proc/[0-9]*; do
  if readlink "$p/exe" 2>/dev/null | grep -q '/usr/bin/colima-desk$' && tr '\0' '\n' < "$p/environ" 2>/dev/null | grep -qx "APPIMAGE=$APP"; then GUIPID="${p#/proc/}"; fi
done
upd_assert "the updated AppImage runs its window (pid ${GUIPID:-none})" test -n "$GUIPID"
import -display "$DISPLAY" -window root "$WORK/updated-appimage.png" 2>/dev/null && echo "picture: $WORK/updated-appimage.png"
[[ -n "$GUIPID" ]] && kill "$GUIPID" 2>/dev/null
echo
if [[ $UPD_FAILS -eq 0 ]]; then echo "APPIMAGE UPDATE OK (log: $LOG)"; else echo "APPIMAGE UPDATE FAILED: $UPD_FAILS check(s) (log: $LOG)"; exit 1; fi
