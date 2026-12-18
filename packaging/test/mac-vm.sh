#!/bin/bash
# A macOS 14 (Sonoma) or 15 (Sequoia) test machine on this Mac, headless, with Tart: start it, put a .app in it, open the app in the VM
# user's desktop session, take a picture of the VM's screen, run a command in it, stop it. Nothing is shown on this Mac's screen.
#   packaging/test/mac-vm.sh start <vm>                 clone the image the first time, boot it with --no-graphics, wait until the guest agent answers
#   packaging/test/mac-vm.sh push <vm> <path.app>       copy the app to ~/Applications of the VM user (replaces an older copy)
#   packaging/test/mac-vm.sh open <vm> <app>            open the app (a name like "Colima Desk" or a path in the VM) in the VM user's GUI session
#   packaging/test/mac-vm.sh shot <vm> <out.png>        a picture of the VM screen (screencapture inside the VM)
#   packaging/test/mac-vm.sh run <vm> -- <cmd...>       run a command in the VM as its user (admin)
#   packaging/test/mac-vm.sh click <vm> <x> <y>         click at a point of the VM screen (the pixels of a shot picture)
#   packaging/test/mac-vm.sh key <vm> <keycode> [cmd]   press a key (virtual key code; "cmd" holds Command), e.g. key sonoma 43 cmd = Cmd+,
#   packaging/test/mac-vm.sh stop <vm>                  stop the VM (the image stays)
# <vm> is "sonoma" (macOS 14) or "sequoia" (macOS 15), or the name of any VM that Tart already has. The VM is a clone named colima-desk-<vm>
# of ghcr.io/cirruslabs/macos-<vm>-base:latest (user admin, password admin, ssh on, logs in to a desktop session by itself).
# Environment:
#   TART_HOME   where Tart keeps its images (default: Tart's own ~/.tart); the images are about 25 GB each, put it on a big drive.
#   TART        the tart executable (default: tart from PATH).
# Apple allows two VMs at once on a Mac; run one at a time. Needs: tart, and the VM image (the first start downloads it, niced).
set -euo pipefail
TART="${TART:-tart}"
die() { echo "mac-vm: $*" >&2; exit 1; }
usage() { sed -n '2,15p' "$0" | sed 's/^# \{0,1\}//' >&2; exit 2; }
command -v "$TART" >/dev/null 2>&1 || die "tart is not installed ($TART)"

state_dir() { echo "${TART_HOME:-$HOME/.tart}/mac-vm"; }

# vm_name <vm>: the Tart VM name. sonoma and sequoia are ours; any other name is used as it is.
vm_name() {
  case "$1" in
    sonoma|sequoia) echo "colima-desk-$1" ;;
    "") die "which VM? (sonoma or sequoia)" ;;
    *) echo "$1" ;;
  esac
}
vm_image() { echo "ghcr.io/cirruslabs/macos-$1-base:latest"; }
vm_exists() { local l; l="$("$TART" list --quiet 2>/dev/null || true)"; grep -qx "$1" <<<"$l"; }
vm_running() { [[ -f "$(state_dir)/$1.pid" ]] && kill -0 "$(cat "$(state_dir)/$1.pid")" 2>/dev/null; }
# in_vm <name> <cmd...>: run in the VM through the guest agent (no password, no network address needed)
in_vm() { local n="$1"; shift; "$TART" exec "$n" "$@"; }

cmd_start() {
  local vm="${1:-}" name; name="$(vm_name "$vm")"
  mkdir -p "$(state_dir)"
  if ! vm_exists "$name"; then
    case "$vm" in
      sonoma|sequoia) echo "mac-vm: cloning $(vm_image "$vm") (first time: a large download)"; nice -n 19 "$TART" clone "$(vm_image "$vm")" "$name" ;;
      *) die "no VM named $name" ;;
    esac
  fi
  if vm_running "$name"; then echo "mac-vm: $name is already running"; return 0; fi
  # one at a time: Apple's limit is two VMs, and a second one slows the first
  local p; for p in "$(state_dir)"/*.pid; do
    [[ -f "$p" ]] || continue
    if kill -0 "$(cat "$p")" 2>/dev/null; then die "another VM is running ($(basename "$p" .pid)): stop it first"; fi
    rm -f "$p"
  done
  nohup "$TART" run --no-graphics "$name" >"$(state_dir)/$name.log" 2>&1 &
  echo $! >"$(state_dir)/$name.pid"
  local tries=0; while ((tries++ < 120)); do
    if ! vm_running "$name"; then die "$name stopped while starting; see $(state_dir)/$name.log"; fi
    if in_vm "$name" true >/dev/null 2>&1; then echo "mac-vm: $name is up ($(in_vm "$name" sw_vers -productVersion))"; return 0; fi
    sleep 5
  done
  die "$name did not answer in 10 minutes; see $(state_dir)/$name.log"
}

cmd_push() {
  local name app; name="$(vm_name "${1:-}")"; app="${2:-}"
  [[ -d "$app" && "$app" == *.app ]] || die "push <vm> <path.app>: $app is not an .app folder"
  app="${app%/}"
  in_vm "$name" sh -c 'mkdir -p "$HOME/Applications" && rm -rf "$HOME/Applications/$0"' "$(basename "$app")"
  # tar keeps the symlinks, the mode bits and the extended attributes of the signature. One long stream makes the guest agent drop
  # the connection, so the archive goes over in 4 MB pieces.
  local tmp piece; tmp="$(mktemp -d)"
  COPYFILE_DISABLE=1 tar -C "$(dirname "$app")" -czf "$tmp/app.tgz" "$(basename "$app")"
  split -b 4m "$tmp/app.tgz" "$tmp/piece."
  in_vm "$name" sh -c ': > /tmp/mac-vm-app.tgz'
  for piece in "$tmp"/piece.*; do
    "$TART" exec -i "$name" sh -c 'cat >> /tmp/mac-vm-app.tgz' <"$piece" || { rm -r "$tmp"; die "copy to $name failed"; }
  done
  rm -r "$tmp"
  in_vm "$name" sh -c 'tar -xzf /tmp/mac-vm-app.tgz -C "$HOME/Applications" && rm /tmp/mac-vm-app.tgz'
  echo "mac-vm: $(basename "$app") is in ~/Applications of $name"
}

cmd_open() {
  local name app; name="$(vm_name "${1:-}")"; app="${2:-}"
  [[ -n "$app" ]] || die "open <vm> <app>"
  # the guest agent runs as the logged-in user; `open` talks to that user's window server session
  in_vm "$name" sh -c '
    a="$0"
    case "$a" in /*) ;; *.app) a="$HOME/Applications/$a" ;; *) a="$HOME/Applications/$a.app" ;; esac
    [ -d "$a" ] || { echo "no such app: $a" >&2; exit 1; }
    open "$a"' "$app"
}

cmd_shot() {
  local name out; name="$(vm_name "${1:-}")"; out="${2:-}"
  [[ -n "$out" ]] || die "shot <vm> <out.png>"
  mkdir -p "$(dirname "$out")"
  in_vm "$name" screencapture -x -t png /tmp/mac-vm-shot.png
  "$TART" exec "$name" cat /tmp/mac-vm-shot.png >"$out"
  [[ -s "$out" ]] || die "the picture is empty"
  echo "mac-vm: $out"
}

# The input helper: a few lines of Swift compiled in the VM, with the Accessibility and PostEvent rights written into the VM user's
# TCC database (the images have SIP off; the VM is ours to change). Installed the first time click or key is used.
vmin_setup() {
  local name="$1"
  if in_vm "$name" sh -c 'test -x "$HOME/.mac-vm/vmin"' 2>/dev/null; then return 0; fi
  "$TART" exec -i "$name" sh -c 'mkdir -p "$HOME/.mac-vm" && cat > "$HOME/.mac-vm/vmin.swift"' <<'SWIFT'
import Foundation
import CoreGraphics
let a = CommandLine.arguments
func post(_ e: CGEvent?) { e?.post(tap: .cghidEventTap); usleep(60000) }
switch a.count > 1 ? a[1] : "" {
case "click":
  let p = CGPoint(x: Double(a[2])!, y: Double(a[3])!)
  post(CGEvent(mouseEventSource: nil, mouseType: .mouseMoved, mouseCursorPosition: p, mouseButton: .left))
  usleep(400000)  // let the app see the pointer over the control before the press
  post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseDown, mouseCursorPosition: p, mouseButton: .left))
  post(CGEvent(mouseEventSource: nil, mouseType: .leftMouseUp, mouseCursorPosition: p, mouseButton: .left))
case "key":
  let c = CGKeyCode(UInt16(a[2])!)
  for down in [true, false] {
    let e = CGEvent(keyboardEventSource: nil, virtualKey: c, keyDown: down)
    if a.count > 3 { e?.flags = .maskCommand }
    post(e)
  }
default: exit(2)
}
SWIFT
  in_vm "$name" sh -c '
    d="$HOME/.mac-vm"; swiftc -O "$d/vmin.swift" -o "$d/vmin" || exit 1
    db="$HOME/Library/Application Support/com.apple.TCC/TCC.db"
    for s in kTCCServiceAccessibility kTCCServicePostEvent; do
      sqlite3 "$db" "insert or replace into access (service,client,client_type,auth_value,auth_reason,auth_version,flags) values (\"$s\",\"$d/vmin\",1,2,4,1,0)"
    done
    killall tccd 2>/dev/null; sleep 1; true' || die "could not set up the input helper in $name"
}

cmd_click() {
  local name; name="$(vm_name "${1:-}")"
  [[ -n "${2:-}" && -n "${3:-}" ]] || die "click <vm> <x> <y>"
  vmin_setup "$name"
  in_vm "$name" sh -c '"$HOME/.mac-vm/vmin" click "$0" "$1"' "$2" "$3"
}

cmd_key() {
  local name; name="$(vm_name "${1:-}")"
  [[ -n "${2:-}" ]] || die "key <vm> <keycode> [cmd]"
  vmin_setup "$name"
  in_vm "$name" sh -c '"$HOME/.mac-vm/vmin" key "$@"' sh "${@:2}"
}

cmd_run() {
  local name; name="$(vm_name "${1:-}")"; shift || true
  [[ "${1:-}" == "--" ]] && shift
  [[ $# -gt 0 ]] || die "run <vm> -- <cmd...>"
  in_vm "$name" "$@"
}

cmd_stop() {
  local name; name="$(vm_name "${1:-}")"
  "$TART" stop "$name" 2>/dev/null || true
  rm -f "$(state_dir)/$name.pid"
  echo "mac-vm: $name is stopped"
}

[[ $# -ge 1 ]] || usage
sub="$1"; shift
case "$sub" in
  start) cmd_start "$@" ;;
  push) cmd_push "$@" ;;
  open) cmd_open "$@" ;;
  shot) cmd_shot "$@" ;;
  click) cmd_click "$@" ;;
  key) cmd_key "$@" ;;
  run) cmd_run "$@" ;;
  stop) cmd_stop "$@" ;;
  *) usage ;;
esac
