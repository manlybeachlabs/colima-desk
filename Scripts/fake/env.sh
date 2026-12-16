#!/bin/bash
# Private fake environment: fake `colima`, `kubectl` and Docker Engine, all under /tmp/dk-<id>.
#   source Scripts/fake/env.sh <id> [scenario]      # sets PATH and the variables in this shell
#   eval "$(Scripts/fake/env.sh <id> [scenario])"   # same, from a script
# Tools: the Rust fakes of crates/desk_fakes; see FAKE_BIN_DIR below.
# Scenarios: empty no-colima all-stopped busy-20 compose-3 k8s-on error two-running busy-200 (default busy-20): the names and counts of DeskFakes' worlds
# (busy-20: `default` running with 20 containers, 12 images, 6 volumes, 4 networks; `work` stopped).
# Env: FAKE_COLIMA_ENGINE_SCENARIO=<scenario> (the engines of the machines run another scenario than Colima: busy-20 with `error` gives machines that list and an engine that answers 500), FAKE_COLIMA_SPEED=fast|real (default fast), FAKE_COLIMA_FAIL=<command>:<message> (with FAKE_COLIMA_FAIL_STEP=download|vm|docker: the start fails at that step and leaves a half-made profile), FAKE_COLIMA_FIRST_CREATE=<seconds> (real speed: a profile's first create downloads the image for this long, default 60), FAKE_COLIMA_DOCKER_DELAY=<seconds> (a start lists the machine Running this long before Docker answers), FAKE_COLIMA_LIST_DELAY=<seconds>, FAKE_DOCKER_TICK=<seconds>, FAKE_DOCKER_WARMUP=<seconds> (Docker refuses connections that long after it starts), FAKE_DOCKER_NO_RESPAWN=1 (on the app: a machine's fake dockerd that was killed is not brought back by `colima list`, so Docker stays not answering in a running machine), FAKE_DOCKER_BULK=<n> (n extra volumes and 3n/8 extra networks, for the long-list smoke).
# Migrate from Docker Desktop (D-042): FAKE_DOCKER_DESKTOP=1 (on the app or colima) makes fake-colima run a second fake dockerd (the busy-20 world's default engine; start the app on a world whose machine has less, such as compose-3, or there is nothing to copy and no card) under <folder>/desktop with a desktop-linux context in this DOCKER_CONFIG; =stopped writes the context only (Docker Desktop not running); FAKE_DOCKER_DESKTOP_FAIL=<name> makes that image, volume or container unreadable there. The real Docker Desktop is never used.
# DESK_FAKE_HUB=canned|offline (default canned): the pull sheet's and `cdesk images search|tags` Docker Hub answers come from a small built-in catalogue (offline: the network is down), never the real Hub.
# DESK_COLIMA_CACHE_DIR is the private image cache: fake-colima's first create grows a (sparse) image file there and the app measures the download from it, as from $HOME/Library/Caches/colima/caches on the real tools.
# DESK_FAKE_DOCKER_SOCKET is the default machine's docker.sock (it exists once that machine runs: `colima list` or `colima start` brings it up).
# DESK_SETTINGS_SUITE is a plist PATH inside the private folder (<folder>/settings/desk.plist): UserDefaults writes there, never to ~/Library/Preferences (a named suite leaks an empty plist that cfprefsd rewrites after `defaults delete`). down.sh removes it with the folder.
# Several Docker engines on one computer (first run, owner round 4): FAKE_EXTRA_CONTEXTS=kiri:running,arcbox,orbstack adds those Docker contexts to this DOCKER_CONFIG, as a Mac with OrbStack, Kiri and ArcBox has; the one marked :running has a fake dockerd answering on its socket (<folder>/extra/<name>/docker.sock), the others answer nothing. The contexts appear when fake-colima runs (colima list), like Docker Desktop's.
# Stop the fake daemons and remove the folder with Scripts/fake/down.sh <id>.
_fake_src="${BASH_SOURCE[0]:-$0}"
_fake_root="$(cd "$(dirname "$_fake_src")/../.." && pwd)"
_fake_id="${1:-}"
_fake_scenario="${2:-busy-20}"
if [[ ! "$_fake_id" =~ ^[A-Za-z0-9._-]+$ ]]; then echo "usage: env.sh <id> [scenario]" >&2; return 2 2>/dev/null || exit 2; fi
_fake_dir="/tmp/dk-$_fake_id"
# The fake tools are Rust (crates/desk_fakes, `cargo build -p desk_fakes`). FAKE_BIN_DIR names the folder the tools are in (default: cargo's target/debug).
_fake_bin_default="${CARGO_TARGET_DIR:-$_fake_root/target}/debug"
_fake_bin_src="${FAKE_BIN_DIR:-$_fake_bin_default}"
for _p in fake-colima fake-dockerd fake-kubectl; do
  if [[ ! -x "$_fake_bin_src/$_p" ]]; then
    echo "building $_p (first use)..." >&2
    (cd "$_fake_root" && PATH="$HOME/.cargo/bin:$PATH" nice -n 10 cargo build -p desk_fakes -j 4 >&2) || { echo "build failed" >&2; return 1 2>/dev/null || exit 1; }
  fi
done
mkdir -p "$_fake_dir/settings" "$_fake_dir/colima" "$_fake_dir/docker" "$_fake_dir/kube" "$_fake_dir/bin"
# no-colima: no colima and no docker on PATH and COLIMA_PATH names a missing file, so the app and cdesk find Colima (and the docker command)
# not installed, until the fake brew installs them (first run's Install with Homebrew, D-040: it links them here).
if [[ "$_fake_scenario" == "no-colima" ]]; then rm -f "$_fake_dir/bin/colima" "$_fake_dir/bin/docker"
else ln -sf "$_fake_bin_src/fake-colima" "$_fake_dir/bin/colima"; ln -sf "$_fake_bin_src/fake-colima" "$_fake_dir/bin/docker"; fi
ln -sf "$_fake_bin_src/fake-kubectl" "$_fake_dir/bin/kubectl"
# The engine tools of D-039 (fake-colima answers as each): `limactl info`, `krunkit --version`, `brew install krunkit`.
# FAKE_KRUNKIT=missing (on the app) makes krunkit answer as not installed until the fake brew installs it; FAKE_LIMA_KRUNKIT=0 drops Lima's
# krunkit driver; FAKE_HOST_ARCH=x86_64 and FAKE_HOST_MACOS=13 stand in for the Mac (private runs only); FAKE_BREW_FAIL=1 fails every
# install, FAKE_BREW_FAIL=<formula> only that one; FAKE_BREW_SPEED=real takes a few seconds per formula; FAKE_BREW=missing hides brew.
# DESK_TOOLS_DIR: the app looks for brew, docker, limactl and krunkit only in this bin folder (never a real one on PATH).
for _t in limactl krunkit; do ln -sf "$_fake_bin_src/fake-colima" "$_fake_dir/bin/$_t"; done
if [[ "${FAKE_BREW:-}" == "missing" ]]; then rm -f "$_fake_dir/bin/brew"; else ln -sf "$_fake_bin_src/fake-colima" "$_fake_dir/bin/brew"; fi
rm -f "$_fake_dir/bin/.krunkit-installed"
ln -sf "$_fake_bin_src/fake-dockerd" "$_fake_dir/bin/fake-dockerd"
# The fake ssh (Rust only; tools/fake-ssh/fake-ssh is the bash twin the engine tests use): FAKE_SSH_MODE, FAKE_SSH_SOCKET, FAKE_SSH_ENGINE.
if [[ -x "$_fake_bin_src/fake-ssh" ]]; then ln -sf "$_fake_bin_src/fake-ssh" "$_fake_dir/bin/ssh"; fi
_fake_exports="export COLIMA_HOME='$_fake_dir/colima'
export DOCKER_CONFIG='$_fake_dir/docker'
export DESK_COLIMA_CACHE_DIR='$_fake_dir/cache/colima/caches'
export KUBECONFIG='$_fake_dir/kube/config'
export COLIMA_PATH='$_fake_dir/bin/colima'
export DESK_NO_DEFAULT_COLIMA=1
export DESK_TOOLS_DIR='$_fake_dir/bin'
export DESK_SETTINGS_SUITE='$_fake_dir/settings/desk'
export DESK_FAKE_DOCKER_SOCKET='$_fake_dir/colima/default/docker.sock'
export FAKE_DOCKERD_PATH='$_fake_dir/bin/fake-dockerd'
export FAKE_DOCKER_SCENARIO='$_fake_scenario'
export FAKE_COLIMA_SCENARIO='$_fake_scenario'
export FAKE_KUBE_SCENARIO='$_fake_scenario'
export DESK_FAKE_HUB=\"\${DESK_FAKE_HUB:-canned}\"
export FAKE_COLIMA_SPEED=\"\${FAKE_COLIMA_SPEED:-fast}\"
export PATH='$_fake_dir/bin':\"\$PATH\""
# no-colima with FAKE_EXTRA_CONTEXTS: nothing runs fake-colima, which writes those contexts, so it runs once here (as `colima list` would).
if [[ "$_fake_scenario" == "no-colima" && -n "${FAKE_EXTRA_CONTEXTS:-}" ]]; then
  (eval "$_fake_exports"; "$_fake_bin_src/fake-colima" list >/dev/null 2>&1) || true
fi
if (return 0 2>/dev/null); then eval "$_fake_exports"; else echo "$_fake_exports"; fi
unset _fake_bin_default _fake_src _fake_root _fake_id _fake_scenario _fake_dir _fake_bin_src _p _t _fake_exports
