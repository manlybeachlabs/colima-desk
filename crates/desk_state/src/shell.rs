// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window shell's state: the page on show, the sidebar, the target chip and its menu, and the toast. Spec: `docs/spec-shell.md`
//! and `docs/spec-targets.md`. Cases: `docs/test-cases-shell.md` (`CASE-SHELL-6x`) and `docs/test-cases-targets.md`.
//!
//! The chosen target lives here and nowhere else: every page reads `ShellState::target`, and the view builds a page again when it
//! changes (`PageEnv::target`). Every sidebar row opens its page. A page the chosen target cannot show opens with a full-page notice
//! that says why and offers the way out ([`PageNotice`]); the target does not change when a page is opened. Choosing a target while on
//! a page the new target cannot show moves to the target's own start page.

use crate::deps::NavigationRequest;
use crate::{case_path, Effect, PresentationAction, Presents, Reduce, Reducer, ReducerExt, Shared};
use desk_model::{Capabilities, ConnectionStatus, DeskError, ErrorCode, TargetId, TargetKind};
use std::time::Duration;

/// A page of the app, by the id the sidebar, `--page` and the test driver use. `desk_ui::PageId` has the same ids (a test there proves it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellPage {
    Containers,
    Volumes,
    Images,
    Networks,
    Pods,
    Services,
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

    pub fn id(self) -> &'static str {
        match self {
            ShellPage::Containers => "containers",
            ShellPage::Volumes => "volumes",
            ShellPage::Images => "images",
            ShellPage::Networks => "networks",
            ShellPage::Pods => "pods",
            ShellPage::Services => "services",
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
            ShellPage::Containers => "Containers",
            ShellPage::Volumes => "Volumes",
            ShellPage::Images => "Images",
            ShellPage::Networks => "Networks",
            ShellPage::Pods => "Pods",
            ShellPage::Services => "Services",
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
            .chain([ShellPage::Settings, ShellPage::About, ShellPage::FirstRun])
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
            ShellPage::Pods | ShellPage::Services => caps.kubernetes,
            ShellPage::Machines | ShellPage::Commands => caps.machine_lifecycle,
            ShellPage::Monitor => caps.stats,
            ShellPage::Connections
            | ShellPage::Settings
            | ShellPage::About
            | ShellPage::FirstRun => true,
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
    /// Any other context: "Not Colima", never another app's name.
    Other,
}

impl DockerTarget {
    pub fn from_context(name: &str) -> DockerTarget {
        match name {
            "colima" => DockerTarget::Colima("default".into()),
            n => match n.strip_prefix("colima-") {
                Some(profile) if !profile.is_empty() => DockerTarget::Colima(profile.into()),
                _ => DockerTarget::Other,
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

    /// The words of the chip and the popover: the machine's name or "Not Colima".
    pub fn words(&self) -> String {
        match self {
            DockerTarget::Colima(n) => n.clone(),
            DockerTarget::Other => "Not Colima".into(),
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
    pub pods_not_running: u32,
}

impl Badges {
    pub fn of(&self, page: ShellPage) -> u32 {
        match page {
            ShellPage::Containers => self.unhealthy_containers,
            ShellPage::Pods => self.pods_not_running,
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
    /// When the list of targets came back empty: what asking Colima for its machines said (`ShellAction::ExplainNoTarget`);
    /// `Some(None)` it answered (no machine), `Some(Some(error))` it did not (not installed, failed); `None` not asked yet.
    pub colima_check: Option<Option<DeskError>>,
    /// The Connections page is asked to open on its Add connection sheet (first run's "Add a Remote Host…", shell-S69): the number of
    /// the ask, while the page it was made for is on show. The view builds the page again with the sheet open when it changes.
    pub open_add: Option<u32>,
    /// How many times the Add sheet was asked for (the numbers of `open_add`).
    pub add_asks: u32,
}

impl Default for ShellState {
    fn default() -> Self {
        Self::new(Shared::new(None))
    }
}

impl ShellState {
    /// A shell state over the target the app shares.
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
            colima_check: None,
            open_add: None,
            add_asks: 0,
        }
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
        if matches!(page, ShellPage::Pods | ShellPage::Services) && self.picked_machine().is_some()
        {
            return None;
        }
        let target = self.selected()?;
        if page.available(&Capabilities::for_kind(&target.connection.kind)) {
            return None;
        }
        let is_cluster = matches!(target.connection.kind, TargetKind::Kube { .. });
        let reason = match page {
            ShellPage::Machines | ShellPage::Commands => NoticeReason::NoColima,
            ShellPage::Pods | ShellPage::Services => NoticeReason::NoKubernetes,
            _ => NoticeReason::NoDockerEngine,
        };
        Some(PageNotice {
            page,
            reason,
            target: target.connection.name.clone(),
            noun: if is_cluster { "cluster" } else { "host" },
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
            DockerTarget::Other => DockerChip::Differs {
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
            DockerChip::Differs { other_app: true, .. } => Some(format!(
                "docker commands in Terminal don't use Colima. This page shows what runs on {picked}."
            )),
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
    /// A press on a connection row in the sidebar: choose the target and open the page it starts on.
    OpenTarget(TargetId),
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
    /// Open the connection switcher (a notice's "Switch Host…", Ctrl+Shift+O). Nothing opens until the switcher is built (job J1).
    OpenSwitcher,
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
}

/// How long a toast stays, in seconds (shell-S19).
pub const TOAST_SECONDS: u64 = 3;

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    Targets,
    Docker,
    Badges,
    Toast,
    Navigation,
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
                badges.pods_not_running = pods
                    .iter()
                    .filter(|p| p.phase != "Running" || p.ready < p.total)
                    .count() as u32;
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
            state.load = TargetsLoad::Loaded;
            state.targets = targets;
            if state.selected().is_none() {
                state.target.set(first_choice(&state.targets));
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
        ShellAction::OpenTarget(id) => {
            let kind = state
                .targets
                .iter()
                .find(|t| t.connection.id() == id)
                .map(|t| t.connection.kind.clone());
            let Some(kind) = kind else {
                return Effect::none();
            };
            let effect = select(state, id, true);
            show_page(state, ShellPage::home_of(&kind));
            effect
        }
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
        // The connections changed: read the list again, keeping what is on show (shell-S70).
        ShellAction::Navigate(request) if request.refresh_targets => load_targets(),
        ShellAction::Navigate(request) => {
            let effect = match request.target.clone() {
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
                // The Swift picker says "Manage Machines…"; this one manages every connection (shell-S63).
                show_page(state, ShellPage::Connections);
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
        ShellAction::OpenInNewWindowTapped => {
            Effect::send(ShellAction::Delegate(ShellDelegate::OpenInNewWindow {
                page: state.page,
                target: state.target.get(),
            }))
        }
        ShellAction::ExplainNoTarget => {
            if !matches!(state.load, TargetsLoad::Loaded) || state.target.get().is_some() {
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
        ShellAction::DismissToast => {
            state.toast = None;
            Effect::none()
        }
        ShellAction::OpenSwitcher => Effect::none(),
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
    let Some(name) = state
        .targets
        .iter()
        .find(|t| t.connection.id() == id)
        .map(|t| t.connection.name.clone())
    else {
        return Effect::none();
    };
    let changed = state.target.get().as_ref() != Some(&id);
    state.target.set(Some(id));
    // A page the new target cannot show gives way to the first it can (as `app::reduce` does), never the other way round. A window
    // that starts on a page and a target (`--page machines --target prod-1`) keeps the page: it opens with its notice.
    if announce && state.notice().is_some() {
        let kind = state.selected().map(|t| t.connection.kind.clone());
        let home = kind.as_ref().map(ShellPage::home_of);
        let caps = state.capabilities().unwrap_or_default();
        let next = home
            .filter(|p| p.available(&caps))
            .or_else(|| ShellPage::NUMBERED.into_iter().find(|p| p.available(&caps)))
            .unwrap_or(ShellPage::Connections);
        show_page(state, next);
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

/// The target the window opens on: the Colima machine `default` when it answers, else the first target that answers, else the first.
pub fn first_choice(targets: &[ConnectionStatus]) -> Option<TargetId> {
    let default = TargetId::colima("default");
    targets
        .iter()
        .find(|t| t.connection.id() == default && t.reachability.is_reachable())
        .or_else(|| targets.iter().find(|t| t.reachability.is_reachable()))
        .or(targets.first())
        .map(|t| t.connection.id())
}

/// The words under a target's name in the chip's menu and the sidebar: "Running", "Connecting…", or why it is unreachable.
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
            if TargetGroup::of(&t.connection.kind) == TargetGroup::Machine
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
            } else if TargetGroup::of(&t.connection.kind) == TargetGroup::Machine {
                DotTone::Red
            } else {
                DotTone::Orange
            }
        }
    }
}
