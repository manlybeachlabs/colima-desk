//! Cases CASE-FAKE-* of `docs/test-cases-engine-docker.md`: the Containers, Logs and Exec clients against the Swift package's
//! `fake-dockerd` (fake data only; the owner's Docker is never touched).
//!
//! The binary is `FAKE_DOCKERD`, else `<repo>/.build/debug/fake-dockerd` (`swift build --product fake-dockerd`). When it is not built the
//! tests say so and pass without checking; set `DESK_REQUIRE_FAKE_DOCKERD=1` (the gate does) to make that a failure.

mod common;

use common::*;
use desk_core::docker::containers::*;
use desk_core::docker::http::DockerEngine;
use desk_core::docker::transport::{with_timeout, UnixTransport};
use desk_model::*;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::Duration;

struct Fake {
    child: Child,
    path: PathBuf,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.path);
    }
}

fn binary() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("FAKE_DOCKERD") {
        return Some(PathBuf::from(path));
    }
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.build/debug/fake-dockerd");
    path.exists().then_some(path)
}

fn start(scenario: &str) -> Option<Fake> {
    let Some(binary) = binary() else {
        assert!(
            std::env::var("DESK_REQUIRE_FAKE_DOCKERD").is_err(),
            "fake-dockerd is not built (swift build --product fake-dockerd)"
        );
        eprintln!("SKIPPED: fake-dockerd is not built (swift build --product fake-dockerd)");
        return None;
    };
    let path = socket_path("fake");
    let _ = std::fs::remove_file(&path);
    let child = Command::new(binary)
        .args(["--socket", path.to_str().unwrap(), "--scenario", scenario])
        .env("FAKE_DOCKER_TICK", "0.1")
        .env("HOME", std::env::temp_dir())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start fake-dockerd");
    let fake = Fake { child, path };
    eventually("fake-dockerd listens", || {
        std::os::unix::net::UnixStream::connect(&fake.path).is_ok()
    });
    Some(fake)
}

fn client(fake: &Fake) -> DockerContainers {
    let engine = Arc::new(DockerEngine::new(Arc::new(UnixTransport::new(&fake.path))));
    DockerContainers::new(Arc::new(
        StaticEngines::new().with(TargetId::new("docker/fake"), engine),
    ))
}

fn target() -> TargetId {
    TargetId::new("docker/fake")
}

fn next<T: Send>(rx: &EventStream<T>) -> Option<DeskResult<T>> {
    run(async { with_timeout(Duration::from_secs(10), rx.recv()).await })
        .expect("timed out waiting for the stream")
        .ok()
}

#[test]
fn case_fake_01_busy_20_containers() {
    let Some(fake) = start("busy-20") else { return };
    let docker = client(&fake);
    let all = run(Containers::list(&docker, &target())).unwrap();
    assert_eq!(all.len(), 20);
    let (projects, loose) = ComposeProject::group(&all);
    assert_eq!(
        projects.len(),
        3,
        "{:?}",
        projects.iter().map(|p| &p.name).collect::<Vec<_>>()
    );
    assert_eq!(loose.len(), 6);
    assert!(all
        .iter()
        .all(|c| !c.name.starts_with('/') && !c.id.is_empty() && !c.image.is_empty()));

    // Inspect, stop, start, remove on a loose running container.
    let web = loose
        .iter()
        .find(|c| c.state == ContainerState::Running)
        .expect("a running loose container");
    let details = run(Containers::inspect(&docker, &target(), &web.id)).unwrap();
    assert_eq!(details.container.id, web.id);
    run(Containers::act(
        &docker,
        &target(),
        &web.id,
        ContainerAction::Stop,
    ))
    .unwrap();
    assert_eq!(
        run(Containers::inspect(&docker, &target(), &web.id))
            .unwrap()
            .container
            .state,
        ContainerState::Exited
    );
    run(Containers::act(
        &docker,
        &target(),
        &web.id,
        ContainerAction::Start,
    ))
    .unwrap();
    assert_eq!(
        run(Containers::inspect(&docker, &target(), &web.id))
            .unwrap()
            .container
            .state,
        ContainerState::Running
    );
    let busy = run(Containers::remove(&docker, &target(), &web.id, false))
        .err()
        .unwrap();
    assert_eq!(busy.code, ErrorCode::InUse);
    run(Containers::remove(&docker, &target(), &web.id, true)).unwrap();
    let gone = run(Containers::inspect(&docker, &target(), &web.id))
        .err()
        .unwrap();
    assert_eq!(gone.code, ErrorCode::ContainerNotFound);
    assert_eq!(run(Containers::list(&docker, &target())).unwrap().len(), 19);

    // A Compose project: stop every member, then start them again.
    let project = &projects[0];
    let stopped = run(Containers::project_action(
        &docker,
        &target(),
        &project.name,
        ContainerAction::Stop,
    ))
    .unwrap();
    assert_eq!(stopped.len(), project.containers.len());
    assert!(
        stopped.iter().all(|m| m.outcome != MemberOutcome::Failed),
        "{stopped:?}"
    );
    let started = run(Containers::project_action(
        &docker,
        &target(),
        &project.name,
        ContainerAction::Start,
    ))
    .unwrap();
    assert!(
        started.iter().all(|m| m.outcome == MemberOutcome::Done),
        "{started:?}"
    );
    let again = run(Containers::list(&docker, &target())).unwrap();
    assert!(again
        .iter()
        .filter(|c| c.compose_project.as_deref() == Some(project.name.as_str()))
        .all(|c| c.state == ContainerState::Running));
    let nothing = run(Containers::project_action(
        &docker,
        &target(),
        "no-such-project",
        ContainerAction::Start,
    ))
    .err()
    .unwrap();
    assert_eq!(nothing.code, ErrorCode::ContainerNotFound);
}

#[test]
fn case_fake_02_busy_20_logs_and_events() {
    let Some(fake) = start("busy-20") else { return };
    let docker = client(&fake);
    let all = run(Containers::list(&docker, &target())).unwrap();
    let running = all
        .iter()
        .find(|c| c.state == ContainerState::Running)
        .unwrap()
        .clone();

    let options = LogOptions {
        tail: Some(3),
        follow: false,
        since: None,
        timestamps: true,
    };
    let rx = run(Logs::container(&docker, &target(), &running.id, options)).unwrap();
    let mut lines = Vec::new();
    while let Some(item) = next(&rx) {
        lines.push(item.unwrap());
    }
    assert!(!lines.is_empty() && lines.len() <= 3, "{lines:?}");
    assert!(lines.iter().all(|l| l.time.is_some() && !l.text.is_empty()));

    let missing = run(Logs::container(
        &docker,
        &target(),
        "nosuchcontainer",
        LogOptions::default(),
    ))
    .err()
    .unwrap();
    assert_eq!(missing.code, ErrorCode::ContainerNotFound);

    // An action makes an event; dropping the receiver ends the stream.
    let events = run(Containers::events(&docker, &target())).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    run(Containers::act(
        &docker,
        &target(),
        &running.id,
        ContainerAction::Stop,
    ))
    .unwrap();
    let mut seen = Vec::new();
    while let Some(Ok(event)) = next(&events) {
        let done = event.kind == "container" && event.action == "stop";
        seen.push(event);
        if done {
            break;
        }
    }
    assert!(
        seen.iter().any(|e| e.kind == "container"
            && e.action == "stop"
            && running.id.starts_with(&e.id[..e.id.len().min(12)])),
        "{seen:?}"
    );
    drop(events);
}

#[test]
fn case_fake_03_busy_20_exec() {
    let Some(fake) = start("busy-20") else { return };
    let docker = client(&fake);
    let all = run(Containers::list(&docker, &target())).unwrap();
    let running = all
        .iter()
        .find(|c| c.state == ContainerState::Running)
        .unwrap()
        .clone();
    let session = run(Exec::container(
        &docker,
        &target(),
        &running.id,
        &["sh".to_string()],
        TerminalSize {
            columns: 100,
            rows: 30,
        },
    ))
    .unwrap();
    run(session.resize(TerminalSize {
        columns: 120,
        rows: 40,
    }))
    .unwrap();
    run(session.write(b"echo hello-from-the-fake\n")).unwrap();
    let output = session.output();
    let mut seen = String::new();
    while !seen.contains("hello-from-the-fake") {
        let bytes = run(async { with_timeout(Duration::from_secs(10), output.recv()).await })
            .expect("timed out waiting for the terminal output")
            .expect("terminal closed early");
        seen.push_str(&String::from_utf8_lossy(&bytes));
    }
    run(session.write(b"exit\n")).unwrap();
    while run(async { with_timeout(Duration::from_secs(10), output.recv()).await })
        .expect("timed out waiting for the end")
        .is_ok()
    {}
    assert_eq!(run(session.exit_code()), Some(0));
    run(session.close());

    let missing = run(Exec::container(
        &docker,
        &target(),
        "nosuchcontainer",
        &["sh".to_string()],
        TerminalSize::default(),
    ))
    .err()
    .unwrap();
    assert_eq!(missing.code, ErrorCode::ContainerNotFound);
}

#[test]
fn case_fake_04_busy_20_create_with_pull() {
    let Some(fake) = start("busy-20") else { return };
    let docker = client(&fake);
    let mut spec = ContainerCreateSpec::new("alpine:3.99-new");
    spec.name = Some("made-by-the-test".into());
    spec.ports = vec![PortMapping {
        host_port: 18080,
        container_port: 80,
        proto: "tcp".into(),
    }];
    let rx = run(Containers::create(&docker, &target(), spec.clone())).unwrap();
    let mut steps = Vec::new();
    while let Some(step) = next(&rx) {
        steps.push(step.unwrap());
    }
    assert!(
        matches!(steps.first(), Some(ContainerCreateStep::Pulling(_))),
        "{steps:?}"
    );
    assert!(steps
        .iter()
        .any(|s| matches!(s, ContainerCreateStep::Creating)));
    let Some(ContainerCreateStep::Created { id }) = steps.last().cloned() else {
        panic!("{steps:?}")
    };
    let made = run(Containers::inspect(&docker, &target(), &id)).unwrap();
    assert_eq!(made.container.name, "made-by-the-test");
    assert_eq!(made.container.state, ContainerState::Created);

    // The same name again: in use.
    let rx = run(Containers::create(&docker, &target(), spec)).unwrap();
    let mut last = None;
    while let Some(step) = next(&rx) {
        last = Some(step);
    }
    assert_eq!(last.unwrap().err().unwrap().code, ErrorCode::InUse);
}

#[test]
fn case_fake_05_error_scenario() {
    let Some(fake) = start("error") else { return };
    let docker = client(&fake);
    let target = target();
    let all_fail = |error: DeskError| {
        assert_eq!(error.code, ErrorCode::CommandFailed, "{error}");
        assert!(error.message.contains("fake engine failure"), "{error}");
    };
    all_fail(run(Containers::list(&docker, &target)).err().unwrap());
    all_fail(
        run(Containers::inspect(&docker, &target, "abc"))
            .err()
            .unwrap(),
    );
    all_fail(
        run(Containers::act(
            &docker,
            &target,
            "abc",
            ContainerAction::Stop,
        ))
        .err()
        .unwrap(),
    );
    all_fail(
        run(Containers::remove(&docker, &target, "abc", true))
            .err()
            .unwrap(),
    );
    all_fail(
        run(Containers::project_action(
            &docker,
            &target,
            "p",
            ContainerAction::Start,
        ))
        .err()
        .unwrap(),
    );
    all_fail(run(Containers::events(&docker, &target)).err().unwrap());
    all_fail(
        run(Logs::container(
            &docker,
            &target,
            "abc",
            LogOptions::default(),
        ))
        .err()
        .unwrap(),
    );
    all_fail(
        run(Exec::container(
            &docker,
            &target,
            "abc",
            &["sh".to_string()],
            TerminalSize::default(),
        ))
        .err()
        .unwrap(),
    );
    let rx = run(Containers::create(
        &docker,
        &target,
        ContainerCreateSpec::new("nginx"),
    ))
    .unwrap();
    let mut last = None;
    while let Some(step) = next(&rx) {
        last = Some(step);
    }
    all_fail(last.unwrap().err().unwrap());
}
