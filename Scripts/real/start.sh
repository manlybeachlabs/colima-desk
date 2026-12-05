#!/bin/bash
# Starts the private machine: Scripts/real/start.sh <id> [scenario]. The only place that builds a `colima start` command line.
# Always: the private COLIMA_HOME (from env.sh), --profile cdesk-m4r-<id>, --activate=false, 2 CPU, 2 GiB, 10 GiB disk, --runtime docker (+ --kubernetes for k8s-on).
# A first start downloads the VM image and (k8s-on) the Kubernetes images: minutes, see docs/m4r-runbook.md.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
eval "$(bash "$here/env.sh" "${1:-}" "${2:-busy-20}")"
# shellcheck disable=SC2086
exec "$COLIMA_PATH" start --profile "$DESK_REAL_PROFILE" $DESK_REAL_START_ARGS
