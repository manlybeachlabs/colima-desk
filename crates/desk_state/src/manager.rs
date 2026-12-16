// Colima Desk's own: written for the v0.3 Rust app (MIT).
//! The Connection Manager's state (`docs/spec-connections-ia.md` ia-S26 to S38; cases `docs/test-cases-connections-ia.md`): the saved
//! connections in two groups, the engines found on this computer as suggestions, the search, the keys, the three ways to start, and the
//! "Show this window at startup" choice. The rows come from the shell's own model of a connection
//! ([`ShellState::all_connections`]), so a connection reads the same in the manager and in its window.
//!
//! The manager never opens a window itself: what it asks of the app is a [`ManagerDelegate`].

use crate::shell::{
    self, colima_connection_name, short_version, ConnId, ConnKind, DotTone, ShellPage, ShellState,
    SwitcherRow, SwitcherSection, TargetsLoad,
};
use crate::{Effect, Reduce, Reducer};
use desk_model::engine_names::home_short;
use desk_model::{
    ConnectionStatus, DeskError, DeskSettings, DockerEndpoint, ErrorCode, Reachability, TargetId,
    TargetKind,
};
use std::time::SystemTime;

/// The three ways to use the app (ia-S27).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StartAction {
    /// "Run Colima on this computer".
    Colima,
    /// "Use an engine you already have".
    Local,
    /// "Connect to a remote host".
    Remote,
}

impl StartAction {
    pub const ALL: [StartAction; 3] =
        [StartAction::Colima, StartAction::Local, StartAction::Remote];

    pub fn title(self) -> &'static str {
        match self {
            StartAction::Colima => "Run Colima on this computer",
            StartAction::Local => "Use an engine you already have",
            StartAction::Remote => "Connect to a remote host",
        }
    }

    pub fn line(self) -> &'static str {
        match self {
            StartAction::Colima => "Replace Docker Desktop or OrbStack",
            StartAction::Local => "Docker Desktop, OrbStack, Podman",
            StartAction::Remote => "SSH, TLS, Kubernetes cluster",
        }
    }

    /// The part of the test id after `manager.action.`.
    pub fn slug(self) -> &'static str {
        match self {
            StartAction::Colima => "colima",
            StartAction::Local => "local",
            StartAction::Remote => "remote",
        }
    }

    pub fn glyph(self) -> &'static str {
        match self {
            StartAction::Colima => "laptop",
            StartAction::Local => "package:cube",
            StartAction::Remote => "server",
        }
    }
}

/// The app's one line under its name (ia-S26).
pub const PURPOSE: &str = "Containers and Kubernetes, without Docker Desktop";
/// The empty state's title and line (ia-S34).
pub const EMPTY_TITLE: &str = "What do you want to do?";
pub const EMPTY_LINE: &str = "You can change this or add more at any time.";
/// The row while Colima is first read (containers-list-S65, r07 H4): a slow `colima list` never looks like "no Colima".
pub const LOOKING: &str = "Looking for Colima…";
/// What "Use an engine you already have" says when nothing was found (ia-S35).
pub const NOTHING_FOUND: &str = "No Docker Desktop, OrbStack or Podman found on this computer.";

/// One saved connection in the list.
#[derive(Debug, Clone, PartialEq)]
pub struct ManagerRow {
    pub conn: ConnId,
    pub kind: ConnKind,
    pub name: String,
    pub dot: DotTone,
    /// Where it is and how it is ("2 machines · default running · Docker 28.4", "deploy@prod-1 over SSH").
    pub place: String,
    /// A cluster whose sign-in expired: the target "Sign in" asks again (ia-S29).
    pub sign_in: Option<TargetId>,
    /// The part of the test id after `manager.row.`.
    pub slug: String,
    /// The row's place among [`ManagerList::picks`].
    pub pick: usize,
}

/// An engine found on this computer that is not a connection yet (ia-S33).
#[derive(Debug, Clone, PartialEq)]
pub struct FoundRow {
    pub id: TargetId,
    pub name: String,
    pub place: String,
    pub dot: DotTone,
    pub slug: String,
}

/// What the right pane draws for the search.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ManagerList {
    /// "This computer": Colima first, then the added local engines by name.
    pub computer: Vec<ManagerRow>,
    /// "Remote": hosts and clusters.
    pub remote: Vec<ManagerRow>,
    pub found: Vec<FoundRow>,
    /// What Up, Down and Return walk, in order.
    pub picks: Vec<ConnId>,
    /// The search matches nothing and reads as an address: "Add <address> as an SSH host…".
    pub add_address: Option<String>,
    /// The search matches nothing.
    pub no_match: bool,
    /// No saved connection at all (with no search): the empty state (ia-S34).
    pub empty: bool,
}

/// A key the list takes while the search field has the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagerKey {
    Up,
    Down,
    Home,
    End,
    Return,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ManagerState {
    pub targets: Vec<ConnectionStatus>,
    pub load: TargetsLoad,
    /// What `colima list` answered: `Some(None)` Colima is there, `Some(Some(e))` it is not (or failed); `None` not asked yet.
    pub colima: Option<Option<DeskError>>,
    pub computer_name: &'static str,
    pub search: String,
    /// The highlighted place among the picks; `None` until the person moves (the first row).
    pub highlight: Option<usize>,
    /// The settings as read; the default until they are.
    pub settings: DeskSettings,
    pub settings_read: bool,
    /// When each remote connection was last tested (ia-S37).
    pub tested_at: Vec<(TargetId, SystemTime)>,
    /// "Use an engine you already have" was pressed: the view gives the keyboard to the first Add, or says nothing was found. A count, so
    /// every press is seen.
    pub found_asked: u32,
    /// The clusters whose "Sign in" runs now (ia-S62): their row says "signing in…".
    pub signing_in: Vec<TargetId>,
}

impl Default for ManagerState {
    fn default() -> Self {
        Self {
            targets: vec![],
            load: TargetsLoad::Loading,
            colima: None,
            computer_name: "This computer",
            search: String::new(),
            highlight: None,
            settings: DeskSettings::default(),
            settings_read: false,
            tested_at: vec![],
            found_asked: 0,
            signing_in: vec![],
        }
    }
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl ManagerState {
    /// The shell's model over the manager's list: the rows read as the window reads them.
    fn model(&self) -> ShellState {
        ShellState {
            targets: self.targets.clone(),
            load: self.load.clone(),
            colima_check: self.colima.clone(),
            computer_name: self.computer_name,
            ..ShellState::default()
        }
    }

    /// The list is still being read, or it has no Colima yet while Colima's own answer is still out (containers-list-S65): the manager
    /// shows "Looking for Colima…" in place of the empty chooser.
    pub fn looking_for_colima(&self) -> bool {
        matches!(self.load, TargetsLoad::Loading) || (self.colima.is_none() && !self.has_colima())
    }

    /// Colima is a saved connection once it is installed or has a machine (ia-S32).
    pub fn has_colima(&self) -> bool {
        self.targets
            .iter()
            .any(|t| matches!(t.connection.kind, TargetKind::Colima { .. }))
            || matches!(self.colima, Some(None))
    }

    /// The Colima machines.
    fn machines(&self) -> Vec<&ConnectionStatus> {
        self.targets
            .iter()
            .filter(|t| matches!(t.connection.kind, TargetKind::Colima { .. }))
            .collect()
    }

    /// The where line of Colima on this computer: "2 machines · default running · Docker 28.4" (ia-S29).
    pub fn colima_place(&self) -> String {
        let machines = self.machines();
        if machines.is_empty() {
            return "No machine yet".into();
        }
        let mut parts = vec![plural(machines.len(), "machine", "machines")];
        let running: Vec<&&ConnectionStatus> = machines
            .iter()
            .filter(|t| t.reachability.is_reachable())
            .collect();
        match running.as_slice() {
            [] => parts.push(if machines.len() == 1 {
                "stopped".into()
            } else {
                "all stopped".into()
            }),
            [one] => parts.push(format!("{} running", one.connection.name)),
            more => parts.push(format!("{} running", more.len())),
        }
        if let Some(v) = running.iter().find_map(|t| t.engine_version.as_deref()) {
            parts.push(format!("Docker {}", short_version(v)));
        }
        parts.join(" · ")
    }

    fn place_of(&self, row: &SwitcherRow, t: Option<&ConnectionStatus>) -> String {
        let Some(t) = t else {
            return self.colima_place();
        };
        let state = match &t.reachability {
            _ if self.signing_in.contains(&t.connection.id()) => Some("signing in…".to_string()),
            Reachability::Reachable { .. } => None,
            Reachability::Connecting => Some("connecting…".to_string()),
            Reachability::Unreachable { error, .. } if error.code == ErrorCode::KubeAuthExpired => {
                Some(shell::SIGN_IN_NEEDED.to_lowercase())
            }
            Reachability::Unreachable { .. } if row.kind == ConnKind::Local => {
                Some("not running".to_string())
            }
            Reachability::Unreachable { .. } => Some("unreachable".to_string()),
        };
        let mut parts = vec![];
        match &t.connection.kind {
            TargetKind::Docker { endpoint } => match endpoint {
                DockerEndpoint::Unix { path } => parts.push(home_short(path)),
                DockerEndpoint::Ssh { destination, .. } => {
                    parts.push(format!("{destination} over SSH"))
                }
                DockerEndpoint::Tcp { tls, .. } => parts.push(format!(
                    "{} over {}",
                    endpoint.url(),
                    if tls.is_some() { "TLS" } else { "TCP" }
                )),
            },
            TargetKind::Kube {
                kubeconfig,
                context,
                ..
            } => {
                parts.push(home_short(kubeconfig));
                if context != &t.connection.name {
                    parts.push(context.clone());
                }
            }
            TargetKind::Colima { .. } => {}
        }
        match state {
            Some(s) => parts.push(s),
            None => match &t.connection.kind {
                TargetKind::Kube { .. } => {
                    if let Some(v) = &t.kube_version {
                        parts.push(format!("Kubernetes {}", short_version(v)));
                    }
                }
                // A local engine says what it holds; a remote host which Docker it runs (ia-S29).
                _ => match (row.kind, t.containers, &t.engine_version) {
                    (ConnKind::Local, Some(n), _) => {
                        parts.push(plural(n as usize, "container", "containers"))
                    }
                    (_, _, Some(v)) => parts.push(format!("Docker {}", short_version(v))),
                    (_, Some(n), None) => parts.push(plural(n as usize, "container", "containers")),
                    _ => {}
                },
            },
        }
        parts.join(" · ")
    }

    /// Whether a local engine is a saved connection (ia-S32).
    pub fn is_added(&self, id: &TargetId) -> bool {
        self.settings.added_engines.iter().any(|a| a == id.as_str())
    }

    /// The right pane for the search (ia-S28 to S34).
    pub fn list(&self) -> ManagerList {
        let model = self.model();
        let needle = self.search.trim().to_lowercase();
        let filtering = !needle.is_empty();
        let matches = |r: &SwitcherRow| {
            !filtering
                || r.name.to_lowercase().contains(&needle)
                || r.address.to_lowercase().contains(&needle)
                || r.tags.iter().any(|t| t.to_lowercase().contains(&needle))
        };
        let mut list = ManagerList::default();
        let mut saved = 0;
        for row in model.all_connections() {
            let status = match &row.id {
                ConnId::Computer => None,
                ConnId::Target(id) => self.targets.iter().find(|t| &t.connection.id() == id),
            };
            let place = self.place_of(&row, status);
            let slug = match &row.id {
                ConnId::Computer => "colima".to_string(),
                ConnId::Target(_) => slug(&row.name),
            };
            let saved_row = match row.section {
                SwitcherSection::Computer => self.has_colima(),
                SwitcherSection::Local => match &row.id {
                    ConnId::Target(id) => self.is_added(id),
                    ConnId::Computer => false,
                },
                _ => true,
            };
            if !saved_row {
                if row.section == SwitcherSection::Local {
                    if let ConnId::Target(id) = &row.id {
                        list.found.push(FoundRow {
                            id: id.clone(),
                            name: row.name.clone(),
                            place,
                            dot: row.dot,
                            slug,
                        });
                    }
                }
                continue;
            }
            saved += 1;
            if !matches(&row) {
                continue;
            }
            let sign_in = status
                .filter(|t| !self.signing_in.contains(&t.connection.id()))
                .filter(|t| {
                    matches!(&t.reachability, Reachability::Unreachable { error, .. }
                        if error.code == ErrorCode::KubeAuthExpired)
                })
                .map(|t| t.connection.id());
            let local = row.kind.is_local();
            let manager_row = ManagerRow {
                conn: row.id.clone(),
                kind: row.kind,
                name: row.name.clone(),
                dot: row.dot,
                place,
                sign_in,
                slug,
                pick: 0,
            };
            if local {
                list.computer.push(manager_row);
            } else {
                list.remote.push(manager_row);
            }
        }
        for row in list.computer.iter_mut().chain(list.remote.iter_mut()) {
            row.pick = list.picks.len();
            list.picks.push(row.conn.clone());
        }
        list.empty = saved == 0 && !filtering;
        if filtering && list.picks.is_empty() {
            list.no_match = true;
            if shell::looks_like_address(&self.search) {
                list.add_address = Some(self.search.trim().to_string());
            }
        }
        list
    }

    /// The highlighted place among `list.picks` (the first row until the person moves).
    pub fn highlighted(&self, list: &ManagerList) -> Option<usize> {
        if list.picks.is_empty() {
            return None;
        }
        Some(self.highlight.unwrap_or(0).min(list.picks.len() - 1))
    }

    /// The name of a connection, for the window title and the words of a row.
    pub fn name_of(&self, conn: &ConnId) -> String {
        match conn {
            ConnId::Computer => colima_connection_name(self.computer_name),
            ConnId::Target(_) => self.model().locked_to(conn.clone()).conn_name(),
        }
    }

    /// The page Colima on this computer opens on from "Run Colima on this computer": the first run while Colima has no machine, else
    /// Machines (ia-S35).
    pub fn colima_page(&self) -> ShellPage {
        if self.machines().is_empty() {
            ShellPage::FirstRun
        } else {
            ShellPage::Machines
        }
    }
}

/// A name as an id part: lower case, anything but letters and digits as `-` (`deploy@prod-1` is `deploy-prod-1`).
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_string()
}

/// Which window the app opens at start (ia-S38).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartWindow {
    Manager,
    Connection(ConnId),
}

/// The manager, unless the person unticked its box and has opened a connection before.
pub fn start_window(settings: &DeskSettings) -> StartWindow {
    match (&settings.last_connection, settings.show_manager_on_start) {
        (Some(key), false) if !key.is_empty() => StartWindow::Connection(ConnId::from_key(key)),
        _ => StartWindow::Manager,
    }
}

/// What the manager asks of the app.
#[derive(Debug, Clone, PartialEq)]
pub enum ManagerDelegate {
    /// Open this connection's window, or bring it to the front (ia-S07), on `page` when one is named.
    Open {
        conn: ConnId,
        page: Option<ShellPage>,
    },
    /// The Add connection sheet on its SSH tab, with an address filled in when one was typed (ia-S35).
    AddConnection { address: Option<String> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum ManagerAction {
    /// The window opened: read the list, Colima's machines and the settings.
    OnAppear,
    /// Read the list again (a connection was added, edited or removed).
    Refresh,
    /// The window came to the front again: the search is cleared (ia-S66) and the list read again.
    BroughtForward,
    Loaded(Result<Vec<ConnectionStatus>, DeskError>),
    ColimaRead(Option<DeskError>),
    SettingsRead(Result<DeskSettings, DeskError>),
    SearchChanged(String),
    Key(ManagerKey),
    /// A click on a row: it is highlighted.
    Highlight(usize),
    /// A double click, Return, or the row's Open: open its window (ia-S30).
    OpenTapped(ConnId),
    ActionTapped(StartAction),
    /// "+ New".
    NewTapped,
    /// "Add <address> as an SSH host…".
    AddAddressTapped(String),
    /// "Add" on an engine found on this computer (ia-S33).
    AddFound(TargetId),
    /// "Sign in" on a cluster whose sign-in expired (ia-S36).
    SignInTapped(TargetId),
    ShowOnStartToggled,
    Testing(Vec<TargetId>),
    Tested {
        id: TargetId,
        at: SystemTime,
        result: Box<Result<desk_model::TestReport, DeskError>>,
    },
    Saved(Result<(), DeskError>),
    Delegate(ManagerDelegate),
}

#[derive(Hash, PartialEq, Eq, Debug)]
enum CancelID {
    List,
    Colima,
    Tests,
}

pub fn reducer() -> impl Reducer<State = ManagerState, Action = ManagerAction> {
    Reduce::new(logic)
}

fn load_list() -> Effect<ManagerAction> {
    // Side by side (H4): each answer shows as soon as it lands.
    Effect::merge([
        Effect::run_with("manager: read the connections", |deps, send| async move {
            send.send(ManagerAction::Loaded(deps.clients.connections.list().await));
        })
        .cancellable(CancelID::List, true),
        Effect::run_with("manager: read colima", |deps, send| async move {
            send.send(ManagerAction::ColimaRead(
                deps.clients.machines.list().await.err(),
            ));
        })
        .cancellable(CancelID::Colima, true),
    ])
}

fn save(state: &ManagerState) -> Effect<ManagerAction> {
    let settings = state.settings.clone();
    Effect::run_with("manager: save the settings", move |deps, send| async move {
        send.send(ManagerAction::Saved(
            deps.clients.settings.save(settings).await,
        ));
    })
}

/// Tests the remote connections whose answer is older than a minute (ia-S37), or one connection now (Sign in).
fn test(
    candidates: Vec<desk_model::Connection>,
    checked: Vec<(TargetId, SystemTime)>,
) -> Effect<ManagerAction> {
    shell::test_connections_with(
        candidates,
        checked,
        ManagerAction::Testing,
        |id, at, result| ManagerAction::Tested {
            id,
            at,
            result: Box::new(result),
        },
    )
    .cancellable(CancelID::Tests, false)
}

fn open(conn: ConnId, page: Option<ShellPage>) -> Effect<ManagerAction> {
    Effect::send(ManagerAction::Delegate(ManagerDelegate::Open {
        conn,
        page,
    }))
}

fn logic(state: &mut ManagerState, action: ManagerAction) -> Effect<ManagerAction> {
    match action {
        ManagerAction::OnAppear => {
            state.load = TargetsLoad::Loading;
            Effect::merge([
                load_list(),
                Effect::run_with("manager: read the settings", |deps, send| async move {
                    send.send(ManagerAction::SettingsRead(
                        deps.clients.settings.load().await,
                    ));
                }),
            ])
        }
        ManagerAction::Refresh => load_list(),
        ManagerAction::BroughtForward => {
            state.search.clear();
            state.highlight = None;
            load_list()
        }
        ManagerAction::Loaded(Ok(targets)) => {
            let first = !matches!(state.load, TargetsLoad::Loaded);
            state.load = TargetsLoad::Loaded;
            state.targets = targets;
            if !first {
                return Effect::none();
            }
            let remote: Vec<desk_model::Connection> = state
                .targets
                .iter()
                .filter(|t| !ConnKind::of(&t.connection.kind).is_local())
                .map(|t| t.connection.clone())
                .collect();
            if remote.is_empty() {
                Effect::none()
            } else {
                test(remote, state.tested_at.clone())
            }
        }
        ManagerAction::Loaded(Err(e)) => {
            state.load = TargetsLoad::Failed(e);
            Effect::none()
        }
        ManagerAction::ColimaRead(answer) => {
            state.colima = Some(answer);
            Effect::none()
        }
        ManagerAction::SettingsRead(read) => {
            state.settings = read.unwrap_or_default();
            state.settings_read = true;
            Effect::none()
        }
        ManagerAction::SearchChanged(text) => {
            state.search = text;
            state.highlight = None;
            Effect::none()
        }
        ManagerAction::Highlight(i) => {
            state.highlight = Some(i);
            Effect::none()
        }
        ManagerAction::Key(key) => {
            let list = state.list();
            if list.picks.is_empty() {
                return match (key, list.add_address) {
                    (ManagerKey::Return, Some(address)) => {
                        Effect::send(ManagerAction::AddAddressTapped(address))
                    }
                    _ => Effect::none(),
                };
            }
            let at = state.highlighted(&list).unwrap_or(0);
            let last = list.picks.len() - 1;
            match key {
                ManagerKey::Up => state.highlight = Some(at.saturating_sub(1)),
                ManagerKey::Down => state.highlight = Some((at + 1).min(last)),
                ManagerKey::Home => state.highlight = Some(0),
                ManagerKey::End => state.highlight = Some(last),
                ManagerKey::Return => return open(list.picks[at].clone(), None),
            }
            Effect::none()
        }
        ManagerAction::OpenTapped(conn) => open(conn, None),
        ManagerAction::ActionTapped(StartAction::Colima) => {
            open(ConnId::Computer, Some(state.colima_page()))
        }
        ManagerAction::ActionTapped(StartAction::Local) => {
            state.found_asked += 1;
            Effect::none()
        }
        ManagerAction::ActionTapped(StartAction::Remote) | ManagerAction::NewTapped => {
            Effect::send(ManagerAction::Delegate(ManagerDelegate::AddConnection {
                address: None,
            }))
        }
        ManagerAction::AddAddressTapped(address) => {
            Effect::send(ManagerAction::Delegate(ManagerDelegate::AddConnection {
                address: Some(address),
            }))
        }
        ManagerAction::AddFound(id) => {
            if state.is_added(&id) {
                return Effect::none();
            }
            state.settings.added_engines.push(id.as_str().to_string());
            save(state)
        }
        ManagerAction::SignInTapped(id) => {
            let Some(connection) = state
                .targets
                .iter()
                .find(|t| t.connection.id() == id)
                .map(|t| t.connection.clone())
            else {
                return Effect::none();
            };
            if state.signing_in.contains(&id) {
                return Effect::none();
            }
            // The kubeconfig's own sign-in, then a test (ia-S36, ia-S62): the row says "signing in…" until it answers.
            state.signing_in.push(id.clone());
            Effect::run_with("manager: sign in", move |deps, send| async move {
                let result = crate::sign_in::sign_in_then_test(&deps, &connection).await;
                send.send(ManagerAction::Tested {
                    id,
                    at: deps.date.now(),
                    result: Box::new(result),
                });
            })
        }
        ManagerAction::ShowOnStartToggled => {
            state.settings.show_manager_on_start = !state.settings.show_manager_on_start;
            save(state)
        }
        ManagerAction::Testing(ids) => {
            for t in state.targets.iter_mut() {
                if ids.contains(&t.connection.id()) {
                    t.reachability = Reachability::Connecting;
                }
            }
            Effect::none()
        }
        ManagerAction::Tested { id, at, result } => {
            state.signing_in.retain(|i| i != &id);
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
                        t.reachability = Reachability::Unreachable {
                            error,
                            since: Default::default(),
                        }
                    }
                }
            }
            Effect::none()
        }
        ManagerAction::Saved(_) | ManagerAction::Delegate(_) => Effect::none(),
    }
}

#[cfg(test)]
mod looking_tests {
    use super::*;

    /// CASE-CTRLIST-104 (containers-list-S65, r07 H4): while the list or Colima's own answer is out, the manager is looking for Colima,
    /// not empty; once both answered with nothing, it is the chooser.
    #[test]
    fn case_ctrlist_104_the_manager_looks_for_colima_until_it_answers() {
        let mut s = ManagerState::default();
        assert!(s.looking_for_colima());
        s.load = TargetsLoad::Loaded;
        assert!(s.looking_for_colima(), "Colima's answer is still out");
        s.colima = Some(Some(DeskError::colima_not_installed()));
        assert!(!s.looking_for_colima());
        s.load = TargetsLoad::Loading;
        assert!(s.looking_for_colima());
    }
}
