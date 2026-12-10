//! The app-wide state: the selected target, the page, the appearance and the known targets. Page state lives in the page modules.

use crate::Effect;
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
