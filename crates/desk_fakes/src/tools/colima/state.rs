// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The state of fake-colima: the machines in `$COLIMA_HOME/fake-state.json` (seeded from a world file the first time), the private paths,
//! the lock between processes, and the log lines on stderr in Colima's logrus format.

use desk_model::MachineStatus;
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const FAKE_VERSION: &str = "0.10.3";
pub const GIB: i64 = 1_073_741_824;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Machine {
    pub name: String,
    /// `Running` or `Stopped`.
    pub status: String,
    pub arch: String,
    pub cpus: u32,
    pub memory: i64,
    pub disk: i64,
    pub root_disk: i64,
    pub runtime: String,
    pub vm_type: String,
    pub mount_type: String,
    pub kubernetes: bool,
    pub kubernetes_version: String,
    pub vz_rosetta: bool,
    pub mounts: Vec<String>,
    pub network_address: bool,
    pub dns: Vec<String>,
    pub env: Vec<String>,
    pub hostname: String,
    pub ssh_agent: bool,
    pub port_forwarder: String,
    pub model_runner: bool,
    /// Set while `colima stop` runs: the machine still lists as Running (as the real VM does until it is down), but nothing may bring its
    /// daemon back.
    #[serde(default)]
    pub stopping: bool,
}

impl Machine {
    pub fn new(name: &str, arch: &str, cpus: u32, memory: i64, disk: i64) -> Machine {
        let linux = std::env::consts::OS == "linux";
        Machine {
            name: name.to_string(),
            status: "Stopped".into(),
            arch: arch.to_string(),
            cpus,
            memory,
            disk,
            root_disk: 20 * GIB,
            runtime: "docker".into(),
            vm_type: if linux { "qemu" } else { "vz" }.into(),
            mount_type: if linux { "sshfs" } else { "virtiofs" }.into(),
            kubernetes: false,
            kubernetes_version: "v1.33.4+k3s1".into(),
            vz_rosetta: false,
            mounts: vec![],
            network_address: false,
            dns: vec![],
            env: vec![],
            hostname: String::new(),
            ssh_agent: false,
            port_forwarder: "ssh".into(),
            model_runner: false,
            stopping: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FakeState {
    /// The world the home was seeded from; the engines of the machines are its machines' engines.
    pub scenario: String,
    pub machines: Vec<Machine>,
    /// Profiles deleted without `--data`: their runtime data stays on disk.
    #[serde(default)]
    pub retained: Vec<String>,
}

pub fn env(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn host_arch() -> String {
    match std::env::consts::ARCH {
        "arm64" => "aarch64".into(),
        other => other.to_string(),
    }
}

fn real_home() -> PathBuf {
    std::env::home_dir().unwrap_or_default()
}

fn within(path: &Path, real: &Path) -> bool {
    if real.as_os_str().is_empty() {
        return false;
    }
    let canon = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let (p, r) = (canon(path), canon(real));
    p == r || p.starts_with(&r)
}

/// A private folder named by `name` that is not inside the real `~/<dotfolder>`; none when it is not set or it is the real one.
pub fn private_dir(name: &str, dotfolder: &str) -> Option<PathBuf> {
    let raw = env(name)?;
    let path = PathBuf::from(raw);
    (!within(&path, &real_home().join(dotfolder))).then_some(path)
}

/// Refuses to run without a private COLIMA_HOME or inside the real `~/.colima`.
pub fn home() -> PathBuf {
    let Some(raw) = env("COLIMA_HOME") else {
        die("fake-colima refuses to run: COLIMA_HOME is not set (it must point at a private folder)", 1)
    };
    let path = PathBuf::from(raw);
    if within(&path, &real_home().join(".colima")) {
        die(
            "fake-colima refuses to run: COLIMA_HOME is the real ~/.colima",
            1,
        );
    }
    path
}

pub fn state_path() -> PathBuf {
    home().join("fake-state.json")
}
pub fn profile_dir(p: &str) -> PathBuf {
    home().join(p)
}
pub fn socket(p: &str) -> PathBuf {
    profile_dir(p).join("docker.sock")
}
pub fn pid_file(p: &str) -> PathBuf {
    profile_dir(p).join("dockerd.pid")
}
/// Lima's home: LIMA_HOME, else `<COLIMA_HOME>/_lima` (private like COLIMA_HOME; never the real ~/.lima).
pub fn lima_home() -> PathBuf {
    if let Some(raw) = env("LIMA_HOME") {
        let path = PathBuf::from(raw);
        if within(&path, &real_home().join(".lima")) {
            die(
                "fake-colima refuses to run: LIMA_HOME is the real ~/.lima",
                1,
            );
        }
        return path;
    }
    home().join("_lima")
}
/// The host agent's pid file Colima Desk reads for the machine Stats tab (`<LIMA_HOME>/colima[-<profile>]/ha.pid`).
pub fn host_agent_pid_file(p: &str) -> PathBuf {
    let dir = if p == "default" {
        "colima".to_string()
    } else {
        format!("colima-{p}")
    };
    lima_home().join(dir).join("ha.pid")
}

// ---- logging: logrus text format on stderr ----

fn log_quote(s: &str) -> String {
    let plain = !s.is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || "-._/@^+".contains(c));
    if plain {
        s.to_string()
    } else {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    }
}

pub fn log_line(level: &str, msg: &str, context: Option<&str>) {
    let now = chrono::Local::now().format("%Y-%m-%dT%H:%M:%S%:z");
    let mut line = format!("time=\"{now}\" level={level} msg={}", log_quote(msg));
    if let Some(c) = context {
        line.push_str(&format!(" context={c}"));
    }
    line.push('\n');
    let _ = std::io::stderr().write_all(line.as_bytes());
}

pub fn info(msg: &str, context: Option<&str>) {
    log_line("info", msg, context);
}

pub fn die(msg: &str, code: i32) -> ! {
    log_line("fatal", msg, None);
    std::process::exit(code)
}

pub fn out(s: &str) {
    let mut o = std::io::stdout();
    let _ = o.write_all(s.as_bytes());
    let _ = o.flush();
}

pub fn err_raw(s: &str) {
    let mut e = std::io::stderr();
    let _ = e.write_all(s.as_bytes());
    let _ = e.flush();
}

// ---- the lock between processes ----

pub struct Lock(PathBuf);

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

/// An exclusive lock on the state, held by a folder that only one process can create. A lock older than a minute belongs to a process
/// that was killed and is taken over. Not re-entrant.
pub fn lock() -> Lock {
    let home = home();
    let _ = std::fs::create_dir_all(&home);
    let path = home.join("fake-state.lock.d");
    let started = Instant::now();
    loop {
        match std::fs::create_dir(&path) {
            Ok(()) => return Lock(path),
            Err(_) => {
                let stale = std::fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .is_some_and(|age| age > Duration::from_secs(60));
                if stale || started.elapsed() > Duration::from_secs(30) {
                    let _ = std::fs::remove_dir(&path);
                } else {
                    std::thread::sleep(Duration::from_millis(15));
                }
            }
        }
    }
}

pub fn with_lock<T>(body: impl FnOnce() -> T) -> T {
    let _guard = lock();
    body()
}

pub fn load_state() -> FakeState {
    if let Ok(text) = std::fs::read_to_string(state_path()) {
        if let Ok(s) = serde_json::from_str(&text) {
            return s;
        }
    }
    seed_state()
}

pub fn save_state(s: &FakeState) {
    let path = state_path();
    let tmp = path.with_extension("json.tmp");
    if let Ok(text) = serde_json::to_string_pretty(s) {
        if std::fs::write(&tmp, text).is_ok() {
            let _ = std::fs::rename(&tmp, &path);
        }
    }
}

/// Reads, changes and writes the state under the lock.
pub fn mutate(body: impl FnOnce(&mut FakeState)) {
    with_lock(|| {
        let mut s = load_state();
        body(&mut s);
        save_state(&s);
    });
}

pub fn find_machine(name: &str) -> Option<Machine> {
    with_lock(|| load_state().machines.into_iter().find(|m| m.name == name))
}

/// The scenario this COLIMA_HOME was seeded with.
pub fn load_scenario() -> String {
    with_lock(|| load_state().scenario)
}

/// The machines of the world named by FAKE_COLIMA_SCENARIO (or FAKE_DOCKER_SCENARIO): the same machines the in-process fake shows.
pub fn seed_state() -> FakeState {
    let scenario = env("FAKE_COLIMA_SCENARIO")
        .or_else(|| env("FAKE_DOCKER_SCENARIO"))
        .unwrap_or_else(|| "empty".into());
    let mut s = FakeState {
        scenario: scenario.clone(),
        ..Default::default()
    };
    let Ok(world) = crate::World::file(&scenario) else {
        die(&format!("fake-colima: no world named {scenario}"), 2)
    };
    for entry in &world.machines {
        let (m, c) = (&entry.machine, &entry.config);
        let mut machine = Machine::new(&m.name, &m.arch, m.cpus, m.memory_bytes, m.disk_bytes);
        machine.status = if m.status == MachineStatus::Running {
            "Running"
        } else {
            "Stopped"
        }
        .into();
        machine.root_disk = i64::from(c.root_disk_gib) * GIB;
        machine.runtime = enum_text(&m.runtime);
        machine.vm_type = enum_text(&m.vm_type);
        machine.mount_type = enum_text(&m.mount_type);
        machine.kubernetes = m.kubernetes;
        if let Some(v) = &c.kubernetes_version {
            machine.kubernetes_version = v.clone();
        }
        machine.vz_rosetta = c.vz_rosetta;
        machine.network_address = c.network_address || m.address.is_some();
        machine.dns = c.dns.clone();
        machine.env = c.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        machine.hostname = c.hostname.clone().unwrap_or_default();
        machine.ssh_agent = c.ssh_agent;
        machine.port_forwarder = enum_text(&c.port_forwarder);
        s.machines.push(machine);
    }
    for m in &s.machines {
        super::daemon::write_colima_yaml(m, true);
    }
    s
}

/// The lowercase word a serde enum is written as (`"qemu"`, `"docker"`, `"virtiofs"`).
pub fn enum_text<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

pub fn gib(bytes: i64) -> String {
    let v = bytes as f64 / GIB as f64;
    if v == v.round() {
        format!("{}GiB", v as i64)
    } else {
        format!("{v:.1}GiB")
    }
}

pub fn driver_name(m: &Machine) -> &'static str {
    match m.vm_type.as_str() {
        "qemu" => "QEMU",
        "krunkit" => "krunkit",
        _ => "macOS Virtualization.Framework",
    }
}

pub fn display_name(p: &str) -> String {
    if p == "default" {
        "colima".into()
    } else {
        format!("colima [profile={p}]")
    }
}

pub fn context_name(p: &str) -> String {
    if p == "default" {
        "colima".into()
    } else {
        format!("colima-{p}")
    }
}

/// A JSON object with the keys in the order given (the real output keeps Go's struct order).
pub fn json_object(pairs: &[(&str, serde_json::Value)]) -> String {
    let parts: Vec<String> = pairs
        .iter()
        .map(|(k, v)| {
            format!(
                "\"{k}\":{}",
                serde_json::to_string(v).unwrap_or_else(|_| "null".into())
            )
        })
        .collect();
    format!("{{{}}}", parts.join(","))
}
