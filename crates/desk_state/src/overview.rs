// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Overview page (docs/spec-connections-ia.md ia-S45 to S58, ia-S61; cases CASE-IA-29 to CASE-IA-34): the first page of every
//! connection window. It says what the connection is and how it stands, from the clients the other pages read (machines, containers,
//! images, volumes, Kubernetes, connections, the Docker contexts); it fetches nothing a second way.
//!
//! The kind of connection follows from the target the window shows ([`OverviewKind::of`]): a Colima machine, a local engine (a unix
//! socket), a remote Docker host, or a cluster. On Colima it also offers the copy from Docker Desktop (the migration card, ia-S55 to
//! S57) and the docker command's context (ia-S49). A cluster that needs its sign-in shows only the sign-in card ([`crate::sign_in`]).

use crate::app::Page;
use crate::case_path;
use crate::compose::{PresentationAction, Presents, ReducerExt};
use crate::deps::NavigationRequest;
use crate::jobs::{finished_ids, JobId, JobPage, Jobs, JobsState};
use crate::shell::{needs_sign_in, short_version, DockerTarget, NoTarget};
use crate::sign_in::{self, SignInAction, SignInDelegate, SignInState};
use crate::{Effect, Reduce, Reducer};
use desk_model::{
    Connection, ConnectionStatus, Container, DeskError, DockerEndpoint, EngineInfo, Machine,
    MachineStatus, MigrationInventory, MigrationKind, MigrationPlan, MigrationTargetNames, Pod,
    TargetId, TargetKind,
};
use std::collections::BTreeSet;

/// What kind of connection the window shows, from its target alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverviewKind {
    /// A Colima machine of Colima on this computer.
    Colima,
    /// Another engine on this computer (a unix socket).
    Local,
    /// An SSH, TLS or TCP Docker host.
    Remote,
    Cluster,
}

impl OverviewKind {
    pub fn of(target: &TargetId) -> OverviewKind {
        let s = target.as_str();
        if s.starts_with("colima/") {
            OverviewKind::Colima
        } else if s.starts_with("kube/") {
            OverviewKind::Cluster
        } else if s.starts_with("docker/unix://") {
            OverviewKind::Local
        } else {
            OverviewKind::Remote
        }
    }

    pub fn has_docker(self) -> bool {
        !matches!(self, OverviewKind::Cluster)
    }
}

/// How many running containers the list shows (ia-S48).
pub const RUNNING_SHOWN: usize = 6;

/// A Start or Stop under way (ia-S46).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineBusy {
    Starting,
    Stopping,
    /// Restart: the machine runs but its Docker does not answer (containers-list-S64).
    Restarting,
}

/// One count of the counts row; each opens its page (ia-S47, S53).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountKind {
    Containers,
    Images,
    Volumes,
    Pods,
    Namespaces,
}

impl CountKind {
    /// The part of the test id after `overview.count.`.
    pub fn slug(self) -> &'static str {
        match self {
            CountKind::Containers => "containers",
            CountKind::Images => "images",
            CountKind::Volumes => "volumes",
            CountKind::Pods => "pods",
            CountKind::Namespaces => "namespaces",
        }
    }

    fn page(self) -> Page {
        match self {
            CountKind::Containers => Page::Containers,
            CountKind::Images => Page::Images,
            CountKind::Volumes => Page::Volumes,
            CountKind::Pods | CountKind::Namespaces => Page::Kubernetes,
        }
    }
}

/// One count as the row shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Count {
    pub kind: CountKind,
    /// "14 of 20", "12", "…" while it is read.
    pub value: String,
    /// "containers running", "images".
    pub label: String,
}

/// One running container (ia-S48).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningRow {
    pub id: String,
    pub name: String,
    pub image: String,
    /// ":8080 → 80", when it publishes a port.
    pub port: Option<String>,
}

/// What Docker Desktop has to copy, for the migration card (ia-S55).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MigrateFound {
    /// "Docker Desktop".
    pub source: String,
    pub images: usize,
    pub volumes: usize,
    pub containers: usize,
    pub bytes: i64,
}

impl MigrateFound {
    pub fn from_inventory(source: &str, inventory: &MigrationInventory) -> Option<MigrateFound> {
        if inventory.is_empty() {
            return None;
        }
        let bytes = inventory.images.iter().map(|i| i.size).sum::<i64>()
            + inventory.volumes.iter().map(|v| v.size).sum::<i64>();
        Some(MigrateFound {
            source: source.to_string(),
            images: inventory.images.len(),
            volumes: inventory.volumes.len(),
            containers: inventory.containers.len(),
            bytes,
        })
    }

    /// What is left to copy: the plan of every kind against the names the machine has already (ia-S55). An item already on the machine
    /// (copied before, or made there by hand) is not counted, so the card hides once the machine has everything.
    pub fn from_plan(source: &str, plan: &MigrationPlan) -> Option<MigrateFound> {
        if plan.items.is_empty() {
            return None;
        }
        Some(MigrateFound {
            source: source.to_string(),
            images: plan.count(MigrationKind::Images),
            volumes: plan.count(MigrationKind::Volumes),
            containers: plan.count(MigrationKind::Containers),
            bytes: plan.total_bytes(),
        })
    }

    /// What the source has that the machine lacks; the whole inventory when the machine's names cannot be read.
    pub fn left_to_copy(
        source: &str,
        inventory: &MigrationInventory,
        names: Option<&MigrationTargetNames>,
    ) -> Option<MigrateFound> {
        match names {
            Some(names) => MigrateFound::from_plan(
                source,
                &MigrationPlan::make(inventory, names, &MigrationKind::ALL.into_iter().collect()),
            ),
            None => MigrateFound::from_inventory(source, inventory),
        }
    }

    /// "Copy your containers, images and volumes from Docker Desktop to Colima".
    pub fn title(&self) -> String {
        format!(
            "Copy your containers, images and volumes from {} to Colima",
            self.source
        )
    }

    /// "4 images, 2 volumes and 3 containers (790 MB). Docker Desktop keeps everything."
    pub fn line(&self) -> String {
        let mut parts = vec![];
        for (n, one, many) in [
            (self.images, "image", "images"),
            (self.volumes, "volume", "volumes"),
            (self.containers, "container", "containers"),
        ] {
            if n > 0 {
                parts.push(format!("{n} {}", if n == 1 { one } else { many }));
            }
        }
        let list = match parts.as_slice() {
            [] => String::new(),
            [one] => one.clone(),
            [a, b] => format!("{a} and {b}"),
            [a, b, c] => format!("{a}, {b} and {c}"),
            _ => parts.join(", "),
        };
        format!(
            "{list} ({}). {} keeps everything.",
            crate::images::fmt::size_text(self.bytes),
            self.source
        )
    }
}

pub const REVIEW_AND_COPY: &str = "Review and copy…";
pub const USE_FOR_DOCKER: &str = "Use for docker commands";
pub const NO_RUNNING: &str = "No container is running.";
pub const RUNNING_TITLE: &str = "Running containers";

#[derive(Debug, Clone, PartialEq)]
pub struct OverviewState {
    /// The target the window shows (none: there is none, [`OverviewState::no_target`] says why).
    pub target: Option<TargetId>,
    pub no_target: Option<NoTarget>,
    /// The connection as the list says it (reachability, versions).
    pub status: Option<ConnectionStatus>,
    pub machine: Option<Machine>,
    /// Colima's list was read (the machine is known, or known to be missing): until then the head says "Reading <machine>…" (H4).
    pub machine_read: bool,
    /// The machine runs but its Docker does not answer (containers-list-S64): the counts and lists are gone, the head says so.
    pub engine_down: Option<DeskError>,
    pub engine: Option<EngineInfo>,
    pub containers: Option<Vec<Container>>,
    pub images: Option<usize>,
    pub volumes: Option<usize>,
    pub namespaces: Option<usize>,
    pub pods: Option<Vec<Pod>>,
    /// A read failed: its words (the page shows what it has, and this line).
    pub error: Option<String>,
    pub docker: DockerTarget,
    pub busy: Option<MachineBusy>,
    pub migrate: Option<MigrateFound>,
    /// The settings say the migration card was closed (ia-S57); `None` until they are read.
    pub migrate_dismissed: Option<bool>,
    /// The sign-in card of a cluster that needs it (ia-S61).
    pub sign_in: Presents<SignInState>,
    pub toast: Option<String>,
    /// The reads under way (the Refresh button turns while there are some).
    pub reading: u32,
    /// The window's jobs: a migration (or a container, image or volume job) that ends reads the page again (ia-S60).
    pub jobs: Jobs,
    pub jobs_seen: BTreeSet<JobId>,
    /// The cluster's health (R07, kube-remote-S25/S26): read when the view asks ([`OverviewAction::HealthWanted`]).
    pub health: Option<Result<crate::kube_more::ClusterHealth, String>>,
    pub health_reading: bool,
    /// The page follows Docker's events stream of its target (containers-list-S66): an event reads the counts again, a break reads
    /// Docker again (and so learns it stopped answering, as Containers and Volumes do).
    pub following: bool,
    /// A cluster whose lists failed (kube-remote-S31): the headline says it cannot be read, whatever the connection test said.
    pub kube_failed: bool,
}

impl OverviewState {
    pub fn new(target: Option<TargetId>, no_target: Option<NoTarget>) -> Self {
        Self {
            target,
            no_target,
            status: None,
            machine: None,
            machine_read: false,
            engine_down: None,
            engine: None,
            containers: None,
            images: None,
            volumes: None,
            namespaces: None,
            pods: None,
            error: None,
            docker: DockerTarget::Unknown,
            busy: None,
            migrate: None,
            migrate_dismissed: None,
            sign_in: Presents::none(),
            toast: None,
            reading: 0,
            jobs: Jobs::default(),
            jobs_seen: BTreeSet::new(),
            health: None,
            health_reading: false,
            following: false,
            kube_failed: false,
        }
    }

    /// The cluster whose health the page shows: a cluster, or a Colima machine with Kubernetes running.
    pub fn health_target(&self) -> Option<TargetId> {
        let target = self.target.as_ref()?;
        match OverviewKind::of(target) {
            OverviewKind::Cluster if self.reachable() && !self.needs_sign_in() => {
                Some(target.clone())
            }
            OverviewKind::Colima => {
                let m = self.machine.as_ref()?;
                (m.kubernetes && m.status == MachineStatus::Running).then(|| {
                    TargetId::kube(
                        desk_model::DEFAULT_KUBECONFIG,
                        &crate::kube::colima_kube_context(&m.name),
                    )
                })
            }
            _ => None,
        }
    }

    pub fn with_jobs(mut self, jobs: Jobs) -> Self {
        self.jobs = jobs;
        self
    }

    pub fn kind(&self) -> Option<OverviewKind> {
        self.target.as_ref().map(OverviewKind::of)
    }

    /// The machine on show, when it is a Colima machine.
    pub fn machine_name(&self) -> Option<String> {
        self.target
            .as_ref()?
            .as_str()
            .strip_prefix("colima/")
            .map(str::to_string)
    }

    /// A cluster whose sign-in expired: nothing of it shows but the sign-in card (ia-S61).
    pub fn needs_sign_in(&self) -> bool {
        self.sign_in.is_presented()
            && self
                .sign_in
                .as_ref()
                .is_some_and(|s| s.phase != sign_in::SignInPhase::Done)
    }

    pub fn reachable(&self) -> bool {
        match (&self.machine, &self.status) {
            (Some(m), _) => m.status == MachineStatus::Running,
            // Docker in the machine answered before `colima list` did (H4): it runs.
            (None, _) if self.answered_first() => true,
            (None, Some(s)) => s.reachability.is_reachable(),
            _ => false,
        }
    }

    /// A Colima machine whose Docker answered while `colima list` is still out: it runs (H4).
    fn answered_first(&self) -> bool {
        self.kind() == Some(OverviewKind::Colima)
            && !self.machine_read
            && self.engine_down.is_none()
            && (self.engine.is_some() || self.containers.is_some())
    }

    /// The headline: "Machine default is running", "OrbStack is running", "deploy@prod-1 · Docker 29.1", "Kubernetes v1.31".
    pub fn headline(&self) -> String {
        let Some(kind) = self.kind() else {
            return String::new();
        };
        match kind {
            OverviewKind::Colima => {
                let name = self.machine_name().unwrap_or_default();
                if self.machine.is_none() && !self.machine_read {
                    return if self.answered_first() {
                        format!("Machine {name} is running")
                    } else {
                        format!("Reading {name}…")
                    };
                }
                let running = self
                    .machine
                    .as_ref()
                    .is_some_and(|m| m.status == MachineStatus::Running);
                if self.busy.is_none() && running && self.engine_down.is_some() {
                    return desk_model::engine_names::not_answering_words(&name).0;
                }
                let state = match (self.busy, self.machine.as_ref().map(|m| m.status)) {
                    (Some(MachineBusy::Starting), _) => "is starting…",
                    (Some(MachineBusy::Stopping), _) => "is stopping…",
                    (Some(MachineBusy::Restarting), _) => "is restarting…",
                    (_, Some(MachineStatus::Running)) => "is running",
                    (_, Some(MachineStatus::Stopped)) => "is stopped",
                    (_, Some(_)) => "is changing",
                    (_, None) => "",
                };
                format!("Machine {name} {state}").trim_end().to_string()
            }
            OverviewKind::Local | OverviewKind::Remote => {
                let name = self
                    .status
                    .as_ref()
                    .map(crate::shell::engine_name)
                    .unwrap_or_default();
                if self.reachable() {
                    format!("{name} is running")
                } else if self.status.is_some() {
                    format!("{name} is not running")
                } else {
                    name
                }
            }
            OverviewKind::Cluster => {
                let name = self
                    .status
                    .as_ref()
                    .map(|s| s.connection.name.clone())
                    .unwrap_or_default();
                if self.needs_sign_in() {
                    format!("{name} · {}", crate::shell::SIGN_IN_NEEDED)
                } else if self.kube_failed {
                    format!("{name} cannot be read")
                } else if self.reachable() {
                    format!("{name} answers")
                } else if self.status.is_some() {
                    format!("{name} does not answer")
                } else {
                    name
                }
            }
        }
    }

    /// The facts under the headline (ia-S46, S51 to S53): "2 CPU · 4 GB memory · 60 GB disk · Docker 28.4 · Kubernetes on".
    pub fn facts(&self) -> Vec<String> {
        let mut out = vec![];
        let Some(kind) = self.kind() else {
            return out;
        };
        let gb = |b: i64| format!("{} GB", (b as f64 / (1u64 << 30) as f64).round() as i64);
        if let (OverviewKind::Colima, Some(m)) = (kind, &self.machine) {
            out.push(format!("{} CPU", m.cpus));
            out.push(format!("{} memory", gb(m.memory_bytes)));
            out.push(format!("{} disk", gb(m.disk_bytes)));
        }
        if kind == OverviewKind::Local {
            if let Some(TargetKind::Docker {
                endpoint: DockerEndpoint::Unix { path },
            }) = self.status.as_ref().map(|s| &s.connection.kind)
            {
                out.push(desk_model::engine_names::home_short(path));
            }
        }
        if kind == OverviewKind::Remote {
            if let Some(s) = &self.status {
                out.push(crate::shell::address_of(&s.connection.kind));
            }
        }
        if kind.has_docker() {
            let version = self
                .engine
                .as_ref()
                .map(|e| e.version.clone())
                .or_else(|| self.status.as_ref().and_then(|s| s.engine_version.clone()));
            if let Some(v) = version {
                out.push(format!("Docker {}", short_version(&v)));
            }
            if kind == OverviewKind::Remote {
                if let Some(e) = &self.engine {
                    if !e.os.is_empty() {
                        out.push(e.os.clone());
                    }
                }
            }
        }
        if kind == OverviewKind::Colima {
            let on = self.machine.as_ref().is_some_and(|m| m.kubernetes);
            out.push(
                if on {
                    "Kubernetes on"
                } else {
                    "Kubernetes off"
                }
                .to_string(),
            );
        }
        if kind == OverviewKind::Cluster && !self.needs_sign_in() {
            if let Some(TargetKind::Kube {
                kubeconfig,
                context,
                ..
            }) = self.status.as_ref().map(|s| &s.connection.kind)
            {
                out.push(format!("context {context}"));
                out.push(desk_model::engine_names::home_short(kubeconfig));
            }
            if let Some(v) = self.status.as_ref().and_then(|s| s.kube_version.clone()) {
                let v = short_version(&v);
                out.push(format!(
                    "Kubernetes {}",
                    if v.starts_with('v') {
                        v
                    } else {
                        format!("v{v}")
                    }
                ));
            }
        }
        out
    }

    /// The counts row (ia-S47, S53): nothing while sign-in is needed or the connection does not answer.
    pub fn counts(&self) -> Vec<Count> {
        let Some(kind) = self.kind() else {
            return vec![];
        };
        if self.needs_sign_in()
            || !self.reachable()
            || self.engine_down.is_some()
            || (kind == OverviewKind::Cluster && self.kube_failed)
        {
            return vec![];
        }
        let n = |v: Option<usize>| v.map_or("…".to_string(), |v| v.to_string());
        let plural = |v: Option<usize>, one: &str, many: &str| {
            if v == Some(1) {
                one.to_string()
            } else {
                many.to_string()
            }
        };
        if kind == OverviewKind::Cluster {
            let pods = self.pods.as_ref().map(|p| p.len());
            let running = self
                .pods
                .as_ref()
                .map(|p| p.iter().filter(|p| p.phase == "Running").count());
            return vec![
                Count {
                    kind: CountKind::Namespaces,
                    value: n(self.namespaces),
                    label: plural(self.namespaces, "namespace", "namespaces"),
                },
                Count {
                    kind: CountKind::Pods,
                    value: match (running, pods) {
                        (Some(r), Some(p)) => format!("{r} of {p}"),
                        _ => "…".into(),
                    },
                    label: "pods running".into(),
                },
            ];
        }
        let total = self.containers.as_ref().map(|c| c.len());
        let running = self
            .containers
            .as_ref()
            .map(|c| c.iter().filter(|c| c.state.is_running()).count());
        // A Colima machine with Kubernetes on: its pods too, once read (ia-S47).
        let pods = match (&self.machine, &self.pods) {
            (Some(m), Some(pods)) if kind == OverviewKind::Colima && m.kubernetes => Some(Count {
                kind: CountKind::Pods,
                value: format!(
                    "{} of {}",
                    pods.iter().filter(|p| p.phase == "Running").count(),
                    pods.len()
                ),
                label: "pods running".into(),
            }),
            _ => None,
        };
        let mut list = vec![
            Count {
                kind: CountKind::Containers,
                value: match (running, total) {
                    (Some(r), Some(t)) => format!("{r} of {t}"),
                    _ => "…".into(),
                },
                label: "containers running".into(),
            },
            Count {
                kind: CountKind::Images,
                value: n(self.images),
                label: plural(self.images, "image", "images"),
            },
            Count {
                kind: CountKind::Volumes,
                value: n(self.volumes),
                label: plural(self.volumes, "volume", "volumes"),
            },
        ];
        list.extend(pods);
        list
    }

    /// Up to [`RUNNING_SHOWN`] running containers, by name (ia-S48).
    pub fn running(&self) -> Vec<RunningRow> {
        let Some(list) = &self.containers else {
            return vec![];
        };
        let mut rows: Vec<RunningRow> = list
            .iter()
            .filter(|c| c.state.is_running())
            .map(|c| RunningRow {
                id: c.id.clone(),
                name: c.name.clone(),
                image: c.image.clone(),
                port: c
                    .ports
                    .iter()
                    .find_map(|p| p.host_port.map(|h| format!(":{h} → {}", p.container_port))),
            })
            .collect();
        rows.sort_by_key(|r| r.name.to_lowercase());
        rows.truncate(RUNNING_SHOWN);
        rows
    }

    /// The docker command line of a Colima machine (ia-S49): the sentence and whether "Use for docker command" is offered.
    pub fn docker_line(&self) -> Option<(String, bool)> {
        let machine = self.machine_name()?;
        let running = self
            .machine
            .as_ref()
            .is_some_and(|m| m.status == MachineStatus::Running);
        Some(match &self.docker {
            DockerTarget::Unknown => return None,
            DockerTarget::Colima(n) if *n == machine => {
                (format!("docker commands use {machine}."), false)
            }
            DockerTarget::Colima(n) => (format!("docker commands use {n}."), running),
            DockerTarget::Engine(e) => (format!("docker commands use {e}, not Colima."), running),
            DockerTarget::Other => ("docker commands do not use Colima.".to_string(), running),
        })
    }

    /// The migration card shows (ia-S55, S57): Colima, the machine runs, Docker Desktop has something, and it was not closed.
    pub fn shows_migrate(&self) -> bool {
        self.kind() == Some(OverviewKind::Colima)
            && self.reachable()
            && self.engine_down.is_none()
            && self.migrate.is_some()
            && self.migrate_dismissed == Some(false)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum OverviewAction {
    OnAppear,
    RefreshTapped,
    StatusLoaded(Option<ConnectionStatus>),
    MachineLoaded(Option<Machine>),
    EngineLoaded(Result<EngineInfo, DeskError>),
    ContainersLoaded(Result<Vec<Container>, DeskError>),
    ImagesLoaded(Result<usize, DeskError>),
    VolumesLoaded(Result<usize, DeskError>),
    KubeLoaded(Result<(usize, Vec<Pod>), DeskError>),
    /// A Colima machine with Kubernetes on: its pods (ia-S47); an error leaves the count out.
    PodsLoaded(Result<Vec<Pod>, DeskError>),
    DockerRead(Option<DockerTarget>),
    SettingsRead(bool),
    MigrateFound(Option<MigrateFound>),
    JobsChanged(JobsState),
    StartTapped,
    StopTapped,
    /// Restart the machine: it runs but its Docker does not answer (containers-list-S64).
    RestartTapped,
    MachineDone(Result<(), DeskError>),
    UseForDockerTapped,
    DockerSwitched(Result<String, DeskError>),
    CountTapped(CountKind),
    ContainerTapped(String),
    NewMachineTapped,
    MigrateOpenTapped,
    MigrateDismissTapped,
    SignIn(PresentationAction<SignInAction>),
    DismissToast,
    /// The view shows a cluster without its health yet (R07): read it (nodes, workloads, pods, events: one list each).
    HealthWanted,
    HealthLoaded(Result<crate::kube_more::ClusterHealth, DeskError>),
    /// A failing pod of the health card was pressed (`namespace/name`): the Pods page on it.
    HealthLinkTapped(String),
    /// Docker's events stream said a container, image or volume changed (containers-list-S66): the counts are read again shortly.
    DockerEvent,
    /// Docker's events stream broke or ended (Docker went away, containers-list-S66): Docker is read again, so the page says so.
    DockerEventsBroke,
    /// The quiet time after events is over (`false`: read the Docker counts again), or after a break (`true`: read the whole page
    /// again, the machine too: it may have stopped).
    DockerReadDue(bool),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelId {
    Read,
    ReadMachine,
    ReadDocker,
    Machine,
    Toast,
    Jobs,
    Events,
    EventsQuiet,
}

/// How long the page waits after a Docker event before it reads the counts again (several events come together).
pub const EVENTS_QUIET: std::time::Duration = std::time::Duration::from_millis(500);

/// Follows Docker's events stream of `target` (containers-list-S66): the source Containers and Volumes follow too.
fn follow_events(state: &mut OverviewState) -> Effect<OverviewAction> {
    let Some(target) = state.target.clone() else {
        return Effect::none();
    };
    if state.following || !OverviewKind::of(&target).has_docker() {
        return Effect::none();
    }
    state.following = true;
    Effect::run_with("overview: docker events", move |deps, send| async move {
        let Ok(rx) = deps.clients.containers.events(&target).await else {
            send.send(OverviewAction::DockerEventsBroke);
            return;
        };
        while let Ok(item) = rx.recv().await {
            match item {
                Ok(e) if matches!(e.kind.as_str(), "container" | "image" | "volume") => {
                    send.send(OverviewAction::DockerEvent)
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        // The stream broke, or ended (Docker went away): read Docker again.
        send.send(OverviewAction::DockerEventsBroke);
    })
    .background()
    .cancellable(CancelId::Events, true)
}

/// Reads only Docker's facts and counts again (an event, or the events stream broke).
fn read_docker(state: &mut OverviewState) -> Effect<OverviewAction> {
    let Some(target) = state.target.clone() else {
        return Effect::none();
    };
    if !OverviewKind::of(&target).has_docker() {
        return Effect::none();
    }
    Effect::run_with(
        "overview: read docker again",
        move |deps, send| async move {
            docker_counts(&deps.clients, &target, &send).await;
        },
    )
    .cancellable(CancelId::ReadDocker, true)
}

pub fn reducer() -> impl Reducer<State = OverviewState, Action = OverviewAction> {
    Reduce::new(logic).presents(
        |s: &mut OverviewState| &mut s.sign_in,
        case_path!(OverviewAction::SignIn),
        sign_in::reducer(),
    )
}

fn toast(state: &mut OverviewState, line: String) -> Effect<OverviewAction> {
    state.toast = Some(line);
    Effect::run_with("overview: toast", |deps, send| async move {
        deps.clock
            .sleep(std::time::Duration::from_secs(crate::shell::TOAST_SECONDS))
            .await;
        send.send(OverviewAction::DismissToast);
    })
    .cancellable(CancelId::Toast, true)
}

/// Every read of the page, at once (H4): the list's status, Colima's machine and the Docker counts run side by side, and each answer
/// shows as soon as it lands; a slow `colima list` no longer holds the counts back.
fn read_all(state: &mut OverviewState) -> Effect<OverviewAction> {
    let Some(target) = state.target.clone() else {
        return Effect::none();
    };
    let kind = OverviewKind::of(&target);
    state.reading += 1;
    state.error = None;
    let first_read = state.migrate_dismissed.is_none();
    let dismissed_before = state.migrate_dismissed == Some(true);
    let colima = kind == OverviewKind::Colima;
    // The list's status; a cluster's and a host's reads follow from it (they need to know it answers or is signed in).
    let status_read = {
        let target = target.clone();
        Effect::run_with("overview: read", move |deps, send| async move {
            use OverviewAction as A;
            let c = &deps.clients;
            let status = c
                .connections
                .list()
                .await
                .ok()
                .and_then(|l| l.into_iter().find(|t| t.connection.id() == target));
            let signed_out = status.as_ref().is_some_and(needs_sign_in);
            let up = status
                .as_ref()
                .is_some_and(|s| s.reachability.is_reachable());
            send.send(A::StatusLoaded(status));
            if kind == OverviewKind::Cluster {
                if signed_out || !up {
                    return;
                }
                let answer = async {
                    let ns = c.kube.namespaces(&target).await?.len();
                    let pods = c.kube.pods(&target, None).await?;
                    Ok::<_, DeskError>((ns, pods))
                }
                .await;
                send.send(A::KubeLoaded(answer));
                return;
            }
            if !colima && up {
                docker_counts(c, &target, &send).await;
            }
        })
        .cancellable(CancelId::Read, true)
    };
    if !colima {
        return status_read;
    }
    // Colima's machine (and its pods, the docker context), apart from the Docker counts.
    let machine_read = {
        let target = target.clone();
        Effect::run_with("overview: read the machine", move |deps, send| async move {
            use OverviewAction as A;
            let c = &deps.clients;
            let name = target.as_str().trim_start_matches("colima/").to_string();
            let machine = c
                .machines
                .list()
                .await
                .ok()
                .and_then(|l| l.into_iter().find(|m| m.name == name));
            let kube_on = machine
                .as_ref()
                .is_some_and(|m| m.kubernetes && m.status == MachineStatus::Running);
            send.send(A::MachineLoaded(machine));
            send.send(A::DockerRead(
                c.system
                    .docker_contexts()
                    .await
                    .ok()
                    .map(|l| DockerTarget::of_contexts(&l)),
            ));
            if kube_on {
                // The machine's own cluster (its kube context in the default kubeconfig, as the Pods page reads it).
                let pods_of = TargetId::kube(
                    desk_model::DEFAULT_KUBECONFIG,
                    &crate::kube::colima_kube_context(&name),
                );
                send.send(A::PodsLoaded(c.kube.pods(&pods_of, None).await));
            }
        })
        .cancellable(CancelId::ReadMachine, true)
    };
    // The Docker counts go straight to the machine's socket: a stopped machine answers "not running" at once (left unsaid, the head
    // says it), a running one answers with no wait for `colima list`.
    let docker_read = Effect::run_with("overview: read docker", move |deps, send| async move {
        use OverviewAction as A;
        let c = &deps.clients;
        if !docker_counts(c, &target, &send).await || dismissed_before {
            return;
        }
        // The settings once; what is left to copy at every read (a copy that ended makes the card smaller or hides it, ia-S60).
        let dismissed = if first_read {
            let dismissed = c
                .settings
                .load()
                .await
                .map(|s| s.migrate_card_dismissed)
                .unwrap_or(false);
            send.send(A::SettingsRead(dismissed));
            dismissed
        } else {
            false
        };
        if dismissed {
            return;
        }
        let machine = target.as_str().trim_start_matches("colima/").to_string();
        // Docker Desktop first, then OrbStack (ia-S68): the first that answers with something the machine lacks.
        let mut found = None;
        let mut names: Option<Option<MigrationTargetNames>> = None;
        for origin in c.migration.sources().await {
            let Some(socket) = origin.running_socket() else {
                continue;
            };
            let Ok(inventory) = c.migration.inventory(socket).await else {
                continue;
            };
            if names.is_none() {
                names = Some(c.migration.target_names(&machine).await.ok());
            }
            let names = names.as_ref().and_then(|n| n.as_ref());
            found = MigrateFound::left_to_copy(&origin.name, &inventory, names);
            if found.is_some() {
                break;
            }
        }
        send.send(A::MigrateFound(found));
    })
    .cancellable(CancelId::ReadDocker, true);
    Effect::merge([status_read, machine_read, docker_read])
}

/// The engine's facts and the three counts, each sent as it lands. `false` when Docker did not answer the list of containers.
async fn docker_counts(
    c: &desk_model::DeskClients,
    target: &TargetId,
    send: &crate::effect::Sender<OverviewAction>,
) -> bool {
    use OverviewAction as A;
    send.send(A::EngineLoaded(c.system.engine_info(target).await));
    let containers = c.containers.list(target).await;
    let ok = containers.is_ok();
    send.send(A::ContainersLoaded(containers));
    if !ok {
        return false;
    }
    send.send(A::ImagesLoaded(
        c.images.list(target).await.map(|l| l.len()),
    ));
    send.send(A::VolumesLoaded(
        c.volumes.list(target).await.map(|l| l.len()),
    ));
    true
}

/// A Docker read failed. Docker in a running machine that does not answer: the counts go and the head says so (containers-list-S64). A
/// stopped machine (its socket gone) is left unsaid: the head already says it is stopped. Anything else is the page's error line.
fn engine_failed(state: &mut OverviewState, e: DeskError) {
    let colima = state.kind() == Some(OverviewKind::Colima);
    if desk_model::engine_names::docker_not_answering(&e) {
        state.containers = None;
        state.images = None;
        state.volumes = None;
        state.error = Some(e.message.clone());
        state.engine_down = Some(e);
    } else if colima
        && matches!(
            e.code,
            desk_model::ErrorCode::MachineNotRunning | desk_model::ErrorCode::DockerUnreachable
        )
    {
        state.containers = None;
        state.images = None;
        state.volumes = None;
    } else {
        state.error = Some(e.plain_text());
    }
}

fn navigate(request: NavigationRequest) -> Effect<OverviewAction> {
    Effect::run_with("overview: open a page", move |deps, _send| async move {
        deps.navigator.open(request);
    })
}

fn logic(state: &mut OverviewState, action: OverviewAction) -> Effect<OverviewAction> {
    use OverviewAction as A;
    match action {
        A::OnAppear => {
            // The jobs that ended before the page came are not news: only one that ends from now on reads the page again.
            let now = state.jobs.state();
            for page in [JobPage::Containers, JobPage::Images, JobPage::Volumes] {
                state.jobs_seen.extend(finished_ids(&now, page));
            }
            let follow = Effect::observe_jobs("overview: follow jobs", &state.jobs, A::JobsChanged)
                .cancellable(CancelId::Jobs, true);
            Effect::merge([follow, read_all(state)])
        }
        A::RefreshTapped => {
            // The cluster's health is read again once the view asks.
            if !state.health_reading {
                state.health = None;
            }
            read_all(state)
        }
        A::JobsChanged(jobs) => {
            // A copy from Docker Desktop that ended (ia-S60), or a container, image or volume job of this target: the counts and the
            // migration card are read again.
            let mut fresh = false;
            for page in [JobPage::Containers, JobPage::Images, JobPage::Volumes] {
                for id in finished_ids(&jobs, page) {
                    if !state.jobs_seen.insert(id) {
                        continue;
                    }
                    let ours = jobs.job(id).is_some_and(|j| {
                        j.page() == JobPage::Migrate || Some(&j.target) == state.target.as_ref()
                    });
                    fresh |= ours;
                }
            }
            if fresh {
                read_all(state)
            } else {
                Effect::none()
            }
        }
        A::StatusLoaded(status) => {
            state.reading = state.reading.saturating_sub(1);
            // A cluster whose sign-in expired: the card, and nothing of the cluster (ia-S61).
            match &status {
                Some(s) if needs_sign_in(s) => {
                    if !state.sign_in.is_presented() {
                        state
                            .sign_in
                            .present(SignInState::new(s.connection.clone()));
                    }
                    state.pods = None;
                    state.namespaces = None;
                }
                _ => {
                    if state
                        .sign_in
                        .as_ref()
                        .is_some_and(|s| s.phase != sign_in::SignInPhase::Waiting)
                    {
                        state.sign_in.dismiss();
                    }
                }
            }
            // The list says Docker in this machine does not answer (the poller saw it): the page says so before its own reads end.
            if let Some(desk_model::Reachability::Unreachable { error, .. }) =
                status.as_ref().map(|s| &s.reachability)
            {
                if desk_model::engine_names::docker_not_answering(error) {
                    engine_failed(state, error.clone());
                }
            }
            state.status = status;
            Effect::none()
        }
        A::MachineLoaded(machine) => {
            state.machine_read = true;
            // The pods count is only for a running machine with Kubernetes on (ia-S47).
            if !machine
                .as_ref()
                .is_some_and(|m| m.kubernetes && m.status == MachineStatus::Running)
            {
                state.pods = None;
            }
            state.machine = machine;
            Effect::none()
        }
        A::PodsLoaded(r) => {
            state.pods = r.ok();
            Effect::none()
        }
        A::EngineLoaded(r) => {
            match r {
                Ok(e) => {
                    state.engine = Some(e);
                    state.engine_down = None;
                }
                Err(e) => engine_failed(state, e),
            }
            Effect::none()
        }
        A::ContainersLoaded(r) => {
            match r {
                Ok(l) => {
                    state.containers = Some(l);
                    state.engine_down = None;
                    // Docker answers: follow its events from now on (containers-list-S66).
                    return follow_events(state);
                }
                Err(e) => engine_failed(state, e),
            }
            Effect::none()
        }
        A::ImagesLoaded(r) => {
            match r {
                Ok(n) => state.images = Some(n),
                Err(e) => engine_failed(state, e),
            }
            Effect::none()
        }
        A::VolumesLoaded(r) => {
            match r {
                Ok(n) => state.volumes = Some(n),
                Err(e) => engine_failed(state, e),
            }
            Effect::none()
        }
        A::KubeLoaded(r) => {
            match r {
                Ok((ns, pods)) => {
                    state.kube_failed = false;
                    state.namespaces = Some(ns);
                    state.pods = Some(pods);
                }
                Err(e) => {
                    // The lists failed: the headline and the dot say so, not the connection test's "answers" (kube-remote-S31).
                    state.kube_failed = true;
                    state.namespaces = None;
                    state.pods = None;
                    state.error = Some(e.plain_text());
                }
            }
            Effect::none()
        }
        A::DockerRead(read) => {
            if let Some(d) = read {
                state.docker = d;
            }
            Effect::none()
        }
        A::SettingsRead(dismissed) => {
            state.migrate_dismissed = Some(dismissed);
            Effect::none()
        }
        A::MigrateFound(found) => {
            state.migrate = found;
            Effect::none()
        }
        A::StartTapped | A::StopTapped | A::RestartTapped => {
            let (Some(target), None) = (state.target.clone(), state.busy) else {
                return Effect::none();
            };
            if state.kind() != Some(OverviewKind::Colima) {
                return Effect::none();
            }
            let busy = match action {
                A::StartTapped => MachineBusy::Starting,
                A::StopTapped => MachineBusy::Stopping,
                _ => MachineBusy::Restarting,
            };
            state.busy = Some(busy);
            Effect::run_with("overview: start or stop", move |deps, send| async move {
                let m = &deps.clients.machines;
                let r = match busy {
                    MachineBusy::Starting => m.start(&target).await,
                    MachineBusy::Stopping => m.stop(&target).await,
                    MachineBusy::Restarting => m.restart(&target).await,
                };
                send.send(OverviewAction::MachineDone(r));
            })
            .cancellable(CancelId::Machine, true)
        }
        A::MachineDone(r) => {
            state.busy = None;
            // The window's head and picker read the list again (the machine's state changed).
            let refresh = Effect::run_with("overview: tell the shell", |deps, _| async move {
                deps.navigator.open(NavigationRequest::refresh_targets());
            });
            match r {
                Ok(()) => Effect::merge([read_all(state), refresh]),
                Err(e) => Effect::merge([toast(state, e.plain_text()), read_all(state), refresh]),
            }
        }
        A::UseForDockerTapped => {
            let Some(machine) = state.machine_name() else {
                return Effect::none();
            };
            Effect::run_with("overview: use for docker", move |deps, send| async move {
                let context = DockerTarget::context_of(&machine);
                let r = deps.clients.system.use_docker_context(&context).await;
                send.send(OverviewAction::DockerSwitched(r.map(|_| machine)));
            })
        }
        A::DockerSwitched(Ok(name)) => {
            state.docker = DockerTarget::Colima(name.clone());
            toast(state, format!("docker commands now go to {name}."))
        }
        A::DockerSwitched(Err(e)) => toast(state, e.plain_text()),
        A::CountTapped(kind) => {
            let mut request = NavigationRequest::page(kind.page());
            if kind == CountKind::Pods || kind == CountKind::Namespaces {
                request = request.with_selection("pods");
            }
            navigate(request)
        }
        A::ContainerTapped(id) => {
            navigate(NavigationRequest::page(Page::Containers).with_selection(id))
        }
        A::NewMachineTapped => navigate(NavigationRequest::page(Page::Machines)),
        A::MigrateOpenTapped => navigate(match &state.migrate {
            Some(found) => NavigationRequest::open_migrate_from(&found.source),
            None => NavigationRequest::open_migrate(),
        }),
        A::MigrateDismissTapped => {
            state.migrate_dismissed = Some(true);
            Effect::run_with("overview: keep the card closed", |deps, _| async move {
                let s = &deps.clients.settings;
                if let Ok(mut settings) = s.load().await {
                    settings.migrate_card_dismissed = true;
                    let _ = s.save(settings).await;
                }
            })
        }
        A::SignIn(PresentationAction::Presented(SignInAction::Delegate(
            SignInDelegate::SignedIn(report),
        ))) => {
            if let Some(s) = &mut state.status {
                s.reachability = report.reachability;
                s.kube_version = report.kube_version.or(s.kube_version.take());
            }
            state.sign_in.dismiss();
            let refresh = Effect::run_with("overview: tell the shell", |deps, _| async move {
                deps.navigator.open(NavigationRequest::refresh_targets());
            });
            Effect::merge([read_all(state), refresh])
        }
        A::SignIn(_) => Effect::none(),
        A::DismissToast => {
            state.toast = None;
            Effect::none()
        }
        A::HealthWanted => {
            let Some(target) = state.health_target() else {
                return Effect::none();
            };
            if state.health_reading {
                return Effect::none();
            }
            state.health_reading = true;
            Effect::run_with("overview: health", move |deps, send| async move {
                let now = desk_model::Timestamp::from(deps.date.now());
                let r =
                    crate::kube_more::read_health(deps.clients.kube.as_ref(), &target, now).await;
                send.send(OverviewAction::HealthLoaded(r));
            })
        }
        A::HealthLoaded(r) => {
            state.health_reading = false;
            state.health = Some(r.map_err(|e| e.plain_text()));
            Effect::none()
        }
        A::HealthLinkTapped(id) => crate::kube_more::open_pod(id),
        A::DockerEvent => Effect::run_with("overview: events quiet", |deps, send| async move {
            deps.clock.sleep(EVENTS_QUIET).await;
            send.send(OverviewAction::DockerReadDue(false));
        })
        .cancellable(CancelId::EventsQuiet, true),
        A::DockerEventsBroke => {
            state.following = false;
            // A short wait, so a stream that ends at once never turns into a busy loop; then Docker is read again.
            Effect::run_with("overview: events quiet", |deps, send| async move {
                deps.clock.sleep(EVENTS_QUIET).await;
                send.send(OverviewAction::DockerReadDue(true));
            })
            .cancellable(CancelId::EventsQuiet, true)
        }
        // A Start, Stop or Restart under way reads the page when it ends.
        A::DockerReadDue(_) if state.busy.is_some() => Effect::none(),
        A::DockerReadDue(true) => read_all(state),
        A::DockerReadDue(false) => read_docker(state),
    }
}

/// The connection a cluster's sign-in card is for (the view asks while it draws).
pub fn sign_in_connection(state: &OverviewState) -> Option<&Connection> {
    state.sign_in.as_ref().map(|s| &s.connection)
}
