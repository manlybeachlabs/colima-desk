#!/bin/bash
# Run a `cdesk` step file with private homes: Scripts/e2e/cli-flow.sh <flow> [--real] [--cdesk PATH] [--fake-colima PATH]
# --real: phase M4r, the real colima/docker/kubectl in a private home (Scripts/real, docs/m4r-runbook.md); never in the gate's default runs.
# See Scripts/e2e/cli_flow.py for the step format. Steps live in Scripts/e2e/flows/<flow>.yaml.
set -euo pipefail
cd "$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 -I Scripts/e2e/cli_flow.py "$@"
