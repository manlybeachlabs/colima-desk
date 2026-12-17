#!/bin/bash
# Shared by update-appimage.sh, update-deb.sh, update-rpm.sh and update-mac.sh (sourced, not run): the two test builds, a test key, signed local feeds.
# Nothing here touches the public update feed (updates-S08), the owner's Docker, Colima, Kubernetes or ~/.ssh, and no release key is
# read or made: the key is made here, in the work folder, and signs only the feeds of this test.
# Expects the caller to have done `cd` into the repository root and set WORK (an absolute folder; everything is written under it).

TEST_PACK_ID="cx.castle.colima-desk-updatetest"   # a pack id of its own: Velopack keeps its packages in ~/Library/Caches/velopack/<id> on the Mac, so a test never shares that folder with an installed Colima Desk
export TEST_PACK_ID

upd_die() { echo "update-test: $*" >&2; exit 1; }

# upd_build: 0.3.1-test.1 and 0.3.1-test.2 of every package into $WORK/pkg/test1 and test2 (skipped when already built: delete the folder to rebuild).
# On a Mac: the Velopack package of the .app (Scripts/package-mac.sh --velopack --no-pkg, ad hoc signed), in $out/velopack.
upd_build() {
  mkdir -p "$WORK/pkg"
  for n in 1 2; do
    local out="$WORK/pkg/test$n"
    if [[ -f "$out/.built" ]]; then echo "== test.$n packages already built ($out)"; continue; fi
    if [[ "$(uname -s)" == "Darwin" ]]; then
      echo "== building 0.3.1-test.$n (Scripts/package-mac.sh --velopack --no-pkg)"
      VPK_PACK_ID="$TEST_PACK_ID" Scripts/package-mac.sh --velopack --no-pkg --test-id --version "0.3.1-test.$n" --out "$out" --notes "Test build $n" > "$WORK/build-test$n.log" 2>&1 \
        || { tail -30 "$WORK/build-test$n.log"; upd_die "the build of test.$n failed (log: $WORK/build-test$n.log)"; }
    else
      echo "== building 0.3.1-test.$n (Scripts/package-linux.sh)"
      VPK_PACK_ID="$TEST_PACK_ID" Scripts/package-linux.sh --version "0.3.1-test.$n" --test-version --out "$out" --notes "Test build $n" > "$WORK/build-test$n.log" 2>&1 \
        || { tail -30 "$WORK/build-test$n.log"; upd_die "the build of test.$n failed (log: $WORK/build-test$n.log)"; }
    fi
    touch "$out/.built"
  done
}

# upd_make_keys: a test key and a second one for the wrong-signature feed. Sets PUB (base64 public key of the test key).
upd_make_keys() {
  mkdir -p "$WORK/key"; chmod 700 "$WORK/key"
  for name in good other; do
    [[ -f "$WORK/key/$name.seed" ]] || { python3 -I -c 'import base64,os;print(base64.b64encode(os.urandom(32)).decode())' > "$WORK/key/$name.seed"; chmod 600 "$WORK/key/$name.seed"; }
  done
  PUB="$(python3 -I Scripts/sign-feed.py --seed-file "$WORK/key/good.seed" --print-public)"
  export PUB
  echo "== test key made in $WORK/key (public half: $PUB)"
}

# upd_sign <seed name> <feed.json>...
upd_sign() { local seed="$1"; shift; python3 -I Scripts/sign-feed.py --seed-file "$WORK/key/$seed.seed" "$@"; }

# upd_flip_byte <file>: change one byte in the middle of the file (a damaged download).
upd_flip_byte() {
  python3 -I - "$1" <<'PY'
import sys
path = sys.argv[1]
data = bytearray(open(path, "rb").read())
data[len(data) // 2] ^= 0x01
open(path, "wb").write(bytes(data))
PY
}

# upd_assert <description> <command...>: print PASS or FAIL and count failures in UPD_FAILS.
UPD_FAILS=0
upd_assert() {
  local what="$1"; shift
  if "$@"; then echo "PASS: $what"; else echo "FAIL: $what"; UPD_FAILS=$((UPD_FAILS + 1)); fi
}
