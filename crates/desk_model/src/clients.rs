//! The client traits: the one boundary between the pages (`desk_state`, `desk_ui`) and whatever answers (`desk_fakes` now, `desk_core`
//! later). Counterpart of `Sources/DeskKit/Clients/*.swift`.
//!
//! # The style (one for every trait)
//!
//! * **Calls** are `async fn` in a trait marked `#[async_trait]`: the futures are `Send`, the traits are dyn-compatible, so the app
//!   holds `Arc<dyn Containers>` and picks the fake or the live client at one place ([`DeskClients`]). Nothing in this crate names an
//!   executor: GPUI runs the futures on its own executor, tests run them with `futures_lite::future::block_on`.
//! * **Streams** (logs, stats, pull progress, operations) are `async_channel::Receiver<DeskResult<T>>` ([`EventStream`]). The stream
//!   ends when the channel closes; an error is the last item. Dropping the receiver cancels the work behind it.
//! * **Every call that acts on a target takes the [`TargetId`]** it acts on, first. Calls that do not (the connection list, settings, the
//!   operation queue) say so by having none.
//! * **Errors** are [`DeskError`] (a code, a plain message and a hint).
//!
//! Why not plain `async fn` in traits without the macro: those traits cannot be made into `dyn` objects, and the app needs to swap
//! implementations at run time (`--world busy-20` against a real engine). Why not a stream trait: `async_channel` is executor-neutral,
//! cheap to clone and plain to test.

use crate::*;
use async_channel::{Receiver, Sender};
use async_trait::async_trait;
use std::path::Path;
use std::sync::Arc;

/// A stream of results. See the module docs.
pub type EventStream<T> = Receiver<DeskResult<T>>;

/// An interactive terminal session (container, machine or pod).
#[async_trait]
pub trait TerminalSession: Send + Sync {
    /// Bytes the program prints. Closes when the session ends.
    fn output(&self) -> Receiver<Vec<u8>>;
    async fn write(&self, bytes: &[u8]) -> DeskResult<()>;
    async fn resize(&self, size: TerminalSize) -> DeskResult<()>;
    /// The exit code once the session has ended.
    async fn exit_code(&self) -> Option<i32>;
    async fn close(&self);
}

/// Colima machines (profiles). A machine's [`TargetId`] is `TargetId::colima(profile)`.
///
/// Next consumer: the Machines page and the machine sheet (`desk_state::machines`), the menu bar panel.
#[async_trait]
pub trait Machines: Send + Sync {
    /// Every Colima machine on this computer (no target: they are the Colima targets).
    async fn list(&self) -> DeskResult<Vec<Machine>>;
    async fn details(&self, target: &TargetId) -> DeskResult<Machine>;
    async fn config(&self, target: &TargetId) -> DeskResult<MachineConfig>;
    async fn start(&self, target: &TargetId) -> DeskResult<()>;
    async fn stop(&self, target: &TargetId) -> DeskResult<()>;
    async fn force_stop(&self, target: &TargetId) -> DeskResult<()>;
    async fn restart(&self, target: &TargetId) -> DeskResult<()>;
    /// Creates and starts a machine; returns its target id.
    async fn create(&self, config: MachineConfig) -> DeskResult<TargetId>;
    async fn edit(&self, config: MachineConfig) -> DeskResult<()>;
    async fn delete(&self, target: &TargetId, with_data: bool) -> DeskResult<()>;
    async fn usage(&self, target: &TargetId) -> DeskResult<VmUsage>;
    /// Colima's own version.
    async fn version(&self) -> DeskResult<String>;
    async fn logs(&self, target: &TargetId) -> DeskResult<Vec<MachineLog>>;
    async fn process(&self, target: &TargetId) -> DeskResult<MachineProcessSample>;
    /// What runs the long calls (`start`, `stop`, `restart`, `create`, `edit`, `delete`) and says what the command prints while it runs.
    /// None (the default) when the client has no lines to tell: the backend then runs the plain calls above.
    fn runner(&self) -> Option<Arc<dyn MachineRunner>> {
        None
    }
}

/// The long machine calls with the lines the command prints as they come (Colima's own words), so an operation can show its progress.
/// Every call sends the lines to `progress` while it runs and returns when the command ends.
#[async_trait]
pub trait MachineRunner: Send + Sync {
    async fn start(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()>;
    async fn stop(
        &self,
        target: &TargetId,
        force: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()>;
    async fn restart(&self, target: &TargetId, progress: &Sender<String>) -> DeskResult<()>;
    async fn delete(
        &self,
        target: &TargetId,
        with_data: bool,
        progress: &Sender<String>,
    ) -> DeskResult<()>;
    /// Creates and starts; returns the machine's target.
    async fn create(
        &self,
        config: MachineConfig,
        progress: &Sender<String>,
    ) -> DeskResult<TargetId>;
    async fn edit(&self, config: MachineConfig, progress: &Sender<String>) -> DeskResult<()>;
}

/// Containers of a Docker target.
///
/// Next consumer: the Containers page (`desk_state::containers`) and its New Container sheet.
#[async_trait]
pub trait Containers: Send + Sync {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Container>>;
    async fn inspect(&self, target: &TargetId, id: &str) -> DeskResult<ContainerDetails>;
    async fn act(&self, target: &TargetId, id: &str, action: ContainerAction) -> DeskResult<()>;
    async fn kill_signal(&self, target: &TargetId, id: &str, signal: &str) -> DeskResult<()>;
    /// One action on every member of a Compose project, with a result per member.
    async fn project_action(
        &self,
        target: &TargetId,
        project: &str,
        action: ContainerAction,
    ) -> DeskResult<Vec<ProjectMemberResult>>;
    async fn remove_project(
        &self,
        target: &TargetId,
        project: &str,
        force: bool,
    ) -> DeskResult<Vec<ProjectMemberResult>>;
    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()>;
    /// The Docker event stream of the target.
    async fn events(&self, target: &TargetId) -> DeskResult<EventStream<ContainerEvent>>;
    /// New Container: pulls the image when missing, then creates (the container is created, not started).
    async fn create(
        &self,
        target: &TargetId,
        spec: ContainerCreateSpec,
    ) -> DeskResult<EventStream<ContainerCreateStep>>;
    async fn exposed_ports(&self, target: &TargetId, image: &str) -> DeskResult<Vec<PortMapping>>;
}

/// Terminal sessions.
///
/// Next consumer: the Terminal tab of Containers, Machines and Kubernetes pods.
#[async_trait]
pub trait Exec: Send + Sync {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        command: &[String],
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>>;
    /// A shell in a Colima machine (`colima ssh`).
    async fn machine(
        &self,
        target: &TargetId,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>>;
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        size: TerminalSize,
    ) -> DeskResult<Arc<dyn TerminalSession>>;
}

/// Logs of containers and pods.
///
/// Next consumer: the Logs tab of Containers and of Kubernetes pods.
#[async_trait]
pub trait Logs: Send + Sync {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
        options: LogOptions,
    ) -> DeskResult<EventStream<LogLine>>;
    async fn pod(
        &self,
        target: &TargetId,
        namespace: &str,
        pod: &str,
        container: Option<&str>,
        tail: Option<u32>,
        previous: bool,
    ) -> DeskResult<EventStream<LogLine>>;
}

/// Resource use, as streams of samples.
///
/// Next consumer: the Stats tab of Containers, the Machines Stats tab and the Monitor page (`desk_state::monitor`).
#[async_trait]
pub trait Stats: Send + Sync {
    async fn container(
        &self,
        target: &TargetId,
        id: &str,
    ) -> DeskResult<EventStream<ContainerStats>>;
    /// One sample per running container, each tick.
    async fn all(&self, target: &TargetId) -> DeskResult<EventStream<Vec<ContainerStats>>>;
    /// The machine's usage (Colima targets).
    async fn machine(&self, target: &TargetId) -> DeskResult<EventStream<VmUsage>>;
}

/// Files inside a container (the Files tab; also an image's scratch container and a volume's helper).
///
/// Next consumer: the Files tab of Containers, Images and Volumes.
#[async_trait]
pub trait Archive: Send + Sync {
    async fn list(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<Vec<FileEntry>>;
    async fn listing(&self, target: &TargetId, id: &str, path: &str) -> DeskResult<FileListing>;
    /// The first `max_bytes` of a file.
    async fn read(
        &self,
        target: &TargetId,
        id: &str,
        path: &str,
        max_bytes: usize,
    ) -> DeskResult<Vec<u8>>;
}

/// Next consumer: the Images page (`desk_state::images`).
#[async_trait]
pub trait Images: Send + Sync {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<ContainerImage>>;
    /// Pulls an image; progress lines, then the stream ends (the image is in the list then).
    async fn pull(
        &self,
        target: &TargetId,
        reference: &str,
    ) -> DeskResult<EventStream<PullProgress>>;
    async fn remove(&self, target: &TargetId, id: &str, force: bool) -> DeskResult<()>;
    /// `all`: every unused image, not only the dangling ones.
    async fn prune(&self, target: &TargetId, all: bool) -> DeskResult<PruneResult>;
    /// Docker Hub search (needs no target).
    async fn search(&self, term: &str, limit: usize) -> DeskResult<Vec<HubImage>>;
    async fn tags(&self, repository: &str) -> DeskResult<Vec<HubTag>>;
    /// `docker load` from a file.
    async fn load(&self, target: &TargetId, file: &Path)
        -> DeskResult<EventStream<UploadProgress>>;
    /// A temporary container of an image for its Files tab (started, and created without starting).
    async fn start_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String>;
    async fn create_scratch(&self, target: &TargetId, reference: &str) -> DeskResult<String>;
    async fn remove_scratch(&self, target: &TargetId, id: &str);
}

/// Next consumer: the Volumes page (`desk_state::volumes`).
#[async_trait]
pub trait Volumes: Send + Sync {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Volume>>;
    async fn create(&self, target: &TargetId, name: &str) -> DeskResult<Volume>;
    async fn remove(&self, target: &TargetId, name: &str, force: bool) -> DeskResult<()>;
    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult>;
    /// A helper container that mounts the volume, for its Files tab; returns the id to give [`Archive`].
    async fn open_helper(&self, target: &TargetId, volume: &str) -> DeskResult<String>;
    async fn close_helper(&self, target: &TargetId, id: &str);
    async fn import_archive(
        &self,
        target: &TargetId,
        name: &str,
        file: &Path,
    ) -> DeskResult<EventStream<UploadProgress>>;
}

/// Next consumer: the Networks page (`desk_state::networks`).
#[async_trait]
pub trait Networks: Send + Sync {
    async fn list(&self, target: &TargetId) -> DeskResult<Vec<Network>>;
    async fn create(&self, target: &TargetId, spec: NetworkCreateSpec) -> DeskResult<Network>;
    async fn remove(&self, target: &TargetId, id: &str) -> DeskResult<()>;
    async fn prune(&self, target: &TargetId) -> DeskResult<PruneResult>;
}

/// Kubernetes. The target is a Kubernetes target: a kubeconfig context, or a Colima machine's own cluster (`kube/colima`).
///
/// Next consumer: the Kubernetes page (`desk_state::kube`).
#[async_trait]
pub trait Kube: Send + Sync {
    async fn namespaces(&self, target: &TargetId) -> DeskResult<Vec<String>>;
    async fn pods(&self, target: &TargetId, namespace: Option<&str>) -> DeskResult<Vec<Pod>>;
    async fn services(
        &self,
        target: &TargetId,
        namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeService>>;
    async fn delete(
        &self,
        target: &TargetId,
        kind: KubeObjectKind,
        namespace: &str,
        name: &str,
    ) -> DeskResult<()>;
    async fn port_forward(
        &self,
        target: &TargetId,
        namespace: &str,
        service: &str,
        remote_port: u16,
        local_port: Option<u16>,
    ) -> DeskResult<PortForward>;
    async fn stop_port_forward(&self, id: &str) -> DeskResult<()>;
    async fn port_forwards(&self) -> DeskResult<Vec<PortForward>>;
    async fn top(&self, target: &TargetId, namespace: &str, pod: &str) -> DeskResult<PodMetrics>;
    /// Runs the kubeconfig's own sign-in for a cluster whose sign-in expired (its exec plugin, which may open the browser) and waits for
    /// it for minutes, not seconds (docs/spec-connections-ia.md ia-S62). `Ok` when the cluster answers after it. A client that cannot
    /// says so.
    async fn sign_in(&self, _target: &TargetId) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }

    // ---- R07: the kinds a cluster is managed with day to day (docs/spec-kube-remote.md). A client that cannot says so. ----

    /// One kind of workload: `kubectl get <kind> [-n ns | -A] -o json` (one list per kind, never one call per row).
    async fn workloads(
        &self,
        _target: &TargetId,
        _kind: WorkloadKind,
        _namespace: Option<&str>,
    ) -> DeskResult<Vec<Workload>> {
        Err(DeskError::not_built_yet())
    }
    async fn nodes(&self, _target: &TargetId) -> DeskResult<Vec<KubeNode>> {
        Err(DeskError::not_built_yet())
    }
    /// `kubectl top nodes`; `Ok(None)` when the cluster has no metrics-server.
    async fn node_metrics(&self, _target: &TargetId) -> DeskResult<Option<Vec<NodeMetrics>>> {
        Ok(None)
    }
    /// Events, newest first; `object` narrows them to one object (`Pod`, `web-1`).
    async fn events(
        &self,
        _target: &TargetId,
        _namespace: Option<&str>,
        _object: Option<(&str, &str)>,
    ) -> DeskResult<Vec<KubeEvent>> {
        Err(DeskError::not_built_yet())
    }
    async fn config_maps(
        &self,
        _target: &TargetId,
        _namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeConfigMap>> {
        Err(DeskError::not_built_yet())
    }
    /// Secrets with their keys only: no value is kept.
    async fn secrets(
        &self,
        _target: &TargetId,
        _namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeSecret>> {
        Err(DeskError::not_built_yet())
    }
    /// One value of a secret, decoded, when the person asks for it.
    async fn secret_value(
        &self,
        _target: &TargetId,
        _namespace: &str,
        _name: &str,
        _key: &str,
    ) -> DeskResult<String> {
        Err(DeskError::not_built_yet())
    }
    async fn ingresses(
        &self,
        _target: &TargetId,
        _namespace: Option<&str>,
    ) -> DeskResult<Vec<KubeIngress>> {
        Err(DeskError::not_built_yet())
    }
    /// The whole of one pod.
    async fn pod_detail(
        &self,
        _target: &TargetId,
        _namespace: &str,
        _name: &str,
    ) -> DeskResult<PodDetail> {
        Err(DeskError::not_built_yet())
    }
    /// An object as YAML (`kubectl get <kind> <name> -o yaml`), read-only.
    async fn yaml(
        &self,
        _target: &TargetId,
        _kind: &str,
        _namespace: Option<&str>,
        _name: &str,
    ) -> DeskResult<String> {
        Err(DeskError::not_built_yet())
    }
    /// Runs one command in a container to its end (`kubectl exec POD -c C -- sh -c CMD`), with a deadline.
    async fn exec_command(
        &self,
        _target: &TargetId,
        _namespace: &str,
        _pod: &str,
        _container: Option<&str>,
        _command: &str,
    ) -> DeskResult<ExecOutput> {
        Err(DeskError::not_built_yet())
    }
    /// Opens the system terminal on `kubectl exec -it` into the container; returns the command line it runs.
    async fn open_shell_in_terminal(
        &self,
        _target: &TargetId,
        _namespace: &str,
        _pod: &str,
        _container: Option<&str>,
    ) -> DeskResult<String> {
        Err(DeskError::not_built_yet())
    }
    /// `kubectl scale <kind>/<name> --replicas=N`.
    async fn scale(
        &self,
        _target: &TargetId,
        _kind: WorkloadKind,
        _namespace: &str,
        _name: &str,
        _replicas: u32,
    ) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
    /// `kubectl rollout restart <kind>/<name>`.
    async fn rollout_restart(
        &self,
        _target: &TargetId,
        _kind: WorkloadKind,
        _namespace: &str,
        _name: &str,
    ) -> DeskResult<()> {
        Err(DeskError::not_built_yet())
    }
    /// The server's version (`v1.31.2`).
    async fn server_version(&self, _target: &TargetId) -> DeskResult<String> {
        Err(DeskError::not_built_yet())
    }
}

/// The stored connections and what is known about them (`connections.json`, `~/.ssh/config`, kubeconfig files, Docker contexts).
///
/// Next consumer: the Connections page, the Add connection sheet and the shell's target chip (`desk_state::connections`, `desk_state::app`).
#[async_trait]
pub trait Connections: Send + Sync {
    /// Every target the app manages, with its reachability: Colima machines first, then the stored connections.
    async fn list(&self) -> DeskResult<Vec<ConnectionStatus>>;
    /// Stores a connection; returns its target id. An id that exists already is an error.
    async fn add(&self, connection: Connection) -> DeskResult<TargetId>;
    /// Changes the name, group, tags or favourite mark of a stored connection.
    async fn update(&self, connection: Connection) -> DeskResult<()>;
    /// Tries the connection without storing it (the sheet's Test button).
    async fn test(&self, connection: &Connection) -> DeskResult<TestReport>;
    async fn remove(&self, target: &TargetId) -> DeskResult<()>;
    /// The hosts of `~/.ssh/config`.
    async fn ssh_hosts(&self) -> DeskResult<Vec<SshHostEntry>>;
    /// The contexts of a kubeconfig file (the default one when `path` is none).
    async fn kubeconfig(&self, path: Option<&str>) -> DeskResult<Kubeconfig>;
    /// Docker contexts with `ssh://` or `tcp://` endpoints, for Import.
    async fn importable_docker_contexts(&self) -> DeskResult<Vec<DeskContext>>;
    /// The local activity log, newest first.
    async fn activity(&self, limit: usize) -> DeskResult<Vec<ActivityEntry>>;
}

/// File > Migrate from Docker Desktop… (D-042): finds Docker Desktop through its Docker context, reads what it has, and copies one item at a
/// time into a Colima machine. Docker Desktop is only read; nothing there is changed or deleted. A client with no Docker Desktop (the
/// Linux build, a world that has none) finds none.
///
/// Next consumer: the Migrate sheet and its background job (`desk_state::migrate`).
#[async_trait]
pub trait Migration: Send + Sync {
    /// Docker Desktop's context and whether its socket answers.
    async fn find(&self) -> DockerDesktopStatus {
        DockerDesktopStatus::NotInstalled
    }
    /// Every engine to copy from, Docker Desktop first, then OrbStack when its context answers (ia-S68). The default: Docker Desktop
    /// alone, from [`Migration::find`], when its context exists.
    async fn sources(&self) -> Vec<MigrationOrigin> {
        match self.find().await {
            DockerDesktopStatus::NotInstalled => vec![],
            status => vec![MigrationOrigin::docker_desktop(status)],
        }
    }
    /// What Docker Desktop has (images with their tags, volumes with sizes, containers with their settings).
    async fn inventory(&self, _socket: &str) -> DeskResult<MigrationInventory> {
        Err(DeskError::not_built_yet())
    }
    /// The names the Colima machine has already.
    async fn target_names(&self, _machine: &str) -> DeskResult<MigrationTargetNames> {
        Err(DeskError::not_built_yet())
    }
    /// The machine's free disk room in bytes when the names do not carry it (`MigrationTargetNames::free_bytes`): a separate read, as it
    /// may take a second (`colima ssh … df`), so only the Migrate sheet asks (ia-S59). None: unknown.
    async fn free_bytes(&self, _machine: &str) -> Option<i64> {
        None
    }
    /// Copies one item from Docker Desktop's socket into the machine; the stream says the bytes moved so far and ends when the item is on
    /// the machine (an error is the last item). Dropping the stream stops the copy.
    async fn copy(
        &self,
        _socket: &str,
        _machine: &str,
        _item: &MigrationItem,
    ) -> DeskResult<EventStream<MigrationProgress>> {
        Err(DeskError::not_built_yet())
    }
}

/// A client that finds no Docker Desktop (the command line, the Linux build).
pub struct NoMigration;

#[async_trait]
impl Migration for NoMigration {}

/// The queue of long operations, over every target.
///
/// Next consumer: the operations popover of the shell and the Machines page.
#[async_trait]
pub trait Operations: Send + Sync {
    /// The queue now.
    async fn current(&self) -> Vec<DeskOperation>;
    /// The whole queue, sent again at every change.
    fn updates(&self) -> Receiver<Vec<DeskOperation>>;
    async fn cancel(&self, id: &str) -> DeskResult<()>;
}

/// Next consumer: the Settings page (`desk_state::settings`).
#[async_trait]
pub trait Settings: Send + Sync {
    async fn load(&self) -> DeskResult<DeskSettings>;
    async fn save(&self, settings: DeskSettings) -> DeskResult<()>;
    async fn launch_at_login(&self) -> DeskResult<bool>;
    async fn set_launch_at_login(&self, on: bool) -> DeskResult<()>;

    /// General > Updates: what the updater says. `None` when this client has no updater (a fake world): the page keeps its own value.
    async fn updates(&self) -> DeskResult<Option<UpdatesInfo>> {
        Ok(None)
    }
    /// Check for Updates. A client with no updater says the copy is up to date.
    async fn check_for_updates(&self) -> DeskResult<UpdateCheck> {
        Ok(UpdateCheck::UpToDate)
    }
    /// The two switches of General > Updates: automatic checks and automatic downloads.
    async fn set_updates(
        &self,
        _automatic_checks: bool,
        _automatic_downloads: bool,
    ) -> DeskResult<()> {
        Ok(())
    }
}

/// The host computer and facts about a target's engine.
///
/// Next consumer: the machine sheet (host limits), Settings, the Monitor page and the Connections page (engine facts).
#[async_trait]
pub trait System: Send + Sync {
    async fn colima_path(&self) -> DeskResult<Option<String>>;
    async fn host_resources(&self) -> DeskResult<HostResources>;
    /// Docker's `/version` and `/info` of a target.
    async fn engine_info(&self, target: &TargetId) -> DeskResult<EngineInfo>;
    /// Docker's `/system/df` of a target.
    async fn disk_usage(&self, target: &TargetId) -> DeskResult<DiskUsage>;
    /// The local Docker contexts.
    async fn docker_contexts(&self) -> DeskResult<Vec<DeskContext>>;
    async fn use_docker_context(&self, name: &str) -> DeskResult<()>;
    /// Where a socket path points when it is a link (`/var/run/docker.sock` on a Mac with OrbStack or Docker Desktop), so the first run
    /// can say what the system socket is. `None`: not a link, or this client cannot tell.
    async fn resolve_socket(&self, _path: &str) -> Option<String> {
        None
    }
    /// Whether a socket path is there at all (a link counts, even a dangling one). A system Docker socket that is not there is no
    /// engine to list ("Docker, not running" on a Mac that never had Docker).
    async fn socket_exists(&self, _path: &str) -> bool {
        true
    }
}

/// Every client, one place for the app to choose between the fake world and the live engine.
#[derive(Clone)]
pub struct DeskClients {
    pub machines: Arc<dyn Machines>,
    pub containers: Arc<dyn Containers>,
    pub exec: Arc<dyn Exec>,
    pub logs: Arc<dyn Logs>,
    pub stats: Arc<dyn Stats>,
    pub archive: Arc<dyn Archive>,
    pub images: Arc<dyn Images>,
    pub volumes: Arc<dyn Volumes>,
    pub networks: Arc<dyn Networks>,
    pub kube: Arc<dyn Kube>,
    pub connections: Arc<dyn Connections>,
    pub operations: Arc<dyn Operations>,
    pub settings: Arc<dyn Settings>,
    pub system: Arc<dyn System>,
    /// Install Colima (probe, plan, run a step); a stub until the install job lands.
    pub install: Arc<dyn Install>,
    /// Migrate from Docker Desktop (the Mac only; elsewhere it finds no Docker Desktop).
    pub migration: Arc<dyn Migration>,
}
