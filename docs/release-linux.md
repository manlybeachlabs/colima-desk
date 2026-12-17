# Releasing the Linux packages

Spec: [spec-linux-platform.md](spec-linux-platform.md) (`linux-S60` to `linux-S71`). Issues REL-004 and REL-005.

## What a release makes

| file (in `dist/linux/`) | how it is built | how it updates |
|---|---|---|
| `colima-desk_<version>_amd64.deb` | `cargo-deb`, metadata in `packaging/pkg/Cargo.toml` | itself, through a signed package list and `pkexec apt-get` (a package repository comes later) |
| `colima-desk-<version>-<release>.x86_64.rpm` | `cargo-generate-rpm`, same metadata file | itself, through a signed package list and `pkexec dnf` |
| `Colima-Desk-<version>-x86_64.AppImage` | `appimagetool` over an AppDir made from the same stage folder | itself, through Velopack |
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

## How each package updates (spec-updates.md, updates-S25 to S31)

| package | engine | feed next to the release assets |
|---|---|---|
| AppImage | Velopack (`vpk pack --channel linux-<channel>`, which `Scripts/package-linux.sh` runs when `vpk` is installed: version 1.3.39-g8d2844f, the version of the `velopack` crate) | `releases.linux-<channel>.json` + `.sig`, the `*-full.nupkg` packages (the Mac build adds `releases.osx-<channel>.json`) |
| `.deb`, `.rpm` | the signed package list, then `pkexec apt-get install -y` / `pkexec dnf install -y` | `linux-packages.<channel>.json` + `.sig`: `{"version", "notes", "deb": {"file", "size", "sha256"}, "rpm": {...}}` |

`Scripts/package-linux.sh` writes the package list (unsigned) and a `usr/share/colima-desk/install-kind` file (`deb` or `rpm`) into each
package, which is how an installed copy knows to update through its package manager; the AppImage has none. The release job signs both
feeds with the update key: `Scripts/sign-feed.py --seed-file <key file> dist/linux/linux-packages.stable.json dist/linux/velopack/releases.linux-stable.json`
(`--check --public <base64>` verifies; see the script's header for the key file format). The public half is in
`desk_update::feed::FEED_PUBLIC_KEY_BASE64`.

End-to-end proofs on a local feed (no public network), rerunnable: `packaging/test/update-appimage.sh`, `update-deb.sh`, `update-rpm.sh`
(each builds `0.3.1-test.1` and `0.3.1-test.2` when they are not built yet, makes a test key, signs a feed folder, and drives the
program's own `--update-selftest check|install`). Cases `CASE-UPDR-39` to `CASE-UPDR-41` in [test-cases-updates.md](test-cases-updates.md).

## Known limits

- The AppImage does not bundle the system libraries (GPUI loads libxkbcommon, Wayland, X11 and Vulkan from the host).
- Every window sets its X11 `WM_CLASS` and Wayland `app_id` to `cx.castle.colima-desk` (`desk_ui::APP_ID`, used by
  `desk_ui::main_window_options` and the menu-bar panel) so the desktop matches the window to its menu entry, icon and name.
  `packaging/test/check-app-id.sh` (run first by `Scripts/package-linux.sh`) fails when the id in code, the desktop file's
  `StartupWMClass` and `Icon`, the icon files and the metainfo differ. Not yet proven on a real X11 or Wayland session: look at
  `xprop WM_CLASS _NET_WM_NAME` on the window of an installed package.
- Flatpak is not built (D-049).
