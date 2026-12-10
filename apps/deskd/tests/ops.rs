//! Cases CASE-OPS-01 to 14 of `docs/test-cases-agent-ops.md`: the state files, the workers, cancel, a lost owner, and the stream that drops
//! while an operation runs and is reattached by a new session.

mod common;

use chrono::{Duration as Age, Utc};
use common::*;
use desk_fakes::World;
use desk_model::*;
use desk_proto::AgentEvent;
use deskd::ops::store::{OpRecord, FORMAT};
use deskd::ops::{OpHandle, OpRequest, OpSpec, OpStore, OpsHost};
use futures_lite::future::block_on;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

fn record(id: &str, state: OperationState, updated_ago: Age, owner: &str) -> OpRecord {
    let now = Utc::now();
    OpRecord {
        format: FORMAT,
        op: DeskOperation {
            id: id.into(),
            kind: OperationKind::Pull,
            target: TargetId::new("docker/local"),
            subject: Some("nginx:latest".into()),
            progress: vec!["a line".into()],
            fraction: Some(0.5),
            state,
            error: None,
            started: now - updated_ago,
            steps: vec![],
            downloaded_bytes: None,
            purpose: None,
        },
        updated: now - updated_ago,
        owner: owner.into(),
    }
}

fn pull_spec(subject: &str) -> OpSpec {
    let mut spec = OpSpec::new(OperationKind::Pull, TargetId::new("docker/local"));
    spec.subject = Some(subject.into());
    spec
}

fn finished(m: &deskd::ops::OpManager, id: &str) -> DeskOperation {
    wait_for("the operation to end", || {
        let op = m.get(id)?;
        op.state.is_finished().then_some(op)
    })
}

#[test]
fn case_ops_01_store_round_trip() {
    let dir = tempfile::tempdir().unwrap();
    let store = OpStore::new(dir.path().join("deep/er"));
    let a = record("op-a", OperationState::Running, Age::seconds(5), "p1");
    store.write(&a).unwrap();
    assert_eq!(store.read("op-a"), Some(a.clone()));
    // written whole: no temporary file is left next to it
    let names: Vec<String> = std::fs::read_dir(store.dir())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(names, ["op-a.json"]);
    // a damaged file and a file of another format are skipped, the good one stays
    std::fs::write(store.dir().join("op-bad.json"), b"{ not json").unwrap();
    let mut future = record("op-new", OperationState::Running, Age::seconds(1), "p1");
    future.format = FORMAT + 1;
    std::fs::write(
        store.dir().join("op-new.json"),
        serde_json::to_vec(&future).unwrap(),
    )
    .unwrap();
    assert_eq!(store.read_all(), vec![a]);
    // the id is a file name: a path is refused
    assert!(store.read("../op-a").is_none());
    let mut evil = record("../escape", OperationState::Running, Age::seconds(1), "p1");
    assert!(store.write(&evil).is_err());
    evil.op.id = "a/b".into();
    assert!(store.write(&evil).is_err());
    assert!(store.request_cancel("../x").is_err());
    assert!(!store.dir().join("../escape.json").exists());
}

#[test]
fn case_ops_02_cleanup_after_a_day() {
    let dir = tempfile::tempdir().unwrap();
    let store = OpStore::new(dir.path());
    let put = |id: &str, state, ago| store.write(&record(id, state, ago, "p")).unwrap();
    put("op-old", OperationState::Succeeded, Age::hours(25));
    put("op-young", OperationState::Failed, Age::hours(23));
    put("op-running", OperationState::Running, Age::seconds(2));
    put("op-abandoned", OperationState::Running, Age::hours(30));
    store.request_cancel("op-old").unwrap();
    store.request_cancel("op-nobody").unwrap();
    assert_eq!(store.cleanup(Utc::now(), Age::hours(24)), 2);
    let ids: Vec<String> = store.read_all().into_iter().map(|r| r.op.id).collect();
    assert_eq!(ids, ["op-young", "op-running"]);
    assert!(!store.cancel_requested("op-old") && !store.cancel_requested("op-nobody"));
    // a manager opening the folder does the same
    put("op-old2", OperationState::Succeeded, Age::hours(48));
    let _m = manager(dir.path());
    assert!(store.read("op-old2").is_none() && store.read("op-young").is_some());
}

#[test]
fn case_ops_03_runs_and_records_progress() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let (go, wait) = async_channel::bounded::<()>(1);
    let mut spec = OpSpec::new(OperationKind::Start, TargetId::colima("default"));
    spec.steps = plan_steps(OperationKind::Start, false, false, false);
    let id = m
        .start(spec, move |h: OpHandle| async move {
            h.begin_step(MachineStep::Vm);
            h.line("starting the machine");
            h.fraction(0.25);
            let _ = wait.recv().await;
            h.begin_step(MachineStep::Docker);
            h.line("starting docker");
            Ok(())
        })
        .unwrap();
    // while it runs the file has the progress so far, and an outsider reading the folder sees it
    let store = OpStore::new(dir.path());
    let seen = wait_for("the first line in the file", || {
        let r = store.read(&id)?;
        (!r.op.progress.is_empty() && r.op.fraction.is_some()).then_some(r)
    });
    assert_eq!(seen.op.state, OperationState::Running);
    assert_eq!(seen.op.progress, ["starting the machine"]);
    assert_eq!(seen.op.fraction, Some(0.25));
    assert_eq!(seen.op.steps[0].status, StepStatus::Running);
    assert_eq!(seen.op.steps[1].status, StepStatus::Waiting);
    go.send_blocking(()).unwrap();
    wait_for("the end", || {
        (op_state(&m, &id)? == OperationState::Succeeded).then_some(())
    });
    let done = store.read(&id).unwrap().op;
    assert_eq!(done.progress, ["starting the machine", "starting docker"]);
    assert!(done.steps.iter().all(|s| s.status == StepStatus::Done));
    assert!(done.error.is_none());
    assert!(m.wait_idle(Duration::from_secs(2)));
}

#[test]
fn case_ops_04_failure_is_recorded() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let mut spec = OpSpec::new(OperationKind::Start, TargetId::colima("default"));
    spec.steps = plan_steps(OperationKind::Start, false, false, false);
    let id = m
        .start(spec, |h: OpHandle| async move {
            h.begin_step(MachineStep::Vm);
            Err(
                DeskError::new(ErrorCode::CommandFailed, "no space left on device")
                    .with_recovery("Free some disk space"),
            )
        })
        .unwrap();
    let op = finished(&m, &id);
    assert_eq!(op.state, OperationState::Failed);
    let error = op.error.unwrap();
    assert_eq!(error.code, ErrorCode::CommandFailed);
    assert_eq!(error.message, "no space left on device");
    assert_eq!(error.recovery.as_deref(), Some("Free some disk space"));
    assert_eq!(op.steps[0].status, StepStatus::Failed);
    assert_eq!(op.steps[1].status, StepStatus::Waiting);
}

struct OnDrop(Arc<AtomicBool>);
impl Drop for OnDrop {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[test]
fn case_ops_05_cancel_from_another_process() {
    let dir = tempfile::tempdir().unwrap();
    let owner = manager(dir.path());
    let other = manager(dir.path());
    let dropped = Arc::new(AtomicBool::new(false));
    let guard = OnDrop(dropped.clone());
    let id = owner
        .start(pull_spec("big:1"), move |h: OpHandle| async move {
            let _guard = guard;
            h.line("pulling");
            std::future::pending::<()>().await;
            Ok(())
        })
        .unwrap();
    wait_for("running in the other manager's view", || {
        (op_state(&other, &id)? == OperationState::Running).then_some(())
    });
    // the other process cancels: a mark in the folder, the owner stops the work
    other.cancel(&id).unwrap();
    let op = finished(&owner, &id);
    assert_eq!(op.state, OperationState::Cancelled);
    assert!(op.error.is_none());
    assert!(dropped.load(Ordering::SeqCst), "the work was dropped");
    wait_for("the mark gone", || {
        (!owner.store().cancel_requested(&id)).then_some(())
    });
    // cancelling again, or a finished one, is fine; an unknown id is an error
    other.cancel(&id).unwrap();
    assert_eq!(
        other.cancel("op-nope").unwrap_err().code,
        ErrorCode::InvalidInput
    );
    assert!(other.cancel("../x").is_err());
    // the same in the owner's own process: direct
    let id2 = owner
        .start(pull_spec("big:2"), |_h: OpHandle| async {
            std::future::pending::<()>().await;
            Ok(())
        })
        .unwrap();
    owner.cancel(&id2).unwrap();
    wait_for("cancelled", || {
        (op_state(&owner, &id2)? == OperationState::Cancelled).then_some(())
    });
}

#[test]
fn case_ops_06_lost_owner_shows_failed() {
    let dir = tempfile::tempdir().unwrap();
    let store = OpStore::new(dir.path());
    // an owner that stopped beating (a deskd killed in the middle), and one that beats now
    let mut dead = record("op-dead", OperationState::Running, Age::seconds(30), "gone");
    dead.op.steps = plan_steps(OperationKind::Start, false, false, false);
    dead.op.steps[0].status = StepStatus::Running;
    store.write(&dead).unwrap();
    store
        .write(&record(
            "op-alive",
            OperationState::Running,
            Age::seconds(0),
            "other",
        ))
        .unwrap();
    let m = manager(dir.path());
    let dead = m.get("op-dead").unwrap();
    assert_eq!(dead.state, OperationState::Failed);
    let error = dead.error.unwrap();
    assert_eq!(
        error.message,
        "The agent that ran this stopped before it finished"
    );
    assert_eq!(error.recovery.as_deref(), Some("Start it again"));
    assert_eq!(dead.steps[0].status, StepStatus::Failed);
    assert_eq!(dead.progress, ["a line"], "what it did is kept");
    assert_eq!(m.get("op-alive").unwrap().state, OperationState::Running);
    // it is written as failed, so it ages out like the others
    assert_eq!(
        store.read("op-dead").unwrap().op.state,
        OperationState::Failed
    );
    // cancelling one nobody runs marks it cancelled at once
    store
        .write(&record(
            "op-dead3",
            OperationState::Running,
            Age::seconds(30),
            "gone",
        ))
        .unwrap();
    m.cancel("op-dead3").unwrap();
    assert_eq!(
        store.read("op-dead3").unwrap().op.state,
        OperationState::Cancelled
    );
}

#[test]
fn case_ops_07_drop_and_reattach_over_the_protocol() {
    let dir = tempfile::tempdir().unwrap();

    // session 1: the app asks the host to pull; the work is gated so the test decides when it moves
    let first = manager(dir.path());
    let (step, gate) = async_channel::unbounded::<&'static str>();
    let (finish, finish_gate) = async_channel::bounded::<()>(1);
    let id = first
        .start(pull_spec("nginx:latest"), move |h: OpHandle| async move {
            h.line("Pulling from nginx");
            h.fraction(0.2);
            while let Ok(line) = gate.recv().await {
                h.line(line);
                h.fraction(0.6);
            }
            let _ = finish_gate.recv().await;
            h.line("Pulled nginx:latest");
            h.fraction(1.0);
            Ok(())
        })
        .unwrap();
    let client = session(services_with(&first));
    let seen = block_on(client.operations()).unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].progress, ["Pulling from nginx"]);

    // the link drops in the middle: the client and the stream go, and (as `main` does) the process waits for its operation
    drop(client);
    assert!(
        !first.wait_idle(Duration::from_millis(150)),
        "the operation is still running after the stream ended"
    );
    step.send_blocking("abc123: Downloading").unwrap();
    wait_for("the line is in the file", || {
        let r = OpStore::new(dir.path()).read(&id)?;
        r.op.progress
            .contains(&"abc123: Downloading".to_string())
            .then_some(())
    });

    // session 2 (a new deskd process of the same host, another owner) reattaches
    let second = manager(dir.path());
    let client = session(services_with(&second));
    let snapshot = block_on(client.snapshot(desk_proto::SnapshotParams::default())).unwrap();
    assert_eq!(snapshot.operations.len(), 1);
    let op = &snapshot.operations[0];
    assert_eq!(op.id, id);
    assert_eq!(op.state, OperationState::Running);
    assert_eq!(op.subject.as_deref(), Some("nginx:latest"));
    assert_eq!(op.progress, ["Pulling from nginx", "abc123: Downloading"]);
    assert_eq!(op.fraction, Some(0.6));

    // events: the queue at subscribe, then the changes the first process makes
    let events = block_on(client.events()).unwrap();
    let first_event = block_on(events.items.recv()).unwrap().unwrap();
    let AgentEvent::Operations(queue) = first_event else {
        panic!("not an operations event: {first_event:?}");
    };
    assert_eq!(queue[0].progress.len(), 2);
    step.send_blocking("abc123: Pull complete").unwrap();
    finish.send_blocking(()).unwrap();
    drop(step);
    let last = wait_for("the result by events", || match events.items.try_recv() {
        Ok(Ok(AgentEvent::Operations(queue)))
            if queue.first().is_some_and(|op| op.state.is_finished()) =>
        {
            Some(queue)
        }
        _ => None,
    });
    let op = &last[0];
    assert_eq!(op.state, OperationState::Succeeded);
    assert_eq!(
        op.progress.last().map(String::as_str),
        Some("Pulled nginx:latest")
    );
    assert_eq!(op.fraction, Some(1.0));
    // and by a plain list call, the same answer
    let listed = block_on(client.operations()).unwrap();
    assert_eq!(listed[0].state, OperationState::Succeeded);
    assert_eq!(listed[0].progress.len(), 4);
    assert!(first.wait_idle(Duration::from_secs(2)));
}

#[test]
fn case_ops_08_updates_stream() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let updates = m.updates();
    let (go, wait) = async_channel::bounded::<()>(1);
    let id = m
        .start(pull_spec("x:1"), move |h: OpHandle| async move {
            h.line("one");
            let _ = wait.recv().await;
            h.line("two");
            Ok(())
        })
        .unwrap();
    let mut last = Vec::new();
    wait_for("a queue with the first line", || {
        while let Ok(queue) = updates.try_recv() {
            last = queue;
        }
        (last.first()?.progress == ["one"]).then_some(())
    });
    go.send_blocking(()).unwrap();
    wait_for("the end in the updates", || {
        while let Ok(queue) = updates.try_recv() {
            last = queue;
        }
        (last.first()?.state == OperationState::Succeeded).then_some(())
    });
    assert_eq!(last[0].id, id);
    assert_eq!(last[0].progress, ["one", "two"]);
    // a receiver that is dropped ends the thread: nothing to assert but that it does not hang the process
    drop(updates);
}

#[test]
fn case_ops_09_pull_operation() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let clients = World::load("busy-20").unwrap().clients();
    let target = TargetId::colima("default");
    let host = OpsHost::new(m.clone()).with_images(clients.images.clone(), target.clone());
    let id = block_on(host.start(OpRequest::Pull {
        reference: "nginx:latest".into(),
    }))
    .unwrap();
    let op = finished(&m, &id);
    assert_eq!(op.state, OperationState::Succeeded, "{:?}", op.error);
    assert_eq!(op.kind, OperationKind::Pull);
    assert_eq!(op.subject.as_deref(), Some("nginx:latest"));
    assert_eq!(op.fraction, Some(1.0));
    assert_eq!(
        op.progress.first().map(String::as_str),
        Some("Pulling from nginx")
    );
    assert_eq!(
        op.progress.last().map(String::as_str),
        Some("Pulled nginx:latest")
    );
    // one line per layer and status, not one per byte count
    let downloading = op
        .progress
        .iter()
        .filter(|l| l.contains("Downloading"))
        .count();
    assert_eq!(downloading, 3, "{:?}", op.progress);
    assert!(op.progress.len() <= 16, "{:?}", op.progress);
    assert!(op.downloaded_bytes.unwrap_or(0) > 0);
    let listed = block_on(clients.images.list(&target)).unwrap();
    assert!(listed
        .iter()
        .any(|i| i.tags.iter().any(|t| t.contains("nginx"))));
    // a pull that fails ends failed with the plain error
    let id = block_on(host.start(OpRequest::Pull {
        reference: "does-not-exist/x".into(),
    }))
    .unwrap();
    let op = finished(&m, &id);
    assert_eq!(op.state, OperationState::Failed);
    assert_eq!(op.error.unwrap().code, ErrorCode::ImageNotFound);
    // no image engine on the host, or no name
    let none = OpsHost::new(m.clone());
    let error = block_on(none.start(OpRequest::Pull {
        reference: "a".into(),
    }))
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::Unsupported);
    let error = block_on(host.start(OpRequest::Pull {
        reference: "  ".into(),
    }))
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidInput);
}

#[test]
fn case_ops_10_prune_operation() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let clients = World::load("busy-20").unwrap().clients();
    let target = TargetId::colima("default");
    let host = OpsHost::new(m.clone()).with_images(clients.images.clone(), target.clone());
    let id = block_on(host.start(OpRequest::PruneImages { all: true })).unwrap();
    let op = finished(&m, &id);
    assert_eq!(op.state, OperationState::Succeeded, "{:?}", op.error);
    assert_eq!(op.kind, OperationKind::Prune);
    assert_eq!(op.progress[0], "Removing unused images…");
    let last = op.progress.last().unwrap();
    assert!(
        last.starts_with("Removed ") && last.contains(", freed "),
        "{last}"
    );
}

#[test]
fn case_ops_11_wait_idle() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    assert!(m.wait_idle(Duration::from_millis(10)), "nothing runs");
    let (go, wait) = async_channel::bounded::<()>(1);
    m.start(pull_spec("w:1"), move |_h: OpHandle| async move {
        let _ = wait.recv().await;
        Ok(())
    })
    .unwrap();
    assert_eq!(m.running(), 1);
    assert!(
        !m.wait_idle(Duration::from_millis(60)),
        "it times out while the work runs"
    );
    let releaser = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(60));
        go.send_blocking(()).unwrap();
    });
    assert!(
        m.wait_idle(Duration::from_secs(3)),
        "it returns when the work ends"
    );
    releaser.join().unwrap();
    assert_eq!(m.running(), 0);
}

#[test]
fn case_ops_12_bounded_lines_and_writes() {
    let dir = tempfile::tempdir().unwrap();
    // progress is written at most every 200 ms; the end is written at once
    let cfg = deskd::ops::OpsConfig {
        min_write_gap: Duration::from_millis(200),
        max_lines: 50,
        ..fast()
    };
    let m = deskd::ops::OpManager::new(OpStore::new(dir.path()), cfg);
    let id = m
        .start(pull_spec("many:1"), |h: OpHandle| async move {
            for n in 0..1000 {
                h.line(format!("line {n}"));
            }
            h.line("last line");
            Ok(())
        })
        .unwrap();
    wait_for("the end", || {
        (op_state(&m, &id)? == OperationState::Succeeded).then_some(())
    });
    let op = wait_for("the end in the file", || {
        let op = OpStore::new(dir.path()).read(&id)?.op;
        op.state.is_finished().then_some(op)
    });
    assert_eq!(op.progress.len(), 50, "bounded");
    assert_eq!(op.progress.last().map(String::as_str), Some("last line"));
    assert_eq!(op.progress[0], "line 951", "the oldest went");
    assert_eq!(op.state, OperationState::Succeeded);
}

#[test]
fn case_ops_13_one_at_a_time_per_subject() {
    let dir = tempfile::tempdir().unwrap();
    let a = manager(dir.path());
    let b = manager(dir.path());
    let (go, wait) = async_channel::bounded::<()>(1);
    let machine = TargetId::colima("default");
    let id = a
        .start(
            OpSpec::new(OperationKind::Start, machine.clone()),
            move |_h: OpHandle| async move {
                let _ = wait.recv().await;
                Ok(())
            },
        )
        .unwrap();
    // the same process and another process are both refused, in plain words
    for m in [&a, &b] {
        let error = m
            .start(
                OpSpec::new(OperationKind::Stop, machine.clone()),
                |_h: OpHandle| async { Ok(()) },
            )
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InUse);
        assert_eq!(error.message, "default is already starting");
        assert_eq!(error.recovery.as_deref(), Some("Wait for it to finish"));
    }
    // another machine, and an image pull, are fine
    b.start(
        OpSpec::new(OperationKind::Start, TargetId::colima("work")),
        |_h: OpHandle| async { Ok(()) },
    )
    .unwrap();
    // a pull of the same image twice: the second is refused while the first runs
    let (pull_go, pull_wait) = async_channel::bounded::<()>(1);
    let pull = a
        .start(pull_spec("a:1"), move |_h: OpHandle| async move {
            let _ = pull_wait.recv().await;
            Ok(())
        })
        .unwrap();
    let error = b
        .start(pull_spec("a:1"), |_h: OpHandle| async { Ok(()) })
        .unwrap_err();
    assert_eq!(error.message, "a:1 is already being pulled");
    b.start(pull_spec("a:2"), |_h: OpHandle| async { Ok(()) })
        .unwrap();
    pull_go.send_blocking(()).unwrap();
    go.send_blocking(()).unwrap();
    wait_for("the first ends", || {
        (op_state(&a, &id)? == OperationState::Succeeded).then_some(())
    });
    wait_for("the pull ends", || {
        op_state(&a, &pull)?.is_finished().then_some(())
    });
    // once it ended, a new one starts
    a.start(
        OpSpec::new(OperationKind::Stop, machine),
        |_h: OpHandle| async { Ok(()) },
    )
    .unwrap();
}

#[test]
#[allow(unreachable_code)]
fn case_ops_14_panicking_work_fails() {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let id = m
        .start(pull_spec("p:1"), |_h: OpHandle| async move {
            if std::env::var("DESKD_TEST_NEVER_SET").is_err() {
                panic!("boom");
            }
            Ok(())
        })
        .unwrap();
    let op = finished(&m, &id);
    assert_eq!(op.state, OperationState::Failed);
    assert_eq!(
        op.error.unwrap().message,
        "The agent hit an error in this operation"
    );
    assert!(m.wait_idle(Duration::from_secs(2)));
}
