# Colima Desk

Colima Desk is a native macOS app for [Colima](https://github.com/abiosoft/colima). It lists, creates, starts and stops your Colima machines and shows their containers, images, volumes, networks and Kubernetes in one window. Its look follows the spirit of OrbStack's interface, but it is an independent project and is not affiliated with OrbStack.

It is built on the **Castle GUI framework**: Castle is a set of SwiftUI design components and conventions (`CastleDesign`) and The Composable Architecture patterns for macOS apps. Colima Desk uses the CastleDesign components for every page.

## Features

- **Machines**: list, create, edit, start, stop, restart, delete; CPU, memory and disk per machine.
- **Containers**: list with search and filter; **logs** (follow, search, timestamps, colours, copy, save); **terminal** inside a container; **stats** (live CPU, memory, network, disk) and a **files** browser.
- **Images**: list, pull (with Docker Hub search and tags), remove, prune.
- **Volumes** and **Networks**: list, inspect, create, remove, prune.
- **Kubernetes**: pods, services, namespaces, logs, delete, port forward.
- **Activity Monitor**: what each machine and container uses right now.
- **Commands**: copyable terminal commands (`colima`, `docker`, `kubectl`) for each machine.
- **Menu bar**: machine status at a glance, with start and stop.
- **Settings**: General (launch at login, appearance, menu bar icon), Colima, Docker, and About with licences.

## The `cdesk` command line

`cdesk` uses the same backend as the app. Areas: `machines`, `containers`, `images`, `volumes`, `networks`, `stats`, `files`, `kube`, `context`. Run `cdesk --help` or `cdesk <area> --help`. Add `--json` for output a script can read.

## Requirements

- macOS 26 and the Xcode 27 toolchain (Swift 6.2) to build.
- [Colima](https://github.com/abiosoft/colima) 0.10.x, installed with Homebrew (`brew install colima docker`; `kubectl` for Kubernetes).

## Build and run

```
swift build --scratch-path .build          # app, cdesk and the test fakes
Scripts/build-app.sh --debug               # builds the app bundle (ad hoc signed)
.build/debug/ColimaDesk --backend fake --scenario busy-20   # a demo without Colima
```

The fake backend shows 20 machines and containers in motion and never touches a real Colima, Docker or Kubernetes. The settings domain is `cx.castle.colima-desk`. `Scripts/build-app.sh` gives the app the test bundle id `cx.castle.colima-desk.test` (every smoke, live and real run launches only that one); `--release-id` builds the app for a person with `cx.castle.colima-desk.app`.

## Tests

```
Scripts/gate.sh --checks   # the Python checks only: layering, TCA targets, case ids, doc links, brand and privacy, notices
Scripts/gate.sh            # checks, build and every test
Scripts/gate.sh --cli      # also every cdesk flow on the fakes
Scripts/gate.sh --ui       # also the accessibility smoke on the debug app and the cdesk flows
Scripts/gate.sh --sheet    # also render every surface, light and dark, into a review sheet
```

Development and tests use fakes (a fake `colima`, Docker engine and `kubectl`), never your real machines.

## Safety

- Colima Desk never switches your Docker context on its own. Creating a machine runs `colima start --activate=false`; switching is a separate step you choose (`cdesk context use`, or in Settings).
- Destructive actions (delete, remove, prune, kill) ask first. On the command line, `--force` skips the question.

## Contributing, security, licence

[CONTRIBUTING](CONTRIBUTING.md) · [SECURITY](SECURITY.md) · [TCA conventions](docs/tca-conventions.md) · [MIT licence](LICENSE) · [third-party notices](THIRD-PARTY-NOTICES.md)
