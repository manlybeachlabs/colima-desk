#!/bin/bash
# The shared gate (copied from Castle's gate.sh, cut down to this repo). Every branch passes it before it is merged:
#   checks (layering, TCA targets, case ids in test names, doc links, brand and privacy, notices), build, every test. Ends with GATE OK.
#   Scripts/gate.sh            # everything
#   Scripts/gate.sh --checks   # the Python checks only (seconds)
set -euo pipefail
SECONDS=0
cd "$(cd "$(dirname "$0")/.." && pwd)"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export PYTHONDONTWRITEBYTECODE=1
checks_only=0
for argument in "$@"; do
  case "$argument" in
    --checks) checks_only=1 ;;
    *) echo "usage: Scripts/gate.sh [--checks]" >&2; exit 2 ;;
  esac
done
echo "[${SECONDS}s] == layering (Scripts/check-layering.py)"; python3 Scripts/check-layering.py
echo "[${SECONDS}s] == TCA targets (Scripts/check-tca-targets.py, docs/tca-conventions.md)"; python3 Scripts/check-tca-targets.py
echo "[${SECONDS}s] == case ids in test names (Scripts/check-case-test-names.py)"; python3 Scripts/check-case-test-names.py
echo "[${SECONDS}s] == doc links (Scripts/check-doc-links.py)"; python3 Scripts/check-doc-links.py
echo "[${SECONDS}s] == brand and privacy (Scripts/check-brand.py)"; python3 Scripts/check-brand.py
echo "[${SECONDS}s] == third-party notices up to date (Scripts/notices.py --check)"; python3 Scripts/notices.py --check
echo "[${SECONDS}s] == script tests (Scripts/tests)"; python3 -m unittest discover -s Scripts/tests -p "test_*.py" 2>&1 | tail -1
if [[ $checks_only -eq 1 ]]; then echo "[${SECONDS}s] CHECKS OK"; exit 0; fi
echo "[${SECONDS}s] == build"
mkdir -p .build
set +e
nice -n 10 swift build --scratch-path .build -j 4 > .build/gate-build.log 2>&1
status=$?
set -e
grep -E "error:|Build complete" .build/gate-build.log | tail -20 || true
[[ $status -eq 0 ]] || { echo "GATE FAILED: build (log: .build/gate-build.log)"; exit 1; }
echo "[${SECONDS}s] == tests"
set +e
nice -n 10 swift test --scratch-path .build -j 4 2>&1 | sed $'s/\x1b\\[[0-9;]*m//g' > .build/gate-test.log
status=$?
set -e
grep -E "error:|✘|failed|Test run with|Executed [0-9]+ tests?, with" .build/gate-test.log | tail -30 || true
[[ $status -eq 0 ]] || { echo "GATE FAILED: swift test exited $status (log: .build/gate-test.log)"; exit 1; }
echo "[${SECONDS}s] GATE OK"
