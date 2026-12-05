#!/bin/bash
# Stops the fake daemons started under /tmp/dk-<id> (by pid file) and removes the folder.
set -euo pipefail
id="${1:-}"
if [[ ! "$id" =~ ^[A-Za-z0-9._-]+$ ]]; then echo "usage: down.sh <id>" >&2; exit 2; fi
dir="/tmp/dk-$id"
[[ -d "$dir" ]] || { echo "nothing to do: $dir does not exist"; exit 0; }
for pidfile in "$dir"/colima/*/dockerd.pid; do
  [[ -f "$pidfile" ]] || continue
  pid="$(tr -d '[:space:]' < "$pidfile")"
  if [[ -n "$pid" ]] && ps -p "$pid" -o command= 2>/dev/null | grep -q "fake-dockerd"; then
    kill "$pid" 2>/dev/null || true
    for _ in $(seq 1 40); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
  fi
done
# the settings plist lives in $dir/settings (a plist path, never a named suite): removed with the folder below.
# Any other process of this private home (a fake kubectl port-forward left by an app that was killed) ends by PID.
for pid in $(pgrep -f "$dir/" 2>/dev/null || true); do
  [[ "$pid" == "$$" ]] && continue
  kill "$pid" 2>/dev/null || true
done
for pid in $(pgrep -f "$dir/" 2>/dev/null || true); do
  [[ "$pid" == "$$" ]] && continue
  for _ in $(seq 1 20); do kill -0 "$pid" 2>/dev/null || break; sleep 0.1; done
  kill -9 "$pid" 2>/dev/null || true
done
rm -rf "$dir"
echo "removed $dir"
