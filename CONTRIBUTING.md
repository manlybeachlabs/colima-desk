# Contributing

Thanks for helping. Keep changes small and tested.

- **Conventions**: every feature is a TCA feature: clients are dependencies, reducers are pure, effects go only through clients, views take a `StoreOf<Feature>`. Read [docs/tca-conventions.md](docs/tca-conventions.md) first. Features depend on `CastleDesign` for UI.
- **Fakes first**: develop and test against the fakes (`DeskFakes`, `Scripts/fake`), never against your real `colima`, `docker` or `kubectl`. Try the app with `--backend fake --scenario busy-20`.
- **Gates**: run `Scripts/gate.sh --checks` while you work and `Scripts/gate.sh` before you push (add `--cli` when you touch `cdesk` or the backend, `--ui` when you touch a window). A change is ready when it ends with `GATE OK`.
- **`cdesk`** is an internal command line for development and tests on the app's backend, without a window: `swift build` builds it into `.build/debug/cdesk`, the end-to-end flows in `Scripts/e2e/flows` run it on the fakes, and it is not shipped in the app. Its commands are in [docs/cdesk.md](docs/cdesk.md).
- **UI tests** use the macOS Accessibility API only (`Scripts/ui`); no synthetic mouse or key events, so they never move your pointer.
- **Specs and cases**: behaviour lives in `docs/spec-*.md` with cases in `docs/test-cases-*.md`; a test name carries its case id (checked by the gate).
- **Copied code**: if you copy or adapt code from another project, keep its MIT line in the file header, name the source, and run `python3 Scripts/notices.py` to update [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md).
- **Never commit** secrets, private paths, internal host names or third-party artwork (the brand check fails on them).

By contributing you agree your work is released under the [MIT licence](LICENSE).
