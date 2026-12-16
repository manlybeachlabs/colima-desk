//! `DeskClients::live(backend)`: the engine clients wrapped so that lists feed the store, long actions go through the queue and
//! the connection list carries the backend's reachability. The clients the backend has nothing to add to (exec, logs, stats, files,
//! settings, system, kube) pass through.

use super::{lifecycle, Backend, Reporter};
use async_trait::async_trait;
use desk_model::*;
use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

/// The one switch from fake to live: `DeskClients::live(&backend)`.
pub trait DeskClientsLive {
    fn live(backend: &Backend) -> DeskClients;
}

impl DeskClientsLive for DeskClients {
    fn live(backend: &Backend) -> DeskClients {
        let e = backend.engine().clone();
        let b = backend.clone();
        DeskClients {
            machines: Arc::new(LiveMachines {
                b: b.clone(),
                inner: e.machines,
            }),
            containers: Arc::new(LiveContainers {
                b: b.clone(),
                inner: e.containers,
            }),
            exec: e.exec,
            logs: e.logs,
            stats: e.stats,
            archive: e.archive,
            images: Arc::new(LiveImages {
                b: b.clone(),
                inner: e.images,
            }),
            volumes: Arc::new(LiveVolumes {
                b: b.clone(),
                inner: e.volumes,
            }),
            networks: Arc::new(LiveNetworks {
                b: b.clone(),
                inner: e.networks,
            }),
            kube: e.kube,
            connections: Arc::new(LiveConnections {
                b: b.clone(),
                inner: e.connections,
            }),
            operations: backend.operations(),
            settings: e.settings,
            system: e.system,
            install: e.install,
            migration: e.migration,
        }
    }
}

/// Feeds a list result to the store and passes it on.
macro_rules! recorded {
    ($b:expr, $target:expr, $call:expr, $field:ident) => {{
        let started = Instant::now();
        let result = $call.await;
        match &result {
            Ok(list) => $b.record_ok($target, started.elapsed(), true, |s| {
                s.$field = list.clone()
            }),
            Err(error) => $b.record_err($target, error),
        }
        result
    }};
}

/// Runs a call that changes the target, then asks the target's loop to refresh.
macro_rules! then_refresh {
    ($b:expr, $target:expr, $call:expr) => {{
        let result = $call.await;
        if result.is_ok() {
            $b.kick($target);
        }
        result
    }};
}

struct LiveContainers {
    b: Backend,
    inner: Arc<dyn Containers>,
}

#[async_trait]
impl Containers for LiveContainers {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Container>> {
        recorded!(self.b, target, self.inner.list(target), containers)
    }
    async fn inspect(&self, target: &TargetId, id: &str) -> DeskResult<ContainerDetails> {
        self.inner.inspect(target, id).await
    }
    async fn act(&self, target: &TargetId, id: &str, action: ContainerAction) -> DeskResult<()> {
        then_refresh!(self.b, target, self.inner.act(target, id, action))
    }
    async fn kill_signal(&self, target: &TargetId, id: &str, signal: &str) -> DeskResult<()> {
        then_refresh!(self.b, target, self.inner.kill_signal(target, id, signal))
    }
    async fn project_action(
        &self,
        target: &TargetId,
        project: &str,
        action: ContainerAction,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        then_refresh!(
            self.b,
            target,
            self.inner.project_action(target, project, action)
        )
    }
    async fn remove_project(
        &self,
        target: &TargetId,
        project: &str,
        force: bool,
    ) -> DeskResult<Vec<ProjectMemberResult>> {
        then_refresh!(
            self.b,
            target,
            self.inner.remove_project(target, project, force)
        )
    }
    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        then_refresh!(self.b, target, self.inner.remove(target, id, force))
    }
    async fn events(&self, target: &TargetId) -> DeskResult<EventStream<ContainerEvent>> {
        self.inner.events(target).await
    }
    async fn create(
        &self,
        target: &TargetId,
        spec: ContainerCreateSpec,
    ) -> DeskResult<EventStream<ContainerCreateStep>> {
        then_refresh!(self.b, target, self.inner.create(target, spec))
    }
    async fn exposed_ports(&self, target: &TargetId, image: &str) -> DeskResult<Vec<PortMapping>> {
        self.inner.exposed_ports(target, image).await
    }
}

struct LiveImages {
    b: Backend,
    inner: Arc<dyn Images>,
}

#[async_trait]
impl Images for LiveImages {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<ContainerImage>> {
        recorded!(self.b, target, self.inner.list(target), images)
    }

    /// The pull is an operation "pull <reference>": its status lines go to the operation and to the caller; when it ends the
    /// images refresh. Dropping the stream cancels it.
    async fn pull(
        &self,
        target: &TargetId,
        reference: &str,
    ) -> DeskResult<EventStream<PullProgress>> {
        let (tx, rx) = async_channel::unbounded();
        let (b, inner, target, reference) = (
            self.b.clone(),
            self.inner.clone(),
            target.clone(),
            reference.to_string(),
        );
        (self.b.inner.spawner)(Box::pin(async move {
            let out = tx.clone();
            let result = b
                .queue()
                .run(
                    OperationKind::Pull,
                    &target,
                    Some(reference.clone()),
                    |reporter: Reporter| {
                        let (inner, target, reference) =
                            (inner.clone(), target.clone(), reference.clone());
                        async move {
                            let progress = inner.pull(&target, &reference).await?;
                            while let Ok(item) = progress.recv().await {
                                let item = item?;
                                reporter.line(&item.status);
                                if let (Some(c), Some(t)) = (item.current_bytes, item.total_bytes) {
                                    if t > 0 {
                                        reporter.fraction(c as f64 / t as f64);
                                    }
                                }
                                if out.send(Ok(item)).await.is_err() {
                                    return Err(super::cancelled());
                                }
                            }
                            Ok(())
                        }
                    },
                )
                .await;
            if let Err(error) = result {
                let _ = tx.send(Err(error)).await;
            }
            b.kick(&target);
        }));
        Ok(rx)
    }

    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()> {
        then_refresh!(self.b, target, self.inner.remove(target, id, force))
    }
    async fn prune(&self, target: &TargetId, all: bool) -> DeskResult<PruneResult> {
        let inner = self.inner.clone();
        let t = target.clone();
        let result = self
            .b
            .queue()
            .run(OperationKind::Prune, target, None, |_| async move {
                inner.prune(&t, all).await
            })
            .await;
        self.b.kick(target);
        result
    }
    async fn search(&self, term: &str, limit: usize) -> DeskResult<Vec<HubImage>> {
        self.inner.search(term, limit).await
    }
    async fn tags(&self, repository: &str) -> DeskResult<Vec<HubTag>> {
        self.inner.tags(repository).await
    }
    async fn load(
        &self,
        target: &TargetId,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        then_refresh!(self.b, target, self.inner.load(target, file))
    }
    async fn start_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        self.inner.start_scratch(target, reference).await
    }
    async fn create_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String> {
        self.inner.create_scratch(target, reference).await
    }
    async fn remove_scratch(&self, target: &TargetId, id: &str) {
        self.inner.remove_scratch(target, id).await
    }
}

struct LiveVolumes {
    b: Backend,
    inner: Arc<dyn Volumes>,
}

#[async_trait]
impl Volumes for LiveVolumes {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Volume>> {
        recorded!(self.b, target, self.inner.list(target), volumes)
    }
    async fn create(&self, target: &TargetId, name: &str) -> DeskResult<Volume> {
        then_refresh!(self.b, target, self.inner.create(target, name))
    }
    async fn remove(&self, target: &TargetId, name: &str, force: bool) -> DeskResult<()> {
        then_refresh!(self.b, target, self.inner.remove(target, name, force))
    }
    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        let inner = self.inner.clone();
        let t = target.clone();
        let result = self
            .b
            .queue()
            .run(OperationKind::Prune, target, None, |_| async move {
                inner.prune(&t).await
            })
            .await;
        self.b.kick(target);
        result
    }
    async fn open_helper(&self, target: &TargetId, volume: &str) -> DeskResult<String> {
        self.inner.open_helper(target, volume).await
    }
    async fn close_helper(&self, target: &TargetId, id: &str) {
        self.inner.close_helper(target, id).await
    }
    async fn import_archive(
        &self,
        target: &TargetId,
        name: &str,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>> {
        then_refresh!(
            self.b,
            target,
            self.inner.import_archive(target, name, file)
        )
    }
}

struct LiveNetworks {
    b: Backend,
    inner: Arc<dyn Networks>,
}

#[async_trait]
impl Networks for LiveNetworks {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Network>> {
        recorded!(self.b, target, self.inner.list(target), networks)
    }
    async fn create(&self, target: &TargetId, spec: NetworkCreateSpec) -> DeskResult<Network> {
        then_refresh!(self.b, target, self.inner.create(target, spec))
    }
    async fn remove(&self, target: &TargetId, id: &str) -> DeskResult<()> {
        then_refresh!(self.b, target, self.inner.remove(target, id))
    }
    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult> {
        let inner = self.inner.clone();
        let t = target.clone();
        let result = self
            .b
            .queue()
            .run(OperationKind::Prune, target, None, |_| async move {
                inner.prune(&t).await
            })
            .await;
        self.b.kick(target);
        result
    }
}

/// Runs `work` with a sink for the lines the command prints; each line, read as Colima's words, is a progress line of the operation, and
/// moves its steps and fraction.
async fn with_lines<T, F, Fut>(reporter: &Reporter, work: F) -> DeskResult<T>
where
    F: FnOnce(async_channel::Sender<String>) -> Fut,
    Fut: std::future::Future<Output = DeskResult<T>>,
{
    let (tx, rx) = async_channel::unbounded::<String>();
    let run = async {
        let result = work(tx.clone()).await;
        tx.close();
        result
    };
    let pump = async {
        while let Ok(line) = rx.recv().await {
            let Some(read) = crate::colima::progress(&line) else {
                continue;
            };
            reporter.line(&read.text);
            if let Some(step) = read.step {
                reporter.begin_step(machine_step(step));
            }
            if let Some(fraction) = read.fraction {
                reporter.fraction(fraction);
            }
        }
    };
    futures_lite::future::zip(run, pump).await.0
}

fn machine_step(step: crate::colima::Step) -> MachineStep {
    use crate::colima::Step;
    match step {
        Step::Download => MachineStep::Download,
        Step::Vm => MachineStep::Vm,
        Step::Docker => MachineStep::Docker,
        Step::KubernetesDownload => MachineStep::KubernetesDownload,
        Step::Kubernetes => MachineStep::Kubernetes,
        Step::DockerCommands => MachineStep::DockerCommands,
    }
}

/// Machine life cycle: every long call is an operation on the machine's target, one at a time per machine.
struct LiveMachines {
    b: Backend,
    inner: Arc<dyn Machines>,
}

impl LiveMachines {
    async fn op<F, Fut>(
        &self,
        kind: OperationKind,
        target: &TargetId,
        steps: Vec<OperationStep>,
        call: F,
    ) -> DeskResult<()>
    where
        F: FnOnce(Arc<dyn Machines>, Reporter) -> Fut + Send,
        Fut: std::future::Future<Output = DeskResult<()>> + Send,
    {
        let inner = self.inner.clone();
        let name = target
            .as_str()
            .strip_prefix("colima/")
            .unwrap_or(target.as_str())
            .to_string();
        let result = self
            .b
            .queue()
            .run(kind, target, None, move |reporter: Reporter| async move {
                // Once the operation's turn comes: does it make sense for the machine as Colima says it is now (S10)?
                let status = inner
                    .list()
                    .await?
                    .into_iter()
                    .find(|m| m.name == name)
                    .map(|m| m.status);
                if let Some(refusal) = lifecycle::refusal(kind, &name, status) {
                    return Err(refusal);
                }
                if let Some(first) = steps.first().map(|s| s.step) {
                    reporter.plan(steps);
                    reporter.begin_step(first);
                }
                call(inner, reporter).await
            })
            .await;
        self.b.sync_soon();
        self.b.kick(target);
        result
    }

    async fn has_kubernetes(&self, target: &TargetId) -> bool {
        self.inner
            .details(target)
            .await
            .map(|m| m.kubernetes)
            .unwrap_or(false)
    }
}

#[async_trait]
impl Machines for LiveMachines {
    async fn list(&self) -> DeskResult<Vec<Machine>> {
        self.inner.list().await
    }
    async fn details(&self, target: &TargetId) -> DeskResult<Machine> {
        self.inner.details(target).await
    }
    async fn config(&self, target: &TargetId) -> DeskResult<MachineConfig> {
        self.inner.config(target).await
    }
    async fn start(&self, target: &TargetId) -> DeskResult<()> {
        let kubernetes = self.has_kubernetes(target).await;
        let steps = plan_steps(OperationKind::Start, kubernetes, false, false);
        let t = target.clone();
        self.op(OperationKind::Start, target, steps, |m, r| async move {
            match m.runner() {
                Some(run) => with_lines(&r, |tx| async move { run.start(&t, &tx).await }).await,
                None => m.start(&t).await,
            }
        })
        .await
    }
    async fn stop(&self, target: &TargetId) -> DeskResult<()> {
        let t = target.clone();
        self.op(OperationKind::Stop, target, vec![], |m, r| async move {
            match m.runner() {
                Some(run) => {
                    with_lines(&r, |tx| async move { run.stop(&t, false, &tx).await }).await
                }
                None => m.stop(&t).await,
            }
        })
        .await
    }
    async fn force_stop(&self, target: &TargetId) -> DeskResult<()> {
        let result = self.inner.force_stop(target).await;
        self.b.kick(target);
        result
    }
    async fn restart(&self, target: &TargetId) -> DeskResult<()> {
        let kubernetes = self.has_kubernetes(target).await;
        let steps = plan_steps(OperationKind::Restart, kubernetes, false, false);
        let t = target.clone();
        self.op(OperationKind::Restart, target, steps, |m, r| async move {
            match m.runner() {
                Some(run) => with_lines(&r, |tx| async move { run.restart(&t, &tx).await }).await,
                None => m.restart(&t).await,
            }
        })
        .await
    }
    async fn create(&self, config: MachineConfig) -> DeskResult<TargetId> {
        if let Some(problem) = lifecycle::new_name_problem(&config.name) {
            return Err(problem);
        }
        // The file system ignores case: `Default` would write into the config of `default`.
        let taken = self
            .inner
            .list()
            .await?
            .iter()
            .any(|m| m.name.eq_ignore_ascii_case(&config.name));
        if taken {
            return Err(lifecycle::refusal(
                OperationKind::Create,
                &config.name,
                Some(MachineStatus::Stopped),
            )
            .expect("a create on an existing machine is refused"));
        }
        let target = TargetId::colima(&config.name);
        let steps = plan_steps(OperationKind::Create, config.kubernetes, true, false);
        let created = Arc::new(std::sync::Mutex::new(None));
        let slot = created.clone();
        self.op(OperationKind::Create, &target, steps, |m, r| async move {
            let id = match m.runner() {
                Some(run) => {
                    with_lines(&r, |tx| async move { run.create(config, &tx).await }).await?
                }
                None => m.create(config).await?,
            };
            *slot.lock().unwrap() = Some(id);
            Ok(())
        })
        .await?;
        let id = created.lock().unwrap().take();
        Ok(id.unwrap_or(target))
    }
    async fn edit(&self, config: MachineConfig) -> DeskResult<()> {
        let target = TargetId::colima(&config.name);
        let steps = plan_steps(OperationKind::Edit, config.kubernetes, false, false);
        self.op(OperationKind::Edit, &target, steps, |m, r| async move {
            match m.runner() {
                Some(run) => with_lines(&r, |tx| async move { run.edit(config, &tx).await }).await,
                None => m.edit(config).await,
            }
        })
        .await
    }
    async fn delete(&self, target: &TargetId, with_data: bool) -> DeskResult<()> {
        let t = target.clone();
        self.op(OperationKind::Delete, target, vec![], |m, r| async move {
            match m.runner() {
                Some(run) => {
                    with_lines(&r, |tx| async move { run.delete(&t, with_data, &tx).await }).await
                }
                None => m.delete(&t, with_data).await,
            }
        })
        .await
    }
    async fn usage(&self, target: &TargetId) -> DeskResult<VmUsage> {
        self.inner.usage(target).await
    }
    async fn version(&self) -> DeskResult<String> {
        self.inner.version().await
    }
    async fn logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>> {
        self.inner.logs(target).await
    }
    async fn process(&self, target: &TargetId) -> DeskResult<MachineProcessSample> {
        self.inner.process(target).await
    }
}

/// The connection list with the backend's own view of each target's reachability (the poller has seen it most recently).
struct LiveConnections {
    b: Backend,
    inner: Arc<dyn Connections>,
}

#[async_trait]
impl Connections for LiveConnections {
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>> {
        let mut list = self.inner.list().await?;
        for status in &mut list {
            let Some(snapshot) = self.b.store().snapshot(&status.connection.id()) else {
                continue;
            };
            if matches!(snapshot.reachability, Reachability::Connecting) {
                continue;
            }
            // A Colima machine runs or not as Colima says (`colima list`, read just now, what Overview and Machines show); the poller's
            // reading may be older (a start or stop made outside the window, a back-off), so it never overrides that (R07-4).
            if matches!(
                status.connection.kind,
                desk_model::TargetKind::Colima { .. }
            ) {
                if status.reachability.is_reachable() && snapshot.reachability.is_reachable() {
                    status.containers = Some(snapshot.containers.len() as u32);
                }
                // Colima says it runs but Docker inside it refuses (its socket is there): every page and the head say Docker is not
                // answering (r07 H3). A missing socket (a stop the poller saw before a start) never overrides Colima's answer.
                if let Reachability::Unreachable { error, .. } = &snapshot.reachability {
                    if status.reachability.is_reachable()
                        && desk_model::engine_names::docker_not_answering(error)
                    {
                        status.reachability = snapshot.reachability.clone();
                    }
                }
                continue;
            }
            status.reachability = snapshot.reachability.clone();
            if snapshot.last_seen.is_some() {
                status.last_seen = snapshot.last_seen;
            }
            if snapshot.refreshed.is_some() && snapshot.reachability.is_reachable() {
                status.containers = Some(snapshot.containers.len() as u32);
                if !snapshot.pods.is_empty() {
                    status.pods = Some(snapshot.pods.len() as u32);
                }
            }
        }
        Ok(list)
    }
    async fn add(&self, connection: Connection) -> DeskResult<TargetId> {
        let result = self.inner.add(connection).await;
        self.b.sync_soon();
        result
    }
    async fn update(&self, connection: Connection) -> DeskResult<()> {
        let result = self.inner.update(connection).await;
        self.b.sync_soon();
        result
    }
    /// The answer is also the target's reachability at once (backend-S20): after Sign in the list no longer says the sign-in expired
    /// while the poller waits out its back-off.
    async fn test(&self, connection: &Connection) -> DeskResult<TestReport> {
        let report = self.inner.test(connection).await;
        if let Ok(r) = &report {
            self.b.record_test(&connection.id(), &r.reachability);
        }
        report
    }
    async fn remove(&self, target: &TargetId) -> DeskResult<()> {
        let result = self.inner.remove(target).await;
        self.b.sync_soon();
        result
    }
    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>> {
        self.inner.ssh_hosts().await
    }
    async fn kubeconfig(&self, path: Option<&str>) -> DeskResult<Kubeconfig> {
        self.inner.kubeconfig(path).await
    }
    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>> {
        self.inner.importable_docker_contexts().await
    }
    async fn activity(&self, limit: usize) -> DeskResult<Vec<ActivityEntry>> {
        self.inner.activity(limit).await
    }
}
