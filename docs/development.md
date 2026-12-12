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

Every change of docker's context the app makes or sees is one line in `~/Library/Logs/Colima Desk/operations.log`. The full rules are in
[docs/spec-docker-target.md](spec-docker-target.md).

## Architecture

Swift 6, SwiftPM only (no Xcode project), [The Composable Architecture](https://github.com/pointfreeco/swift-composable-architecture) 1.x
for every page, [SwiftTerm](https://github.com/migueldeicaza/SwiftTerm) for the terminals,
[swift-argument-parser](https://github.com/apple/swift-argument-parser) for the internal `cdesk` tool and [Sparkle](https://github.com/sparkle-project/Sparkle)
for updates. Every target is declared once in [Package.swift](../Package.swift).

```
ColimaDesk (the app, links Sparkle)     cdesk (internal, DeskCLIMain → DeskCLI)      CastleUIRender (renders every surface to PNG)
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
- **`cdesk`** is an internal command line for development and tests on the same backend, without a window. `swift build` builds it into
  `.build/debug/cdesk`; the end-to-end flows (`Scripts/e2e/flows`, `Scripts/gate.sh --cli`) run it on the fakes. It is not shipped in the
  app; its commands are listed in [docs/cdesk.md](cdesk.md).
- **Two backends.** `--backend live` runs the backend over the real tools (or over the fake binaries in a private env); `--backend fake
  --scenario <name>` swaps every client for **DeskFakes**, an in-memory world (`busy-20`, `compose-3`, `k8s-on`, `empty`, `no-colima`,
  `error`, `two-running`, `busy-200`, …) that previews, reducer tests, the snapshot renderer and demos use. Without the flag, the released app
  (bundle id `cx.castle.colima-desk.app`) is live and any other build is fake. The app root (`Sources/ColimaDesk/Root.swift`) is the only
  place that chooses.
- **The rules are checked, not just written down.** [Scripts/check-layering.py](../Scripts/check-layering.py) fails when a target depends on or
  imports anything its rule does not allow (the features never see DeskEngine, and no shipping executable links a fake), and
  [Scripts/check-tca-targets.py](../Scripts/check-tca-targets.py) keeps TCA out of CastleDesign, DeskEngine, DeskTerminal, DeskCLI and the fakes
  and keeps TCA on its 1.x line. Reducers are pure; every effect goes through a client. Read [docs/tca-conventions.md](tca-conventions.md).
- **CastleDesign** is the design system (pure SwiftUI): components, forms, windows and navigation from the Castle GUI framework
  ([docs/design-system.md](design-system.md)).
- **Specs first.** Behaviour lives in `docs/spec-*.md` as Gherkin scenarios, with their cases in `docs/test-cases-*.md`; each test name
  carries its case id, and the gate checks it. Good places to start: [the backend](spec-backend.md),
  [the docker target](spec-docker-target.md) and [the main window](spec-shell.md).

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

`swift build` makes the app, the internal `cdesk` tool, the renderer and the three fakes; `Scripts/build-app.sh --debug` makes
`.build/app/Colima Desk.app`, ad hoc signed, with Sparkle embedded and only the app's own executable in `Contents/MacOS` (it fails if
`cdesk` lands there). It gives the app the test bundle id `cx.castle.colima-desk.test`, the only one smoke, live and real runs launch, so
nothing lands in the real preferences domain; `--release --release-id` builds the app for people with `cx.castle.colima-desk.app`. The last command runs the app on the in-memory world with 20 containers in motion, no Colima needed.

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
  `FAKE_DOCKER_DESKTOP=1` (a second fake engine for the migration) and `FAKE_EXTRA_CONTEXTS=kiri:running,arcbox,orbstack` (more Docker contexts, as on a computer with several engines; `:running` answers) are listed at the top of `Scripts/fake/env.sh`. The worlds `engines-kiri` (one runs) and `engines-stopped` (nothing runs), each with a `-linux` twin, are made by `fixtures/worlds/gen_engine_worlds.py`.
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
when either changed. The runbook is [docs/m4r-runbook.md](m4r-runbook.md).

```bash
Scripts/ui/live-all.sh --real --only containers-list
```

### Pictures for the README

The README's pictures are window-only captures of the debug app on the in-memory world `busy-20` at 1280x800, taken by an Accessibility
flow's `snap:` step, never of a real machine. `Scripts/build-app.sh --debug`, then
`DESK_SNAP_DIR=tmp/snaps Scripts/ui/smoke.py --flow readme-pictures-light` (and `readme-pictures-dark`) writes them; copy the ones the README
uses into `docs/images` and keep each under about 400 KB.

## Credits

Colima Desk builds on [Colima](https://github.com/abiosoft/colima) and [Lima](https://github.com/lima-vm/lima), and uses The Composable
Architecture and Point-Free's libraries, SwiftTerm, swift-argument-parser, swift-collections and Sparkle. Parts of the Colima client, the
Docker client and the machine lifecycle are adapted from MIT-licensed code. Every package, licence and adapted file is listed in
[THIRD-PARTY-NOTICES.md](../THIRD-PARTY-NOTICES.md); `python3 Scripts/notices.py` keeps it up to date.
