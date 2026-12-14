//! The app-wide state: the selected target, the page, the appearance and the known targets. Page state lives in the page modules.
//!
//! [`RootState`] and [`root_reducer`] are the window's reducer, as the Swift `RootFeature` is: the GPUI shell (`desk_ui::Shell`) holds a
//! `RootState`, sends every action through [`root_reducer`] and carries out the effects it returns, so the reducer the tests drive is the
//! one that runs. It is the shell reducer (`Scope`) and what only the root knows: that an empty list of targets asks Colima why.
//!
//! A page is not a child of the root here: each page's GPUI view holds the page's own state and carries out its effects with an
//! `EffectRunner`, built when the shell shows the page with the shell's one shared target (`PageEnv::target_handle`, `RootState::shell`'s
//! `target`) and stopped when its view is dropped (`EffectRunner`'s `Drop`). `desk_ui/tests/runtime.rs` counts what is left running after
//! page round trips; `desk_state/tests/root.rs` proves that the pages' state follows the root's handle.

use crate::install::{self, InstallAction, InstallState};
use crate::shell::{self, ShellAction, ShellState};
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
// The root: the shell and what only the root knows
// ---------------------------------------------------------------------------------------------------------------------------------

/// What the window holds (`RootFeature.State`): the shell, which owns the page on show, the chosen target and the list of targets.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct RootState {
    pub shell: ShellState,
    /// The install flow (Install Colima); empty until the install job builds it.
    pub install: InstallState,
    /// `--target <id>`: chosen once, when the targets are loaded and it is among them (a connection removed since is not chosen).
    pub start_target: Option<TargetId>,
}

impl RootState {
    pub fn new(shell: ShellState) -> Self {
        Self {
            shell,
            install: InstallState::default(),
            start_target: None,
        }
    }

    /// A root that starts on this target (`--target`): the window is that target's connection's (ia-S06).
    pub fn starting_on(mut self, target: Option<TargetId>) -> Self {
        if let Some(id) = &target {
            self.shell.conn = shell::ConnId::of_target(id);
        }
        self.start_target = target;
        self
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum RootAction {
    /// The window opened: the shell loads, the first page appears.
    OnAppear,
    Shell(ShellAction),
    Install(InstallAction),
}

/// What the root does after the shell's own reducer, on every action.
fn root_logic(state: &mut RootState, action: RootAction) -> Effect<RootAction> {
    match action {
        RootAction::OnAppear => Effect::send(RootAction::Shell(ShellAction::Load)),
        // The list came back with no target: ask Colima why, so the pages can say it (`ShellState::no_target`).
        RootAction::Shell(ShellAction::Loaded(Ok(_))) => {
            let mut effects = vec![];
            if state.shell.target.get().is_none() && state.shell.colima_check.is_none() {
                effects.push(Effect::send(RootAction::Shell(
                    ShellAction::ExplainNoTarget,
                )));
            }
            // `--target` is the start, not a choice: no toast for it.
            if let Some(id) = state.start_target.take() {
                if state.shell.targets.iter().any(|t| t.connection.id() == id) {
                    effects.push(Effect::send(RootAction::Shell(ShellAction::StartOn(id))));
                }
            }
            Effect::merge(effects)
        }
        RootAction::Shell(_) | RootAction::Install(_) => Effect::none(),
    }
}

/// `RootFeature.body`: the shell, then what the root adds.
pub fn root_reducer() -> impl Reducer<State = RootState, Action = RootAction> {
    Scope::new(
        |s: &mut RootState| &mut s.shell,
        case_path!(RootAction::Shell),
        shell::reducer(),
    )
    .then(Scope::new(
        |s: &mut RootState| &mut s.install,
        case_path!(RootAction::Install),
        Reduce::new(install::reduce),
    ))
    .then(Reduce::new(root_logic))
}
