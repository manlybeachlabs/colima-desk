#!/bin/bash
# Runs INSIDE a throw-away ubuntu:24.04 container: run the AppImage with extract-and-run (no FUSE; vpk's runtime has it), under Xvfb.
# The AppImage is the file the release publishes (Colima-Desk-<version>-Linux-x86_64.AppImage, made by vpk): it must be the one that updates itself.
set -eu
export DEBIAN_FRONTEND=noninteractive
apt-get update -qq >/dev/null; apt-get install -y -qq xvfb x11-utils imagemagick dbus-x11 libxkbcommon-x11-0 libfontconfig1 libvulkan1 mesa-vulkan-drivers >/dev/null 2>&1
# The AppImage uses the system's Vulkan driver (every desktop has Mesa's; the .deb and .rpm depend on it). Without it the window draws nothing.
export XDG_CONFIG_HOME=/tmp/xc XDG_DATA_HOME=/tmp/xd XDG_RUNTIME_DIR=/tmp/xr HOME=/tmp/home; mkdir -p $XDG_CONFIG_HOME $XDG_DATA_HOME $XDG_RUNTIME_DIR $HOME; chmod 700 $XDG_RUNTIME_DIR
cp /pkgs/Colima-Desk-*.AppImage /tmp/app.AppImage && chmod +x /tmp/app.AppImage   # a CI artifact loses the mode bits
/tmp/app.AppImage --appimage-extract-and-run --help | head -3
# the published AppImage updates itself: its image carries Velopack's updater and the version file (the appimagetool AppImage had neither)
mkdir /tmp/x && (cd /tmp/x && /tmp/app.AppImage --appimage-extract 'usr/bin/*' >/dev/null 2>&1)
if [ -x /tmp/x/squashfs-root/usr/bin/UpdateNix ] && [ -f /tmp/x/squashfs-root/usr/bin/sq.version ]; then echo "APPIMAGE UPDATES ITSELF (UpdateNix and sq.version)"; else echo "APPIMAGE CANNOT UPDATE (no UpdateNix or sq.version)"; fi
Xvfb :99 -screen 0 1400x900x24 >/tmp/xvfb.log 2>&1 &
sleep 2; export DISPLAY=:99
dbus-run-session -- bash -c '/tmp/app.AppImage --appimage-extract-and-run --backend fake --world busy-20 >/tmp/app.log 2>&1 & echo $! > /tmp/app.pid; sleep 10; if kill -0 $(cat /tmp/app.pid); then echo "APPIMAGE STILL RUNNING after 10s"; else echo "APPIMAGE EXITED"; cat /tmp/app.log; fi; xwininfo -root -tree | grep "1280x800" | head -2; import -window root /tmp/shot.png; n=$(identify -format %k /tmp/shot.png 2>/dev/null || echo 0); if [ "$n" -gt 50 ]; then echo "WINDOW DRAWN ($n colours)"; else echo "WINDOW BLANK ($n colours: the window draws nothing)"; fi; pkill -x colima-desk || true'
cp /tmp/shot.png /out/appimage-xvfb.png
echo "files the app wrote in its config and data folders: $(find /tmp/xc /tmp/xd -type f | wc -l)"
echo "files elsewhere under HOME (not .cache, which is the graphics driver's shader cache): $(find /tmp/home -type f -not -path '/tmp/home/.cache/*' | wc -l)"
