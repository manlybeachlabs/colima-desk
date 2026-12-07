#!/bin/bash
# Guard: a test, smoke or live run leaves nothing in ~/Library/Preferences (L-36, L-42).
#   Scripts/prefs-guard.sh snapshot <file>   # records name, size and checksum of every *colima-desk* file
#   Scripts/prefs-guard.sh check <file>      # fails on any new, changed or removed file since the snapshot
# Every colima-desk file is watched: the real cx.castle.colima-desk and cx.castle.colima-desk.app domains, a named test suite
# (cx.castle.colima-desk.test-*) and the own domain of the app built for runs, cx.castle.colima-desk.test.plist (build-app.sh's default id).
# A private run writes nothing there either (ps-prefs): its UI memory goes to its own suite, AppKit's window and status item state is dropped
# (Sources/ColimaDesk/PrivateAutosave.swift). Scripts/ui/smoke.py and Scripts/ui/live-all.sh end with this check too.
# PREFS_DIR overrides the folder (the proof in Scripts/tests uses it). Read only: never deletes or edits a preferences file.
set -euo pipefail
dir="${PREFS_DIR:-$HOME/Library/Preferences}"
mode="${1:-}"; file="${2:-}"
[[ -n "$file" && ( "$mode" == snapshot || "$mode" == check ) ]] || { echo "usage: prefs-guard.sh snapshot|check <file>" >&2; exit 2; }
listing() {
  [[ -d "$dir" ]] || return 0
  # cfprefsd rewrites a plist as a new inode with the same content: name, size and checksum are what count
  find "$dir" -maxdepth 1 -type f -name '*colima-desk*' 2>/dev/null | LC_ALL=C sort | while IFS= read -r path; do
    printf '%s %s %s\n' "$(basename "$path")" "$(stat -f %z "$path")" "$(shasum "$path" | cut -d' ' -f1)"
  done
}
if [[ "$mode" == snapshot ]]; then listing > "$file"; exit 0; fi
now="$(mktemp)"; listing > "$now"
if diff "$file" "$now" > "$now.diff"; then rm -f "$now" "$now.diff"; echo "preferences guard: no colima-desk file in $dir is new or changed"; exit 0; fi
echo "PREFERENCES GUARD FAILED: a run wrote to $dir (< before, > after):" >&2
cat "$now.diff" >&2; rm -f "$now" "$now.diff"; exit 1
