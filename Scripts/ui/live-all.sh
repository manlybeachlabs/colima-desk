#!/bin/bash
# Every UI flow on the live backend over the fake binaries, each over its own scenario (D-029: never the real colima, docker or kubectl).
#   Scripts/build-app.sh --debug; Scripts/ui/live-all.sh [--only <prefix>[,<prefix>]]
# Scripts/ui/smoke.py --live-plan says where each flow runs: `<scenario> shared <flow>` shares the env live-<scenario> with the other flows
# of that scenario; `<scenario> own <flow>` gets a fresh env live-own-<flow> (it changes the fake world); `skip <flow> <reason>` (live: false).
# Each env: source Scripts/fake/env.sh <id> <scenario>, run its flows with smoke.py --backend live --flow <name>, Scripts/fake/down.sh <id>
# (also on failure or interrupt). One summary line per flow: PASS, FAIL, SKIP (with the reason) or PENDING. Exit 1 when any flow failed.
set -uo pipefail
cd "$(cd "$(dirname "$0")/../.." && pwd)"
export PYTHONDONTWRITEBYTECODE=1
only=()
while [[ $# -gt 0 ]]; do
  case "$1" in
    --only) only=(--only "$2"); shift 2 ;;
    *) echo "usage: Scripts/ui/live-all.sh [--only <prefix>[,<prefix>]]" >&2; exit 2 ;;
  esac
done
mkdir -p tmp/ui
# Env ids carry a tag of this checkout, so two jobs on one Mac (each in its own folder) never share or tear down each other's /tmp/dk-live-* env.
tag="${LIVE_ENV_TAG:-$(printf '%s' "$PWD" | cksum | cut -d' ' -f1 | cut -c1-6)}"
plan="$(python3 -I Scripts/ui/smoke.py --live-plan ${only[@]+"${only[@]}"})" || { echo "FAIL: smoke.py --live-plan"; exit 1; }
[[ -n "$plan" ]] || { echo "FAIL: no flow selected"; exit 1; }
summary=()
failed=0
current_env=""
cleanup() { [[ -n "$current_env" ]] && bash Scripts/fake/down.sh "$current_env" > /dev/null 2>&1; current_env=""; }
trap 'cleanup; exit 130' INT TERM
trap cleanup EXIT

# run_group <env id> <scenario> <seed: yes|no> <flow>...: one fake env, the flows in order, the env down after.
# A shared env is seeded first (`colima list`); an own env is seeded by the app itself, so a flow's live_env (FAKE_COLIMA_ENGINE_SCENARIO) reaches the seed.
run_group() {
  local id="$1" scenario="$2" seed="$3"; shift 3
  current_env="$id"
  bash Scripts/fake/down.sh "$id" > /dev/null 2>&1   # a leftover of an interrupted run
  local exports
  exports="$(bash Scripts/fake/env.sh "$id" "$scenario")" || { for flow in "$@"; do summary+=("FAIL $flow (live over $scenario): the fake env did not come up"); done; failed=1; cleanup; return; }
  local flow log code
  for flow in "$@"; do
    log="tmp/ui/live-all-$flow.log"
    ( eval "$exports"
      case "$COLIMA_PATH" in /tmp/dk-*) ;; *) echo "refusing: COLIMA_PATH $COLIMA_PATH is not a private fake env"; exit 3 ;; esac
      [[ "$scenario" == "no-colima" || "$seed" == "no" ]] || "$COLIMA_PATH" list > /dev/null 2>&1   # brings the default machine's fake dockerd up
      exec python3 -I Scripts/ui/smoke.py --backend live --flow "$flow" ) > "$log" 2>&1
    code=$?
    if [[ $code -eq 0 ]] && grep -q "^SKIP " "$log"; then
      summary+=("SKIP $flow (live over $scenario): $(grep -m1 '^SKIP ' "$log" | sed 's/^SKIP [^:]*: //')")
    elif [[ $code -eq 0 ]] && grep -q "^PENDING " "$log"; then
      summary+=("PENDING $flow (live over $scenario): $(grep -m1 '^PENDING ' "$log" | sed 's/^PENDING [^:]*: //')")
    elif [[ $code -eq 0 ]]; then
      summary+=("PASS $flow (live over $scenario, $id)")
    else
      summary+=("FAIL $flow (live over $scenario, $id, exit $code): $(grep -m1 -E '^(FAIL|  FAIL|.*StepFailure|.*fail)' "$log" | cut -c1-160); log $log")
      failed=1
    fi
  done
  cleanup
}

scenarios="$(awk '$1 != "skip" {print $1}' <<< "$plan" | awk '!seen[$0]++')"
for scenario in $scenarios; do
  shared=($(awk -v s="$scenario" '$1 == s && $2 == "shared" {print $3}' <<< "$plan"))
  [[ ${#shared[@]} -gt 0 ]] && run_group "live-$tag-$scenario" "$scenario" yes "${shared[@]}"
  for flow in $(awk -v s="$scenario" '$1 == s && $2 == "own" {print $3}' <<< "$plan"); do
    run_group "live-$tag-own-$flow" "$scenario" no "$flow"
  done
done
while read -r _ flow reason; do summary+=("SKIP $flow: $reason"); done < <(awk '$1 == "skip"' <<< "$plan")

printf '%s\n' "${summary[@]}"
passed=$(printf '%s\n' "${summary[@]}" | grep -c '^PASS ')
skipped=$(printf '%s\n' "${summary[@]}" | grep -c '^SKIP ')
failures=$(printf '%s\n' "${summary[@]}" | grep -c '^FAIL ')
if [[ $failed -eq 0 ]]; then echo "LIVE OK: $passed passed, $skipped skipped"; exit 0; fi
echo "LIVE FAILED: $failures failed, $passed passed, $skipped skipped"; exit 1
