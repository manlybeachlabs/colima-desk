//! Cases ECOL of `docs/test-cases-engine-colima.md`. The shell fake of `colima` is written into a temp home by [`Home::new`]; case ECOL-25
//! also runs the Swift `fake-colima` when it is built.

use super::*;
use std::future::Future;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::task::{Context, Poll, Wake, Waker};

pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
    struct Park(std::thread::Thread);
    impl Wake for Park {
        fn wake(self: Arc<Self>) {
            self.0.unpark();
        }
    }
    let mut future = Box::pin(future);
    let waker = Waker::from(Arc::new(Park(std::thread::current())));
    let mut cx = Context::from_waker(&waker);
    loop {
        if let Poll::Ready(v) = future.as_mut().poll(&mut cx) {
            return v;
        }
        std::thread::park_timeout(Duration::from_millis(50));
    }
}

fn golden(name: &str) -> &'static str {
    match name {
        "colima.yaml" => include_str!("golden/colima.yaml"),
        "list.ndjson" => include_str!("golden/list.ndjson"),
        "start-fail.stderr" => include_str!("golden/start-fail.stderr"),
        "start.stderr" => include_str!("golden/start.stderr"),
        "status-notrunning.stderr" => include_str!("golden/status-notrunning.stderr"),
        "status-running.json" => include_str!("golden/status-running.json"),
        "usage.txt" => include_str!("golden/usage.txt"),
        "version.txt" => include_str!("golden/version.txt"),
        "first-start-no-tty.txt" => include_str!("golden/first-start-no-tty.txt"),
        other => panic!("no golden file {other}"),
    }
}

/// A fake `colima` driven by files under `$COLIMA_HOME/fake/`: `<cmd>[-<profile>].stdout|stderr|exit|sleep`. Every call is appended to
/// `$COLIMA_HOME/calls.log`, one line per call. A per-profile file (`status-work.exit`) wins over the plain one.
const FAKE_COLIMA: &str = r#"#!/bin/sh
echo "$*" >> "$COLIMA_HOME/calls.log"
cmd="$1"; profile=""; prev=""
for a in "$@"; do
  if [ "$prev" = "--profile" ]; then profile="$a"; fi
  prev="$a"
done
key="$cmd"
d="$COLIMA_HOME/fake"
if [ -n "$profile" ]; then
  for ext in stdout stderr exit sleep; do
    if [ -e "$d/$cmd-$profile.$ext" ]; then key="$cmd-$profile"; fi
  done
fi
f="$d/$key"
if [ -e "$f.sleep" ]; then sleep "$(cat "$f.sleep")"; fi
if [ -e "$f.stdout" ]; then cat "$f.stdout"; fi
if [ -e "$f.stderr" ]; then cat "$f.stderr" >&2; fi
if [ -e "$f.exit" ]; then exit "$(cat "$f.exit")"; fi
exit 0
"#;

static COUNTER: AtomicU32 = AtomicU32::new(0);

/// A private home under /tmp (short paths: unix sockets have a length limit).
pub(crate) struct Home {
    pub root: PathBuf,
}

impl Home {
    pub fn new(tag: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::SeqCst);
        let root = PathBuf::from(format!("/tmp/dkt-{tag}-{}-{n}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("colima/fake")).unwrap();
        std::fs::create_dir_all(root.join("bin")).unwrap();
        std::fs::create_dir_all(root.join("home")).unwrap();
        let home = Self { root };
        home.install_fake("colima", FAKE_COLIMA);
        home
    }

    pub fn install_fake(&self, name: &str, script: &str) {
        use std::os::unix::fs::PermissionsExt;
        let path = self.root.join("bin").join(name);
        std::fs::write(&path, script).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    pub fn colima_home(&self) -> PathBuf {
        self.root.join("colima")
    }

    pub fn env(&self) -> Env {
        let mut env = Env::new();
        env.insert(
            "HOME".into(),
            self.root.join("home").to_string_lossy().into(),
        );
        env.insert(
            "COLIMA_HOME".into(),
            self.colima_home().to_string_lossy().into(),
        );
        env.insert(
            "COLIMA_PATH".into(),
            self.root.join("bin/colima").to_string_lossy().into(),
        );
        env.insert("PATH".into(), "/usr/bin:/bin".into());
        env
    }

    pub fn adapter(&self) -> ColimaMachines {
        ColimaMachines::new(self.env())
    }

    /// Sets what the fake prints for `key` (`list`, `status-work`): stdout, stderr, exit code.
    pub fn script(&self, key: &str, stdout: &str, stderr: &str, exit: i32) {
        let dir = self.colima_home().join("fake");
        for ext in ["stdout", "stderr", "exit"] {
            let _ = std::fs::remove_file(dir.join(format!("{key}.{ext}")));
        }
        if !stdout.is_empty() {
            std::fs::write(dir.join(format!("{key}.stdout")), stdout).unwrap();
        }
        if !stderr.is_empty() {
            std::fs::write(dir.join(format!("{key}.stderr")), stderr).unwrap();
        }
        if exit != 0 {
            std::fs::write(dir.join(format!("{key}.exit")), exit.to_string()).unwrap();
        }
    }

    pub fn calls(&self) -> Vec<String> {
        std::fs::read_to_string(self.colima_home().join("calls.log"))
            .unwrap_or_default()
            .lines()
            .map(str::to_string)
            .collect()
    }

    pub fn write(&self, relative: &str, text: &str) {
        let path = self.colima_home().join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn two_running() -> String {
    [
        r#"{"name":"default","status":"Running","arch":"x86_64","cpus":4,"memory":8589934592,"disk":107374182400,"runtime":"docker","address":"192.168.5.2"}"#,
        r#"{"name":"work","status":"Running","arch":"x86_64","cpus":2,"memory":2147483648,"disk":64424509440,"runtime":"containerd"}"#,
    ]
    .join("\n")
}

fn all_stopped() -> String {
    [
        r#"{"name":"default","status":"Stopped","arch":"x86_64","cpus":2,"memory":2147483648,"disk":107374182400,"runtime":"docker"}"#,
        r#"{"name":"work","status":"Stopped","arch":"x86_64","cpus":2,"memory":2147483648,"disk":64424509440,"runtime":"docker"}"#,
    ]
    .join("\n")
}

fn qemu_config(name: &str) -> MachineConfig {
    let mut c = MachineConfig::new(name);
    c.vm_type = VmType::Qemu;
    c.mount_type = MountType::Sshfs;
    c
}

fn code<T: std::fmt::Debug>(result: DeskResult<T>) -> ErrorCode {
    result.expect_err("expected an error").code
}

// MARK: Reading

#[test]
fn case_ecol_01_list_two_running() {
    let home = Home::new("ecol");
    home.script("list", &two_running(), "", 0);
    home.write("default/docker.sock", "");
    let machines = block_on(home.adapter().list()).unwrap();
    assert_eq!(home.calls(), vec!["list --json"]);
    assert_eq!(
        machines.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(),
        ["default", "work"]
    );
    assert!(machines.iter().all(|m| m.status == MachineStatus::Running));
    assert_eq!(machines[0].cpus, 4);
    assert_eq!(machines[0].memory_bytes, 8 << 30);
    assert_eq!(machines[0].address.as_deref(), Some("192.168.5.2"));
    assert_eq!(machines[1].runtime, ContainerRuntime::Containerd);
    assert_eq!(machines[1].address, None);
    assert_eq!(machines[0].vm_type, VmType::Qemu);
    let socket = home.colima_home().join("default/docker.sock");
    assert_eq!(
        machines[0].docker_socket.as_deref(),
        Some(socket.to_str().unwrap())
    );
    assert_eq!(machines[1].docker_socket, None);
}

#[test]
fn case_ecol_02_list_all_stopped() {
    let home = Home::new("ecol");
    home.script("list", &all_stopped(), "", 0);
    let machines = block_on(home.adapter().list()).unwrap();
    assert_eq!(machines.len(), 2);
    assert!(machines
        .iter()
        .all(|m| m.status == MachineStatus::Stopped && m.docker_socket.is_none()));
}

#[test]
fn case_ecol_03_list_empty() {
    let home = Home::new("ecol");
    assert!(block_on(home.adapter().list()).unwrap().is_empty());
    home.script(
        "list",
        "time=\"x\" level=info msg=\"no instances\"\n",
        "",
        0,
    );
    assert!(block_on(home.adapter().list()).unwrap().is_empty());
}

#[test]
fn case_ecol_04_colima_not_installed() {
    let home = Home::new("ecol");
    let mut env = home.env();
    env.insert("COLIMA_PATH".into(), "/nonexistent/colima".into());
    let adapter = ColimaMachines::new(env);
    let target = TargetId::colima("default");
    assert_eq!(
        code(block_on(adapter.list())),
        ErrorCode::ColimaNotInstalled
    );
    assert_eq!(
        code(block_on(adapter.version())),
        ErrorCode::ColimaNotInstalled
    );
    assert_eq!(
        code(block_on(adapter.start(&target))),
        ErrorCode::ColimaNotInstalled
    );
    assert_eq!(
        code(block_on(adapter.usage(&target))),
        ErrorCode::ColimaNotInstalled
    );
    let err = block_on(adapter.list()).unwrap_err();
    assert_eq!(err.message, "Colima is not installed");
    assert_eq!(
        err.recovery.as_deref(),
        Some(desk_model::install_colima_words())
    );
}

#[test]
fn case_ecol_05_failing_list_is_a_plain_error() {
    let home = Home::new("ecol");
    home.script(
        "list",
        "",
        "time=\"t\" level=fatal msg=\"fake colima fails every command (scenario error)\"\n",
        1,
    );
    let err = block_on(home.adapter().list()).unwrap_err();
    assert_eq!(err.code, ErrorCode::CommandFailed);
    assert_eq!(
        err.message,
        "fake colima fails every command (scenario error)"
    );
    assert_eq!(
        err.recovery.as_deref(),
        Some("Run colima list in a terminal for the full output")
    );
    home.script("list", "", "", 3);
    let err = block_on(home.adapter().list()).unwrap_err();
    assert_eq!(err.message, "colima list failed (exit 3)");
    home.script("list", "{not json\n", "", 0);
    let err = block_on(home.adapter().list()).unwrap_err();
    assert_eq!(err.message, "Colima list printed something unexpected");
}

#[test]
fn case_ecol_06_details_running() {
    let home = Home::new("ecol");
    home.script("list", golden("list.ndjson"), "", 0);
    home.script("status", golden("status-running.json"), "", 0);
    let machine = block_on(home.adapter().details(&TargetId::colima("default"))).unwrap();
    assert_eq!(
        home.calls().last().unwrap(),
        "status --profile default --json"
    );
    assert_eq!(machine.status, MachineStatus::Running);
    assert!(machine.kubernetes);
    assert_eq!(machine.mount_type, MountType::Virtiofs);
    assert_eq!(
        machine.docker_socket.as_deref(),
        Some("/tmp/dk/default/docker.sock")
    );
    assert_eq!(machine.address.as_deref(), Some("192.168.64.2"));
}

#[test]
fn case_ecol_07_details_stopped_or_unknown() {
    let home = Home::new("ecol");
    home.script("list", golden("list.ndjson"), "", 0);
    home.script("status", "", golden("status-notrunning.stderr"), 1);
    let adapter = home.adapter();
    let work = block_on(adapter.details(&TargetId::colima("work"))).unwrap();
    assert_eq!(
        (work.status, work.name.as_str()),
        (MachineStatus::Stopped, "work")
    );
    // A listed running machine whose status says "not running" reads stopped.
    let default = block_on(adapter.details(&TargetId::colima("default"))).unwrap();
    assert_eq!(default.status, MachineStatus::Stopped);
    let err = block_on(adapter.details(&TargetId::colima("ghost"))).unwrap_err();
    assert_eq!(err, DeskError::machine_not_found("ghost"));
    // A target that is not a Colima machine.
    assert_eq!(
        code(block_on(
            adapter.details(&TargetId::new("docker/ssh://prod-1"))
        )),
        ErrorCode::TargetNotFound
    );
}

#[test]
fn case_ecol_08_config_from_colima_yaml() {
    let home = Home::new("ecol");
    home.script("list", golden("list.ndjson"), "", 0);
    home.write("default/colima.yaml", golden("colima.yaml"));
    let adapter = home.adapter();
    let config = block_on(adapter.config(&TargetId::colima("default"))).unwrap();
    assert_eq!(
        (config.cpus, config.memory_gib, config.disk_gib),
        (4, 6.0, 100)
    );
    assert!(config.kubernetes);
    assert_eq!(config.kubernetes_version.as_deref(), Some("v1.33.4+k3s1"));
    // Listed, but without a yaml: a plain error with a way out.
    let err = block_on(adapter.config(&TargetId::colima("work"))).unwrap_err();
    assert_eq!(
        err.message,
        "The configuration of machine work was not found"
    );
    assert_eq!(
        err.recovery.as_deref(),
        Some("Start the machine once from a terminal, then try again")
    );
    assert_eq!(
        block_on(adapter.config(&TargetId::colima("ghost"))).unwrap_err(),
        DeskError::machine_not_found("ghost")
    );
}

#[test]
fn case_ecol_09_the_yaml_reader() {
    let config = parse_config(golden("colima.yaml"), "default");
    assert_eq!(config.cpus, 4);
    assert_eq!(config.memory_gib, 6.0);
    assert_eq!(config.runtime, ContainerRuntime::Docker);
    assert_eq!(config.arch, MachineArch::Host);
    assert_eq!(config.vm_type, VmType::Vz);
    assert!(config.vz_rosetta && config.ssh_agent && config.network_address);
    assert_eq!(config.hostname.as_deref(), Some("colima"));
    assert_eq!(config.dns, ["1.1.1.1", "8.8.8.8"]);
    assert_eq!(config.mounts[0].location, "/Users/me/code");
    let tricky = "# top\ncpu: 2 # trailing\nenv:\n  FOO: \"a # b\"\n  EMPTY:\nmounts:\n  - location: '/a'\n    writable: true\n  - location: /b\ndns: [9.9.9.9, \"1.1.1.1\"]\n";
    let c = parse_config(tricky, "x");
    assert_eq!(c.cpus, 2);
    assert_eq!(c.env.get("FOO").map(String::as_str), Some("a # b"));
    assert_eq!(c.env.get("EMPTY").map(String::as_str), Some(""));
    assert_eq!(c.mounts.len(), 2);
    assert!(c.mounts[0].writable && !c.mounts[1].writable);
    assert_eq!(c.dns, ["9.9.9.9", "1.1.1.1"]);
    assert_eq!(parse_config("", "empty"), MachineConfig::new("empty"));
}

// MARK: Control

fn recv_all(rx: &async_channel::Receiver<String>) -> Vec<String> {
    let mut lines = vec![];
    while let Ok(line) = rx.try_recv() {
        lines.push(line);
    }
    lines
}

#[test]
fn case_ecol_10_start_with_progress() {
    let home = Home::new("ecol");
    let stderr = format!(
        "{}time=\"t\" level=fatal msg=\"late failure\"\n\n",
        golden("start.stderr")
    );
    home.script("start", "", &stderr, 0);
    let (tx, rx) = async_channel::unbounded();
    let target = TargetId::colima("work");
    block_on(
        home.adapter()
            .start_with_progress(&target, false, Some(&tx)),
    )
    .unwrap();
    assert_eq!(
        home.calls(),
        vec!["start --profile work --activate=false --save-config=false"]
    );
    let lines = recv_all(&rx);
    assert_eq!(lines.len(), 3, "{lines:?}");
    assert!(lines[0].contains("msg=\"starting colima"));
    assert!(
        lines.iter().all(|l| !l.contains("late failure")),
        "a failure line is the error, not progress"
    );
    // The trait's start discards progress and never activates.
    block_on(home.adapter().start(&target)).unwrap();
    // Activating asks for it.
    block_on(home.adapter().start_with_progress(&target, true, None)).unwrap();
    assert_eq!(
        home.calls().last().unwrap(),
        "start --profile work --activate=true --save-config=false"
    );
}

#[test]
fn case_ecol_11_failing_start() {
    let home = Home::new("ecol");
    home.script("start", "", golden("start-fail.stderr"), 1);
    let err = block_on(home.adapter().start(&TargetId::colima("work"))).unwrap_err();
    assert_eq!(err.code, ErrorCode::CommandFailed);
    assert_eq!(err.message, "error starting vm: exit status 1");
    assert_eq!(
        err.recovery.as_deref(),
        Some("Run colima start --profile work --activate=false in a terminal for the full output")
    );
}

#[test]
fn case_ecol_12_stop_and_force_stop() {
    let home = Home::new("ecol");
    let adapter = home.adapter();
    let target = TargetId::colima("work");
    block_on(adapter.stop(&target)).unwrap();
    block_on(adapter.force_stop(&target)).unwrap();
    assert_eq!(
        home.calls(),
        vec!["stop --profile work", "stop --profile work --force"]
    );
}

#[test]
fn case_ecol_13_restart_is_stop_then_start() {
    let home = Home::new("ecol");
    block_on(home.adapter().restart(&TargetId::colima("work"))).unwrap();
    assert_eq!(
        home.calls(),
        vec![
            "stop --profile work",
            "start --profile work --activate=false --save-config=false"
        ]
    );
    home.script(
        "stop",
        "",
        "time=\"t\" level=fatal msg=\"stop failed\"\n",
        1,
    );
    assert!(block_on(home.adapter().restart(&TargetId::colima("work"))).is_err());
    assert_eq!(home.calls().len(), 3, "a failed stop does not start");
}

#[test]
fn case_ecol_14_create_passes_every_field() {
    let home = Home::new("ecol");
    let mut c = qemu_config("dev");
    c.cpus = 4;
    c.memory_gib = 3.5;
    c.kubernetes = true;
    c.kubernetes_version = Some("v1.33.4+k3s1".into());
    c.vz_rosetta = true;
    c.mounts = vec![
        MachineMount {
            location: "/srv/a".into(),
            writable: true,
        },
        MachineMount {
            location: "/srv/b".into(),
            writable: false,
        },
    ];
    c.network_address = true;
    c.dns = vec!["1.1.1.1".into()];
    c.env.insert("B".into(), "2".into());
    c.env.insert("A".into(), "1".into());
    c.hostname = Some("dev-box".into());
    c.ssh_agent = true;
    c.activate = true;
    let id = block_on(home.adapter().create(c)).unwrap();
    assert_eq!(id, TargetId::colima("dev"));
    let calls = home.calls();
    assert_eq!(calls[0], "list --json");
    let start = calls.iter().find(|c| c.starts_with("start")).unwrap();
    assert_eq!(
        start,
        "start --profile dev --cpus 4 --memory 3.5 --disk 100 --root-disk 20 --vm-type qemu --runtime docker --arch host \
         --kubernetes=true --kubernetes-version v1.33.4+k3s1 --mount-type sshfs --network-address=true --ssh-agent=true \
         --port-forwarder ssh --mount /srv/a:w --mount /srv/b --dns 1.1.1.1 --env A=1 --env B=2 --hostname dev-box --activate=true"
    );
    // The qemu machine never gets --vz-rosetta.
    assert!(!start.contains("rosetta"));
}

#[test]
fn case_ecol_14_create_refusals() {
    let home = Home::new("ecol");
    let adapter = home.adapter();
    // The default config is vz: Linux refuses it with a plain error (macOS leaves the VM type to Colima).
    if std::env::consts::OS == "linux" {
        let err = block_on(adapter.create(MachineConfig::new("dev"))).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(err.message, "Colima on Linux runs machines with QEMU only");
        let mut krun = qemu_config("dev");
        krun.vm_type = VmType::Krunkit;
        assert_eq!(
            code(block_on(adapter.create(krun))),
            ErrorCode::InvalidInput
        );
    }
    // A bad name never reaches the command line.
    assert_eq!(
        code(block_on(adapter.create(qemu_config("../x")))),
        ErrorCode::InvalidInput
    );
    assert_eq!(
        code(block_on(adapter.create(qemu_config("a b")))),
        ErrorCode::InvalidInput
    );
    assert!(home.calls().is_empty());
    // An existing name.
    home.script("list", &all_stopped(), "", 0);
    let err = block_on(adapter.create(qemu_config("work"))).unwrap_err();
    assert_eq!(err.code, ErrorCode::MachineExists);
    assert_eq!(err.message, "A machine named work exists");
}

#[test]
fn case_ecol_15_edit() {
    let home = Home::new("ecol");
    home.script("list", &two_running(), "", 0);
    let yaml = "cpu: 4\nmemory: 6\ndisk: 100\nvmType: qemu\nruntime: docker\nmountType: sshfs\narch: host\nmounts:\n  - location: /srv/a\ndns:\n  - 1.1.1.1\nhostname: old\nenv:\n  K: v\n";
    home.write("default/colima.yaml", yaml);
    let adapter = home.adapter();
    let mut edited = qemu_config("default");
    edited.cpus = 6;
    edited.memory_gib = 6.0;
    edited.disk_gib = 100;
    block_on(adapter.edit(edited.clone())).unwrap();
    let calls = home.calls();
    let stop_at = calls
        .iter()
        .position(|c| c.starts_with("stop"))
        .expect("a stop");
    assert_eq!(
        calls[stop_at], "stop --profile default",
        "a running machine stops first"
    );
    let start = &calls[stop_at + 1];
    assert!(
        start.starts_with("start --profile default --cpus 6"),
        "{start}"
    );
    // Every emptied list is cleared explicitly.
    for flag in ["--mount none", "--dns=", "--env=", "--hostname="] {
        assert!(start.contains(flag), "{flag} missing in {start}");
    }
    // A field Colima cannot change is refused before anything starts.
    let before = home.calls().len();
    for change in [
        (|c: &mut MachineConfig| c.runtime = ContainerRuntime::Containerd)
            as fn(&mut MachineConfig),
        |c| c.disk_gib = 50,
        |c| c.mount_type = MountType::NineP,
    ] {
        let mut bad = edited.clone();
        change(&mut bad);
        let err = block_on(adapter.edit(bad)).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput);
        assert_eq!(
            err.recovery.as_deref(),
            Some("Delete the machine and create it again with the new setting")
        );
    }
    assert!(home.calls()[before..].iter().all(|c| c == "list --json"));
    // An unknown machine.
    assert_eq!(
        code(block_on(adapter.edit(qemu_config("ghost")))),
        ErrorCode::MachineNotFound
    );
}

#[test]
fn case_ecol_16_delete() {
    let home = Home::new("ecol");
    let adapter = home.adapter();
    let target = TargetId::colima("work");
    block_on(adapter.delete(&target, false)).unwrap();
    block_on(adapter.delete(&target, true)).unwrap();
    assert_eq!(
        home.calls(),
        vec![
            "delete --profile work --force",
            "delete --profile work --force --data"
        ]
    );
}

#[test]
fn case_ecol_17_usage() {
    let home = Home::new("ecol");
    home.script("ssh", golden("usage.txt"), "", 0);
    let usage = block_on(home.adapter().usage(&TargetId::colima("default"))).unwrap();
    assert!(home.calls()[0]
        .starts_with("ssh --profile default -- sh -c cat /proc/loadavg; echo @@; nproc"));
    assert!((usage.cpu_percent - 25.0).abs() < 1e-9);
    assert_eq!(usage.memory_total_bytes, 8_000_000 * 1024);
    assert_eq!(usage.memory_used_bytes, 2_000_000 * 1024);
    assert_eq!(
        (usage.disk_total_bytes, usage.disk_used_bytes),
        (100_000_000_000, 25_000_000_000)
    );
    assert_eq!(usage.uptime_seconds, 3600);
    home.script("ssh", "", "colima [profile=default] not running\n", 1);
    assert_eq!(
        block_on(home.adapter().usage(&TargetId::colima("default"))).unwrap_err(),
        DeskError::machine_not_running("default")
    );
    home.script("ssh", "garbage\n", "", 0);
    let err = block_on(home.adapter().usage(&TargetId::colima("default"))).unwrap_err();
    assert_eq!(err.message, "The machine's usage could not be read");
    // A load higher than the CPU count caps at 100.
    let heavy = "16.0 1 1 1/1 1\n@@\n4\n@@\nMemTotal: 1000 kB\nMemAvailable: 500 kB\n@@\nFilesystem 1-blocks Used Available Capacity Mounted\n/dev/x 10 5 5 50% /\n";
    assert_eq!(parse_usage(heavy).unwrap().cpu_percent, 100.0);
}

#[test]
fn case_ecol_18_version() {
    let home = Home::new("ecol");
    home.script("version", golden("version.txt"), "", 0);
    assert_eq!(block_on(home.adapter().version()).unwrap(), "0.10.3");
    home.script("version", "something else\n", "", 0);
    let err = block_on(home.adapter().version()).unwrap_err();
    assert_eq!(err.message, "Colima printed an unknown version");
    assert_eq!(parse_version(""), None);
}

#[test]
fn case_ecol_19_logs() {
    let home = Home::new("ecol");
    home.write("default/daemon/daemon.log", "one\ntwo\n");
    let big: String = (0..2000)
        .map(|i| format!("line {i:05} {}\n", "x".repeat(100)))
        .collect();
    home.write("_lima/colima/ha.stderr.log", &big);
    let logs = block_on(home.adapter().logs(&TargetId::colima("default"))).unwrap();
    assert_eq!(
        logs.iter().map(|l| l.title.as_str()).collect::<Vec<_>>(),
        ["Colima", "Lima", "Boot console"]
    );
    assert_eq!(logs[0].lines, ["one", "two"]);
    assert!(logs[0].exists);
    assert!(logs[1].lines.len() <= 400 && logs[1].lines.last().unwrap().starts_with("line 01999"));
    assert!(
        logs[1].lines.iter().all(|l| l.starts_with("line ")),
        "the cut first line is dropped"
    );
    assert!(!logs[2].exists && logs[2].lines.is_empty());
    // A named profile reads colima-<profile>.
    let named = log_files("work", &home.env());
    assert!(named[1].1.ends_with("_lima/colima-work/ha.stderr.log"));
}

#[test]
fn case_ecol_20_colima_home_is_respected() {
    let home = Home::new("ecol");
    let mut env = home.env();
    assert_eq!(state_folder(&env), home.colima_home());
    env.remove("COLIMA_HOME");
    // No ~/.colima and no XDG folder: ~/.colima.
    assert_eq!(state_folder(&env), home.root.join("home/.colima"));
    std::fs::create_dir_all(home.root.join("home/.config/colima")).unwrap();
    assert_eq!(state_folder(&env), home.root.join("home/.config/colima"));
    std::fs::create_dir_all(home.root.join("home/.colima")).unwrap();
    assert_eq!(state_folder(&env), home.root.join("home/.colima"));
    env.insert(
        "XDG_CONFIG_HOME".into(),
        home.root.join("xdg").to_string_lossy().into(),
    );
    std::fs::remove_dir_all(home.root.join("home/.colima")).unwrap();
    std::fs::create_dir_all(home.root.join("xdg/colima")).unwrap();
    assert_eq!(state_folder(&env), home.root.join("xdg/colima"));
    // The child process sees COLIMA_HOME: the fake writes its call log there.
    home.script("list", &two_running(), "", 0);
    block_on(home.adapter().list()).unwrap();
    assert!(home.colima_home().join("calls.log").exists());
    assert_eq!(lima_home(&home.env()), home.colima_home().join("_lima"));
}

#[test]
fn case_ecol_21_a_slow_command_times_out() {
    let home = Home::new("ecol");
    std::fs::write(home.colima_home().join("fake/list.sleep"), "5").unwrap();
    let timeouts = Timeouts {
        query: Duration::from_millis(300),
        ..Timeouts::default()
    };
    let started = std::time::Instant::now();
    let err = block_on(home.adapter().with_timeouts(timeouts).list()).unwrap_err();
    assert_eq!(err.code, ErrorCode::Timeout);
    assert_eq!(err.message, "colima list took too long");
    assert_eq!(err.recovery.as_deref(), Some("Try again"));
    assert!(started.elapsed() < Duration::from_secs(3));
}

#[test]
fn case_ecol_22_progress_lines_in_plain_words() {
    let p = |line: &str| progress(line).unwrap_or_else(|| panic!("no progress for {line}"));
    let start =
        p("time=\"2026-12-05T10:00:00+07:00\" level=info msg=\"starting colima [profile=work]\"");
    assert_eq!(
        (start.text.as_str(), start.step),
        ("Starting colima [profile=work]", None)
    );
    let vm = p("time=\"t\" level=info msg=\"creating and starting ...\" context=vm");
    assert_eq!(
        (vm.text.as_str(), vm.step),
        ("Creating and starting the machine…", Some(Step::Vm))
    );
    let docker = p("time=\"t\" level=info msg=\"provisioning ...\" context=docker");
    assert_eq!(
        (docker.text.as_str(), docker.step),
        ("Provisioning docker…", Some(Step::Docker))
    );
    let k3s = p("time=\"t\" level=info msg=\"downloading and installing ...\" context=kubernetes");
    assert_eq!(k3s.step, Some(Step::KubernetesDownload));
    assert_eq!(k3s.text, "Downloading and installing Kubernetes…");
    let kube = p("time=\"t\" level=info msg=\"starting ...\" context=kubernetes");
    assert_eq!(
        (kube.text.as_str(), kube.step),
        ("Starting Kubernetes…", Some(Step::Kubernetes))
    );
    let bar = p("  42.0% 140 MiB/332 MiB");
    assert_eq!((bar.step, bar.fraction), (Some(Step::Download), Some(0.42)));
    let download = p("time=\"t\" level=info msg=\"downloading disk image ...\" context=vm");
    assert_eq!(download.step, Some(Step::Download));
    let context = p("Successfully created context \"colima-work\"");
    assert_eq!(context.step, Some(Step::DockerCommands));
    let stopping = p("time=\"t\" level=info msg=\"stopping colima\"");
    assert_eq!(stopping.step, None);
    // Lima's lines.
    assert_eq!(
        p("( 1/5) 🕐 SSH connection (essential)").text,
        "Waiting for SSH connection (1 of 5)"
    );
    assert_eq!(
        p("( 2/5) ✅ SSH connection").text,
        "SSH connection ready (2 of 5)"
    );
    assert_eq!(
        p("[hostagent] Guest agent is running").text,
        "Guest agent is running"
    );
    assert_eq!(p("[hostagent] Guest agent is running").step, Some(Step::Vm));
    assert_eq!(
        p("READY. Run `limactl shell colima` to open the shell.").text,
        "Machine ready"
    );
    // Not words: a failure, a blank line, the bare context name docker prints.
    assert_eq!(progress("time=\"t\" level=fatal msg=\"boom\""), None);
    assert_eq!(progress("   "), None);
    assert_eq!(progress("colima-work"), None);
    // The golden first start with no terminal reads line by line.
    let lines: Vec<Progress> = golden("first-start-no-tty.txt")
        .lines()
        .filter_map(progress)
        .collect();
    assert!(!lines.is_empty());
    // Messages and errors.
    assert_eq!(
        log_message("INFO[0000] starting colima").as_deref(),
        Some("starting colima")
    );
    assert_eq!(
        log_message("time=t level=info msg=\"say \\\"hi\\\"\"").as_deref(),
        Some("say \"hi\"")
    );
    assert_eq!(
        error_message("INFO[0000] a\nFATA[0001] it broke\nmore text"),
        "it broke"
    );
    assert_eq!(error_message("first\nlast words"), "last words");
    assert_eq!(error_message(""), "");
}

#[test]
fn case_ecol_23_finding_colima() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new("ecol");
    let mut env = Env::new();
    env.insert(
        "HOME".into(),
        home.root.join("home").to_string_lossy().into(),
    );
    env.insert(
        "PATH".into(),
        format!("{}:/usr/bin", home.root.join("bin").display()),
    );
    let chosen_dir = home.root.join("chosen");
    std::fs::create_dir_all(&chosen_dir).unwrap();
    std::fs::copy(home.root.join("bin/colima"), chosen_dir.join("colima")).unwrap();
    std::fs::set_permissions(
        chosen_dir.join("colima"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    // PATH is searched; the chosen path wins; a bad chosen path finds nothing (it never falls back silently).
    assert_eq!(find_colima(&env, None), Some(home.root.join("bin/colima")));
    let chosen = chosen_dir.join("colima");
    assert_eq!(
        find_colima(&env, Some(chosen.to_str().unwrap())),
        Some(chosen.clone())
    );
    assert_eq!(find_colima(&env, Some("/nope/colima")), None);
    assert_eq!(
        find_colima(&env, Some("  ")),
        Some(home.root.join("bin/colima"))
    );
    // A tilde expands to HOME.
    std::fs::create_dir_all(home.root.join("home/tools")).unwrap();
    std::fs::copy(
        home.root.join("bin/colima"),
        home.root.join("home/tools/colima"),
    )
    .unwrap();
    std::fs::set_permissions(
        home.root.join("home/tools/colima"),
        std::fs::Permissions::from_mode(0o755),
    )
    .unwrap();
    assert_eq!(
        find_colima(&env, Some("~/tools/colima")),
        Some(home.root.join("home/tools/colima"))
    );
    // COLIMA_PATH pins: a missing file means not installed even when PATH has one.
    env.insert("COLIMA_PATH".into(), "/missing/colima".into());
    assert_eq!(find_colima(&env, None), None);
    env.remove("COLIMA_PATH");
    env.insert("PATH".into(), "/definitely/not/here".into());
    env.insert("DESK_NO_DEFAULT_COLIMA".into(), "1".into());
    assert_eq!(find_colima(&env, None), None);
    // The child's PATH: the executable's folder first, no duplicates.
    let child = child_environment(&env, Some(&chosen));
    let path = child.get("PATH").unwrap();
    assert!(path.starts_with(chosen_dir.to_str().unwrap()));
    assert_eq!(path.split(':').filter(|f| *f == "/usr/bin").count(), 1);
}

#[test]
fn case_ecol_24_the_machine_process() {
    let home = Home::new("ecol");
    let adapter = home.adapter();
    let target = TargetId::colima("default");
    let err = block_on(adapter.process(&target)).unwrap_err();
    assert_eq!(err.message, "The machine's process was not found");
    let mut child = std::process::Command::new("sleep")
        .arg("5")
        .spawn()
        .unwrap();
    home.write("_lima/colima/ha.pid", &format!("{}\n", child.id()));
    let sample = block_on(adapter.process(&target)).unwrap();
    assert_eq!(sample.pid, child.id() as i32);
    assert!(sample.memory_bytes > 0);
    let again = block_on(adapter.process(&target)).unwrap();
    assert!(again.wall_nanos > sample.wall_nanos);
    child.kill().unwrap();
    child.wait().unwrap();
    assert_eq!(
        process::parse_cpu_time("1-02:03:04.5"),
        Some(((86_400 + 7_384) as f64 * 1e9 + 0.5e9) as u64)
    );
    assert_eq!(process::parse_cpu_time("0:07.25"), Some(7_250_000_000));
    // A pid that is not there is a plain error.
    home.write("_lima/colima/ha.pid", "999999\n");
    assert_eq!(
        code(block_on(adapter.process(&target))),
        ErrorCode::CommandFailed
    );
}

// MARK: Against the Swift fake-colima

/// The built Swift fake (`swift build --product fake-colima --product fake-dockerd`), with its fake-dockerd beside it.
fn swift_fake() -> Option<PathBuf> {
    let from_env = std::env::var("DESK_FAKE_COLIMA").ok().map(PathBuf::from);
    let built = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.build/debug/fake-colima");
    let colima = from_env.or(Some(built)).filter(|p| p.exists())?;
    let dockerd_ok = std::env::var("FAKE_DOCKERD_PATH").is_ok()
        || colima.with_file_name("fake-dockerd").exists();
    dockerd_ok.then_some(colima)
}

fn swift_adapter(scenario: &str, installed: bool) -> Option<(Home, ColimaMachines)> {
    let binary = swift_fake()?;
    let home = Home::new("ecolsw");
    let mut env = home.env();
    env.insert("FAKE_COLIMA_SCENARIO".into(), scenario.into());
    env.insert(
        "COLIMA_PATH".into(),
        if installed {
            binary.to_string_lossy().into()
        } else {
            "/nonexistent/colima".into()
        },
    );
    Some((home, ColimaMachines::new(env)))
}

fn note_skip(what: &str) {
    eprintln!("note: {what} skipped, the Swift fake-colima is not built (swift build --product fake-colima, or DESK_FAKE_COLIMA)");
}

#[test]
fn case_ecol_25_against_the_swift_fake_colima() {
    let Some((_home, adapter)) = swift_adapter("busy-20", true) else {
        return note_skip("case_ecol_25");
    };
    let machines = block_on(adapter.list()).expect("list");
    assert!(!machines.is_empty(), "{machines:?}");
    assert_eq!(block_on(adapter.version()).unwrap(), "0.10.3");
    let first = TargetId::colima(&machines[0].name);
    let details = block_on(adapter.details(&first)).expect("details");
    assert_eq!(details.name, machines[0].name);
    // Create, stop, start, edit, delete a machine of our own (qemu, as Linux needs).
    let mut config = qemu_config("e4test");
    config.cpus = 3;
    let (tx, rx) = async_channel::unbounded();
    block_on(adapter.start_config(&config, Some(&tx))).expect("create");
    let id = TargetId::colima("e4test");
    let steps = recv_all(&rx);
    assert!(
        steps
            .iter()
            .any(|l| progress(l).is_some_and(|p| p.step == Some(Step::Vm))),
        "{steps:?}"
    );
    let created = block_on(adapter.details(&id)).expect("details of the new machine");
    assert_eq!(created.status, MachineStatus::Running);
    assert_eq!(created.cpus, 3);
    assert_eq!(block_on(adapter.config(&id)).unwrap().cpus, 3);
    assert_eq!(
        code(block_on(adapter.create(config.clone()))),
        ErrorCode::MachineExists
    );
    block_on(adapter.stop(&id)).expect("stop");
    assert_eq!(
        block_on(adapter.details(&id)).unwrap().status,
        MachineStatus::Stopped
    );
    assert_eq!(
        code(block_on(adapter.usage(&id))),
        ErrorCode::MachineNotRunning
    );
    block_on(adapter.start(&id)).expect("start");
    config.cpus = 4;
    block_on(adapter.edit(config)).expect("edit");
    assert_eq!(block_on(adapter.config(&id)).unwrap().cpus, 4);
    block_on(adapter.force_stop(&id)).expect("force stop");
    block_on(adapter.delete(&id, true)).expect("delete");
    assert_eq!(
        code(block_on(adapter.details(&id))),
        ErrorCode::MachineNotFound
    );
}

#[test]
fn case_ecol_25_swift_fake_worlds() {
    let Some((_h, stopped)) = swift_adapter("all-stopped", true) else {
        return note_skip("case_ecol_25 worlds");
    };
    let machines = block_on(stopped.list()).expect("all-stopped lists");
    assert!(
        !machines.is_empty() && machines.iter().all(|m| m.status == MachineStatus::Stopped),
        "{machines:?}"
    );
    let (_h, none) = swift_adapter("no-colima", false).unwrap();
    assert_eq!(code(block_on(none.list())), ErrorCode::ColimaNotInstalled);
    let (_h, broken) = swift_adapter("error", true).unwrap();
    let err = block_on(broken.list()).unwrap_err();
    assert_eq!(err.code, ErrorCode::CommandFailed);
    assert_eq!(
        err.message,
        "fake colima fails every command (scenario error)"
    );
    assert!(err.recovery.unwrap().starts_with("Run colima list"));
}

#[test]
fn case_ecol_26_alias_names_are_refused() {
    let home = Home::new("ecol");
    let adapter = home.adapter();
    for name in ["colima", "colima-work"] {
        let err = block_on(adapter.create(qemu_config(name))).unwrap_err();
        assert_eq!(err.code, ErrorCode::InvalidInput, "{name}");
        assert!(
            err.message.contains("mean other machines to Colima"),
            "{name}"
        );
        assert_eq!(err.recovery.as_deref(), Some("Choose another name"));
    }
    // A name that only starts like one is fine.
    home.script("list", &all_stopped(), "", 0);
    let err = block_on(adapter.create(qemu_config("colimas"))).err();
    assert!(err.is_none_or(|e| e.code != ErrorCode::InvalidInput));
    assert!(!home.calls().iter().any(|c| c.contains("profile colima ")));
}
