#!/bin/bash
# Every UI flow on the live backend over the fake binaries, each over its own scenario (D-029: never the real colima, docker or kubectl).
#   Scripts/build-app.sh --debug; Scripts/ui/live-all.sh [--only <prefix>[,<prefix>]]
# Scripts/ui/smoke.py --live-plan says where each flow runs: `<scenario> shared <flow>` shares the env live-<scenario> with the other flows
# of that scenario; `<scenario> own <flow>` gets a fresh env live-own-<flow> (it changes the fake world); `skip <flow> <reason>` (live: false).
# Each env: source Scripts/fake/env.sh <id> <scenario>, run its flows with smoke.py --backend live --flow <name>, Scripts/fake/down.sh <id>
# (also on failure or interrupt).
# --real (phase M4r, docs/m4r-runbook.md): the REAL colima, docker and kubectl in a private home: per group Scripts/real/env.sh <id> + Scripts/real/seed.sh <id> <scenario>,
# Scripts/real/down.sh <id> always (trap). ONE VM per scenario: later groups of the scenario reset its world with seed.sh --reset. Env ids are `m4r<n>` (short: socket paths). Scenarios the real tools cannot make (seed.sh exit 3) are SKIP. Off by default. One summary line per flow: PASS, FAIL, SKIP (with the reason) or PENDING. Exit 1 when any flow failed.
set -uo pipefail
cd "$(cd "$(dirname "$0")/../.." && pwd)"
export PYTHONDONTWRITEBYTECODE=1
only=()
only_scenario=""
real=0
while [[ $# -gt 0 ]]; do
  case "$1" in
    --only) only=(--only "$2"); shift 2 ;;
    --real) real=1; shift ;;
    --scenario) only_scenario="$2"; shift 2 ;;   # only the flows the plan puts on this scenario (with --only: both)
    *) echo "usage: Scripts/ui/live-all.sh [--real] [--scenario <scenario>] [--only <prefix>[,<prefix>]]" >&2; exit 2 ;;
  esac
done
mkdir -p tmp/ui
# Env ids carry a tag of this checkout, so two jobs on one Mac (each in its own folder) never share or tear down each other's /tmp/dk-live-* env.
tag="${LIVE_ENV_TAG:-$(printf '%s' "$PWD" | cksum | cut -d' ' -f1 | cut -c1-6)}"
plan="$(python3 -I Scripts/ui/smoke.py --live-plan ${only[@]+"${only[@]}"})" || { echo "FAIL: smoke.py --live-plan"; exit 1; }
[[ -n "$only_scenario" ]] && plan="$(awk -v s="$only_scenario" '$1 == s' <<< "$plan")"
[[ -n "$plan" ]] || { echo "FAIL: no flow selected"; exit 1; }
summary=()
failed=0
current_env=""
# A run leaves nothing in ~/Library/Preferences, the test app's own domain (cx.castle.colima-desk.test) included (ps-prefs): checked at the end.
# Each flow's smoke.py checks its own launch too, so a FAIL names the flow that wrote.
prefs_before="$(mktemp -t prefs-guard)"
bash Scripts/prefs-guard.sh snapshot "$prefs_before"
down_script="Scripts/fake/down.sh"; [[ $real -eq 1 ]] && down_script="Scripts/real/down.sh"
cleanup() { [[ -n "$current_env" ]] && bash "$down_script" "$current_env" > /dev/null 2>&1; current_env=""; }
real_id_of() { case "$1" in busy-20) echo busy ;; compose-3) echo comp ;; k8s-on) echo k8s ;; all-stopped) echo stop ;; *) echo "$1" | tr -cd 'a-z0-9' | cut -c1-6 ;; esac; }
end_cleanup() { if [[ $real -eq 1 && -n "${LIVE_REAL_KEEP:-}" && -n "$current_env" ]]; then echo "kept /tmp/dk-real-$current_env (LIVE_REAL_KEEP): Scripts/real/down.sh $current_env"; else cleanup; fi; }
trap 'cleanup; exit 130' INT TERM
trap end_cleanup EXIT

# run_group <env id> <scenario> <seed: yes|no> <flow>...: one fake env, the flows in order, the env down after.
# A shared env is seeded first (`colima list`); an own env is seeded by the app itself, so a flow's live_env (FAKE_COLIMA_ENGINE_SCENARIO) reaches the seed.
run_group() {
  local id="$1" scenario="$2" seed="$3"; shift 3
  local exports flow
  if [[ $real -eq 1 ]]; then   # failures, slow starts and stops under a flow are injected into the fake; the real tools cannot do that on demand (Scripts/real/seed.sh)
    local kept=()
    for flow in "$@"; do
      case "$flow" in *-start-fails|*-slow|*-stops-under|*-stopped-under|*-machine-stops|*-engine-error|*-stopped-outside|*-pull-offline|*-quit-stop-fails) summary+=("SKIP $flow (real): needs an injected failure or timing, the fake owns it") ;; *) kept+=("$flow") ;; esac
    done
    [[ ${#kept[@]} -eq 0 ]] && return
    set -- "${kept[@]}"
  fi
  if [[ $real -eq 1 ]]; then
    # One VM per scenario (a VM start costs minutes): the first group seeds it, every later group of the scenario resets its world (seed.sh --reset);
    # the VM goes down after the scenario's last group (real_scenario_done).
    # The id is the scenario's (m4rbusy, m4rcomp, m4rk8s, m4rempty, m4rstop); LIVE_REAL_KEEP=1 leaves the VM up at the end, so the next
    # invocation over the same scenario resets it instead of starting a new one (each command stays under the 9 minutes of a job step).
    local reset=""
    id="m4r$(real_id_of "$scenario")"
    if [[ "$real_scenario" == "$scenario" && -n "$current_env" ]] || [[ -n "${LIVE_REAL_KEEP:-}" && -d "/tmp/dk-real-$id" ]]; then
      reset="--reset"
    else
      cleanup
      bash Scripts/real/down.sh "$id" > /dev/null 2>&1
    fi
    current_env="$id"; real_scenario="$scenario"
    bash Scripts/real/seed.sh "$id" "$scenario" $reset >> "tmp/ui/live-all-seed-$id.log" 2>&1
    local seed_code=$?
    if [[ $seed_code -eq 3 ]]; then for flow in "$@"; do summary+=("SKIP $flow (real): scenario $scenario cannot be made on the real tools"); done; cleanup; return; fi
    if [[ $seed_code -ne 0 ]]; then for flow in "$@"; do summary+=("FAIL $flow (real over $scenario): seed failed, see tmp/ui/live-all-seed-$id.log"); done; failed=1; cleanup; return; fi
    exports="$(bash Scripts/real/env.sh "$id" "$scenario")" || { for flow in "$@"; do summary+=("FAIL $flow (real over $scenario): the real env did not come up"); done; failed=1; cleanup; return; }
  else
  current_env="$id"
  bash Scripts/fake/down.sh "$id" > /dev/null 2>&1   # a leftover of an interrupted run
  exports="$(bash Scripts/fake/env.sh "$id" "$scenario")" || { for flow in "$@"; do summary+=("FAIL $flow (live over $scenario): the fake env did not come up"); done; failed=1; cleanup; return; }
  fi
  local log code
  for flow in "$@"; do
    log="tmp/ui/live-all-$flow.log"
    ( eval "$exports"
      if [[ $real -eq 1 ]]; then
        case "$COLIMA_HOME" in /tmp/dk-real-*) ;; *) echo "refusing: COLIMA_HOME $COLIMA_HOME is not a private real env"; exit 3 ;; esac
      else
        case "$COLIMA_PATH" in /tmp/dk-*) ;; *) echo "refusing: COLIMA_PATH $COLIMA_PATH is not a private fake env"; exit 3 ;; esac
        [[ "$scenario" == "no-colima" || "$seed" == "no" ]] || "$COLIMA_PATH" list > /dev/null 2>&1   # brings the default machine's fake dockerd up
      fi
      exec python3 -I Scripts/ui/smoke.py --backend live --flow "$flow" ) > "$log" 2>&1
    code=$?
    [[ $real -eq 1 ]] && cp "$log" "tmp/ui/live-all-real-$flow.log"
    (exit $code)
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
  [[ $real -eq 1 ]] || cleanup
}
real_scenario=""

scenarios="$(awk '$1 != "skip" {print $1}' <<< "$plan" | awk '!seen[$0]++')"
for scenario in $scenarios; do
  shared=($(awk -v s="$scenario" '$1 == s && $2 == "shared" {print $3}' <<< "$plan"))
  [[ ${#shared[@]} -gt 0 ]] && run_group "live-$tag-$scenario" "$scenario" yes "${shared[@]}"
  for flow in $(awk -v s="$scenario" '$1 == s && $2 == "own" {print $3}' <<< "$plan"); do
    run_group "live-$tag-own-$flow" "$scenario" no "$flow"
  done
  [[ $real -eq 1 && -z "${LIVE_REAL_KEEP:-}" ]] && cleanup   # the scenario's VM down before the next one starts (one VM at a time)
done
while read -r _ flow reason; do summary+=("SKIP $flow: $reason"); done < <(awk '$1 == "skip"' <<< "$plan")

if ! bash Scripts/prefs-guard.sh check "$prefs_before"; then
  summary+=("FAIL preferences guard: the run wrote a ~/Library/Preferences/*colima-desk* file (Scripts/prefs-guard.sh)"); failed=1
fi
rm -f "$prefs_before"
printf '%s\n' "${summary[@]}"
passed=$(printf '%s\n' "${summary[@]}" | grep -c '^PASS ')
skipped=$(printf '%s\n' "${summary[@]}" | grep -c '^SKIP ')
failures=$(printf '%s\n' "${summary[@]}" | grep -c '^FAIL ')
if [[ $failed -eq 0 ]]; then echo "LIVE OK: $passed passed, $skipped skipped"; exit 0; fi
echo "LIVE FAILED: $failures failed, $passed passed, $skipped skipped"; exit 1
