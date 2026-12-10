# Page contract for the Rust app (v0.3 demo)

Every page job works alone: it writes only its own folder and state file, so no two page jobs edit the same file.

## What a page job writes, and where

| Path | What |
|---|---|
| `crates/desk_ui/src/<page>/**` | the page's views, sheets, menus and their ids. `mod.rs` stays the entry point. |
| `crates/desk_state/src/<page>.rs` | the page's state, action enum and pure reducer (see [state-conventions](state-conventions.md)). |
| `docs/test-cases-<page>.md` + tests | case ids and tests (names `case_<area>_<nn>_…`, run by the gate). |

`<page>` is one of: containers, images, volumes, networks, pods, services, machines, connections, monitor, commands, settings, about, first_run.
(`pods` and `services` share the Kubernetes state; the state file `crates/desk_state/src/kube.rs` belongs to whichever job owns both.)

**Never edit:** `crates/desk_ui/src/pages.rs` (the registry), `crates/desk_ui/src/lib.rs`, another page's folder, `apps/colima_desk/**`
(job U1 owns `src/shell/**` and `apps/colima_desk/src/root.rs`), the root `Cargo.toml`, `crates/desk_state/src/lib.rs`.
A kit component you miss goes to the kit job, not into your folder as a copy.

## The three names `src/<page>/mod.rs` exports (fixed)

```rust
pub fn view(env: &PageEnv, window: &mut Window, cx: &mut App) -> AnyView;  // the page; with env.state set, draws that sheet/menu open
pub const DRIVER_IDS: &[&str];   // every test id the page puts on screen; a test checks each is drawn
pub const STATES: &[&str];       // names `castle_render --state <name>` accepts, e.g. "pull-sheet", "confirm-delete"
```

`PageEnv { clients: DeskClients, world: WorldInfo, target: Option<TargetId>, state: Option<String> }`. The shell builds the page again
when the person switches target, so a page reads `env.target` once. Today `view` shows the placeholder
(`crate::placeholder::view`); replace its body and keep the signature.

## State and effects

The page view owns its state, a `desk_state` reducer and an `EffectRunner<Action>` (`crate::runtime`):

```rust
fn dispatch(&mut self, action: Action, cx: &mut Context<Self>) {
    let effects = reduce(&mut self.state, action);
    self.runner.run(effects, cx, |this, action, cx| this.dispatch(action, cx));
    cx.notify();
}
```

Effects run against `env.clients` (the fake world now, the live engine later), so the app never changes when a page adds an effect.
Start the page's load in its constructor. Streams (logs, stats, pull progress) use `Effect::stream` and `Effect::cancel`.

## Test ids

`.test_id("<area>.<name>")` from `castle_kit::test_id::TestIdExt` goes last in an element chain; add `.text(..)`, `.enabled(..)`, `.focus(..)`.
The root of the page is `page.<page>` (text: the page title). Sidebar items are `sidebar.<page>`. Rows: `<page>.row.<name>`; buttons:
`<page>.<action>`. List every id in `DRIVER_IDS`.

## Pictures and flows

```text
cargo run -p castle_render --features pictures -- --page <page> --world busy-20 --appearance both --size 1280x800 --scale 2 --out tmp/snaps
cargo run -p castle_render --features pictures -- --page <page> --state <name> --world busy-20 --appearance light
python3 Scripts/sheet/build-rs.py          # tmp/sheet-rs/index.html: Rust beside the Swift picture
cargo run -p castle_xrun -- run Scripts/ui/rs-flows/<flow>.json     # needs `cargo build -p colima_desk` first
```

State pictures go to `tmp/snaps/<page>.<state>/…`, the name of the Swift surface (`containers.delete-confirm`) so the sheet pairs them.
A flow for your page is `Scripts/ui/rs-flows/<page>-*.json`; steps: launch, waitFor, press, key, expectText, expectAbsent, expectPage,
expectCount, pause, note, pictures, quit. Press with `{"press": "<id>"}`; `{"press": {"id": "...", "timeout": 1}}` waits up to a second.

Run `Scripts/gate.sh --rust` before you say done.
