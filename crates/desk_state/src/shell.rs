// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The window shell's state: the page on show, the sidebar, the target chip and its menu, and the toast. Spec: `docs/spec-shell.md`
//! and `docs/spec-targets.md`. Cases: `docs/test-cases-shell.md` (`CASE-SHELL-6x`) and `docs/test-cases-targets.md`.
//!
//! The chosen target lives here and nowhere else: every page reads `ShellState::target`, and the view builds a page again when it
//! changes (`PageEnv::target`). A page the chosen target cannot show is dimmed in the sidebar; choosing a target while on such a page moves to the
//! target's own start page, and a page the person opens on purpose shows its own "not on this target" state.

use crate::Effect;
use desk_model::{Capabilities, ConnectionStatus, DeskError, ErrorCode, TargetId, TargetKind};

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
    /// In the order of the shortcuts: Ctrl+1 to Ctrl+9 take the first nine, Ctrl+0 the tenth ([`ShellPage::for_digit`]).
    pub const NUMBERED: [ShellPage; 10] = [
        ShellPage::Containers,
        ShellPage::Volumes,
        ShellPage::Images,
        ShellPage::Networks,
        ShellPage::Pods,
        ShellPage::Services,
        ShellPage::Machines,
        ShellPage::Connections,
        ShellPage::Monitor,
        ShellPage::Commands,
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

    /// Whether the target can show this page (`false` dims the sidebar row; the page says so in words when opened).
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

#[derive(Debug, Clone, PartialEq)]
pub struct ShellState {
    pub page: ShellPage,
    /// The target every Docker and Kubernetes page shows; none until the list loads (or when there is none).
    pub target: Option<TargetId>,
    pub targets: Vec<ConnectionStatus>,
    pub load: TargetsLoad,
    pub sidebar_open: bool,
    pub chip_open: bool,
    /// The line of the toast on show, and a counter so a late `DismissToast` of an older toast does nothing.
    pub toast: Option<String>,
    pub toast_seq: u32,
}

impl Default for ShellState {
    fn default() -> Self {
        Self {
            page: ShellPage::Containers,
            target: None,
            targets: vec![],
            load: TargetsLoad::Loading,
            sidebar_open: true,
            chip_open: false,
            toast: None,
            toast_seq: 0,
        }
    }
}

impl ShellState {
    pub fn selected(&self) -> Option<&ConnectionStatus> {
        let id = self.target.as_ref()?;
        self.targets.iter().find(|t| &t.connection.id() == id)
    }

    pub fn selected_name(&self) -> Option<&str> {
        self.selected().map(|t| t.connection.name.as_str())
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

    /// Whether a sidebar row is dimmed: a target is chosen and cannot show the page.
    pub fn page_dimmed(&self, page: ShellPage) -> bool {
        self.capabilities().is_some_and(|c| !page.available(&c))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum ShellAction {
    /// The window opened, or the person pressed Try Again.
    Load,
    Loaded(Result<Vec<ConnectionStatus>, DeskError>),
    /// A choice in the chip's menu: the pages now show this target, the menu closes, a toast names it.
    SelectTarget(TargetId),
    /// A press on a connection row in the sidebar: choose the target and open the page it starts on.
    OpenTarget(TargetId),
    ShowPage(ShellPage),
    ToggleSidebar,
    SetSidebar(bool),
    ToggleChip,
    CloseChip,
    /// The toast of this number has been on show long enough (3 s).
    DismissToast(u32),
}

/// How long a toast stays, in seconds (shell-S19).
pub const TOAST_SECONDS: u64 = 3;

pub fn reduce(state: &mut ShellState, action: ShellAction) -> Vec<Effect<ShellAction>> {
    match action {
        ShellAction::Load => {
            state.load = TargetsLoad::Loading;
            vec![Effect::run_one("load targets", |c| async move {
                ShellAction::Loaded(c.connections.list().await)
            })]
        }
        ShellAction::Loaded(Ok(targets)) => {
            state.load = TargetsLoad::Loaded;
            state.targets = targets;
            if state.selected().is_none() {
                state.target = first_choice(&state.targets);
            }
            vec![]
        }
        ShellAction::Loaded(Err(e)) => {
            state.load = TargetsLoad::Failed(e);
            vec![]
        }
        ShellAction::SelectTarget(id) => {
            select(state, id);
            vec![]
        }
        ShellAction::OpenTarget(id) => {
            if let Some(kind) = state
                .targets
                .iter()
                .find(|t| t.connection.id() == id)
                .map(|t| t.connection.kind.clone())
            {
                select(state, id);
                state.page = ShellPage::home_of(&kind);
            }
            vec![]
        }
        ShellAction::ShowPage(page) => {
            state.page = page;
            state.chip_open = false;
            vec![]
        }
        ShellAction::ToggleSidebar => {
            state.sidebar_open = !state.sidebar_open;
            vec![]
        }
        ShellAction::SetSidebar(open) => {
            state.sidebar_open = open;
            vec![]
        }
        ShellAction::ToggleChip => {
            state.chip_open = !state.chip_open
                && (!state.targets.is_empty() || matches!(state.load, TargetsLoad::Failed(_)));
            vec![]
        }
        ShellAction::CloseChip => {
            state.chip_open = false;
            vec![]
        }
        ShellAction::DismissToast(seq) => {
            if state.toast_seq == seq {
                state.toast = None;
            }
            vec![]
        }
    }
}

fn select(state: &mut ShellState, id: TargetId) {
    state.chip_open = false;
    let Some(name) = state
        .targets
        .iter()
        .find(|t| t.connection.id() == id)
        .map(|t| t.connection.name.clone())
    else {
        return;
    };
    let changed = state.target.as_ref() != Some(&id);
    state.target = Some(id);
    if changed {
        state.toast = Some(format!("Showing {name}"));
        state.toast_seq += 1;
    }
    // A page the new target cannot show gives way to the first it can (as `app::reduce` does), never the other way round.
    if state.page_dimmed(state.page) {
        let kind = state.selected().map(|t| t.connection.kind.clone());
        let home = kind.as_ref().map(ShellPage::home_of);
        let caps = state.capabilities().unwrap_or_default();
        state.page = home
            .filter(|p| p.available(&caps))
            .or_else(|| ShellPage::NUMBERED.into_iter().find(|p| p.available(&caps)))
            .unwrap_or(ShellPage::Connections);
    }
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
        Reachability::Connecting => "Connecting…".to_string(),
        Reachability::Reachable { .. } => match TargetGroup::of(&t.connection.kind) {
            TargetGroup::Machine => "Running".to_string(),
            _ => "Connected".to_string(),
        },
        Reachability::Unreachable { error, .. } => unreachable_words(error),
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

/// The dot of a target: reachable green, connecting accent, a stopped machine gray, anything else that fails orange.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DotTone {
    Green,
    Accent,
    Gray,
    Orange,
}

pub fn dot_of(t: &ConnectionStatus) -> DotTone {
    use desk_model::Reachability;
    match &t.reachability {
        Reachability::Reachable { .. } => DotTone::Green,
        Reachability::Connecting => DotTone::Accent,
        Reachability::Unreachable { error, .. } => {
            if error.code == ErrorCode::MachineNotRunning {
                DotTone::Gray
            } else {
                DotTone::Orange
            }
        }
    }
}
