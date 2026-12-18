#!/bin/bash
# Builds the Linux packages of Colima Desk from one release build: .deb (cargo-deb), .rpm (cargo-generate-rpm) and the AppImage
# (Velopack's `vpk pack`, which is the AppImage that updates itself), plus checksums, in dist/linux/. Spec: docs/spec-linux-platform.md. Facts and tools: docs/release-linux.md.
#   Scripts/package-linux.sh                       # build the release binary, then all three packages, version from VERSION
#   Scripts/package-linux.sh --version 0.3.0-beta.1
#   Scripts/package-linux.sh --binary path/to/colima_desk   # package a binary that is already built (no cargo build; it shows the version
#                                                            # it was built with: build it with COLIMA_DESK_VERSION=<the same version>)
#   Scripts/package-linux.sh --only deb,rpm        # a subset of: deb rpm appimage
#   Scripts/package-linux.sh --out DIR             # default dist/linux
#   Scripts/package-linux.sh --channel beta        # the update channel of the feeds (default stable)
#   Scripts/package-linux.sh --notes "text"        # the release notes of the .deb/.rpm update list (default: "Colima Desk <version>")
#   Scripts/package-linux.sh --test-version        # this is a test build: a pre-release version (0.3.1-test.1) is allowed on the stable channel.
#                                                  # Without it a version with a "-" part is refused on stable (Scripts/check-release-version.sh)
# Also written: linux-packages.<channel>.json (the .deb/.rpm update list, unsigned: Scripts/sign-feed.py signs it) and velopack/ (the
# AppImage's Velopack feed releases.linux-<channel>.json and its packages; VPK_PACK_ID overrides the pack id, for tests).
# The AppImage is made by vpk (needs `vpk` on PATH, the version of the velopack crate): it carries UpdateNix and sq.version, so it updates
# itself. It is published as Colima-Desk-<version>-Linux-x86_64.AppImage; there is no second, plain AppImage (one that cannot update).
# Environment: CARGO_TARGET_DIR (where the build goes).
# Nothing here installs anything on this machine or touches the owner's desktop: it only writes under --out and a temporary stage folder.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"
export PATH="$HOME/.cargo/bin:$PATH"
APP_ID="cx.castle.colima-desk"
VERSION="$(tr -d '[:space:]' < VERSION)"
OUT="$ROOT/dist/linux"
CHANNEL="stable"
NOTES=""
TEST_BUILD=0
BINARY=""
ONLY="deb,rpm,appimage"
die() { echo "package-linux: $*" >&2; exit 1; }
while [[ $# -gt 0 ]]; do
  case "$1" in
    --version) VERSION="${2:?--version needs a value}"; shift 2 ;;
    --binary) BINARY="${2:?--binary needs a path}"; shift 2 ;;
    --only) ONLY="${2:?--only needs deb,rpm,appimage}"; shift 2 ;;
    --out) OUT="${2:?--out needs a folder}"; shift 2 ;;
    --channel) CHANNEL="${2:?--channel needs stable or beta}"; shift 2 ;;
    --notes) NOTES="${2:?--notes needs a text}"; shift 2 ;;
    --test-version) TEST_BUILD=1; shift ;;
    *) die "usage: Scripts/package-linux.sh [--version X] [--binary PATH] [--only deb,rpm,appimage] [--out DIR] [--channel stable|beta] [--notes TEXT] [--test-version]" ;;
  esac
done
[[ "$(uname -s)" == "Linux" ]] || die "this script runs on Linux"
[[ "$VERSION" =~ ^[0-9]+\.[0-9]+\.[0-9]+(-[0-9A-Za-z.]+)?$ ]] || die "the version is not semver (1.2.3 or 1.2.3-beta.1): $VERSION"
[[ "$CHANNEL" == stable || "$CHANNEL" == beta ]] || die "--channel is stable or beta, not $CHANNEL"
# A pre-release is never published on the stable channel unless it is marked a test build (updates-S10).
"$ROOT/Scripts/check-release-version.sh" "$VERSION" "$CHANNEL" "$TEST_BUILD" || die "refusing version $VERSION on channel $CHANNEL"
mkdir -p "$OUT" && OUT="$(cd "$OUT" && pwd)"   # absolute: cargo deb and generate-rpm run in another folder
[[ -n "$NOTES" ]] || NOTES="Colima Desk $VERSION"
want() { [[ ",$ONLY," == *",$1,"* ]]; }
for part in ${ONLY//,/ }; do [[ "$part" == deb || "$part" == rpm || "$part" == appimage ]] || die "--only knows deb, rpm and appimage, not $part"; done
# The window's app id (WM_CLASS, Wayland app_id) in code is the desktop file's StartupWMClass: the dock joins them to the icon and the name.
packaging/test/check-app-id.sh || die "the app id in code and the desktop file differ"
want deb && { command -v cargo-deb >/dev/null || die "cargo-deb is missing: cargo install --locked cargo-deb"; }
want rpm && { command -v cargo-generate-rpm >/dev/null || die "cargo-generate-rpm is missing: cargo install --locked cargo-generate-rpm"; }
want appimage && { command -v vpk >/dev/null || die "vpk is missing: dotnet tool install -g vpk --version <the velopack crate's version in Cargo.lock> (it makes the AppImage that updates itself)"; }
command -v desktop-file-validate >/dev/null || die "desktop-file-validate is missing (package desktop-file-utils)"
command -v appstreamcli >/dev/null || die "appstreamcli is missing (package appstream)"

# --- the packaged versions --------------------------------------------------------------------------------------------------------------
# deb: a pre-release sorts before the release with "~". rpm: Version has no "-", so a pre-release goes into Release as 0.<pre>.
DEB_VERSION="${VERSION/-/\~}"
RPM_VERSION="${VERSION%%-*}"
if [[ "$VERSION" == *-* ]]; then RPM_RELEASE="0.${VERSION#*-}"; else RPM_RELEASE="1"; fi
RPM_RELEASE="${RPM_RELEASE//-/.}"
DATE="$(date -u +%Y-%m-%d)"

# --- the release build --------------------------------------------------------------------------------------------------------------------
if [[ -z "$BINARY" ]]; then
  echo "== cargo build --release -p colima_desk"
  # The binary says the version it is packaged as (About, Settings, the updater): desk_ui reads COLIMA_DESK_VERSION when it is built.
  # About shows the build (the commit) beside the version (R07 old-3).
  COLIMA_DESK_BUILD="${COLIMA_DESK_BUILD:-$(git rev-parse --short HEAD 2>/dev/null || echo unknown)}" \
    COLIMA_DESK_VERSION="$VERSION" nice -n 10 cargo build --release -p colima_desk -j "${JOBS:-4}"
  TARGET="${CARGO_TARGET_DIR:-$ROOT/target}"
  BINARY="$TARGET/release/colima_desk"
fi
[[ -x "$BINARY" ]] || die "the binary is not found: $BINARY"
[[ "$(file -b "$BINARY")" == ELF* ]] || die "not a Linux binary: $BINARY"

# --- the stage: one tree (usr/bin, usr/share) that the three packages carry ---------------------------------------------------------
STAGE="$(mktemp -d "${TMPDIR:-/tmp}/colima-desk-package.XXXXXX")"
trap 'rm -rf "$STAGE"' EXIT
R="$STAGE/pkg/root"
mkdir -p "$STAGE/pkg/src" "$R/usr/bin" "$R/usr/share/applications" "$R/usr/share/metainfo" "$R/usr/share/icons" \
  "$R/usr/share/doc/colima-desk" "$R/usr/share/licenses/colima-desk"
install -m 755 "$BINARY" "$R/usr/bin/colima-desk"
strip --strip-unneeded "$R/usr/bin/colima-desk" 2>/dev/null || echo "(strip is not installed: the binary keeps its symbols)"
install -m 644 "packaging/$APP_ID.desktop" "$R/usr/share/applications/$APP_ID.desktop"
sed -e "s/@VERSION@/$VERSION/" -e "s/@DATE@/$DATE/" "packaging/$APP_ID.metainfo.xml" > "$R/usr/share/metainfo/$APP_ID.metainfo.xml"
cp -R packaging/icons/hicolor "$R/usr/share/icons/hicolor"
install -m 644 LICENSE "$R/usr/share/licenses/colima-desk/LICENSE"
# The licences of everything the binary carries (crates, fonts, icons): Scripts/notices.py, checked current by the gate.
python3 Scripts/notices.py --check >/dev/null || die "THIRD-PARTY-NOTICES.md is out of date: run python3 Scripts/notices.py"
install -m 644 THIRD-PARTY-NOTICES.md "$R/usr/share/doc/colima-desk/THIRD-PARTY-NOTICES.md"
{
  echo "Format: https://www.debian.org/doc/packaging-manuals/copyright-format/1.0/"
  echo "Upstream-Name: colima-desk"
  echo "Source: https://github.com/manlybeachlabs/colima-desk"
  echo "License: MIT"
  echo
  echo "License: MIT"
  sed 's/^/ /; s/^ $/ ./' LICENSE
  echo
  echo "Comment: the third-party software in the binary (Rust crates, the Inter and JetBrains Mono fonts, Lucide icons) and their"
  echo " licence texts are listed in /usr/share/doc/colima-desk/THIRD-PARTY-NOTICES.md."
} > "$R/usr/share/doc/colima-desk/copyright"
# The mark that makes a .deb or .rpm copy update itself through its package manager (desk_update::system_package): the text is the kind.
# One folder per kind, outside root/, so the AppImage (which carries root/usr) has no such file and updates through Velopack instead.
mkdir -p "$STAGE/pkg/kind-deb" "$STAGE/pkg/kind-rpm"
echo deb > "$STAGE/pkg/kind-deb/install-kind"
echo rpm > "$STAGE/pkg/kind-rpm/install-kind"
sed -e "s/@VERSION@/$VERSION/" -e "s/@RPM_RELEASE@/$RPM_RELEASE/" packaging/pkg/Cargo.toml > "$STAGE/pkg/Cargo.toml"
: > "$STAGE/pkg/src/lib.rs"

echo "== validate the desktop file and the metainfo"
desktop-file-validate "$R/usr/share/applications/$APP_ID.desktop"
# AppStream before 1.0 (Ubuntu 22.04, the release builder) does not know tags of the 1.0 format (<developer>): there it only reports.
AS_VERSION="$(appstreamcli --version 2>/dev/null | grep -oE '[0-9]+\.[0-9]+(\.[0-9]+)?' | head -1)"
if [[ "${AS_VERSION%%.*}" -ge 1 ]]; then
  appstreamcli validate --no-net "$R/usr/share/metainfo/$APP_ID.metainfo.xml"
else
  appstreamcli validate --no-net "$R/usr/share/metainfo/$APP_ID.metainfo.xml" || echo "note: AppStream $AS_VERSION is older than 1.0; its findings above are reported, not fatal"
fi

mkdir -p "$OUT"
rm -f "$OUT"/Colima-Desk-*.deb "$OUT"/Colima-Desk-*.rpm "$OUT"/Colima-Desk-*.AppImage "$OUT"/SHA256SUMS "$OUT"/*.sha256 "$OUT"/linux-packages.*.json "$OUT"/linux-packages.*.json.sig
rm -rf "$OUT/velopack"

if want deb; then
  echo "== .deb (cargo-deb)"
  # --no-build: the binary is already built (and stripped in the stage). $auto reads the binary's shared libraries (ldd) for Depends.
  ( cd "$STAGE/pkg" && cargo deb --no-build --no-strip --deb-version "$DEB_VERSION" --output "$OUT/Colima-Desk-${VERSION}-Ubuntu-Debian-x86_64.deb" )
fi
if want rpm; then
  echo "== .rpm (cargo-generate-rpm)"
  ( cd "$STAGE/pkg" && cargo generate-rpm --set-metadata "version = \"$RPM_VERSION\"" -o "$OUT/Colima-Desk-${VERSION}-Fedora-x86_64.rpm" )
fi
if want appimage; then
  echo "== AppImage (vpk pack: the AppImage that updates itself, channel linux-$CHANNEL)"
  # The same stage folder as the packages above: the program, the icon. vpk adds UpdateNix (Velopack's updater) and sq.version, so the
  # AppImage can update itself; its start hook is the first thing main calls (updates-S31).
  APPDIR="$STAGE/AppDir"
  mkdir -p "$APPDIR/usr/bin"
  cp "$R/usr/bin/colima-desk" "$APPDIR/usr/bin/colima-desk"
  cp "$R/usr/share/icons/hicolor/256x256/apps/$APP_ID.png" "$APPDIR/$APP_ID.png"
  # --channel linux-<channel>: the app reads releases.linux-<channel>.json (desk_update::feed::Channel::feed_file). The Mac build publishes
  # osx-<channel>, so both feeds sit in one GitHub release without colliding.
  NOTES_FILE="$STAGE/release-notes.md"; printf '%s\n' "$NOTES" > "$NOTES_FILE"
  vpk pack --packId "${VPK_PACK_ID:-$APP_ID}" --packVersion "$VERSION" --packDir "$APPDIR/usr/bin" --mainExe colima-desk --icon "$APPDIR/$APP_ID.png" \
    --channel "linux-$CHANNEL" --releaseNotes "$NOTES_FILE" --outputDir "$OUT/velopack"
  # vpk's portable AppImage is the one that is published, under the name of the release assets. It stays out of velopack/ (that folder is
  # the feed and its packages).
  VPK_APPIMAGES=("$OUT"/velopack/*.AppImage)
  [[ ${#VPK_APPIMAGES[@]} == 1 && -f "${VPK_APPIMAGES[0]}" ]] || die "vpk made no single AppImage in $OUT/velopack"
  mv "${VPK_APPIMAGES[0]}" "$OUT/Colima-Desk-${VERSION}-Linux-x86_64.AppImage"
  chmod 755 "$OUT/Colima-Desk-${VERSION}-Linux-x86_64.AppImage"
  # It must be the one that updates itself: its filesystem carries UpdateNix and sq.version.
  CHECK="$(mktemp -d "$STAGE/appimage-check.XXXXXX")"
  ( cd "$CHECK" && "$OUT/Colima-Desk-${VERSION}-Linux-x86_64.AppImage" --appimage-extract 'usr/bin/*' >/dev/null 2>&1 )
  [[ -x "$CHECK/squashfs-root/usr/bin/UpdateNix" && -f "$CHECK/squashfs-root/usr/bin/sq.version" ]] || die "the AppImage has no UpdateNix and sq.version: it would not update itself"
fi

# The update list of the .deb and .rpm copies (D-058, updates-S25): the version, the notes, and each package with its size and SHA-256.
# Unsigned here; the release job signs it with Scripts/sign-feed.py (linux-packages.<channel>.json.sig).
if want deb || want rpm; then
  DEB_FILE=""; RPM_FILE=""
  want deb && DEB_FILE="Colima-Desk-${VERSION}-Ubuntu-Debian-x86_64.deb"
  want rpm && RPM_FILE="Colima-Desk-${VERSION}-Fedora-x86_64.rpm"
  python3 -I - "$OUT" "$CHANNEL" "$VERSION" "$NOTES" "$DEB_FILE" "$RPM_FILE" <<'PY'
import hashlib, json, os, sys
out, channel, version, notes, deb, rpm = sys.argv[1:7]
def entry(name):
    path = os.path.join(out, name)
    digest = hashlib.sha256(open(path, "rb").read()).hexdigest()
    return {"file": name, "size": os.path.getsize(path), "sha256": digest}
doc = {"version": version, "notes": notes}
if deb:
    doc["deb"] = entry(deb)
if rpm:
    doc["rpm"] = entry(rpm)
with open(os.path.join(out, f"linux-packages.{channel}.json"), "w") as f:
    json.dump(doc, f, indent=2)
    f.write("\n")
PY
  echo "== linux-packages.$CHANNEL.json (unsigned; Scripts/sign-feed.py signs it)"
fi

( cd "$OUT" && for f in Colima-Desk-*.deb Colima-Desk-*.rpm Colima-Desk-*.AppImage; do [[ -f "$f" ]] && sha256sum "$f" > "$f.sha256"; done; cat ./*.sha256 > SHA256SUMS )
echo "== done: $OUT"
ls -l "$OUT"
