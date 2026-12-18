# Developing Colima Desk

This page is for people who build, test or change Colima Desk. The product page is the [README](../README.md); the house rules for a
change are in [CONTRIBUTING.md](../CONTRIBUTING.md). Behaviour lives in the specs (`docs/spec-*.md`): when this page and a spec disagree,
the spec wins.

**Contents:** [How it maps to Colima](#how-it-maps-to-colima) · [Where docker commands go](#where-docker-commands-go) ·
[Architecture](#architecture) · [Build and test](#build-and-test) · [Credits](#credits)

## How it maps to Colima

Colima Desk adds no runtime of its own. It is a client of the tools Colima already uses, with Colima's own names and files:

| Colima | In Colima Desk |
|---|---|
| A profile (`colima start --profile work`) | A **machine** on the Machines page. The profile `default` is the machine "default". |
| `colima list`, `colima status` | The machine list, read every 3 seconds while a window is open (Settings can change it), every second while an operation runs, every 30 seconds with no window open. |
| `colima start` / `stop` / `restart` / `delete` | Start, Stop, Restart, Delete, with Colima's own progress lines, a download bar and Cancel. One operation at a time per machine; different machines run side by side. |
| `colima start` flags (`--cpus`, `--memory`, `--disk`, `--vm-type`, `--mount-type`, `--kubernetes`, …) | The New Machine and Edit sheets. Edit restarts the machine with the new flags. |
| `colima ssh` | The machine's Terminal tab. |
| The Docker socket `<COLIMA_HOME>/<profile>/docker.sock` | Every Docker call for a machine goes to that machine's own socket over the Docker Engine API, with no `docker` CLI in between. |
| Docker contexts `colima` and `colima-<profile>` | "Use for docker commands": the machine `docker` in Terminal talks to ([below](#where-docker-commands-go)). |
| `--kubernetes` (k3s inside the machine) | Turn On… / Turn Off… Kubernetes on a machine, then the Pods and Services pages over `kubectl` on the context `colima` or `colima-<profile>`. |
| `--vm-type krunkit`, `vz`, `qemu` | The machine's **engine**: "Lightweight (Krunkit)", "Compatibility (Apple Virtualization)" or "Advanced (QEMU)", a badge on each row. |

**Engines.** On a Mac that can run it (Apple silicon, macOS 14 or later, Colima 0.10 or later, Lima's krunkit driver in `limactl info`, and
the `krunkit` program), new machines use **Krunkit** (libkrun): unused memory goes back to the Mac while the machine keeps running; Intel
(amd64) images run through emulation without Rosetta, and folder sharing is slower. Colima Desk creates it with
`--vm-type krunkit --mount-type sshfs`. **Apple Virtualization** (`vz`, virtiofs, Rosetta for amd64 images) is one click away, and is what a
Mac without Krunkit gets, with one line saying which piece is missing. **QEMU** is in the New Machine sheet for the rest. The engine is chosen
when a machine is created; Edit never changes it.

**Your `colima.yaml` stays yours.** Starts and restarts from the app pass `--save-config=false` (Colima 0.10 would otherwise save the flags
into the profile's `colima.yaml`). Create and Edit do save, because they are your change.

## Where docker commands go

Colima Desk keeps two things apart that are easy to mix up: the machine a page **shows** (the picker in the toolbar) and the machine that
`docker` and `docker compose` in **Terminal** talk to (docker's current context). Looking at another machine never switches your context.

- **Choosing.** "Use for docker commands" (the toolbar chip's popover, the machine picker, a machine's submenu in the menu bar, Settings >
  Docker, the Commands page, or the checkbox in New Machine) makes `colima` or `colima-<profile>` docker's current
  context, and kubectl's when the machine has a Kubernetes context. The choice is stored under its own key (`dockerChoice.v1`) in the app's
  settings.
- **`--activate` only for the chosen machine.** A start, restart or edit of the chosen machine passes `--activate=true`, so Colima runs
  `docker context use` itself; every other machine gets `--activate=false`. If Colima says done and docker's context is still elsewhere, the
  app switches it and writes so into the operation.
- **Docker stays on the chosen machine while it is stopped.** At a stop Colima removes the machine's context (`docker context rm --force`),
  which quietly sends `docker` to its `default` context, which may be another engine. Colima Desk writes the context back as Colima writes it
  (`docker context create colima-<profile> --docker host=unix://<COLIMA_HOME>/<profile>/docker.sock`, only when missing) and makes it current,
  working on docker's context files without the docker CLI. `docker ps` then fails to connect to the stopped machine's socket instead of
  reaching something else. The toolbar reads `>_ waiting` with a Start button, and Colima's next
  start keeps the existing context.
- **Changes from Terminal win.** `docker context use colima-work` while that machine runs is your new choice: the app follows it and never
  switches back. A context that is not a Colima machine clears the choice and reads "not Colima". Deleting the chosen machine clears it too,
  and its delete confirmation says so.
- **Apps that skip contexts.** Tools that read `/var/run/docker.sock` directly (some IDEs, Testcontainers) don't follow contexts; the
  Commands page gives the machine's `DOCKER_HOST=unix://…` line to copy.

Every change of docker's context the app makes or sees is one line in the app's log, `colima-desk.log` (`~/Library/Logs/Colima Desk` on the Mac, `~/.config/colima-desk/logs` on Linux). The full rules are in
[docs/spec-docker-target.md](spec-docker-target.md).

## Architecture

Rust only, one Cargo workspace for macOS and Linux: [GPUI](https://www.gpui.rs/) draws every window (its crates are vendored in
`third_party/`), [alacritty_terminal](https://github.com/alacritty/alacritty) and `portable-pty` run the terminals and
[Velopack](https://velopack.io/) does the updates. Every crate lives in `crates/` or `apps/` and is picked up by the globs in
`Cargo.toml`; which crate may depend on which is a table in `Scripts/check-crate-layers.py`.

```
colima_desk (the app: flags, composition root)      cdesk (internal command line)      deskd (the agent on a remote host)
  ├─ desk_ui         the screens, one module per page                   → desk_state, castle_kit, castle_tokens, desk_model
  │    └─ castle_kit, castle_tokens   components on GPUI; colours, type, spacing and motion as plain data
  ├─ desk_state      one state struct and one action enum per page, one-way data flow, no GPUI   → desk_model, desk_core
  ├─ desk_core       the live engine: Docker over unix sockets, SSH and TLS, kubectl, Colima, the backend store,
  │                  connections, the agent client                       → desk_model, desk_proto
  ├─ desk_fakes      the fake world behind every client trait, loaded from fixtures/worlds/*.json   → desk_model
  ├─ desk_platform   tray, start at login, notifications, links, secrets: the only crate with cfg(target_os)
  ├─ desk_update     the update feed and Velopack (the Mac .app and the Linux AppImage)
  ├─ desk_proto      the JSON-RPC protocol between the app and deskd over SSH stdio
  └─ desk_model      domain types and client traits, no GPUI, no I/O
castle_render (pictures of any page with no window)      castle_xrun (runs a UI scenario against the app by test id)
```

- **desk_model** holds the domain and one client trait per backend area (machines, containers, images, volumes, networks, Kubernetes,
  contexts, stats, files, …). **desk_core** implements them over the real tools; **desk_fakes** implements them over a fake world.
- **desk_state** is the state layer: pure reducers, effects only through the clients (the pattern is in
  [docs/state-conventions.md](state-conventions.md)). **desk_ui** draws it with the components of **castle_kit**
  ([docs/design-system.md](design-system.md) has the look; [docs/rust-page-contract.md](rust-page-contract.md) how a page is built).
- **`cdesk`** is an internal command line for development and tests on the same engine, without a window. `cargo build -p cdesk` builds
  it; the end-to-end flows (`Scripts/e2e/flows`, `Scripts/gate.sh --cli`) run it on the fakes. It is not shipped; its commands are listed
  in [docs/cdesk.md](cdesk.md).
- **Two backends.** `--backend live` (the default) runs over your engines; `--backend fake --world <name>` swaps every client for
  **desk_fakes** (`busy-20`, `compose-3`, `k8s-on`, `empty`, `no-colima`, `error`, `two-running`, `busy-200`, `remote`, …), which the
  tests, the picture tool and demos use. The app root (`apps/colima_desk`) is the only place that chooses.
- **The rules are checked, not just written down.** `Scripts/check-crate-layers.py` fails on a crate arrow its table does not allow, on
  GPUI outside the UI crates and on `cfg(target_os)` outside desk_platform.
- **Specs first.** Behaviour lives in `docs/spec-*.md` as Gherkin scenarios, with their cases in `docs/test-cases-*.md`; each test name
  carries its case id, and the gate checks it. Good places to start: [the backend](spec-backend.md),
  [the docker target](spec-docker-target.md) and [the main window](spec-shell.md).

```
crates/       desk_* and castle_* libraries
apps/         colima_desk (the app), cdesk, deskd
fixtures/     the fake worlds and golden engine answers
packaging/    Linux desktop file, AppStream metadata, icons, the Mac icon
Scripts/      gate.sh, rs-fast.sh, check-*.py, package-linux.sh, package-mac.sh, fake/ (private fake envs), real/ (private real envs),
              e2e/ (cdesk flows), ui/rs-flows/ (UI scenarios), sheet/ (picture review)
third_party/  the vendored GPUI crates
docs/         spec-*.md, test-cases-*.md, state-conventions.md, design-system.md, release-linux.md, m4r-runbook.md
```

## Build and test

You need Rust (`rustup`; `rust-toolchain.toml` picks the version). On Linux also GPUI's build packages, on Ubuntu:
`libxkbcommon-dev libwayland-dev libx11-xcb-dev libxcb1-dev libfontconfig-dev libvulkan-dev pkg-config`. On a Mac, the Xcode command
line tools. Nothing below touches your own Colima, Docker or Kubernetes.

```bash
cargo build -p colima_desk
```

```bash
cargo run -p colima_desk -- --backend fake --world busy-20
```

```bash
Scripts/rs-fast.sh desk_state
```

The second command runs the app on the in-memory world with 20 containers in motion, no Colima needed. `Scripts/rs-fast.sh <crate>`
runs one crate's tests. `Scripts/package-linux.sh` makes the `.deb`, `.rpm` and AppImage ([docs/release-linux.md](release-linux.md));
`Scripts/package-mac.sh` makes `dist/mac/Colima Desk.app`, ad hoc signed.

**The Mac package that updates itself** (Velopack): once per machine, install the .NET 8 SDK for your user (`dotnet-install.sh --channel 8.0
--install-dir ~/.dotnet`, or Homebrew's `dotnet@8`) and `dotnet tool install -g vpk --version <the velopack crate's version in Cargo.lock>`
(the script refuses any other `vpk`). Then `Scripts/package-mac.sh --version 0.3.1 --velopack` writes `dist/mac/velopack/`: the disk image,
the full `.nupkg`, `releases.stable.json` and the Portable zip, with `UpdateMac` and `sq.version` inside the app. To make a delta against the
last release, put that release's `velopack` folder somewhere and give `--previous <folder>`. The release Mac adds `--sign-identity`,
`--install-identity` and `--notary-profile` (ops `release/sign-release.sh`); a copy built here is ad hoc signed. `packaging/test/mac-velopack-pack.sh`
checks the package (two test versions, the app starts); it does not run an update. See [spec-updates.md](spec-updates.md#the-mac-package).

### The gate

`Scripts/gate.sh` is what every branch passes before it is merged, on Linux and on macOS. It ends with `GATE OK`.

| Command | What it runs |
|---|---|
| `Scripts/gate.sh --checks` | Seconds, no build: crate layering, case ids in Rust test names, the case tables name real tests, doc links, brand and privacy, the script tests. Ends with `CHECKS OK`. |
| `Scripts/gate.sh` | `cargo fmt --check`, `cargo clippy -D warnings`, `cargo test --workspace`, `cargo deny check licenses bans`, then the checks. |
| `Scripts/gate.sh --cli` | Also every `cdesk` flow (`Scripts/e2e/flows`) on the Rust fakes; fails when a fake daemon is left running. |

`--rust` is accepted and does the same as no flag. On Linux the UI tests need a display and a session bus:
`COLIMA_DESK_REQUIRE_DISPLAY=1 COLIMA_DESK_REQUIRE_DBUS=1 dbus-run-session -- xvfb-run -a -s "-screen 0 2560x1600x24" Scripts/gate.sh`.

### CI and releases run locally

There is no GitHub Actions on this repository (D-058): CI and the Linux release run on a Linux machine with Docker, in two scripts.

| Script | What it does | Needs | Time |
|---|---|---|---|
| `Scripts/ci-local.sh [--no-flows]` | What CI was, in one command: `Scripts/gate.sh --cli` (fmt, clippy, tests, deny, the checks, the `cdesk` flows) and every UI flow in `Scripts/ui/rs-flows` through `castle_xrun`, under `xvfb-run` and `dbus-run-session` with `COLIMA_DESK_REQUIRE_DISPLAY=1` and `COLIMA_DESK_REQUIRE_DBUS=1`. Prints a pass/fail table and ends with `CI LOCAL OK` (`--no-flows` or `--flows-only` runs one half). Only `skeleton-planted-missing-id` may fail (on purpose). | rustup, xvfb, dbus, the GPUI `-dev` packages | gate about 20 minutes cold, a few minutes warm; the UI flows about 5 to 10 minutes |
| `Scripts/release-linux.sh [--version X] [--out DIR] [--channel stable\|beta] [--test-version] [--skip-tests]` | Builds `.deb`, `.rpm`, AppImage (and the Velopack feed) from a clean checkout in one throw-away `ubuntu:22.04` container (glibc 2.35: the packages install on Ubuntu 22.04+, Debian 12+, Fedora 38+), with `Scripts/package-linux.sh` as it is; checks that the binary needs glibc 2.35 or less; copies the files to `--out` (default `dist/release/<version>/linux`); then installs, starts and removes each package in containers (`packaging/test/run.sh`): `.deb` and AppImage on `ubuntu:22.04` then `ubuntu:24.04`, `.rpm` on `fedora:42` then `fedora:latest`. One `RESULT` line per package and image, `RELEASE LINUX OK` at the end. | docker, git, network, about 10 GB of disk; a clean tree (it refuses uncommitted or untracked files) | about 30 minutes cold, 6 minutes warm, plus about 10 minutes of install tests |

The release script uses only `docker run --rm` containers of public images and three named volumes that make the second run incremental
(`colima-desk-release-cargo`, `colima-desk-release-target`, `colima-desk-release-tools`); everything is labelled `colima-desk-release=1`, and nothing
else on the machine's Docker is touched. `docker volume rm` of the three starts cold again. The release itself is not published by a
script: the owner uploads the files of `--out` to a GitHub release by hand ([release-linux.md](release-linux.md)).

Timings are from qnix1 (8 cores shared with other jobs); details in [release-linux.md](release-linux.md#timings).

### Fakes and private homes

- **`fake-colima`, `fake-dockerd` and `fake-kubectl`** are binaries of `desk_fakes` (`cargo build -p desk_fakes`). `fake-dockerd` serves
  a fake Docker Engine on a unix socket; `fake-colima` also answers as `docker`, `limactl`, `krunkit` and `brew`, so first run, Install
  with Homebrew, the engine check and failures at a given step can all be tested. Knobs such as `FAKE_COLIMA_SPEED=real`,
  `FAKE_COLIMA_FAIL=start:<message>` or `FAKE_DOCKER_DESKTOP=1` (a second fake engine for the migration) and
  `FAKE_EXTRA_CONTEXTS=kiri:running,arcbox,orbstack` (more Docker contexts, as on a computer with several engines; `:running` answers) are
  listed at the top of `Scripts/fake/env.sh`. The worlds `engines-kiri` (one runs) and `engines-stopped` (nothing runs), each with a
  `-linux` twin, are made by `fixtures/worlds/gen_engine_worlds.py`.
- **Private homes.** `source Scripts/fake/env.sh <id> <scenario>` makes `/tmp/dk-<id>` with its own Colima home, `DOCKER_CONFIG`,
  `KUBECONFIG`, tools folder and settings, and puts the fakes first on `PATH`; `Scripts/fake/down.sh <id>` stops only that home's
  processes and removes it. The app, `cdesk` and the tests then never see your `~/.colima`, `~/.docker` or `~/.kube`, and Docker Hub answers
  come from a small built-in catalogue.

```bash
source Scripts/fake/env.sh m1 busy-20
```

```bash
cargo run -p cdesk -- machines list
```

```bash
Scripts/fake/down.sh m1
```

### UI scenarios and pictures

`castle_xrun` drives the running app by test id (`.test_id(..)` on an element) through a test driver socket: no synthetic mouse or key
events. A scenario is a JSON file in `Scripts/ui/rs-flows/`; `castle_render` draws any page in any fake world and appearance to a PNG with
no window. The commands are in [docs/rust-page-contract.md](rust-page-contract.md). `COLIMA_DESK_MACOS_MAJOR=14 castle_render ...` draws
the flat look of macOS 14/15 on any Mac (the app's own switch, read by the tool too).

### Testing on older macOS

`packaging/test/mac-vm.sh` runs macOS 14 (Sonoma) and 15 (Sequoia) in headless [Tart](https://tart.run) VMs on an Apple silicon Mac.
Set `TART_HOME` to a big drive first: each image is about 25 GB (`export TART_HOME=/Volumes/<drive>/tart`). Run one VM at a time.

```bash
packaging/test/mac-vm.sh start sonoma            # sequoia for 15; the first start clones ghcr.io/cirruslabs/macos-<name>-base
packaging/test/mac-vm.sh push sonoma "dist/mac/Colima Desk.app"      # to ~/Applications of the VM user (admin/admin)
packaging/test/mac-vm.sh open sonoma "Colima Desk"                   # in the VM user's desktop session
packaging/test/mac-vm.sh shot sonoma /tmp/sonoma.png                 # the VM screen; nothing shows on your Mac
packaging/test/mac-vm.sh run sonoma -- sh -c 'ls ~/Library/Logs/DiagnosticReports'   # crash reports; any command
packaging/test/mac-vm.sh click sonoma 645 423    # click a point of the shot picture; key sonoma 43 cmd presses Cmd+, (key codes)
packaging/test/mac-vm.sh stop sonoma             # the image stays for the next time
```

The first `click` or `key` compiles a small input helper in the VM and gives it the Accessibility right (the images have SIP off). On 15 the
first `shot` may show a "tart-guest-agent wants to record the screen" box: `click` Allow once. Mounting a .dmg is not done on the host; copy the .app.
An app whose `LSMinimumSystemVersion` is above the VM's macOS is refused by the system; the picture shows the dialog.

`Scripts/real` makes a private real environment in `/tmp/dk-real-<id>`, with its own `COLIMA_HOME`, `LIMA_HOME`, `DOCKER_CONFIG`,
`KUBECONFIG`, `HOME` and one profile `cdesk-m4r-<id>`. It refuses the profile `default`, a profile that already exists and your own
`~/.docker`, records your docker `currentContext` and the time of `~/.kube/config` before the run, and `Scripts/real/down.sh` fails when
either changed. `Scripts/e2e/cli-flow.sh <flow> --real` runs a `cdesk` flow there. The runbook is [docs/m4r-runbook.md](m4r-runbook.md).

## Credits

Colima Desk builds on [Colima](https://github.com/abiosoft/colima) and [Lima](https://github.com/lima-vm/lima), and draws its windows with
GPUI. Parts of the Colima client are adapted from MIT-licensed code. Adapted code is listed in
[THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md) (`python3 Scripts/notices.py` keeps it up to date); the licences of the Rust crates are
checked by `cargo deny check licenses` against `deny.toml`.
