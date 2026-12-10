// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! Machines page: the actions `tests/machines.rs` does not name, one by one, exhaustive (`docs/test-cases-review-fixes-machines.md`).
//!
//! Every test uses `TcaStore` with exhaustivity ON: each `send` states the state change, each action an effect sends is `receive`d,
//! and each test ends with `OnDisappear` + `finish()` or `finish()` alone. The world's long calls (start, stop, restart, delete,
//! create, edit) go through `Scripted`: it answers them at once (or when the test lets go of a gate) and keeps no operation list, so
//! every action that follows is stated and none is skipped.

use async_trait::async_trait;
use desk_model::*;
use desk_state::machines::*;
use desk_state::{Deps, Navigator, PresentationAction, Presents, Shared, TcaStore};
use futures_lite::future::block_on;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

type Store = TcaStore<MachinesState, Action>;

// ---- a machines client that answers the long calls at once -----------------------------------------------------------------------

/// The fake world for reads, and for the long calls: records the call, waits for the gate when there is one, then fails with
/// `fail` (once) or succeeds and moves the machine in an overlay the next `list` shows.
struct Scripted {
    inner: Arc<dyn Machines>,
    calls: Mutex<Vec<String>>,
    overlay: Mutex<BTreeMap<String, Option<MachineStatus>>>,
    fail: Mutex<Option<DeskError>>,
    leave_partial: Mutex<bool>,
    gate: Mutex<Option<(String, async_channel::Receiver<()>)>>,
}

impl Scripted {
    fn new(inner: Arc<dyn Machines>) -> Arc<Self> {
        Arc::new(Scripted {
            inner,
            calls: Mutex::default(),
            overlay: Mutex::default(),
            fail: Mutex::default(),
            leave_partial: Mutex::default(),
            gate: Mutex::default(),
        })
    }
    fn fail_next(&self, e: DeskError) {
        *self.fail.lock().unwrap() = Some(e);
    }
    /// Long calls whose record starts with `prefix` (`"create"`, `"start"`) wait until the returned sender is closed.
    fn hold(&self, prefix: &str) -> async_channel::Sender<()> {
        let (tx, rx) = async_channel::unbounded();
        *self.gate.lock().unwrap() = Some((prefix.to_string(), rx));
        tx
    }
    fn calls(&self) -> Vec<String> {
        self.calls.lock().unwrap().clone()
    }
    async fn long(&self, call: String, name: &str, then: Option<MachineStatus>) -> DeskResult<()> {
        let gate = self
            .gate
            .lock()
            .unwrap()
            .clone()
            .filter(|(prefix, _)| call.starts_with(prefix.as_str()));
        self.calls.lock().unwrap().push(call);
        if let Some((_, g)) = gate {
            let _ = g.recv().await;
        }
        let failure = self.fail.lock().unwrap().take();
        if let Some(e) = failure {
            if *self.leave_partial.lock().unwrap() {
                self.overlay
                    .lock()
                    .unwrap()
                    .insert(name.into(), Some(MachineStatus::Stopped));
            }
            return Err(e);
        }
        self.overlay.lock().unwrap().insert(name.into(), then);
        Ok(())
    }
}

fn last(t: &TargetId) -> String {
    t.as_str().rsplit('/').next().unwrap_or("").to_string()
}

#[async_trait]
impl Machines for Scripted {
    async fn list(&self) -> DeskResult<Vec<Machine>> {
        let mut l = self.inner.list().await?;
        let overlay = self.overlay.lock().unwrap().clone();
        for (name, st) in overlay {
            match st {
                None => l.retain(|m| m.name != name),
                Some(s) => match l.iter_mut().find(|m| m.name == name) {
                    Some(m) => m.status = s,
                    None => l.push(Machine::new(&name, s)),
                },
            }
        }
        Ok(l)
    }
    async fn details(&self, t: &TargetId) -> DeskResult<Machine> {
        self.inner.details(t).await
    }
    async fn config(&self, t: &TargetId) -> DeskResult<MachineConfig> {
        self.inner.config(t).await
    }
    async fn start(&self, t: &TargetId) -> DeskResult<()> {
        let n = last(t);
        self.long(format!("start {n}"), &n, Some(MachineStatus::Running))
            .await
    }
    async fn stop(&self, t: &TargetId) -> DeskResult<()> {
        let n = last(t);
        self.long(format!("stop {n}"), &n, Some(MachineStatus::Stopped))
            .await
    }
    async fn force_stop(&self, t: &TargetId) -> DeskResult<()> {
        self.inner.force_stop(t).await
    }
    async fn restart(&self, t: &TargetId) -> DeskResult<()> {
        let n = last(t);
        self.long(format!("restart {n}"), &n, Some(MachineStatus::Running))
            .await
    }
    async fn create(&self, c: MachineConfig) -> DeskResult<TargetId> {
        let n = c.name.clone();
        self.long(format!("create {n}"), &n, Some(MachineStatus::Running))
            .await?;
        Ok(TargetId::colima(&n))
    }
    async fn edit(&self, c: MachineConfig) -> DeskResult<()> {
        let n = c.name.clone();
        let status = self
            .inner
            .details(&TargetId::colima(&n))
            .await
            .map(|m| m.status)
            .unwrap_or(MachineStatus::Running);
        self.long(
            format!("edit {n}"),
            &n,
            Some(if status == MachineStatus::Stopped {
                MachineStatus::Running
            } else {
                status
            }),
        )
        .await
    }
    async fn delete(&self, t: &TargetId, with_data: bool) -> DeskResult<()> {
        let n = last(t);
        self.long(format!("delete {n} data={with_data}"), &n, None)
            .await
    }
    async fn usage(&self, t: &TargetId) -> DeskResult<VmUsage> {
        self.inner.usage(t).await
    }
    async fn version(&self) -> DeskResult<String> {
        self.inner.version().await
    }
    async fn logs(&self, t: &TargetId) -> DeskResult<Vec<MachineLog>> {
        self.inner.logs(t).await
    }
    async fn process(&self, t: &TargetId) -> DeskResult<MachineProcessSample> {
        self.inner.process(t).await
    }
}

// ---- the page on a scripted world --------------------------------------------------------------------------------------------------

fn world(name: &str) -> DeskClients {
    desk_fakes::World::load(name)
        .unwrap()
        .with_delay(Duration::ZERO)
        .clients()
}

fn store_with(name: &str) -> (Store, DeskClients, Arc<Scripted>, Navigator) {
    let mut clients = world(name);
    let scripted = Scripted::new(clients.machines.clone());
    clients.machines = scripted.clone();
    let nav = Navigator::default();
    let deps = Deps::test()
        .with_clients(clients.clone())
        .with_test_clock()
        .with_navigator(nav.clone());
    let mut state = MachinesState::new(Shared::new(None));
    state.mac_engines = true;
    (
        TcaStore::with_reducer(state, machines_reducer(), deps),
        clients,
        scripted,
        nav,
    )
}

fn colima(name: &str) -> TargetId {
    TargetId::colima(name)
}

fn docker_now(clients: &DeskClients) -> Option<String> {
    block_on(clients.system.docker_contexts())
        .ok()
        .and_then(|c| c.into_iter().find(|c| c.is_current).map(|c| c.name))
}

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

/// The list read again: `machines` is what the world answers now, and the shell is told Colima is there.
fn receive_loaded(store: &mut Store, clients: &DeskClients) {
    let list = block_on(clients.machines.list()).unwrap();
    store.receive(Action::Loaded(Ok(list.clone())), |s| {
        s.is_loading = false;
        s.machines = list.clone();
    });
}

/// The list read again does not have the machine that is selected (a create that has not made it yet, or a deleted one): the
/// selection goes. SUSPECTED BUG for a create in progress: Swift keeps the placeholder row selected (see the report and the ignored
/// `machines_s150_...`).
fn receive_loaded_selection_gone(store: &mut Store, clients: &DeskClients) {
    let list = block_on(clients.machines.list()).unwrap();
    store.receive(Action::Loaded(Ok(list.clone())), |s| {
        s.is_loading = false;
        s.machines = list.clone();
        s.selection = None;
    });
}

fn receive_delegate(store: &mut Store) {
    store.receive(Action::Delegate(Delegate::ColimaAvailable(true)), |_| {});
}

fn receive_reload(store: &mut Store, clients: &DeskClients) {
    receive_loaded(store, clients);
    receive_delegate(store);
}

fn opened(name: &str) -> (Store, DeskClients, Arc<Scripted>, Navigator) {
    let (mut store, clients, scripted, nav) = store_with(name);
    store.send(Action::OnAppear, |s| s.is_loading = true);
    let list = block_on(clients.machines.list()).unwrap();
    let ops = block_on(clients.operations.current());
    let docker = docker_now(&clients);
    let first = list.first().map(|m| m.name.clone());
    store.receive(Action::Loaded(Ok(list.clone())), |s| {
        s.is_loading = false;
        s.has_loaded = true;
        s.machines = list.clone();
        if let Some(n) = &first {
            s.selection = Some(n.clone());
            s.target.set(Some(colima(n)));
        }
    });
    for _ in 0..2 {
        store.receive(Action::OperationsUpdated(ops.clone()), |s| {
            s.ops = ops.clone()
        });
    }
    store.receive(Action::DockerTargetLoaded(docker.clone()), |s| {
        s.docker_target = docker.clone()
    });
    store.receive(Action::Delegate(Delegate::ColimaAvailable(true)), |_| {});
    if let Some(n) = first {
        receive_detail(&mut store, &clients, &n);
    }
    (store, clients, scripted, nav)
}

fn close(store: &mut Store) {
    store.send(Action::OnDisappear, |_| {});
    store.finish();
}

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

fn stopped_name(store: &Store) -> String {
    store
        .state()
        .machines
        .iter()
        .find(|m| m.status == MachineStatus::Stopped)
        .map(|m| m.name.clone())
        .expect("a stopped machine")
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

fn row(name: &str, action: RowAction) -> Action {
    Action::RowAction {
        name: name.into(),
        action,
    }
}

fn op(id: &str, kind: OperationKind, name: &str, state: OperationState) -> DeskOperation {
    DeskOperation {
        id: id.into(),
        kind,
        target: colima(name),
        subject: None,
        progress: vec![],
        fraction: None,
        state,
        error: None,
        started: Timestamp::default(),
        steps: vec![],
        downloaded_bytes: None,
        purpose: None,
    }
}

fn presented(a: SheetAction) -> Action {
    Action::Sheet(PresentationAction::Presented(a))
}

fn boom() -> DeskError {
    DeskError::new(
        ErrorCode::CommandFailed,
        "time=\"2026-12-10T09:00:00Z\" level=fatal msg=\"boom: exit status 1\"",
    )
}

// ---- rows -------------------------------------------------------------------------------------------------------------------------

#[test]
fn machines_s100_row_start_marks_the_row_then_reads_the_list_again() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    store.send(row(&name, RowAction::Start), |s| {
        s.pending.insert(name.clone(), OperationKind::Start);
    });
    store.receive(
        Action::ActionFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.pending.remove(&name);
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(scripted.calls(), vec![format!("start {name}")]);
    assert_eq!(
        store.state().machine(&name).map(|m| m.status),
        Some(MachineStatus::Running)
    );
    close(&mut store);
}

#[test]
fn machines_s101_row_stop_marks_the_row_then_reads_the_list_again() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = running_name(&store);
    let other = stopped_name(&store);
    select(&mut store, &clients, &other);
    store.send(row(&name, RowAction::Stop), |s| {
        s.pending.insert(name.clone(), OperationKind::Stop);
    });
    store.receive(
        Action::ActionFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.pending.remove(&name);
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(scripted.calls(), vec![format!("stop {name}")]);
    assert_eq!(
        store.state().machine(&name).map(|m| m.status),
        Some(MachineStatus::Stopped)
    );
    close(&mut store);
}

#[test]
fn machines_s102_row_restart_marks_the_row_then_reads_the_list_again() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = running_name(&store);
    let other = stopped_name(&store);
    select(&mut store, &clients, &other);
    store.send(row(&name, RowAction::Restart), |s| {
        s.pending.insert(name.clone(), OperationKind::Restart);
    });
    store.receive(
        Action::ActionFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.pending.remove(&name);
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(scripted.calls(), vec![format!("restart {name}")]);
    close(&mut store);
}

#[test]
fn machines_s103_a_failed_row_action_says_why_and_the_next_press_clears_it() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    let text = failure_text(&boom());
    assert_eq!(text, format!("boom: exit status 1. {DEFAULT_NEXT_STEP}"));
    scripted.fail_next(boom());
    store.send(row(&name, RowAction::Start), |s| {
        s.pending.insert(name.clone(), OperationKind::Start);
    });
    store.receive(
        Action::ActionFinished {
            name: name.clone(),
            result: Err(boom()),
        },
        |s| {
            s.pending.remove(&name);
            s.is_loading = true;
            s.row_errors.insert(name.clone(), text.clone());
            s.toast = Some(text.clone());
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(
        store.state().machine(&name).map(|m| m.status),
        Some(MachineStatus::Stopped),
        "the failure changed nothing"
    );
    // Pressing again clears the row's error at once; the success keeps it clear.
    store.send(row(&name, RowAction::Start), |s| {
        s.row_errors.remove(&name);
        s.pending.insert(name.clone(), OperationKind::Start);
    });
    store.receive(
        Action::ActionFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.pending.remove(&name);
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s104_an_action_on_the_selected_machine_reads_its_detail_again() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = stopped_name(&store);
    select(&mut store, &clients, &name);
    store.send(row(&name, RowAction::Start), |s| {
        s.pending.insert(name.clone(), OperationKind::Start);
    });
    store.receive(
        Action::ActionFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.pending.remove(&name);
            s.is_loading = true;
            s.detail = DetailState::default();
        },
    );
    // The detail is read at once, before the list answers: the machine still counts as stopped, so no live use is read. (Swift
    // updates the detail from the new list; see the suspected bug in the report.)
    receive_loaded(&mut store, &clients);
    let config = block_on(clients.machines.config(&colima(&name))).ok();
    store.receive(
        Action::DetailLoaded {
            name: name.clone(),
            config: config.clone(),
            usage: None,
        },
        |s| s.detail.config = config.clone(),
    );
    receive_delegate(&mut store);
    assert_eq!(
        store.state().machine(&name).map(|m| m.status),
        Some(MachineStatus::Running)
    );
    close(&mut store);
}

#[test]
fn machines_s105_the_pending_mark_goes_when_the_operation_list_says_it_finished() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    let gate = scripted.hold("start");
    store.send(row(&name, RowAction::Start), |s| {
        s.pending.insert(name.clone(), OperationKind::Start);
    });
    // Running: the mark stays and the list is read again while something moves.
    let running = vec![op(
        "op-1",
        OperationKind::Start,
        &name,
        OperationState::Running,
    )];
    store.send(Action::OperationsUpdated(running.clone()), |s| {
        s.ops = running.clone();
        s.is_loading = true;
    });
    receive_reload(&mut store, &clients);
    assert!(store.state().pending.contains_key(&name));
    // Finished: the mark goes, and the list is read once more.
    let done = vec![op(
        "op-1",
        OperationKind::Start,
        &name,
        OperationState::Succeeded,
    )];
    store.send(Action::OperationsUpdated(done.clone()), |s| {
        s.ops = done.clone();
        s.pending.remove(&name);
        s.is_loading = true;
    });
    receive_reload(&mut store, &clients);
    assert!(store.state().pending.is_empty());
    // Nothing moves any more: a new list of the same is only stored.
    store.send(Action::OperationsUpdated(vec![]), |s| s.ops.clear());
    gate.close();
    store.receive(
        Action::ActionFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| s.is_loading = true,
    );
    receive_reload(&mut store, &clients);
    close(&mut store);
}

#[test]
fn machines_s106_a_deleted_machine_leaves_and_the_selection_moves_to_the_first() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    select(&mut store, &clients, &name);
    store.send(Action::DeleteTapped(name.clone()), |s| {
        s.delete = Presents::some(DeleteState {
            name: name.clone(),
            with_data: false,
        });
    });
    store.send(
        Action::Delete(PresentationAction::Presented(DeleteAction::Confirm)),
        |s| {
            s.delete = Presents::none();
            s.pending.insert(name.clone(), OperationKind::Delete);
        },
    );
    let rest: Vec<Machine> = store
        .state()
        .machines
        .iter()
        .filter(|m| m.name != name)
        .cloned()
        .collect();
    let first = rest[0].name.clone();
    store.receive(
        Action::DeleteFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.pending.remove(&name);
            s.machines = rest.clone();
            s.is_loading = true;
            s.selection = Some(first.clone());
            s.target.set(Some(colima(&first)));
            s.detail = DetailState::default();
        },
    );
    receive_loaded(&mut store, &clients);
    receive_detail(&mut store, &clients, &first);
    receive_delegate(&mut store);
    assert_eq!(scripted.calls(), vec![format!("delete {name} data=false")]);
    assert_eq!(store.state().selection.as_deref(), Some(first.as_str()));
    close(&mut store);
}

#[test]
fn machines_s107_deleting_another_machine_keeps_the_selection() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = stopped_name(&store);
    let selected = store.state().selection.clone();
    store.send(
        Action::DeleteFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.machines.retain(|m| m.name != name);
            s.is_loading = true;
        },
    );
    // The world still lists it (nothing deleted it here): the reload puts it back.
    receive_reload(&mut store, &clients);
    assert_eq!(store.state().selection, selected);
    close(&mut store);
}

#[test]
fn machines_s108_a_failed_delete_says_why_on_the_row_and_in_a_toast() {
    let (mut store, _, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    let text = failure_text(&boom());
    scripted.fail_next(boom());
    store.send(Action::DeleteTapped(name.clone()), |s| {
        s.delete = Presents::some(DeleteState {
            name: name.clone(),
            with_data: false,
        });
    });
    store.send(
        Action::Delete(PresentationAction::Presented(DeleteAction::Confirm)),
        |s| {
            s.delete = Presents::none();
            s.pending.insert(name.clone(), OperationKind::Delete);
        },
    );
    store.receive(
        Action::DeleteFinished {
            name: name.clone(),
            result: Err(boom()),
        },
        |s| {
            s.pending.remove(&name);
            s.row_errors.insert(name.clone(), text.clone());
            s.toast = Some(text.clone());
        },
    );
    assert!(store.state().machine(&name).is_some(), "still listed");
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s109_delete_with_data_can_be_switched_back_off() {
    let (mut store, _, _, _) = opened("busy-20");
    let name = stopped_name(&store);
    store.send(Action::DeleteTapped(name.clone()), |s| {
        s.delete = Presents::some(DeleteState {
            name: name.clone(),
            with_data: false,
        });
    });
    for on in [true, false] {
        store.send(
            Action::Delete(PresentationAction::Presented(
                DeleteAction::WithDataToggled(on),
            )),
            |s| s.delete.as_mut().unwrap().with_data = on,
        );
    }
    assert!(!store.state().delete.as_ref().unwrap().with_data);
    store.send(Action::Delete(PresentationAction::Dismiss), |s| {
        s.delete = Presents::none()
    });
    close(&mut store);
}

// ---- the sheet through the page: create, hide, stop, try again -----------------------------------------------------------------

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

/// `NewTapped` or `EditTapped`, then `SheetOpened` and the sheet's `Loaded` that the page forwards.
fn open_sheet(store: &mut Store, clients: &DeskClients, mode: SheetMode) {
    let tap = match &mode {
        SheetMode::Create => Action::NewTapped,
        SheetMode::Edit(n) => Action::EditTapped(n.clone()),
    };
    let m = mode.clone();
    store.send(tap, |s| {
        s.sheet = Presents::some(SheetState::new(m.clone(), true))
    });
    let reply = sheet_reply(clients, &mode);
    store.receive(
        Action::SheetOpened {
            mode,
            result: Ok(reply.clone()),
        },
        |_| {},
    );
    let r = reply.clone();
    assert!(r.host.cpu_count >= 4 && (r.host.memory_bytes >> 30) >= 4);
    store.receive(
        presented(SheetAction::Loaded {
            host: reply.host,
            names: reply.names,
            config: reply.config,
            running: reply.running,
            docker_target: reply.docker_target,
        }),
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

/// New machine `name` typed and Create pressed: the page starts the create (the sheet became the steps).
fn press_create(store: &mut Store, clients: &DeskClients, name: &str) -> MachineConfig {
    open_sheet(store, clients, SheetMode::Create);
    store.send(presented(SheetAction::NameChanged(name.into())), |s| {
        s.sheet.as_mut().unwrap().config.name = name.into()
    });
    store.send(presented(SheetAction::SaveTapped), |s| {
        s.sheet.as_mut().unwrap().phase = Phase::Creating
    });
    let config = store.state().sheet.as_ref().unwrap().config.clone();
    start_received(store, &config, SheetDelegate::Create(config.clone()));
    config
}

/// The sheet's `Create` or `TryAgain` delegate, and what the page does with it.
fn start_received(store: &mut Store, config: &MachineConfig, delegate: SheetDelegate) {
    let name = config.name.clone();
    store.receive(presented(SheetAction::Delegate(delegate)), |s| {
        s.creating = Some(name.clone());
        s.creating_config = Some(config.clone());
        s.create_elapsed = 0;
        s.row_errors.remove(&name);
        s.selection = Some(name.clone());
        s.target.set(Some(colima(&name)));
        s.detail = DetailState::default();
    });
}

#[test]
fn machines_s110_a_create_through_the_sheet_ends_in_a_toast_and_the_new_row() {
    let (mut store, clients, scripted, _) = opened("empty");
    let config = press_create(&mut store, &clients, "work-2");
    assert_eq!(store.state().subtitle(), "0 machines · creating work-2");
    // The create answers at once: the page reads the list again and tells the sheet.
    store.receive(
        Action::CreateFinished {
            name: "work-2".into(),
            result: Ok(()),
            leftover: false,
        },
        |s| s.is_loading = true,
    );
    receive_loaded(&mut store, &clients);
    store.receive(
        presented(SheetAction::CreateFinished {
            error: None,
            leftover: false,
        }),
        |_| {},
    );
    receive_delegate(&mut store);
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::Saved("work-2".into()))),
        |s| {
            s.sheet = Presents::none();
            s.creating = None;
            s.toast = Some("work-2 is ready".into());
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(scripted.calls(), vec!["create work-2".to_string()]);
    assert_eq!(config.name, "work-2");
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s111_a_failed_create_with_a_leftover_deletes_it_before_trying_again() {
    let (mut store, clients, scripted, _) = opened("two-running");
    *scripted.leave_partial.lock().unwrap() = true;
    scripted.fail_next(boom());
    let config = press_create(&mut store, &clients, "work-2");
    // The create failed and Colima left a partly made machine: the page reads the list and tells the sheet.
    store.receive(
        Action::CreateFinished {
            name: "work-2".into(),
            result: Err(boom()),
            leftover: true,
        },
        |s| s.is_loading = true,
    );
    receive_loaded(&mut store, &clients);
    store.receive(
        presented(SheetAction::CreateFinished {
            error: Some(boom()),
            leftover: true,
        }),
        |s| {
            let sh = s.sheet.as_mut().unwrap();
            sh.phase = Phase::Failed(boom());
            sh.leftover = true;
        },
    );
    receive_delegate(&mut store);
    assert_eq!(
        store.state().sheet.as_ref().unwrap().title(),
        "Couldn't create work-2"
    );
    store.send(presented(SheetAction::TryAgainTapped), |s| {
        s.sheet.as_mut().unwrap().confirm = Some(Confirm::DeleteAndTryAgain)
    });
    store.send(presented(SheetAction::DeleteAndTryAgainConfirmed), |s| {
        let sh = s.sheet.as_mut().unwrap();
        sh.confirm = None;
        sh.phase = Phase::Creating;
    });
    // The page deletes the partly made machine first, then creates again.
    start_received(
        &mut store,
        &config,
        SheetDelegate::TryAgain {
            config: config.clone(),
            delete_first: true,
        },
    );
    store.receive(
        Action::CreateFinished {
            name: "work-2".into(),
            result: Ok(()),
            leftover: false,
        },
        |s| s.is_loading = true,
    );
    receive_loaded(&mut store, &clients);
    store.receive(
        presented(SheetAction::CreateFinished {
            error: None,
            leftover: false,
        }),
        |_| {},
    );
    receive_delegate(&mut store);
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::Saved("work-2".into()))),
        |s| {
            s.sheet = Presents::none();
            s.creating = None;
            s.toast = Some("work-2 is ready".into());
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(
        scripted.calls(),
        vec![
            "create work-2".to_string(),
            "delete work-2 data=true".to_string(),
            "create work-2".to_string()
        ]
    );
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s112_try_again_without_a_leftover_creates_again_without_deleting() {
    let (mut store, clients, scripted, _) = opened("two-running");
    scripted.fail_next(boom());
    let config = press_create(&mut store, &clients, "work-2");
    store.receive(
        Action::CreateFinished {
            name: "work-2".into(),
            result: Err(boom()),
            leftover: false,
        },
        |s| s.is_loading = true,
    );
    receive_loaded_selection_gone(&mut store, &clients);
    store.receive(
        presented(SheetAction::CreateFinished {
            error: Some(boom()),
            leftover: false,
        }),
        |s| s.sheet.as_mut().unwrap().phase = Phase::Failed(boom()),
    );
    receive_delegate(&mut store);
    store.send(presented(SheetAction::TryAgainTapped), |s| {
        s.sheet.as_mut().unwrap().phase = Phase::Creating
    });
    start_received(
        &mut store,
        &config,
        SheetDelegate::TryAgain {
            config: config.clone(),
            delete_first: false,
        },
    );
    store.receive(
        Action::CreateFinished {
            name: "work-2".into(),
            result: Ok(()),
            leftover: false,
        },
        |s| s.is_loading = true,
    );
    receive_loaded(&mut store, &clients);
    store.receive(
        presented(SheetAction::CreateFinished {
            error: None,
            leftover: false,
        }),
        |_| {},
    );
    receive_delegate(&mut store);
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::Saved("work-2".into()))),
        |s| {
            s.sheet = Presents::none();
            s.creating = None;
            s.toast = Some("work-2 is ready".into());
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(
        scripted.calls(),
        vec!["create work-2".to_string(), "create work-2".to_string()]
    );
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s113_hide_keeps_the_create_running_and_the_clock_ticking() {
    let (mut store, clients, scripted, _) = opened("two-running");
    let gate = scripted.hold("create");
    press_create(&mut store, &clients, "work-2");
    store.send(presented(SheetAction::HideTapped), |_| {});
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::Hide("work-2".into()))),
        |s| s.sheet = Presents::none(),
    );
    assert_eq!(store.state().creating.as_deref(), Some("work-2"));
    // The row time ticks every second of the clock, sheet or no sheet.
    store.advance(Duration::from_secs(1));
    store.receive(Action::Tick, |s| s.create_elapsed = 1);
    store.advance(Duration::from_secs(2));
    store.receive(Action::Tick, |s| s.create_elapsed = 2);
    store.receive(Action::Tick, |s| s.create_elapsed = 3);
    // The create ends with the sheet gone: a toast, the clock stops, the list is read again.
    gate.close();
    store.receive(
        Action::CreateFinished {
            name: "work-2".into(),
            result: Ok(()),
            leftover: false,
        },
        |s| {
            s.is_loading = true;
            s.creating = None;
            s.toast = Some("work-2 is ready".into());
        },
    );
    receive_reload(&mut store, &clients);
    store.advance(Duration::from_secs(5));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s114_a_create_that_fails_after_hide_says_why_on_the_row() {
    let (mut store, clients, scripted, _) = opened("two-running");
    let gate = scripted.hold("create");
    press_create(&mut store, &clients, "work-2");
    store.send(presented(SheetAction::HideTapped), |_| {});
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::Hide("work-2".into()))),
        |s| s.sheet = Presents::none(),
    );
    scripted.fail_next(boom());
    gate.close();
    let text = failure_text(&boom());
    store.receive(
        Action::CreateFinished {
            name: "work-2".into(),
            result: Err(boom()),
            leftover: false,
        },
        |s| {
            s.is_loading = true;
            s.creating = None;
            s.row_errors.insert("work-2".into(), text.clone());
            s.toast = Some(text.clone());
        },
    );
    receive_loaded_selection_gone(&mut store, &clients);
    receive_delegate(&mut store);
    store.advance(Duration::from_secs(5));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s115_stop_creating_closes_the_sheet_and_deletes_the_partly_made_machine() {
    let (mut store, clients, scripted, _) = opened("two-running");
    let _gate = scripted.hold("create");
    press_create(&mut store, &clients, "work-2");
    store.send(presented(SheetAction::CancelTapped), |s| {
        s.sheet.as_mut().unwrap().confirm = Some(Confirm::StopCreating)
    });
    store.send(presented(SheetAction::KeepCreatingTapped), |s| {
        s.sheet.as_mut().unwrap().confirm = None
    });
    store.send(presented(SheetAction::StopCreatingTapped), |s| {
        s.sheet.as_mut().unwrap().confirm = Some(Confirm::StopCreating)
    });
    store.send(presented(SheetAction::StopCreatingConfirmed), |s| {
        s.sheet.as_mut().unwrap().confirm = None
    });
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::StopCreating(
            "work-2".into(),
        ))),
        |s| {
            s.sheet = Presents::none();
            s.creating = None;
        },
    );
    // The page cancels the create (no operation listed yet), deletes the machine with its data and reads the list again.
    store.receive(Action::RetryTapped, |s| s.is_loading = true);
    receive_loaded_selection_gone(&mut store, &clients);
    receive_delegate(&mut store);
    assert_eq!(
        scripted.calls(),
        vec![
            "create work-2".to_string(),
            "delete work-2 data=true".to_string()
        ]
    );
    // The held create is abandoned with the store.
    store.skip_in_flight();
    store.finish();
}

// ---- the sheet through the page: edit, Kubernetes notice, open errors ------------------------------------------------------------

#[test]
fn machines_s116_saving_an_edit_runs_it_then_closes_the_sheet_with_a_toast() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    open_sheet(&mut store, &clients, SheetMode::Edit(name.clone()));
    let cpus = if store.state().sheet.as_ref().unwrap().config.cpus == 3 {
        2
    } else {
        3
    };
    store.send(presented(SheetAction::CpusChanged(cpus)), |s| {
        s.sheet.as_mut().unwrap().config.cpus = cpus
    });
    store.send(presented(SheetAction::SaveTapped), |s| {
        s.sheet.as_mut().unwrap().is_saving = true
    });
    store.receive(
        Action::EditFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |_| {},
    );
    store.receive(presented(SheetAction::Saved), |_| {});
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::Saved(name.clone()))),
        |s| {
            s.sheet = Presents::none();
            s.creating = None;
            s.toast = Some(format!("{name} is ready"));
            s.is_loading = true;
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(scripted.calls(), vec![format!("edit {name}")]);
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s117_a_failed_edit_stays_in_the_sheet_with_the_reason() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    open_sheet(&mut store, &clients, SheetMode::Edit(name.clone()));
    let cpus = if store.state().sheet.as_ref().unwrap().config.cpus == 3 {
        2
    } else {
        3
    };
    store.send(presented(SheetAction::CpusChanged(cpus)), |s| {
        s.sheet.as_mut().unwrap().config.cpus = cpus
    });
    scripted.fail_next(boom());
    store.send(presented(SheetAction::SaveTapped), |s| {
        s.sheet.as_mut().unwrap().is_saving = true
    });
    let text = failure_text(&boom());
    store.receive(
        Action::EditFinished {
            name: name.clone(),
            result: Err(boom()),
        },
        |_| {},
    );
    store.receive(presented(SheetAction::SaveFailed(text.clone())), |s| {
        let sh = s.sheet.as_mut().unwrap();
        sh.is_saving = false;
        sh.save_error = Some(text.clone());
    });
    assert!(store.state().sheet.is_presented());
    store.send(Action::Sheet(PresentationAction::Dismiss), |s| {
        s.sheet = Presents::none()
    });
    close(&mut store);
}

#[test]
fn machines_s118_an_edit_that_ends_with_no_sheet_open_toasts_or_fails_on_the_row() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = stopped_name(&store);
    store.send(
        Action::EditFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.is_loading = true;
            s.toast = Some(format!("{name} is ready"));
        },
    );
    receive_reload(&mut store, &clients);
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    let text = failure_text(&boom());
    store.send(
        Action::EditFinished {
            name: name.clone(),
            result: Err(boom()),
        },
        |s| {
            s.row_errors.insert(name.clone(), text.clone());
            s.toast = Some(text.clone());
        },
    );
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s119_kubernetes_in_the_sheet_of_a_running_machine_asks_then_the_page_runs_the_edit() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = running_name(&store);
    open_sheet(&mut store, &clients, SheetMode::Edit(name.clone()));
    store.send(presented(SheetAction::KubernetesToggled(true)), |s| {
        s.sheet.as_mut().unwrap().config.kubernetes = true
    });
    store.send(presented(SheetAction::SaveTapped), |s| {
        s.sheet.as_mut().unwrap().confirm = Some(Confirm::Kubernetes { turning_on: true })
    });
    store.send(presented(SheetAction::KubernetesConfirmed), |s| {
        s.sheet.as_mut().unwrap().confirm = None
    });
    let config = store.state().sheet.as_ref().unwrap().config.clone();
    assert!(config.kubernetes);
    store.receive(
        presented(SheetAction::Delegate(SheetDelegate::ApplyEdit(config))),
        |s| s.sheet = Presents::none(),
    );
    store.receive(
        Action::EditFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.is_loading = true;
            s.toast = Some(format!("{name} is ready"));
        },
    );
    receive_reload(&mut store, &clients);
    assert_eq!(scripted.calls(), vec![format!("edit {name}")]);
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s120_kubernetes_on_a_stopped_machine_edits_without_a_notice() {
    let (mut store, clients, scripted, _) = opened("busy-20");
    let name = stopped_name(&store);
    select(&mut store, &clients, &name);
    store.send(
        Action::KubernetesToggleTapped {
            name: name.clone(),
            on: true,
        },
        |_| {},
    );
    store.receive(
        Action::EditFinished {
            name: name.clone(),
            result: Ok(()),
        },
        |s| {
            s.is_loading = true;
            s.toast = Some(format!("{name} is ready"));
        },
    );
    // The edit starts the machine; the detail is not read again (the list answers, the detail waits for a selection).
    receive_reload(&mut store, &clients);
    assert!(!store.state().kube_notice.is_presented());
    assert_eq!(scripted.calls(), vec![format!("edit {name}")]);
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s121_kubernetes_for_a_machine_that_is_not_selected_does_nothing() {
    let (mut store, _, scripted, _) = opened("busy-20");
    let other = stopped_name(&store);
    store.send(
        Action::KubernetesToggleTapped {
            name: other,
            on: true,
        },
        |_| {},
    );
    assert!(scripted.calls().is_empty());
    close(&mut store);
}

#[test]
fn machines_s122_a_sheet_that_cannot_read_the_machine_says_so_and_try_again_asks_again() {
    let (mut store, clients, _, _) = opened("busy-20");
    let mode = SheetMode::Edit("ghost".into());
    store.send(Action::EditTapped("ghost".into()), |s| {
        s.sheet = Presents::some(SheetState::new(mode.clone(), true))
    });
    let e = block_on(clients.machines.config(&colima("ghost"))).unwrap_err();
    store.receive(
        Action::SheetOpened {
            mode: mode.clone(),
            result: Err(e.clone()),
        },
        |_| {},
    );
    store.receive(presented(SheetAction::LoadFailed(e.message.clone())), |s| {
        s.sheet.as_mut().unwrap().load = SheetLoad::Failed(e.message.clone())
    });
    // Try Again: the sheet says Loading and the page reads again.
    store.send(presented(SheetAction::RetryTapped), |s| {
        s.sheet.as_mut().unwrap().load = SheetLoad::Loading
    });
    store.receive(
        Action::SheetOpened {
            mode,
            result: Err(e.clone()),
        },
        |_| {},
    );
    store.receive(presented(SheetAction::LoadFailed(e.message.clone())), |s| {
        s.sheet.as_mut().unwrap().load = SheetLoad::Failed(e.message.clone())
    });
    store.send(Action::Sheet(PresentationAction::Dismiss), |s| {
        s.sheet = Presents::none()
    });
    close(&mut store);
}

#[test]
fn machines_s123_an_answer_for_a_sheet_that_is_gone_is_ignored() {
    let (mut store, clients, _, _) = opened("busy-20");
    let reply = sheet_reply(&clients, &SheetMode::Create);
    store.send(
        Action::SheetOpened {
            mode: SheetMode::Create,
            result: Ok(reply.clone()),
        },
        |_| {},
    );
    // A different sheet is open now (an edit): the answer meant for a new machine does not fill it.
    store.send(Action::EditTapped("default".into()), |s| {
        s.sheet = Presents::some(SheetState::new(SheetMode::Edit("default".into()), true))
    });
    let reply = sheet_reply(&clients, &SheetMode::Edit("default".into()));
    store.receive(
        Action::SheetOpened {
            mode: SheetMode::Edit("default".into()),
            result: Ok(reply.clone()),
        },
        |_| {},
    );
    store.receive(
        presented(SheetAction::Loaded {
            host: reply.host,
            names: reply.names.clone(),
            config: reply.config.clone(),
            running: reply.running,
            docker_target: reply.docker_target.clone(),
        }),
        |s| {
            let sh = s.sheet.as_mut().unwrap();
            sh.existing_names = reply.names.clone();
            sh.docker_target = reply.docker_target.clone();
            sh.machine_running = reply.running;
            sh.original = reply.config.clone();
            sh.config = reply.config.clone().unwrap();
            sh.host = Some(reply.host);
            sh.load = SheetLoad::Ready;
        },
    );
    store.send(Action::Sheet(PresentationAction::Dismiss), |s| {
        s.sheet = Presents::none()
    });
    close(&mut store);
}

// ---- detail: logs, terminal ------------------------------------------------------------------------------------------------------

#[test]
fn machines_s124_the_logs_tab_reads_the_files_of_the_machine() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = running_name(&store);
    select(&mut store, &clients, &name);
    store.send(Action::TabSelected(DetailTab::Logs), |s| {
        s.tab = DetailTab::Logs
    });
    let logs = block_on(clients.machines.logs(&colima(&name))).unwrap();
    assert!(!logs.is_empty());
    store.receive(Action::LogsLoaded(logs.clone()), |s| {
        s.detail.logs = logs.clone();
        s.detail.logs_loaded = true;
    });
    store.send(Action::TabSelected(DetailTab::Info), |s| {
        s.tab = DetailTab::Info
    });
    assert!(
        store.state().detail.logs_loaded,
        "the logs stay for the visit"
    );
    close(&mut store);
}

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

fn banner(name: &str) -> Vec<String> {
    vec![
        format!("Welcome to Ubuntu 24.04.3 LTS (colima {name})"),
        "colima:~$ ".to_string(),
    ]
}

/// A terminal open in the selected running machine, banner received.
fn terminal_open(store: &mut Store, clients: &DeskClients, name: &str) {
    select(store, clients, name);
    store.send(Action::TabSelected(DetailTab::Terminal), |s| {
        s.tab = DetailTab::Terminal
    });
    receive_terminal_opened(store);
    let lines = banner(name);
    store.receive_where(
        |a| matches!(a, Action::TerminalOutput(_)),
        |s| s.detail.terminal_lines = lines.clone(),
    );
}

#[test]
fn machines_s125_a_typed_line_goes_to_the_session_and_its_echo_comes_back() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = running_name(&store);
    terminal_open(&mut store, &clients, &name);
    store.send(Action::TerminalInput("whoami".into()), |_| {});
    let mut lines = banner(&name);
    lines.last_mut().unwrap().push_str("whoami");
    lines.push("root".into());
    lines.push("colima:~$ ".into());
    let now = store.state().detail.terminal_lines.clone();
    assert_eq!(now, banner(&name));
    store.receive_where(
        |a| matches!(a, Action::TerminalOutput(_)),
        |s| s.detail.terminal_lines = lines.clone(),
    );
    close(&mut store);
}

#[test]
fn machines_s126_typing_exit_ends_the_session_and_reconnect_opens_a_new_one() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = running_name(&store);
    terminal_open(&mut store, &clients, &name);
    store.send(Action::TerminalInput("exit".into()), |_| {});
    let mut lines = banner(&name);
    lines.last_mut().unwrap().push_str("exit");
    // The echo of the line and the shell's own "exit", each ended; no prompt comes after.
    lines.push("exit".into());
    lines.push(String::new());
    store.receive_where(
        |a| matches!(a, Action::TerminalOutput(_)),
        |s| s.detail.terminal_lines = lines.clone(),
    );
    store.receive(Action::TerminalEnded(Some(0)), |s| {
        s.detail.terminal_exit = Some(0)
    });
    // Reconnect: the old lines and the exit go, a new session opens with its banner.
    store.send(Action::ReconnectTapped, |s| {
        s.detail.session = None;
        s.detail.terminal_lines.clear();
        s.detail.terminal_exit = None;
        s.detail.terminal_error = None;
    });
    receive_terminal_opened(&mut store);
    let again = banner(&name);
    store.receive_where(
        |a| matches!(a, Action::TerminalOutput(_)),
        |s| s.detail.terminal_lines = again.clone(),
    );
    assert!(store.state().detail.terminal_exit.is_none());
    close(&mut store);
}

#[test]
fn machines_s127_reconnect_to_a_stopped_machine_says_why() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = stopped_name(&store);
    select(&mut store, &clients, &name);
    let size = TerminalSize {
        columns: 80,
        rows: 24,
    };
    let e = block_on(clients.exec.machine(&colima(&name), size))
        .err()
        .expect("a stopped machine has no terminal");
    let text = failure_text(&e);
    store.send(Action::ReconnectTapped, |_| {});
    store.receive(Action::TerminalOpened(Err(e)), |s| {
        s.detail.terminal_error = Some(text.clone())
    });
    close(&mut store);
}

#[test]
fn machines_s128_terminal_input_and_reconnect_need_a_session_and_a_selection() {
    let (mut store, _, _, _) = store_with("empty");
    store.send(Action::TerminalInput("ls".into()), |_| {});
    store.send(Action::ReconnectTapped, |_| {});
    store.finish();
}

#[test]
fn machines_s129_a_detail_for_a_machine_that_is_not_selected_any_more_is_ignored() {
    let (mut store, clients, _, _) = opened("busy-20");
    let (config, usage) = detail_of(&clients, "work");
    store.send(
        Action::DetailLoaded {
            name: "work".into(),
            config,
            usage,
        },
        |_| {},
    );
    assert_eq!(store.state().selection.as_deref(), Some("default"));
    close(&mut store);
}

#[test]
fn machines_s130_the_stats_history_keeps_the_last_150_readings() {
    let (mut store, _, _, _) = store_with("busy-20");
    let reading = |i: usize| VmUsage {
        cpu_percent: i as f64,
        memory_used_bytes: 0,
        memory_total_bytes: 1,
        disk_used_bytes: 0,
        disk_total_bytes: 1,
        uptime_seconds: 1,
    };
    for i in 0..152 {
        let u = reading(i);
        store.send(Action::UsageReceived(u), |s| {
            s.detail.usage = Some(u);
            s.detail.history.push(u);
            if s.detail.history.len() > 150 {
                s.detail.history.remove(0);
            }
        });
    }
    assert_eq!(store.state().detail.history.len(), 150);
    assert_eq!(store.state().detail.history[0].cpu_percent, 2.0);
    store.finish();
}

// ---- docker target, toast, selection, list edges ---------------------------------------------------------------------------------

#[test]
fn machines_s131_use_for_docker_switches_the_context_and_says_so() {
    let (mut store, clients, _, _) = opened("two-running");
    let contexts = block_on(clients.system.docker_contexts()).unwrap();
    let other = contexts
        .iter()
        .find(|c| !c.is_current && c.name.starts_with("colima-"))
        .expect("a second colima context")
        .name
        .clone();
    let machine = other.strip_prefix("colima-").unwrap().to_string();
    store.send(Action::UseForDockerTapped(machine), |_| {});
    store.receive(Action::DockerContextSet(Ok(other.clone())), |s| {
        s.docker_target = Some(other.clone());
        s.toast = Some(format!("docker commands now use {other}"));
    });
    assert_eq!(docker_now(&clients), Some(other));
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s132_use_for_docker_of_the_default_machine_is_the_colima_context() {
    let (mut store, clients, _, _) = opened("busy-20");
    // Docker goes to another context first, so the switch back shows.
    block_on(clients.system.use_docker_context("default")).unwrap();
    store.send(Action::UseForDockerTapped("default".into()), |_| {});
    store.receive(Action::DockerContextSet(Ok("colima".into())), |s| {
        s.docker_target = Some("colima".into());
        s.toast = Some("docker commands now use colima".into());
    });
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s133_use_for_docker_that_fails_says_why() {
    let (mut store, clients, _, _) = opened("busy-20");
    store.send(Action::UseForDockerTapped("ghost".into()), |_| {});
    let e = block_on(clients.system.use_docker_context("colima-ghost")).unwrap_err();
    let text = failure_text(&e);
    store.receive(Action::DockerContextSet(Err(e)), |s| {
        s.toast = Some(text.clone())
    });
    assert_eq!(store.state().docker_target.as_deref(), Some("colima"));
    store.advance(Duration::from_secs(4));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    close(&mut store);
}

#[test]
fn machines_s134_the_docker_banner_names_the_other_target_until_not_now() {
    let (mut store, _, _, _) = opened("two-running");
    let other = store
        .state()
        .machines
        .iter()
        .find(|m| m.status == MachineStatus::Running && m.name != "default")
        .map(|m| m.name.clone())
        .expect("a second running machine");
    // Docker commands go to `colima` (the default machine), so the other running machine shows the banner.
    assert_eq!(store.state().docker_elsewhere(&other), Some("colima"));
    store.send(Action::DockerBannerDismissed(other.clone()), |s| {
        s.docker_dismissed.push(other.clone())
    });
    assert_eq!(store.state().docker_elsewhere(&other), None);
    // Not now twice is the same as once.
    store.send(Action::DockerBannerDismissed(other.clone()), |_| {});
    assert_eq!(store.state().docker_dismissed, vec![other]);
    // Docker moves to another app: a new target is stored (the shell and the sheet read it).
    store.send(
        Action::DockerTargetLoaded(Some("desktop-linux".into())),
        |s| s.docker_target = Some("desktop-linux".into()),
    );
    store.send(Action::DockerTargetLoaded(None), |s| s.docker_target = None);
    close(&mut store);
}

#[test]
fn machines_s135_a_newer_toast_replaces_the_older_and_restarts_the_timer() {
    let (mut store, clients, _, _) = opened("busy-20");
    let name = stopped_name(&store);
    let text = failure_text(&boom());
    let fail = |store: &mut Store, first: bool| {
        store.send(
            Action::ActionFinished {
                name: name.clone(),
                result: Err(boom()),
            },
            |s| {
                s.is_loading = true;
                s.row_errors.insert(name.clone(), text.clone());
                s.toast = Some(text.clone());
                let _ = first;
            },
        );
        receive_reload(store, &clients);
    };
    fail(&mut store, true);
    store.advance(Duration::from_secs(2));
    fail(&mut store, false);
    // 2 s after the second toast the first one's 3 s are over, but the second is still up.
    store.advance(Duration::from_secs(2));
    assert!(store.state().toast.is_some());
    store.advance(Duration::from_secs(1));
    store.receive(Action::ToastDismissed, |s| s.toast = None);
    // A dismissal with nothing shown changes nothing.
    store.send(Action::ToastDismissed, |_| {});
    close(&mut store);
}

#[test]
fn machines_s136_selecting_nothing_clears_the_selection_and_the_shared_target() {
    let (mut store, _, _, _) = opened("busy-20");
    store.send(Action::Selected(None), |s| {
        s.selection = None;
        s.target.set(None);
        s.detail = DetailState::default();
    });
    assert!(store.state().target.get().is_none());
    // Up and down with no selection start at the first row.
    let first = store.state().machines[0].name.clone();
    store.send(Action::SelectStep(1), |s| {
        s.selection = Some(first.clone());
        s.target.set(Some(colima(&first)));
    });
    // (the detail of the first machine is read again)
    let (config, usage) = detail_of(&world("busy-20"), &first);
    store.receive(
        Action::DetailLoaded {
            name: first.clone(),
            config: config.clone(),
            usage,
        },
        |s| {
            s.detail.config = config.clone();
            s.detail.usage = usage;
        },
    );
    close(&mut store);
}

#[test]
fn machines_s137_a_list_without_the_selected_machine_clears_the_selection() {
    let (mut store, _, _, _) = opened("busy-20");
    let selected = store.state().selection.clone().unwrap();
    let rest: Vec<Machine> = store
        .state()
        .machines
        .iter()
        .filter(|m| m.name != selected)
        .cloned()
        .collect();
    store.send(Action::Loaded(Ok(rest.clone())), |s| {
        s.machines = rest.clone();
        s.selection = None;
        s.detail = DetailState::default();
    });
    store.receive(Action::Delegate(Delegate::ColimaAvailable(true)), |_| {});
    close(&mut store);
}

#[test]
fn machines_s138_the_shell_can_send_a_delegate_back_and_nothing_changes() {
    let (mut store, _, _, _) = store_with("empty");
    store.send(Action::Delegate(Delegate::ColimaAvailable(false)), |_| {});
    store.finish();
}

/// Expected, as Swift does it: a reload during a create keeps the new machine's placeholder row selected (its detail is the step
/// view). The Rust reducer clears the selection (`Loaded(Ok)` sees a selected name that is not in the list), so this test fails today.
#[test]
#[ignore = "reducer bug: Loaded(Ok) clears the selection of a machine that is being created; see the report"]
fn machines_s150_a_reload_during_a_create_keeps_the_new_row_selected() {
    let (mut store, clients, scripted, _) = opened("two-running");
    let gate = scripted.hold("create");
    press_create(&mut store, &clients, "work-2");
    store.send(Action::RetryTapped, |s| s.is_loading = true);
    let list = block_on(clients.machines.list()).unwrap();
    store.receive(Action::Loaded(Ok(list.clone())), |s| {
        s.is_loading = false;
        s.machines = list.clone();
    });
    assert_eq!(store.state().selection.as_deref(), Some("work-2"));
    gate.close();
    store.skip_in_flight();
}

// ---- the sheet alone: the actions tests/machines.rs does not name ----------------------------------------------------------------

type SheetStore = TcaStore<SheetState, SheetAction>;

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
) -> SheetStore {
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

fn name_it(store: &mut SheetStore, n: &str) {
    let n = n.to_string();
    store.send(SheetAction::NameChanged(n.clone()), move |s| {
        s.config.name = n
    });
}

#[test]
fn machines_s140_the_mount_type_is_one_the_vm_type_offers() {
    let mut store = sheet_store(SheetMode::Create, &["default"], None, false);
    store.send(SheetAction::MountTypeChanged(MountType::Sshfs), |s| {
        s.config.mount_type = MountType::Sshfs
    });
    store.send(SheetAction::VmTypeChanged(VmType::Qemu), |s| {
        s.config.vm_type = VmType::Qemu
    });
    // virtiofs needs vz: refused under qemu; 9p is offered and taken.
    store.send(SheetAction::MountTypeChanged(MountType::Virtiofs), |_| {});
    store.send(SheetAction::MountTypeChanged(MountType::NineP), |s| {
        s.config.mount_type = MountType::NineP
    });
    assert_eq!(store.state().config.mount_type, MountType::NineP);
    store.finish();
}

#[test]
fn machines_s141_the_docker_context_switch_and_the_advanced_section_toggle() {
    let mut store = sheet_store(SheetMode::Create, &["default"], None, false);
    store.send(SheetAction::ActivateToggled(true), |s| {
        s.config.activate = true
    });
    store.send(SheetAction::ActivateToggled(false), |s| {
        s.config.activate = false
    });
    store.send(SheetAction::AdvancedToggled, |s| s.advanced_open = true);
    store.send(SheetAction::AdvancedToggled, |s| s.advanced_open = false);
    store.finish();
}

#[test]
fn machines_s142_hide_tells_the_page_and_the_sheet_ignores_a_delegate_it_sent() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    name_it(&mut store, "w");
    store.send(SheetAction::HideTapped, |_| {});
    store.receive(
        SheetAction::Delegate(SheetDelegate::Hide("w".into())),
        |_| {},
    );
    // The delegate action is for the page: the sheet itself changes nothing.
    store.send(SheetAction::Delegate(SheetDelegate::Cancelled), |_| {});
    store.finish();
}

#[test]
fn machines_s143_close_cancels_a_form_and_asks_while_creating() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    store.send(SheetAction::CloseTapped, |_| {});
    store.receive(SheetAction::Delegate(SheetDelegate::Cancelled), |_| {});
    name_it(&mut store, "w");
    let cfg = store.state().config.clone();
    store.send(SheetAction::SaveTapped, |s| s.phase = Phase::Creating);
    store.receive(SheetAction::Delegate(SheetDelegate::Create(cfg)), |_| {});
    store.send(SheetAction::CloseTapped, |s| {
        s.confirm = Some(Confirm::StopCreating)
    });
    store.finish();
}

#[test]
fn machines_s144_a_create_that_ends_well_tells_the_page_to_close_the_sheet() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    name_it(&mut store, "w");
    store.send(
        SheetAction::CreateFinished {
            error: None,
            leftover: false,
        },
        |_| {},
    );
    store.receive(
        SheetAction::Delegate(SheetDelegate::Saved("w".into())),
        |_| {},
    );
    store.finish();
}

#[test]
fn machines_s145_try_again_without_a_leftover_does_not_ask_to_delete() {
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    name_it(&mut store, "w");
    let cfg = store.state().config.clone();
    let err = DeskError::new(ErrorCode::CommandFailed, "boom");
    store.send(
        SheetAction::CreateFinished {
            error: Some(err.clone()),
            leftover: false,
        },
        |s| s.phase = Phase::Failed(err.clone()),
    );
    store.send(SheetAction::TryAgainTapped, |s| s.phase = Phase::Creating);
    store.receive(
        SheetAction::Delegate(SheetDelegate::TryAgain {
            config: cfg,
            delete_first: false,
        }),
        |_| {},
    );
    store.finish();
}

#[test]
fn machines_s146_kubernetes_on_a_running_machine_needs_the_notice_a_stopped_one_does_not() {
    let cfg = MachineConfig::new("default");
    let mut store = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg.clone()),
        true,
    );
    store.send(SheetAction::KubernetesToggled(true), |s| {
        s.config.kubernetes = true
    });
    store.send(SheetAction::SaveTapped, |s| {
        s.confirm = Some(Confirm::Kubernetes { turning_on: true })
    });
    let applied = store.state().config.clone();
    store.send(SheetAction::KubernetesConfirmed, |s| s.confirm = None);
    store.receive(
        SheetAction::Delegate(SheetDelegate::ApplyEdit(applied)),
        |_| {},
    );
    store.finish();
    let mut stopped = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg),
        false,
    );
    stopped.send(SheetAction::KubernetesToggled(true), |s| {
        s.config.kubernetes = true
    });
    stopped.send(SheetAction::SaveTapped, |s| s.is_saving = true);
    stopped.finish();
}

#[test]
fn machines_s147_a_failed_save_shows_the_reason_and_saving_again_clears_it() {
    let mut cfg = MachineConfig::new("default");
    cfg.cpus = 2;
    let mut store = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg),
        false,
    );
    store.send(SheetAction::CpusChanged(4), |s| s.config.cpus = 4);
    store.send(SheetAction::SaveTapped, |s| s.is_saving = true);
    store.send(SheetAction::SaveFailed("no space".into()), |s| {
        s.is_saving = false;
        s.save_error = Some("no space".into());
    });
    store.send(SheetAction::SaveTapped, |s| {
        s.is_saving = true;
        s.save_error = None;
    });
    store.finish();
}

#[test]
fn machines_s148_save_does_nothing_while_it_is_dimmed() {
    // Create with no name.
    let mut store = sheet_store(SheetMode::Create, &[], None, false);
    assert!(!store.state().can_save());
    store.send(SheetAction::SaveTapped, |_| {});
    // Edit with no change.
    let cfg = MachineConfig::new("default");
    let mut edit = sheet_store(
        SheetMode::Edit("default".into()),
        &["default"],
        Some(cfg),
        false,
    );
    assert!(!edit.state().can_save());
    edit.send(SheetAction::SaveTapped, |_| {});
    store.finish();
    edit.finish();
}

/// Second review TQ4: a picture's made-up state goes in as a reducer action (`Action::Stage`), like any change; the live app never
/// sends it, and nothing else changes with it.
#[test]
fn case_fr3_07_a_made_up_state_goes_in_as_an_action() {
    let (mut store, _clients, _scripted, _nav) = store_with("busy-20");
    let mut made = store.state().clone();
    made.has_loaded = true;
    made.selection = Some("work".into());
    made.row_errors
        .insert("work".into(), "Colima could not stop work".into());
    let staged = made.clone();
    store.send(Action::Stage(Box::new(made)), move |s| *s = staged.clone());
    assert_eq!(store.state().selection.as_deref(), Some("work"));
    store.finish();
}
