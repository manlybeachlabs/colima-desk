#!/bin/bash
# Run a `cdesk` step file with private homes: Scripts/e2e/cli-flow.sh <flow> [--cdesk PATH] [--fake-colima PATH]
# See Scripts/e2e/cli_flow.py for the step format. Steps live in Scripts/e2e/flows/<flow>.yaml.
set -euo pipefail
cd "$(cd "$(dirname "$0")/../.." && pwd)"
exec python3 -I Scripts/e2e/cli_flow.py "$@"
