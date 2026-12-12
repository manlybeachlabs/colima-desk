// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! `fake-colima` and `fake-ssh`, the Rust fake tools of the live backend, run as programs in a private folder: the command lines, the
//! machines of the world, the log lines, the Docker contexts, and the daemon each running machine has. Fake data only: `COLIMA_HOME`,
//! `DOCKER_CONFIG` and `KUBECONFIG` are folders of the test, never the person's.

use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

static N: AtomicUsize = AtomicUsize::new(0);

struct Home(PathBuf);

impl Home {
    fn new() -> Home {
        let n = N.fetch_add(1, Ordering::SeqCst);
        let path = PathBuf::from(format!("/tmp/dkt-fkc-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Home(path)
    }

    fn colima(&self, world: &str, args: &[&str]) -> Output {
        self.colima_env(world, args, &[])
    }

    fn colima_env(&self, world: &str, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut c = Command::new(env!("CARGO_BIN_EXE_fake-colima"));
        c.args(args)
            .env_clear()
            .env("PATH", "/usr/bin:/bin")
            .env("HOME", &self.0)
            .env("COLIMA_HOME", self.0.join("colima"))
            .env("DOCKER_CONFIG", self.0.join("docker"))
            .env("KUBECONFIG", self.0.join("kube/config"))
            .env("FAKE_COLIMA_SCENARIO", world)
            .env("FAKE_DOCKERD_PATH", env!("CARGO_BIN_EXE_fake-dockerd"))
            .stdin(Stdio::null());
        for (k, v) in env {
            c.env(k, v);
        }
        c.output().unwrap()
    }

    fn socket(&self, profile: &str) -> PathBuf {
        self.0.join("colima").join(profile).join("docker.sock")
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        // The daemons leave by themselves when their socket is gone; stop them now.
        if let Ok(profiles) = std::fs::read_dir(self.0.join("colima")) {
            for p in profiles.flatten() {
                if let Ok(pid) = std::fs::read_to_string(p.path().join("dockerd.pid")) {
                    let _ = Command::new("kill")
                        .args(["-TERM", pid.trim()])
                        .stderr(Stdio::null())
                        .status();
                }
            }
        }
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).to_string()
}

fn list_json(home: &Home, world: &str) -> Vec<serde_json::Value> {
    let out = home.colima(world, &["list", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    text(&out.stdout)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn get(path: &Path, request: &str) -> String {
    let mut s = UnixStream::connect(path).unwrap();
    s.write_all(
        format!("GET {request} HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n\r\n").as_bytes(),
    )
    .unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

#[test]
fn case_fkc_01_list_json_has_the_machines_of_the_world_in_colimas_shape() {
    let home = Home::new();
    let machines = list_json(&home, "busy-20");
    let names: Vec<&str> = machines
        .iter()
        .map(|m| m["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["default", "work"]);
    assert_eq!(machines[0]["status"], "Running");
    assert_eq!(machines[1]["status"], "Stopped");
    assert_eq!(machines[0]["cpus"], 4);
    assert_eq!(machines[0]["runtime"], "docker");
    assert!(
        machines[0].get("address").is_some(),
        "a running machine with a network address lists it"
    );
    assert!(machines[1].get("address").is_none());
}

#[test]
fn case_fkc_02_a_running_machine_has_its_docker_daemon_and_context() {
    let home = Home::new();
    list_json(&home, "busy-20");
    // `colima list` brings the daemon of a machine the world runs up, with the socket where `colima status` says it is.
    assert!(
        home.socket("default").exists(),
        "no docker.sock of the running machine"
    );
    let status = home.colima("busy-20", &["status", "--json"]);
    let status: serde_json::Value = serde_json::from_str(&text(&status.stdout)).unwrap();
    assert_eq!(
        status["docker_socket"],
        format!("unix://{}", home.socket("default").display())
    );
    let ping = get(&home.socket("default"), "/_ping");
    assert!(ping.contains("200 OK") && ping.ends_with("OK"), "{ping}");
    let version = get(&home.socket("default"), "/version");
    assert!(version.contains("\"ApiVersion\""), "{version}");
}

#[test]
fn case_fkc_03_stop_then_start_changes_the_list_and_the_socket() {
    let home = Home::new();
    list_json(&home, "busy-20");
    let stop = home.colima("busy-20", &["stop"]);
    assert!(stop.status.success(), "{}", text(&stop.stderr));
    assert!(
        text(&stop.stderr).contains("msg=\"stopping colima\""),
        "{}",
        text(&stop.stderr)
    );
    assert_eq!(list_json(&home, "busy-20")[0]["status"], "Stopped");
    assert!(!home.socket("default").exists());
    let start = home.colima("busy-20", &["start"]);
    assert!(start.status.success(), "{}", text(&start.stderr));
    assert_eq!(list_json(&home, "busy-20")[0]["status"], "Running");
    assert!(home.socket("default").exists());
    // The Docker context of the machine is written on start (and made current), as Colima does.
    let config = std::fs::read_to_string(home.0.join("docker/config.json")).unwrap();
    assert!(
        config.contains("\"currentContext\": \"colima\""),
        "{config}"
    );
}

#[test]
fn case_fkc_04_a_new_profile_is_created_with_its_flags_and_its_log_lines() {
    let home = Home::new();
    let out = home.colima(
        "empty",
        &[
            "start",
            "--profile",
            "dev",
            "--cpus",
            "3",
            "--memory",
            "6",
            "--runtime",
            "docker",
        ],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let log = text(&out.stderr);
    for line in [
        "msg=\"starting colima [profile=dev]\"",
        "msg=\"creating and starting ...\" context=vm",
        "msg=done",
    ] {
        assert!(log.contains(line), "{line} is not in\n{log}");
    }
    let machines = list_json(&home, "empty");
    assert_eq!(
        (machines[0]["name"].as_str(), machines[0]["cpus"].as_u64()),
        (Some("dev"), Some(3))
    );
    assert_eq!(machines[0]["memory"].as_i64(), Some(6 * 1024 * 1024 * 1024));
    let yaml = std::fs::read_to_string(home.0.join("colima/dev/colima.yaml")).unwrap();
    assert!(
        yaml.contains("cpu: 3") && yaml.contains("memory: 6"),
        "{yaml}"
    );
}

#[test]
fn case_fkc_05_an_unknown_flag_or_command_is_refused_as_colima_does() {
    let home = Home::new();
    let flag = home.colima("empty", &["start", "--nope"]);
    assert_eq!(flag.status.code(), Some(1));
    assert!(
        text(&flag.stderr).contains("unknown flag: --nope"),
        "{}",
        text(&flag.stderr)
    );
    let command = home.colima("empty", &["bogus"]);
    assert_eq!(command.status.code(), Some(1));
    assert!(text(&command.stderr).contains("unknown command \"bogus\""));
}

#[test]
fn case_fkc_06_the_error_world_fails_every_command_but_version() {
    let home = Home::new();
    let list = home.colima("error", &["list"]);
    assert_eq!(list.status.code(), Some(1));
    assert!(
        text(&list.stderr).contains("scenario error"),
        "{}",
        text(&list.stderr)
    );
    assert!(home.colima("error", &["version"]).status.success());
}

#[test]
fn case_fkc_07_it_refuses_to_run_without_a_private_home() {
    let out = Command::new(env!("CARGO_BIN_EXE_fake-colima"))
        .arg("list")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("COLIMA_HOME is not set"),
        "{}",
        text(&out.stderr)
    );
}

#[test]
fn case_fkc_08_a_scripted_failure_leaves_what_colima_leaves() {
    let home = Home::new();
    let out = home.colima_env(
        "empty",
        &["start", "--profile", "half"],
        &[
            ("FAKE_COLIMA_FAIL", "start:disk is full"),
            ("FAKE_COLIMA_FAIL_STEP", "vm"),
        ],
    );
    assert_eq!(out.status.code(), Some(1));
    assert!(
        text(&out.stderr).contains("disk is full"),
        "{}",
        text(&out.stderr)
    );
    // A machine that `list` shows Stopped: a retry meets an existing profile.
    let machines = list_json(&home, "empty");
    assert_eq!(
        (machines[0]["name"].as_str(), machines[0]["status"].as_str()),
        (Some("half"), Some("Stopped"))
    );
}

#[test]
fn case_fkc_09_colima_ssh_answers_the_usage_probe_and_delete_removes_the_profile() {
    let home = Home::new();
    list_json(&home, "busy-20");
    let nproc = home.colima("busy-20", &["ssh", "--", "nproc"]);
    assert_eq!(text(&nproc.stdout).trim(), "4");
    let missing = home.colima("busy-20", &["ssh", "--", "frobnicate"]);
    assert_eq!(missing.status.code(), Some(127));
    let delete = home.colima("busy-20", &["delete", "--profile", "work", "--force"]);
    assert!(delete.status.success(), "{}", text(&delete.stderr));
    let names: Vec<String> = list_json(&home, "busy-20")
        .iter()
        .map(|m| m["name"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(names, ["default"]);
}

fn fake_ssh(env: &[(&str, &str)], args: &[&str]) -> Output {
    let mut c = Command::new(env!("CARGO_BIN_EXE_fake-ssh"));
    c.args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .stdin(Stdio::null());
    for (k, v) in env {
        c.env(k, v);
    }
    c.output().unwrap()
}

#[test]
fn case_fkc_10_fake_ssh_fails_the_way_a_real_one_does_and_never_accepts_a_host_key() {
    let out = fake_ssh(&[("FAKE_SSH_MODE", "host-key-unknown")], &["box", "docker"]);
    assert_eq!(out.status.code(), Some(255));
    assert!(
        text(&out.stderr).contains("Host key verification failed."),
        "{}",
        text(&out.stderr)
    );
    let out = fake_ssh(&[("FAKE_SSH_MODE", "auth-failed")], &["box", "docker"]);
    assert!(text(&out.stderr).contains("Permission denied (publickey)."));
    let out = fake_ssh(
        &[],
        &["-o", "StrictHostKeyChecking=accept-new", "box", "docker"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("never accept a host key"));
    let out = fake_ssh(&[("FAKE_SSH_MODE", "nope")], &["box"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(fake_ssh(&[], &["-V"]).status.success());
}

#[test]
fn case_fkc_11_fake_ssh_pipes_the_docker_stream_to_a_fake_engine_and_answers_the_host_shell_itself()
{
    let home = Home::new();
    list_json(&home, "busy-20");
    let socket = home.socket("default");
    let socket = socket.to_str().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_fake-ssh"))
        .args([
            "-o",
            "BatchMode=yes",
            "dev@box",
            "docker",
            "system",
            "dial-stdio",
        ])
        .env_clear()
        .env("FAKE_SSH_SOCKET", socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"GET /_ping HTTP/1.1\r\nHost: docker\r\nConnection: close\r\n\r\n")
        .unwrap();
    let mut answer = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut answer)
        .unwrap();
    child.wait().unwrap();
    assert!(answer.contains("200 OK"), "{answer}");
    // The agent probe is a `sh -s` on the host: the fake host has no agent, and the Docker stream is not confused by it.
    let mut shell = Command::new(env!("CARGO_BIN_EXE_fake-ssh"))
        .args(["dev@box", "sh -s"])
        .env_clear()
        .env("FAKE_SSH_SOCKET", socket)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    shell
        .stdin
        .take()
        .unwrap()
        .write_all(b"echo \"system:$(uname -sm)\"\n")
        .unwrap();
    let mut probe = String::new();
    shell
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut probe)
        .unwrap();
    shell.wait().unwrap();
    assert!(probe.starts_with("system:Linux"), "{probe}");
    let deskd = fake_ssh(
        &[("FAKE_SSH_SOCKET", socket)],
        &["dev@box", "~/.local/bin/deskd serve"],
    );
    assert_eq!(deskd.status.code(), Some(127));
}

/// Owner round 4: FAKE_EXTRA_CONTEXTS gives the private DOCKER_CONFIG several Docker contexts, as a Mac with OrbStack, Kiri and ArcBox has; the
/// one marked `:running` has a fake engine answering, the others have a context and nothing on the socket.
#[test]
fn case_fkc_12_extra_contexts_are_written_and_the_running_one_answers() {
    let home = Home::new();
    let out = home.colima_env(
        "busy-20",
        &["list", "--json"],
        &[("FAKE_EXTRA_CONTEXTS", "kiri:running,arcbox,orbstack")],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let meta = home.0.join("docker/contexts/meta");
    let mut names: Vec<String> = std::fs::read_dir(&meta)
        .unwrap()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("meta.json")).ok())
        .filter_map(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter_map(|v| v["Name"].as_str().map(String::from))
        .collect();
    names.sort();
    assert!(
        ["arcbox", "kiri", "orbstack"]
            .iter()
            .all(|n| names.iter().any(|x| x == n)),
        "{names:?}"
    );
    let socket = |n: &str| home.0.join("extra").join(n).join("docker.sock");
    let version = get(&socket("kiri"), "/version");
    assert!(version.contains("\"ApiVersion\""), "{version}");
    assert!(!socket("arcbox").exists() && !socket("orbstack").exists());
    // Stop the extra engine with the others.
    if let Ok(pid) = std::fs::read_to_string(home.0.join("extra/kiri/dockerd.pid")) {
        let _ = Command::new("kill")
            .args(["-TERM", pid.trim()])
            .stderr(Stdio::null())
            .status();
    }
}

/// Owner round R05 (fr5): `colima` in FAKE_EXTRA_CONTEXTS is Colima's own context for the default machine: it points at the machine's
/// socket in COLIMA_HOME and starts nothing, so a computer with Colima, OrbStack, Kiri and ArcBox has the contexts the owner's Mac has.
#[test]
fn case_fkc_13_the_colima_context_points_at_the_machines_socket() {
    let home = Home::new();
    let out = home.colima_env(
        "busy-20",
        &["list", "--json"],
        &[("FAKE_EXTRA_CONTEXTS", "colima,colima-work,arcbox")],
    );
    assert!(out.status.success(), "{}", text(&out.stderr));
    let meta = home.0.join("docker/contexts/meta");
    let hosts: std::collections::BTreeMap<String, String> = std::fs::read_dir(&meta)
        .unwrap()
        .flatten()
        .filter_map(|e| std::fs::read_to_string(e.path().join("meta.json")).ok())
        .filter_map(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter_map(|v| {
            Some((
                v["Name"].as_str()?.to_string(),
                v["Endpoints"]["docker"]["Host"].as_str()?.to_string(),
            ))
        })
        .collect();
    let colima = home.0.join("colima");
    assert_eq!(
        hosts["colima-work"],
        format!("unix://{}/work/docker.sock", colima.display())
    );
    // The `colima` context may also be the one the machine's own start writes: either way it is on the machine's socket.
    assert_eq!(
        hosts["colima"],
        format!("unix://{}/default/docker.sock", colima.display())
    );
    assert!(hosts["arcbox"].contains("/extra/arcbox/docker.sock"));
    assert!(!home.0.join("extra/colima").exists());
}
