# Contributing

Thanks for helping. Keep changes small and tested.

How the app maps to Colima, its architecture, the build, the fakes, the gate and the UI flows are described in
[docs/development.md](docs/development.md). The README is the product page for people who use the app: keep developer material out of it.

- **Rust only**: one Cargo workspace for macOS and Linux (`crates/`, `apps/`). Pages keep their state in `desk_state` (pure reducers, effects only through clients; read [docs/state-conventions.md](docs/state-conventions.md)) and draw with `castle_kit`. Platform code (`cfg(target_os)`) lives only in `desk_platform`.
- **Fakes first**: develop and test against the fakes (`desk_fakes`, `Scripts/fake`), never against your real `colima`, `docker` or `kubectl`. Try the app with `cargo run -p colima_desk -- --backend fake --world busy-20`.
- **Gates**: run `Scripts/rs-fast.sh <crate>` and `Scripts/gate.sh --checks` while you work and `Scripts/gate.sh` before you push (add `--cli` when you touch `cdesk` or the engine). A change is ready when it ends with `GATE OK`.
- **`cdesk`** is an internal command line for development and tests on the app's engine, without a window: `cargo build -p cdesk` builds it, the end-to-end flows in `Scripts/e2e/flows` run it on the fakes, and it is not shipped. Its commands are in [docs/cdesk.md](docs/cdesk.md).
- **UI tests** drive the app by test id (`castle_xrun`, scenarios in `Scripts/ui/rs-flows`); no synthetic mouse or key events, so they never move your pointer.
- **Specs and cases**: behaviour lives in `docs/spec-*.md` with cases in `docs/test-cases-*.md`; a test name carries its case id (checked by the gate).
- **Copied code**: if you copy or adapt code from another project, keep its MIT line in the file header, name the source, and run `python3 Scripts/notices.py` to update [THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md). A new crate dependency must pass `cargo deny check licenses` (`deny.toml`).
- **README pictures** are window-only captures of the app on the in-memory fake world at 1280x800 (pictures of a page: `castle_render`, see [docs/rust-page-contract.md](docs/rust-page-contract.md)), copied into `docs/images`; never a picture of a real machine.
- **Never commit** secrets, private paths, internal host names or third-party artwork (the brand check fails on them).

By contributing you agree your work is released under the [MIT licence](LICENSE).
