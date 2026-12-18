#!/bin/bash
# Runs the Linux install commands of README.md exactly as written, as a person would: a normal user with sudo and a private home
# (mode 750, as Ubuntu makes it), on clean public images, one throw-away container each (docker run --rm, label colima-desk-release=1).
# Each block marked `<!-- install-test: <kind> -->` in README.md is pasted into that user's shell; then the app must start under Xvfb.
#   packaging/test/install-docs.sh [--local DIR] [kind:image ...]
#     --local DIR   the release files come from DIR (file://) instead of GitHub: test the commands before a release is published
#     --site FILE   also check that the website's index.html shows the same command blocks (with its version spans filled in)
#     kind:image    default: deb:ubuntu:22.04 deb:ubuntu:24.04 deb:debian:12 rpm:fedora:42 rpm:fedora:latest appimage:ubuntu:24.04
#                   appimage:ubuntu:22.04 appimage:fedora:latest appimage-nofuse:ubuntu:24.04  (deb and rpm also run the checksum block)
# Only the containers this script starts are touched; nothing is installed on this computer.
set -uo pipefail
cd "$(dirname "$0")/../.."
LOCAL=""; SITE=""
while [[ "${1:-}" == --* ]]; do
  case "$1" in --local) LOCAL="$(cd "$2" && pwd)"; shift 2;; --site) SITE="$2"; shift 2;; *) echo "unknown option $1" >&2; exit 2;; esac
done
if [[ -n "$SITE" ]]; then
  python3 - "$SITE" README.md <<'PY' || exit 1
import html, re, sys
site = open(sys.argv[1]).read(); readme = open(sys.argv[2]).read()
blocks = [html.unescape(re.sub(r"<[^>]+>", "", b)).strip() for b in re.findall(r"<pre><code>(.*?)</code></pre>", site, re.S)]
bad = [k for k, b in re.findall(r"<!-- install-test: (\w+) -->\n```bash\n(.*?)```", readme, re.S) if b.strip() not in blocks]
print("FAIL: the website's commands differ from README.md for: " + ", ".join(bad) if bad else "PASS: the website shows the README's commands")
sys.exit(1 if bad else 0)
PY
fi
CASES=("$@"); [[ ${#CASES[@]} -eq 0 ]] && CASES=(deb:ubuntu:22.04 deb:ubuntu:24.04 deb:debian:12 rpm:fedora:42 rpm:fedora:latest
  appimage:ubuntu:22.04 appimage:ubuntu:24.04 appimage:fedora:latest appimage-nofuse:ubuntu:24.04)
WORK="$(mktemp -d "${TMPDIR:-/tmp}/install-docs.XXXXXX")"
# block <kind>: the fenced bash block right after the marker
block() { awk -v k="<!-- install-test: $1 -->" '$0==k{f=1;next} f&&/^```bash/{b=1;next} b&&/^```/{exit} b{print}' README.md; }
for k in deb rpm appimage checksum; do
  block "$k" > "$WORK/$k.sh"; [[ -s "$WORK/$k.sh" ]] || { echo "FAIL: README.md has no block for $k"; exit 1; }
  if [[ -n "$LOCAL" ]]; then sed -i -E 's#https://github.com/manlybeachlabs/colima-desk/releases/download/v[^/]+/#file:///dist/#' "$WORK/$k.sh"; fi
done
cat > "$WORK/inside.sh" <<'IN'
#!/bin/bash
# root: the tools a desktop already has, a normal user, then the README's commands as that user
set -u; KIND="$1"
if command -v apt-get >/dev/null; then export DEBIAN_FRONTEND=noninteractive; apt-get update -qq >/dev/null
  apt-get install -y -qq sudo curl ca-certificates xvfb dbus-x11 procps >/dev/null 2>&1
  # every desktop has these (the AppImage uses the system's own); a bare image does not
  [[ "$KIND" == appimage* ]] && apt-get install -y -qq libxkbcommon0 libxkbcommon-x11-0 libxcb1 libwayland-client0 libwayland-egl1 \
    libvulkan1 mesa-vulkan-drivers libfreetype6 libfontconfig1 >/dev/null 2>&1
  [[ "$KIND" == appimage ]] && apt-get install -y -qq fuse3 >/dev/null 2>&1
else dnf install -y -q sudo curl util-linux xorg-x11-server-Xvfb dbus-x11 procps-ng >/dev/null 2>&1
  [[ "$KIND" == appimage* ]] && dnf install -y -q libxkbcommon libxkbcommon-x11 libxcb libwayland-client libwayland-egl vulkan-loader \
    mesa-vulkan-drivers freetype fontconfig >/dev/null 2>&1
  [[ "$KIND" == appimage ]] && dnf install -y -q fuse3 >/dev/null 2>&1; fi
useradd -m -s /bin/bash tester; chmod 750 /home/tester; echo 'tester ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/tester
FAILS=0; check() { local w="$1"; shift; if "$@"; then echo "PASS: $w"; else echo "FAIL: $w"; FAILS=$((FAILS+1)); fi; }
as_user() { runuser -l tester -c "export DISPLAY=:99 XDG_RUNTIME_DIR=/tmp/xr-tester; $1"; }
Xvfb :99 -screen 0 1280x800x24 >/dev/null 2>&1 & sleep 2; mkdir -p /tmp/xr-tester; chown tester /tmp/xr-tester; chmod 700 /tmp/xr-tester
run_block() { echo "--- the README's $1 commands, as tester:"; sed 's/^/    $ /' "/blocks/$1.sh"
  as_user "set -e; $(sed 's/^sudo apt install /sudo apt install -y /; s/^sudo dnf install /sudo dnf install -y /' /blocks/$1.sh)" > "/tmp/$1.out" 2>&1
  local c=$?; tail -4 "/tmp/$1.out" | sed 's/^/      /'; return $c; }
case "$KIND" in
  deb|rpm)
    check "the $KIND commands run without an error" run_block "$KIND"
    grep -h "newly installed" /tmp/$KIND.out | sed 's/^/      apt: /'
    check "no Docker Engine is pulled in (docker.io, containerd, moby-engine)" bash -c "! grep -qE 'Setting up (docker\.io|containerd)|Installing *: *(moby-engine|containerd)' /tmp/$KIND.out"
    check "colima-desk is on PATH" test -x /usr/bin/colima-desk
    check "the menu entry is installed" test -f /usr/share/applications/cx.castle.colima-desk.desktop
    check "the checksum commands say OK (in /tmp, next to the download)" bash -c "cd /tmp && runuser -u tester -- bash -e /blocks/checksum.sh"
    APP="colima-desk";;
  appimage)
    check "the appimage commands run without an error" run_block appimage
    sleep 12; check "the AppImage is running after 12 s (FUSE 3 only, no libfuse2)" pgrep -u tester -f Colima-Desk || tail -5 /tmp/appimage.out
    pkill -u tester -f Colima-Desk; sleep 1
    APP="";;
  appimage-nofuse)
    sed -i 's#^\./\(.*\) &$#./\1 --appimage-extract-and-run \&#' /blocks/appimage.sh
    check "without FUSE, --appimage-extract-and-run starts it" run_block appimage
    sleep 12; check "the AppImage is running after 12 s" pgrep -u tester -f "Colima-Desk|colima-desk" || tail -5 /tmp/appimage.out
    APP="";;
esac
if [[ -n "$APP" ]]; then
  as_user "timeout 60 colima-desk >/tmp/app.log 2>&1 &"; sleep 12
  check "the installed app starts and keeps running under Xvfb" pgrep -u tester -x colima-desk
  pkill -u tester -x colima-desk; sleep 1
  check "remove: the package manager removes it" bash -c "if [ $KIND = deb ]; then sudo apt-get remove -y -qq colima-desk >/dev/null 2>&1; else dnf remove -y -q colima-desk >/dev/null 2>&1; fi; ! test -e /usr/bin/colima-desk"
fi
[[ $FAILS -eq 0 ]] && echo "INSTALL DOCS OK" || echo "INSTALL DOCS FAILED ($FAILS)"
IN
RESULT=0
for c in "${CASES[@]}"; do
  kind="${c%%:*}"; image="${c#*:}"; log="$WORK/$kind-${image//[:\/]/-}.log"; blocks="$WORK/blocks-$kind-${image//[:\/]/-}"
  mkdir -p "$blocks"; cp "$WORK"/{deb,rpm,appimage,checksum}.sh "$blocks/"
  extra=(); [[ "$kind" == appimage ]] && extra=(--device /dev/fuse --cap-add SYS_ADMIN --security-opt apparmor=unconfined)
  [[ -n "$LOCAL" ]] && extra+=(-v "$LOCAL:/dist:ro")
  docker run --rm --label colima-desk-release=1 "${extra[@]}" -v "$blocks:/blocks" -v "$WORK/inside.sh:/inside.sh:ro" \
    "$image" bash /inside.sh "$kind" > "$log" 2>&1 &
done
wait
for log in "$WORK"/*.log; do
  echo "=== $(basename "$log" .log)"; grep -E "^(PASS|FAIL|NOTE|INSTALL DOCS)|^ +[\$ ]|^      " "$log"
  grep -q "INSTALL DOCS OK" "$log" || RESULT=1
done
[[ $RESULT -eq 0 ]] && echo "ALL INSTALL DOCS OK (logs: $WORK)" || echo "INSTALL DOCS FAILED (logs: $WORK)"
exit $RESULT
