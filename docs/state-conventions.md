# State conventions (Rust)

How the Rust app writes and tests its state. The Rust counterpart of [tca-conventions.md](tca-conventions.md): the same one-way data flow,
in plain Rust with no GPUI in the state layer. The crate arrows are checked by `Scripts/check-crate-layers.py`; the test names by
`Scripts/check-case-test-names-rs.py`.

## The pieces

| piece | what it is | where |
|---|---|---|
| state | one struct per page (`ContainersState`); `Clone + PartialEq + Debug`; holds data and view choices (selection, filter, open sheet), never a handle, a task or a clock | `crates/desk_state/src/<page>.rs` |
| action | one enum per page (`ContainersAction`); everything that can happen: a user press, a reply from an effect, a poll tick | same file |
| reducer | a pure `fn reduce(state: &mut State, action: Action) -> Vec<Effect>` | same file |
| effect | a plain value that says what the app should do next (`Effect::StartContainer { id }`); not a closure, not a future | same file |
| client trait | one trait per backend area (`DockerClient`, `KubeClient`, `ColimaClient`, ...); the app runs effects against it | `desk_model` or `desk_core` |
| fake | an implementation of a client trait over the fake world (`fixtures/worlds/*.json`) | `crates/desk_fakes` |
| view | a GPUI view that reads state and sends actions | `crates/desk_ui/src/<page>/` |

## Rules

- **The reducer is pure.** It reads the action, changes the state, and returns effects. It never calls a process, a socket, a file, the
  clock or a random source; it never awaits. The same state and action give the same result and the same effects, always.
- **Effects are data.** The reducer returns `Vec<Effect>`; it does not run them. The app (the composition root in `apps/colima_desk`)
  runs each effect against the client traits and sends the reply back as an action (`ContainersAction::Started(Result<(), DeskError>)`).
- **One way only.** A view reads state and sends actions. It holds no copy of the data and calls no client. View-only things (hover,
  focus) stay in the view.
- **Errors are values.** A reply that can fail carries `Result<_, DeskError>` in its action; the reducer turns it into state (a banner, a
  plain message with a recovery hint), never a panic.
- **No GPUI in `desk_state`.** It depends on `desk_model` and the client traits only. That is what makes a reducer testable without a window.
- **One page, one file pair.** `desk_state/src/<page>.rs` and `desk_ui/src/<page>/`. A page does not reach into another page's state; a jump
  to another page is an action the shell reducer handles.
- **Targets.** Every effect that touches a machine names its target (local Colima, an SSH host, a kubeconfig context) in its fields, so a
  confirmation can show it.

## Tests

- **Reducer tests need no window.** Build a state, call `reduce`, compare the new state and the returned effects with `assert_eq!`. No
  async runtime, no fake, no GPUI.
- **Effect tests run the effect on a fake.** The app's runner is tested against `desk_fakes` (`busy-20`, `two-machines`, `empty`, `errors`,
  `remote`): every client endpoint answers in `busy-20` and fails in `errors`.
- **Page tests are small flows.** A list of actions fed through the reducer and the runner on a fake, ending in the state a person would see.
- **Views are proved by pictures and the test driver** (`castle_render`, `smoke-rs.py`), not by unit tests of layout.
- **Every test in `desk_state`, `desk_ui` and `desk_core` carries a case id** from a row of `docs/test-cases-*.md`: `case_<area>_<nn>_<what>`
  (for `CASE-<AREA>-<nn>`) or `<spec>_s<nn>_<what>` (for `<spec>-S<nn>`). A helper that is not a case goes in the allow list of
  `Scripts/check-case-test-names-rs.py`.
- A new client trait comes with its fake in the same change; a reducer that needs a new effect adds the variant and a test that returns it.

## Example

```rust
// crates/desk_state/src/containers.rs
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ContainersState {
    pub rows: Vec<ContainerRow>,
    pub selected: Option<ContainerId>,
    pub banner: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContainersAction {
    Select(ContainerId),
    StartPressed,
    Started(Result<(), DeskError>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    StartContainer { id: ContainerId },
}

pub fn reduce(state: &mut ContainersState, action: ContainersAction) -> Vec<Effect> {
    match action {
        ContainersAction::Select(id) => { state.selected = Some(id); vec![] }
        ContainersAction::StartPressed => match state.selected.clone() {
            Some(id) => vec![Effect::StartContainer { id }],
            None => vec![],
        },
        ContainersAction::Started(Ok(())) => { state.banner = None; vec![] }
        ContainersAction::Started(Err(error)) => { state.banner = Some(error.message()); vec![] }
    }
}

#[test]
fn case_ctr_01_start_asks_for_the_selected_container() {
    let mut state = ContainersState::default();
    reduce(&mut state, ContainersAction::Select(ContainerId::new("web")));
    let effects = reduce(&mut state, ContainersAction::StartPressed);
    assert_eq!(effects, vec![Effect::StartContainer { id: ContainerId::new("web") }]);
}
```
