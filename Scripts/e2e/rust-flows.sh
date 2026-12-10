#!/bin/bash
# Run the cdesk step files (Scripts/e2e/flows) with the Rust binary on the fake tools (the Swift fake-colima, fake-dockerd, fake-kubectl):
#   Scripts/e2e/rust-flows.sh [flow ...]      # no flow: every one; ends with the number of flows that failed
# Builds apps/cdesk (cargo build -p cdesk) and the fakes (swift build --product fake-*) when missing. Never touches your own Docker, kube or Colima:
# cli_flow.py gives every run private homes under /tmp/dk-<id> (docs/spec-cdesk.md).
set -uo pipefail
cd "$(cd "$(dirname "$0")/../.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
nice -n 10 cargo build -p cdesk -j 4 >&2 || { echo "FAIL: cargo build -p cdesk"; exit 3; }
target_dir="$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
for p in fake-colima fake-dockerd fake-kubectl; do
  [[ -x .build/debug/$p ]] || nice -n 10 swift build --scratch-path .build -j 4 --product "$p" >&2 || { echo "FAIL: swift build $p"; exit 3; }
done
flows=("$@")
[[ ${#flows[@]} -eq 0 ]] && flows=($(ls Scripts/e2e/flows | sed -E 's/\.(yaml|yml|json)$//' | sort -u))
failed=0
for flow in "${flows[@]}"; do
  python3 -I Scripts/e2e/cli_flow.py "$flow" --cdesk "$target_dir/debug/cdesk" || failed=$((failed + 1))
done
echo "rust e2e: ${#flows[@]} flow(s), $failed failed"
[[ $failed -eq 0 ]]
