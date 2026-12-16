//! Agent-backed targets (AGT-006): clients that ask the agent of a host when it has one and ask the client underneath (dial-stdio) when not.
//!
//! [`AgentTargets`] says which targets sit on a host with an agent. [`AgentTargets::wrap`] turns the live [`DeskClients`] into ones that, for
//! those targets, read lists from one snapshot, stream logs and events over the session, open terminals and read files through it. Every call
//! the protocol has no method for goes to the client underneath, and so does every call the agent cannot take (no agent, a broken link).
//! An error the agent *answers* is the answer: it is not retried through the fallback.

use super::session::{AgentDialer, AgentRoute};
use async_trait::async_trait;
use desk_model::*;
use desk_proto::capability;
use desk_proto::client::Subscription;
use desk_proto::{AgentEvent, Client, Source, LOCAL_DOCKER};
use futures_lite::future;
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone)]
struct Attached {
    route: Arc<AgentRoute>,
    /// The target as the agent knows it (`docker/local`, or the Kubernetes context).
    remote: TargetId,
}

/// The targets that have an agent.
#[derive(Default)]
pub struct AgentTargets {
    attached: Mutex<HashMap<TargetId, Attached>>,
}

impl AgentTargets {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// The Docker target of a host with an agent. Returns the route, to attach the host's Kubernetes targets to it as well.
    pub fn attach(&self, target: TargetId, dialer: Arc<dyn AgentDialer>) -> Arc<AgentRoute> {
        let route = AgentRoute::new(dialer);
        self.attach_route(target, route.clone(), TargetId::new(LOCAL_DOCKER));
        route
    }

    /// Any target of a host that already has a route (`remote` is its name on the host).
    pub fn attach_route(&self, target: TargetId, route: Arc<AgentRoute>, remote: TargetId) {
        self.attached
            .lock()
            .unwrap()
            .insert(target, Attached { route, remote });
    }

    pub fn detach(&self, target: &TargetId) {
        self.attached.lock().unwrap().remove(target);
    }

    pub fn route(&self, target: &TargetId) -> Option<Arc<AgentRoute>> {
        self.get(target).map(|a| a.route)
    }

    fn get(&self, target: &TargetId) -> Option<Attached> {
        self.attached.lock().unwrap().get(target).cloned()
    }

    /// The person installed the agent (or asked to try again): forget the "no agent here" of this target.
    pub async fn retry(&self, target: &TargetId) {
        if let Some(route) = self.route(target) {
            route.retry().await;
        }
    }

    /// The clients with the agent in front. The other clients (machines, stats, settings, connections, operations, system) are kept.
    pub fn wrap(self: &Arc<Self>, base: DeskClients) -> DeskClients {
        let t = self.clone();
        DeskClients {
            containers: Arc::new(AgentContainers {
                t: t.clone(),
                base: base.containers.clone(),
            }),
            images: Arc::new(AgentImages {
                t: t.clone(),
                base: base.images.clone(),
            }),
            volumes: Arc::new(AgentVolumes {
                t: t.clone(),
                base: base.volumes.clone(),
            }),
            networks: Arc::new(AgentNetworks {
                t: t.clone(),
                base: base.networks.clone(),
            }),
            kube: Arc::new(AgentKube {
                t: t.clone(),
                base: base.kube.clone(),
            }),
            logs: Arc::new(AgentLogs {
                t: t.clone(),
                base: base.logs.clone(),
            }),
            exec: Arc::new(AgentExec {
                t: t.clone(),
                base: base.exec.clone(),
            }),
            archive: Arc::new(AgentArchive {
                t,
                base: base.archive.clone(),
            }),
            ..base
        }
    }
}

/// The error of a snapshot part that failed, or `None` when the part is there.
fn part_error(snapshot: &desk_proto::Snapshot, part: &str) -> DeskError {
    snapshot
        .errors
        .get(&format!("docker.{part}"))
        .or_else(|| snapshot.errors.get("docker"))
        .cloned()
        .unwrap_or_else(|| {
            DeskError::new(
                ErrorCode::DockerUnreachable,
                format!("The agent could not read the {part} of this host"),
            )
        })
}

/// One list of the Docker part of a host's snapshot. `None`: use the fallback.
async fn docker_part<T>(
    t: &AgentTargets,
    target: &TargetId,
    part: &'static str,
    pick: impl FnOnce(desk_proto::DockerSnapshot) -> Option<Vec<T>>,
) -> Option<DeskResult<Vec<T>>> {
    let attached = t.get(target)?;
    if !attached.route.session().await?.has(capability::DOCKER) {
        return None;
    }
    let snapshot = attached.route.snapshot(None).await?;
    Some(snapshot.and_then(|s| match s.docker.clone() {
        Some(docker) => pick(docker).ok_or_else(|| part_error(&s, part)),
        None => Err(part_error(&s, part)),
    }))
}

/// Turns what an agent subscription pushes into a stream of the type the page wants. The subscription lives as long as the receiver: when the
/// page drops the stream, the thread ends, drops the subscription, and the agent is told to stop.
fn pump<T, U>(
    subscription: Subscription<T>,
    map: impl Fn(T) -> Option<U> + Send + 'static,
) -> EventStream<U>
where
    T: Send + 'static,
    U: Send + 'static,
{
    let (tx, rx) = async_channel::unbounded();
    std::thread::spawn(move || loop {
        let next = future::block_on(future::or(
            async { Some(subscription.items.recv().await) },
            async {
                async_io::Timer::after(Duration::from_millis(300)).await;
                None
            },
        ));
        match next {
            Some(Ok(Ok(item))) => {
                if let Some(mapped) = map(item) {
                    if tx.send_blocking(Ok(mapped)).is_err() {
                        break;
                    }
                }
            }
            Some(Ok(Err(e))) => {
                if tx.send_blocking(Err(e)).is_err() {
                    break;
                }
            }
            Some(Err(_)) => break, // the stream ended
            None if tx.is_closed() => break,
            None => {}
        }
    });
    rx
}

// ---- Containers ---------------------------------------------------------------------------------------------------------------------

struct AgentContainers {
    t: Arc<AgentTargets>,
    base: Arc<dyn Containers>,
}

impl AgentContainers {
    fn changed(&self, target: &TargetId) {
        if let Some(route) = self.t.route(target) {
            route.invalidate();
        }
    }
}

#[async_trait]
impl Containers for AgentContainers {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Container>> {
        match docker_part(&self.t, target, "containers", |d| d.containers).await {
            Some(answer) => answer,
            None => self.base.list(target).await,
        }
    }
    async fn inspect(&self, target: &TargetId, id: &str) -> DeskResult<ContainerDetails> {
        self.base.inspect(target, id).await
    }
    async fn act(&self, target: &TargetId, id: &str, action: ContainerAction) -> DeskResult<()> {
        let done = self.base.act(target, id, action).await;
        self.changed(target);
        done
    }
    async fn kill_signal(&self, target: &TargetId, id: &str, signal: &str) -> DeskResult<()> {
        let done = self.base.kill_signal(target, id, signal).await;
        self.changed(target);
        done
    }
    async fn project_action(
        &self,
        target: &TargetId,
        project: &str,
        action: ContainerAction,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        let done = self.base.project_action(target, project, action).await;
        self.changed(target);
        done
    }
    async fn remove_project(
        &self,
        target: &TargetId,
        project: &str,
        force: bool,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        let done = self.base.remove_project(target, project, force).await;
        self.changed(target);
        done
    }
    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        let done = self.base.remove(target, id, force).await;
        self.changed(target);
        done
    }
    async fn events(&self, target: &TargetId) -> DeskResult<EventStream<ContainerEvent>> {
        if let Some(attached) = self.t.get(target) {
            let opened = attached
                .route
                .call(
                    capability::EVENTS,
                    |client| async move { client.events().await },
                )
                .await;
            if let Some(answer) = opened {
                // An event means the snapshot in hand is out of date: the refresh that follows must ask again.
                let route = attached.route.clone();
                return answer.map(|subscription| {
                    pump(subscription, move |event| match event {
                        AgentEvent::Docker(e) => {
                            route.invalidate();
                            Some(e)
                        }
                        AgentEvent::Operations(_) => None,
                    })
                });
            }
        }
        self.base.events(target).await
    }
    async fn create(
        &self,
        target: &TargetId,
        spec: ContainerCreateSpec,
    ) -> DeskResult<EventStream<ContainerCreateStep>> {
        let done = self.base.create(target, spec).await;
        self.changed(target);
        done
    }
    async fn exposed_ports(&self, target: &TargetId, image: &str) -> DeskResult<Vec<PortMapping>> {
        self.base.exposed_ports(target, image).await
    }
}

// ---- Images, volumes, networks ------------------------------------------------------------------------------------------------------

struct AgentImages {
    t: Arc<AgentTargets>,
    base: Arc<dyn Images>,
}

impl AgentImages {
    fn changed(&self, target: &TargetId) {
        if let Some(route) = self.t.route(target) {
            route.invalidate();
        }
    }
}

#[async_trait]
impl Images for AgentImages {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<ContainerImage>> {
        match docker_part(&self.t, target, "images", |d| d.images).await {
            Some(answer) => answer,
            None => self.base.list(target).await,
        }
    }
    async fn pull(
        &self,
        target: &TargetId,
        reference: &str,
    ) -> DeskResult<EventStream<PullProgress>> {
        let done = self.base.pull(target, reference).await;
        self.changed(target);
        done
    }
    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        let done = self.base.remove(target, id, force).await;
        self.changed(target);
        done
    }
    async fn prune(&self, target: &TargetId, all: bool) -> DeskResult<PruneResult> {
        let done = self.base.prune(target, all).await;
        self.changed(target);
        done
    }
    async fn search(&self, term: &str, limit: usize) -> DeskResult<Vec<HubImage>> {
        self.base.search(term, limit).await
    }
    async fn tags(&self, repository: &str) -> DeskResult<Vec<HubTag>> {
        self.base.tags(repository).await
    }
    async fn load(
        &self,
        target: &TargetId,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        let done = self.base.load(target, file).await;
        self.changed(target);
        done
    }
    async fn start_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        let done = self.base.start_scratch(target, reference).await;
        self.changed(target);
        done
    }
    async fn create_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        let done = self.base.create_scratch(target, reference).await;
        self.changed(target);
        done
    }
    async fn remove_scratch(&self, target: &TargetId, id: &str) {
        self.base.remove_scratch(target, id).await;
        self.changed(target);
    }
}

struct AgentVolumes {
    t: Arc<AgentTargets>,
    base: Arc<dyn Volumes>,
}

impl AgentVolumes {
    fn changed(&self, target: &TargetId) {
        if let Some(route) = self.t.route(target) {
            route.invalidate();
        }
    }
}

#[async_trait]
impl Volumes for AgentVolumes {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Volume>> {
        match docker_part(&self.t, target, "volumes", |d| d.volumes).await {
            Some(answer) => answer,
            None => self.base.list(target).await,
        }
    }
    async fn create(&self, target: &TargetId, name: &str) -> DeskResult<Volume> {
        let done = self.base.create(target, name).await;
        self.changed(target);
        done
    }
    async fn remove(&self, target: &TargetId, name: &str, force: bool) -> DeskResult<()> {
        let done = self.base.remove(target, name, force).await;
        self.changed(target);
        done
    }
    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        let done = self.base.prune(target).await;
        self.changed(target);
        done
    }
    async fn open_helper(&self, target: &TargetId, volume: &str) -> DeskResult<String> {
        let done = self.base.open_helper(target, volume).await;
        self.changed(target);
        done
    }
    async fn close_helper(&self, target: &TargetId, id: &str) {
        self.base.close_helper(target, id).await;
        self.changed(target);
    }
    async fn import_archive(
        &self,
        target: &TargetId,
        name: &str,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        let done = self.base.import_archive(target, name, file).await;
        self.changed(target);
        done
    }
}

struct AgentNetworks {
    t: Arc<AgentTargets>,
    base: Arc<dyn Networks>,
}

impl AgentNetworks {
    fn changed(&self, target: &TargetId) {
        if let Some(route) = self.t.route(target) {
            route.invalidate();
        }
    }
}

#[async_trait]
impl Networks for AgentNetworks {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Network>> {
        match docker_part(&self.t, target, "networks", |d| d.networks).await {
            Some(answer) => answer,
            None => self.base.list(target).await,
        }
    }
    async fn create(&self, target: &TargetId, spec: NetworkCreateSpec) -> DeskResult<Network> {
        let done = self.base.create(target, spec).await;
        self.changed(target);
        done
    }
    async fn remove(&self, target: &TargetId, id: &str) -> DeskResult<()> {
        let done = self.base.remove(target, id).await;
        self.changed(target);
        done
    }
    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        let done = self.base.prune(target).await;
        self.changed(target);
        done
    }
}

// ---- Kubernetes ---------------------------------------------------------------------------------------------------------------------

struct AgentKube {
    t: Arc<AgentTargets>,
    base: Arc<dyn Kube>,
}

impl AgentKube {
    /// The Kubernetes part of the snapshot of the host that has this target. `None`: use the fallback.
    async fn section(&self, target: &TargetId) -> Option<DeskResult<desk_proto::KubeSnapshot>> {
        let attached = self.t.get(target)?;
        if !attached.route.session().await?.has(capability::KUBE) {
            return None;
        }
        let snapshot = attached.route.snapshot(Some(attached.remote)).await?;
        Some(snapshot.and_then(|s| {
            s.kube.clone().ok_or_else(|| {
                s.errors.get("kube").cloned().unwrap_or_else(|| {
                    DeskError::new(
                        ErrorCode::KubernetesOff,
                        "The agent could not read Kubernetes on this host",
                    )
                })
            })
        }))
    }
}

#[async_trait]
impl Kube for AgentKube {
    async fn namespaces(&self, target: &TargetId) -> DeskResult<Vec<String>> {
        match self.section(target).await {
            Some(answer) => answer.map(|k| k.namespaces),
            None => self.base.namespaces(target).await,
        }
    }
    async fn pods(&self, target: &TargetId, namespace: Option<&str>) -> DeskResult<Vec<Pod>> {
        match self.section(target).await {
            Some(answer) => answer.map(|k| {
                k.pods
                    .into_iter()
                    .filter(|p| namespace.is_none_or(|n| p.namespace == n))
                    .collect()
            }),
            None => self.base.pods(target, namespace).await,
        }
    }
    async fn services(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeService>> {
        match self.section(target).await {
            Some(answer) => answer.map(|k| {
                k.services
                    .into_iter()
                    .filter(|s| namespace.is_none_or(|n| s.namespace == n))
                    .collect()
            }),
            None => self.base.services(target, namespace).await,
        }
    }
    async fn delete(
        &self,
        target: &TargetId,
        kind: KubeObjectKind,
        namespace: &str,
        name: &str,
    ) -> DeskResult<()> {
        let done = self.base.delete(target, kind, namespace, name).await;
        if let Some(route) = self.t.route(target) {
            route.invalidate();
        }
        done
    }
    async fn port_forward(
        &self,
        target: &TargetId,
        namespace: &str,
        service: &str,
        remote_port: u16,
        local_port: Option<u16>,
    ) -> DeskResult<PortForward> {
        self.base
            .port_forward(target, namespace, service, remote_port, local_port)
            .await
    }
    async fn stop_port_forward(&self, id: &str) -> DeskResult<()> {
        self.base.stop_port_forward(id).await
    }
    async fn port_forwards(&self) -> DeskResult<Vec<PortForward>> {
        self.base.port_forwards().await
    }
    async fn top(&self, target: &TargetId, namespace: &str, pod: &str) -> DeskResult<PodMetrics> {
        self.base.top(target, namespace, pod).await
    }
    async fn sign_in(&self, target: &TargetId) -> DeskResult<()> {
        self.base.sign_in(target).await
    }
    async fn workloads(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<Workload>> {
        self.base.workloads(target, kind, namespace).await
    }
    async fn nodes(&self, target: &TargetId) -> DeskResult<Vec<KubeNode>> {
        self.base.nodes(target).await
    }
    async fn node_metrics(&self, target: &TargetId) -> DeskResult<Option<Vec<NodeMetrics>>> {
        self.base.node_metrics(target).await
    }
    async fn events(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
        object: Option<(&str, &str)>,
    ) -> DeskResult<Vec<KubeEvent>> {
        self.base.events(target, namespace, object).await
    }
    async fn config_maps(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeConfigMap>> {
        self.base.config_maps(target, namespace).await
    }
    async fn secrets(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeSecret>> {
        self.base.secrets(target, namespace).await
    }
    async fn secret_value(
        &self,
        target: &TargetId,
        namespace: &str,
        name: &str,
        key: &str,
    ) -> DeskResult<String> {
        self.base.secret_value(target, namespace, name, key).await
    }
    async fn ingresses(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeIngress>> {
        self.base.ingresses(target, namespace).await
    }
    async fn pod_detail(
        &self,
        target: &TargetId,
        namespace: &str,
        name: &str,
    ) -> DeskResult<PodDetail> {
        self.base.pod_detail(target, namespace, name).await
    }
    async fn yaml(
        &self,
        target: &TargetId,
        kind: &str,
        namespace: Option<&str>,
        name: &str,
    ) -> DeskResult<String> {
        self.base.yaml(target, kind, namespace, name).await
    }
    async fn exec_command(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        command: &str,
    ) -> DeskResult<ExecOutput> {
        self.base
            .exec_command(target, namespace, pod, container, command)
            .await
    }
    async fn open_shell_in_terminal(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
    ) -> DeskResult<String> {
        self.base
            .open_shell_in_terminal(target, namespace, pod, container)
            .await
    }
    async fn scale(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: &str,
        name: &str,
        replicas: u32,
    ) -> DeskResult<()> {
        let done = self
            .base
            .scale(target, kind, namespace, name, replicas)
            .await;
        if let Some(route) = self.t.route(target) {
            route.invalidate();
        }
        done
    }
    async fn rollout_restart(
        &self,
        target: &TargetId,
        kind: WorkloadKind,
        namespace: &str,
        name: &str,
    ) -> DeskResult<()> {
        let done = self
            .base
            .rollout_restart(target, kind, namespace, name)
            .await;
        if let Some(route) = self.t.route(target) {
            route.invalidate();
        }
        done
    }
    async fn server_version(&self, target: &TargetId) -> DeskResult<String> {
        self.base.server_version(target).await
    }
}

// ---- Logs, terminals, files ---------------------------------------------------------------------------------------------------------

struct AgentLogs {
    t: Arc<AgentTargets>,
    base: Arc<dyn Logs>,
}

#[async_trait]
impl Logs for AgentLogs {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        options: LogOptions,
    ) -> DeskResult<EventStream<LogLine>> {
        if let Some(attached) = self.t.get(target) {
            let source = Source::Container { id: id.to_string() };
            let opts = options.clone();
            let opened = attached
                .route
                .call(capability::LOGS, |client| async move {
                    client.logs(source, opts, false).await
                })
                .await;
            if let Some(answer) = opened {
                return answer.map(|s| pump(s, Some));
            }
        }
        self.base.container(target, id, options).await
    }
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        tail: Option<u32>,
        previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        if let Some(attached) = self.t.get(target) {
            let source = Source::Pod {
                namespace: namespace.to_string(),
                pod: pod.to_string(),
                container: container.map(str::to_string),
                target: Some(attached.remote.clone()),
            };
            let options = LogOptions {
                tail,
                follow: true,
                ..LogOptions::default()
            };
            let opened = attached
                .route
                .call(capability::LOGS, |client| async move {
                    client.logs(source, options, previous).await
                })
                .await;
            if let Some(answer) = opened {
                return answer.map(|s| pump(s, Some));
            }
        }
        self.base
            .pod(target, namespace, pod, container, tail, previous)
            .await
    }
}

struct AgentExec {
    t: Arc<AgentTargets>,
    base: Arc<dyn Exec>,
}

impl AgentExec {
    async fn open(
        &self,
        target: &TargetId,
        source: Source,
        command: Vec<String>,
        size: TerminalSize,
    ) -> Option<DeskResult<Arc<dyn TerminalSession>>> {
        let attached = self.t.get(target)?;
        let opened = attached
            .route
            .call(capability::EXEC, |client: Client| async move {
                client.exec(source, command, size).await
            })
            .await?;
        Some(opened.map(|c| Arc::new(c) as Arc<dyn TerminalSession>))
    }
}

#[async_trait]
impl Exec for AgentExec {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        command: &[String],
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let source = Source::Container { id: id.to_string() };
        match self.open(target, source, command.to_vec(), size).await {
            Some(answer) => answer,
            None => self.base.container(target, id, command, size).await,
        }
    }
    async fn machine(
        &self,
        target: &TargetId,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        // A Colima machine on the host is its own target; the agent's own machines are AGT-007.
        self.base.machine(target, size).await
    }
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        let remote = self.t.get(target).map(|a| a.remote);
        let source = Source::Pod {
            namespace: namespace.to_string(),
            pod: pod.to_string(),
            container: container.map(str::to_string),
            target: remote,
        };
        match self.open(target, source, Vec::new(), size).await {
            Some(answer) => answer,
            None => self.base.pod(target, namespace, pod, container, size).await,
        }
    }
}

struct AgentArchive {
    t: Arc<AgentTargets>,
    base: Arc<dyn Archive>,
}

#[async_trait]
impl Archive for AgentArchive {
    async fn list(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<Vec<FileEntry>> {
        self.listing(target, id, path).await.map(|l| l.entries)
    }
    async fn listing(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<FileListing> {
        if let Some(attached) = self.t.get(target) {
            let (i, p) = (id.to_string(), path.to_string());
            let answer = attached
                .route
                .call(capability::FILES, |client| async move {
                    client.list_files(&i, &p).await
                })
                .await;
            if let Some(answer) = answer {
                return answer;
            }
        }
        self.base.listing(target, id, path).await
    }
    async fn read(
        &self,
        target: &TargetId,
        id: &str,
        path: &str,
        max_bytes: usize,
    ) -> DeskResult<Vec<u8>> {
        if let Some(attached) = self.t.get(target) {
            let (i, p) = (id.to_string(), path.to_string());
            let answer = attached
                .route
                .call(capability::FILES, |client| async move {
                    client.read_file(&i, &p, max_bytes).await
                })
                .await;
            if let Some(answer) = answer {
                return answer;
            }
        }
        self.base.read(target, id, path, max_bytes).await
    }
}
