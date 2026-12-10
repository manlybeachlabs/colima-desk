//! [`FakeAgent`]: an agent that answers every method from canned data, for the app's tests and for the protocol's own. Behind
//! [`crate::server::serve`] it is a whole agent on a [`crate::pipe`]; its handles let a test push an event or a log line and see whether a
//! source was stopped.

use crate::api::*;
use crate::server::Agent;
use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use chrono::TimeZone;
use desk_model::*;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// A file of the fake's container that is long enough to need several data frames.
pub const BIG_FILE: &str = "/var/big.bin";

#[derive(Default)]
struct Shared {
    events: Vec<Sender<DeskResult<AgentEvent>>>,
    logs: Vec<Sender<DeskResult<LogLine>>>,
    last_size: Option<TerminalSize>,
    terminals_closed: usize,
    started: Vec<OpRequest>,
}

#[derive(Clone, Default)]
pub struct FakeAgent {
    shared: Arc<Mutex<Shared>>,
}

pub fn fake_time() -> Timestamp {
    chrono::Utc.with_ymd_and_hms(2026, 12, 10, 8, 0, 0).unwrap()
}

/// The content of a file of the fake container: `len` bytes counting 0..=250 over and over.
pub fn fake_file(path: &str) -> Vec<u8> {
    let len = if path == BIG_FILE { 200_000 } else { 11 };
    if path == "/etc/motd" {
        return b"hello fake\n".to_vec();
    }
    (0..len).map(|i| (i % 251) as u8).collect()
}

impl FakeAgent {
    pub fn new() -> Self {
        Self::default()
    }

    /// The snapshot every call returns (the clock aside).
    pub fn canned_snapshot() -> Snapshot {
        let created = fake_time();
        let container = |id: &str, name: &str, state: ContainerState, status: &str| Container {
            id: id.into(),
            name: name.into(),
            image: "nginx:1.27".into(),
            state,
            status: status.into(),
            created,
            ports: Vec::new(),
            labels: BTreeMap::new(),
            compose_project: None,
            compose_service: None,
            health: ContainerHealth::default(),
            restarts: 0,
            networks: vec!["bridge".into()],
            mounts: Vec::new(),
        };
        Snapshot {
            taken_at: created,
            host: Self::host_info(),
            docker: Some(DockerSnapshot {
                target: TargetId::new(LOCAL_DOCKER),
                containers: Some(vec![
                    container(
                        &"a".repeat(64),
                        "web",
                        ContainerState::Running,
                        "Up 2 hours",
                    ),
                    container(
                        &"b".repeat(64),
                        "db",
                        ContainerState::Exited,
                        "Exited (0) 3 hours ago",
                    ),
                ]),
                images: Some(vec![ContainerImage {
                    id: format!("sha256:{}", "c".repeat(64)),
                    tags: vec!["nginx:1.27".into()],
                    size_bytes: 187_000_000,
                    created,
                    containers: 2,
                    architecture: "arm64".into(),
                }]),
                volumes: Some(vec![Volume {
                    name: "pgdata".into(),
                    driver: "local".into(),
                    mountpoint: "/var/lib/docker/volumes/pgdata/_data".into(),
                    created,
                    size_bytes: Some(52_000_000),
                    used_by: vec!["db".into()],
                    labels: BTreeMap::new(),
                }]),
                networks: Some(vec![Network {
                    id: "d".repeat(64),
                    name: "bridge".into(),
                    driver: "bridge".into(),
                    scope: "local".into(),
                    subnet: Some("172.17.0.0/16".into()),
                    gateway: Some("172.17.0.1".into()),
                    is_internal: false,
                    containers: vec!["web".into()],
                    created,
                    labels: BTreeMap::new(),
                }]),
            }),
            kube: None,
            machines: None,
            operations: Vec::new(),
            errors: BTreeMap::new(),
        }
    }

    pub fn host_info() -> HostInfo {
        HostInfo {
            name: "fake-host".into(),
            os: "linux".into(),
            arch: "x86_64".into(),
            cpu_count: Some(4),
            cpu_percent: Some(12.5),
            load_average: Some(0.4),
            memory_total_bytes: Some(8 << 30),
            memory_available_bytes: Some(5 << 30),
            disk_total_bytes: Some(100 << 30),
            disk_free_bytes: Some(60 << 30),
        }
    }

    /// Sends an event to every subscriber.
    pub fn push_event(&self, action: &str, id: &str) {
        let event = AgentEvent::Docker(ContainerEvent {
            kind: "container".into(),
            action: action.into(),
            id: id.into(),
            time: fake_time(),
        });
        for tx in &self.shared.lock().unwrap().events {
            let _ = tx.try_send(Ok(event.clone()));
        }
    }

    /// Sends a log line to every open (following) log.
    pub fn push_log(&self, text: &str) {
        for tx in &self.shared.lock().unwrap().logs {
            let _ = tx.try_send(Ok(line(text)));
        }
    }

    /// Log streams whose reader has not gone away.
    pub fn open_logs(&self) -> usize {
        self.shared
            .lock()
            .unwrap()
            .logs
            .iter()
            .filter(|tx| !tx.is_closed())
            .count()
    }

    pub fn open_event_streams(&self) -> usize {
        self.shared
            .lock()
            .unwrap()
            .events
            .iter()
            .filter(|tx| !tx.is_closed())
            .count()
    }

    pub fn last_terminal_size(&self) -> Option<TerminalSize> {
        self.shared.lock().unwrap().last_size
    }

    /// The operations the app asked this agent to start, in order.
    pub fn started_operations(&self) -> Vec<OpRequest> {
        self.shared.lock().unwrap().started.clone()
    }

    pub fn terminals_closed(&self) -> usize {
        self.shared.lock().unwrap().terminals_closed
    }
}

fn line(text: &str) -> LogLine {
    LogLine {
        stream: LogStream::Stdout,
        time: Some(fake_time()),
        text: text.into(),
    }
}

#[async_trait]
impl Agent for FakeAgent {
    fn capabilities(&self) -> Vec<String> {
        use capability::*;
        [SNAPSHOT, EVENTS, LOGS, EXEC, FILES, OPERATIONS, DOCKER]
            .iter()
            .map(|s| s.to_string())
            .collect()
    }

    fn host(&self) -> HostInfo {
        Self::host_info()
    }

    async fn snapshot(&self, _params: SnapshotParams) -> DeskResult<Snapshot> {
        Ok(Self::canned_snapshot())
    }

    async fn events(&self) -> DeskResult<EventStream<AgentEvent>> {
        let (tx, rx) = async_channel::unbounded();
        self.shared.lock().unwrap().events.push(tx);
        Ok(rx)
    }

    async fn logs(
        &self,
        source: Source,
        options: LogOptions,
        _previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        if let Source::Container { id } = &source {
            if id == "missing" {
                return Err(DeskError::new(
                    ErrorCode::ContainerNotFound,
                    "No container missing",
                ));
            }
        }
        let (tx, rx) = async_channel::unbounded();
        let lines = options.tail.unwrap_or(3).min(3);
        for n in 1..=lines {
            let _ = tx.try_send(Ok(line(&format!("line {n}"))));
        }
        if options.follow {
            self.shared.lock().unwrap().logs.push(tx);
        }
        Ok(rx)
    }

    async fn exec(
        &self,
        _source: Source,
        _command: Vec<String>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        self.shared.lock().unwrap().last_size = Some(size);
        let (tx, rx) = async_channel::unbounded();
        Ok(Arc::new(FakeTerminal {
            agent: self.shared.clone(),
            output: tx,
            receiver: rx,
            exit: Mutex::new(None),
        }))
    }

    async fn list_files(&self, id: &str, path: &str) -> DeskResult<FileListing> {
        if id == "missing" {
            return Err(DeskError::new(
                ErrorCode::ContainerNotFound,
                "No container missing",
            ));
        }
        let entry = |name: &str, kind: FileKind, size: i64| FileEntry {
            path: format!("{}/{name}", path.trim_end_matches('/')),
            name: name.into(),
            kind,
            size,
            modified: Some(fake_time()),
            mode: "-rw-r--r--".into(),
            link_target: None,
        };
        Ok(FileListing {
            entries: vec![
                entry("etc", FileKind::Directory, 0),
                entry("motd", FileKind::File, 11),
            ],
            truncated: false,
        })
    }

    async fn read_file(&self, _id: &str, path: &str, max_bytes: usize) -> DeskResult<Vec<u8>> {
        if path.ends_with("/nope") {
            return Err(DeskError::new(
                ErrorCode::InvalidInput,
                format!("No file {path}"),
            ));
        }
        let mut bytes = fake_file(path);
        bytes.truncate(max_bytes);
        Ok(bytes)
    }

    async fn start_operation(&self, request: OpRequest) -> DeskResult<String> {
        if matches!(&request, OpRequest::Pull { reference } if reference.trim().is_empty()) {
            return Err(DeskError::invalid_input("Say which image to pull")
                .with_recovery("Type an image name such as nginx:latest"));
        }
        let mut shared = self.shared.lock().unwrap();
        shared.started.push(request);
        Ok(format!("op-{}", shared.started.len()))
    }

    async fn machine_version(&self) -> DeskResult<String> {
        Ok("0.8.1".into())
    }

    async fn machine_logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        if target.as_str() != "colima/default" {
            return Err(DeskError::machine_not_found(
                target.as_str().trim_start_matches("colima/"),
            ));
        }
        Ok(vec![MachineLog {
            title: "Colima".into(),
            path: "/home/fake/.colima/default/colima.log".into(),
            lines: vec!["level=info msg=\"done\"".into()],
            exists: true,
        }])
    }
}

/// A terminal that answers every input with its upper-case form; the input `exit\n` ends it with code 3.
struct FakeTerminal {
    agent: Arc<Mutex<Shared>>,
    output: Sender<Vec<u8>>,
    receiver: Receiver<Vec<u8>>,
    exit: Mutex<Option<i32>>,
}

#[async_trait]
impl TerminalSession for FakeTerminal {
    fn output(&self) -> Receiver<Vec<u8>> {
        self.receiver.clone()
    }

    async fn write(&self, bytes: &[u8]) -> DeskResult<()> {
        if bytes == b"exit\n" {
            *self.exit.lock().unwrap() = Some(3);
            self.output.close();
        } else {
            let _ = self.output.try_send(bytes.to_ascii_uppercase());
        }
        Ok(())
    }

    async fn resize(&self, size: TerminalSize) -> DeskResult<()> {
        self.agent.lock().unwrap().last_size = Some(size);
        Ok(())
    }

    async fn exit_code(&self) -> Option<i32> {
        *self.exit.lock().unwrap()
    }

    async fn close(&self) {
        self.agent.lock().unwrap().terminals_closed += 1;
        self.output.close();
    }
}
