#!/bin/bash
# Installs each package in a throw-away container (docker run --rm, a public base image; nothing on this machine is installed or
# touched), starts the app under Xvfb on its fake world, takes a picture of the screen, uninstalls, and checks no file is left.
#   packaging/test/run.sh [DIST_DIR] [OUT_DIR]      default dist/linux and tmp/package-test
# The base images' glibc must be at least the build host's: Scripts/release-linux.sh builds on Ubuntu 22.04, so any image from there up works.
# Images: DEB_IMAGE (default ubuntu:24.04), RPM_IMAGE (fedora:40), APPIMAGE_IMAGE (ubuntu:24.04).
set -euo pipefail
cd "$(dirname "$0")/../.."
DIST="$(cd "${1:-dist/linux}" && pwd)"
OUT="${2:-tmp/package-test}"; mkdir -p "$OUT"; OUT="$(cd "$OUT" && pwd)"
HERE="$PWD/packaging/test"
# A container that has not ended in 20 minutes (a stalled package mirror) is stopped and the package fails.
# Every container is a throw-away one (--rm), labelled so it is plain whose it is; it hands /out back to the user that started it.
run() {
  echo "=== $1 in $2"
  timeout 20m docker run --rm --label colima-desk-release=1 -v "$DIST:/pkgs:ro" -v "$HERE:/t:ro" -v "$OUT:/out" "$2" \
    bash -c 'bash /t/"$0"; rc=$?; chown -R "$1" /out 2>/dev/null; exit $rc' "$3" "$(id -u):$(id -g)" 2>&1 | tee "$OUT/$1.log" | tail -25
}
# The three containers run side by side (each spends most of its time downloading Xvfb and ImageMagick); each writes its own log and picture.
run deb "${DEB_IMAGE:-ubuntu:24.04}" deb-in-container.sh &
run rpm "${RPM_IMAGE:-fedora:40}" rpm-in-container.sh &
run appimage "${APPIMAGE_IMAGE:-ubuntu:24.04}" appimage-in-container.sh &
wait
fail=0
# One line per package and image: RESULT <package> <image>: PASS or FAIL (<what>). The window must draw: a screenshot of one or two
# colours (a window that opened but draws nothing, as on Ubuntu 22.04 before the X11 visual fix) is a FAIL.
result() {   # result <package> <image> <log> <marker>...: PASS when the log holds every marker
  local package="$1" image="$2" log="$3" missing=""; shift 3
  for marker in "$@"; do grep -q "$marker" "$log" || missing="$missing [$marker]"; done
  if [[ -z "$missing" ]]; then echo "RESULT $package $image: PASS"; else echo "RESULT $package $image: FAIL, missing$missing"; echo "FAIL: $package"; fail=1; fi
}
result deb "${DEB_IMAGE:-ubuntu:24.04}" "$OUT/deb.log" "UNINSTALL CLEAN" "NO FOLDER LEFT" "APP STILL RUNNING" "WINDOW DRAWN"
result rpm "${RPM_IMAGE:-fedora:40}" "$OUT/rpm.log" "UNINSTALL CLEAN" "NO FOLDER LEFT" "APP STILL RUNNING" "WINDOW DRAWN"
result appimage "${APPIMAGE_IMAGE:-ubuntu:24.04}" "$OUT/appimage.log" "APPIMAGE UPDATES ITSELF" "APPIMAGE STILL RUNNING" "WINDOW DRAWN"
[[ $fail == 0 ]] && echo "PACKAGE TESTS OK (pictures in $OUT)"
exit $fail
