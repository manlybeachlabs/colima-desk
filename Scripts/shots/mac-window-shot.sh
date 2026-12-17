#!/bin/bash
# Colima Desk's own: written for the README and website pictures (MIT).
# The app's window as macOS draws it (rounded corners, shadow, transparent around), Retina: castle_xrun's screenshot step calls this
# with the path when CASTLE_XRUN_SCREENSHOT points here (Scripts/shots/take-mac.sh).
set -euo pipefail
HERE="$(cd "$(dirname "$0")" && pwd)"
ID="$("${SHOTS_WINDOW_ID:-$HERE/.window-id}")"
screencapture -x -l"$ID" "$1"
