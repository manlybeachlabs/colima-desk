# Releasing the Linux packages

Spec: [spec-linux-platform.md](spec-linux-platform.md) (`linux-S60` to `linux-S71`). Issues REL-004 and REL-005.

## What a release makes

| file (in `dist/linux/`) | how it is built | how it updates |
|---|---|---|
| `colima-desk_<version>_amd64.deb` | `cargo-deb`, metadata in `packaging/pkg/Cargo.toml` | apt (a package repository comes later) |
| `colima-desk-<version>-<release>.x86_64.rpm` | `cargo-generate-rpm`, same metadata file | dnf or zypper |
| `Colima-Desk-<version>-x86_64.AppImage` | `appimagetool` over an AppDir made from the same stage folder | itself, through Velopack (job `desk_update`) |
| `<file>.sha256`, `SHA256SUMS` | `sha256sum` | |

One stage folder (`usr/bin/colima-desk`, the desktop file, the icons at 16 to 512 pixels, the AppStream metainfo, the licence) feeds all
three, so they cannot differ. The app id is `cx.castle.colima-desk` in the desktop file, the icons, the metainfo and the window class.

## Build them

```bash
Scripts/package-linux.sh                    # builds the release binary, then the three packages, version from VERSION
Scripts/package-linux.sh --binary PATH      # package an existing build
Scripts/package-linux.sh --only deb,rpm
```

Tools: `cargo-deb`, `cargo-generate-rpm` (`cargo install --locked`), `appimagetool` (a release from
github.com/AppImage/appimagetool; `Scripts/release-linux.sh` pins 1.9.1; `APPIMAGETOOL=path` if it is not on `PATH`), `desktop-file-validate`
(desktop-file-utils), `appstreamcli` (appstream), ImageMagick only for `packaging/make-icons.sh`. The script stops and names a missing tool.

Pre-release versions (`0.3.0-beta.1`): the deb version is `0.3.0~beta.1`, the rpm version `0.3.0` with release `0.beta.1`, so a
pre-release sorts before the release in both.

## The release job (local)

There is no GitHub Actions (D-058). `Scripts/release-linux.sh [--version X] [--out DIR] [--skip-tests] [--no-vpk]` is the release job; it runs on
the Linux build machine (qnix1) from a clean checkout:

1. It refuses a dirty tree (uncommitted or untracked files) and takes the version from `VERSION` (or `--version`, any semver, for example
   `0.3.1-local.1`).
2. In one throw-away `ubuntu:22.04` container (`docker run --rm`; older glibc: the packages install on Ubuntu 22.04 and later, Debian 12
   and later, Fedora 38 and later) it installs the build tools (the GPUI `-dev` packages, clang, mold, desktop-file-utils, appstream, rpm,
   squashfs-tools, rustup with the toolchain of `rust-toolchain.toml`, `cargo-deb`, `cargo-generate-rpm`, the pinned appimagetool 1.9.1 whose
   sha256 is checked, .NET 8 and `vpk` of the `velopack` crate's version), copies the committed files into the build volume and runs
   `Scripts/package-linux.sh --version X`. The cargo registry, the tools, rustup and the build output live in the named volumes
   `colima-desk-release-cargo`, `-target` and `-tools` (label `colima-desk-release=1`), so the next run is incremental.
3. It checks that the binary inside the `.deb` needs glibc 2.35 or less and prints the highest version (`GLIBC MAX NEEDED`).
4. It copies `dist/linux/*` to `--out` (default `dist/release/<version>/linux`).
5. Unless `--skip-tests`, `packaging/test/run.sh` installs, starts under Xvfb and removes each package in throw-away containers: the `.deb`
   and the AppImage on `ubuntu:22.04` then `ubuntu:24.04`, the `.rpm` on `fedora:42` then `fedora:latest`. One `RESULT` line per package
   and image; the pictures and logs are in `<out>.package-test`. The script exits non-zero when one fails.

It never publishes anything. To publish, the owner creates the GitHub release `v<version>` and uploads the files of `--out` by hand.
To release: set `VERSION` (and the workspace version), merge, check out the commit, `Scripts/release-linux.sh`.

### Timings

qnix1 (8 cores, shared with other jobs, so these vary): cold, with empty volumes, about 30 minutes (apt, rustup, cargo-deb, cargo-generate-rpm,
.NET and vpk about 8 minutes, then the release build of GPUI and the app about 20 minutes); warm, about 6 minutes of build (the app and the
crates that read the version and the commit are rebuilt and linked; with the fixed file times the fontconfig, GPUI and platform crates are
not rebuilt, which should bring it to about 3 minutes). The install tests, three containers side by side, add about 10 minutes (a package
mirror that stalls fails the package after 20 minutes).

## Velopack and the AppImage

The AppImage is the update path (D-045, `desk_update`). Both forms carry the same app id, version and icon. When `vpk` (the Velopack
CLI) is installed, `package-linux.sh` also runs `vpk pack` on the same binary folder and writes the update feed under
`dist/linux/velopack/`. Until job P3 lands the in-app updater, the plain AppImage does not check for updates.

## Known limits

- The AppImage does not bundle the system libraries (GPUI loads libxkbcommon, Wayland, X11 and Vulkan from the host).
- Every window sets its X11 `WM_CLASS` and Wayland `app_id` to `cx.castle.colima-desk` (`desk_ui::APP_ID`, used by
  `desk_ui::main_window_options` and the menu-bar panel) so the desktop matches the window to its menu entry, icon and name.
  `packaging/test/check-app-id.sh` (run first by `Scripts/package-linux.sh`) fails when the id in code, the desktop file's
  `StartupWMClass` and `Icon`, the icon files and the metainfo differ. Not yet proven on a real X11 or Wayland session: look at
  `xprop WM_CLASS _NET_WM_NAME` on the window of an installed package.
- Flatpak is not built (D-049).
