//! The connection model, the locked window and the Connection Manager (docs/test-cases-connections-ia.md CASE-IA-01..20; spec
//! docs/spec-connections-ia.md), on the fake worlds, with `TcaStore` over the shell's and the manager's own reducers.

use desk_model::*;
use desk_state::deps::{ConstantDate, NavigationRequest};
use desk_state::manager::{
    self, ManagerAction, ManagerDelegate, ManagerKey, ManagerState, StartAction, StartWindow,
};
use desk_state::shell::{
    self, ConnId, ConnKind, ShellAction, ShellDelegate, ShellPage, ShellState, TargetsLoad,
};
use desk_state::{Deps, Exhaustivity, TcaStore};
use futures_lite::future::block_on;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

fn clients(world: &str) -> DeskClients {
    desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn list(world: &str) -> Vec<ConnectionStatus> {
    block_on(clients(world).connections.list()).unwrap()
}

/// A window of `conn` on `world`, the list read and the window's own target chosen.
fn window(world: &str, conn: ConnId) -> ShellState {
    let s = ShellState {
        load: TargetsLoad::Loaded,
        targets: list(world),
        ..Default::default()
    }
    .locked_to(conn);
    s.target.set(s.window_choice());
    s
}

fn deps(world: &str) -> Deps {
    Deps::test()
        .with_clients(clients(world))
        .with_test_clock()
        .with_date(Arc::new(ConstantDate(
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000),
        )))
        .with_navigator(Default::default())
}

fn store(world: &str, conn: ConnId) -> TcaStore<ShellState, ShellAction> {
    let mut store = TcaStore::with_reducer(window(world, conn), shell::reducer(), deps(world));
    store.exhaustivity(Exhaustivity::Off);
    store
}

fn ssh() -> TargetId {
    TargetId::new("docker/ssh://deploy@prod-1")
}

fn engine_at(name: &str, path: &str, runs: bool) -> ConnectionStatus {
    ConnectionStatus {
        connection: Connection::new(
            name,
            TargetKind::Docker {
                endpoint: DockerEndpoint::Unix { path: path.into() },
            },
        ),
        reachability: if runs {
            Reachability::Reachable { latency_ms: 2 }
        } else {
            Reachability::Unreachable {
                error: DeskError::new(ErrorCode::DockerUnreachable, "Cannot reach Docker"),
                since: Default::default(),
            }
        },
        engine_version: runs.then(|| "27.5.1".into()),
        kube_version: None,
        containers: runs.then_some(4),
        pods: None,
        last_seen: None,
    }
}

fn kiri() -> TargetId {
    list("engines-picker")
        .into_iter()
        .find(|t| t.connection.name == "kiri")
        .unwrap()
        .connection
        .id()
}

#[test]
fn case_ia_01_colima_machines_are_one_connection_and_local_engines_their_own() {
    let s = window("engines-picker", ConnId::Computer);
    // The machine and the Docker context `colima` (the machine's) are Colima on this computer.
    assert_eq!(s.conn_of(&TargetId::colima("default")), ConnId::Computer);
    let colima_ctx = s
        .targets
        .iter()
        .find(|t| t.connection.name == "colima")
        .unwrap()
        .connection
        .id();
    assert_eq!(s.conn_of(&colima_ctx), ConnId::Computer);
    // kiri, arcbox and OrbStack are each a local connection with the cube.
    for name in ["kiri", "arcbox", "orbstack"] {
        let t = s
            .targets
            .iter()
            .find(|t| t.connection.name == name)
            .unwrap();
        assert_eq!(
            s.conn_of(&t.connection.id()),
            ConnId::Target(t.connection.id()),
            "{name}"
        );
        assert_eq!(ConnKind::of(&t.connection.kind), ConnKind::Local);
    }
    assert_eq!(ConnKind::Local.glyph(), "package:cube");
    let names: Vec<String> = s.all_connections().into_iter().map(|r| r.name).collect();
    assert_eq!(
        names,
        ["Colima on this computer", "arcbox", "kiri", "OrbStack"]
    );
    // A machine's k3s context is the machine's, from the list and from its id alone.
    let k8s = window("k8s-on", ConnId::Computer);
    let k3s = k8s
        .targets
        .iter()
        .find(|t| matches!(t.connection.kind, TargetKind::Kube { .. }))
        .expect("k8s-on lists the machine's cluster")
        .connection
        .id();
    assert_eq!(k8s.conn_of(&k3s), ConnId::Computer);
    assert_eq!(ConnId::of_target(&k3s), ConnId::Computer);
    assert!(k8s
        .all_connections()
        .iter()
        .all(|r| r.kind != ConnKind::Cluster));
    // From the id alone: a machine, a machine's socket, a machine's context; a socket elsewhere is its own.
    assert_eq!(
        ConnId::of_target(&TargetId::colima("work")),
        ConnId::Computer
    );
    assert_eq!(
        ConnId::of_target(&TargetId::new(
            "docker/unix:///Users/me/.colima/work/docker.sock"
        )),
        ConnId::Computer
    );
    let orb = TargetId::new("docker/unix:///Users/me/.orbstack/run/docker.sock");
    assert_eq!(ConnId::of_target(&orb), ConnId::Target(orb.clone()));
    assert_eq!(ConnId::from_key(&ConnId::Computer.key()), ConnId::Computer);
    assert_eq!(
        ConnId::from_key(&ConnId::Target(orb.clone()).key()),
        ConnId::Target(orb)
    );
}

#[test]
fn case_ia_02_hosts_and_clusters_keep_their_own_connection() {
    let s = window("remote", ConnId::Computer);
    assert_eq!(s.conn_of(&ssh()), ConnId::Target(ssh()));
    let kinds: Vec<(String, ConnKind)> = s
        .all_connections()
        .into_iter()
        .map(|r| (r.name, r.kind))
        .collect();
    for (name, kind) in [
        ("prod-1", ConnKind::Ssh),
        ("lab-tls", ConnKind::Tls),
        ("eks-staging", ConnKind::Cluster),
        ("gke-prod", ConnKind::Cluster),
    ] {
        assert!(
            kinds.contains(&(name.to_string(), kind)),
            "{name}: {kinds:?}"
        );
    }
    let gke = TargetId::new("kube/gke-prod");
    assert_eq!(ConnId::of_target(&gke), ConnId::Target(gke));
}

#[test]
fn case_ia_03_picking_a_machine_never_changes_the_connection() {
    let mut store = store("remote", ConnId::Computer);
    let before = store.state().current_row();
    assert_eq!(before.name, "Colima on this computer");
    assert_eq!(store.state().target_id(), Some(TargetId::colima("default")));
    let title = store.state().window_title();
    assert_eq!(title, "Colima on this computer — Containers");
    store.send(ShellAction::SelectTarget(TargetId::colima("work")), |_| {});
    store.skip_received();
    let s = store.state();
    assert_eq!(s.target_id(), Some(TargetId::colima("work")));
    assert_eq!(s.conn, ConnId::Computer);
    assert_eq!(s.current_conn(), ConnId::Computer);
    assert_eq!(
        s.current_row().name,
        before.name,
        "the head keeps the connection"
    );
    assert_eq!(s.window_title(), title, "the title keeps the connection");
    assert_eq!(s.current_row().line, "Colima · work · Stopped");
    assert_eq!(s.toast.as_deref(), Some("Showing work"));
    // The picker's own pick does the same.
    store.send(ShellAction::PickerTapped, |_| {});
    store.send(
        ShellAction::Picker(desk_state::PresentationAction::Presented(
            shell::PickerAction::Delegate(shell::PickerDelegate::Picked(TargetId::colima(
                "default",
            ))),
        )),
        |_| {},
    );
    assert_eq!(store.state().target_id(), Some(TargetId::colima("default")));
    assert_eq!(store.state().conn, ConnId::Computer);
}

#[test]
fn case_ia_04_no_action_changes_the_window_connection() {
    let mut store = store("remote", ConnId::Computer);
    // A target of another connection is not shown here.
    store.send(ShellAction::SelectTarget(ssh()), |_| {});
    store.send(ShellAction::StartOn(ssh()), |_| {});
    assert_eq!(store.state().target_id(), Some(TargetId::colima("default")));
    // A jump that names one asks for that connection's window; this one stays.
    store.send(
        ShellAction::Navigate(NavigationRequest {
            target: Some(ssh()),
            ..NavigationRequest::page(desk_state::app::Page::Containers)
        }),
        |_| {},
    );
    store.receive(
        ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn: ConnId::Target(ssh()),
            page: Some(ShellPage::Containers),
        }),
        |_| {},
    );
    assert_eq!(store.state().target_id(), Some(TargetId::colima("default")));
    // A reload keeps it, and so does a host that stops answering in a host's window.
    store.send(ShellAction::Loaded(Ok(list("remote"))), |_| {});
    store.skip_received();
    assert_eq!(store.state().conn, ConnId::Computer);
    let mut host = self::store("remote", ConnId::Target(ssh()));
    assert_eq!(host.state().target_id(), Some(ssh()));
    host.send(
        ShellAction::ConnectionTested {
            id: ssh(),
            at: SystemTime::UNIX_EPOCH,
            result: Box::new(Err(DeskError::new(ErrorCode::HostUnreachable, "Timed out"))),
        },
        |_| {},
    );
    host.skip_received();
    host.send(
        ShellAction::SelectTarget(TargetId::colima("default")),
        |_| {},
    );
    let s = host.state();
    assert_eq!(
        (s.conn.clone(), s.target_id()),
        (ConnId::Target(ssh()), Some(ssh()))
    );
    assert_eq!(s.current_row().words, "Unreachable");
}

#[test]
fn case_ia_05_switch_and_choose_ask_the_app_and_keep_the_connection() {
    let mut store = store("remote", ConnId::Computer);
    store.send(ShellAction::OpenSwitcher, |_| {});
    store.receive(ShellAction::Delegate(ShellDelegate::OpenManager), |_| {});
    store.send(ShellAction::Choose(ConnId::Target(ssh())), |_| {});
    store.receive(
        ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn: ConnId::Target(ssh()),
            page: None,
        }),
        |_| {},
    );
    // Choosing its own connection says nothing.
    store.send(ShellAction::Choose(ConnId::Computer), |_| {});
    let s = store.state();
    assert_eq!(
        (s.conn.clone(), s.target_id()),
        (ConnId::Computer, Some(TargetId::colima("default")))
    );
    assert_eq!(s.toast, None);
}

#[test]
fn case_ia_06_a_removed_connection_keeps_its_window() {
    let mut store = store("remote", ConnId::Target(ssh()));
    let mut gone = list("remote");
    gone.retain(|t| t.connection.id() != ssh());
    store.send(ShellAction::Loaded(Ok(gone)), |_| {});
    let s = store.state();
    assert_eq!(s.conn, ConnId::Target(ssh()));
    assert_eq!(s.target_id(), None);
    assert_eq!(
        s.toast.as_deref(),
        Some("prod-1 was removed from your connections.")
    );
    let why = s.no_target().expect("the pages say it is gone");
    assert!(why
        .error()
        .unwrap()
        .message
        .contains("no longer in your connections"));
}

#[test]
fn case_ia_07_the_picker_lists_only_colima_machines() {
    let s = window("engines-picker", ConnId::Computer);
    let names: Vec<String> = s.computer_engines().map(shell::engine_name).collect();
    assert_eq!(names, ["default"]);
    let s = window("remote", ConnId::Computer);
    let names: Vec<String> = s.computer_engines().map(shell::engine_name).collect();
    assert_eq!(names, ["default", "work"]);
    // A local engine, a host or a cluster window: no machine is its target.
    let s = window("engines-picker", ConnId::Target(kiri()));
    assert_eq!(s.picked_machine(), None);
    assert_eq!(s.conn_kind(), ConnKind::Local);
    let s = window("remote", ConnId::Target(ssh()));
    assert_eq!(s.picked_machine(), None);
}

#[test]
fn case_ia_08_each_window_opens_on_its_own_target() {
    // kiri runs and Colima's default is stopped: the Colima window still opens on default, never on kiri.
    let s = window("engines-picker", ConnId::Computer);
    assert_eq!(s.target_id(), Some(TargetId::colima("default")));
    let s = window("engines-picker", ConnId::Target(kiri()));
    assert_eq!(s.target_id(), Some(kiri()));
    assert_eq!(s.conn_name(), "kiri");
    // Both machines run: default first; only work runs: work.
    let s = window("two-running", ConnId::Computer);
    assert_eq!(s.target_id(), Some(TargetId::colima("default")));
    let mut s = window("busy-20", ConnId::Computer);
    s.targets.iter_mut().for_each(|t| {
        t.reachability = if t.connection.name == "work" {
            Reachability::Reachable { latency_ms: 1 }
        } else {
            Reachability::Unreachable {
                error: DeskError::machine_not_running("default"),
                since: Default::default(),
            }
        }
    });
    assert_eq!(s.window_choice(), Some(TargetId::colima("work")));
    // No machine: no target, and the pages say why.
    let s = window("empty", ConnId::Computer);
    assert_eq!(s.target_id(), None);
    // The reducer's first load does the same.
    let mut store = TcaStore::with_reducer(
        ShellState::default().locked_to(ConnId::Target(kiri())),
        shell::reducer(),
        deps("engines-picker"),
    );
    store.exhaustivity(Exhaustivity::Off);
    store.send(ShellAction::Loaded(Ok(list("engines-picker"))), |_| {});
    store.skip_received();
    assert_eq!(store.state().target_id(), Some(kiri()));
}

#[test]
fn case_ia_09_colima_sidebar_follows_the_chosen_machine() {
    let mut s = window("busy-20", ConnId::Computer);
    use ShellPage as P;
    for page in [
        P::Containers,
        P::Volumes,
        P::Images,
        P::Networks,
        P::Machines,
        P::Monitor,
        P::Commands,
        P::About,
        P::Settings,
    ] {
        assert!(s.page_fits(page), "{page:?}");
    }
    assert!(!s.page_fits(P::Pods) && !s.page_fits(P::Services));
    assert!(!s.page_fits(P::Connections) && !s.page_fits(P::FirstRun));
    // default runs Kubernetes, work does not.
    s.targets
        .iter_mut()
        .find(|t| t.connection.name == "default")
        .unwrap()
        .kube_version = Some("v1.31.4+k3s1".into());
    assert!(s.machine_has_kubernetes(&TargetId::colima("default")));
    assert!(s.page_fits(P::Pods) && s.page_fits(P::Services));
    s.target.set(Some(TargetId::colima("work")));
    assert!(!s.page_fits(P::Pods));
    // The page on show keeps its row.
    s.page = P::Pods;
    assert!(s.page_fits(P::Pods) && !s.page_fits(P::Services));
    // The fake world says Kubernetes with a version.
    let k = window("k8s-on", ConnId::Computer);
    assert!(k.page_fits(P::Pods));
}

#[test]
fn case_ia_10_the_sidebar_fits_each_kind() {
    use ShellPage as P;
    let rows = |s: &ShellState| -> Vec<ShellPage> {
        ShellPage::NUMBERED
            .into_iter()
            .chain([P::About, P::Settings])
            .filter(|p| s.page_fits(*p))
            .collect()
    };
    let local = window("engines-picker", ConnId::Target(kiri()));
    assert_eq!(
        rows(&local),
        [
            P::Containers,
            P::Volumes,
            P::Images,
            P::Networks,
            P::Monitor,
            P::Commands,
            P::About,
            P::Settings
        ]
    );
    let host = window("remote", ConnId::Target(ssh()));
    assert_eq!(
        rows(&host),
        [
            P::Containers,
            P::Volumes,
            P::Images,
            P::Networks,
            P::Monitor,
            P::About,
            P::Settings
        ]
    );
    let mut cluster = window("remote", ConnId::Target(TargetId::new("kube/eks-staging")));
    cluster.page = P::Pods;
    assert_eq!(
        rows(&cluster),
        [P::Pods, P::Services, P::About, P::Settings]
    );
}

#[test]
fn case_ia_11_the_title_is_connection_then_page() {
    let mut s = window("remote", ConnId::Target(ssh()));
    assert_eq!(s.window_title(), "prod-1 — Containers");
    s.page = ShellPage::Monitor;
    assert_eq!(s.window_title(), "prod-1 — Activity Monitor");
    let mut c = window("remote", ConnId::Computer);
    c.computer_name = "This Mac";
    assert_eq!(c.window_title(), "Colima on this Mac — Containers");
    c.page = ShellPage::FirstRun;
    assert_eq!(c.window_title(), "Colima on this Mac");
}

// ---- the Connection Manager -------------------------------------------------------------------------------------------------------

fn manager(world: &str) -> ManagerState {
    let c = clients(world);
    ManagerState {
        targets: block_on(c.connections.list()).unwrap(),
        load: TargetsLoad::Loaded,
        colima: Some(block_on(c.machines.list()).err()),
        settings_read: true,
        ..Default::default()
    }
}

fn manager_store(state: ManagerState, world: &str) -> TcaStore<ManagerState, ManagerAction> {
    let mut store = TcaStore::with_reducer(state, manager::reducer(), deps(world));
    store.exhaustivity(Exhaustivity::Off);
    store
}

#[test]
fn case_ia_12_manager_groups_and_where_lines() {
    let m = manager("remote");
    let l = m.list();
    let computer: Vec<(&str, &str)> = l
        .computer
        .iter()
        .map(|r| (r.name.as_str(), r.place.as_str()))
        .collect();
    assert_eq!(
        computer,
        [(
            "Colima on this computer",
            "2 machines · default running · Docker 28.4"
        )]
    );
    assert_eq!(l.computer[0].slug, "colima");
    let remote: Vec<&str> = l.remote.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        remote,
        [
            "prod-1",
            "build-box",
            "lab-tls",
            "staging-2",
            "eks-staging",
            "gke-prod",
            "kind-dev"
        ]
    );
    let place = |name: &str| {
        l.remote
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .place
            .clone()
    };
    assert_eq!(place("prod-1"), "deploy@prod-1 over SSH · Docker 29.1");
    assert_eq!(place("staging-2"), "staging-2 over SSH · unreachable");
    assert!(
        place("lab-tls").contains("over TLS · Docker"),
        "{}",
        place("lab-tls")
    );
    assert_eq!(place("gke-prod"), "~/.kube/config · sign in needed");
    assert!(
        place("eks-staging").starts_with("~/.kube/config · Kubernetes"),
        "{}",
        place("eks-staging")
    );
    assert_eq!(l.picks.len(), 8);
    assert!(!l.empty);
    // An added local engine is under This computer, after Colima; its place is its socket and its containers.
    let mut m = manager("engines-picker");
    m.settings.added_engines.push(kiri().as_str().to_string());
    let l = m.list();
    let names: Vec<&str> = l.computer.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["Colima on this computer", "kiri"]);
    assert_eq!(l.computer[0].place, "1 machine · stopped");
    assert!(
        l.computer[1].place.starts_with("~/.kiri/run/docker.sock"),
        "{}",
        l.computer[1].place
    );
}

#[test]
fn case_ia_13_a_cluster_that_needs_sign_in_has_the_button() {
    let m = manager("remote");
    let l = m.list();
    let gke = l.remote.iter().find(|r| r.name == "gke-prod").unwrap();
    assert_eq!(gke.sign_in, Some(TargetId::new("kube/gke-prod")));
    assert!(l
        .remote
        .iter()
        .filter(|r| r.name != "gke-prod")
        .all(|r| r.sign_in.is_none()));
    let mut store = manager_store(m, "remote");
    store.send(
        ManagerAction::SignInTapped(TargetId::new("kube/gke-prod")),
        |_| {},
    );
    // While the sign-in runs the row says so and has no button (ia-S62).
    let row = |store: &TcaStore<ManagerState, ManagerAction>| {
        store
            .state()
            .list()
            .remote
            .into_iter()
            .find(|r| r.name == "gke-prod")
            .unwrap()
    };
    assert_eq!(row(&store).place, "~/.kube/config · signing in…");
    assert_eq!(row(&store).sign_in, None);
    store.receive_where(|a| matches!(a, ManagerAction::Tested { .. }), |_| {});
    // The fake world signs in (ia-S64): the cluster answers, the row reads its version and has no button.
    let gke = row(&store);
    assert!(
        gke.place.starts_with("~/.kube/config · Kubernetes"),
        "{}",
        gke.place
    );
    assert_eq!(gke.sign_in, None);
}

#[test]
fn case_ia_14_keys_walk_the_list_and_return_opens() {
    let mut store = manager_store(manager("remote"), "remote");
    assert_eq!(store.state().highlighted(&store.state().list()), Some(0));
    store.send(ManagerAction::Key(ManagerKey::Up), |s| {
        s.highlight = Some(0)
    });
    store.send(ManagerAction::Key(ManagerKey::Down), |s| {
        s.highlight = Some(1)
    });
    store.send(ManagerAction::Key(ManagerKey::End), |s| {
        s.highlight = Some(7)
    });
    store.send(ManagerAction::Key(ManagerKey::Down), |s| {
        s.highlight = Some(7)
    });
    store.send(ManagerAction::Key(ManagerKey::Home), |s| {
        s.highlight = Some(0)
    });
    store.send(ManagerAction::Key(ManagerKey::Down), |s| {
        s.highlight = Some(1)
    });
    store.send(ManagerAction::Key(ManagerKey::Return), |_| {});
    store.receive(
        ManagerAction::Delegate(ManagerDelegate::Open {
            conn: ConnId::Target(ssh()),
            page: None,
        }),
        |_| {},
    );
    store.send(ManagerAction::OpenTapped(ConnId::Computer), |_| {});
    store.receive(
        ManagerAction::Delegate(ManagerDelegate::Open {
            conn: ConnId::Computer,
            page: None,
        }),
        |_| {},
    );
}

#[test]
fn case_ia_15_search_filters_and_offers_an_address() {
    let mut m = manager("remote");
    m.search = "STAGING".into();
    let names: Vec<String> = m.list().remote.into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["staging-2", "eks-staging"]);
    m.search = "ci".into();
    let names: Vec<String> = m.list().remote.into_iter().map(|r| r.name).collect();
    assert_eq!(names, ["build-box"], "by tag");
    m.search = "nothing here".into();
    let l = m.list();
    assert!(l.no_match && l.add_address.is_none() && l.picks.is_empty());
    m.search = "deploy@203.0.113.7".into();
    let l = m.list();
    assert_eq!(l.add_address.as_deref(), Some("deploy@203.0.113.7"));
    let mut store = manager_store(m, "remote");
    store.send(ManagerAction::Key(ManagerKey::Return), |_| {});
    store.receive(
        ManagerAction::AddAddressTapped("deploy@203.0.113.7".into()),
        |_| {},
    );
    store.receive(
        ManagerAction::Delegate(ManagerDelegate::AddConnection {
            address: Some("deploy@203.0.113.7".into()),
        }),
        |_| {},
    );
}

#[test]
fn case_ia_16_found_engines_are_suggestions_until_added() {
    let m = manager("engines-picker");
    let l = m.list();
    let found: Vec<&str> = l.found.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        found,
        ["arcbox", "kiri", "OrbStack"],
        "the colima context is the machine's, never a suggestion"
    );
    assert_eq!(l.computer.len(), 1, "only Colima is saved");
    let mut store = manager_store(m, "engines-picker");
    store.send(ManagerAction::AddFound(kiri()), |s| {
        s.settings.added_engines = vec![kiri().as_str().to_string()]
    });
    store.skip_received();
    let l = store.state().list();
    assert_eq!(
        l.computer
            .iter()
            .map(|r| r.name.as_str())
            .collect::<Vec<_>>(),
        ["Colima on this computer", "kiri"]
    );
    assert_eq!(l.found.len(), 2);
    let stored = block_on(store.deps().clients.settings.load()).unwrap();
    assert_eq!(stored.added_engines, [kiri().as_str().to_string()]);
    // Adding it twice keeps one.
    store.send(ManagerAction::AddFound(kiri()), |_| {});
    assert_eq!(store.state().settings.added_engines.len(), 1);
}

#[test]
fn case_ia_17_empty_state_offers_the_three_actions() {
    for world in ["no-colima", "no-colima-linux"] {
        let m = manager(world);
        let l = m.list();
        assert!(l.empty, "{world}");
        assert!(l.computer.is_empty() && l.remote.is_empty());
    }
    // Docker Desktop alone: still empty, with it as a suggestion.
    let mut m = manager("no-colima");
    m.targets = vec![engine_at(
        "desktop-linux",
        "/Users/me/.docker/run/docker.sock",
        true,
    )];
    let l = m.list();
    assert!(l.empty);
    assert_eq!(l.found.len(), 1);
    assert_eq!(l.found[0].name, "Docker Desktop");
    assert_eq!(l.found[0].slug, "docker-desktop");
    assert_eq!(
        StartAction::ALL.map(|a| a.title()),
        [
            "Run Colima on this computer",
            "Use an engine you already have",
            "Connect to a remote host"
        ]
    );
    // A computer with Colima and no machine has Colima saved: not empty.
    let m = manager("empty");
    assert!(!m.list().empty);
    assert_eq!(m.list().computer[0].place, "No machine yet");
}

#[test]
fn case_ia_18_the_three_actions_route_to_the_flows() {
    let mut store = manager_store(manager("no-colima"), "no-colima");
    store.send(ManagerAction::ActionTapped(StartAction::Colima), |_| {});
    store.receive(
        ManagerAction::Delegate(ManagerDelegate::Open {
            conn: ConnId::Computer,
            page: Some(ShellPage::FirstRun),
        }),
        |_| {},
    );
    store.send(ManagerAction::ActionTapped(StartAction::Local), |s| {
        s.found_asked = 1
    });
    store.send(ManagerAction::ActionTapped(StartAction::Remote), |_| {});
    store.receive(
        ManagerAction::Delegate(ManagerDelegate::AddConnection { address: None }),
        |_| {},
    );
    store.send(ManagerAction::NewTapped, |_| {});
    store.receive(
        ManagerAction::Delegate(ManagerDelegate::AddConnection { address: None }),
        |_| {},
    );
    // With machines, Colima opens on Machines.
    let mut store = manager_store(manager("busy-20"), "busy-20");
    store.send(ManagerAction::ActionTapped(StartAction::Colima), |_| {});
    store.receive(
        ManagerAction::Delegate(ManagerDelegate::Open {
            conn: ConnId::Computer,
            page: Some(ShellPage::Machines),
        }),
        |_| {},
    );
}

#[test]
fn case_ia_19_show_on_start_and_the_start_choice() {
    let mut s = DeskSettings::default();
    assert!(s.show_manager_on_start);
    assert_eq!(manager::start_window(&s), StartWindow::Manager);
    s.last_connection = Some(ssh().as_str().to_string());
    assert_eq!(
        manager::start_window(&s),
        StartWindow::Manager,
        "the box is on"
    );
    s.show_manager_on_start = false;
    assert_eq!(
        manager::start_window(&s),
        StartWindow::Connection(ConnId::Target(ssh()))
    );
    s.last_connection = Some("colima".into());
    assert_eq!(
        manager::start_window(&s),
        StartWindow::Connection(ConnId::Computer)
    );
    s.last_connection = None;
    assert_eq!(
        manager::start_window(&s),
        StartWindow::Manager,
        "nothing opened yet"
    );
    // An older settings file has no such field: the box is on.
    let old: DeskSettings = serde_json::from_str(r#"{"first_run_done": true}"#).unwrap();
    assert!(old.show_manager_on_start && old.added_engines.is_empty());
    // The checkbox is saved.
    let mut store = manager_store(manager("busy-20"), "busy-20");
    store.send(ManagerAction::ShowOnStartToggled, |s| {
        s.settings.show_manager_on_start = false
    });
    store.skip_received();
    assert!(
        !block_on(store.deps().clients.settings.load())
            .unwrap()
            .show_manager_on_start
    );
}

#[test]
fn case_ia_20_opening_tests_only_stale_answers() {
    let mut m = manager("remote");
    m.load = TargetsLoad::Loading;
    let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    m.tested_at = vec![(ssh(), now - Duration::from_secs(10))];
    let mut store = manager_store(m, "remote");
    store.send(ManagerAction::Loaded(Ok(list("remote"))), |_| {});
    let tested = std::cell::RefCell::new(vec![]);
    store.receive_where(
        |a| {
            if let ManagerAction::Testing(ids) = a {
                *tested.borrow_mut() = ids.clone();
                true
            } else {
                false
            }
        },
        |_| {},
    );
    let tested = tested.into_inner();
    assert!(!tested.contains(&ssh()), "prod-1 answered 10 s ago");
    assert!(tested.contains(&TargetId::new("kube/gke-prod")));
    assert!(
        tested.iter().all(|id| !id.as_str().starts_with("colima/")),
        "machines are not tested"
    );
}
