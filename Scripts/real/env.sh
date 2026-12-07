#!/bin/bash
# Private REAL environment for phase M4r: the real colima, docker and kubectl, a private home and ONE private Colima profile.
#   source Scripts/real/env.sh <id> [scenario]      # sets the variables in this shell (returns non-zero when it refuses)
#   eval "$(Scripts/real/env.sh <id> [scenario])"   # same, from a script (prints the exports; exit 1 with a line on stderr when it refuses)
# <id>: 1 to 10 characters [a-z0-9] (unix socket paths under /tmp must stay short). Scenario only decides the runtime: k8s-on adds kubectl and --kubernetes.
# Home /tmp/dk-real-<id>: COLIMA_HOME=<home>/colima, LIMA_HOME=<home>/colima/_lima (Colima's own lima dir), DOCKER_CONFIG=<home>/docker (config.json without
# a credential helper), KUBECONFIG=<home>/kube/config, HOME=<home>/home (Colima writes ~/.kube and Docker contexts under HOME whatever --activate says; the owner's
# real folders stay out of reach, down.sh still compares them), profile cdesk-m4r-<id>, DESK_NO_DEFAULT_COLIMA=1, DESK_SETTINGS_SUITE=<home>/settings/desk (a plist PATH inside the private home: UserDefaults writes <path>.plist there, never ~/Library/Preferences; smoke.py refuses a real run without it), DESK_REAL_DOCKER_HOST=unix://<COLIMA_HOME>/<profile>/docker.sock (seed.sh's docker calls use it as DOCKER_HOST; the app and cdesk do NOT get a DOCKER_HOST: a person normally has none, and it would override every Docker context).
# Start arguments: DESK_REAL_START_ARGS (always --activate=false and 2 CPU, 2 GiB, 10 GiB disk; Scripts/real/start.sh adds --profile).
# Refuses (a "REFUSED: ..." line, non-zero): home not under /tmp/dk-real-, profile `default`, profile that already exists in the owner's ~/.colima,
# DOCKER_CONFIG that is the owner's ~/.docker, a missing binary (colima, limactl, docker; kubectl for k8s-on). It never runs any binary: it only looks them up.
# It records the owner's docker currentContext and ~/.kube/config mtime in <home>/owner.record; Scripts/real/down.sh compares them afterwards.
# Test hooks: DESK_REAL_HOME, DESK_REAL_PROFILE (override the derived values so the refusals can be proven), DESK_REAL_OWNER_HOME (default $HOME), DESK_REAL_NO_BREW=1 (no Homebrew lookup).
_real_id="${1:-}"
_real_scenario="${2:-busy-20}"
_real_out=""
_real_refuse() { echo "REFUSED: $*" >&2; }
_real_main() {
  if [[ ! "$_real_id" =~ ^[a-z0-9]{1,10}$ ]]; then echo "usage: env.sh <id: 1-10 of a-z0-9> [scenario]" >&2; return 2; fi
  local owner="${DESK_REAL_OWNER_HOME:-$HOME}"
  local home="${DESK_REAL_HOME:-/tmp/dk-real-$_real_id}"
  local profile="${DESK_REAL_PROFILE:-cdesk-m4r-$_real_id}"
  case "$home" in /tmp/dk-real-?*) ;; *) _real_refuse "home $home is not under /tmp/dk-real-"; return 1 ;; esac
  case "$home" in *..*|*" "*) _real_refuse "home $home has a .. or a space"; return 1 ;; esac
  if [[ -L "$home" ]]; then _real_refuse "home $home is a symbolic link"; return 1; fi
  if [[ "$profile" == "default" ]]; then _real_refuse "profile is default (the owner's own machine)"; return 1; fi
  if [[ "$profile" != cdesk-m4r-* ]]; then _real_refuse "profile $profile does not start with cdesk-m4r-"; return 1; fi
  if [[ -e "$owner/.colima/$profile" || -e "$owner/.colima/_lima/colima-$profile" ]]; then _real_refuse "profile $profile already exists in $owner/.colima"; return 1; fi
  local docker_config="$home/docker"
  if [[ "$docker_config" -ef "$owner/.docker" ]]; then _real_refuse "DOCKER_CONFIG would be the owner's ~/.docker"; return 1; fi
  local need=(colima limactl docker) tool path="" dirs=() dir
  [[ "$_real_scenario" == k8s-on || "$_real_scenario" == kubernetes ]] && need+=(kubectl)
  [[ -z "${DESK_REAL_NO_BREW:-}" ]] && dirs=(/opt/homebrew/bin /usr/local/bin)
  local bindirs=() found=()
  for tool in "${need[@]}"; do
    path=""
    IFS=: read -r -a pathdirs <<< "$PATH"
    for dir in "${pathdirs[@]}" ${dirs[@]+"${dirs[@]}"}; do
      [[ -n "$dir" && -x "$dir/$tool" && ! -d "$dir/$tool" ]] || continue
      case "$dir" in /tmp/dk-*) continue ;; esac   # never a fake from Scripts/fake
      path="$dir/$tool"; break
    done
    if [[ -z "$path" ]]; then _real_refuse "binary $tool not found on PATH or in Homebrew"; return 1; fi
    found+=("$path"); bindirs+=("$(dirname "$path")")
  done
  mkdir -p "$home/colima/_lima" "$home/docker" "$home/kube" "$home/home" "$home/settings" || { _real_refuse "cannot create $home"; return 1; }
  chmod 700 "$home"
  # Colima keeps the downloaded VM image in $HOME/Library/Caches/colima: one cache for every private home of this Mac (a first start downloads ~320 MB).
  # It holds only Colima's public disk images; `Scripts/real/down.sh --cache` removes it after the last run.
  if [[ -z "${DESK_REAL_NO_SHARED_CACHE:-}" && ! -e "$home/home/Library/Caches/colima" ]]; then
    mkdir -p /tmp/dk-real-cache/colima "$home/home/Library/Caches" && ln -s /tmp/dk-real-cache/colima "$home/home/Library/Caches/colima"
  fi
  # no credsStore, no credential helper; Homebrew's docker plugins (compose) found by their folder, as the person's own config does
  local plugins=""; for d in /opt/homebrew/lib/docker/cli-plugins /usr/local/lib/docker/cli-plugins; do [[ -d "$d" ]] && { plugins="$d"; break; }; done
  [[ -f "$home/docker/config.json" ]] || { if [[ -n "$plugins" ]]; then printf '{\n  "auths": {},\n  "cliPluginsExtraDirs": ["%s"]\n}\n' "$plugins"; else printf '{\n  "auths": {}\n}\n'; fi; } > "$home/docker/config.json"
  local ctx kubem
  ctx="$(sed -n 's/.*"currentContext"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p' "$owner/.docker/config.json" 2>/dev/null | head -1)"
  kubem="$(stat -f %m "$owner/.kube/config" 2>/dev/null || echo none)"
  [[ -f "$home/owner.record" ]] || { echo "docker_context=$ctx"; echo "kube_mtime=$kubem"; echo "owner_home=$owner"; } > "$home/owner.record"   # first call only: seed.sh and the runner source env.sh again
  local uniq_path="" d
  for d in "${bindirs[@]}"; do case ":$uniq_path:" in *":$d:"*) ;; *) uniq_path="$uniq_path:$d" ;; esac; done
  _real_out="export DESK_REAL_ID='$_real_id'
export DESK_REAL_HOME='$home'
export DESK_REAL_PROFILE='$profile'
export DESK_REAL_OWNER_HOME='$owner'
export HOME='$home/home'
export COLIMA_HOME='$home/colima'
export LIMA_HOME='$home/colima/_lima'
export DOCKER_CONFIG='$home/docker'
export KUBECONFIG='$home/kube/config'
export DESK_REAL_DOCKER_HOST='unix://$home/colima/$profile/docker.sock'
unset DOCKER_HOST
export COLIMA_PATH='${found[0]}'
export DESK_NO_DEFAULT_COLIMA=1
export DESK_SETTINGS_SUITE='$home/settings/desk'
export DESK_REAL_START_ARGS='--activate=false --cpus 2 --memory 2 --disk 10 --runtime docker$([[ "$_real_scenario" == k8s-on || "$_real_scenario" == kubernetes ]] && echo " --kubernetes")'
export PATH='${uniq_path#:}':\"\$PATH\""
  printf '%s\n' "$_real_out" > "$home/exports.sh"   # down.sh reads this from a fresh shell
}
if _real_main; then
  if (return 0 2>/dev/null); then eval "$_real_out"; else echo "$_real_out"; fi
  _real_rc=0
else
  _real_rc=$?
fi
unset -f _real_main _real_refuse
unset _real_id _real_scenario _real_out
if [[ $_real_rc -ne 0 ]]; then _rc=$_real_rc; unset _real_rc; return "$_rc" 2>/dev/null || exit "$_rc"; fi
unset _real_rc
