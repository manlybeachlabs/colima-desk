#!/bin/bash
# Prepares a build node for the real-Colima runs (plan phase M4r only; development uses the fakes).
# Installs with Homebrew: colima, docker, docker-compose, docker-buildx, kubernetes-cli. Starts nothing, creates no machine.
#   Scripts/prep-node.sh --dry-run   # print what it would do
#   Scripts/prep-node.sh             # do it
set -euo pipefail
DRY=0
for argument in "$@"; do
  case "$argument" in
    --dry-run) DRY=1 ;;
    *) echo "usage: Scripts/prep-node.sh [--dry-run]" >&2; exit 2 ;;
  esac
done
FORMULAE=(colima docker docker-compose docker-buildx kubernetes-cli)
run() { if [[ $DRY -eq 1 ]]; then echo "would run: $*"; else echo "+ $*"; "$@"; fi; }
if ! command -v brew >/dev/null 2>&1; then echo "Homebrew is not installed: install it from https://brew.sh first" >&2; exit 1; fi
for formula in "${FORMULAE[@]}"; do
  if brew list --formula "$formula" >/dev/null 2>&1; then echo "ok: $formula already installed"; else run brew install "$formula"; fi
done
# docker compose and buildx as CLI plugins (Homebrew prints these steps; they are idempotent).
run mkdir -p "$HOME/.docker/cli-plugins"
for plugin in docker-compose docker-buildx; do
  prefix="$(brew --prefix "$plugin" 2>/dev/null || echo "/opt/homebrew/opt/$plugin")"
  run ln -sfn "$prefix/bin/$plugin" "$HOME/.docker/cli-plugins/$plugin"
done
echo "prep-node: done$([[ $DRY -eq 1 ]] && echo ' (dry run, nothing changed)')"
