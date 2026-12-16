//! The backend tests: the store and poller on the scripted fake engine, the queue on gated futures, the live clients on both.

use super::testkit::*;
use super::*;
use async_io::Timer;
use futures_lite::future::{block_on, or};
use std::future::Future;
use std::thread::JoinHandle;

fn fast() -> BackendConfig {
    BackendConfig {
        local_window: Duration::from_millis(20),
        local_idle: Duration::from_millis(200),
        operation: Duration::from_millis(10),
        remote_window: Duration::from_millis(60),
        remote_idle: Duration::from_millis(300),
        event_debounce: Duration::from_millis(50),
        backoff: Backoff {
            initial: Duration::from_millis(40),
            max: Duration::from_millis(160),
        },
        keep_finished: 20,
    }
}

fn backend(engine: &FakeEngine, config: BackendConfig) -> Backend {
    Backend::new(engine.clients(), thread_spawner(), config)
}

fn wait_until(what: &str, f: impl Fn() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for: {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn pause(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

use std::time::Instant;

fn in_thread<T: Send + 'static>(f: impl Future<Output = T> + Send + 'static) -> JoinHandle<T> {
    std::thread::spawn(move || block_on(f))
}

fn state_of(q: &OperationQueue, id: &str) -> Option<OperationState> {
    q.snapshot().iter().find(|o| o.id == id).map(|o| o.state)
}

fn is_reachable(b: &Backend, id: &TargetId) -> bool {
    b.store().reachability(id).is_some_and(|r| r.is_reachable())
}

fn is_unreachable(b: &Backend, id: &TargetId) -> bool {
    matches!(
        b.store().reachability(id),
        Some(Reachability::Unreachable { .. })
    )
}

/// An operation body that waits until its gate gets a message (or is closed).
async fn gated(gate: async_channel::Receiver<()>) -> DeskResult<()> {
    let _ = gate.recv().await;
    Ok(())
}

#[test]
fn case_bkd_30_refresh_holds_the_docker_objects() {
    let t = local_target("alpha");
    let engine = FakeEngine::new(vec![t.clone()]);
    let b = backend(&engine, fast());
    block_on(b.refresh(&t));
    let snap = b.store().snapshot(&t.id).unwrap();
    assert_eq!(snap.containers.len(), 2);
    assert!(snap.refreshed.is_some());
    assert!(snap.problem.is_none());
    assert!(snap.reachability.is_reachable());
    assert!(snap.last_seen.is_some());
}

#[test]
fn case_bkd_31_stopped_machine_has_a_problem() {
    let t = local_target("work");
    let engine = FakeEngine::new(vec![t.clone()]);
    let b = backend(&engine, fast());
    block_on(b.refresh(&t));
    assert_eq!(b.store().snapshot(&t.id).unwrap().containers.len(), 2);
    engine
        .host("work")
        .machine_stopped
        .store(true, Ordering::SeqCst);
    block_on(b.refresh(&t));
    let snap = b.store().snapshot(&t.id).unwrap();
    assert!(snap.containers.is_empty());
    let problem = snap.problem.unwrap();
    assert_eq!(problem.message, "Machine work is not running");
    assert_eq!(problem.recovery.as_deref(), Some("Start the machine first"));
    // A stopped machine is not an unreachable host: no back-off.
    assert_eq!(b.store().tracker(&t.id).failures(), 0);
}

#[test]
fn case_bkd_32_each_target_kind_polls_at_its_own_pace() {
    let c = BackendConfig::default();
    let local = local_target("a").kind;
    let colima = TargetKind::Colima {
        profile: "default".into(),
    };
    let remote = remote_target("b").kind;
    let secs = |k: &TargetKind, window, op| poll_interval(&c, k, window, op, 0).as_secs();
    assert_eq!(secs(&colima, true, false), 3);
    assert_eq!(secs(&local, true, false), 3);
    assert_eq!(secs(&colima, false, false), 30);
    assert_eq!(secs(&colima, true, true), 1);
    assert_eq!(secs(&colima, false, true), 1);
    assert_eq!(secs(&remote, true, false), 10);
    assert_eq!(secs(&remote, false, false), 60);
    // An operation on a remote target does not make it poll every second.
    assert_eq!(secs(&remote, true, true), 10);
    // A target that failed waits by the back-off, whatever its kind.
    assert_eq!(poll_interval(&c, &colima, true, false, 1).as_secs(), 2);
    assert_eq!(poll_interval(&c, &remote, true, false, 3).as_secs(), 8);
}

fn started(engine: &FakeEngine, config: BackendConfig) -> Backend {
    let b = backend(engine, config);
    b.start();
    b
}

#[test]
fn case_bkd_33_event_burst_refreshes_once() {
    let t = local_target("alpha");
    let engine = FakeEngine::new(vec![t.clone()]);
    let mut cfg = fast();
    cfg.local_window = Duration::from_secs(30); // only events refresh after the first pass
    let b = started(&engine, cfg);
    let host = engine.host("alpha");
    wait_until("following events", || {
        host.event_streams.load(Ordering::SeqCst) == 1
    });
    pause(50);
    let before = host.calls();
    for _ in 0..10 {
        host.send_event(event("container", "die"));
    }
    pause(400);
    assert_eq!(host.calls(), before + 1, "one refresh for the whole burst");
    // The images were not asked: only containers changed.
    assert_eq!(host.image_calls.load(Ordering::SeqCst), 1);
    b.stop();
}

#[test]
fn case_bkd_34_broken_event_stream_is_followed_again() {
    let t = local_target("alpha");
    let engine = FakeEngine::new(vec![t.clone()]);
    let b = started(&engine, fast());
    let host = engine.host("alpha");
    wait_until("following events", || {
        host.event_streams.load(Ordering::SeqCst) == 1
    });
    host.break_events();
    wait_until("following events again", || {
        host.event_streams.load(Ordering::SeqCst) == 2
    });
    // And the backend kept polling meanwhile.
    assert!(is_reachable(&b, &t.id));
    b.stop();
}

#[test]
fn case_bkd_36_one_operation_per_target_others_side_by_side() {
    let (a, other) = (local_target("a").id, remote_target("b").id);
    let q = OperationQueue::new(20);
    let (gate_a, rx_a) = async_channel::bounded(1);
    let (gate_b, rx_b) = async_channel::bounded(1);
    let log = Arc::new(Mutex::new(Vec::<&'static str>::new()));
    let spawn = |kind, target: TargetId, name: &'static str, rx| {
        let (q, log) = (q.clone(), log.clone());
        in_thread(async move {
            q.run(kind, &target, None, |_| async move {
                log.lock().unwrap().push(name);
                gated(rx).await
            })
            .await
        })
    };
    let h1 = spawn(OperationKind::Start, a.clone(), "start-a", rx_a);
    wait_until("first running", || {
        state_of(&q, "op-1") == Some(OperationState::Running)
    });
    let h2 = spawn(OperationKind::Delete, a.clone(), "delete-a", rx_b);
    wait_until("second queued", || {
        state_of(&q, "op-2") == Some(OperationState::Queued)
    });
    // The third is on another target: it runs at once.
    let (gate_c, rx_c) = async_channel::bounded(1);
    let h3 = spawn(OperationKind::Pull, other, "pull-b", rx_c);
    wait_until("third running", || {
        state_of(&q, "op-3") == Some(OperationState::Running)
    });
    assert_eq!(state_of(&q, "op-2"), Some(OperationState::Queued));
    assert!(q.is_active(Some(&a)));
    gate_c.close();
    h3.join().unwrap().unwrap();
    pause(30);
    assert_eq!(
        state_of(&q, "op-2"),
        Some(OperationState::Queued),
        "still waiting for the first"
    );
    gate_a.close();
    h1.join().unwrap().unwrap();
    wait_until("second runs", || {
        state_of(&q, "op-2") == Some(OperationState::Running)
    });
    gate_b.close();
    h2.join().unwrap().unwrap();
    assert_eq!(*log.lock().unwrap(), vec!["start-a", "pull-b", "delete-a"]);
    assert!(!q.is_active(None));
}

#[test]
fn case_bkd_37_progress_lines_in_order_and_success() {
    let q = OperationQueue::new(20);
    let t = TargetId::colima("work");
    let updates = q.updates();
    block_on(q.run(
        OperationKind::Start,
        &t,
        Some("work".into()),
        |r| async move {
            r.line("starting the machine");
            r.line("  ");
            r.fraction(0.5);
            r.line("starting docker");
            Ok(())
        },
    ))
    .unwrap();
    let op = q.snapshot().remove(0);
    assert_eq!(op.progress, vec!["starting the machine", "starting docker"]);
    assert_eq!(op.state, OperationState::Succeeded);
    assert_eq!(op.fraction, Some(1.0));
    assert_eq!(op.subject.as_deref(), Some("work"));
    // The listener sees the queue at every change, ending on the finished one.
    let mut last = None;
    while let Ok(list) = updates.try_recv() {
        last = Some(list);
    }
    assert_eq!(last.unwrap()[0].state, OperationState::Succeeded);
}

#[test]
fn case_bkd_38_cancel_queued_never_runs() {
    let q = OperationQueue::new(20);
    let t = TargetId::colima("work");
    let (gate, rx) = async_channel::bounded(1);
    let h1 = {
        let (q, t) = (q.clone(), t.clone());
        in_thread(async move { q.run(OperationKind::Start, &t, None, |_| gated(rx)).await })
    };
    wait_until("running", || {
        state_of(&q, "op-1") == Some(OperationState::Running)
    });
    let ran = Arc::new(AtomicBool::new(false));
    let h2 = {
        let (q, t, ran) = (q.clone(), t.clone(), ran.clone());
        in_thread(async move {
            q.run(OperationKind::Delete, &t, None, |_| async move {
                ran.store(true, Ordering::SeqCst);
                Ok(())
            })
            .await
        })
    };
    wait_until("queued", || {
        state_of(&q, "op-2") == Some(OperationState::Queued)
    });
    block_on(Operations::cancel(&q, "op-2")).unwrap();
    let error = h2.join().unwrap().unwrap_err();
    assert_eq!(error.code, ErrorCode::Cancelled);
    assert_eq!(state_of(&q, "op-2"), Some(OperationState::Cancelled));
    gate.close();
    h1.join().unwrap().unwrap();
    assert!(!ran.load(Ordering::SeqCst), "the delete never ran");
    // The target is free again.
    block_on(q.run(OperationKind::Stop, &t, None, |_| async { Ok(()) })).unwrap();
    assert!(block_on(Operations::cancel(&q, "op-99")).is_err());
}

#[test]
fn case_bkd_39_cancel_running() {
    let q = OperationQueue::new(20);
    let t = TargetId::colima("work");
    let (_gate, rx) = async_channel::bounded::<()>(1);
    let h = {
        let (q, t) = (q.clone(), t.clone());
        in_thread(async move { q.run(OperationKind::Start, &t, None, |_| gated(rx)).await })
    };
    wait_until("running", || {
        state_of(&q, "op-1") == Some(OperationState::Running)
    });
    block_on(Operations::cancel(&q, "op-1")).unwrap();
    let error = h.join().unwrap().unwrap_err();
    assert_eq!(error.plain_text(), "Cancelled");
    assert_eq!(state_of(&q, "op-1"), Some(OperationState::Cancelled));
    // Cancelling a finished one changes nothing.
    block_on(Operations::cancel(&q, "op-1")).unwrap();
    assert_eq!(state_of(&q, "op-1"), Some(OperationState::Cancelled));
    block_on(q.run(OperationKind::Stop, &t, None, |_| async { Ok(()) })).unwrap();
}

#[test]
fn case_bkd_40_failed_operation_keeps_the_error() {
    let q = OperationQueue::new(20);
    let t = TargetId::colima("work");
    let failure =
        DeskError::new(ErrorCode::CommandFailed, "disk is full").with_recovery("Free some space");
    let f = failure.clone();
    let error = block_on(q.run(OperationKind::Start, &t, None, |_| async move {
        Err::<(), _>(f)
    }))
    .unwrap_err();
    assert_eq!(error, failure);
    let op = q.snapshot().remove(0);
    assert_eq!(op.state, OperationState::Failed);
    assert_eq!(op.error, Some(failure));
}

#[test]
fn case_bkd_41_pull_streams_progress_and_refreshes_images() {
    let t = local_target("alpha");
    let engine = FakeEngine::new(vec![t.clone()]);
    *engine.host("alpha").pull_lines.lock().unwrap() =
        vec!["Pulling fs layer".into(), "Pull complete".into()];
    let b = started(&engine, fast());
    wait_until("reachable", || is_reachable(&b, &t.id));
    let live = DeskClients::live(&b);
    let stream = block_on(live.images.pull(&t.id, "nginx:latest")).unwrap();
    let mut statuses = vec![];
    while let Ok(item) = block_on(stream.recv()) {
        statuses.push(item.unwrap().status);
    }
    assert_eq!(statuses, vec!["Pulling fs layer", "Pull complete"]);
    let op = block_on(live.operations.current()).remove(0);
    assert_eq!(op.kind, OperationKind::Pull);
    assert_eq!(op.subject.as_deref(), Some("nginx:latest"));
    assert_eq!(op.progress, statuses);
    wait_until("operation ends", || {
        state_of(b.queue(), "op-1") == Some(OperationState::Succeeded)
    });
    wait_until("images refresh", || {
        b.store().snapshot(&t.id).unwrap().images.len() == 1
    });
    b.stop();
}

#[test]
fn case_bkd_43_unreachable_and_back() {
    let t = remote_target("prod");
    let engine = FakeEngine::new(vec![t.clone()]);
    let b = started(&engine, fast());
    wait_until("reachable", || is_reachable(&b, &t.id));
    let host = engine.host("prod");
    host.go_down(
        DeskError::new(ErrorCode::HostUnreachable, "prod did not answer")
            .with_recovery("Check the network"),
    );
    wait_until("unreachable", || is_unreachable(&b, &t.id));
    let Some(Reachability::Unreachable { error, since }) = b.store().reachability(&t.id) else {
        unreachable!()
    };
    assert_eq!(error.code, ErrorCode::HostUnreachable);
    assert_eq!(error.message, "prod did not answer");
    // It keeps trying with back-off and keeps the time it went down.
    wait_until("tried again", || b.store().tracker(&t.id).failures() >= 3);
    let Some(Reachability::Unreachable { since: still, .. }) = b.store().reachability(&t.id) else {
        unreachable!()
    };
    assert_eq!(since, still);
    // The last known lists stay on show.
    assert_eq!(b.store().snapshot(&t.id).unwrap().containers.len(), 2);
    host.come_back();
    wait_until("recovered alone", || is_reachable(&b, &t.id));
    assert_eq!(b.store().tracker(&t.id).failures(), 0);
    b.stop();
}

#[test]
fn case_bkd_45_unreachable_never_blocks_others() {
    let (a, p) = (local_target("alpha"), remote_target("prod"));
    let engine = FakeEngine::new(vec![a.clone(), p.clone()]);
    let b = started(&engine, fast());
    wait_until("both reachable", || {
        is_reachable(&b, &a.id) && is_reachable(&b, &p.id)
    });
    let alpha = engine.host("alpha");
    alpha.go_down(DeskError::new(ErrorCode::Timeout, "alpha timed out"));
    wait_until("alpha unreachable", || is_unreachable(&b, &a.id));
    let prod = engine.host("prod");
    let before = prod.calls();
    pause(300);
    assert!(prod.calls() >= before + 2, "prod kept polling");
    assert!(is_reachable(&b, &p.id));
    // alpha backs off: far fewer tries than prod in the same time.
    assert!(b.store().tracker(&a.id).failures() >= 1);
    b.stop();
}

#[test]
fn case_bkd_46_connections_show_backend_reachability() {
    let (a, p) = (local_target("alpha"), remote_target("prod"));
    let engine = FakeEngine::new(vec![a.clone(), p.clone()]);
    let b = started(&engine, fast());
    wait_until("both reachable", || {
        is_reachable(&b, &a.id) && is_reachable(&b, &p.id)
    });
    engine.host("prod").go_down(DeskError::new(
        ErrorCode::AuthFailed,
        "prod refused the key",
    ));
    wait_until("prod unreachable", || is_unreachable(&b, &p.id));
    let live = DeskClients::live(&b);
    let list = block_on(live.connections.list()).unwrap();
    let alpha = list.iter().find(|s| s.connection.name == "alpha").unwrap();
    let prod = list.iter().find(|s| s.connection.name == "prod").unwrap();
    assert!(alpha.reachability.is_reachable());
    assert_eq!(alpha.containers, Some(2));
    assert!(alpha.last_seen.is_some());
    assert!(matches!(
        &prod.reachability,
        Reachability::Unreachable { error, .. } if error.code == ErrorCode::AuthFailed
    ));
    b.stop();
}

#[test]
fn case_bkd_52_a_test_that_answers_is_the_reachability_at_once() {
    let p = remote_target("gke-prod");
    let engine = FakeEngine::new(vec![p.clone()]);
    // A long back-off: the poller does not try again during the test, as after an expired sign-in.
    let mut cfg = fast();
    cfg.backoff = Backoff {
        initial: Duration::from_secs(60),
        max: Duration::from_secs(60),
    };
    let b = started(&engine, cfg);
    let host = engine.host("gke-prod");
    host.go_down(DeskError::new(
        ErrorCode::KubeAuthExpired,
        "The credentials for gke-prod have expired",
    ));
    b.kick(&p.id);
    wait_until("auth expired", || is_unreachable(&b, &p.id));
    let live = DeskClients::live(&b);
    let connection = Connection::new(p.name.clone(), p.kind.clone());
    // Signed in: the test answers, and the list says so at once (it used to keep "sign in needed" until the back-off ended).
    host.come_back();
    let calls = host.calls();
    let report = block_on(live.connections.test(&connection)).unwrap();
    assert!(report.reachability.is_reachable());
    let list = block_on(live.connections.list()).unwrap();
    let row = list.iter().find(|s| s.connection.id() == p.id).unwrap();
    assert!(row.reachability.is_reachable(), "{:?}", row.reachability);
    assert_eq!(b.store().tracker(&p.id).failures(), 0);
    wait_until("its lists are read now", || host.calls() > calls);
    // A test that says the host does not answer: unreachable at once too.
    host.go_down(DeskError::new(ErrorCode::KubeAuthExpired, "expired again"));
    block_on(live.connections.test(&connection)).unwrap();
    assert!(is_unreachable(&b, &p.id));
    // An unsaved connection's test leaves the store alone.
    let other = remote_target("not-saved");
    let unsaved = Connection::new(other.name.clone(), other.kind.clone());
    let _ = block_on(live.connections.test(&unsaved));
    assert!(b.store().snapshot(&other.id).is_none());
    b.stop();
}

/// R07-4: a Colima machine's state in the connection list is Colima's own answer (`colima list`, what Overview and Machines read),
/// never an older reading of the poller: a machine started outside the window reads Running in the window's head at once.
#[test]
fn case_bkd_53_a_machine_state_is_colimas_answer_not_an_older_poll() {
    let clients = desk_fakes::World::load("busy-20").unwrap().clients();
    let b = Backend::new(clients, thread_spawner(), fast());
    let live = DeskClients::live(&b);
    let machines = block_on(live.machines.list()).unwrap();
    let running = machines
        .iter()
        .find(|m| m.status == MachineStatus::Running)
        .expect("a running machine");
    let stopped = machines
        .iter()
        .find(|m| m.status == MachineStatus::Stopped)
        .expect("a stopped machine");
    // The poller's last word on each is the other way round (it saw them before a start and a stop made outside the window).
    let now = chrono::Utc::now();
    b.store().update(&TargetId::colima(&running.name), |e| {
        e.reach
            .failed(DeskError::machine_not_running(&running.name), now)
    });
    b.store().update(&TargetId::colima(&stopped.name), |e| {
        e.reach.ok(Duration::from_millis(1), now)
    });
    let list = block_on(live.connections.list()).unwrap();
    let row = |name: &str| {
        list.iter()
            .find(|s| s.connection.id() == TargetId::colima(name))
            .unwrap()
            .reachability
            .clone()
    };
    assert!(
        row(&running.name).is_reachable(),
        "{:?}",
        row(&running.name)
    );
    assert!(
        matches!(row(&stopped.name), Reachability::Unreachable { error, .. } if error.code == ErrorCode::MachineNotRunning),
        "{:?}",
        row(&stopped.name)
    );
}

/// r07 H3: a running machine whose Docker refuses (its socket is there) reads as Docker not answering in the list, so the head, the
/// picker and Overview agree with the pages; a missing socket (an older poll of a stopped machine) still never overrides Colima.
#[test]
fn case_bkd_54_a_running_machine_whose_docker_refuses_is_not_answering() {
    let clients = desk_fakes::World::load("busy-20").unwrap().clients();
    let b = Backend::new(clients, thread_spawner(), fast());
    let live = DeskClients::live(&b);
    let machines = block_on(live.machines.list()).unwrap();
    let running = machines
        .iter()
        .find(|m| m.status == MachineStatus::Running)
        .expect("a running machine");
    let id = TargetId::colima(&running.name);
    let row = |b: &Backend| {
        block_on(DeskClients::live(b).connections.list())
            .unwrap()
            .into_iter()
            .find(|s| s.connection.id() == id)
            .unwrap()
            .reachability
    };
    let now = chrono::Utc::now();
    let socket = format!("/tmp/dk-x/colima/{}/docker.sock", running.name);
    b.store().update(&id, |e| {
        e.reach.failed(
            DeskError::new(
                ErrorCode::DockerUnreachable,
                format!("Cannot reach Docker at {socket}: no such file"),
            ),
            now,
        )
    });
    assert!(row(&b).is_reachable(), "{:?}", row(&b));
    b.store().update(&id, |e| {
        e.reach.failed(
            DeskError::new(
                ErrorCode::DockerUnreachable,
                format!("Cannot reach Docker at {socket}: connection refused"),
            ),
            now,
        )
    });
    assert!(
        matches!(row(&b), Reachability::Unreachable { error, .. } if desk_model::engine_names::docker_not_answering(&error)),
        "{:?}",
        row(&b)
    );
}

#[test]
fn case_bkd_47_live_clients_use_the_queue_and_store() {
    let t = local_target("alpha");
    let engine = FakeEngine::new(vec![t.clone()]);
    let b = backend(&engine, fast());
    let live = DeskClients::live(&b);
    // A list through the live client feeds the store.
    assert_eq!(block_on(live.containers.list(&t.id)).unwrap().len(), 2);
    assert_eq!(b.store().snapshot(&t.id).unwrap().containers.len(), 2);
    // A machine start is an operation with its steps, and the machine runs after it.
    let machines = block_on(live.machines.list()).unwrap();
    let stopped = machines
        .iter()
        .find(|m| m.status == MachineStatus::Stopped)
        .expect("the world has a stopped machine");
    let id = TargetId::colima(&stopped.name);
    block_on(live.machines.start(&id)).unwrap();
    let op = block_on(live.operations.current())
        .into_iter()
        .find(|o| o.kind == OperationKind::Start)
        .unwrap();
    assert_eq!(op.target, id);
    assert_eq!(op.state, OperationState::Succeeded);
    assert!(op.steps_done());
    // A prune is one too.
    block_on(live.images.prune(&t.id, false)).unwrap();
    assert!(block_on(live.operations.current())
        .iter()
        .any(|o| o.kind == OperationKind::Prune && o.state == OperationState::Succeeded));
}

#[test]
fn case_bkd_48_two_targets_unreachable_and_back_with_operations() {
    let (a, p) = (local_target("alpha"), remote_target("prod"));
    let engine = FakeEngine::new(vec![a.clone(), p.clone()]);
    let b = started(&engine, fast());
    let live = DeskClients::live(&b);
    wait_until("both reachable", || {
        is_reachable(&b, &a.id) && is_reachable(&b, &p.id)
    });
    // prod goes away.
    engine.host("prod").go_down(DeskError::new(
        ErrorCode::HostUnreachable,
        "prod did not answer",
    ));
    wait_until("prod unreachable", || is_unreachable(&b, &p.id));
    // On alpha: a long operation with progress, and another behind it that is cancelled.
    let q = b.queue().clone();
    let (gate, rx) = async_channel::bounded::<()>(1);
    let long = {
        let (q, id) = (q.clone(), a.id.clone());
        in_thread(async move {
            q.run(
                OperationKind::Pull,
                &id,
                Some("nginx".into()),
                |r| async move {
                    r.line("Pulling fs layer");
                    r.fraction(0.25);
                    let _ = rx.recv().await;
                    r.line("Pull complete");
                    Ok(())
                },
            )
            .await
        })
    };
    wait_until("progress shows", || {
        block_on(live.operations.current())
            .first()
            .is_some_and(|o| o.progress == ["Pulling fs layer"] && o.fraction == Some(0.25))
    });
    let behind = {
        let (q, id) = (q.clone(), a.id.clone());
        in_thread(async move {
            q.run(OperationKind::Prune, &id, None, |_| async { Ok(()) })
                .await
        })
    };
    wait_until("second queued", || {
        state_of(&q, "op-2") == Some(OperationState::Queued)
    });
    block_on(live.operations.cancel("op-2")).unwrap();
    assert_eq!(behind.join().unwrap().unwrap_err().message, "Cancelled");
    // While all that goes on, alpha still polls and prod stays unreachable with its reason.
    let alpha = engine.host("alpha");
    let before = alpha.calls();
    pause(150);
    assert!(alpha.calls() > before);
    assert!(is_reachable(&b, &a.id) && is_unreachable(&b, &p.id));
    gate.close();
    long.join().unwrap().unwrap();
    assert_eq!(state_of(&q, "op-1"), Some(OperationState::Succeeded));
    // prod comes back alone.
    engine.host("prod").come_back();
    wait_until("prod recovered", || is_reachable(&b, &p.id));
    let ops = block_on(live.operations.current());
    assert_eq!(ops[0].progress, ["Pulling fs layer", "Pull complete"]);
    assert_eq!(ops[1].state, OperationState::Cancelled);
    b.stop();
}

#[test]
fn case_bkd_49_dropped_operation_frees_the_target() {
    let q = OperationQueue::new(20);
    let t = TargetId::colima("work");
    // A running operation whose caller gives up.
    let (_g1, rx1) = async_channel::bounded::<()>(1);
    let run = q.run(OperationKind::Start, &t, None, |_| gated(rx1));
    let timeout = async {
        Timer::after(Duration::from_millis(40)).await;
        None
    };
    assert!(block_on(or(async { Some(run.await) }, timeout)).is_none());
    assert_eq!(state_of(&q, "op-1"), Some(OperationState::Cancelled));
    // A waiting one whose caller gives up, behind a running one.
    let (g2, rx2) = async_channel::bounded::<()>(1);
    let holder = {
        let (q, t) = (q.clone(), t.clone());
        in_thread(async move { q.run(OperationKind::Start, &t, None, |_| gated(rx2)).await })
    };
    wait_until("holder runs", || {
        state_of(&q, "op-2") == Some(OperationState::Running)
    });
    let waiting = q.run(OperationKind::Delete, &t, None, |_| async { Ok(()) });
    let timeout = async {
        Timer::after(Duration::from_millis(40)).await;
        None
    };
    assert!(block_on(or(async { Some(waiting.await) }, timeout)).is_none());
    assert_eq!(state_of(&q, "op-3"), Some(OperationState::Cancelled));
    g2.close();
    holder.join().unwrap().unwrap();
    // The target is free: the next one runs.
    block_on(q.run(OperationKind::Stop, &t, None, |_| async { Ok(()) })).unwrap();
}

#[test]
fn case_bkd_50_lifecycle_refusals_in_the_swift_words() {
    let t = local_target("alpha");
    let engine = FakeEngine::new(vec![t.clone()]);
    let b = backend(&engine, fast());
    let live = DeskClients::live(&b);
    // busy-20: `default` runs, `work` is stopped.
    let running = TargetId::colima("default");
    let stopped = TargetId::colima("work");
    let said = |r: DeskResult<()>| r.expect_err("refused");
    let e = said(block_on(live.machines.start(&running)));
    assert_eq!(e.code, ErrorCode::InvalidInput);
    assert_eq!(e.message, "Machine default is already running");
    let e = said(block_on(live.machines.stop(&stopped)));
    assert_eq!(e.code, ErrorCode::InvalidInput);
    assert_eq!(e.message, "Machine work is already stopped");
    let e = said(block_on(live.machines.restart(&stopped)));
    assert_eq!(e.code, ErrorCode::MachineNotRunning);
    let e = said(block_on(live.machines.start(&TargetId::colima("ghost"))));
    assert_eq!(e.code, ErrorCode::MachineNotFound);
    assert_eq!(e.message, "No machine named ghost");
    // A name that exists is refused; the sheet's rule (lower case, digits, dashes) comes first, so `Work` is a bad name, not a duplicate.
    let mut config = block_on(live.machines.config(&stopped)).unwrap();
    let e = block_on(live.machines.create(config.clone())).expect_err("refused");
    assert_eq!(e.code, ErrorCode::MachineExists);
    assert_eq!(e.message, "A machine named work already exists");
    assert_eq!(e.recovery.as_deref(), Some("Choose another name"));
    for bad in ["Work", "a_b", "-x", ""] {
        config.name = bad.into();
        let e = block_on(live.machines.create(config.clone())).expect_err("refused");
        assert_eq!(e.code, ErrorCode::InvalidInput, "{bad}");
        assert_eq!(
            e.message,
            "A machine name has lower case letters, digits and dashes"
        );
    }
    // What makes sense still goes through: the stopped machine starts, then it may stop.
    block_on(live.machines.start(&stopped)).unwrap();
    block_on(live.machines.stop(&stopped)).unwrap();
    // The table itself (MachineLifecycle.isAllowed).
    use crate::backend::lifecycle::is_allowed;
    assert!(is_allowed(OperationKind::Create, None));
    assert!(!is_allowed(OperationKind::Delete, None));
    assert!(is_allowed(
        OperationKind::Stop,
        Some(MachineStatus::Starting)
    ));
    assert!(is_allowed(OperationKind::Start, Some(MachineStatus::Error)));
    assert!(!is_allowed(
        OperationKind::Restart,
        Some(MachineStatus::Stopped)
    ));
}

/// The world's machines, plus a runner that prints Colima's lines like the real one.
struct Chatty {
    world: Arc<dyn Machines>,
}

struct ChattyRunner;

#[async_trait::async_trait]
impl MachineRunner for ChattyRunner {
    async fn start(
        &self,
        _: &TargetId,
        progress: &async_channel::Sender<String>,
    ) -> DeskResult<()> {
        for line in [
            "time=\"2026-12-10T08:00:00Z\" level=info msg=\"starting colima\" context=vm",
            "time=\"2026-12-10T08:00:02Z\" level=info msg=\"provisioning ...\" context=docker",
            "time=\"2026-12-10T08:00:03Z\" level=fatal msg=\"not a progress line\"",
        ] {
            let _ = progress.send(line.into()).await;
        }
        Ok(())
    }
    async fn stop(
        &self,
        _: &TargetId,
        _: bool,
        _: &async_channel::Sender<String>,
    ) -> DeskResult<()> {
        Ok(())
    }
    async fn restart(&self, _: &TargetId, _: &async_channel::Sender<String>) -> DeskResult<()> {
        Ok(())
    }
    async fn delete(
        &self,
        _: &TargetId,
        _: bool,
        _: &async_channel::Sender<String>,
    ) -> DeskResult<()> {
        Ok(())
    }
    async fn create(
        &self,
        c: MachineConfig,
        _: &async_channel::Sender<String>,
    ) -> DeskResult<TargetId> {
        Ok(TargetId::colima(&c.name))
    }
    async fn edit(&self, _: MachineConfig, _: &async_channel::Sender<String>) -> DeskResult<()> {
        Ok(())
    }
}

#[async_trait::async_trait]
impl Machines for Chatty {
    async fn list(&self) -> DeskResult<Vec<Machine>> {
        self.world.list().await
    }
    async fn details(&self, t: &TargetId) -> DeskResult<Machine> {
        self.world.details(t).await
    }
    async fn config(&self, t: &TargetId) -> DeskResult<MachineConfig> {
        self.world.config(t).await
    }
    async fn start(&self, t: &TargetId) -> DeskResult<()> {
        self.world.start(t).await
    }
    async fn stop(&self, t: &TargetId) -> DeskResult<()> {
        self.world.stop(t).await
    }
    async fn force_stop(&self, t: &TargetId) -> DeskResult<()> {
        self.world.force_stop(t).await
    }
    async fn restart(&self, t: &TargetId) -> DeskResult<()> {
        self.world.restart(t).await
    }
    async fn create(&self, c: MachineConfig) -> DeskResult<TargetId> {
        self.world.create(c).await
    }
    async fn edit(&self, c: MachineConfig) -> DeskResult<()> {
        self.world.edit(c).await
    }
    async fn delete(&self, t: &TargetId, d: bool) -> DeskResult<()> {
        self.world.delete(t, d).await
    }
    async fn usage(&self, t: &TargetId) -> DeskResult<VmUsage> {
        self.world.usage(t).await
    }
    async fn version(&self) -> DeskResult<String> {
        self.world.version().await
    }
    async fn logs(&self, t: &TargetId) -> DeskResult<Vec<MachineLog>> {
        self.world.logs(t).await
    }
    async fn process(&self, t: &TargetId) -> DeskResult<MachineProcessSample> {
        self.world.process(t).await
    }
    fn runner(&self) -> Option<Arc<dyn MachineRunner>> {
        Some(Arc::new(ChattyRunner))
    }
}

#[test]
fn case_bkd_51_machine_operations_show_the_lines_the_command_prints() {
    let engine = FakeEngine::new(vec![local_target("alpha")]);
    let mut clients = engine.clients();
    clients.machines = Arc::new(Chatty {
        world: clients.machines.clone(),
    });
    let b = Backend::new(clients, thread_spawner(), fast());
    let live = DeskClients::live(&b);
    block_on(live.machines.start(&TargetId::colima("work"))).unwrap();
    let op = block_on(live.operations.current())
        .into_iter()
        .find(|o| o.kind == OperationKind::Start)
        .unwrap();
    assert_eq!(op.state, OperationState::Succeeded);
    // Colima's lines are the operation's lines, in plain words; a failure line is not progress; the steps follow the lines.
    assert_eq!(op.progress.len(), 2, "{:?}", op.progress);
    assert!(
        op.progress[0].to_lowercase().contains("starting"),
        "{:?}",
        op.progress
    );
    assert!(op.steps_done(), "{:?}", op.steps);
}
