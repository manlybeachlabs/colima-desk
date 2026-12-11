#!/bin/bash
# One id joins the window to the launcher: the app id the code sets on its windows (X11 WM_CLASS, Wayland app_id), the desktop file's
# StartupWMClass and its file name, and the icon's name. The dock shows the icon and the name of the launcher it finds by that id;
# when they differ it shows a generic icon and the binary's name (the owner's first test of the Linux app).
#   packaging/test/check-app-id.sh        # exits 1 and says which one differs; runs in package-linux.sh and needs no container
set -euo pipefail
cd "$(dirname "$0")/../.."
code_id="$(sed -n 's/^pub const APP_ID: &str = "\(.*\)";$/\1/p' crates/desk_ui/src/launch.rs)"
[[ -n "$code_id" ]] || { echo "check-app-id: APP_ID is not found in crates/desk_ui/src/launch.rs" >&2; exit 1; }
desktop="packaging/$code_id.desktop"
[[ -f "$desktop" ]] || { echo "check-app-id: the app id in code is $code_id but $desktop does not exist" >&2; exit 1; }
wm_class="$(sed -n 's/^StartupWMClass=//p' "$desktop")"
icon="$(sed -n 's/^Icon=//p' "$desktop")"
fail=0
[[ "$wm_class" == "$code_id" ]] || { echo "check-app-id: StartupWMClass is $wm_class in $desktop, the app id in code is $code_id" >&2; fail=1; }
[[ "$icon" == "$code_id" ]] || { echo "check-app-id: Icon is $icon in $desktop, the app id in code is $code_id" >&2; fail=1; }
[[ -f "packaging/icons/hicolor/256x256/apps/$code_id.png" && -f "packaging/icons/hicolor/scalable/apps/$code_id.svg" ]] \
  || { echo "check-app-id: no icon named $code_id under packaging/icons/hicolor" >&2; fail=1; }
[[ -f "packaging/$code_id.metainfo.xml" ]] && grep -q "<id>$code_id</id>" "packaging/$code_id.metainfo.xml" \
  || { echo "check-app-id: the metainfo's <id> is not $code_id" >&2; fail=1; }
grep -q "<launchable type=\"desktop-id\">$code_id.desktop</launchable>" "packaging/$code_id.metainfo.xml" 2>/dev/null \
  || echo "check-app-id: (note) the metainfo has no <launchable> for $code_id.desktop"
[[ $fail == 0 ]] && echo "app id $code_id: code, desktop file name, StartupWMClass, Icon and metainfo agree"
exit $fail
