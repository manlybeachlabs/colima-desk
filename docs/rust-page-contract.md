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

`PageEnv { clients, world, target: Option<TargetId>, target_handle: Shared<Option<TargetId>>, no_target: Option<NoTarget>, state,
toolbar }`. `target_handle` is the shell's one shared target: a page puts a clone in its state (`XState::new(env.target_handle.clone())`),
reads it with `.get()` and, when `PageId::follows_target()` is true for it, observes it (`Effect::observe_shared(.., TargetChanged)`
in `OnAppear`); the shell then keeps its view when the target changes. Any other page is built again for the new target, and may read
`env.target` once. `no_target` says why there is none (`Loading`, `MachinesFailed`, `NoMachine`, `NoColima`): a Docker page draws the
screen of `no_target.screen()` and its Try Again sends `NavigationRequest::reload_targets()` (`env.toolbar.navigator().open(..)`). A
page's effects stop when its view is dropped (`EffectRunner` has `Drop`); the clipboard and the browser are `deps.host`.

## The toolbar row (`env.toolbar`, added by job u1b; additive)

The shell draws the window's toolbar row in the Swift places and the page says what goes in it. `env.toolbar: ToolbarSlots` is a cheap
clone-able handle that belongs to this page view (the shell hands a new one to every page it builds, so the previous page's buttons go with it):

```rust
env.toolbar.set_subtitle(Some("4 rows"), cx);          // the words after the target label under the title: "default ▾ · 4 rows"
env.toolbar.set_actions(Some(buttons_view), cx);       // the page's round buttons, left edge 356 from the content's left (Swift: centre 376)
env.toolbar.set_search(Some(search_view), cx);         // the search field, before the shell's Open in New Window button
```

**The page's buttons and tabs (`set_toolbar`, job f1-toolbar).** A page draws no title row of its own: it builds a `castle_kit::toolbar::ToolbarSpec`
in its render and hands it over, as the Swift pages do with `pageToolbar`:

```rust
let bar = ToolbarSpec::new()
    .list_item(ToolbarItem::icon("refresh", "refresh-cw", "Refresh", move |_, _, cx| ..))   // over the list column, right-aligned to its end (x 348)
    .lead_item(ToolbarItem::icon("new", "plus", "New Container", ..))                       // starts the detail column (x 356)
    .tabs("containers-tabs", tab_bar_width(5), move |window, cx| tab_bar(..))               // centred after them
    .tail_item(ToolbarItem::icon("run", "play", "Run…", ..))                                 // the chosen item's actions, before Open in New Window
    .search(move |window, cx| text_field(&filter).icon("search").build(window, cx));         // 220 wide, before the trailing buttons
env.toolbar.set_toolbar("containers", bar, cx);   // `containers` starts each button's test id: `containers-refresh`; an id with a dot is used whole
env.toolbar.set_subtitle(Some("14 running"), cx);
```

Call both in every render (they redraw the window only when what shows has changed; the click handlers are replaced at once). Popovers a
button opens (a sort menu) are drawn by the page, in its own area at the top, since the page's `Context` is not at hand in the shell.
The shell fits each group in the room it has (`castle_kit::toolbar::toolbar_cluster`): the buttons with their words, then icons only, then
the ones that still do not fit behind a round "…" menu. The subtitle line keeps the target label (cut with an ellipsis after 120 points), the
docker chip (whole or gone) and the count (an ellipsis last). Ids the shell draws: `toolbar.list`, `toolbar.actions` (the lead group),
`toolbar.tabs`, `toolbar.tail`, `toolbar.search` and `<prefix>-search`, `<prefix>-overflow` (the "…" button) and `<prefix>-overflow-menu`.
At the app's least size (900x600) every page fits; the tabs of a page with its detail open need 960.

To jump to another page from an effect, build the runner's dependencies with the shell's navigator
(`EffectRunner::with_deps(Deps::live(env.clients.clone()).with_navigator(env.toolbar.navigator()))`); then
`deps.navigator.open(NavigationRequest::page(Page::Machines))` in the effect shows Machines (a `Navigate` action of the shell).

Call them from the view's constructor and again whenever the words change (they redraw only when the value differs). The shell owns the title,
the target label with its picker, the docker chip and the round Open in New Window button (Ctrl+I); a page does not draw those. About and
Settings show no row buttons and no subtitle. A page that never calls them gets the title and the target label only. Pages built outside
a shell (a unit test) can use `ToolbarSlots::new()`: nothing draws it and the setters do nothing more than store.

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

## Work that takes time (owner round 2: it runs in the list, not in the sheet)

One rule for every sheet whose main button starts slow work (New Container, Pull Image, Import, New Volume, New Network, New Machine):

1. The sheet checks at once what it can check at once (an empty or invalid field, a name already in use) and shows those errors **in the
   sheet**; the main button stays off or the error shows under the field.
2. When the checks pass, **the main button closes the sheet at once** and the work shows on the page's list as a **row in progress**
   (`crate::job_row`): the new container, image, volume, network or machine, with its progress words ("Pulling nginx:latest · 12 of 40 MB",
   "Creating…", "Starting…") and a thin bar when the work knows how far it is. The sheet has no progress view and no footer line.
3. The app stays usable: the person can open other pages and sheets meanwhile. The work does not belong to the page: it runs in the
   window's one `desk_state::Jobs` store (`PageEnv::jobs`, owned by the Shell), so it goes on when the page is closed and the row is there
   when the person comes back. Several can run at once.
4. A failed job turns its row into a **failed row** with the reason and two buttons, **Retry** and **Edit…** (the sheet again with what
   was typed); **Dismiss** takes it away. A running row has **Cancel** where the work can be cancelled. A finished row says what was made
   ("Created web") for a few seconds, the list reloads, and the new item is chosen when nothing else is.
5. When the row is not on screen (another page), the sidebar item of that page shows the running count (an accent capsule, not the red
   count of what needs attention; ids `shell.running.<page>`).
6. A **quick check that only reads** may stay in the sheet (Connections: Test, which asks a host for its engine version, and Add, which writes
   one small local file and says a refusal under the field). Say in the page's spec which ones stay and why.

A page does this in its state and view the same way: `XState::new(..).with_jobs(env.jobs.clone())`; its `OnAppear` follows the store with
`Effect::observe_jobs(.., &state.jobs, Action::JobsChanged)` (cancellable by a page id) and reads the list again when one of its jobs
finishes; the sheet's `Submit` checks and sends a `Submitted` delegate; the page dismisses the sheet and sends `JobsAction::Start`; the
rows are `state.job_rows()` (the jobs of the page for its target) drawn with `job_row::job_rows(prefix, ..)` above the list, with the page
actions `RetryJob`, `EditJob`, `CancelJob`, `DismissJob`. Test ids: `<page>.jobs`, `<page>.job.<n>` and `.retry`, `.edit`, `.cancel`,
`.dismiss` after it. Tests: `Jobs::manual(deps)` is the same store over a manual executor (`exec.run_until_stalled()` runs the work), so a
page test asserts "the sheet is gone at once, the row is running; after the work the row is done and the list has the new item".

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
A flow for your page is `Scripts/ui/rs-flows/<page>-*.json`; steps: launch, waitFor, press, hover (rests the pointer on an element, real input only: a tooltip then shows), key, expectText, expectAbsent, expectPage,
expectCount, pause, note, pictures, quit. Press with `{"press": "<id>"}`; `{"press": {"id": "...", "timeout": 1}}` waits up to a second.

Run `Scripts/gate.sh --rust` before you say done.
