//! Cases CASE-COLIMA-01 to 10 of `docs/test-cases-agent-ops.md`: machine actions as durable operations, on the fake world and with a
//! scripted control that prints Colima's lines.

mod common;

use async_channel::Sender;
use async_trait::async_trait;
use common::*;
use desk_fakes::World;
use desk_model::*;
use deskd::colima::{steps, MachineAction, MachineControl, RemoteMachines};
use deskd::ops::{OpRequest, OpsHost};
use futures_lite::future::block_on;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Prints the lines it is given, then ends with `result`; waits for `gate` between the first and the rest when there is one.
struct Scripted {
    lines: Vec<&'static str>,
    result: Mutex<Option<DeskResult<()>>>,
    gate: Option<async_channel::Receiver<()>>,
}

impl Scripted {
    fn new(lines: Vec<&'static str>, result: DeskResult<()>) -> Arc<Self> {
        Arc::new(Self {
            lines,
            result: Mutex::new(Some(result)),
            gate: None,
        })
    }

    async fn run(&self, progress: &Sender<String>) -> DeskResult<()> {
        for (n, line) in self.lines.iter().enumerate() {
            if n == 1 {
                if let Some(gate) = &self.gate {
                    let _ = gate.recv().await;
                }
            }
            let _ = progress.send(line.to_string()).await;
        }
        self.result.lock().unwrap().take().unwrap_or(Ok(()))
    }
}

#[async_trait]
impl MachineControl for Scripted {
    async fn start(&self, _: &TargetId, p: &Sender<String>) -> DeskResult<()> {
        self.run(p).await
    }
    async fn stop(&self, _: &TargetId, _: bool, p: &Sender<String>) -> DeskResult<()> {
        self.run(p).await
    }
    async fn restart(&self, _: &TargetId, p: &Sender<String>) -> DeskResult<()> {
        self.run(p).await
    }
    async fn delete(&self, _: &TargetId, _: bool, p: &Sender<String>) -> DeskResult<()> {
        self.run(p).await
    }
    async fn create(&self, config: &MachineConfig, p: &Sender<String>) -> DeskResult<TargetId> {
        self.run(p).await.map(|_| TargetId::colima(&config.name))
    }
    async fn edit(&self, _: &MachineConfig, p: &Sender<String>) -> DeskResult<()> {
        self.run(p).await
    }
}

const START_LINES: [&str; 6] = [
    "time=\"2026-12-10T10:00:00+07:00\" level=info msg=\"starting colima [profile=default]\"",
    "time=\"2026-12-10T10:00:01+07:00\" level=info msg=\"starting ...\" context=vm",
    "time=\"2026-12-10T10:00:20+07:00\" level=info msg=\"provisioning ...\" context=docker",
    "time=\"2026-12-10T10:00:30+07:00\" level=info msg=\"starting ...\" context=docker",
    "time=\"2026-12-10T10:00:31+07:00\" level=info msg=\"done\"",
    "",
];

fn remote(
    world: &str,
    control: Option<Arc<Scripted>>,
) -> (
    Arc<RemoteMachines>,
    Arc<deskd::ops::OpManager>,
    tempfile::TempDir,
) {
    let dir = tempfile::tempdir().unwrap();
    let m = manager(dir.path());
    let clients = World::load(world).unwrap().clients();
    let mut machines = RemoteMachines::new(clients.machines.clone(), m.clone());
    if let Some(control) = control {
        machines = machines.with_control(control);
    }
    (Arc::new(machines), m, dir)
}

fn end(m: &deskd::ops::OpManager, id: &str) -> DeskOperation {
    wait_for("the operation to end", || {
        let op = m.get(id)?;
        op.state.is_finished().then_some(op)
    })
}

fn default_machine() -> TargetId {
    TargetId::colima("default")
}

#[test]
fn case_colima_01_start_steps() {
    let control = Scripted::new(START_LINES.to_vec(), Ok(()));
    let (machines, m, _dir) = remote("all-stopped", Some(control));
    let (id, result) = block_on(machines.begin(MachineAction::Start {
        target: default_machine(),
    }))
    .unwrap();
    assert_eq!(block_on(result.recv()).unwrap(), Ok(()));
    let op = end(&m, &id);
    assert_eq!(op.state, OperationState::Succeeded);
    assert_eq!(op.kind, OperationKind::Start);
    assert_eq!(op.target, default_machine());
    assert_eq!(
        op.steps.iter().map(|s| s.step).collect::<Vec<_>>(),
        [MachineStep::Vm, MachineStep::Docker]
    );
    assert!(op.steps.iter().all(|s| s.status == StepStatus::Done));
    // the lines as Colima's words, blank ones left out
    assert_eq!(
        op.progress,
        [
            "starting colima [profile=default]",
            "starting ...",
            "provisioning ...",
            "starting ...",
            "done"
        ]
    );
}

#[test]
fn case_colima_02_start_failure() {
    let error = DeskError::new(ErrorCode::CommandFailed, "error starting vm: exit status 1")
        .with_recovery("Run colima start in a terminal for the full output");
    let control = Scripted::new(START_LINES[..2].to_vec(), Err(error.clone()));
    let (machines, m, _dir) = remote("all-stopped", Some(control));
    let (id, result) = block_on(machines.begin(MachineAction::Start {
        target: default_machine(),
    }))
    .unwrap();
    assert_eq!(block_on(result.recv()).unwrap(), Err(error.clone()));
    let op = end(&m, &id);
    assert_eq!(op.state, OperationState::Failed);
    assert_eq!(op.error, Some(error));
    assert_eq!(op.steps[0].step, MachineStep::Vm);
    assert_eq!(op.steps[0].status, StepStatus::Failed);
    assert_eq!(op.steps[1].status, StepStatus::Waiting);
}

#[test]
fn case_colima_03_create() {
    let lines = vec![
        "level=info msg=\"downloading disk image\" context=vm",
        "Downloading disk image 40%",
        "level=info msg=\"starting ...\" context=vm",
        "level=info msg=\"starting ...\" context=docker",
    ];
    let (machines, m, _dir) = remote("empty", Some(Scripted::new(lines, Ok(()))));
    let mut config = MachineConfig::new("work");
    config.activate = true;
    let (id, result) = block_on(machines.begin(MachineAction::Create { config })).unwrap();
    assert_eq!(block_on(result.recv()).unwrap(), Ok(()));
    let op = end(&m, &id);
    assert_eq!(op.kind, OperationKind::Create);
    assert_eq!(op.target, TargetId::colima("work"));
    assert_eq!(
        op.steps.iter().map(|s| s.step).collect::<Vec<_>>(),
        [
            MachineStep::Download,
            MachineStep::Vm,
            MachineStep::Docker,
            MachineStep::DockerCommands
        ]
    );
    assert_eq!(op.state, OperationState::Succeeded);
    assert!(op.steps.iter().all(|s| s.status == StepStatus::Done));
    assert_eq!(op.fraction, Some(0.4));
    // with the plain world control the machine really exists after
    let (machines, _m, _dir) = remote("empty", None);
    let target = block_on(machines.create(MachineConfig::new("work"))).unwrap();
    assert_eq!(target, TargetId::colima("work"));
    let listed = block_on(machines.list()).unwrap();
    assert!(listed.iter().any(|x| x.name == "work"));
}

#[test]
fn case_colima_04_stop_and_delete() {
    let (machines, m, _dir) = remote("k8s-on", None);
    let (id, result) = block_on(machines.begin(MachineAction::Stop {
        target: default_machine(),
        force: false,
    }))
    .unwrap();
    assert_eq!(block_on(result.recv()).unwrap(), Ok(()));
    let op = end(&m, &id);
    assert_eq!(op.kind, OperationKind::Stop);
    assert!(op.steps.is_empty());
    assert_eq!(op.state, OperationState::Succeeded);
    assert_eq!(
        block_on(machines.details(&default_machine()))
            .unwrap()
            .status,
        MachineStatus::Stopped
    );
    block_on(machines.delete(&default_machine(), true)).unwrap();
    assert!(block_on(machines.list()).unwrap().is_empty());
    let kinds: Vec<_> = m.current().iter().map(|o| o.kind).collect();
    assert_eq!(kinds, [OperationKind::Stop, OperationKind::Delete]);
}

#[test]
fn case_colima_05_machines_trait_waits() {
    let (machines, m, _dir) = remote("all-stopped", None);
    block_on(machines.start(&default_machine())).unwrap();
    // it returned after the end: the machine runs and the operation is over
    assert_eq!(
        block_on(machines.details(&default_machine()))
            .unwrap()
            .status,
        MachineStatus::Running
    );
    assert_eq!(m.current()[0].state, OperationState::Succeeded);
    // reads pass through
    assert_eq!(block_on(machines.list()).unwrap().len(), 2);
    assert!(block_on(machines.config(&default_machine())).is_ok());
    assert!(block_on(machines.version()).is_ok());
    // an error of the action comes back as the call's error
    let control = Scripted::new(
        vec![],
        Err(DeskError::new(ErrorCode::CommandFailed, "nope")),
    );
    let (machines, _m, _dir) = remote("all-stopped", Some(control));
    let error = block_on(machines.start(&default_machine())).unwrap_err();
    assert_eq!(error.message, "nope");
}

#[test]
fn case_colima_06_line_reader() {
    let read = |l: &str| steps::read(l).unwrap();
    let vm = read("time=\"x\" level=info msg=\"starting ...\" context=vm");
    assert_eq!(
        (vm.text.as_str(), vm.step),
        ("starting ...", Some(MachineStep::Vm))
    );
    assert_eq!(
        read("level=info msg=\"provisioning in VM ...\" context=docker").step,
        Some(MachineStep::Docker)
    );
    assert_eq!(
        read("level=info msg=\"provisioning ...\" context=kubernetes").step,
        Some(MachineStep::KubernetesDownload)
    );
    assert_eq!(
        read("level=info msg=\"starting ...\" context=kubernetes").step,
        Some(MachineStep::Kubernetes)
    );
    let download = read("INFO[0003] downloading disk image 42%");
    assert_eq!(download.step, Some(MachineStep::Download));
    assert_eq!(download.fraction, Some(0.42));
    assert_eq!(download.text, "downloading disk image 42%");
    assert_eq!(
        read("INFO[0040] setting up docker context").step,
        Some(MachineStep::DockerCommands)
    );
    // Lima's own lines while the machine boots
    assert_eq!(read("( 1/5) SSH connection").step, Some(MachineStep::Vm));
    assert_eq!(
        read("READY. Run `limactl shell colima`").text,
        "Machine ready"
    );
    // a stop (first half of a restart) starts no step; a plain line has none
    assert_eq!(
        read("level=info msg=\"stopping ...\" context=vm").step,
        None
    );
    assert_eq!(read("level=info msg=\"starting colima\"").step, None);
    // blank and failure lines are not progress
    assert!(steps::read("   ").is_none());
    assert!(steps::read("level=fatal msg=\"error starting vm\"").is_none());
    assert!(steps::is_failure("FATA[0001] boom"));
}

#[test]
fn case_colima_07_edit_purpose() {
    let (machines, m, _dir) = remote("all-stopped", None);
    let mut config = block_on(machines.config(&default_machine())).unwrap();
    assert!(!config.kubernetes);
    config.kubernetes = true;
    let (id, result) = block_on(machines.begin(MachineAction::Edit {
        config: config.clone(),
    }))
    .unwrap();
    let running = m.get(&id).unwrap();
    assert_eq!(running.purpose, Some(OperationPurpose::KubernetesOn));
    let planned: Vec<_> = running.steps.iter().map(|s| s.step).collect();
    assert_eq!(
        planned,
        [
            MachineStep::Vm,
            MachineStep::Docker,
            MachineStep::KubernetesDownload,
            MachineStep::Kubernetes
        ]
    );
    let _ = block_on(result.recv());
    let op = end(&m, &id);
    assert_eq!(op.kind, OperationKind::Edit);
    // another change (not Kubernetes) says no purpose
    let mut other = config;
    other.cpus += 1;
    let (id, result) = block_on(machines.begin(MachineAction::Edit { config: other })).unwrap();
    let _ = block_on(result.recv());
    assert_eq!(end(&m, &id).purpose, None);
}

#[test]
fn case_colima_08_caller_gone_operation_goes_on() {
    let (go, gate) = async_channel::bounded::<()>(1);
    let control = Arc::new(Scripted {
        lines: START_LINES.to_vec(),
        result: Mutex::new(Some(Ok(()))),
        gate: Some(gate),
    });
    let (machines, m, _dir) = remote("all-stopped", Some(control));
    let (id, result) = block_on(machines.begin(MachineAction::Start {
        target: default_machine(),
    }))
    .unwrap();
    // the caller (the session) goes away while the operation waits in its second line
    drop(result);
    wait_for("the first line", || {
        (!m.get(&id)?.progress.is_empty()).then_some(())
    });
    assert_eq!(m.get(&id).unwrap().state, OperationState::Running);
    go.send_blocking(()).unwrap();
    let op = end(&m, &id);
    assert_eq!(op.state, OperationState::Succeeded);
    assert_eq!(op.progress.last().map(String::as_str), Some("done"));
    assert!(m.wait_idle(Duration::from_secs(2)));
}

#[test]
fn case_colima_09_unknown_machine() {
    let (machines, m, _dir) = remote("all-stopped", None);
    let error = block_on(machines.begin(MachineAction::Start {
        target: TargetId::colima("ghost"),
    }))
    .err()
    .unwrap();
    assert_eq!(error.code, ErrorCode::TargetNotFound);
    assert!(m.current().is_empty(), "no operation was started");
    // no Colima on the host: the host says so in words
    let host = OpsHost::new(m.clone());
    let error = block_on(host.start(OpRequest::Machine {
        action: MachineAction::Start {
            target: default_machine(),
        },
    }))
    .unwrap_err();
    assert_eq!(error.code, ErrorCode::ColimaNotInstalled);
}

#[test]
fn case_colima_10_start_seen_through_the_agent() {
    let (go, gate) = async_channel::bounded::<()>(1);
    let control = Arc::new(Scripted {
        lines: START_LINES.to_vec(),
        result: Mutex::new(Some(Ok(()))),
        gate: Some(gate),
    });
    let dir = tempfile::tempdir().unwrap();
    let first = manager(dir.path());
    let clients = World::load("all-stopped").unwrap().clients();
    let machines = Arc::new(
        RemoteMachines::new(clients.machines.clone(), first.clone()).with_control(control),
    );
    let host = OpsHost::new(first.clone()).with_machines(machines);
    let id = block_on(host.start(OpRequest::Machine {
        action: MachineAction::Start {
            target: default_machine(),
        },
    }))
    .unwrap();
    // the app is on another session (another process of the host): it sees the steps and Colima's line
    let second = manager(dir.path());
    let client = session(services_with(&second));
    let op = wait_for("the first line by the agent", || {
        let op = block_on(client.operations()).ok()?.into_iter().next()?;
        (!op.progress.is_empty()).then_some(op)
    });
    assert_eq!(op.id, id);
    assert_eq!(op.progress, ["starting colima [profile=default]"]);
    assert_eq!(op.steps[0].step, MachineStep::Vm);
    go.send_blocking(()).unwrap();
    let op = wait_for("the result by the agent", || {
        let op = block_on(client.operations()).ok()?.into_iter().next()?;
        op.state.is_finished().then_some(op)
    });
    assert_eq!(op.state, OperationState::Succeeded);
    assert!(op.steps.iter().all(|s| s.status == StepStatus::Done));
}
