#!/bin/bash
# The fast loop for one Rust crate (the Rust counterpart of fast-check.sh): its tests only, niced, 4 jobs.
#   Scripts/rs-fast.sh desk_state [more args for cargo test]
# Run Scripts/gate.sh --rust once when the work item is finished.
set -euo pipefail
cd "$(cd "$(dirname "$0")/.." && pwd)"
export PATH="$HOME/.cargo/bin:$PATH"
if [[ $# -lt 1 ]]; then echo "usage: Scripts/rs-fast.sh <crate> [cargo test args]" >&2; exit 2; fi
crate="$1"; shift
exec nice -n 10 cargo test -p "$crate" -j 4 "$@"
