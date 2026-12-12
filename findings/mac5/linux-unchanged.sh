#!/bin/bash
# Proves the Linux look is unchanged: draws every page (and the containers states) with the picture tool of the base commit and of this
# branch, both WITHOUT a symbol provider (what Linux runs), and compares the bytes.
#   findings/mac5/linux-unchanged.sh <castle_render of the base> <castle_render of this branch> [out dir]
set -e
BASE=$1; NEW=$2; OUT=${3:-/tmp/mac5-linux}
rm -rf "$OUT"; mkdir -p "$OUT/base" "$OUT/new"
states=$(python3 - <<'PY'
import re
s=open('crates/desk_ui/src/containers/mod.rs').read()
i=s.index('pub const STATES'); j=s.index('];',i)
print(' '.join(re.findall(r'"([a-z0-9.\-]+)"', s[i:j])))
PY
)
for tool in base new; do
  bin=$BASE; [ $tool = new ] && bin=$NEW
  for world in busy-20 empty error; do
    "$bin" --page all --world $world --appearance both --scale 1 --out "$OUT/$tool/$world" >/dev/null
  done
  for st in $states; do
    "$bin" --page containers --world busy-20 --appearance light --scale 1 --state "$st" --out "$OUT/$tool/states/$st" >/dev/null 2>&1 || true
  done
done
( cd "$OUT/base" && find . -name '*.png' | sort | xargs md5 -r ) > "$OUT/base.md5"
( cd "$OUT/new" && find . -name '*.png' | sort | xargs md5 -r ) > "$OUT/new.md5"
echo "pictures: $(wc -l < "$OUT/base.md5") base, $(wc -l < "$OUT/new.md5") new"
if diff -q "$OUT/base.md5" "$OUT/new.md5" >/dev/null; then echo "IDENTICAL: every picture has the same bytes"; else echo "DIFFERENT:"; diff "$OUT/base.md5" "$OUT/new.md5" | head -40; fi
