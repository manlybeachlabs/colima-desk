#!/bin/bash
# Colima Desk's own: written for the README and website pictures (MIT).
# Takes every picture of shots.json on this Mac, light and dark: the real app (fake worlds only, a private HOME), driven by castle_xrun
# through its in-app channel (no real input), captured with the window's own corners and shadow. Needs the screen (a cpool screen job).
#   Scripts/shots/take-mac.sh [--out DIR] [--only name,name] [--bin PATH]
# Then Scripts/shots/compose-all.sh DIR places them on their backgrounds.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; HERE="$ROOT/Scripts/shots"
OUT="$ROOT/tmp/shots/raw"; ONLY=""; BIN=""
while [[ $# -gt 0 ]]; do case "$1" in --out) OUT="$2"; shift 2;; --only) ONLY="$2"; shift 2;; --bin) BIN="$2"; shift 2;; *) echo "usage: $0 [--out DIR] [--only a,b] [--bin PATH]" >&2; exit 2;; esac; done
[[ "$(uname -s)" == Darwin ]] || { echo "take-mac: runs on a Mac" >&2; exit 1; }
export PATH="$HOME/.cargo/bin:/opt/homebrew/bin:$PATH"
cd "$ROOT"
if [[ -z "$BIN" ]]; then nice -n 10 cargo build -q --release -p castle_xrun -p colima_desk; else nice -n 10 cargo build -q --release -p castle_xrun; fi
BIN="${BIN:-${CARGO_TARGET_DIR:-$ROOT/target}/release/colima_desk}"
XRUN="${CARGO_TARGET_DIR:-$ROOT/target}/release/castle_xrun"
xcrun swiftc -O "$HERE/window-id.swift" -o "$HERE/.window-id"
mkdir -p "$OUT"; FLOWS="$(mktemp -d)"; H="$(mktemp -d /tmp/shots-home.XXXX)"
python3 - "$HERE/shots.json" "$FLOWS" "$OUT" "$ONLY" <<'PY'
import json, sys, os
spec, flows, out, only = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
for s in json.load(open(spec))["shots"]:
    if only and s["name"] not in only.split(","):
        continue
    for app in ("light", "dark"):
        launch = dict(s["launch"], appearance=app, size="1280x800")
        steps = [{"launch": launch}, {"pause": 4}] + s["steps"] + [{"pause": 2.5}, {"screenshot": os.path.join(out, f"{s['name']}-{app}.png")}, {"quit": {}}]
        json.dump({"name": f"shot-{s['name']}-{app}", "tags": ["shots"], "steps": steps}, open(os.path.join(flows, f"{s['name']}-{app}.json"), "w"))
PY
export CASTLE_XRUN_SCREENSHOT="$HERE/mac-window-shot.sh" SHOTS_WINDOW_ID="$HERE/.window-id"
HOME="$H" "$XRUN" run --bin "$BIN" "$FLOWS"/*.json || echo "take-mac: some flows failed (see above)"
rm -rf "$FLOWS" "$H"
ls -1 "$OUT"
