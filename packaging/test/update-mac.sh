#!/bin/bash
# The Mac app updates itself, for real, on a local feed (updates-S06, S07, S12, S31): pack 0.3.1-test.1 and 0.3.1-test.2 with Velopack
# (ad hoc signed, its own pack id), put test.1's .app from its Portable zip in a private "Applications" folder, point it at a feed folder
# that has test.2 (signed with a key made here), and drive Check for Updates… and Install Update through the program itself
# (`ColimaDesk --update-selftest check|install`); the relaunched process runs from the test.2 app and its code signature still verifies. A feed
# signed with another key and a package changed by one byte are refused, and test.1 keeps running. A downloaded update that waits is applied
# at the next start by Velopack's start hook (updates-S31); a copy that Velopack did not install starts as before.
#   packaging/test/update-mac.sh [WORKDIR]      default tmp/update-mac (everything is written there; the app and Velopack's folders run in a private
#                                               HOME under it, so ~/Library of the person is never read or written)
# Needs: vpk (dotnet tool, the version of the velopack crate: 1.3.39-g8d2844f; PATH/DOTNET_ROOT as in docs/development.md) and a release build
# (two, one per version; CARGO_TARGET_DIR may point at a target folder that already has the dependencies built). Takes about 10 minutes the first
# time, 1 minute when the packs are already in WORKDIR/pkg. The window of the app opens twice, small, with the fake world (steps 5 and 7).
# Prints "MAC UPDATE OK" and exits 0 when every check passed. Stops only the processes it started.
set -uo pipefail
cd "$(dirname "$0")/../.."
[[ "$(uname -s)" == "Darwin" ]] || { echo "update-mac: this test runs on a Mac" >&2; exit 2; }
mkdir -p "${1:-tmp/update-mac}"; WORK="$(cd "${1:-tmp/update-mac}" && pwd -P)"   # the real path: the app the applier starts again with `open` runs from it (a home folder that is a link would not match)
export PATH="$HOME/.cargo/bin:$HOME/.dotnet:$HOME/.dotnet/tools:$PATH"
[[ -d "$HOME/.dotnet" && -z "${DOTNET_ROOT:-}" ]] && export DOTNET_ROOT="$HOME/.dotnet"
# shellcheck source=packaging/test/update-lib.sh
. packaging/test/update-lib.sh
command -v vpk >/dev/null || upd_die "vpk is not on PATH (dotnet tool install -g vpk --version 1.3.39-g8d2844f)"
LOG="$WORK/update-mac.log"; exec > >(tee "$LOG") 2>&1
upd_build
upd_make_keys

V1="$WORK/pkg/test1/velopack"; V2="$WORK/pkg/test2/velopack"
PLAIN="$WORK/pkg/test1/Colima Desk.app"        # the app as Scripts/package-mac.sh made it, before Velopack: no UpdateMac, no sq.version
CHANNEL="osx-stable"; FEEDFILE="releases.$CHANNEL.json"
ls "$V1" "$V2"
PORTABLE1="$(ls "$V1"/*-"$CHANNEL"-Portable.zip 2>/dev/null | head -1)"
[[ -f "$PORTABLE1" && -d "$PLAIN" ]] || upd_die "the packs have no Portable zip or plain app ($V1)"

# --- the feeds: good (test.2 signed with the test key), a wrong signature, a damaged package ---------------------------------------------
FEEDS="$WORK/feeds"; rm -rf "$FEEDS"; mkdir -p "$FEEDS/good" "$FEEDS/wrong-signature" "$FEEDS/damaged"
# a feed of the update only: test.2's full package and its feed (the delta would need the test.1 package in the feed: not part of this proof)
for f in "$V2"/*-0.3.1-test.2-"$CHANNEL"-full.nupkg "$V2/$FEEDFILE"; do cp "$f" "$FEEDS/good/"; done
cp "$FEEDS/good/"* "$FEEDS/wrong-signature/"; cp "$FEEDS/good/"* "$FEEDS/damaged/"
upd_sign good "$FEEDS/good/$FEEDFILE" "$FEEDS/damaged/$FEEDFILE"
upd_sign other "$FEEDS/wrong-signature/$FEEDFILE"
for p in "$FEEDS/damaged/"*-full.nupkg; do upd_flip_byte "$p"; done   # the feed and its signature are untouched: only the package changed
echo "== feeds:"; ls -l "$FEEDS"/*/

# --- the private world ---------------------------------------------------------------------------------------------------------------
H="$WORK/home"; rm -rf "$H" "$WORK/Applications" "$WORK/outside"
mkdir -p "$H/Library/Caches" "$H/Library/Logs" "$H/Library/Application Support" "$H/.config" "$WORK/Applications" "$WORK/outside"
RUN="$WORK/xdg"; rm -rf "$RUN"; mkdir -p "$RUN"; chmod 700 "$RUN"
APPS="$WORK/Applications"; APP="$APPS/Colima Desk.app"; EXE="$APP/Contents/MacOS/ColimaDesk"
OUTSIDE="$WORK/outside/Colima Desk.app"; OEXE="$OUTSIDE/Contents/MacOS/ColimaDesk"
PKGDIR="$H/Library/Caches/velopack/$TEST_PACK_ID/packages"   # Velopack's package folder of the test id, in the private HOME
REAL_VELOPACK="$HOME/Library/Caches/velopack/$TEST_PACK_ID"  # must stay absent: the person's own ~/Library is never reached
install_test1() { rm -rf "$APP" "$H/Library/Caches/velopack"; ditto -x -k "$PORTABLE1" "$APPS"; }
install_test1
ditto "$PLAIN" "$OUTSIDE"
STARTED=()
gui_pids() {   # gui_pids <exe>: processes running <exe> that are not a selftest run
  ps -axo pid=,command= | awk -v exe="$1" 'index($0, exe) && !/--update-selftest/ && !/awk -v/ {print $1}'
}
cleanup() {
  for pid in "${STARTED[@]:-}"; do [[ -z "$pid" ]] || kill "$pid" 2>/dev/null || true; done
  # the windows of this run: processes of our private app and outside copies (their paths are ours)
  for exe in "$EXE" "$OEXE"; do for pid in $(gui_pids "$exe"); do kill "$pid" 2>/dev/null || true; done; done
  # the folders and the log of the test id only (everything is in the private HOME; the applier's log is kept in WORKDIR)
  [[ ! -f "$H/Library/Logs/velopack_$TEST_PACK_ID.log" ]] || cp "$H/Library/Logs/velopack_$TEST_PACK_ID.log" "$WORK/velopack-applier.log"
  rm -rf "$H/Library/Caches/velopack/$TEST_PACK_ID" "$H/Library/Logs/velopack_$TEST_PACK_ID.log"
}
trap cleanup EXIT
echo "== private HOME $H, runtime dir $RUN, app $APP"
echo "   Velopack's package folder of the test id: $PKGDIR (the person's own: $REAL_VELOPACK)"
[[ ! -e "$REAL_VELOPACK" ]] || upd_die "$REAL_VELOPACK exists before the test: something else uses the test pack id"

appx() {   # appx <exe> <feed> <args...>: run a copy in the private world, against a feed folder, with the test key
  local exe="$1" feed="$2"; shift 2
  env -i PATH="$PATH" HOME="$H" TMPDIR="$WORK/tmp/" XDG_CONFIG_HOME="$H/.config" XDG_RUNTIME_DIR="$RUN" DESK_SYSTEM_DOCKER_SOCKET=/nonexistent \
    COLIMA_DESK_UPDATE_FEED="$feed" COLIMA_DESK_UPDATE_TEST_KEY="$PUB" COLIMA_DESK_UPDATE_SELFTEST_OUT="$WORK/selftest.out" "$exe" "$@"
}
mkdir -p "$WORK/tmp"
app() { local feed="$1"; shift; appx "$EXE" "$feed" "$@"; }
field() { python3 -I -c 'import json,sys; d=json.loads(sys.stdin.read().strip().splitlines()[-1]); v=d.get(sys.argv[1]); print("" if v is None else (v if isinstance(v,str) else json.dumps(v)))' "$1"; }
tree_hash() { (cd "$1" && find . -type f -o -type l | sort | while read -r f; do if [[ -L "$f" ]]; then echo "L $f $(readlink "$f")"; else shasum -a 256 "$f"; fi; done | shasum -a 256 | cut -d' ' -f1); }
plist() { /usr/libexec/PlistBuddy -c "Print :$1" "$APP/Contents/Info.plist" 2>/dev/null; }
sqv() { sed -n 's/.*<version>\([^<]*\)<\/version>.*/\1/p' "${1:-$APP}/Contents/MacOS/sq.version" 2>/dev/null | head -1; }
has_pkg() { ls "$PKGDIR" 2>/dev/null | grep -c '\.nupkg$\|\.partial$'; }
gui_wait() {   # gui_wait <exe> [seconds]: the pid of the first window process of <exe> (waits up to <seconds>), or nothing
  local n; for n in $(seq "$(( ${2:-30} * 2 ))"); do local p; p="$(gui_pids "$1" | head -1)"; [[ -z "$p" ]] || { echo "$p"; return; }; sleep 0.5; done
}
shot() { screencapture -x "$1" 2>/dev/null && echo "picture: $1"; }

echo; echo "=== 0. test.1 installed in the private Applications folder, before any update"
OUT0="$(app "$FEEDS/good" --update-selftest status)"; echo "$OUT0"
upd_assert "the installed app is 0.3.1-test.1 and can update" test "$(echo "$OUT0" | field version)" = "0.3.1-test.1" -a "$(echo "$OUT0" | field can_update)" = "true"
upd_assert "the installed app has UpdateMac and sq.version test.1 (package id $TEST_PACK_ID); Info.plist says 0.3.1" test -x "$APP/Contents/MacOS/UpdateMac" -a "$(sqv)" = "0.3.1-test.1" -a "$(grep -c "<id>$TEST_PACK_ID</id>" "$APP/Contents/MacOS/sq.version")" -eq 1 -a "$(plist CFBundleShortVersionString)" = "0.3.1"
upd_assert "the installed app's signature verifies before the update" codesign --verify --deep --strict "$APP"
BEFORE="$(tree_hash "$APP")"

echo; echo "=== 1. (a) the start hook: an installed copy starts through it, a copy outside Velopack starts as before"
upd_assert "installed copy: the start hook found nothing to apply and the app ran (same tree afterwards, status printed by test.1)" test "$(tree_hash "$APP")" = "$BEFORE" -a "$(echo "$OUT0" | grep -c '"step":"status","version":"0.3.1-test.1"')" -ge 1
OUTO="$(appx "$OEXE" "$FEEDS/good" --update-selftest status)"; CODEO=$?; echo "$OUTO (exit $CODEO)"
upd_assert "copy outside Velopack (no UpdateMac, no sq.version): starts as before, test.1, exit 0, cannot update" test $CODEO -eq 0 -a ! -e "$OUTSIDE/Contents/MacOS/sq.version" -a "$(echo "$OUTO" | field version)" = "0.3.1-test.1" -a "$(echo "$OUTO" | field can_update)" = "false"
upd_assert "copy outside Velopack: the reason is in words ('does not update itself')" test "$(echo "$OUTO" | field reason | grep -c 'does not update itself')" -ge 1
OUTOC="$(appx "$OEXE" "$FEEDS/good" --update-selftest check)"; CODEOC=$?; echo "$OUTOC (exit $CODEOC)"
upd_assert "copy outside Velopack: Check for Updates… answers in words and changes nothing (the start hook did not apply anything)" test $CODEOC -ne 0 -a "$(echo "$OUTOC" | grep -c 'does not update itself')" -ge 1
upd_assert "copy outside Velopack: its folder was not changed and nothing was written to Velopack's folders" test "$(tree_hash "$OUTSIDE")" = "$(tree_hash "$PLAIN")" -a "$(has_pkg)" -eq 0

echo; echo "=== 2. (d) a feed signed with another key is refused"
OUT1="$(app "$FEEDS/wrong-signature" --update-selftest check)"; CODE1=$?; echo "$OUT1 (exit $CODE1)"
upd_assert "wrong signature: exit 1, 'The update could not be verified'" test $CODE1 -eq 1 -a "$(echo "$OUT1" | field error)" != "" -a "$(echo "$OUT1" | grep -c 'could not be verified')" -ge 1
upd_assert "wrong signature: the app is unchanged, still test.1, and nothing was downloaded" test "$(tree_hash "$APP")" = "$BEFORE" -a "$(sqv)" = "0.3.1-test.1" -a "$(has_pkg)" -eq 0

echo; echo "=== 3. (d) a package changed by one byte is refused (checksum) and deleted"
OUT2="$(app "$FEEDS/damaged" --update-selftest check)"; CODE2=$?; echo "$OUT2 (exit $CODE2)"
upd_assert "damaged package: exit 1, 'The downloaded update is damaged'" test $CODE2 -eq 1 -a "$(echo "$OUT2" | grep -c 'is damaged')" -ge 1
upd_assert "damaged package: no package file is left in $PKGDIR" test "$(has_pkg)" -eq 0
upd_assert "damaged package: the app is unchanged and still test.1" test "$(tree_hash "$APP")" = "$BEFORE" -a "$(app "$FEEDS/good" --update-selftest status | field version)" = "0.3.1-test.1"

echo; echo "=== 4. (b) Check for Updates… finds test.2 and downloads it"
OUT3="$(app "$FEEDS/good" --update-selftest check)"; CODE3=$?; echo "$OUT3 (exit $CODE3)"
upd_assert "check: exit 0, test.2 available and downloaded (ready), with its notes" test $CODE3 -eq 0 -a "$(echo "$OUT3" | field available)" = "0.3.1-test.2" -a "$(echo "$OUT3" | field state)" = "ready" -a "$(echo "$OUT3" | field notes | grep -c 'Test build 2')" -ge 1
upd_assert "check: the package is in $PKGDIR" test "$(ls "$PKGDIR" 2>/dev/null | grep -c 'test.2.*full.nupkg')" -ge 1
upd_assert "check: the app itself is still test.1 (a check does not apply)" test "$(tree_hash "$APP")" = "$BEFORE"

echo; echo "=== 5. (e) the start hook: a downloaded package that waits is applied when the app starts (updates-S31)"
# Velopack's start hook (desk_update::start_hook, the first thing main does) finds the package of step 4, quits, applies it and starts the new
# version again with the same arguments (through `open`, so its stdout is not ours: it also appends its line to $WORK/selftest.out, which
# the selftest does when COLIMA_DESK_UPDATE_SELFTEST_OUT is set): this `status` run is replaced by a `status` run of test.2.
rm -f "$WORK/selftest.out"
OUT4="$(app "$FEEDS/good" --update-selftest status)"; CODE4=$?; echo "$OUT4 (exit $CODE4)"
for _ in $(seq 60); do [[ "$(sqv)" == "0.3.1-test.2" && -s "$WORK/selftest.out" ]] && break; sleep 0.5; done
echo "the line the relaunched process wrote: $(cat "$WORK/selftest.out" 2>/dev/null)"
upd_assert "start hook: the app in the private folder was replaced by the hook (sq.version test.2)" test "$(sqv)" = "0.3.1-test.2" -a "$(tree_hash "$APP")" != "$BEFORE"
upd_assert "start hook: the relaunched process (started by the applier with the same arguments) reports 0.3.1-test.2" test "$(grep -c '"step":"status","version":"0.3.1-test.2"' "$WORK/selftest.out" 2>/dev/null)" -eq 1
upd_assert "start hook: nothing of test.1's own status line (the hook ran before the app): the run's stdout and the file have no test.1" test "$(echo "$OUT4" | grep -c '"version":"0.3.1-test.1"')" -eq 0 -a "$(grep -c '"version":"0.3.1-test.1"' "$WORK/selftest.out")" -eq 0
upd_assert "start hook: the applier's log says it started the app again (open ... --args --update-selftest status)" test "$(grep -c 'Starting application: open .*--args", "--update-selftest", "status"' "$H/Library/Logs/velopack_$TEST_PACK_ID.log")" -ge 1
upd_assert "start hook: Info.plist CFBundleShortVersionString 0.3.1, DeskVersion 0.3.1-test.2" test "$(plist CFBundleShortVersionString)" = "0.3.1" -a "$(plist DeskVersion)" = "0.3.1-test.2"
upd_assert "start hook: the updated app's code signature verifies (codesign --verify --deep --strict)" codesign --verify --deep --strict "$APP"

echo; echo "=== 6. (c) Install Update through the app: back to test.1, then check, download and Install Update in one process"
install_test1
BEFORE="$(tree_hash "$APP")"
upd_assert "test.1 is back (sq.version test.1, Velopack's folders of the test id are empty)" test "$(sqv)" = "0.3.1-test.1" -a "$(has_pkg)" -eq 0
# the relaunched app is the window (Install Update restarts it with no arguments), so its stdout must not be a pipe this script waits on
app "$FEEDS/good" --update-selftest install > "$WORK/install.out" 2>&1 < /dev/null &
wait $!; CODE5=$?
OUT5="$(cat "$WORK/install.out")"; echo "$OUT5 (exit $CODE5)"
upd_assert "install: the test.1 process found test.2 and downloaded it (ready)" test "$(echo "$OUT5" | grep -c '"step":"check","version":"0.3.1-test.1".*"state":"ready","available":"0.3.1-test.2"')" -ge 1
upd_assert "install: install_and_restart returned Ok in the test.1 process (step install, no error), exit 0" test $CODE5 -eq 0 -a "$(echo "$OUT5" | grep -c '"step":"install","version":"0.3.1-test.1".*"error":null')" -ge 1
for _ in $(seq 120); do [[ "$(sqv)" == "0.3.1-test.2" ]] && break; sleep 0.5; done
upd_assert "install: the app in the private folder is test.2 (sq.version $(sqv), Info.plist DeskVersion $(plist DeskVersion))" test "$(sqv)" = "0.3.1-test.2" -a "$(plist DeskVersion)" = "0.3.1-test.2" -a "$(plist CFBundleShortVersionString)" = "0.3.1"
NEWPID="$(gui_wait "$EXE" 40)"
upd_assert "install: the app was started again by the applier (pid ${NEWPID:-none}, no arguments)" test -n "$NEWPID"
if [[ -n "$NEWPID" ]]; then
  echo "relaunched process: $(ps -o command= -p "$NEWPID")"
  echo "its environment's HOME: $(ps -E -o command= -p "$NEWPID" 2>/dev/null | tr ' ' '\n' | grep '^HOME=' | head -1) (the private one is $H)"
  upd_assert "install: the relaunched process runs the executable of the test.2 app (its sq.version, $(sqv))" test "$(ps -o command= -p "$NEWPID" | grep -c "$EXE")" -ge 1 -a "$(sqv)" = "0.3.1-test.2"
  sleep 4
  shot "$WORK/relaunched.png"
  upd_assert "install: the relaunched app still runs 4 s later" kill -0 "$NEWPID"
  upd_assert "install: the relaunched app's executable on disk is the one of the test.2 package (it holds the version 0.3.1-test.2)" test "$(strings -a "$EXE" | grep -c '0.3.1-test.2')" -ge 1
  kill "$NEWPID" 2>/dev/null
fi
upd_assert "install: the updated app's code signature verifies (codesign --verify --deep --strict)" codesign --verify --deep --strict "$APP"
upd_assert "install: UpdateMac and the app are signed alike after the update (hardened runtime kept)" test "$(codesign -dvv "$APP" 2>&1 | grep -c 'flags=.*runtime')" -ge 1 -a "$(codesign -dvv "$APP/Contents/MacOS/UpdateMac" 2>&1 | grep -c 'flags=.*runtime')" -ge 1
OUT5B="$(app "$FEEDS/good" --update-selftest status)"; echo "$OUT5B"
upd_assert "the replaced app reports 0.3.1-test.2" test "$(echo "$OUT5B" | field version)" = "0.3.1-test.2"

echo; echo "=== 7. after the update the same feed has nothing newer"
OUT6="$(app "$FEEDS/good" --update-selftest check)"; echo "$OUT6"
upd_assert "test.2 checks against the same feed: up to date" test "$(echo "$OUT6" | field state)" = "up-to-date"

echo; echo "=== 8. the updated app starts as a window (the start hook leaves a normal start alone)"
app "$FEEDS/good" --backend fake --world busy-20 > "$WORK/gui.log" 2>&1 &
STARTED+=($!)
GUIPID="$(gui_wait "$EXE" 20)"
upd_assert "the updated app runs its window (pid ${GUIPID:-none})" test -n "$GUIPID"
sleep 6
shot "$WORK/updated-app.png"
upd_assert "the updated app still runs 6 s later (the start hook did not restart or apply anything)" test -n "$GUIPID" && kill -0 "$GUIPID"
[[ -z "$GUIPID" ]] || kill "$GUIPID" 2>/dev/null

echo; echo "=== 9. nothing outside the private world was touched"
upd_assert "the person's own ~/Library/Caches/velopack/$TEST_PACK_ID does not exist (all of Velopack's folders were in the private HOME)" test ! -e "$REAL_VELOPACK"
sleep 1
upd_assert "no process of ours is left (the private apps are closed)" test -z "$(gui_pids "$EXE")$(gui_pids "$OEXE")"
echo
if [[ $UPD_FAILS -eq 0 ]]; then echo "MAC UPDATE OK (log: $LOG)"; else echo "MAC UPDATE FAILED: $UPD_FAILS check(s) (log: $LOG)"; exit 1; fi
