#!/bin/bash
# Builds, with real commands against the private machine only, the world the fake scenario of the same name gives.
#   Scripts/real/seed.sh <id> <scenario>      # scenarios: busy-20 compose-3 k8s-on empty all-stopped (exit 3 + "UNREPRODUCIBLE": no-colima error)
# Every docker call goes to the private machine through DOCKER_HOST (never a context, the machine is not activated); every colima call carries
# --profile cdesk-m4r-<id> and the private COLIMA_HOME (Scripts/real/env.sh); every kubectl call carries the private KUBECONFIG and --context colima-<profile>.
# Images (small, public): alpine:3.20 alpine:3.19 alpine:3.18 busybox:1.36 busybox:1.35 hello-world nginx:alpine redis:alpine memcached:alpine caddy:alpine traefik/whoami registry:2
# Env: DESK_REAL_WAIT=<seconds> to wait for the engine (default 120; tests use 0).
#
# What the fake scenarios have and the real machine cannot (the flows must treat these as the fake's own facts, not as differences):
#  - busy-20 has the machine `default` running plus a stopped `work`. Real: ONE private profile cdesk-m4r-<id>, running. Never create `default`; a second profile costs a second VM
#    and the first-run flows for it are checked on the fake only. Flows that read the machine NAME must accept the cdesk-m4r-<id> profile.
#  - Exact counts: the real engine adds the default networks (bridge, host, none) and Colima's own state; compare with "at least" (20 containers, 12 images, 6 volumes, 4 own networks).
#  - Timings, progress steps and failure texts (FAKE_COLIMA_FAIL, FAKE_COLIMA_SPEED, error injection, machine stopped under a running flow) cannot be produced on demand: those flows
#    (the live plan's `error`, `no-colima`, `*-start-fails`, `*-slow`, `*-stops-under`, `*-engine-error`) are SKIP on --real (exit 3 here), the fake owns them.
#  - Stats numbers (CPU %, memory) are real and noisy: flows may check that a number is shown, not its value.
#  - empty: the real world has no machine at all (nothing is started); all-stopped: the private machine is created, then stopped.
#  - Container logs: busy-20 containers print a line every second (`sh -c 'while true; do echo tick; sleep 1; done'`), not the fake's fixed text.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
id="${1:-}"; scenario="${2:-}"
case "$scenario" in
  busy-20|compose-3|k8s-on|empty|all-stopped) ;;
  no-colima|error) echo "UNREPRODUCIBLE: scenario $scenario cannot be made on the real tools; the fake owns it"; exit 3 ;;
  *) echo "usage: seed.sh <id> <busy-20|compose-3|k8s-on|empty|all-stopped>" >&2; exit 2 ;;
esac
eval "$(bash "$here/env.sh" "$id" "$scenario")"
wait_s="${DESK_REAL_WAIT:-120}"
d() { docker "$@"; }
wait_engine() {
  local i
  for ((i = 0; i <= wait_s; i += 2)); do d info > /dev/null 2>&1 && return 0; [[ $wait_s -eq 0 ]] && return 0; sleep 2; done
  echo "FAIL: the engine of $DESK_REAL_PROFILE did not answer in ${wait_s}s" >&2; return 1
}
start() { bash "$here/start.sh" "$id" "$scenario"; wait_engine; }
images=(alpine:3.20 alpine:3.19 alpine:3.18 busybox:1.36 busybox:1.35 hello-world nginx:alpine redis:alpine memcached:alpine caddy:alpine traefik/whoami registry:2)
pull() { local image; for image in "$@"; do d pull --quiet "$image" > /dev/null; done; }
ticker=(sh -c 'while true; do echo tick; sleep 1; done')
case "$scenario" in
  empty) echo "seeded empty: no machine (nothing started)" ;;
  all-stopped)
    start
    "$COLIMA_PATH" stop --profile "$DESK_REAL_PROFILE"
    echo "seeded all-stopped: $DESK_REAL_PROFILE exists, stopped" ;;
  busy-20)
    start; pull "${images[@]}"
    for n in 1 2 3 4; do d network create "desk-net-$n" > /dev/null; done
    for n in 1 2 3 4 5 6; do d volume create "desk-vol-$n" > /dev/null; done
    for n in $(seq 1 14); do   # 14 running
      d run -d --name "desk-c$(printf %02d "$n")" -v "desk-vol-$(( (n - 1) % 6 + 1 )):/data" "${images[$(( (n - 1) % 6 ))]}" "${ticker[@]}" > /dev/null
    done
    for n in $(seq 15 20); do   # 6 exited
      d run --name "desk-c$n" busybox:1.36 sh -c 'echo done' > /dev/null
    done
    echo "seeded busy-20: 14 running + 6 exited containers, ${#images[@]} images, 6 volumes, 4 networks" ;;
  compose-3)
    start; pull nginx:alpine redis:alpine alpine:3.20
    d network create desk-compose_default > /dev/null
    for svc in web:nginx:alpine cache:redis:alpine worker:alpine:3.20; do
      name="${svc%%:*}"; image="${svc#*:}"; cmd=()
      [[ "$name" == worker ]] && cmd=("${ticker[@]}")
      # compose labels set by hand: the compose plugin is not needed for what the app reads
      d run -d --name "desk-compose-$name-1" --network desk-compose_default \
        --label com.docker.compose.project=desk-compose --label "com.docker.compose.service=$name" --label com.docker.compose.container-number=1 \
        "$image" ${cmd[@]+"${cmd[@]}"} > /dev/null
    done
    echo "seeded compose-3: project desk-compose with web, cache, worker" ;;
  k8s-on)
    start
    pull traefik/whoami
    k() { kubectl --kubeconfig "$KUBECONFIG" --context "colima-$DESK_REAL_PROFILE" "$@"; }
    # Colima writes the context into KUBECONFIG; when it wrote ~/.kube/config instead, down.sh reports the owner's mtime change.
    k create deployment whoami --image=traefik/whoami --replicas=1 > /dev/null
    k expose deployment whoami --port=80 > /dev/null
    k rollout status deployment/whoami --timeout=300s > /dev/null
    echo "seeded k8s-on: deployment whoami, service whoami" ;;
esac
