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
github.com/AppImage/appimagetool; the workflow pins 1.9.1; `APPIMAGETOOL=path` if it is not on `PATH`), `desktop-file-validate`
(desktop-file-utils), `appstreamcli` (appstream), ImageMagick only for `packaging/make-icons.sh`. The script stops and names a missing tool.

Pre-release versions (`0.3.0-beta.1`): the deb version is `0.3.0~beta.1`, the rpm version `0.3.0` with release `0.beta.1`, so a
pre-release sorts before the release in both.

## The release job

`.github/workflows/release.yml` runs on a tag `v<version>`:

1. The tag must equal `v` plus the content of `VERSION`; otherwise it stops.
2. It builds on Ubuntu 22.04 (older glibc: the packages install on Ubuntu 22.04 and later, Debian 12 and later, Fedora 38 and later).
3. It runs `Scripts/package-linux.sh`, creates a **draft** release `v<version>` (or reuses the existing draft) and uploads the files.
   If the release is already published it stops: a published release is never changed (make a newer version).

It never publishes. The owner publishes the draft in GitHub when he decides.

To release: set `VERSION`, merge, then `git tag v<version> && git push origin v<version>`.

## Velopack and the AppImage

The AppImage is the update path (D-045, `desk_update`). Both forms carry the same app id, version and icon. When `vpk` (the Velopack
CLI) is installed, `package-linux.sh` also runs `vpk pack` on the same binary folder and writes the update feed under
`dist/linux/velopack/`. Until job P3 lands the in-app updater, the plain AppImage does not check for updates.

## Known limits

- The AppImage does not bundle the system libraries (GPUI loads libxkbcommon, Wayland, X11 and Vulkan from the host).
- The window must set its Wayland `app_id` to `cx.castle.colima-desk` (`WindowOptions.app_id` in `apps/colima_desk/src/root.rs`) for the
  desktop to match the window to its menu entry and icon. That file belongs to another job; see the report.
- Flatpak is not built (D-049).
