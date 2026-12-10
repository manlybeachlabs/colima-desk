// Adapted from Blitz Code's Rust app (castle/blitz-rust-ui 72d00e86), relicensed MIT by its owner for Colima Desk.
//! Colima machines (profiles). Counterpart of `Sources/DeskKit/Domain/Machine.swift`.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The state of a Colima machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MachineStatus {
    Running,
    Stopped,
    Starting,
    Stopping,
    Error,
}

impl MachineStatus {
    pub fn is_busy(self) -> bool {
        matches!(self, Self::Starting | Self::Stopping)
    }
}

/// `colima start --runtime`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ContainerRuntime {
    #[default]
    Docker,
    Containerd,
    Incus,
}

/// `--vm-type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum VmType {
    #[default]
    Vz,
    Qemu,
    Krunkit,
}

/// `--mount-type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MountType {
    #[default]
    #[serde(rename = "virtiofs")]
    Virtiofs,
    #[serde(rename = "sshfs")]
    Sshfs,
    #[serde(rename = "9p")]
    NineP,
}

/// `--arch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
pub enum MachineArch {
    #[serde(rename = "aarch64")]
    Aarch64,
    #[serde(rename = "x86_64")]
    X86_64,
    /// The host's architecture (Colima's default).
    #[serde(rename = "host")]
    #[default]
    Host,
}

/// `--port-forwarder`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum PortForwarder {
    #[default]
    Ssh,
    Grpc,
    None,
}

/// One Colima machine as the list and detail pages show it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Machine {
    /// Profile name, e.g. `default`.
    pub name: String,
    pub status: MachineStatus,
    /// Guest architecture as Colima reports it, e.g. `aarch64`.
    pub arch: String,
    pub cpus: u32,
    pub memory_bytes: i64,
    pub disk_bytes: i64,
    pub runtime: ContainerRuntime,
    pub vm_type: VmType,
    pub mount_type: MountType,
    /// Kubernetes is enabled on the machine.
    pub kubernetes: bool,
    /// Path of the Docker socket (no `unix://`), when the runtime is Docker and the machine runs.
    #[serde(default)]
    pub docker_socket: Option<String>,
    /// The machine's reachable IP address, when configured.
    #[serde(default)]
    pub address: Option<String>,
}

impl Machine {
    pub fn new(name: impl Into<String>, status: MachineStatus) -> Self {
        Self {
            name: name.into(),
            status,
            arch: "aarch64".into(),
            cpus: 2,
            memory_bytes: 2 << 30,
            disk_bytes: 100 << 30,
            runtime: ContainerRuntime::Docker,
            vm_type: VmType::Vz,
            mount_type: MountType::Virtiofs,
            kubernetes: false,
            docker_socket: None,
            address: None,
        }
    }
}

/// A host folder shared into the machine (`--mount <path>[:w]`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineMount {
    pub location: String,
    #[serde(default)]
    pub writable: bool,
}

/// Every create and edit field of `colima start` (Colima 0.10.3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MachineConfig {
    /// Profile name (`--profile`).
    pub name: String,
    pub cpus: u32,
    /// Memory in GiB (`--memory`).
    pub memory_gib: f64,
    /// Disk in GiB (`--disk`).
    pub disk_gib: u32,
    /// Root disk in GiB (`--root-disk`).
    pub root_disk_gib: u32,
    pub vm_type: VmType,
    pub runtime: ContainerRuntime,
    pub arch: MachineArch,
    pub kubernetes: bool,
    /// `--kubernetes-version`, e.g. `v1.33.4+k3s1`; none for Colima's default.
    #[serde(default)]
    pub kubernetes_version: Option<String>,
    /// `--vz-rosetta`.
    pub vz_rosetta: bool,
    pub mounts: Vec<MachineMount>,
    pub mount_type: MountType,
    /// `--network-address`: give the machine a reachable IP address.
    pub network_address: bool,
    /// `--dns` servers.
    pub dns: Vec<String>,
    /// `--env KEY=VALUE` for the VM.
    pub env: BTreeMap<String, String>,
    #[serde(default)]
    pub hostname: Option<String>,
    /// `--ssh-agent`: forward the host's SSH agent.
    pub ssh_agent: bool,
    pub port_forwarder: PortForwarder,
    /// `--activate`: make this machine the current Docker context.
    pub activate: bool,
}

impl Default for MachineConfig {
    fn default() -> Self {
        Self::new("default")
    }
}

impl MachineConfig {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            cpus: 2,
            memory_gib: 2.0,
            disk_gib: 100,
            root_disk_gib: 20,
            vm_type: VmType::Vz,
            runtime: ContainerRuntime::Docker,
            arch: MachineArch::Host,
            kubernetes: false,
            kubernetes_version: None,
            vz_rosetta: false,
            mounts: vec![],
            mount_type: MountType::Virtiofs,
            network_address: false,
            dns: vec![],
            env: BTreeMap::new(),
            hostname: None,
            ssh_agent: false,
            port_forwarder: PortForwarder::Ssh,
            activate: false,
        }
    }
}

/// Live resource use inside a running machine.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub struct VmUsage {
    /// CPU use in percent of all the machine's CPUs (0..100).
    pub cpu_percent: f64,
    pub memory_used_bytes: i64,
    pub memory_total_bytes: i64,
    pub disk_used_bytes: i64,
    pub disk_total_bytes: i64,
    pub uptime_seconds: u64,
}

/// Facts about a Docker engine (`/version` and `/info`). Also used for remote hosts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EngineInfo {
    pub version: String,
    pub api_version: String,
    pub os: String,
    pub kernel: String,
    pub containers: u32,
    pub running: u32,
    pub images: u32,
}

/// Disk use of an engine (`/system/df`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct DiskUsage {
    pub images_bytes: i64,
    pub containers_bytes: i64,
    pub volumes_bytes: i64,
    pub build_cache_bytes: i64,
    /// Bytes a prune would give back.
    pub reclaimable_bytes: i64,
}

impl DiskUsage {
    pub fn total_bytes(&self) -> i64 {
        self.images_bytes + self.containers_bytes + self.volumes_bytes + self.build_cache_bytes
    }
}

/// The host's resources (limits for the machine sheet).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostResources {
    pub cpu_count: u32,
    pub memory_bytes: i64,
    pub disk_free_bytes: i64,
}

/// One log file of a machine, read only (the Logs tab). Source: `MachineLog.swift`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineLog {
    /// "Colima", "Lima", "Boot console".
    pub title: String,
    pub path: String,
    /// The last lines, oldest first; empty when the file does not exist yet.
    pub lines: Vec<String>,
    pub exists: bool,
}

/// One reading of the process that runs a machine (`MachineProcess.swift`). The totals run on: two readings give the CPU share between them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineProcessSample {
    pub pid: i32,
    pub cpu_time_nanos: u64,
    pub memory_bytes: i64,
    pub wall_nanos: u64,
}

impl MachineProcessSample {
    /// The CPU share between two readings of the same process, 100 % per full core; none when they cannot be compared.
    pub fn cpu_percent(old: &Self, new: &Self) -> Option<f64> {
        if old.pid != new.pid || new.wall_nanos <= old.wall_nanos || new.cpu_time_nanos < old.cpu_time_nanos {
            return None;
        }
        Some((new.cpu_time_nanos - old.cpu_time_nanos) as f64 / (new.wall_nanos - old.wall_nanos) as f64 * 100.0)
    }
}
