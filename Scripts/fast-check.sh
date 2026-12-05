#!/bin/bash
# The fast loop (copied from Castle's fast-check.sh, cut down): build and run one test target, then the quick checks.
# Seconds to a minute, not the whole gate.
#   Scripts/fast-check.sh <TestTarget> [more args for swift test]
#   Scripts/fast-check.sh DeskKitTests
# Run Scripts/gate.sh once when the work item is finished.
set -euo pipefail
cd "$(cd "$(dirname "$0")/.." && pwd)"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
if [[ $# -lt 1 ]]; then echo "usage: Scripts/fast-check.sh <TestTarget> [swift test args]" >&2; exit 2; fi
target="$1"; shift
SECONDS=0
echo "== build $target"
nice -n 10 swift build --scratch-path .build -j 4 --target "$target" 2>&1 | grep -E "error:|Compiling|Build complete" | grep -v Compiling | tail -20
echo "== test $target"
set +e
nice -n 10 swift test --scratch-path .build -j 4 --skip-build --filter "^${target}\." "$@" 2>&1 | sed $'s/\x1b\\[[0-9;]*m//g' | grep -E "error:|failed|✘|Test run with|Executed [0-9]+ tests?" | head -40
status=${PIPESTATUS[0]}
set -e
[[ $status -eq 0 ]] || { echo "FAIL: swift test exited $status"; exit $status; }
echo "== quick checks"
python3 Scripts/check-layering.py | tail -1
python3 Scripts/check-tca-targets.py | tail -1
python3 Scripts/check-brand.py | tail -1
echo "== done in $SECONDS s (run Scripts/gate.sh once when the item is finished)"
