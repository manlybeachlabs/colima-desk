<!-- For editors: every claim here comes from docs/spec-*.md or the code; change the spec first, then this page. The pictures in
     docs/images are window-only captures of the debug app on the in-memory fake world (busy-20), taken with an Accessibility flow's
     `snap:` step (Scripts/ui/axlib.py) at 1280x800, light and dark; never of a real machine. Scripts/gate.sh --checks checks the links
     and the brand rules. -->

<p align="center">
  <img src="docs/images/app-icon.png" width="96" height="96" alt="The Colima Desk icon">
</p>

<div align="center">

# Colima Desk

### Colima, as a native Mac app.

A native SwiftUI app for [Colima](https://github.com/abiosoft/colima) on macOS: your Colima machines, their containers, Compose
projects, images, volumes, networks and Kubernetes pods in one window and in the menu bar. It drives the same `colima`, Docker Engine and
`kubectl` you already use from Terminal, so everything it does is something you could have typed yourself, and nothing it makes is locked
into the app.

**Free and open source (MIT). No account, no telemetry, no daemon of its own.**

</div>

<p align="center">
  <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest"><img src="https://img.shields.io/badge/Download_for_Mac-free-0E7C66?style=for-the-badge&logo=apple&logoColor=white" alt="Download Colima Desk for Mac (free)" height="44"></a>
  <br>
  <sub>macOS 26 or later · Apple silicon · signed and notarized disk image · <a href="https://github.com/manlybeachlabs/colima-desk/releases/latest">Release notes</a></sub>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.2.2-0E7C66" alt="Version 0.2.2">
  <img src="https://img.shields.io/badge/macOS-26%2B-blue" alt="macOS 26 or later">
  <img src="https://img.shields.io/badge/Apple_silicon-arm64-blue" alt="Apple silicon">
  <img src="https://img.shields.io/badge/Swift-6-F05138?logo=swift&logoColor=white" alt="Swift 6">
  <img src="https://img.shields.io/badge/Colima-0.10-555" alt="Colima 0.10">
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-green" alt="MIT license"></a>
</p>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/containers-dark.png">
    <img src="docs/images/containers-light.png" width="820" alt="The Colima Desk window on the Containers page: the sidebar with the Docker, Kubernetes, Colima and General groups, containers grouped by the Compose projects blog, metrics and shop, and the Info tab of the selected container shop-web-1">
  </picture>
  <br>
  <sub>The Containers page on the built-in demo world, not a real machine.</sub>
</p>

**Contents:** [How it maps to Colima](#how-it-maps-to-colima) · [Where docker commands go](#where-docker-commands-go) ·
[Features](#features) · [Install](#install) · [The cdesk command](#the-cdesk-command) · [Privacy and security](#privacy-and-security) ·
[Architecture](#architecture) · [Build and test](#build-and-test) · [Licence and credits](#licence-and-credits)

## How it maps to Colima

Colima Desk adds no runtime of its own. It is a client of the tools Colima already uses, with Colima's own names and files:

| Colima | In Colima Desk |
|---|---|
| A profile (`colima start --profile work`) | A **machine** on the Machines page. The profile `default` is the machine "default". |
| `colima list`, `colima status` | The machine list, read every 3 seconds while a window is open (Settings can change it), every second while an operation runs, every 30 seconds with no window open. |
| `colima start` / `stop` / `restart` / `delete` | Start, Stop, Restart, Delete, with Colima's own progress lines, a download bar and Cancel. One operation at a time per machine; different machines run side by side. |
| `colima start` flags (`--cpus`, `--memory`, `--disk`, `--vm-type`, `--mount-type`, `--kubernetes`, …) | The New Machine and Edit sheets. Edit restarts the machine with the new flags. |
| `colima ssh` | The machine's Terminal tab, and `cdesk machines ssh`. |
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
  Docker, the Commands page, `cdesk context use`, or the checkbox in New Machine) makes `colima` or `colima-<profile>` docker's current
  context, and kubectl's when the machine has a Kubernetes context. The choice is stored under its own key (`dockerChoice.v1`) in the app's
  settings.
- **`--activate` only for the chosen machine.** A start, restart or edit of the chosen machine passes `--activate=true`, so Colima runs
  `docker context use` itself; every other machine gets `--activate=false`. If Colima says done and docker's context is still elsewhere, the
  app switches it and writes so into the operation.
- **Docker stays on the chosen machine while it is stopped.** At a stop Colima removes the machine's context (`docker context rm --force`),
  which quietly sends `docker` to its `default` context, which may be another engine. Colima Desk writes the context back as Colima writes it
  (`docker context create colima-<profile> --docker host=unix://<COLIMA_HOME>/<profile>/docker.sock`, only when missing) and makes it current,
  working on docker's context files without the docker CLI. `docker ps` then fails to connect to the stopped machine's socket instead of
  reaching something else, as with the other Docker apps on the Mac. The toolbar reads `>_ waiting` with a Start button, and Colima's next
  start keeps the existing context.
- **Changes from Terminal win.** `docker context use colima-work` while that machine runs is your new choice: the app follows it and never
  switches back. A context that is not a Colima machine clears the choice and reads "not Colima". Deleting the chosen machine clears it too,
  and its delete confirmation says so.
- **Apps that skip contexts.** Tools that read `/var/run/docker.sock` directly (some IDEs, Testcontainers) don't follow contexts; the
  Commands page gives the machine's `DOCKER_HOST=unix://…` line to copy.

Every change of docker's context the app makes or sees is one line in `~/Library/Logs/Colima Desk/operations.log`. The full rules are in
[docs/spec-docker-target.md](docs/spec-docker-target.md).

## Features

The sidebar has four groups: **Docker** (Containers, Volumes, Images, Networks), **Kubernetes** (Pods, Services), **Colima** (Machines)
and **General** (Activity Monitor, Commands), with About and Settings at the foot. ⌘1 to ⌘9 reach the pages in that order, and every page
follows the machine picked in the toolbar.

<details open>
<summary><b>Machines</b>: create, edit, start, stop, look inside</summary>

- One row per profile with its state, runtime, architecture, CPUs, memory and disk, the engine badge, a Kubernetes badge, and a marker on
  the machine docker uses. A busy row shows its step ("Restarting machine…", "Downloading 42 MB") with the time.
- A create shows Colima's real steps in the detail from the first press, with a download bar measured from Colima's image cache.
- **Info**: state, runtime, architecture, engine, CPUs, memory, disk, Kubernetes, the Docker socket and the address (each with a copy
  button), and the rest of the machine's configuration (mounts, DNS, environment, …); live CPU, memory, disk and uptime while it runs.
- **Terminal**: a shell through `colima ssh`, with Reconnect when it ends.
- **Stats**: CPU and memory of the machine's process on the Mac (Lima's host agent) as 5-minute charts read every 2 s, and disk and memory in
  use inside the machine, read every 10 s.
- **Kubernetes on and off** from the Info row or the Edit sheet, with one notice first and real progress while Colima downloads and starts k3s.
- **Delete** asks first and keeps the machine's data unless you tick "Also delete its data".
- **First run** checks for Colima, the docker CLI and (optional) Krunkit, and installs the missing ones with `brew install`, one formula at a
  time, only when you press Install with Homebrew. Then one click creates the default machine.
</details>

<details>
<summary><b>Containers and Compose projects</b>: logs, terminal, stats, files</summary>

- Containers grouped by Compose project ("3/4" running, a colour per project), loose containers below, stopped ones folded at the end.
  Search by name, image or project; Sort & Filter; several rows selected at once; a right-click menu; arrows, ⌘F and Delete.
- Start, stop, restart, kill, pause and delete a container, or start, stop and delete a whole project. Open a published port in the browser from the row.
- **New Container**: the fields of `docker run` (image, platform, name, `--rm`, restart policy, ports and more); the image is pulled first when missing.
- Detail tabs **Info**, **Stats**, **Logs**, **Terminal** and **Files**. A project has **Info** and **Logs**, with every service's lines in
  time order, each prefixed `<service> |` in the service's colour.
- **Logs**: follow and pause, search with next and previous, timestamps on or off, stderr in red, ANSI colours shown or removed, copy, save
  to a file, wrap and text size; long logs stay fast.
- **Terminal**: a shell in the container (an exec session with a TTY that follows the window's size and shows the exit code).
- **Stats**: CPU, memory, network and disk I/O charts of the last two minutes (a project sums its members), with pause and resume.
- **Files**: browse the container's file system, sort, preview small text files, download, copy a path.
- Open a container, image, volume or machine in its own window (⌘I).
- The list follows changes made outside the app through Docker's event stream (a burst of events refreshes once).
</details>

<details>
<summary><b>Images, volumes and networks</b></summary>

- **Images**: one row per tag with size, an architecture badge and the containers that use it. Pull with Docker Hub search, a tag picker and
  progress per layer (any full reference such as `ghcr.io/org/app:2.0` works); delete (blocked while a container uses the image); prune with
  the space freed; import a `docker save` archive; run an image. Detail tabs Info, Terminal (a shell in a temporary container) and Files.
- **Volumes**: name, driver, size and who uses each one; create (or create from a `.tar` with Import from File…), delete when unused,
  remove every unused one with the space freed, copy the mountpoint. **Files** browses `/volume` through a helper container that is never
  started and is always removed.
- **Networks**: list, filter, inspect with the attached containers, create (driver, IPv6, IPv4 subnet), delete (built-in networks and networks
  in use are protected), prune, copy the id.
</details>

<details>
<summary><b>Kubernetes</b>: pods and services</summary>

- Pods of every namespace or one, with status, restarts, age and node; streaming logs (and the previous container's logs), a Terminal tab
  (`kubectl exec -it`, bash when the image has it, else sh), a Stats tab from metrics-server (`kubectl top pod`), delete.
- Services with type, cluster IP and ports. **Open** starts a `kubectl port-forward` on a free local port and opens the page (https for a TLS
  port); forwards are reused, listed and can be stopped.
- With Kubernetes off, one calm state with Turn On Kubernetes in place.
</details>

<details>
<summary><b>Activity Monitor, Commands, menu bar, migration, settings</b></summary>

- **Activity Monitor**: every machine and, under it, its running containers, with CPU, memory, network and disk figures that move every
  second (or every 2 or 5 seconds), a totals line, sorting, pause, and Stop on the selected row.
- **Commands**: the terminal commands for the picked machine in groups Docker, Colima and Kubernetes, each with Copy: the right
  `docker context use`, `colima start` with every setting of that machine that is not Colima's default (and `--profile` when needed),
  `kubectl config use-context`, and the `DOCKER_HOST` line.
- **Menu bar**: a status icon (running, changing, stopped, error) and a menu with the running containers and Compose projects, the
  Kubernetes line, a submenu per machine with Start, Stop and "Use for docker commands", Check for Updates… and Settings. The Dock icon
  shows only while a window is open. Quit asks once when machines run.
- **Migrate from Docker Desktop** (File menu): copies images (with every platform they have), volumes (with their data) and containers (made
  stopped, with their ports, restart policy, mounts and user networks) into a running Colima machine, one item at a time, with Cancel and Try
  Again for a failed item. Docker Desktop is only read.
- **Settings**: launch at login, appearance, menu bar icon, start the default machine when the app opens, the `colima` path, the machine
  shown at launch, the refresh interval, where docker commands go, and [updates](#updates).
</details>

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/images/machines-dark.png">
    <img src="docs/images/machines-light.png" width="720" alt="The Machines page: the machines default (running, with the Docker marker and the VZ badge) and work (stopped), and the Info tab of default with its engine, CPUs, memory, disk, Kubernetes switch, Docker socket and address">
  </picture>
</p>

## Install

1. **Install Colima and the docker CLI** with [Homebrew](https://brew.sh), or let Colima Desk's first run do it for you:

   ```bash
   brew install colima docker
   ```

   Optional: `brew install docker-compose` for `docker compose`, `brew install kubectl` for the Kubernetes pages, and `brew install krunkit`
   for the Krunkit engine. Colima Desk is built and tested against Colima 0.10.

2. **Download** the latest disk image from [GitHub Releases](https://github.com/manlybeachlabs/colima-desk/releases/latest) (now 0.2.2),
   open it and drag **Colima Desk** onto Applications. It is signed with a Developer ID and notarized by Apple, so macOS asks only the usual
   question about an app downloaded from the internet.

3. **Open it.** If Colima or a machine is missing, the first run says what is missing and creates the default machine in one click (2 CPUs,
   4 GB memory, 100 GB disk). Machines you already have show as they are. Colima Desk never switches your Docker context on its own: you
   choose with "Use for docker commands".

Requirements: macOS 26 or later on Apple silicon. Colima Desk looks for `colima` in the path set in Settings > Colima, then on `PATH`, then
in `/opt/homebrew/bin` and `/usr/local/bin`.

### Updates

Colima Desk updates itself with [Sparkle 2](https://sparkle-project.org). It checks `https://colima-desk.github.io/updates/appcast.xml`
once a day, downloads a newer version in the background and installs it when the app quits; **Check for Updates…** in the app menu or the
menu bar menu checks at once. The feed and the disk image must both carry a valid EdDSA signature for the key built into the app
(`SURequireSignedFeed`, `SUVerifyUpdateBeforeExtraction`), so a changed or foreign update is refused. No system profile is sent. Settings >
General turns automatic checks and downloads off.

## The cdesk command

`cdesk` is a command line on the same backend as the app, shipped inside it:

```bash
"/Applications/Colima Desk.app/Contents/MacOS/cdesk" --help
```

Link it onto your `PATH` if you use it often, for example
`ln -s "/Applications/Colima Desk.app/Contents/MacOS/cdesk" /opt/homebrew/bin/cdesk`.

| Area | Subcommands |
|---|---|
| `cdesk machines` | `list`, `status`, `start`, `stop`, `restart`, `create`, `edit`, `delete`, `usage`, `ssh` |
| `cdesk containers` | `ls` (also `list`, `ps`), `inspect`, `start`, `stop`, `restart`, `kill`, `pause`, `unpause`, `rm`, `logs` (`--follow`, `--tail`, `--timestamps`), `exec` |
| `cdesk images` | `ls`, `pull`, `rm`, `prune`, `search`, `tags` (Docker Hub) |
| `cdesk volumes` | `ls`, `create`, `rm`, `prune` |
| `cdesk networks` | `ls`, `inspect`, `create`, `rm`, `prune` |
| `cdesk stats`, `cdesk files` | resource samples of containers and machines; `files ls` and `files cat` inside a container |
| `cdesk kube` | `pods`, `services`, `namespaces`, `logs` (`--follow`, `--previous`), `delete`, `forward` |
| `cdesk context` | `show`, `use` (the same "Use for docker commands" as the app) |

`--json` prints JSON a script can read; `cdesk <area> --help` lists every option. Destructive commands ask first, and `--force` skips the
question.

## Privacy and security

- **No telemetry, no analytics, no account.** Colima Desk has no server of its own.
- **What it runs on your Mac:** `colima` (list, status, start, stop, restart, delete, ssh, version), `kubectl` on the `colima` and
  `colima-<profile>` contexts, `docker --version`, `limactl info` and `krunkit --version` to see which tools and engines you have, and
  `brew install <formula>` only when you press Install with Homebrew. Docker calls go straight to each machine's Docker socket.
- **What it sends over the network:** Docker Hub search and tag lookups when you use the Pull Image sheet (`hub.docker.com`), and the daily
  update check on the signed feed. Image pulls are made by your machine's Docker Engine.
- **What it writes:** its settings in the `cx.castle.colima-desk` preferences domain, docker's context files (only the `colima` and
  `colima-<profile>` contexts, as above), and `~/Library/Logs/Colima Desk/operations.log` (each finished operation with Colima's lines; the
  context lines hold no paths or names).
- **Destructive actions ask first:** deleting a machine (its data kept by default), removing containers, images, volumes and networks, and
  every prune.
- The app is not sandboxed: it has to run `colima` and reach the sockets under your Colima home.

To report a vulnerability, see [SECURITY.md](SECURITY.md) (GitHub's private vulnerability reporting, please no public issue).

## Architecture

Swift 6, SwiftPM only (no Xcode project), [The Composable Architecture](https://github.com/pointfreeco/swift-composable-architecture) 1.x
for every page, [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) for the terminals,
[swift-argument-parser](https://github.com/apple/swift-argument-parser) for `cdesk` and [Sparkle](https://github.com/sparkle-project/Sparkle)
for updates. Every target is declared once in [Package.swift](Package.swift).

```
ColimaDesk (the app, links Sparkle)     cdesk (DeskCLIMain → DeskCLI)      CastleUIRender (renders every surface to PNG)
  ├─ Feature*      one TCA feature per page: Shell, Containers, Machines, Images, Volumes, Networks, Kubernetes,
  │                Monitor, Commands, Settings, FirstRun, MenuBar, About, Migrate
  │                  → DeskKit, CastleDesign, DeskTerminal, DeskFiles
  ├─ DeskBackend   store per machine, poller, Docker events, operation queue, live clients   → DeskKit, DeskEngine
  │    └─ DeskEngine   adapters: colima CLI, Docker Engine API over unix sockets, kubectl,
  │                    docker and kube contexts, settings, host                                → DeskKit
  ├─ DeskFakes     the in-memory fake world (previews, snapshots, --backend fake)            → DeskKit
  └─ DeskKit       domain models, client interfaces, ports, DeskError, navigation            → TCA only
```

- **DeskKit** holds the domain and one `@DependencyClient` per backend area (machines, containers, images, volumes, networks, Kubernetes,
  contexts, stats, files, migration, updates, …). Errors that cross a client are a `DeskError` with a code, a message and a recovery hint.
- **DeskEngine** has plain async adapters and no TCA: the `colima` CLI and its output parser, a Docker Engine API client over the machine's
  unix socket (it asks the engine's version once and uses the newest API both sides know, at most 1.44), log demultiplexing, exec sessions,
  docker and kube contexts read and switched without the docker CLI, and `kubectl` with the machine's context and `KUBECONFIG`.
- **DeskBackend** keeps a store per machine fresh with a poller and Docker's event stream, runs one operation at a time per machine (machines
  side by side) with progress and cancel, and implements the live clients. The app and `cdesk` share it.
- **Two backends.** `--backend live` runs the backend over the real tools (or over the fake binaries in a private env); `--backend fake
  --scenario <name>` swaps every client for **DeskFakes**, an in-memory world (`busy-20`, `compose-3`, `k8s-on`, `empty`, `no-colima`,
  `error`, `two-running`, `busy-200`, …) that previews, reducer tests, the snapshot renderer and demos use. Without the flag, the released app
  (bundle id `cx.castle.colima-desk.app`) is live and any other build is fake. The app root (`Sources/ColimaDesk/Root.swift`) is the only
  place that chooses.
- **The rules are checked, not just written down.** [Scripts/check-layering.py](Scripts/check-layering.py) fails when a target depends on or
  imports anything its rule does not allow (the features never see DeskEngine, and no shipping executable links a fake), and
  [Scripts/check-tca-targets.py](Scripts/check-tca-targets.py) keeps TCA out of CastleDesign, DeskEngine, DeskTerminal, DeskCLI and the fakes
  and keeps TCA on its 1.x line. Reducers are pure; every effect goes through a client. Read [docs/tca-conventions.md](docs/tca-conventions.md).
- **CastleDesign** is the design system (pure SwiftUI): components, forms, windows and navigation from the Castle GUI framework
  ([docs/design-system.md](docs/design-system.md)).
- **Specs first.** Behaviour lives in `docs/spec-*.md` as Gherkin scenarios, with their cases in `docs/test-cases-*.md`; each test name
  carries its case id, and the gate checks it. Good places to start: [the backend](docs/spec-backend.md),
  [the docker target](docs/spec-docker-target.md) and [the main window](docs/spec-shell.md).

```
Sources/   CastleDesign, DeskKit, DeskEngine, DeskBackend, DeskFakes, DeskCLI, DeskTerminal, DeskFiles, Feature*, ColimaDesk,
           CastleUIRender, FakeColimaMain, FakeDockerdMain, FakeKubectlMain, FakeDockerEngine
Tests/     one test target per source target
Scripts/   gate.sh, build-app.sh, check-*.py, fake/ (private fake envs), real/ (private real envs), ui/ (Accessibility flows),
           e2e/ (cdesk flows), render/ and sheet/ (picture review)
docs/      spec-*.md, test-cases-*.md, tca-conventions.md, design-system.md, m4r-runbook.md
```

## Build and test

You need macOS 26 and Xcode 27 (the package uses Swift tools 6.2). Nothing below touches your own Colima, Docker or Kubernetes.

```bash
swift build --scratch-path .build
```

```bash
swift test --scratch-path .build
```

```bash
Scripts/build-app.sh --debug
```

```bash
.build/debug/ColimaDesk --backend fake --scenario busy-20
```

`swift build` makes the app, `cdesk`, the renderer and the three fakes; `Scripts/build-app.sh --debug` makes `.build/app/Colima Desk.app`,
ad hoc signed, with Sparkle embedded and `cdesk` in `Contents/MacOS`. It gives the app the test bundle id `cx.castle.colima-desk.test`, the
only one smoke, live and real runs launch, so nothing lands in the real preferences domain; `--release --release-id` builds the app for people
with `cx.castle.colima-desk.app`. The last command runs the app on the in-memory world with 20 containers in motion, no Colima needed.

### The gate

`Scripts/gate.sh` is what every branch passes before it is merged. It ends with `GATE OK`.

| Command | What it runs |
|---|---|
| `Scripts/gate.sh --checks` | Seconds, no build: layering, TCA targets, case ids in test names, doc links, brand and privacy, "only Colima named" in the app's shown text, third-party notices up to date, the script tests and the runner tests (`cdesk` flows, review sheet, the real-env refusals). Ends with `CHECKS OK`. |
| `Scripts/gate.sh` | The checks, `swift build`, `swift test`, the environment-gated integration tests inside a private fake env (a skip there fails the gate), and the renderer's planted-defect proof. |
| `Scripts/gate.sh --cli` | Also every `cdesk` flow (`Scripts/e2e/flows`) on the fakes; fails when a fake daemon is left running. |
| `Scripts/gate.sh --ui` | Also the Accessibility runner proof, the debug app built with the test id, the skeleton UI flow, and the `cdesk` flows. |
| `Scripts/gate.sh --live` | Also every UI flow on the **live** backend over the fake binaries, each on its own scenario (`Scripts/ui/live-all.sh`). |
| `Scripts/gate.sh --sheet` | Also renders every surface, light and dark, with `CastleUIRender` into a review sheet (`tmp/sheet/index.html`). |
| `Scripts/gate.sh --real` | Off by default and never part of `--checks`: every UI flow on the **real** `colima`, `docker` and `kubectl` in a private home. |

Every mode ends with a preferences guard: a run that leaves a new or changed `colima-desk` file in `~/Library/Preferences` fails the gate.

### Fakes and private homes

- **`fake-colima`, `fake-dockerd` and `fake-kubectl`** are executables of this package. `fake-dockerd` serves a fake Docker Engine on a
  unix socket; `fake-colima` also answers as `docker`, `limactl`, `krunkit` and `brew`, so first run, Install with Homebrew, the engine check
  and failures at a given step can all be tested. Knobs such as `FAKE_COLIMA_SPEED=real`, `FAKE_COLIMA_FAIL=start:<message>` or
  `FAKE_DOCKER_DESKTOP=1` (a second fake engine for the migration) are listed at the top of `Scripts/fake/env.sh`.
- **Private homes.** `source Scripts/fake/env.sh <id> <scenario>` makes `/tmp/dk-<id>` with its own Colima home, `DOCKER_CONFIG`,
  `KUBECONFIG`, tools folder and settings plist, and puts the fakes first on `PATH`; `Scripts/fake/down.sh <id>` stops only that home's
  processes and removes it. The app, `cdesk` and the tests then never see your `~/.colima`, `~/.docker` or `~/.kube`, and Docker Hub answers
  come from a small built-in catalogue.

```bash
source Scripts/fake/env.sh m1 busy-20
```

```bash
.build/debug/cdesk machines list
```

```bash
Scripts/ui/smoke.py --backend live --only machines
```

```bash
Scripts/fake/down.sh m1
```

### UI flows, Accessibility only

The UI tests drive the built app through the macOS Accessibility API only (press, value, selection and menu items by title, through
`Scripts/ui/axdriver.swift`): no synthetic mouse or key events, so they never move your pointer and can run while you work. A flow is a
short YAML file in `Scripts/ui/flows` with steps such as `press`, `expect`, `expect_value`, `menu`, `status_menu`, `expect_frame`,
`fake_colima` and `snap` (the full list is at the top of `Scripts/ui/axlib.py`). Your terminal needs the Accessibility permission once.

```bash
Scripts/ui/smoke.py --only containers
```

```bash
Scripts/ui/live-all.sh
```

```bash
Scripts/ui/smoke.py --live-plan
```

The first runs flows on the in-memory world, the second every flow on the live backend over the fakes (one private env per scenario, or
its own env for a flow that changes the world), and the third prints which scenario and env each flow uses.

### On a real Colima

`Scripts/real` runs the same flows against the real tools in `/tmp/dk-real-<id>`, with its own `COLIMA_HOME`, `LIMA_HOME`,
`DOCKER_CONFIG`, `KUBECONFIG`, `HOME` and one profile `cdesk-m4r-<id>`. It refuses the profile `default`, a profile that already exists and
your own `~/.docker`, records your docker `currentContext` and the time of `~/.kube/config` before the run, and `Scripts/real/down.sh` fails
when either changed. The runbook is [docs/m4r-runbook.md](docs/m4r-runbook.md).

```bash
Scripts/ui/live-all.sh --real --only containers-list
```

## Licence and credits

Colima Desk is released under the [MIT licence](LICENSE). Contributions are welcome: read [CONTRIBUTING.md](CONTRIBUTING.md) first (fakes
first, specs and case ids, `Scripts/gate.sh` before you push). Security reports: [SECURITY.md](SECURITY.md).

It builds on [Colima](https://github.com/abiosoft/colima) and [Lima](https://github.com/lima-vm/lima), and uses The Composable
Architecture and Point-Free's libraries, SwiftTerm, swift-argument-parser, swift-collections and Sparkle. Parts of the Colima client, the
Docker client and the machine lifecycle are adapted from [colima-desktop](https://github.com/mx0r/colima-desktop) (MIT). Every package,
licence and adapted file is listed in [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).

Colima Desk is an independent project, not affiliated with, endorsed by or sponsored by the Colima project, Docker, Inc. or OrbStack. Docker
is a trademark of Docker, Inc. Kubernetes is a trademark of The Linux Foundation.

## Made by Manly Beach Labs

Colima Desk is a free app from [Manly Beach Labs](https://manlybeachlabs.com/?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=website):
independent apps. Good software. Better living. Follow
[@manlybeachlabs on X](https://x.com/manlybeachlabs?utm_source=colima-desk&utm_medium=github&utm_campaign=readme&utm_content=x).
