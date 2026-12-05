# Colima Desk

Colima Desk is a native macOS app for [Colima](https://github.com/abiosoft/colima): it lists, creates, starts and stops Colima machines and shows their containers, images, volumes, networks and Kubernetes pods in one window, with a small menu bar launcher and a command line, `cdesk`, on the same backend. It is built on the Castle GUI framework (SwiftUI and The Composable Architecture). Work in progress.

- Build: `swift build --scratch-path .build`; the whole gate: `Scripts/gate.sh`; the app bundle: `Scripts/build-app.sh --debug`.
- Run on fakes: `.build/debug/ColimaDesk --backend fake --scenario busy-20`.
- Conventions: [TCA conventions](docs/tca-conventions.md). Licence: [MIT](LICENSE); [third-party notices](THIRD-PARTY-NOTICES.md).
