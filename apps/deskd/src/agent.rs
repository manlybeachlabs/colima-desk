//! [`HostAgent`]: the `desk_proto::Agent` answering from this host's services.

use crate::metrics::HostReader;
use crate::services::Services;
use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use desk_model::*;
use desk_proto::capability as cap;
use desk_proto::*;
use futures_lite::future::{block_on, or, zip};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

/// How often a forwarder looks whether the app still reads (a source with no news cannot tell).
const WATCH_EVERY: Duration = Duration::from_secs(1);

pub struct HostAgent {
    services: Services,
    reader: HostReader,
}

impl HostAgent {
    pub fn new(services: Services) -> Self {
        Self {
            services,
            reader: HostReader::new(),
        }
    }

    fn machines(&self) -> DeskResult<&Arc<dyn Machines>> {
        self.services
            .machines
            .as_ref()
            .ok_or_else(|| missing("Colima"))
    }

    fn docker_target(&self) -> DeskResult<&TargetId> {
        self.services.docker_target.as_ref().ok_or_else(no_docker)
    }
}

fn no_docker() -> DeskError {
    DeskError::new(
        ErrorCode::DockerMissing,
        "This host has no Docker engine the agent can reach",
    )
    .with_recovery("Start Docker or Colima on the host, then try again")
}

fn pod_target(target: Option<TargetId>) -> DeskResult<TargetId> {
    target.ok_or_else(|| {
        DeskError::new(
            ErrorCode::InvalidInput,
            "Say which Kubernetes context the pod is in",
        )
        .with_recovery("Choose a Kubernetes connection")
    })
}

fn missing(what: &str) -> DeskError {
    DeskError::new(
        ErrorCode::Unsupported,
        format!("{what} is not available on this host"),
    )
}

/// Runs `work` with the service or fails with `DeskError::not_built_yet` when the host's agent has no adapter for it.
fn part<T>(
    errors: &mut BTreeMap<String, DeskError>,
    key: &str,
    result: Option<DeskResult<T>>,
) -> Option<T> {
    match result {
        Some(Ok(value)) => Some(value),
        Some(Err(error)) => {
            errors.insert(key.to_string(), error);
            None
        }
        None => {
            errors.insert(key.to_string(), DeskError::not_built_yet());
            None
        }
    }
}

#[async_trait]
impl Agent for HostAgent {
    fn capabilities(&self) -> Vec<String> {
        let s = &self.services;
        let mut caps = vec![cap::SNAPSHOT];
        let mut add = |on: bool, name: &'static str| {
            if on {
                caps.push(name)
            }
        };
        add(s.containers.is_some(), cap::DOCKER);
        add(
            s.containers.is_some() || s.operations.is_some(),
            cap::EVENTS,
        );
        add(s.logs.is_some() || s.pod_logs.is_some(), cap::LOGS);
        add(s.exec.is_some() || s.pod_exec.is_some(), cap::EXEC);
        add(s.archive.is_some(), cap::FILES);
        add(s.operations.is_some(), cap::OPERATIONS);
        add(s.kube.is_some(), cap::KUBE);
        add(s.machines.is_some(), cap::COLIMA);
        caps.into_iter().map(String::from).collect()
    }

    fn host(&self) -> HostInfo {
        self.reader.read()
    }

    async fn snapshot(&self, params: SnapshotParams) -> DeskResult<Snapshot> {
        let s = &self.services;
        let mut errors = BTreeMap::new();
        let host = self.reader.read();

        let docker = match &s.docker_target {
            Some(target) => {
                let containers = async { Some(s.containers.as_ref()?.list(target).await) };
                let images = async { Some(s.images.as_ref()?.list(target).await) };
                let volumes = async { Some(s.volumes.as_ref()?.list(target).await) };
                let networks = async { Some(s.networks.as_ref()?.list(target).await) };
                let ((containers, images), (volumes, networks)) =
                    zip(zip(containers, images), zip(volumes, networks)).await;
                Some(DockerSnapshot {
                    target: target.clone(),
                    containers: part(&mut errors, "docker.containers", containers),
                    images: part(&mut errors, "docker.images", images),
                    volumes: part(&mut errors, "docker.volumes", volumes),
                    networks: part(&mut errors, "docker.networks", networks),
                })
            }
            None => {
                errors.insert("docker".to_string(), no_docker());
                None
            }
        };

        let kube = match (&params.kube, &s.kube) {
            (Some(target), Some(kube)) => {
                let (namespaces, (pods, services)) = zip(
                    kube.namespaces(target),
                    zip(kube.pods(target, None), kube.services(target, None)),
                )
                .await;
                let first_error = namespaces
                    .as_ref()
                    .err()
                    .or(pods.as_ref().err())
                    .or(services.as_ref().err())
                    .cloned();
                match (first_error, namespaces, pods, services) {
                    (None, Ok(namespaces), Ok(pods), Ok(services)) => Some(KubeSnapshot {
                        target: target.clone(),
                        namespaces,
                        pods,
                        services,
                    }),
                    (error, ..) => {
                        errors.insert(
                            "kube".to_string(),
                            error.unwrap_or_else(DeskError::not_built_yet),
                        );
                        None
                    }
                }
            }
            (Some(_), None) => {
                errors.insert("kube".to_string(), missing("Kubernetes"));
                None
            }
            (None, _) => None,
        };

        let machines = match &s.machines {
            Some(machines) => part(&mut errors, "machines", Some(machines.list().await)),
            None => None,
        };
        let operations = match &s.operations {
            Some(operations) => operations.current().await,
            None => Vec::new(),
        };
        Ok(Snapshot {
            taken_at: chrono::Utc::now(),
            host,
            docker,
            kube,
            machines,
            operations,
            errors,
        })
    }

    async fn events(&self) -> DeskResult<EventStream<AgentEvent>> {
        let (tx, rx) = async_channel::unbounded();
        let mut sources = 0;
        if let (Some(containers), Some(target)) =
            (&self.services.containers, &self.services.docker_target)
        {
            let events = containers.events(target).await?;
            sources += 1;
            let tx = tx.clone();
            thread::spawn(move || forward(&events, &tx, |event| event.map(AgentEvent::Docker)));
        }
        if let Some(operations) = &self.services.operations {
            let updates = operations.updates();
            sources += 1;
            let _ = tx.try_send(Ok(AgentEvent::Operations(operations.current().await)));
            let tx = tx.clone();
            thread::spawn(move || {
                forward(&updates, &tx, |queue| Ok(AgentEvent::Operations(queue)))
            });
        }
        if sources == 0 {
            return Err(missing("Events"));
        }
        Ok(rx)
    }

    async fn logs(
        &self,
        source: Source,
        options: LogOptions,
        previous: bool,
    ) -> DeskResult<EventStream<LogLine>> {
        match source {
            Source::Container { id } => {
                let logs = self.services.logs.as_ref().ok_or_else(no_docker)?;
                logs.container(self.docker_target()?, &id, options).await
            }
            Source::Pod {
                namespace,
                pod,
                container,
                target,
            } => {
                let logs = self
                    .services
                    .pod_logs
                    .as_ref()
                    .ok_or_else(|| missing("Kubernetes"))?;
                logs.pod(
                    &pod_target(target)?,
                    &namespace,
                    &pod,
                    container.as_deref(),
                    options.tail,
                    previous,
                )
                .await
            }
            Source::Machine { .. } => Err(missing("Machine logs over the agent")),
        }
    }

    async fn exec(
        &self,
        source: Source,
        command: Vec<String>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>> {
        match source {
            Source::Container { id } => {
                let exec = self.services.exec.as_ref().ok_or_else(no_docker)?;
                exec.container(self.docker_target()?, &id, &command, size)
                    .await
            }
            Source::Machine { target } => {
                let exec = self
                    .services
                    .exec
                    .as_ref()
                    .ok_or_else(|| missing("Colima"))?;
                exec.machine(&target, size).await
            }
            Source::Pod {
                namespace,
                pod,
                container,
                target,
            } => {
                let exec = self
                    .services
                    .pod_exec
                    .as_ref()
                    .ok_or_else(|| missing("Kubernetes"))?;
                exec.pod(
                    &pod_target(target)?,
                    &namespace,
                    &pod,
                    container.as_deref(),
                    size,
                )
                .await
            }
        }
    }

    async fn list_files(&self, id: &str, path: &str) -> DeskResult<FileListing> {
        let archive = self
            .services
            .archive
            .as_ref()
            .ok_or_else(DeskError::not_built_yet)?;
        archive.listing(self.docker_target()?, id, path).await
    }

    async fn read_file(&self, id: &str, path: &str, max_bytes: usize) -> DeskResult<Vec<u8>> {
        let archive = self
            .services
            .archive
            .as_ref()
            .ok_or_else(DeskError::not_built_yet)?;
        archive
            .read(self.docker_target()?, id, path, max_bytes)
            .await
    }

    async fn operations(&self) -> DeskResult<Vec<DeskOperation>> {
        match &self.services.operations {
            Some(operations) => Ok(operations.current().await),
            None => Ok(Vec::new()),
        }
    }

    async fn start_operation(&self, request: OpRequest) -> DeskResult<String> {
        match &self.services.ops {
            Some(ops) => ops.start(request).await,
            None => Err(missing("Starting operations")),
        }
    }

    async fn machine_details(&self, target: &TargetId) -> DeskResult<Machine> {
        self.machines()?.details(target).await
    }

    async fn machine_config(&self, target: &TargetId) -> DeskResult<MachineConfig> {
        self.machines()?.config(target).await
    }

    async fn machine_usage(&self, target: &TargetId) -> DeskResult<VmUsage> {
        self.machines()?.usage(target).await
    }

    async fn machine_version(&self) -> DeskResult<String> {
        self.machines()?.version().await
    }

    async fn machine_logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        self.machines()?.logs(target).await
    }

    async fn machine_process(&self, target: &TargetId) -> DeskResult<MachineProcessSample> {
        self.machines()?.process(target).await
    }

    async fn cancel_operation(&self, id: &str) -> DeskResult<()> {
        match &self.services.operations {
            Some(operations) => operations.cancel(id).await,
            None => Err(DeskError::new(
                ErrorCode::Unsupported,
                format!("No operation {id} on this host"),
            )),
        }
    }
}

/// Moves items of a source to the merged stream until either side ends. When the app stops reading (`tx` has no receiver), the source
/// is dropped within `WATCH_EVERY`, which stops it (dropping a client stream cancels the work behind it). An `Err` item ends it too.
fn forward<I: Send + 'static, U: Send + 'static>(
    source: &Receiver<I>,
    tx: &Sender<DeskResult<U>>,
    map: impl Fn(I) -> DeskResult<U>,
) {
    loop {
        if tx.is_closed() {
            return;
        }
        let next = block_on(or(async { Some(source.recv().await) }, async {
            async_io::Timer::after(WATCH_EVERY).await;
            None
        }));
        match next {
            Some(Ok(item)) => {
                let item = map(item);
                let failed = item.is_err();
                if tx.try_send(item).is_err() || failed {
                    return;
                }
            }
            Some(Err(_)) => return,
            None => {}
        }
    }
}
