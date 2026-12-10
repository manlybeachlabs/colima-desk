#!/bin/bash
# Installs each package in a throw-away container (docker run --rm, a public base image; nothing on this machine is installed or
# touched), starts the app under Xvfb on its fake world, takes a picture of the screen, uninstalls, and checks no file is left.
#   packaging/test/run.sh [DIST_DIR] [OUT_DIR]      default dist/linux and tmp/package-test
# The base images' glibc must be at least the build host's: build in CI on Ubuntu 22.04, or test with an image as new as the builder.
set -euo pipefail
cd "$(dirname "$0")/../.."
DIST="$(cd "${1:-dist/linux}" && pwd)"
OUT="${2:-tmp/package-test}"; mkdir -p "$OUT"; OUT="$(cd "$OUT" && pwd)"
HERE="$PWD/packaging/test"
run() { echo "=== $1 in $2"; docker run --rm -v "$DIST:/pkgs:ro" -v "$HERE:/t:ro" -v "$OUT:/out" "$2" bash /t/"$3" 2>&1 | tee "$OUT/$1.log" | tail -25; }
run deb "${DEB_IMAGE:-ubuntu:24.04}" deb-in-container.sh
run rpm "${RPM_IMAGE:-fedora:40}" rpm-in-container.sh
run appimage "${APPIMAGE_IMAGE:-ubuntu:24.04}" appimage-in-container.sh
fail=0
grep -q "UNINSTALL CLEAN" "$OUT/deb.log" || { echo "FAIL: deb"; fail=1; }
grep -q "UNINSTALL CLEAN" "$OUT/rpm.log" || { echo "FAIL: rpm"; fail=1; }
grep -q "APP STILL RUNNING" "$OUT/deb.log" || { echo "FAIL: deb did not start"; fail=1; }
grep -q "APP STILL RUNNING" "$OUT/rpm.log" || { echo "FAIL: rpm did not start"; fail=1; }
grep -q "APPIMAGE STILL RUNNING" "$OUT/appimage.log" || { echo "FAIL: AppImage did not start"; fail=1; }
[[ $fail == 0 ]] && echo "PACKAGE TESTS OK (pictures in $OUT)"
exit $fail
