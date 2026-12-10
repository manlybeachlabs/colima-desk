//! The reference port: a slice of `FeatureContainers` (list load, start/stop with progress, delete with a confirmation as
//! `Presents<AlertState>`, delegate to the shell, events coalesced on the clock) and its Swift tests translated one to one
//! (`Tests/FeatureContainersTests/ListActionTests.swift`, `ListSupport.swift`), exhaustive as the Swift `TestStore` is by default.
//! Case ids are in `docs/test-cases-state.md`.
//!
//! Swift idiom -> Rust idiom is in `docs/state-conventions.md`.

use desk_model::*;
use desk_state::app::Page;
use desk_state::deps::NavigationRequest;
use desk_state::{
    case_path, AlertState, ButtonRole, Deps, Effect, PresentationAction, Presents, Reduce,
    ReducerExt, Scope, Shared, TcaStore,
};
use futures_lite::future::block_on;
use std::collections::BTreeMap;
use std::time::Duration;

// ---- the feature (the Rust twin of ContainersFeature, cut down) ---------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct ContainersState {
    /// `@Shared(.selectedMachine)`: one value, also read by the shell.
    pub target: Shared<Option<TargetId>>,
    pub containers: Vec<Container>,
    pub is_loading: bool,
    pub has_loaded: bool,
    pub error: Option<DeskError>,
    pub selection: Option<String>,
    /// Containers with an action in flight, and which.
    pub busy: BTreeMap<String, ContainerAction>,
    /// `@Presents var alert`
    pub alert: Presents<AlertState<AlertAction>>,
    pub toast: Option<String>,
}

impl ContainersState {
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            target,
            containers: vec![],
            is_loading: false,
            has_loaded: false,
            error: None,
            selection: None,
            busy: BTreeMap::new(),
            alert: Presents::none(),
            toast: None,
        }
    }
    fn container(&self, id: &str) -> Option<&Container> {
        self.containers.iter().find(|c| c.id == id)
    }
}

/// What the page asks of the app root (`ContainersFeature.Delegate`).
#[derive(Clone, Debug, PartialEq)]
pub enum Delegate {
    Migrate,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AlertAction {
    ConfirmDelete(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    OnAppear,
    ListLoaded(Result<Vec<Container>, DeskError>),
    Selected(Option<String>),
    ContainerAction { id: String, action: ContainerAction },
    ActionSucceeded { ids: Vec<String> },
    ActionFailed { ids: Vec<String>, error: DeskError },
    DeleteTapped(String),
    Alert(PresentationAction<AlertAction>),
    CopyIdTapped(String),
    ToastDismissed,
    EventReceived,
    EventsReloadDue,
    MigrateTapped,
    OpenMachinesTapped,
    Delegate(Delegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Load,
    Toast,
    EventsReload,
}

const EVENTS_COALESCE: Duration = Duration::from_millis(400);
const TOAST_FOR: Duration = Duration::from_secs(2);

fn load(state: &mut ContainersState) -> Effect<Action> {
    let Some(target) = state.target.get() else {
        return Effect::none();
    };
    state.is_loading = true;
    Effect::run_with("load containers", move |deps, send| async move {
        send.send(Action::ListLoaded(
            deps.clients.containers.list(&target).await,
        ));
    })
    .cancellable(CancelID::Load, true)
}

fn logic(state: &mut ContainersState, action: Action) -> Effect<Action> {
    match action {
        Action::OnAppear | Action::EventsReloadDue => {
            if state.is_loading {
                return Effect::none();
            }
            load(state)
        }
        Action::ListLoaded(Ok(containers)) => {
            state.is_loading = false;
            state.has_loaded = true;
            state.error = None;
            state.containers = containers;
            Effect::none()
        }
        Action::ListLoaded(Err(error)) => {
            state.is_loading = false;
            state.error = Some(error);
            Effect::none()
        }
        Action::Selected(id) => {
            state.selection = id;
            Effect::none()
        }
        Action::ContainerAction { id, action } => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            state.busy.insert(id.clone(), action);
            Effect::run_with("container action", move |deps, send| async move {
                match deps.clients.containers.act(&target, &id, action).await {
                    Ok(()) => send.send(Action::ActionSucceeded { ids: vec![id] }),
                    Err(error) => send.send(Action::ActionFailed {
                        ids: vec![id],
                        error,
                    }),
                }
            })
        }
        Action::ActionSucceeded { ids } => {
            for id in ids {
                state.busy.remove(&id);
            }
            load(state) // the list is the truth: ask it again
        }
        Action::ActionFailed { ids, error } => {
            for id in ids {
                state.busy.remove(&id);
            }
            state.toast = Some(error.message.clone());
            load(state)
        }
        Action::DeleteTapped(id) => {
            let Some(c) = state.container(&id) else {
                return Effect::none();
            };
            let alert = AlertState::new(format!("Delete {}?", c.name))
                .button("Cancel", ButtonRole::Cancel, None)
                .button(
                    "Delete",
                    ButtonRole::Destructive,
                    Some(AlertAction::ConfirmDelete(id.clone())),
                );
            state.alert.present(alert);
            Effect::none()
        }
        // The alert closes after this (`presents_alert`).
        Action::Alert(PresentationAction::Presented(AlertAction::ConfirmDelete(id))) => {
            let Some(target) = state.target.get() else {
                return Effect::none();
            };
            // Select the next row, as the Swift reducer does.
            if state.selection.as_deref() == Some(id.as_str()) {
                let i = state
                    .containers
                    .iter()
                    .position(|c| c.id == id)
                    .unwrap_or(0);
                state.selection = state.containers.get(i + 1).map(|c| c.id.clone());
            }
            state.busy.insert(id.clone(), ContainerAction::Stop);
            Effect::run_with("remove container", move |deps, send| async move {
                match deps.clients.containers.remove(&target, &id, true).await {
                    Ok(()) => send.send(Action::ActionSucceeded { ids: vec![id] }),
                    Err(error) => send.send(Action::ActionFailed {
                        ids: vec![id],
                        error,
                    }),
                }
            })
        }
        Action::Alert(PresentationAction::Dismiss) => Effect::none(),
        Action::CopyIdTapped(_) => {
            state.toast = Some("Copied".into());
            Effect::run_with("toast timeout", |deps, send| async move {
                deps.clock.sleep(TOAST_FOR).await;
                send.send(Action::ToastDismissed);
            })
            .cancellable(CancelID::Toast, true)
        }
        Action::ToastDismissed => {
            state.toast = None;
            Effect::none()
        }
        // Coalesce: a burst of events reloads once, after a quiet moment.
        Action::EventReceived => Effect::run_with("events quiet", |deps, send| async move {
            deps.clock.sleep(EVENTS_COALESCE).await;
            send.send(Action::EventsReloadDue);
        })
        .cancellable(CancelID::EventsReload, true),
        Action::MigrateTapped => Effect::send(Action::Delegate(Delegate::Migrate)),
        Action::OpenMachinesTapped => {
            let target = state.target.get();
            Effect::fire_and_forget("open machines", move |deps| async move {
                let mut request = NavigationRequest::page(Page::Machines);
                request.target = target;
                deps.navigator.open(request);
            })
        }
        Action::Delegate(_) => Effect::none(),
    }
}

fn containers_reducer() -> impl desk_state::Reducer<State = ContainersState, Action = Action> {
    Reduce::new(logic).presents_alert(|s| &mut s.alert, case_path!(Action::Alert))
}

// ---- the shell above it: Scope, delegate, shared target ------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct ShellState {
    pub target: Shared<Option<TargetId>>,
    pub containers: ContainersState,
    pub migrate_sheet_open: bool,
}
impl Default for ShellState {
    fn default() -> Self {
        Self::new()
    }
}
impl ShellState {
    pub fn new() -> Self {
        let target = Shared::new(None);
        Self {
            containers: ContainersState::new(target.clone()),
            target,
            migrate_sheet_open: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ShellAction {
    SelectTarget(TargetId),
    Containers(Action),
}

fn shell_reducer() -> impl desk_state::Reducer<State = ShellState, Action = ShellAction> {
    Scope::new(
        |s: &mut ShellState| &mut s.containers,
        case_path!(ShellAction::Containers),
        containers_reducer(),
    )
    .then(Reduce::new(
        |state: &mut ShellState, action: ShellAction| {
            match action {
                ShellAction::SelectTarget(id) => state.target.set(Some(id)),
                // The child asked the app root to open the sheet.
                ShellAction::Containers(Action::Delegate(Delegate::Migrate)) => {
                    state.migrate_sheet_open = true
                }
                ShellAction::Containers(_) => {}
            }
            Effect::none()
        },
    ))
}

// ---- the tests (the Swift ones beside them) ------------------------------------------------------------------------------------

fn world(name: &str) -> DeskClients {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn default_target() -> Shared<Option<TargetId>> {
    Shared::new(Some(TargetId::colima("default")))
}

fn make_store(name: &str) -> (TcaStore<ContainersState, Action>, DeskClients) {
    let clients = world(name);
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_navigator(Default::default());
    let store = TcaStore::with_reducer(
        ContainersState::new(default_target()),
        containers_reducer(),
        deps,
    );
    (store, clients)
}

fn list_now(clients: &DeskClients) -> Vec<Container> {
    block_on(clients.containers.list(&TargetId::colima("default"))).unwrap()
}

fn id_of(list: &[Container], name: &str) -> String {
    list.iter()
        .find(|c| c.name == name)
        .map(|c| c.id.clone())
        .unwrap_or_else(|| format!("missing-{name}"))
}

/// Swift `load(store)`: `store.send(.onAppear)`, `store.receive(\.listLoaded)`.
fn load_list(
    store: &mut TcaStore<ContainersState, Action>,
    clients: &DeskClients,
) -> Vec<Container> {
    let list = list_now(clients);
    let expected = list.clone();
    store.send(Action::OnAppear, |s| s.is_loading = true);
    store.receive(Action::ListLoaded(Ok(list.clone())), move |s| {
        s.is_loading = false;
        s.has_loaded = true;
        s.containers = expected;
    });
    list
}

#[test]
fn case_tca_01_list_load_sends_then_receives_the_list() {
    let (mut store, clients) = make_store("busy-20");
    let list = load_list(&mut store, &clients);
    assert_eq!(list.len(), 20);
    store.finish();
}

#[test]
fn case_tca_02_a_failed_list_keeps_the_error() {
    let (mut store, clients) = make_store("error");
    let error = block_on(clients.containers.list(&TargetId::colima("default"))).unwrap_err();
    store.send(Action::OnAppear, |s| s.is_loading = true);
    store.receive(Action::ListLoaded(Err(error.clone())), |s| {
        s.is_loading = false;
        s.error = Some(error.clone());
    });
    store.finish();
}

#[test]
fn case_tca_03_stop_and_start_with_progress() {
    // CASE_CTRLIST_09_stopStart
    let (mut store, clients) = make_store("busy-20");
    let list = load_list(&mut store, &clients);
    let web = id_of(&list, "shop-web-1");

    store.send(
        Action::ContainerAction {
            id: web.clone(),
            action: ContainerAction::Stop,
        },
        |s| {
            s.busy.insert(web.clone(), ContainerAction::Stop);
        },
    );
    store.receive(
        Action::ActionSucceeded {
            ids: vec![web.clone()],
        },
        |s| {
            s.busy.clear();
            s.is_loading = true;
        },
    );
    let after = list_now(&clients);
    store.receive(Action::ListLoaded(Ok(after.clone())), |s| {
        s.is_loading = false;
        s.containers = after.clone();
    });
    assert_eq!(
        store.state().container(&web).unwrap().state,
        ContainerState::Exited
    );

    store.send(
        Action::ContainerAction {
            id: web.clone(),
            action: ContainerAction::Start,
        },
        |s| {
            s.busy.insert(web.clone(), ContainerAction::Start);
        },
    );
    store.receive(
        Action::ActionSucceeded {
            ids: vec![web.clone()],
        },
        |s| {
            s.busy.clear();
            s.is_loading = true;
        },
    );
    let after = list_now(&clients);
    store.receive(Action::ListLoaded(Ok(after.clone())), |s| {
        s.is_loading = false;
        s.containers = after.clone();
    });
    assert_eq!(
        store.state().container(&web).unwrap().state,
        ContainerState::Running
    );
    store.finish();
}

#[test]
fn case_tca_04_delete_asks_first_cancel_keeps_confirm_removes() {
    // CASE_CTRLIST_11_deleteConfirm
    let (mut store, clients) = make_store("busy-20");
    let list = load_list(&mut store, &clients);
    let web = id_of(&list, "shop-web-1");
    let next = list
        .iter()
        .position(|c| c.id == web)
        .map(|i| list[i + 1].id.clone());
    store.send(Action::Selected(Some(web.clone())), |s| {
        s.selection = Some(web.clone())
    });

    let title = format!("Delete {}?", "shop-web-1");
    let alert = |id: &str| {
        AlertState::new(title.clone())
            .button("Cancel", ButtonRole::Cancel, None)
            .button(
                "Delete",
                ButtonRole::Destructive,
                Some(AlertAction::ConfirmDelete(id.to_string())),
            )
    };
    store.send(Action::DeleteTapped(web.clone()), |s| {
        s.alert = Presents::some(alert(&web))
    });
    assert_eq!(
        store.state().alert.as_ref().unwrap().title,
        "Delete shop-web-1?"
    );
    store.send(Action::Alert(PresentationAction::Dismiss), |s| {
        s.alert = Presents::none()
    });
    assert_eq!(store.state().containers.len(), 20);

    store.send(Action::DeleteTapped(web.clone()), |s| {
        s.alert = Presents::some(alert(&web))
    });
    store.send(
        Action::Alert(PresentationAction::Presented(AlertAction::ConfirmDelete(
            web.clone(),
        ))),
        |s| {
            s.alert = Presents::none();
            s.selection = next.clone();
            s.busy.insert(web.clone(), ContainerAction::Stop);
        },
    );
    store.receive(
        Action::ActionSucceeded {
            ids: vec![web.clone()],
        },
        |s| {
            s.busy.clear();
            s.is_loading = true;
        },
    );
    let after = list_now(&clients);
    store.receive(Action::ListLoaded(Ok(after.clone())), |s| {
        s.is_loading = false;
        s.containers = after.clone();
    });
    assert_eq!(store.state().containers.len(), 19);
    assert!(store.state().container(&web).is_none());
    // Nothing selected: nothing to delete (the Swift test sends .deleteSelectedTapped; here an unknown id does nothing).
    store.send(Action::DeleteTapped("not-there".into()), |_| {});
    assert!(!store.state().alert.is_presented());
    store.finish();
}

#[test]
fn case_tca_05_copy_id_shows_a_toast_that_the_clock_takes_away() {
    // CASE_CTRLIST_12_copyID, with a TestClock instead of ImmediateClock
    let (mut store, _clients) = make_store("busy-20");
    store.send(Action::CopyIdTapped("abc".into()), |s| {
        s.toast = Some("Copied".into())
    });
    store.advance(Duration::from_secs(1));
    assert_eq!(store.state().toast.as_deref(), Some("Copied"), "not yet");
    store.advance(Duration::from_secs(1));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    store.finish();
}

#[test]
fn case_tca_06_a_burst_of_events_reloads_once() {
    let (mut store, clients) = make_store("busy-20");
    load_list(&mut store, &clients);
    for _ in 0..3 {
        store.send(Action::EventReceived, |_| {});
        store.advance(Duration::from_millis(100)); // the next event comes before the quiet time: the earlier wait is cancelled
    }
    store.advance(Duration::from_millis(400));
    // Three events, one reload.
    store.receive(Action::EventsReloadDue, |s| s.is_loading = true);
    let fresh = list_now(&clients);
    store.receive(Action::ListLoaded(Ok(fresh)), |s| s.is_loading = false);
    store.finish();
}

#[test]
fn case_tca_07_open_machines_goes_through_the_navigator() {
    let navigator = desk_state::Navigator::new();
    let deps = Deps::test()
        .with_clients(world("busy-20"))
        .with_navigator(navigator.clone());
    let mut store = TcaStore::with_reducer(
        ContainersState::new(default_target()),
        containers_reducer(),
        deps,
    );
    store.send(Action::OpenMachinesTapped, |_| {});
    store.finish();
    assert_eq!(
        navigator.opened(),
        vec![NavigationRequest::page(Page::Machines).with_target(TargetId::colima("default"))]
    );
}

#[test]
fn case_tca_08_a_child_delegates_to_the_shell() {
    let deps = Deps::test().with_clients(world("busy-20"));
    let mut store = TcaStore::with_reducer(ShellState::new(), shell_reducer(), deps);
    store.send(ShellAction::Containers(Action::MigrateTapped), |_| {});
    store.receive(
        ShellAction::Containers(Action::Delegate(Delegate::Migrate)),
        |s| s.migrate_sheet_open = true,
    );
    store.finish();
}

#[test]
fn case_tca_09_the_shell_and_the_page_read_the_same_target() {
    let deps = Deps::test().with_clients(world("busy-20"));
    let mut store = TcaStore::with_reducer(ShellState::new(), shell_reducer(), deps);
    let id = TargetId::colima("default");
    // One write by the shell; the page's own handle shows it too (the expectation sets the shell's, which is the same value).
    store.send(ShellAction::SelectTarget(id.clone()), |s| {
        s.target.set(Some(id.clone()))
    });
    assert_eq!(store.state().containers.target.get(), Some(id.clone()));
    store.send(ShellAction::Containers(Action::OnAppear), |s| {
        s.containers.is_loading = true
    });
    let list = list_now(
        &desk_fakes::World::load("busy-20")
            .unwrap()
            .with_delay(Duration::ZERO)
            .clients(),
    );
    store.receive(
        ShellAction::Containers(Action::ListLoaded(Ok(list.clone()))),
        |s| {
            s.containers.is_loading = false;
            s.containers.has_loaded = true;
            s.containers.containers = list.clone();
        },
    );
    store.finish();
}
