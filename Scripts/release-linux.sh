#!/bin/bash
# Builds the Linux release packages on THIS machine, in one throw-away Ubuntu 22.04 container (older glibc, so the packages install on
# Ubuntu 22.04+, Debian 12+, Fedora 38+), then installs each one in throw-away containers of other distributions (D-058: CI and releases
# run locally; there is no GitHub Actions). Facts: docs/release-linux.md, docs/development.md.
#   Scripts/release-linux.sh [--version X] [--out DIR] [--skip-tests] [--no-vpk]
#     --version X     the version the packages carry (default: VERSION; a pre-release such as 0.3.1-local.1 is fine)
#     --out DIR       where dist/linux/* is copied (default dist/release/<version>/linux)
#     --skip-tests    build only; do not install the packages in containers
#     --no-vpk        do not install .NET and vpk: no Velopack feed for the AppImage
# From a clean checkout: it refuses a dirty tree (uncommitted or untracked files), and builds exactly the committed files of HEAD.
# Needs: docker (public images ubuntu:22.04, ubuntu:24.04, fedora:42, fedora:latest are pulled), git, network, ~10 GB of disk.
# Docker: only `docker run --rm` containers and three named volumes, all labelled colima-desk-release=1:
#   colima-desk-release-cargo (CARGO_HOME: registry, cargo-deb, cargo-generate-rpm), colima-desk-release-target (a synced copy of the
#   source and the build output), colima-desk-release-tools (rustup, appimagetool, .NET, vpk, apt downloads). They make the second run incremental.
#   Nothing else on this machine's Docker is stopped, removed or touched. `docker volume rm` of the three resets the cache.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
LABEL="colima-desk-release=1"
VOL_CARGO="colima-desk-release-cargo"
VOL_TARGET="colima-desk-release-target"
VOL_TOOLS="colima-desk-release-tools"
BUILD_IMAGE="ubuntu:22.04"
APPIMAGETOOL_VERSION="1.9.1"
APPIMAGETOOL_SHA256="ed4ce84f0d9caff66f50bcca6ff6f35aae54ce8135408b3fa33abfc3cb384eb0"
MAX_GLIBC="2.35"   # Ubuntu 22.04
# The install tests: deb image + rpm image (the AppImage runs on the deb image too).
TEST_PAIRS=("ubuntu:22.04 fedora:42" "ubuntu:24.04 fedora:latest")
die() { echo "release-linux: $*" >&2; exit 1; }

VERSION="$(tr -d '[:space:]' < VERSION)"
OUT=""
SKIP_TESTS=0
VPK=1
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a value}"; shift 2 ;;
    --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
    --skip-tests) SKIP_TESTS=1; shift ;;
    --no-vpk) VPK=0; shift ;;
    *) die "usage: Scripts/release-linux.sh [--version X] [--out DIR] [--skip-tests] [--no-vpk]" ;;
  esac
done
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || die "the version is not semver (1.2.3 or 1.2.3-beta.1): $VERSION"
[[ "$(uname -s)" == "Linux" ]] || die "this script runs on Linux"
command -v docker >/dev/null || die "docker is not installed"
docker info >/dev/null 2>&1 || die "docker does not answer (is the daemon running and are you in the docker group?)"
command -v git >/dev/null || die "git is not installed"
[[ -z "$(git status --porcelain)" ]] || { git status --short >&2; die "the working tree is not clean: commit or remove the changes above (a release is built from a commit)"; }
COMMIT="$(git rev-parse --short HEAD)"
[[ -n "$OUT" ]] || OUT="dist/release/$VERSION/linux"
mkdir -p "$OUT"; OUT="$(cd "$OUT" && pwd)"
if [[ -n "$(ls -A "$OUT")" && ! -f "$OUT/SHA256SUMS" ]]; then die "$OUT is not empty and is not an earlier release output (no SHA256SUMS): use an empty folder"; fi
find "$OUT" -mindepth 1 -delete

CTL="$(mktemp -d "${TMPDIR:-/tmp}/colima-desk-release.XXXXXX")"
trap 'rm -rf "$CTL"' EXIT
git ls-files -z > "$CTL/files"
VPK_VERSION="$(awk '/^name = "velopack"$/ {getline; gsub(/version = |"/, ""); print; exit}' Cargo.lock)"
TOOLCHAIN="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' rust-toolchain.toml)"
[[ -n "$TOOLCHAIN" ]] || die "rust-toolchain.toml has no channel"
[[ $VPK == 0 || -n "$VPK_VERSION" ]] || die "no velopack crate in Cargo.lock"

for v in "$VOL_CARGO" "$VOL_TARGET" "$VOL_TOOLS"; do docker volume create --label "$LABEL" "$v" >/dev/null; done
echo "== release-linux $VERSION from commit $COMMIT in $BUILD_IMAGE (toolchain $TOOLCHAIN) -> $OUT"

# --- what runs INSIDE the container ----------------------------------------------------------------------------------------------------
cat > "$CTL/build.sh" <<'INNER'
#!/bin/bash
set -euo pipefail
export DEBIAN_FRONTEND=noninteractive
export CARGO_HOME=/cargo RUSTUP_HOME=/tools/rustup CARGO_TARGET_DIR=/work/target
export PATH="/cargo/bin:/tools/bin:/tools/dotnet:/tools/vpk:$PATH"
export DOTNET_ROOT=/tools/dotnet DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_SYSTEM_GLOBALIZATION_INVARIANT=1
t0=$SECONDS
stamp() { echo "[$((SECONDS - t0))s] == $*"; }

stamp "apt packages (downloads are cached in the tools volume)"
rm -f /etc/apt/apt.conf.d/docker-clean   # it deletes downloaded packages after each install
mkdir -p /tools/apt/archives/partial /tools/apt/lists/partial
APT=(-o Dir::Cache::archives=/tools/apt/archives -o Dir::State::lists=/tools/apt/lists -o APT::Install-Recommends=false -qq)
if [[ -z "$(find /tools/apt/lists -maxdepth 1 -name '*Packages*' -mtime -1 2>/dev/null | head -1)" ]]; then apt-get "${APT[@]}" update; fi
apt-get "${APT[@]}" install -y --no-install-recommends \
  build-essential ca-certificates curl rsync file git python3 binutils xz-utils dpkg-dev squashfs-tools \
  libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libvulkan-dev pkg-config \
  clang mold desktop-file-utils appstream rpm >/dev/null
# The build script of yeslogic-fontconfig-sys says rerun-if-changed=/usr/lib/x86_64-linux-gnu, and cargo then looks at the newest file in
# that folder: a fresh container's apt install leaves new files there, so every run would rebuild fontconfig, GPUI and the app (4 minutes).
# The packages are the same each time, so the recent ones get one fixed old time.
find /usr/lib/x86_64-linux-gnu -newermt 2020-01-02 -exec touch -h -d 2020-01-01 {} + 2>/dev/null || true

stamp "source: the committed files of the checkout, synced into /work/src (unchanged files keep their time, so cargo rebuilds only what changed)"
mkdir -p /work/src /work/target /tools/bin
rsync -a --checksum --from0 --files-from=/ctl/files /src/ /work/src/
( cd /work/src
  comm -23 <(find . -path ./.git -prune -o \( -type f -o -type l \) -print0 | tr '\0' '\n' | sed 's|^\./||' | sort) <(tr '\0' '\n' < /ctl/files | sort) \
    | while IFS= read -r stale; do rm -f -- "$stale"; done
  # Scripts/notices.py asks `git ls-files` which sources there are: an index with exactly the committed files (no commit is needed).
  [[ -d .git ]] || git init -q
  git read-tree --empty && git update-index --add -z --stdin < /ctl/files )

stamp "rustup and the toolchain of rust-toolchain.toml ($TOOLCHAIN)"
if [[ ! -x /cargo/bin/rustup ]]; then
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain none --no-modify-path >/dev/null
fi
( cd /work/src
  rustup set profile minimal >/dev/null
  rustup toolchain install "$TOOLCHAIN" --profile minimal -c rustfmt -c clippy --no-self-update 2>&1 | tail -2
  rustc --version; cargo --version )

stamp "cargo-deb, cargo-generate-rpm"
for tool in cargo-deb cargo-generate-rpm; do
  command -v "$tool" >/dev/null || CARGO_TARGET_DIR=/tmp/install-target nice -n 10 cargo install --locked "$tool" -j "${JOBS:-4}"
done

stamp "appimagetool $APPIMAGETOOL_VERSION (pinned, sha256 checked)"
if [[ ! -x /tools/bin/appimagetool ]] || ! echo "$APPIMAGETOOL_SHA256  /tools/bin/appimagetool" | sha256sum -c --status; then
  curl -fsSL -o /tools/bin/appimagetool "https://github.com/AppImage/appimagetool/releases/download/$APPIMAGETOOL_VERSION/appimagetool-x86_64.AppImage"
  echo "$APPIMAGETOOL_SHA256  /tools/bin/appimagetool" | sha256sum -c --status || { echo "appimagetool: the sha256 does not match the pinned one" >&2; exit 1; }
  chmod +x /tools/bin/appimagetool
fi
export APPIMAGETOOL=/tools/bin/appimagetool

if [[ "$VPK" == 1 ]]; then
  stamp "Velopack: .NET 8 SDK and vpk $VPK_VERSION (the version of the velopack crate in Cargo.lock)"
  if [[ ! -x /tools/dotnet/dotnet ]]; then
    curl -fsSL -o /tmp/dotnet-install.sh https://dot.net/v1/dotnet-install.sh
    bash /tmp/dotnet-install.sh --channel 8.0 --install-dir /tools/dotnet --no-path >/dev/null
  fi
  if [[ "$(/tools/vpk/vpk --skip-updates --help 2>&1 | sed -n 's/^  Velopack CLI \([^ ]*\) .*/\1/p' | head -1)" != "$VPK_VERSION" ]]; then
    rm -rf /tools/vpk
    dotnet tool install --tool-path /tools/vpk vpk --version "$VPK_VERSION" >/dev/null
  fi
  vpk --skip-updates --help 2>&1 | sed -n 's/^  Velopack CLI \(.*\)/vpk \1/p' | head -1
fi

stamp "build the packages: Scripts/package-linux.sh --version $VERSION"
cd /work/src
# Scripts/notices.py --check reads the licence files of the crates of all four shipped targets (Linux and macOS): fetch them all.
cargo fetch --locked 2>&1 | tail -1
rm -rf /work/dist
export COLIMA_DESK_BUILD="$COMMIT"
Scripts/package-linux.sh --version "$VERSION" --out /work/dist
cargo_secs=$((SECONDS - t0))

stamp "glibc of the binary inside the .deb (must be at most $MAX_GLIBC)"
chk="$(mktemp -d)"
dpkg-deb -x /work/dist/colima-desk_*.deb "$chk"
need="$(objdump -T "$chk/usr/bin/colima-desk" | grep -o 'GLIBC_[0-9][0-9.]*' | sed 's/GLIBC_//' | sort -uV | tail -1)"
echo "GLIBC MAX NEEDED: $need (limit $MAX_GLIBC)"
[[ "$(printf '%s\n%s\n' "$need" "$MAX_GLIBC" | sort -V | tail -1)" == "$MAX_GLIBC" ]] || { echo "the binary needs glibc $need, newer than $MAX_GLIBC: it would not run on Ubuntu 22.04" >&2; exit 1; }
rm -rf "$chk"

stamp "copy dist/linux to the output folder"
cp -a /work/dist/. /out/
chown -R "$HOST_UID:$HOST_GID" /out
echo "BUILD DONE in $((SECONDS - t0))s"
INNER

SECONDS=0
docker run --rm --label "$LABEL" \
  -v "$ROOT:/src:ro" -v "$CTL:/ctl:ro" -v "$OUT:/out" \
  -v "$VOL_CARGO:/cargo" -v "$VOL_TARGET:/work" -v "$VOL_TOOLS:/tools" \
  -e "VERSION=$VERSION" -e "COMMIT=$COMMIT" -e "TOOLCHAIN=$TOOLCHAIN" -e "VPK=$VPK" -e "VPK_VERSION=$VPK_VERSION" \
  -e "APPIMAGETOOL_VERSION=$APPIMAGETOOL_VERSION" -e "APPIMAGETOOL_SHA256=$APPIMAGETOOL_SHA256" -e "MAX_GLIBC=$MAX_GLIBC" \
  -e "JOBS=${JOBS:-4}" -e "HOST_UID=$(id -u)" -e "HOST_GID=$(id -g)" \
  "$BUILD_IMAGE" bash /ctl/build.sh | tee "$CTL/build.log" || die "the build in the container failed (see the output above)"
BUILD_SECS=$SECONDS
GLIBC_LINE="$(grep '^GLIBC MAX NEEDED' "$CTL/build.log" | tail -1)"
[[ -f "$OUT/SHA256SUMS" ]] || die "the build made no SHA256SUMS in $OUT"

# --- the install tests ------------------------------------------------------------------------------------------------------------------
TEST_LINES=()
TEST_FAIL=0
TEST_SECS=0
if [[ $SKIP_TESTS == 0 ]]; then
  SECONDS=0
  PT_ROOT="${OUT%/}.package-test"
  rm -rf "$PT_ROOT"; mkdir -p "$PT_ROOT"
  for pair in "${TEST_PAIRS[@]}"; do
    read -r deb_image rpm_image <<<"$pair"
    name="${deb_image//[:\/]/-}+${rpm_image//[:\/]/-}"
    echo "== install tests: .deb and AppImage on $deb_image, .rpm on $rpm_image"
    log="$PT_ROOT/$name.log"
    DEB_IMAGE="$deb_image" RPM_IMAGE="$rpm_image" APPIMAGE_IMAGE="$deb_image" \
      packaging/test/run.sh "$OUT" "$PT_ROOT/$name" 2>&1 | tee "$log" || true
    while IFS= read -r line; do TEST_LINES+=("$line"); done < <(grep '^RESULT ' "$log" || true)
    grep -q '^PACKAGE TESTS OK' "$log" || TEST_FAIL=1
  done
  TEST_SECS=$SECONDS
fi

# --- the summary ------------------------------------------------------------------------------------------------------------------------
echo
echo "================ release-linux summary ================"
echo "version $VERSION, commit $COMMIT, built in $BUILD_IMAGE (build $((BUILD_SECS / 60))m$((BUILD_SECS % 60))s)"
echo "$GLIBC_LINE"
ls -l "$OUT" | sed 's/^/  /'
if [[ $SKIP_TESTS == 1 ]]; then
  echo "install tests: skipped (--skip-tests)"
else
  for line in "${TEST_LINES[@]}"; do echo "  $line"; done
  echo "install tests: $([[ $TEST_FAIL == 0 ]] && echo PASS || echo FAIL) ($((TEST_SECS / 60))m$((TEST_SECS % 60))s; pictures and logs in ${OUT%/}.package-test)"
fi
[[ $TEST_FAIL == 0 ]] || { echo "RELEASE LINUX FAILED"; exit 1; }
echo "RELEASE LINUX OK: $OUT"
