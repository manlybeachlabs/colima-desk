//! Containers, their details, logs, stats and files. Counterpart of `Sources/DeskKit/Domain/Container.swift`.

use crate::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The state of a container as the Docker Engine reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerState {
    Created,
    Running,
    Paused,
    Restarting,
    Removing,
    Exited,
    Dead,
}

impl ContainerState {
    pub fn is_running(self) -> bool {
        matches!(self, Self::Running | Self::Restarting)
    }
}

/// The health check result of a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ContainerHealth {
    #[default]
    None,
    Starting,
    Healthy,
    Unhealthy,
}

impl ContainerHealth {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Starting => "starting",
            Self::Healthy => "healthy",
            Self::Unhealthy => "unhealthy",
        }
    }
}

fn tcp() -> String {
    "tcp".into()
}

/// A published port.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PortBinding {
    #[serde(default)]
    pub host_ip: Option<String>,
    #[serde(default)]
    pub host_port: Option<u16>,
    pub container_port: u16,
    /// `tcp` or `udp`.
    #[serde(default = "tcp")]
    pub proto: String,
}

impl PortBinding {
    pub fn tcp(host_port: u16, container_port: u16) -> Self {
        Self {
            host_ip: Some("0.0.0.0".into()),
            host_port: Some(host_port),
            container_port,
            proto: "tcp".into(),
        }
    }
}

/// A mount of a container (volume or bind).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ContainerMount {
    /// `volume`, `bind` or `tmpfs`.
    #[serde(rename = "type")]
    pub kind: String,
    /// Volume name or host path.
    pub source: String,
    pub destination: String,
    #[serde(default)]
    pub read_only: bool,
}

pub const COMPOSE_PROJECT_LABEL: &str = "com.docker.compose.project";
pub const COMPOSE_SERVICE_LABEL: &str = "com.docker.compose.service";
pub const COMPOSE_WORKING_DIR_LABEL: &str = "com.docker.compose.project.working_dir";

/// One container as the list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Container {
    /// Full container id.
    pub id: String,
    /// Name without the leading slash.
    pub name: String,
    /// Image reference, e.g. `nginx:1.27`.
    pub image: String,
    pub state: ContainerState,
    /// Docker's status text, e.g. `Up 2 hours`.
    pub status: String,
    pub created: Timestamp,
    #[serde(default)]
    pub ports: Vec<PortBinding>,
    #[serde(default)]
    pub labels: BTreeMap<String, String>,
    /// `com.docker.compose.project`.
    #[serde(default)]
    pub compose_project: Option<String>,
    /// `com.docker.compose.service`.
    #[serde(default)]
    pub compose_service: Option<String>,
    #[serde(default)]
    pub health: ContainerHealth,
    #[serde(default)]
    pub restarts: u32,
    /// Network names.
    #[serde(default)]
    pub networks: Vec<String>,
    #[serde(default)]
    pub mounts: Vec<ContainerMount>,
}

impl Container {
    /// The first 12 characters of the id.
    pub fn short_id(&self) -> &str {
        &self.id[..self.id.len().min(12)]
    }
}

/// What `inspect` adds to a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerDetails {
    pub container: Container,
    pub command: Vec<String>,
    pub entrypoint: Vec<String>,
    pub env: Vec<String>,
    pub working_dir: String,
    #[serde(default)]
    pub ip_address: Option<String>,
    #[serde(default)]
    pub started_at: Option<Timestamp>,
    #[serde(default)]
    pub finished_at: Option<Timestamp>,
    #[serde(default)]
    pub exit_code: Option<i32>,
    pub restart_policy: String,
}

/// A Compose project: the containers that share a `com.docker.compose.project` label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ComposeProject {
    pub name: String,
    pub containers: Vec<Container>,
    /// `com.docker.compose.project.working_dir`, when present.
    pub working_dir: Option<String>,
}

impl ComposeProject {
    pub fn running_count(&self) -> usize {
        self.containers
            .iter()
            .filter(|c| c.state.is_running())
            .count()
    }

    /// Groups containers into Compose projects (sorted by name) and the loose containers (in the given order).
    pub fn group(containers: &[Container]) -> (Vec<ComposeProject>, Vec<Container>) {
        let mut by_project: BTreeMap<String, Vec<Container>> = BTreeMap::new();
        let mut loose = Vec::new();
        for c in containers {
            match &c.compose_project {
                Some(p) => by_project.entry(p.clone()).or_default().push(c.clone()),
                None => loose.push(c.clone()),
            }
        }
        let projects = by_project
            .into_iter()
            .map(|(name, members)| {
                let working_dir = members
                    .first()
                    .and_then(|m| m.labels.get(COMPOSE_WORKING_DIR_LABEL).cloned());
                ComposeProject {
                    name,
                    containers: members,
                    working_dir,
                }
            })
            .collect();
        (projects, loose)
    }
}

/// An action on a container.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ContainerAction {
    Start,
    Stop,
    Restart,
    Kill,
    Pause,
    Unpause,
}

impl ContainerAction {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Kill => "kill",
            Self::Pause => "pause",
            Self::Unpause => "unpause",
        }
    }
}

/// What a Compose project action did to one member (`ProjectMemberResult`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectMemberResult {
    pub id: String,
    pub name: String,
    pub action: String,
    pub outcome: MemberOutcome,
    /// The action actually performed when it differs from the asked one (a paused member of "start" is unpaused).
    #[serde(default)]
    pub performed: Option<String>,
    #[serde(default)]
    pub error: Option<crate::DeskError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MemberOutcome {
    Done,
    Skipped,
    Failed,
}

/// One sample of a container's resource use.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerStats {
    pub container_id: String,
    pub time: Timestamp,
    /// CPU in percent of one CPU (can exceed 100 on several CPUs).
    pub cpu_percent: f64,
    pub memory_bytes: i64,
    pub memory_limit_bytes: i64,
    pub network_rx_bytes: i64,
    pub network_tx_bytes: i64,
    pub block_read_bytes: i64,
    pub block_write_bytes: i64,
    pub pids: u32,
}

impl ContainerStats {
    /// The sum of the samples: one row for a whole target (`container_id` is `total`).
    pub fn total(samples: &[ContainerStats], now: Timestamp) -> ContainerStats {
        ContainerStats {
            container_id: "total".into(),
            time: samples.iter().map(|s| s.time).max().unwrap_or(now),
            cpu_percent: (samples.iter().map(|s| s.cpu_percent).sum::<f64>() * 100.0).round()
                / 100.0,
            memory_bytes: samples.iter().map(|s| s.memory_bytes).sum(),
            memory_limit_bytes: samples.iter().map(|s| s.memory_limit_bytes).sum(),
            network_rx_bytes: samples.iter().map(|s| s.network_rx_bytes).sum(),
            network_tx_bytes: samples.iter().map(|s| s.network_tx_bytes).sum(),
            block_read_bytes: samples.iter().map(|s| s.block_read_bytes).sum(),
            block_write_bytes: samples.iter().map(|s| s.block_write_bytes).sum(),
            pids: samples.iter().map(|s| s.pids).sum(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum LogStream {
    #[default]
    Stdout,
    Stderr,
}

/// One log line of a container or pod.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogLine {
    #[serde(default)]
    pub stream: LogStream,
    #[serde(default)]
    pub time: Option<Timestamp>,
    pub text: String,
}

/// What part of a log to stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogOptions {
    /// Lines from the end to start with; none for all.
    pub tail: Option<u32>,
    /// Keep streaming new lines.
    pub follow: bool,
    pub since: Option<Timestamp>,
    pub timestamps: bool,
}

impl Default for LogOptions {
    fn default() -> Self {
        Self {
            tail: Some(500),
            follow: true,
            since: None,
            timestamps: true,
        }
    }
}

/// An event of the Docker event stream.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerEvent {
    /// `container`, `image`, `volume` or `network`.
    #[serde(rename = "type")]
    pub kind: String,
    /// e.g. `start`, `die`, `destroy`, `create`, `health_status`.
    pub action: String,
    /// The object's id or name.
    pub id: String,
    pub time: Timestamp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FileKind {
    File,
    Directory,
    Symlink,
    Other,
}

/// One entry of a folder inside a container (Files tab).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FileEntry {
    /// Full path inside the container.
    pub path: String,
    pub name: String,
    pub kind: FileKind,
    #[serde(default)]
    pub size: i64,
    #[serde(default)]
    pub modified: Option<Timestamp>,
    /// e.g. `-rw-r--r--`.
    #[serde(default)]
    pub mode: String,
    #[serde(default)]
    pub link_target: Option<String>,
}

/// The direct children of a folder inside a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct FileListing {
    pub entries: Vec<FileEntry>,
    /// The scan stopped early: the list may miss entries.
    #[serde(default)]
    pub truncated: bool,
}

/// Terminal grid size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TerminalSize {
    pub columns: u16,
    pub rows: u16,
}

impl Default for TerminalSize {
    fn default() -> Self {
        Self {
            columns: 80,
            rows: 24,
        }
    }
}

/// A port mapping asked for by New Container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortMapping {
    pub host_port: u16,
    pub container_port: u16,
    #[serde(default = "tcp")]
    pub proto: String,
}

/// A bind mount asked for by New Container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Bind {
    pub source: String,
    pub target: String,
    #[serde(default)]
    pub read_only: bool,
}

/// The New Container sheet's fields (`ContainerCreateSpec`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContainerCreateSpec {
    pub image: String,
    pub platform: Option<String>,
    pub name: Option<String>,
    pub auto_remove: bool,
    pub restart_policy: String,
    pub ports: Vec<PortMapping>,
    pub env: Vec<String>,
    pub binds: Vec<Bind>,
    pub cmd: Vec<String>,
    pub entrypoint: Vec<String>,
    pub working_dir: Option<String>,
    pub privileged: bool,
}

impl ContainerCreateSpec {
    pub fn new(image: impl Into<String>) -> Self {
        Self {
            image: image.into(),
            platform: None,
            name: None,
            auto_remove: false,
            restart_policy: "no".into(),
            ports: vec![],
            env: vec![],
            binds: vec![],
            cmd: vec![],
            entrypoint: vec![],
            working_dir: None,
            privileged: false,
        }
    }
}

/// One step of creating a container.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum ContainerCreateStep {
    Pulling(crate::PullProgress),
    Creating,
    Created { id: String },
}
