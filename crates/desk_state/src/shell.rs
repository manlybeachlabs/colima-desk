// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window shell's state: the page on show, the sidebar, the window's connection and its machine picker, and the toast. Spec:
//! `docs/spec-connections-ia.md` (the connection model, ia-S01 to S25), `docs/spec-shell.md` and `docs/spec-targets.md`. Cases:
//! `docs/test-cases-connections-ia.md`, `docs/test-cases-shell.md` and `docs/test-cases-targets.md`.
//!
//! Two levels (round R06). A *connection* is what a window shows, set when it opens and never changed by the window ([`ConnId`],
//! [`ShellState::conn`]): Colima on this computer (every Colima machine), one local engine (Docker Desktop, OrbStack, Podman), an SSH or
//! TLS host, or a cluster. The *target* is what the pages read (`ShellState::target`): on Colima the machine the machine picker chose; on
//! any other connection the connection itself.
//!
//! The chosen target lives here and nowhere else: every page reads `ShellState::target`, and the view builds a page again when it
//! changes (`PageEnv::target`). The sidebar shows the rows that fit the connection ([`ShellState::page_fits`]); a page opened by a key
//! that the target cannot show opens with a full-page notice that says why ([`PageNotice`]). The target does not change when a page is
//! opened, and neither does the page when the machine changes (shell-S78).

use crate::deps::NavigationRequest;
use crate::{case_path, Effect, PresentationAction, Presents, Reduce, Reducer, ReducerExt, Shared};
use desk_model::{
    Capabilities, ConnectionStatus, DeskError, ErrorCode, SshDestination, TargetId, TargetKind,
};
use std::time::{Duration, SystemTime};

/// A page of the app, by the id the sidebar, `--page` and the test driver use. `desk_ui::PageId` has the same ids (a test there proves it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellPage {
    /// The summary of the connection, the first row of every window and the page it opens on (ia-S45).
    Overview,
    Containers,
    Volumes,
    Images,
    Networks,
    Pods,
    Services,
    // R07 (docs/spec-kube-remote.md): the other kinds of a cluster, in the Kubernetes group after Pods and Services.
    Workloads,
    Ingresses,
    ConfigMaps,
    Secrets,
    Nodes,
    Events,
    Machines,
    Connections,
    Monitor,
    Commands,
    Settings,
    About,
    FirstRun,
}

impl ShellPage {
    /// In the order of the shortcuts, the Swift app's (Commands.swift: 1 to 9 in sidebar order): Ctrl+1 to Ctrl+9 take the first nine,
    /// Connections, which Swift has not, the next free key, Ctrl+0 ([`ShellPage::for_digit`]).
    pub const NUMBERED: [ShellPage; 10] = [
        ShellPage::Containers,
        ShellPage::Volumes,
        ShellPage::Images,
        ShellPage::Networks,
        ShellPage::Pods,
        ShellPage::Services,
        ShellPage::Machines,
        ShellPage::Monitor,
        ShellPage::Commands,
        ShellPage::Connections,
    ];

    /// The pages of R07 after Pods and Services (no digit key of their own).
    pub const KUBE_MORE: [ShellPage; 6] = [
        ShellPage::Workloads,
        ShellPage::Ingresses,
        ShellPage::ConfigMaps,
        ShellPage::Secrets,
        ShellPage::Nodes,
        ShellPage::Events,
    ];

    /// A page of the Kubernetes group (Pods, Services and the kinds of R07).
    pub fn is_kube(self) -> bool {
        matches!(self, ShellPage::Pods | ShellPage::Services) || Self::KUBE_MORE.contains(&self)
    }

    pub fn id(self) -> &'static str {
        match self {
            ShellPage::Overview => "overview",
            ShellPage::Containers => "containers",
            ShellPage::Volumes => "volumes",
            ShellPage::Images => "images",
            ShellPage::Networks => "networks",
            ShellPage::Pods => "pods",
            ShellPage::Services => "services",
            ShellPage::Workloads => "workloads",
            ShellPage::Ingresses => "ingresses",
            ShellPage::ConfigMaps => "configmaps",
            ShellPage::Secrets => "secrets",
            ShellPage::Nodes => "nodes",
            ShellPage::Events => "events",
            ShellPage::Machines => "machines",
            ShellPage::Connections => "connections",
            ShellPage::Monitor => "monitor",
            ShellPage::Commands => "commands",
            ShellPage::Settings => "settings",
            ShellPage::About => "about",
            ShellPage::FirstRun => "first_run",
        }
    }

    /// The title the sidebar shows (`desk_ui::PageId::title`: a test there proves it is the same).
    pub fn title(self) -> &'static str {
        match self {
            ShellPage::Overview => "Overview",
            ShellPage::Containers => "Containers",
            ShellPage::Volumes => "Volumes",
            ShellPage::Images => "Images",
            ShellPage::Networks => "Networks",
            ShellPage::Pods => "Pods",
            ShellPage::Services => "Services",
            ShellPage::Workloads => "Workloads",
            ShellPage::Ingresses => "Ingresses",
            ShellPage::ConfigMaps => "ConfigMaps",
            ShellPage::Secrets => "Secrets",
            ShellPage::Nodes => "Nodes",
            ShellPage::Events => "Events",
            ShellPage::Machines => "Machines",
            ShellPage::Connections => "Connections",
            ShellPage::Monitor => "Activity Monitor",
            ShellPage::Commands => "Commands",
            ShellPage::Settings => "Settings",
            ShellPage::About => "About",
            ShellPage::FirstRun => "First run",
        }
    }

    pub fn from_id(id: &str) -> Option<ShellPage> {
        Self::NUMBERED
            .into_iter()
            .chain([
                ShellPage::Settings,
                ShellPage::About,
                ShellPage::FirstRun,
                ShellPage::Overview,
            ])
            .chain(ShellPage::KUBE_MORE)
            .find(|p| p.id() == id)
    }

    /// The page a digit key shows: `1` to `9`, then `0` for the tenth.
    pub fn for_digit(digit: u8) -> Option<ShellPage> {
        match digit {
            1..=9 => Self::NUMBERED.get(digit as usize - 1).copied(),
            0 => Self::NUMBERED.get(9).copied(),
            _ => None,
        }
    }

    /// Whether the target can show this page (`false`: the page opens with a [`PageNotice`] in place of its body).
    pub fn available(self, caps: &Capabilities) -> bool {
        match self {
            ShellPage::Containers => caps.containers,
            ShellPage::Images => caps.images,
            ShellPage::Volumes => caps.volumes,
            ShellPage::Networks => caps.networks,
            p if p.is_kube() => caps.kubernetes,
            ShellPage::Machines | ShellPage::Commands => caps.machine_lifecycle,
            ShellPage::Monitor => caps.stats,
            ShellPage::Overview
            | ShellPage::Connections
            | ShellPage::Settings
            | ShellPage::About
            | ShellPage::FirstRun => true,
            _ => caps.kubernetes,
        }
    }

    /// The page a target opens on when the person picks it in the sidebar: Pods for a cluster, else Containers.
    pub fn home_of(kind: &TargetKind) -> ShellPage {
        match kind {
            TargetKind::Kube { .. } => ShellPage::Pods,
            _ => ShellPage::Containers,
        }
    }
}

/// Where the list of targets is.
#[derive(Debug, Clone, PartialEq)]
pub enum TargetsLoad {
    Loading,
    Loaded,
    Failed(DeskError),
}

/// Why no target is chosen, as the pages say it (`ShellState::no_target`). The shell knows (it read the list of targets); the page
/// that draws the matching screen must not guess from an empty `PageEnv::target`.
#[derive(Debug, Clone, PartialEq)]
pub enum NoTarget {
    /// The list of targets is still being read.
    Loading,
    /// Reading the machines failed (Colima answered with an error): "Could not read the machines".
    MachinesFailed(DeskError),
    /// The list is read and empty: "No Colima machine yet".
    NoMachine,
    /// Colima is not installed and there is no other engine: "Colima is not installed".
    NoColima,
}

impl NoTarget {
    /// The name of the page screen that says it (`containers.screens`, `engine-off.*`): `loading`, `machines-error`, `no-machine`
    /// or `no-colima`.
    pub fn screen(&self) -> &'static str {
        match self {
            NoTarget::Loading => "loading",
            NoTarget::MachinesFailed(_) => "machines-error",
            NoTarget::NoMachine => "no-machine",
            NoTarget::NoColima => "no-colima",
        }
    }

    /// The error a page shows for it: `None` while loading.
    pub fn error(&self) -> Option<DeskError> {
        match self {
            NoTarget::Loading => None,
            NoTarget::MachinesFailed(e) => Some(e.clone()),
            NoTarget::NoMachine => Some(DeskError::machine_not_found("default")),
            NoTarget::NoColima => Some(DeskError::colima_not_installed()),
        }
    }
}

/// Where the Colima install steps are (its README's Installation section). The "Install Colima" buttons open it until a later change
/// makes them run the install.
pub const COLIMA_INSTALL_URL: &str = "https://github.com/abiosoft/colima#installation";

/// Why the chosen target cannot show a page (shell-S71). Colima machines never get one for Pods and Services: those pages open and say
/// Kubernetes is off for the machine, with Turn On Kubernetes, as the Swift app does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeReason {
    /// Machines and Commands on a target that is not a Colima machine: "This host has no Colima".
    NoColima,
    /// Pods and Services on a Docker host: "Kubernetes is not running on this host".
    NoKubernetes,
    /// Containers, Images, Volumes, Networks and Activity Monitor on a cluster: "This cluster has no Docker engine".
    NoDockerEngine,
}

/// What a button of a [`PageNotice`] does. The seam for the install: today `InstallColima` opens the Colima install page
/// ([`COLIMA_INSTALL_URL`]); a later change makes the same button run the install, and nothing else here changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeAction {
    /// "Install Colima".
    InstallColima,
    /// "Switch host": opens the list of connections.
    SwitchHost,
}

impl NoticeAction {
    pub fn label(self) -> &'static str {
        match self {
            NoticeAction::InstallColima => "Install Colima",
            NoticeAction::SwitchHost => "Switch host",
        }
    }

    /// The part of the test id after `<page>.notice.`: `install`, `switch`.
    pub fn slug(self) -> &'static str {
        match self {
            NoticeAction::InstallColima => "install",
            NoticeAction::SwitchHost => "switch",
        }
    }
}

/// How a cluster whose sign-in expired reads in the head, the manager and Overview (ia-S61).
pub const SIGN_IN_NEEDED: &str = "Sign in needed";

/// A cluster whose test said its sign-in expired (`kube-auth-expired`, ia-S61).
pub fn needs_sign_in(t: &ConnectionStatus) -> bool {
    matches!(&t.reachability, desk_model::Reachability::Unreachable { error, .. }
        if error.code == ErrorCode::KubeAuthExpired)
}

/// How a notice names this computer's own engine (a local engine's connection, ia-S02).
pub const THIS_COMPUTER: &str = "This computer";

/// The notice a page shows in place of its body when the chosen target cannot show it. Same screen as the no-target ones
/// (`desk_ui::screens`): a tile, a title, a line and buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageNotice {
    pub page: ShellPage,
    pub reason: NoticeReason,
    /// The chosen target's name ("deploy@prod-1").
    pub target: String,
    /// "host" for a Docker host, "cluster" for a cluster.
    pub noun: &'static str,
    /// The target is this computer's own engine (a local socket, not an SSH host): the notice names it "This computer", and Machines
    /// installs Colima here, not over ssh.
    pub local: bool,
}

impl PageNotice {
    /// The test id of the notice: `<page>.notice.<reason>`, for example `machines.notice.no-colima`.
    pub fn id(&self) -> String {
        format!("{}.notice.{}", self.page.id(), self.reason.slug())
    }

    pub fn title(&self) -> String {
        match self.reason {
            NoticeReason::NoColima => format!("This {} has no Colima", self.noun),
            NoticeReason::NoKubernetes => {
                format!("Kubernetes is not running on this {}", self.noun)
            }
            NoticeReason::NoDockerEngine => format!("This {} has no Docker engine", self.noun),
        }
    }

    pub fn line(&self) -> String {
        let name = &self.target;
        match (self.reason, self.page) {
            (NoticeReason::NoColima, ShellPage::Commands) => format!(
                "Commands run on a Colima machine, and {name} is not one. Install Colima to get machines of your own, or switch to a host that has one."
            ),
            (NoticeReason::NoColima, _) => format!(
                "Machines are the virtual machines Colima runs, and {name} has none. Install Colima to create machines, or switch to a host that has them."
            ),
            (NoticeReason::NoKubernetes, _) => format!(
                "{name} has no cluster, so there are no {} to show. Switch to a cluster, or to a Colima machine with Kubernetes turned on.",
                self.page.title().to_lowercase()
            ),
            (NoticeReason::NoDockerEngine, _) => format!(
                "{name} is a Kubernetes cluster, and {} come from a Docker engine. Switch to a host or a Colima machine to see them.",
                self.page.title().to_lowercase()
            ),
        }
    }

    /// The button at the end of the row.
    pub fn primary(&self) -> NoticeAction {
        match self.reason {
            NoticeReason::NoColima => NoticeAction::InstallColima,
            NoticeReason::NoKubernetes | NoticeReason::NoDockerEngine => NoticeAction::SwitchHost,
        }
    }

    /// The plain button beside it, when there is one.
    pub fn secondary(&self) -> Option<NoticeAction> {
        match self.reason {
            NoticeReason::NoColima => Some(NoticeAction::SwitchHost),
            _ => None,
        }
    }

    /// The glyph of the tile.
    pub fn glyph(&self) -> &'static str {
        match self.reason {
            NoticeReason::NoColima => "box",
            NoticeReason::NoKubernetes => "compass",
            NoticeReason::NoDockerEngine => "layers",
        }
    }
}

impl NoticeReason {
    pub fn slug(self) -> &'static str {
        match self {
            NoticeReason::NoColima => "no-colima",
            NoticeReason::NoKubernetes => "no-kubernetes",
            NoticeReason::NoDockerEngine => "no-docker",
        }
    }
}

/// The three kinds the chip's menu groups its rows by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetGroup {
    Machine,
    Host,
    Cluster,
}

impl TargetGroup {
    pub const ALL: [TargetGroup; 3] = [
        TargetGroup::Machine,
        TargetGroup::Host,
        TargetGroup::Cluster,
    ];

    pub fn of(kind: &TargetKind) -> TargetGroup {
        match kind {
            TargetKind::Colima { .. } => TargetGroup::Machine,
            TargetKind::Docker { .. } => TargetGroup::Host,
            TargetKind::Kube { .. } => TargetGroup::Cluster,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            TargetGroup::Machine => "Machines",
            TargetGroup::Host => "SSH hosts",
            TargetGroup::Cluster => "Clusters",
        }
    }
}

/// Where `docker` in Terminal points (the Docker context), as the picker and the chip say it (spec `docs/spec-docker-target.md`).
#[derive(Debug, Clone, PartialEq)]
pub enum DockerTarget {
    /// Not read yet, or the read failed: nothing is said (shell-S41).
    Unknown,
    /// A Colima machine's context (`colima` is `default`, `colima-work` is `work`).
    Colima(String),
    /// Any other context, not read by name: "Not Colima".
    Other,
    /// Any other context, with the engine's name (settings-S51: "kiri", "OrbStack", "Docker"): the chip says "not Colima" and the
    /// popover and the pages say where docker commands go.
    Engine(String),
}

impl DockerTarget {
    pub fn from_context(name: &str) -> DockerTarget {
        match name {
            "colima" => DockerTarget::Colima("default".into()),
            n => match n.strip_prefix("colima-") {
                Some(profile) if !profile.is_empty() => DockerTarget::Colima(profile.into()),
                _ => DockerTarget::Engine(desk_model::engine_names::engine_of_context(n)),
            },
        }
    }

    /// The context of the machine `name`.
    pub fn context_of(machine: &str) -> String {
        if machine == "default" {
            "colima".into()
        } else {
            format!("colima-{machine}")
        }
    }

    pub fn of_contexts(contexts: &[desk_model::DeskContext]) -> DockerTarget {
        contexts
            .iter()
            .find(|c| c.is_current)
            .map_or(DockerTarget::Unknown, |c| Self::from_context(&c.name))
    }

    /// The engine docker commands go to when it is not a Colima machine ("kiri"), when it is known by name.
    pub fn engine(&self) -> Option<&str> {
        match self {
            DockerTarget::Engine(n) => Some(n),
            _ => None,
        }
    }

    /// The words of the chip and the popover: the machine's name or "Not Colima".
    pub fn words(&self) -> String {
        match self {
            DockerTarget::Colima(n) => n.clone(),
            DockerTarget::Other | DockerTarget::Engine(_) => "Not Colima".into(),
            DockerTarget::Unknown => String::new(),
        }
    }
}

/// What the quiet chip after the picker shows (shell-S41, shell-S53).
#[derive(Debug, Clone, PartialEq)]
pub enum DockerChip {
    /// Unknown, or the page follows no machine: nothing.
    Hidden,
    /// `>_ docker`: docker uses the machine on show.
    Same(String),
    /// An amber dot, `>_` and where docker points (`>_ work`, `>_ not Colima`).
    Differs { words: String, other_app: bool },
    /// `>_ waiting`: the machine on show is stopped and docker's context waits for it.
    Waiting(String),
}

/// The counts on the sidebar rows (`ShellFeature.badge`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Badges {
    pub unhealthy_containers: u32,
    pub pods_failing: u32,
}

impl Badges {
    pub fn of(&self, page: ShellPage) -> u32 {
        match page {
            ShellPage::Containers => self.unhealthy_containers,
            ShellPage::Pods => self.pods_failing,
            _ => 0,
        }
    }
}

/// The target picker's open list. It has no fields of its own: it is a presented child so its taps, its dismissal and its
/// effects have a lifetime (TCA `@Presents`), as the Swift picker popover has.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PickerState {}

#[derive(Debug, Clone, PartialEq)]
pub enum PickerAction {
    Picked(TargetId),
    UseForDockerTapped(String),
    NewMachineTapped,
    ManageTapped,
    Delegate(PickerDelegate),
}

/// What the picker asks of the shell.
#[derive(Debug, Clone, PartialEq)]
pub enum PickerDelegate {
    Picked(TargetId),
    UseForDocker(String),
    NewMachine,
    Manage,
}

fn picker_reducer() -> impl Reducer<State = PickerState, Action = PickerAction> {
    Reduce::new(|_: &mut PickerState, action: PickerAction| match action {
        PickerAction::Picked(id) => {
            Effect::send(PickerAction::Delegate(PickerDelegate::Picked(id)))
        }
        PickerAction::UseForDockerTapped(n) => {
            Effect::send(PickerAction::Delegate(PickerDelegate::UseForDocker(n)))
        }
        PickerAction::NewMachineTapped => {
            Effect::send(PickerAction::Delegate(PickerDelegate::NewMachine))
        }
        PickerAction::ManageTapped => Effect::send(PickerAction::Delegate(PickerDelegate::Manage)),
        PickerAction::Delegate(_) => Effect::none(),
    })
}

/// The docker chip's popover (the sentence and the button); also a presented child.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DockerPopoverState {}

#[derive(Debug, Clone, PartialEq)]
pub enum DockerPopoverAction {
    UseTapped(String),
    StartTapped(String),
    Delegate(DockerPopoverDelegate),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DockerPopoverDelegate {
    Use(String),
    Start(String),
}

fn docker_popover_reducer() -> impl Reducer<State = DockerPopoverState, Action = DockerPopoverAction>
{
    Reduce::new(
        |_: &mut DockerPopoverState, action: DockerPopoverAction| match action {
            DockerPopoverAction::UseTapped(n) => {
                Effect::send(DockerPopoverAction::Delegate(DockerPopoverDelegate::Use(n)))
            }
            DockerPopoverAction::StartTapped(n) => Effect::send(DockerPopoverAction::Delegate(
                DockerPopoverDelegate::Start(n),
            )),
            DockerPopoverAction::Delegate(_) => Effect::none(),
        },
    )
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The window's connection (docs/spec-connections-ia.md, ia-S01 to ia-S11)
// ---------------------------------------------------------------------------------------------------------------------------------

/// A connection: "Colima on this computer" (every Colima machine of this computer, with their k3s and their Docker contexts), or one
/// local engine, host or cluster (ia-S01 to S05). A window shows exactly one ([`ShellState::conn`]).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConnId {
    Computer,
    Target(TargetId),
}

impl ConnId {
    /// The connection of a target from its id alone (ia-S05): a Colima machine, a Docker socket of a Colima machine and the k3s
    /// context of a machine (`kube/colima`, `kube/colima-work`) are Colima on this computer; anything else is its own connection.
    pub fn of_target(id: &TargetId) -> ConnId {
        use desk_model::engine_names::{colima_machine_of_context, colima_machine_of_socket};
        let s = id.as_str();
        let colima = s.starts_with("colima/")
            || s.strip_prefix("docker/unix://")
                .is_some_and(|path| colima_machine_of_socket(path).is_some())
            || s.strip_prefix("kube/")
                .is_some_and(|ctx| !ctx.contains('#') && colima_machine_of_context(ctx).is_some());
        if colima {
            ConnId::Computer
        } else {
            ConnId::Target(id.clone())
        }
    }

    /// The word the settings keep the connection by: `colima` for Colima on this computer, else the target's id.
    pub fn key(&self) -> String {
        match self {
            ConnId::Computer => COLIMA_KEY.to_string(),
            ConnId::Target(id) => id.as_str().to_string(),
        }
    }

    pub fn from_key(key: &str) -> ConnId {
        if key == COLIMA_KEY {
            ConnId::Computer
        } else {
            ConnId::Target(TargetId::new(key))
        }
    }
}

/// How the settings name Colima on this computer ([`ConnId::key`]).
pub const COLIMA_KEY: &str = "colima";

/// The name of the Colima connection: "Colima on this computer", "Colima on this Mac" on macOS (ia-S01).
pub fn colima_connection_name(computer_name: &str) -> String {
    let place = match computer_name {
        "This Mac" => "this Mac",
        _ => "this computer",
    };
    format!("Colima on {place}")
}

/// The kind of a connection: its icon and the word before its Docker version.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnKind {
    /// Colima on this computer.
    Computer,
    /// Another engine on this computer: Docker Desktop, OrbStack, Podman, any unix socket (ia-S02).
    Local,
    Ssh,
    Tls,
    /// A TCP engine without a client certificate.
    Tcp,
    Cluster,
}

impl ConnKind {
    /// The kind a target's own connection has. A Docker socket or k3s context of a Colima machine is part of Colima on this computer,
    /// which [`ShellState::conn_of`] knows from the list; this reads the kind alone.
    pub fn of(kind: &TargetKind) -> ConnKind {
        match kind {
            TargetKind::Colima { .. } => ConnKind::Computer,
            TargetKind::Docker { endpoint } => match endpoint {
                desk_model::DockerEndpoint::Unix { .. } => ConnKind::Local,
                desk_model::DockerEndpoint::Ssh { .. } => ConnKind::Ssh,
                desk_model::DockerEndpoint::Tcp { tls: Some(_), .. } => ConnKind::Tls,
                desk_model::DockerEndpoint::Tcp { .. } => ConnKind::Tcp,
            },
            TargetKind::Kube { .. } => ConnKind::Cluster,
        }
    }

    /// The kit icon: a laptop for Colima, a cube for a local engine, a server, a padlock for TLS, a box for a cluster.
    pub fn glyph(self) -> &'static str {
        match self {
            ConnKind::Computer => "laptop",
            ConnKind::Local => "package:cube",
            ConnKind::Ssh | ConnKind::Tcp => "server",
            ConnKind::Tls => "lock",
            ConnKind::Cluster => "box",
        }
    }

    fn word(self) -> &'static str {
        match self {
            ConnKind::Computer | ConnKind::Local => "",
            ConnKind::Ssh => "SSH",
            ConnKind::Tls => "TLS",
            ConnKind::Tcp => "TCP",
            ConnKind::Cluster => "Kubernetes",
        }
    }

    /// On this computer (Colima or a local engine), not remote: the manager's two groups (ia-S28).
    pub fn is_local(self) -> bool {
        matches!(self, ConnKind::Computer | ConnKind::Local)
    }
}

/// The group a connection is listed in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwitcherSection {
    Computer,
    /// A local engine (ia-S02).
    Local,
    Favourites,
    Hosts,
    Clusters,
}

impl SwitcherSection {
    pub fn title(self) -> &'static str {
        match self {
            SwitcherSection::Computer | SwitcherSection::Local => "This computer",
            SwitcherSection::Favourites => "Favourites",
            SwitcherSection::Hosts => "Hosts",
            SwitcherSection::Clusters => "Clusters",
        }
    }
}

/// One connection as the window's head and the manager say it.
#[derive(Debug, Clone, PartialEq)]
pub struct SwitcherRow {
    pub id: ConnId,
    pub kind: ConnKind,
    pub name: String,
    pub dot: DotTone,
    /// The state at the row's right, in short words ("38 ms", "Unreachable", "Connecting…", "Sign in needed", "v1.31", "Colima").
    pub words: String,
    /// The words are orange.
    pub warn: bool,
    /// The second line of the head ("SSH · Docker 29.1 · 38 ms", "Colima · default").
    pub line: String,
    pub address: String,
    pub tags: Vec<String>,
    pub favourite: bool,
    pub section: SwitcherSection,
    /// This is the connection of the window.
    pub checked: bool,
    /// The connection is a Docker host or cluster that answered "Connecting" (a test is running).
    pub connecting: bool,
}

/// A connection answered less than this long ago is not tested again when the manager opens (seconds, ia-S37).
pub const SWITCHER_FRESH_SECONDS: u64 = 60;
/// How many connections are tested at once.
pub const SWITCHER_TEST_LIMIT: usize = 4;

/// Whether `text` reads as a place to connect to: `host`, `user@host` or `user@host:port`.
pub fn looks_like_address(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && !text.contains(char::is_whitespace) && SshDestination::parse(text).is_some()
}

/// "29.1.0" as "29.1"; "v1.31.2" as "v1.31".
pub fn short_version(v: &str) -> String {
    let mut parts = v.split('.');
    match (parts.next(), parts.next()) {
        (Some(a), Some(b)) => format!("{a}.{b}"),
        _ => v.to_string(),
    }
}

fn cluster_version(v: &str) -> String {
    let short = short_version(v);
    if short.starts_with('v') {
        short
    } else {
        format!("v{short}")
    }
}

pub fn address_of(kind: &TargetKind) -> String {
    match kind {
        TargetKind::Colima { profile } => format!("colima {profile}"),
        TargetKind::Docker { endpoint } => match endpoint {
            desk_model::DockerEndpoint::Ssh { destination, .. } => destination.to_string(),
            other => other.url(),
        },
        TargetKind::Kube { context, .. } => context.clone(),
    }
}

/// The words at a host's or cluster's row and the second line of the head, by state (shell-S76).
fn remote_words(t: &ConnectionStatus, kind: ConnKind) -> (String, bool, String) {
    use desk_model::Reachability;
    match &t.reachability {
        Reachability::Connecting => ("Connecting…".into(), false, "Connecting…".into()),
        Reachability::Reachable { latency_ms } => {
            let ms = format!("{latency_ms} ms");
            if kind == ConnKind::Cluster {
                let version = t
                    .kube_version
                    .as_deref()
                    .map(cluster_version)
                    .unwrap_or_default();
                let mut line = format!("Kubernetes {version}").trim_end().to_string();
                if let Some(p) = t.pods {
                    line.push_str(&format!(" · {p} pods"));
                }
                (if version.is_empty() { ms } else { version }, false, line)
            } else {
                let docker = t
                    .engine_version
                    .as_deref()
                    .map(|v| format!("Docker {} · ", short_version(v)))
                    .unwrap_or_default();
                (ms.clone(), false, format!("{} · {docker}{ms}", kind.word()))
            }
        }
        Reachability::Unreachable { error, .. } => {
            let words = if error.code == ErrorCode::KubeAuthExpired {
                SIGN_IN_NEEDED
            } else {
                "Unreachable"
            };
            (words.into(), true, words.into())
        }
    }
}

/// The notice of a host or cluster that does not answer (shell-S71): `staging-2 is unreachable`, the cause, the foot, three buttons.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnreachableNotice {
    pub page: ShellPage,
    pub name: String,
    pub cause: String,
    /// "Last answered 3 h ago · ssh deploy@10.0.4.12" (the first part only when it is known).
    pub foot: String,
}

impl UnreachableNotice {
    pub fn id(&self) -> String {
        format!("{}.notice.unreachable", self.page.id())
    }
    pub fn title(&self) -> String {
        format!("{} is unreachable", self.name)
    }
}

/// "3 h ago" for a number of seconds.
pub fn ago(seconds: u64) -> String {
    match seconds {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", seconds / 60),
        3600..=86399 => format!("{} h ago", seconds / 3600),
        _ => format!("{} d ago", seconds / 86400),
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShellState {
    pub page: ShellPage,
    /// The target every Docker and Kubernetes page shows (`@Shared(.selectedMachine)`): the shell owns it and clones the handle into
    /// every page's state; none until the list loads (or when there is none).
    pub target: Shared<Option<TargetId>>,
    pub targets: Vec<ConnectionStatus>,
    pub load: TargetsLoad,
    pub sidebar_open: bool,
    /// The picker's list (`@Presents`).
    pub picker: Presents<PickerState>,
    /// The docker chip's popover (`@Presents`).
    pub docker_popover: Presents<DockerPopoverState>,
    pub docker: DockerTarget,
    /// A machine being created, named in the picker with its step (`picker-creating`).
    pub creating: Option<String>,
    /// The counts on the sidebar rows.
    pub badges: Badges,
    /// The line of the toast on show; the clock takes it away after [`TOAST_SECONDS`].
    pub toast: Option<String>,
    /// The app's version and the computer's system line ("macos aarch64"), for Help > Copy Diagnostics (the window sets them).
    pub app_version: String,
    pub system_version: String,
    /// When the list of targets came back empty: what asking Colima for its machines said (`ShellAction::ExplainNoTarget`);
    /// `Some(None)` it answered (no machine), `Some(Some(error))` it did not (not installed, failed); `None` not asked yet.
    pub colima_check: Option<Option<DeskError>>,
    /// The Connections page is asked to open on its Add connection sheet (first run's "Add a Remote Host…", shell-S69): the number of
    /// the ask, while the page it was made for is on show. The view builds the page again with the sheet open when it changes.
    pub open_add: Option<u32>,
    /// A jump that names a target while the list of targets is still being read (first run opens on the engine that runs, and can be
    /// quicker than the list): the shell chooses it when the list is there.
    pub pending_target: Option<TargetId>,
    /// How many times the Add sheet was asked for (the numbers of `open_add`).
    pub add_asks: u32,
    /// The address typed in the switcher's field when "Add <address> as an SSH host…" opened the Add sheet (the sheet fills it in).
    pub add_address: Option<String>,
    /// The window's connection, set when the window opens; no action changes it (ia-S06). Colima on this computer by default.
    pub conn: ConnId,
    /// What the window calls this computer: "This computer", "This Mac" on macOS (the window sets it).
    pub computer_name: &'static str,
    /// The Colima machine picked last in this window: a reload keeps it while it exists (ia-S16).
    pub last_machine: Option<TargetId>,
    /// When each host and cluster was last tested (Test Again).
    pub tested_at: Vec<(TargetId, SystemTime)>,
}

impl Default for ShellState {
    fn default() -> Self {
        Self::new(Shared::new(None))
    }
}

impl ShellState {
    /// A shell state over the target the app shares, for Colima on this computer.
    pub fn new(target: Shared<Option<TargetId>>) -> Self {
        Self {
            page: ShellPage::Containers,
            target,
            targets: vec![],
            load: TargetsLoad::Loading,
            sidebar_open: true,
            picker: Presents::none(),
            docker_popover: Presents::none(),
            docker: DockerTarget::Unknown,
            creating: None,
            badges: Badges::default(),
            toast: None,
            app_version: String::new(),
            system_version: String::new(),
            colima_check: None,
            open_add: None,
            pending_target: None,
            add_asks: 0,
            add_address: None,
            conn: ConnId::Computer,
            computer_name: "This computer",
            last_machine: None,
            tested_at: vec![],
        }
    }

    /// The same state locked to `conn` (ia-S06): the window that opens for a connection.
    pub fn locked_to(mut self, conn: ConnId) -> Self {
        self.conn = conn;
        self
    }

    // --- the window's connection (ia-S01 to ia-S11) ----------------------------------------------------------------------------

    /// A Docker context that is a Colima machine (its endpoint is the machine's socket, or it is the machine's own context `colima` /
    /// `colima-<name>`) is that machine (settings-S51, S52; ia-S01).
    pub fn is_machine_alias(&self, t: &ConnectionStatus) -> bool {
        self.machine_of_alias(t).is_some()
    }

    /// The machine a Docker context or a k3s context stands for, when it is one of the listed Colima machines (ia-S01).
    fn machine_of_alias(&self, t: &ConnectionStatus) -> Option<String> {
        use desk_model::engine_names::{colima_machine_of_context, colima_machine_of_socket};
        let machine = match &t.connection.kind {
            TargetKind::Docker {
                endpoint: desk_model::DockerEndpoint::Unix { path },
            } => colima_machine_of_socket(path)
                .or_else(|| colima_machine_of_context(&t.connection.name))?,
            TargetKind::Kube {
                kubeconfig,
                context,
                ..
            } if kubeconfig == desk_model::DEFAULT_KUBECONFIG => {
                colima_machine_of_context(context)?
            }
            _ => return None,
        };
        self.targets
            .iter()
            .any(|m| matches!(&m.connection.kind, TargetKind::Colima { profile } if *profile == machine))
            .then_some(machine)
    }

    /// The Colima machines of this computer: what the machine picker lists (ia-S13).
    pub fn computer_engines(&self) -> impl Iterator<Item = &ConnectionStatus> {
        self.targets
            .iter()
            .filter(|t| matches!(t.connection.kind, TargetKind::Colima { .. }))
    }

    /// The other engines of this computer (Docker Desktop, OrbStack, Podman, a unix socket): each a connection of its own (ia-S02).
    pub fn local_engines(&self) -> impl Iterator<Item = &ConnectionStatus> {
        self.targets.iter().filter(|t| {
            ConnKind::of(&t.connection.kind) == ConnKind::Local && !self.is_machine_alias(t)
        })
    }

    /// The connection a target belongs to (ia-S05), with what the list knows (an alias of a machine is the machine's).
    pub fn conn_of(&self, id: &TargetId) -> ConnId {
        match self.targets.iter().find(|t| &t.connection.id() == id) {
            Some(t) if ConnKind::of(&t.connection.kind) == ConnKind::Computer => ConnId::Computer,
            Some(t) if self.machine_of_alias(t).is_some() => ConnId::Computer,
            Some(_) => ConnId::Target(id.clone()),
            None => ConnId::of_target(id),
        }
    }

    /// The target a pick of `id` shows in this window: the machine itself for its Docker or k3s context, `None` for a target of
    /// another connection (ia-S06).
    fn target_in_window(&self, id: &TargetId) -> Option<TargetId> {
        if self.conn_of(id) != self.conn {
            return None;
        }
        let t = self.targets.iter().find(|t| &t.connection.id() == id)?;
        Some(match self.machine_of_alias(t) {
            Some(machine) => TargetId::colima(&machine),
            None => id.clone(),
        })
    }

    /// The connection the window shows: the one it opened on, always (ia-S06).
    pub fn current_conn(&self) -> ConnId {
        self.conn.clone()
    }

    /// The kind of the window's connection (a connection not in the list yet reads by its id: a cluster `kube/…`, else a host).
    pub fn conn_kind(&self) -> ConnKind {
        match &self.conn {
            ConnId::Computer => ConnKind::Computer,
            ConnId::Target(id) => match self.targets.iter().find(|t| &t.connection.id() == id) {
                Some(t) => ConnKind::of(&t.connection.kind),
                None if id.as_str().starts_with("kube/") => ConnKind::Cluster,
                None if id.as_str().starts_with("docker/unix://") => ConnKind::Local,
                None => ConnKind::Ssh,
            },
        }
    }

    /// The machine the Colima window goes to: the one picked last (while it still exists), else the rule of [`first_choice`].
    pub fn computer_choice(&self) -> Option<TargetId> {
        let machines: Vec<ConnectionStatus> = self.computer_engines().cloned().collect();
        self.last_machine
            .clone()
            .filter(|id| machines.iter().any(|t| &t.connection.id() == id))
            .or_else(|| first_choice(&machines))
    }

    /// The target the window opens on (ia-S16): Colima picks a machine; any other connection is its own target, when it is listed.
    pub fn window_choice(&self) -> Option<TargetId> {
        match &self.conn {
            ConnId::Computer => self.computer_choice(),
            ConnId::Target(id) => self
                .targets
                .iter()
                .any(|t| &t.connection.id() == id)
                .then(|| id.clone()),
        }
    }

    /// The name of the window's connection: "Colima on this computer", or the connection's own name (ia-S08, ia-S09).
    pub fn conn_name(&self) -> String {
        match &self.conn {
            ConnId::Computer => colima_connection_name(self.computer_name),
            ConnId::Target(id) => self
                .targets
                .iter()
                .find(|t| &t.connection.id() == id)
                .map(|t| match ConnKind::of(&t.connection.kind) {
                    ConnKind::Local => engine_name(t),
                    _ => t.connection.name.clone(),
                })
                .unwrap_or_else(|| crate::containers::target_name_of(id)),
        }
    }

    /// The window's title: "<connection> — <page>", the connection alone on the first run (ia-S08).
    pub fn window_title(&self) -> String {
        let name = self.conn_name();
        match self.page {
            ShellPage::FirstRun => name,
            page => format!("{name} — {}", page.title()),
        }
    }

    /// Whether a Colima machine runs Kubernetes: its status has a Kubernetes version, or its k3s context is listed (ia-S19).
    pub fn machine_has_kubernetes(&self, id: &TargetId) -> bool {
        let Some(t) = self.targets.iter().find(|t| &t.connection.id() == id) else {
            return false;
        };
        let TargetKind::Colima { profile } = &t.connection.kind else {
            return false;
        };
        t.kube_version.is_some()
            || self.targets.iter().any(|k| {
                matches!(&k.connection.kind, TargetKind::Kube { .. })
                    && self.machine_of_alias(k).as_deref() == Some(profile.as_str())
            })
    }

    /// Whether the window's connection has this page, so the sidebar draws its row (ia-S18 to S23). The page on show keeps its row
    /// (ia-S24); Settings and About are in every window; Connections and the first run have no row.
    pub fn page_fits(&self, page: ShellPage) -> bool {
        if page == self.page && !matches!(page, ShellPage::Connections | ShellPage::FirstRun) {
            return true;
        }
        use ShellPage as P;
        let docker = matches!(page, P::Containers | P::Volumes | P::Images | P::Networks);
        match page {
            P::Settings | P::About | P::Overview => true,
            P::Connections | P::FirstRun => false,
            _ => match self.conn_kind() {
                ConnKind::Computer => match page {
                    p if p.is_kube() => self
                        .target
                        .get()
                        .is_some_and(|id| self.machine_has_kubernetes(&id)),
                    _ => true,
                },
                ConnKind::Local => docker || matches!(page, P::Monitor | P::Commands),
                ConnKind::Ssh | ConnKind::Tls | ConnKind::Tcp => docker || page == P::Monitor,
                ConnKind::Cluster => page.is_kube(),
            },
        }
    }

    /// The engine that stands for Colima in the head: the machine on show.
    fn computer_shown(&self) -> Option<&ConnectionStatus> {
        if let Some(t) = self.selected() {
            if matches!(t.connection.kind, TargetKind::Colima { .. }) {
                return Some(t);
            }
        }
        let id = self.computer_choice()?;
        self.targets.iter().find(|t| t.connection.id() == id)
    }

    fn computer_row(&self) -> SwitcherRow {
        let shown = self.computer_shown();
        let (dot, words, line, warn) = match shown {
            None => match &self.load {
                TargetsLoad::Loading => (
                    DotTone::Gray,
                    "Connecting…".to_string(),
                    "Connecting…".to_string(),
                    false,
                ),
                _ => {
                    let failed = match &self.load {
                        TargetsLoad::Failed(e) => Some(e.code),
                        _ => None,
                    };
                    let line = match &self.colima_check {
                        _ if failed == Some(ErrorCode::ColimaNotInstalled) => {
                            "Colima is not installed"
                        }
                        Some(Some(e)) if e.code == ErrorCode::ColimaNotInstalled => {
                            "Colima is not installed"
                        }
                        Some(None) => "No machine yet",
                        _ => "No Colima machine",
                    };
                    (DotTone::Gray, String::new(), line.to_string(), true)
                }
            },
            Some(t) => {
                let TargetKind::Colima { profile } = &t.connection.kind else {
                    unreachable!("computer_shown is a Colima machine")
                };
                let line = match engine_state_words(t).as_str() {
                    "Running" => format!("Colima · {profile}"),
                    words => format!("Colima · {profile} · {words}"),
                };
                (dot_of(t), "Colima".to_string(), line, false)
            }
        };
        SwitcherRow {
            id: ConnId::Computer,
            kind: ConnKind::Computer,
            name: colima_connection_name(self.computer_name),
            dot,
            words,
            warn,
            line,
            address: self.computer_name.to_lowercase(),
            tags: vec![],
            favourite: false,
            section: SwitcherSection::Computer,
            checked: self.conn == ConnId::Computer,
            connecting: false,
        }
    }

    /// A local engine's row: named by what it is ("OrbStack", "Docker Desktop"), its state in words, its socket (ia-S02).
    fn local_row(&self, t: &ConnectionStatus) -> SwitcherRow {
        use desk_model::Reachability;
        let (words, warn) = match &t.reachability {
            Reachability::Reachable { .. } => ("Running".to_string(), false),
            Reachability::Connecting => ("Starting".to_string(), false),
            Reachability::Unreachable { .. } => ("Not running".to_string(), true),
        };
        let path = match &t.connection.kind {
            TargetKind::Docker {
                endpoint: desk_model::DockerEndpoint::Unix { path },
            } => path.clone(),
            _ => String::new(),
        };
        let docker = t
            .engine_version
            .as_deref()
            .map(|v| format!("Docker {}", short_version(v)));
        let line = match (&t.reachability, docker) {
            (Reachability::Reachable { .. }, Some(d)) => d,
            (Reachability::Reachable { .. }, None) => "Running".to_string(),
            _ => words.clone(),
        };
        SwitcherRow {
            id: ConnId::Target(t.connection.id()),
            kind: ConnKind::Local,
            name: engine_name(t),
            dot: dot_of(t),
            words,
            warn,
            line,
            address: path,
            tags: t.connection.tags.clone(),
            favourite: t.connection.favourite,
            section: SwitcherSection::Local,
            checked: self.conn == ConnId::Target(t.connection.id()),
            connecting: matches!(t.reachability, Reachability::Connecting),
        }
    }

    fn target_row(&self, t: &ConnectionStatus) -> SwitcherRow {
        let kind = ConnKind::of(&t.connection.kind);
        if kind == ConnKind::Local {
            return self.local_row(t);
        }
        let (words, warn, line) = remote_words(t, kind);
        let dot = match dot_of(t) {
            DotTone::Accent => DotTone::Gray,
            d => d,
        };
        SwitcherRow {
            id: ConnId::Target(t.connection.id()),
            kind,
            name: t.connection.name.clone(),
            dot,
            words,
            warn,
            line,
            address: address_of(&t.connection.kind),
            tags: t.connection.tags.clone(),
            favourite: t.connection.favourite,
            section: match kind {
                _ if t.connection.favourite => SwitcherSection::Favourites,
                ConnKind::Cluster => SwitcherSection::Clusters,
                _ => SwitcherSection::Hosts,
            },
            checked: self.conn == ConnId::Target(t.connection.id()),
            connecting: matches!(t.reachability, desk_model::Reachability::Connecting),
        }
    }

    /// Every connection of the list (ia-S01 to S05): Colima on this computer, the local engines by name, then the favourites, hosts and
    /// clusters (each by name). A machine's Docker context and its k3s context are not rows: they are the machine's.
    pub fn all_connections(&self) -> Vec<SwitcherRow> {
        let mut locals: Vec<SwitcherRow> =
            self.local_engines().map(|t| self.local_row(t)).collect();
        locals.sort_by_key(|r| r.name.to_lowercase());
        let mut others: Vec<SwitcherRow> = self
            .targets
            .iter()
            .filter(|t| {
                !ConnKind::of(&t.connection.kind).is_local() && self.machine_of_alias(t).is_none()
            })
            .map(|t| self.target_row(t))
            .collect();
        let rank = |s: SwitcherSection| match s {
            SwitcherSection::Favourites => 0,
            SwitcherSection::Hosts => 1,
            _ => 2,
        };
        others.sort_by_key(|r| (rank(r.section), r.name.to_lowercase()));
        let mut rows = vec![self.computer_row()];
        rows.extend(locals);
        rows.extend(others);
        rows
    }

    /// The window's head: its connection's name, second line and dot (ia-S09).
    pub fn current_row(&self) -> SwitcherRow {
        let mut row = match &self.conn {
            ConnId::Computer => self.computer_row(),
            ConnId::Target(id) => match self.targets.iter().find(|t| &t.connection.id() == id) {
                Some(t) => self.target_row(t),
                None => SwitcherRow {
                    id: self.conn.clone(),
                    kind: self.conn_kind(),
                    name: self.conn_name(),
                    dot: DotTone::Gray,
                    words: String::new(),
                    warn: !matches!(self.load, TargetsLoad::Loading),
                    line: if matches!(self.load, TargetsLoad::Loading) {
                        "Connecting…".into()
                    } else {
                        "Not in your connections".into()
                    },
                    address: id.as_str().to_string(),
                    tags: vec![],
                    favourite: false,
                    section: SwitcherSection::Hosts,
                    checked: true,
                    connecting: false,
                },
            },
        };
        row.checked = true;
        if let TargetsLoad::Failed(_) = &self.load {
            if self.targets.is_empty() {
                row.line = "Connections unavailable".into();
                row.warn = true;
                row.dot = DotTone::Orange;
            }
        }
        row
    }

    /// The notice a host or cluster that does not answer gives every page that needs its engine (shell-S71).
    pub fn unreachable_notice(
        &self,
        page: ShellPage,
        now: SystemTime,
    ) -> Option<UnreachableNotice> {
        if matches!(
            page,
            ShellPage::Connections | ShellPage::Settings | ShellPage::About | ShellPage::FirstRun
        ) {
            return None;
        }
        let t = self.selected()?;
        // A cluster that needs its sign-in: Overview draws the sign-in card itself (ia-S61); the other pages say so.
        if page == ShellPage::Overview && needs_sign_in(t) {
            return None;
        }
        if ConnKind::of(&t.connection.kind).is_local() {
            return None;
        }
        let desk_model::Reachability::Unreachable { error, .. } = &t.reachability else {
            return None;
        };
        let answered = t.last_seen.and_then(|at| {
            let at: SystemTime = at.into();
            now.duration_since(at).ok()
        });
        let mut foot = String::new();
        if let Some(d) = answered {
            foot.push_str(&format!("Last answered {}", ago(d.as_secs())));
        }
        let how = match &t.connection.kind {
            TargetKind::Docker {
                endpoint: desk_model::DockerEndpoint::Ssh { destination, .. },
            } => format!("ssh {destination}"),
            other => address_of(other),
        };
        if !foot.is_empty() {
            foot.push_str(" · ");
        }
        foot.push_str(&how);
        Some(UnreachableNotice {
            page,
            name: t.connection.name.clone(),
            cause: error.plain_text(),
            foot,
        })
    }

    pub fn chip_open(&self) -> bool {
        self.picker.is_presented()
    }

    /// The chosen target's id.
    pub fn target_id(&self) -> Option<TargetId> {
        self.target.get()
    }

    pub fn selected(&self) -> Option<&ConnectionStatus> {
        let id = self.target.get()?;
        self.targets.iter().find(|t| t.connection.id() == id)
    }

    /// Why there is no target, when there is none: still reading, the machines could not be read, none exist, or Colima is missing.
    /// `None` while a target is chosen. A target list that holds only unreachable rows still chooses one, so this stays `None`.
    pub fn no_target(&self) -> Option<NoTarget> {
        if self.target.get().is_some() {
            return None;
        }
        // A window of a connection that is not listed (removed since, ia-S11): its pages say it is gone, never "no Colima".
        if let (ConnId::Target(_), TargetsLoad::Loaded) = (&self.conn, &self.load) {
            return Some(NoTarget::MachinesFailed(
                DeskError::new(
                    ErrorCode::InvalidInput,
                    format!("{} is no longer in your connections", self.conn_name()),
                )
                .with_recovery("Open the Connection Manager to add it again"),
            ));
        }
        Some(match &self.load {
            TargetsLoad::Loading => NoTarget::Loading,
            TargetsLoad::Failed(e) if e.code == ErrorCode::ColimaNotInstalled => NoTarget::NoColima,
            TargetsLoad::Failed(e) => NoTarget::MachinesFailed(e.clone()),
            // An empty list: Colima's own answer says whether it is missing, failed, or just has no machine. Until it is asked
            // (the root or the window asks once the list is in), the page waits.
            TargetsLoad::Loaded => match &self.colima_check {
                None => NoTarget::Loading,
                Some(None) => NoTarget::NoMachine,
                Some(Some(e)) if e.code == ErrorCode::ColimaNotInstalled => NoTarget::NoColima,
                Some(Some(e)) => NoTarget::MachinesFailed(e.clone()),
            },
        })
    }

    pub fn selected_name(&self) -> Option<&str> {
        self.selected().map(|t| t.connection.name.as_str())
    }

    /// The machine on show, when the chosen target is a Colima machine.
    pub fn picked_machine(&self) -> Option<&str> {
        match &self.selected()?.connection.kind {
            TargetKind::Colima { profile } => Some(profile.as_str()),
            _ => None,
        }
    }

    /// The targets of one group of the chip's menu, in the order of the list.
    pub fn in_group(&self, group: TargetGroup) -> impl Iterator<Item = &ConnectionStatus> {
        self.targets
            .iter()
            .filter(move |t| TargetGroup::of(&t.connection.kind) == group)
    }

    /// The SSH hosts and clusters: one sidebar row each under Connections.
    pub fn connection_rows(&self) -> impl Iterator<Item = &ConnectionStatus> {
        self.targets
            .iter()
            .filter(|t| TargetGroup::of(&t.connection.kind) != TargetGroup::Machine)
    }

    pub fn capabilities(&self) -> Option<Capabilities> {
        self.selected()
            .map(|t| Capabilities::for_kind(&t.connection.kind))
    }

    /// The notice `page` opens with on the chosen target, when the target cannot show it (every row opens; none is dimmed).
    /// A Colima machine never gets one for Pods and Services: as in the Swift app they open and say Kubernetes is off on the machine.
    /// `None` while no target is chosen (the page says why there is none, [`ShellState::no_target`]).
    pub fn page_notice(&self, page: ShellPage) -> Option<PageNotice> {
        if page.is_kube() && self.picked_machine().is_some() {
            return None;
        }
        let target = self.selected()?;
        if page.available(&Capabilities::for_kind(&target.connection.kind)) {
            return None;
        }
        // Commands on this computer's own Docker engine (a local socket, no Colima): its docker commands work as they are, so the page
        // lists the Docker group instead of saying there is no Colima (explore test of beta.3, E7).
        if page == ShellPage::Commands
            && matches!(
                target.connection.kind,
                TargetKind::Docker {
                    endpoint: desk_model::DockerEndpoint::Unix { .. }
                }
            )
        {
            return None;
        }
        let is_cluster = matches!(target.connection.kind, TargetKind::Kube { .. });
        let local = matches!(
            &target.connection.kind,
            TargetKind::Docker { endpoint } if !matches!(endpoint, desk_model::DockerEndpoint::Ssh { .. })
        );
        let reason = match page {
            ShellPage::Machines | ShellPage::Commands => NoticeReason::NoColima,
            p if p.is_kube() => NoticeReason::NoKubernetes,
            _ => NoticeReason::NoDockerEngine,
        };
        Some(PageNotice {
            page,
            reason,
            target: if local {
                THIS_COMPUTER.to_string()
            } else {
                target.connection.name.clone()
            },
            noun: if is_cluster { "cluster" } else { "host" },
            local,
        })
    }

    /// The notice of the page on show.
    pub fn notice(&self) -> Option<PageNotice> {
        self.page_notice(self.page)
    }

    /// The count on a sidebar row (0: none).
    pub fn badge(&self, page: ShellPage) -> u32 {
        if page == ShellPage::Machines {
            // The machines in error, read off the list the shell already holds.
            return self
                .in_group(TargetGroup::Machine)
                .filter(|t| dot_of(t) == DotTone::Red)
                .count() as u32;
        }
        self.badges.of(page)
    }

    /// What the quiet docker chip says now (shell-S41, shell-S53, T7).
    pub fn docker_chip(&self) -> DockerChip {
        let Some(picked) = self.picked_machine() else {
            return DockerChip::Hidden;
        };
        match &self.docker {
            DockerTarget::Unknown => DockerChip::Hidden,
            DockerTarget::Colima(n) if n == picked => {
                if self.selected().is_some_and(|t| dot_of(t) == DotTone::Gray) {
                    DockerChip::Waiting(picked.to_string())
                } else {
                    DockerChip::Same(n.clone())
                }
            }
            DockerTarget::Colima(n) => DockerChip::Differs {
                words: n.clone(),
                other_app: false,
            },
            DockerTarget::Other | DockerTarget::Engine(_) => DockerChip::Differs {
                words: "Not Colima".into(),
                other_app: true,
            },
        }
    }

    /// The picked machine can serve docker (`pickedCanServeDocker`): it is running and no operation is creating it.
    pub fn picked_can_serve_docker(&self) -> bool {
        self.creating.is_none()
            && self
                .selected()
                .is_some_and(|t| t.reachability.is_reachable())
    }

    /// The popover's sentence (`DockerTargetPopover.sentence`, `waitingSentence`).
    pub fn docker_sentence(&self) -> Option<String> {
        let picked = self.picked_machine()?;
        match self.docker_chip() {
            DockerChip::Waiting(n) => Some(format!("{n} is stopped. docker commands wait for it.")),
            DockerChip::Differs { other_app: true, .. } => Some(match self.docker.engine() {
                Some(engine) => format!(
                    "docker commands in Terminal go to {engine}, not Colima. This page shows what runs on {picked}."
                ),
                None => format!(
                    "docker commands in Terminal don't use Colima. This page shows what runs on {picked}."
                ),
            }),
            DockerChip::Differs { words, .. } => Some(format!(
                "docker commands in Terminal use the machine {words}, not {picked}. This page shows what runs on {picked}."
            )),
            _ => None,
        }
    }
}

/// What the shell asks of the window that holds it (the view carries it out).
#[derive(Debug, Clone, PartialEq)]
pub enum ShellDelegate {
    /// Open the page on show, with the target chosen, in its own window (⌘I / Ctrl+I).
    OpenInNewWindow {
        page: ShellPage,
        target: Option<TargetId>,
    },
    /// Open the Connection Manager (Switch Host…, the switcher chords, ia-S10).
    OpenManager,
    /// Open the Migrate sheet over this window (Overview's "Review and copy…", ia-S56).
    OpenMigrate,
    /// The same, starting on this source ("OrbStack", ia-S68).
    OpenMigrateFrom(String),
    /// Open the window of another connection, or bring it to the front (ia-S07), on `page` when one is named: the window itself never
    /// changes connection.
    OpenConnection {
        conn: ConnId,
        page: Option<ShellPage>,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ShellAction {
    /// The window opened, or the person pressed Try Again.
    Load,
    Loaded(Result<Vec<ConnectionStatus>, DeskError>),
    /// The Docker context was read (`None`: the read failed, nothing is said).
    DockerRead(Option<DockerTarget>),
    BadgesLoaded(Badges),
    /// A choice in the chip's menu: the pages now show this target, the menu closes, a toast names it.
    SelectTarget(TargetId),
    /// The window starts on this target (`--target`): chosen as `SelectTarget`, without the toast.
    StartOn(TargetId),
    /// A press on a sidebar row or a page chord. A page the chosen target cannot show opens with its notice ([`PageNotice`]).
    ShowPage(ShellPage),
    /// A jump from outside the sidebar (the tray, a menu): the page opens the same way.
    Open(ShellPage),
    /// A page asked for another page (`deps.navigator`).
    Navigate(NavigationRequest),
    ToggleSidebar,
    SetSidebar(bool),
    /// A press on the chip: the picker opens or closes.
    PickerTapped,
    Picker(PresentationAction<PickerAction>),
    DockerChipTapped,
    DockerPopover(PresentationAction<DockerPopoverAction>),
    /// "Switch Host…" on a notice, Ctrl+Shift+O, Ctrl+Shift+K: the Connection Manager opens (ia-S10). The window stays as it is.
    OpenSwitcher,
    /// Choose a connection: the window's own one goes back to its machine; another one opens in its own window (ia-S06, ia-S07).
    Choose(ConnId),
    /// These connections are being tested: they read "Connecting…" until they answer.
    ConnectionsTesting(Vec<TargetId>),
    /// A test of a host or cluster finished.
    ConnectionTested {
        id: TargetId,
        at: SystemTime,
        result: Box<Result<desk_model::TestReport, DeskError>>,
    },
    /// "Test Again" on the unreachable notice: the chosen connection is tried at once.
    TestAgain,
    /// "Manage Connections…" (Ctrl+0): the Connections page, with no sheet.
    ManageConnections,
    /// "Add Remote Host…", or Return on "Add <address> as an SSH host…": the Connections page with its Add connection sheet open.
    AddRemoteHost(Option<String>),
    /// "Edit Connection…" on the unreachable notice: the Connections page.
    EditConnection,
    /// "Use <machine> for docker commands" finished (`Err`: the words of the failure).
    DockerSwitched(Result<String, DeskError>),
    /// "Start <machine>" from the popover while docker waits for it.
    DockerMachineStarted(Result<(), DeskError>),
    OpenInNewWindowTapped,
    Delegate(ShellDelegate),
    /// The list of targets is empty: ask Colima why (the root sends it once the list is in, as the Swift root does).
    ExplainNoTarget,
    /// Colima's answer to [`ShellAction::ExplainNoTarget`]: `None` it listed its machines, `Some` it could not.
    NoTargetExplained(Option<DeskError>),
    /// The toast has been on show long enough ([`TOAST_SECONDS`]).
    DismissToast,
    /// The window follows its connections live (R07-4): every [`REFRESH_EVERY`] the list is read again without a loading state, so the
    /// head and the picker read what Colima says (a machine started or stopped from the menu bar, Terminal or another window). The
    /// live window sends it once; a test or a picture leaves it off.
    Follow,
    /// One quiet read of the list (from [`ShellAction::Follow`]).
    Refresh,
    /// An item of the Help menu: a link opens in the browser, Show Logs shows the log folder, Copy Diagnostics reads the versions.
    HelpTapped(crate::help::HelpItem),
    /// Copy Diagnostics read the versions: the text to copy.
    DiagnosticsReady(String),
}

/// How long a toast stays, in seconds (shell-S19).
pub const TOAST_SECONDS: u64 = 3;

/// How often the window reads its connections again while it follows them (R07-4).
pub const REFRESH_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Targets,
    Docker,
    Badges,
    Toast,
    Navigation,
    Tests,
    Follow,
}

pub fn reducer() -> impl Reducer<State = ShellState, Action = ShellAction> {
    Reduce::new(logic)
        .presents(
            |s| &mut s.picker,
            case_path!(ShellAction::Picker),
            picker_reducer(),
        )
        .presents(
            |s| &mut s.docker_popover,
            case_path!(ShellAction::DockerPopover),
            docker_popover_reducer(),
        )
}

/// The Help menu: links open in the browser, Show Logs reveals the app's log folder, Copy Diagnostics reads the versions of Colima and
/// of each running machine's Docker, then copies them with the app's and the system's.
fn help(state: &ShellState, item: crate::help::HelpItem) -> Effect<ShellAction> {
    use crate::help::{diagnostics_text, HelpItem, MachineFacts};
    if let Some(url) = item.url() {
        return Effect::open_url(url);
    }
    match item {
        HelpItem::ShowLogs => {
            Effect::run_with(
                "show logs",
                |deps, _send| async move { deps.host.show_logs() },
            )
        }
        HelpItem::CopyDiagnostics => {
            let (app, system) = (state.app_version.clone(), state.system_version.clone());
            Effect::run_with("read the versions", move |deps, send| async move {
                let c = &deps.clients;
                let colima = c.machines.version().await.ok().filter(|v| !v.is_empty());
                let machines = c.machines.list().await.unwrap_or_default();
                let target = c
                    .system
                    .docker_contexts()
                    .await
                    .map(|list| DockerTarget::of_contexts(&list).words())
                    .unwrap_or_default();
                let mut facts = vec![];
                for machine in machines {
                    let docker = if machine.status == desk_model::MachineStatus::Running {
                        c.system
                            .engine_info(&TargetId::colima(&machine.name))
                            .await
                            .ok()
                            .map(|i| i.version)
                    } else {
                        None
                    };
                    facts.push(MachineFacts { machine, docker });
                }
                send.send(ShellAction::DiagnosticsReady(diagnostics_text(
                    &app,
                    &system,
                    colima.as_deref(),
                    Some(&target),
                    &facts,
                )));
            })
        }
        _ => Effect::none(),
    }
}

fn toast(state: &mut ShellState, line: String) -> Effect<ShellAction> {
    state.toast = Some(line);
    Effect::run_with("toast", |deps, send| async move {
        deps.clock.sleep(Duration::from_secs(TOAST_SECONDS)).await;
        send.send(ShellAction::DismissToast);
    })
    .cancellable(CancelID::Toast, true)
}

fn load_badges(state: &ShellState) -> Effect<ShellAction> {
    let Some(target) = state.target.get() else {
        return Effect::none();
    };
    // A Colima machine may run Kubernetes (the Pods page says when it does not), so it is asked too; an error is no badge.
    let kube =
        state.capabilities().is_some_and(|c| c.kubernetes) || state.picked_machine().is_some();
    let containers = state.capabilities().is_some_and(|c| c.containers);
    Effect::run_with("load badges", move |deps, send| async move {
        let mut badges = Badges::default();
        if containers {
            if let Ok(list) = deps.clients.containers.list(&target).await {
                badges.unhealthy_containers = list
                    .iter()
                    .filter(|c| c.health == desk_model::ContainerHealth::Unhealthy)
                    .count() as u32;
            }
        }
        if kube {
            if let Ok(pods) = deps.clients.kube.pods(&target, None).await {
                // One meaning of failing for the badge, the Pods page's Failing button and the Overview's health (kube-remote-S05).
                let now = desk_model::Timestamp::from(deps.date.now());
                badges.pods_failing = crate::kube_more::failing_count(&pods, now) as u32;
            }
        }
        send.send(ShellAction::BadgesLoaded(badges));
    })
    .cancellable(CancelID::Badges, true)
}

fn read_docker() -> Effect<ShellAction> {
    Effect::run_with("read docker context", |deps, send| async move {
        let read = deps
            .clients
            .system
            .docker_contexts()
            .await
            .ok()
            .map(|c| DockerTarget::of_contexts(&c));
        send.send(ShellAction::DockerRead(read));
    })
    .cancellable(CancelID::Docker, true)
}

/// Reads the targets and the Docker context again (Load without starting the page-jump listener a second time).
fn reload_targets(state: &mut ShellState) -> Effect<ShellAction> {
    state.load = TargetsLoad::Loading;
    state.colima_check = None;
    Effect::merge([load_targets(), read_docker()])
}

fn load_targets() -> Effect<ShellAction> {
    Effect::run_with("load targets", |deps, send| async move {
        send.send(ShellAction::Loaded(deps.clients.connections.list().await));
    })
    .cancellable(CancelID::Targets, true)
}

fn logic(state: &mut ShellState, action: ShellAction) -> Effect<ShellAction> {
    match action {
        ShellAction::Load => {
            state.load = TargetsLoad::Loading;
            state.colima_check = None;
            Effect::merge([
                load_targets(),
                read_docker(),
                // The shell listens for the page jumps of the other pages, whether or not a page is on show (shell-S21).
                Effect::run_with("page jumps", |deps, send| async move {
                    let requests = deps.navigator.requests();
                    while let Ok(request) = requests.recv().await {
                        send.send(ShellAction::Navigate(request));
                    }
                })
                .background()
                .cancellable(CancelID::Navigation, true),
            ])
        }
        ShellAction::Loaded(Ok(targets)) => {
            // The window's own connection removed since (on the Connections page): the window stays on it, its pages say it is gone,
            // and a toast says so; it never switches to another connection (ia-S11).
            let removed = match &state.conn {
                ConnId::Target(id) => state
                    .targets
                    .iter()
                    .find(|t| &t.connection.id() == id)
                    .filter(|_| !targets.iter().any(|t| &t.connection.id() == id))
                    .map(|t| t.connection.name.clone()),
                ConnId::Computer => None,
            };
            state.load = TargetsLoad::Loaded;
            state.targets = targets;
            state
                .tested_at
                .retain(|(id, _)| state.targets.iter().any(|t| &t.connection.id() == id));
            if let Some(name) = removed {
                state.target.set(None);
                state.badges = Badges::default();
                let line = format!("{name} was removed from your connections.");
                return Effect::merge([toast(state, line), Effect::cancel(CancelID::Badges)]);
            }
            // A target that left the list (a machine deleted), or none yet: the window's own choice (ia-S16).
            if state.selected().is_none()
                || state
                    .target
                    .get()
                    .is_some_and(|id| state.target_in_window(&id).is_none())
            {
                state.target.set(state.window_choice());
            }
            if let Some(id) = state.pending_target.take() {
                if state.targets.iter().any(|t| t.connection.id() == id) {
                    return select(state, id, true);
                }
            }
            load_badges(state)
        }
        ShellAction::Loaded(Err(e)) => {
            state.load = TargetsLoad::Failed(e);
            state.badges = Badges::default();
            Effect::cancel(CancelID::Badges)
        }
        ShellAction::DockerRead(read) => {
            if let Some(target) = read {
                state.docker = target;
            }
            Effect::none()
        }
        ShellAction::BadgesLoaded(badges) => {
            state.badges = badges;
            Effect::none()
        }
        ShellAction::SelectTarget(id) => select(state, id, true),
        ShellAction::StartOn(id) => select(state, id, false),
        ShellAction::ShowPage(page) => {
            state.picker.dismiss();
            // Every page opens (shell-S60, S71): one the chosen target cannot show opens with its notice, and the target stays.
            show_page(state, page);
            Effect::none()
        }
        ShellAction::Open(page) => {
            state.picker.dismiss();
            show_page(state, page);
            Effect::none()
        }
        ShellAction::Navigate(request) if request.reload_targets => reload_targets(state),
        ShellAction::Navigate(request) if request.open_migrate => {
            Effect::send(ShellAction::Delegate(match request.migrate_source {
                Some(source) => ShellDelegate::OpenMigrateFrom(source),
                None => ShellDelegate::OpenMigrate,
            }))
        }
        // The connections changed: read the list again, keeping what is on show (shell-S70).
        ShellAction::Navigate(request) if request.refresh_targets => load_targets(),
        ShellAction::Navigate(request) => {
            // Leaving the first run, the machine it just started or created is a state the targets have not read yet: the list is read
            // again, so the switcher and the engine label say "Running", not the "Stopped" they read before (fr2 F4: the stale note
            // also took the room of "This Mac ·" in the subtitle of Containers).
            let leaving_first_run = state.page == ShellPage::FirstRun
                && page_of_request(&request).is_some_and(|p| p != ShellPage::FirstRun);
            // A jump to a target of another connection (the first run's "Use kiri", a host's Use on the Connections page) opens that
            // connection's window; this one stays as it is (ia-S06, ia-S07).
            if let Some(id) = &request.target {
                let conn = state.conn_of(id);
                if conn != state.conn {
                    // The first run of this window is over: it moves on to Overview rather than staying on a page that has done its job
                    // (ia-S65).
                    if state.page == ShellPage::FirstRun {
                        show_page(state, ShellPage::Overview);
                    }
                    return Effect::send(ShellAction::Delegate(ShellDelegate::OpenConnection {
                        conn,
                        page: page_of_request(&request),
                    }));
                }
            }
            let effect = match request.target.clone() {
                Some(id) if matches!(state.load, TargetsLoad::Loading) => {
                    state.pending_target = Some(id);
                    Effect::none()
                }
                // A target the list does not have yet (first run just made the machine): read the list again, then choose it.
                Some(id) if !state.targets.iter().any(|t| t.connection.id() == id) => {
                    state.pending_target = Some(id);
                    load_targets()
                }
                Some(id) => select(state, id, true),
                None => Effect::none(),
            };
            if let Some(page) = page_of_request(&request) {
                show_page(state, page);
                // "add" opens the Connections page on its Add connection sheet (first run, shell-S69).
                if page == ShellPage::Connections && request.selection.as_deref() == Some("add") {
                    state.add_asks += 1;
                    state.open_add = Some(state.add_asks);
                }
            }
            if leaving_first_run && !matches!(state.load, TargetsLoad::Loading) {
                return Effect::merge([effect, load_targets()]);
            }
            effect
        }
        ShellAction::ToggleSidebar => {
            state.sidebar_open = !state.sidebar_open;
            Effect::none()
        }
        ShellAction::SetSidebar(open) => {
            state.sidebar_open = open;
            Effect::none()
        }
        ShellAction::PickerTapped => {
            if state.picker.is_presented() {
                state.picker.dismiss();
            } else if !matches!(state.load, TargetsLoad::Loading) {
                // An empty or failed list opens too: it says why and offers New Machine or Try Again (shell-S10, S11, S12).
                state.docker_popover.dismiss();
                state.picker.present(PickerState::default());
            }
            Effect::none()
        }
        ShellAction::DockerChipTapped => {
            if state.docker_popover.is_presented() {
                state.docker_popover.dismiss();
            } else if state.docker_chip() != DockerChip::Hidden {
                state.picker.dismiss();
                state.docker_popover.present(DockerPopoverState::default());
            }
            Effect::none()
        }
        ShellAction::Picker(PresentationAction::Presented(PickerAction::Delegate(d))) => match d {
            PickerDelegate::Picked(id) => select(state, id, true),
            PickerDelegate::UseForDocker(name) => use_for_docker(name),
            PickerDelegate::NewMachine => {
                show_page(state, ShellPage::Machines);
                Effect::none()
            }
            PickerDelegate::Manage => {
                // "Manage Machines…", as the Swift picker (shell-S62); the connections are managed from the switcher.
                show_page(state, ShellPage::Machines);
                Effect::none()
            }
        },
        ShellAction::DockerPopover(PresentationAction::Presented(
            DockerPopoverAction::Delegate(d),
        )) => {
            state.docker_popover.dismiss();
            match d {
                DockerPopoverDelegate::Use(name) => use_for_docker(name),
                DockerPopoverDelegate::Start(name) => {
                    let id = TargetId::colima(&name);
                    Effect::run_with("start machine", move |deps, send| async move {
                        send.send(ShellAction::DockerMachineStarted(
                            deps.clients.machines.start(&id).await,
                        ));
                    })
                }
            }
        }
        ShellAction::DockerSwitched(Ok(name)) => {
            state.docker = DockerTarget::Colima(name.clone());
            Effect::merge([
                toast(state, format!("docker commands now go to {name}.")),
                read_docker(),
            ])
        }
        ShellAction::DockerSwitched(Err(e)) => toast(state, e.plain_text()),
        ShellAction::DockerMachineStarted(Ok(())) => Effect::send(ShellAction::Load),
        ShellAction::DockerMachineStarted(Err(e)) => toast(state, e.plain_text()),
        ShellAction::HelpTapped(item) => help(state, item),
        ShellAction::DiagnosticsReady(text) => {
            Effect::merge([Effect::copy(text), toast(state, crate::help::COPIED.into())])
        }
        ShellAction::OpenInNewWindowTapped => {
            Effect::send(ShellAction::Delegate(ShellDelegate::OpenInNewWindow {
                page: state.page,
                target: state.target.get(),
            }))
        }
        ShellAction::ExplainNoTarget => {
            // Only Colima's window asks Colima why it has no machine; another connection is its own target (ia-S11).
            if !matches!(state.load, TargetsLoad::Loaded)
                || state.target.get().is_some()
                || state.conn != ConnId::Computer
            {
                return Effect::none();
            }
            Effect::run_with("why no target", |deps, send| async move {
                let answer = deps.clients.machines.list().await.err();
                send.send(ShellAction::NoTargetExplained(answer));
            })
            .cancellable(CancelID::Targets, false)
        }
        ShellAction::NoTargetExplained(answer) => {
            state.colima_check = Some(answer);
            Effect::none()
        }
        ShellAction::Follow => {
            Effect::run_with("follow the connections", |deps, send| async move {
                loop {
                    deps.clock.sleep(REFRESH_EVERY).await;
                    send.send(ShellAction::Refresh);
                }
            })
            .background()
            .cancellable(CancelID::Follow, true)
        }
        // A read already under way is enough; a failed quiet read keeps what is on show.
        ShellAction::Refresh => {
            if matches!(state.load, TargetsLoad::Loading) {
                Effect::none()
            } else {
                load_targets()
            }
        }
        ShellAction::DismissToast => {
            state.toast = None;
            Effect::none()
        }
        ShellAction::OpenSwitcher => {
            Effect::send(ShellAction::Delegate(ShellDelegate::OpenManager))
        }
        ShellAction::Choose(conn) => choose(state, conn),
        ShellAction::ConnectionsTesting(ids) => {
            for t in state.targets.iter_mut() {
                if ids.contains(&t.connection.id()) {
                    t.reachability = desk_model::Reachability::Connecting;
                }
            }
            Effect::none()
        }
        ShellAction::ConnectionTested { id, at, result } => {
            state.tested_at.retain(|(i, _)| i != &id);
            state.tested_at.push((id.clone(), at));
            if let Some(t) = state.targets.iter_mut().find(|t| t.connection.id() == id) {
                match *result {
                    Ok(report) => {
                        t.reachability = report.reachability;
                        t.engine_version =
                            report.engine.map(|e| e.version).or(t.engine_version.take());
                        t.kube_version = report.kube_version.or(t.kube_version.take());
                    }
                    Err(error) => {
                        t.reachability = desk_model::Reachability::Unreachable {
                            error,
                            since: Default::default(),
                        }
                    }
                }
            }
            if state.selected().is_some_and(|t| t.connection.id() == id) {
                return load_badges(state);
            }
            Effect::none()
        }
        ShellAction::TestAgain => match state.selected().map(|t| t.connection.clone()) {
            Some(c) => {
                let id = c.id();
                Effect::merge([
                    Effect::send(ShellAction::ConnectionsTesting(vec![id])),
                    test_connections(vec![c], vec![]),
                ])
            }
            None => Effect::none(),
        },
        ShellAction::ManageConnections => {
            show_page(state, ShellPage::Connections);
            Effect::none()
        }
        ShellAction::AddRemoteHost(address) => {
            show_page(state, ShellPage::Connections);
            state.add_asks += 1;
            state.open_add = Some(state.add_asks);
            state.add_address = address;
            Effect::none()
        }
        ShellAction::EditConnection => {
            show_page(state, ShellPage::Connections);
            Effect::none()
        }
        // Presented actions the shell has nothing more to do for, and the window's own delegate.
        ShellAction::Picker(_) | ShellAction::DockerPopover(_) | ShellAction::Delegate(_) => {
            Effect::none()
        }
    }
}

/// Shows `page`; the ask for the Add connection sheet lasts only while its page is on show.
fn show_page(state: &mut ShellState, page: ShellPage) {
    if page != ShellPage::Connections {
        state.open_add = None;
    }
    state.page = page;
}

fn use_for_docker(machine: String) -> Effect<ShellAction> {
    Effect::run_with("use for docker", move |deps, send| async move {
        let context = DockerTarget::context_of(&machine);
        let done = deps
            .clients
            .system
            .use_docker_context(&context)
            .await
            .map(|()| machine);
        send.send(ShellAction::DockerSwitched(done));
    })
}

/// A request of the navigator as a page of the shell: Kubernetes lands on Services for `services/…`, else Pods.
fn page_of_request(request: &NavigationRequest) -> Option<ShellPage> {
    use crate::app::Page;
    if request.overview {
        return Some(ShellPage::Overview);
    }
    Some(match request.page {
        Page::Containers => ShellPage::Containers,
        Page::Images => ShellPage::Images,
        Page::Volumes => ShellPage::Volumes,
        Page::Networks => ShellPage::Networks,
        Page::Kubernetes => {
            if request
                .selection
                .as_deref()
                .is_some_and(|s| s.starts_with("services"))
            {
                ShellPage::Services
            } else {
                ShellPage::Pods
            }
        }
        Page::Machines => ShellPage::Machines,
        Page::Connections => ShellPage::Connections,
        Page::Monitor => ShellPage::Monitor,
        Page::Settings => ShellPage::Settings,
    })
}

fn select(state: &mut ShellState, id: TargetId, announce: bool) -> Effect<ShellAction> {
    state.picker.dismiss();
    // Only a target of the window's own connection is shown here (ia-S06): a machine's Docker or k3s context is the machine.
    let Some(id) = state.target_in_window(&id) else {
        return Effect::none();
    };
    let Some(name) = state
        .targets
        .iter()
        .find(|t| t.connection.id() == id)
        .map(|t| t.connection.name.clone())
    else {
        return Effect::none();
    };
    let changed = state.target.get().as_ref() != Some(&id);
    state.target.set(Some(id.clone()));
    // The page stays (shell-S78): one the new target cannot show opens with its notice, and a window that starts on a page and a target
    // (`--page machines --target prod-1`) keeps the page the same way.
    if state.conn == ConnId::Computer {
        state.last_machine = Some(id);
    }
    if !changed {
        return Effect::none();
    }
    state.badges = Badges::default();
    let badges = load_badges(state);
    if !announce {
        return badges;
    }
    Effect::merge([toast(state, format!("Showing {name}")), badges])
}

/// Choose a connection: the window's own one goes back to the machine it showed (nothing is said when nothing changes); another one
/// is the app's to open in a window of its own, and this window stays as it is (ia-S06, ia-S07).
fn choose(state: &mut ShellState, conn: ConnId) -> Effect<ShellAction> {
    if conn != state.conn {
        return Effect::send(ShellAction::Delegate(ShellDelegate::OpenConnection {
            conn,
            page: None,
        }));
    }
    if state.target.get().is_some() {
        return Effect::none();
    }
    match state.window_choice() {
        Some(id) => select(state, id, true),
        None => Effect::none(),
    }
}

/// Tests the hosts and clusters whose last answer is older than a minute (`checked` says when each answered), four at a time. A single
/// connection with no `checked` is tested whatever its age (Test Again).
fn test_connections(
    candidates: Vec<desk_model::Connection>,
    checked: Vec<(TargetId, SystemTime)>,
) -> Effect<ShellAction> {
    test_connections_with(
        candidates,
        checked,
        ShellAction::ConnectionsTesting,
        |id, at, result| ShellAction::ConnectionTested {
            id,
            at,
            result: Box::new(result),
        },
    )
    .cancellable(CancelID::Tests, true)
}

/// The same test, for any feature: `testing` names the connections that start, `tested` brings each answer (the manager uses it too,
/// ia-S37). The caller makes it cancellable.
pub(crate) fn test_connections_with<A: Send + 'static>(
    candidates: Vec<desk_model::Connection>,
    checked: Vec<(TargetId, SystemTime)>,
    testing: fn(Vec<TargetId>) -> A,
    tested: fn(TargetId, SystemTime, Result<desk_model::TestReport, DeskError>) -> A,
) -> Effect<A> {
    let force = checked.is_empty() && candidates.len() == 1;
    Effect::run_with("test connections", move |deps, send| async move {
        let now = deps.date.now();
        let fresh = |id: &TargetId| {
            checked.iter().any(|(i, at)| {
                i == id
                    && now
                        .duration_since(*at)
                        .is_ok_and(|d| d.as_secs() < SWITCHER_FRESH_SECONDS)
            })
        };
        let stale: Vec<_> = candidates
            .into_iter()
            .filter(|c| force || !fresh(&c.id()))
            .collect();
        if stale.is_empty() {
            return;
        }
        send.send(testing(stale.iter().map(|c| c.id()).collect()));
        for chunk in stale.chunks(SWITCHER_TEST_LIMIT) {
            let futures: Vec<_> = chunk
                .iter()
                .map(|c| {
                    let deps = &deps;
                    Box::pin(async move { (c.id(), deps.clients.connections.test(c).await) })
                        as std::pin::Pin<Box<dyn std::future::Future<Output = _> + Send + '_>>
                })
                .collect();
            for (id, result) in join_all(futures).await {
                send.send(tested(id, deps.date.now(), result));
            }
        }
    })
}

/// Polls every future until all are done; the answers come back in the order given.
async fn join_all<T>(
    mut futures: Vec<std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + '_>>>,
) -> Vec<T> {
    let mut done: Vec<Option<T>> = futures.iter().map(|_| None).collect();
    std::future::poll_fn(|cx| {
        let mut pending = false;
        for (f, slot) in futures.iter_mut().zip(done.iter_mut()) {
            if slot.is_none() {
                match f.as_mut().poll(cx) {
                    std::task::Poll::Ready(v) => *slot = Some(v),
                    std::task::Poll::Pending => pending = true,
                }
            }
        }
        if pending {
            std::task::Poll::Pending
        } else {
            std::task::Poll::Ready(())
        }
    })
    .await;
    done.into_iter().flatten().collect()
}

/// The target the window opens on: the Colima machine `default` when it answers, else the first target that answers; when none
/// answers (first run skipped with nothing running), the Colima machine `default` anyway (its page says it is stopped and has its own
/// Start), else the first Colima machine, else the first target (fr2 F1: never an engine nobody chose).
pub fn first_choice(targets: &[ConnectionStatus]) -> Option<TargetId> {
    let default = TargetId::colima("default");
    let is_machine = |t: &&ConnectionStatus| t.connection.id().as_str().starts_with("colima/");
    targets
        .iter()
        .find(|t| t.connection.id() == default && t.reachability.is_reachable())
        .or_else(|| targets.iter().find(|t| t.reachability.is_reachable()))
        .or_else(|| targets.iter().find(|t| t.connection.id() == default))
        .or_else(|| targets.iter().find(is_machine))
        .or(targets.first())
        .map(|t| t.connection.id())
}

/// The words under a target's name in the chip's menu and the sidebar: "Running", "Connecting…", or why it is unreachable.
/// What an engine of this computer is called in the picker and the switcher (settings-S51): a Colima machine by its profile, any
/// other engine by what it is (OrbStack, Docker Desktop, Rancher Desktop, Podman) or else its Docker context's name ("kiri", "arcbox").
pub fn engine_name(t: &ConnectionStatus) -> String {
    match &t.connection.kind {
        TargetKind::Colima { profile } => profile.clone(),
        TargetKind::Docker {
            endpoint: desk_model::DockerEndpoint::Unix { path },
        } if t.connection.name != "DOCKER_HOST" => {
            desk_model::engine_names::name_engine(&t.connection.name, path, None).name
        }
        _ => t.connection.name.clone(),
    }
}

/// The state of an engine of this computer in words: a machine's own words ("Running", "Stopped", "Starting"), any other engine
/// "Running", "Starting" or "Not running", never "Not Colima" (settings-S51).
pub fn engine_state_words(t: &ConnectionStatus) -> String {
    use desk_model::Reachability;
    if TargetGroup::of(&t.connection.kind) == TargetGroup::Machine {
        return reachability_words(t);
    }
    match &t.reachability {
        Reachability::Reachable { .. } => "Running".to_string(),
        Reachability::Connecting => "Starting".to_string(),
        Reachability::Unreachable { .. } => "Not running".to_string(),
    }
}

pub fn reachability_words(t: &ConnectionStatus) -> String {
    use desk_model::Reachability;
    match &t.reachability {
        Reachability::Connecting => match TargetGroup::of(&t.connection.kind) {
            TargetGroup::Machine => "Starting".to_string(),
            _ => "Connecting…".to_string(),
        },
        Reachability::Reachable { .. } => match TargetGroup::of(&t.connection.kind) {
            TargetGroup::Machine => "Running".to_string(),
            _ => "Connected".to_string(),
        },
        Reachability::Unreachable { error, .. } => {
            if desk_model::engine_names::docker_not_answering(error) {
                desk_model::engine_names::NOT_ANSWERING_NOTE.to_string()
            } else if TargetGroup::of(&t.connection.kind) == TargetGroup::Machine
                && error.code != ErrorCode::MachineNotRunning
            {
                "Error".to_string()
            } else {
                unreachable_words(error)
            }
        }
    }
}

fn unreachable_words(e: &DeskError) -> String {
    match e.code {
        ErrorCode::HostUnreachable => "Not answering".into(),
        ErrorCode::HostKeyUnknown => "Unknown host key".into(),
        ErrorCode::AuthFailed => "Sign-in refused".into(),
        ErrorCode::KubeAuthExpired => "Login expired".into(),
        ErrorCode::DockerMissing => "No Docker".into(),
        ErrorCode::MachineNotRunning => "Stopped".into(),
        _ => "Unreachable".into(),
    }
}

/// The dot of a target: reachable green, connecting accent (a machine starting: orange), a stopped machine gray, a machine in error
/// red, anything else that fails orange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotTone {
    Green,
    Accent,
    Gray,
    Orange,
    /// A machine in error.
    Red,
}

pub fn dot_of(t: &ConnectionStatus) -> DotTone {
    use desk_model::Reachability;
    match &t.reachability {
        Reachability::Reachable { .. } => DotTone::Green,
        // A machine that is starting is orange (as the Swift picker's), any other target that connects takes the accent.
        Reachability::Connecting => {
            if TargetGroup::of(&t.connection.kind) == TargetGroup::Machine {
                DotTone::Orange
            } else {
                DotTone::Accent
            }
        }
        Reachability::Unreachable { error, .. } => {
            if error.code == ErrorCode::MachineNotRunning {
                DotTone::Gray
            } else if desk_model::engine_names::docker_not_answering(error) {
                DotTone::Orange
            } else if TargetGroup::of(&t.connection.kind) == TargetGroup::Machine {
                DotTone::Red
            } else {
                DotTone::Orange
            }
        }
    }
}
