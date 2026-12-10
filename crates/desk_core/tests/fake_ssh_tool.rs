//! Cases CASE-SSHLAB-01 to 06 of `docs/test-cases-sshlab.md`: `tools/fake-ssh/fake-ssh` and `Scripts/real/ssh-lab.sh` through the real SSH transport.
//! The tool is wrapped by a tiny per-test script that sets `FAKE_SSH_MODE` (the process environment is never changed).

mod common;

use common::*;
use desk_core::docker::containers::{DockerContainers, StaticEngines};
use desk_core::docker::http::DockerEngine;
use desk_core::ssh::{SshEndpoint, SshTransport};
use desk_model::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

static N: AtomicUsize = AtomicUsize::new(0);

/// The tests write small scripts and run them: on Linux a script written while another test forks a process can fail with
/// "Text file busy" (the child holds the write handle until it execs). One test at a time avoids it.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn serial() -> std::sync::MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner())
}

fn repo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../")
        .join(path)
}

struct Dir(PathBuf);
impl Dir {
    fn new() -> Self {
        let n = N.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!("/tmp/dsl-{}-{n}", std::process::id()));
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

/// A script that runs fake-ssh with the given environment lines (`FAKE_SSH_MODE=...`).
fn wrapper(dir: &Dir, env: &[(&str, String)]) -> PathBuf {
    let path = dir.file("ssh");
    let mut text = String::from("#!/bin/bash\n");
    for (k, v) in env {
        text.push_str(&format!("export {k}='{v}'\n"));
    }
    text.push_str(&format!(
        "export FAKE_SSH_LOG='{}'\nexec '{}' \"$@\"\n",
        dir.file("args.log").display(),
        repo("tools/fake-ssh/fake-ssh").display()
    ));
    std::fs::write(&path, text).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn client(dir: &Dir, program: PathBuf) -> DockerContainers {
    let transport = SshTransport::new(SshEndpoint::parse("dev@box:2222").unwrap())
        .with_program(program)
        .with_control_dir(dir.file("cm"));
    let engine = Arc::new(DockerEngine::new(Arc::new(transport)));
    DockerContainers::new(Arc::new(
        StaticEngines::new().with(TargetId::new("docker/ssh"), engine),
    ))
}

fn list(docker: &DockerContainers) -> DeskResult<Vec<Container>> {
    run(Containers::list(docker, &TargetId::new("docker/ssh")))
}

#[test]
fn case_sshlab_01_ok_pipes_to_the_engine() {
    let _one = serial();
    let dir = Dir::new();
    let engine = scripted(|r, s| {
        use std::io::Write;
        let reply = if r.path().starts_with("/containers/json") {
            json(200, &golden("containers.json"))
        } else {
            json(404, r#"{"message":"No such container"}"#)
        };
        s.write_all(&reply).ok();
    });
    let ssh = wrapper(
        &dir,
        &[("FAKE_SSH_SOCKET", engine.path.to_str().unwrap().to_string())],
    );
    let all = list(&client(&dir, ssh)).unwrap();
    assert_eq!(all[0].name, "shop-web-1");
    assert_eq!(engine.calls(), ["GET /containers/json?all=1"]);
}

#[test]
fn case_sshlab_02_host_key_unknown_is_a_plain_error() {
    let _one = serial();
    let dir = Dir::new();
    let ssh = wrapper(&dir, &[("FAKE_SSH_MODE", "host-key-unknown".into())]);
    let error = list(&client(&dir, ssh)).unwrap_err();
    assert_eq!(error.code, ErrorCode::HostKeyUnknown, "{error:?}");
    assert!(
        error.recovery.unwrap().contains("ssh -p 2222 dev@box"),
        "recovery names the command"
    );
}

#[test]
fn case_sshlab_03_auth_failed_is_a_plain_error() {
    let _one = serial();
    let dir = Dir::new();
    let ssh = wrapper(&dir, &[("FAKE_SSH_MODE", "auth-failed".into())]);
    let error = list(&client(&dir, ssh)).unwrap_err();
    assert_eq!(error.code, ErrorCode::AuthFailed, "{error:?}");
}

fn fake_ssh(env: &[(&str, &str)], args: &[&str]) -> (i32, String) {
    let mut command = Command::new(repo("tools/fake-ssh/fake-ssh"));
    command.args(args).env_remove("FAKE_SSH_MODE");
    for (k, v) in env {
        command.env(k, v);
    }
    let out = command.output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn case_sshlab_04_refuses_to_accept_host_keys() {
    let _one = serial();
    for mode in ["ok", "host-key-unknown", "auth-failed"] {
        for option in [
            "StrictHostKeyChecking=no",
            "StrictHostKeyChecking=accept-new",
        ] {
            let (code, err) = fake_ssh(
                &[("FAKE_SSH_MODE", mode)],
                &["-o", option, "box", "docker", "system", "dial-stdio"],
            );
            assert_eq!(code, 2, "{mode} {option}");
            assert!(err.contains("never accept a host key"), "{err}");
        }
    }
}

#[test]
fn case_sshlab_05_golden_names_and_unknown_modes() {
    let _one = serial();
    let (code, err) = fake_ssh(&[("FAKE_SSH_MODE", "refused")], &["box", "docker"]);
    assert_eq!(code, 255);
    assert!(err.contains("Connection refused"), "{err}");
    let (code, err) = fake_ssh(
        &[("FAKE_SSH_MODE", "docker-daemon-down")],
        &["box", "docker"],
    );
    assert_eq!(code, 1);
    assert!(err.contains("Is the docker daemon running"), "{err}");
    let (code, err) = fake_ssh(&[("FAKE_SSH_MODE", "nope")], &["box"]);
    assert_eq!(code, 2);
    assert!(err.contains("unknown FAKE_SSH_MODE"), "{err}");
    let (code, err) = fake_ssh(&[("FAKE_SSH_MODE", "../x")], &["box"]);
    assert_eq!(code, 2, "{err}");
    let (code, _) = fake_ssh(&[], &["-V"]);
    assert_eq!(code, 0);
}

#[test]
fn case_sshlab_06_lab_dry_run_and_refusals() {
    let _one = serial();
    let script = repo("Scripts/real/ssh-lab.sh");
    // The lab refuses to run on a Mac unless forced; the test follows what `uname` says, so no cfg is needed.
    let uname = Command::new("uname").arg("-s").output().unwrap();
    let mac = String::from_utf8_lossy(&uname.stdout).trim() == "Darwin";
    let dir = Dir::new();
    let state = dir.file("state");
    let lab = |args: &[&str], force: bool| {
        let mut c = Command::new("bash");
        c.arg(&script)
            .args(args)
            .env("SSH_LAB_DIR", &state)
            .env("PATH", format!("{}:/usr/bin:/bin", dir.0.display()));
        if force {
            c.env("SSH_LAB_FORCE", "1");
        }
        let out = c.output().unwrap();
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    // No `docker` is on that PATH: a dry run must not need one, and must not make it.
    let up = lab(&["--dry-run", "up"], mac);
    assert_eq!(up.0, 0, "{up:?}");
    assert!(up.1.contains("docker run"), "{}", up.1);
    assert!(up.1.contains("--privileged"), "{}", up.1);
    assert!(
        !up.1.contains("/.ssh"),
        "never the owner's ~/.ssh: {}",
        up.1
    );
    assert!(!state.join("id_ed25519").exists(), "a dry run makes no key");
    let down = lab(&["--dry-run", "down"], true);
    assert_eq!(down.0, 0, "{down:?}");
    assert!(down.1.contains("docker rm -f"), "{}", down.1);
    let unknown = lab(&["bogus"], true);
    assert_eq!(unknown.0, 2, "{unknown:?}");
    let unsafe_dir = Command::new("bash")
        .arg(&script)
        .args(["--dry-run", "up"])
        .env("SSH_LAB_DIR", "/home/someone/.ssh")
        .env("SSH_LAB_FORCE", "1")
        .output()
        .unwrap();
    assert_eq!(unsafe_dir.status.code(), Some(2));
    if mac {
        let refused = lab(&["--dry-run", "up"], false);
        assert_eq!(refused.0, 2, "{refused:?}");
        assert!(refused.2.contains("SSH_LAB_FORCE"), "{}", refused.2);
    }
}
