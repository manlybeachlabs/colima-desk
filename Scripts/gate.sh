#!/bin/bash
# The shared gate (copied from Castle's gate.sh, cut down to this repo). Every branch passes it before it is merged:
#   checks (layering, TCA targets, case ids in test names, doc links, brand and privacy, only Colima named, notices), build, every test. Ends with GATE OK.
#   Scripts/gate.sh            # everything
#   Scripts/gate.sh --checks   # the Python checks only (seconds); includes the three Rust ones (crate layering, case ids of Rust tests, case tables name real tests)
#   Scripts/gate.sh --rust     # the Rust gate only (the default on Linux): cargo fmt --check, clippy -D warnings, cargo test, cargo deny check licenses bans,
#                              # crate layering, case ids of Rust tests, the case tables name real Rust tests, doc links, brand. On macOS the default run does the Swift gate and then this Rust part too.
#   Scripts/gate.sh --ui       # also: the runner proofs, the accessibility smoke on the debug app (skeleton flow) and the cdesk flows (Scripts/ui, Scripts/e2e)
#   Scripts/gate.sh --cli      # also: every cdesk flow on the fakes (Scripts/e2e/flows, no window needed); fails when a fake daemon of a flow is left
#   Scripts/gate.sh --live    # also: every UI flow on the live backend over the fake binaries, each over its scenario (Scripts/ui/live-all.sh)
#   Scripts/gate.sh --real    # phase M4r ONLY, off by default, never part of --checks: Scripts/ui/live-all.sh --real, the REAL colima/docker/kubectl in a private home (docs/m4r-runbook.md)
#   Every mode ends with the preferences guard (Scripts/prefs-guard.sh): any new or changed ~/Library/Preferences/*colima-desk* file fails the gate.
#   Scripts/gate.sh --sheet    # also: render every surface (light and dark) and build the review sheet in tmp/sheet (DESK_REFS=<ops>/refs/orbstack adds the OrbStack pictures)
set -euo pipefail
SECONDS=0
cd "$(cd "$(dirname "$0")/.." && pwd)"
export DEVELOPER_DIR="${DEVELOPER_DIR:-/Applications/Xcode.app/Contents/Developer}"
export PYTHONDONTWRITEBYTECODE=1
checks_only=0
run_ui=0
run_sheet=0
run_cli=0
run_live=0
run_real=0
rust_only=0
[[ "$(uname -s)" == "Linux" ]] && rust_only=1   # no Swift toolchain on Linux: the Rust gate is the gate
for argument in "$@"; do
  case "$argument" in
    --checks) checks_only=1 ;;
    --ui) run_ui=1 ;;
    --sheet) run_sheet=1 ;;
    --cli) run_cli=1 ;;
    --live) run_live=1 ;;
    --real) run_real=1 ;;
    --rust) rust_only=1 ;;
    *) echo "usage: Scripts/gate.sh [--checks] [--ui] [--cli] [--live] [--real] [--sheet] [--rust]" >&2; exit 2 ;;
  esac
done
export PATH="$HOME/.cargo/bin:$PATH"
rust_crate_count() { ls -d crates/*/Cargo.toml apps/*/Cargo.toml 2>/dev/null | wc -l | tr -d ' '; }
rust_step() {   # rust_step <label> <command...>: run it, stop at the first red
  local label="$1"; shift
  echo "[${SECONDS}s] == $label"
  "$@" || { echo "GATE FAILED: $label"; exit 1; }
}
rust_checks() {   # the Python checks of the Rust workspace
  rust_step "crate layering (Scripts/check-crate-layers.py)" python3 Scripts/check-crate-layers.py
  rust_step "case ids in Rust test names (Scripts/check-case-test-names-rs.py)" python3 Scripts/check-case-test-names-rs.py
  rust_step "case tables name real Rust tests (Scripts/check-case-tables-rs.py)" python3 Scripts/check-case-tables-rs.py
}
rust_cargo() {   # fmt, clippy, tests, deny; an empty workspace (no crate yet) passes
  if [[ "$(rust_crate_count)" == "0" ]]; then echo "[${SECONDS}s] == cargo: no crate in crates/ or apps/ yet, nothing to build (passes)"; return 0; fi
  command -v cargo >/dev/null || { echo "GATE FAILED: cargo is not installed (rustup, then rust-toolchain.toml picks the version)"; exit 1; }
  if ! cargo deny --version >/dev/null 2>&1; then echo "[${SECONDS}s] == installing cargo-deny"; cargo install --locked cargo-deny || { echo "GATE FAILED: cargo install --locked cargo-deny"; exit 1; }; fi
  rust_step "cargo fmt --check" cargo fmt --all --check
  rust_step "cargo clippy --workspace --all-targets -- -D warnings" nice -n 10 cargo clippy --workspace --all-targets -j 4 -- -D warnings
  rust_step "cargo test --workspace" nice -n 10 cargo test --workspace -j 4
  rust_step "cargo deny check licenses bans (deny.toml)" cargo deny check licenses bans
}
if [[ $rust_only -eq 1 ]]; then
  rust_cargo
  rust_checks
  rust_step "doc links (Scripts/check-doc-links.py)" python3 Scripts/check-doc-links.py
  rust_step "brand and privacy (Scripts/check-brand.py)" python3 Scripts/check-brand.py
  echo "[${SECONDS}s] GATE OK (rust)"
  exit 0
fi
prefs_before="$(mktemp -t prefs-guard)"
bash Scripts/prefs-guard.sh snapshot "$prefs_before"   # ~/Library/Preferences before the run; checked again before GATE OK (a run leaves nothing there)
trap 'rm -f "$prefs_before"' EXIT
prefs_check() { bash Scripts/prefs-guard.sh check "$prefs_before" || { echo "GATE FAILED: a run left files in ~/Library/Preferences"; exit 1; }; }
echo "[${SECONDS}s] == layering (Scripts/check-layering.py)"; python3 Scripts/check-layering.py
echo "[${SECONDS}s] == TCA targets (Scripts/check-tca-targets.py, docs/tca-conventions.md)"; python3 Scripts/check-tca-targets.py
echo "[${SECONDS}s] == case ids in test names (Scripts/check-case-test-names.py)"; python3 Scripts/check-case-test-names.py
echo "[${SECONDS}s] == doc links (Scripts/check-doc-links.py)"; python3 Scripts/check-doc-links.py
echo "[${SECONDS}s] == brand and privacy (Scripts/check-brand.py)"; python3 Scripts/check-brand.py
echo "[${SECONDS}s] == only Colima named in shown text (Scripts/check-other-apps.py)"; python3 Scripts/check-other-apps.py
rust_checks
echo "[${SECONDS}s] == third-party notices up to date (Scripts/notices.py --check)"; python3 Scripts/notices.py --check
echo "[${SECONDS}s] == script tests (Scripts/tests)"; python3 -m unittest discover -s Scripts/tests -p "test_*.py" 2>&1 | tail -1
mkdir -p .build
echo "[${SECONDS}s] == fake down.sh ends only its own home's processes (Scripts/fake/test-down.sh)"; bash Scripts/fake/test-down.sh > .build/test-down.log 2>&1 || { cat .build/test-down.log; echo "GATE FAILED: Scripts/fake/test-down.sh"; exit 1; }
echo "[${SECONDS}s] == runner tests without a window (cdesk flows, sheet)"
for runner_test in Scripts/e2e/tests/test_cli_flow.py Scripts/sheet/tests/test_sheet.py Scripts/real/tests/test_real.py; do
  python3 -I "$runner_test" > .build/runner-test.log 2>&1 || { tail -20 .build/runner-test.log; echo "GATE FAILED: $runner_test"; exit 1; }
done
if [[ $checks_only -eq 1 ]]; then prefs_check; echo "[${SECONDS}s] CHECKS OK"; exit 0; fi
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
echo "[${SECONDS}s] == env-gated tests inside a private fake env (they read as skipped without one)"
gate_env="gate-int-$$"
set +e
( eval "$(bash Scripts/fake/env.sh "$gate_env" busy-20)" && colima list >/dev/null && nice -n 10 swift test --scratch-path .build -j 4 --filter "CASE_BKD_22|S03_integration|DockerIntegrationTests|StatsIntegrationTests|ImagesIntegrationTests|VolumesNetworksIntegrationTests|MigrationIntegrationTests" 2>&1 | sed $'s/\x1b\\[[0-9;]*m//g' > .build/gate-int.log; exit "${PIPESTATUS[0]}" )
status=$?
set -e
bash Scripts/fake/down.sh "$gate_env" > /dev/null
grep -E "error:|✘|skipped|Test run with" .build/gate-int.log | tail -8 || true
[[ $status -eq 0 ]] || { echo "GATE FAILED: env-gated tests (log: .build/gate-int.log)"; exit 1; }
grep -q "skipped" .build/gate-int.log && { echo "GATE FAILED: an env-gated test was skipped inside the fake env"; exit 1; }
echo "[${SECONDS}s] == renderer planted-defect proof (Scripts/render/tests)"
python3 -I Scripts/render/tests/test_render.py > .build/runner-test.log 2>&1 || { tail -20 .build/runner-test.log; echo "GATE FAILED: renderer proof"; exit 1; }
stages="build, tests"
build_test_app() {   # the app every ui, live and real run launches: the test bundle id, never the real one (D-036)
  Scripts/build-app.sh --debug
  app_id="$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' ".build/app/Colima Desk.app/Contents/Info.plist")"
  [[ "$app_id" == "cx.castle.colima-desk.test" ]] || { echo "GATE FAILED: the app built for runs has bundle id $app_id, not cx.castle.colima-desk.test"; exit 1; }
}
run_cli_flows() {
  for flow in Scripts/e2e/flows/*.yaml; do Scripts/e2e/cli-flow.sh "$(basename "$flow" .yaml)" || { echo "GATE FAILED: cdesk flow $flow"; exit 1; }; done
  names="$(cd Scripts/e2e/flows && ls *.yaml | sed 's/\.yaml$//' | paste -sd'|' -)"
  if pgrep -fl fake-dockerd | grep -E "/tmp/dk-($names)-" ; then echo "GATE FAILED: a fake daemon of a flow is still running"; exit 1; fi
}
if [[ $run_cli -eq 1 && $run_ui -eq 0 ]]; then
  echo "[${SECONDS}s] == cli: every cdesk flow on the fakes"
  run_cli_flows
  stages="$stages, cli"
fi
if [[ $run_ui -eq 1 ]]; then
  echo "[${SECONDS}s] == ui: accessibility runner proof, then the skeleton flow on the debug app, then the cdesk flows"
  python3 -I Scripts/ui/tests/test_runners.py > .build/ui-proof.log 2>&1 || { tail -20 .build/ui-proof.log; echo "GATE FAILED: ui runner proof"; exit 1; }
  grep -q "skipped" .build/ui-proof.log && { echo "GATE FAILED: Accessibility is not granted, so the ui proof did not run"; exit 1; }
  build_test_app
  python3 -I Scripts/ui/smoke.py --only skeleton || { echo "GATE FAILED: ui smoke (tmp/ui has the log)"; exit 1; }
  run_cli_flows
  stages="$stages, ui"
fi
if [[ $run_live -eq 1 ]]; then
  echo "[${SECONDS}s] == live: every UI flow on the live backend over the fakes (Scripts/ui/live-all.sh)"
  [[ $run_ui -eq 1 ]] || build_test_app
  Scripts/ui/live-all.sh || { echo "GATE FAILED: live flows (tmp/ui/live-all-<flow>.log)"; exit 1; }
  live_tag="${LIVE_ENV_TAG:-$(printf '%s' "$PWD" | cksum | cut -d' ' -f1 | cut -c1-6)}"   # same tag as live-all.sh: only this checkout's envs
  if pgrep -fl fake-dockerd | grep -E "/tmp/dk-live-$live_tag-" ; then echo "GATE FAILED: a fake daemon of a live env is still running"; exit 1; fi
  stages="$stages, live"
fi
if [[ $run_real -eq 1 ]]; then
  echo "[${SECONDS}s] == real: every UI flow on the REAL colima, docker and kubectl (Scripts/ui/live-all.sh --real; the owner's own default profile is never touched)"
  [[ $run_ui -eq 1 ]] || build_test_app
  Scripts/ui/live-all.sh --real || { echo "GATE FAILED: real flows (tmp/ui/live-all-<flow>.log)"; exit 1; }
  if pgrep -fl "/tmp/dk-real-" ; then echo "GATE FAILED: a process of a private real env is still running"; exit 1; fi
  stages="$stages, real"
fi
if [[ $run_sheet -eq 1 ]]; then
  echo "[${SECONDS}s] == sheet: render every surface, light and dark, then build tmp/sheet/index.html"
  if [[ -z "$(.build/debug/CastleUIRender --list)" ]]; then
    echo "SHEET PENDING: no surface is registered yet (the features' Surfaces.swift lists are empty); nothing rendered"
    stages="$stages, sheet (pending: no surfaces)"
  else
  python3 Scripts/clean.py rm tmp/snaps > /dev/null
  .build/debug/CastleUIRender --surface all --scenario all --appearance both --out tmp/snaps || { echo "GATE FAILED: CastleUIRender"; exit 1; }
  python3 -I Scripts/sheet/build.py --snaps tmp/snaps --out tmp/sheet ${DESK_REFS:+--refs "$DESK_REFS"} || { echo "GATE FAILED: sheet"; exit 1; }
  stages="$stages, sheet"
  fi
fi
rust_cargo
[[ "$(rust_crate_count)" == "0" ]] || stages="$stages, rust"
echo "[${SECONDS}s] == preferences guard (Scripts/prefs-guard.sh): no new or changed colima-desk file in ~/Library/Preferences"
prefs_check
echo "[${SECONDS}s] GATE OK ($stages)"
