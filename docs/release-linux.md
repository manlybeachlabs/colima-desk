# Releasing the Linux packages

Spec: [spec-linux-platform.md](spec-linux-platform.md) (`linux-S60` to `linux-S71`). Issues REL-004 and REL-005.

## What a release makes

| file (in `dist/linux/`) | how it is built | how it updates |
|---|---|---|
| `Colima-Desk-<version>-Ubuntu-Debian-x86_64.deb` | `cargo-deb`, metadata in `packaging/pkg/Cargo.toml` | itself, through a signed package list and `pkexec apt-get` (a package repository comes later) |
| `Colima-Desk-<version>-Fedora-x86_64.rpm` | `cargo-generate-rpm`, same metadata file | itself, through a signed package list and `pkexec dnf` |
| `Colima-Desk-<version>-Linux-x86_64.AppImage` | Velopack's `vpk pack` over the same stage folder (it adds `UpdateNix` and `sq.version`; its feed and packages are in `velopack/`) | itself, through Velopack |
| `<file>.sha256`, `SHA256SUMS` | `sha256sum` | |

The file names say the system (from 0.3.2; the Mac disk image is `Colima-Desk-<version>-macOS-Apple-silicon.dmg`). The names of the files the updaters
find by name do not change: Velopack's `*.nupkg` and `releases.*.json(.sig)`, `linux-packages.<channel>.json(.sig)` and `SHA256SUMS`. The `.deb` and `.rpm`
names inside `linux-packages.<channel>.json` are the new file names (the list is generated from them); an installed 0.3.0 or 0.3.1 downloads the
file the list names (it only requires a plain file name ending `.deb` or `.rpm`).

One stage folder (`usr/bin/colima-desk`, the desktop file, the icons at 16 to 512 pixels, the AppStream metainfo, the licence) feeds all
three, so they cannot differ. The app id is `cx.castle.colima-desk` in the desktop file, the icons, the metainfo and the window class.

## Build them

```bash
Scripts/package-linux.sh                    # builds the release binary, then the three packages, version from VERSION
Scripts/package-linux.sh --binary PATH      # package an existing build
Scripts/package-linux.sh --only deb,rpm
```

Tools: `cargo-deb`, `cargo-generate-rpm` (`cargo install --locked`), `vpk` (dotnet tool, the version of the `velopack` crate in `Cargo.lock`; it makes the AppImage, and the script stops when it is missing), `desktop-file-validate`
(desktop-file-utils), `appstreamcli` (appstream), ImageMagick only for `packaging/make-icons.sh`. The script stops and names a missing tool.

The AppImage that is published is vpk's, the one that updates itself (updates-S34): there is no second AppImage from appimagetool, which
could not. Its runtime has `--appimage-extract-and-run`, so the install tests need no FUSE.

A version with a `-` part (`0.3.1-beta.1`, `0.3.1-local.5`) is a pre-release and is refused on the stable channel (the default) by
`package-linux.sh`, `release-linux.sh` and `package-mac.sh --velopack`: the stable feed address `releases/latest/download` never reaches a
GitHub pre-release (updates-S10). A test build says so: `--test-version` (`--test-id` on the Mac), for example
`Scripts/release-linux.sh --version 0.3.1-local.5 --test-version`. `release-linux.sh --channel beta` passes the channel through; there is no
beta feed to publish to yet.

Pre-release versions (`0.3.0-beta.1`): the deb version is `0.3.0~beta.1`, the rpm version `0.3.0` with release `0.beta.1`, so a
pre-release sorts before the release in both.

## The release job (local)

There is no GitHub Actions (D-058). `Scripts/release-linux.sh [--version X] [--out DIR] [--skip-tests] [--no-vpk]` is the release job; it runs on
the Linux build machine (qnix1) from a clean checkout:

1. It refuses a dirty tree (uncommitted or untracked files) and takes the version from `VERSION` (or `--version`, any semver, for example
   `0.3.1-local.1`).
2. In one throw-away `ubuntu:22.04` container (`docker run --rm`; older glibc: the packages install on Ubuntu 22.04 and later, Debian 12
   and later, Fedora 38 and later) it installs the build tools (the GPUI `-dev` packages, clang, mold, desktop-file-utils, appstream, rpm,
   squashfs-tools, rustup with the toolchain of `rust-toolchain.toml`, `cargo-deb`, `cargo-generate-rpm`, .NET 8 and `vpk` of the `velopack` crate's version), copies the committed files into the build volume and runs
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

## How each package updates (spec-updates.md, updates-S25 to S31)

| package | engine | feed next to the release assets |
|---|---|---|
| AppImage | Velopack (`vpk pack --channel linux-<channel>`, which `Scripts/package-linux.sh` runs, and the AppImage it makes is the one published: version 1.3.39-g8d2844f, the version of the `velopack` crate) | `releases.linux-<channel>.json` + `.sig`, the `*-full.nupkg` packages (the Mac build adds `releases.osx-<channel>.json`) |
| `.deb`, `.rpm` | the signed package list, then `pkexec apt-get install -y` / `pkexec dnf install -y` | `linux-packages.<channel>.json` + `.sig`: `{"version", "notes", "deb": {"file", "size", "sha256"}, "rpm": {...}}` |

`Scripts/package-linux.sh` writes the package list (unsigned) and a `usr/share/colima-desk/install-kind` file (`deb` or `rpm`) into each
package, which is how an installed copy knows to update through its package manager; the AppImage has none. The release job signs both
feeds with the update key: `Scripts/sign-feed.py --seed-file <key file> dist/linux/linux-packages.stable.json dist/linux/velopack/releases.linux-stable.json`
(`--check --public <base64>` verifies; see the script's header for the key file format). The public half is in
`desk_update::feed::FEED_PUBLIC_KEY_BASE64`.

End-to-end proofs on a local feed (no public network), rerunnable: `packaging/test/update-appimage.sh`, `update-deb.sh`, `update-rpm.sh`
(each builds `0.3.1-test.1` and `0.3.1-test.2` when they are not built yet, makes a test key, signs a feed folder, and drives the
program's own `--update-selftest check|install`). Cases `CASE-UPDR-39` to `CASE-UPDR-41` in [test-cases-updates.md](test-cases-updates.md).

## The install instructions are tested

The Linux part of the README (Install > Linux) is what people paste. Each command block there carries a marker
(`<!-- install-test: deb -->`, `rpm`, `appimage`, `checksum`), and `packaging/test/install-docs.sh` pastes those blocks, as written, into
the shell of a normal user with `sudo` and a private home (mode 750, as on Ubuntu) on clean images: the .deb on Ubuntu 22.04 and 24.04
and Debian 12, the .rpm on Fedora 42 and the newest Fedora, the AppImage with FUSE 3 only (no `libfuse2`) on Ubuntu 22.04, 24.04 and
Fedora, and once without FUSE through `--appimage-extract-and-run`. Then the app must start under Xvfb, the checksum block must say OK
and the package must remove cleanly. One throw-away container each (`docker run --rm`, label `colima-desk-release=1`).

```bash
packaging/test/install-docs.sh                                  # the published release the README names
packaging/test/install-docs.sh --local dist/linux               # the same commands on files not published yet
packaging/test/install-docs.sh --site ../colima-desk-site/index.html   # and the website shows the same commands
```

Run it before a release (with `--local`) and after it is published; when the version in the README changes, the website's
`data-v` spans and the release notes change with it.

## Known limits

- The AppImage does not bundle the system libraries (GPUI loads libxkbcommon, Wayland, X11 and Vulkan from the host): every desktop has
  them, a bare server or container does not. Its runtime needs FUSE 3 (`fusermount3`, package `fuse3`), not `libfuse2`.
- Neither package pulls in a Docker Engine: the .deb only suggests `docker.io | docker-ce | podman` (apt does not install suggestions),
  and Install Colima adds the Docker command line when it is missing. Until 0.3.2 the .deb recommended them, so `apt install` also
  installed Ubuntu's Docker Engine and its service on a computer without Docker.
- Every window sets its X11 `WM_CLASS` and Wayland `app_id` to `cx.castle.colima-desk` (`desk_ui::APP_ID`, used by
  `desk_ui::main_window_options` and the menu-bar panel) so the desktop matches the window to its menu entry, icon and name.
  `packaging/test/check-app-id.sh` (run first by `Scripts/package-linux.sh`) fails when the id in code, the desktop file's
  `StartupWMClass` and `Icon`, the icon files and the metainfo differ. Not yet proven on a real X11 or Wayland session: look at
  `xprop WM_CLASS _NET_WM_NAME` on the window of an installed package.
- Flatpak is not built (D-049).
