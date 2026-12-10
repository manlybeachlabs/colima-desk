# State conventions (Rust)

The Rust twin of [tca-conventions.md](tca-conventions.md): the same Composable Architecture, written in plain Rust, with no GPUI in the
state layer. A Swift feature and its Rust feature have the same parts, the same action names, the same tests. The crate arrows are
checked by `Scripts/check-crate-layers.py`; the test names by `Scripts/check-case-test-names-rs.py`. The pieces live in
`crates/desk_state/src/`: `effect`, `deps`, `store`, `compose`, `shared`, `binding`, `testing`, `select`.

## Swift TCA idiom → Rust idiom

| Swift (TCA) | Rust (`desk_state`) |
|---|---|
| `@Reducer struct XFeature` | `pub struct XState`, `pub enum XAction`, `fn reduce(&mut XState, XAction) -> Effect<XAction>` in `desk_state/src/x.rs`; wrapped with `Reduce::new(reduce)` when it has children |
| `@ObservableState struct State: Equatable` | `#[derive(Clone, Debug, PartialEq)] struct XState` |
| `enum Action: Equatable` | `#[derive(Clone, Debug, PartialEq)] enum XAction` |
| `Reduce { state, action in }` | `Reduce::new(\|state, action\| ..)` (returns `Effect<A>` or `Vec<Effect<A>>`) |
| `body` with several reducers | `.then(..)`: `Scope::new(..).then(Reduce::new(..)).if_let(..).for_each(..).presents(..)` |
| `Scope(state: \.child, action: \.child)` | `Scope::new(\|s\| &mut s.child, case_path!(Action::Child), ChildReducer)` |
| `\.child` case path | `case_path!(Action::Child)` (a `CasePath` with `embed` and `peek`) |
| `.ifLet(\.child, action: \.child)` | `.if_let(\|s\| &mut s.child, case_path!(Action::Child), ChildReducer)` |
| `.forEach(\.rows, action: \.rows)` | `.for_each(\|s\| &mut s.rows, case_path!(Action::Row), RowReducer)`; row state implements `Identified`; the action is `IdAction { id, action }` |
| `@Presents var sheet` + `PresentationAction` | `sheet: Presents<SheetState>` + `PresentationAction<SheetAction>` (`Dismiss`, `Presented(a)`); `.presents(..)` |
| `AlertState` / `ConfirmationDialogState` | `AlertState<A>` with `button(label, role, Some(action))`; `.presents_alert(..)` closes it after the button's action |
| `.delegate(Delegate)` | `Action::Delegate(Delegate)` sent with `Effect::send(..)`; the parent matches `Child(ChildAction::Delegate(d))` |
| `Effect.none` | `Effect::none()` |
| `.run { send in .. }` | `Effect::run_with("label", \|deps, send\| async move { send.send(..) })` |
| `.send(action)` | `Effect::send(action)` |
| `.merge(a, b)` | `Effect::merge([a, b])` (or return a `Vec<Effect>`) |
| `.cancellable(id:, cancelInFlight:)` | `.cancellable(CancelID::Load, true)` |
| `.cancel(id:)` | `Effect::cancel(CancelID::Load)` |
| `private enum CancelID: Hashable` | a private `#[derive(Hash, PartialEq, Eq, Debug)] enum CancelID` per feature |
| `.debounce(id:for:scheduler:)` | `.debounce(CancelID::Search, Duration::from_millis(300))` (on `deps.clock`) |
| `.throttle(id:for:latest:)` | `.throttle(CancelID::X, interval, latest)` |
| `effect.map(Action.child)` | `effect.map(Action::Child)` |
| `@Dependency(\.x)` | a field of `Deps` (`clients`, `clock`, `date`, `uuid`, `navigator`); an effect gets it: `\|deps, send\|` |
| `@DependencyClient`, `testValue` fails | `Deps::test()`: every dependency unset; touching one panics naming it |
| `liveValue` / `previewValue` | `Deps::live(clients)`; the app root builds it |
| `\.continuousClock`, `TestClock` | `deps.clock`, `TestClock` (`store.advance(d)`) |
| `\.date`, `\.uuid` | `deps.date`, `deps.uuid` (`ConstantDate`, `IncrementingUuid`) |
| `NavigatorClient` (`Navigator.swift`) | `deps.navigator.open(NavigationRequest::page(Page::Machines))`; the shell listens with `navigator.requests()` |
| `@Shared(.selectedMachine)` | `Shared<Option<TargetId>>` field; the shell clones its handle into every page's state (`PageEnv::target_handle`: `XState::new(env.target_handle.clone())`) |
| `RootFeature` | `desk_state::app::{RootState, RootAction, root_reducer}`: the window's reducer: `Scope` for the shell and what only the root knows (the reason there is no target, `--target`). `desk_ui::Shell` holds the `RootState` and sends every action through it. A page is not a root child: its view holds the page's state, built with the shell's handle (`PageEnv::target_handle`) and stopped when the view is dropped |
| `HostClient` (`Sources/DeskKit/Clients/HostClient.swift`) | `deps.host.copy(text)` and `deps.host.open_url(url)` inside an effect; a test passes `RecordingHost` and reads `host.requests()` |
| `.onDisappear { send(.onDisappear) }` | the page's view is dropped: `EffectRunner` has `Drop` and stops every effect it started; a page with state of its own to reset also has an `OnDisappear` action |
| `$shared.publisher` / `for await` | `Effect::observe_shared("label", &state.target, Action::TargetChanged)` |
| `BindableAction`, `BindingReducer` | `Action::Binding(BindingAction<State>)`, `binding!(State, field, value)`, `BindingReducer::new(..)` |
| `StoreOf<Feature>` | `Store<State, Action>` (GPUI-free); `desk_ui` wraps it, or uses `EffectRunner` over a view's own state |
| `TestStore` (exhaustive) | `TcaStore` (exhaustive) |
| `await store.send(.a) { $0.x = 1 }` | `store.send(A::A, \|s\| s.x = 1)` |
| `await store.receive(\.b) { $0.x = 2 }` | `store.receive(A::B(..), \|s\| s.x = 2)` (`receive_where` for a partly known action) |
| `store.finish()` | `store.finish()` |
| `skipReceivedActions`, `skipInFlightEffects` | `store.skip_received()`, `store.skip_in_flight()` |
| `store.exhaustivity = .off` | `store.exhaustivity(Exhaustivity::Off)` |
| `reportIssue` | `report_issue(msg)`; `TcaStore` fails on it |
| `withDependencies { $0.continuousClock = .. }` | `Deps::test().with_clock(..)` / `.with_test_clock()` |

## The pieces

| piece | what it is | where |
|---|---|---|
| state | one struct per page; `Clone + PartialEq + Debug`; data and view choices (selection, filter, open sheet), never a handle, a task or a clock | `crates/desk_state/src/<page>.rs` |
| action | one enum per page: a press, a reply from an effect, a delegate | same file |
| reducer | pure: `fn reduce(&mut State, Action) -> Effect<Action>` (a `Vec<Effect>` is accepted too) | same file |
| effect | **closures**, as TCA's `.run`: `Effect::run_with(label, \|deps, send\| async move { .. })`. It gets its dependencies in `deps` and sends actions through `send`. The reducer returns it and never runs it; the store does. | same file |
| client trait | one trait per backend area (`Containers`, `Images`, ...) | `desk_model` |
| fake | a client over the fake world | `crates/desk_fakes` |
| view | a GPUI view that reads state and sends actions | `crates/desk_ui/src/<page>/` |

An older version of this page said "effects are data, not closures". That was wrong against the code and against TCA: effects are
closures, and the reducer stays pure because the closure is only *run* by the store, with `Deps`.

## Rules

- **The reducer is pure.** It reads the action, changes the state, and returns an effect. It never calls a process, a socket, a file, the
  clock, a random source or the navigator, and never awaits. Time, ids, the date, the backend and page jumps go through `Deps` inside an
  effect.
- **Every long or repeating effect is cancellable by a typed id** (`CancelID`), and the page's disappear action cancels it. A search
  box debounces. A "latest wins" load uses `cancel_in_flight`.
- **One way only.** A view reads state and sends actions. It holds no copy of the data and calls no client. View-only things (hover,
  focus) stay in the view.
- **Errors are values.** A reply that can fail carries `Result<_, DeskError>`; the reducer turns it into state (a banner, a plain message
  with a recovery hint), never a panic.
- **Children talk up with `Delegate`, never by reaching into the parent.** A parent never reaches into a child's state; it sends the
  child an action.
- **Sheets and alerts are `Presents<..>`**, closed with `PresentationAction::Dismiss`; their effects stop when they close.
- **Optional detail panes use `if_let`, rows use `for_each`**; their effects stop when the child or row goes.
- **A page's effects end with the page.** The runner that carries them out stops them when its view is dropped (`EffectRunner`'s `Drop`),
  and in the root a page child that goes to `None` cancels its effects. A test counts what is left open after a round trip
  (`desk_fakes::open_streams()`, or `TcaStore::in_flight()`).
- **The clipboard and the browser are `deps.host`.** A reducer never copies or opens a link, and a state keeps no outbox for it
  (the older pages that do are listed in the T5 note of the fx2 report and move to `deps.host` as they are touched).
- **Why there is no target is the shell's to say.** `ShellState::no_target()` (loading, the machines could not be read, none exist,
  Colima is missing) goes to a page as `PageEnv::no_target`; the page draws the matching screen and its Try Again sends
  `NavigationRequest::reload_targets()` through the navigator.
- **Shared values are `Shared<T>`** (the selected target, settings): the shell makes one, every page state holds a clone of the handle
  and reads it with `.get()`. A page that must react to a change observes it with an effect.
- **Form fields use one `Binding` action** (`BindingAction<State>`), not one variant per field.
- **No GPUI in `desk_state`.** It depends on `desk_model` only. That is what makes a reducer testable without a window.
- **One page, one file pair.** `desk_state/src/<page>.rs` and `desk_ui/src/<page>/`. A jump to another page is `deps.navigator.open(..)`;
  the shell reducer handles it.
- **Targets.** Every effect that touches a machine names its target (local Colima, an SSH host, a kubeconfig context) in its fields, so a
  confirmation can show it.

## Tests

- **Exhaustive by default, as the Swift tests.** Use `TcaStore`: `store.send(action, |s| ..)` says exactly what changed; every action an
  effect sends is `store.receive(action, |s| ..)`ed in order; at the end nothing is left (`store.finish()`, or drop). A wrong
  expectation, an unreceived action or an effect still running fails with a readable message (a diff of the state).
- **Page-flow tests may turn it off:** `store.exhaustivity(Exhaustivity::Off)`, as `makeListStore` does in Swift; they read the state
  with `store.state()` and assert what the flow ends in.
- **Time is `TestClock`.** `Deps::test().with_test_clock()`, then `store.advance(d)`. No `sleep` in a test.
- **Dependencies are explicit.** `Deps::test().with_clients(world.clients())`; whatever a test does not set fails loudly when touched.
- **Views are proved by pictures and the test driver** (`castle_render`, `smoke-rs.py`), not by unit tests of layout.
- **Every test in `desk_state`, `desk_ui` and `desk_core` carries a case id** from a row of `docs/test-cases-*.md`: `case_<area>_<nn>_<what>`
  (for `CASE-<AREA>-<nn>`) or `<spec>_s<nn>_<what>` (for `<spec>-S<nn>`).
- A new client trait comes with its fake in the same change.
- The first helper `testing::TestStore` (runs every effect at once, not exhaustive; `send` is also `send_and_run`) still works for tests
  written before `TcaStore`. Do not use it in new tests; move a page's tests to `TcaStore` when the page is next touched.

## Reference

`crates/desk_state/tests/tca_reference.rs`: a slice of `FeatureContainers` (list load, stop and start with progress, delete with a
confirmation as `Presents<AlertState>`, a delegate to the shell, the shared target, events coalesced on the clock) with its Swift tests
(`ListActionTests`) translated one to one. Read it beside `Sources/FeatureContainers/ContainersFeature.swift`.

```rust
fn containers_reducer() -> impl Reducer<State = ContainersState, Action = Action> {
    Reduce::new(logic).presents_alert(|s| &mut s.alert, case_path!(Action::Alert))
}

let mut store = TcaStore::with_reducer(state, containers_reducer(), Deps::test().with_clients(world.clients()));
store.send(Action::DeleteTapped(id), |s| s.alert = Presents::some(alert));
store.send(Action::Alert(PresentationAction::Presented(AlertAction::ConfirmDelete(id))), |s| { s.alert = Presents::none(); .. });
store.receive(Action::ActionSucceeded { ids }, |s| { s.busy.clear(); s.is_loading = true; });
store.receive(Action::ListLoaded(Ok(list)), |s| { s.is_loading = false; s.containers = list; });
```
