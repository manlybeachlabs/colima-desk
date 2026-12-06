#!/bin/bash
# Shared by Scripts/real/down.sh and seed.sh --reset (sourced, never run).
# real_remove_profiles <home> <own profile> <colima path> [--others-only]: stops and deletes the private profile, then every other profile that has a
# folder INSIDE <home>/colima (a machine a flow made through the app; such a folder can only be this run's own), `default` included: the app makes
# `default` in the private home (D-037) and that one is this run's too. Only for a home under /tmp/dk-real-; HOME, COLIMA_HOME and LIMA_HOME all
# private on every call, so a `default` here is never the owner's.
real_remove_profiles() {
  local home="$1" profile="$2" colima="$3" mode="${4:-}" dir name names=()
  case "$home" in /tmp/dk-real-?*) ;; *) echo "REFUSED: home $home is not under /tmp/dk-real-" >&2; return 1 ;; esac
  [[ "$mode" == --others-only ]] || names+=("$profile")
  for dir in "$home"/colima/*/; do
    [[ -d "$dir" ]] || continue
    name="$(basename "$dir")"
    case "$name" in _*|"$profile") continue ;; esac
    [[ "$name" =~ ^[a-zA-Z0-9._-]+$ ]] && names+=("$name")
  done
  for name in ${names[@]+"${names[@]}"}; do
    [[ "$name" != "$profile" ]] && echo "also removing $name: its folder is inside $home/colima (made by a flow)"
    HOME="$home/home" COLIMA_HOME="$home/colima" LIMA_HOME="$home/colima/_lima" "$colima" stop --profile "$name" --force > /dev/null 2>&1 || true
    HOME="$home/home" COLIMA_HOME="$home/colima" LIMA_HOME="$home/colima/_lima" "$colima" delete --profile "$name" --force > /dev/null 2>&1 || true
  done
  return 0
}
