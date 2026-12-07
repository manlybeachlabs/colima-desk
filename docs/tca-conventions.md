# TCA conventions

Copied from Castle's `docs/practices/tca-conventions.md` and cut down to Colima Desk. The build-time check is `Scripts/check-tca-targets.py`; the target arrows are `Scripts/check-layering.py`.

## The package version rule

- The Composable Architecture (`pointfreeco/swift-composable-architecture`) is declared in `Package.swift` with `from:` a minimum on its **1.x line** (now `from: "1.26.0"`). Never an exact, branch or revision pin, never 2.x.
- A new minimum is a change to `Package.swift`, `Package.resolved` and `MIN_TCA` in `Scripts/check-tca-targets.py`, in one commit. The check fails when `Package.resolved` is not 1.x or is below the minimum.
- Dependencies only grow by a decision; TCA's own packages (swift-syntax, swift-dependencies, ...) arrive with it. Every new pin needs a row in `Scripts/notices.py`.

## Which targets may link TCA

`DeskKit`, `DeskFakes`, `DeskBackend`, every `Feature*` target, the app `ColimaDesk` and the snapshot renderer `CastleUIRender`. No other target: `CastleDesign` (pure SwiftUI), `DeskEngine` (plain async adapters), `DeskTerminal`, `DeskCLI`, the `cdesk` main and the `fake-*` executables never import `ComposableArchitecture`.

Also checked: neither the app `ColimaDesk` nor the internal `cdesk` tool (not shipped, [cdesk.md](cdesk.md)) depends on a `Fake*` target.

## Features

- One feature per page, one target per feature (`Sources/Feature<Name>`): `<Name>Feature.swift` (the `@Reducer`), `<Name>View.swift` (views that take a `StoreOf<<Name>Feature>`), `Surfaces.swift` (its snapshot surfaces), `Commands.swift` (its menu commands).
- Reducers are pure: every side effect goes through a dependency client, inside an `Effect`. A reducer never calls a process, a socket, a file or the clock directly.
- State is `@ObservableState`, `Equatable` and `Sendable`; actions are `Equatable` and `Sendable`.
- Views read state from the store and send actions; they hold no model of their own beyond view-only `@State` (hover, focus).
- Each page root has the accessibility id `page-<name>`; every control a smoke presses has a stable id.
- Cross-page jumps go through `NavigatorClient` (DeskKit `Navigator.swift`); the machine in use is the shared `SelectedMachine`.

## Dependency clients

- One client per backend area, one endpoint per backend call, declared with `@DependencyClient` in `Sources/DeskKit/Clients/`, so `testValue` fails on any unexpected call.
- `previewValue` is the fake world (`DeskFakes`, `busy-20`); `liveValue` is set by the app root from `DeskBackend` (`<Client>.live(backend:)`). DeskKit itself never names DeskFakes or DeskBackend.
- Errors that cross a client are `DeskError` (code, message, recovery hint).
- The app root (`Sources/ColimaDesk/Root.swift`) overrides every client for `--backend fake|live`; it is the only place that chooses.

## Tests

- Reducer tests use `TestStore` with the clients overridden (or the fake world of a scenario).
- Each client has a surface test against the fake world: every endpoint answers in `busy-20`, every endpoint throws in `error`.
