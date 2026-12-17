#!/bin/bash
# A .deb or .rpm copy updates itself through its package manager, for real, on a local feed (updates-S17 to S20): build 0.3.1-test.1 and
# 0.3.1-test.2, then in a throw-away container (docker run --rm, a public base image, root so there is no pkexec prompt) install test.1, run the
# program's own Check for Updates… and Install Update (`colima-desk --update-selftest check|install`) against a mounted feed folder with the signed
# package list of test.2, and read the package database. A feed signed with another key and a package changed by one byte are refused.
#   packaging/test/update-system.sh deb|rpm [WORKDIR]       default tmp/update-<kind>;  DEB_IMAGE (ubuntu:24.04), RPM_IMAGE (fedora:42)
# (packaging/test/update-deb.sh and update-rpm.sh call this.) Needs docker and the build tools of Scripts/package-linux.sh (see update-appimage.sh).
# Only the container this script starts is touched: nothing is installed on this computer and no other container, image or volume is used.
set -uo pipefail
cd "$(dirname "$0")/../.."
KIND="${1:?usage: update-system.sh deb|rpm [WORKDIR]}"
[[ "$KIND" == deb || "$KIND" == rpm ]] || { echo "the kind is deb or rpm" >&2; exit 2; }
mkdir -p "${2:-tmp/update-$KIND}"; WORK="$(cd "${2:-tmp/update-$KIND}" && pwd)"
# shellcheck source=packaging/test/update-lib.sh
. packaging/test/update-lib.sh
upd_build
upd_make_keys
LOG="$WORK/update-$KIND.log"; exec > >(tee "$LOG") 2>&1
IMAGE="${DEB_IMAGE:-ubuntu:24.04}"; [[ "$KIND" == rpm ]] && IMAGE="${RPM_IMAGE:-fedora:42}"

# --- the feeds: the package list of test.2 signed with the test key, with another key, and with one package byte changed ----------------------------
FEEDS="$WORK/feeds"; rm -rf "$FEEDS"; mkdir -p "$FEEDS/good" "$FEEDS/wrong-signature" "$FEEDS/damaged"
P2="$WORK/pkg/test2"
for d in good wrong-signature damaged; do
  cp "$P2"/colima-desk_*.deb "$P2"/colima-desk-*.rpm "$P2/linux-packages.stable.json" "$FEEDS/$d/"
done
upd_sign good "$FEEDS/good/linux-packages.stable.json" "$FEEDS/damaged/linux-packages.stable.json"
upd_sign other "$FEEDS/wrong-signature/linux-packages.stable.json"
for p in "$FEEDS/damaged/"*."$KIND"; do upd_flip_byte "$p"; done
echo "== feeds:"; ls -l "$FEEDS"/*/; cat "$FEEDS/good/linux-packages.stable.json"
OUT="$WORK/container-out"; mkdir -p "$OUT"
echo "== docker run --rm $IMAGE (root, no pkexec): $KIND test.1 -> test.2"
docker run --rm -e KIND="$KIND" -e COLIMA_DESK_UPDATE_TEST_KEY="$PUB" \
  -v "$WORK/pkg/test1:/pkg1:ro" -v "$FEEDS:/feeds:ro" -v "$PWD/packaging/test:/t:ro" -v "$OUT:/out" \
  "$IMAGE" bash /t/update-system-in-container.sh 2>&1 | tee "$OUT/container.log"
if grep -q "SYSTEM UPDATE OK" "$OUT/container.log"; then echo "$(echo "$KIND" | tr a-z A-Z) UPDATE OK (log: $LOG)"; exit 0; fi
echo "$(echo "$KIND" | tr a-z A-Z) UPDATE FAILED (log: $LOG)"; exit 1
