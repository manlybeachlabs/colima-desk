//! Cases CASE-SSH-10 to 17 of `docs/test-cases-ssh.md`: the transport with a fake `ssh` script that pipes to an engine.
//! The script is generated per test and given to the transport by path (the process `PATH` is never changed).

mod common;

use common::*;
use desk_core::docker::containers::{DockerContainers, StaticEngines};
use desk_core::docker::http::DockerEngine;
use desk_core::docker::transport::{with_timeout, Transport};
use desk_core::ssh::{SshEndpoint, SshTransport};
use desk_model::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

static N: AtomicUsize = AtomicUsize::new(0);

fn ssh_golden(name: &str) -> (String, i32) {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/golden/ssh")
        .join(format!("{name}.txt"));
    let text = std::fs::read_to_string(&path).unwrap();
    let (body, last) = text.trim_end().rsplit_once('\n').unwrap();
    (
        body.to_string(),
        last.strip_prefix("exit ").unwrap().parse().unwrap(),
    )
}

/// A private temp directory (short: control sockets live in it).
struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let n = N.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!("/tmp/dsh-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Dir(path)
    }
    fn file(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A fake `ssh`: it logs its arguments (one per line) to `args.log`, then runs `body`.
fn fake_ssh(dir: &Dir, body: &str) -> PathBuf {
    let path = dir.file("ssh");
    let log = dir.file("args.log");
    std::fs::write(
        &path,
        format!(
            "#!/bin/bash\nfor a in \"$@\"; do echo \"$a\" >> '{}'; done\n{body}\n",
            log.display()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn bridge_to(socket: &Path) -> String {
    format!("exec nc -U '{}'", socket.display())
}

/// A fake ssh that prints a golden stderr text and exits with its code.
fn failing_ssh(dir: &Dir, golden_name: &str) -> PathBuf {
    let (text, code) = ssh_golden(golden_name);
    std::fs::write(dir.file("stderr.txt"), text + "\n").unwrap();
    fake_ssh(
        dir,
        &format!(
            "cat '{}' >&2\nexit {code}",
            dir.file("stderr.txt").display()
        ),
    )
}

fn client(transport: SshTransport) -> DockerContainers {
    let engine = Arc::new(DockerEngine::new(Arc::new(transport)));
    DockerContainers::new(Arc::new(
        StaticEngines::new().with(TargetId::new("docker/ssh"), engine),
    ))
}

fn target() -> TargetId {
    TargetId::new("docker/ssh")
}

fn transport(dir: &Dir, program: PathBuf) -> SshTransport {
    SshTransport::new(SshEndpoint::parse("dev@box:2222").unwrap())
        .with_program(program)
        .with_control_dir(dir.file("cm"))
}

fn args_log(dir: &Dir) -> Vec<String> {
    std::fs::read_to_string(dir.file("args.log"))
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

#[test]
fn case_ssh_10_containers_list_through_fake_ssh() {
    let dir = Dir::new();
    let engine = scripted(|r, s| {
        let reply = if r.path().starts_with("/containers/json") {
            json(200, &golden("containers.json"))
        } else {
            json(404, r#"{"message":"No such container"}"#)
        };
        use std::io::Write;
        s.write_all(&reply).ok();
    });
    let ssh = fake_ssh(&dir, &bridge_to(&engine.path));
    let docker = client(transport(&dir, ssh));
    let all = run(Containers::list(&docker, &target())).unwrap();
    assert_eq!(
        all.iter().map(|c| c.name.as_str()).collect::<Vec<_>>(),
        ["shop-web-1", "shop-db-1", "hello", "blog-app-1"]
    );
    assert_eq!(engine.calls(), ["GET /containers/json?all=1"]);
    let args = args_log(&dir);
    assert!(
        args.ends_with(&[
            "dev@box".into(),
            "docker".into(),
            "system".into(),
            "dial-stdio".into()
        ]),
        "{args:?}"
    );
    assert!(
        args.contains(&"BatchMode=yes".to_string())
            && args.contains(&"ControlMaster=auto".to_string())
    );
}

fn fake_dockerd() -> Option<PathBuf> {
    let path = std::env::var("FAKE_DOCKERD")
        .map(PathBuf::from)
        .unwrap_or_else(|_| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.build/debug/fake-dockerd")
        });
    if path.exists() {
        return Some(path);
    }
    assert!(
        std::env::var("DESK_REQUIRE_FAKE_DOCKERD").is_err(),
        "fake-dockerd is not built (swift build --product fake-dockerd)"
    );
    eprintln!("SKIPPED: fake-dockerd is not built (swift build --product fake-dockerd)");
    None
}

struct Fake(Child, PathBuf);
impl Drop for Fake {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_file(&self.1);
    }
}

#[test]
fn case_ssh_11_busy_20_through_fake_ssh() {
    let Some(binary) = fake_dockerd() else { return };
    let dir = Dir::new();
    let socket = dir.file("d.sock");
    let child = Command::new(binary)
        .args([
            "--socket",
            socket.to_str().unwrap(),
            "--scenario",
            "busy-20",
        ])
        .env("HOME", &dir.0)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start fake-dockerd");
    let _fake = Fake(child, socket.clone());
    eventually("fake-dockerd listens", || {
        std::os::unix::net::UnixStream::connect(&socket).is_ok()
    });
    let ssh = fake_ssh(&dir, &bridge_to(&socket));
    let docker = client(transport(&dir, ssh));
    let all = run(Containers::list(&docker, &target())).unwrap();
    assert_eq!(all.len(), 20);
    let (projects, _) = ComposeProject::group(&all);
    assert_eq!(projects.len(), 3);
}

#[test]
fn case_ssh_12_unknown_host_key_is_a_plain_error() {
    let dir = Dir::new();
    let docker = client(transport(&dir, failing_ssh(&dir, "unknown-hostkey")));
    let error = run(Containers::list(&docker, &target())).unwrap_err();
    assert_eq!(error.code, ErrorCode::HostKeyUnknown, "{error:?}");
    let recovery = error.recovery.unwrap();
    assert!(recovery.contains("ssh -p 2222 dev@box"), "{recovery}");
    assert!(!args_log(&dir)
        .iter()
        .any(|a| a.contains("StrictHostKeyChecking")));
}

#[test]
fn case_ssh_13_each_failure_maps_through_the_client() {
    for (name, code) in [
        ("auth-failed", ErrorCode::AuthFailed),
        ("refused", ErrorCode::HostUnreachable),
        ("resolve", ErrorCode::HostUnreachable),
        ("timeout", ErrorCode::Timeout),
        ("docker-missing-zsh", ErrorCode::DockerMissing),
        ("docker-missing-bash", ErrorCode::DockerMissing),
        ("docker-permission-denied", ErrorCode::PermissionDenied),
        ("docker-daemon-down", ErrorCode::DockerUnreachable),
        ("changed-key", ErrorCode::HostKeyUnknown),
        ("closed-by-host", ErrorCode::HostUnreachable),
    ] {
        let dir = Dir::new();
        let docker = client(transport(&dir, failing_ssh(&dir, name)));
        let error = run(Containers::list(&docker, &target())).unwrap_err();
        assert_eq!(error.code, code, "{name}: {error:?}");
    }
}

#[test]
fn case_ssh_14_missing_ssh_is_plain() {
    let dir = Dir::new();
    let t = transport(&dir, dir.file("no-such-ssh"));
    let error = run(t.connect()).err().expect("an error");
    assert_eq!(error.code, ErrorCode::CommandFailed);
    assert!(
        error.message.contains("ssh command is not installed"),
        "{}",
        error.message
    );
}

#[test]
fn case_ssh_15_close_ends_a_pending_receive() {
    let dir = Dir::new();
    let ssh = fake_ssh(&dir, "exec sleep 30");
    let stream = run(transport(&dir, ssh).connect()).unwrap();
    let closer = stream.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(200));
        closer.close();
    });
    let result =
        run(with_timeout(Duration::from_secs(5), stream.receive())).expect("receive ended");
    assert_eq!(result.unwrap(), None);
    stream.close(); // idempotent
}

#[test]
fn case_ssh_16_control_dir_is_created_private() {
    let dir = Dir::new();
    let ssh = fake_ssh(&dir, "exit 0");
    let t = transport(&dir, ssh);
    assert!(!dir.file("cm").exists());
    let stream = run(t.connect()).unwrap();
    let mode = std::fs::metadata(dir.file("cm"))
        .unwrap()
        .permissions()
        .mode()
        & 0o777;
    assert_eq!(mode, 0o700);
    assert_eq!(run(stream.receive()).unwrap(), None); // the script has run to its end
    assert!(args_log(&dir).contains(&format!("ControlPath={}/cm-%C", dir.file("cm").display())));
}

#[test]
fn case_ssh_17_clean_exit_is_end_of_stream() {
    let dir = Dir::new();
    let ssh = fake_ssh(&dir, "printf hello");
    let stream = run(transport(&dir, ssh).connect()).unwrap();
    assert_eq!(run(stream.receive()).unwrap().unwrap(), b"hello");
    assert_eq!(run(stream.receive()).unwrap(), None);
}
