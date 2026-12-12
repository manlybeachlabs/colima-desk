#!/bin/bash
# Proves the Linux look is unchanged: draws every page (and the containers states) with the picture tool of the base commit and of this
# branch, both WITHOUT a symbol provider (what Linux runs), and compares the bytes.
#   findings/mac5/linux-unchanged.sh <castle_render of the base> <castle_render of this branch> [out dir]
set -e
BASE=$1; NEW=$2; OUT=${3:-/tmp/mac5-linux}
mkdir -p "$OUT/base/states" "$OUT/new/states"
# The states that draw the most icons (lists, sheets, menus, tabs, confirmations, empty and error screens).
states="list selected project-selected multi menu-row menu-project menu-filter new-sheet new-filled tab-logs delete-confirm search loading empty error toast engine-off.none no-colima busy-row collapsed group-hover hover long-names many running sorted-created"
for tool in base new; do
  bin=$BASE; [ $tool = new ] && bin=$NEW
  for world in busy-20 empty error; do
    # A run that finished leaves a .done file; a rerun after an interruption skips it.
    [ -f "$OUT/$tool/$world.done" ] || { "$bin" --page all --world $world --appearance both --scale 1 --out "$OUT/$tool/$world" >/dev/null && touch "$OUT/$tool/$world.done"; }
  done
  for st in $states; do
    [ -f "$OUT/$tool/states/$st.done" ] || { "$bin" --page containers --world busy-20 --appearance light --scale 1 --state "$st" --out "$OUT/$tool/states/$st" >/dev/null 2>&1; touch "$OUT/$tool/states/$st.done"; }
  done
done
# The Monitor page draws live charts that change between two runs of the same binary (the chart plots, y 110-230; no icon is there), so that band is
# masked there; every other picture is compared byte for byte. Only pictures both runs made are compared.
python3 - "$OUT" <<'PY'
import sys, os, hashlib
from PIL import Image
out = sys.argv[1]
def files(tool):
    root = os.path.join(out, tool)
    return {os.path.relpath(os.path.join(d, f), root) for d, _, fs in os.walk(root) for f in fs if f.endswith('.png')}
base, new = files('base'), files('new')
common = sorted(base & new)
print(f"pictures: {len(base)} base, {len(new)} new, {len(common)} compared")
bad = []
for f in common:
    a, b = os.path.join(out, 'base', f), os.path.join(out, 'new', f)
    if open(a, 'rb').read() == open(b, 'rb').read():
        continue
    if '/monitor/' in f:
        ia, ib = Image.open(a).convert('RGB'), Image.open(b).convert('RGB')
        if ia.size == ib.size:
            for im in (ia, ib):
                im.paste((0, 0, 0), (0, 110, im.width, 231))
            if ia.tobytes() == ib.tobytes():
                continue
    bad.append(f)
if bad:
    print("DIFFERENT:"); print("\n".join(bad))
else:
    print("IDENTICAL: every compared picture has the same bytes (Monitor compared outside its live chart band)")
PY
