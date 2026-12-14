#!/bin/bash
# Builds, with real commands against the private machine only, the world the fake scenario of the same name gives (fixtures/worlds/<scenario>.json, read by desk_fakes).
#   Scripts/real/seed.sh <id> <scenario> [--reset]   # scenarios: busy-20 compose-3 k8s-on empty all-stopped (exit 3 + "UNREPRODUCIBLE": no-colima error)
#   --reset: the machine exists already (a flow before changed its world): start it when it is not running, remove every container, volume,
#            own network and image, then build the world again. live-all.sh --real uses it between the flows of one scenario (one VM per scenario).
# Every docker call goes to the private machine through DOCKER_HOST (never a context, the machine is not activated); every colima call carries
# --profile cdesk-m4r-<id> and the private COLIMA_HOME (Scripts/real/env.sh); every kubectl call carries the private KUBECONFIG and --context colima-<profile>.
# Downloads: alpine:3.20 only. The fake's image names (nginx:1.27, postgres:16, ...) are made locally with `docker commit` of an alpine
# container, one distinct image per name (a LABEL desk.image=<name>), so the names, ids and counts match the fake without pulling 3 GB
# (and /etc/os-release says Alpine, as the fake's files do; the fake's / has `bin -> usr/bin`, Alpine's /bin is a folder).
# Env: DESK_REAL_WAIT=<seconds> to wait for the engine (default 120; tests use 0).
#
# What the fake scenarios have and the real machine cannot (the flows must treat these as the fake's own facts, not as differences):
#  - The machine NAME: the fake's machine is `default` (+ a stopped `work` in busy-20 and all-stopped). Real: ONE private profile cdesk-m4r-<id>. Never create `default`;
#    a second profile is a second VM (one VM at a time on this Mac). smoke.py maps the element ids of `default` to the profile; steps about `work` are `real: skip`.
#  - Restart counts, ages, image sizes, exact CPU and memory numbers (real and noisy): flows may check that a number is shown, not its value.
#  - Timings, progress steps and failure texts (FAKE_COLIMA_FAIL, FAKE_COLIMA_SPEED, error injection, machine stopped under a running flow) cannot be produced on demand: those flows
#    (the live plan's `error`, `no-colima`, `*-start-fails`, `*-slow`, `*-stops-under`, `*-engine-error`) are SKIP on --real (exit 3 here), the fake owns them.
#  - k8s-on: kube-system holds k3s's real pods (coredns, local-path-provisioner, metrics-server, traefik and the helm/svclb pods); their name suffixes are random.
#  - empty: the real world has no machine at all (nothing is started); all-stopped: the busy-20 world is built, then the machine is stopped.
#  - Container logs: running containers print `tick` every second, not the fake's fixed text.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
id="${1:-}"; scenario="${2:-}"; reset="${3:-}"
case "$scenario" in
  busy-20|compose-3|k8s-on|empty|all-stopped) ;;
  no-colima|error) echo "UNREPRODUCIBLE: scenario $scenario cannot be made on the real tools; the fake owns it"; exit 3 ;;
  *) echo "usage: seed.sh <id> <busy-20|compose-3|k8s-on|empty|all-stopped> [--reset]" >&2; exit 2 ;;
esac
eval "$(bash "$here/env.sh" "$id" "$scenario")"
export DOCKER_HOST="$DESK_REAL_DOCKER_HOST"   # seed.sh only: the machine is not activated, so no context points at it
wait_s="${DESK_REAL_WAIT:-120}"
d() { docker "$@"; }
c() { "$COLIMA_PATH" "$@" --profile "$DESK_REAL_PROFILE"; }
k() { kubectl --kubeconfig "$KUBECONFIG" --context "colima-$DESK_REAL_PROFILE" "$@"; }
wait_engine() {
  local i
  for ((i = 0; i <= wait_s; i += 2)); do d info > /dev/null 2>&1 && return 0; [[ $wait_s -eq 0 ]] && return 0; sleep 2; done
  echo "FAIL: the engine of $DESK_REAL_PROFILE did not answer in ${wait_s}s" >&2; return 1
}
start() { bash "$here/start.sh" "$id" "$scenario"; wait_engine; }
ticker=(sh -c 'trap "exit 0" TERM; while true; do echo tick; sleep 1; done')

# --- images: the fake's eleven names + one dangling image (World+Images.swift)
images=(nginx:1.27 node:22-alpine postgres:16 redis:7 python:3.12-slim wordpress:6 mysql:8.4 prom/prometheus:v3.0.0 grafana/grafana:11.3.0 ubuntu:24.04)
make_images() {   # make_images <name>...: alpine:3.20 is pulled, the others are commits of it
  local image
  d pull --quiet alpine:3.20 > /dev/null
  d rm -f desk-image-base > /dev/null 2>&1 || true
  d create --name desk-image-base alpine:3.20 > /dev/null
  for image in "$@"; do
    [[ "$image" == alpine:3.20 ]] && continue
    d commit --change "LABEL desk.image=$image" desk-image-base "$image" > /dev/null
  done
}
make_dangling() {   # a second commit to the same name leaves the first one without a name
  d commit --change "LABEL desk.image=old" desk-image-base desk-dangling:old > /dev/null
  d commit --change "LABEL desk.image=new" desk-image-base desk-dangling:old > /dev/null
  d rmi desk-dangling:old > /dev/null
}
drop_base() { d rm desk-image-base > /dev/null; }

# --- containers (World+Containers.swift): run <name> <image> <state: running|exited|paused|created> [docker run options...]
run() {
  local name="$1" image="$2" state="$3"; shift 3
  case "$state" in
    running|paused) d run -d --name "$name" "$@" "$image" "${ticker[@]}" > /dev/null; [[ "$state" == paused ]] && d pause "$name" > /dev/null ;;
    exited) d run --name "$name" "$@" "$image" sh -c 'echo done' > /dev/null ;;
    created) d create --name "$name" "$@" "$image" "${ticker[@]}" > /dev/null ;;
  esac
  return 0
}
healthy=(--health-cmd true --health-interval 2s --health-start-period 0s)
unhealthy=(--health-cmd false --health-interval 2s --health-retries 1 --health-start-period 0s)
volume() { d volume create --label "com.docker.compose.project=$1" --label "com.docker.compose.volume=$2" "$1_$2" > /dev/null; }
network() { d network create --label "com.docker.compose.project=$1" --label com.docker.compose.network=default "$1_default" > /dev/null; }
svc() {   # svc <project> <service> <image> <state> <network> [options...]
  local project="$1" service="$2" image="$3" state="$4" net="$5"; shift 5
  # the labels Compose sets (the plugin is not needed for what the app reads)
  run "$project-$service-1" "$image" "$state" --network "$net" --label "com.docker.compose.project=$project" --label "com.docker.compose.service=$service" \
    --label com.docker.compose.container-number=1 --label "com.docker.compose.project.working_dir=/srv/$project" "$@"
}
compose_world() {   # compose_world <net of blog> <net of metrics>: the three projects, 14 containers, 5 volumes
  for v in shop:db-data shop:redis-data blog:wp-content blog:mysql-data metrics:prom-data; do volume "${v%%:*}" "${v#*:}"; done
  svc shop web nginx:1.27 running shop_default -p 8080:80
  svc shop api node:22-alpine running shop_default -p 3000:3000
  svc shop db postgres:16 running shop_default "${healthy[@]}" -v shop_db-data:/var/lib/postgresql/data
  svc shop redis redis:7 running shop_default -v shop_redis-data:/data
  svc shop worker python:3.12-slim running shop_default
  svc shop migrate node:22-alpine exited shop_default
  svc blog wordpress wordpress:6 running "$1" -p 8081:80 -v blog_wp-content:/var/www/html/wp-content
  svc blog mysql mysql:8.4 running "$1" "${healthy[@]}" -v blog_mysql-data:/var/lib/mysql
  svc blog proxy nginx:1.27 running "$1" -p 8443:443
  svc blog backup alpine:3.20 exited "$1"
  svc metrics prometheus prom/prometheus:v3.0.0 running "$2" -p 9090:9090 -v metrics_prom-data:/prometheus
  svc metrics grafana grafana/grafana:11.3.0 running "$2" -p 3001:3000
  svc metrics exporter python:3.12-slim running "$2" "${unhealthy[@]}"
  svc metrics proxy nginx:1.27 paused "$2"
}
loose_world() {   # the six loose containers on bridge
  run dev-ubuntu ubuntu:24.04 running
  run cache redis:7 running -p 127.0.0.1:6380:6379
  run docs nginx:1.27 running -p 8090:80
  run hello-alpine alpine:3.20 exited
  run scratch-node node:22-alpine exited
  run temp-alpine alpine:3.20 created
}
busy_world() {
  make_images "${images[@]}" alpine:3.20; make_dangling; drop_base
  network shop
  compose_world bridge bridge   # the fake lists shop_default only when loose containers exist (World+Networks.swift)
  loose_world
  d volume create scratch > /dev/null
}
k8s_world() {
  make_images nginx:1.27 redis:7 node:22-alpine ubuntu:24.04 alpine:3.20; drop_base
  loose_world
  # World+Kube.swift: web (2 pods, NodePort 30080), api (CrashLoopBackOff), redis-0 (a StatefulSet behind a headless service). Local images, never pulled.
  k apply -f - > /dev/null <<'YAML'
apiVersion: apps/v1
kind: Deployment
metadata: {name: web, labels: {app: web}}
spec:
  replicas: 2
  selector: {matchLabels: {app: web}}
  template:
    metadata: {labels: {app: web}}
    spec:
      # It answers HTTP on its targetPort 8080, as the fake's forward does: the app opens the forward in the browser, and a real kubectl
      # port-forward to a port nobody listens on ends at the first connection (M5).
      containers: [{name: web, image: "nginx:1.27", imagePullPolicy: Never, command: ["sh", "-c", "trap \"exit 0\" TERM; (while true; do printf 'HTTP/1.0 200 OK\\r\\nContent-Length: 4\\r\\n\\r\\nweb\\n' | nc -l -p 8080 > /dev/null 2>&1; done) & while true; do echo tick; sleep 1; done"]}]
---
apiVersion: apps/v1
kind: Deployment
metadata: {name: api, labels: {app: api}}
spec:
  replicas: 1
  selector: {matchLabels: {app: api}}
  template:
    metadata: {labels: {app: api}}
    spec:
      containers: [{name: api, image: "node:22-alpine", imagePullPolicy: Never, command: ["sh", "-c", "echo crash; exit 1"]}]
---
apiVersion: apps/v1
kind: StatefulSet
metadata: {name: redis, labels: {app: redis}}
spec:
  serviceName: redis
  replicas: 1
  selector: {matchLabels: {app: redis}}
  template:
    metadata: {labels: {app: redis}}
    spec:
      containers: [{name: redis, image: "redis:7", imagePullPolicy: Never, command: ["sh", "-c", "trap \"exit 0\" TERM; while true; do echo tick; sleep 1; done"]}]
---
apiVersion: v1
kind: Service
metadata: {name: web}
spec: {type: NodePort, selector: {app: web}, ports: [{port: 80, targetPort: 8080, nodePort: 30080}]}
---
apiVersion: v1
kind: Service
metadata: {name: api}
spec: {selector: {app: api}, ports: [{port: 3000, targetPort: 3000}]}
---
apiVersion: v1
kind: Service
metadata: {name: redis}
spec: {clusterIP: None, selector: {app: redis}, ports: [{port: 6379, targetPort: 6379}]}
YAML
  k rollout status deployment/web --timeout=300s > /dev/null
  k rollout status statefulset/redis --timeout=300s > /dev/null
}
wait_kube() {   # k3s needs a while after the engine answers before the API server and the default service account exist
  local i
  for ((i = 0; i <= wait_s * 2; i += 3)); do k get serviceaccounts -o name 2> /dev/null | grep -q /default && return 0; [[ $wait_s -eq 0 ]] && return 0; sleep 3; done
  echo "FAIL: the Kubernetes API of $DESK_REAL_PROFILE did not answer" >&2; return 1
}
wipe() {   # every container, volume, own network and image the seed made on the private machine (--reset only); a failed removal is not fatal
  # Kubernetes workloads first (their pods hold the images), never k3s's own containers (k8s_*) or images: it would pull them again.
  if [[ "$scenario" == k8s-on ]]; then k delete deployment,statefulset,service -l '!component' --ignore-not-found --wait=true --timeout=120s > /dev/null 2>&1 || true; fi
  local ids
  ids="$(d ps -a --format '{{.ID}} {{.Names}}' | awk '$2 !~ /^k8s_/ {print $1}')"
  if [[ -n "$ids" ]]; then d rm -f $ids > /dev/null 2>&1 || true; fi
  d volume prune -af > /dev/null 2>&1 || d volume prune -f > /dev/null 2>&1 || true
  d network prune -f > /dev/null 2>&1 || true
  ids="$(d images -q --filter label=desk.image; d images -q --filter dangling=true; d images -q alpine:3.20; d images -q alpine:3.19)"
  if [[ -n "$ids" ]]; then d rmi -f $(echo "$ids" | sort -u) > /dev/null 2>&1 || true; fi
  return 0
}

if [[ "$reset" == --reset ]]; then   # a machine a flow made through the app (machines-sheet's second machine) goes first: one VM at a time
  # shellcheck disable=SC1091
  . "$here/lib.sh"
  real_remove_profiles "$DESK_REAL_HOME" "$DESK_REAL_PROFILE" "$COLIMA_PATH" --others-only
  # A flow may have activated a machine (the sheet's Activate): Colima then sets currentContext and credsStore in the PRIVATE DOCKER_CONFIG.
  # Back to the clean file of env.sh, so the next flow starts on Docker's own `default` context as on the fake.
  case "$DOCKER_CONFIG" in /tmp/dk-real-?*/docker)
    plugins=""; for d in /opt/homebrew/lib/docker/cli-plugins /usr/local/lib/docker/cli-plugins; do [[ -d "$d" ]] && { plugins="$d"; break; }; done
    if [[ -n "$plugins" ]]; then printf '{\n  "auths": {},\n  "cliPluginsExtraDirs": ["%s"]\n}\n' "$plugins"; else printf '{\n  "auths": {}\n}\n'; fi > "$DOCKER_CONFIG/config.json" ;; esac
fi
[[ "$scenario" != empty ]] && start
[[ "$reset" == --reset && "$scenario" != empty ]] && wipe
case "$scenario" in
  empty)
    if [[ "$reset" == --reset ]]; then c delete --force > /dev/null 2>&1 || true; fi
    echo "seeded empty: no machine (nothing started)" ;;
  all-stopped)
    busy_world
    c stop
    echo "seeded all-stopped: $DESK_REAL_PROFILE exists with the busy-20 world, stopped" ;;
  busy-20)
    busy_world
    echo "seeded busy-20: 14 running/paused + 6 exited/created containers, 11 images + 1 dangling, 6 volumes, shop_default" ;;
  compose-3)
    make_images nginx:1.27 node:22-alpine postgres:16 redis:7 python:3.12-slim wordpress:6 mysql:8.4 prom/prometheus:v3.0.0 grafana/grafana:11.3.0 alpine:3.20; drop_base
    network shop; network blog; network metrics
    compose_world blog_default metrics_default
    echo "seeded compose-3: projects shop, blog, metrics (14 containers)" ;;
  k8s-on)
    wait_kube
    k8s_world
    echo "seeded k8s-on: loose containers, deployments web and api, statefulset redis, services web, api, redis" ;;
esac
