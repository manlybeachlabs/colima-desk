//! The app-wide state: the selected target, the page, the appearance and the known targets. Page state lives in the page modules.
//!
//! [`RootState`] and [`root_reducer`] compose the shell with the page on show, as the Swift `RootFeature` does: one `Scope` for the
//! shell, one optional child per page (`if_let`), the shell's one `Shared` target cloned into whichever page is built, and a page's
//! effects cancelled the moment the shell moves away from it (the child goes to `None`). It is the whole contract of a page's life:
//! built when shown with the shared handle and its `OnAppear`, stopped when left. The GPUI views of `desk_ui` keep that contract
//! with the same pieces: `PageEnv::target_handle` is this handle, and `EffectRunner` stops a page's effects when its view drops.

use crate::commands::{self, CommandsAction, CommandsState};
use crate::containers::{self, ContainersAction, ContainersState};
use crate::images::{self, ImagesState};
use crate::kube::{self, KubeAction, KubeState, Section};
use crate::monitor::{self, MonitorAction, MonitorState};
use crate::networks::{self, NetworksState};
use crate::shell::{self, ShellAction, ShellPage, ShellState};
use crate::volumes::{self, VolumesState};
use crate::{case_path, Effect, Reduce, Reducer, ReducerExt, Scope};
use desk_model::{Appearance, Capabilities, ConnectionStatus, DeskError, TargetId};

/// The pages of the sidebar, in its groups (Docker, Kubernetes, Colima, Connections, General).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Page {
    Containers,
    Images,
    Volumes,
    Networks,
    Kubernetes,
    Machines,
    Connections,
    Monitor,
    Settings,
}

impl Page {
    pub const ALL: [Page; 9] = [
        Page::Containers,
        Page::Images,
        Page::Volumes,
        Page::Networks,
        Page::Kubernetes,
        Page::Machines,
        Page::Connections,
        Page::Monitor,
        Page::Settings,
    ];

    /// The id the `--page` flag and the test driver use (`page-<id>` is the accessibility id of the page root).
    pub fn id(self) -> &'static str {
        match self {
            Page::Containers => "containers",
            Page::Images => "images",
            Page::Volumes => "volumes",
            Page::Networks => "networks",
            Page::Kubernetes => "kubernetes",
            Page::Machines => "machines",
            Page::Connections => "connections",
            Page::Monitor => "monitor",
            Page::Settings => "settings",
        }
    }

    pub fn from_id(id: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.id() == id)
    }

    /// Whether the selected target can show this page.
    pub fn available(self, caps: &Capabilities) -> bool {
        match self {
            Page::Containers => caps.containers,
            Page::Images => caps.images,
            Page::Volumes => caps.volumes,
            Page::Networks => caps.networks,
            Page::Kubernetes => caps.kubernetes,
            Page::Machines => caps.machine_lifecycle,
            Page::Monitor => caps.stats,
            Page::Connections | Page::Settings => true,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct AppState {
    /// The target the pages act on; none until the targets are loaded (or when there are none).
    pub target: Option<TargetId>,
    pub targets: Vec<ConnectionStatus>,
    pub page: Page,
    pub appearance: Appearance,
    /// The last error of loading the targets, shown by the shell.
    pub error: Option<DeskError>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            target: None,
            targets: vec![],
            page: Page::Containers,
            appearance: Appearance::System,
            error: None,
        }
    }
}

impl AppState {
    pub fn selected(&self) -> Option<&ConnectionStatus> {
        let id = self.target.as_ref()?;
        self.targets.iter().find(|t| &t.connection.id() == id)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppAction {
    /// The app started or the person pressed Refresh: load the targets.
    Load,
    Loaded(Result<Vec<ConnectionStatus>, DeskError>),
    SelectTarget(TargetId),
    ShowPage(Page),
    SetAppearance(Appearance),
}

/// The app-wide reducer.
pub fn reduce(state: &mut AppState, action: AppAction) -> Vec<Effect<AppAction>> {
    match action {
        AppAction::Load => vec![Effect::run_one("load targets", |c| async move {
            AppAction::Loaded(c.connections.list().await)
        })],
        AppAction::Loaded(Ok(targets)) => {
            state.error = None;
            state.targets = targets;
            let still_there = state.selected().is_some();
            if !still_there {
                // The first reachable target, else the first one.
                state.target = state
                    .targets
                    .iter()
                    .find(|t| t.reachability.is_reachable())
                    .or(state.targets.first())
                    .map(|t| t.connection.id());
            }
            fit_page(state);
            vec![]
        }
        AppAction::Loaded(Err(e)) => {
            state.error = Some(e);
            vec![]
        }
        AppAction::SelectTarget(id) => {
            if state.targets.iter().any(|t| t.connection.id() == id) {
                state.target = Some(id);
                fit_page(state);
            }
            vec![]
        }
        AppAction::ShowPage(page) => {
            state.page = page;
            vec![]
        }
        AppAction::SetAppearance(a) => {
            state.appearance = a;
            vec![]
        }
    }
}

/// A page the selected target cannot show gives way to the first one it can.
fn fit_page(state: &mut AppState) {
    let Some(t) = state.selected() else { return };
    let caps = desk_model::Capabilities::for_kind(&t.connection.kind);
    if !state.page.available(&caps) {
        if let Some(p) = Page::ALL.into_iter().find(|p| p.available(&caps)) {
            state.page = p;
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------
// The root: the shell with the page on show
// ---------------------------------------------------------------------------------------------------------------------------------

/// The shell and, while the page is on show, that page's state (`RootFeature.State`). Exactly the child of the page the shell shows
/// is `Some`; a page that follows no target (Machines, Connections, Settings, About, First run) has none here.
#[derive(Clone, Debug, PartialEq)]
pub struct RootState {
    pub shell: ShellState,
    pub containers: Option<ContainersState>,
    pub images: Option<ImagesState>,
    pub volumes: Option<VolumesState>,
    pub networks: Option<NetworksState>,
    pub kube: Option<KubeState>,
    pub commands: Option<CommandsState>,
    pub monitor: Option<MonitorState>,
}

impl Default for RootState {
    fn default() -> Self {
        Self::new(ShellState::default())
    }
}

impl RootState {
    pub fn new(shell: ShellState) -> Self {
        Self {
            shell,
            containers: None,
            images: None,
            volumes: None,
            networks: None,
            kube: None,
            commands: None,
            monitor: None,
        }
    }

    /// How many page children are alive (0 or 1).
    pub fn pages_alive(&self) -> usize {
        [
            self.containers.is_some(),
            self.images.is_some(),
            self.volumes.is_some(),
            self.networks.is_some(),
            self.kube.is_some(),
            self.commands.is_some(),
            self.monitor.is_some(),
        ]
        .into_iter()
        .filter(|alive| *alive)
        .count()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RootAction {
    /// The window opened: the shell loads, the first page appears.
    OnAppear,
    Shell(ShellAction),
    Containers(ContainersAction),
    Images(images::Action),
    Volumes(volumes::Action),
    Networks(networks::Action),
    Kube(KubeAction),
    Commands(CommandsAction),
    Monitor(MonitorAction),
}

/// Builds the page on show when it is not there and drops the pages that are not on show. Runs after the shell's own reducer on every
/// action, so a page the shell left is `None` (its effects are cancelled by `if_let`) and a page it moved to starts with `OnAppear`.
fn sync_page(state: &mut RootState, action: RootAction) -> Effect<RootAction> {
    if matches!(action, RootAction::OnAppear) {
        return Effect::send(RootAction::Shell(ShellAction::Load));
    }
    // The list came back with no target: ask Colima why, so the pages can say it (`ShellState::no_target`).
    let explain = if matches!(action, RootAction::Shell(ShellAction::Loaded(Ok(_))))
        && state.shell.target.get().is_none()
    {
        Effect::send(RootAction::Shell(ShellAction::ExplainNoTarget))
    } else {
        Effect::none()
    };
    let page = state.shell.page;
    let handle = state.shell.target.clone();
    let mut start = Effect::none();
    macro_rules! page {
        ($field:ident, $wanted:expr, $new:expr, $appear:expr) => {
            if $wanted {
                if state.$field.is_none() {
                    state.$field = Some($new);
                    start = Effect::send($appear);
                }
            } else {
                state.$field = None;
            }
        };
    }
    page!(
        containers,
        page == ShellPage::Containers,
        ContainersState::new(handle.clone()),
        RootAction::Containers(ContainersAction::OnAppear)
    );
    page!(
        images,
        page == ShellPage::Images,
        ImagesState::new(handle.clone()),
        RootAction::Images(images::Action::OnAppear)
    );
    page!(
        volumes,
        page == ShellPage::Volumes,
        VolumesState::new(handle.clone()),
        RootAction::Volumes(volumes::Action::OnAppear)
    );
    page!(
        networks,
        page == ShellPage::Networks,
        NetworksState::new(handle.clone()),
        RootAction::Networks(networks::Action::OnAppear)
    );
    page!(
        commands,
        page == ShellPage::Commands,
        CommandsState::new(handle.clone()),
        RootAction::Commands(CommandsAction::OnAppear)
    );
    page!(
        monitor,
        page == ShellPage::Monitor,
        MonitorState::new(handle.clone()),
        RootAction::Monitor(MonitorAction::OnAppear)
    );
    // Pods and Services are one Kubernetes page on two sections (as in Swift): moving between them keeps the child.
    let section = match page {
        ShellPage::Pods => Some(Section::Pods),
        ShellPage::Services => Some(Section::Services),
        _ => None,
    };
    match (section, state.kube.as_ref().map(|k| k.section)) {
        (Some(want), None) => {
            state.kube = Some(KubeState::new(handle, want));
            start = Effect::send(RootAction::Kube(KubeAction::OnAppear));
        }
        (Some(want), Some(have)) if want != have => {
            start = Effect::send(RootAction::Kube(KubeAction::SelectSection(want)));
        }
        (None, _) => state.kube = None,
        _ => {}
    }
    Effect::merge([explain, start])
}

/// `RootFeature.body`: the shell, then the sync of the page on show, then each page child.
pub fn root_reducer() -> impl Reducer<State = RootState, Action = RootAction> {
    Scope::new(
        |s: &mut RootState| &mut s.shell,
        case_path!(RootAction::Shell),
        shell::reducer(),
    )
    .then(Reduce::new(sync_page))
    .if_let(
        |s| &mut s.containers,
        case_path!(RootAction::Containers),
        containers::reducer(),
    )
    .if_let(
        |s| &mut s.images,
        case_path!(RootAction::Images),
        images::reducer(),
    )
    .if_let(
        |s| &mut s.volumes,
        case_path!(RootAction::Volumes),
        volumes::reducer(),
    )
    .if_let(
        |s| &mut s.networks,
        case_path!(RootAction::Networks),
        networks::reducer(),
    )
    .if_let(
        |s| &mut s.kube,
        case_path!(RootAction::Kube),
        kube::reducer(),
    )
    .if_let(
        |s| &mut s.commands,
        case_path!(RootAction::Commands),
        Reduce::new(commands::reduce),
    )
    .if_let(
        |s| &mut s.monitor,
        case_path!(RootAction::Monitor),
        Reduce::new(monitor::reduce),
    )
}
