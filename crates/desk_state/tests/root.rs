// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The root's cases (docs/test-cases-skeleton.md, CASE-SKEL-12 to 17): the host client, the shared target reaching the pages, the root
//! composing the shell with the page on show, and the reason there is no target. Exhaustive `TcaStore` where the steps are few;
//! the page-flow test turns exhaustivity off, as the Swift `makeListStore` does.

use desk_model::*;
use desk_state::app::{root_reducer, RootAction, RootState};
use desk_state::commands::{self, CommandsAction, CommandsState};
use desk_state::containers::ContainersState;
use desk_state::deps::NavigationRequest;
use desk_state::images::{self, ImagesState};
use desk_state::kube::{KubeAction, KubeState, Section};
use desk_state::networks::{self, NetworksState};
use desk_state::shell::{NoTarget, ShellAction, ShellPage, ShellState, TargetsLoad};
use desk_state::volumes::{self, VolumesState};
use desk_state::{
    ConstantDate, Deps, Effect, Exhaustivity, HostRequest, Navigator, RecordingHost, Reduce,
    Reducer, Shared, TcaStore,
};
use std::sync::Arc;
use std::time::Duration;

fn world(name: &str) -> DeskClients {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn deps(name: &str) -> Deps {
    Deps::test()
        .with_clients(world(name))
        .with_test_clock()
        .with_date(Arc::new(ConstantDate(
            std::time::UNIX_EPOCH + Duration::from_secs(1_700_000_000),
        )))
        .with_navigator(Navigator::new())
}

fn colima() -> TargetId {
    TargetId::colima("default")
}

// -- the host client -----------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Default)]
struct Page {
    copied: u32,
}

#[derive(Clone, Debug, PartialEq)]
enum PageAction {
    CopyTapped(String),
    LinkTapped(String),
    Done,
}

#[test]
fn case_skel_12_an_effect_copies_and_opens_through_the_host_client() {
    let host = RecordingHost::new();
    let reducer = Reduce::new(|s: &mut Page, a: PageAction| match a {
        PageAction::CopyTapped(text) => Effect::run_with("copy", move |deps, send| async move {
            deps.host.copy(text);
            send.send(PageAction::Done);
        }),
        PageAction::LinkTapped(url) => Effect::run_with("open", move |deps, send| async move {
            deps.host.open_url(url);
            send.send(PageAction::Done);
        }),
        PageAction::Done => {
            s.copied += 1;
            Effect::none()
        }
    });
    let mut store = TcaStore::with_reducer(
        Page::default(),
        reducer,
        Deps::test().with_host(Arc::new(host.clone())),
    );
    store.send(PageAction::CopyTapped("abc123".into()), |_| {});
    store.receive(PageAction::Done, |s| s.copied = 1);
    store.send(
        PageAction::LinkTapped("http://localhost:8080".into()),
        |_| {},
    );
    store.receive(PageAction::Done, |s| s.copied = 2);
    store.finish();
    assert_eq!(
        host.requests(),
        vec![
            HostRequest::Copy("abc123".into()),
            HostRequest::OpenUrl("http://localhost:8080".into())
        ]
    );
    assert_eq!(host.copied(), vec!["abc123".to_string()]);
    assert_eq!(host.opened(), vec!["http://localhost:8080".to_string()]);
}

#[test]
#[should_panic(expected = "dependency `host` was used in a test but never set")]
fn case_skel_13_a_test_that_never_sets_the_host_fails_when_an_effect_touches_it() {
    let deps = Deps::test();
    let _ = &*deps.host; // what an effect does first
}

// -- the shared target reaches the pages ------------------------------------------------------------------------------------------

fn other() -> TargetId {
    TargetId::new("docker/ssh://deploy@prod-1")
}

/// A page that was opened and then sees the shell choose another target gets `TargetChanged` (the shell's handle is the page's).
fn target_reaches<S, A>(
    state: S,
    reducer: impl Reducer<State = S, Action = A>,
    open: A,
    handle: Shared<Option<TargetId>>,
) where
    S: Clone + PartialEq + std::fmt::Debug + 'static,
    A: PartialEq + std::fmt::Debug + Send + 'static,
    A: Clone,
{
    let mut store = TcaStore::with_reducer(state, reducer, deps("busy-20"));
    store.exhaustivity(Exhaustivity::Off);
    store.send(open, |_| {});
    store.skip_received();
    handle.set(Some(other())); // the shell's reducer writes it
    store.receive_where(|a| format!("{a:?}").starts_with("TargetChanged"), |_| {});
    store.skip_in_flight();
}

#[test]
fn case_skel_14_the_shared_target_reaches_images_volumes_networks_and_commands() {
    let handle = Shared::new(Some(colima()));
    target_reaches(
        ImagesState::new(handle.clone()),
        images::reducer(),
        images::Action::OnAppear,
        handle,
    );
    let handle = Shared::new(Some(colima()));
    target_reaches(
        VolumesState::new(handle.clone()),
        volumes::reducer(),
        volumes::Action::OnAppear,
        handle,
    );
    let handle = Shared::new(Some(colima()));
    target_reaches(
        NetworksState::new(handle.clone()),
        networks::reducer(),
        networks::Action::OnAppear,
        handle,
    );
    let handle = Shared::new(Some(colima()));
    target_reaches(
        CommandsState::new(handle.clone()),
        Reduce::new(commands::reduce),
        CommandsAction::OnAppear,
        handle,
    );
    let handle = Shared::new(Some(colima()));
    target_reaches(
        KubeState::new(handle.clone(), Section::Pods),
        desk_state::kube::reducer(),
        KubeAction::OnAppear,
        handle,
    );
}

#[test]
fn case_skel_14_a_page_that_has_gone_no_longer_hears_the_target() {
    let handle = Shared::new(Some(colima()));
    let mut store = TcaStore::with_reducer(
        ImagesState::new(handle.clone()),
        images::reducer(),
        deps("busy-20"),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(images::Action::OnAppear, |_| {});
    store.skip_received();
    assert!(store.in_flight().contains(&"target changed"));
    store.skip_in_flight(); // the page's runner is dropped
    handle.set(Some(other()));
    store.skip_received();
    assert!(store.in_flight().is_empty());
}

// -- the root ----------------------------------------------------------------------------------------------------------------------

fn root_store(name: &str) -> TcaStore<RootState, RootAction> {
    let mut store = TcaStore::with_reducer(RootState::default(), root_reducer(), deps(name));
    store.exhaustivity(Exhaustivity::Off);
    store
}

fn open_root(name: &str) -> TcaStore<RootState, RootAction> {
    let mut store = root_store(name);
    store.send(RootAction::OnAppear, |_| {});
    store.skip_received();
    store
}

#[test]
fn case_skel_15_the_root_hands_every_page_the_shells_one_handle() {
    // The pages' views build their state with the root's handle (`PageEnv::target_handle`): the shell choosing another target is
    // the page's own target at once, and the page hears it as `TargetChanged` (case_skel_14).
    let mut store = open_root("busy-20");
    let root = store.state();
    assert_eq!(root.shell.page, ShellPage::Containers);
    let page = ContainersState::new(root.shell.target.clone());
    let images = ImagesState::new(root.shell.target.clone());
    assert_eq!(page.target(), Some(colima()));
    assert_eq!(images.target.get(), Some(colima()));
    let second = store
        .state()
        .shell
        .targets
        .iter()
        .map(|t| t.connection.id())
        .find(|id| *id != colima())
        .expect("busy-20 has a second target");
    store.send(
        RootAction::Shell(ShellAction::SelectTarget(second.clone())),
        |_| {},
    );
    assert_eq!(page.target(), Some(second.clone()));
    assert_eq!(images.target.get(), Some(second));
    store.skip_in_flight();
}

#[test]
fn case_skel_15_the_root_leaves_nothing_of_a_page_running_across_page_round_trips() {
    // A page's effects belong to its view (its runner stops them when the view is dropped, `desk_ui/tests/runtime.rs`); the root runs
    // only the shell's own: the same few listeners however many pages were shown.
    let mut store = open_root("busy-20");
    store.send(
        RootAction::Shell(ShellAction::ShowPage(ShellPage::Images)),
        |_| {},
    );
    store.skip_received();
    let first = store.in_flight().len();
    for _ in 0..6 {
        for page in [
            ShellPage::Containers,
            ShellPage::Machines,
            ShellPage::Images,
        ] {
            store.send(RootAction::Shell(ShellAction::ShowPage(page)), |_| {});
            store.skip_received();
        }
    }
    assert_eq!(
        store.in_flight().len(),
        first,
        "running: {:?}",
        store.in_flight()
    );
    assert!(
        !store.in_flight().contains(&"docker events"),
        "running: {:?}",
        store.in_flight()
    );
    store.skip_in_flight();
}

#[test]
fn case_skel_15_the_window_starts_on_the_target_it_was_given_without_a_toast() {
    // `--target <id>`: chosen once, when the list is in and has it; a start, not a choice, so no "Showing ..." toast.
    let prod = other();
    let mut store = TcaStore::with_reducer(
        RootState::default().starting_on(Some(prod.clone())),
        root_reducer(),
        deps("remote"),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(RootAction::OnAppear, |_| {});
    store.skip_received();
    assert_eq!(store.state().shell.target_id(), Some(prod));
    assert_eq!(store.state().shell.toast, None);
    assert_eq!(store.state().start_target, None, "chosen once");
    store.skip_in_flight();

    // A target that is not in the list (a connection removed since the last run) is not chosen, and no other connection is either: the
    // window is that connection's (ia-S06) and its pages say it is gone (ia-S11).
    let mut store = TcaStore::with_reducer(
        RootState::default().starting_on(Some(TargetId::new("docker/ssh://gone@nowhere"))),
        root_reducer(),
        deps("remote"),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(RootAction::OnAppear, |_| {});
    store.skip_received();
    assert_eq!(store.state().shell.target_id(), None);
    let why = store.state().shell.no_target().expect("the pages say why");
    assert!(why
        .error()
        .unwrap()
        .message
        .contains("no longer in your connections"));
    // A machine is Colima's window, on that machine.
    let mut store = TcaStore::with_reducer(
        RootState::default().starting_on(Some(TargetId::colima("work"))),
        root_reducer(),
        deps("remote"),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(RootAction::OnAppear, |_| {});
    store.skip_received();
    assert_eq!(
        store.state().shell.target_id(),
        Some(TargetId::colima("work"))
    );
    assert_eq!(store.state().shell.toast, None);
    store.skip_in_flight();
}

#[test]
fn case_skel_15_an_empty_list_has_the_root_ask_colima_why() {
    // The root's own part, in the exhaustive style: the list comes back empty, the root sends ExplainNoTarget, Colima answers.
    let mut store = TcaStore::with_reducer(RootState::default(), root_reducer(), deps("empty"));
    store.send(RootAction::OnAppear, |_| {});
    store.receive(RootAction::Shell(ShellAction::Load), |s| {
        s.shell.load = TargetsLoad::Loading
    });
    // The answers of the list and of the Docker context come in either order: from here the cases say what the root adds.
    store.exhaustivity(Exhaustivity::Off);
    store.receive_where(
        |a| matches!(a, RootAction::Shell(ShellAction::Loaded(Ok(list))) if list.is_empty()),
        |_| {},
    );
    store.receive_where(
        |a| matches!(a, RootAction::Shell(ShellAction::ExplainNoTarget)),
        |_| {},
    );
    store.receive_where(
        |a| matches!(a, RootAction::Shell(ShellAction::NoTargetExplained(None))),
        |_| {},
    );
    assert_eq!(store.state().shell.no_target(), Some(NoTarget::NoMachine));
    store.skip_in_flight();
}

// -- why there is no target ----------------------------------------------------------------------------------------------------------

fn load_in(world_name: &str) -> ShellState {
    let mut store = TcaStore::with_reducer(RootState::default(), root_reducer(), deps(world_name));
    store.exhaustivity(Exhaustivity::Off);
    assert_eq!(store.state().shell.no_target(), Some(NoTarget::Loading));
    // The root loads the targets and, when the list is empty, asks Colima why by itself.
    store.send(RootAction::OnAppear, |_| {});
    store.skip_received();
    store.skip_in_flight();
    store.state().shell.clone()
}

#[test]
fn case_skel_16_no_target_says_why_in_the_error_empty_and_no_colima_worlds() {
    let state = load_in("busy-20");
    assert_eq!(state.no_target(), None, "a chosen target has no reason");
    assert!(state.target.get().is_some());

    let state = load_in("empty");
    assert_eq!(state.load, TargetsLoad::Loaded);
    assert_eq!(state.no_target(), Some(NoTarget::NoMachine));
    assert_eq!(state.no_target().unwrap().screen(), "no-machine");

    let state = load_in("no-colima");
    assert_eq!(
        state.no_target(),
        Some(NoTarget::NoColima),
        "{:?}",
        state.load
    );
    assert_eq!(state.no_target().unwrap().screen(), "no-colima");

    let state = load_in("error");
    assert!(
        matches!(state.no_target(), Some(NoTarget::MachinesFailed(_))),
        "{:?} {:?}",
        state.load,
        state.no_target()
    );
    let reason = state.no_target().unwrap();
    assert_eq!(reason.screen(), "machines-error");
    assert!(reason.error().is_some());
}

#[test]
fn case_skel_17_try_again_on_a_page_without_a_target_reads_the_targets_again() {
    // The page asks through the navigator; the shell reads the targets again and the list is loading until the answer.
    let navigator = Navigator::new();
    let mut store = TcaStore::with_reducer(
        ImagesState::new(Shared::new(None)),
        images::reducer(),
        Deps::test()
            .with_clients(world("error"))
            .with_test_clock()
            .with_navigator(navigator.clone()),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(images::Action::RefreshTapped, |_| {});
    store.skip_received();
    assert_eq!(navigator.opened().len(), 1);
    assert!(navigator.opened()[0].reload_targets);

    let mut shell = TcaStore::with_reducer(
        ShellState::default(),
        desk_state::shell::reducer(),
        deps("error"),
    );
    shell.exhaustivity(Exhaustivity::Off);
    shell.send(
        ShellAction::Navigate(NavigationRequest::reload_targets()),
        |_| {},
    );
    assert_eq!(shell.state().load, TargetsLoad::Loading);
    shell.receive_where(|a| matches!(a, ShellAction::Loaded(_)), |_| {});
    assert!(matches!(shell.state().load, TargetsLoad::Failed(_)));
    shell.skip_in_flight();
}
