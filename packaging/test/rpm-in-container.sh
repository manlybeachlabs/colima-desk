#!/bin/bash
# Runs INSIDE a throw-away Fedora container (RPM_IMAGE, default fedora:40): dnf install the .rpm, start under Xvfb, rpm -e, check no file is left.
set -eu
dnf -y -q install xorg-x11-server-Xvfb xwininfo ImageMagick dbus-daemon desktop-file-utils 2>&1 | grep -i "error\|no match" || true
dnf -y -q install /pkgs/Colima-Desk-*.rpm 2>&1 | tail -5
rpm -q colima-desk; echo "--- requires"; rpm -q --requires colima-desk | grep -v "^rpmlib" | head -12
rpm -ql colima-desk > /tmp/files.txt; echo "files: $(wc -l < /tmp/files.txt)"
desktop-file-validate /usr/share/applications/cx.castle.colima-desk.desktop && echo "desktop file valid"; command -v colima-desk && echo "Exec resolves: colima-desk is on PATH"; test -f /usr/share/icons/hicolor/256x256/apps/cx.castle.colima-desk.png && echo "icon installed"
export XDG_CONFIG_HOME=/tmp/xc XDG_DATA_HOME=/tmp/xd XDG_RUNTIME_DIR=/tmp/xr HOME=/tmp/home; mkdir -p $XDG_CONFIG_HOME $XDG_DATA_HOME $XDG_RUNTIME_DIR $HOME; chmod 700 $XDG_RUNTIME_DIR
Xvfb :99 -screen 0 1400x900x24 >/tmp/xvfb.log 2>&1 &
sleep 2; export DISPLAY=:99
dbus-run-session -- bash -c 'colima-desk --backend fake --world busy-20 >/tmp/app.log 2>&1 & echo $! > /tmp/app.pid; sleep 8; if kill -0 $(cat /tmp/app.pid); then echo "APP STILL RUNNING after 8s"; else echo "APP EXITED"; cat /tmp/app.log; fi; xwininfo -root -tree | grep "1280x800" | head -2; import -window root /tmp/shot.png; n=$(identify -format %k /tmp/shot.png 2>/dev/null || echo 0); if [ "$n" -gt 50 ]; then echo "WINDOW DRAWN ($n colours)"; else echo "WINDOW BLANK ($n colours: the window draws nothing)"; fi; kill $(cat /tmp/app.pid) 2>/dev/null || true'
cp /tmp/shot.png /out/rpm-xvfb.png
rpm -e colima-desk
left=0; while read -r f; do [ -f "$f" -o -L "$f" ] && { echo "LEFT: $f"; left=1; }; done < /tmp/files.txt
[ $left = 0 ] && echo "UNINSTALL CLEAN: every package file is gone"

# No folder or file of ours is left anywhere a package puts things (the install-kind file's folder included).
left_paths=$(find /usr /etc /opt /var/lib -name '*colima-desk*' 2>/dev/null)
if [ -z "$left_paths" ]; then echo "NO FOLDER LEFT: nothing named colima-desk is under /usr, /etc, /opt or /var/lib"; else echo "FOLDER LEFT:"; echo "$left_paths"; fi
