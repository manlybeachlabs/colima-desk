#!/bin/bash
# The rule of updates-S10: a pre-release version (semver with a "-" part: 0.3.1-beta.1, 0.3.1-test.2) is never published on the stable
# channel, because the stable feed address (releases/latest/download) is the newest GitHub release that is not a pre-release: a pre-release
# put there is either not found or, worse, found as the latest. A test build says so with --test-version (package-linux.sh,
# release-linux.sh) or --test-id (package-mac.sh).
#   Scripts/check-release-version.sh VERSION CHANNEL TEST      CHANNEL: stable, beta, linux-stable, osx-beta, ...   TEST: 1 for a test build
# Exit 0 when the version may be packaged on that channel; exit 1 with a sentence when not. Used by the three packaging scripts.
set -u
version="${1:?usage: check-release-version.sh VERSION CHANNEL TEST}"; channel="${2:?channel}"; test_build="${3:-0}"
if [[ "$version" == *-* && "${channel##*-}" == stable && "$test_build" != 1 ]]; then
  echo "the version $version is a pre-release and cannot go on the stable channel (the feed address releases/latest/download never reaches a pre-release): use a version without a '-' part, or --channel beta once a beta feed exists, or mark this a test build (--test-version; --test-id for the Mac)" >&2
  exit 1
fi
exit 0
