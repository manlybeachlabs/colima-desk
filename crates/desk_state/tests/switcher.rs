//! The window head's and the connection list's cases (docs/test-cases-shell.md CASE-SHELL-100, 110, 111; the settings cases of the
//! engines; spec docs/spec-connections-ia.md, which replaced the switcher's popover of shell-S75 to S82), on the fake worlds, with
//! `TcaStore` over the shell's own reducer. The popover's own cases (CASE-SHELL-101 to 109) went with it: the Connection Manager's are
//! in `tests/connections_ia.rs`.

use desk_model::*;
use desk_state::deps::ConstantDate;
use desk_state::shell::{
    self, ConnId, ConnKind, DotTone, ShellAction, ShellPage, ShellState, TargetsLoad,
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

/// The window of `conn`, its own target chosen.
fn window(world: &str, conn: ConnId) -> ShellState {
    let (s, _) = loaded_state(world);
    let s = s.locked_to(conn);
    s.target.set(s.window_choice());
    s
}

fn store_of(world: &str, conn: ConnId) -> TcaStore<ShellState, ShellAction> {
    let (state, clients) = loaded_state(world);
    let state = state.locked_to(conn);
    state.target.set(state.window_choice());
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

fn rows(s: &ShellState) -> Vec<shell::SwitcherRow> {
    s.all_connections()
}

#[test]
fn case_shell_100_the_button_says_the_connection_and_its_state_in_words() {
    let (mut s, _) = loaded_state("remote");
    // Colima on this computer: the machine on show.
    let row = s.current_row();
    assert_eq!(
        (row.name.as_str(), row.line.as_str()),
        ("Colima on this computer", "Colima · default")
    );
    assert_eq!(
        (row.kind, row.dot, row.warn),
        (ConnKind::Computer, DotTone::Green, false)
    );
    s.computer_name = "This Mac";
    assert_eq!(s.current_row().name, "Colima on this Mac");
    // An SSH host's window: kind, Docker version, latency.
    let row = window("remote", ConnId::Target(ssh())).current_row();
    assert_eq!(row.name, "prod-1");
    assert_eq!(row.line, "SSH · Docker 29.1 · 38 ms");
    assert_eq!((row.words.as_str(), row.dot), ("38 ms", DotTone::Green));
    // A cluster: the version, the pods.
    let row = window("remote", ConnId::Target(TargetId::new("kube/eks-staging"))).current_row();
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
    let line = window("remote", ConnId::Target(tls)).current_row().line;
    assert!(line.starts_with("TLS · Docker"), "{line}");
    // A host that does not answer is orange and says so; one being tested is grey and says "Connecting…".
    let down = s
        .targets
        .iter()
        .find(|t| t.connection.name == "staging-2")
        .unwrap()
        .connection
        .id();
    let mut w = window("remote", ConnId::Target(down.clone()));
    let row = w.current_row();
    assert_eq!(
        (row.line.as_str(), row.warn, row.dot),
        ("Unreachable", true, DotTone::Orange)
    );
    w.targets
        .iter_mut()
        .find(|t| t.connection.id() == down)
        .unwrap()
        .reachability = Reachability::Connecting;
    let row = w.current_row();
    assert_eq!(
        (row.line.as_str(), row.dot, row.connecting),
        ("Connecting…", DotTone::Gray, true)
    );
}

#[test]
fn case_shell_100_a_cluster_whose_login_expired_says_sign_in_again_and_a_computer_with_nothing_says_so(
) {
    let id = TargetId::new("kube/gke-prod");
    let mut w = window("remote", ConnId::Target(id.clone()));
    w.targets
        .iter_mut()
        .find(|t| t.connection.id() == id)
        .unwrap()
        .reachability = Reachability::Unreachable {
        error: DeskError::new(ErrorCode::KubeAuthExpired, "Login expired"),
        since: Default::default(),
    };
    let row = w.current_row();
    assert_eq!((row.line.as_str(), row.warn), ("Sign in needed", true));
    // No Colima machine on this computer: the Colima head says why, in words.
    let (mut s, _) = loaded_state("remote");
    s.targets
        .retain(|t| ConnKind::of(&t.connection.kind) != ConnKind::Computer);
    s.target.set(None);
    let row = s.current_row();
    assert_eq!(row.id, ConnId::Computer);
    assert_eq!((row.warn, row.dot), (true, DotTone::Gray));
    s.colima_check = Some(Some(DeskError::colima_not_installed()));
    assert_eq!(s.current_row().line, "Colima is not installed");
    s.colima_check = Some(None);
    assert_eq!(s.current_row().line, "No machine yet");
    // Still loading: "Connecting…". Failed with nothing: "Connections unavailable".
    s.load = TargetsLoad::Loading;
    assert_eq!(s.current_row().line, "Connecting…");
    s.load = TargetsLoad::Failed(DeskError::new(ErrorCode::CommandFailed, "no"));
    s.targets.clear();
    assert_eq!(s.current_row().line, "Connections unavailable");
}

#[test]
fn case_shell_110_a_connection_that_stops_answering_changes_nothing_by_itself() {
    let mut store = store_of("remote", ConnId::Target(ssh()));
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
    let (s, _) = loaded_state("remote");
    let down = s
        .targets
        .iter()
        .find(|t| t.connection.name == "staging-2")
        .unwrap()
        .connection
        .id();
    let mut store = store_of("remote", ConnId::Target(down.clone()));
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
    let mut colima = store_of("remote", ConnId::Computer);
    colima.send(ShellAction::SelectTarget(TargetId::colima("work")), |_| {});
    assert!(colima
        .state()
        .unreachable_notice(ShellPage::Containers, now)
        .is_none());
    // Test Again tries once more at once.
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

/// The window's head never claims Docker runs while nothing does: Colima's machine by its name and its state; a local engine that does
/// not run says "Not running", never "Docker".
#[test]
fn case_set_63_the_switcher_does_not_claim_docker_while_nothing_runs() {
    let (mut s, _) = loaded_state("all-stopped");
    s.targets = stopped(s.targets);
    s.target.set(shell::first_choice(&s.targets));
    assert_eq!(s.current_row().line, "Colima · default · Stopped");
    s.targets = vec![arcbox_down()];
    let w = s.locked_to(ConnId::Target(arcbox_down().connection.id()));
    w.target.set(w.window_choice());
    let line = w.current_row().line;
    assert_eq!(line, "Not running");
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

/// settings-S65 (and S50, S51), now with a window per connection (ia-S02): kiri is a connection of its own, its window's head names it
/// "kiri" with its Docker, never "Docker · not Colima", never "Colima". The owner's computer, kiri running, on a Mac and on a Linux host.
#[test]
fn case_set_65_the_switcher_names_kiri_when_it_runs() {
    for world in ["engines-kiri", "engines-kiri-linux"] {
        let (s, _) = loaded_state(world);
        let kiri = s
            .targets
            .iter()
            .find(|t| t.connection.name == "kiri")
            .unwrap()
            .connection
            .id();
        let w = window(world, ConnId::Target(kiri));
        let row = w.current_row();
        assert_eq!(row.name, "kiri", "{world}");
        assert_eq!(row.kind, ConnKind::Local, "{world}");
        assert_eq!(row.line, "Docker 27.5", "{world}");
        assert!(!row.line.contains("Colima"), "{world}: {}", row.line);
        // The Colima window of the same computer stays on Colima's machine.
        let c = window(world, ConnId::Computer);
        assert_eq!(c.target_id(), Some(TargetId::colima("default")), "{world}");
    }
}

/// The other engines the same way (S51 names), the state word kept for one that does not run, and Colima's machine by its name.
#[test]
fn case_set_65_every_engine_is_named_by_what_it_is_in_the_switcher() {
    let head = |engine: ConnectionStatus| {
        let (mut s, _) = loaded_state("all-stopped");
        let id = engine.connection.id();
        s.targets = vec![engine];
        let w = s.locked_to(ConnId::Target(id));
        w.target.set(w.window_choice());
        w.current_row()
    };
    for (context, path, words) in [
        (
            "orbstack",
            "/Users/name/.orbstack/run/docker.sock",
            "OrbStack",
        ),
        ("arcbox", "/Users/name/.arcbox/run/docker.sock", "arcbox"),
        ("kiri", "/Users/name/.kiri/run/docker.sock", "kiri"),
        (
            "rancher-desktop",
            "/home/quin/.rd/docker.sock",
            "Rancher Desktop",
        ),
        ("default", "/var/run/docker.sock", "Docker"),
    ] {
        assert_eq!(
            head(engine_at(context, path, true)).name,
            words,
            "{path} runs"
        );
    }
    // One that does not run says so, keeping the name.
    let row = head(engine_at(
        "orbstack",
        "/Users/name/.orbstack/run/docker.sock",
        false,
    ));
    assert_eq!(
        (row.name.as_str(), row.line.as_str()),
        ("OrbStack", "Not running")
    );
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
        // The machine picker lists the Colima machines only (ia-S13); the other engines are connections of their own, named by what
        // they are, with their state in words.
        assert_eq!(picker_rows(&s), ["default · Stopped"], "{world}");
        let others: Vec<String> = rows(&s)
            .into_iter()
            .filter(|r| r.kind == ConnKind::Local)
            .map(|r| format!("{} · {}", r.name, r.words))
            .collect();
        assert_eq!(
            others,
            [
                "arcbox · Not running",
                "kiri · Running",
                "OrbStack · Not running"
            ],
            "{world}"
        );
        assert!(others.iter().all(|r| !r.contains("Not Colima")));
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

/// An engine whose socket does not answer is a connection that reads "Not running" (the person can open it); the system socket that is
/// not there is no connection at all.
#[test]
fn case_set_51_a_context_that_does_not_run_reads_not_running_and_a_missing_system_socket_is_left_out(
) {
    let (s, _) = loaded_state("engines-picker");
    assert!(rows(&s).iter().all(|r| r.name != "Docker"));
    let orb = s
        .local_engines()
        .find(|t| shell::engine_name(t) == "OrbStack")
        .map(|t| t.connection.id())
        .unwrap();
    let w = window("engines-picker", ConnId::Target(orb));
    assert_eq!(
        (w.current_row().name.as_str(), w.current_row().line.as_str()),
        ("OrbStack", "Not running"),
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
            .filter(|t| ConnKind::of(&t.connection.kind).is_local())
            .count();
        assert_eq!(all, 5, "{world}");
        // ...the list has four connections, each once, and `colima` is not one of them: it is the machine's (ia-S01).
        let names: Vec<String> = rows(&s).into_iter().map(|r| r.name).collect();
        assert_eq!(
            names,
            ["Colima on this computer", "arcbox", "kiri", "OrbStack"],
            "{world}"
        );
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
        lone.local_engines().count(),
        1,
        "no machine: the context is a connection of its own"
    );
    // By the machine's own context name, whatever socket it names.
    let (mut s, _) = loaded_state("busy-20");
    s.targets
        .push(engine_at("colima-work", "/elsewhere/docker.sock", false));
    assert_eq!(s.is_machine_alias(s.targets.last().unwrap()), work_there);
    // An engine that merely has "colima" in a longer name is not a machine's context.
    assert!(!s.is_machine_alias(&engine_at("colimax", "/a/b/docker.sock", false)));
}

/// The row ids are the engines' own, one per connection (settings-S52), so a press acts on that row.
#[test]
fn case_set_52_the_rows_of_the_picker_have_their_own_names() {
    let (s, _) = loaded_state("engines-picker");
    let mut slugs: Vec<String> = rows(&s)
        .into_iter()
        .map(|r| desk_state::manager::slug(&r.name))
        .collect();
    slugs.sort();
    assert_eq!(
        slugs,
        ["arcbox", "colima-on-this-computer", "kiri", "orbstack"]
    );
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

/// settings-S65, with a window per connection: the Colima row always says Colima, whatever else runs; kiri is its own row with its own
/// words, and the row and the head of its window agree.
#[test]
fn case_set_65_the_computer_row_names_the_current_engine() {
    for world in ["engines-picker", "engines-kiri", "engines-kiri-linux"] {
        let (s, _) = loaded_state(world);
        let all = rows(&s);
        let colima = all.iter().find(|r| r.id == ConnId::Computer).unwrap();
        assert_eq!(colima.words, "Colima", "{world}");
        let kiri = all.iter().find(|r| r.name == "kiri").unwrap();
        assert_eq!(kiri.words, "Running", "{world}");
        let w = window(world, kiri.id.clone());
        assert_eq!(
            w.current_row().line,
            kiri.line,
            "{world}: the row and the head agree"
        );
    }
}
