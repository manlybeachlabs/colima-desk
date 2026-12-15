//! A scripted fake engine for the backend tests: hosts that go down and come back, Docker events the test sends, a pull with
//! scripted lines, and a count of the calls the backend made. The remaining clients come from a `desk_fakes` world.

use super::*;
use async_channel::unbounded;
use async_trait::async_trait;
use chrono::Utc;
use std::path::Path;
use std::sync::atomic::AtomicUsize;

pub struct Host {
    pub target: Target,
    pub down: Mutex<Option<DeskError>>,
    pub machine_stopped: AtomicBool,
    pub containers: Mutex<Vec<Container>>,
    pub images: Mutex<Vec<ContainerImage>>,
    pub list_calls: AtomicUsize,
    pub image_calls: AtomicUsize,
    pub events: Mutex<Option<Sender<DeskResult<ContainerEvent>>>>,
    pub event_streams: AtomicUsize,
    pub pull_lines: Mutex<Vec<String>>,
}

pub fn container(name: &str, running: bool) -> Container {
    Container {
        id: format!("{name:0<12}"),
        name: name.into(),
        image: "nginx:latest".into(),
        state: if running {
            ContainerState::Running
        } else {
            ContainerState::Exited
        },
        status: if running { "Up 1 minute" } else { "Exited (0)" }.into(),
        created: Utc::now(),
        ports: vec![],
        labels: Default::default(),
        compose_project: None,
        compose_service: None,
        health: Default::default(),
        restarts: 0,
        networks: vec![],
        mounts: vec![],
    }
}

pub fn event(kind: &str, action: &str) -> ContainerEvent {
    ContainerEvent {
        kind: kind.into(),
        action: action.into(),
        id: "abc".into(),
        time: Utc::now(),
    }
}

impl Host {
    fn new(target: Target) -> Arc<Self> {
        Arc::new(Self {
            target,
            down: Mutex::new(None),
            machine_stopped: AtomicBool::new(false),
            containers: Mutex::new(vec![container("web", true), container("db", true)]),
            images: Mutex::new(vec![]),
            list_calls: AtomicUsize::new(0),
            image_calls: AtomicUsize::new(0),
            events: Mutex::new(None),
            event_streams: AtomicUsize::new(0),
            pull_lines: Mutex::new(vec![]),
        })
    }

    pub fn go_down(&self, error: DeskError) {
        *self.down.lock().unwrap() = Some(error);
    }

    pub fn come_back(&self) {
        *self.down.lock().unwrap() = None;
    }

    pub fn calls(&self) -> usize {
        self.list_calls.load(Ordering::SeqCst)
    }

    pub fn send_event(&self, e: ContainerEvent) {
        if let Some(tx) = self.events.lock().unwrap().as_ref() {
            let _ = tx.try_send(Ok(e));
        }
    }

    pub fn break_events(&self) {
        if let Some(tx) = self.events.lock().unwrap().take() {
            let _ = tx.try_send(Err(DeskError::new(
                ErrorCode::DockerUnreachable,
                "events broke",
            )));
        }
    }

    fn check(&self) -> DeskResult<()> {
        if let Some(e) = self.down.lock().unwrap().clone() {
            return Err(e);
        }
        if self.machine_stopped.load(Ordering::SeqCst) {
            return Err(DeskError::machine_not_running("work"));
        }
        Ok(())
    }
}

#[derive(Clone)]
pub struct FakeEngine {
    pub hosts: Arc<Mutex<Vec<Arc<Host>>>>,
}

pub fn local_target(name: &str) -> Target {
    Target::new(
        name,
        TargetKind::Docker {
            endpoint: DockerEndpoint::Unix {
                path: format!("/tmp/{name}.sock"),
            },
        },
    )
}

pub fn remote_target(name: &str) -> Target {
    Target::new(
        name,
        TargetKind::Docker {
            endpoint: DockerEndpoint::Ssh {
                destination: SshDestination::alias(name),
                socket: None,
            },
        },
    )
}

impl FakeEngine {
    pub fn new(targets: Vec<Target>) -> Self {
        Self {
            hosts: Arc::new(Mutex::new(targets.into_iter().map(Host::new).collect())),
        }
    }

    pub fn host(&self, name: &str) -> Arc<Host> {
        self.hosts
            .lock()
            .unwrap()
            .iter()
            .find(|h| h.target.name == name)
            .cloned()
            .unwrap_or_else(|| panic!("no host {name}"))
    }

    fn find(&self, id: &TargetId) -> DeskResult<Arc<Host>> {
        self.hosts
            .lock()
            .unwrap()
            .iter()
            .find(|h| &h.target.id == id)
            .cloned()
            .ok_or_else(|| DeskError::target_not_found(id))
    }

    /// Clients over this engine; every other client is the empty world's.
    pub fn clients(&self) -> DeskClients {
        let mut c = desk_fakes::World::load("busy-20").unwrap().clients();
        let me = Arc::new(self.clone());
        c.containers = me.clone();
        c.images = me.clone();
        c.volumes = me.clone();
        c.networks = me.clone();
        c.connections = me;
        c
    }
}

#[async_trait]
impl Containers for FakeEngine {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Container>> {
        let host = self.find(target)?;
        host.list_calls.fetch_add(1, Ordering::SeqCst);
        host.check()?;
        let list = host.containers.lock().unwrap().clone();
        Ok(list)
    }
    async fn inspect(&self, _: &TargetId, _: &str) -> DeskResult<ContainerDetails> {
        Err(DeskError::not_built_yet())
    }
    async fn act(&self, target: &TargetId, id: &str, action: ContainerAction) -> DeskResult<()> {
        let host = self.find(target)?;
        host.check()?;
        let mut list = host.containers.lock().unwrap();
        if let Some(c) = list.iter_mut().find(|c| c.id == id) {
            c.state = match action {
                ContainerAction::Stop => ContainerState::Exited,
                _ => ContainerState::Running,
            };
        }
        Ok(())
    }
    async fn kill_signal(&self, _: &TargetId, _: &str, _: &str) -> DeskResult<()> {
        Ok(())
    }
    async fn project_action(
        &self,
        _: &TargetId,
        _: &str,
        _: ContainerAction,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        Ok(vec![])
    }
    async fn remove_project(
        &self,
        _: &TargetId,
        _: &str,
        _: bool,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        Ok(vec![])
    }
    async fn remove(&self, _: &TargetId, _: &str, _: bool) -> DeskResult<()> {
        Ok(())
    }
    async fn events(&self, target: &TargetId) -> DeskResult<EventStream<ContainerEvent>> {
        let host = self.find(target)?;
        host.check()?;
        let (tx, rx) = unbounded();
        *host.events.lock().unwrap() = Some(tx);
        host.event_streams.fetch_add(1, Ordering::SeqCst);
        Ok(rx)
    }
    async fn create(
        &self,
        _: &TargetId,
        _: ContainerCreateSpec,
    ) -> DeskResult<EventStream<ContainerCreateStep>> {
        Err(DeskError::not_built_yet())
    }
    async fn exposed_ports(&self, _: &TargetId, _: &str) -> DeskResult<Vec<PortMapping>> {
        Ok(vec![])
    }
}

#[async_trait]
impl Images for FakeEngine {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<ContainerImage>> {
        let host = self.find(target)?;
        host.image_calls.fetch_add(1, Ordering::SeqCst);
        host.check()?;
        let list = host.images.lock().unwrap().clone();
        Ok(list)
    }
    async fn pull(
        &self,
        target: &TargetId,
        reference: &str,
    ) -> DeskResult<EventStream<PullProgress>> {
        let host = self.find(target)?;
        host.check()?;
        let (tx, rx) = unbounded();
        for line in host.pull_lines.lock().unwrap().iter() {
            let _ = tx.try_send(Ok(PullProgress::status(line.clone())));
        }
        host.images.lock().unwrap().push(ContainerImage {
            id: format!("sha256:{reference}"),
            tags: vec![reference.into()],
            size_bytes: 1,
            created: Utc::now(),
            containers: 0,
            architecture: "arm64".into(),
        });
        Ok(rx)
    }
    async fn remove(&self, _: &TargetId, _: &str, _: bool) -> DeskResult<()> {
        Ok(())
    }
    async fn prune(&self, target: &TargetId, _: bool) -> DeskResult<PruneResult> {
        self.find(target)?.check()?;
        Ok(PruneResult::default())
    }
    async fn search(&self, _: &str, _: usize) -> DeskResult<Vec<HubImage>> {
        Ok(vec![])
    }
    async fn tags(&self, _: &str) -> DeskResult<Vec<HubTag>> {
        Ok(vec![])
    }
    async fn load(&self, _: &TargetId, _: &Path) -> DeskResult<EventStream<UploadProgress>> {
        Err(DeskError::not_built_yet())
    }
    async fn start_scratch(&self, _: &TargetId, _: &str) -> DeskResult<String> {
        Err(DeskError::not_built_yet())
    }
    async fn create_scratch(&self, _: &TargetId, _: &str) -> DeskResult<String> {
        Err(DeskError::not_built_yet())
    }
    async fn remove_scratch(&self, _: &TargetId, _: &str) {}
}

#[async_trait]
impl Volumes for FakeEngine {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Volume>> {
        self.find(target)?.check()?;
        Ok(vec![])
    }
    async fn create(&self, _: &TargetId, _: &str) -> DeskResult<Volume> {
        Err(DeskError::not_built_yet())
    }
    async fn remove(&self, _: &TargetId, _: &str, _: bool) -> DeskResult<()> {
        Ok(())
    }
    async fn prune(&self, _: &TargetId) -> DeskResult<PruneResult> {
        Ok(PruneResult::default())
    }
    async fn open_helper(&self, _: &TargetId, _: &str) -> DeskResult<String> {
        Err(DeskError::not_built_yet())
    }
    async fn close_helper(&self, _: &TargetId, _: &str) {}
    async fn import_archive(
        &self,
        _: &TargetId,
        _: &str,
        _: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        Err(DeskError::not_built_yet())
    }
}

#[async_trait]
impl Networks for FakeEngine {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Network>> {
        self.find(target)?.check()?;
        Ok(vec![])
    }
    async fn create(&self, _: &TargetId, _: NetworkCreateSpec) -> DeskResult<Network> {
        Err(DeskError::not_built_yet())
    }
    async fn remove(&self, _: &TargetId, _: &str) -> DeskResult<()> {
        Ok(())
    }
    async fn prune(&self, _: &TargetId) -> DeskResult<PruneResult> {
        Ok(PruneResult::default())
    }
}

#[async_trait]
impl Connections for FakeEngine {
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>> {
        Ok(self
            .hosts
            .lock()
            .unwrap()
            .iter()
            .map(|h| ConnectionStatus {
                connection: Connection::new(h.target.name.clone(), h.target.kind.clone()),
                reachability: Reachability::Connecting,
                engine_version: None,
                kube_version: None,
                containers: None,
                pods: None,
                last_seen: None,
            })
            .collect())
    }
    async fn add(&self, _: Connection) -> DeskResult<TargetId> {
        Err(DeskError::not_built_yet())
    }
    async fn update(&self, _: Connection) -> DeskResult<()> {
        Ok(())
    }
    /// The host's own answer: reachable when it is up, unreachable with its error when it is down (no store is touched here).
    async fn test(&self, c: &Connection) -> DeskResult<TestReport> {
        let reachability = match self.find(&c.id())?.check() {
            Ok(()) => Reachability::Reachable { latency_ms: 1 },
            Err(error) => Reachability::Unreachable {
                error,
                since: chrono::Utc::now(),
            },
        };
        Ok(TestReport {
            reachability,
            engine: None,
            kube_version: None,
            namespaces: vec![],
        })
    }
    async fn remove(&self, _: &TargetId) -> DeskResult<()> {
        Ok(())
    }
    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>> {
        Ok(vec![])
    }
    async fn kubeconfig(&self, _: Option<&str>) -> DeskResult<Kubeconfig> {
        Err(DeskError::not_built_yet())
    }
    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        Ok(vec![])
    }
    async fn activity(&self, _: usize) -> DeskResult<Vec<ActivityEntry>> {
        Ok(vec![])
    }
}
