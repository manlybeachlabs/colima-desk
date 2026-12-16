//! The shell's cases (docs/test-cases-shell.md CASE-SHELL-60..67, docs/test-cases-targets.md CASE-TGT-01..06), on the fake worlds,
//! with the exhaustive `TcaStore`: every `send` says what changed, every action an effect sends is `receive`d, as the Swift
//! `ShellFeatureTests` (`Tests/FeatureShellTests`) do with their `TestStore`.
//!
//! The store is the root's: `RootState` and `root_reducer`, the reducer the window runs (`desk_ui::Shell`). `Store` below sends the
//! shell's actions through the root and shows the shell's state to the expectations, so each case reads as the shell's own.

use desk_model::*;
use desk_state::app::{root_reducer, Page, RootAction, RootState};
use desk_state::deps::NavigationRequest;
use desk_state::shell::{
    self, dot_of, reachability_words, Badges, ConnId, DockerChip, DockerPopoverAction,
    DockerPopoverDelegate, DockerPopoverState, DockerTarget, DotTone, PickerAction, PickerDelegate,
    PickerState, ShellAction, ShellDelegate, ShellPage, ShellState, TargetGroup, TargetsLoad,
};
use desk_state::{Deps, Exhaustivity, PresentationAction, Presents, Shared, TcaStore};
use futures_lite::future::block_on;
use std::time::Duration;

/// The date of the fake worlds: 2026-12-01 09:00 UTC.
fn world_date() -> std::sync::Arc<dyn desk_state::DateClient> {
    std::sync::Arc::new(desk_state::ConstantDate(
        std::time::UNIX_EPOCH + Duration::from_secs(1_796_115_600),
    ))
}

/// The root's store, spoken to in the shell's actions and states.
struct Store(TcaStore<RootState, RootAction>);

impl Store {
    fn new(deps: Deps) -> Self {
        Store(TcaStore::with_reducer(
            RootState::default(),
            root_reducer(),
            deps,
        ))
    }
    fn state(&self) -> &ShellState {
        &self.0.state().shell
    }
    fn send(&mut self, action: ShellAction, expected: impl FnOnce(&mut ShellState)) {
        self.0
            .send(RootAction::Shell(action), |s| expected(&mut s.shell));
    }
    fn receive(&mut self, action: ShellAction, expected: impl FnOnce(&mut ShellState)) {
        self.0
            .receive(RootAction::Shell(action), |s| expected(&mut s.shell));
    }
    fn receive_where(
        &mut self,
        matches: impl Fn(&ShellAction) -> bool,
        expected: impl FnOnce(&mut ShellState),
    ) {
        self.0.receive_where(
            |a| matches!(a, RootAction::Shell(a) if matches(a)),
            |s| expected(&mut s.shell),
        );
    }
    fn deps(&self) -> &Deps {
        self.0.deps()
    }
    fn exhaustivity(&mut self, e: Exhaustivity) -> &mut Self {
        self.0.exhaustivity(e);
        self
    }
    fn advance(&mut self, by: Duration) {
        self.0.advance(by);
    }
    fn finish(&mut self) {
        self.0.finish();
    }
    fn skip_received(&mut self) {
        self.0.skip_received();
    }
    fn skip_in_flight(&mut self) {
        self.0.skip_in_flight();
    }
}

fn clients(world: &str) -> DeskClients {
    desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn new_store(world: &str) -> (Store, DeskClients) {
    let clients = clients(world);
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_date(world_date())
        .with_navigator(Default::default());
    (Store::new(deps), clients)
}

fn expected_badges(clients: &DeskClients, state: &ShellState) -> Badges {
    let mut b = Badges::default();
    if let Some(t) = state.target_id() {
        if state.capabilities().is_some_and(|c| c.containers) {
            b.unhealthy_containers = block_on(clients.containers.list(&t))
                .map(|l| {
                    l.iter()
                        .filter(|c| c.health == ContainerHealth::Unhealthy)
                        .count() as u32
                })
                .unwrap_or(0);
        }
        if state.capabilities().is_some_and(|c| c.kubernetes) || state.picked_machine().is_some() {
            let now = Timestamp::from(world_date().now());
            b.pods_failing = block_on(clients.kube.pods(&t, None))
                .map(|l| desk_state::kube_more::failing_count(&l, now) as u32)
                .unwrap_or(0);
        }
    }
    b
}

/// What the window does when it opens: `Load`, then the answers of the targets, the Docker context and the badges.
/// The page-jump listener stays running (as in the app), so the store is told to leave it.
fn opened(world: &str) -> (Store, DeskClients) {
    let (mut store, clients) = new_store(world);
    let targets = block_on(clients.connections.list());
    let docker = block_on(clients.system.docker_contexts())
        .ok()
        .map(|c| DockerTarget::of_contexts(&c));
    store.send(ShellAction::Load, |_| {});
    let want = targets.clone().unwrap_or_default();
    let ok = targets.is_ok();
    let failed = targets.clone().err();
    store.receive(ShellAction::Loaded(targets), |s| {
        if let Some(e) = failed.clone() {
            s.load = TargetsLoad::Failed(e);
        } else {
            s.load = TargetsLoad::Loaded;
            s.targets = want.clone();
            s.target.set(shell::first_choice(&want));
        }
    });
    store.receive(ShellAction::DockerRead(docker.clone()), |s| {
        if let Some(d) = docker.clone() {
            s.docker = d;
        }
    });
    if ok && store.state().target_id().is_some() {
        let b = expected_badges(&clients, store.state());
        store.receive(ShellAction::BadgesLoaded(b), |s| s.badges = b);
    }
    store.skip_in_flight();
    store.skip_received();
    (store, clients)
}

/// The window of `conn` on `world`, its list read (ia-S06: a window per connection).
fn opened_on(world: &str, conn: ConnId) -> (Store, DeskClients) {
    let clients = clients(world);
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_date(world_date())
        .with_navigator(Default::default());
    let mut root = RootState::default();
    root.shell = root.shell.locked_to(conn);
    let mut store = Store(TcaStore::with_reducer(root, root_reducer(), deps));
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::Load, |_| {});
    store.skip_received();
    (store, clients)
}

fn host() -> (Store, DeskClients) {
    opened_on("remote", ConnId::Target(ssh()))
}

fn work() -> TargetId {
    TargetId::colima("work")
}

fn ssh() -> TargetId {
    TargetId::new("docker/ssh://deploy@prod-1")
}

fn kind_cluster() -> TargetId {
    TargetId::new("kube/kind-dev")
}

#[test]
fn case_shell_60_the_connections_group_has_a_row_per_host_and_cluster() {
    let (store, _) = opened("remote");
    let s = store.state();
    assert!(s.connection_rows().count() > 0);
    for t in s.connection_rows() {
        assert_ne!(TargetGroup::of(&t.connection.kind), TargetGroup::Machine);
    }
    let down = s
        .connection_rows()
        .find(|t| {
            !t.reachability.is_reachable() && !matches!(t.reachability, Reachability::Connecting)
        })
        .expect("the remote world has an unreachable target");
    assert_eq!(dot_of(down), DotTone::Orange);
    assert!(!reachability_words(down).is_empty());
    assert!(s.in_group(TargetGroup::Machine).count() >= 1);
}

#[test]
fn case_shell_61_digits_reach_the_pages_the_swift_app_gives_them_and_ctrl_comma_is_settings() {
    // Swift (Commands.swift): 1 to 9 in sidebar order; Connections, which Swift has not, takes the next free key, 0.
    let ids = [
        "containers",
        "volumes",
        "images",
        "networks",
        "pods",
        "services",
        "machines",
        "monitor",
        "commands",
    ];
    for (i, id) in ids.into_iter().enumerate() {
        assert_eq!(ShellPage::for_digit(i as u8 + 1).unwrap().id(), id);
    }
    assert_eq!(ShellPage::for_digit(0), Some(ShellPage::Connections));
    assert_eq!(ShellPage::for_digit(10), None);
    let (mut store, _) = opened("busy-20");
    store.send(ShellAction::ShowPage(ShellPage::Settings), |s| {
        s.page = ShellPage::Settings
    });
    for p in ShellPage::NUMBERED {
        assert_eq!(ShellPage::from_id(p.id()), Some(p));
    }
    store.finish();
}

#[test]
fn case_shell_62_the_engine_picker_lists_this_computers_engines_only() {
    let (mut store, _) = opened("remote");
    assert_eq!(store.state().selected_name(), Some("default"));
    assert!(!store.state().chip_open());
    store.send(ShellAction::PickerTapped, |s| {
        s.picker = Presents::some(PickerState::default())
    });
    // The picker is the level below the connection: the engines of this computer, never a host or a cluster.
    let engines: Vec<_> = store
        .state()
        .computer_engines()
        .map(|t| TargetGroup::of(&t.connection.kind))
        .collect();
    assert!(!engines.is_empty());
    assert!(engines.iter().all(|g| *g == TargetGroup::Machine));
    assert!(store.state().in_group(TargetGroup::Host).count() > 0);
    assert!(store
        .state()
        .computer_engines()
        .all(|t| shell::ConnKind::of(&t.connection.kind) == shell::ConnKind::Computer));
    store.send(ShellAction::Picker(PresentationAction::Dismiss), |s| {
        s.picker = Presents::none()
    });
    store.finish();
}

#[test]
fn case_shell_63_switching_the_chip_changes_the_target_every_page_reads() {
    let (mut store, clients) = opened("remote");
    // The shell's handle is the one every page state holds: a page reads the new target without being told.
    let page_view: Shared<Option<TargetId>> = store.state().target.clone();
    assert_eq!(page_view.get(), Some(TargetId::colima("default")));
    store.send(ShellAction::PickerTapped, |s| {
        s.picker = Presents::some(PickerState::default())
    });
    store.send(
        ShellAction::Picker(PresentationAction::Presented(PickerAction::Picked(work()))),
        |_| {},
    );
    store.receive(
        ShellAction::Picker(PresentationAction::Presented(PickerAction::Delegate(
            PickerDelegate::Picked(work()),
        ))),
        |s| {
            s.picker = Presents::none();
            s.target.set(Some(work()));
            s.last_machine = Some(work());
            s.badges = Badges::default();
            s.toast = Some("Showing work".into());
        },
    );
    assert_eq!(page_view.get(), Some(work()));
    assert_eq!(store.state().selected_name(), Some("work"));
    let b = expected_badges(&clients, store.state());
    store.receive(ShellAction::BadgesLoaded(b), |s| s.badges = b);
    // The toast goes by the clock.
    store.advance(Duration::from_secs(shell::TOAST_SECONDS));
    store.receive(ShellAction::DismissToast, |s| s.toast = None);
    // The same choice again changes nothing and says nothing new; a target of another connection is not this window's (ia-S06).
    store.send(ShellAction::SelectTarget(work()), |_| {});
    store.send(ShellAction::SelectTarget(ssh()), |_| {});
    // An id that is not a target is ignored.
    store.send(
        ShellAction::SelectTarget(TargetId::new("docker/ssh://nope")),
        |_| {},
    );
    store.finish();
}

#[test]
fn case_shell_63_the_page_stays_when_the_connection_changes() {
    // shell-S78, with a window per connection (ia-S12): the page that was open stays whatever machine is picked.
    let (mut store, _) = opened("remote");
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::SelectTarget(work()), |_| {});
    assert_eq!(store.state().page, ShellPage::Containers);
    store.send(ShellAction::ShowPage(ShellPage::Images), |_| {});
    store.send(
        ShellAction::SelectTarget(TargetId::colima("default")),
        |_| {},
    );
    assert_eq!(store.state().page, ShellPage::Images);
    // A cluster's window on a Docker page opens with its notice (shell-S71).
    let (mut cluster, _) = opened_on("remote", ConnId::Target(kind_cluster()));
    cluster.send(ShellAction::ShowPage(ShellPage::Containers), |_| {});
    assert_eq!(cluster.state().page, ShellPage::Containers);
    assert!(
        cluster.state().notice().is_some(),
        "a cluster has no Docker"
    );
}

#[test]
fn case_shell_64_loading_failing_and_empty_target_lists_have_a_state() {
    let mut store = Store::new(
        Deps::test()
            .with_clients(clients("busy-20"))
            .with_test_clock()
            .with_date(world_date())
            .with_navigator(Default::default()),
    );
    assert_eq!(store.state().load, TargetsLoad::Loading);
    assert_eq!(store.state().selected_name(), None);
    // A failed list keeps its error; Try Again loads again.
    let e = DeskError::colima_not_installed();
    store.send(ShellAction::Loaded(Err(e.clone())), |s| {
        s.load = TargetsLoad::Failed(e.clone())
    });
    // With a failed list the picker still opens, to say so and offer Try Again.
    store.send(ShellAction::PickerTapped, |s| {
        s.picker = Presents::some(PickerState::default())
    });
    store.send(ShellAction::Picker(PresentationAction::Dismiss), |s| {
        s.picker = Presents::none()
    });
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::Load, |s| s.load = TargetsLoad::Loading);
    store.skip_received();
    store.skip_in_flight();
    store.exhaustivity(Exhaustivity::On);
    drop(store);
    // No target at all: the picker opens and says so (New Machine… goes to Machines).
    let mut store = Store::new(
        Deps::test()
            .with_clients(clients("empty"))
            .with_test_clock()
            .with_date(world_date()),
    );
    store.send(ShellAction::Loaded(Ok(vec![])), |s| {
        s.load = TargetsLoad::Loaded
    });
    // The root asks Colima why the list is empty (the machines list answers: there is none).
    store.receive(ShellAction::ExplainNoTarget, |_| {});
    store.receive(ShellAction::NoTargetExplained(None), |s| {
        s.colima_check = Some(None)
    });
    store.send(ShellAction::PickerTapped, |s| {
        s.picker = Presents::some(PickerState::default())
    });
    assert_eq!(store.state().target_id(), None);
    // While the list is still loading there is nothing to say yet: the picker stays shut.
    let mut loading = Store::new(Deps::test());
    loading.send(ShellAction::PickerTapped, |_| {});
    assert!(!loading.state().chip_open());
    store.finish();
}

#[test]
fn case_shell_65_choosing_a_connection_names_it_and_choosing_it_again_says_nothing() {
    // With a window per connection the choice inside the window is the machine (ia-S12); another connection opens its own window
    // (ia-S07, case_ia_05).
    let (mut store, _) = opened("remote");
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::SelectTarget(work()), |_| {});
    assert_eq!(store.state().target_id(), Some(work()));
    assert_eq!(store.state().toast.as_deref(), Some("Showing work"));
    store.send(ShellAction::DismissToast, |_| {});
    store.send(ShellAction::SelectTarget(work()), |_| {});
    store.send(ShellAction::Choose(ConnId::Computer), |_| {});
    assert_eq!(
        store.state().toast,
        None,
        "the connection on show: nothing is said"
    );
}

#[test]
fn case_shell_66_the_sidebar_folds_and_comes_back_and_no_row_is_dimmed() {
    let (mut store, _) = opened("remote");
    store.send(ShellAction::ToggleSidebar, |s| s.sidebar_open = false);
    store.send(ShellAction::ToggleSidebar, |s| s.sidebar_open = true);
    assert!(store.state().page_notice(ShellPage::Containers).is_none());
    let (store, _) = host();
    let s = store.state();
    // A host has no machine life cycle and no cluster: the pages open and say so (shell-S71); the others have nothing to say.
    assert!(s.page_notice(ShellPage::Machines).is_some());
    assert!(s.page_notice(ShellPage::Pods).is_some());
    assert!(s.page_notice(ShellPage::Settings).is_none());
}

#[test]
fn case_shell_67_a_toast_goes_after_its_time_and_a_new_one_replaces_it() {
    let (mut store, clients) = opened("remote");
    store.send(ShellAction::SelectTarget(work()), |s| {
        s.target.set(Some(work()));
        s.last_machine = Some(work());
        s.badges = Badges::default();
        s.toast = Some("Showing work".into());
    });
    // A second choice before the first toast is over: its timer is cancelled, the new line stays its full time.
    store.advance(Duration::from_secs(2));
    let b = expected_badges(&clients, store.state());
    store.receive(ShellAction::BadgesLoaded(b), |s| s.badges = b);
    store.send(
        ShellAction::SelectTarget(TargetId::colima("default")),
        |s| {
            s.target.set(Some(TargetId::colima("default")));
            s.last_machine = Some(TargetId::colima("default"));
            s.toast = Some("Showing default".into());
        },
    );
    let b = expected_badges(&clients, store.state());
    store.receive(ShellAction::BadgesLoaded(b), |s| s.badges = b);
    store.advance(Duration::from_secs(2));
    assert_eq!(store.state().toast.as_deref(), Some("Showing default"));
    store.advance(Duration::from_secs(1));
    store.receive(ShellAction::DismissToast, |s| s.toast = None);
    store.skip_received();
    store.finish();
}

#[test]
fn case_shell_13_the_containers_badge_counts_the_unhealthy_containers() {
    let (store, clients) = opened("busy-20");
    let unhealthy = block_on(clients.containers.list(&TargetId::colima("default")))
        .unwrap()
        .iter()
        .filter(|c| c.health == ContainerHealth::Unhealthy)
        .count() as u32;
    assert_eq!(store.state().badge(ShellPage::Containers), unhealthy);
    assert_eq!(store.state().badge(ShellPage::Volumes), 0);
}

#[test]
fn case_shell_14_the_machines_badge_counts_the_machines_in_error() {
    // Read off the list of targets: a machine in error is an unreachable machine that is not merely stopped.
    let (store, clients) = opened("busy-20");
    let errors = block_on(clients.machines.list())
        .unwrap()
        .iter()
        .filter(|m| m.status == MachineStatus::Error)
        .count() as u32;
    assert_eq!(store.state().badge(ShellPage::Machines), errors);
}

#[test]
fn case_shell_15_the_pods_badge_counts_failing_pods() {
    let (store, clients) = opened("k8s-on");
    let t = store.state().target_id().unwrap();
    let now = Timestamp::from(world_date().now());
    let failing = block_on(clients.kube.pods(&t, None))
        .unwrap_or_default()
        .iter()
        .filter(|p| desk_state::kube_more::is_failing(p, now))
        .count() as u32;
    assert_eq!(store.state().badge(ShellPage::Pods), failing);
}

#[test]
fn case_shell_16_a_page_jump_through_the_navigator_shows_the_page_and_the_target() {
    let (mut store, _) = new_store("remote");
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::Load, |_| {});
    store.skip_received();
    let request = NavigationRequest::page(Page::Images).with_target(work());
    store.send(ShellAction::Navigate(request), |_| {});
    assert_eq!(store.state().page, ShellPage::Images);
    assert_eq!(store.state().target_id(), Some(work()));
    // A target of another connection asks the app for that connection's window, on that page (ia-S07).
    let request = NavigationRequest::page(Page::Volumes).with_target(ssh());
    store.send(ShellAction::Navigate(request), |_| {});
    store.receive(
        ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn: ConnId::Target(ssh()),
            page: Some(ShellPage::Volumes),
        }),
        |_| {},
    );
    assert_eq!(store.state().page, ShellPage::Images);
    // Kubernetes lands on Services for `services/…`, any other request on Pods (Swift CASE_SHELL_17).
    store.send(
        ShellAction::Navigate(
            NavigationRequest::page(Page::Kubernetes).with_selection("services/web"),
        ),
        |_| {},
    );
    assert_eq!(store.state().page, ShellPage::Services);
    store.send(
        ShellAction::Navigate(NavigationRequest::page(Page::Kubernetes)),
        |_| {},
    );
    assert_eq!(store.state().page, ShellPage::Pods);
}

#[test]
fn case_shell_21_the_shell_hears_the_navigator_without_a_page_asking() {
    let (mut store, _) = new_store("remote");
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::Load, |_| {});
    store.skip_received();
    // The page jumps are heard from `Load` on: a page opens another with `deps.navigator`.
    store
        .deps()
        .navigator
        .open(NavigationRequest::page(Page::Machines));
    store.receive_where(
        |a| matches!(a, ShellAction::Navigate(r) if r.page == Page::Machines),
        |s| s.page = ShellPage::Machines,
    );
}

#[test]
fn case_shell_41_a_docker_target_that_differs_shows_a_chip_and_use_switches_it() {
    let (mut store, clients) = opened("two-running");
    // docker points at `default`; the picker shows `default`: the same.
    assert_eq!(store.state().picked_machine(), Some("default"));
    assert_eq!(
        store.state().docker_chip(),
        DockerChip::Same("default".into())
    );
    // The person picks `work`: docker points elsewhere, a quiet chip says where.
    let work = TargetId::colima("work");
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::SelectTarget(work), |_| {});
    store.exhaustivity(Exhaustivity::On);
    store.skip_received();
    assert_eq!(
        store.state().docker_chip(),
        DockerChip::Differs {
            words: "default".into(),
            other_app: false
        }
    );
    assert_eq!(
        store.state().docker_sentence().as_deref(),
        Some("docker commands in Terminal use the machine default, not work. This page shows what runs on work.")
    );
    // The chip opens its popover; "Use work for docker commands" switches the context and toasts.
    store.send(ShellAction::DockerChipTapped, |s| {
        s.docker_popover = Presents::some(DockerPopoverState::default())
    });
    store.send(
        ShellAction::DockerPopover(PresentationAction::Presented(
            DockerPopoverAction::UseTapped("work".into()),
        )),
        |_| {},
    );
    store.receive(
        ShellAction::DockerPopover(PresentationAction::Presented(
            DockerPopoverAction::Delegate(DockerPopoverDelegate::Use("work".into())),
        )),
        |s| s.docker_popover = Presents::none(),
    );
    store.receive(ShellAction::DockerSwitched(Ok("work".into())), |s| {
        s.docker = DockerTarget::Colima("work".into());
        s.toast = Some("docker commands now go to work.".into());
    });
    let read = block_on(clients.system.docker_contexts())
        .ok()
        .map(|c| DockerTarget::of_contexts(&c));
    assert_eq!(read, Some(DockerTarget::Colima("work".into())));
    store.receive(ShellAction::DockerRead(read), |_| {});
    assert_eq!(store.state().docker_chip(), DockerChip::Same("work".into()));
    store.advance(Duration::from_secs(shell::TOAST_SECONDS));
    store.receive(ShellAction::DismissToast, |s| s.toast = None);
    store.finish();
}

#[test]
fn case_shell_53_a_context_that_is_not_colima_says_not_colima_and_a_stopped_machine_says_waiting() {
    let (mut store, _) = opened("two-running");
    store.send(ShellAction::DockerRead(Some(DockerTarget::Other)), |s| {
        s.docker = DockerTarget::Other
    });
    assert_eq!(
        store.state().docker_chip(),
        DockerChip::Differs {
            words: "Not Colima".into(),
            other_app: true
        }
    );
    assert_eq!(
        store.state().docker_sentence().as_deref(),
        Some("docker commands in Terminal don't use Colima. This page shows what runs on default.")
    );
    // The quiet chip has nothing to say while the context is unknown.
    store.send(ShellAction::DockerRead(None), |_| {});
    store.send(ShellAction::DockerRead(Some(DockerTarget::Unknown)), |s| {
        s.docker = DockerTarget::Unknown
    });
    assert_eq!(store.state().docker_chip(), DockerChip::Hidden);
    store.send(ShellAction::DockerChipTapped, |_| {});
    assert!(!store.state().docker_popover.is_presented());
    store.finish();
}

#[test]
fn case_shell_53_docker_waits_for_a_stopped_machine_and_start_starts_it() {
    let (mut store, _) = opened("all-stopped");
    store.exhaustivity(Exhaustivity::Off);
    let stopped = TargetId::colima("default");
    store.send(ShellAction::SelectTarget(stopped), |_| {});
    store.send(
        ShellAction::DockerRead(Some(DockerTarget::Colima("default".into()))),
        |_| {},
    );
    assert_eq!(
        store.state().docker_chip(),
        DockerChip::Waiting("default".into())
    );
    assert_eq!(
        store.state().docker_sentence().as_deref(),
        Some("default is stopped. docker commands wait for it.")
    );
    assert!(
        !store.state().picked_can_serve_docker(),
        "no Use for a stopped machine"
    );
}

#[test]
fn case_shell_48_a_machine_being_created_cannot_serve_docker() {
    let (mut store, _) = opened("two-running");
    assert!(store.state().picked_can_serve_docker());
    store.send(ShellAction::DockerRead(None), |_| {});
    let mut s = store.state().clone();
    s.creating = Some("build".into());
    assert!(!s.picked_can_serve_docker());
}

#[test]
fn case_shell_72_open_in_new_window_asks_the_window_for_the_page_and_target_on_show() {
    let (mut store, _) = opened("busy-20");
    store.send(ShellAction::OpenInNewWindowTapped, |_| {});
    store.receive(
        ShellAction::Delegate(ShellDelegate::OpenInNewWindow {
            page: ShellPage::Containers,
            target: Some(TargetId::colima("default")),
        }),
        |_| {},
    );
    store.finish();
}

#[test]
fn case_tgt_01_the_window_opens_on_default_when_it_answers_else_the_first_that_does() {
    assert_eq!(
        opened("busy-20").0.state().target_id(),
        Some(TargetId::colima("default"))
    );
    let (s, _) = opened("all-stopped");
    assert!(
        s.state().target_id().is_some(),
        "with every machine stopped the first target is chosen"
    );
    assert_eq!(opened("empty").0.state().load, TargetsLoad::Loaded);
}

#[test]
fn case_tgt_02_a_target_chosen_before_stays_chosen_when_the_list_loads_again() {
    let (mut store, _) = opened("remote");
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::SelectTarget(work()), |_| {});
    store.send(ShellAction::Load, |_| {});
    store.skip_received();
    assert_eq!(store.state().target_id(), Some(work()));
}

#[test]
fn case_tgt_03_an_unreachable_target_says_why_in_words() {
    let (store, _) = opened("remote");
    let words: Vec<_> = store
        .state()
        .targets
        .iter()
        .filter(|t| matches!(t.reachability, Reachability::Unreachable { .. }))
        .map(reachability_words)
        .collect();
    assert!(!words.is_empty());
    for w in words {
        assert!(!w.is_empty() && !w.contains("::"), "{w}");
    }
}

#[test]
fn case_tgt_04_the_error_world_leaves_a_state_the_shell_can_draw() {
    let (store, _) = opened("error");
    assert!(matches!(
        store.state().load,
        TargetsLoad::Failed(_) | TargetsLoad::Loaded
    ));
}

#[test]
fn case_tgt_05_a_page_is_available_by_what_the_target_can_do() {
    let host = Capabilities::for_kind(&TargetKind::Docker {
        endpoint: DockerEndpoint::parse("ssh://prod-1").unwrap(),
    });
    assert!(ShellPage::Containers.available(&host));
    assert!(!ShellPage::Machines.available(&host));
    assert!(!ShellPage::Pods.available(&host));
    let kube = Capabilities::for_kind(&TargetKind::Kube {
        kubeconfig: DEFAULT_KUBECONFIG.into(),
        context: "x".into(),
        namespace: None,
    });
    assert!(ShellPage::Pods.available(&kube) && !ShellPage::Containers.available(&kube));
}

#[test]
fn case_tgt_06_the_ids_of_pages_round_trip() {
    for p in ShellPage::NUMBERED {
        assert_eq!(ShellPage::from_id(p.id()), Some(p));
    }
    assert_eq!(ShellPage::from_id("first_run"), Some(ShellPage::FirstRun));
    assert_eq!(ShellPage::from_id("nope"), None);
}

// -- the second review (q2): N8, N9, N4 -------------------------------------------------------------------------------------------

fn new_ssh_host() -> Connection {
    Connection::new(
        "deploy@10.0.0.9",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: SshDestination::alias("deploy@10.0.0.9"),
                socket: None,
            },
        },
    )
}

#[test]
fn case_shell_91_a_connection_added_on_the_connections_page_reaches_the_sidebar_and_the_chip_menu()
{
    // N8: the page says the connections changed (through the navigator); the shell reads the list again at once and keeps what it
    // shows, so the sidebar's rows and the chip's menu list the new host without a restart.
    let (mut store, clients) = opened("remote");
    let host = new_ssh_host();
    assert!(!store
        .state()
        .connection_rows()
        .any(|t| t.connection.name == host.name));
    block_on(clients.connections.add(host.clone())).unwrap();
    let all = block_on(clients.connections.list()).unwrap();

    store.send(
        ShellAction::Navigate(NavigationRequest::refresh_targets()),
        |_| {},
    );
    store.receive(ShellAction::Loaded(Ok(all.clone())), |s| {
        s.targets = all.clone();
    });
    // The badges of the chosen target are read again with the list.
    let b = expected_badges(&clients, store.state());
    store.receive(ShellAction::BadgesLoaded(b), |s| s.badges = b);
    store.finish();

    let s = store.state();
    assert_eq!(s.load, TargetsLoad::Loaded, "no loading state in between");
    assert!(
        s.connection_rows().any(|t| t.connection.id() == host.id()),
        "a sidebar row"
    );
    assert!(
        s.in_group(TargetGroup::Host)
            .any(|t| t.connection.id() == host.id()),
        "a row in the chip's SSH hosts"
    );
    // And it can be opened, in a window of its own (ia-S07).
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::Choose(ConnId::Target(host.id())), |_| {});
    store.receive(
        ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn: ConnId::Target(host.id()),
            page: None,
        }),
        |_| {},
    );
    assert_eq!(store.state().target_id(), Some(TargetId::colima("default")));
    store.skip_received();
}

#[test]
fn case_shell_91_a_connection_removed_keeps_its_window_and_says_so() {
    // ia-S11 (replaces "gives the window back to This computer"): the window stays the connection's, its pages say it is gone.
    let (mut store, clients) = host();
    assert_eq!(store.state().target_id(), Some(ssh()));
    block_on(clients.connections.remove(&ssh())).unwrap();
    store.send(
        ShellAction::Navigate(NavigationRequest::refresh_targets()),
        |_| {},
    );
    store.skip_received();
    assert!(!store
        .state()
        .connection_rows()
        .any(|t| t.connection.id() == ssh()));
    assert_eq!(store.state().target_id(), None, "never another connection");
    assert_eq!(store.state().conn, ConnId::Target(ssh()));
    assert_eq!(
        store.state().toast.as_deref(),
        Some("prod-1 was removed from your connections.")
    );
}

#[test]
fn case_shell_92_every_page_opens_and_one_the_target_cannot_show_opens_with_its_notice() {
    // O4: Machines on an SSH host. The page opens, the target stays (it never switches behind the person's back), and the notice says
    // why and what to do. Nothing is dimmed and no toast is shown: the pages say it themselves.
    let (mut store, _) = host();
    let notice = store
        .state()
        .page_notice(ShellPage::Machines)
        .expect("a host has no Colima machines");
    assert_eq!(notice.reason, shell::NoticeReason::NoColima);
    assert_eq!(notice.title(), "This host has no Colima");
    assert!(notice.line().contains("prod-1"), "{}", notice.line());
    assert_eq!(notice.primary(), shell::NoticeAction::InstallColima);
    assert_eq!(notice.primary().label(), "Install Colima");
    assert_eq!(notice.secondary(), Some(shell::NoticeAction::SwitchHost));
    assert_eq!(notice.id(), "machines.notice.no-colima");
    assert!(store.state().page_notice(ShellPage::Containers).is_none());

    let toast = store.state().toast.clone();
    store.exhaustivity(Exhaustivity::On);
    store.send(ShellAction::ShowPage(ShellPage::Machines), |s| {
        s.page = ShellPage::Machines;
    });
    assert_eq!(store.state().notice(), Some(notice));
    assert_eq!(store.state().target_id(), Some(ssh()), "the target stays");
    assert_eq!(
        store.state().toast,
        toast,
        "no toast of its own: the page says it"
    );
    store.skip_in_flight();
}

/// O4: what each page says on each kind of target; a Colima machine's Pods and Services are not notices (they open and offer
/// Turn On Kubernetes, as the Swift app's do).
#[test]
fn case_shell_92_the_notice_of_each_page_on_each_kind_of_target() {
    use shell::{NoticeAction as A, NoticeReason as R};
    let notice = |store: &Store, page| store.state().page_notice(page);

    // An SSH host: no Colima, no Kubernetes; the Docker pages and the rest are its own.
    let (store, _) = host();
    for page in [ShellPage::Machines, ShellPage::Commands] {
        let n = notice(&store, page).unwrap();
        assert_eq!(
            (n.reason, n.primary(), n.title()),
            (
                R::NoColima,
                A::InstallColima,
                "This host has no Colima".to_string()
            )
        );
    }
    for page in [ShellPage::Pods, ShellPage::Services] {
        let n = notice(&store, page).unwrap();
        assert_eq!(n.reason, R::NoKubernetes);
        assert_eq!(n.title(), "Kubernetes is not running on this host");
        assert_eq!((n.primary(), n.secondary()), (A::SwitchHost, None));
        assert!(n.id().ends_with(".notice.no-kubernetes"));
    }
    for page in [
        ShellPage::Containers,
        ShellPage::Images,
        ShellPage::Volumes,
        ShellPage::Networks,
        ShellPage::Monitor,
        ShellPage::Connections,
        ShellPage::Settings,
        ShellPage::About,
    ] {
        assert!(notice(&store, page).is_none(), "{page:?}");
    }

    // A cluster has no Docker engine and no Colima; its own pages are Pods and Services.
    let (store, _) = opened_on("remote", ConnId::Target(kind_cluster()));
    let n = notice(&store, ShellPage::Containers).unwrap();
    assert_eq!(n.reason, R::NoDockerEngine);
    assert_eq!(n.title(), "This cluster has no Docker engine");
    assert_eq!(n.primary(), A::SwitchHost);
    for page in [
        ShellPage::Images,
        ShellPage::Volumes,
        ShellPage::Networks,
        ShellPage::Monitor,
    ] {
        assert_eq!(
            notice(&store, page).unwrap().reason,
            R::NoDockerEngine,
            "{page:?}"
        );
    }
    assert_eq!(
        notice(&store, ShellPage::Machines).unwrap().title(),
        "This cluster has no Colima"
    );
    assert!(notice(&store, ShellPage::Pods).is_none());
    assert!(notice(&store, ShellPage::Services).is_none());

    // A Colima machine shows every page, Pods and Services included.
    let (mut store, _) = opened("remote");
    store.exhaustivity(Exhaustivity::Off);
    let machine = store
        .state()
        .in_group(TargetGroup::Machine)
        .map(|t| t.connection.id())
        .next();
    if let Some(machine) = machine {
        store.send(ShellAction::SelectTarget(machine), |_| {});
        store.skip_received();
        for page in ShellPage::NUMBERED {
            assert!(notice(&store, page).is_none(), "{page:?}");
        }
    }
}

#[test]
fn case_shell_92_a_jump_from_the_tray_or_a_menu_opens_the_page_the_same_way() {
    let (mut store, _) = host();
    store.send(ShellAction::Open(ShellPage::Machines), |_| {});
    assert_eq!(store.state().page, ShellPage::Machines);
    assert_eq!(store.state().target_id(), Some(ssh()));
    assert!(store.state().notice().is_some());
}

#[test]
fn case_shell_93_add_a_remote_host_from_first_run_asks_connections_for_its_add_sheet() {
    // N4: first run sends `Connections` with the selection "add"; the shell shows the page and the ask lives while it is on show.
    let (mut store, _) = opened("remote");
    store.exhaustivity(Exhaustivity::Off);
    assert_eq!(store.state().open_add, None);
    let ask = NavigationRequest::page(Page::Connections).with_selection("add");
    store.send(ShellAction::Navigate(ask.clone()), |_| {});
    assert_eq!(store.state().page, ShellPage::Connections);
    assert_eq!(store.state().open_add, Some(1));
    // A second ask while the page is on show is a new one: the page opens the sheet again.
    store.send(ShellAction::Navigate(ask), |_| {});
    assert_eq!(store.state().open_add, Some(2));
    // Leaving the page ends the ask: coming back by the sidebar does not open the sheet.
    store.send(ShellAction::ShowPage(ShellPage::Containers), |_| {});
    assert_eq!(store.state().open_add, None);
    store.send(ShellAction::ShowPage(ShellPage::Connections), |_| {});
    assert_eq!(store.state().open_add, None);
    // A plain jump to Connections (the picker's Manage Connections…) asks for nothing.
    store.send(
        ShellAction::Navigate(NavigationRequest::page(Page::Connections)),
        |_| {},
    );
    assert_eq!(store.state().open_add, None);
}

/// E7 of the explore test of beta.3: Commands on this computer's own Docker engine (a local socket, no Colima) is a page, not the
/// "no Colima" notice; Machines still is one (the engine has no machines). An SSH host keeps its notice (O4).
#[test]
fn case_shell_119_commands_on_the_computers_own_docker_engine_is_a_page() {
    let own = Connection::new(
        "Docker",
        TargetKind::Docker {
            endpoint: DockerEndpoint::Unix {
                path: "/var/run/docker.sock".into(),
            },
        },
    );
    let id = own.id();
    let mut state = ShellState::new(Shared::new(Some(id)));
    state.targets = vec![ConnectionStatus {
        connection: own,
        reachability: Reachability::Reachable { latency_ms: 1 },
        engine_version: Some("29.1.3".into()),
        kube_version: None,
        containers: None,
        pods: None,
        last_seen: None,
    }];
    assert!(state.page_notice(ShellPage::Commands).is_none());
    assert!(state.page_notice(ShellPage::Machines).is_some());
}

/// ia-S72 (R07-4): the window follows its connections. A machine stopped outside the window (the menu bar, Terminal) reads Stopped in
/// the head after the next quiet read, with no loading state in between, and Running again once it is started.
#[test]
fn ia_s72_follow_reads_the_connections_again_quietly() {
    let (mut store, clients) = opened("busy-20");
    assert_eq!(store.state().current_row().dot, DotTone::Green);
    store.send(ShellAction::Follow, |_| {});
    for (change, dot) in [(false, DotTone::Gray), (true, DotTone::Green)] {
        let default = TargetId::colima("default");
        if change {
            block_on(clients.machines.start(&default)).unwrap();
        } else {
            block_on(clients.machines.stop(&default)).unwrap();
        }
        let all = block_on(clients.connections.list()).unwrap();
        store.advance(shell::REFRESH_EVERY);
        store.receive(ShellAction::Refresh, |_| {});
        store.receive(ShellAction::Loaded(Ok(all.clone())), |s| {
            s.targets = all.clone();
        });
        assert_eq!(store.state().load, TargetsLoad::Loaded, "never Loading");
        let b = expected_badges(&clients, store.state());
        store.receive(ShellAction::BadgesLoaded(b), |s| s.badges = b);
        assert_eq!(store.state().current_row().dot, dot);
    }
    store.skip_in_flight();
}
