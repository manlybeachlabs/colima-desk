//! docker::containers: the `Containers`, `Logs` and `Exec` client traits for a Docker target.
//!
//! Counterpart of `Sources/DeskEngine/Docker/Containers/*.swift` and `ComposeProjectActions.swift`. One [`DockerContainers`] value
//! serves every Docker target it can find an engine for ([`EngineSource`]); the SSH and TLS jobs plug their transports in there.

use super::errors;
use super::http::{decode, escape, query_value, DockerEngine, HttpRequest, ResponseHead};
use super::transport::StreamHandle;
use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use chrono::{DateTime, TimeZone, Utc};
use desk_model::*;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The limit for actions that wait for a container to stop.
const SLOW_ACTION_TIMEOUT: Duration = Duration::from_secs(180);

/// Finds the engine of a Docker target.
pub trait EngineSource: Send + Sync {
    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>>;
}

/// A fixed set of engines by target id (tests, and the app's local targets).
#[derive(Default)]
pub struct StaticEngines(Mutex<HashMap<TargetId, Arc<DockerEngine>>>);

impl StaticEngines {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with(self, target: TargetId, engine: Arc<DockerEngine>) -> Self {
        self.0.lock().unwrap().insert(target, engine);
        self
    }

    pub fn insert(&self, target: TargetId, engine: Arc<DockerEngine>) {
        self.0.lock().unwrap().insert(target, engine);
    }
}

impl EngineSource for StaticEngines {
    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        self.0
            .lock()
            .unwrap()
            .get(target)
            .cloned()
            .ok_or_else(|| DeskError::target_not_found(target))
    }
}

/// Containers, logs and exec of Docker targets.
#[derive(Clone)]
pub struct DockerContainers {
    engines: Arc<dyn EngineSource>,
}

impl DockerContainers {
    pub fn new(engines: Arc<dyn EngineSource>) -> Self {
        Self { engines }
    }

    fn engine(&self, target: &TargetId) -> DeskResult<Arc<DockerEngine>> {
        self.engines.engine(target)
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Payloads (every field optional: engine drift must not break decoding)

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiPort {
    #[serde(rename = "IP")]
    ip: Option<String>,
    #[serde(rename = "PrivatePort")]
    private_port: Option<u16>,
    #[serde(rename = "PublicPort")]
    public_port: Option<u16>,
    #[serde(rename = "Type")]
    kind: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiMount {
    #[serde(rename = "Type")]
    kind: Option<String>,
    #[serde(rename = "Name")]
    name: Option<String>,
    #[serde(rename = "Source")]
    source: Option<String>,
    #[serde(rename = "Destination")]
    destination: Option<String>,
    #[serde(rename = "RW")]
    rw: Option<bool>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiNetwork {
    #[serde(rename = "IPAddress")]
    ip_address: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiHostPort {
    #[serde(rename = "HostIp")]
    host_ip: Option<String>,
    #[serde(rename = "HostPort")]
    host_port: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiNetworks {
    #[serde(rename = "Networks")]
    networks: Option<BTreeMap<String, ApiNetwork>>,
    #[serde(rename = "IPAddress")]
    ip_address: Option<String>,
    #[serde(rename = "Ports")]
    ports: Option<BTreeMap<String, Option<Vec<ApiHostPort>>>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiSummary {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Names")]
    names: Option<Vec<String>>,
    #[serde(rename = "Image")]
    image: Option<String>,
    #[serde(rename = "Created")]
    created: Option<i64>,
    #[serde(rename = "Ports")]
    ports: Option<Vec<ApiPort>>,
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
    #[serde(rename = "State")]
    state: Option<String>,
    #[serde(rename = "Status")]
    status: Option<String>,
    #[serde(rename = "NetworkSettings")]
    network_settings: Option<ApiNetworks>,
    #[serde(rename = "Mounts")]
    mounts: Option<Vec<ApiMount>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiConfig {
    #[serde(rename = "Tty")]
    tty: Option<bool>,
    #[serde(rename = "Image")]
    image: Option<String>,
    #[serde(rename = "Cmd")]
    cmd: Option<Vec<String>>,
    #[serde(rename = "Entrypoint")]
    entrypoint: Option<Vec<String>>,
    #[serde(rename = "Env")]
    env: Option<Vec<String>>,
    #[serde(rename = "WorkingDir")]
    working_dir: Option<String>,
    #[serde(rename = "Labels")]
    labels: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiHealth {
    #[serde(rename = "Status")]
    status: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiState {
    #[serde(rename = "Status")]
    status: Option<String>,
    #[serde(rename = "StartedAt")]
    started_at: Option<String>,
    #[serde(rename = "FinishedAt")]
    finished_at: Option<String>,
    #[serde(rename = "ExitCode")]
    exit_code: Option<i32>,
    #[serde(rename = "Health")]
    health: Option<ApiHealth>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiPolicy {
    #[serde(rename = "Name")]
    name: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiHostConfig {
    #[serde(rename = "RestartPolicy")]
    restart_policy: Option<ApiPolicy>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiInspect {
    #[serde(rename = "Id")]
    id: String,
    #[serde(rename = "Name")]
    name: Option<String>,
    #[serde(rename = "Created")]
    created: Option<String>,
    #[serde(rename = "Config")]
    config: Option<ApiConfig>,
    #[serde(rename = "State")]
    state: Option<ApiState>,
    #[serde(rename = "RestartCount")]
    restart_count: Option<u32>,
    #[serde(rename = "HostConfig")]
    host_config: Option<ApiHostConfig>,
    #[serde(rename = "NetworkSettings")]
    network_settings: Option<ApiNetworks>,
    #[serde(rename = "Mounts")]
    mounts: Option<Vec<ApiMount>>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiActor {
    #[serde(rename = "ID")]
    id: Option<String>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct ApiEvent {
    #[serde(rename = "Type")]
    kind: Option<String>,
    #[serde(rename = "Action")]
    action: Option<String>,
    #[serde(rename = "Actor")]
    actor: Option<ApiActor>,
    #[serde(rename = "timeNano")]
    time_nano: Option<i64>,
    time: Option<i64>,
}

fn parse_state(text: &str) -> ContainerState {
    serde_json::from_value(serde_json::Value::String(text.to_string()))
        .unwrap_or(ContainerState::Created)
}

fn trim_slash(name: &str) -> String {
    name.trim_start_matches('/').to_string()
}

/// Docker writes `0001-01-01T00:00:00Z` for "never".
fn parse_date(text: Option<&str>) -> Option<Timestamp> {
    let text = text?;
    if text.starts_with("0001-") {
        return None;
    }
    DateTime::parse_from_rfc3339(text)
        .ok()
        .map(|d| d.with_timezone(&Utc))
}

fn epoch(seconds: i64) -> Timestamp {
    Utc.timestamp_opt(seconds, 0).single().unwrap_or_default()
}

fn map_mounts(mounts: Option<Vec<ApiMount>>) -> Vec<ContainerMount> {
    mounts
        .unwrap_or_default()
        .into_iter()
        .map(|m| ContainerMount {
            kind: m.kind.unwrap_or_else(|| "volume".into()),
            source: m.name.or(m.source).unwrap_or_default(),
            destination: m.destination.unwrap_or_default(),
            read_only: !m.rw.unwrap_or(true),
        })
        .collect()
}

fn network_names(settings: &Option<ApiNetworks>) -> Vec<String> {
    settings
        .as_ref()
        .and_then(|s| s.networks.as_ref())
        .map(|n| n.keys().cloned().collect())
        .unwrap_or_default()
}

/// Docker's status text carries the health check result: `Up 2 hours (healthy)`, `(unhealthy)`, `(health: starting)`.
pub fn health_from_status(status: &str) -> ContainerHealth {
    if status.contains("(unhealthy)") {
        ContainerHealth::Unhealthy
    } else if status.contains("(healthy)") {
        ContainerHealth::Healthy
    } else if status.contains("(health: starting)") {
        ContainerHealth::Starting
    } else {
        ContainerHealth::None
    }
}

impl ApiSummary {
    fn into_domain(self) -> Container {
        let labels = self.labels.unwrap_or_default();
        let status = self.status.unwrap_or_default();
        let mut seen = BTreeSet::new();
        // The engine lists a published port once per address family (0.0.0.0 and ::); keep the first.
        let ports = self
            .ports
            .unwrap_or_default()
            .into_iter()
            .filter_map(|p| {
                let container = p.private_port?;
                let proto = p.kind.unwrap_or_else(|| "tcp".into());
                if !seen.insert((p.public_port.unwrap_or(0), container, proto.clone())) {
                    return None;
                }
                Some(PortBinding {
                    host_ip: p.public_port.and(p.ip),
                    host_port: p.public_port,
                    container_port: container,
                    proto,
                })
            })
            .collect();
        Container {
            name: trim_slash(
                self.names
                    .as_ref()
                    .and_then(|n| n.first())
                    .map(String::as_str)
                    .unwrap_or(&self.id),
            ),
            image: self.image.unwrap_or_default(),
            state: parse_state(self.state.as_deref().unwrap_or("")),
            created: epoch(self.created.unwrap_or(0)),
            ports,
            compose_project: labels.get(COMPOSE_PROJECT_LABEL).cloned(),
            compose_service: labels.get(COMPOSE_SERVICE_LABEL).cloned(),
            health: health_from_status(&status),
            restarts: 0,
            networks: network_names(&self.network_settings),
            mounts: map_mounts(self.mounts),
            labels,
            status,
            id: self.id,
        }
    }
}

impl ApiInspect {
    fn into_domain(self) -> ContainerDetails {
        let config = self.config.unwrap_or_default();
        let state = self.state.unwrap_or_default();
        let labels = config.labels.clone().unwrap_or_default();
        let mut seen = BTreeSet::new();
        let mut ports = Vec::new();
        if let Some(map) = self
            .network_settings
            .as_ref()
            .and_then(|n| n.ports.as_ref())
        {
            for (key, hosts) in map {
                let mut parts = key.split('/');
                let Some(container) = parts.next().and_then(|p| p.parse::<u16>().ok()) else {
                    continue;
                };
                let proto = parts.next().unwrap_or("tcp").to_string();
                for host in hosts.iter().flatten() {
                    let host_port = host
                        .host_port
                        .as_deref()
                        .and_then(|p| p.parse::<u16>().ok());
                    if !seen.insert((host_port.unwrap_or(0), container, proto.clone())) {
                        continue;
                    }
                    ports.push(PortBinding {
                        host_ip: host.host_ip.clone(),
                        host_port,
                        container_port: container,
                        proto: proto.clone(),
                    });
                }
            }
        }
        let health = match state.health.as_ref().and_then(|h| h.status.as_deref()) {
            Some("starting") => ContainerHealth::Starting,
            Some("healthy") => ContainerHealth::Healthy,
            Some("unhealthy") => ContainerHealth::Unhealthy,
            _ => ContainerHealth::None,
        };
        let address = self
            .network_settings
            .as_ref()
            .and_then(|n| n.ip_address.clone())
            .filter(|a| !a.is_empty())
            .or_else(|| {
                self.network_settings
                    .as_ref()
                    .and_then(|n| n.networks.as_ref())
                    .and_then(|n| {
                        n.values()
                            .filter_map(|v| v.ip_address.clone())
                            .find(|a| !a.is_empty())
                    })
            });
        let container = Container {
            name: trim_slash(self.name.as_deref().unwrap_or(&self.id)),
            image: config.image.clone().unwrap_or_default(),
            state: parse_state(state.status.as_deref().unwrap_or("")),
            status: state.status.clone().unwrap_or_default(),
            created: parse_date(self.created.as_deref()).unwrap_or_else(|| epoch(0)),
            ports,
            compose_project: labels.get(COMPOSE_PROJECT_LABEL).cloned(),
            compose_service: labels.get(COMPOSE_SERVICE_LABEL).cloned(),
            labels,
            health,
            restarts: self.restart_count.unwrap_or(0),
            networks: network_names(&self.network_settings),
            mounts: map_mounts(self.mounts),
            id: self.id,
        };
        ContainerDetails {
            container,
            command: config.cmd.unwrap_or_default(),
            entrypoint: config.entrypoint.unwrap_or_default(),
            env: config.env.unwrap_or_default(),
            working_dir: config
                .working_dir
                .filter(|w| !w.is_empty())
                .unwrap_or_else(|| "/".into()),
            ip_address: address,
            started_at: parse_date(state.started_at.as_deref()),
            finished_at: parse_date(state.finished_at.as_deref()),
            exit_code: state.exit_code,
            restart_policy: self
                .host_config
                .and_then(|h| h.restart_policy)
                .and_then(|p| p.name)
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "no".into()),
        }
    }
}

/// Words for the errors of an action on one container (`DockerErrors.translate`).
fn translate_action_error(error: DeskError, id: &str) -> DeskError {
    let lower = error.message.to_lowercase();
    match error.code {
        ErrorCode::ContainerNotFound => DeskError::new(
            ErrorCode::ContainerNotFound,
            if error.message.is_empty() {
                format!("No container named or numbered {id}")
            } else {
                error.message
            },
        )
        .with_recovery("List the containers to see their names"),
        ErrorCode::InUse => {
            let hint = if lower.contains("paused") {
                "Unpause the container first"
            } else if lower.contains("not running") {
                "Start the container first"
            } else if lower.contains("running") {
                "Stop the container first, or force the removal"
            } else {
                "Check the state of the container, then try again"
            };
            DeskError {
                recovery: Some(hint.into()),
                ..error
            }
        }
        _ => error,
    }
}

fn translate_container_error(error: DeskError, id: &str) -> DeskError {
    match error.code {
        ErrorCode::ContainerNotFound => DeskError::new(
            ErrorCode::ContainerNotFound,
            format!("No container named or numbered {id}"),
        )
        .with_recovery("List the containers to see their names"),
        ErrorCode::InUse => DeskError::new(
            ErrorCode::CommandFailed,
            format!("The container {id} is not running"),
        )
        .with_recovery("Start the container first"),
        _ => error,
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Compose project plan (`ComposeProjectPlan`)

/// Members with dependencies first. Uses `com.docker.compose.depends_on` (`db:service_started:false,redis:...`), and the creation time
/// (Compose creates dependencies first) where no dependency says otherwise.
pub fn start_order(members: &[Container]) -> Vec<Container> {
    // Oldest first; equal times keep the reverse of the list order (the engine lists newest first).
    let mut indexed: Vec<(usize, &Container)> = members.iter().enumerate().collect();
    indexed.sort_by(|(i, a), (j, b)| a.created.cmp(&b.created).then(j.cmp(i)));
    let mut remaining: Vec<Container> = indexed.into_iter().map(|(_, c)| c.clone()).collect();
    let services: BTreeSet<&str> = members
        .iter()
        .filter_map(|c| c.compose_service.as_deref())
        .collect();
    let dependencies = |c: &Container| -> BTreeSet<String> {
        let raw = c
            .labels
            .get("com.docker.compose.depends_on")
            .cloned()
            .unwrap_or_default();
        raw.split(',')
            .filter_map(|d| d.split(':').next())
            .filter(|d| services.contains(d) && Some(*d) != c.compose_service.as_deref())
            .map(String::from)
            .collect()
    };
    let mut placed = Vec::new();
    let mut done: BTreeSet<String> = BTreeSet::new();
    while !remaining.is_empty() {
        // The first member whose dependencies all started; on a cycle, the first one left.
        let index = remaining
            .iter()
            .position(|c| dependencies(c).is_subset(&done))
            .unwrap_or(0);
        let next = remaining.remove(index);
        if let Some(service) = &next.compose_service {
            if !remaining
                .iter()
                .any(|c| c.compose_service.as_ref() == Some(service))
            {
                done.insert(service.clone());
            }
        }
        placed.push(next);
    }
    placed
}

/// The steps of an action: `None` means skip (already in the target state). Stop-like actions put dependents first.
pub fn plan_steps(
    action: ContainerAction,
    members: &[Container],
) -> Vec<(Container, Option<ContainerAction>)> {
    let ordered = start_order(members);
    let pick = |c: &Container| -> Option<ContainerAction> {
        match action {
            ContainerAction::Start => {
                if c.state.is_running() {
                    None
                } else if c.state == ContainerState::Paused {
                    Some(ContainerAction::Unpause)
                } else {
                    Some(ContainerAction::Start)
                }
            }
            ContainerAction::Unpause => (c.state == ContainerState::Paused).then_some(action),
            ContainerAction::Restart => Some(action),
            ContainerAction::Stop => {
                (c.state.is_running() || c.state == ContainerState::Paused).then_some(action)
            }
            ContainerAction::Kill => c.state.is_running().then_some(action),
            ContainerAction::Pause => (c.state == ContainerState::Running).then_some(action),
        }
    };
    let forward = matches!(
        action,
        ContainerAction::Start | ContainerAction::Unpause | ContainerAction::Restart
    );
    let mut steps: Vec<_> = ordered
        .into_iter()
        .map(|c| {
            let a = pick(&c);
            (c, a)
        })
        .collect();
    if !forward {
        steps.reverse();
    }
    steps
}

fn no_project(name: &str) -> DeskError {
    DeskError::new(
        ErrorCode::ContainerNotFound,
        format!("No Compose project named {name}"),
    )
    .with_recovery("Check the name in the list of Compose projects")
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Streams

/// Runs `work` on its own thread with a bounded channel: the executor-neutral way to feed an [`EventStream`]. The work ends, and drops
/// whatever it holds (a connection), as soon as the receiver is dropped.
fn spawn_stream<T, Fut>(
    make: impl FnOnce(Sender<DeskResult<T>>) -> Fut + Send + 'static,
) -> Receiver<DeskResult<T>>
where
    T: Send + 'static,
    Fut: Future<Output = DeskResult<()>>,
{
    let (tx, rx) = async_channel::bounded(1024);
    std::thread::spawn(move || {
        async_io::block_on(async move {
            let closed = tx.clone();
            let work = async {
                if let Err(error) = make(tx.clone()).await {
                    let _ = tx.send(Err(error)).await;
                }
            };
            futures_lite::future::or(work, async {
                closed.closed().await;
            })
            .await;
        });
    });
    rx
}

/// Splits Docker's multiplexed stream (non-TTY attach and logs) into frames: an 8-byte header `[stream, 0, 0, 0, size (big-endian)]`,
/// where stream is 0 (stdin), 1 (stdout) or 2 (stderr).
#[derive(Default)]
pub struct MultiplexedDemuxer {
    buffer: Vec<u8>,
}

impl MultiplexedDemuxer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn feed(&mut self, bytes: &[u8]) -> DeskResult<Vec<(LogStream, Vec<u8>)>> {
        self.buffer.extend_from_slice(bytes);
        let mut frames = Vec::new();
        let mut offset = 0;
        while self.buffer.len() - offset >= 8 {
            let stream = self.buffer[offset];
            if stream > 2 {
                return Err(errors::invalid_response(&format!(
                    "bad multiplexed stream header {stream}"
                )));
            }
            let size = u32::from_be_bytes(self.buffer[offset + 4..offset + 8].try_into().unwrap())
                as usize;
            if self.buffer.len() - offset - 8 < size {
                break;
            }
            let start = offset + 8;
            frames.push((
                if stream == 2 {
                    LogStream::Stderr
                } else {
                    LogStream::Stdout
                },
                self.buffer[start..start + size].to_vec(),
            ));
            offset = start + size;
        }
        self.buffer.drain(..offset);
        Ok(frames)
    }

    /// Bytes of an incomplete frame still buffered.
    pub fn pending(&self) -> usize {
        self.buffer.len()
    }
}

/// Turns byte chunks into log lines, one partial-line buffer per stream.
pub struct LogLineAssembler {
    partial: HashMap<bool, Vec<u8>>,
    parses_timestamps: bool,
    /// Lines longer than this are split, so a missing newline cannot grow memory without bound.
    max_line_bytes: usize,
}

impl LogLineAssembler {
    pub fn new(parses_timestamps: bool) -> Self {
        Self {
            partial: HashMap::new(),
            parses_timestamps,
            max_line_bytes: 64 * 1024,
        }
    }

    pub fn with_max_line_bytes(mut self, max: usize) -> Self {
        self.max_line_bytes = max;
        self
    }

    pub fn feed(&mut self, bytes: &[u8], stream: LogStream) -> Vec<LogLine> {
        let key = stream == LogStream::Stderr;
        let mut buffer = self.partial.remove(&key).unwrap_or_default();
        buffer.extend_from_slice(bytes);
        let mut lines = Vec::new();
        let mut line_start = 0;
        for index in 0..buffer.len() {
            if buffer[index] == b'\n' {
                lines.push(self.make_line(&buffer[line_start..index], stream));
                line_start = index + 1;
            } else if index - line_start + 1 >= self.max_line_bytes {
                lines.push(self.make_line(&buffer[line_start..=index], stream));
                line_start = index + 1;
            }
        }
        self.partial.insert(key, buffer[line_start..].to_vec());
        lines
    }

    /// The buffered partial lines (call at the end of the stream).
    pub fn flush(&mut self) -> Vec<LogLine> {
        let mut lines = Vec::new();
        for (key, stream) in [(false, LogStream::Stdout), (true, LogStream::Stderr)] {
            if let Some(rest) = self.partial.remove(&key) {
                if !rest.is_empty() {
                    lines.push(self.make_line(&rest, stream));
                }
            }
        }
        lines
    }

    fn make_line(&self, bytes: &[u8], stream: LogStream) -> LogLine {
        let mut content = bytes;
        if content.last() == Some(&b'\r') {
            content = &content[..content.len() - 1];
        }
        let mut time = None;
        if self.parses_timestamps {
            if let Some(space) = content.iter().position(|b| *b == b' ') {
                if let Ok(prefix) = std::str::from_utf8(&content[..space]) {
                    if let Ok(date) = DateTime::parse_from_rfc3339(prefix) {
                        time = Some(date.with_timezone(&Utc));
                        content = &content[space + 1..];
                    }
                }
            }
        }
        LogLine {
            stream,
            time,
            text: String::from_utf8_lossy(content).into_owned(),
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Containers

#[async_trait]
impl Containers for DockerContainers {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Container>> {
        let engine = self.engine(target)?;
        let all: Vec<ApiSummary> = engine.get_json("/containers/json?all=1").await?;
        Ok(all.into_iter().map(ApiSummary::into_domain).collect())
    }

    async fn inspect(&self, target: &TargetId, id: &str) -> DeskResult<ContainerDetails> {
        let engine = self.engine(target)?;
        let inspected: ApiInspect = engine
            .get_json(&format!("/containers/{}/json", escape(id)))
            .await
            .map_err(|e| translate_action_error(e, id))?;
        Ok(inspected.into_domain())
    }

    async fn act(&self, target: &TargetId, id: &str, action: ContainerAction) -> DeskResult<()> {
        let engine = self.engine(target)?;
        perform(&engine, id, action).await
    }

    async fn kill_signal(&self, target: &TargetId, id: &str, signal: &str) -> DeskResult<()> {
        let engine = self.engine(target)?;
        let path = format!(
            "/containers/{}/kill?signal={}",
            escape(id),
            query_value(signal)
        );
        engine
            .send("POST", &path, None, &[200, 204], None)
            .await
            .map_err(|e| translate_action_error(e, id))?;
        Ok(())
    }

    async fn project_action(
        &self,
        target: &TargetId,
        project: &str,
        action: ContainerAction,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        let engine = self.engine(target)?;
        let members = project_members(&engine, project).await?;
        let mut results = Vec::new();
        for (member, step) in plan_steps(action, &members) {
            let result = |outcome, performed, error| ProjectMemberResult {
                id: member.id.clone(),
                name: member.name.clone(),
                action: action.as_str().into(),
                outcome,
                performed,
                error,
            };
            let Some(todo) = step else {
                results.push(result(MemberOutcome::Skipped, None, None));
                continue;
            };
            match perform(&engine, &member.id, todo).await {
                Ok(()) => results.push(result(
                    MemberOutcome::Done,
                    (todo != action).then(|| todo.as_str().to_string()),
                    None,
                )),
                Err(error) => results.push(result(MemberOutcome::Failed, None, Some(error))),
            }
        }
        Ok(results)
    }

    async fn remove_project(
        &self,
        target: &TargetId,
        project: &str,
        force: bool,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        let engine = self.engine(target)?;
        let members = project_members(&engine, project).await?;
        let mut results = Vec::new();
        for member in start_order(&members).into_iter().rev() {
            let outcome = remove_one(&engine, &member.id, force).await;
            results.push(ProjectMemberResult {
                id: member.id.clone(),
                name: member.name.clone(),
                action: "remove".into(),
                outcome: if outcome.is_ok() {
                    MemberOutcome::Done
                } else {
                    MemberOutcome::Failed
                },
                performed: None,
                error: outcome.err(),
            });
        }
        Ok(results)
    }

    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        let engine = self.engine(target)?;
        remove_one(&engine, id, force).await
    }

    async fn events(&self, target: &TargetId) -> DeskResult<EventStream<ContainerEvent>> {
        let engine = self.engine(target)?;
        let mut response = engine.stream("GET", "/events").await?;
        Ok(spawn_stream(move |tx| async move {
            let mut buffer: Vec<u8> = Vec::new();
            while let Some(bytes) = response.body.next().await? {
                buffer.extend_from_slice(&bytes);
                while let Some(newline) = buffer.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = buffer.drain(..=newline).collect();
                    let Ok(event) = serde_json::from_slice::<ApiEvent>(&line) else {
                        continue; // not JSON: skip the line
                    };
                    let time = event
                        .time_nano
                        .map(|n| Utc.timestamp_nanos(n))
                        .or_else(|| event.time.map(epoch))
                        .unwrap_or_else(Utc::now);
                    let event = ContainerEvent {
                        kind: event.kind.unwrap_or_default(),
                        action: event.action.unwrap_or_default(),
                        id: event.actor.and_then(|a| a.id).unwrap_or_default(),
                        time,
                    };
                    if tx.send(Ok(event)).await.is_err() {
                        return Ok(());
                    }
                }
            }
            Ok(())
        }))
    }

    async fn create(
        &self,
        target: &TargetId,
        spec: ContainerCreateSpec,
    ) -> DeskResult<EventStream<ContainerCreateStep>> {
        let engine = self.engine(target)?;
        Ok(spawn_stream(move |tx| async move {
            if !has_image(&engine, &spec.image).await? {
                pull(&engine, &spec.image, spec.platform.as_deref(), &tx).await?;
            }
            if tx.send(Ok(ContainerCreateStep::Creating)).await.is_err() {
                return Ok(());
            }
            let id = create_container(&engine, &spec).await?;
            let _ = tx.send(Ok(ContainerCreateStep::Created { id })).await;
            Ok(())
        }))
    }

    async fn exposed_ports(&self, target: &TargetId, image: &str) -> DeskResult<Vec<PortMapping>> {
        let engine = self.engine(target)?;
        let response = engine
            .send(
                "GET",
                &format!("/images/{}/json", escape(image)),
                None,
                &[200, 404],
                None,
            )
            .await?;
        if response.head.status != 200 {
            return Ok(vec![]);
        }
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Body {
            #[serde(rename = "Config")]
            config: Option<Config>,
        }
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Config {
            #[serde(rename = "ExposedPorts")]
            exposed: Option<BTreeMap<String, serde_json::Value>>,
        }
        let body: Body = decode(&response.body, "image inspect")?;
        let keys: Vec<String> = body
            .config
            .and_then(|c| c.exposed)
            .map(|e| e.into_keys().collect())
            .unwrap_or_default();
        Ok(port_mappings(&keys))
    }
}

/// `["80/tcp", "53/udp"]` becomes mappings sorted by port, host port = container port.
pub fn port_mappings(keys: &[String]) -> Vec<PortMapping> {
    let mut mappings: Vec<PortMapping> = keys
        .iter()
        .filter_map(|key| {
            let mut parts = key.split('/');
            let port = parts.next()?.parse::<u16>().ok()?;
            Some(PortMapping {
                host_port: port,
                container_port: port,
                proto: parts.next().unwrap_or("tcp").to_string(),
            })
        })
        .collect();
    mappings.sort_by(|a, b| (a.container_port, &a.proto).cmp(&(b.container_port, &b.proto)));
    mappings
}

async fn perform(engine: &DockerEngine, id: &str, action: ContainerAction) -> DeskResult<()> {
    // 304: already in that state. Stop and restart wait for the container's own stop timeout.
    let slow = matches!(action, ContainerAction::Stop | ContainerAction::Restart);
    engine
        .send(
            "POST",
            &format!("/containers/{}/{}", escape(id), action.as_str()),
            None,
            &[200, 204, 304],
            slow.then_some(SLOW_ACTION_TIMEOUT),
        )
        .await
        .map_err(|e| translate_action_error(e, id))?;
    Ok(())
}

async fn remove_one(engine: &DockerEngine, id: &str, force: bool) -> DeskResult<()> {
    engine
        .send(
            "DELETE",
            &format!("/containers/{}?force={}", escape(id), u8::from(force)),
            None,
            &[200, 204],
            Some(SLOW_ACTION_TIMEOUT),
        )
        .await
        .map_err(|e| translate_action_error(e, id))?;
    Ok(())
}

async fn project_members(engine: &DockerEngine, project: &str) -> DeskResult<Vec<Container>> {
    let all: Vec<ApiSummary> = engine.get_json("/containers/json?all=1").await?;
    let members: Vec<Container> = all
        .into_iter()
        .map(ApiSummary::into_domain)
        .filter(|c| c.compose_project.as_deref() == Some(project))
        .collect();
    if members.is_empty() {
        return Err(no_project(project));
    }
    Ok(members)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Create and pull

const PULL_RECOVERY: &str = "Check the name and the tag. Private registries need a sign-in, which Colima Desk does not support in v0.1";

async fn has_image(engine: &DockerEngine, image: &str) -> DeskResult<bool> {
    let response = engine
        .send(
            "GET",
            &format!("/images/{}/json", escape(image)),
            None,
            &[200, 404],
            None,
        )
        .await?;
    Ok(response.head.status == 200)
}

/// `[registry/]repository[:tag][@digest]` split into the parts of a pull (`fromImage`, `tag`); `None` for an empty or malformed
/// reference. An empty tag would pull every tag of the repository, so `latest` is sent when none was given.
pub fn pull_parameters(reference: &str) -> Option<(String, String)> {
    let mut rest = reference.trim();
    if rest.is_empty() || rest.chars().any(|c| c.is_whitespace()) {
        return None;
    }
    let mut digest = None;
    if let Some((before, value)) = rest.split_once('@') {
        let (algorithm, hex) = value.split_once(':')?;
        if algorithm.is_empty()
            || hex.len() < 32
            || !hex.chars().all(|c| c.is_ascii_hexdigit())
            || !algorithm
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "+._-".contains(c))
        {
            return None;
        }
        digest = Some(value.to_string());
        rest = before;
    }
    let mut tag = None;
    let last_slash = rest.rfind('/');
    if let Some(colon) = rest.rfind(':') {
        if last_slash.is_none_or(|s| colon > s) {
            let value = &rest[colon + 1..];
            let valid = !value.is_empty()
                && value.len() <= 128
                && !value.starts_with(['.', '-'])
                && value
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c));
            if !valid {
                return None;
            }
            tag = Some(value.to_string());
            rest = &rest[..colon];
        }
    }
    // Repository: lowercase path components; a first component with a dot or a port, or `localhost`, is a registry host.
    let mut components: Vec<&str> = rest.split('/').collect();
    if components.iter().any(|c| c.is_empty()) {
        return None;
    }
    if components.len() > 1
        && (components[0].contains('.')
            || components[0].contains(':')
            || components[0] == "localhost")
    {
        components.remove(0);
    }
    let component_ok = |c: &&str| {
        !c.starts_with(['.', '_', '-'])
            && !c.ends_with(['.', '_', '-'])
            && c.chars()
                .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || "._-".contains(ch))
    };
    if !components.iter().all(component_ok) {
        return None;
    }
    Some((
        rest.to_string(),
        digest.or(tag).unwrap_or_else(|| "latest".into()),
    ))
}

fn pull_error(message: &str) -> DeskError {
    let lower = message.to_lowercase();
    if lower.contains("not found")
        || lower.contains("does not exist")
        || lower.contains("access denied")
        || lower.contains("manifest unknown")
    {
        DeskError::new(ErrorCode::ImageNotFound, message).with_recovery(PULL_RECOVERY)
    } else {
        DeskError::new(ErrorCode::CommandFailed, message)
    }
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PullDetail {
    current: Option<i64>,
    total: Option<i64>,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct PullLine {
    id: Option<String>,
    status: Option<String>,
    error: Option<String>,
    #[serde(rename = "progressDetail")]
    progress_detail: Option<PullDetail>,
}

/// A pull message: a progress line, or an error the engine reported inside the stream.
#[derive(Debug, PartialEq, Eq)]
pub enum PullMessage {
    Progress(PullProgress),
    Error(String),
}

/// Splits the pull stream into messages: one JSON object per line, lines end in CRLF, and network chunks split lines anywhere.
#[derive(Default)]
pub struct PullDecoder {
    buffer: Vec<u8>,
}

impl PullDecoder {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<PullMessage> {
        self.buffer.extend_from_slice(bytes);
        let mut messages = Vec::new();
        while let Some(newline) = self.buffer.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.buffer.drain(..=newline).collect();
            messages.extend(Self::decode(&line));
        }
        messages
    }

    pub fn flush(&mut self) -> Vec<PullMessage> {
        let rest = std::mem::take(&mut self.buffer);
        Self::decode(&rest).into_iter().collect()
    }

    fn decode(line: &[u8]) -> Option<PullMessage> {
        let mut line = line;
        while matches!(line.last(), Some(b'\n' | b'\r')) {
            line = &line[..line.len() - 1];
        }
        if line.is_empty() {
            return None;
        }
        let parsed: PullLine = serde_json::from_slice(line).ok()?;
        if let Some(error) = parsed.error {
            return Some(PullMessage::Error(error));
        }
        let status = parsed.status?;
        // "Pulling from library/redis" carries the tag as id: that is an overall line, not a layer.
        let is_layer = parsed.id.is_some() && !status.starts_with("Pulling from");
        let detail = parsed.progress_detail.unwrap_or_default();
        Some(PullMessage::Progress(PullProgress {
            layer: if is_layer { parsed.id } else { None },
            status,
            current_bytes: detail.current,
            total_bytes: detail.total.filter(|t| *t > 0),
        }))
    }
}

async fn pull(
    engine: &DockerEngine,
    image: &str,
    platform: Option<&str>,
    tx: &Sender<DeskResult<ContainerCreateStep>>,
) -> DeskResult<()> {
    let Some((from_image, tag)) = pull_parameters(image) else {
        return Err(
            DeskError::invalid_input(format!("“{image}” is not a valid image name"))
                .with_recovery("Use a name like nginx:latest or ghcr.io/owner/app:1.0"),
        );
    };
    let mut target = format!(
        "/images/create?fromImage={}&tag={}",
        query_value(&from_image),
        query_value(&tag)
    );
    if let Some(platform) = platform {
        target.push_str(&format!("&platform={}", query_value(platform)));
    }
    let mut response = engine.stream("POST", &target).await.map_err(|e| {
        if matches!(
            e.code,
            ErrorCode::ContainerNotFound | ErrorCode::ImageNotFound | ErrorCode::PermissionDenied
        ) {
            DeskError::new(ErrorCode::ImageNotFound, e.message).with_recovery(PULL_RECOVERY)
        } else {
            e
        }
    })?;
    let mut decoder = PullDecoder::default();
    loop {
        let next = response.body.next().await?;
        let finished = next.is_none();
        let messages = match next {
            Some(bytes) => decoder.feed(&bytes),
            None => decoder.flush(),
        };
        for message in messages {
            match message {
                PullMessage::Error(text) => return Err(pull_error(&text)),
                PullMessage::Progress(p) => {
                    if tx.send(Ok(ContainerCreateStep::Pulling(p))).await.is_err() {
                        return Ok(());
                    }
                }
            }
        }
        if finished {
            return Ok(());
        }
    }
}

async fn create_container(engine: &DockerEngine, spec: &ContainerCreateSpec) -> DeskResult<String> {
    let mut target = "/containers/create".to_string();
    let mut query = Vec::new();
    if let Some(name) = spec.name.as_deref().filter(|n| !n.is_empty()) {
        query.push(format!("name={}", query_value(name)));
    }
    if let Some(platform) = &spec.platform {
        query.push(format!("platform={}", query_value(platform)));
    }
    if !query.is_empty() {
        target.push('?');
        target.push_str(&query.join("&"));
    }
    let response = engine
        .post_json(&target, &create_body(spec), &[201])
        .await
        .map_err(|e| match e.code {
            ErrorCode::InUse => DeskError::new(
                ErrorCode::InUse,
                format!(
                    "A container named {} already exists",
                    spec.name.as_deref().unwrap_or("")
                ),
            )
            .with_recovery("Pick another name, or leave it empty"),
            ErrorCode::ContainerNotFound | ErrorCode::ImageNotFound => {
                DeskError::new(ErrorCode::ImageNotFound, e.message).with_recovery(PULL_RECOVERY)
            }
            _ => e,
        })?;
    #[derive(Deserialize)]
    struct Created {
        #[serde(rename = "Id")]
        id: String,
    }
    Ok(decode::<Created>(&response.body, "container create")?.id)
}

/// The create body, with the Engine API's keys (only what the spec sets; the engine fills the rest from the image).
pub fn create_body(spec: &ContainerCreateSpec) -> serde_json::Value {
    use serde_json::{json, Map, Value};
    let mut exposed = Map::new();
    let mut bindings: BTreeMap<String, Vec<Value>> = BTreeMap::new();
    for port in &spec.ports {
        let key = format!("{}/{}", port.container_port, port.proto);
        exposed.insert(key.clone(), json!({}));
        bindings
            .entry(key)
            .or_default()
            .push(json!({ "HostPort": port.host_port.to_string() }));
    }
    let mut host = Map::new();
    host.insert("AutoRemove".into(), json!(spec.auto_remove));
    // Docker refuses AutoRemove with a restart policy: Remove after stop wins.
    let policy = if spec.auto_remove {
        "no"
    } else {
        spec.restart_policy.as_str()
    };
    host.insert("RestartPolicy".into(), json!({ "Name": policy }));
    host.insert("Privileged".into(), json!(spec.privileged));
    if !bindings.is_empty() {
        host.insert("PortBindings".into(), json!(bindings));
    }
    if !spec.binds.is_empty() {
        let binds: Vec<String> = spec
            .binds
            .iter()
            .map(|b| {
                format!(
                    "{}:{}{}",
                    b.source,
                    b.target,
                    if b.read_only { ":ro" } else { "" }
                )
            })
            .collect();
        host.insert("Binds".into(), json!(binds));
    }
    let mut body = Map::new();
    body.insert("Image".into(), json!(spec.image));
    if !spec.env.is_empty() {
        body.insert("Env".into(), json!(spec.env));
    }
    if !spec.cmd.is_empty() {
        body.insert("Cmd".into(), json!(spec.cmd));
    }
    if !spec.entrypoint.is_empty() {
        body.insert("Entrypoint".into(), json!(spec.entrypoint));
    }
    if let Some(dir) = spec.working_dir.as_deref().filter(|d| !d.is_empty()) {
        body.insert("WorkingDir".into(), json!(dir));
    }
    if !exposed.is_empty() {
        body.insert("ExposedPorts".into(), Value::Object(exposed));
    }
    body.insert("HostConfig".into(), Value::Object(host));
    Value::Object(body)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Logs

#[async_trait]
impl Logs for DockerContainers {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        options: LogOptions,
    ) -> DeskResult<EventStream<LogLine>> {
        let engine = self.engine(target)?;
        let mut query = format!(
            "follow={}&stdout=1&stderr=1&timestamps={}",
            u8::from(options.follow),
            u8::from(options.timestamps)
        );
        query.push_str(&format!(
            "&tail={}",
            options.tail.map_or("all".to_string(), |t| t.to_string())
        ));
        if let Some(since) = options.since {
            query.push_str(&format!(
                "&since={}.{:09}",
                since.timestamp(),
                since.timestamp_subsec_nanos()
            ));
        }
        let suffix = format!("/containers/{}/logs?{query}", escape(id));
        let response = engine
            .stream("GET", &suffix)
            .await
            .map_err(|e| translate_container_error(e, id))?;
        let multiplexed = is_multiplexed(&engine, &response.head, id).await?;
        let mut body = response.body;
        let timestamps = options.timestamps;
        Ok(spawn_stream(move |tx| async move {
            let mut demuxer = MultiplexedDemuxer::new();
            let mut assembler = LogLineAssembler::new(timestamps);
            while let Some(bytes) = body.next().await? {
                let lines = if multiplexed {
                    let mut lines = Vec::new();
                    for (stream, payload) in demuxer.feed(&bytes)? {
                        lines.extend(assembler.feed(&payload, stream));
                    }
                    lines
                } else {
                    assembler.feed(&bytes, LogStream::Stdout)
                };
                for line in lines {
                    if tx.send(Ok(line)).await.is_err() {
                        return Ok(());
                    }
                }
            }
            for line in assembler.flush() {
                if tx.send(Ok(line)).await.is_err() {
                    break;
                }
            }
            Ok(())
        }))
    }

    async fn pod(
        &self,
        target: &TargetId,
        _namespace: &str,
        _pod: &str,
        _container: Option<&str>,
        _tail: Option<u32>,
        _previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        Err(DeskError::unsupported("Pod logs", target.as_str()))
    }
}

async fn is_multiplexed(engine: &DockerEngine, head: &ResponseHead, id: &str) -> DeskResult<bool> {
    let content_type = head.headers.get("Content-Type").unwrap_or("");
    if content_type.contains("multiplexed-stream") {
        return Ok(true);
    }
    if content_type.contains("raw-stream") {
        return Ok(false);
    }
    // Engines before API 1.42 send no stream content type; a TTY container's logs are raw.
    let inspected: ApiInspect = engine
        .get_json(&format!("/containers/{}/json", escape(id)))
        .await?;
    Ok(!inspected.config.and_then(|c| c.tty).unwrap_or(false))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Exec

#[async_trait]
impl Exec for DockerContainers {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        command: &[String],
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let engine = self.engine(target)?;
        let console = [size.rows.max(1), size.columns.max(1)];
        let create_body = serde_json::json!({
            "AttachStdin": true, "AttachStdout": true, "AttachStderr": true, "Tty": true,
            "Cmd": command,
            "Env": ["TERM=xterm-256color", "COLORTERM=truecolor"],
            "ConsoleSize": console,
        });
        let created = engine
            .post_json(
                &format!("/containers/{}/exec", escape(id)),
                &create_body,
                &[201],
            )
            .await
            .map_err(|e| translate_action_error(e, id))?;
        #[derive(Deserialize)]
        struct Created {
            #[serde(rename = "Id")]
            id: String,
        }
        let exec_id = decode::<Created>(&created.body, "exec create")?.id;
        let start_body = serde_json::to_vec(
            &serde_json::json!({ "Detach": false, "Tty": true, "ConsoleSize": console }),
        )
        .expect("json");
        let request = HttpRequest::new(
            "POST",
            engine
                .path(&format!("/exec/{}/start", escape(&exec_id)))
                .await?,
        )
        .with_header("Content-Type", "application/json")
        .with_body(start_body);
        let hijacked = engine.http.upgrade(&request).await?;
        let (tx, rx) = async_channel::bounded::<Vec<u8>>(256);
        let reader = hijacked.stream.clone();
        let initial = hijacked.initial;
        std::thread::spawn(move || {
            async_io::block_on(async move {
                let closed = tx.clone();
                let work = async {
                    if !initial.is_empty() && tx.send(initial).await.is_err() {
                        return;
                    }
                    while let Ok(Some(bytes)) = reader.receive().await {
                        if tx.send(bytes).await.is_err() {
                            break;
                        }
                    }
                    reader.close();
                };
                futures_lite::future::or(work, async {
                    closed.closed().await;
                })
                .await;
            });
        });
        Ok(Arc::new(DockerExecSession {
            exec_id,
            engine,
            stream: hijacked.stream,
            output: rx,
        }))
    }

    async fn machine(
        &self,
        target: &TargetId,
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Err(DeskError::unsupported("A machine shell", target.as_str()))
    }

    async fn pod(
        &self,
        target: &TargetId,
        _namespace: &str,
        _pod: &str,
        _container: Option<&str>,
        _size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        Err(DeskError::unsupported("A pod shell", target.as_str()))
    }
}

/// An interactive exec session over a hijacked Engine API connection. With `Tty: true` the stream is raw in both directions.
struct DockerExecSession {
    exec_id: String,
    engine: Arc<DockerEngine>,
    stream: StreamHandle,
    output: Receiver<Vec<u8>>,
}

#[async_trait]
impl TerminalSession for DockerExecSession {
    fn output(&self) -> Receiver<Vec<u8>> {
        self.output.clone()
    }

    async fn write(&self, bytes: &[u8]) -> DeskResult<()> {
        self.stream.send(bytes).await
    }

    async fn resize(&self, size: TerminalSize) -> DeskResult<()> {
        self.engine
            .send(
                "POST",
                &format!(
                    "/exec/{}/resize?h={}&w={}",
                    escape(&self.exec_id),
                    size.rows.max(1),
                    size.columns.max(1)
                ),
                None,
                &[200, 201],
                None,
            )
            .await?;
        Ok(())
    }

    async fn exit_code(&self) -> Option<i32> {
        #[derive(Deserialize, Default)]
        #[serde(default)]
        struct Inspect {
            #[serde(rename = "Running")]
            running: Option<bool>,
            #[serde(rename = "ExitCode")]
            exit_code: Option<i32>,
        }
        let state: Inspect = self
            .engine
            .get_json(&format!("/exec/{}/json", escape(&self.exec_id)))
            .await
            .ok()?;
        if state.running == Some(false) {
            state.exit_code
        } else {
            None
        }
    }

    async fn close(&self) {
        self.stream.close();
    }
}

impl Drop for DockerExecSession {
    fn drop(&mut self) {
        self.stream.close();
    }
}
