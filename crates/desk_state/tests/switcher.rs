//! The connection switcher's cases (docs/test-cases-shell.md CASE-SHELL-100..111; spec docs/spec-shell.md shell-S75 to S82), on the fake
//! worlds, with `TcaStore` over the shell's own reducer. The rows, the filter, the numbers and the keys are `ShellState` functions, so
//! most cases read the list the popover would draw; the flows (choose, test, remove) go through the reducer.

use desk_model::*;
use desk_state::deps::ConstantDate;
use desk_state::shell::{
    self, ConnId, ConnKind, DotTone, Pick, ShellAction, ShellPage, ShellState, SwitcherAction,
    SwitcherKey, SwitcherLine, SwitcherSection, TargetsLoad,
};
use desk_state::{Deps, Exhaustivity, PresentationAction, TcaStore};
use futures_lite::future::block_on;
use std::sync::Arc;
use std::time::{Duration, SystemTime};

fn clients(world: &str) -> DeskClients {
    desk_fakes::World::load(world)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn loaded_state(world: &str) -> (ShellState, DeskClients) {
    let clients = clients(world);
    let list = block_on(clients.connections.list()).unwrap();
    let mut s = ShellState {
        load: TargetsLoad::Loaded,
        ..Default::default()
    };
    s.target.set(shell::first_choice(&list));
    s.targets = list;
    (s, clients)
}

fn store(world: &str) -> TcaStore<ShellState, ShellAction> {
    let (state, clients) = loaded_state(world);
    let deps = Deps::test()
        .with_clients(clients)
        .with_test_clock()
        .with_date(Arc::new(ConstantDate(
            SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000),
        )))
        .with_navigator(Default::default());
    let mut store = TcaStore::with_reducer(state, shell::reducer(), deps);
    store.exhaustivity(Exhaustivity::Off);
    store
}

fn ssh() -> TargetId {
    TargetId::new("docker/ssh://deploy@prod-1")
}

fn rows(s: &ShellState, filter: &str) -> Vec<shell::SwitcherRow> {
    s.switcher_list(filter, false)
        .lines
        .into_iter()
        .filter_map(|l| match l {
            SwitcherLine::Row { row, .. } => Some(row),
            _ => None,
        })
        .collect()
}

fn titles(s: &ShellState, filter: &str, show_all: bool) -> Vec<String> {
    s.switcher_list(filter, show_all)
        .lines
        .into_iter()
        .filter_map(|l| match l {
            SwitcherLine::Title(t) => Some(t),
            _ => None,
        })
        .collect()
}

/// A world of `n` hosts named `host-01`… for the fold, none of them a favourite but `host-03`.
fn many(n: usize) -> ShellState {
    let (mut s, _) = loaded_state("remote");
    s.targets
        .retain(|t| ConnKind::of(&t.connection.kind) == ConnKind::Computer);
    for i in 1..=n {
        let mut c = Connection::new(
            format!("host-{i:02}"),
            TargetKind::Docker {
                endpoint: DockerEndpoint::Ssh {
                    destination: SshDestination::alias(format!("host-{i:02}")),
                    socket: None,
                },
            },
        );
        c.favourite = i == 3;
        s.targets.push(ConnectionStatus {
            connection: c,
            reachability: Reachability::Reachable {
                latency_ms: i as u32,
            },
            engine_version: Some("29.1.0".into()),
            kube_version: None,
            containers: None,
            pods: None,
            last_seen: None,
        });
    }
    s
}

#[test]
fn case_shell_100_the_button_says_the_connection_and_its_state_in_words() {
    let (mut s, _) = loaded_state("remote");
    // This computer with Colima: the machine on show.
    let row = s.current_row();
    assert_eq!(
        (row.name.as_str(), row.line.as_str()),
        ("This computer", "Colima · default")
    );
    assert_eq!(
        (row.kind, row.dot, row.warn),
        (ConnKind::Computer, DotTone::Green, false)
    );
    s.computer_name = "This Mac";
    assert_eq!(s.current_row().name, "This Mac");
    // An SSH host that answers: kind, Docker version, latency.
    s.target.set(Some(ssh()));
    let row = s.current_row();
    assert_eq!(row.name, "prod-1");
    assert_eq!(row.line, "SSH · Docker 29.1 · 38 ms");
    assert_eq!((row.words.as_str(), row.dot), ("38 ms", DotTone::Green));
    // A cluster: the version, the pods.
    s.target.set(Some(TargetId::new("kube/eks-staging")));
    let row = s.current_row();
    assert_eq!(row.kind, ConnKind::Cluster);
    assert!(row.line.starts_with("Kubernetes v1."), "{}", row.line);
    // A TLS host has the lock.
    let tls = s
        .targets
        .iter()
        .find(|t| ConnKind::of(&t.connection.kind) == ConnKind::Tls)
        .expect("the remote world has a TLS host")
        .connection
        .id();
    assert_eq!(ConnKind::Tls.glyph(), "lock");
    s.target.set(Some(tls));
    assert!(
        s.current_row().line.starts_with("TLS · Docker"),
        "{}",
        s.current_row().line
    );
    // A host that does not answer is orange and says so; one being tested is grey and says "Connecting…".
    let down = s
        .targets
        .iter()
        .find(|t| t.connection.name == "staging-2")
        .unwrap()
        .connection
        .id();
    s.target.set(Some(down.clone()));
    let row = s.current_row();
    assert_eq!(
        (row.line.as_str(), row.warn, row.dot),
        ("Unreachable", true, DotTone::Orange)
    );
    s.targets
        .iter_mut()
        .find(|t| t.connection.id() == down)
        .unwrap()
        .reachability = Reachability::Connecting;
    let row = s.current_row();
    assert_eq!(
        (row.line.as_str(), row.dot, row.connecting),
        ("Connecting…", DotTone::Gray, true)
    );
}

#[test]
fn case_shell_100_a_cluster_whose_login_expired_says_sign_in_again_and_a_computer_with_nothing_says_so(
) {
    let (mut s, _) = loaded_state("remote");
    let id = TargetId::new("kube/gke-prod");
    s.targets
        .iter_mut()
        .find(|t| t.connection.id() == id)
        .unwrap()
        .reachability = Reachability::Unreachable {
        error: DeskError::new(ErrorCode::KubeAuthExpired, "Login expired"),
        since: Default::default(),
    };
    s.target.set(Some(id));
    let row = s.current_row();
    assert_eq!((row.line.as_str(), row.warn), ("Sign in again", true));
    // No engine at all on this computer.
    s.targets
        .retain(|t| ConnKind::of(&t.connection.kind) != ConnKind::Computer);
    s.target.set(None);
    let row = s.current_row();
    assert_eq!(row.id, ConnId::Computer);
    assert_eq!(
        (row.line.as_str(), row.warn, row.dot),
        ("No Docker or Colima", true, DotTone::Gray)
    );
    // Still loading: "Connecting…". Failed with nothing: "Connections unavailable".
    s.load = TargetsLoad::Loading;
    assert_eq!(s.current_row().line, "Connecting…");
    s.load = TargetsLoad::Failed(DeskError::new(ErrorCode::CommandFailed, "no"));
    s.targets.clear();
    assert_eq!(s.current_row().line, "Connections unavailable");
}

#[test]
fn case_shell_101_the_popover_lists_this_computer_then_favourites_hosts_and_clusters_with_chords() {
    let (s, _) = loaded_state("remote");
    let list = s.switcher_list("", false);
    assert_eq!(titles(&s, "", false), ["Favourites", "Hosts", "Clusters"]);
    let names: Vec<_> = rows(&s, "").into_iter().map(|r| r.name).collect();
    // The favourite is in Favourites only; hosts and clusters are by name.
    assert_eq!(names[0], "This computer");
    assert_eq!(names[1], "prod-1");
    assert_eq!(names.iter().filter(|n| *n == "prod-1").count(), 1);
    assert_eq!(&names[2..5], ["build-box", "lab-tls", "staging-2"]);
    assert_eq!(&names[5..], ["eks-staging", "gke-prod", "kind-dev"]);
    // The numbers follow the list, one to nine; the check is on the chosen row.
    let chords: Vec<_> = rows(&s, "").into_iter().map(|r| r.chord).collect();
    assert_eq!(
        chords,
        [
            Some(1),
            Some(2),
            Some(3),
            Some(4),
            Some(5),
            Some(6),
            Some(7),
            Some(8)
        ]
    );
    assert!(rows(&s, "")[0].checked);
    assert_eq!(rows(&s, "")[1].section, SwitcherSection::Favourites);
    // The foot is last: Add Remote Host… then Manage Connections….
    assert_eq!(
        &list.picks[list.picks.len() - 2..],
        [Pick::AddHost, Pick::Manage]
    );
    // With no host and no cluster the list says what to do.
    let (empty, _) = loaded_state("busy-20");
    let list = empty.switcher_list("", false);
    assert!(list.lines.iter().any(|l| matches!(l,
        SwitcherLine::Note(n) if n == "Add a host you reach over SSH to manage it here.")));
}

#[test]
fn case_shell_102_the_filter_matches_name_address_and_tag_in_any_case_and_adds_an_address() {
    let (s, _) = loaded_state("remote");
    let names = |f: &str| rows(&s, f).into_iter().map(|r| r.name).collect::<Vec<_>>();
    assert_eq!(names("PROD"), ["prod-1", "gke-prod"]);
    assert_eq!(names("box"), ["build-box"]);
    // An address matches the host's address.
    assert!(names("deploy@").iter().any(|n| n == "prod-1"));
    // A tag matches too.
    let tagged: Vec<_> = s
        .targets
        .iter()
        .filter(|t| t.connection.tags.iter().any(|g| g == "prod"))
        .map(|t| t.connection.name.clone())
        .collect();
    assert!(!tagged.is_empty());
    assert!(tagged.iter().all(|n| names("prod").contains(n)));
    // Matches carry a count in the first title.
    let t = titles(&s, "box", false);
    assert!(t[0].contains(" · 1 of 7"), "{t:?}");
    // Nothing matches and the text is an address: the only row adds it.
    let list = s.switcher_list("deploy@203.0.113.7", false);
    assert!(list.lines.iter().any(
        |l| matches!(l, SwitcherLine::Add { address, .. } if address == "deploy@203.0.113.7")
    ));
    assert_eq!(list.picks[0], Pick::Add("deploy@203.0.113.7".into()));
    // Not an address: "No connection matches".
    let list = s.switcher_list("no such thing", false);
    assert!(list
        .lines
        .iter()
        .any(|l| matches!(l, SwitcherLine::Note(n) if n == "No connection matches")));
    assert!(shell::looks_like_address("nas"));
    assert!(shell::looks_like_address("deploy@nas:2222"));
    assert!(!shell::looks_like_address("a b"));
    assert!(!shell::looks_like_address(""));
}

#[test]
fn case_shell_103_more_than_twelve_connections_fold_into_recent_and_show_all_opens_them() {
    let mut s = many(20);
    assert_eq!(titles(&s, "", false), ["Favourites", "Recent"]);
    let r = rows(&s, "");
    // This computer, the favourite, five recent; then "Show all 20 connections…".
    assert_eq!(r.len(), 1 + 1 + shell::SWITCHER_RECENT);
    let list = s.switcher_list("", false);
    assert!(list
        .lines
        .iter()
        .any(|l| matches!(l, SwitcherLine::ShowAll { total: 20, .. })));
    // Recent is the last chosen first, then the rest by name.
    s.recent = vec![
        TargetId::new("docker/ssh://host-19"),
        TargetId::new("docker/ssh://host-07"),
    ];
    let names: Vec<_> = rows(&s, "").into_iter().map(|r| r.name).collect();
    assert_eq!(&names[2..5], ["host-19", "host-07", "host-01"]);
    // The numbers are the visible order.
    assert_eq!(
        s.numbered()[2],
        ConnId::Target(TargetId::new("docker/ssh://host-19"))
    );
    // The filter looks through all of them.
    assert_eq!(rows(&s, "host-1").len(), 10);
    // Show all lists every one.
    assert_eq!(titles(&s, "", true), ["Favourites", "Hosts"]);
    assert_eq!(s.switcher_list("", true).picks.len(), 1 + 20 + 2);
}

#[test]
fn case_shell_104_choosing_a_connection_closes_the_popover_names_it_and_keeps_the_page() {
    let mut store = store("remote");
    store.send(ShellAction::ShowPage(ShellPage::Volumes), |_| {});
    store.send(ShellAction::SwitcherTapped, |_| {});
    assert!(store.state().switcher.is_presented());
    store.skip_received();
    store.send(ShellAction::Choose(ConnId::Target(ssh())), |_| {});
    store.skip_received();
    let s = store.state();
    assert!(!s.switcher.is_presented());
    assert_eq!(s.target_id(), Some(ssh()));
    assert_eq!(s.page, ShellPage::Volumes, "the page stays");
    assert_eq!(s.toast.as_deref(), Some("Showing prod-1"));
    assert_eq!(s.recent, [ssh()]);
    // Back to This computer: the engine it left.
    store.send(ShellAction::Choose(ConnId::Computer), |_| {});
    store.skip_received();
    assert_eq!(store.state().target_id(), Some(TargetId::colima("default")));
    assert_eq!(
        store.state().toast.as_deref(),
        Some("Showing This computer")
    );
    // The connection on show: nothing is said again.
    store.send(ShellAction::DismissToast, |_| {});
    store.send(ShellAction::Choose(ConnId::Computer), |_| {});
    assert_eq!(store.state().toast, None);
}

#[test]
fn case_shell_105_this_computer_returns_to_the_machine_the_person_left() {
    let mut store = store("remote");
    store.send(ShellAction::SelectTarget(TargetId::colima("work")), |_| {});
    store.skip_received();
    store.send(ShellAction::Choose(ConnId::Target(ssh())), |_| {});
    store.skip_received();
    store.send(ShellAction::Choose(ConnId::Computer), |_| {});
    store.skip_received();
    assert_eq!(store.state().target_id(), Some(TargetId::colima("work")));
    // Pressing This computer while a machine of it is on show does not switch machine.
    store.send(
        ShellAction::SelectTarget(TargetId::colima("default")),
        |_| {},
    );
    store.send(ShellAction::Choose(ConnId::Computer), |_| {});
    store.skip_received();
    assert_eq!(store.state().target_id(), Some(TargetId::colima("default")));
}

#[test]
fn case_shell_106_the_chords_choose_the_numbered_connection_and_ignore_a_number_with_none() {
    let mut store = store("remote");
    store.send(ShellAction::ChooseNumber(2), |_| {});
    store.skip_received();
    assert_eq!(
        store.state().target_id(),
        Some(ssh()),
        "2 is the favourite prod-1"
    );
    store.send(ShellAction::ChooseNumber(1), |_| {});
    store.skip_received();
    assert_eq!(store.state().current_conn(), ConnId::Computer);
    store.send(ShellAction::ChooseNumber(9), |_| {});
    assert_eq!(
        store.state().current_conn(),
        ConnId::Computer,
        "there is no ninth"
    );
}

#[test]
fn case_shell_107_up_down_home_end_and_return_walk_the_popover() {
    let mut store = store("remote");
    store.send(ShellAction::SwitcherTapped, |_| {});
    store.skip_received();
    let at = |store: &TcaStore<ShellState, ShellAction>| {
        let s = store.state();
        let open = s.switcher.as_ref().unwrap();
        s.switcher_highlight(&s.switcher_list(&open.filter, open.show_all))
    };
    assert_eq!(at(&store), 0, "the chosen row, This computer");
    store.send(ShellAction::SwitcherKey(SwitcherKey::Up), |_| {});
    assert_eq!(at(&store), 0, "no wrap");
    store.send(ShellAction::SwitcherKey(SwitcherKey::Down), |_| {});
    store.send(ShellAction::SwitcherKey(SwitcherKey::Down), |_| {});
    assert_eq!(at(&store), 2);
    store.send(ShellAction::SwitcherKey(SwitcherKey::End), |_| {});
    let list_len = {
        let s = store.state();
        s.switcher_list("", false).picks.len()
    };
    assert_eq!(
        at(&store),
        list_len - 1,
        "the last pick is Manage Connections…"
    );
    store.send(ShellAction::SwitcherKey(SwitcherKey::Home), |_| {});
    store.send(ShellAction::SwitcherKey(SwitcherKey::Down), |_| {});
    // Return chooses the highlighted row: prod-1.
    store.send(ShellAction::SwitcherKey(SwitcherKey::Return), |_| {});
    store.skip_received();
    assert_eq!(store.state().target_id(), Some(ssh()));
    assert!(!store.state().switcher.is_presented());
}

#[test]
fn case_shell_108_typing_highlights_the_first_match_and_return_on_an_address_opens_the_add_sheet() {
    let mut store = store("remote");
    store.send(ShellAction::SwitcherTapped, |_| {});
    store.skip_received();
    store.send(
        ShellAction::Switcher(PresentationAction::Presented(
            SwitcherAction::FilterChanged("deploy@203.0.113.7".into()),
        )),
        |_| {},
    );
    store.send(ShellAction::SwitcherKey(SwitcherKey::Return), |_| {});
    store.skip_received();
    let s = store.state();
    assert_eq!(s.page, ShellPage::Connections);
    assert!(s.open_add.is_some());
    assert_eq!(s.add_address.as_deref(), Some("deploy@203.0.113.7"));
    assert!(!s.switcher.is_presented());
    // Add Remote Host… without an address, and Manage Connections… with none of the sheet.
    store.send(ShellAction::ShowPage(ShellPage::Images), |_| {});
    store.send(ShellAction::ManageConnections, |_| {});
    assert_eq!(store.state().page, ShellPage::Connections);
    assert_eq!(store.state().open_add, None, "a visit shows no sheet");
    store.send(ShellAction::AddRemoteHost(None), |_| {});
    assert!(store.state().open_add.is_some());
    assert_eq!(store.state().add_address, None);
}

#[test]
fn case_shell_109_opening_the_popover_tests_only_the_answers_older_than_a_minute() {
    let mut store = store("remote");
    store.send(ShellAction::OpenSwitcher, |_| {});
    store.skip_received();
    let s = store.state();
    let remote = s
        .targets
        .iter()
        .filter(|t| ConnKind::of(&t.connection.kind) != ConnKind::Computer)
        .count();
    assert_eq!(
        s.tested_at.len(),
        remote,
        "every host and cluster was tested"
    );
    assert!(
        s.targets
            .iter()
            .all(|t| !matches!(t.reachability, Reachability::Connecting)),
        "every test answered"
    );
    // Within a minute the answers stand: nothing is tested again (the fake would answer the same, so count the rows marked).
    store.send(ShellAction::Switcher(PresentationAction::Dismiss), |_| {});
    store.send(ShellAction::OpenSwitcher, |_| {});
    store.skip_received();
    assert_eq!(store.state().tested_at.len(), remote);
    // The test says what it found: a host that does not answer stays unreachable.
    let down = store
        .state()
        .targets
        .iter()
        .find(|t| t.connection.name == "staging-2")
        .unwrap();
    assert!(!down.reachability.is_reachable());
}

#[test]
fn case_shell_110_a_connection_that_stops_answering_changes_nothing_by_itself() {
    let mut store = store("remote");
    store.send(ShellAction::Choose(ConnId::Target(ssh())), |_| {});
    store.skip_received();
    store.send(
        ShellAction::ConnectionTested {
            id: ssh(),
            at: SystemTime::UNIX_EPOCH,
            result: Box::new(Err(DeskError::new(ErrorCode::HostUnreachable, "Timed out"))),
        },
        |_| {},
    );
    store.skip_received();
    let s = store.state();
    assert_eq!(
        s.target_id(),
        Some(ssh()),
        "never switched behind the person's back"
    );
    assert!(!s.selected().unwrap().reachability.is_reachable());
    assert_eq!(s.current_row().words, "Unreachable");
}

#[test]
fn case_shell_111_a_host_that_does_not_answer_gives_every_engine_page_the_unreachable_notice() {
    let mut store = store("remote");
    let down = store
        .state()
        .targets
        .iter()
        .find(|t| t.connection.name == "staging-2")
        .unwrap()
        .connection
        .id();
    store.send(ShellAction::SelectTarget(down.clone()), |_| {});
    store.skip_received();
    let now = SystemTime::now();
    let n = store
        .state()
        .unreachable_notice(ShellPage::Containers, now)
        .expect("staging-2 does not answer");
    assert_eq!(n.title(), "staging-2 is unreachable");
    assert!(n.foot.contains("ssh "), "{}", n.foot);
    assert_eq!(n.id(), "containers.notice.unreachable");
    for page in [
        ShellPage::Machines,
        ShellPage::Pods,
        ShellPage::Commands,
        ShellPage::Monitor,
    ] {
        assert!(
            store.state().unreachable_notice(page, now).is_some(),
            "{page:?}"
        );
    }
    for page in [
        ShellPage::Connections,
        ShellPage::Settings,
        ShellPage::About,
    ] {
        assert!(
            store.state().unreachable_notice(page, now).is_none(),
            "{page:?}"
        );
    }
    // A stopped machine has its own page, not this notice.
    store.send(
        ShellAction::SelectTarget(TargetId::colima("default")),
        |_| {},
    );
    assert!(store
        .state()
        .unreachable_notice(ShellPage::Containers, now)
        .is_none());
    // Test Again tries once more at once.
    store.send(ShellAction::SelectTarget(down.clone()), |_| {});
    store.send(ShellAction::TestAgain, |_| {});
    store.skip_received();
    assert!(!matches!(
        store.state().selected().unwrap().reachability,
        Reachability::Connecting
    ));
}

// ---- fr2: Skip for Now with nothing running (F1) and the switcher's words (F3) ----------------------------------------------------

fn machine_ids(list: &[ConnectionStatus]) -> Vec<String> {
    list.iter()
        .map(|t| t.connection.id().as_str().to_string())
        .collect()
}

/// A Docker engine of this computer that does not answer (arcbox), first in the list as the connections list has it.
fn arcbox_down() -> ConnectionStatus {
    ConnectionStatus {
        connection: Connection::new(
            "arcbox",
            TargetKind::Docker {
                endpoint: DockerEndpoint::Unix {
                    path: "/Users/name/.arcbox/run/docker.sock".into(),
                },
            },
        ),
        reachability: Reachability::Unreachable {
            error: DeskError::new(ErrorCode::DockerUnreachable, "Cannot reach Docker"),
            since: Default::default(),
        },
        engine_version: None,
        kube_version: None,
        containers: None,
        pods: None,
        last_seen: None,
    }
}

fn stopped(mut list: Vec<ConnectionStatus>) -> Vec<ConnectionStatus> {
    for t in &mut list {
        t.reachability = Reachability::Unreachable {
            error: DeskError::machine_not_running("x"),
            since: Default::default(),
        };
    }
    list
}

/// Nothing answers and Colima has machines: the window opens on Colima's `default` (its page says it is stopped and has its own
/// Start), never on a Docker engine nobody chose (arcbox, first in the list); with no `default`, the first machine; with no
/// machine, the first engine.
#[test]
fn case_set_57_nothing_runs_the_window_opens_on_the_colima_default() {
    let (s, _) = loaded_state("all-stopped");
    let mut list = vec![arcbox_down()];
    list.extend(stopped(s.targets));
    let ids = machine_ids(&list);
    assert!(
        ids[0].starts_with("docker/") && ids.contains(&"colima/default".to_string()),
        "{ids:?}"
    );
    assert_eq!(
        shell::first_choice(&list),
        Some(TargetId::colima("default")),
        "{ids:?}"
    );

    list.retain(|t| t.connection.id() != TargetId::colima("default"));
    let first_machine = list
        .iter()
        .find(|t| t.connection.id().as_str().starts_with("colima/"))
        .map(|t| t.connection.id());
    assert!(first_machine.is_some(), "{:?}", machine_ids(&list));
    assert_eq!(shell::first_choice(&list), first_machine);

    list.retain(|t| !t.connection.id().as_str().starts_with("colima/"));
    assert_eq!(
        shell::first_choice(&list),
        Some(arcbox_down().connection.id())
    );
}

/// The switcher's row never claims Docker runs while nothing does: Colima's machine by its name, or "Nothing running".
#[test]
fn case_set_63_the_switcher_does_not_claim_docker_while_nothing_runs() {
    let (mut s, _) = loaded_state("all-stopped");
    s.targets = stopped(s.targets);
    s.target.set(shell::first_choice(&s.targets));
    assert_eq!(s.current_row().line, "Colima · default");
    s.targets = vec![arcbox_down()];
    s.target.set(shell::first_choice(&s.targets));
    let line = s.current_row().line;
    assert_eq!(line, "Nothing running");
    assert!(!line.contains("Docker") && !line.contains("Colima"));
}

/// A Docker engine of this computer by the socket it keeps, running or not.
fn engine_at(name: &str, path: &str, runs: bool) -> ConnectionStatus {
    let mut t = arcbox_down();
    t.connection = Connection::new(
        name,
        TargetKind::Docker {
            endpoint: DockerEndpoint::Unix { path: path.into() },
        },
    );
    if runs {
        t.reachability = Reachability::Reachable { latency_ms: 2 };
        t.engine_version = Some("27.5.1".into());
    }
    t
}

/// settings-S65 (and S50, S51): the switcher's second line names the engine that runs by its own name, never "Docker · not Colima".
/// The owner's computer, kiri running, on a Mac and on a Linux host.
#[test]
fn case_set_65_the_switcher_names_kiri_when_it_runs() {
    for world in ["engines-kiri", "engines-kiri-linux"] {
        let (s, _) = loaded_state(world);
        let kiri = s.selected().unwrap().connection.name.clone();
        assert_eq!(kiri, "kiri", "{world}");
        let row = s.current_row();
        assert_eq!(row.name, s.computer_name.to_string(), "{world}");
        assert_eq!(row.line, "kiri", "{world}");
        assert!(!row.line.contains("Docker"), "{world}: {}", row.line);
        assert!(!row.line.contains("Colima"), "{world}: {}", row.line);
    }
}

/// The other engines the same way (S51 names), the state word kept for one that does not run, and Colima's machine by its name.
#[test]
fn case_set_65_every_engine_is_named_by_what_it_is_in_the_switcher() {
    let line_of = |engine: ConnectionStatus| {
        let (mut s, _) = loaded_state("all-stopped");
        s.targets = vec![engine];
        s.target.set(shell::first_choice(&s.targets));
        s.current_row().line
    };
    for (path, words) in [
        ("/Users/name/.orbstack/run/docker.sock", "OrbStack"),
        ("/Users/name/.arcbox/run/docker.sock", "arcbox"),
        ("/Users/name/.kiri/run/docker.sock", "kiri"),
        ("/home/quin/.rd/docker.sock", "Rancher Desktop"),
        ("/var/run/docker.sock", "Docker"),
    ] {
        assert_eq!(line_of(engine_at("ctx", path, true)), words, "{path} runs");
    }
    // One that does not run says so while another one does (kiri), keeping the name; alone, nothing runs.
    let (mut s, _) = loaded_state("all-stopped");
    s.targets = vec![
        engine_at("orbstack", "/Users/name/.orbstack/run/docker.sock", false),
        engine_at("kiri", "/Users/name/.kiri/run/docker.sock", true),
    ];
    s.target.set(Some(s.targets[0].connection.id()));
    assert_eq!(s.current_row().line, "OrbStack · Not running");
    // Colima's machine keeps "Colima · <machine>", with or without another engine next to it.
    let (mut s, _) = loaded_state("busy-20");
    s.targets
        .push(engine_at("kiri", "/Users/name/.kiri/run/docker.sock", true));
    s.target.set(Some(TargetId::colima("default")));
    assert_eq!(s.current_row().line, "Colima · default");
}

/// What the engine picker lists for a state: each engine of this computer as `name · state`.
fn picker_rows(s: &ShellState) -> Vec<String> {
    s.computer_engines()
        .map(|t| {
            format!(
                "{} · {}",
                shell::engine_name(t),
                shell::engine_state_words(t)
            )
        })
        .collect()
}

/// settings-S51 (owner round R05, the owner's Mac with beta.10): the picker names each engine by what it is and says its state in words:
/// "Running", "Not running" (a socket that does not answer or is not there), a machine "Stopped"; never "Not Colima" as the state, never
/// the Docker context's raw name for an engine that has a name of its own.
#[test]
fn case_set_51_the_picker_names_engines_and_says_running_or_not_running() {
    for world in ["engines-picker", "engines-picker-linux"] {
        let (s, _) = loaded_state(world);
        assert_eq!(
            picker_rows(&s),
            [
                "default · Stopped",
                "arcbox · Not running",
                "kiri · Running",
                "OrbStack · Not running"
            ],
            "{world}"
        );
        assert!(picker_rows(&s).iter().all(|r| !r.contains("Not Colima")));
    }
    // The names of settings-S51 and the state words, engine by engine, by context and by socket.
    let word = |name: &str, path: &str, runs: bool| {
        let t = engine_at(name, path, runs);
        format!(
            "{} · {}",
            shell::engine_name(&t),
            shell::engine_state_words(&t)
        )
    };
    assert_eq!(
        word("orbstack", "/Users/me/.orbstack/run/docker.sock", false),
        "OrbStack · Not running"
    );
    assert_eq!(
        word("desktop-linux", "/Users/me/.docker/run/docker.sock", true),
        "Docker Desktop · Running"
    );
    assert_eq!(
        word("rancher-desktop", "/Users/me/.rd/docker.sock", false),
        "Rancher Desktop · Not running"
    );
    assert_eq!(
        word("podman", "/run/user/1000/podman/podman.sock", true),
        "Podman · Running"
    );
    assert_eq!(
        word("kiri", "/Users/me/.kiri/run/docker.sock", true),
        "kiri · Running"
    );
    assert_eq!(
        word("arcbox", "/Users/me/.arcbox/run/docker.sock", false),
        "arcbox · Not running"
    );
    // An engine that is starting says so.
    let mut starting = engine_at("kiri", "/Users/me/.kiri/run/docker.sock", false);
    starting.reachability = Reachability::Connecting;
    assert_eq!(shell::engine_state_words(&starting), "Starting");
}

/// The label of the picker in the toolbar follows: the engine on show by its name, with its state while it does not run.
#[test]
fn case_set_51_a_context_that_does_not_run_reads_not_running_and_a_missing_system_socket_is_left_out(
) {
    let (s, _) = loaded_state("engines-picker");
    // The system socket is not there (nothing in the owner's list for it): the list has no "Docker" row to read "Not running".
    assert!(picker_rows(&s).iter().all(|r| !r.starts_with("Docker")));
    // An engine on a socket that does not answer is a row that reads "Not running" (the person can open it).
    s.target.set(
        s.computer_engines()
            .find(|t| shell::engine_name(t) == "OrbStack")
            .map(|t| t.connection.id()),
    );
    assert_eq!(
        s.current_row().line,
        "OrbStack · Not running",
        "the engine on show keeps its state"
    );
}

/// settings-S52: one row per engine. A Docker context whose endpoint is a Colima machine's socket, and the machine's own context
/// (`colima`, `colima-<name>`), is that machine: one row, the machine's.
#[test]
fn case_set_52_one_row_per_engine_the_colima_context_is_merged_into_the_machine() {
    for world in ["engines-picker", "engines-picker-linux"] {
        let (s, _) = loaded_state(world);
        // The world holds the colima context as an engine of its own (the owner's beta.10 list had five rows)...
        let all = s
            .targets
            .iter()
            .filter(|t| ConnKind::of(&t.connection.kind) == ConnKind::Computer)
            .count();
        assert_eq!(all, 5, "{world}");
        // ...the picker lists four, each once, and `colima` is not one of them.
        let names: Vec<String> = s.computer_engines().map(shell::engine_name).collect();
        assert_eq!(names, ["default", "arcbox", "kiri", "OrbStack"], "{world}");
        let mut unique = names.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), names.len(), "{world}");
    }
    // By the socket: a Colima home anywhere, and a machine other than default.
    let (mut s, _) = loaded_state("busy-20");
    s.targets.push(engine_at(
        "work-sock",
        "/Users/me/.colima/work/docker.sock",
        false,
    ));
    s.targets.push(engine_at(
        "ctx",
        "/tmp/dk-x/colima/default/docker.sock",
        true,
    ));
    assert!(
        s.computer_engines()
            .all(|t| !t.connection.id().as_str().contains("colima/") || {
                matches!(t.connection.kind, TargetKind::Colima { .. })
            }),
        "no Docker row of a machine's socket"
    );
    let work_there = s
        .targets
        .iter()
        .any(|t| matches!(&t.connection.kind, TargetKind::Colima { profile } if profile == "work"));
    // `work` is a machine of busy-20 (stopped): its socket's row folds into it; without such a machine the engine stays a row.
    let engine = engine_at("work-sock", "/Users/me/.colima/work/docker.sock", false);
    assert_eq!(s.is_machine_alias(&engine), work_there);
    let (mut lone, _) = loaded_state("empty");
    lone.targets = vec![engine_at(
        "colima",
        "/Users/me/.colima/default/docker.sock",
        false,
    )];
    assert_eq!(
        picker_rows(&lone).len(),
        1,
        "no machine: the context is the row"
    );
    // By the machine's own context name, whatever socket it names.
    let (mut s, _) = loaded_state("busy-20");
    s.targets
        .push(engine_at("colima-work", "/elsewhere/docker.sock", false));
    assert_eq!(s.is_machine_alias(s.targets.last().unwrap()), work_there);
    // An engine that merely has "colima" in a longer name is not a machine's context.
    assert!(!s.is_machine_alias(&engine_at("colimax", "/a/b/docker.sock", false)));
}

/// The row ids are the engines' own: `toolbar.engine.<name>`, one per engine (settings-S52), so a press acts on that row.
#[test]
fn case_set_52_the_rows_of_the_picker_have_their_own_names() {
    let (s, _) = loaded_state("engines-picker");
    let mut slugs: Vec<String> = s
        .computer_engines()
        .map(|t| shell::engine_name(t).to_lowercase())
        .collect();
    slugs.sort();
    assert_eq!(slugs, ["arcbox", "default", "kiri", "orbstack"]);
}

/// docker commands go to kiri: the chip keeps "not Colima" (the meaning is "docker goes elsewhere") and the sentences name the engine.
#[test]
fn case_set_51_not_colima_names_the_engine_docker_commands_go_to() {
    assert_eq!(
        shell::DockerTarget::from_context("kiri").engine(),
        Some("kiri")
    );
    assert_eq!(
        shell::DockerTarget::from_context("orbstack").engine(),
        Some("OrbStack")
    );
    assert_eq!(
        shell::DockerTarget::from_context("desktop-linux").engine(),
        Some("Docker Desktop")
    );
    assert_eq!(
        shell::DockerTarget::from_context("default").engine(),
        Some("Docker")
    );
    assert_eq!(
        shell::DockerTarget::from_context("colima-work").engine(),
        None
    );
    assert_eq!(
        shell::DockerTarget::from_context("kiri").words(),
        "Not Colima"
    );
    let (mut s, _) = loaded_state("busy-20");
    s.docker = shell::DockerTarget::from_context("kiri");
    assert_eq!(
        s.docker_sentence().as_deref(),
        Some("docker commands in Terminal go to kiri, not Colima. This page shows what runs on default.")
    );
}

/// settings-S65 (owner message of R05): the popover's row for this computer names the engine the window is on, as the switcher's line
/// does: "This Mac · kiri" on kiri, "Colima" on a machine; never "Colima" while the window is on another engine.
#[test]
fn case_set_65_the_computer_row_names_the_current_engine() {
    for world in ["engines-picker", "engines-kiri", "engines-kiri-linux"] {
        let (s, _) = loaded_state(world);
        assert_eq!(
            s.selected().map(shell::engine_name).as_deref(),
            Some("kiri")
        );
        let row = rows(&s, "")
            .into_iter()
            .find(|r| r.id == ConnId::Computer)
            .unwrap();
        assert_eq!(row.words, "kiri", "{world}");
        assert_eq!(row.words, row.line, "{world}: the row and the line agree");
    }
    // On the machine the row says Colima, with a running one next to kiri.
    let (mut s, _) = loaded_state("busy-20");
    s.targets
        .push(engine_at("kiri", "/Users/name/.kiri/run/docker.sock", true));
    s.target.set(Some(TargetId::colima("default")));
    let row = rows(&s, "")
        .into_iter()
        .find(|r| r.id == ConnId::Computer)
        .unwrap();
    assert_eq!(row.words, "Colima");
    // Moved to kiri, the same row follows.
    s.target
        .set(Some(s.targets.last().unwrap().connection.id()));
    let row = rows(&s, "")
        .into_iter()
        .find(|r| r.id == ConnId::Computer)
        .unwrap();
    assert_eq!(row.words, "kiri");
}
