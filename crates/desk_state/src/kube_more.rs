// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Kubernetes pages of a remote cluster, day to day (R07, `docs/spec-kube-remote.md`): the Pods list's search, column order and
//! failing filter; the whole of one pod (Info with containers and env, Events, YAML, Exec, a shell in Terminal, a forward of a pod port,
//! Restart); the pages of the other kinds (Workloads with Scale and Restart, Ingresses, ConfigMaps, Secrets with one value on request,
//! Nodes, Events); and the cluster's health for the Overview. One sub-state (`KubeState::more`) and one sub-action
//! (`KubeAction::More`) of the Kubernetes pages' reducer (`crate::kube`).

use crate::kube::{status_of, Cluster, KubeAction, KubeState, PodShape, Section};
use crate::{AlertState, ButtonRole, Effect};
use desk_model::{
    DeskError, ExecOutput, KubeConfigMap, KubeEvent, KubeIngress, KubeNode, KubeSecret,
    NodeMetrics, Pod, PodDetail, PortForward, TargetId, Timestamp, Workload, WorkloadKind,
};
use std::time::Duration;

/// The toast once the shell's terminal window is open: Terminal is the Mac's app; elsewhere it is the person's terminal program.
pub const SHELL_OPENED: &str = if cfg!(target_os = "macos") {
    "Opened a shell in Terminal"
} else {
    "Opened a shell in a terminal window"
};

/// A pending pod older than this is failing (S05, S25).
pub const PENDING_TOO_LONG: i64 = 5 * 60;
/// The Pods page reads the cluster again this often while it shows (S06).
pub const REFRESH_EVERY: Duration = Duration::from_secs(15);

/// A pod in trouble: CrashLoopBackOff, Error, ImagePullBackOff, Failed..., or Pending for more than five minutes (S05).
pub fn is_failing(pod: &Pod, now: Timestamp) -> bool {
    match pod.phase.as_str() {
        "Running" | "Succeeded" | "Completed" | "Terminating" | "ContainerCreating"
        | "PodInitializing" => false,
        "Pending" => (now - pod.created).num_seconds() > PENDING_TOO_LONG,
        _ => true,
    }
}

/// How many of `pods` are failing at `now`: the one count of the sidebar's Pods badge, the Pods page's Failing button and the Overview's
/// health card (S05).
pub fn failing_count(pods: &[Pod], now: Timestamp) -> usize {
    pods.iter().filter(|p| is_failing(p, now)).count()
}

/// `3d 4h`, `12m`: how long since `from`.
pub fn uptime(from: Timestamp, now: Timestamp) -> String {
    let s = (now - from).num_seconds().max(0);
    match s {
        0..=59 => format!("{s}s"),
        60..=3599 => format!("{}m", s / 60),
        3600..=86_399 => format!("{}h {}m", s / 3600, (s % 3600) / 60),
        _ => format!("{}d {}h", s / 86_400, (s % 86_400) / 3600),
    }
}

/// `2.5 CPU` from millicores, `640m` under one CPU.
pub fn cpu_words(millicores: u64) -> String {
    if millicores >= 1000 {
        let c = millicores as f64 / 1000.0;
        if (c - c.round()).abs() < 0.05 {
            format!("{c:.0} CPU")
        } else {
            format!("{c:.1} CPU")
        }
    } else {
        format!("{millicores}m")
    }
}

/// `32 GB`, `512 MB`.
pub fn memory_words(bytes: i64) -> String {
    crate::kube::memory_text(bytes)
}

/// A pod matches the search words: every word is in its name, namespace, node or status (case does not matter) (S03).
pub fn matches_search(pod: &Pod, words: &[String]) -> bool {
    if words.is_empty() {
        return true;
    }
    let hay = format!(
        "{} {} {} {}",
        pod.name,
        pod.namespace,
        pod.node.as_deref().unwrap_or(""),
        status_of(pod).word
    )
    .to_lowercase();
    words.iter().all(|w| hay.contains(w.as_str()))
}

pub fn search_words(search: &str) -> Vec<String> {
    search
        .split_whitespace()
        .map(|w| w.to_lowercase())
        .collect()
}

/// The pods of a workload: its selector, else (no selector known) the name's stem.
pub fn pods_of<'a>(w: &Workload, pods: &'a [Pod]) -> Vec<&'a Pod> {
    pods.iter()
        .filter(|p| {
            if w.selector.is_empty() {
                p.namespace == w.namespace && p.name.starts_with(&format!("{}-", w.name))
            } else {
                w.owns(p)
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The cluster's health (Overview, S25, S26)
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct ClusterHealth {
    pub nodes_ready: usize,
    pub nodes: usize,
    /// The nodes that are not ready, by name.
    pub nodes_not_ready: Vec<String>,
    /// CPU and memory in use of what the nodes can run (`kubectl top nodes`); none without metrics-server.
    pub usage: Option<Usage>,
    pub cpu_millicores: u64,
    pub memory_bytes: i64,
    /// Deployments, StatefulSets and DaemonSets not fully ready, worst first.
    pub workloads_not_ready: Vec<Workload>,
    pub workloads: usize,
    /// Failing pods (S05), worst first, at most [`HEALTH_LIST`] (the count is whole).
    pub failing_pods: Vec<Pod>,
    pub failing_count: usize,
    pub pods: usize,
    pub pods_running: usize,
    /// The newest Warning events, at most [`HEALTH_LIST`].
    pub warnings: Vec<KubeEvent>,
    pub namespaces: usize,
    pub version: Option<String>,
    /// When it was read (ages are counted to it).
    pub now: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub cpu_millicores: u64,
    pub memory_bytes: i64,
}

pub const HEALTH_LIST: usize = 6;

/// Everything the Overview's cluster cards say, from one list per kind.
#[allow(clippy::too_many_arguments)]
pub fn health(
    nodes: &[KubeNode],
    metrics: Option<&[NodeMetrics]>,
    workloads: &[Workload],
    pods: &[Pod],
    events: &[KubeEvent],
    namespaces: usize,
    version: Option<String>,
    now: Timestamp,
) -> ClusterHealth {
    let mut failing: Vec<Pod> = pods
        .iter()
        .filter(|p| is_failing(p, now))
        .cloned()
        .collect();
    failing.sort_by(|a, b| {
        b.restarts
            .cmp(&a.restarts)
            .then_with(|| a.name.cmp(&b.name))
    });
    let failing_count = failing.len();
    debug_assert_eq!(failing_count, self::failing_count(pods, now));
    failing.truncate(HEALTH_LIST);
    let mut not_ready: Vec<Workload> = workloads
        .iter()
        .filter(|w| {
            matches!(
                w.kind,
                WorkloadKind::Deployment | WorkloadKind::StatefulSet | WorkloadKind::DaemonSet
            ) && !w.healthy()
        })
        .cloned()
        .collect();
    not_ready.sort_by_key(|w| std::cmp::Reverse(w.desired.saturating_sub(w.ready)));
    let mut warnings: Vec<KubeEvent> = events.iter().filter(|e| e.is_warning()).cloned().collect();
    warnings.sort_by_key(|e| std::cmp::Reverse(e.last_seen));
    warnings.truncate(HEALTH_LIST);
    let usage = metrics.map(|m| Usage {
        cpu_millicores: m.iter().map(|n| n.cpu_millicores).sum(),
        memory_bytes: m.iter().map(|n| n.memory_bytes).sum(),
    });
    ClusterHealth {
        nodes_ready: nodes.iter().filter(|n| n.ready).count(),
        nodes: nodes.len(),
        nodes_not_ready: nodes
            .iter()
            .filter(|n| !n.ready)
            .map(|n| n.name.clone())
            .collect(),
        usage,
        cpu_millicores: nodes.iter().map(|n| n.cpu_millicores).sum(),
        memory_bytes: nodes.iter().map(|n| n.memory_bytes).sum(),
        workloads: workloads
            .iter()
            .filter(|w| w.kind != WorkloadKind::CronJob && w.kind != WorkloadKind::Job)
            .count(),
        workloads_not_ready: not_ready,
        failing_pods: failing,
        failing_count,
        pods: pods.len(),
        pods_running: pods.iter().filter(|p| p.phase == "Running").count(),
        warnings,
        namespaces,
        version,
        now,
    }
}

/// Reads what [`health`] needs: one list per kind (S27). A cluster without metrics-server has no usage; a failed list of events or
/// workloads leaves them empty rather than failing the card.
pub async fn read_health(
    kube: &dyn desk_model::clients::Kube,
    target: &TargetId,
    now: Timestamp,
) -> Result<ClusterHealth, DeskError> {
    let nodes = kube.nodes(target).await?;
    let pods = kube.pods(target, None).await?;
    let namespaces = kube.namespaces(target).await.map(|n| n.len()).unwrap_or(0);
    let mut workloads = vec![];
    for kind in [
        WorkloadKind::Deployment,
        WorkloadKind::StatefulSet,
        WorkloadKind::DaemonSet,
    ] {
        workloads.extend(kube.workloads(target, kind, None).await.unwrap_or_default());
    }
    let events = kube.events(target, None, None).await.unwrap_or_default();
    let metrics = kube.node_metrics(target).await.ok().flatten();
    let version = kube.server_version(target).await.ok();
    Ok(health(
        &nodes,
        metrics.as_deref(),
        &workloads,
        &pods,
        &events,
        namespaces,
        version,
        now,
    ))
}

// ---------------------------------------------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------------------------------------------

/// The Info and Events of the selected pod, read when it is selected (one call for the pod, one for its events).
#[derive(Clone, Debug, PartialEq)]
pub struct PodInfo {
    pub pod_id: String,
    pub detail: Option<Result<PodDetail, String>>,
    pub events: Option<Result<Vec<KubeEvent>, String>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExecRun {
    pub container: Option<String>,
    pub command: String,
    pub output: Result<ExecOutput, String>,
}

/// The Exec tab: the command typed, the runs so far (newest last).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ExecPane {
    pub pod_id: String,
    pub container: Option<String>,
    pub command: String,
    pub running: bool,
    pub runs: Vec<ExecRun>,
}

/// The Scale sheet of a workload.
#[derive(Clone, Debug, PartialEq)]
pub struct ScaleDraft {
    pub workload_id: String,
    pub replicas: u32,
    pub running: bool,
}

/// One secret value shown on request (S22).
#[derive(Clone, Debug, PartialEq)]
pub struct Revealed {
    pub secret_id: String,
    pub key: String,
    pub value: Option<Result<String, String>>,
}

impl Resources {
    /// The same lists, whatever the time they were read at.
    pub fn same_lists(&self, other: &Resources) -> bool {
        self.namespaces == other.namespaces
            && self.workloads == other.workloads
            && self.ingresses == other.ingresses
            && self.config_maps == other.config_maps
            && self.secrets == other.secrets
            && self.nodes == other.nodes
            && self.node_metrics == other.node_metrics
            && self.events == other.events
    }
}

/// What a page of the other kinds lists (S15 to S24).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Resources {
    pub namespaces: Vec<String>,
    pub workloads: Vec<Workload>,
    pub ingresses: Vec<KubeIngress>,
    pub config_maps: Vec<KubeConfigMap>,
    pub secrets: Vec<KubeSecret>,
    pub nodes: Vec<KubeNode>,
    pub node_metrics: Option<Vec<NodeMetrics>>,
    pub events: Vec<KubeEvent>,
    pub now: Timestamp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodColumn {
    Name,
    Namespace,
    Status,
    Ready,
    Restarts,
    Age,
    Node,
}

impl PodColumn {
    pub fn id(self) -> &'static str {
        match self {
            PodColumn::Name => "name",
            PodColumn::Namespace => "namespace",
            PodColumn::Status => "status",
            PodColumn::Ready => "ready",
            PodColumn::Restarts => "restarts",
            PodColumn::Age => "age",
            PodColumn::Node => "node",
        }
    }
    pub fn from_id(id: &str) -> Option<PodColumn> {
        [
            PodColumn::Name,
            PodColumn::Namespace,
            PodColumn::Status,
            PodColumn::Ready,
            PodColumn::Restarts,
            PodColumn::Age,
            PodColumn::Node,
        ]
        .into_iter()
        .find(|c| c.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct MoreState {
    /// The search field above the Pods list (S03).
    pub search: String,
    /// The column the list is sorted by from its header, and the direction (S04); none keeps Sort & Filter's order.
    pub column: Option<(PodColumn, bool)>,
    /// Failing Only (S05).
    pub failing_only: bool,
    pub info: Option<PodInfo>,
    pub yaml: Option<(String, Option<Result<String, String>>)>,
    pub exec: Option<ExecPane>,
    pub log_filter: String,
    pub log_container: Option<String>,
    // ---- the other kinds
    pub resources: Option<Resources>,
    pub workload_kind: WorkloadKind,
    /// The selected row of a page of the other kinds (its id).
    pub selected: Option<String>,
    /// The pods of the selected workload (read for its namespace).
    pub workload_pods: Option<Result<Vec<Pod>, String>>,
    pub scale: Option<ScaleDraft>,
    pub revealed: Option<Revealed>,
    /// Events: Warnings Only (S24).
    pub warnings_only: bool,
    /// The page's search for the other kinds.
    pub filter: String,
    /// Goes up each time the lists of `resources` change (not when a quiet read brings the same lists): the page builds its rows again
    /// only then (S01, S06). It never goes back, not even for another cluster (whose lists start empty, then count one more).
    pub revision: u64,
}

impl Default for MoreState {
    fn default() -> Self {
        Self {
            search: String::new(),
            column: None,
            failing_only: false,
            info: None,
            yaml: None,
            exec: None,
            log_filter: String::new(),
            log_container: None,
            resources: None,
            workload_kind: WorkloadKind::Deployment,
            selected: None,
            workload_pods: None,
            scale: None,
            revealed: None,
            warnings_only: true,
            filter: String::new(),
            revision: 0,
        }
    }
}

impl MoreState {
    /// Leaves a pod: its info, YAML, exec and log choices go.
    pub fn leave_pod(&mut self) {
        self.info = None;
        self.yaml = None;
        self.exec = None;
        self.log_filter.clear();
        self.log_container = None;
    }
}

/// The order of the Pods list from its header (S04).
pub fn sort_by_column(pods: &mut [Pod], column: PodColumn, ascending: bool) {
    fn rank(p: &Pod) -> u8 {
        match status_of(p).shape {
            PodShape::Triangle => 0,
            PodShape::Diamond => 1,
            PodShape::Arc => 2,
            PodShape::Dot => 3,
            PodShape::Ring => 4,
        }
    }
    pods.sort_by(|a, b| {
        let o = match column {
            PodColumn::Name => a.name.cmp(&b.name),
            PodColumn::Namespace => a.namespace.cmp(&b.namespace),
            PodColumn::Status => rank(a).cmp(&rank(b)),
            PodColumn::Ready => {
                (a.ready * 100 / a.total.max(1)).cmp(&(b.ready * 100 / b.total.max(1)))
            }
            PodColumn::Restarts => b.restarts.cmp(&a.restarts),
            PodColumn::Age => b.created.cmp(&a.created),
            PodColumn::Node => a.node.cmp(&b.node),
        }
        .then_with(|| a.name.cmp(&b.name));
        if ascending {
            o
        } else {
            o.reverse()
        }
    });
}

impl KubeState {
    /// The selected workload.
    pub fn workload_detail(&self) -> Option<Workload> {
        let id = self.more.selected.as_ref()?;
        self.more
            .resources
            .as_ref()?
            .workloads
            .iter()
            .find(|w| &w.id() == id)
            .cloned()
    }

    fn in_scope(&self, ns: &str, name: &str) -> bool {
        let words = search_words(&self.more.filter);
        self.namespace.as_deref().is_none_or(|n| n == ns)
            && words.iter().all(|w| {
                name.to_lowercase().contains(w.as_str()) || ns.to_lowercase().contains(w.as_str())
            })
    }

    pub fn visible_workloads(&self) -> Vec<Workload> {
        let kind = self.more.workload_kind;
        self.more
            .resources
            .iter()
            .flat_map(|r| r.workloads.iter())
            .filter(|w| w.kind == kind && self.in_scope(&w.namespace, &w.name))
            .cloned()
            .collect()
    }

    pub fn visible_ingresses(&self) -> Vec<KubeIngress> {
        self.more
            .resources
            .iter()
            .flat_map(|r| r.ingresses.iter())
            .filter(|i| self.in_scope(&i.namespace, &i.name))
            .cloned()
            .collect()
    }

    pub fn visible_config_maps(&self) -> Vec<KubeConfigMap> {
        self.more
            .resources
            .iter()
            .flat_map(|r| r.config_maps.iter())
            .filter(|i| self.in_scope(&i.namespace, &i.name))
            .cloned()
            .collect()
    }

    pub fn visible_secrets(&self) -> Vec<KubeSecret> {
        self.more
            .resources
            .iter()
            .flat_map(|r| r.secrets.iter())
            .filter(|i| self.in_scope(&i.namespace, &i.name))
            .cloned()
            .collect()
    }

    pub fn visible_nodes(&self) -> Vec<KubeNode> {
        let words = search_words(&self.more.filter);
        self.more
            .resources
            .iter()
            .flat_map(|r| r.nodes.iter())
            .filter(|n| {
                words
                    .iter()
                    .all(|w| n.name.to_lowercase().contains(w.as_str()))
            })
            .cloned()
            .collect()
    }

    pub fn visible_events(&self) -> Vec<KubeEvent> {
        let words = search_words(&self.more.filter);
        self.more
            .resources
            .iter()
            .flat_map(|r| r.events.iter())
            .filter(|e| {
                (!self.more.warnings_only || e.is_warning())
                    && self.namespace.as_deref().is_none_or(|n| n == e.namespace)
                    && words.iter().all(|w| {
                        format!("{} {} {}", e.object_name, e.reason, e.message)
                            .to_lowercase()
                            .contains(w.as_str())
                    })
            })
            .cloned()
            .collect()
    }

    /// The id of each row the page of another kind lists, in order.
    pub fn resource_ids(&self) -> Vec<String> {
        match self.section {
            Section::Workloads => self.visible_workloads().iter().map(|w| w.id()).collect(),
            Section::Ingresses => self
                .visible_ingresses()
                .iter()
                .map(|i| format!("{}/{}", i.namespace, i.name))
                .collect(),
            Section::ConfigMaps => self
                .visible_config_maps()
                .iter()
                .map(|i| format!("{}/{}", i.namespace, i.name))
                .collect(),
            Section::Secrets => self
                .visible_secrets()
                .iter()
                .map(|i| format!("{}/{}", i.namespace, i.name))
                .collect(),
            Section::Nodes => self
                .visible_nodes()
                .iter()
                .map(|n| n.name.clone())
                .collect(),
            Section::Events => self
                .visible_events()
                .iter()
                .enumerate()
                .map(|(i, e)| event_id(e, i))
                .collect(),
            Section::Pods | Section::Services => vec![],
        }
    }

    /// Pods failing now in the namespace on show, every namespace when none is picked (S05): the sidebar's badge and the Overview count
    /// the same pods of the whole cluster.
    pub fn failing_count(&self) -> usize {
        match self.namespace.as_deref() {
            None => failing_count(&self.pods, self.now),
            Some(n) => self
                .pods
                .iter()
                .filter(|p| p.namespace == n && is_failing(p, self.now))
                .count(),
        }
    }
}

pub fn event_id(e: &KubeEvent, index: usize) -> String {
    format!("{index}:{}/{}", e.namespace, e.object_name)
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------------------------------------------------------------

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum MoreAction {
    SetSearch(String),
    /// A column title was pressed: sort by it, or turn the order round.
    SortColumn(PodColumn),
    SetFailingOnly(bool),
    /// The view asks for the selected pod's info when the selection changed (one call for the pod, one for its events).
    LoadPodInfo,
    PodInfoLoaded {
        pod_id: String,
        detail: Result<PodDetail, DeskError>,
        events: Result<Vec<KubeEvent>, DeskError>,
    },
    LoadYaml,
    YamlLoaded {
        id: String,
        result: Result<String, DeskError>,
    },
    SetExecCommand(String),
    SetExecContainer(Option<String>),
    RunExec,
    ExecDone {
        pod_id: String,
        run: ExecRun,
    },
    OpenShellTapped,
    ShellOpened(Result<String, DeskError>),
    ForwardPodPort(u16),
    PodForwarded(Result<PortForward, DeskError>),
    RestartPodTapped,
    PodRestarted(String, Result<String, DeskError>),
    SetLogFilter(String),
    SetLogContainer(Option<String>),
    // ---- the other kinds
    Loaded {
        cluster: TargetId,
        section: Section,
        result: Result<Resources, DeskError>,
    },
    SetWorkloadKind(WorkloadKind),
    Select(Option<String>),
    WorkloadPodsLoaded {
        id: String,
        result: Result<Vec<Pod>, DeskError>,
    },
    ScaleTapped,
    SetScale(u32),
    ScaleConfirmed,
    ScaleCancelled,
    Scaled {
        name: String,
        replicas: u32,
        result: Result<(), DeskError>,
    },
    RolloutTapped,
    RolledOut {
        name: String,
        result: Result<(), DeskError>,
    },
    Reveal {
        secret_id: String,
        key: String,
    },
    Revealed {
        secret_id: String,
        key: String,
        result: Result<String, DeskError>,
    },
    Hide,
    CopyValue,
    SetWarningsOnly(bool),
    SetFilter(String),
    OpenIngress(String),
    /// From a workload's pods: show this pod on Pods.
    OpenPod(String),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum MoreCancel {
    Info,
    Yaml,
    Exec,
    Load,
    WorkloadPods,
    Reveal,
}

/// The read of a page of the other kinds: the namespaces and that kind only (S27).
pub fn load_resources(state: &mut KubeState, quiet: bool) -> Effect<KubeAction> {
    let Some(cluster) = state.cluster().cloned() else {
        return Effect::none();
    };
    if !quiet {
        state.load = crate::kube::Load::Loading;
    }
    let section = state.section;
    let id = cluster.target.clone();
    Effect::run_with("read the cluster's kind", move |deps, send| async move {
        let k = &deps.clients.kube;
        let now = Timestamp::from(deps.date.now());
        let result = async {
            let mut r = Resources {
                namespaces: k.namespaces(&id).await?,
                now,
                ..Resources::default()
            };
            match section {
                Section::Workloads => {
                    for kind in WorkloadKind::ALL {
                        r.workloads.extend(k.workloads(&id, kind, None).await?);
                    }
                }
                Section::Ingresses => r.ingresses = k.ingresses(&id, None).await?,
                Section::ConfigMaps => r.config_maps = k.config_maps(&id, None).await?,
                Section::Secrets => r.secrets = k.secrets(&id, None).await?,
                Section::Nodes => {
                    r.nodes = k.nodes(&id).await?;
                    r.node_metrics = k.node_metrics(&id).await.ok().flatten();
                }
                Section::Events => r.events = k.events(&id, None, None).await?,
                Section::Pods | Section::Services => {}
            }
            Ok(r)
        }
        .await;
        match result {
            Ok(r) => send.send(KubeAction::More(MoreAction::Loaded {
                cluster: id,
                section,
                result: Ok(r),
            })),
            // A failure reads as the Pods page's does (off, expired, unreachable...).
            Err(e) => send.send(KubeAction::Loaded {
                cluster: id,
                result: Err(e),
            }),
        }
    })
    .cancellable(MoreCancel::Load, true)
}

fn toast(_state: &mut KubeState, text: impl Into<String>) -> Effect<KubeAction> {
    Effect::send(KubeAction::ShowToast(text.into()))
}

/// Stops what the selected pod's tabs read (another pod, another page).
pub fn cancel_pod() -> Effect<KubeAction> {
    Effect::merge([
        Effect::cancel(MoreCancel::Info),
        Effect::cancel(MoreCancel::Yaml),
        Effect::cancel(MoreCancel::Exec),
    ])
}

/// Plain words for a failed action (S28).
pub fn plain(what: &str, error: &DeskError) -> String {
    crate::kube::plain_failure(what, error)
}

fn pod_target(state: &KubeState) -> Option<(Pod, Cluster)> {
    Some((state.pod_detail()?, state.cluster()?.clone()))
}

pub fn reduce(state: &mut KubeState, action: MoreAction) -> Effect<KubeAction> {
    use MoreAction as M;
    match action {
        M::SetSearch(text) => {
            state.more.search = text;
            Effect::none()
        }
        M::SortColumn(column) => {
            state.more.column = match state.more.column {
                Some((c, asc)) if c == column => Some((c, !asc)),
                _ => Some((column, true)),
            };
            Effect::none()
        }
        M::SetFailingOnly(on) => {
            state.more.failing_only = on;
            if on {
                // A failing pod never runs: Running Only would hide every one of them.
                state.pod_filter = crate::kube::PodFilter::All;
            }
            if let Some(id) = state.selected_pod.clone() {
                if !state.visible_pods().iter().any(|p| p.id() == id) {
                    return Effect::send(KubeAction::SelectPod(None));
                }
            }
            Effect::none()
        }
        M::LoadPodInfo => {
            let Some((pod, cluster)) = pod_target(state) else {
                state.more.leave_pod();
                return Effect::cancel(MoreCancel::Info);
            };
            if state
                .more
                .info
                .as_ref()
                .is_some_and(|i| i.pod_id == pod.id())
            {
                return Effect::none();
            }
            state.more.leave_pod();
            state.more.info = Some(PodInfo {
                pod_id: pod.id(),
                detail: None,
                events: None,
            });
            Effect::run_with("pod info", move |deps, send| async move {
                let k = &deps.clients.kube;
                let detail = k
                    .pod_detail(&cluster.target, &pod.namespace, &pod.name)
                    .await;
                let events = k
                    .events(
                        &cluster.target,
                        Some(&pod.namespace),
                        Some(("Pod", &pod.name)),
                    )
                    .await;
                send.send(KubeAction::More(M::PodInfoLoaded {
                    pod_id: pod.id(),
                    detail,
                    events,
                }));
            })
            .cancellable(MoreCancel::Info, true)
        }
        M::PodInfoLoaded {
            pod_id,
            detail,
            events,
        } => {
            if let Some(info) = state.more.info.as_mut().filter(|i| i.pod_id == pod_id) {
                info.detail = Some(detail.map_err(|e| e.message));
                info.events = Some(events.map_err(|e| e.message));
            }
            Effect::none()
        }
        M::LoadYaml => {
            let Some((pod, cluster)) = pod_target(state) else {
                return Effect::none();
            };
            if state
                .more
                .yaml
                .as_ref()
                .is_some_and(|(id, _)| *id == pod.id())
            {
                return Effect::none();
            }
            state.more.yaml = Some((pod.id(), None));
            Effect::run_with("pod yaml", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .yaml(&cluster.target, "Pod", Some(&pod.namespace), &pod.name)
                    .await;
                send.send(KubeAction::More(M::YamlLoaded {
                    id: pod.id(),
                    result,
                }));
            })
            .cancellable(MoreCancel::Yaml, true)
        }
        M::YamlLoaded { id, result } => {
            if let Some((have, slot)) = state.more.yaml.as_mut() {
                if *have == id {
                    *slot = Some(result.map_err(|e| e.message));
                }
            }
            Effect::none()
        }
        M::SetExecCommand(text) => {
            let pod_id = state.selected_pod.clone().unwrap_or_default();
            let pane = state.more.exec.get_or_insert_with(|| ExecPane {
                pod_id: pod_id.clone(),
                ..ExecPane::default()
            });
            if pane.pod_id != pod_id {
                *pane = ExecPane {
                    pod_id,
                    ..ExecPane::default()
                };
            }
            pane.command = text;
            Effect::none()
        }
        M::SetExecContainer(container) => {
            let pod_id = state.selected_pod.clone().unwrap_or_default();
            let pane = state.more.exec.get_or_insert_with(|| ExecPane {
                pod_id,
                ..ExecPane::default()
            });
            pane.container = container;
            Effect::none()
        }
        M::RunExec => {
            let Some((pod, cluster)) = pod_target(state) else {
                return Effect::none();
            };
            let Some(pane) = state.more.exec.as_mut().filter(|p| p.pod_id == pod.id()) else {
                return Effect::none();
            };
            let command = pane.command.trim().to_string();
            if command.is_empty() || pane.running {
                return Effect::none();
            }
            if pod.phase != "Running" {
                let reason = format!("{} is not running, so it cannot run a command.", pod.name);
                return Effect::send(KubeAction::ShowToast(reason));
            }
            pane.running = true;
            let container = pane.container.clone();
            Effect::run_with("exec a command", move |deps, send| async move {
                let output = deps
                    .clients
                    .kube
                    .exec_command(
                        &cluster.target,
                        &pod.namespace,
                        &pod.name,
                        container.as_deref(),
                        &command,
                    )
                    .await
                    .map_err(|e| plain("Couldn't run the command", &e));
                send.send(KubeAction::More(M::ExecDone {
                    pod_id: pod.id(),
                    run: ExecRun {
                        container,
                        command,
                        output,
                    },
                }));
            })
            .cancellable(MoreCancel::Exec, true)
        }
        M::ExecDone { pod_id, run } => {
            if let Some(pane) = state.more.exec.as_mut().filter(|p| p.pod_id == pod_id) {
                pane.running = false;
                pane.runs.push(run);
                if pane.runs.len() > 20 {
                    pane.runs.remove(0);
                }
                pane.command.clear();
            }
            Effect::none()
        }
        M::OpenShellTapped => {
            let Some((pod, cluster)) = pod_target(state) else {
                return Effect::none();
            };
            if pod.phase != "Running" {
                return toast(
                    state,
                    format!("{} is not running, so it has no shell yet.", pod.name),
                );
            }
            let container = state.more.exec.as_ref().and_then(|e| e.container.clone());
            Effect::run_with("open a shell in Terminal", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .open_shell_in_terminal(
                        &cluster.target,
                        &pod.namespace,
                        &pod.name,
                        container.as_deref(),
                    )
                    .await;
                send.send(KubeAction::More(M::ShellOpened(result)));
            })
        }
        M::ShellOpened(Ok(_)) => toast(state, SHELL_OPENED),
        M::ShellOpened(Err(e)) => {
            let words = if e.message.contains("No terminal program") {
                format!(
                    "Couldn't open a terminal. {}",
                    e.recovery.clone().unwrap_or_default()
                )
            } else {
                plain("Couldn't open a shell", &e)
            };
            toast(state, words)
        }
        M::ForwardPodPort(port) => {
            let Some((pod, cluster)) = pod_target(state) else {
                return Effect::none();
            };
            if pod.phase != "Running" {
                return toast(
                    state,
                    format!("{} is not running, so its port can't be opened.", pod.name),
                );
            }
            let target = cluster.target.clone();
            Effect::run_with("forward a pod port", move |deps, send| async move {
                let what = format!("pod/{}", pod.name);
                match deps
                    .clients
                    .kube
                    .port_forward(&target, &pod.namespace, &what, port, None)
                    .await
                {
                    Ok(forward) => {
                        deps.host
                            .open_url(crate::kube::url_of(forward.local_port, port));
                        send.send(KubeAction::More(M::PodForwarded(Ok(forward))));
                    }
                    Err(e) => send.send(KubeAction::More(M::PodForwarded(Err(e)))),
                }
            })
        }
        M::PodForwarded(Ok(forward)) => {
            let text = format!(
                "Forwarding localhost:{} to {}:{}",
                forward.local_port,
                forward.service.trim_start_matches("pod/"),
                forward.remote_port
            );
            state.forwards.push(forward);
            toast(state, text)
        }
        M::PodForwarded(Err(e)) => {
            let name = state
                .pod_detail()
                .map(|p| p.name)
                .unwrap_or_else(|| "the pod".into());
            toast(state, crate::kube::forward_failure(&name, &e))
        }
        M::RestartPodTapped => {
            let (Some(pod), Some(cluster)) = (state.pod_detail(), state.cluster()) else {
                return Effect::none();
            };
            let owned = state
                .more
                .info
                .as_ref()
                .and_then(|i| i.detail.as_ref())
                .and_then(|d| d.as_ref().ok())
                .map(|d| d.owner.is_some())
                .unwrap_or(true);
            let message = if owned {
                format!(
                    "The pod is deleted from {} and its controller starts a new one.",
                    cluster.name
                )
            } else {
                format!(
                    "This pod has no controller: once deleted from {} it does not come back.",
                    cluster.name
                )
            };
            state.alert.present(
                AlertState::new(format!("Restart pod {}?", pod.name))
                    .message(message)
                    .button("Cancel", ButtonRole::Cancel, None)
                    .button(
                        "Restart",
                        ButtonRole::Destructive,
                        Some(crate::kube::AlertAction::ConfirmRestart(pod.id())),
                    ),
            );
            Effect::none()
        }
        M::PodRestarted(id, Ok(name)) => {
            state.pods.retain(|p| p.id() != id);
            let mut effects = vec![];
            if state.selected_pod.as_deref() == Some(id.as_str()) {
                effects.push(Effect::send(KubeAction::SelectPod(None)));
            }
            effects.push(toast(state, format!("Restarting pod {name}")));
            effects.push(Effect::send(KubeAction::ReloadQuietly));
            Effect::merge(effects)
        }
        M::PodRestarted(_, Err(e)) => toast(state, plain("Couldn't restart the pod", &e)),
        M::SetLogFilter(text) => {
            state.more.log_filter = text;
            Effect::none()
        }
        M::SetLogContainer(container) => {
            if container == state.more.log_container {
                return Effect::none();
            }
            state.more.log_container = container;
            Effect::send(KubeAction::RetryLogs)
        }
        // ---- the other kinds
        M::Loaded {
            cluster,
            section,
            result,
        } => {
            if state.cluster().map(|c| &c.target) != Some(&cluster) || section != state.section {
                return Effect::none();
            }
            let Ok(r) = result else {
                return Effect::none();
            };
            state.load = crate::kube::Load::Loaded;
            state.now = r.now;
            state.machine_stopping = false;
            let remembered = state
                .namespace_memory
                .with(|m| m.get(cluster.as_str()).cloned());
            let wanted = state.namespace.clone().or(remembered);
            state.namespace = wanted.filter(|ns| r.namespaces.contains(ns));
            state.namespaces = r.namespaces.clone();
            // A quiet read that brings the same lists changes only the clock (the ages), so the rows are not built again.
            match state.more.resources.as_mut() {
                Some(old) if old.same_lists(&r) => old.now = r.now,
                _ => {
                    state.more.resources = Some(r);
                    state.more.revision += 1;
                }
            }
            if let Some(id) = state.more.selected.clone() {
                if !state.resource_ids().contains(&id) {
                    state.more.selected = None;
                    state.more.revealed = None;
                }
            }
            Effect::none()
        }
        M::SetWorkloadKind(kind) => {
            state.more.workload_kind = kind;
            state.more.selected = None;
            state.more.workload_pods = None;
            Effect::cancel(MoreCancel::WorkloadPods)
        }
        M::Select(id) => {
            state.more.selected = id.clone();
            state.more.revealed = None;
            state.more.workload_pods = None;
            state.more.scale = None;
            if state.section != Section::Workloads {
                return Effect::cancel(MoreCancel::Reveal);
            }
            let (Some(w), Some(cluster)) = (state.workload_detail(), state.cluster().cloned())
            else {
                return Effect::cancel(MoreCancel::WorkloadPods);
            };
            let id = w.id();
            Effect::run_with("pods of a workload", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .pods(&cluster.target, Some(&w.namespace))
                    .await
                    .map(|pods| pods_of(&w, &pods).into_iter().cloned().collect());
                send.send(KubeAction::More(M::WorkloadPodsLoaded { id, result }));
            })
            .cancellable(MoreCancel::WorkloadPods, true)
        }
        M::WorkloadPodsLoaded { id, result } => {
            if state.more.selected.as_deref() == Some(id.as_str()) {
                state.more.workload_pods = Some(result.map_err(|e| e.message));
            }
            Effect::none()
        }
        M::ScaleTapped => {
            let Some(w) = state.workload_detail().filter(|w| w.kind.scales()) else {
                return Effect::none();
            };
            state.more.scale = Some(ScaleDraft {
                workload_id: w.id(),
                replicas: w.desired,
                running: false,
            });
            Effect::none()
        }
        M::SetScale(n) => {
            if let Some(d) = state.more.scale.as_mut() {
                d.replicas = n.min(100);
            }
            Effect::none()
        }
        M::ScaleCancelled => {
            state.more.scale = None;
            Effect::none()
        }
        M::ScaleConfirmed => {
            let (Some(draft), Some(cluster)) = (state.more.scale.clone(), state.cluster().cloned())
            else {
                return Effect::none();
            };
            let Some(w) = state
                .workload_detail()
                .filter(|w| w.id() == draft.workload_id)
            else {
                return Effect::none();
            };
            if let Some(d) = state.more.scale.as_mut() {
                d.running = true;
            }
            let replicas = draft.replicas;
            Effect::run_with("scale", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .scale(&cluster.target, w.kind, &w.namespace, &w.name, replicas)
                    .await;
                send.send(KubeAction::More(M::Scaled {
                    name: w.name.clone(),
                    replicas,
                    result,
                }));
            })
        }
        M::Scaled {
            name,
            replicas,
            result,
        } => {
            state.more.scale = None;
            match result {
                Ok(()) => Effect::merge([
                    toast(state, format!("Scaled {name} to {replicas}")),
                    load_resources(state, true),
                ]),
                Err(e) => toast(state, plain(&format!("Couldn't scale {name}"), &e)),
            }
        }
        M::RolloutTapped => {
            let (Some(w), Some(cluster)) = (state.workload_detail(), state.cluster()) else {
                return Effect::none();
            };
            if !w.kind.restarts() {
                return Effect::none();
            }
            state.alert.present(
                AlertState::new(format!("Restart {}?", w.name))
                    .message(format!(
                        "Its pods in {} are replaced one by one (kubectl rollout restart); the {} keeps serving while they start.",
                        cluster.name,
                        w.kind.kind()
                    ))
                    .button("Cancel", ButtonRole::Cancel, None)
                    .button(
                        "Restart",
                        ButtonRole::Default,
                        Some(crate::kube::AlertAction::ConfirmRollout(w.id())),
                    ),
            );
            Effect::none()
        }
        M::RolledOut { name, result } => match result {
            Ok(()) => Effect::merge([
                toast(state, format!("Restarting {name}")),
                load_resources(state, true),
            ]),
            Err(e) => toast(state, plain(&format!("Couldn't restart {name}"), &e)),
        },
        M::Reveal { secret_id, key } => {
            let Some(cluster) = state.cluster().cloned() else {
                return Effect::none();
            };
            let Some((ns, name)) = secret_id
                .split_once('/')
                .map(|(a, b)| (a.to_string(), b.to_string()))
            else {
                return Effect::none();
            };
            state.more.revealed = Some(Revealed {
                secret_id: secret_id.clone(),
                key: key.clone(),
                value: None,
            });
            Effect::run_with("reveal a secret value", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .secret_value(&cluster.target, &ns, &name, &key)
                    .await;
                send.send(KubeAction::More(M::Revealed {
                    secret_id,
                    key,
                    result,
                }));
            })
            .cancellable(MoreCancel::Reveal, true)
        }
        M::Revealed {
            secret_id,
            key,
            result,
        } => {
            if let Some(r) = state
                .more
                .revealed
                .as_mut()
                .filter(|r| r.secret_id == secret_id && r.key == key)
            {
                r.value = Some(result.map_err(|e| plain("Couldn't read the value", &e)));
            }
            Effect::none()
        }
        M::Hide => {
            state.more.revealed = None;
            Effect::cancel(MoreCancel::Reveal)
        }
        M::CopyValue => {
            let value = state
                .more
                .revealed
                .as_ref()
                .and_then(|r| r.value.clone())
                .and_then(Result::ok);
            match value {
                Some(v) => Effect::merge([Effect::copy(v), toast(state, "Copied the value")]),
                None => Effect::none(),
            }
        }
        M::SetWarningsOnly(on) => {
            state.more.warnings_only = on;
            Effect::none()
        }
        M::SetFilter(text) => {
            state.more.filter = text;
            Effect::none()
        }
        M::OpenIngress(id) => {
            let url = state
                .visible_ingresses()
                .into_iter()
                .find(|i| format!("{}/{}", i.namespace, i.name) == id)
                .and_then(|i| i.url());
            match url {
                Some(url) => Effect::open_url(url),
                None => toast(state, "This ingress has no host to open."),
            }
        }
        M::OpenPod(id) => open_pod(id),
    }
}

impl KubeState {
    /// The pods on show with the search, the failing filter and the column order (S01, S03 to S05): [`KubeState::visible_pods`].
    pub fn listed_pods(&self) -> Vec<Pod> {
        self.visible_pods()
    }
}

static FOCUS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Opens the Pods page on this pod (`namespace/name`): the page, when it appears, searches for it and selects it (a link of the Overview's
/// health card, a pod of a workload).
pub fn open_pod<A: Send + 'static>(id: String) -> Effect<A> {
    Effect::fire_and_forget("open a pod", move |deps| async move {
        *FOCUS.lock().unwrap_or_else(|e| e.into_inner()) = Some(id.clone());
        deps.navigator.open(
            crate::deps::NavigationRequest::page(crate::app::Page::Kubernetes)
                .with_selection(format!("pods/{id}")),
        );
    })
}

/// The pod a link asked the Pods page to show, once.
pub fn take_focus(state: &mut KubeState) {
    if state.section != Section::Pods {
        return;
    }
    let Some(id) = FOCUS.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    if let Some((_, name)) = id.split_once('/') {
        state.more.search = name.to_string();
    }
    state.selected_pod = Some(id);
}
