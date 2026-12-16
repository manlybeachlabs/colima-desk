#!/bin/bash
# The shared gate (copied from Castle's gate.sh, cut down to this repo). Every branch passes it before it is merged, on Linux and on macOS alike:
#   cargo fmt --check, clippy -D warnings, cargo test, cargo deny check licenses bans, third-party notices, VERSION, crate layering, case ids of Rust tests, the case tables
#   name real Rust tests, doc links, brand and privacy, the script tests. Ends with GATE OK.
#   Scripts/gate.sh            # everything
#   Scripts/gate.sh --checks   # the Python checks and script tests only (seconds): no cargo fmt, clippy, test or deny
#   Scripts/gate.sh --cli      # also: every cdesk flow on the Rust fakes (Scripts/e2e/rust-flows.sh, no window needed)
#   Scripts/gate.sh --rust     # the same as no flag (kept so older commands still work)
set -euo pipefail
SECONDS=0
cd "$(cd "$(dirname "$0")/.." && pwd)"
export PYTHONDONTWRITEBYTECODE=1
checks_only=0
run_cli=0
for argument in "$@"; do
  case "$argument" in
    --checks) checks_only=1 ;;
    --cli) run_cli=1 ;;
    --rust) ;;
    *) echo "usage: Scripts/gate.sh [--checks] [--cli] [--rust]" >&2; exit 2 ;;
  esac
done
export PATH="$HOME/.cargo/bin:$PATH"
rust_crate_count() { ls -d crates/*/Cargo.toml apps/*/Cargo.toml 2>/dev/null | wc -l | tr -d ' '; }
step() {   # step <label> <command...>: run it, stop at the first red
  local label="$1"; shift
  echo "[${SECONDS}s] == $label"
  "$@" || { echo "GATE FAILED: $label"; exit 1; }
}
script_tests() {   # the unit tests of the gate's own scripts and of the cdesk flow runner (no cargo, no window)
  local log
  log="$(mktemp)"
  for script_test in Scripts/tests/test_checks.py Scripts/e2e/tests/test_cli_flow.py; do
    python3 -I "$script_test" > "$log" 2>&1 || { tail -20 "$log"; rm -f "$log"; echo "failed: $script_test"; return 1; }
  done
  rm -f "$log"
}
rust_cargo() {   # fmt, clippy, tests, deny; an empty workspace (no crate yet) passes
  if [[ "$(rust_crate_count)" == "0" ]]; then echo "[${SECONDS}s] == cargo: no crate in crates/ or apps/ yet, nothing to build (passes)"; return 0; fi
  command -v cargo >/dev/null || { echo "GATE FAILED: cargo is not installed (rustup, then rust-toolchain.toml picks the version)"; exit 1; }
  if ! cargo deny --version >/dev/null 2>&1; then echo "[${SECONDS}s] == installing cargo-deny"; cargo install --locked cargo-deny || { echo "GATE FAILED: cargo install --locked cargo-deny"; exit 1; }; fi
  step "cargo fmt --check" cargo fmt --all --check
  step "cargo clippy --workspace --all-targets -- -D warnings" nice -n 10 cargo clippy --workspace --all-targets -j 4 -- -D warnings
  step "cargo test --workspace" nice -n 10 cargo test --workspace -j 4
  step "cargo deny check licenses bans (deny.toml)" cargo deny check licenses bans
  if [[ -f apps/colima_desk/Cargo.toml ]]; then step "third-party notices are current (Scripts/notices.py --check)" python3 Scripts/notices.py --check; fi
}
version_agrees() {   # VERSION (what the packages and the release tag read) is the workspace version in Cargo.toml
  local file cargo
  file="$(tr -d '[:space:]' < VERSION)"
  cargo="$(sed -n '/^\[workspace.package\]/,/^\[/s/^version = "\(.*\)"/\1/p' Cargo.toml)"
  [[ -n "$file" && "$file" == "$cargo" ]] || { echo "VERSION says '$file' but Cargo.toml [workspace.package] says '$cargo'"; return 1; }
}
[[ $checks_only -eq 1 ]] || rust_cargo
step "VERSION is the Cargo workspace version" version_agrees
step "crate layering (Scripts/check-crate-layers.py)" python3 Scripts/check-crate-layers.py
step "case ids in Rust test names (Scripts/check-case-test-names-rs.py)" python3 Scripts/check-case-test-names-rs.py
step "case tables name real Rust tests (Scripts/check-case-tables-rs.py)" python3 Scripts/check-case-tables-rs.py
step "doc links (Scripts/check-doc-links.py)" python3 Scripts/check-doc-links.py
step "brand and privacy (Scripts/check-brand.py)" python3 Scripts/check-brand.py
step "script tests (Scripts/tests/test_checks.py, Scripts/e2e/tests)" script_tests
if [[ $checks_only -eq 1 ]]; then echo "[${SECONDS}s] CHECKS OK"; exit 0; fi
if [[ $run_cli -eq 1 ]]; then
  step "cli: every cdesk flow on the Rust fakes (Scripts/e2e/rust-flows.sh)" Scripts/e2e/rust-flows.sh
  names="$(cd Scripts/e2e/flows && ls *.yaml | sed 's/\.yaml$//' | paste -sd'|' -)"
  if pgrep -fl fake-dockerd | grep -E "/tmp/dk-($names)-" ; then echo "GATE FAILED: a fake daemon of a flow is still running"; exit 1; fi
fi
echo "[${SECONDS}s] GATE OK"
