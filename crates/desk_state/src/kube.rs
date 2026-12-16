// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Kubernetes pages' state, actions and reducer: Pods and Services (K8S-T1), the Rust twin of `Sources/FeatureKubernetes`
//! (`KubernetesFeature.swift`, `KubernetesPresentation.swift`). One state serves both sidebar items (`section`).
//!
//! The target is `Shared<Option<TargetId>>` (the shell's); a Colima machine or a kubeconfig context is resolved to the cluster the
//! `Kube` client reads (S46). The delete question and the Turn On/Off notice are `Presents<AlertState<..>>`. Jumps out of the page are
//! `deps.navigator` (Machines) and `deps.host` (the browser). The namespace chosen is kept per cluster in a
//! `Shared` map (S50). Every stream and timer has a `CancelID`.

use crate::app::Page;
use crate::deps::NavigationRequest;
use crate::{
    case_path, AlertState, ButtonRole, Effect, PresentationAction, Presents, Reduce, Reducer,
    ReducerExt, Shared,
};
use desk_model::{
    DeskError, ErrorCode, KubeObjectKind, KubeService, LogLine, MachineStatus, Pod, PodMetrics,
    PortForward, TargetId, TargetKind, Timestamp, DEFAULT_KUBECONFIG,
};
use std::collections::BTreeMap;
use std::sync::OnceLock;
use std::time::{Duration, SystemTime};

// ---------------------------------------------------------------------------------------------------------------------------------
// Words and shapes (KubernetesPresentation, pure)
// ---------------------------------------------------------------------------------------------------------------------------------

/// The status mark of a pod (the view maps it to the kit's `StatusShape`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodShape {
    Dot,
    Diamond,
    Ring,
    Arc,
    Triangle,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PodStatus {
    pub shape: PodShape,
    pub word: String,
}

/// `KubernetesPresentation.status(of:)`.
pub fn status_of(pod: &Pod) -> PodStatus {
    let (shape, word) = match pod.phase.as_str() {
        "Running" if pod.ready >= pod.total => (PodShape::Dot, "Running".to_string()),
        "Running" => (PodShape::Diamond, "Not ready".to_string()),
        "Succeeded" => (PodShape::Ring, "Completed".to_string()),
        "Pending" | "ContainerCreating" | "PodInitializing" => {
            (PodShape::Arc, "Pending".to_string())
        }
        "Unknown" | "Terminating" => (PodShape::Diamond, pod.phase.clone()),
        other => (PodShape::Triangle, other.to_string()),
    };
    PodStatus { shape, word }
}

/// A pod that finished (a Job's, k3s's helm installs): the Pods page folds them (S45).
pub fn is_finished(pod: &Pod) -> bool {
    matches!(pod.phase.as_str(), "Succeeded" | "Failed" | "Completed")
}

/// Kubernetes style age: `12s`, `5m`, `3h`, `2d`.
pub fn age(created: Timestamp, now: Timestamp) -> String {
    let seconds = (now - created).num_seconds().max(0);
    match seconds {
        0..=59 => format!("{seconds}s"),
        60..=3599 => format!("{}m", seconds / 60),
        3600..=86_399 => format!("{}h", seconds / 3600),
        _ => format!("{}d", seconds / 86_400),
    }
}

/// `80:30080/TCP, 443/TCP`.
pub fn ports_of(service: &KubeService) -> String {
    if service.ports.is_empty() {
        return "None".into();
    }
    service
        .ports
        .iter()
        .map(|p| {
            format!(
                "{}{}/{}",
                p.port,
                p.node_port.map(|n| format!(":{n}")).unwrap_or_default(),
                p.proto
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn cluster_ip_of(service: &KubeService) -> String {
    service
        .cluster_ip
        .clone()
        .filter(|ip| !ip.is_empty())
        .unwrap_or_else(|| "None".into())
}

/// The first TCP port, or none when the service cannot be opened at all.
pub fn open_port_of(service: &KubeService) -> Option<u16> {
    if cannot_open(service).is_some() {
        return None;
    }
    service
        .ports
        .iter()
        .find(|p| p.proto == "TCP")
        .map(|p| p.port)
}

/// Why a service has no active Open, in one plain line (S44), or none when it can be opened.
pub fn cannot_open(service: &KubeService) -> Option<String> {
    if service.kind == "ExternalName" {
        return Some(format!(
            "{} points outside the cluster, so it can't be opened from here.",
            service.name
        ));
    }
    if service.selector.is_empty() {
        return Some(format!(
            "{} has no selector, so no pod answers for it and it can't be opened from here.",
            service.name
        ));
    }
    if !service.ports.iter().any(|p| p.proto == "TCP") {
        return Some(if service.ports.is_empty() {
            format!("{} has no ports to open.", service.name)
        } else {
            format!(
                "{} has only UDP ports, which a browser can't open.",
                service.name
            )
        });
    }
    None
}

/// Why one port has no active Open, or none.
pub fn cannot_open_port(service: &KubeService, proto: &str) -> Option<String> {
    cannot_open(service).or_else(|| {
        (proto != "TCP").then(|| format!("{proto} ports can't be opened in a browser."))
    })
}

/// A port-forward that failed, in plain words (never kubectl's message alone).
pub fn forward_failure(service: &str, error: &DeskError) -> String {
    let raw = error.message.to_lowercase();
    if raw.contains("without a selector") || raw.contains("invalid service") {
        return format!("Couldn't open {service}: it has no pods behind it.");
    }
    if raw.contains("no pods") || raw.contains("not running") || raw.contains("pending") {
        return format!(
            "Couldn't open {service}: none of its pods is running yet. Try again when one is."
        );
    }
    if raw.contains("address already in use") || raw.contains("unable to listen") {
        return format!(
            "Couldn't open {service}: no free port on this computer to forward it to. Try again."
        );
    }
    format!("Couldn't open {service}: kubectl could not forward its port.")
}

/// A failed action in plain words for a toast.
pub fn plain_failure(what: &str, error: &DeskError) -> String {
    let raw = error.message.to_lowercase();
    if raw.contains("not found") || raw.contains("no pod") || raw.contains("notfound") {
        return format!("{what}: it is already gone. Press Refresh.");
    }
    if raw.contains("connection refused")
        || raw.contains("unable to connect")
        || raw.contains("no such host")
        || raw.contains("timeout")
        || raw.contains("timed out")
    {
        return format!(
            "{what}: Kubernetes did not answer. Check that the cluster is running, then try again."
        );
    }
    if error.code == ErrorCode::PermissionDenied
        || raw.contains("forbidden")
        || raw.contains("unauthorized")
    {
        return format!("{what}: Kubernetes refused it.");
    }
    format!("{what}. Try again in a moment.")
}

/// "3m" in millicores as a percent of one CPU: `0.3%`.
pub fn cpu_percent(millicores: u32) -> String {
    let percent = millicores as f64 / 10.0;
    if percent < 10.0 {
        format!("{percent:.1}%")
    } else {
        format!("{percent:.0}%")
    }
}

/// `42 MB` / `1.2 GB`.
pub fn memory_text(bytes: i64) -> String {
    let mb = bytes as f64 / (1024.0 * 1024.0);
    if mb >= 1024.0 {
        format!("{:.1} GB", mb / 1024.0)
    } else {
        format!("{mb:.0} MB")
    }
}

/// The words of a cluster that is off, being turned on, or cannot be read.
pub mod words {
    pub fn off_title(machine: &str) -> String {
        format!("Kubernetes is off for {machine}")
    }
    pub fn off_line(machine: &str) -> String {
        format!("Kubernetes runs inside a Colima machine and is turned on for each machine. Turn it on and {machine} restarts with a small cluster.")
    }
    pub fn turning_on(machine: &str) -> String {
        format!("Turning on Kubernetes for {machine}…")
    }
    pub fn turning_off(machine: &str) -> String {
        format!("Turning off Kubernetes for {machine}…")
    }
    pub const WHO_DOWNLOADS: &str =
        "Colima downloads and starts Kubernetes; Colima Desk shows its progress.";
    /// The one notice before Kubernetes turns on or off (S42): title, message, confirm button.
    pub fn notice(machine: &str, turning_on: bool) -> (String, String, &'static str) {
        let restart =
            format!("{machine} restarts: its containers stop for about a minute and come back.");
        if turning_on {
            (
                format!("Turn on Kubernetes for {machine}?"),
                format!("{restart} The first time, Colima downloads Kubernetes (k3s, about 240 MB) and starts it inside {machine}."),
                "Turn On",
            )
        } else {
            (
                format!("Turn off Kubernetes for {machine}?"),
                format!("{restart} Its pods and services stop, and kubectl commands for {machine} stop working until Kubernetes is on again."),
                "Turn Off",
            )
        }
    }
    /// S47.
    pub fn expired_title(cluster: &str) -> String {
        format!("The login for {cluster} has expired")
    }
    pub fn expired_line(cluster: &str) -> String {
        format!("Sign in to {cluster} again with the tool that made the login (for example aws sso login or gcloud auth login), then press Try Again.")
    }
    /// S48.
    pub const NO_KUBECTL_TITLE: &str = "kubectl is not installed";
    pub const NO_KUBECTL_LINE: &str =
        "Pods and services are read with kubectl. Install kubectl, then press Try Again.";
    /// S49.
    pub fn unreachable_title(cluster: &str) -> String {
        format!("{cluster} did not answer")
    }
    pub const UNREACHABLE_LINE: &str =
        "Check that you are online and on the right network, then press Try Again.";
    /// S51.
    pub fn no_cluster_title(target: &str) -> String {
        format!("{target} has no Kubernetes cluster")
    }
    pub const NO_CLUSTER_LINE: &str =
        "Choose a Colima machine or a kubeconfig cluster in the target menu.";
}

/// What a failed read means for the page (S16, S18, S29, S47 to S49).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Kubernetes is off for the Colima machine.
    Off,
    /// The Colima machine is not running (`stopping`: it is still shutting down).
    MachineStopped {
        stopping: bool,
    },
    ExpiredToken,
    NoKubectl,
    Unreachable,
    /// Anything else: the sentence, and what to do.
    Other,
}

pub fn problem_of(error: &DeskError, stopping: bool) -> Problem {
    match error.code {
        ErrorCode::KubernetesOff => Problem::Off,
        ErrorCode::MachineNotRunning
        | ErrorCode::DockerUnreachable
        | ErrorCode::MachineNotFound => Problem::MachineStopped { stopping },
        ErrorCode::KubeAuthExpired => Problem::ExpiredToken,
        ErrorCode::KubectlMissing => Problem::NoKubectl,
        ErrorCode::HostUnreachable | ErrorCode::Timeout => Problem::Unreachable,
        _ => Problem::Other,
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// State
// ---------------------------------------------------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Section {
    Pods,
    Services,
    // R07 (docs/spec-kube-remote.md): the other kinds of a cluster.
    Workloads,
    Ingresses,
    ConfigMaps,
    Secrets,
    Nodes,
    Events,
}

impl Section {
    pub fn title(self) -> &'static str {
        match self {
            Section::Pods => "Pods",
            Section::Services => "Services",
            Section::Workloads => "Workloads",
            Section::Ingresses => "Ingresses",
            Section::ConfigMaps => "ConfigMaps",
            Section::Secrets => "Secrets",
            Section::Nodes => "Nodes",
            Section::Events => "Events",
        }
    }
    pub fn noun(self) -> &'static str {
        match self {
            Section::Pods => "pods",
            Section::Services => "services",
            Section::Workloads => "workloads",
            Section::Ingresses => "ingresses",
            Section::ConfigMaps => "config maps",
            Section::Secrets => "secrets",
            Section::Nodes => "nodes",
            Section::Events => "events",
        }
    }
    /// The page's id (`pods`, `workloads`, `configmaps`): its test ids start with it.
    pub fn id(self) -> &'static str {
        match self {
            Section::Pods => "pods",
            Section::Services => "services",
            Section::Workloads => "workloads",
            Section::Ingresses => "ingresses",
            Section::ConfigMaps => "configmaps",
            Section::Secrets => "secrets",
            Section::Nodes => "nodes",
            Section::Events => "events",
        }
    }
    /// A page of the kinds of R07 (it reads its own kind, `kube_more`).
    pub fn is_more(self) -> bool {
        !matches!(self, Section::Pods | Section::Services)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodTab {
    Info,
    Logs,
    /// Exec: run a command, or open a shell in Terminal (R07, kube-remote-S12). Its id stays `terminal`.
    Terminal,
    Events,
    Yaml,
    Stats,
}

impl PodTab {
    pub const ALL: [PodTab; 6] = [
        PodTab::Info,
        PodTab::Logs,
        PodTab::Terminal,
        PodTab::Events,
        PodTab::Yaml,
        PodTab::Stats,
    ];
    pub fn title(self) -> &'static str {
        match self {
            PodTab::Info => "Info",
            PodTab::Logs => "Logs",
            PodTab::Terminal => "Exec",
            PodTab::Events => "Events",
            PodTab::Yaml => "YAML",
            PodTab::Stats => "Stats",
        }
    }
    pub fn id(self) -> &'static str {
        match self {
            PodTab::Info => "info",
            PodTab::Logs => "logs",
            PodTab::Terminal => "terminal",
            PodTab::Events => "events",
            PodTab::Yaml => "yaml",
            PodTab::Stats => "stats",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodSort {
    Name,
    Status,
    Age,
}

impl PodSort {
    pub const ALL: [PodSort; 3] = [PodSort::Name, PodSort::Status, PodSort::Age];
    pub fn title(self) -> &'static str {
        match self {
            PodSort::Name => "Name",
            PodSort::Status => "Status",
            PodSort::Age => "Age",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodFilter {
    All,
    Running,
}

impl PodFilter {
    pub const ALL: [PodFilter; 2] = [PodFilter::All, PodFilter::Running];
    pub fn title(self) -> &'static str {
        match self {
            PodFilter::All => "All Pods",
            PodFilter::Running => "Running Only",
        }
    }
}

/// The Stats tab's last answer.
#[derive(Clone, Debug, PartialEq)]
pub enum PodStats {
    Loading,
    Usage {
        cpu_millicores: u32,
        memory_bytes: i64,
    },
    NoMetricsServer,
    NotYet,
    Failed(String),
}

/// The cluster the page reads: a Colima machine's own, or a kubeconfig context (S46).
#[derive(Clone, Debug, PartialEq)]
pub struct Cluster {
    /// What the `Kube` client takes: `kube/colima`, `kube/eks-staging`.
    pub target: TargetId,
    /// What the person sees: the machine's name (`default`) or the context's.
    pub name: String,
    /// The Colima machine, when the cluster is one machine's own (Turn On/Off, Start and Machine Settings work on it).
    pub machine: Option<TargetId>,
}

impl Cluster {
    pub fn is_colima(&self) -> bool {
        self.machine.is_some()
    }
}

/// The kube context Colima writes for a profile.
pub fn colima_kube_context(profile: &str) -> String {
    if profile == "default" {
        "colima".into()
    } else {
        format!("colima-{profile}")
    }
}

/// What the picked target means for these pages.
#[derive(Clone, Debug, PartialEq)]
pub enum Resolution {
    Cluster(Cluster),
    /// A Docker host: no cluster to read (S51).
    NoCluster {
        target_name: String,
    },
}

/// What the page knows of its cluster.
#[derive(Clone, Debug, PartialEq)]
pub enum ClusterState {
    /// Not resolved yet (or no target chosen).
    Unknown,
    Ready(Cluster),
    NoCluster {
        target_name: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    Idle,
    Loading,
    Loaded,
    Off,
    Failed(DeskError),
}

/// What one load brings back.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub namespaces: Vec<String>,
    pub pods: Vec<Pod>,
    pub services: Vec<KubeService>,
    pub forwards: Vec<PortForward>,
    /// The date this answer was read at (`deps.date`): ages count to it (S30).
    pub now: Timestamp,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Logs {
    pub pod_id: String,
    pub lines: Vec<LogLine>,
    pub error: Option<String>,
    /// The stream ended (a pod that printed nothing, or one that stopped).
    pub ended: bool,
}

/// The Terminal tab: lines the pod's shell printed (the view's terminal pane takes the session, `KIT-SWAP`).
#[derive(Clone, Debug, PartialEq)]
pub struct Terminal {
    pub pod_id: String,
    pub lines: Vec<String>,
    pub error: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct OpenFailure {
    pub service_id: String,
    pub words: String,
    pub details: String,
}

/// Turn Kubernetes on or off in place (S38, S42).
#[derive(Clone, Debug, PartialEq)]
pub enum TurnOn {
    /// The edit runs.
    Running,
    /// The edit returned: the progress stays until the cluster's first answer.
    Reading,
    Failed(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum AlertAction {
    ConfirmDelete(String),
    ConfirmTurn,
    /// Restart a pod: delete it so its controller starts a new one (R07, kube-remote-S14).
    ConfirmRestart(String),
    /// `kubectl rollout restart` of a workload, by its id (kube-remote-S17).
    ConfirmRollout(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct KubeState {
    /// `@Shared(.selectedTarget)`.
    pub target: Shared<Option<TargetId>>,
    /// The namespace chosen per cluster, kept for the run of the app (S50). Keyed by the cluster's target id.
    pub namespace_memory: Shared<BTreeMap<String, String>>,
    pub section: Section,
    pub cluster: ClusterState,
    pub load: Load,
    pub machine_stopping: bool,
    pub pod_tab: PodTab,
    pub namespaces: Vec<String>,
    /// None is "All namespaces".
    pub namespace: Option<String>,
    pub pods: Vec<Pod>,
    pub services: Vec<KubeService>,
    pub forwards: Vec<PortForward>,
    pub selected_pod: Option<String>,
    pub selected_service: Option<String>,
    pub logs: Option<Logs>,
    pub previous_logs: bool,
    pub terminal: Option<Terminal>,
    pub pod_stats: Option<PodStats>,
    stats_ticks: u32,
    pub pod_sort: PodSort,
    pub pod_filter: PodFilter,
    /// The fold of the finished pods is open (S45).
    pub inactive_open: bool,
    /// The delete question and the Turn On/Off notice.
    pub alert: Presents<AlertState<AlertAction>>,
    pub turn_on: Option<TurnOn>,
    pub turning_off: bool,
    pub open_failure: Option<OpenFailure>,
    pub opening: Option<String>,
    pub toast: Option<String>,
    /// The time ages are counted to: set on every load and tick (never read from the wall clock by the view).
    pub now: Timestamp,
    /// R07: search, the whole pod, the other kinds (`crate::kube_more`).
    pub more: crate::kube_more::MoreState,
}

impl KubeState {
    pub fn new(target: Shared<Option<TargetId>>, section: Section) -> Self {
        Self {
            target,
            namespace_memory: shared_namespaces(),
            section,
            cluster: ClusterState::Unknown,
            load: Load::Idle,
            machine_stopping: false,
            pod_tab: PodTab::Info,
            namespaces: vec![],
            namespace: None,
            pods: vec![],
            services: vec![],
            forwards: vec![],
            selected_pod: None,
            selected_service: None,
            logs: None,
            previous_logs: false,
            terminal: None,
            pod_stats: None,
            stats_ticks: 0,
            pod_sort: PodSort::Name,
            pod_filter: PodFilter::All,
            inactive_open: false,
            alert: Presents::none(),
            turn_on: None,
            turning_off: false,
            open_failure: None,
            opening: None,
            toast: None,
            now: Timestamp::from(SystemTime::UNIX_EPOCH),
            more: Default::default(),
        }
    }

    pub fn cluster(&self) -> Option<&Cluster> {
        match &self.cluster {
            ClusterState::Ready(c) => Some(c),
            _ => None,
        }
    }

    /// The pods on show, in the Sort & Filter order.
    pub fn visible_pods(&self) -> Vec<Pod> {
        // R07: the search words, Failing Only and the column order of the list's header (`kube_more`).
        let words = crate::kube_more::search_words(&self.more.search);
        let mut pods: Vec<Pod> = self
            .pods
            .iter()
            .filter(|p| {
                self.namespace.as_deref().is_none_or(|n| p.namespace == n)
                    && (self.pod_filter == PodFilter::All || p.phase == "Running")
                    && (!self.more.failing_only || crate::kube_more::is_failing(p, self.now))
                    && crate::kube_more::matches_search(p, &words)
            })
            .cloned()
            .collect();
        match self.more.column {
            Some((column, ascending)) => {
                crate::kube_more::sort_by_column(&mut pods, column, ascending)
            }
            None => sort_pods(&mut pods, self.pod_sort),
        }
        pods
    }

    pub fn visible_services(&self) -> Vec<KubeService> {
        // The search above the list (the other kinds' filter): every word in the name, the namespace or the type.
        let words = crate::kube_more::search_words(&self.more.filter);
        self.services
            .iter()
            .filter(|s| self.namespace.as_deref().is_none_or(|n| s.namespace == n))
            .filter(|s| {
                let hay = format!("{} {} {}", s.name, s.namespace, s.kind).to_lowercase();
                words.iter().all(|w| hay.contains(w.as_str()))
            })
            .cloned()
            .collect()
    }

    pub fn active_pods(&self) -> Vec<Pod> {
        self.visible_pods()
            .into_iter()
            .filter(|p| !is_finished(p))
            .collect()
    }

    pub fn finished_pods(&self) -> Vec<Pod> {
        self.visible_pods()
            .into_iter()
            .filter(is_finished)
            .collect()
    }

    /// The finished pods show: the fold is open, or the selected pod is one of them.
    pub fn inactive_shown(&self) -> bool {
        self.inactive_open || self.pod_detail().is_some_and(|p| is_finished(&p))
    }

    pub fn scope_word(&self) -> String {
        match &self.namespace {
            Some(ns) => format!("in {ns}"),
            None => "in all namespaces".into(),
        }
    }

    /// `Pods · 8 in all namespaces`.
    pub fn subtitle(&self) -> String {
        match self.section {
            Section::Pods => format!("Pods · {} {}", self.visible_pods().len(), self.scope_word()),
            Section::Services => format!(
                "Services · {} {}",
                self.visible_services().len(),
                self.scope_word()
            ),
            other => format!(
                "{} · {} {}",
                other.title(),
                self.resource_ids().len(),
                if other == Section::Nodes {
                    "in the cluster".to_string()
                } else {
                    self.scope_word()
                }
            ),
        }
    }

    pub fn pod_detail(&self) -> Option<Pod> {
        let id = self.selected_pod.as_ref()?;
        self.pods.iter().find(|p| &p.id() == id).cloned()
    }

    pub fn service_detail(&self) -> Option<KubeService> {
        let id = self.selected_service.as_ref()?;
        self.services.iter().find(|s| &s.id() == id).cloned()
    }

    /// The plain problem the page shows instead of the lists, if any (S16, S29, S47 to S49).
    pub fn problem(&self) -> Option<Problem> {
        match &self.load {
            Load::Off => Some(Problem::Off),
            Load::Failed(e) => Some(problem_of(e, self.machine_stopping)),
            _ => None,
        }
    }

    pub fn has_selection(&self) -> bool {
        match self.section {
            Section::Pods => self.pod_detail().is_some(),
            Section::Services => self.service_detail().is_some(),
            _ => self.more.selected.is_some(),
        }
    }
}

fn sort_pods(pods: &mut [Pod], sort: PodSort) {
    fn by_name(a: &Pod, b: &Pod) -> std::cmp::Ordering {
        natural_cmp(&a.name, &b.name).then_with(|| a.namespace.cmp(&b.namespace))
    }
    fn rank(p: &Pod) -> u8 {
        match status_of(p).shape {
            PodShape::Triangle => 0,
            PodShape::Diamond => 1,
            PodShape::Arc => 2,
            PodShape::Dot => 3,
            PodShape::Ring => 4,
        }
    }
    match sort {
        PodSort::Name => pods.sort_by(by_name),
        PodSort::Status => pods.sort_by(|a, b| rank(a).cmp(&rank(b)).then_with(|| by_name(a, b))),
        PodSort::Age => pods.sort_by(|a, b| b.created.cmp(&a.created).then_with(|| by_name(a, b))),
    }
}

/// A "natural" order: digits compare as numbers, letters without case (`localizedStandardCompare`).
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, _) => return std::cmp::Ordering::Less,
            (_, None) => return std::cmp::Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(&c) = x.peek() {
                    if c.is_ascii_digit() {
                        n.push(c);
                        x.next();
                    } else {
                        break;
                    }
                }
                let mut m = String::new();
                while let Some(&d) = y.peek() {
                    if d.is_ascii_digit() {
                        m.push(d);
                        y.next();
                    } else {
                        break;
                    }
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let o = c.to_lowercase().cmp(d.to_lowercase());
                if o != std::cmp::Ordering::Equal {
                    return o;
                }
                x.next();
                y.next();
            }
        }
    }
}

/// The namespace chosen per cluster, for the run of the app (`@Shared(.inMemory)`). Contract request: a settings field to keep it on disk.
pub fn shared_namespaces() -> Shared<BTreeMap<String, String>> {
    static MEMORY: OnceLock<Shared<BTreeMap<String, String>>> = OnceLock::new();
    MEMORY.get_or_init(|| Shared::new(BTreeMap::new())).clone()
}

// ---------------------------------------------------------------------------------------------------------------------------------
// Actions
// ---------------------------------------------------------------------------------------------------------------------------------

#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum KubeAction {
    OnAppear,
    OnDisappear,
    /// Copy this text (the install command on the "Colima is not installed" screen): the host puts it on the clipboard.
    CopyTapped(String),
    /// The shell picked another target.
    TargetChanged(Option<TargetId>),
    /// The picked target, read: its cluster, or no cluster.
    Resolved {
        target: Option<TargetId>,
        result: Result<Resolution, DeskError>,
    },
    Reload,
    ReloadQuietly,
    Loaded {
        cluster: TargetId,
        result: Result<Snapshot, DeskError>,
    },
    MachineStatusChecked(Option<MachineStatus>),
    StartMachineTapped,
    MachineStarted(Result<(), DeskError>),
    SelectSection(Section),
    SetNamespace(Option<String>),
    SelectPod(Option<String>),
    SelectService(Option<String>),
    SetPodTab(PodTab),
    LogLine(LogLine),
    LogsEnded(String),
    LogsFailed(String, DeskError),
    RetryLogs,
    SetPreviousLogs(bool),
    TerminalLine {
        pod_id: String,
        text: String,
    },
    TerminalFailed {
        pod_id: String,
        error: DeskError,
    },
    TerminalInput(String),
    /// Every two seconds while the page shows (the view's timer): the age clock, the forwards, the stats.
    Tick,
    /// The date, read on a tick (S30).
    Now(Timestamp),
    ForwardsChecked(Vec<PortForward>),
    ForwardEnded(PortForward, String),
    OpenMachinesTapped,
    /// "Switch to a Cluster…" on the Kubernetes-off notice (notices-S04): the connections, where Use chooses a cluster. The switcher
    /// replaces this jump when the Navigator can ask for it.
    SwitchToClusterTapped,
    StopForward(String),
    ForwardStopped(String, Result<(), DeskError>),
    DeleteTapped,
    Alert(PresentationAction<AlertAction>),
    Deleted(String, Result<String, DeskError>),
    OpenService {
        id: String,
        port: Option<u16>,
    },
    Forwarded(Result<PortForward, DeskError>),
    EnableTapped,
    SetPodSort(PodSort),
    SetPodFilter(PodFilter),
    InactiveFoldToggled,
    StatsLoaded {
        pod_id: String,
        result: Result<PodMetrics, DeskError>,
    },
    TurnOnTapped,
    TurnOffTapped,
    TurnFinished(Option<DeskError>),
    DismissToast,
    /// A menu command (`kubernetes-refresh`, `kubernetes-pods`, `kubernetes-services`, `kubernetes-logs`, `kubernetes-delete`).
    MenuCommand(String),
    /// Picture only: a state the world cannot make (`castle_render --state ...`). The live app never sends it.
    Stage(Stage),
    /// R07: the actions of `crate::kube_more`.
    More(crate::kube_more::MoreAction),
    ShowToast(String),
}

/// What a picture of a named state sets directly (`KubeAction::Stage`). Kept apart from the live actions so that the live path has no
/// way to reach it by accident: only the page's `--state` script sends it.
#[derive(Clone, Debug, PartialEq)]
pub enum Stage {
    Pods(Vec<desk_model::Pod>),
    Services(Vec<desk_model::KubeService>),
    PodStats(PodStats),
    Toast(String),
    TurnOn(TurnOn),
    Load(Load),
    Cluster(ClusterState),
    Opening(String),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Resolve,
    Watch,
    Load,
    Logs,
    Terminal,
    Stats,
    Toast,
    /// The page's clock: the age column, the forwards and the stats.
    Ticker,
}

/// The Exec tab of R07 replaces the hidden pod terminal session.
const EXEC_TAB: bool = true;

/// The Logs tab starts with the last lines, then follows.
pub const LOGS_TAIL: u32 = 500;
/// The Stats tab reads again every this many ticks.
pub const STATS_EVERY_TICKS: u32 = 3;
pub const TICK: Duration = Duration::from_secs(2);
const TOAST_FOR: Duration = Duration::from_secs(3);
const LOG_LIMIT: usize = 5000;

// ---------------------------------------------------------------------------------------------------------------------------------
// Reducer
// ---------------------------------------------------------------------------------------------------------------------------------

pub fn reducer() -> impl Reducer<State = KubeState, Action = KubeAction> {
    Reduce::new(logic).presents_alert(
        |s: &mut KubeState| &mut s.alert,
        case_path!(KubeAction::Alert),
    )
}

fn show_toast(state: &mut KubeState, text: impl Into<String>) -> Effect<KubeAction> {
    state.toast = Some(text.into());
    Effect::run_with("toast timeout", |deps, send| async move {
        deps.clock.sleep(TOAST_FOR).await;
        send.send(KubeAction::DismissToast);
    })
    .cancellable(CancelID::Toast, true)
}

/// Resolves the picked target to its cluster.
/// The window's target as it changes. A write of the value it already has (the shell picks the same target again as its lists come
/// in) is no change: the page keeps its selection and its lists, with no loading screen.
fn watch_target(target: &Shared<Option<TargetId>>) -> Effect<KubeAction> {
    let changes = target.changes();
    let mut last = target.get();
    Effect::run_with("target changed", move |_deps, send| async move {
        while let Ok(now) = changes.recv().await {
            if now != last {
                last = now.clone();
                send.send(KubeAction::TargetChanged(now));
            }
        }
    })
}

fn resolve(state: &mut KubeState) -> Effect<KubeAction> {
    state.cluster = ClusterState::Unknown;
    state.load = Load::Idle;
    let target = state.target.get();
    let Some(id) = target.clone() else {
        return Effect::cancel(CancelID::Resolve);
    };
    Effect::run_with("resolve cluster", move |deps, send| async move {
        let result = deps.clients.connections.list().await.map(|list| {
            match list.iter().find(|c| c.connection.id() == id) {
                Some(status) => match &status.connection.kind {
                    TargetKind::Colima { profile } => Resolution::Cluster(Cluster {
                        target: TargetId::kube(DEFAULT_KUBECONFIG, &colima_kube_context(profile)),
                        name: profile.clone(),
                        machine: Some(id.clone()),
                    }),
                    TargetKind::Kube { .. } => Resolution::Cluster(Cluster {
                        target: id.clone(),
                        name: status.connection.name.clone(),
                        machine: None,
                    }),
                    TargetKind::Docker { .. } => Resolution::NoCluster {
                        target_name: status.connection.name.clone(),
                    },
                },
                None => Resolution::NoCluster {
                    target_name: id.to_string(),
                },
            }
        });
        send.send(KubeAction::Resolved {
            target: Some(id),
            result,
        });
    })
    .cancellable(CancelID::Resolve, true)
}

fn start_load(state: &mut KubeState, quiet: bool) -> Effect<KubeAction> {
    if state.section.is_more() {
        return crate::kube_more::load_resources(state, quiet);
    }
    let Some(cluster) = state.cluster().cloned() else {
        return Effect::none();
    };
    if !quiet {
        state.load = Load::Loading;
    }
    let id = cluster.target.clone();
    Effect::run_with("read the cluster", move |deps, send| async move {
        let k = &deps.clients.kube;
        let result = async {
            let namespaces = k.namespaces(&id).await?;
            let pods = k.pods(&id, None).await?;
            let services = k.services(&id, None).await?;
            let forwards = k
                .port_forwards()
                .await?
                .into_iter()
                .filter(|f| f.target == id)
                .collect();
            Ok(Snapshot {
                namespaces,
                pods,
                services,
                forwards,
                now: Timestamp::from(deps.date.now()),
            })
        }
        .await;
        send.send(KubeAction::Loaded {
            cluster: id,
            result,
        });
    })
    .cancellable(CancelID::Load, true)
}

fn stop_logs(state: &mut KubeState) -> Effect<KubeAction> {
    state.more.leave_pod();
    state.logs = None;
    state.previous_logs = false;
    state.pod_tab = PodTab::Info;
    state.terminal = None;
    state.pod_stats = None;
    state.stats_ticks = 0;
    Effect::merge([
        Effect::cancel(CancelID::Logs),
        Effect::cancel(CancelID::Stats),
        Effect::cancel(CancelID::Terminal),
        crate::kube_more::cancel_pod(),
    ])
}

fn start_logs(state: &mut KubeState, cluster: &Cluster, pod: &Pod) -> Effect<KubeAction> {
    state.pod_tab = PodTab::Logs;
    state.logs = Some(Logs {
        pod_id: pod.id(),
        lines: vec![],
        error: None,
        ended: false,
    });
    let (target, ns, name, id, previous) = (
        cluster.target.clone(),
        pod.namespace.clone(),
        pod.name.clone(),
        pod.id(),
        state.previous_logs,
    );
    let container = state.more.log_container.clone();
    Effect::run_with("pod logs", move |deps, send| async move {
        match deps
            .clients
            .logs
            .pod(
                &target,
                &ns,
                &name,
                container.as_deref(),
                Some(LOGS_TAIL),
                previous,
            )
            .await
        {
            Ok(rx) => {
                while let Ok(item) = rx.recv().await {
                    match item {
                        Ok(line) => send.send(KubeAction::LogLine(line)),
                        Err(e) => {
                            send.send(KubeAction::LogsFailed(id.clone(), e));
                            return;
                        }
                    }
                }
                send.send(KubeAction::LogsEnded(id));
            }
            Err(e) => send.send(KubeAction::LogsFailed(id, e)),
        }
    })
    .cancellable(CancelID::Logs, true)
}

fn read_stats(state: &KubeState) -> Effect<KubeAction> {
    let (Some(pod), Some(cluster)) = (state.pod_detail(), state.cluster()) else {
        return Effect::none();
    };
    let (target, id) = (cluster.target.clone(), pod.id());
    Effect::run_with("pod stats", move |deps, send| async move {
        let result = deps
            .clients
            .kube
            .top(&target, &pod.namespace, &pod.name)
            .await;
        send.send(KubeAction::StatsLoaded { pod_id: id, result });
    })
    .cancellable(CancelID::Stats, true)
}

fn start_terminal(state: &mut KubeState, cluster: &Cluster, pod: &Pod) -> Effect<KubeAction> {
    state.pod_tab = PodTab::Terminal;
    state.terminal = Some(Terminal {
        pod_id: pod.id(),
        lines: vec![],
        error: None,
    });
    // R07: the tab runs one command at a time and opens a shell in the system terminal (kube_more); no session runs behind it.
    if pod.phase != "Running" || state.more.exec.is_some() || EXEC_TAB {
        return Effect::none();
    }
    let (target, ns, name, id) = (
        cluster.target.clone(),
        pod.namespace.clone(),
        pod.name.clone(),
        pod.id(),
    );
    Effect::run_with("pod terminal", move |deps, send| async move {
        match deps
            .clients
            .exec
            .pod(
                &target,
                &ns,
                &name,
                None,
                desk_model::TerminalSize {
                    columns: 100,
                    rows: 30,
                },
            )
            .await
        {
            Ok(session) => {
                let rx = session.output();
                let mut line = String::new();
                while let Ok(bytes) = rx.recv().await {
                    for ch in String::from_utf8_lossy(&bytes).chars() {
                        match ch {
                            '\n' => send.send(KubeAction::TerminalLine {
                                pod_id: id.clone(),
                                text: std::mem::take(&mut line),
                            }),
                            '\r' => {}
                            c => line.push(c),
                        }
                    }
                    if !line.is_empty() {
                        send.send(KubeAction::TerminalLine {
                            pod_id: id.clone(),
                            text: format!("\u{0}{line}"),
                        });
                    }
                }
            }
            Err(error) => send.send(KubeAction::TerminalFailed { pod_id: id, error }),
        }
    })
    .cancellable(CancelID::Terminal, true)
}

pub fn url_of(local_port: u16, remote_port: u16) -> String {
    let secure = matches!(remote_port, 443 | 8443);
    format!(
        "{}://localhost:{local_port}",
        if secure { "https" } else { "http" }
    )
}

/// Takes the live forwards into the state; returns those that were listed and are gone (ended without Stop).
fn apply_forwards(state: &mut KubeState, live: Vec<PortForward>) -> Vec<PortForward> {
    let ended = state
        .forwards
        .iter()
        .filter(|old| !live.iter().any(|l| l.id == old.id))
        .cloned()
        .collect();
    state.forwards = live;
    ended
}

fn report_ended(ended: Vec<PortForward>) -> Effect<KubeAction> {
    if ended.is_empty() {
        return Effect::none();
    }
    Effect::merge(ended.into_iter().map(|forward| {
        Effect::send(KubeAction::ForwardEnded(
            forward,
            "kubectl stopped forwarding".into(),
        ))
    }))
}

fn start_forward(target: TargetId, service: KubeService, remote: u16) -> Effect<KubeAction> {
    Effect::run_with("port forward", move |deps, send| async move {
        match deps
            .clients
            .kube
            .port_forward(&target, &service.namespace, &service.name, remote, None)
            .await
        {
            Ok(forward) => {
                let url = url_of(forward.local_port, remote);
                // The browser first: the test that reads the host after the answer arrives finds the link already asked for.
                deps.host.open_url(url);
                send.send(KubeAction::Forwarded(Ok(forward)));
            }
            Err(e) => send.send(KubeAction::Forwarded(Err(e))),
        }
    })
}

/// The page's clock: a `Tick` every [`TICK`] on `deps.clock`, until the page goes (`OnDisappear`). It waits for ever, so a test or a picture
/// that waits for the effects to settle is not held by it.
fn ticker() -> Effect<KubeAction> {
    Effect::run_with("page clock", |deps, send| async move {
        loop {
            deps.clock.sleep(TICK).await;
            send.send(KubeAction::Tick);
        }
    })
    .background()
    .cancellable(CancelID::Ticker, true)
}

fn logic(state: &mut KubeState, action: KubeAction) -> Effect<KubeAction> {
    use KubeAction as A;
    match action {
        A::OnAppear => {
            crate::kube_more::take_focus(state);
            // Back on a page that was read before: show what it had and read again without the loading screen.
            if state.cluster().is_some() && !matches!(state.load, Load::Idle | Load::Loading) {
                return Effect::merge([ticker(), start_load(state, true)]);
            }
            let target = state.target.clone();
            Effect::merge([
                watch_target(&target).cancellable(CancelID::Watch, true),
                ticker(),
                resolve(state),
            ])
        }
        A::OnDisappear => {
            state.more.revealed = None;
            state.logs = None;
            state.pod_tab = PodTab::Info;
            state.terminal = None;
            state.pod_stats = None;
            state.toast = None;
            if state.load == Load::Loading {
                state.load = Load::Idle;
            }
            Effect::merge([
                Effect::cancel(CancelID::Watch),
                Effect::cancel(CancelID::Ticker),
                Effect::cancel(CancelID::Resolve),
                Effect::cancel(CancelID::Load),
                Effect::cancel(CancelID::Logs),
                Effect::cancel(CancelID::Terminal),
                Effect::cancel(CancelID::Stats),
                Effect::cancel(CancelID::Toast),
            ])
        }
        A::TargetChanged(target) => {
            // S19, S26: another cluster resets the filter, the selection and the lists.
            state.namespace = None;
            state.selected_pod = None;
            state.selected_service = None;
            state.alert.dismiss();
            state.pod_tab = PodTab::Info;
            state.logs = None;
            state.terminal = None;
            state.pod_stats = None;
            state.previous_logs = false;
            if !matches!(state.turn_on, Some(TurnOn::Running | TurnOn::Reading)) {
                state.turn_on = None;
            }
            state.pods.clear();
            state.services.clear();
            state.namespaces.clear();
            state.more = crate::kube_more::MoreState {
                workload_kind: state.more.workload_kind,
                revision: state.more.revision,
                ..Default::default()
            };
            let _ = target;
            Effect::merge([
                Effect::cancel(CancelID::Logs),
                Effect::cancel(CancelID::Terminal),
                Effect::cancel(CancelID::Stats),
                resolve(state),
            ])
        }
        A::Resolved { target, result } => {
            // An answer for the target that was left never shows (S21).
            if target != state.target.get() {
                return Effect::none();
            }
            match result {
                Ok(Resolution::Cluster(cluster)) => {
                    state.cluster = ClusterState::Ready(cluster);
                    start_load(state, false)
                }
                Ok(Resolution::NoCluster { target_name }) => {
                    state.cluster = ClusterState::NoCluster { target_name };
                    state.load = Load::Idle;
                    Effect::none()
                }
                Err(error) => {
                    state.cluster = ClusterState::Unknown;
                    state.load = Load::Failed(error);
                    Effect::none()
                }
            }
        }
        A::Reload => {
            if state.cluster().is_none() && !matches!(state.cluster, ClusterState::NoCluster { .. })
            {
                return resolve(state);
            }
            start_load(state, false)
        }
        A::ReloadQuietly => {
            if matches!(state.load, Load::Idle | Load::Loading) {
                return Effect::none();
            }
            start_load(state, true)
        }
        A::Loaded { cluster, result } => {
            if state.cluster().map(|c| &c.target) != Some(&cluster) {
                return Effect::none();
            }
            match result {
                Ok(snapshot) => {
                    state.machine_stopping = false;
                    let ended = apply_forwards(state, snapshot.forwards.clone());
                    state.load = Load::Loaded;
                    state.now = snapshot.now;
                    // The namespace kept for this cluster (S50); one that is gone falls back to All namespaces.
                    let remembered = state
                        .namespace_memory
                        .with(|m| m.get(cluster.as_str()).cloned());
                    let wanted = state.namespace.clone().or(remembered);
                    state.namespace = wanted.filter(|ns| snapshot.namespaces.contains(ns));
                    state.namespaces = snapshot.namespaces;
                    state.pods = snapshot.pods;
                    state.services = snapshot.services;
                    if let Some(id) = state.selected_pod.clone() {
                        if !state.pods.iter().any(|p| p.id() == id) {
                            state.selected_pod = None;
                            let _ = stop_logs(state);
                        }
                    }
                    if let Some(id) = state.selected_service.clone() {
                        if !state.services.iter().any(|s| s.id() == id) {
                            state.selected_service = None;
                        }
                    }
                    let mut effects = vec![report_ended(ended)];
                    if state.turn_on == Some(TurnOn::Reading) {
                        state.turn_on = None;
                        let name = state.cluster().map(|c| c.name.clone()).unwrap_or_default();
                        effects.push(show_toast(state, format!("Kubernetes is on for {name}")));
                    }
                    Effect::merge(effects)
                }
                Err(error) => {
                    if error.code == ErrorCode::KubernetesOff
                        && matches!(state.turn_on, Some(TurnOn::Running))
                    {
                        // A read while the machine restarts still says off: the progress stays.
                        return Effect::none();
                    }
                    if error.code == ErrorCode::KubernetesOff
                        && state.turn_on == Some(TurnOn::Reading)
                    {
                        let name = state.cluster().map(|c| c.name.clone()).unwrap_or_default();
                        state.turn_on = Some(TurnOn::Failed(format!(
                            "{name} restarted, but Kubernetes did not answer"
                        )));
                    } else if state.turn_on == Some(TurnOn::Reading) {
                        state.turn_on = None;
                    }
                    state.load = if error.code == ErrorCode::KubernetesOff {
                        Load::Off
                    } else {
                        Load::Failed(error.clone())
                    };
                    state.pods.clear();
                    state.services.clear();
                    if error.code == ErrorCode::MachineNotRunning {
                        let Some(machine) = state.cluster().and_then(|c| c.machine.clone()) else {
                            return Effect::none();
                        };
                        return Effect::run_with("machine status", move |deps, send| async move {
                            let status = deps
                                .clients
                                .machines
                                .details(&machine)
                                .await
                                .ok()
                                .map(|m| m.status);
                            send.send(A::MachineStatusChecked(status));
                        });
                    }
                    state.machine_stopping = false;
                    Effect::none()
                }
            }
        }
        A::MachineStatusChecked(status) => {
            state.machine_stopping = matches!(&state.load, Load::Failed(e) if e.code == ErrorCode::MachineNotRunning)
                && status == Some(MachineStatus::Stopping);
            Effect::none()
        }
        A::StartMachineTapped => {
            let Some(machine) = state.cluster().and_then(|c| c.machine.clone()) else {
                return Effect::none();
            };
            state.load = Load::Loading;
            Effect::run_with("start machine", move |deps, send| async move {
                send.send(A::MachineStarted(
                    deps.clients.machines.start(&machine).await,
                ));
            })
        }
        A::MachineStarted(Ok(())) => start_load(state, false),
        A::MachineStarted(Err(error)) => {
            let words = plain_failure("Couldn't start the machine", &error);
            state.load = Load::Failed(DeskError::new(ErrorCode::MachineNotRunning, error.message));
            show_toast(state, words)
        }
        A::SelectSection(section) => {
            state.section = section;
            if section == Section::Pods {
                Effect::none()
            } else {
                stop_logs(state)
            }
        }
        A::SetNamespace(namespace) => {
            if let Some(cluster) = state.cluster().map(|c| c.target.to_string()) {
                state.namespace_memory.update(|m| match &namespace {
                    Some(ns) => {
                        m.insert(cluster, ns.clone());
                    }
                    None => {
                        m.remove(&cluster);
                    }
                });
            }
            state.namespace = namespace;
            let mut effects = vec![];
            if let Some(id) = state.selected_pod.clone() {
                if !state.visible_pods().iter().any(|p| p.id() == id) {
                    state.selected_pod = None;
                    effects.push(stop_logs(state));
                }
            }
            if let Some(id) = state.selected_service.clone() {
                if !state.visible_services().iter().any(|s| s.id() == id) {
                    state.selected_service = None;
                }
            }
            Effect::merge(effects)
        }
        A::InactiveFoldToggled => {
            state.inactive_open = !state.inactive_shown();
            if !state.inactive_open {
                if let Some(pod) = state.pod_detail() {
                    if is_finished(&pod) {
                        return Effect::send(A::SelectPod(None));
                    }
                }
            }
            Effect::none()
        }
        A::SelectPod(id) => {
            state.selected_pod = if id == state.selected_pod { None } else { id };
            state.previous_logs = false;
            stop_logs(state)
        }
        A::SelectService(id) => {
            state.selected_service = if id == state.selected_service {
                None
            } else {
                id
            };
            Effect::none()
        }
        A::SetPodTab(tab) => {
            let (Some(pod), Some(cluster)) = (state.pod_detail(), state.cluster().cloned()) else {
                return Effect::none();
            };
            if tab == state.pod_tab {
                return Effect::none();
            }
            let old = state.pod_tab;
            let mut leaving = vec![];
            if old == PodTab::Logs {
                state.logs = None;
                state.previous_logs = false;
                leaving.push(Effect::cancel(CancelID::Logs));
            }
            if old == PodTab::Stats {
                state.pod_stats = None;
                leaving.push(Effect::cancel(CancelID::Stats));
            }
            if old == PodTab::Terminal {
                state.terminal = None;
                leaving.push(Effect::cancel(CancelID::Terminal));
            }
            state.pod_tab = tab;
            match tab {
                PodTab::Info | PodTab::Events => {}
                PodTab::Yaml => leaving.push(Effect::send(A::More(
                    crate::kube_more::MoreAction::LoadYaml,
                ))),
                PodTab::Logs => leaving.push(start_logs(state, &cluster, &pod)),
                PodTab::Terminal => leaving.push(start_terminal(state, &cluster, &pod)),
                PodTab::Stats => {
                    state.pod_stats = Some(PodStats::Loading);
                    state.stats_ticks = 0;
                    leaving.push(read_stats(state));
                }
            }
            Effect::merge(leaving)
        }
        A::RetryLogs => {
            let (Some(pod), Some(cluster)) = (state.pod_detail(), state.cluster().cloned()) else {
                return Effect::none();
            };
            if state.pod_tab != PodTab::Logs {
                return Effect::none();
            }
            start_logs(state, &cluster, &pod)
        }
        A::SetPreviousLogs(on) => {
            let (Some(pod), Some(cluster)) = (state.pod_detail(), state.cluster().cloned()) else {
                return Effect::none();
            };
            if on == state.previous_logs {
                return Effect::none();
            }
            state.previous_logs = on;
            start_logs(state, &cluster, &pod)
        }
        A::LogLine(line) => {
            if let Some(logs) = &mut state.logs {
                logs.lines.push(line);
                if logs.lines.len() > LOG_LIMIT {
                    let extra = logs.lines.len() - LOG_LIMIT;
                    logs.lines.drain(..extra);
                }
            }
            Effect::none()
        }
        A::LogsEnded(id) => {
            if let Some(logs) = state.logs.as_mut().filter(|l| l.pod_id == id) {
                logs.ended = true;
            }
            Effect::none()
        }
        A::LogsFailed(id, error) => {
            if let Some(logs) = state.logs.as_mut().filter(|l| l.pod_id == id) {
                logs.error = Some(error.message);
                logs.ended = true;
            }
            Effect::none()
        }
        A::TerminalLine { pod_id, text } => {
            if let Some(t) = state.terminal.as_mut().filter(|t| t.pod_id == pod_id) {
                // A line that starts with NUL is the prompt still being typed: it replaces the last partial line.
                if let Some(partial) = text.strip_prefix('\u{0}') {
                    match t.lines.last_mut() {
                        Some(last) if last.starts_with('\u{0}') => *last = text.clone(),
                        _ => t.lines.push(format!("\u{0}{partial}")),
                    }
                } else {
                    if t.lines.last().is_some_and(|l| l.starts_with('\u{0}')) {
                        t.lines.pop();
                    }
                    t.lines.push(text);
                }
                if t.lines.len() > LOG_LIMIT {
                    t.lines.remove(0);
                }
            }
            Effect::none()
        }
        A::TerminalFailed { pod_id, error } => {
            if let Some(t) = state.terminal.as_mut().filter(|t| t.pod_id == pod_id) {
                t.error = Some(error.message);
            }
            Effect::none()
        }
        A::TerminalInput(_) => Effect::none(),
        A::Tick => {
            if state.load != Load::Loaded {
                return Effect::none();
            }
            let now = Effect::run_with("date", |deps, send| async move {
                send.send(A::Now(Timestamp::from(deps.date.now())));
            });
            let Some(cluster) = state.cluster().map(|c| c.target.clone()) else {
                return Effect::none();
            };
            let forwards = Effect::run_with("check forwards", move |deps, send| async move {
                if let Ok(live) = deps.clients.kube.port_forwards().await {
                    send.send(A::ForwardsChecked(
                        live.into_iter().filter(|f| f.target == cluster).collect(),
                    ));
                }
            });
            if state.pod_tab != PodTab::Stats {
                return Effect::merge([now, forwards]);
            }
            state.stats_ticks += 1;
            if !state.stats_ticks.is_multiple_of(STATS_EVERY_TICKS) {
                return Effect::merge([now, forwards]);
            }
            Effect::merge([now, forwards, read_stats(state)])
        }
        A::Now(now) => {
            state.now = now;
            Effect::none()
        }
        A::Stage(stage) => {
            match stage {
                Stage::Pods(pods) => state.pods = pods,
                Stage::Services(services) => state.services = services,
                Stage::PodStats(stats) => state.pod_stats = Some(stats),
                Stage::Toast(text) => state.toast = Some(text),
                Stage::TurnOn(t) => state.turn_on = Some(t),
                Stage::Load(l) => state.load = l,
                Stage::Cluster(c) => state.cluster = c,
                Stage::Opening(id) => state.opening = Some(id),
            }
            Effect::none()
        }
        A::ForwardsChecked(live) => report_ended(apply_forwards(state, live)),
        A::ForwardEnded(forward, reason) => show_toast(
            state,
            format!(
                "Forwarding localhost:{} to {}:{} ended: {reason}",
                forward.local_port, forward.service, forward.remote_port
            ),
        ),
        A::OpenMachinesTapped => {
            let machine = state.cluster().and_then(|c| c.machine.clone());
            Effect::fire_and_forget("open machines", move |deps| async move {
                let mut request = NavigationRequest::page(Page::Machines);
                request.target = machine;
                deps.navigator.open(request);
            })
        }
        A::SwitchToClusterTapped => {
            Effect::fire_and_forget("open connections", |deps| async move {
                deps.navigator
                    .open(NavigationRequest::page(Page::Connections));
            })
        }
        A::EnableTapped => {
            let Some(cluster) = state.cluster().cloned() else {
                return Effect::none();
            };
            let Some(machine) = cluster.machine.clone() else {
                return Effect::none();
            };
            Effect::fire_and_forget("machine settings", move |deps| async move {
                deps.navigator.open(
                    NavigationRequest::page(Page::Machines)
                        .with_selection(format!("edit/{}?kubernetes=on", cluster.name))
                        .with_target(machine),
                );
            })
        }
        A::StopForward(id) => {
            if !state.forwards.iter().any(|f| f.id == id) {
                return Effect::none();
            }
            Effect::run_with("stop forward", move |deps, send| async move {
                let result = deps.clients.kube.stop_port_forward(&id).await;
                send.send(A::ForwardStopped(id, result));
            })
        }
        A::ForwardStopped(id, Ok(())) => {
            state.forwards.retain(|f| f.id != id);
            show_toast(state, "Stopped forwarding")
        }
        A::ForwardStopped(_, Err(error)) => {
            let words = plain_failure("Couldn't stop forwarding", &error);
            show_toast(state, words)
        }
        A::DeleteTapped => {
            let (Some(pod), Some(cluster)) = (state.pod_detail(), state.cluster()) else {
                return Effect::none();
            };
            // The question names the pod and the cluster (S08, S46).
            let alert = AlertState::new(format!("Delete pod {}?", pod.name))
                .message(format!(
                    "The pod is removed from {}. Its controller may start a new one.",
                    cluster.name
                ))
                .button("Cancel", ButtonRole::Cancel, None)
                .button(
                    "Delete",
                    ButtonRole::Destructive,
                    Some(AlertAction::ConfirmDelete(pod.id())),
                );
            state.alert.present(alert);
            Effect::none()
        }
        A::Alert(PresentationAction::Presented(AlertAction::ConfirmDelete(id))) => {
            let (Some(pod), Some(cluster)) = (
                state.pods.iter().find(|p| p.id() == id).cloned(),
                state.cluster().cloned(),
            ) else {
                return Effect::none();
            };
            Effect::run_with("delete pod", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .delete(
                        &cluster.target,
                        KubeObjectKind::Pod,
                        &pod.namespace,
                        &pod.name,
                    )
                    .await
                    .map(|_| pod.name.clone());
                send.send(A::Deleted(pod.id(), result));
            })
        }
        A::Alert(PresentationAction::Presented(AlertAction::ConfirmTurn)) => {
            let Some(machine) = state.cluster().and_then(|c| c.machine.clone()) else {
                return Effect::none();
            };
            state.turn_on = Some(TurnOn::Running);
            let on = !state.turning_off;
            Effect::run_with("turn kubernetes on or off", move |deps, send| async move {
                let m = &deps.clients.machines;
                let result = async {
                    let mut config = m.config(&machine).await?;
                    config.kubernetes = on;
                    if !on {
                        config.kubernetes_version = None;
                    }
                    m.edit(config).await
                }
                .await;
                send.send(A::TurnFinished(result.err()));
            })
        }
        A::Alert(PresentationAction::Presented(AlertAction::ConfirmRestart(id))) => {
            let (Some(pod), Some(cluster)) = (
                state.pods.iter().find(|p| p.id() == id).cloned(),
                state.cluster().cloned(),
            ) else {
                return Effect::none();
            };
            Effect::run_with("restart pod", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .delete(
                        &cluster.target,
                        KubeObjectKind::Pod,
                        &pod.namespace,
                        &pod.name,
                    )
                    .await
                    .map(|_| pod.name.clone());
                send.send(A::More(crate::kube_more::MoreAction::PodRestarted(
                    pod.id(),
                    result,
                )));
            })
        }
        A::Alert(PresentationAction::Presented(AlertAction::ConfirmRollout(id))) => {
            let (Some(w), Some(cluster)) = (
                state
                    .more
                    .resources
                    .as_ref()
                    .and_then(|r| r.workloads.iter().find(|w| w.id() == id).cloned()),
                state.cluster().cloned(),
            ) else {
                return Effect::none();
            };
            Effect::run_with("rollout restart", move |deps, send| async move {
                let result = deps
                    .clients
                    .kube
                    .rollout_restart(&cluster.target, w.kind, &w.namespace, &w.name)
                    .await;
                send.send(A::More(crate::kube_more::MoreAction::RolledOut {
                    name: w.name.clone(),
                    result,
                }));
            })
        }
        A::Alert(PresentationAction::Dismiss) => {
            // Cancel changes nothing.
            if state.turn_on.is_none() {
                state.turning_off = false;
            }
            Effect::none()
        }
        A::Deleted(id, Ok(name)) => {
            state.pods.retain(|p| p.id() != id);
            let mut effects = vec![];
            if state.selected_pod.as_deref() == Some(id.as_str()) {
                state.selected_pod = None;
                effects.push(stop_logs(state));
            }
            effects.push(show_toast(state, format!("Deleted pod {name}")));
            // Read the cluster again: a controller replaces its pod at once (S09).
            effects.push(Effect::send(A::ReloadQuietly));
            Effect::merge(effects)
        }
        A::Deleted(_, Err(error)) => {
            let words = plain_failure("Couldn't delete the pod", &error);
            show_toast(state, words)
        }
        A::OpenService { id, port } => {
            let Some(cluster) = state.cluster().cloned() else {
                return show_toast(state, "Could not open the service: no cluster is selected. Choose one in the target menu");
            };
            let Some(service) = state.services.iter().find(|s| s.id() == id).cloned() else {
                return show_toast(state, format!("Could not open the service: {id} is no longer listed. Press Refresh and try again"));
            };
            if let Some(reason) = cannot_open(&service) {
                return show_toast(state, reason);
            }
            let Some(remote) = port.or_else(|| {
                service
                    .ports
                    .iter()
                    .find(|p| p.proto == "TCP")
                    .map(|p| p.port)
            }) else {
                return show_toast(state, format!("{} has no TCP port to open", service.name));
            };
            state.open_failure = None;
            state.opening = Some(service.id());
            let existing = state
                .forwards
                .iter()
                .find(|f| {
                    f.target == cluster.target
                        && f.namespace == service.namespace
                        && f.service == service.name
                        && f.remote_port == remote
                })
                .cloned();
            let target = cluster.target.clone();
            match existing {
                Some(existing) => Effect::run_with("open forward", move |deps, send| async move {
                    // The forward may have died since the last read: ask before opening a dead port (S14, S28).
                    let live = deps.clients.kube.port_forwards().await.unwrap_or_default();
                    if live.iter().any(|f| f.id == existing.id) {
                        deps.host.open_url(url_of(existing.local_port, remote));
                        return;
                    }
                    send.send(A::ForwardsChecked(
                        live.into_iter().filter(|f| f.target == target).collect(),
                    ));
                    match deps
                        .clients
                        .kube
                        .port_forward(&target, &service.namespace, &service.name, remote, None)
                        .await
                    {
                        Ok(forward) => {
                            let url = url_of(forward.local_port, remote);
                            deps.host.open_url(url);
                            send.send(A::Forwarded(Ok(forward)));
                        }
                        Err(e) => send.send(A::Forwarded(Err(e))),
                    }
                }),
                None => start_forward(target, service, remote),
            }
        }
        A::Forwarded(Ok(forward)) => {
            let text = format!(
                "Forwarding localhost:{} to {}:{}",
                forward.local_port, forward.service, forward.remote_port
            );
            state.forwards.push(forward);
            show_toast(state, text)
        }
        A::Forwarded(Err(error)) => {
            // Plain words in the toast; kubectl's own text only under Details in the service's detail (S44).
            let service = state
                .opening
                .clone()
                .or(state.selected_service.clone())
                .and_then(|id| state.services.iter().find(|s| s.id() == id).cloned());
            let name = service
                .as_ref()
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "the service".into());
            let words = forward_failure(&name, &error);
            if let Some(service) = service {
                state.open_failure = Some(OpenFailure {
                    service_id: service.id(),
                    words: words.clone(),
                    details: error.message,
                });
            }
            show_toast(state, words)
        }
        A::SetPodSort(sort) => {
            state.pod_sort = sort;
            state.more.column = None;
            Effect::none()
        }
        A::SetPodFilter(filter) => {
            state.pod_filter = filter;
            if let Some(id) = state.selected_pod.clone() {
                if !state.visible_pods().iter().any(|p| p.id() == id) {
                    state.selected_pod = None;
                    return stop_logs(state);
                }
            }
            Effect::none()
        }
        A::StatsLoaded { pod_id, result } => {
            if state.selected_pod.as_deref() != Some(pod_id.as_str())
                || state.pod_tab != PodTab::Stats
            {
                return Effect::none();
            }
            state.pod_stats = Some(match result {
                Ok(PodMetrics::Usage {
                    cpu_millicores,
                    memory_bytes,
                }) => PodStats::Usage {
                    cpu_millicores,
                    memory_bytes,
                },
                Ok(PodMetrics::NoMetricsServer) => PodStats::NoMetricsServer,
                Ok(PodMetrics::NotYet) => PodStats::NotYet,
                Err(e) => PodStats::Failed(e.message),
            });
            Effect::none()
        }
        A::TurnOnTapped | A::TurnOffTapped => {
            let off = action == A::TurnOffTapped;
            let Some(cluster) = state.cluster().cloned() else {
                return Effect::none();
            };
            if !cluster.is_colima()
                || matches!(state.turn_on, Some(TurnOn::Running | TurnOn::Reading))
            {
                return Effect::none();
            }
            state.turning_off = off;
            let (title, message, confirm) = words::notice(&cluster.name, !off);
            state.alert.present(
                AlertState::new(title)
                    .message(message)
                    .button("Cancel", ButtonRole::Cancel, None)
                    .button(confirm, ButtonRole::Default, Some(AlertAction::ConfirmTurn)),
            );
            Effect::none()
        }
        A::TurnFinished(error) => {
            let name = state.cluster().map(|c| c.name.clone()).unwrap_or_default();
            if state.turning_off {
                state.turn_on = None;
                state.turning_off = false;
                if let Some(error) = error {
                    let words =
                        plain_failure(&format!("Couldn't turn off Kubernetes for {name}"), &error);
                    return show_toast(state, words);
                }
                state.pods.clear();
                state.services.clear();
                state.selected_pod = None;
                state.selected_service = None;
                state.load = Load::Off;
                return show_toast(state, format!("Kubernetes is off for {name}"));
            }
            if let Some(error) = error {
                state.turn_on = Some(TurnOn::Failed(error.message));
                return Effect::none();
            }
            // The machine runs with Kubernetes on: read the cluster; the progress stays until it answers.
            state.turn_on = Some(TurnOn::Reading);
            start_load(state, true)
        }
        A::DismissToast => {
            state.toast = None;
            Effect::none()
        }
        A::MenuCommand(id) => match id.as_str() {
            "kubernetes-refresh" => start_load(state, false),
            "kubernetes-pods" => Effect::send(A::SelectSection(Section::Pods)),
            "kubernetes-services" => Effect::send(A::SelectSection(Section::Services)),
            "kubernetes-logs" if state.section == Section::Pods && state.pod_detail().is_some() => {
                Effect::send(A::SetPodTab(PodTab::Logs))
            }
            "kubernetes-delete"
                if state.section == Section::Pods && state.pod_detail().is_some() =>
            {
                Effect::send(A::DeleteTapped)
            }
            "kubernetes-terminal"
                if state.section == Section::Pods && state.pod_detail().is_some() =>
            {
                Effect::send(A::SetPodTab(PodTab::Terminal))
            }
            _ => Effect::none(),
        },
        A::CopyTapped(text) => Effect::copy(text),
        A::More(action) => crate::kube_more::reduce(state, action),
        A::ShowToast(text) => show_toast(state, text),
    }
}
