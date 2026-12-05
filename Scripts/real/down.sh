#!/bin/bash
# Stops and deletes ONLY the private profile of <id>, checks nothing of it still runs, compares the owner's state, removes the private home.
#   Scripts/real/down.sh <id>      # idempotent; safe after a failure or a killed run; exit 0 clean, 1 when something is left or the owner's state changed
# Owner's state (recorded by env.sh): ~/.docker/config.json currentContext and the mtime of ~/.kube/config.
set -uo pipefail
id="${1:-}"
if [[ "$id" == --cache ]]; then   # the shared VM image cache of env.sh, after the last run (refuses while a private home is left)
  if compgen -G "/tmp/dk-real-[a-z0-9]*" > /dev/null && ls -d /tmp/dk-real-* | grep -qv '^/tmp/dk-real-cache$'; then echo "kept /tmp/dk-real-cache: a private home is left" >&2; exit 1; fi
  [[ -L /tmp/dk-real-cache ]] && { echo "REFUSED: /tmp/dk-real-cache is a symbolic link" >&2; exit 1; }
  rm -rf /tmp/dk-real-cache; echo "removed /tmp/dk-real-cache"; exit 0
fi
if [[ ! "$id" =~ ^[a-z0-9]{1,10}$ ]]; then echo "usage: down.sh <id>" >&2; exit 2; fi
home="${DESK_REAL_HOME:-/tmp/dk-real-$id}"
case "$home" in /tmp/dk-real-?*) ;; *) echo "REFUSED: home $home is not under /tmp/dk-real-" >&2; exit 1 ;; esac
[[ -d "$home" ]] || { echo "nothing to do: $home does not exist"; exit 0; }
[[ -L "$home" ]] && { echo "REFUSED: $home is a symbolic link" >&2; exit 1; }
status=0
if [[ -f "$home/exports.sh" ]]; then
  # shellcheck disable=SC1091
  . "$home/exports.sh"
  profile="${DESK_REAL_PROFILE:-cdesk-m4r-$id}"
  if [[ "$profile" == "default" || "$profile" != cdesk-m4r-* ]]; then echo "REFUSED: profile $profile" >&2; exit 1; fi
  if [[ -x "${COLIMA_PATH:-}" ]]; then
    COLIMA_HOME="$home/colima" LIMA_HOME="$home/colima/_lima" "$COLIMA_PATH" stop --profile "$profile" --force > /dev/null 2>&1 || true
    COLIMA_HOME="$home/colima" LIMA_HOME="$home/colima/_lima" "$COLIMA_PATH" delete --profile "$profile" --force > /dev/null 2>&1 || true
  fi
fi
left="$(pgrep -f "$home" 2>/dev/null | grep -vx "$$" || true)"
if [[ -n "$left" ]]; then echo "LEFT RUNNING: processes of $home: $(echo "$left" | tr '\n' ' ')" >&2; status=1; fi
if [[ -f "$home/owner.record" ]]; then
  owner="$(sed -n 's/^owner_home=//p' "$home/owner.record")"
  was_ctx="$(sed -n 's/^docker_context=//p' "$home/owner.record")"
  was_kube="$(sed -n 's/^kube_mtime=//p' "$home/owner.record")"
  now_ctx="$(sed -n 's/.*"currentContext"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$owner/.docker/config.json" 2>/dev/null | head -1)"
  now_kube="$(stat -f %m "$owner/.kube/config" 2>/dev/null || echo none)"
  if [[ "$was_ctx" != "$now_ctx" ]]; then echo "OWNER CHANGED: docker currentContext '$was_ctx' -> '$now_ctx'" >&2; status=1; fi
  if [[ "$was_kube" != "$now_kube" ]]; then echo "OWNER CHANGED: ~/.kube/config mtime $was_kube -> $now_kube" >&2; status=1; fi
fi
if [[ -n "${left:-}" ]]; then echo "kept $home (processes still run)"; exit 1; fi
defaults delete "cx.castle.colima-desk.test-real-$id" >/dev/null 2>&1 || true   # the private settings suite of env.sh
rm -rf "$home"
echo "removed $home"
exit $status
