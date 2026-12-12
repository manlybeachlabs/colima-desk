// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! First run, owner round 4: the app opens on the engine that runs (no picker), rows have unique keys and real names, and every
//! button of the page changes the page or says something.

use super::names::{name_engine, EngineKind as K};
use super::*;
use crate::{Deps, Exhaustivity, Navigator, Reduce, TcaStore};
use desk_model::DeskClients;
use futures_lite::future::block_on;

fn clients(world: &str) -> DeskClients {
    desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn store_of(
    state: FirstRunState,
    c: DeskClients,
    nav: &Navigator,
) -> TcaStore<FirstRunState, FirstRunAction> {
    let deps = Deps::test()
        .with_clients(c)
        .with_test_clock()
        .with_navigator(nav.clone());
    let mut store = TcaStore::with_reducer(state, Reduce::new(reduce), deps);
    store.exhaustivity(Exhaustivity::Off);
    store
}

fn store(world: &str, nav: &Navigator) -> TcaStore<FirstRunState, FirstRunAction> {
    store_of(FirstRunState::new(), clients(world), nav)
}

fn loaded_of(world: &str) -> (TcaStore<FirstRunState, FirstRunAction>, Navigator) {
    let nav = Navigator::new();
    let mut s = store(world, &nav);
    s.send(FirstRunAction::OnAppear, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
    (s, nav)
}

fn engine(kind: K, name: &str, state: EngineState, target: &str) -> LocalEngine {
    LocalEngine {
        kind,
        name: name.into(),
        detail: format!("/x/{name}"),
        socket: format!("unix:///x/{name}"),
        state,
        target: TargetId::new(target),
        context: None,
        current: false,
    }
}

fn loaded(engines: Vec<LocalEngine>) -> FirstRunState {
    let mut s = FirstRunState::new();
    s.load = Load::Loaded;
    s.engines = engines;
    s
}

fn running() -> EngineState {
    EngineState::Running { version: None }
}

fn kiri_target() -> TargetId {
    TargetId::new("docker/unix:///Users/name/.kiri/run/docker.sock")
}

// ---- names (R4-2) -------------------------------------------------------------------------------------------------------------

#[test]
fn case_fr1_01_names_say_what_an_engine_is() {
    let n = |ctx: &str, path: &str, link: Option<&str>| name_engine(ctx, path, link);
    assert_eq!(
        n("orbstack", "/Users/name/.orbstack/run/docker.sock", None).name,
        "OrbStack"
    );
    assert_eq!(
        n("desktop-linux", "/Users/name/.docker/run/docker.sock", None).name,
        "Docker Desktop"
    );
    assert_eq!(
        n("rancher-desktop", "/Users/name/.rd/docker.sock", None).name,
        "Rancher Desktop"
    );
    assert_eq!(
        n("podman", "/run/user/1000/podman/podman.sock", None).name,
        "Podman"
    );
    assert_eq!(
        n("colima-work", "/Users/name/.colima/work/docker.sock", None).name,
        "Colima · work"
    );
    // Unknown engines are called by their context.
    let kiri = n("kiri", "/Users/name/.kiri/run/docker.sock", None);
    assert_eq!((kiri.kind, kiri.name.as_str()), (K::Other, "kiri"));
    assert_eq!(kiri.detail, "~/.kiri/run/docker.sock");
    assert_eq!(
        n("arcbox", "/Users/name/.arcbox/run/docker.sock", None).name,
        "arcbox"
    );
}

#[test]
fn case_fr1_02_the_system_socket_says_what_it_points_to() {
    let orb = name_engine(
        "default",
        "/var/run/docker.sock",
        Some("/Users/name/.orbstack/run/docker.sock"),
    );
    assert_eq!(orb.name, "OrbStack");
    assert_eq!(
        orb.detail,
        "/var/run/docker.sock points to ~/.orbstack/run/docker.sock"
    );
    let unknown = name_engine(
        "default",
        "/var/run/docker.sock",
        Some("/Users/name/.mystery/docker.sock"),
    );
    assert_eq!(unknown.name, "System Docker socket");
    assert!(unknown.detail.contains("points to ~/.mystery/docker.sock"));
    let plain = name_engine("default", "/var/run/docker.sock", None);
    assert_eq!(plain.name, "Docker");
    assert!(plain.detail.starts_with("System Docker socket"));
}

#[test]
fn case_fr1_03_sockets_are_classified() {
    assert_eq!(kind_of_socket("/var/run/docker.sock"), Some(K::Docker));
    assert_eq!(
        kind_of_socket("/run/user/1000/docker.sock"),
        Some(K::RootlessDocker)
    );
    assert_eq!(
        kind_of_socket("/run/user/1000/podman/podman.sock"),
        Some(K::Podman)
    );
    assert_eq!(
        kind_of_socket("/home/me/.colima/default/docker.sock"),
        Some(K::Colima)
    );
    assert_eq!(
        kind_of_socket("/Users/me/.orbstack/run/docker.sock"),
        Some(K::OrbStack)
    );
}

#[test]
fn case_fr1_04_a_stopped_engine_has_a_hint_and_no_dead_button() {
    assert_eq!(
        names::hint(K::OrbStack, "OrbStack"),
        "Open OrbStack, then Check Again"
    );
    assert_eq!(names::hint(K::Other, "kiri"), "Open kiri, then Check Again");
    assert_eq!(
        names::hint(K::DockerDesktop, "Docker Desktop"),
        "Open Docker Desktop, then Check Again"
    );
}

#[test]
fn case_set_51_state_words() {
    let v = EngineState::Running {
        version: Some("27.3".into()),
    };
    assert_eq!(v.words(), "Running · 27.3");
    assert_eq!(running().words(), "Running");
    assert_eq!(EngineState::Starting.words(), "Starting");
    assert_eq!(EngineState::NotRunning.words(), "Not running");
}

// ---- R4-1: unique rows, and the app opens on the engine that runs ---------------------------------------------------------------

/// The owner's computer: four Docker sockets (/var/run, arcbox, kiri, orbstack) of which kiri runs, and Colima default stopped.
/// The rows have four different keys, and the app opens on kiri's target without a question.
#[test]
fn case_fr1_05_four_docker_sockets_one_runs_the_app_opens_on_it() {
    let (mut s, nav) = loaded_of("engines-kiri");
    let st = s.state().clone();
    let mut keys: Vec<_> = st.engines.iter().map(|e| e.key()).collect();
    keys.sort();
    keys.dedup();
    assert_eq!(keys.len(), st.engines.len(), "{:?}", st.engines);
    assert_eq!(st.engines.len(), 5, "{:?}", st.engines);
    let names: Vec<_> = st.engines.iter().map(|e| e.name.as_str()).collect();
    for want in ["Docker", "arcbox", "kiri", "OrbStack", "Colima · default"] {
        assert!(names.contains(&want), "{want} in {names:?}");
    }
    assert_eq!(st.auto_pick().map(|e| e.name.as_str()), Some("kiri"));
    // Opening: first run is saved as done and the app goes to kiri's Containers.
    assert_eq!(st.opening.as_deref(), Some(kiri_target().as_str()));
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(_)), |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::Delegate(_)), |_| {});
    assert!(s.state().finished);
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Containers).with_target(kiri_target())]
    );
    assert!(
        block_on(s.deps().clients.settings.load())
            .unwrap()
            .first_run_done
    );
    s.skip_received();
}

/// The same on a Linux host; the page is the engine list there (`mac` is false), the rule is the same.
#[test]
fn case_fr1_06_linux_flow_over_several_docker_contexts() {
    let (mut s, nav) = loaded_of("engines-kiri-linux");
    assert!(!s.state().mac);
    assert_eq!(s.state().auto_pick().map(|e| e.name.as_str()), Some("kiri"));
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(_)), |_| {});
    let want = TargetId::new("docker/unix:///home/quin/.kiri/run/docker.sock");
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Containers).with_target(want)]
    );
    s.skip_received();
}

#[test]
fn case_fr1_07_a_mac_world_is_a_mac() {
    let (s, _) = loaded_of("engines-kiri");
    assert!(s.state().mac && s.state().brew);
}

/// A running Colima machine is first, then the engine whose Docker context is the current one, then the first that runs.
#[test]
fn case_fr1_08_the_pick_prefers_colima_then_the_current_context() {
    let mut current = engine(K::Other, "kiri", running(), "docker/unix:///k");
    current.current = true;
    let other = engine(K::OrbStack, "OrbStack", running(), "docker/unix:///o");
    let work = engine(K::Colima, "Colima · work", running(), "colima/work");
    let def = engine(K::Colima, "Colima · default", running(), "colima/default");
    let pick = |v: Vec<LocalEngine>| loaded(v).auto_pick().map(|e| e.name.clone());
    assert_eq!(
        pick(vec![other.clone(), current.clone(), work.clone(), def]).as_deref(),
        Some("Colima · default")
    );
    assert_eq!(
        pick(vec![other.clone(), current.clone(), work]).as_deref(),
        Some("Colima · work")
    );
    assert_eq!(pick(vec![other.clone(), current]).as_deref(), Some("kiri"));
    assert_eq!(pick(vec![other]).as_deref(), Some("OrbStack"));
    let stopped = engine(
        K::Docker,
        "Docker",
        EngineState::NotRunning,
        "docker/unix:///d",
    );
    assert_eq!(pick(vec![stopped]), None);
}

/// A stopped engine is never picked, and a first run with nothing running stays.
#[test]
fn case_fr1_09_nothing_runs_the_page_stays_and_nothing_opens() {
    let (mut s, nav) = loaded_of("engines-stopped");
    let st = s.state();
    assert!(st.auto_pick().is_none() && st.opening.is_none());
    assert_eq!(st.primary(), Some(Primary::Start("default".into())));
    s.skip_received();
    assert!(nav.opened().is_empty());
    assert!(
        !block_on(s.deps().clients.settings.load())
            .unwrap()
            .first_run_done
    );
}

// ---- the main button does the useful thing --------------------------------------------------------------------------------------

#[test]
fn case_fr1_10_primary_by_state() {
    let stopped = engine(
        K::Colima,
        "Colima · default",
        EngineState::NotRunning,
        "colima/default",
    );
    let orb = engine(
        K::OrbStack,
        "OrbStack",
        EngineState::NotRunning,
        "docker/unix:///o",
    );
    // Colima installed, machine stopped: start it.
    assert_eq!(
        loaded(vec![stopped.clone(), orb.clone()]).primary(),
        Some(Primary::Start("default".into()))
    );
    // Colima installed, no machine: create the default one.
    assert_eq!(loaded(vec![orb.clone()]).primary(), Some(Primary::Create));
    // Colima missing and nothing else: install.
    let mut s = loaded(vec![]);
    s.colima_missing = true;
    assert_eq!(s.primary(), Some(Primary::Install));
    // Colima missing, OrbStack found: open it, then Check Again.
    let mut s = loaded(vec![orb]);
    s.colima_missing = true;
    assert_eq!(s.primary(), Some(Primary::CheckAgain));
    // Working or opening: no main button.
    let mut s = loaded(vec![stopped]);
    s.working = Some(Working {
        creating: false,
        machine: "default".into(),
        line: None,
        fraction: None,
    });
    assert_eq!(s.primary(), None);
}

#[test]
fn case_fr1_11_install_label() {
    let mut s = loaded(vec![]);
    s.mac = true;
    s.brew = true;
    assert_eq!(s.install_label(), "Install with Homebrew");
    s.brew = false;
    assert_eq!(s.install_label(), "Install…");
    s.mac = false;
    s.brew = true;
    assert_eq!(s.install_label(), "Install…");
}

// ---- every button does something visible ----------------------------------------------------------------------------------------

/// Start default: the stopped machine starts (a click), the page reads again and the app opens on it.
#[test]
fn case_fr1_12_button_start_default_starts_and_opens() {
    let (mut s, nav) = loaded_of("engines-stopped");
    s.send(FirstRunAction::StartMachine("default".into()), |_| {});
    assert!(s.state().working.is_some(), "the page says it works");
    s.receive_where(|a| matches!(a, FirstRunAction::WorkDone(None)), |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(_)), |_| {});
    assert!(s.state().working.is_none());
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Containers).with_target(TargetId::colima("default"))]
    );
    s.skip_received();
}

/// Create Default Machine: the machine is made in place and the app opens on it.
#[test]
fn case_fr1_13_button_create_default_creates_and_opens() {
    let (mut s, nav) = loaded_of("empty");
    assert!(s.state().no_machine());
    assert_eq!(s.state().primary(), Some(Primary::Create));
    s.send(FirstRunAction::CreateDefault, |_| {});
    assert!(s.state().working.as_ref().is_some_and(|w| w.creating));
    s.receive_where(|a| matches!(a, FirstRunAction::WorkDone(None)), |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(_)), |_| {});
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Containers).with_target(TargetId::colima("default"))]
    );
    s.skip_received();
}

#[test]
fn case_fr1_14_create_default_failure_says_why_and_the_button_comes_back() {
    let nav = Navigator::new();
    let mut s = store("empty", &nav);
    s.send(FirstRunAction::OnAppear, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
    s.send(FirstRunAction::CreateDefault, |_| {});
    let error = DeskError::new(ErrorCode::CommandFailed, "error starting vm: exit status 1");
    s.send(FirstRunAction::WorkDone(Some(error)), |_| {});
    let st = s.state();
    assert!(st.working.is_none());
    assert_eq!(
        st.work_error.as_deref(),
        Some("Couldn't create default: error starting vm: exit status 1.")
    );
    assert_eq!(st.toast, st.work_error);
    assert_eq!(
        st.primary(),
        Some(Primary::Create),
        "Try Again is the same button"
    );
    s.skip_received();
}

/// Install…: the steps open in place of the page; the way back reads the computer again.
#[test]
fn case_fr1_15_button_install_opens_the_steps_and_back_reads_again() {
    let (mut s, _) = loaded_of("no-colima-brew");
    assert!(s.state().colima_missing && s.state().mac && s.state().brew);
    assert_eq!(s.state().primary(), Some(Primary::Install));
    s.send(FirstRunAction::InstallTapped, |_| {});
    assert!(s.state().installing);
    s.send(FirstRunAction::InstallClosed, |_| {});
    assert!(!s.state().installing && s.state().checking);
    s.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
    assert!(!s.state().checking);
    s.skip_received();
}

/// Check Again: the page says it is looking, then shows what it found.
#[test]
fn case_fr1_16_button_check_again_looks_again() {
    let (mut s, _) = loaded_of("engines-stopped");
    s.send(FirstRunAction::CheckAgain, |_| {});
    assert!(s.state().checking);
    s.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
    assert!(!s.state().checking);
    s.skip_received();
}

/// Skip for Now: first run is saved as done and the app leaves the page, on Containers. (On beta.7 it did nothing.)
#[test]
fn case_fr1_17_button_skip_leaves_the_page() {
    let (mut s, nav) = loaded_of("engines-stopped");
    s.send(FirstRunAction::SkipTapped, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(None)), |_| {});
    assert!(s.state().finished);
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Containers)]
    );
    assert!(
        block_on(s.deps().clients.settings.load())
            .unwrap()
            .first_run_done
    );
    s.skip_received();
}

/// settings-S61: Skip for Now is never a dead press. The app is already opening on the engine that runs (`opening` is set): the press
/// still saves and leaves the page, on Containers. (fr6: it returned nothing and the person stayed on the page.)
#[test]
fn case_set_61_skip_while_the_app_is_opening_still_leaves_the_page() {
    let (mut s, nav) = loaded_of("engines-kiri");
    assert!(s.state().opening.is_some(), "the app is opening on kiri");
    s.send(FirstRunAction::SkipTapped, |_| {});
    assert!(s.state().opening.is_none() && s.state().finished);
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(_)), |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(_)), |_| {});
    let opened = nav.opened();
    assert!(
        opened.contains(&NavigationRequest::page(Page::Containers)),
        "Skip opened Containers: {opened:?}"
    );
    assert!(
        block_on(s.deps().clients.settings.load())
            .unwrap()
            .first_run_done
    );
    s.skip_received();
}

/// settings-S61: a second press, after the first has finished, leaves again (the button is still on the page, so it does something).
#[test]
fn case_set_61_skip_pressed_again_leaves_again() {
    let (mut s, nav) = loaded_of("engines-stopped");
    s.send(FirstRunAction::SkipTapped, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(None)), |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::Delegate(_)), |_| {});
    assert_eq!(nav.opened().len(), 1);
    s.send(FirstRunAction::SkipTapped, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::ChoiceSaved(None)), |_| {});
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Containers); 2]
    );
    s.skip_received();
}

#[test]
fn case_fr1_18_button_add_a_remote_host_opens_connections() {
    let nav = Navigator::new();
    let mut s = store("engines-stopped", &nav);
    s.send(FirstRunAction::AddRemoteHost, |_| {});
    s.skip_received();
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Connections).with_selection("add")]
    );
}

#[test]
fn case_fr1_19_button_customize_opens_machines() {
    let nav = Navigator::new();
    let mut s = store("empty", &nav);
    s.send(FirstRunAction::Customize, |_| {});
    s.skip_received();
    assert_eq!(
        nav.opened(),
        vec![NavigationRequest::page(Page::Machines).with_selection("new")]
    );
}

/// Use Colima: docker commands go to the machine, and the page says so.
#[test]
fn case_fr1_20_button_use_colima_switches_the_context_and_says_so() {
    let nav = Navigator::new();
    // A running world has Colima's context; the page state is read from it.
    let mut s = store("all-stopped", &nav);
    s.send(FirstRunAction::OnAppear, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::Loaded(_)), |_| {});
    // Nothing runs there, so the page stayed; Colima has no context while stopped: the button says why, with a toast.
    assert_eq!(s.state().colima_context(), None);
    s.send(FirstRunAction::UseColima, |_| {});
    assert!(s
        .state()
        .toast
        .as_deref()
        .unwrap()
        .contains("Start the machine"));
    // With the context there, the switch works and says where docker goes.
    let mut st = s.state().clone();
    st.contexts = vec![
        DeskContext {
            name: "default".into(),
            endpoint: "unix:///var/run/docker.sock".into(),
            is_current: true,
        },
        DeskContext {
            name: "colima".into(),
            endpoint: "unix:///c/docker.sock".into(),
            is_current: false,
        },
    ];
    assert_eq!(st.docker_line(), "They don't use Colima yet.");
    let c = clients("busy-20");
    let mut s = store_of(st, c, &nav);
    s.send(FirstRunAction::UseColima, |_| {});
    s.receive_where(
        |a| matches!(a, FirstRunAction::ContextSwitched(Ok(_))),
        |_| {},
    );
    assert_eq!(
        s.state().toast.as_deref(),
        Some("docker commands now go to default.")
    );
    assert_eq!(s.state().docker_line(), "They go to default.");
    s.skip_received();
}

/// A save that fails says so and the page stays; Skip works again.
#[test]
fn case_fr1_21_a_failed_save_is_a_message_not_a_dead_click() {
    let nav = Navigator::new();
    let mut s = store("engines-stopped", &nav);
    s.send(
        FirstRunAction::ChoiceFailed(DeskError::new(ErrorCode::PermissionDenied, "disk is full")),
        |_| {},
    );
    assert_eq!(
        s.state().toast.as_deref(),
        Some("Could not save your choice: disk is full")
    );
    s.advance(TOAST_FOR);
    s.receive(FirstRunAction::ToastCleared, |s| s.toast = None);
    s.skip_received();
}

#[test]
fn case_fr1_22_swift_words_of_the_steps() {
    let mut s = loaded(vec![engine(
        K::Colima,
        "Colima · default",
        EngineState::NotRunning,
        "colima/default",
    )]);
    assert_eq!(s.docker_line(), "They go nowhere yet.");
    s.contexts = vec![DeskContext {
        name: "default".into(),
        endpoint: "unix:///var/run/docker.sock".into(),
        is_current: true,
    }];
    assert_eq!(s.docker_line(), "They don't use Colima yet.");
    assert_eq!(
        s.create_caption(),
        "2 CPUs · 4 GB memory limit · 100 GB disk limit\nabout 300 MB to download, 1 to 5 minutes"
    );
}

/// A Docker-only host: Colima is missing, so `colima list` fails; the page lists Docker, not a dead-end error.
#[test]
fn case_set_55_docker_only_host_lists_docker() {
    let (mut s, _) = loaded_of("no-colima-linux");
    assert_eq!(s.state().load, Load::Loaded);
    assert!(s.state().colima_missing);
    assert!(s.state().engines.iter().all(|e| e.kind != K::Colima));
    s.skip_received();
}

#[test]
fn case_set_58_load_failure_then_retry() {
    let nav = Navigator::new();
    let c = clients("error");
    let error = block_on(c.machines.list()).unwrap_err();
    let mut s = store_of(FirstRunState::new(), c, &nav);
    s.send(FirstRunAction::OnAppear, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::LoadFailed(_)), |_| {});
    assert_eq!(s.state().load, Load::Failed(error));
    s.send(FirstRunAction::CheckAgain, |_| {});
    s.receive_where(|a| matches!(a, FirstRunAction::LoadFailed(_)), |_| {});
    s.skip_received();
}
