#!/usr/bin/env bash
# SPDX-License-Identifier: AGPL-3.0-only
# The vendored GPUI patch series (RUI-FIX4-RULES, GPUI-M2). third_party/patches/<crate>/NN-<name>.patch is one change per file, in the
# order they apply on the pristine package; docs/plan/GPUI-PATCHES.md says what each is and why.
#
#   tools/gpui/patches.sh verify            the series on the pristine packages gives exactly third_party/<crate> (run before a merge)
#   tools/gpui/patches.sh rebase <dir>      a bump: <dir> holds the new pristine packages (gpui-pre/, gpui-pre-wgpu/, gpui-pre-windows/,
#                                           gpui-pre-apple/ as unpacked from crates.io, e.g. ~/.cargo/registry/src/*/gpui-pre-0.3.15 copied
#                                           under the plain crate name); each patch is applied in turn with a 3-way merge, the first that
#                                           does not apply cleanly stops with its name. Fix it in place (`git apply --3way` leaves markers),
#                                           re-export with `git diff`, and continue. The result is written to <dir>.patched/.
#   tools/gpui/patches.sh export            regenerate the series from git history (tools/gpui/export_patches.py)
#
# Pristine packages: crates.io gpui-pre, gpui-pre-wgpu, gpui-pre-windows, gpui-pre-linux 0.3.14 from the cargo registry (gpui-pre also with examples/
# removed, patch 00). gpui-pre-apple has no crates.io twin of that name: its baseline is git commit 6955038 ("vendored unmodified").
set -euo pipefail
here="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$here"
CRATES="gpui-pre gpui-pre-wgpu gpui-pre-windows gpui-pre-apple gpui-pre-linux"
VERSION=0.3.14

baseline() { # crate dest
  local crate=$1 dest=$2
  mkdir -p "$dest"
  if [ "$crate" = gpui-pre-apple ]; then
    git archive 6955038 "third_party/$crate" | tar -x -C "$dest" --strip-components=2
  else
    local src
    src="$(ls -d "$HOME"/.cargo/registry/src/*/"$crate-$VERSION" 2>/dev/null | head -1)"
    [ -n "$src" ] || { echo "no $crate-$VERSION in the cargo registry (run cargo fetch)"; exit 2; }
    cp -a "$src/." "$dest/"
    rm -rf "$dest/examples" "$dest/.cargo-ok"
  fi
}

apply_series() { # crate dir mode
  local crate=$1 dir=$2 mode=$3
  for p in third_party/patches/$crate/*.patch; do
    [ -e "$p" ] || continue
    if [ "$mode" = merge ]; then
      (cd "$dir" && git apply --3way --whitespace=nowarn "$here/$p" 2>/dev/null) || { echo "DOES NOT APPLY: $crate $(basename "$p")"; return 1; }
    else
      (cd "$dir" && patch -s -p1 --no-backup-if-mismatch < "$here/$p") || { echo "DOES NOT APPLY: $crate $(basename "$p")"; return 1; }
    fi
  done
}

case "${1:-}" in
  verify)
    tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
    bad=0
    for c in $CRATES; do
      baseline "$c" "$tmp/$c"
      apply_series "$c" "$tmp/$c" plain || { bad=1; continue; }
      if ! diff -r -q -x .cargo-ok -x .cargo_vcs_info.json "$tmp/$c" "third_party/$c" >/dev/null; then
        echo "DIFFERS: $c (the series does not rebuild third_party/$c):"
        diff -r -q -x .cargo-ok -x .cargo_vcs_info.json "$tmp/$c" "third_party/$c" | head
        bad=1
      else
        echo "ok: $c ($(ls third_party/patches/$c | wc -l) patches)"
      fi
    done
    exit $bad ;;
  rebase)
    new="${2:?directory with the new pristine packages}"
    out="${new%/}.patched"; rm -rf "$out"; mkdir -p "$out"
    for c in $CRATES; do
      [ -d "$new/$c" ] || { echo "skip $c (not in $new)"; continue; }
      cp -a "$new/$c" "$out/$c"
      ( cd "$out/$c" && git init -q . && git add -A && git -c user.name=x -c user.email=x@x commit -qm base )
      apply_series "$c" "$out/$c" merge || { echo "stopped in $out/$c"; exit 1; }
      rm -rf "$out/$c/.git"
    done
    echo "patched copies in $out" ;;
  export) python3 tools/gpui/export_patches.py ;;
  *) sed -n 2,17p "$0"; exit 1 ;;
esac
