//! The methods of protocol 1: names, parameters and results. See `docs/spec-agent.md`.

use desk_model::*;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The protocol version this crate speaks.
pub const PROTOCOL_VERSION: u32 = 1;

pub mod method {
    pub const HELLO: &str = "hello";
    pub const PING: &str = "ping";
    pub const SNAPSHOT: &str = "snapshot";
    pub const EVENTS_SUBSCRIBE: &str = "events.subscribe";
    pub const LOGS_OPEN: &str = "logs.open";
    pub const EXEC_OPEN: &str = "exec.open";
    pub const EXEC_RESIZE: &str = "exec.resize";
    pub const FILES_LIST: &str = "files.list";
    pub const FILES_READ: &str = "files.read";
    pub const OPERATIONS_LIST: &str = "operations.list";
    pub const OPERATIONS_CANCEL: &str = "operations.cancel";
    /// `{request: OpRequest}` to `{id}`: starts a durable operation on the host and answers at once.
    pub const OPERATIONS_START: &str = "operations.start";
    /// The reads of the host's Colima machines (starting, stopping and editing one are `operations.start` with a machine action).
    pub const MACHINES_DETAILS: &str = "machines.details";
    pub const MACHINES_CONFIG: &str = "machines.config";
    pub const MACHINES_USAGE: &str = "machines.usage";
    pub const MACHINES_VERSION: &str = "machines.version";
    pub const MACHINES_LOGS: &str = "machines.logs";
    pub const MACHINES_PROCESS: &str = "machines.process";
    /// Notification, app to agent.
    pub const CHANNEL_CLOSE: &str = "channel.close";
    /// Notification, agent to app.
    pub const CHANNEL_CLOSED: &str = "channel.closed";
}

pub mod capability {
    pub const SNAPSHOT: &str = "snapshot";
    pub const EVENTS: &str = "events";
    pub const LOGS: &str = "logs";
    pub const EXEC: &str = "exec";
    pub const FILES: &str = "files";
    pub const OPERATIONS: &str = "operations";
    pub const DOCKER: &str = "docker";
    pub const KUBE: &str = "kube";
    pub const COLIMA: &str = "colima";
}

/// The target the agent's own Docker engine answers to.
pub const LOCAL_DOCKER: &str = "docker/local";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerInfo {
    pub name: String,
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelloParams {
    pub client: PeerInfo,
    /// Protocol versions the app speaks.
    pub versions: Vec<u32>,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HelloResult {
    /// The version agreed.
    pub version: u32,
    pub agent: PeerInfo,
    pub capabilities: Vec<String>,
    pub host: HostInfo,
}

/// What a host is, and how loaded it is. Every number is optional: a host that cannot say leaves it out.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HostInfo {
    pub name: String,
    pub os: String,
    pub arch: String,
    #[serde(default)]
    pub cpu_count: Option<u32>,
    /// Share of the CPU busy since the previous reading, 0 to 100. None on the first reading.
    #[serde(default)]
    pub cpu_percent: Option<f64>,
    #[serde(default)]
    pub load_average: Option<f64>,
    #[serde(default)]
    pub memory_total_bytes: Option<i64>,
    #[serde(default)]
    pub memory_available_bytes: Option<i64>,
    #[serde(default)]
    pub disk_total_bytes: Option<i64>,
    #[serde(default)]
    pub disk_free_bytes: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct SnapshotParams {
    /// A Kubernetes target to include pods and services of.
    #[serde(default)]
    pub kube: Option<TargetId>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DockerSnapshot {
    pub target: TargetId,
    /// Each part is none when it failed (its error is in [`Snapshot::errors`]) and empty when there is nothing.
    pub containers: Option<Vec<Container>>,
    pub images: Option<Vec<ContainerImage>>,
    pub volumes: Option<Vec<Volume>>,
    pub networks: Option<Vec<Network>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KubeSnapshot {
    pub target: TargetId,
    pub namespaces: Vec<String>,
    pub pods: Vec<Pod>,
    pub services: Vec<KubeService>,
}

/// Everything about a host in one answer. A section or part that failed is `None` and has its error in `errors` (keys: `docker`,
/// `docker.containers`, `docker.images`, `docker.volumes`, `docker.networks`, `kube`, `machines`, `operations`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    pub taken_at: Timestamp,
    pub host: HostInfo,
    #[serde(default)]
    pub docker: Option<DockerSnapshot>,
    #[serde(default)]
    pub kube: Option<KubeSnapshot>,
    #[serde(default)]
    pub machines: Option<Vec<Machine>>,
    #[serde(default)]
    pub operations: Vec<DeskOperation>,
    #[serde(default)]
    pub errors: BTreeMap<String, DeskError>,
}

/// One item of the events channel.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data", rename_all = "snake_case")]
pub enum AgentEvent {
    Docker(ContainerEvent),
    /// The whole queue, sent again at every change.
    Operations(Vec<DeskOperation>),
}

/// What a log or a terminal is of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Source {
    Container {
        id: String,
    },
    Pod {
        namespace: String,
        pod: String,
        #[serde(default)]
        container: Option<String>,
        /// The Kubernetes target (default: the context kubectl would use).
        #[serde(default)]
        target: Option<TargetId>,
    },
    /// A shell in a Colima machine.
    Machine {
        target: TargetId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EventsParams {
    pub channel: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogsParams {
    pub channel: u32,
    pub source: Source,
    #[serde(default)]
    pub options: LogOptions,
    /// A pod's previous container.
    #[serde(default)]
    pub previous: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecParams {
    pub channel: u32,
    pub source: Source,
    #[serde(default)]
    pub command: Vec<String>,
    pub size: TerminalSize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResizeParams {
    pub channel: u32,
    pub size: TerminalSize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ListFilesParams {
    pub id: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadFileParams {
    pub channel: u32,
    pub id: String,
    pub path: String,
    pub max_bytes: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CancelParams {
    pub id: String,
}

/// An operation the app asks the host to run (`operations.start`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OpRequest {
    /// Pull an image into the host's Docker.
    Pull { reference: String },
    /// Remove unused images (`all`: not only the dangling ones).
    PruneImages {
        #[serde(default)]
        all: bool,
    },
    /// A Colima machine action.
    Machine { action: MachineAction },
}

/// A machine action the app asks for.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum MachineAction {
    Start {
        target: TargetId,
    },
    Stop {
        target: TargetId,
        #[serde(default)]
        force: bool,
    },
    Restart {
        target: TargetId,
    },
    Create {
        config: MachineConfig,
    },
    Edit {
        config: MachineConfig,
    },
    Delete {
        target: TargetId,
        #[serde(default)]
        with_data: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StartOperationParams {
    pub request: OpRequest,
}

/// The answer of `operations.start`: the id of the operation, which goes on in the host's queue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StartedOperation {
    pub id: String,
}

/// The parameters of the `machines.*` reads that name a machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MachineParams {
    pub target: TargetId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelParams {
    pub channel: u32,
}

/// `channel.closed`: the agent is done with a channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChannelClosed {
    pub channel: u32,
    #[serde(default)]
    pub error: Option<DeskError>,
    #[serde(default)]
    pub exit_code: Option<i32>,
}

/// The highest version both sides speak, or the error the app shows.
pub fn negotiate(app: &[u32]) -> DeskResult<u32> {
    if app.contains(&PROTOCOL_VERSION) {
        return Ok(PROTOCOL_VERSION);
    }
    let list = app
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    Err(DeskError::new(
        ErrorCode::Unsupported,
        format!("This agent speaks protocol {PROTOCOL_VERSION}, the app {list}"),
    )
    .with_recovery("Upgrade the agent from the host's page"))
}
