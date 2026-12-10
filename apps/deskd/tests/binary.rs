//! Cases CASE-AGENT-16 and 17 of `docs/test-cases-agent.md`: the real `deskd` binary over its stdin and stdout pipes, against the Swift
//! package's `fake-dockerd` (fake data only; the owner's Docker is never touched).
//!
//! The fake is `FAKE_DOCKERD`, else `<repo>/.build/debug/fake-dockerd` (`swift build --product fake-dockerd`). When it is not built the
//! test says so and passes without checking; `DESK_REQUIRE_FAKE_DOCKERD=1` turns that into a failure.

use desk_core::docker::containers::{DockerContainers, StaticEngines};
use desk_core::docker::http::DockerEngine;
use desk_core::docker::transport::UnixTransport;
use desk_model::*;
use desk_proto::*;
use futures_lite::future::{block_on, or};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

fn deskd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_deskd"))
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = PathBuf::from(format!("/tmp/deskd-test-{}-{label}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

struct Fake {
    child: Child,
    socket: PathBuf,
}

impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(&self.socket);
    }
}

fn fake_dockerd_binary() -> Option<PathBuf> {
    if let Ok(path) = std::env::var("FAKE_DOCKERD") {
        return Some(PathBuf::from(path));
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.build/debug/fake-dockerd");
    path.exists().then_some(path)
}

fn start_fake_dockerd(scenario: &str, home: &Path) -> Option<Fake> {
    let Some(binary) = fake_dockerd_binary() else {
        assert!(
            std::env::var("DESK_REQUIRE_FAKE_DOCKERD").is_err(),
            "fake-dockerd is not built (swift build --product fake-dockerd)"
        );
        eprintln!("SKIPPED: fake-dockerd is not built (swift build --product fake-dockerd)");
        return None;
    };
    let socket = PathBuf::from(format!("/tmp/deskd-fake-{}.sock", std::process::id()));
    let _ = std::fs::remove_file(&socket);
    let child = Command::new(binary)
        .args(["--socket", socket.to_str().unwrap(), "--scenario", scenario])
        .env("FAKE_DOCKER_TICK", "0.1")
        .env("HOME", home)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start fake-dockerd");
    let fake = Fake { child, socket };
    for _ in 0..200 {
        if std::os::unix::net::UnixStream::connect(&fake.socket).is_ok() {
            return Some(fake);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    panic!("fake-dockerd never listened");
}

fn peer() -> PeerInfo {
    PeerInfo {
        name: "test".into(),
        version: "0".into(),
    }
}

/// Waits (at most 15 seconds) for a future.
fn wait<T>(future: impl std::future::Future<Output = T>) -> T {
    block_on(or(async { Some(future.await) }, async {
        let (tx, rx) = async_channel::bounded::<()>(1);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_secs(15));
            let _ = tx.try_send(());
        });
        let _ = rx.recv().await;
        None
    }))
    .expect("timed out")
}

#[test]
fn case_agent_16_deskd_binary_fake_dockerd() {
    let home = temp_dir("home16");
    let Some(fake) = start_fake_dockerd("busy-20", &home) else {
        return;
    };
    let mut child = deskd()
        .args(["serve", "--stdio"])
        .env_clear()
        .env("HOME", &home)
        .env("DOCKER_HOST", format!("unix://{}", fake.socket.display()))
        .env("DOCKER_CONFIG", home.join("docker"))
        .env("KUBECONFIG", home.join("kubeconfig"))
        .env("COLIMA_HOME", home.join("colima"))
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("start deskd");
    let client = Client::start(child.stdout.take().unwrap(), child.stdin.take().unwrap());

    // hello
    let hello = wait(client.hello(peer())).unwrap();
    assert_eq!((hello.version, hello.agent.name.as_str()), (1, "deskd"));
    for wanted in ["snapshot", "docker", "events", "logs", "exec"] {
        assert!(
            hello.capabilities.iter().any(|c| c == wanted),
            "{wanted} in {:?}",
            hello.capabilities
        );
    }
    assert!(!hello.host.name.is_empty());

    // snapshot: the containers of the fake; the parts whose adapters have not landed say so
    let snapshot = wait(client.snapshot(SnapshotParams::default())).unwrap();
    let docker = snapshot.docker.expect("docker section");
    let containers = docker.containers.expect("containers");
    assert_eq!(containers.len(), 20);
    for (key, part) in [
        ("docker.images", docker.images.is_some()),
        ("docker.volumes", docker.volumes.is_some()),
        ("docker.networks", docker.networks.is_some()),
    ] {
        assert!(
            part || snapshot.errors[key].code == ErrorCode::NotBuiltYet,
            "{key}: {:?}",
            snapshot.errors.get(key)
        );
    }
    let running = containers
        .iter()
        .find(|c| c.state == ContainerState::Running)
        .expect("a running container")
        .clone();

    // an event: stop the container through a second client of the same fake
    let events = wait(client.events()).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    let other = DockerContainers::new(Arc::new(StaticEngines::new().with(
        TargetId::new("docker/other"),
        Arc::new(DockerEngine::new(Arc::new(UnixTransport::new(
            &fake.socket,
        )))),
    )));
    wait(Containers::act(
        &other,
        &TargetId::new("docker/other"),
        &running.id,
        ContainerAction::Stop,
    ))
    .unwrap();
    let mut stopped = false;
    while !stopped {
        match wait(events.items.recv())
            .expect("the events channel stays open")
            .expect("an event")
        {
            AgentEvent::Docker(event) => {
                stopped = event.kind == "container"
                    && event.action == "stop"
                    && running.id.starts_with(&event.id[..event.id.len().min(12)])
            }
            AgentEvent::Operations(_) => {}
        }
    }

    // a log stream that ends, and one that follows while a terminal runs on the same session
    let source = Source::Container {
        id: running.id.clone(),
    };
    let finite = LogOptions {
        tail: Some(3),
        follow: false,
        since: None,
        timestamps: true,
    };
    let lines = wait(client.logs(source.clone(), finite, false)).unwrap();
    let mut count = 0;
    while let Ok(line) = wait(lines.items.recv()) {
        assert!(!line.unwrap().text.is_empty());
        count += 1;
    }
    assert!((1..=3).contains(&count), "{count} lines");
    let missing = wait(client.logs(
        Source::Container {
            id: "nosuchcontainer".into(),
        },
        LogOptions::default(),
        false,
    ))
    .err()
    .unwrap();
    assert_eq!(missing.code, ErrorCode::ContainerNotFound);

    let live = other_running(&containers, &running.id);
    let follow = wait(client.logs(
        Source::Container { id: live.clone() },
        LogOptions {
            tail: Some(1),
            ..LogOptions::default()
        },
        false,
    ))
    .unwrap();
    let terminal = wait(client.exec(
        Source::Container { id: live },
        vec!["sh".into()],
        TerminalSize {
            columns: 100,
            rows: 30,
        },
    ))
    .unwrap();
    wait(terminal.resize(TerminalSize {
        columns: 120,
        rows: 40,
    }))
    .unwrap();
    wait(terminal.write(b"echo hello-from-the-fake\n")).unwrap();
    let output = terminal.output();
    let mut seen = String::new();
    while !seen.contains("hello-from-the-fake") {
        seen.push_str(&String::from_utf8_lossy(
            &wait(output.recv()).expect("the terminal stays open"),
        ));
    }
    assert!(
        wait(follow.items.recv()).is_ok(),
        "the log follows on its own channel"
    );
    wait(terminal.write(b"exit\n")).unwrap();
    while wait(output.recv()).is_ok() {}
    assert_eq!(wait(terminal.exit_code()), Some(0));
    let missing = wait(client.exec(
        Source::Container {
            id: "nosuchcontainer".into(),
        },
        vec!["sh".into()],
        TerminalSize::default(),
    ))
    .err()
    .unwrap();
    assert_eq!(missing.code, ErrorCode::ContainerNotFound);

    // the link ends: deskd stops and exits 0
    drop((follow, events, lines, terminal));
    drop(client);
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().unwrap() {
            break status;
        }
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "deskd did not exit when its input closed"
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(status.success(), "{status}");
}

/// Another running container than `not` (the first was stopped by the test).
fn other_running(containers: &[Container], not: &str) -> String {
    containers
        .iter()
        .find(|c| c.state == ContainerState::Running && c.id != not)
        .expect("a second running container")
        .id
        .clone()
}

#[test]
fn case_agent_17_deskd_cli() {
    let version = deskd().arg("--version").output().unwrap();
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8_lossy(&version.stdout),
        format!("deskd {} protocol 1\n", deskd::VERSION)
    );
    for args in [vec![], vec!["frobnicate"], vec!["serve"]] {
        let out = deskd().args(&args).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{args:?}");
        assert!(
            out.stdout.is_empty(),
            "stdout carries nothing but frames or version text"
        );
        assert!(String::from_utf8_lossy(&out.stderr).contains("usage: deskd serve --stdio"));
    }
    // stdin closed at once: a clean end
    let home = temp_dir("home17");
    let out = deskd()
        .args(["serve", "--stdio"])
        .env_clear()
        .env("HOME", &home)
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.status);
}
