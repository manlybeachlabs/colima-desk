#!/bin/bash
# Colima Desk's own: written for the README and website pictures (MIT).
# Places every raw picture of take-mac.sh on its background, with its caption from shots.json:
#   Scripts/shots/compose-all.sh RAW_DIR [--out DIR] [--light-bg PICTURE] [--dark-bg PICTURE] [--width PX]
# The backgrounds default to the macOS wallpapers Sonoma (light) and Radial Sky Blue (dark), read on the Mac where this runs (they are
# Apple's pictures and are never stored in this repository); elsewhere give --light-bg and --dark-bg. Writes <name>-<light|dark>.jpg
# (the README) and .webp (the website).
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/../.." && pwd)"; HERE="$ROOT/Scripts/shots"
RAW="${1:?usage: compose-all.sh RAW_DIR [--out DIR] [--light-bg P] [--dark-bg P] [--width PX]}"; shift
OUT="$ROOT/tmp/shots/final"; LBG=""; DBG=""; WIDTH=2000
while [[ $# -gt 0 ]]; do case "$1" in --out) OUT="$2"; shift 2;; --light-bg) LBG="$2"; shift 2;; --dark-bg) DBG="$2"; shift 2;; --width) WIDTH="$2"; shift 2;; *) exit 2;; esac; done
mkdir -p "$OUT"; TMP="$(mktemp -d)"; trap 'rm -rf "$TMP"' EXIT
wall() { # a macOS wallpaper as a jpeg
  sips -s format jpeg -Z 3200 "/System/Library/Desktop Pictures/$1.heic" --out "$TMP/$1.jpg" >/dev/null && echo "$TMP/$1.jpg"; }
[[ -n "$LBG" ]] || LBG="$(wall Sonoma)"
[[ -n "$DBG" ]] || DBG="$(wall "Radial Sky Blue")"
python3 - "$HERE/shots.json" "$RAW" "$OUT" "$LBG" "$DBG" "$WIDTH" "$HERE/compose.py" "$ROOT" <<'PY'
import json, os, subprocess, sys
spec, raw, out, lbg, dbg, width, compose, root = sys.argv[1:9]
for s in json.load(open(spec))["shots"]:
    for app, bg in (("light", lbg), ("dark", dbg)):
        src = os.path.join(raw, f"{s['name']}-{app}.png")
        if not os.path.exists(src):
            print(f"missing {src}"); continue
        png = os.path.join(out, f"{s['name']}-{app}.png")
        cmd = [sys.executable, compose, src, png, "--theme", app, "--background", bg, "--width", width,
               "--font", os.path.join(root, "crates/castle_kit/assets/fonts/Inter-SemiBold.ttf")]
        if s.get("caption"):
            cmd += ["--caption", s["caption"]]
        subprocess.run(cmd, check=True)
        base = png[:-4]
        subprocess.run(["python3", "-c", f"from PIL import Image; im=Image.open('{png}').convert('RGB'); im.save('{base}.jpg', quality=86, optimize=True, progressive=True); im.save('{base}.webp', quality=82, method=6)"], check=True)
        os.remove(png)
        print(f"{base}.jpg {os.path.getsize(base + '.jpg') // 1024} KB")
PY
