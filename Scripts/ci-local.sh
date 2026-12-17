#!/bin/bash
# CI on this machine, in one command (D-058: there is no GitHub Actions). It is what .github/workflows/ci.yml did, plus the UI flows:
#   1. Scripts/gate.sh --cli   fmt, clippy -D warnings, tests, cargo deny, notices, VERSION, crate layering, case ids, doc links, brand,
#                              script tests, and every cdesk flow on the fakes
#   2. the UI flows            every Scripts/ui/rs-flows/*.json by castle_xrun against target/debug/colima_desk (and castle_render for the `pictures` steps) (only
#                              skeleton-planted-missing-id may fail: it plants a missing test id on purpose)
# Both run under a virtual display (xvfb-run) and a private session bus (dbus-run-session), with COLIMA_DESK_REQUIRE_DISPLAY=1 and
# COLIMA_DESK_REQUIRE_DBUS=1, so a skipped UI test is a failure. Prints a pass/fail table; exit 0 only when every row passes.
#   Scripts/ci-local.sh [--no-flows | --flows-only]   # the gate only, or the UI flows only
# Needs: rustup (rust-toolchain.toml), xvfb (xvfb-run), dbus (dbus-run-session), the GPUI -dev packages (docs/development.md).
# Time: the gate takes about 10 to 25 minutes cold and a few minutes warm; the UI flows add about 5 to 10 minutes. Run it before a PR.
set -uo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
FLOWS=1
GATE=1
for argument in "$@"; do
  case "$argument" in
    --no-flows) FLOWS=0 ;;
    --flows-only) GATE=0 ;;
    *) echo "usage: Scripts/ci-local.sh [--no-flows | --flows-only]" >&2; exit 2 ;;
  esac
done
export PATH="$HOME/.cargo/bin:$PATH"
if [[ -z "${CI_LOCAL_INNER:-}" ]]; then
  for tool in xvfb-run dbus-run-session cargo; do
    command -v "$tool" >/dev/null || { echo "ci-local: $tool is not installed (xvfb, dbus-daemon and rustup are needed; docs/development.md)" >&2; exit 2; }
  done
  export CI_LOCAL_INNER=1 CARGO_INCREMENTAL=0 COLIMA_DESK_REQUIRE_DISPLAY=1 COLIMA_DESK_REQUIRE_DBUS=1
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$ROOT/target}"
  exec nice -n 15 dbus-run-session -- xvfb-run -a -s "-screen 0 2560x1600x24" "$0" "$@"
fi

SECONDS=0
rows=()
overall=0
LOG_DIR="$(mktemp -d "${TMPDIR:-/tmp}/colima-desk-ci.XXXXXX")"
record() { rows+=("$(printf '%-34s %-5s %s' "$1" "$2" "$3")"); [[ "$2" == PASS ]] || overall=1; }

# 1. the gate
if [[ $GATE == 1 ]]; then
start=$SECONDS
echo "== Scripts/gate.sh --cli"
if Scripts/gate.sh --cli 2>&1 | tee "$LOG_DIR/gate.log" | tail -n 40 && [[ "${PIPESTATUS[0]}" == 0 ]]; then
  record "gate (Scripts/gate.sh --cli)" PASS "$((SECONDS - start))s"
else
  record "gate (Scripts/gate.sh --cli)" FAIL "$((SECONDS - start))s, log $LOG_DIR/gate.log"
fi
fi

# 2. the UI flows (a private HOME and a short runtime dir: the app never sees the user's own)
if [[ $FLOWS == 1 ]]; then
  start=$SECONDS
  echo "== UI flows (castle_xrun)"
  if ! nice -n 10 cargo build -p colima_desk -p castle_xrun -p desk_fakes -p castle_render --features castle_render/pictures -j 4 >"$LOG_DIR/build.log" 2>&1; then
    tail -n 20 "$LOG_DIR/build.log"
    record "UI flows" FAIL "build failed, log $LOG_DIR/build.log"
  else
    flow_home="$(mktemp -d /tmp/dk-ci-home.XXXXXX)"
    flow_run="$(mktemp -d /tmp/dkr.XXXXXX)"; chmod 700 "$flow_run"
    HOME="$flow_home" XDG_RUNTIME_DIR="$flow_run" XDG_CONFIG_HOME="$flow_home/.config" XDG_DATA_HOME="$flow_home/.local/share" \
      "$CARGO_TARGET_DIR/debug/castle_xrun" run Scripts/ui/rs-flows/*.json >"$LOG_DIR/flows.log" 2>&1
    rm -rf "$flow_home" "$flow_run"
    total="$(grep -cE '^(PASS|FAIL)' "$LOG_DIR/flows.log")"
    failed="$(grep -E '^FAIL' "$LOG_DIR/flows.log" | grep -v 'skeleton-planted-missing-id' || true)"
    expected="$(ls Scripts/ui/rs-flows/*.json | wc -l | tr -d ' ')"
    if [[ -n "$failed" ]]; then
      echo "$failed"
      record "UI flows ($total of $expected ran)" FAIL "$(printf '%s\n' "$failed" | wc -l | tr -d ' ') failed, log $LOG_DIR/flows.log"
    elif [[ "$total" != "$expected" ]]; then
      tail -n 20 "$LOG_DIR/flows.log"
      record "UI flows ($total of $expected ran)" FAIL "not every flow ran, log $LOG_DIR/flows.log"
    else
      record "UI flows ($total of $expected ran)" PASS "$((SECONDS - start))s (skeleton-planted-missing-id fails on purpose)"
    fi
  fi
fi

echo
echo "================ ci-local ================"
printf '%-34s %-5s %s\n' check result detail
for row in "${rows[@]}"; do echo "$row"; done
if [[ $overall == 0 ]]; then echo "CI LOCAL OK ($((SECONDS / 60))m$((SECONDS % 60))s)"; rm -rf "$LOG_DIR"; else echo "CI LOCAL FAILED ($((SECONDS / 60))m$((SECONDS % 60))s)"; fi
exit $overall
