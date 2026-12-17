#!/bin/bash
# Runs INSIDE the throw-away container of update-system.sh (root, so the update installs without pkexec): install test.1, then update to test.2.
# /pkg1 has the test.1 packages, /feeds the three feeds, KIND is deb or rpm, COLIMA_DESK_UPDATE_TEST_KEY the public key of the feeds' signature.
set -uo pipefail
export DEBIAN_FRONTEND=noninteractive
FAILS=0
check() { local what="$1"; shift; if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; FAILS=$((FAILS + 1)); fi; }
field() { python3 -c 'import json,sys; d=json.loads(sys.stdin.read().strip().splitlines()[-1]); v=d.get(sys.argv[1]); print("" if v is None else (v if isinstance(v,str) else json.dumps(v)))' "$1"; }
if [[ "$KIND" == deb ]]; then
  apt-get update -qq >/dev/null
  apt-get install -y -qq python3 xvfb x11-utils imagemagick dbus-x11 >/dev/null 2>&1
  apt-get install -y -qq /pkg1/colima-desk_*.deb 2>&1 | tail -3
  installed_version() { dpkg-query -W -f='${Version}' colima-desk; }
  WANT_V1='0.3.1~test.1'; WANT_V2='0.3.1~test.2'
else
  # --skip-unavailable: a name a release does not have is skipped (the picture tools are optional); python3, Xvfb and dbus-launch are not
  dnf install -y -q --skip-unavailable python3 xorg-x11-server-Xvfb dbus-x11 xorg-x11-utils ImageMagick 2>&1 | tail -3
  command -v python3 Xvfb dbus-launch >/dev/null || { echo "FAIL: the test tools did not install"; exit 1; }
  dnf install -y -q /pkg1/colima-desk-*.rpm 2>&1 | tail -3
  installed_version() { rpm -q --qf '%{VERSION}-%{RELEASE}' colima-desk; }
  WANT_V1='0.3.1-0.test.1'; WANT_V2='0.3.1-0.test.2'
fi
echo "=== installed: $(installed_version)  (install-kind: $(cat /usr/share/colima-desk/install-kind))"
check "test.1 is installed ($WANT_V1)" test "$(installed_version)" = "$WANT_V1"
check "the package wrote install-kind $KIND" test "$(cat /usr/share/colima-desk/install-kind)" = "$KIND"

export HOME=/tmp/home XDG_CONFIG_HOME=/tmp/xc XDG_DATA_HOME=/tmp/xd XDG_CACHE_HOME=/tmp/home/.cache XDG_RUNTIME_DIR=/tmp/xr DESK_SYSTEM_DOCKER_SOCKET=/nonexistent
mkdir -p "$HOME" "$XDG_CONFIG_HOME" "$XDG_DATA_HOME" "$XDG_RUNTIME_DIR"; chmod 700 "$XDG_RUNTIME_DIR"
Xvfb :99 -screen 0 1280x800x24 >/tmp/xvfb.log 2>&1 &
sleep 2; export DISPLAY=:99
eval "$(dbus-launch --sh-syntax)"
app() { local feed="$1"; shift; COLIMA_DESK_UPDATE_FEED="$feed" /usr/bin/colima-desk "$@"; }
cache() { ls "$HOME/.cache/colima-desk/updates" 2>/dev/null; }

echo; echo "=== 0. status before any update"
OUT0="$(app /feeds/good --update-selftest status)"; echo "$OUT0"
check "the installed package is 0.3.1-test.1 and can update" test "$(echo "$OUT0" | field version)" = "0.3.1-test.1" -a "$(echo "$OUT0" | field can_update)" = "true"

echo; echo "=== 1. a package list signed with another key is refused"
OUT1="$(app /feeds/wrong-signature --update-selftest check)"; CODE1=$?; echo "$OUT1 (exit $CODE1)"
check "wrong signature: exit 1, 'could not be verified', nothing downloaded" test $CODE1 -eq 1 -a "$(echo "$OUT1" | grep -c 'could not be verified')" -ge 1 -a -z "$(cache | grep -v '^$')"
check "wrong signature: still $WANT_V1" test "$(installed_version)" = "$WANT_V1"

echo; echo "=== 2. a package changed by one byte is refused (SHA-256) and deleted"
OUT2="$(app /feeds/damaged --update-selftest check)"; CODE2=$?; echo "$OUT2 (exit $CODE2)"
check "damaged package: exit 1, 'is damaged'" test $CODE2 -eq 1 -a "$(echo "$OUT2" | grep -c 'is damaged')" -ge 1
check "damaged package: nothing is left in the cache" test -z "$(cache)"
check "damaged package: still $WANT_V1" test "$(installed_version)" = "$WANT_V1"

echo; echo "=== 3. Check for Updates… finds test.2 and downloads it"
OUT3="$(app /feeds/good --update-selftest check)"; CODE3=$?; echo "$OUT3 (exit $CODE3)"
check "check: exit 0, test.2 available, downloaded (ready), with its notes" test $CODE3 -eq 0 -a "$(echo "$OUT3" | field available)" = "0.3.1-test.2" -a "$(echo "$OUT3" | field state)" = "ready" -a "$(echo "$OUT3" | field notes | grep -c 'Test build 2')" -ge 1
echo "cache: $(cache | tr '\n' ' ')"
check "check: the package file is in the cache" test "$(cache | grep -c "\.$KIND$")" -eq 1

echo; echo "=== 4. Install Update: the package manager installs it, the app starts again"
T0="$(date +%s)"
OUT4="$(app /feeds/good --update-selftest install)"; CODE4=$?; echo "$OUT4 (exit $CODE4)"
check "install: exit 0" test $CODE4 -eq 0
# the install ran inside that call (as root, directly): the database already says test.2
echo "package database now: $(installed_version)"
check "the package database reads $WANT_V2" test "$(installed_version)" = "$WANT_V2"
NEWPID=""
for _ in $(seq 40); do
  for p in /proc/[0-9]*; do
    if [[ "$(readlink "$p/exe" 2>/dev/null)" == /usr/bin/colima-desk ]] && ! tr '\0' ' ' < "$p/cmdline" | grep -q -- "--update-selftest"; then NEWPID="${p#/proc/}"; fi
  done
  [[ -n "$NEWPID" ]] && break; sleep 0.5
done
[[ -n "$NEWPID" ]] && echo "relaunched process: pid $NEWPID, $(( $(date +%s) - T0 ))s after the install call: $(tr '\0' ' ' < /proc/$NEWPID/cmdline)"
check "the app was started again (/usr/bin/colima-desk is running)" test -n "$NEWPID"
sleep 3
[[ -n "$NEWPID" ]] && import -display "$DISPLAY" -window root /out/relaunched-$KIND.png 2>/dev/null && echo "picture: relaunched-$KIND.png"
check "the relaunched app still runs 3 s later" test -d "/proc/${NEWPID:-none}"
OUT5="$(app /feeds/good --update-selftest status)"; echo "$OUT5"
check "/usr/bin/colima-desk now reports 0.3.1-test.2" test "$(echo "$OUT5" | field version)" = "0.3.1-test.2"
check "the cache is clean after the install" test -z "$(cache)"
check "the relaunched process runs the new binary (its exe is not marked deleted)" test -n "$NEWPID" -a "$(readlink /proc/${NEWPID:-0}/exe | grep -c deleted)" -eq 0

echo; echo "=== 5. test.2 against the same feed: up to date"
OUT6="$(app /feeds/good --update-selftest check)"; echo "$OUT6"
check "up to date" test "$(echo "$OUT6" | field state)" = "up-to-date"
echo
[[ $FAILS -eq 0 ]] && echo "SYSTEM UPDATE OK ($KIND)" || echo "SYSTEM UPDATE FAILED: $FAILS check(s)"
