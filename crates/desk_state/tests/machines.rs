// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Reducer tests of the Machines page and its sheet, on the fake world, translated from `Tests/FeatureMachinesTests`. Names carry the
//! spec ids (`machines-Snn`, `machines-sheet-Snn`) listed in `docs/test-cases-machines*.md`.
//!
//! Exhaustive, as the Swift tests: `store_with` builds a `TcaStore` with exhaustivity ON. Every `send` states the state change, every
//! action an effect sends is `receive`d, and each test ends with `OnDisappear` + `finish()` (nothing left running). The one place
//! exhaustivity goes OFF is `run_world`: a start, stop, restart, delete, edit or create on the fake world publishes a long run of
//! operation snapshots and list reloads, and stating each one would take dozens of lines for no gain; the test turns it ON again
//! as soon as the world is at rest and asserts what the run ended in.

use desk_model::*;
use desk_state::app::Page;
use desk_state::machines::*;
use desk_state::{
    Deps, Effect, Exhaustivity, Navigator, PresentationAction, Presents, Reducer, Shared, TcaStore,
};
use futures_lite::future::block_on;
use std::cell::RefCell;
use std::time::Duration;

type Store = TcaStore<MachinesState, Action>;

fn world(name: &str) -> DeskClients {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

/// A store on a fake world, exhaustive (`TcaStore`'s default; nothing switches it off here).
fn store_with(name: &str) -> (Store, DeskClients, Navigator) {
    let clients = world(name);
    let nav = Navigator::default();
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_navigator(nav.clone());
    let mut state = MachinesState::new(Shared::new(None));
    state.mac_engines = true;
    let store = TcaStore::with_reducer(state, machines_reducer(), deps);
    (store, clients, nav)
}

fn colima(name: &str) -> TargetId {
    TargetId::colima(name)
}

fn docker_now(clients: &DeskClients) -> Option<String> {
    block_on(clients.system.docker_contexts())
        .ok()
        .and_then(|c| c.into_iter().find(|c| c.is_current).map(|c| c.name))
}

/// What the page reads for the detail of `name`: its configuration, and live use when it runs.
fn detail_of(clients: &DeskClients, name: &str) -> (Option<MachineConfig>, Option<VmUsage>) {
    let running = block_on(clients.machines.list())
        .unwrap()
        .iter()
        .any(|m| m.name == name && m.status == MachineStatus::Running);
    let config = block_on(clients.machines.config(&colima(name))).ok();
    let usage = if running {
        block_on(clients.machines.usage(&colima(name))).ok()
    } else {
        None
    };
    (config, usage)
}

fn receive_detail(store: &mut Store, clients: &DeskClients, name: &str) {
    let (config, usage) = detail_of(clients, name);
    store.receive(
        Action::DetailLoaded {
            name: name.into(),
            config: config.clone(),
            usage,
        },
        |s| {
            s.detail.config = config;
            s.detail.usage = usage;
        },
    );
}

/// Every action `OnAppear` brings back, in order: the list (first machine selected, or the error), the operations twice (the current
/// ones, then the stream's first), the docker target, the delegate to the shell, and the detail of the selected machine.
fn receive_open(store: &mut Store, clients: &DeskClients) {
    let list = block_on(clients.machines.list());
    let ops = block_on(clients.operations.current());
    let docker = docker_now(clients);
    let mut first = None;
    let mut missing = false;
    let mut listed = false;
    match list {
        Ok(list) => {
            listed = true;
            first = list.first().map(|m| m.name.clone());
            store.receive(Action::Loaded(Ok(list.clone())), |s| {
                s.is_loading = false;
                s.has_loaded = true;
                s.machines = list.clone();
                if let Some(n) = &first {
                    s.selection = Some(n.clone());
                    s.target.set(Some(colima(n)));
                }
            });
        }
        Err(e) => {
            missing = e.code == ErrorCode::ColimaNotInstalled;
            store.receive(Action::Loaded(Err(e.clone())), |s| {
                s.is_loading = false;
                s.has_loaded = true;
                s.colima_missing = missing;
                s.error = Some(e.clone());
            });
        }
    }
    for _ in 0..2 {
        store.receive(Action::OperationsUpdated(ops.clone()), |s| {
            s.ops = ops.clone()
        });
    }
    store.receive(Action::DockerTargetLoaded(docker.clone()), |s| {
        s.docker_target = docker.clone()
    });
    if listed || missing {
        store.receive(
            Action::Delegate(Delegate::ColimaAvailable(!missing)),
            |_| {},
        );
    }
    if let Some(n) = first {
        receive_detail(store, clients, &n);
    }
}

/// The page opened on a world, everything it read received. Only the operations stream is still running.
fn opened(name: &str) -> (Store, DeskClients, Navigator) {
    let (mut store, clients, nav) = store_with(name);
    store.send(Action::OnAppear, |s| s.is_loading = true);
    receive_open(&mut store, &clients);
    (store, clients, nav)
}

/// Leaving the page stops every read; nothing is left running or unreceived.
fn close(store: &mut Store) {
    store.send(Action::OnDisappear, |_| {});
    store.finish();
}

/// Lets the fake world finish what was asked (an operation publishes a long run of snapshots and reloads). The only place the tests
/// switch exhaustivity off; it is on again when this returns.
fn run_world(store: &mut Store) {
    store.exhaustivity(Exhaustivity::Off);
    for _ in 0..40 {
        store.skip_received();
        std::thread::sleep(Duration::from_millis(2));
    }
    store.skip_received();
    store.exhaustivity(Exhaustivity::On);
}

/// Selects a machine and receives its detail (a machine already selected changes nothing).
fn select(store: &mut Store, clients: &DeskClients, name: &str) {
    if store.state().selection.as_deref() == Some(name) {
        store.send(Action::Selected(Some(name.into())), |_| {});
        return;
    }
    store.send(Action::Selected(Some(name.into())), |s| {
        s.selection = Some(name.into());
        s.tab = DetailTab::Info;
        s.target.set(Some(colima(name)));
        s.detail = DetailState::default();
    });
    receive_detail(store, clients, name);
}

fn names(store: &Store) -> Vec<String> {
    store
        .state()
        .machines
        .iter()
        .map(|m| m.name.clone())
        .collect()
}

#[test]
fn machines_s01_loading_state() {
    let (mut store, clients, _) = store_with("busy-20");
    store.send(Action::OnAppear, |s| s.is_loading = true);
    // Before the list arrives the page is loading, with no rows.
    assert!(store.state().is_loading);
    assert!(store.state().load_state_is_loading());
    assert!(store.state().machines.is_empty());
    receive_open(&mut store, &clients);
    assert!(!store.state().load_state_is_loading());
    close(&mut store);
}

#[test]
fn machines_s02_rows_show_the_machines_and_first_is_selected() {
    let (mut store, _, _) = opened("two-running");
    assert!(store.state().has_loaded);
    assert!(store.state().machines.len() >= 2);
    assert_eq!(
        store.state().selection.as_deref(),
        Some(store.state().machines[0].name.as_str())
    );
    assert!(store.state().subtitle().contains("running"));
    close(&mut store);
}

#[test]
fn machines_s03_no_machine_yet() {
    let (mut store, _, _) = opened("empty");
    assert!(store.state().has_loaded);
    assert!(store.state().machines.is_empty());
    assert_eq!(store.state().subtitle(), "No machines");
    assert!(store.state().error.is_none());
    close(&mut store);
}

#[test]
fn machines_s04_colima_is_not_installed() {
    let (mut store, _, _) = opened("no-colima");
    assert!(store.state().colima_missing);
    assert_eq!(
        store.state().error.as_ref().map(|e| e.code),
        Some(ErrorCode::ColimaNotInstalled)
    );
    close(&mut store);
}

#[test]
fn machines_s04_the_shell_is_told_colima_is_missing() {
    // Exhaustive: the delegate is what the shell reads to hide the Colima group.
    let mut store: Store = TcaStore::with_reducer(
        MachinesState::new(Shared::new(None)),
        machines_reducer(),
        Deps::test()
            .with_clients(world("no-colima"))
            .with_test_clock(),
    );
    let e = DeskError::colima_not_installed();
    store.send(Action::Loaded(Err(e.clone())), |s| {
        s.is_loading = false;
        s.has_loaded = true;
        s.colima_missing = true;
        s.error = Some(e.clone());
    });
    store.receive(Action::Delegate(Delegate::ColimaAvailable(false)), |_| {});
    store.finish();
}

#[test]
fn machines_s05_the_list_cannot_be_read_and_try_again() {
    let (mut store, clients, _) = opened("error");
    assert!(store.state().error.is_some());
    assert!(!store.state().colima_missing);
    store.send(Action::RetryTapped, |s| s.is_loading = true);
    assert!(store.state().is_loading);
    let e = block_on(clients.machines.list()).unwrap_err();
    store.receive(Action::Loaded(Err(e)), |s| s.is_loading = false);
    assert!(!store.state().is_loading);
    close(&mut store);
}

#[test]
fn machines_s05_details_on_the_error_screen_shows_and_hides_more_and_try_again_closes_it() {
    // review L-new 5: Swift's error has Try Again and Details; Details says more under the sentence.
    let (mut store, clients, _) = opened("error");
    assert!(!store.state().error_details_open);
    store.send(Action::ErrorDetailsTapped, |s| s.error_details_open = true);
    store.send(Action::ErrorDetailsTapped, |s| s.error_details_open = false);
    store.send(Action::ErrorDetailsTapped, |s| s.error_details_open = true);
    // Try Again starts over with the lines closed.
    store.send(Action::RetryTapped, |s| {
        s.error_details_open = false;
        s.is_loading = true;
    });
    let e = block_on(clients.machines.list()).unwrap_err();
    store.receive(Action::Loaded(Err(e)), |s| s.is_loading = false);
    close(&mut store);
}

#[test]
fn machines_s06_selecting_a_machine_shows_its_detail() {
    let (mut store, clients, _) = opened("busy-20");
    let target = store.state().target.clone();
    select(&mut store, &clients, "work");
    assert_eq!(store.state().selection.as_deref(), Some("work"));
    assert_eq!(store.state().tab, DetailTab::Info);
    assert_eq!(target.get(), Some(TargetId::colima("work")));
    assert!(store.state().detail.config.is_some());
    close(&mut store);
}

#[test]
fn machines_s06_arrow_keys_move_the_selection_and_the_ends_stop() {
    let (mut store, clients, _) = opened("busy-20");
    let first = names(&store)[0].clone();
    // At the first row, up changes nothing.
    store.send(Action::SelectStep(-1), |_| {});
    assert_eq!(store.state().selection.as_deref(), Some(first.as_str()));
    let second = names(&store)[1].clone();
    store.send(Action::SelectStep(1), |s| {
        s.selection = Some(second.clone());
        s.target.set(Some(colima(&second)));
        s.detail = DetailState::default();
    });
    receive_detail(&mut store, &clients, &second);
    assert_eq!(
        store.state().selection.as_deref(),
        Some(names(&store)[1].as_str())
    );
    // Down 50 times: one machine per press until the last, which stops.
    let all = names(&store);
    for step in 2..52 {
        match all.get(step) {
            Some(next) => {
                store.send(Action::SelectStep(1), |s| {
                    s.selection = Some(next.clone());
                    s.target.set(Some(colima(next)));
                    s.detail = DetailState::default();
                });
                receive_detail(&mut store, &clients, next);
            }
            None => store.send(Action::SelectStep(1), |_| {}),
        }
    }
    assert_eq!(
        store.state().selection.as_deref(),
        names(&store).last().map(|s| s.as_str())
    );
    close(&mut store);
}

#[test]
fn machines_s06_a_target_chosen_in_the_shell_selects_that_machine_and_a_foreign_one_changes_nothing(
) {
    let (mut store, clients, _) = opened("busy-20");
    store.send(Action::ObserveTarget, |_| {});
    let second = names(&store)[1].clone();
    // The chip in the shell writes the shared target: the page follows (it is not built again, so the table keeps its focus).
    store.state().target.set(Some(colima(&second)));
    store.receive(Action::TargetChanged(Some(colima(&second))), |s| {
        s.selection = Some(second.clone());
        s.tab = DetailTab::Info;
        s.detail = DetailState::default();
    });
    receive_detail(&mut store, &clients, &second);
    // A Docker target is not a machine: the selection stays.
    let docker = TargetId::new("docker/unix:///var/run/docker.sock");
    store.state().target.set(Some(docker.clone()));
    store.receive(Action::TargetChanged(Some(docker)), |_| {});
    assert_eq!(store.state().selection.as_deref(), Some(second.as_str()));
    close(&mut store);
}

fn stopped_name(store: &Store) -> String {
    store
        .state()
        .machines
        .iter()
        .find(|m| m.status == MachineStatus::Stopped)
        .map(|m| m.name.clone())
        .expect("a stopped machine")
}

#[test]
fn machines_s07_starting_a_machine_shows_progress_then_running() {
    let (mut store, clients, _) = opened("busy-20");
    let name = stopped_name(&store);
    store.send(
        Action::RowAction {
            name: name.clone(),
            action: RowAction::Start,
        },
        |s| {
            s.pending.insert(name.clone(), OperationKind::Start);
        },
    );
    assert_eq!(
        store.state().pending.get(&name),
        Some(&OperationKind::Start)
    );
    run_world(&mut store);
    let after = block_on(clients.machines.list()).unwrap();
    assert_eq!(
        after.iter().find(|m| m.name == name).unwrap().status,
        MachineStatus::Running
    );
    assert!(store.state().pending.is_empty());
    assert_eq!(
        store.state().machine(&name).map(|m| m.status),
        Some(MachineStatus::Running)
    );
    close(&mut store);
}

fn running_name(store: &Store) -> String {
    store
        .state()
        .machines
        .iter()
        .find(|m| m.status == MachineStatus::Running)
        .map(|m| m.name.clone())
        .expect("a running machine")
}

#[test]
fn machines_s08_stopping_a_machine() {
    let (mut store, _, _) = opened("busy-20");
    let name = running_name(&store);
    store.send(
        Action::RowAction {
            name: name.clone(),
            action: RowAction::Stop,
        },
        |s| {
            s.pending.insert(name.clone(), OperationKind::Stop);
        },
    );
    run_world(&mut store);
    assert_eq!(
        store.state().machine(&name).map(|m| m.status),
        Some(MachineStatus::Stopped)
    );
    close(&mut store);
}

#[test]
fn machines_s09_restarting_a_machine_ends_running() {
    let (mut store, _, _) = opened("busy-20");
    let name = running_name(&store);
    store.send(
        Action::RowAction {
            name: name.clone(),
            action: RowAction::Restart,
        },
        |s| {
            s.pending.insert(name.clone(), OperationKind::Restart);
        },
    );
    run_world(&mut store);
    assert_eq!(
        store.state().machine(&name).map(|m| m.status),
        Some(MachineStatus::Running)
    );
    close(&mut store);
}

#[test]
fn machines_s10_delete_asks_first_and_keeps_the_data() {
    let (mut store, clients, _) = opened("busy-20");
    let name = stopped_name(&store);
    store.send(Action::DeleteTapped(name.clone()), |s| {
        s.delete = Presents::some(DeleteState {
            name: name.clone(),
            with_data: false,
        });
    });
    assert!(!store.state().delete.as_ref().unwrap().with_data);
    store.send(
        Action::Delete(PresentationAction::Presented(DeleteAction::Confirm)),
        |s| {
            s.delete = Presents::none();
            s.pending.insert(name.clone(), OperationKind::Delete);
        },
    );
    run_world(&mut store);
    assert!(!names(&store).contains(&name));
    let left = block_on(clients.machines.list()).unwrap();
    assert!(left.iter().all(|m| m.name != name));
    close(&mut store);
}

#[test]
fn machines_s11_delete_can_also_delete_the_data() {
    let (mut store, _, _) = opened("busy-20");
    let name = stopped_name(&store);
    store.send(Action::DeleteTapped(name.clone()), |s| {
        s.delete = Presents::some(DeleteState {
            name: name.clone(),
            with_data: false,
        });
    });
    store.send(
        Action::Delete(PresentationAction::Presented(
            DeleteAction::WithDataToggled(true),
        )),
        |s| s.delete.as_mut().unwrap().with_data = true,
    );
    assert!(store.state().delete.as_ref().unwrap().with_data);
    store.send(
        Action::Delete(PresentationAction::Presented(DeleteAction::Confirm)),
        |s| {
            s.delete = Presents::none();
            s.pending.insert(name.clone(), OperationKind::Delete);
        },
    );
    run_world(&mut store);
    assert!(!names(&store).contains(&name));
    close(&mut store);
}

#[test]
fn machines_s12_cancelling_the_delete_changes_nothing() {
    let (mut store, _, _) = opened("busy-20");
    let before = names(&store);
    let name = stopped_name(&store);
    store.send(Action::DeleteTapped(name.clone()), |s| {
        s.delete = Presents::some(DeleteState {
            name,
            with_data: false,
        });
    });
    store.send(Action::Delete(PresentationAction::Dismiss), |s| {
        s.delete = Presents::none()
    });
    assert!(!store.state().delete.is_presented());
    assert_eq!(names(&store), before);
    close(&mut store);
}

#[test]
fn machines_s13_a_failed_action_says_why_in_colimas_words() {
    let raw = DeskError::new(
        ErrorCode::CommandFailed,
        "time=\"2026-12-10T09:00:00Z\" level=fatal msg=\"error stopping vm: exit status 1\"",
    );
    assert_eq!(
        failure_text(&raw),
        format!("error stopping vm: exit status 1. {DEFAULT_NEXT_STEP}")
    );
    let own = DeskError::new(ErrorCode::InUse, "Machine work is busy")
        .with_recovery("Wait for it to finish");
    assert_eq!(
        failure_text(&own),
        "Machine work is busy. Wait for it to finish"
    );

    let (mut store, clients, _) = opened("busy-20");
    let name = running_name(&store);
    let text = failure_text(&raw);
    store.send(
        Action::ActionFinished {
            name: name.clone(),
            result: Err(raw),
        },
        |s| {
            s.is_loading = true;
            s.row_errors.insert(name.clone(), text.clone());
            s.toast = Some(text.clone());
        },
    );
    assert!(store.state().row_errors[&name].starts_with("error stopping vm"));
    assert!(store.state().toast.is_some());
    // The list is read again; the failed action changed nothing in the world.
    let list = block_on(clients.machines.list()).unwrap();
    store.receive(Action::Loaded(Ok(list)), |s| s.is_loading = false);
    store.receive(Action::Delegate(Delegate::ColimaAvailable(true)), |_| {});
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    assert!(store.state().toast.is_none());
    close(&mut store);
}

#[test]
fn machines_s14_info_loads_the_configuration_and_usage() {
    let (mut store, clients, _) = opened("busy-20");
    let name = running_name(&store);
    select(&mut store, &clients, &name);
    let d = &store.state().detail;
    assert!(d.config.is_some());
    assert!(d.usage.is_some(), "a running machine shows live use");
    close(&mut store);
}

/// The terminal handle the page got, taken out of the action that carried it.
fn receive_terminal_opened(store: &mut Store) -> SessionHandle {
    let seen: RefCell<Option<SessionHandle>> = RefCell::new(None);
    store.receive_where(
        |a| match a {
            Action::TerminalOpened(Ok(h)) => {
                *seen.borrow_mut() = Some(h.clone());
                true
            }
            _ => false,
        },
        |s| s.detail.session = seen.borrow().clone(),
    );
    let handle = seen.borrow().clone().expect("a session");
    handle
}

#[test]
fn machines_s15_terminal_opens_a_session_in_a_running_machine() {
    let (mut store, clients, _) = opened("busy-20");
    let name = running_name(&store);
    select(&mut store, &clients, &name);
    store.send(Action::TabSelected(DetailTab::Terminal), |s| {
        s.tab = DetailTab::Terminal
    });
    receive_terminal_opened(&mut store);
    let banner = vec![
        format!("Welcome to Ubuntu 24.04.3 LTS (colima {name})"),
        "colima:~$ ".to_string(),
    ];
    store.receive_where(
        |a| matches!(a, Action::TerminalOutput(_)),
        |s| s.detail.terminal_lines = banner.clone(),
    );
    assert!(store.state().detail.session.is_some());
    assert!(
        !store.state().detail.terminal_lines.is_empty(),
        "the banner shows"
    );
    close(&mut store);
}

#[test]
fn machines_s16_terminal_input_and_end() {
    let (mut store, _, _) = store_with("busy-20");
    store.send(Action::TerminalOutput(b"hello\r\nworld".to_vec()), |s| {
        s.detail.terminal_lines = vec!["hello".into(), "world".into()]
    });
    assert_eq!(store.state().detail.terminal_lines, vec!["hello", "world"]);
    store.send(Action::TerminalEnded(Some(3)), |s| {
        s.detail.terminal_exit = Some(3)
    });
    assert_eq!(store.state().detail.terminal_exit, Some(3));
    store.finish();
}

#[test]
fn machines_s17_terminal_of_a_stopped_machine_opens_nothing() {
    let (mut store, clients, _) = opened("busy-20");
    let name = stopped_name(&store);
    select(&mut store, &clients, &name);
    store.send(Action::TabSelected(DetailTab::Terminal), |s| {
        s.tab = DetailTab::Terminal
    });
    assert!(store.state().detail.session.is_none());
    close(&mut store);
}

#[test]
fn machines_s30_stats_reads_usage_for_a_running_machine_only() {
    let (mut store, clients, _) = opened("busy-20");
    let name = running_name(&store);
    select(&mut store, &clients, &name);
    store.send(Action::TabSelected(DetailTab::Stats), |s| {
        s.tab = DetailTab::Stats
    });
    // The stream reads once at once, then once a second (the world's tick).
    let u = block_on(clients.machines.usage(&colima(&name))).unwrap();
    store.receive(Action::UsageReceived(u), |s| {
        s.detail.usage = Some(u);
        s.detail.history.push(u);
    });
    assert!(!store.state().detail.history.is_empty());
    // Leaving the tab stops the reads.
    store.send(Action::TabSelected(DetailTab::Info), |s| {
        s.tab = DetailTab::Info
    });
    close(&mut store);
}

#[test]
fn machines_s34_kubernetes_on_asks_first_and_cancel_leaves_everything() {
    let (mut store, clients, _) = opened("busy-20");
    let name = running_name(&store);
    select(&mut store, &clients, &name);
    let notice = || {
        Presents::some(KubeNotice {
            name: name.clone(),
            on: true,
        })
    };
    store.send(
        Action::KubernetesToggleTapped {
            name: name.clone(),
            on: true,
        },
        |s| s.kube_notice = notice(),
    );
    store.send(Action::KubeNotice(PresentationAction::Dismiss), |s| {
        s.kube_notice = Presents::none()
    });
    assert!(!store.state().kube_notice.is_presented());
    store.send(
        Action::KubernetesToggleTapped {
            name: name.clone(),
            on: true,
        },
        |s| s.kube_notice = notice(),
    );
    store.send(
        Action::KubeNotice(PresentationAction::Presented(KubeNoticeAction::Confirm)),
        |s| s.kube_notice = Presents::none(),
    );
    // The confirmed notice runs the edit: the machine restarts with Kubernetes on.
    run_world(&mut store);
    assert!(
        store
            .state()
            .toast
            .as_deref()
            .unwrap()
            .contains(&format!("{name} is ready")),
        "{:?}",
        store.state().toast
    );
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

/// What opening the sheet reads from the world, as the page sends it on.
fn sheet_reply(clients: &DeskClients, mode: &SheetMode) -> SheetLoadReply {
    let list = block_on(clients.machines.list()).unwrap();
    let (config, running) = match mode {
        SheetMode::Create => (None, false),
        SheetMode::Edit(n) => (
            block_on(clients.machines.config(&colima(n))).ok(),
            list.iter()
                .any(|m| &m.name == n && m.status == MachineStatus::Running),
        ),
    };
    SheetLoadReply {
        host: block_on(clients.system.host_resources()).unwrap(),
        names: list.iter().map(|m| m.name.clone()).collect(),
        config,
        running,
        docker_target: docker_now(clients),
    }
}

/// `SheetOpened` and the sheet's `Loaded` that the page forwards: the form fills from the world.
fn receive_sheet_open(store: &mut Store, clients: &DeskClients, mode: SheetMode) {
    let reply = sheet_reply(clients, &mode);
    store.receive(
        Action::SheetOpened {
            mode,
            result: Ok(reply.clone()),
        },
        |_| {},
    );
    let r = reply.clone();
    assert!(r.host.cpu_count >= 2 && (r.host.memory_bytes >> 30) >= 2);
    store.receive(
        Action::Sheet(PresentationAction::Presented(SheetAction::Loaded {
            host: reply.host,
            names: reply.names,
            config: reply.config,
            running: reply.running,
            docker_target: reply.docker_target,
        })),
        |s| {
            let sh = s.sheet.as_mut().unwrap();
            sh.existing_names = r.names.clone();
            sh.docker_target = r.docker_target.clone();
            sh.machine_running = r.running;
            match &r.config {
                Some(c) => {
                    sh.original = Some(c.clone());
                    sh.config = c.clone();
                }
                None => sh.config.activate = r.names.is_empty(),
            }
            sh.host = Some(r.host);
            sh.load = SheetLoad::Ready;
        },
    );
}

#[test]
fn machines_s18_new_machine_and_edit_ask_for_the_sheet() {
    let (mut store, clients, _) = opened("busy-20");
    store.send(Action::NewTapped, |s| {
        s.sheet = Presents::some(SheetState::new(SheetMode::Create, true))
    });
    assert_eq!(
        store.state().sheet.as_ref().unwrap().mode,
        SheetMode::Create
    );
    receive_sheet_open(&mut store, &clients, SheetMode::Create);
    assert_eq!(store.state().sheet.as_ref().unwrap().load, SheetLoad::Ready);
    store.send(
        Action::Sheet(PresentationAction::Presented(SheetAction::CancelTapped)),
        |_| {},
    );
    store.receive(
        Action::Sheet(PresentationAction::Presented(SheetAction::Delegate(
            SheetDelegate::Cancelled,
        ))),
        |s| s.sheet = Presents::none(),
    );
    assert!(!store.state().sheet.is_presented());
    let name = running_name(&store);
    store.send(Action::EditTapped(name.clone()), |s| {
        s.sheet = Presents::some(SheetState::new(SheetMode::Edit(name.clone()), true))
    });
    receive_sheet_open(&mut store, &clients, SheetMode::Edit(name.clone()));
    let sheet = store.state().sheet.as_ref().unwrap();
    assert_eq!(sheet.mode, SheetMode::Edit(name.clone()));
    assert_eq!(sheet.config.name, name);
    assert!(sheet.machine_running);
    close(&mut store);
}

#[test]
fn machines_s19_show_containers_opens_the_page_through_the_navigator() {
    let (mut store, _, nav) = opened("busy-20");
    let name = running_name(&store);
    store.send(Action::ShowContainersTapped(name.clone()), |s| {
        s.target.set(Some(colima(&name)))
    });
    let log = nav.opened();
    assert_eq!(log.len(), 1);
    assert_eq!(log[0].page, Page::Containers);
    assert_eq!(log[0].target, Some(TargetId::colima(&name)));
    close(&mut store);
}

#[test]
fn machines_s20_leaving_the_page_stops_the_live_reads() {
    let (mut store, _, _) = opened("busy-20");
    store.send(Action::OnDisappear, |_| {});
    store.finish();
}

#[test]
fn machines_s21_a_create_runs_from_the_press_and_shows_its_steps() {
    let (mut store, clients, _) = opened("empty");
    store.send(Action::NewTapped, |s| {
        s.sheet = Presents::some(SheetState::new(SheetMode::Create, true))
    });
    receive_sheet_open(&mut store, &clients, SheetMode::Create);
    let sheet_name = |s: &str| {
        Action::Sheet(PresentationAction::Presented(SheetAction::NameChanged(
            s.into(),
        )))
    };
    store.send(sheet_name("work-2"), |s| {
        s.sheet.as_mut().unwrap().config.name = "work-2".into()
    });
    store.send(
        Action::Sheet(PresentationAction::Presented(SheetAction::SaveTapped)),
        |s| s.sheet.as_mut().unwrap().phase = Phase::Creating,
    );
    assert_eq!(store.state().sheet.as_ref().unwrap().phase, Phase::Creating);
    let config = store.state().sheet.as_ref().unwrap().config.clone();
    store.receive(
        Action::Sheet(PresentationAction::Presented(SheetAction::Delegate(
            SheetDelegate::Create(config.clone()),
        ))),
        |s| {
            s.creating = Some("work-2".into());
            s.creating_config = Some(config.clone());
            s.selection = Some("work-2".into());
            s.target.set(Some(colima("work-2")));
        },
    );
    assert_eq!(store.state().creating.as_deref(), Some("work-2"));
    assert_eq!(store.state().subtitle(), "0 machines · creating work-2");
    assert_eq!(store.state().selection.as_deref(), Some("work-2"));
    // Steps appear while it runs (the world publishes them; each snapshot and reload is processed, not stated).
    store.exhaustivity(Exhaustivity::Off);
    let mut saw_steps = false;
    for _ in 0..200 {
        store.skip_received();
        if store.state().ops.iter().any(|o| !o.steps.is_empty()) {
            saw_steps = true;
        }
        if store.state().creating.is_none() {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    run_world(&mut store);
    assert!(saw_steps);
    let list = block_on(clients.machines.list()).unwrap();
    assert!(list
        .iter()
        .any(|m| m.name == "work-2" && m.status == MachineStatus::Running));
    assert!(
        !store.state().sheet.is_presented(),
        "the sheet closes when the create ends"
    );
    assert!(store
        .state()
        .toast
        .as_deref()
        .unwrap()
        .contains("work-2 is ready"));
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

// ---- the sheet (machines-sheet-Snn): the child reducer alone, exhaustive ------------------------------------------------------------

fn host() -> HostResources {
    HostResources {
        cpu_count: 10,
        memory_bytes: 32 << 30,
        disk_free_bytes: 35 << 30,
    }
}

fn sheet_store(
    mode: SheetMode,
    names: &[&str],
    config: Option<MachineConfig>,
    running: bool,
) -> TcaStore<SheetState, SheetAction> {
    let mut store = TcaStore::with_reducer(
        SheetState::new(mode, true),
        sheet_reducer(),
        Deps::test().with_test_clock(),
    );
    let names: Vec<String> = names.iter().map(|s| s.to_string()).collect();
    let cfg = config.clone();
    let n2 = names.clone();
    store.send(
        SheetAction::Loaded {
            host: host(),
            names,
            config,
            running,
            docker_target: None,
        },
        move |s| {
            s.host = Some(host());
            s.existing_names = n2.clone();
            s.machine_running = running;
            s.load = SheetLoad::Ready;
            match &cfg {
                Some(c) => {
                    s.original = Some(c.clone());
                    s.config = c.clone();
                }
                None => s.config.activate = n2.is_empty(),
            }
        },
    );
    store
}

fn set_name(store: &mut TcaStore<SheetState, SheetAction>, n: &str) {
    let n = n.to_string();
    store.send(SheetAction::NameChanged(n.clone()), move |s| {
        s.config.name = n
    });
}

#[test]
fn machines_sheet_s20_a_new_machine_starts_with_safe_defaults() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    let s = store.state();
    assert_eq!(s.config.name, "");
    assert!(!s.can_save(), "Create is dimmed");
    assert_eq!(s.config.runtime, ContainerRuntime::Docker);
    assert_eq!(
        (s.config.cpus, s.config.memory_gib, s.config.disk_gib),
        (2, 2.0, 100)
    );
    assert!(!s.config.kubernetes);
    assert!(
        s.config.activate,
        "the first machine becomes docker's target"
    );
    assert_eq!(
        s.estimate(),
        Some("The first machine downloads about 300 MB and takes 1 to 5 minutes.")
    );
    store.finish();
    let store = sheet_store(SheetMode::Create, &["default"], None, false);
    assert!(!store.state().config.activate);
    assert_eq!(
        store.state().estimate(),
        Some("Usually takes under a minute.")
    );
}

#[test]
fn machines_sheet_s21_a_name_has_lower_case_letters_digits_and_dashes() {
    let mut store = sheet_store(SheetMode::Create, &["default"], None, false);
    set_name(&mut store, "Work_Machine");
    assert_eq!(store.state().name_problem(), Some(NAME_PROBLEM));
    assert!(!store.state().can_save());
    set_name(&mut store, "work-2");
    assert_eq!(store.state().name_problem(), None);
    assert!(store.state().can_save());
    store.finish();
}

#[test]
fn machines_sheet_s41_names_colima_reserves_are_refused() {
    assert_eq!(name_problem("colima", &[], true), Some(NAME_RESERVED));
    assert_eq!(name_problem("colima-work", &[], true), Some(NAME_RESERVED));
    assert_eq!(name_problem("colima-x", &["x".into()], false), None);
    assert_eq!(short_name("colima-work"), "work");
    assert_eq!(short_name("colima"), "default");
}

#[test]
fn machines_sheet_s22_a_name_is_unique() {
    assert_eq!(
        name_problem("default", &["default".into()], true),
        Some(NAME_TAKEN)
    );
    assert_eq!(name_problem("other", &["default".into()], true), None);
}

#[test]
fn machines_sheet_s23_cpus_and_memory_stay_within_the_mac() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    assert_eq!(store.state().cpu_range(), (1, 10));
    assert_eq!(store.state().memory_range(), (1, 32));
    store.send(SheetAction::CpusChanged(64), |s| s.config.cpus = 10);
    store.send(SheetAction::MemoryChanged(99), |s| {
        s.config.memory_gib = 32.0
    });
    store.finish();
}

#[test]
fn machines_sheet_s24_disk_only_grows_on_edit() {
    let mut cfg = MachineConfig::new("default");
    cfg.disk_gib = 100;
    let mut store = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg),
        false,
    );
    assert_eq!(store.state().disk_range().0, 100);
    store.send(SheetAction::DiskChanged(40), |_| {});
    assert_eq!(store.state().config.disk_gib, 100);
    store.finish();
}

#[test]
fn machines_sheet_s25_runtime_vm_type_and_architecture_show_in_the_summary() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    set_name(&mut store, "w");
    store.send(
        SheetAction::RuntimeChanged(ContainerRuntime::Containerd),
        |s| s.config.runtime = ContainerRuntime::Containerd,
    );
    store.send(SheetAction::VmTypeChanged(VmType::Qemu), |s| {
        s.config.vm_type = VmType::Qemu;
        s.config.mount_type = MountType::Sshfs;
    });
    store.send(SheetAction::ArchChanged(MachineArch::X86_64), |s| {
        s.config.arch = MachineArch::X86_64
    });
    let sum = store.state().summary();
    assert!(
        sum.contains("--runtime containerd")
            && sum.contains("--vm-type qemu")
            && sum.contains("--arch x86_64")
    );
    store.finish();
}

#[test]
fn machines_sheet_s26_rosetta_needs_vz_and_an_apple_silicon_guest() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    assert!(store.state().rosetta_allowed());
    store.send(SheetAction::RosettaToggled(true), |s| {
        s.config.vz_rosetta = true
    });
    store.send(SheetAction::ArchChanged(MachineArch::X86_64), |s| {
        s.config.arch = MachineArch::X86_64;
        s.config.vz_rosetta = false;
    });
    assert!(!store.state().rosetta_allowed());
    store.finish();
}

#[test]
fn machines_sheet_s27_kubernetes_has_an_optional_version_that_is_forgotten() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    store.send(SheetAction::KubernetesToggled(true), |s| {
        s.config.kubernetes = true
    });
    store.send(
        SheetAction::KubernetesVersionChanged("v1.33.4+k3s1".into()),
        |s| s.config.kubernetes_version = Some("v1.33.4+k3s1".into()),
    );
    store.send(SheetAction::KubernetesToggled(false), |s| {
        s.config.kubernetes = false;
        s.config.kubernetes_version = None;
    });
    store.finish();
}

#[test]
fn machines_sheet_s28_mounts_are_a_list_of_folders() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    store.send(
        SheetAction::NewMountPathChanged("/Users/me/src".into()),
        |s| s.new_mount_path = "/Users/me/src".into(),
    );
    store.send(SheetAction::AddMountTapped, |s| {
        s.config.mounts.push(MachineMount {
            location: "/Users/me/src".into(),
            writable: false,
        });
        s.new_mount_path.clear();
    });
    // The same folder twice, or an empty path, does nothing.
    store.send(
        SheetAction::NewMountPathChanged("/Users/me/src".into()),
        |s| s.new_mount_path = "/Users/me/src".into(),
    );
    store.send(SheetAction::AddMountTapped, |_| {});
    store.send(SheetAction::MountWritableToggled(0), |s| {
        s.config.mounts[0].writable = true
    });
    store.send(SheetAction::RemoveMountTapped(0), |s| {
        s.config.mounts.clear()
    });
    store.finish();
}

#[test]
fn machines_sheet_s29_the_mount_type_follows_the_vm_type() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    store.send(SheetAction::VmTypeChanged(VmType::Qemu), |s| {
        s.config.vm_type = VmType::Qemu;
        s.config.mount_type = MountType::Sshfs;
    });
    assert_eq!(
        store.state().mount_types(),
        vec![MountType::Sshfs, MountType::NineP]
    );
    store.finish();
}

#[test]
fn machines_sheet_s30_the_active_docker_context_is_opt_in() {
    let mut c = MachineConfig::new("w");
    assert!(summary(&c, None).ends_with("--activate=false"));
    c.activate = true;
    assert!(summary(&c, None).ends_with("--activate"));
}

#[test]
fn machines_sheet_s33_the_summary_of_an_edit_lists_only_what_changed() {
    let mut cfg = MachineConfig::new("default");
    cfg.cpus = 2;
    let mut store = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg),
        false,
    );
    assert!(!store.state().has_changes());
    assert!(!store.state().can_save());
    store.send(SheetAction::CpusChanged(4), |s| s.config.cpus = 4);
    assert_eq!(
        store.state().summary(),
        "colima start --profile default --cpus 4"
    );
    assert!(store.state().can_save());
    store.finish();
}

#[test]
fn machines_sheet_s34_create_becomes_its_steps_then_closes() {
    let mut store = sheet_store(SheetMode::Create, &["default"], None, false);
    set_name(&mut store, "work-2");
    let cfg = store.state().config.clone();
    store.send(SheetAction::SaveTapped, |s| s.phase = Phase::Creating);
    store.receive(SheetAction::Delegate(SheetDelegate::Create(cfg)), |_| {});
    assert_eq!(store.state().title(), "Creating work-2");
    store.send(
        SheetAction::CreateFinished {
            error: None,
            leftover: false,
        },
        |_| {},
    );
    store.receive(
        SheetAction::Delegate(SheetDelegate::Saved("work-2".into())),
        |_| {},
    );
    store.finish();
}

#[test]
fn machines_sheet_s35_save_applies_the_edit() {
    let mut cfg = MachineConfig::new("default");
    cfg.memory_gib = 2.0;
    let mut store = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg),
        false,
    );
    store.send(SheetAction::MemoryChanged(4), |s| s.config.memory_gib = 4.0);
    store.send(SheetAction::SaveTapped, |s| s.is_saving = true);
    store.send(SheetAction::Saved, |_| {});
    store.receive(
        SheetAction::Delegate(SheetDelegate::Saved("default".into())),
        |_| {},
    );
    store.finish();
}

#[test]
fn machines_sheet_s36_a_failed_create_offers_try_again_and_a_partly_made_machine_is_deleted_first()
{
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    set_name(&mut store, "work-2");
    let cfg = store.state().config.clone();
    store.send(SheetAction::SaveTapped, |s| s.phase = Phase::Creating);
    store.receive(
        SheetAction::Delegate(SheetDelegate::Create(cfg.clone())),
        |_| {},
    );
    let err = DeskError::new(ErrorCode::CommandFailed, "boom");
    store.send(
        SheetAction::CreateFinished {
            error: Some(err.clone()),
            leftover: true,
        },
        |s| {
            s.phase = Phase::Failed(err.clone());
            s.leftover = true;
        },
    );
    assert_eq!(store.state().title(), "Couldn't create work-2");
    store.send(SheetAction::TryAgainTapped, |s| {
        s.confirm = Some(Confirm::DeleteAndTryAgain)
    });
    store.send(SheetAction::DeleteAndTryAgainConfirmed, |s| {
        s.confirm = None;
        s.phase = Phase::Creating;
    });
    store.receive(
        SheetAction::Delegate(SheetDelegate::TryAgain {
            config: cfg,
            delete_first: true,
        }),
        |_| {},
    );
    store.finish();
}

#[test]
fn machines_sheet_s37_cancel_closes_without_changes() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    store.send(SheetAction::CancelTapped, |_| {});
    store.receive(SheetAction::Delegate(SheetDelegate::Cancelled), |_| {});
    store.finish();
}

#[test]
fn machines_sheet_s38_the_host_cannot_be_read_and_retry() {
    let mut store = TcaStore::with_reducer(
        SheetState::new(SheetMode::Create, true),
        sheet_reducer(),
        Deps::test().with_test_clock(),
    );
    store.send(SheetAction::LoadFailed("no".into()), |s| {
        s.load = SheetLoad::Failed("no".into())
    });
    store.send(SheetAction::RetryTapped, |s| s.load = SheetLoad::Loading);
    store.finish();
}

#[test]
fn machines_sheet_s39_a_small_mac_brings_the_defaults_down() {
    let mut store = TcaStore::with_reducer(
        SheetState::new(SheetMode::Create, true),
        sheet_reducer(),
        Deps::test().with_test_clock(),
    );
    let small = HostResources {
        cpu_count: 1,
        memory_bytes: 1 << 30,
        disk_free_bytes: 50 << 30,
    };
    store.send(
        SheetAction::Loaded {
            host: small,
            names: vec![],
            config: None,
            running: false,
            docker_target: None,
        },
        |s| {
            s.host = Some(small);
            s.config.cpus = 1;
            s.config.memory_gib = 1.0;
            s.config.activate = true;
            s.load = SheetLoad::Ready;
        },
    );
    store.finish();
}

#[test]
fn machines_sheet_s43_saving_a_running_machine_restarts_it_and_a_stopped_one_starts_it() {
    let cfg = MachineConfig::new("default");
    let s = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg.clone()),
        true,
    );
    assert_eq!(s.state().save_title(), "Save and Restart");
    assert!(s
        .state()
        .start_note()
        .unwrap()
        .contains("Saving restarts it"));
    let s = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg),
        false,
    );
    assert_eq!(s.state().save_title(), "Save and Start");
    assert!(s.state().start_note().unwrap().contains("Saving starts it"));
}

#[test]
fn machines_sheet_s45_the_free_space_of_the_mac_does_not_cap_the_disk() {
    let h = host();
    assert_eq!(disk_range(&h, None).0, 10);
    assert_eq!(disk_range(&h, None).1, 2000);
    assert!(disk_warning(&h, 100, None)
        .unwrap()
        .starts_with("This Mac has 35 GB free."));
    assert!(disk_warning(&h, 20, None).is_none());
}

#[test]
fn machines_sheet_s40_cancel_while_creating_asks_first() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    set_name(&mut store, "w");
    let cfg = store.state().config.clone();
    store.send(SheetAction::SaveTapped, |s| s.phase = Phase::Creating);
    store.receive(SheetAction::Delegate(SheetDelegate::Create(cfg)), |_| {});
    store.send(SheetAction::CancelTapped, |s| {
        s.confirm = Some(Confirm::StopCreating)
    });
    store.send(SheetAction::KeepCreatingTapped, |s| s.confirm = None);
    store.send(SheetAction::StopCreatingTapped, |s| {
        s.confirm = Some(Confirm::StopCreating)
    });
    store.send(SheetAction::StopCreatingConfirmed, |s| s.confirm = None);
    store.receive(
        SheetAction::Delegate(SheetDelegate::StopCreating("w".into())),
        |_| {},
    );
    store.finish();
}

#[test]
fn machines_sheet_s46_linux_offers_qemu_only() {
    // Linux notes: no vz or krunkit; the machine runs with QEMU and mounts with sshfs or 9p.
    let s = SheetState::new(SheetMode::Create, false);
    assert_eq!(s.config.vm_type, VmType::Qemu);
    assert_eq!(s.mount_types(), vec![MountType::Sshfs, MountType::NineP]);
    assert!(!s.rosetta_allowed());
}

#[allow(dead_code)]
fn _unused(_: Effect<Action>, _: &dyn Reducer<State = MachinesState, Action = Action>) {}

#[test]
fn machines_s36_linux_without_colima_hides_the_group() {
    // Missing Colima tells the shell `false`; Check Again with Colima present tells it `true`.
    let (mut store, _, _) = opened("no-colima");
    assert!(store.state().colima_missing);
    close(&mut store);
    // The world now has Colima: a second store on the same state, loaded with machines.
    let (mut again, _, _) = opened("two-running");
    assert!(!again.state().colima_missing);
    assert!(again.state().error.is_none());
    close(&mut again);
}
